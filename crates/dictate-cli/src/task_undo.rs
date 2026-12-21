// SPDX-License-Identifier: AGPL-3.0-only
use std::sync::Mutex;

const KEPT: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Text { window: usize },
    Focus { previous: usize },
    Escape { window: usize },
}

static STACK: Mutex<Vec<Step>> = Mutex::new(Vec::new());

pub(crate) fn begin() {
    if let Ok(mut stack) = STACK.lock() {
        stack.clear();
    }
}

pub(crate) fn record(step: Step) {
    if let Ok(mut stack) = STACK.lock() {
        stack.push(step);
        if stack.len() > KEPT {
            stack.remove(0);
        }
    }
}

fn undo_with(
    stack: &mut Vec<Step>,
    keep: &dyn Fn() -> bool,
    apply: &mut dyn FnMut(&Step) -> Result<String, String>,
) -> Result<String, String> {
    if stack.is_empty() {
        return Err("There is no task action to undo.".to_string());
    }
    let mut steps = std::mem::take(stack);
    let mut notes: Vec<String> = Vec::new();
    let mut failure: Option<String> = None;
    while let Some(step) = steps.pop() {
        if !keep() {
            steps.push(step);
            failure = Some("The undo was stopped.".to_string());
            break;
        }
        match apply(&step) {
            Ok(note) => {
                if !notes.contains(&note) {
                    notes.push(note);
                }
            }
            Err(error) => {
                steps.push(step);
                failure = Some(error);
                break;
            }
        }
    }
    steps.append(stack);
    *stack = steps;
    let done = notes.len();
    match failure {
        Some(error) if done == 0 => Err(error),
        Some(error) => Err(format!(
            "Undid {} action(s) ({}), then stopped: {error}",
            done,
            notes.join(", ")
        )),
        None => Ok(format!(
            "Undid the last task ({} action{}: {}).",
            done,
            if done == 1 { "" } else { "s" },
            notes.join(", ")
        )),
    }
}

fn revert(step: &Step) -> Result<String, String> {
    match step {
        Step::Text { window } => {
            crate::insert::undo_text(*window)?;
            Ok("text".to_string())
        }
        Step::Focus { previous } => {
            if *previous == 0 {
                return Err("The previous window is not known.".to_string());
            }
            crate::desktop::focus(*previous)?;
            Ok("window".to_string())
        }
        Step::Escape { window } => {
            let front = crate::insert::foreground()
                .ok()
                .map(|(handle, _)| handle)
                .filter(|handle| *handle != 0)
                .unwrap_or(*window);
            crate::insert::press_key(front, 0x1B, crate::insert::KeyModifiers::default())?;
            Ok("dialog".to_string())
        }
    }
}

pub(crate) fn undo_last(keep: &dyn Fn() -> bool) -> Result<String, String> {
    let mut stack = STACK
        .lock()
        .map_err(|_| "The task undo stack could not be read.".to_string())?;
    undo_with(&mut stack, keep, &mut revert)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(window: usize) -> Step {
        Step::Text { window }
    }

    #[test]
    fn actions_are_undone_in_reverse_order() {
        let mut stack = vec![step(1), step(2), step(3)];
        let mut seen = Vec::new();
        let done = undo_with(&mut stack, &|| true, &mut |item| {
            if let Step::Text { window } = item {
                seen.push(*window);
            }
            Ok(format!("step{}", seen.len()))
        })
        .expect("undo");
        assert_eq!(seen, vec![3, 2, 1]);
        assert!(stack.is_empty());
        assert!(done.contains("3 actions"));
    }

    #[test]
    fn a_failed_step_stays_on_the_stack_for_a_later_try() {
        let mut stack = vec![step(1), step(2), step(3)];
        let error = undo_with(&mut stack, &|| true, &mut |item| match item {
            Step::Text { window } if *window == 2 => Err("blocked".to_string()),
            _ => Ok("text".to_string()),
        })
        .expect_err("must fail");
        assert!(error.contains("blocked"));
        assert_eq!(stack, vec![step(1), step(2)]);
    }

    #[test]
    fn an_empty_stack_says_there_is_nothing_to_undo() {
        let mut stack = Vec::new();
        assert!(undo_with(&mut stack, &|| true, &mut |_| Ok("x".to_string())).is_err());
    }

    #[test]
    fn stopping_halfway_keeps_the_remaining_steps() {
        let mut stack = vec![step(1), step(2)];
        let mut calls = 0;
        let error = undo_with(&mut stack, &|| true, &mut |_| {
            calls += 1;
            if calls == 1 {
                Ok("text".to_string())
            } else {
                Err("stopped".to_string())
            }
        })
        .expect_err("must fail");
        assert!(error.contains("Undid 1 action"));
        assert_eq!(stack, vec![step(1)]);
    }
}
