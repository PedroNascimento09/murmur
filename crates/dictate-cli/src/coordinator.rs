// SPDX-License-Identifier: AGPL-3.0-only
use std::collections::hash_map::DefaultHasher;
use std::collections::VecDeque;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::reflex::Key;
use crate::serve::events::{AgentEvent, EventSender};
use crate::writer::{Call, Context, Hooks, Outcome, RunState, Turn};

const REPLY_TIMEOUT: Duration = Duration::from_millis(4000);
const INTERRUPT_DEADLINE: Duration = Duration::from_millis(700);
const INTERRUPT_POLL: Duration = Duration::from_millis(20);
const WATCH_SETTLE: Duration = Duration::from_millis(450);
const ACTION_QUIET: Duration = Duration::from_secs(30);
const WATCH_POLL: Duration = Duration::from_millis(450);
const SPEECH_LIMIT: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Phase {
    Idle = 0,
    Generating = 1,
    Acting = 2,
    Paused = 3,
    Stopped = 4,
    Completed = 5,
}

impl Phase {
    fn from_u8(value: u8) -> Self {
        match value {
            1 => Phase::Generating,
            2 => Phase::Acting,
            3 => Phase::Paused,
            4 => Phase::Stopped,
            5 => Phase::Completed,
            _ => Phase::Idle,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Phase::Idle => "idle",
            Phase::Generating => "generating",
            Phase::Acting => "acting",
            Phase::Paused => "paused",
            Phase::Stopped => "stopped",
            Phase::Completed => "completed",
        }
    }
}

#[derive(Clone)]
struct SpeechSnapshot {
    kind: String,
    text: String,
    at_ms: u64,
}

struct Control {
    cut: AtomicBool,
    busy: AtomicBool,
    paused: AtomicBool,
    stopped: AtomicBool,
    phase: AtomicU8,
    gate: Mutex<()>,
    turn: Mutex<Option<Arc<AtomicBool>>>,
    speech: Mutex<Option<SpeechSnapshot>>,
}

impl Control {
    fn new() -> Self {
        Self {
            cut: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            phase: AtomicU8::new(Phase::Idle as u8),
            gate: Mutex::new(()),
            turn: Mutex::new(None),
            speech: Mutex::new(None),
        }
    }

    fn cut(&self) {
        self.cut.store(true, Ordering::SeqCst);
    }

    fn clear_cut(&self) {
        self.cut.store(false, Ordering::SeqCst);
    }

    fn cancelled(&self) -> bool {
        self.cut.load(Ordering::SeqCst)
    }

    fn begin_turn(&self, keep: Arc<AtomicBool>) {
        self.clear_cut();
        if let Ok(mut slot) = self.turn.lock() {
            *slot = Some(keep);
        }
    }

    fn end_turn(&self) {
        self.clear_cut();
        if let Ok(mut slot) = self.turn.lock() {
            *slot = None;
        }
    }

    fn keep_going(&self) -> bool {
        if self.cancelled() {
            return false;
        }
        match self.turn.lock() {
            Ok(slot) => slot
                .as_ref()
                .map(|keep| keep.load(Ordering::Relaxed))
                .unwrap_or(true),
            Err(_) => true,
        }
    }

    fn set_phase(&self, phase: Phase) {
        self.phase.store(phase as u8, Ordering::Relaxed);
    }

    fn phase_name(&self) -> &'static str {
        Phase::from_u8(self.phase.load(Ordering::Relaxed)).name()
    }

    fn set_speech(&self, kind: &str, text: &str, at_ms: u64) {
        let text: String = text.trim().chars().take(SPEECH_LIMIT).collect();
        if let Ok(mut slot) = self.speech.lock() {
            *slot = Some(SpeechSnapshot {
                kind: kind.to_string(),
                text,
                at_ms,
            });
        }
    }

    fn speech_json(&self) -> Option<serde_json::Value> {
        let snapshot = self.speech.lock().ok()?.clone()?;
        Some(serde_json::json!({
            "kind": snapshot.kind,
            "text": snapshot.text,
            "at_ms": snapshot.at_ms,
        }))
    }
}

pub(crate) struct StartTurn {
    pub(crate) text: String,
    pub(crate) app: String,
    pub(crate) window: Option<usize>,
    pub(crate) events: EventSender,
    pub(crate) keep: Arc<AtomicBool>,
}

pub(crate) struct RuleResult {
    pub(crate) has_task: bool,
    pub(crate) added: bool,
    pub(crate) interrupted: bool,
}

pub(crate) struct Status {
    pub(crate) busy: bool,
    pub(crate) paused: bool,
    pub(crate) stopped: bool,
    pub(crate) phase: &'static str,
    pub(crate) detail: Option<String>,
    pub(crate) speech: Option<serde_json::Value>,
}

static STEP: Mutex<Option<String>> = Mutex::new(None);
static ACTIVE_EVENTS: Mutex<Option<EventSender>> = Mutex::new(None);

pub(crate) fn annotate(scene: serde_json::Value) {
    if let Ok(slot) = ACTIVE_EVENTS.lock() {
        if let Some(sender) = slot.as_ref() {
            let _ = sender.send(AgentEvent::Annotation(scene));
        }
    }
}

#[derive(Clone, Copy)]
enum UserInput {
    Pause,
    Stop,
    Resume,
}

struct UserInputEvent {
    input: UserInput,
    reply: SyncSender<UserReply>,
}

enum UserReply {
    Ack,
    Resume(Option<bool>),
}

enum SpeechEvent {
    Caption {
        state: String,
        text: String,
        at_ms: u64,
    },
    Command(String),
    Rule {
        text: String,
        reply: SyncSender<RuleResult>,
    },
}

enum InputEvent {
    Speech(SpeechEvent),
    UserInput(UserInputEvent),
}

enum Command {
    Start(StartTurn),
    Input(InputEvent),
    Clear,
    Confirm(SyncSender<Result<String, String>>),
    Decline(SyncSender<String>),
    Clicked,
}

type Probe = Arc<dyn Fn(Option<usize>) -> Option<String> + Send + Sync>;
type HandJob = Box<dyn FnOnce(&Control) + Send>;

#[derive(Clone)]
struct Hands {
    tx: Sender<HandJob>,
}

impl Hands {
    fn spawn(control: Arc<Control>) -> Self {
        let (tx, rx) = mpsc::channel::<HandJob>();
        let _ = std::thread::Builder::new()
            .name("murmur-hands".to_string())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    if control.cancelled() {
                        drop(job);
                        while rx.try_recv().is_ok() {}
                        continue;
                    }
                    job(&control);
                }
            });
        Self { tx }
    }

    fn wait<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Control, Sender<T>) + Send + 'static,
    ) -> Option<T> {
        let (tx, rx) = mpsc::channel();
        if self
            .tx
            .send(Box::new(move |control| job(control, tx)))
            .is_err()
        {
            return None;
        }
        rx.recv().ok()
    }

    fn tool(&self, call: &Call, state: &mut RunState) -> Outcome {
        let call = call.clone();
        let mut working = RunState::new(state.window, &state.request);
        let result = self.wait(move |control, reply| {
            let keep = || control.keep_going();
            let outcome = call.execute(&mut working, &keep);
            let _ = reply.send((outcome, working.window));
        });
        match result {
            Some((outcome, window)) => {
                state.window = window;
                outcome
            }
            None => Outcome::Failed("Stopped.".to_string()),
        }
    }

    fn reflex_key(&self, window: usize, key: Key) -> Result<String, String> {
        self.wait(move |_, reply| {
            let _ = reply.send(crate::screen::reflex_key(window, key));
        })
        .unwrap_or_else(|| Err("The key was not sent.".to_string()))
    }

    fn undo_task(&self) -> Result<String, String> {
        self.wait(|control, reply| {
            let _ = reply.send(crate::task_undo::undo_last(&|| control.keep_going()));
        })
        .unwrap_or_else(|| Err("The task undo was not run.".to_string()))
    }

    fn confirm(&self) -> Result<String, String> {
        self.wait(|control, reply| {
            let answer = if crate::desktop::pending() {
                crate::desktop::confirm_open()
            } else if crate::pc::pending() {
                crate::pc::confirm_pending(&|| control.keep_going())
            } else {
                crate::screen::confirm()
            };
            let _ = reply.send(answer);
        })
        .unwrap_or_else(|| Err("The confirmation was not handled.".to_string()))
    }

    fn decline(&self) -> String {
        self.wait(|_, reply| {
            let text = if crate::desktop::pending() {
                crate::desktop::decline_open().unwrap_or_default()
            } else if crate::pc::pending() {
                crate::pc::decline_pending().unwrap_or_default()
            } else {
                crate::screen::decline()
            };
            let _ = reply.send(text);
        })
        .unwrap_or_default()
    }
}

trait Backend: Send {
    fn context(
        &mut self,
        resuming: bool,
        app: &str,
        window: Option<usize>,
        request: &str,
    ) -> Context;
    fn chat(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String>;
    fn chat_json(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String>;
    /// Takes `&self` so a tool can run from the model's emit callback while
    /// the reply is still streaming.
    fn execute(&self, call: &Call, state: &mut RunState, keep: &dyn Fn() -> bool) -> Outcome;
    fn confirm(&mut self) -> Result<String, String>;
    fn decline(&mut self) -> String;
}

struct LiveBackend {
    hands: Hands,
}

impl Backend for LiveBackend {
    fn context(
        &mut self,
        resuming: bool,
        app: &str,
        window: Option<usize>,
        request: &str,
    ) -> Context {
        let started = Instant::now();
        let context = if resuming {
            crate::writer::collect_resume(app.to_string(), request)
        } else {
            crate::writer::collect(app.to_string(), window, request)
        };
        crate::perf::record("context_ms", started.elapsed().as_millis() as u64);
        context
    }

    fn chat(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        crate::writer::provider::chat(system, turns, keep, emit)
    }

    fn chat_json(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        crate::writer::provider::chat_json(system, turns, keep, emit)
    }

    fn execute(&self, call: &Call, state: &mut RunState, _keep: &dyn Fn() -> bool) -> Outcome {
        self.hands.tool(call, state)
    }

    fn confirm(&mut self) -> Result<String, String> {
        self.hands.confirm()
    }

    fn decline(&mut self) -> String {
        self.hands.decline()
    }
}

struct WatchState {
    target: Option<usize>,
    hold: bool,
    silent_until: Option<Instant>,
    baseline_next: bool,
    last: Option<Option<String>>,
    stopped: bool,
}

struct WatchShared {
    state: Mutex<WatchState>,
}

impl WatchShared {
    fn hold(&self) {
        if let Ok(mut state) = self.state.lock() {
            if !state.stopped {
                state.hold = true;
            }
        }
    }

    fn release(&self, delay: Duration) {
        if let Ok(mut state) = self.state.lock() {
            if !state.stopped {
                state.hold = false;
                state.silent_until = Some(Instant::now() + delay);
                state.baseline_next = true;
            }
        }
    }

    fn retarget(&self, window: Option<usize>) {
        if let Ok(mut state) = self.state.lock() {
            if state.target != window {
                state.target = window;
                state.last = None;
                state.baseline_next = false;
            }
        }
    }
}

static ACTIVE_WATCH: Mutex<Option<Arc<WatchShared>>> = Mutex::new(None);

struct WatchHold {
    shared: Option<Arc<WatchShared>>,
}

impl Drop for WatchHold {
    fn drop(&mut self) {
        if let Some(shared) = &self.shared {
            shared.release(WATCH_SETTLE);
        }
    }
}

fn hold_active_watch() -> WatchHold {
    let shared = ACTIVE_WATCH
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().cloned());
    if let Some(shared) = &shared {
        shared.hold();
    }
    WatchHold { shared }
}

struct Watcher {
    shared: Arc<WatchShared>,
    stop: Option<SyncSender<()>>,
}

impl Watcher {
    fn start(
        probe: Probe,
        control: Arc<Control>,
        poll: Duration,
        window: Option<usize>,
    ) -> (Self, Receiver<()>) {
        let shared = Arc::new(WatchShared {
            state: Mutex::new(WatchState {
                target: window,
                hold: false,
                silent_until: None,
                baseline_next: false,
                last: None,
                stopped: false,
            }),
        });
        let thread_shared = Arc::clone(&shared);
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        let (watch_tx, watch_rx) = mpsc::channel::<()>();
        let _ = std::thread::Builder::new()
            .name("murmur-uia-watcher".to_string())
            .spawn(move || watch_loop(thread_shared, stop_rx, probe, control, watch_tx, poll));
        if let Ok(mut slot) = ACTIVE_WATCH.lock() {
            *slot = Some(Arc::clone(&shared));
        }
        (
            Self {
                shared,
                stop: Some(stop_tx),
            },
            watch_rx,
        )
    }

    fn hold(&self) {
        self.shared.hold();
    }

    fn suppress(&self) {
        self.shared.release(WATCH_SETTLE);

        if let Ok(mut slot) = OBSERVER.lock() {
            if let Some(policy) = slot.as_mut() {
                policy.silence_for(ACTION_QUIET);
            }
        }
    }

    fn retarget(&self, window: Option<usize>) {
        self.shared.retarget(window);
    }

    fn stop(&mut self) {
        if let Ok(mut state) = self.shared.state.lock() {
            state.stopped = true;
            state.target = None;
        }
        if let Some(stop) = self.stop.take() {
            let _ = stop.try_send(());
        }
        if let Ok(mut slot) = ACTIVE_WATCH.lock() {
            if slot
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, &self.shared))
            {
                *slot = None;
            }
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop();
    }
}

fn watch_loop(
    shared: Arc<WatchShared>,
    stop: Receiver<()>,
    probe: Probe,
    control: Arc<Control>,
    watch_tx: Sender<()>,
    poll: Duration,
) {
    loop {
        let (target, stopped) = match shared.state.lock() {
            Ok(state) => (state.target, state.stopped),
            Err(_) => break,
        };
        if stopped {
            break;
        }
        if let Some(window) = target {
            let ready = match shared.state.lock() {
                Ok(state) => {
                    !state.hold
                        && state
                            .silent_until
                            .is_none_or(|until| Instant::now() >= until)
                }
                Err(_) => break,
            };
            if ready {
                let fingerprint = probe(Some(window));
                let mut state = match shared.state.lock() {
                    Ok(state) => state,
                    Err(_) => break,
                };
                if state.stopped
                    || state.hold
                    || state
                        .silent_until
                        .is_some_and(|until| Instant::now() < until)
                    || state.target != Some(window)
                {
                    // The target changed while the probe was running.
                } else if state.baseline_next {
                    state.last = Some(fingerprint);
                    state.baseline_next = false;
                    state.silent_until = None;
                } else {
                    match &state.last {
                        None => state.last = Some(fingerprint),
                        Some(old) if old != &fingerprint => {
                            state.last = Some(fingerprint);
                            drop(state);
                            if watch_tx.send(()).is_ok() {
                                control.cut();
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        match stop.recv_timeout(poll) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

static OBSERVER: Mutex<Option<crate::eyes::Policy>> = Mutex::new(None);

pub(crate) fn observe() {
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("murmur-observer".to_string())
            .spawn(|| {
                let signals = crate::eyes::subscribe();
                if let Ok(mut slot) = OBSERVER.lock() {
                    *slot = Some(crate::eyes::Policy::new());
                }
                while let Ok(signal) = signals.recv() {
                    let crate::eyes::Signal::Uia(mut event) = signal else {
                        continue;
                    };
                    if event.kind == crate::eyes::UiaKind::WindowOpened
                        && event.window != 0
                        && crate::screen::foreground() == Some(event.window)
                    {
                        if let Ok(screen) = crate::screen::read(event.window) {
                            let mut detail = String::new();
                            for control in screen.controls.iter().take(20) {
                                detail.push(' ');
                                detail.push_str(&control.name);
                            }
                            event.detail = detail.trim().chars().take(400).collect();
                        }
                    }
                    let now = Instant::now();
                    let offer = {
                        let Ok(mut slot) = OBSERVER.lock() else {
                            continue;
                        };
                        let Some(policy) = slot.as_mut() else {
                            continue;
                        };
                        policy.observe(
                            &event,
                            now,
                            busy(),
                            crate::screen::allowed(),
                            crate::screen::input_idle_ms(),
                        )
                    };
                    if let Some(offer) = offer {
                        crate::eyes::set_tip(offer);
                    }
                }
            });
    });
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn task_state_json() -> serde_json::Value {
    crate::task::current()
        .map(|state| serde_json::to_value(state).unwrap_or(serde_json::Value::Null))
        .unwrap_or(serde_json::Value::Null)
}

struct SessionHooks {
    sender: EventSender,
}

impl SessionHooks {
    fn send_state(&self) {
        let state = task_state_json();
        if !state.is_null() {
            let _ = self.sender.send(AgentEvent::State(state));
        }
    }
}

impl Hooks for SessionHooks {
    fn token(&mut self, token: &str) {
        let _ = self.sender.send(AgentEvent::Token(token.to_string()));
    }

    fn step(&mut self, step: &str) {
        let short: String = step.trim().chars().take(80).collect();
        if let Ok(mut slot) = STEP.lock() {
            *slot = (!short.is_empty()).then_some(short);
        }
        let _ = self.sender.send(AgentEvent::Step(step.to_string()));
    }

    fn plan(&mut self, steps: &[String]) {
        crate::task::update(|state| {
            state.plan(steps);
        });
        self.send_state();
    }

    fn action(&mut self, target: &str, action: &str, result: &str, ok: bool) {
        crate::activity::record(action, target, result, ok);
        crate::task::update(|state| {
            if state.is_active() {
                state.log_action(target, action, result, ok);
            }
        });
        self.send_state();
    }

    fn annotation(&mut self, scene: serde_json::Value) {
        let _ = self.sender.send(AgentEvent::Annotation(scene));
    }

    fn clear_annotations(&mut self) {
        let _ = self.sender.send(AgentEvent::ClearAnnotations);
    }
}

struct Coordinator {
    control: Arc<Control>,
    backend: Box<dyn Backend>,
    probe: Probe,
    poll: Duration,
    deferred: VecDeque<Command>,
}

#[path = "coordinator_run.rs"]
mod run;

#[path = "coordinator_globals.rs"]
mod globals;
pub(crate) use globals::*;

fn screen_fingerprint(target: Option<usize>) -> Option<String> {
    let window = target?;
    if !crate::screen::window_open(window) {
        return Some(format!("closed:{window}"));
    }
    let mut hasher = DefaultHasher::new();
    window.hash(&mut hasher);
    let foreground = crate::screen::foreground().unwrap_or(0);
    if !crate::screen::own_window(foreground) {
        foreground.hash(&mut hasher);
    }
    Some(format!("open:{:016x}", hasher.finish()))
}

#[cfg(test)]
mod tests;
