// SPDX-License-Identifier: AGPL-3.0-only
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

mod changes;
pub(crate) use changes::*;
mod text;
pub(crate) use text::*;
mod hooks;
pub(crate) use hooks::*;
mod rewrite;
pub(crate) use rewrite::*;
mod commands;
pub(crate) use commands::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("dictate-cleanup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn python() -> Option<String> {
        let program = std::env::var("DICTATE_PYTHON").unwrap_or_else(|_| "python".to_string());
        let ready = crate::quiet::command(&program)
            .arg("--version")
            .output()
            .is_ok();
        if ready {
            Some(program)
        } else {
            None
        }
    }

    fn script(folder: &Path, name: &str, body: &str) -> String {
        let path = folder.join(name);
        fs::write(&path, body).unwrap();
        path.to_string_lossy().to_string()
    }

    #[test]
    fn a_hesitation_goes_and_the_sentence_is_recorded() {
        let cleaned = clean("good uh morning", "en");
        assert_eq!(cleaned.text, "Good morning.");
        assert_eq!(
            cleaned
                .changes
                .iter()
                .map(|change| change.rule)
                .collect::<Vec<_>>(),
            vec!["hesitation", "sentence"]
        );
        assert_eq!(cleaned.changes[0].before, "uh");
    }

    #[test]
    fn a_profile_that_keeps_the_punctuation_leaves_the_end_alone() {
        let cleaned = clean_more("good morning", "en", "off", &[]);
        assert_eq!(cleaned.text, "good morning");
        assert!(cleaned.changes.is_empty());
        assert_eq!(
            clean_more("good , morning", "en", "off", &[]).text,
            "good , morning"
        );
        assert_eq!(
            clean_more("good , morning", "en", "auto", &[]).text,
            "Good, morning."
        );
        assert_eq!(clean("good morning", "en").text, "Good morning.");
    }

    #[test]
    fn um_is_a_word_in_portuguese_and_a_hesitation_in_english() {
        assert_eq!(clean("um cafe por favor", "pt").text, "Um cafe por favor.");
        assert_eq!(clean("um cafe", "en").text, "Cafe.");
    }

    #[test]
    fn a_stutter_on_a_short_word_collapses_but_emphasis_stays() {
        assert_eq!(clean("the the meeting", "en").text, "The meeting.");
        assert_eq!(
            clean("it was very very good", "en").text,
            "It was very very good."
        );
        assert_eq!(clean("that that is fine", "en").text, "That that is fine.");
    }

    #[test]
    fn a_lowercase_pronoun_becomes_capital_i() {
        let cleaned = clean("i think i'm late", "en");
        assert_eq!(cleaned.text, "I think I'm late.");
        assert!(cleaned
            .changes
            .iter()
            .any(|change| change.rule == "pronoun"));
        assert_eq!(clean("i think", "pt").text, "I think.");
    }

    #[test]
    fn backtrack_also_runs_when_cleanup_is_off() {
        let cleaned = backtrack("send friday scratch that monday");
        assert_eq!(cleaned.text, "monday");
        assert_eq!(cleaned.changes[0].rule, "backtrack");
        assert_eq!(backtrack("all done never mind").text, "");
    }

    #[test]
    fn scratch_that_drops_the_retracted_part() {
        let cleaned = clean("send it on friday scratch that monday", "en");
        assert_eq!(cleaned.text, "Monday.");
        assert!(cleaned
            .changes
            .iter()
            .any(|change| change.rule == "backtrack"));
        assert_eq!(clean("esquece isso manda ja", "pt").text, "Manda ja.");
    }

    #[test]
    fn shouting_becomes_a_sentence() {
        assert_eq!(clean("HELLO WORLD", "en").text, "Hello world.");
        assert_eq!(clean("OI TUDO BEM", "pt").text, "Oi tudo bem.");
        assert_eq!(clean("Hello World", "en").text, "Hello World.");
    }

    #[test]
    fn a_space_before_punctuation_goes() {
        let cleaned = clean("hello , world !", "en");
        assert_eq!(cleaned.text, "Hello, world!");
        assert!(cleaned
            .changes
            .iter()
            .any(|change| change.rule == "spacing"));
    }

    #[test]
    fn french_keeps_its_space_before_a_question_mark() {
        assert_eq!(clean("quoi ?", "fr").text, "Quoi ?");
        assert_eq!(clean("oui , bien", "fr").text, "Oui, bien.");
    }

    #[test]
    fn doubled_and_trailing_spaces_go() {
        assert_eq!(
            clean("hello   world ", "en"),
            Cleaned {
                text: "Hello world.".to_string(),
                changes: vec![Change::new("sentence", "hello world", "Hello world.")],
            }
        );
    }

    #[test]
    fn a_word_the_person_named_is_dropped() {
        let fillers = vec!["basically".to_string()];
        let cleaned = clean_more("It is basically the same file.", "en", "auto", &fillers);
        assert_eq!(cleaned.text, "It is the same file.");
        assert!(cleaned.changes.iter().any(|change| change.rule == "filler"));
    }

    #[test]
    fn a_phrase_the_person_named_is_dropped_whole() {
        let fillers = vec!["you know".to_string()];
        let cleaned = clean_more("Send it you know today.", "en", "auto", &fillers);
        assert_eq!(cleaned.text, "Send it today.");
    }

    #[test]
    fn an_empty_filler_list_changes_nothing() {
        assert_eq!(
            clean_more("Same words.", "en", "auto", &[]).text,
            "Same words."
        );
    }

    #[test]
    fn punctuation_and_casing_switches_are_respected() {
        let quiet = dictate_core::settings::Config {
            apply_corrections: false,
            ..Default::default()
        };
        assert_eq!(
            clean_with("good , morning   world", "en", "auto", &[], &quiet).text,
            "good , morning   world"
        );
        assert_eq!(
            clean_with("ALL CAPS , TEXT", "en", "auto", &[], &quiet).text,
            "ALL CAPS , TEXT"
        );
        let named = dictate_core::settings::Config {
            remove_fillers: false,
            ..Default::default()
        };
        assert_eq!(
            clean_with("uh, hello", "en", "auto", &[], &named).text,
            "Uh, hello."
        );
    }

    #[test]
    fn a_clean_sentence_is_left_alone_and_the_second_pass_changes_nothing() {
        let once = clean("Hello world.", "en");
        assert_eq!(once.text, "Hello world.");
        assert!(once.changes.is_empty(), "{:?}", once.changes);
        let twice = clean(&once.text, "en");
        assert_eq!(twice.text, once.text);
        assert!(twice.changes.is_empty(), "{:?}", twice.changes);
    }

    #[test]
    fn the_reply_carries_at_most_eight_changes_and_clips_them() {
        let long = "hello ".to_string() + &"a a ".repeat(30);
        let cleaned = clean(&long, "en");
        let json = as_json(&cleaned.changes);
        let rows: Vec<serde_json::Value> = serde_json::from_str(&json).unwrap();
        assert!(rows.len() <= 8, "{json}");
        assert!(rows.is_empty() || rows[0]["before"].as_str().unwrap().chars().count() <= 80);
    }

    #[test]
    fn a_hook_rewrites_the_text_and_the_change_is_recorded() {
        let Some(python) = python() else {
            return;
        };
        let folder = scratch("rewrite");
        let path = script(
            &folder,
            "hook.py",
            "import sys\ntext = sys.stdin.read()\nsys.stdout.write(text.replace('pallo', 'Dictate'))\n",
        );
        let command = format!("{python} {path}");
        assert_eq!(
            run("hello pallo", &command, Duration::from_secs(10)),
            Some("hello Dictate".to_string())
        );
        let cleaned = with_hook(
            clean("hello pallo", "en"),
            Some(&command),
            Duration::from_secs(10),
        );
        assert_eq!(cleaned.text, "Hello Dictate.");
        assert_eq!(cleaned.changes.last().unwrap().rule, "hook");
        assert_eq!(cleaned.changes.last().unwrap().before, "Hello pallo.");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_failing_hook_leaves_the_text_the_rules_left() {
        let Some(python) = python() else {
            return;
        };
        let folder = scratch("failing");
        let path = script(&folder, "fail.py", "import sys\nsys.exit(1)\n");
        let command = format!("{python} {path}");
        let cleaned = with_hook(
            clean("good morning", "en"),
            Some(&command),
            Duration::from_secs(10),
        );
        assert_eq!(cleaned.text, "Good morning.");
        assert!(cleaned.changes.iter().all(|change| change.rule != "hook"));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_hook_that_writes_nothing_pastes_nothing() {
        let Some(python) = python() else {
            return;
        };
        let folder = scratch("empty");
        let path = script(&folder, "empty.py", "import sys\nsys.stdin.read()\n");
        let command = format!("{python} {path}");
        assert_eq!(run("hello", &command, Duration::from_secs(10)), None);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_hook_past_the_limit_is_killed_and_the_text_stays() {
        let Some(python) = python() else {
            return;
        };
        let folder = scratch("slow");
        let path = script(
            &folder,
            "slow.py",
            "import sys, time\nsys.stdin.read()\ntime.sleep(30)\n",
        );
        let command = format!("{python} {path}");
        let started = std::time::Instant::now();
        let cleaned = with_hook(
            clean("good morning", "en"),
            Some(&command),
            Duration::from_millis(200),
        );
        assert!(started.elapsed() < Duration::from_secs(10));
        assert_eq!(cleaned.text, "Good morning.");
        assert!(cleaned.changes.iter().all(|change| change.rule != "hook"));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn no_hook_changes_nothing() {
        let cleaned = clean("good morning", "en");
        assert_eq!(with_hook(cleaned.clone(), None, HOOK_TIMEOUT), cleaned);
    }
}
