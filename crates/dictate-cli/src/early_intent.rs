// SPDX-License-Identifier: AGPL-3.0-only
//! Light detector that runs on live speech captions before endpointing.
//! It prepares local caches, the writer's KV prefix, a cached screen read
//! and one OCR pass, and it runs live barge-in for pause, stop, clear and
//! resume. It never clicks, types or sends anything.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeechKind {
    InstantCommand,
    VoiceOrder,
    Dictation,
}

impl SpeechKind {
    pub fn name(self) -> &'static str {
        match self {
            SpeechKind::InstantCommand => "instant_command",
            SpeechKind::VoiceOrder => "voice_order",
            SpeechKind::Dictation => "dictation",
        }
    }
}

/// Classifies one finished utterance without calling a model. This is the
/// local decision step: only instant commands and clear voice orders are
/// acted on, everything else is dictation and never touches the screen.
pub fn classify_speech(text: &str) -> SpeechKind {
    let category = classify(text);
    if category.is_some() {
        return SpeechKind::VoiceOrder;
    }
    if crate::reflex::classify(text).is_some() {
        return SpeechKind::InstantCommand;
    }
    SpeechKind::Dictation
}

static LAST: Mutex<Option<(Instant, Intent, String)>> = Mutex::new(None);
static LAST_REFLEX: Mutex<Option<(Instant, crate::reflex::Reflex)>> = Mutex::new(None);
static LAST_WARM: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_VISION_WARM: Mutex<Option<Instant>> = Mutex::new(None);
static WARMING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub window: usize,
    pub app: String,
    pub partials: u8,
}

static STAGED: Mutex<Option<Staged>> = Mutex::new(None);
static PARTIAL: Mutex<Option<(String, u8, Instant)>> = Mutex::new(None);

const NEGATIONS: &[&str] = &["nao", "not", "cancel", "para", "stop", "esquece"];

pub fn negates(text: &str) -> bool {
    let clean = crate::skills::normalize(text);
    clean
        .split_whitespace()
        .any(|word| NEGATIONS.contains(&word))
}

fn should_stage(partials: u8, elapsed: Duration) -> bool {
    partials >= 2 || elapsed >= Duration::from_millis(450)
}

pub fn take_staged() -> Option<Staged> {
    STAGED.lock().ok().and_then(|mut slot| slot.take())
}

pub fn clear_staged() {
    if let Ok(mut slot) = STAGED.lock() {
        *slot = None;
    }
    if let Ok(mut slot) = PARTIAL.lock() {
        *slot = None;
    }
}

fn app_word(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let words: Vec<String> = lower
        .split(|c: char| !c.is_alphanumeric() && c != ' ')
        .flat_map(str::split_whitespace)
        .map(str::to_string)
        .collect();
    words
        .iter()
        .find(|word| word.len() >= 3 && is_known_app(word))
        .cloned()
}

fn stage_focus(text: &str, partials: u8) {
    let Some(app) = app_word(text) else { return };
    let Ok(list) = crate::desktop::list() else {
        return;
    };
    let Ok(found) = crate::desktop::pick_window(&list, &app) else {
        return;
    };
    if found.handle == 0 {
        return;
    }
    if let Ok(mut slot) = STAGED.lock() {
        *slot = Some(Staged {
            window: found.handle,
            app: found.app.clone(),
            partials,
        });
    }
    if !crate::config::load().early_focus {
        return;
    }
    let _ = crate::insert::focus_window(found.handle);
}

fn track_partial(key: String, now: Instant) -> (u8, Duration) {
    let Ok(mut slot) = PARTIAL.lock() else {
        return (1, Duration::ZERO);
    };
    match slot.as_ref() {
        Some((last, count, first)) if *last == key => {
            let next = count.saturating_add(1);
            let elapsed = now.saturating_duration_since(*first);
            *slot = Some((key, next, *first));
            (next, elapsed)
        }
        _ => {
            *slot = Some((key, 1, now));
            if let Ok(mut staged) = STAGED.lock() {
                *staged = None;
            }
            (1, Duration::ZERO)
        }
    }
}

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
            let _ = crate::desktop::list();
            if local {
                let _ = crate::generate::warm_prefix(&crate::writer::warm_prompt());
            } else {
                crate::writer::provider::prewarm(&config);
            }
        }
        Intent::LookAtScreen => {
            crate::writer::provider::prewarm(&crate::config::load());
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
    if !config.skydive_mode
        || !config.writer_actions
        || !crate::writer::provider::screen_vision_allowed()
    {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BargeIn {
    Pause,
    Stop,
    Clear,
    Resume,
}

fn barge_action(reflex: &crate::reflex::Reflex) -> Option<BargeIn> {
    use crate::reflex::Reflex;
    match reflex {
        Reflex::Pause => Some(BargeIn::Pause),
        Reflex::Stop => Some(BargeIn::Stop),
        Reflex::Clear => Some(BargeIn::Clear),
        Reflex::Resume => Some(BargeIn::Resume),
        _ => None,
    }
}

/// Full-duplex barge-in: a live partial that is exactly a steering word
/// pauses, stops, clears or resumes at once, before endpointing.
fn barge_in(text: &str) {
    let Some(reflex) = crate::reflex::classify(text) else {
        return;
    };
    let Some(action) = barge_action(&reflex) else {
        return;
    };
    let current = crate::task::current();
    let active = current.as_ref().is_some_and(|state| state.is_active());
    let paused = current
        .as_ref()
        .is_some_and(|state| state.status == crate::task::Status::Paused);
    let wanted = match action {
        BargeIn::Clear => true,
        BargeIn::Resume => paused,
        BargeIn::Pause | BargeIn::Stop => active,
    };
    if !wanted {
        return;
    }
    let now = Instant::now();
    let Ok(mut slot) = LAST_REFLEX.lock() else {
        return;
    };
    if slot
        .as_ref()
        .is_some_and(|(at, last)| last == &reflex && now.saturating_duration_since(*at) < GAP)
    {
        return;
    }
    *slot = Some((now, reflex));
    drop(slot);
    match action {
        BargeIn::Pause => crate::coordinator::pause(),
        BargeIn::Stop => crate::coordinator::stop(),
        BargeIn::Clear => crate::coordinator::clear_annotations(),
        BargeIn::Resume => {
            let _ = crate::coordinator::resume();
        }
    }
}

fn warm_foreground() {
    if let Some(window) = crate::screen::foreground() {
        crate::screen::prefetch(window);
    }
}

const CALL_APPS: &[&str] = &[
    "zoom",
    "teams",
    "ms-teams",
    "skype",
    "discord",
    "slack",
    "webex",
    "goto",
    "meet",
    "bluejeans",
    "whereby",
    "signal",
    "telegram",
    "whatsapp",
];

/// True when a call or meeting app is the window in front, so another voice
/// could reach the microphone through the call.
pub fn in_call() -> bool {
    let Ok((window, _)) = crate::insert::foreground() else {
        return false;
    };
    let Some(app) = crate::insert::app_of_window(window) else {
        return false;
    };
    let name = app.to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    CALL_APPS
        .iter()
        .any(|call| name == *call || name.contains(call))
}

/// True when a voice order must not run now: call mute is on and a call app
/// is in front. Stop, pause, clear and rules always pass.
pub fn call_blocked() -> bool {
    crate::config::load().call_mute && in_call()
}

/// Called for every live caption piece. Cheap when there is no intent.
pub fn observe(text: &str) {
    if negates(text) {
        clear_staged();
        return;
    }
    if !text.trim().is_empty() {
        warm_writer();
        warm_foreground();
        warm_frontier_vision();
        barge_in(text);
    }
    let Some(intent) = classify(text) else {
        return;
    };
    let now = Instant::now();
    let key = format!("{intent:?}:{}", crate::skills::normalize(text));
    let (partials, elapsed) = track_partial(key, now);
    if intent == Intent::PrepareApp && should_stage(partials, elapsed) {
        stage_focus(text, partials);
    }
    if !admit(now, intent, text) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("early-intent".to_string())
        .spawn(move || fire(intent));
}

#[cfg(test)]
mod tests {
    use super::{admit, classify, classify_speech, Intent, SpeechKind, GAP};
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
    fn staging_waits_for_two_partials_or_450ms_and_drops_on_negation() {
        use super::{clear_staged, negates, should_stage, take_staged, track_partial};
        clear_staged();
        let start = Instant::now();
        let (one, at_one) = track_partial("app:notepad".to_string(), start);
        assert_eq!(one, 1);
        assert!(!should_stage(one, at_one));
        let (two, at_two) =
            track_partial("app:notepad".to_string(), start + Duration::from_millis(80));
        assert_eq!(two, 2);
        assert!(should_stage(two, at_two));
        let (three, at_three) = track_partial(
            "app:notepad".to_string(),
            start + Duration::from_millis(460),
        );
        assert_eq!(three, 3);
        assert!(should_stage(three, at_three));
        let (one_again, _) =
            track_partial("app:chrome".to_string(), start + Duration::from_millis(500));
        assert_eq!(one_again, 1);
        assert!(negates("nao abre o notepad"));
        assert!(negates("do not open chrome"));
        assert!(negates("cancel that"));
        assert!(negates("para"));
        assert!(!negates("abre o bloco de notas"));
        super::clear_staged();
        assert!(take_staged().is_none());
        clear_staged();
    }

    #[test]
    fn speech_is_dictation_unless_it_is_a_command_or_an_order() {
        assert_eq!(
            classify_speech("abre o bloco de notas"),
            SpeechKind::VoiceOrder
        );
        assert_eq!(
            classify_speech("where is the save button"),
            SpeechKind::VoiceOrder
        );
        assert_eq!(classify_speech("next tab"), SpeechKind::InstantCommand);
        assert_eq!(classify_speech("pause"), SpeechKind::InstantCommand);
        assert_eq!(
            classify_speech("write a poem about the sea"),
            SpeechKind::Dictation
        );
        assert_eq!(classify_speech("bom dia obrigado"), SpeechKind::Dictation);
    }

    #[test]
    fn live_partials_barge_in_for_pause_stop_clear_and_resume() {
        use super::{barge_action, BargeIn};
        use crate::reflex::{Key, Reflex};
        assert_eq!(barge_action(&Reflex::Pause), Some(BargeIn::Pause));
        assert_eq!(barge_action(&Reflex::Stop), Some(BargeIn::Stop));
        assert_eq!(barge_action(&Reflex::Clear), Some(BargeIn::Clear));
        assert_eq!(barge_action(&Reflex::Resume), Some(BargeIn::Resume));
        assert_eq!(barge_action(&Reflex::Key(Key::Left)), None);
        assert_eq!(barge_action(&Reflex::Type("hello".to_string())), None);
    }

    #[test]
    fn a_staged_action_is_taken_once() {
        use super::{clear_staged, take_staged, Staged};
        clear_staged();
        if let Ok(mut slot) = super::STAGED.lock() {
            *slot = Some(Staged {
                window: 42,
                app: "Notepad".to_string(),
                partials: 2,
            });
        }
        let taken = take_staged().expect("staged");
        assert_eq!(taken.window, 42);
        assert!(take_staged().is_none());
        clear_staged();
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
