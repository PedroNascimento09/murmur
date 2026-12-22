// SPDX-License-Identifier: AGPL-3.0-only
//! Light detector that runs on live speech captions before endpointing.
//! It only prepares things: local caches, the writer's KV prefix, a cached
//! screen read and one OCR pass. It never clicks, types or sends anything.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const GAP: Duration = Duration::from_millis(900);
const WARM_GAP: Duration = Duration::from_secs(20);
const MAX_CHARS: usize = 240;

const OPEN_VERBS: &[&str] = &[
    "abre", "abrir", "abre o", "open", "launch", "inicia", "iniciar", "start", "executa",
];

const SCREEN_CUES: &[&str] = &[
    "onde está",
    "onde esta",
    "onde fica",
    "where is",
    "where are",
    "where's",
    "circula",
    "circle",
    "destaca",
    "highlight",
    "aponta",
    "point to",
    "anota",
    "annotate",
    "what is on the screen",
    "o que está no ecrã",
    "o que esta no ecra",
    "o que está na tela",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    PrepareApp,
    LookAtScreen,
}

static LAST: Mutex<Option<(Instant, Intent, String)>> = Mutex::new(None);
static LAST_REFLEX: Mutex<Option<(Instant, crate::reflex::Reflex)>> = Mutex::new(None);
static LAST_WARM: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_VISION_WARM: Mutex<Option<Instant>> = Mutex::new(None);
static WARMING: AtomicBool = AtomicBool::new(false);

pub fn classify(text: &str) -> Option<Intent> {
    let clean: String = text.chars().take(MAX_CHARS).collect();
    let lower = clean.to_lowercase();
    let flat: String = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.is_empty() {
        return None;
    }
    if SCREEN_CUES.iter().any(|cue| flat.contains(cue)) {
        return Some(Intent::LookAtScreen);
    }
    let words: Vec<String> = flat
        .split(|c: char| !c.is_alphanumeric() && c != ' ')
        .flat_map(str::split_whitespace)
        .map(str::to_string)
        .collect();
    let skip = usize::from(
        words
            .first()
            .is_some_and(|word| word == "please" || word == "murmur"),
    );
    let verb = words.get(skip).map(String::as_str)?;
    if !OPEN_VERBS.contains(&verb) {
        return None;
    }
    let app_named = words
        .iter()
        .skip(skip + 1)
        .take(6)
        .filter(|word| !is_generic(word))
        .any(|word| word.len() >= 3 && is_known_app(word));
    app_named.then_some(Intent::PrepareApp)
}

fn is_known_app(word: &str) -> bool {
    const EXTRA: &[&str] = &[
        "chrome", "edge", "firefox", "brave", "word", "excel", "vscode", "spotify", "discord",
        "terminal", "whatsapp", "telegram",
    ];
    EXTRA.contains(&word) || crate::desktop::names_app(word)
}

fn is_generic(word: &str) -> bool {
    const GENERIC: &[&str] = &[
        "the", "a", "an", "o", "os", "as", "um", "uma", "uns", "umas", "de", "do", "da", "dos",
        "das", "meu", "minha", "my", "this", "isso", "isto", "para", "for", "to", "por", "favor",
        "please", "com", "with", "que", "that", "e", "and",
    ];
    GENERIC.contains(&word)
}

fn fire(intent: Intent) {
    match intent {
        Intent::PrepareApp => {
            let config = crate::config::load();
            let local = crate::writer::provider::normalize(&config.writer_provider) == "local";
            if !local {
                return;
            }
            let _ = crate::desktop::list();
            let _ = crate::generate::warm_prefix(&crate::writer::warm_prompt());
        }
        Intent::LookAtScreen => {
            let Ok((window, _)) = crate::insert::foreground() else {
                return;
            };
            let _ = crate::screen::summary(window);
            if crate::screen::allowed() {
                crate::eyes::router::prewarm(window);
            }
        }
    }
}

fn admit(now: Instant, intent: Intent, text: &str) -> bool {
    let clean = crate::skills::normalize(text);
    if clean.is_empty() {
        return false;
    }
    let Ok(mut slot) = LAST.lock() else {
        return false;
    };
    if let Some((at, last_intent, last_text)) = slot.as_ref() {
        if now.saturating_duration_since(*at) < GAP {
            return false;
        }
        if *last_intent == intent && *last_text == clean {
            return false;
        }
    }
    *slot = Some((now, intent, clean));
    true
}

fn warm_writer() {
    if WARMING.load(Ordering::Acquire) {
        return;
    }
    let now = Instant::now();
    let Ok(slot) = LAST_WARM.lock() else {
        return;
    };
    if slot.is_some_and(|at| now.saturating_duration_since(at) < WARM_GAP) {
        return;
    }
    drop(slot);
    let config = crate::config::load();
    if !config.writer || crate::writer::provider::normalize(&config.writer_provider) != "local" {
        return;
    }
    if crate::generate::state()["loading"].as_bool() == Some(true) {
        return;
    }
    let Ok(mut slot) = LAST_WARM.lock() else {
        return;
    };
    *slot = Some(now);
    drop(slot);
    if WARMING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("writer-warm".to_string())
        .spawn(|| {
            let _ = crate::generate::warm_prefix(&crate::writer::warm_prompt());
            WARMING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        WARMING.store(false, Ordering::Release);
    }
}

/// In frontier mode the screen vision model loads while the person is still
/// speaking, so the first screen question does not wait for the load.
fn warm_frontier_vision() {
    let config = crate::config::load();
    if !config.skydive_mode || !config.writer_actions {
        return;
    }
    let now = Instant::now();
    let Ok(slot) = LAST_VISION_WARM.lock() else {
        return;
    };
    if slot.is_some_and(|at| now.saturating_duration_since(at) < WARM_GAP) {
        return;
    }
    drop(slot);
    if let Ok(mut slot) = LAST_VISION_WARM.lock() {
        *slot = Some(now);
    }
    crate::generate::vision::warm();
}

/// Full-duplex barge-in: a live partial that is exactly a stop/pause word
/// stops the running task at once, instead of waiting for endpointing.
fn barge_in(text: &str) {
    let Some(reflex) = crate::reflex::classify(text) else {
        return;
    };
    if !matches!(
        reflex,
        crate::reflex::Reflex::Pause | crate::reflex::Reflex::Stop
    ) {
        return;
    }
    let active = crate::task::current().is_some_and(|state| state.is_active());
    if !active {
        return;
    }
    let now = Instant::now();
    let Ok(mut slot) = LAST_REFLEX.lock() else {
        return;
    };
    if slot.is_some_and(|(at, last)| last == reflex && now.saturating_duration_since(at) < GAP) {
        return;
    }
    *slot = Some((now, reflex));
    drop(slot);
    crate::voice::stop();
    match reflex {
        crate::reflex::Reflex::Pause => crate::coordinator::pause(),
        _ => crate::coordinator::stop(),
    }
}

/// Called for every live caption piece. Cheap when there is no intent.
pub fn observe(text: &str) {
    if !text.trim().is_empty() {
        warm_writer();
        warm_frontier_vision();
        barge_in(text);
    }
    let Some(intent) = classify(text) else {
        return;
    };
    if !admit(Instant::now(), intent, text) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("early-intent".to_string())
        .spawn(move || fire(intent));
}

#[cfg(test)]
mod tests {
    use super::{admit, classify, Intent, GAP};
    use std::time::{Duration, Instant};

    #[test]
    fn opening_a_known_app_is_detected_early() {
        assert_eq!(classify("abre o bloco de notas"), Some(Intent::PrepareApp));
        assert_eq!(classify("Open Notepad please"), Some(Intent::PrepareApp));
        assert_eq!(classify("abre o chrome com isto"), Some(Intent::PrepareApp));
        assert_eq!(classify("preciso de um resumo"), None);
        assert_eq!(classify("open a new paragraph"), None);
    }

    #[test]
    fn screen_questions_are_detected_in_both_languages() {
        assert_eq!(
            classify("onde está o botão guardar"),
            Some(Intent::LookAtScreen)
        );
        assert_eq!(
            classify("Where is the Save button"),
            Some(Intent::LookAtScreen)
        );
        assert_eq!(classify("circula o botão OK"), Some(Intent::LookAtScreen));
        assert_eq!(classify("write a poem about the sea"), None);
    }

    #[test]
    fn the_same_partial_does_not_fire_twice_and_fast_changes_are_held() {
        let now = Instant::now();
        assert!(admit(now, Intent::LookAtScreen, "onde está"));
        assert!(!admit(
            now + Duration::from_millis(50),
            Intent::LookAtScreen,
            "onde está o"
        ));
        assert!(!admit(
            now + GAP + Duration::from_millis(10),
            Intent::LookAtScreen,
            "onde está"
        ));
        assert!(admit(
            now + GAP + Duration::from_millis(20),
            Intent::LookAtScreen,
            "onde está o botão"
        ));
        assert!(admit(
            now + GAP * 2 + Duration::from_millis(30),
            Intent::PrepareApp,
            "abre o notepad"
        ));
    }
}
