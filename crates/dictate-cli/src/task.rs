// SPDX-License-Identifier: AGPL-3.0-only
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const GOAL_LIMIT: usize = 500;
const RULE_LIMIT: usize = 240;
const RULES_MAX: usize = 32;
const STEP_LIMIT: usize = 160;
const STEPS_MAX: usize = 16;
const ACTION_FIELD_LIMIT: usize = 240;
const MEMORY_RULES: usize = 6;
const MEMORY_STEPS: usize = 8;
const MEMORY_ACTIONS: usize = 4;
const MEMORY_GOAL: usize = 180;
const MEMORY_RULES_CHARS: usize = 320;
const MEMORY_STEPS_CHARS: usize = 300;
const MEMORY_DONE_CHARS: usize = 220;
const MEMORY_CHECKPOINT_CHARS: usize = 160;
const MEMORY_ACTIONS_CHARS: usize = 220;
const HISTORY_MAX: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Running,
    Paused,
    Completed,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    Pending,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub text: String,
    pub status: StepStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionLog {
    pub target: String,
    pub action: String,
    pub result: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRule {
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub step: usize,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskState {
    pub goal: String,
    pub status: Status,
    pub steps: Vec<Step>,
    pub action_log: Vec<ActionLog>,
    pub session_rules: Vec<SessionRule>,
    pub checkpoint: Option<Checkpoint>,
    #[serde(default)]
    pub started_at: u64,
    #[serde(default)]
    pub finished_at: Option<u64>,
    #[serde(default)]
    last_action_at: u64,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

fn clip(text: &str, limit: usize) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= limit {
        return clean;
    }
    let mut out: String = clean.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

impl TaskState {
    pub fn new(goal: &str) -> Self {
        Self {
            goal: clip(goal, GOAL_LIMIT),
            status: Status::Running,
            steps: Vec::new(),
            action_log: Vec::new(),
            session_rules: Vec::new(),
            checkpoint: None,
            started_at: now(),
            finished_at: None,
            last_action_at: 0,
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self.status, Status::Running | Status::Paused)
    }

    pub fn pause(&mut self) -> bool {
        if self.status != Status::Running {
            return false;
        }
        self.status = Status::Paused;
        let note = self
            .checkpoint
            .as_ref()
            .map(|checkpoint| checkpoint.note.clone())
            .filter(|note| !note.is_empty())
            .unwrap_or_else(|| "Paused.".to_string());
        self.checkpoint = Some(Checkpoint {
            step: self.position(),
            note,
        });
        true
    }

    pub fn resume(&mut self) -> bool {
        if self.status != Status::Paused {
            return false;
        }
        self.status = Status::Running;
        self.finished_at = None;
        true
    }

    pub fn stop_with(&mut self, note: &str) -> bool {
        if !self.is_active() {
            return false;
        }
        self.status = Status::Stopped;
        self.finished_at = Some(now());
        self.checkpoint = Some(Checkpoint {
            step: self.position(),
            note: clip(note, ACTION_FIELD_LIMIT),
        });
        true
    }

    pub fn complete(&mut self) -> bool {
        if !self.is_active() {
            return false;
        }
        self.status = Status::Completed;
        self.finished_at = Some(now());
        self.checkpoint = Some(Checkpoint {
            step: self.position(),
            note: "Completed.".to_string(),
        });
        true
    }

    pub fn add_rule(&mut self, text: &str) -> bool {
        let text = clip(text, RULE_LIMIT);
        if text.chars().count() < 2 {
            return false;
        }
        if self
            .session_rules
            .iter()
            .any(|rule| rule.text.eq_ignore_ascii_case(&text))
        {
            return false;
        }
        if self.session_rules.len() >= RULES_MAX {
            return false;
        }
        self.session_rules.push(SessionRule { text });
        true
    }

    pub fn plan(&mut self, steps: &[String]) -> usize {
        let mut added = 0;
        for raw in steps {
            if self.steps.len() >= STEPS_MAX {
                break;
            }
            let text = clip(raw, STEP_LIMIT);
            if text.chars().count() < 2 {
                continue;
            }
            if self
                .steps
                .iter()
                .any(|step| step.text.eq_ignore_ascii_case(&text))
            {
                continue;
            }
            self.steps.push(Step {
                text,
                status: StepStatus::Pending,
                seconds: None,
            });
            added += 1;
        }
        added
    }

    pub fn position(&self) -> usize {
        self.steps
            .iter()
            .position(|step| step.status == StepStatus::Pending)
            .unwrap_or(self.steps.len())
    }

    pub fn log_action(&mut self, target: &str, action: &str, result: &str, ok: bool) {
        let at = now();
        let base = if self.last_action_at == 0 {
            self.started_at
        } else {
            self.last_action_at
        };
        let seconds = at.saturating_sub(base);
        self.last_action_at = at;
        let target = clip(&crate::secure::redact_log(target), ACTION_FIELD_LIMIT);
        let action = clip(action, ACTION_FIELD_LIMIT);
        let result = clip(&crate::secure::redact_log(result), ACTION_FIELD_LIMIT);
        self.action_log.push(ActionLog {
            target: target.clone(),
            action: action.clone(),
            result: result.clone(),
        });
        let status = if ok {
            StepStatus::Done
        } else {
            StepStatus::Failed
        };
        let seen = matching_words(&format!("{target} {result}"));
        if let Some(step) = self.steps.iter_mut().find(|step| {
            step.status == StepStatus::Pending
                && matching_words(&step.text)
                    .iter()
                    .any(|word| seen.contains(word))
        }) {
            step.status = status;
            step.seconds = Some(seconds);
        } else if self
            .steps
            .iter()
            .all(|step| step.status != StepStatus::Pending)
            && self.steps.len() < STEPS_MAX
            && action.chars().count() >= 2
        {
            let label = if target.is_empty() {
                action.clone()
            } else {
                clip(&format!("{target}: {action}"), STEP_LIMIT)
            };
            self.steps.push(Step {
                text: label,
                status,
                seconds: Some(seconds),
            });
        }
        let note = if target.is_empty() {
            format!("{action}: {result}")
        } else {
            format!("{target}: {action}: {result}")
        };
        self.checkpoint = Some(Checkpoint {
            step: self.position(),
            note: clip(&note, ACTION_FIELD_LIMIT),
        });
    }

    pub fn set_checkpoint(&mut self, note: &str) {
        self.checkpoint = Some(Checkpoint {
            step: self.position(),
            note: clip(note, ACTION_FIELD_LIMIT),
        });
    }

    pub fn pending_steps(&self) -> usize {
        self.counts().1
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let mut done = 0;
        let mut pending = 0;
        let mut failed = 0;
        for step in &self.steps {
            match step.status {
                StepStatus::Done => done += 1,
                StepStatus::Pending => pending += 1,
                StepStatus::Failed => failed += 1,
            }
        }
        (done, pending, failed)
    }

    pub fn memory(&self, limit: usize) -> String {
        if limit == 0 {
            return String::new();
        }
        let factor = if limit > 1000 {
            (limit / 1000).clamp(1, 12)
        } else {
            1
        };
        let goal_chars = MEMORY_GOAL * factor;
        let rules_chars = MEMORY_RULES_CHARS * factor;
        let steps_chars = MEMORY_STEPS_CHARS * factor.min(3);
        let done_chars = MEMORY_DONE_CHARS * factor.min(3);
        let checkpoint_chars = MEMORY_CHECKPOINT_CHARS * factor.min(2);
        let actions_chars = MEMORY_ACTIONS_CHARS * factor.min(3);
        let mut out = String::new();
        let mut push = |line: String| {
            let left = limit.saturating_sub(out.chars().count() + usize::from(!out.is_empty()));
            if left < 24 {
                return;
            }
            let line = if line.chars().count() <= left {
                line
            } else {
                clip(&line, left)
            };
            if line.is_empty() {
                return;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&line);
        };
        let (done, pending, failed) = self.counts();
        push(format!("Task goal: {}", clip(&self.goal, goal_chars)));
        if done + pending + failed > 0 || self.checkpoint.is_some() {
            push(format!(
                "Progress: {done} done, {pending} pending, {failed} failed."
            ));
        }
        if !self.session_rules.is_empty() {
            let mut rules: Vec<String> = self
                .session_rules
                .iter()
                .rev()
                .take(MEMORY_RULES * factor)
                .map(|rule| rule.text.clone())
                .collect();
            rules.reverse();
            let mut line = format!("Session rules: {}", rules.join("; "));
            while line.chars().count() > rules_chars && rules.len() > 1 {
                rules.remove(0);
                line = format!("Session rules: {}", rules.join("; "));
            }
            push(clip(&line, rules_chars));
        }
        let open: Vec<String> = self
            .steps
            .iter()
            .filter(|step| step.status != StepStatus::Done)
            .map(|step| {
                let tag = if step.status == StepStatus::Failed {
                    "failed"
                } else {
                    "pending"
                };
                format!("{}({tag})", step.text)
            })
            .collect();
        if !open.is_empty() {
            push(clip(
                &format!("Remaining steps: {}", open.join("; ")),
                steps_chars,
            ));
        }
        if let Some(checkpoint) = &self.checkpoint {
            if !checkpoint.note.is_empty() {
                push(clip(
                    &format!(
                        "Checkpoint at step {}: {}",
                        checkpoint.step + 1,
                        checkpoint.note
                    ),
                    checkpoint_chars,
                ));
            }
        }
        let done_steps: Vec<String> = self
            .steps
            .iter()
            .filter(|step| step.status == StepStatus::Done)
            .map(|step| step.text.clone())
            .collect();
        if !done_steps.is_empty() {
            let done_limit = MEMORY_STEPS * factor.min(3);
            let shown: Vec<String> = if done_steps.len() > done_limit {
                done_steps[done_steps.len() - done_limit..].to_vec()
            } else {
                done_steps
            };
            push(clip(
                &format!("Done steps (do not repeat): {}", shown.join("; ")),
                done_chars,
            ));
        }
        if !self.action_log.is_empty() {
            let log: Vec<String> = self
                .action_log
                .iter()
                .rev()
                .take(MEMORY_ACTIONS * factor.min(4))
                .rev()
                .map(|entry| {
                    if entry.target.is_empty() {
                        format!("{} -> {}", entry.action, entry.result)
                    } else {
                        format!("{} on {} -> {}", entry.action, entry.target, entry.result)
                    }
                })
                .collect();
            push(clip(
                &format!("Recent actions: {}", log.join(" | ")),
                actions_chars,
            ));
        }
        out
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        write_json(path, self)
    }

    pub fn load_from(path: &Path) -> Option<Self> {
        let body = std::fs::read(path).ok()?;
        serde_json::from_slice(&body).ok()
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&path())
    }
}

pub fn path() -> PathBuf {
    #[cfg(test)]
    if let Ok(slot) = TEST_PATH.lock() {
        if let Some(path) = slot.as_ref() {
            return path.clone();
        }
    }
    crate::config::data_root().join("task.json")
}

fn history_path() -> PathBuf {
    path().with_file_name("task_history.json")
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let body = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, body).map_err(|error| error.to_string())?;
    std::fs::rename(&tmp, path).map_err(|error| error.to_string())
}

fn archive(state: &TaskState) {
    if state.finished_at.is_none() {
        return;
    }
    let mut copy = state.clone();
    copy.goal = clip(&crate::secure::redact_log(&state.goal), GOAL_LIMIT);
    for step in &mut copy.steps {
        step.text = clip(&crate::secure::redact_log(&step.text), STEP_LIMIT);
    }
    for rule in &mut copy.session_rules {
        rule.text = clip(&crate::secure::redact_log(&rule.text), RULE_LIMIT);
    }
    if let Some(checkpoint) = &mut copy.checkpoint {
        checkpoint.note = clip(
            &crate::secure::redact_log(&checkpoint.note),
            ACTION_FIELD_LIMIT,
        );
    }
    let mut list = history();
    if list.iter().any(|entry| {
        entry.started_at == copy.started_at
            && entry.finished_at == copy.finished_at
            && entry.goal == copy.goal
    }) {
        return;
    }
    list.insert(0, copy);
    list.truncate(HISTORY_MAX);
    let _ = write_json(&history_path(), &list);
}

pub fn history() -> Vec<TaskState> {
    let mut list: Vec<TaskState> = std::fs::read(history_path())
        .ok()
        .and_then(|body| serde_json::from_slice(&body).ok())
        .unwrap_or_default();
    list.truncate(HISTORY_MAX);
    list
}

#[cfg(test)]
pub static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
static TEST_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

#[cfg(test)]
pub fn test_path(path: Option<PathBuf>) {
    if let Ok(mut slot) = TEST_PATH.lock() {
        *slot = path;
    }
}

static CURRENT: Mutex<Option<TaskState>> = Mutex::new(None);
static LOADED: AtomicBool = AtomicBool::new(false);

pub fn current() -> Option<TaskState> {
    let mut slot = CURRENT.lock().ok()?;
    if !LOADED.swap(true, Ordering::Relaxed) && slot.is_none() {
        *slot = TaskState::load_from(&path());
    }
    slot.clone()
}

pub fn replace(state: TaskState) {
    if let Ok(mut slot) = CURRENT.lock() {
        *slot = Some(state);
        LOADED.store(true, Ordering::Relaxed);
    }
}

pub fn forget() {
    if let Ok(mut slot) = CURRENT.lock() {
        *slot = None;
    }
    LOADED.store(true, Ordering::Relaxed);
    let _ = std::fs::remove_file(path());
}

pub(crate) fn forget_in(task_path: &Path) {
    let _ = std::fs::remove_file(task_path);
    let _ = std::fs::remove_file(task_path.with_file_name("task_history.json"));
}

pub fn begin(goal: &str) -> TaskState {
    if let Some(previous) = current() {
        archive(&previous);
    }
    let state = TaskState::new(goal);
    let _ = state.save();
    replace(state.clone());
    state
}

pub fn update<R>(change: impl FnOnce(&mut TaskState) -> R) -> Option<R> {
    let mut slot = CURRENT.lock().ok()?;
    if !LOADED.swap(true, Ordering::Relaxed) && slot.is_none() {
        *slot = TaskState::load_from(&path());
    }
    let state = slot.as_mut()?;
    let was_finished = state.finished_at.is_some();
    let result = change(state);
    if !was_finished && state.finished_at.is_some() {
        archive(state);
    }
    let _ = state.save();
    Some(result)
}

pub fn set_status(change: impl FnOnce(&mut TaskState) -> bool) -> bool {
    update(change).unwrap_or(false)
}

pub fn wants_resume(request: &str) -> bool {
    let words: Vec<String> = request
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| word.to_lowercase())
        .collect();
    let padded = format!(" {} ", words.join(" "));
    const CUES: &[&str] = &[
        "continue",
        "continua",
        "continuar",
        "continues",
        "resume",
        "resumes",
        "go on",
        "keep going",
        "carry on",
        "segue",
        "prossiga",
        "pode continuar",
        "finish",
        "termina",
        "acaba",
    ];
    CUES.iter().any(|cue| padded.contains(&format!(" {cue} ")))
}

pub fn rule_from_request(request: &str) -> Option<String> {
    let mut text = request
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string();
    const TAILS: &[&str] = &[
        ", e continua",
        " e continua",
        ", e continue",
        " e continue",
        ", and continue",
        " and continue",
        ", and resume",
        " and resume",
        ", resume",
        " resume",
        ", continue",
        " continue",
        ", continua",
        " continua",
        " continua",
        " continue",
        " e segue",
        " segue",
        ", e retoma",
        " e retoma",
        " retoma",
        " prossiga",
        " pode continuar",
        " and go on",
        " go on",
        " keep going",
        " carry on",
        " finish",
        " termina",
        " acaba",
        "continue",
        "continua",
        "continuar",
        "resume",
        "finish",
        "termina",
        "acaba",
        "segue",
        "prossiga",
    ];
    const HEADS: &[&str] = &["ok ", "okay ", "please ", "por favor ", "agora "];
    let trim_end = |text: &str| -> String {
        text.trim_end_matches(|character: char| {
            character.is_whitespace()
                || matches!(
                    character,
                    ',' | '.' | ';' | ':' | '!' | '?' | '-' | '—' | '–'
                )
        })
        .to_string()
    };
    let mut changed = true;
    while changed {
        changed = false;
        text = trim_end(&text);
        let lower = text.to_lowercase();
        for tail in TAILS {
            if lower.ends_with(tail) {
                text.truncate(text.len() - tail.len());
                text = trim_end(&text);
                changed = true;
                break;
            }
        }
    }
    let mut changed_head = true;
    while changed_head {
        changed_head = false;
        let lower = text.to_lowercase();
        for head in HEADS {
            if lower.starts_with(head) {
                text = text[head.len()..].to_string();
                changed_head = true;
                break;
            }
        }
    }
    let head_trim = |text: &str| -> String {
        text.trim_start_matches(|character: char| {
            character.is_whitespace()
                || matches!(
                    character,
                    ',' | '.' | ';' | ':' | '!' | '?' | '-' | '—' | '–'
                )
        })
        .to_string()
    };
    let text = clip(&trim_end(&head_trim(&text)), RULE_LIMIT);
    (text
        .chars()
        .filter(|character| character.is_alphanumeric())
        .count()
        >= 2)
        .then_some(text)
}

fn matching_words(text: &str) -> Vec<String> {
    const IGNORED: &[&str] = &[
        "the", "and", "for", "with", "this", "that", "pressed", "clicked", "typed", "control",
        "window",
    ];
    text.to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| word.chars().count() >= 3 && !IGNORED.contains(word))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_state() -> TaskState {
        let mut state = TaskState::new("Set the background to grey and save");
        state.plan(&[
            "Open settings".to_string(),
            "Pick the background color".to_string(),
            "Save the document".to_string(),
        ]);
        state
    }

    #[test]
    fn pause_and_resume_keep_the_checkpoint_and_steps() {
        let mut state = memory_state();
        state.log_action("Settings", "click_control", "Pressed OK", true);
        assert!(state.pause());
        assert_eq!(state.status, Status::Paused);
        assert!(!state.pause());
        let checkpoint = state.checkpoint.clone().expect("checkpoint");
        assert_eq!(checkpoint.step, 1);
        assert!(checkpoint.note.contains("Pressed OK"));
        assert_eq!(state.steps[0].status, StepStatus::Done);
        assert_eq!(state.steps[1].status, StepStatus::Pending);
        assert!(state.resume());
        assert_eq!(state.status, Status::Running);
        assert!(!state.resume());
    }

    #[test]
    fn task_timing_records_the_start_and_finish() {
        let mut state = memory_state();
        assert!(state.started_at > 0);
        assert_eq!(state.finished_at, None);
        assert!(state.pause());
        assert_eq!(state.finished_at, None);
        assert!(state.resume());
        assert!(state.complete());
        assert!(state.finished_at.is_some_and(|at| at >= state.started_at));
    }

    #[test]
    fn session_rules_are_trimmed_deduplicated_and_kept() {
        let mut state = memory_state();
        assert!(state.add_rule("  use  grey  instead of blue "));
        assert!(!state.add_rule("Use grey instead of blue"));
        assert!(!state.add_rule(" "));
        assert_eq!(state.session_rules.len(), 1);
        assert_eq!(state.session_rules[0].text, "use grey instead of blue");
        let memory = state.memory(600);
        assert!(memory.contains("use grey instead of blue"));
        assert!(memory.contains("Open settings"));
        assert!(memory.contains("pending"));
    }

    #[test]
    fn a_correction_plus_continue_becomes_a_rule_and_a_resume() {
        let request = "não metas fundo azul, usa cinzento e continua";
        assert!(wants_resume(request));
        assert_eq!(
            rule_from_request(request).as_deref(),
            Some("não metas fundo azul, usa cinzento")
        );
        assert!(wants_resume("Continue."));
        assert_eq!(rule_from_request("Continue."), None);
        assert!(!wants_resume("Open Notepad and type hello"));
        assert_eq!(
            rule_from_request("usa cinzento, continua").as_deref(),
            Some("usa cinzento")
        );
    }

    #[test]
    fn resume_memory_is_compact_bounded_and_marks_completed_steps() {
        let mut state = memory_state();
        state.log_action("Settings", "click_control", "Pressed Settings", true);
        state.log_action("Settings", "click_control", "Pressed Background", true);
        state.add_rule("use grey");
        state.pause();
        let memory = state.memory(600);
        assert!(memory.chars().count() <= 600);
        assert!(memory.contains("Done steps"));
        assert!(memory.contains("Open settings"));
        assert!(memory.contains("Save the document(pending)"));
        assert!(state.memory(80).chars().count() <= 80);
        assert!(state.memory(0).is_empty());
    }

    #[test]
    fn memory_keeps_rules_and_remaining_steps_on_long_tasks() {
        let mut state = TaskState::new("Set the background to grey and save the document");
        let steps: Vec<String> = (0..8)
            .map(|index| format!("Step {index} {}", "x".repeat(120)))
            .collect();
        state.plan(&steps);
        for index in 0..6 {
            state.add_rule(&format!("Rule {index} {}", "y".repeat(200)));
        }
        state.log_action("Settings", "click_control", "Pressed Background", true);
        state.pause();
        let memory = state.memory(1000);
        assert!(memory.chars().count() <= 1000);
        assert!(memory.contains("Session rules:"));
        assert!(memory.contains("Rule 5"));
        assert!(memory.contains("Remaining steps:"));
        assert!(memory.contains("pending"));
        let mut bigger = TaskState::new("Set the background to grey and save the document");
        let steps: Vec<String> = (0..20)
            .map(|index| format!("Step {index} {}", "x".repeat(120)))
            .collect();
        bigger.plan(&steps);
        for index in 0..30 {
            bigger.add_rule(&format!("Rule {index} {}", "y".repeat(200)));
        }
        bigger.pause();
        let wide = bigger.memory(6000);
        assert!(wide.chars().count() <= 6000);
        assert!(wide.chars().count() > bigger.memory(1000).chars().count());
        assert!(wide.contains("Rule 29"));
        assert!(wide.contains("Remaining steps:"));
    }

    #[test]
    fn an_unrelated_action_is_logged_without_closing_a_step() {
        let mut state = memory_state();
        state.log_action("Calculator", "click_control", "Pressed Clear", true);
        assert_eq!(state.action_log.len(), 1);
        assert_eq!(state.steps[0].status, StepStatus::Pending);
        assert_eq!(state.position(), 0);
        state.log_action("", "click_control", "Pressed background", true);
        assert_eq!(state.steps[0].status, StepStatus::Pending);
        assert_eq!(state.steps[1].status, StepStatus::Done);
        assert_eq!(state.steps[2].status, StepStatus::Pending);
    }

    #[test]
    fn failed_actions_are_logged_and_marked_failed() {
        let mut state = memory_state();
        state.log_action("Settings", "press_key", "No control named Save", false);
        assert_eq!(state.action_log.len(), 1);
        assert_eq!(state.steps[0].status, StepStatus::Failed);
        assert_eq!(state.position(), 1);
        let memory = state.memory(600);
        assert!(memory.contains("failed"));
        state.stop_with("Stopped.");
        assert_eq!(state.status, Status::Stopped);
        assert!(!state.resume());
    }

    #[test]
    fn state_round_trips_through_json_atomically() {
        let mut state = memory_state();
        state.add_rule("use grey");
        state.log_action("Settings", "click_control", "Pressed OK", true);
        state.pause();
        let dir = std::env::temp_dir().join(format!("murmur-task-{}", std::process::id()));
        let file = dir.join("task.json");
        let _ = std::fs::remove_dir_all(&dir);
        state.save_to(&file).expect("save");
        let loaded = TaskState::load_from(&file).expect("load");
        assert_eq!(loaded, state);
        assert!(!dir.join("task.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finished_tasks_go_into_the_history_with_step_times() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let dir = std::env::temp_dir().join(format!("murmur-task-history-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        test_path(Some(dir.join("task.json")));
        let mut state = memory_state();
        state.log_action("Settings", "click_control", "Pressed Save", true);
        assert!(state.steps[0].seconds.is_some());
        assert!(state.steps[1].seconds.is_none());
        replace(state);
        assert!(set_status(|state| state.complete()));
        let list = history();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].goal, "Set the background to grey and save");
        assert!(list[0].finished_at.is_some());
        assert!(list[0].steps[0].seconds.is_some());
        replace(TaskState::new("Open Notepad"));
        assert!(set_status(|state| state.stop_with("Stopped.")));
        let list = history();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].goal, "Open Notepad");
        assert!(list[0].steps.iter().all(|step| step.seconds.is_none()));
        begin("Third task");
        assert_eq!(history().len(), 2);
        assert!(!dir.join("task_history.json.tmp").exists());
        forget();
        test_path(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stop_keeps_its_reason_in_the_history() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let dir = std::env::temp_dir().join(format!("murmur-task-stop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        test_path(Some(dir.join("task.json")));
        replace(TaskState::new("Delete the draft"));
        assert!(set_status(|state| state.stop_with("Stopped by you.")));
        let list = history();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].status, Status::Stopped);
        assert!(list[0]
            .checkpoint
            .as_ref()
            .is_some_and(|checkpoint| checkpoint.note == "Stopped by you."));
        forget();
        test_path(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_empty_or_broken_file_gives_no_task() {
        let dir = std::env::temp_dir().join(format!("murmur-task-bad-{}", std::process::id()));
        let file = dir.join("task.json");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(&file, b"not json").expect("write");
        assert!(TaskState::load_from(&file).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
