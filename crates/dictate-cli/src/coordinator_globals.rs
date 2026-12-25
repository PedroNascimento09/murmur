// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub(super) struct Client {
    pub(super) tx: Sender<Command>,
    pub(super) control: Arc<Control>,
}

impl Client {
    pub(super) fn status(&self) -> Status {
        Status {
            busy: self.control.busy.load(Ordering::SeqCst),
            paused: self.control.paused.load(Ordering::Relaxed),
            stopped: self.control.stopped.load(Ordering::Relaxed),
            phase: self.control.phase_name(),
            detail: STEP.lock().ok().and_then(|slot| slot.clone()),
            speech: self.control.speech_json(),
        }
    }

    pub(super) fn start(&self, turn: StartTurn) -> bool {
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

    pub(super) fn user_input(&self, input: UserInput) -> Option<UserReply> {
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

    pub(super) fn add_rule(&self, text: &str) -> RuleResult {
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

    pub(super) fn caption(&self, state: &str, text: &str, at_ms: u64) {
        let _ = self
            .tx
            .send(Command::Input(InputEvent::Speech(SpeechEvent::Caption {
                state: state.to_string(),
                text: text.to_string(),
                at_ms,
            })));
    }

    pub(super) fn command(&self, action: &str) {
        let _ = self
            .tx
            .send(Command::Input(InputEvent::Speech(SpeechEvent::Command(
                action.to_string(),
            ))));
    }

    pub(super) fn clear(&self) {
        let _ = self.tx.send(Command::Clear);
    }

    pub(super) fn clicked(&self) {
        let _ = self.tx.send(Command::Clicked);
    }

    pub(super) fn confirm(&self) -> Result<String, String> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.tx
            .send(Command::Confirm(tx))
            .map_err(|_| "The writer is not running.".to_string())?;
        rx.recv_timeout(REPLY_TIMEOUT)
            .unwrap_or_else(|_| Err("The confirmation timed out.".to_string()))
    }

    pub(super) fn decline(&self) -> String {
        let (tx, rx) = mpsc::sync_channel(1);
        if self.tx.send(Command::Decline(tx)).is_err() {
            return String::new();
        }
        rx.recv_timeout(REPLY_TIMEOUT).unwrap_or_default()
    }
}

pub(super) fn stop_with_error(message: &str) {
    crate::task::update(|state| {
        if state.is_active() {
            state.stop_with(&format!("Stopped: {message}"));
        }
    });
}

pub(super) fn spawn_with(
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

pub(super) fn global_control() -> &'static Arc<Control> {
    static CONTROL: OnceLock<Arc<Control>> = OnceLock::new();
    CONTROL.get_or_init(|| Arc::new(Control::new()))
}

pub(super) fn global_hands() -> &'static Hands {
    static HANDS: OnceLock<Hands> = OnceLock::new();
    HANDS.get_or_init(|| Hands::spawn(Arc::clone(global_control())))
}

pub(super) fn global() -> &'static Client {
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
