// SPDX-License-Identifier: AGPL-3.0-only
use super::super::auth::authorised;
use super::super::http::{error_json, header, respond_json, Stream};
use super::super::session::Session;
use super::super::{json_string, Flow};
use dictate_core::wav::read_pcm16;
use std::time::{Duration, Instant};

#[derive(serde::Deserialize)]
struct InsertRequest {
    text: String,
    #[serde(default)]
    replace: String,
    #[serde(default)]
    latency_ms: u64,
    #[serde(default)]
    polish: bool,
    #[serde(default)]
    live: bool,
    #[serde(default)]
    double_enter: bool,
}

#[derive(serde::Deserialize)]
struct TextRequest {
    text: String,
}

const POLISH_GRACE_MS: u64 = 400;
const MAX_RECORDING_SECONDS: f32 = 1_800.0;

pub(crate) fn route(
    method: &str,
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
    session: &Session,
) -> Option<Result<Flow, String>> {
    if !matches!(
        (method, path),
        ("POST", "/dictate/begin")
            | ("POST", "/dictate")
            | ("POST", "/insert")
            | ("POST", "/undo")
            | ("POST", "/warm")
            | ("POST", "/live/captions")
    ) {
        return None;
    }
    Some(handle(path, stream, headers, token, body, session))
}

fn fail(stream: &mut dyn Stream, status: &str, message: &str) -> Result<Flow, String> {
    respond_json(stream, status, &error_json(message)).map(|()| Flow::Serve)
}

fn handle(
    path: &str,
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    token: &str,
    body: &[u8],
    session: &Session,
) -> Result<Flow, String> {
    if !authorised(headers, token) {
        return respond_json(stream, "401 Unauthorized", "{\"error\":\"wrong token\"}")
            .map(|()| Flow::Serve);
    }
    if !crate::config::load().dictation_enabled && matches!(path, "/dictate" | "/dictate/begin") {
        return fail(
            stream,
            "409 Conflict",
            "Dictation is off. Turn it on in Murmur, then try again.",
        );
    }
    match path {
        "/dictate/begin" => {
            crate::ui_sounds::play_if_enabled(crate::ui_sounds::Tone::Start);
            session.reset_live();
            match session.capture_target() {
                Ok(target) => respond_json(
                    stream,
                    "200 OK",
                    &serde_json::json!({ "target": target }).to_string(),
                )
                .map(|()| Flow::Serve),
                Err(message) => fail(stream, "409 Conflict", &message),
            }
        }
        "/undo" => match session.undo() {
            Ok(swapped) => respond_json(
                stream,
                "200 OK",
                &format!("{{\"undone\":true,\"swapped\":{swapped}}}"),
            )
            .map(|()| Flow::Serve),
            Err(message) => fail(stream, "409 Conflict", &message),
        },
        "/warm" => {
            session.warm();
            session.mark_ready();
            respond_json(stream, "200 OK", "{\"warm\":true}").map(|()| Flow::Serve)
        }
        "/insert" => insert(stream, body, session),
        "/live/captions" => live_captions(stream, headers, body, session),
        _ => dictate(stream, headers, body, session),
    }
}

fn insert(stream: &mut dyn Stream, body: &[u8], session: &Session) -> Result<Flow, String> {
    let request: InsertRequest = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(error) => {
            return respond_json(
                stream,
                "400 Bad Request",
                &format!("{{\"error\":\"{}\"}}", json_string(&error.to_string())),
            )
            .map(|()| Flow::Serve)
        }
    };
    if request.text.trim().is_empty() {
        return fail(stream, "400 Bad Request", "nothing to write");
    }
    let latency = request.latency_ms.min(60_000);
    let stored = crate::config::load();
    let (text, send) = if request.live {
        (request.text.clone(), false)
    } else {
        crate::finish::compose(&request.text, stored.trailing_space, stored.submit)
    };
    let outcome = if request.live {
        session.live_text(&request.text, &request.replace)
    } else {
        session.insert_text(&text, &request.replace, latency)
    };
    match outcome {
        Ok(()) => {
            crate::ui_sounds::play_if_enabled(crate::ui_sounds::Tone::Done);
            let mut polished = String::new();
            let mut polish_ms = 0u64;
            if request.polish && !request.live {
                let began = Instant::now();
                let (_, _, _, clean_language) = detect_text(request.text.trim(), &stored);
                if let Ok(cleaned) =
                    session.clean_text(request.text.trim(), None, Some(&clean_language))
                {
                    polish_ms = began.elapsed().as_millis() as u64;
                    let cleaned =
                        crate::finish::compose(cleaned.trim(), stored.trailing_space, false).0;
                    if within_grace(polish_ms)
                        && !cleaned.trim().is_empty()
                        && cleaned.trim() != request.text.trim()
                        && session.insert_text(&cleaned, &text, 0).is_ok()
                    {
                        polished = cleaned.trim().to_string();
                    }
                }
            }
            let mut sent = false;
            let mut send_note = String::new();
            for _ in 0..enter_count(send, request.double_enter) {
                match session.press_enter() {
                    Ok(()) => sent = true,
                    Err(message) => {
                        if send_note.is_empty() {
                            println!("the dictation landed but Enter was not pressed: {message}");
                            send_note = message;
                        }
                        break;
                    }
                }
            }
            let body = serde_json::json!({
                "inserted": true,
                "polished": polished,
                "polish_ms": polish_ms,
                "sent": sent,
                "send_note": send_note,
            });
            respond_json(stream, "200 OK", &body.to_string()).map(|()| Flow::Serve)
        }
        Err(message) => fail(stream, "409 Conflict", &message),
    }
}

fn live_captions(
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    body: &[u8],
    session: &Session,
) -> Result<Flow, String> {
    let wav = match read_pcm16(body) {
        Ok(wav) => wav,
        Err(_) => {
            return fail(
                stream,
                "400 Bad Request",
                "The recording could not be read. Record again and try once more.",
            )
        }
    };
    let samples = downmix(&wav.format, &wav.samples);
    let segment = header(headers, "x-dictate-window")
        .and_then(|value| value.trim().parse::<f32>().ok())
        .unwrap_or(2.0)
        .clamp(0.5, 30.0);
    match session.stream_window(&samples, segment) {
        Ok(pieces) => {
            let at_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis() as u64)
                .unwrap_or(0);
            let rows: Vec<serde_json::Value> = pieces
                .into_iter()
                .map(|piece| {
                    if !piece.text.trim().is_empty() {
                        crate::coordinator::speech_caption(&piece.state, &piece.text, at_ms);
                    }
                    serde_json::json!({
                        "state": piece.state,
                        "text": piece.text,
                        "audio_ms": piece.audio_ms,
                        "latency_ms": piece.latency_ms,
                    })
                })
                .collect();
            respond_json(
                stream,
                "200 OK",
                &serde_json::json!({ "pieces": rows, "at_ms": at_ms }).to_string(),
            )
            .map(|()| Flow::Serve)
        }
        Err(message) => fail(stream, "500 Internal Server Error", &message),
    }
}

fn dictate(
    stream: &mut dyn Stream,
    headers: &[(String, String)],
    body: &[u8],
    session: &Session,
) -> Result<Flow, String> {
    let stored = crate::config::load();
    let clean_header = header(headers, "x-dictate-clean")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !clean_header.is_empty() && !["on", "off"].contains(&clean_header.as_str()) {
        return fail(stream, "400 Bad Request", "x-dictate-clean needs on or off");
    }
    let clean = requested_clean(&clean_header, &stored.intelligence.clean);
    let app = session
        .target_app()
        .unwrap_or_else(|| "unknown".to_string());
    let style_header = header(headers, "x-dictate-style")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !style_header.is_empty() && !crate::style::is_known(&style_header) {
        return fail(
            stream,
            "400 Bad Request",
            "x-dictate-style needs formal, casual or excited",
        );
    }
    let style = if !style_header.is_empty() {
        style_header
    } else {
        crate::style::resolve(&app, &stored)
    };
    let started = Instant::now();

    if let Ok(request) = serde_json::from_slice::<TextRequest>(body) {
        let text = request.text.trim().to_string();
        if text.is_empty() {
            return fail(stream, "400 Bad Request", "nothing to clean");
        }
        let (source, detection, languages, clean_language) = detect_text(&text, &stored);
        let cleanup_started = Instant::now();
        let edited = if clean == "original" {
            text.clone()
        } else {
            match session.clean_text(&text, Some(&clean), Some(&clean_language)) {
                Ok(edited) if !edited.trim().is_empty() => edited,
                Ok(_) => text.clone(),
                Err(message) => return fail(stream, "500 Internal Server Error", &message),
            }
        };
        let cleaned = finish(
            &edited,
            &languages,
            &clean_language,
            &stored,
            &style,
            &clean,
        );
        let text = cleaned.text;
        crate::perf::record("cleanup_ms", cleanup_started.elapsed().as_millis() as u64);
        let mut entry = crate::history::Entry::now(&text, "", &source, &source, &app, "text");
        entry.latency_ms = started.elapsed().as_millis() as u64;
        let _ = crate::history::append(&entry);
        let body = serde_json::json!({
            "text": text,
            "translation": "",
            "language": source,
            "detected": detection.primary,
            "note": "",
            "seconds": 0.0,
            "latency_ms": entry.latency_ms,
            "cleaned": serde_json::from_str::<serde_json::Value>(&crate::cleanup::as_json(&cleaned.changes)).unwrap_or_default(),
            "blocks": [],
        });
        crate::perf::record("total_ms", started.elapsed().as_millis() as u64);
        return respond_json(stream, "200 OK", &body.to_string()).map(|()| Flow::Serve);
    }

    let wav = match read_pcm16(body) {
        Ok(wav) => wav,
        Err(_) => {
            return fail(
                stream,
                "400 Bad Request",
                "The recording could not be read. Record again and try once more.",
            )
        }
    };
    if wav.format.channels() != 1 || wav.format.sample_rate() != 16_000 {
        return fail(
            stream,
            "400 Bad Request",
            "The recording uses an unsupported audio format. Record again in Murmur.",
        );
    }
    if wav.samples.is_empty() {
        return fail(
            stream,
            "400 Bad Request",
            "That audio file is empty. Record again and send a new one.",
        );
    }
    let seconds = wav.samples.len() as f32 / 16_000.0;
    if seconds > MAX_RECORDING_SECONDS {
        return fail(
            stream,
            "400 Bad Request",
            &format!(
                "That recording is {seconds:.0} seconds long. Murmur writes up to {MAX_RECORDING_SECONDS:.0} seconds at a time. Record again in shorter parts."
            ),
        );
    }
    let mut pcm16 = Vec::with_capacity(wav.samples.len() * 2);
    for sample in &wav.samples {
        let value = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        pcm16.extend_from_slice(&value.to_le_bytes());
    }
    let floor = crate::chunk::floor(stored.silence_db);
    let kept = crate::chunk::trim(&pcm16, floor);
    let pcm16 = if kept.is_empty() {
        pcm16
    } else {
        pcm16[kept.start * 2..kept.end * 2].to_vec()
    };
    if pcm16.is_empty() {
        return fail(
            stream,
            "400 Bad Request",
            "No clear speech was found in the recording. Speak a little louder and try again.",
        );
    }

    let wanted = header(headers, "x-dictate-language")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !wanted.is_empty() && wanted != "auto" && !crate::config::check_language(&wanted) {
        return fail(
            stream,
            "400 Bad Request",
            "x-dictate-language needs auto or a two letter language code",
        );
    }
    let automatic = wanted.is_empty() || wanted == "auto";
    let target = if automatic { "auto" } else { wanted.as_str() };
    let _ = stream.set_write_timeout(Some(Duration::from_secs(120 + seconds as u64)));
    let heard = transcribe(session, &pcm16, target, stored.chunk);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let (text, translation, blocks) = match heard {
        Ok(answer) => answer,
        Err(message) => return fail(stream, "500 Internal Server Error", &message),
    };
    let raw = text;
    let (source, detection, languages, clean_language) = if automatic {
        detect_text(&raw, &stored)
    } else {
        let languages = vec![wanted.clone()];
        let detection = crate::language::Detection {
            primary: None,
            languages: languages.clone(),
        };
        (wanted.clone(), detection, languages, wanted.clone())
    };
    let detected = detection.primary.clone();
    let cleanup_started = Instant::now();
    let edited = if clean == "original" {
        raw.clone()
    } else {
        match session.clean_text(&raw, Some(&clean), Some(&clean_language)) {
            Ok(edited) if !edited.trim().is_empty() => edited,
            Ok(_) => raw.clone(),
            Err(message) => {
                println!("cleanup skipped: {message}");
                raw.clone()
            }
        }
    };
    let cleaned = finish(
        &edited,
        &languages,
        &clean_language,
        &stored,
        &style,
        &clean,
    );
    let text = cleaned.text;
    let mut entry =
        crate::history::Entry::now(&text, &translation, &source, &source, &app, "dictate");
    entry.raw = raw;
    entry.seconds = f64::from(seconds);
    entry.latency_ms = started.elapsed().as_millis() as u64;
    if let Err(message) = crate::history::append(&entry) {
        println!("could not store the dictation: {message}");
    }
    crate::perf::record("stt_ms", entry.latency_ms);
    crate::perf::record("cleanup_ms", cleanup_started.elapsed().as_millis() as u64);
    crate::perf::record("total_ms", started.elapsed().as_millis() as u64);
    println!("dictated {seconds:.1} s in {} ms", entry.latency_ms);
    let detected_json = match &detected {
        Some(guess) => serde_json::to_string(guess).unwrap_or_else(|_| "null".to_string()),
        None => "null".to_string(),
    };
    let blocks = serde_json::to_string(&blocks).unwrap_or_else(|_| "[]".to_string());
    let body = format!(
        "{{\"text\":\"{}\",\"translation\":\"\",\"seconds\":{seconds:.3},\"latency_ms\":{},\"note\":\"\",\"cleaned\":{},\"language\":\"{}\",\"detected\":{detected_json},\"blocks\":{blocks}}}",
        json_string(&text),
        entry.latency_ms,
        crate::cleanup::as_json(&cleaned.changes),
        json_string(&source)
    );
    respond_json(stream, "200 OK", &body).map(|()| Flow::Serve)
}

fn downmix(format: &dictate_core::AudioFormat, samples: &[f32]) -> Vec<f32> {
    let channels = format.channels() as usize;
    let rate = format.sample_rate();
    let mono: Vec<f32> = if channels <= 1 {
        samples.to_vec()
    } else {
        samples
            .chunks(channels)
            .map(|frame| frame.iter().sum::<f32>() / channels as f32)
            .collect()
    };
    if rate == 16_000 || rate == 0 {
        return mono;
    }
    let ratio = 16_000.0 / rate as f32;
    let count = ((mono.len() as f32) * ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let position = index as f32 / ratio;
        let base = position.floor() as usize;
        let next = (base + 1).min(mono.len().saturating_sub(1));
        let frac = position - base as f32;
        let a = mono.get(base).copied().unwrap_or(0.0);
        let b = mono.get(next).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

fn transcribe(
    session: &Session,
    pcm16: &[u8],
    target: &str,
    seconds: u32,
) -> Result<(String, String, Vec<f32>), String> {
    let windows = crate::chunk::windows(pcm16, seconds);
    if windows.len() < 2 {
        let text = hear(session, pcm16, target)?;
        let length = (pcm16.len() / 2) as f32 / 16_000.0;
        return Ok((text.clone(), text, vec![(length * 10.0).round() / 10.0]));
    }
    let mut texts = Vec::with_capacity(windows.len());
    let mut blocks = Vec::with_capacity(windows.len());
    for window in &windows {
        texts.push(hear(
            session,
            &pcm16[window.start * 2..window.end * 2],
            target,
        )?);
        let length = (window.end - window.start) as f32 / 16_000.0;
        blocks.push((length * 10.0).round() / 10.0);
    }
    let joined = crate::chunk::join(&texts);
    Ok((joined.clone(), joined, blocks))
}

/// Automatic language detection skips the sidecar's own cleanup pass, so the
/// words come back straight from the recogniser.
fn hear(session: &Session, pcm16: &[u8], target: &str) -> Result<String, String> {
    if target == "auto" {
        session.dictate(pcm16)
    } else {
        session
            .write(pcm16, Some(target), Some("original"))
            .map(|(text, _)| text)
    }
}

fn detect_text(
    text: &str,
    stored: &dictate_core::settings::Config,
) -> (String, crate::language::Detection, Vec<String>, String) {
    let preferred = guess_pool(stored);
    let detection = crate::language::detect(text, &preferred);
    let languages = languages_with_commands(text, &detection);
    let source = detection
        .primary
        .as_ref()
        .map(|guess| guess.language.clone())
        .unwrap_or_else(|| stored.from.clone());
    let clean_language = auto_clean_language(&languages, &detection, &source);
    (source, detection, languages, clean_language)
}

fn languages_with_commands(text: &str, detection: &crate::language::Detection) -> Vec<String> {
    let mut languages = detection.languages.clone();
    for code in crate::language::KNOWN {
        if !languages.iter().any(|kept| kept == code) && crate::commands::apply(text, code) != text
        {
            languages.push(code.to_string());
        }
    }
    languages
}

fn auto_clean_language(
    languages: &[String],
    detection: &crate::language::Detection,
    source: &str,
) -> String {
    if languages.len() > 1 || detection.primary.is_none() {
        "und".to_string()
    } else {
        source.to_string()
    }
}

fn finish(
    text: &str,
    languages: &[String],
    clean_language: &str,
    stored: &dictate_core::settings::Config,
    style: &str,
    clean: &str,
) -> crate::cleanup::Cleaned {
    let text = crate::commands::apply_languages(text, languages);
    let text = crate::snippets::apply(&text, &stored.snippets);
    let text = crate::style::shape(&text, style);
    let text = crate::refine::text(&text);
    let cleaned = if clean == "original" {
        crate::cleanup::backtrack(&text)
    } else {
        crate::cleanup::clean_more(&text, clean_language, "auto", &stored.fillers)
    };
    let mut cleaned = crate::cleanup::with_hook(
        cleaned,
        crate::cleanup::configured().as_deref(),
        crate::cleanup::HOOK_TIMEOUT,
    );
    let parsed = crate::inline::parse(&cleaned.text);
    if let Some(action) = parsed.action {
        if let Ok(done) = crate::inline::run(&action, &parsed.body) {
            let before = cleaned.text.clone();
            cleaned.text.clone_from(&done);
            cleaned
                .changes
                .push(crate::cleanup::Change::new("inline", &before, &done));
        }
    }
    cleaned
}

fn requested_clean(header: &str, configured: &str) -> String {
    let configured = crate::intelligence::normalize_clean(configured).unwrap_or("light");
    match (header, configured) {
        ("off", _) => "original".to_string(),
        ("on", "original") => "light".to_string(),
        _ => configured.to_string(),
    }
}

fn within_grace(polish_ms: u64) -> bool {
    polish_ms <= POLISH_GRACE_MS
}

fn enter_count(send: bool, double_enter: bool) -> u8 {
    if double_enter {
        2
    } else {
        u8::from(send)
    }
}

/// Languages detection may pick from. A saved list wins; otherwise every
/// language Dictate can tell apart is tried, with the spoken language first
/// so it wins a tie and still catches what detection is unsure about.
fn guess_pool(stored: &dictate_core::settings::Config) -> Vec<String> {
    if !stored.languages.is_empty() {
        return stored.preferred_languages();
    }
    let mut pool = vec![stored.from.to_ascii_lowercase()];
    for code in crate::language::KNOWN {
        if !pool.iter().any(|kept| kept == code) {
            pool.push(code.to_string());
        }
    }
    pool
}

#[cfg(test)]
mod tests {
    use super::{
        auto_clean_language, enter_count, guess_pool, languages_with_commands, requested_clean,
        within_grace,
    };

    #[test]
    fn the_island_switch_overrides_a_saved_original_mode() {
        assert_eq!(requested_clean("on", "original"), "light");
        assert_eq!(requested_clean("on", "intelligent"), "intelligent");
        assert_eq!(requested_clean("off", "intelligent"), "original");
        assert_eq!(requested_clean("", "original"), "original");
        assert_eq!(requested_clean("", "medium"), "intelligent");
        assert_eq!(requested_clean("", "off"), "original");
        assert_eq!(requested_clean("on", "off"), "light");
    }

    #[test]
    fn the_polish_is_replaced_only_inside_its_grace() {
        assert!(within_grace(0));
        assert!(within_grace(150));
        assert!(within_grace(400));
        assert!(!within_grace(401));
        assert!(!within_grace(1_200));
    }

    #[test]
    fn enter_follows_both_switches() {
        assert_eq!(enter_count(false, false), 0);
        assert_eq!(enter_count(true, false), 1);
        assert_eq!(enter_count(false, true), 2);
        assert_eq!(enter_count(true, true), 2);
    }

    #[test]
    fn detection_guesses_beyond_the_spoken_language() {
        let config = dictate_core::settings::Config {
            from: "pt".to_string(),
            ..Default::default()
        };
        let pool = guess_pool(&config);
        assert_eq!(pool[0], "pt");
        assert!(pool.contains(&"en".to_string()));
        let listed = dictate_core::settings::Config {
            languages: vec!["fr".to_string(), "de".to_string()],
            ..Default::default()
        };
        assert_eq!(
            guess_pool(&listed),
            vec!["fr".to_string(), "de".to_string()]
        );
    }

    #[test]
    fn mixed_text_keeps_commands_and_safe_cleanup() {
        let config = dictate_core::settings::Config {
            from: "en".to_string(),
            ..Default::default()
        };
        let pool = guess_pool(&config);
        let text = "write me um poema";
        let detection = crate::language::detect(text, &pool);
        let languages = languages_with_commands(text, &detection);
        assert!(languages.contains(&"en".to_string()));
        assert!(languages.contains(&"pt".to_string()));
        let source = detection
            .primary
            .as_ref()
            .map(|guess| guess.language.clone())
            .unwrap_or_else(|| config.from.clone());
        assert_eq!(auto_clean_language(&languages, &detection, &source), "und");
        assert_eq!(
            crate::commands::apply_languages("hello comma um poema", &languages),
            "hello, um poema"
        );
    }
}
