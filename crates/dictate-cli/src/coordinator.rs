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

impl Coordinator {
    fn run(mut self, rx: Receiver<Command>) {
        loop {
            let command = match self.deferred.pop_front() {
                Some(command) => command,
                None => match rx.recv() {
                    Ok(command) => command,
                    Err(_) => break,
                },
            };
            match command {
                Command::Start(turn) => self.run_turn(turn, &rx),
                other => self.handle_idle(other),
            }
        }
    }

    fn record_speech(&self, kind: &str, text: &str, at_ms: u64) {
        self.control.set_speech(kind, text, at_ms);
    }

    fn end_active(&mut self, phase: Phase, paused: bool, stopped: bool) {
        self.control.paused.store(paused, Ordering::Relaxed);
        self.control.stopped.store(stopped, Ordering::Relaxed);
        self.control.set_phase(phase);
        self.control.end_turn();
        self.control.busy.store(false, Ordering::SeqCst);
    }

    fn resume_value(&self) -> Option<bool> {
        let task = crate::task::current()?;
        let wanted = crate::task::set_status(|state| state.resume());
        let running = wanted
            || (task.status == crate::task::Status::Running
                && !self.control.busy.load(Ordering::SeqCst)
                && task.is_active());
        if !running && task.status != crate::task::Status::Running {
            return Some(false);
        }
        self.control.paused.store(false, Ordering::Relaxed);
        self.control.stopped.store(false, Ordering::Relaxed);
        if wanted {
            self.control.set_phase(Phase::Idle);
        }
        Some(true)
    }

    fn pause_task(note: Option<&str>) -> serde_json::Value {
        crate::task::update(|state| {
            if state.is_active() {
                if let Some(note) = note {
                    state.set_checkpoint(note);
                }
                state.pause();
            }
        });
        task_state_json()
    }

    fn stop_task() -> serde_json::Value {
        crate::task::set_status(|state| state.stop_with("Stopped by you."));
        task_state_json()
    }

    fn handle_clicked(&self) {
        crate::task::update(|state| {
            if state.is_active() {
                state.log_action(
                    "annotation",
                    "target_clicked",
                    "Person clicked the highlighted target",
                    true,
                );
            }
        });
    }

    fn handle_clear(&self, events: Option<&EventSender>) {
        if let Some(events) = events {
            let _ = events.send(AgentEvent::ClearAnnotations);
        }
        crate::task::update(|state| {
            if state.is_active() {
                state.log_action(
                    "overlay",
                    "clear_annotations",
                    "Cleared the annotations",
                    true,
                );
            }
        });
    }

    fn handle_idle(&mut self, command: Command) {
        match command {
            Command::Start(_) => {}
            Command::Input(event) => {
                self.handle_idle_input(event);
                self.control.clear_cut();
            }
            Command::Clear => self.handle_clear(None),
            Command::Clicked => self.handle_clicked(),
            Command::Confirm(reply) => {
                self.control.clear_cut();
                let confirmed = self.backend.confirm();
                if let Ok(done) = &confirmed {
                    let active = crate::task::current().is_some_and(|state| state.is_active());
                    if active {
                        let mut more = false;
                        crate::task::update(|state| {
                            state.log_action("confirmation", "confirm", done, true);
                            more = state.pending_steps() > 0;
                            if more {
                                state.set_checkpoint("Confirmed. Continue the remaining steps.");
                            } else {
                                state.complete();
                            }
                        });
                        self.end_active(
                            if more {
                                Phase::Paused
                            } else {
                                Phase::Completed
                            },
                            more,
                            false,
                        );
                    }
                } else if let Err(error) = &confirmed {
                    let active = crate::task::current().is_some_and(|state| state.is_active());
                    if active {
                        crate::task::update(|state| {
                            state.log_action("confirmation", "confirm", error, false);
                            state.stop_with(&format!("Stopped: {error}"));
                        });
                        self.end_active(Phase::Stopped, false, true);
                    }
                }
                let _ = reply.send(confirmed);
            }
            Command::Decline(reply) => {
                self.control.clear_cut();
                let text = self.backend.decline();
                let active = crate::task::current().is_some_and(|state| state.is_active());
                if active {
                    crate::task::update(|state| {
                        state.log_action("confirmation", "decline", &text, false);
                        state.stop_with(&format!("Declined. {text}"));
                    });
                    self.end_active(Phase::Stopped, false, true);
                }
                let _ = reply.send(text);
            }
        }
    }

    fn handle_idle_input(&mut self, event: InputEvent) {
        match event {
            InputEvent::Speech(SpeechEvent::Caption { state, text, at_ms }) => {
                let kind = if state.trim().is_empty() {
                    "caption"
                } else {
                    state.trim()
                };
                self.record_speech(kind, &text, at_ms);
            }
            InputEvent::Speech(SpeechEvent::Command(action)) => {
                self.record_speech("command", &action, now_ms());
            }
            InputEvent::Speech(SpeechEvent::Rule { text, reply }) => {
                let has_task = crate::task::current().is_some();
                let added = if has_task {
                    crate::task::update(|state| state.add_rule(&text)).unwrap_or(false)
                } else {
                    false
                };
                if has_task {
                    self.record_speech("rule", &text, now_ms());
                }
                let _ = reply.send(RuleResult {
                    has_task,
                    added,
                    interrupted: false,
                });
            }
            InputEvent::UserInput(UserInputEvent { input, reply }) => match input {
                UserInput::Pause => {
                    let changed = crate::task::set_status(|state| state.pause());
                    if changed {
                        self.control.paused.store(true, Ordering::Relaxed);
                        self.control.stopped.store(false, Ordering::Relaxed);
                        self.control.set_phase(Phase::Paused);
                    }
                    let _ = reply.send(UserReply::Ack);
                }
                UserInput::Stop => {
                    let changed =
                        crate::task::set_status(|state| state.stop_with("Stopped by you."));
                    if changed {
                        self.control.paused.store(false, Ordering::Relaxed);
                        self.control.stopped.store(true, Ordering::Relaxed);
                        self.control.set_phase(Phase::Stopped);
                    }
                    let _ = reply.send(UserReply::Ack);
                }
                UserInput::Resume => {
                    let answer = self.resume_value();
                    let _ = reply.send(UserReply::Resume(answer));
                }
            },
        }
    }

    fn handle_active_command(&mut self, command: Command, events: &EventSender) -> bool {
        match command {
            Command::Input(InputEvent::Speech(SpeechEvent::Caption { state, text, at_ms })) => {
                let kind = if state.trim().is_empty() {
                    "caption"
                } else {
                    state.trim()
                };
                self.record_speech(kind, &text, at_ms);
                false
            }
            Command::Input(InputEvent::Speech(SpeechEvent::Command(action))) => {
                self.record_speech("command", &action, now_ms());
                false
            }
            Command::Input(InputEvent::Speech(SpeechEvent::Rule { text, reply })) => {
                let has_task = crate::task::current().is_some();
                let (added, interrupted) = if has_task {
                    crate::task::update(|state| {
                        let added = state.add_rule(&text);
                        let was_running = state.status == crate::task::Status::Running;
                        if was_running {
                            state.set_checkpoint("Paused for a new rule.");
                            let _ = state.pause();
                        }
                        (added, was_running)
                    })
                    .unwrap_or((false, false))
                } else {
                    (false, false)
                };
                if has_task {
                    self.record_speech("rule", &text, now_ms());
                }
                self.end_active(Phase::Paused, true, false);
                let _ = events.send(AgentEvent::Paused(task_state_json()));
                let _ = reply.send(RuleResult {
                    has_task,
                    added,
                    interrupted,
                });
                true
            }
            Command::Input(InputEvent::UserInput(UserInputEvent { input, reply })) => match input {
                UserInput::Pause => {
                    let state = Self::pause_task(None);
                    self.end_active(Phase::Paused, true, false);
                    let _ = events.send(AgentEvent::Paused(state));
                    let _ = reply.send(UserReply::Ack);
                    true
                }
                UserInput::Stop => {
                    let state = Self::stop_task();
                    self.end_active(Phase::Stopped, false, true);
                    let _ = events.send(AgentEvent::Stopped(state));
                    let _ = reply.send(UserReply::Ack);
                    true
                }
                UserInput::Resume => {
                    let answer = self.resume_value();
                    let _ = reply.send(UserReply::Resume(answer));
                    false
                }
            },
            Command::Clear => {
                self.handle_clear(Some(events));
                false
            }
            Command::Clicked => {
                self.handle_clicked();
                false
            }
            Command::Confirm(reply) => {
                self.deferred.push_back(Command::Confirm(reply));
                false
            }
            Command::Decline(reply) => {
                self.deferred.push_back(Command::Decline(reply));
                false
            }
            Command::Start(turn) => {
                self.deferred.push_back(Command::Start(turn));
                false
            }
        }
    }

    fn finish_screen_change(&mut self, events: &EventSender) {
        let state = Self::pause_task(Some("The window changed. Check it before continuing."));
        self.end_active(Phase::Paused, true, false);
        let _ = events.send(AgentEvent::Paused(state));
    }

    fn finish_fallback(&mut self, events: &EventSender) {
        let state = Self::pause_task(None);
        self.end_active(Phase::Paused, true, false);
        let _ = events.send(AgentEvent::Paused(state));
    }

    fn finish_interrupted(
        &mut self,
        events: &EventSender,
        watch: &Receiver<()>,
        rx: &Receiver<Command>,
    ) {
        let deadline = Instant::now() + INTERRUPT_DEADLINE;
        loop {
            if watch.try_recv().is_ok() {
                self.finish_screen_change(events);
                return;
            }
            match rx.try_recv() {
                Ok(command) => {
                    if self.handle_active_command(command, events) {
                        return;
                    }
                }
                Err(TryRecvError::Empty) => {
                    let now = Instant::now();
                    if now >= deadline {
                        self.finish_fallback(events);
                        return;
                    }
                    let wait = (deadline - now).min(INTERRUPT_POLL);
                    match rx.recv_timeout(wait) {
                        Ok(command) => {
                            if self.handle_active_command(command, events) {
                                return;
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => {
                            self.finish_fallback(events);
                            return;
                        }
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.finish_fallback(events);
                    return;
                }
            }
        }
    }

    fn finish_normal(&mut self, events: EventSender, outcome: Result<Turn, String>) {
        let (event, phase, paused, stopped) = match outcome {
            Ok(Turn::Answer(full)) if !full.trim().is_empty() => {
                crate::task::set_status(|state| state.complete());
                (
                    AgentEvent::Done(full, String::new()),
                    Phase::Completed,
                    false,
                    false,
                )
            }
            Ok(Turn::Answer(_)) => {
                let message = "the writer gave no words back. Try again.".to_string();
                stop_with_error(&message);
                (AgentEvent::Error(message), Phase::Stopped, false, true)
            }
            Ok(Turn::Written(full)) if !full.trim().is_empty() => {
                crate::task::set_status(|state| state.complete());
                (
                    AgentEvent::Done(full, "write".to_string()),
                    Phase::Completed,
                    false,
                    false,
                )
            }
            Ok(Turn::Written(_)) => {
                let message = "the writer gave no words back. Try again.".to_string();
                stop_with_error(&message);
                (AgentEvent::Error(message), Phase::Stopped, false, true)
            }
            Ok(Turn::Done { text, action }) => {
                crate::task::set_status(|state| state.complete());
                (
                    AgentEvent::Done(text, action.to_string()),
                    Phase::Completed,
                    false,
                    false,
                )
            }
            Ok(Turn::Confirm(text)) => {
                crate::task::update(|state| {
                    state.pause();
                    state.set_checkpoint("Waiting for confirmation.");
                });
                (AgentEvent::Confirm(text), Phase::Paused, true, false)
            }
            Ok(Turn::Error(message)) => {
                stop_with_error(&message);
                (AgentEvent::Error(message), Phase::Stopped, false, true)
            }
            Err(error) => {
                crate::task::update(|state| {
                    if state.is_active() {
                        state.pause();
                        state.set_checkpoint(&format!("Paused after an error: {error}"));
                    }
                });
                let paused = crate::task::current()
                    .is_some_and(|state| state.status == crate::task::Status::Paused);
                (
                    AgentEvent::Error(error),
                    if paused { Phase::Paused } else { Phase::Idle },
                    paused,
                    false,
                )
            }
        };
        self.end_active(phase, paused, stopped);
        let _ = events.send(event);
    }

    fn run_turn(&mut self, turn: StartTurn, rx: &Receiver<Command>) {
        let control = Arc::clone(&self.control);
        control.begin_turn(Arc::clone(&turn.keep));
        crate::desktop::forget();
        crate::pc::forget();
        crate::screen::forget();
        control.set_phase(Phase::Generating);
        let _ = turn.events.send(AgentEvent::Preparing(
            "Preparing Murmur. The first time takes a few minutes.".to_string(),
        ));
        let existing = crate::task::current();
        let resuming = existing
            .as_ref()
            .is_some_and(|state| state.is_active() && crate::task::wants_resume(&turn.text));
        if resuming {
            crate::task::update(|state| {
                state.resume();
                if let Some(rule) = crate::task::rule_from_request(&turn.text) {
                    state.add_rule(&rule);
                }
            });
        } else if crate::reflex::is_undo_task(&turn.text) {
            control.set_phase(Phase::Completed);
            match crate::task_undo::undo_last(&|| control.keep_going()) {
                Ok(text) => {
                    crate::activity::record("undo_task", "", &text, true);
                    self.finish_normal(
                        turn.events,
                        Ok(crate::writer::Turn::Done {
                            text,
                            action: "undo_task",
                        }),
                    );
                }
                Err(error) => {
                    self.finish_normal(turn.events, Ok(crate::writer::Turn::Error(error)));
                }
            }
            return;
        } else {
            let _ = crate::task::begin(&turn.text);
            crate::task_undo::begin();
        }
        let context = self
            .backend
            .context(resuming, &turn.app, turn.window, &turn.text);
        let (mut watcher, watch_rx) = Watcher::start(
            Arc::clone(&self.probe),
            Arc::clone(&control),
            self.poll,
            context.window,
        );
        let mut hooks = SessionHooks {
            sender: turn.events.clone(),
        };
        let backend: &dyn Backend = &*self.backend;
        let keep = Arc::clone(&turn.keep);
        let chat_control = Arc::clone(&control);
        let mut chat = |system: &str, turns: &[(&str, &str)], emit: &mut dyn FnMut(&str)| {
            let guard = crate::writer::take_json_mode();
            let keep_fn = &|| keep.load(Ordering::Relaxed) && chat_control.keep_going();
            if guard {
                backend.chat_json(system, turns, keep_fn, emit)
            } else {
                backend.chat(system, turns, keep_fn, emit)
            }
        };
        let exec_control = Arc::clone(&control);
        let mut execute =
            |call: &Call, state: &mut RunState, keep_fn: &dyn Fn() -> bool| -> Outcome {
                let acting = call.is_action();
                if acting {
                    watcher.hold();
                    exec_control.set_phase(Phase::Acting);
                }
                let outcome = backend.execute(call, state, keep_fn);
                if acting {
                    exec_control.set_phase(Phase::Generating);
                    watcher.retarget(state.window);
                    watcher.suppress();
                }
                outcome
            };
        let outcome = crate::writer::write_run(
            &turn.text,
            &context,
            &|| keep.load(Ordering::Relaxed) && control.keep_going(),
            &mut hooks,
            &mut chat,
            &mut execute,
        );
        drop(hooks);
        watcher.stop();
        if control.cancelled() {
            self.finish_interrupted(&turn.events, &watch_rx, rx);
        } else {
            self.finish_normal(turn.events, outcome);
        }
    }
}

struct Client {
    tx: Sender<Command>,
    control: Arc<Control>,
}

impl Client {
    fn status(&self) -> Status {
        Status {
            busy: self.control.busy.load(Ordering::SeqCst),
            paused: self.control.paused.load(Ordering::Relaxed),
            stopped: self.control.stopped.load(Ordering::Relaxed),
            phase: self.control.phase_name(),
            detail: STEP.lock().ok().and_then(|slot| slot.clone()),
            speech: self.control.speech_json(),
        }
    }

    fn start(&self, turn: StartTurn) -> bool {
        let _gate = self.control.gate.lock();
        if self.control.busy.swap(true, Ordering::SeqCst) {
            return false;
        }
        self.control.paused.store(false, Ordering::Relaxed);
        self.control.stopped.store(false, Ordering::Relaxed);
        self.control.clear_cut();
        if let Ok(mut slot) = ACTIVE_EVENTS.lock() {
            *slot = Some(turn.events.clone());
        }
        if self.tx.send(Command::Start(turn)).is_err() {
            self.control.busy.store(false, Ordering::SeqCst);
            return false;
        }
        let config = crate::config::load();
        if config.writer_actions && crate::writer::provider::screen_vision_allowed() {
            crate::generate::vision::warm();
        }
        true
    }

    fn user_input(&self, input: UserInput) -> Option<UserReply> {
        let (tx, rx) = mpsc::sync_channel(1);
        {
            let _gate = self.control.gate.lock();
            self.tx
                .send(Command::Input(InputEvent::UserInput(UserInputEvent {
                    input,
                    reply: tx,
                })))
                .ok()?;
            if !matches!(input, UserInput::Resume) && self.control.busy.load(Ordering::SeqCst) {
                self.control.cut();
            }
        }
        rx.recv_timeout(REPLY_TIMEOUT).ok()
    }

    fn add_rule(&self, text: &str) -> RuleResult {
        let (tx, rx) = mpsc::sync_channel(1);
        {
            let _gate = self.control.gate.lock();
            if self
                .tx
                .send(Command::Input(InputEvent::Speech(SpeechEvent::Rule {
                    text: text.to_string(),
                    reply: tx,
                })))
                .is_err()
            {
                return RuleResult {
                    has_task: false,
                    added: false,
                    interrupted: false,
                };
            }
            if self.control.busy.load(Ordering::SeqCst) {
                self.control.cut();
            }
        }
        rx.recv_timeout(REPLY_TIMEOUT).unwrap_or(RuleResult {
            has_task: false,
            added: false,
            interrupted: false,
        })
    }

    fn caption(&self, state: &str, text: &str, at_ms: u64) {
        let _ = self
            .tx
            .send(Command::Input(InputEvent::Speech(SpeechEvent::Caption {
                state: state.to_string(),
                text: text.to_string(),
                at_ms,
            })));
    }

    fn command(&self, action: &str) {
        let _ = self
            .tx
            .send(Command::Input(InputEvent::Speech(SpeechEvent::Command(
                action.to_string(),
            ))));
    }

    fn clear(&self) {
        let _ = self.tx.send(Command::Clear);
    }

    fn clicked(&self) {
        let _ = self.tx.send(Command::Clicked);
    }

    fn confirm(&self) -> Result<String, String> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.tx
            .send(Command::Confirm(tx))
            .map_err(|_| "The writer is not running.".to_string())?;
        rx.recv_timeout(REPLY_TIMEOUT)
            .unwrap_or_else(|_| Err("The confirmation timed out.".to_string()))
    }

    fn decline(&self) -> String {
        let (tx, rx) = mpsc::sync_channel(1);
        if self.tx.send(Command::Decline(tx)).is_err() {
            return String::new();
        }
        rx.recv_timeout(REPLY_TIMEOUT).unwrap_or_default()
    }
}

fn stop_with_error(message: &str) {
    crate::task::update(|state| {
        if state.is_active() {
            state.stop_with(&format!("Stopped: {message}"));
        }
    });
}

fn spawn_with(
    backend: Box<dyn Backend>,
    control: Arc<Control>,
    probe: Probe,
    poll: Duration,
) -> Client {
    let (tx, rx) = mpsc::channel();
    let coordinator = Coordinator {
        control: Arc::clone(&control),
        backend,
        probe,
        poll,
        deferred: VecDeque::new(),
    };
    let _ = std::thread::Builder::new()
        .name("murmur-coordinator".to_string())
        .spawn(move || coordinator.run(rx));
    Client { tx, control }
}

fn global_control() -> &'static Arc<Control> {
    static CONTROL: OnceLock<Arc<Control>> = OnceLock::new();
    CONTROL.get_or_init(|| Arc::new(Control::new()))
}

fn global_hands() -> &'static Hands {
    static HANDS: OnceLock<Hands> = OnceLock::new();
    HANDS.get_or_init(|| Hands::spawn(Arc::clone(global_control())))
}

fn global() -> &'static Client {
    static GLOBAL: OnceLock<Client> = OnceLock::new();
    GLOBAL.get_or_init(|| {
        let backend = Box::new(LiveBackend {
            hands: global_hands().clone(),
        });
        spawn_with(
            backend,
            Arc::clone(global_control()),
            Arc::new(screen_fingerprint),
            WATCH_POLL,
        )
    })
}

pub(crate) fn busy() -> bool {
    global().control.busy.load(Ordering::SeqCst)
}

pub(crate) fn status() -> Status {
    global().status()
}

pub(crate) fn start(turn: StartTurn) -> bool {
    global().start(turn)
}

pub(crate) fn pause() {
    let _ = global().user_input(UserInput::Pause);
}

pub(crate) fn stop() {
    let _ = global().user_input(UserInput::Stop);
}

pub(crate) fn resume() -> Option<bool> {
    match global().user_input(UserInput::Resume) {
        Some(UserReply::Resume(answer)) => answer,
        _ => None,
    }
}

pub(crate) fn add_rule(text: &str) -> RuleResult {
    global().add_rule(text)
}

pub(crate) fn clear_annotations() {
    global().clear();
}

pub(crate) fn clicked() {
    global().clicked();
}

pub(crate) fn confirm() -> Result<String, String> {
    global().confirm()
}

pub(crate) fn decline() -> String {
    global().decline()
}

pub(crate) fn speech_caption(state: &str, text: &str, at_ms: u64) {
    global().caption(state, text, at_ms);
    crate::early_intent::observe(text);
    if state.trim() == "final" {
        if let Some(staged) = crate::early_intent::take_staged() {
            let _ = crate::insert::focus_window(staged.window);
        }
    }
}

pub(crate) fn speech_command(action: &str) {
    global().command(action);
}

pub(crate) fn reflex_key(window: usize, key: Key) -> Result<String, String> {
    let _hold = hold_active_watch();
    global_hands().reflex_key(window, key)
}

pub(crate) fn undo_task() -> Result<String, String> {
    let _hold = hold_active_watch();
    global_hands().undo_task()
}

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
