// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

impl Coordinator {
    pub(super) fn run(mut self, rx: Receiver<Command>) {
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

    pub(super) fn record_speech(&self, kind: &str, text: &str, at_ms: u64) {
        self.control.set_speech(kind, text, at_ms);
    }

    pub(super) fn end_active(&mut self, phase: Phase, paused: bool, stopped: bool) {
        self.control.paused.store(paused, Ordering::Relaxed);
        self.control.stopped.store(stopped, Ordering::Relaxed);
        self.control.set_phase(phase);
        self.control.end_turn();
        self.control.busy.store(false, Ordering::SeqCst);
    }

    pub(super) fn resume_value(&self) -> Option<bool> {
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

    pub(super) fn pause_task(note: Option<&str>) -> serde_json::Value {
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

    pub(super) fn stop_task() -> serde_json::Value {
        crate::task::set_status(|state| state.stop_with("Stopped by you."));
        task_state_json()
    }

    pub(super) fn handle_clicked(&self) {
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

    pub(super) fn handle_clear(&self, events: Option<&EventSender>) {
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

    pub(super) fn handle_idle(&mut self, command: Command) {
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

    pub(super) fn handle_idle_input(&mut self, event: InputEvent) {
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

    pub(super) fn handle_active_command(&mut self, command: Command, events: &EventSender) -> bool {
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

    pub(super) fn finish_screen_change(&mut self, events: &EventSender) {
        let state = Self::pause_task(Some("The window changed. Check it before continuing."));
        self.end_active(Phase::Paused, true, false);
        let _ = events.send(AgentEvent::Paused(state));
    }

    pub(super) fn finish_fallback(&mut self, events: &EventSender) {
        let state = Self::pause_task(None);
        self.end_active(Phase::Paused, true, false);
        let _ = events.send(AgentEvent::Paused(state));
    }

    pub(super) fn finish_interrupted(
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

    pub(super) fn finish_normal(&mut self, events: EventSender, outcome: Result<Turn, String>) {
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

    pub(super) fn run_turn(&mut self, turn: StartTurn, rx: &Receiver<Command>) {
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
