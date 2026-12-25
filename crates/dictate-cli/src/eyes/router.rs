// SPDX-License-Identifier: AGPL-3.0-only
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;

use super::ring::Shot;
use crate::screen::Rect;
use crate::vision::{self, Capture, VISION_SYSTEM};

const FRESH: Duration = Duration::from_secs(10);
const MAX_SECONDS_AGO: f64 = 30.0;
const MARK_TTL: Duration = Duration::from_secs(300);

static LAST_MARKS: Mutex<Option<(usize, Instant, Vec<vision::Mark>)>> = Mutex::new(None);

const MAX_SKIP_BITS: u32 = 2;
const OCR_CACHE_MAX: usize = 16;

struct OcrCache {
    window: usize,
    hash: u64,
    origin_x: i32,
    origin_y: i32,
    width: u32,
    height: u32,
    lines: Vec<vision::OcrLine>,
}

static OCR_CACHE: Mutex<Vec<OcrCache>> = Mutex::new(Vec::new());

fn cache_hit(entry: &OcrCache, window: usize, hash: u64, capture: &Capture) -> bool {
    entry.window == window
        && entry.origin_x == capture.origin_x
        && entry.origin_y == capture.origin_y
        && entry.width == capture.width
        && entry.height == capture.height
        && super::shot::hamming(entry.hash, hash) <= MAX_SKIP_BITS
}

fn ocr_cached(window: usize, hash: u64, capture: &Capture) -> Result<Vec<vision::OcrLine>, String> {
    if let Ok(cache) = OCR_CACHE.lock() {
        if let Some(hit) = cache
            .iter()
            .find(|entry| cache_hit(entry, window, hash, capture))
        {
            crate::perf::dhash_skip();
            return Ok(hit.lines.clone());
        }
    }
    let lines = vision::ocr(capture)?;
    if let Ok(mut cache) = OCR_CACHE.lock() {
        cache.retain(|entry| {
            !(entry.window == window
                && entry.origin_x == capture.origin_x
                && entry.origin_y == capture.origin_y
                && entry.width == capture.width
                && entry.height == capture.height)
        });
        if cache.len() >= OCR_CACHE_MAX {
            cache.remove(0);
        }
        cache.push(OcrCache {
            window,
            hash,
            origin_x: capture.origin_x,
            origin_y: capture.origin_y,
            width: capture.width,
            height: capture.height,
            lines: lines.clone(),
        });
    }
    Ok(lines)
}

fn ocr_frame(
    window: usize,
    hash: Option<u64>,
    capture: &Capture,
) -> Result<Vec<vision::OcrLine>, String> {
    match hash {
        Some(hash) => ocr_cached(window, hash, capture),
        None => vision::ocr(capture),
    }
}

fn collect_marks(
    window: usize,
    frame: &Capture,
    lines: Option<&[vision::OcrLine]>,
) -> Vec<vision::Mark> {
    let bounds = crate::screen::window_bounds(window);
    let mut marks: Vec<vision::Mark> = Vec::new();
    let mut push = |label: String, rect: Rect| {
        if marks.len() >= 36 || label.trim().is_empty() || rect.width < 6 || rect.height < 6 {
            return;
        }
        let cx = rect.x + rect.width / 2;
        let cy = rect.y + rect.height / 2;
        let inside = bounds.is_none_or(|area| {
            cx >= area.x - 4
                && cy >= area.y - 4
                && cx <= area.x + area.width + 4
                && cy <= area.y + area.height + 4
        });
        let overlaps = marks.iter().any(|mark| {
            let mx = mark.rect.x + mark.rect.width / 2;
            let my = mark.rect.y + mark.rect.height / 2;
            (mx - cx).abs() < 12 && (my - cy).abs() < 12
        });
        if inside && !overlaps {
            marks.push(vision::Mark {
                id: marks.len() + 1,
                label,
                rect,
            });
        }
    };
    if let Some(lines) = lines {
        for line in lines {
            let label: String = line.text.chars().take(80).collect();
            push(
                label,
                Rect {
                    x: line.x,
                    y: line.y,
                    width: line.width,
                    height: line.height,
                },
            );
        }
    }
    if let Ok(screen) = crate::screen::read(window) {
        for control in screen
            .controls
            .iter()
            .filter(|control| control.enabled && !control.offscreen && !control.name.is_empty())
        {
            if let Ok(rect) = crate::screen::rect(window, &control.name) {
                push(control.name.clone(), rect);
            }
        }
    }
    drop(push);
    let visible = frame.origin_x..frame.origin_x + frame.full_width as i32;
    let vertical = frame.origin_y..frame.origin_y + frame.full_height as i32;
    marks.retain(|mark| {
        let cx = mark.rect.x + mark.rect.width / 2;
        let cy = mark.rect.y + mark.rect.height / 2;
        visible.contains(&cx) && vertical.contains(&cy)
    });
    for (index, mark) in marks.iter_mut().enumerate() {
        mark.id = index + 1;
    }
    marks
}

pub(crate) fn clear() {
    if let Ok(mut slot) = LAST_MARKS.lock() {
        *slot = None;
    }
    if let Ok(mut cache) = OCR_CACHE.lock() {
        cache.clear();
    }
}

pub(crate) fn remember_marks(window: usize, marks: Vec<vision::Mark>) {
    if let Ok(mut slot) = LAST_MARKS.lock() {
        *slot = (!marks.is_empty()).then_some((window, Instant::now(), marks));
    }
}

pub(crate) fn mark_center(window: usize, id: usize) -> Result<(i32, i32), String> {
    let slot = LAST_MARKS
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .filter(|(owner, at, _)| *owner == window && at.elapsed() < MARK_TTL)
        .ok_or_else(|| {
            "No recent numbered marks exist for this window. Ask inspect_screen first.".to_string()
        })?;
    let mark = slot.2.iter().find(|mark| mark.id == id).ok_or_else(|| {
        format!("There is no mark with id {id}. Ask inspect_screen again for fresh marks.")
    })?;
    Ok((
        mark.rect.x + mark.rect.width / 2,
        mark.rect.y + mark.rect.height / 2,
    ))
}

/// Starts the slow parts of a screen question while the person is still
/// speaking: the cached UIA read, one OCR pass on the newest frame and the
/// local vision server, which loads its model on the first question.
pub(crate) fn prewarm(window: usize) {
    if crate::screen::private_window(window) || crate::screen::private_window_near(window) {
        return;
    }
    let _ = crate::screen::summary(window);
    let target = match ring_capture(window, None, None) {
        Some((frame, changed, hash)) => Some((changed.unwrap_or(frame), Some(hash))),
        None => capture_fallback(window, None, None)
            .ok()
            .map(|(frame, changed)| (changed.unwrap_or(frame), None)),
    };
    if let Some((frame, hash)) = target {
        let _ = ocr_frame(window, hash, &frame);
    }
    let state = crate::generate::vision::state();
    if crate::writer::provider::screen_vision_allowed()
        && crate::generate::vision::available()
        && state["ready"].as_bool() != Some(true)
        && state["loading"].as_bool() != Some(true)
    {
        let _ = crate::generate::vision::ensure();
    }
}

/// Finds a piece of text on screen through Windows OCR and returns its
/// rectangle in screen pixels, only when the centre lies in the window.
pub(crate) fn ocr_find(window: usize, wanted: &str) -> Option<Rect> {
    let bounds = crate::screen::window_bounds(window)?;
    let (target, hash) = match ring_capture(window, None, None) {
        Some((frame, changed, hash)) => (changed.unwrap_or(frame), Some(hash)),
        None => {
            let (frame, changed) = capture_fallback(window, None, None).ok()?;
            (changed.unwrap_or(frame), None)
        }
    };
    let lines = ocr_frame(window, hash, &target).ok()?;
    let rect = find_ocr_rect(&lines, wanted)?;
    let cx = rect.x + rect.width / 2;
    let cy = rect.y + rect.height / 2;
    let inside = cx >= bounds.x
        && cy >= bounds.y
        && cx <= bounds.x + bounds.width
        && cy <= bounds.y + bounds.height;
    inside.then_some(rect)
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

fn find_ocr_rect(lines: &[vision::OcrLine], wanted: &str) -> Option<Rect> {
    let wanted = words(wanted);
    if wanted.is_empty() {
        return None;
    }
    let mut best: Option<(usize, Rect)> = None;
    for line in lines {
        if line.height < 6 || line.width < 6 {
            continue;
        }
        let have = words(&line.text);
        if !wanted
            .iter()
            .all(|needle| have.iter().any(|word| word == needle))
        {
            continue;
        }
        let extra = have.len().saturating_sub(wanted.len());
        if best.as_ref().is_none_or(|(score, _)| extra < *score) {
            best = Some((
                extra,
                Rect {
                    x: line.x,
                    y: line.y,
                    width: line.width,
                    height: line.height,
                },
            ));
        }
    }
    best.map(|(_, rect)| rect)
}

pub(crate) fn inspect(
    window: usize,
    question: &str,
    region: Option<Rect>,
    seconds_ago: Option<f64>,
    keep_going: &dyn Fn() -> bool,
) -> Result<String, String> {
    if crate::screen::private_window(window) || crate::screen::private_window_near(window) {
        return Err(crate::screen::PRIVATE_APP.to_string());
    }
    if uia_question(question) {
        if let Ok(screen) = crate::screen::read(window) {
            return Ok(crate::screen::describe(&screen));
        }
    }
    let (frame, changed, hash) = match ring_capture(window, region, seconds_ago) {
        Some((frame, changed, hash)) => (frame, changed, Some(hash)),
        None => {
            let (frame, changed) = capture_fallback(window, region, seconds_ago)?;
            (frame, changed, None)
        }
    };
    let target = changed.as_ref().unwrap_or(&frame);
    let lines = ocr_frame(window, hash, target);
    if prefers_text(question) {
        if let Ok(lines) = &lines {
            if !lines.is_empty() {
                return Ok(vision::describe_ocr(&frame, question, lines));
            }
        }
    }
    // An explicit vision "off" must skip both the writing AI and the local helper.
    let provider_vision = crate::writer::provider::capabilities().supports_vision;
    let local = provider_vision && crate::generate::vision::available();
    if provider_vision {
        let marks = collect_marks(window, &frame, lines.as_ref().ok().map(Vec::as_slice));
        let marked = vision::annotate(&frame, &marks).unwrap_or_else(|_| frame.clone());
        remember_marks(window, marks.clone());
        let mut prompt = vision::vision_prompt(&marked, question);
        let mark_text = vision::marks_text(&marks);
        if !mark_text.is_empty() {
            prompt.push_str("\n\n");
            prompt.push_str(&mark_text);
        }
        let local_look = || {
            let encoded = base64::engine::general_purpose::STANDARD.encode(&marked.jpeg);
            crate::generate::vision::chat(VISION_SYSTEM, &prompt, &encoded, keep_going)
        };
        let mut answer = if provider_vision {
            crate::writer::provider::look(&marked, VISION_SYSTEM, &prompt, keep_going)
        } else {
            local_look()
        };
        if answer.is_err() && provider_vision && local && !crate::writer::provider::is_local() {
            answer = local_look();
        }
        return match answer {
            Ok(answer) if !answer.trim().is_empty() => Ok(answer.trim().to_string()),
            Ok(_) => match lines {
                Ok(lines) => Ok(format!(
                    "The vision reply was empty.\n\n{}",
                    vision::describe_ocr(&marked, question, &lines)
                )),
                Err(_) => Err("The vision reply was empty.".to_string()),
            },
            Err(error) => match lines {
                Ok(lines) => Ok(format!(
                    "Vision failed: {error}\n\n{}",
                    vision::describe_ocr(&marked, question, &lines)
                )),
                Err(_) => Err(format!("The screen could not be checked: {error}")),
            },
        };
    }
    match lines {
        Ok(lines) => Ok(vision::describe_ocr(&frame, question, &lines)),
        Err(error) => Err(format!("The screen could not be checked: {error}")),
    }
}

fn capture_fallback(
    window: usize,
    region: Option<Rect>,
    seconds_ago: Option<f64>,
) -> Result<(Capture, Option<Capture>), String> {
    if let Some(seconds) = seconds_ago {
        let wanted = seconds.clamp(0.0, MAX_SECONDS_AGO);
        if wanted >= 1.0 {
            return Err(format!(
                "The screen history does not reach back {:.0} seconds yet.",
                wanted.round()
            ));
        }
    }
    let frame = vision::capture(window)?;
    if let Some(rect) = region {
        let cropped = frame.crop_to(rect.x, rect.y, rect.width, rect.height)?;
        return Ok((cropped, None));
    }
    Ok((frame, None))
}

fn ring_capture(
    window: usize,
    region: Option<Rect>,
    seconds_ago: Option<f64>,
) -> Option<(Capture, Option<Capture>, u64)> {
    let shot = pick_shot(window, seconds_ago)?;
    let hash = shot.hash;
    let full = vision::capture_from_jpeg(shot.full.as_ref().clone(), 0, 0, shot.width, shot.height)
        .ok()?;
    if let Some(rect) = region {
        let cropped = full.crop_to(rect.x, rect.y, rect.width, rect.height).ok()?;
        return Some((cropped, None, hash));
    }
    let changed = shot.crops.first().and_then(|crop| {
        vision::capture_from_jpeg(
            crop.jpeg.as_ref().clone(),
            crop.rect.x,
            crop.rect.y,
            crop.rect.width.max(1) as u32,
            crop.rect.height.max(1) as u32,
        )
        .ok()
    });
    Some((full, changed, hash))
}

fn pick_shot(window: usize, seconds_ago: Option<f64>) -> Option<Arc<Shot>> {
    let ring = super::RING.lock().ok()?;
    choose(&ring.shots(), window, seconds_ago, Instant::now())
}

fn choose(
    shots: &[Arc<Shot>],
    window: usize,
    seconds_ago: Option<f64>,
    now: Instant,
) -> Option<Arc<Shot>> {
    let age = |shot: &Arc<Shot>| now.saturating_duration_since(shot.at).as_secs_f64();
    let matching: Vec<&Arc<Shot>> = shots.iter().filter(|shot| shot.window == window).collect();
    match seconds_ago {
        Some(seconds) => {
            let wanted = seconds.clamp(0.0, MAX_SECONDS_AGO);
            matching
                .into_iter()
                .filter(|shot| age(shot) >= wanted)
                .min_by(|left, right| age(left).total_cmp(&age(right)))
                .cloned()
        }
        None => matching
            .into_iter()
            .filter(|shot| age(shot) <= FRESH.as_secs_f64())
            .max_by(|left, right| left.seq.cmp(&right.seq))
            .cloned(),
    }
}

fn fold(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn tokens(text: &str) -> Vec<String> {
    fold(text)
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect()
}

fn prefers_text(question: &str) -> bool {
    const CUES: &[&str] = &[
        "read", "reads", "text", "texto", "say", "says", "diz", "diga", "written", "escreve",
        "escreveu", "message", "mensagem", "error", "erro", "title", "titulo", "título", "word",
        "words", "palavra", "palavras", "ler", "leia", "caption", "legenda",
    ];
    tokens(question)
        .iter()
        .any(|token| CUES.contains(&token.as_str()))
}

fn looks_visual(question: &str) -> bool {
    const CUES: &[&str] = &[
        "colour",
        "color",
        "cor",
        "cores",
        "image",
        "imagem",
        "picture",
        "foto",
        "icon",
        "ícone",
        "icone",
        "look",
        "looks",
        "draw",
        "drawing",
        "desenho",
        "desenhar",
        "desenha",
        "video",
        "vídeo",
        "red",
        "blue",
        "green",
        "vermelho",
        "azul",
        "verde",
        "dark",
        "light",
        "bright",
        "shape",
        "forma",
        "chart",
        "gráfico",
        "grafico",
        "photo",
        "canvas",
        "tela",
        "layout",
        "position",
        "positions",
        "posição",
        "posicao",
        "coordinates",
        "coordenadas",
        "circle",
        "círculo",
        "circulo",
        "quadrado",
        "square",
        "line",
        "linha",
        "selected",
        "selecionado",
    ];
    tokens(question)
        .iter()
        .any(|token| CUES.contains(&token.as_str()))
}

fn uia_question(question: &str) -> bool {
    if looks_visual(question) {
        return false;
    }
    let folded = fold(question);
    const CUES: &[&str] = &[
        "where is",
        "where are",
        "where's",
        "where can",
        "onde está",
        "onde esta",
        "onde fica",
        "onde encontro",
        "what should i click",
        "o que devo clicar",
        "which button",
        "qual botão",
        "qual botao",
        "click",
        "clicar",
        "clique",
        "find the button",
        "encontrar o botão",
        "encontrar o botao",
    ];
    CUES.iter().any(|cue| folded.contains(cue))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eyes::ring::Source;

    fn shot(seq: u64, window: usize, at: Instant) -> Arc<Shot> {
        Arc::new(Shot {
            seq,
            at,
            source: Source::Dxgi,
            window,
            width: 100,
            height: 100,
            hash: 0,
            dirty: Vec::new(),
            crops: Vec::new(),
            full: Arc::new(Vec::new()),
        })
    }

    #[test]
    fn the_router_prefers_uia_for_control_questions_and_skips_visual_ones() {
        assert!(uia_question("Where is the Save button?"));
        assert!(uia_question("o que devo clicar aqui"));
        assert!(uia_question("where's the menu"));
        assert!(!uia_question("what colour is the button?"));
        assert!(!uia_question("what does the error say?"));
        assert!(!uia_question("describe this screen"));
    }

    #[test]
    fn the_router_reads_text_questions_and_sends_images_to_vision() {
        assert!(prefers_text("read the error message"));
        assert!(prefers_text("o que diz o texto?"));
        assert!(prefers_text("what is the title?"));
        assert!(!prefers_text("what colour is the button?"));
        assert!(!prefers_text("describe the picture"));
    }

    #[test]
    fn the_ring_picks_the_newest_fresh_frame_of_the_window() {
        let now = Instant::now();
        let shots = vec![
            shot(
                1,
                10,
                now.checked_sub(Duration::from_secs(20)).expect("time"),
            ),
            shot(
                2,
                20,
                now.checked_sub(Duration::from_secs(2)).expect("time"),
            ),
            shot(
                3,
                10,
                now.checked_sub(Duration::from_secs(1)).expect("time"),
            ),
            shot(4, 20, now),
        ];
        let picked = choose(&shots, 10, None, now).expect("a shot");
        assert_eq!(picked.seq, 3);
        assert!(choose(&shots, 99, None, now).is_none());
        let stale = vec![shot(
            5,
            10,
            now.checked_sub(Duration::from_secs(30)).expect("time"),
        )];
        assert!(choose(&stale, 10, None, now).is_none());
    }

    #[test]
    fn seconds_ago_returns_the_frame_from_before_that_moment() {
        let now = Instant::now();
        let shots = vec![
            shot(
                1,
                10,
                now.checked_sub(Duration::from_secs(4)).expect("time"),
            ),
            shot(
                2,
                10,
                now.checked_sub(Duration::from_secs(2)).expect("time"),
            ),
            shot(
                3,
                10,
                now.checked_sub(Duration::from_millis(200)).expect("time"),
            ),
        ];
        let picked = choose(&shots, 10, Some(3.0), now).expect("a shot");
        assert_eq!(picked.seq, 1);
        let picked = choose(&shots, 10, Some(0.5), now).expect("a shot");
        assert_eq!(picked.seq, 2);
        assert!(choose(&shots, 10, Some(20.0), now).is_none());
    }

    #[test]
    fn ocr_lines_match_whole_words_and_pick_the_closest_label() {
        let lines = vec![
            vision::OcrLine {
                text: "Save as PDF".to_string(),
                x: 10,
                y: 20,
                width: 100,
                height: 20,
            },
            vision::OcrLine {
                text: "Save".to_string(),
                x: 200,
                y: 20,
                width: 60,
                height: 20,
            },
            vision::OcrLine {
                text: "Save file".to_string(),
                x: 300,
                y: 40,
                width: 80,
                height: 20,
            },
        ];
        let rect = find_ocr_rect(&lines, "save").expect("a match");
        assert_eq!((rect.x, rect.y), (200, 20));
        assert!(find_ocr_rect(&lines, "delete").is_none());
        assert!(find_ocr_rect(&lines, "sav").is_none());
        assert!(find_ocr_rect(&lines, "save pdf").is_some());
        assert!(find_ocr_rect(&[], "save").is_none());
    }

    #[test]
    fn near_identical_frames_reuse_cached_ocr_lines() {
        let capture = Capture {
            origin_x: 0,
            origin_y: 0,
            full_width: 100,
            full_height: 80,
            width: 100,
            height: 80,
            jpeg: Vec::new(),
        };
        let entry = OcrCache {
            window: 5,
            hash: 0b1010_1010,
            origin_x: 0,
            origin_y: 0,
            width: 100,
            height: 80,
            lines: vec![vision::OcrLine {
                text: "Export complete".to_string(),
                x: 1,
                y: 2,
                width: 30,
                height: 10,
            }],
        };
        assert!(cache_hit(&entry, 5, 0b1010_1010, &capture));
        assert!(cache_hit(&entry, 5, 0b1010_1000, &capture));
        assert!(!cache_hit(&entry, 5, 0b1010_0001, &capture));
        assert!(!cache_hit(&entry, 6, 0b1010_1010, &capture));
        let moved = Capture {
            origin_x: 3,
            origin_y: 0,
            full_width: 100,
            full_height: 80,
            width: 100,
            height: 80,
            jpeg: Vec::new(),
        };
        assert!(!cache_hit(&entry, 5, 0b1010_1010, &moved));
    }
}
