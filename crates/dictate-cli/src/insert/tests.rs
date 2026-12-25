// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

#[test]
fn every_dictate_process_counts_as_own() {
    assert!(own_name("dictate"));
    assert!(own_name("dictate-app"));
    assert!(own_name("dictate-engine"));
    assert!(own_name("murmur"));
    assert!(own_name("Dictate-App"));
    assert!(!own_name("notepad"));
    assert!(!own_name("chrome"));
}

#[cfg(windows)]
#[test]
fn the_keyboard_input_matches_the_system_size() {
    assert_eq!(std::mem::size_of::<win::Input>(), 40);
}

#[cfg(windows)]
#[test]
fn a_letter_becomes_one_sixteen_bit_unit() {
    let encoded: Vec<u16> = "ã".encode_utf16().collect();
    assert_eq!(encoded, vec![0x00E3]);
}

#[cfg(windows)]
#[test]
fn one_press_and_one_release_are_queued_per_unit() {
    let pressed = win::Input::unicode(0x00E3, false);
    let released = win::Input::unicode(0x00E3, true);
    assert_eq!(pressed.kind, 1);
    assert_ne!(unsafe { pressed.union.keyboard.flags }, unsafe {
        released.union.keyboard.flags
    });
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
#[test]
fn other_platforms_say_what_is_missing() {
    let error = type_text(0, "olá").unwrap_err();
    assert!(error.contains("no way to type"));
}

#[test]
fn an_applescript_keystroke_escapes_quotes_and_backslashes() {
    let script = applescript_for("Diz \"olá\" \\ adeus");
    assert!(script.starts_with("tell application \"System Events\""));
    assert!(script.contains("keystroke \"Diz \\\"olá\\\" \\\\ adeus\""));
}

#[test]
fn replacement_without_a_matching_record_changes_nothing() {
    assert!(replace_recorded(0, "previous", "next").is_err());
}

#[test]
fn extending_without_a_matching_record_changes_nothing() {
    assert!(extend_recorded(0, "previous", "previous words").is_err());
}

#[test]
fn only_the_added_words_are_typed() {
    assert_eq!(added_text("bom", "bom dia"), Some(" dia"));
    assert_eq!(added_text("bom dia", "bom dia"), Some(""));
    assert_eq!(added_text("bom dia", "boa noite"), None);
}

#[test]
fn undo_with_nothing_typed_says_so() {
    assert!(undo_last().is_err());
}

#[test]
fn undo_over_a_cleanup_restores_the_words_before_it() {
    let cleaned = Record {
        target: 7,
        text: "Clean sentence.".to_string(),
        previous: Some("raw  words, uh sentence".to_string()),
    };
    let (gone, back, next) = undo_step(&cleaned);
    assert_eq!(gone, "Clean sentence.");
    assert_eq!(back.as_deref(), Some("raw  words, uh sentence"));
    let record = next.expect("undo over a cleanup keeps the cleaned text for redo");
    assert_eq!(record.text, "raw  words, uh sentence");
    let (gone, back, next) = undo_step(&record);
    assert_eq!(gone, "raw  words, uh sentence");
    assert_eq!(back.as_deref(), Some("Clean sentence."));
    assert_eq!(
        next.expect("a second toggle stays available").text,
        "Clean sentence."
    );
}

#[test]
fn undo_over_a_plain_insert_only_deletes() {
    let fresh = Record {
        target: 7,
        text: "Typed words.".to_string(),
        previous: None,
    };
    let (gone, back, next) = undo_step(&fresh);
    assert_eq!(gone, "Typed words.");
    assert!(back.is_none());
    assert!(next.is_none());
}

#[test]
fn a_newline_becomes_a_return_key() {
    let script = applescript_for("primeira\nsegunda");
    assert_eq!(script.matches("keystroke").count(), 2);
    assert!(script.contains("key code 36"));
}

#[test]
fn the_pointer_glide_eases_out_to_the_target() {
    assert_eq!(cursor_eased(0, 10), 0.0);
    assert_eq!(cursor_eased(10, 10), 1.0);
    let first = cursor_eased(1, 10);
    let last = cursor_eased(10, 10) - cursor_eased(9, 10);
    assert!(first > 0.2, "the glide starts fast: {first}");
    assert!(first > last, "the glide slows down near the target");
    assert!(
        cursor_eased(5, 10) > 0.5,
        "most of the distance is done early"
    );
}

#[test]
fn a_point_covered_by_another_app_window_is_rejected() {
    assert!(occlusion_verdict(10, 100, 10, 100, "Notepad", false).is_ok());
    assert!(occlusion_verdict(10, 100, 30, 100, "Notepad popup", false).is_ok());
    assert!(occlusion_verdict(10, 100, 30, 200, "Murmur overlay", true).is_ok());
    assert!(occlusion_verdict(10, 100, 0, 0, "", false).is_ok());
    let blocked =
        occlusion_verdict(10, 100, 30, 200, "Update available", false).expect_err("covered");
    assert!(blocked.contains("Update available"));
    assert!(blocked.contains("covered"));
    let unnamed = occlusion_verdict(10, 100, 30, 200, "", false).expect_err("covered");
    assert!(unnamed.contains("another window"));
}
