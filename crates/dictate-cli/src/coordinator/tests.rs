// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use crate::serve::events::{self, AgentEvent, EventReceiver};
use crate::task::{self, Status, TaskState};
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;

enum Mode {
    Slow,
    Gate(Receiver<()>),
    Answer(String),
    Confirm,
    PlanConfirm,
}

#[derive(Default)]
struct Fake {
    mode: Option<Mode>,
    executed: Vec<String>,
    system: String,
    prefix: String,
}

struct FakeBackend {
    state: Arc<Mutex<Fake>>,
    started: Arc<AtomicBool>,
}

impl Backend for FakeBackend {
    fn context(
        &mut self,
        resuming: bool,
        app: &str,
        window: Option<usize>,
        _request: &str,
    ) -> Context {
        let mut context = Context {
            app: app.to_string(),
            window,
            ..Context::default()
        };
        if resuming {
            context.task_memory = task::current()
                .map(|state| state.memory(1000))
                .unwrap_or_default();
        }
        context
    }

    fn chat(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        if system == crate::writer::ROUTE_INTENT {
            let brief = turns
                .first()
                .map(|(_, text)| text.to_ascii_lowercase())
                .unwrap_or_default();
            let mode = if brief.contains("write something") || brief.contains("continue.") {
                "write"
            } else {
                "act"
            };
            return Ok(format!("{{\"mode\":\"{mode}\"}}"));
        }
        let (mode, prefix) = {
            let mut fake = self.state.lock().expect("fake state");
            fake.system = system.to_string();
            (fake.mode.take(), fake.prefix.clone())
        };
        if !prefix.is_empty() {
            emit(&prefix);
        }
        self.started.store(true, Ordering::SeqCst);
        match mode.unwrap_or_else(|| Mode::Answer(String::new())) {
            Mode::Slow => {
                for _ in 0..400 {
                    if !keep() {
                        return Err("The writer stopped.".to_string());
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Ok("Too late.".to_string())
            }
            Mode::Gate(gate) => {
                let _ = gate.recv_timeout(Duration::from_secs(2));
                Ok(r#"{"tool":"type_text","args":{"text":"hello"}}"#.to_string())
            }
            Mode::Answer(answer) => {
                emit(&answer);
                Ok(answer)
            }
            Mode::Confirm => {
                let call = r#"{"tool":"click_control","args":{"name":"Delete"}}"#;
                emit(call);
                Ok(call.to_string())
            }
            Mode::PlanConfirm => {
                let calls = r#"[{"tool":"plan","args":{"steps":["Open Word","Paste the picture","Save the document"]}},{"tool":"click_control","args":{"name":"Save"}}]"#;
                emit(calls);
                Ok(calls.to_string())
            }
        }
    }

    fn chat_json(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        Backend::chat(self, system, turns, keep, emit)
    }

    fn execute(&self, call: &Call, state: &mut RunState, keep: &dyn Fn() -> bool) -> Outcome {
        self.state
            .lock()
            .expect("fake state")
            .executed
            .push(call.action_name().to_string());
        if call.action_name() == "click_control" {
            return Outcome::Confirm("Press Delete?".to_string());
        }
        if call.action_name() == "plan" {
            return call.execute(state, keep);
        }
        Outcome::Reply("ok".to_string())
    }

    fn confirm(&mut self) -> Result<String, String> {
        Ok("Confirmed.".to_string())
    }

    fn decline(&mut self) -> String {
        "Declined.".to_string()
    }
}

struct Fixture {
    client: Client,
    state: Arc<Mutex<Fake>>,
    started: Arc<AtomicBool>,
    probe_value: Arc<Mutex<String>>,
    probe_calls: Arc<AtomicUsize>,
}

fn fixture() -> Fixture {
    let state = Arc::new(Mutex::new(Fake::default()));
    let started = Arc::new(AtomicBool::new(false));
    let probe_value = Arc::new(Mutex::new("A".to_string()));
    let probe_calls = Arc::new(AtomicUsize::new(0));
    let backend = Box::new(FakeBackend {
        state: Arc::clone(&state),
        started: Arc::clone(&started),
    });
    let value = Arc::clone(&probe_value);
    let calls = Arc::clone(&probe_calls);
    let probe: Probe = Arc::new(move |_| {
        calls.fetch_add(1, Ordering::SeqCst);
        Some(value.lock().expect("probe value").clone())
    });
    let client = spawn_with(
        backend,
        Arc::new(Control::new()),
        probe,
        Duration::from_millis(5),
    );
    Fixture {
        client,
        state,
        started,
        probe_value,
        probe_calls,
    }
}

fn isolate(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("murmur-coordinator-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    task::test_path(Some(dir.join("task.json")));
    task::replace(TaskState::new(""));
    dir
}

fn begin(client: &Client, text: &str) -> (EventReceiver, Arc<AtomicBool>) {
    let (sender, receiver) = events::channel();
    let keep = Arc::new(AtomicBool::new(true));
    assert!(client.start(StartTurn {
        text: text.to_string(),
        app: "Test".to_string(),
        window: Some(10),
        events: sender,
        keep: Arc::clone(&keep),
    }));
    (receiver, keep)
}

fn wait_until(timeout: Duration, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if check() {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("condition timed out");
}

fn collect_events(receiver: &EventReceiver, timeout: Duration) -> Vec<AgentEvent> {
    let mut events = Vec::new();
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        match receiver.recv_timeout(left) {
            Ok(event) => {
                let terminal = matches!(
                    event,
                    AgentEvent::Paused(_)
                        | AgentEvent::Stopped(_)
                        | AgentEvent::Done(..)
                        | AgentEvent::Confirm(_)
                        | AgentEvent::Error(_)
                );
                events.push(event);
                if terminal {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    events
}

fn tags(events: &[AgentEvent]) -> Vec<&'static str> {
    events
        .iter()
        .map(|event| match event {
            AgentEvent::Preparing(_) => "preparing",
            AgentEvent::Step(_) => "step",
            AgentEvent::Token(_) => "token",
            AgentEvent::State(_) => "state",
            AgentEvent::Annotation(_) => "annotation",
            AgentEvent::ClearAnnotations => "clear_annotations",
            AgentEvent::Paused(_) => "paused",
            AgentEvent::Stopped(_) => "stopped",
            AgentEvent::Done(..) => "done",
            AgentEvent::Confirm(_) => "confirm",
            AgentEvent::Error(_) => "error",
        })
        .collect()
}

#[test]
fn generation_aborts_for_pause_and_a_new_rule_without_waiting_for_the_model() {
    let _guard = task::TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let dir = isolate("events");
    let fixture = fixture();

    {
        let mut fake = fixture.state.lock().expect("fake state");
        fake.mode = Some(Mode::Slow);
        fake.prefix = "Hel".to_string();
    }
    let (receiver, _keep) = begin(&fixture.client, "Write something");
    wait_until(Duration::from_secs(1), || {
        fixture.started.load(Ordering::SeqCst)
    });
    let started = Instant::now();
    let _ = fixture.client.user_input(UserInput::Pause);
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(400),
        "pause waited {elapsed:?} for the model"
    );
    let events = collect_events(&receiver, Duration::from_millis(300));
    assert_eq!(tags(&events), vec!["preparing", "token", "paused"]);
    assert!(!fixture.client.control.busy.load(Ordering::SeqCst));
    assert_eq!(
        task::current().map(|state| state.status),
        Some(Status::Paused)
    );
    assert!(fixture
        .state
        .lock()
        .expect("fake state")
        .executed
        .is_empty());
    assert_eq!(fixture.client.status().phase, "paused");

    fixture.started.store(false, Ordering::SeqCst);
    {
        let mut fake = fixture.state.lock().expect("fake state");
        fake.mode = Some(Mode::Slow);
        fake.prefix.clear();
    }
    let (receiver, _keep) = begin(&fixture.client, "Continue.");
    wait_until(Duration::from_secs(1), || {
        fixture.started.load(Ordering::SeqCst)
    });
    let started = Instant::now();
    let outcome = fixture.client.add_rule("use gray instead of blue");
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(400),
        "rule waited {elapsed:?} for the model"
    );
    assert!(outcome.has_task);
    assert!(outcome.added);
    assert!(outcome.interrupted);
    let events = collect_events(&receiver, Duration::from_millis(300));
    assert_eq!(tags(&events), vec!["preparing", "paused"]);
    let state = task::current().expect("task");
    assert_eq!(state.status, Status::Paused);
    assert_eq!(state.session_rules[0].text, "use gray instead of blue");
    assert!(state
        .checkpoint
        .is_some_and(|checkpoint| checkpoint.note.contains("new rule")));
    assert!(!fixture.client.control.busy.load(Ordering::SeqCst));

    assert!(matches!(
        fixture.client.user_input(UserInput::Resume),
        Some(UserReply::Resume(Some(true)))
    ));
    fixture.started.store(false, Ordering::SeqCst);
    {
        let mut fake = fixture.state.lock().expect("fake state");
        fake.mode = Some(Mode::Answer("Finished.".to_string()));
    }
    let (receiver, _keep) = begin(&fixture.client, "Continue.");
    let events = collect_events(&receiver, Duration::from_secs(2));
    assert_eq!(tags(&events), vec!["preparing", "token", "done"]);
    assert!(fixture
        .state
        .lock()
        .expect("fake state")
        .system
        .contains("use gray instead of blue"));
    assert_eq!(
        task::current().map(|state| state.status),
        Some(Status::Completed)
    );
    assert!(!fixture.client.control.busy.load(Ordering::SeqCst));
    assert_eq!(fixture.client.status().phase, "completed");

    drop(fixture);
    task::test_path(None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn screen_change_pauses_before_a_pending_action_runs() {
    let _guard = task::TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let dir = isolate("screen");
    let fixture = fixture();
    let (gate, gate_rx) = mpsc::channel();
    fixture.state.lock().expect("fake state").mode = Some(Mode::Gate(gate_rx));
    let (receiver, _keep) = begin(&fixture.client, "Type hello");
    wait_until(Duration::from_secs(1), || {
        fixture.started.load(Ordering::SeqCst)
    });
    wait_until(Duration::from_secs(1), || {
        fixture.probe_calls.load(Ordering::SeqCst) >= 1
    });
    *fixture.probe_value.lock().expect("probe value") = "B".to_string();
    wait_until(Duration::from_secs(1), || {
        fixture.client.control.cancelled()
    });
    gate.send(()).expect("release model");
    let events = collect_events(&receiver, Duration::from_secs(1));
    assert_eq!(tags(&events), vec!["preparing", "paused"]);
    assert!(fixture
        .state
        .lock()
        .expect("fake state")
        .executed
        .is_empty());
    let state = task::current().expect("task");
    assert_eq!(state.status, Status::Paused);
    assert!(state
        .checkpoint
        .is_some_and(|checkpoint| checkpoint.note.contains("window changed")));
    assert!(!fixture.client.control.busy.load(Ordering::SeqCst));
    assert_eq!(fixture.client.status().phase, "paused");

    drop(fixture);
    task::test_path(None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_error_stops_the_task_instead_of_completing_it() {
    let _guard = task::TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let dir = isolate("error");
    let fixture = fixture();
    fixture.state.lock().expect("fake state").mode = Some(Mode::Answer(String::new()));
    let (receiver, _keep) = begin(&fixture.client, "Do something");
    let events = collect_events(&receiver, Duration::from_secs(2));
    assert!(tags(&events).contains(&"error"), "{:?}", tags(&events));
    let state = task::current().expect("task");
    assert_eq!(state.status, Status::Stopped);
    assert!(state
        .checkpoint
        .as_ref()
        .is_some_and(|checkpoint| checkpoint.note.contains("Stopped")));
    assert_eq!(fixture.client.status().phase, "stopped");
    assert!(!fixture.client.control.busy.load(Ordering::SeqCst));

    drop(fixture);
    task::test_path(None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn confirmation_completes_or_stops_the_task() {
    let _guard = task::TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let dir = isolate("confirm");
    let fixture = fixture();
    fixture.state.lock().expect("fake state").mode = Some(Mode::Confirm);
    let (receiver, _keep) = begin(&fixture.client, "Delete the file");
    let events = collect_events(&receiver, Duration::from_secs(2));
    assert_eq!(tags(&events), vec!["preparing", "step", "confirm"]);
    assert_eq!(
        task::current().map(|state| state.status),
        Some(Status::Paused)
    );
    assert!(fixture.client.confirm().is_ok());
    assert_eq!(
        task::current().map(|state| state.status),
        Some(Status::Completed)
    );
    assert_eq!(fixture.client.status().phase, "completed");

    fixture.state.lock().expect("fake state").mode = Some(Mode::Confirm);
    let (receiver, _keep) = begin(&fixture.client, "Delete the file again");
    let events = collect_events(&receiver, Duration::from_secs(2));
    assert_eq!(tags(&events), vec!["preparing", "step", "confirm"]);
    assert_eq!(fixture.client.decline(), "Declined.");
    assert_eq!(
        task::current().map(|state| state.status),
        Some(Status::Stopped)
    );
    assert_eq!(fixture.client.status().phase, "stopped");

    drop(fixture);
    task::test_path(None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn confirmation_keeps_a_task_with_remaining_steps_paused_to_continue() {
    let _guard = task::TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let dir = isolate("confirm-plan");
    let fixture = fixture();
    fixture.state.lock().expect("fake state").mode = Some(Mode::PlanConfirm);
    let (receiver, _keep) = begin(&fixture.client, "Put a picture in Word and save");
    let events = collect_events(&receiver, Duration::from_secs(2));
    assert_eq!(
        tags(&events),
        vec!["preparing", "step", "state", "step", "confirm"]
    );
    let before = task::current().expect("task");
    assert_eq!(before.pending_steps(), 3, "memory: {}", before.memory(800));
    assert!(fixture.client.confirm().is_ok());
    let state = task::current().expect("task");
    assert_eq!(
        state.status,
        Status::Paused,
        "memory: {}",
        state.memory(800)
    );
    assert_eq!(state.pending_steps(), 3);
    assert!(state
        .checkpoint
        .as_ref()
        .is_some_and(|checkpoint| checkpoint.note.contains("Continue the remaining steps")));
    assert_eq!(fixture.client.status().phase, "paused");
    assert!(state.memory(800).contains("Remaining steps:"));

    drop(fixture);
    task::test_path(None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn hands_executor_serialises_and_drains_queued_work_on_cancel() {
    let control = Arc::new(Control::new());
    let keep = Arc::new(AtomicBool::new(true));
    control.begin_turn(Arc::clone(&keep));
    let hands = Hands::spawn(Arc::clone(&control));
    let wait = Call::parse(r#"{"tool":"wait","args":{"seconds":5}}"#).expect("wait");
    let first_hands = hands.clone();
    let first = std::thread::spawn(move || {
        let mut state = RunState::new(None, "task");
        first_hands.tool(&wait, &mut state)
    });
    std::thread::sleep(Duration::from_millis(40));
    let ran = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&ran);
    let second_hands = hands.clone();
    let second = std::thread::spawn(move || {
        second_hands.wait(move |_, reply| {
            flag.store(true, Ordering::SeqCst);
            let _ = reply.send(());
        })
    });
    std::thread::sleep(Duration::from_millis(30));
    let started = Instant::now();
    control.cut();
    let outcome = first.join().expect("first hand");
    let second_result = second.join().expect("second hand");
    assert!(
        started.elapsed() < Duration::from_millis(400),
        "hands took {:?} to stop",
        started.elapsed()
    );
    assert!(matches!(outcome, Outcome::Failed(ref text) if text.contains("Stopped")));
    assert!(second_result.is_none());
    assert!(!ran.load(Ordering::SeqCst));
    control.end_turn();
}
