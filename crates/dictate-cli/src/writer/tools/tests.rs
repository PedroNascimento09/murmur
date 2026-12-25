// SPDX-License-Identifier: AGPL-3.0-only

use super::{guide_blocked, Call, Outcome, RunState, Tool};

#[test]
fn empty_type_text_tells_how_to_clear_a_field() {
    let call = Call::parse(r#"{"tool":"type_text","text":"   "}"#).unwrap();
    let mut state = RunState::new(Some(1), "escreve uma carta");
    let outcome = call.execute(&mut state, &|| true);
    assert!(matches!(
        outcome,
        super::Outcome::Failed(error)
            if error.contains("non-empty") && error.contains("ctrl+a")
    ));
}

#[test]
fn click_mark_parses_a_numeric_or_string_id() {
    let numeric = Call::parse(r#"{"tool":"click_mark","args":{"id":3}}"#).unwrap();
    assert_eq!(numeric.tool, Tool::ClickMark);
    let text = Call::parse(r##"{"tool":"click_mark","args":{"id":"#7"}}"##).unwrap();
    assert_eq!(text.tool, Tool::ClickMark);
    assert_eq!(numeric.action_name(), "click_mark");
    assert!(numeric.is_mutation());
}

#[test]
fn guide_blocked_message_names_the_action_and_the_setting() {
    let message = guide_blocked("Pressing \"Save\"");
    assert!(message.contains("Guide mode is on"));
    assert!(message.contains("Pressing \"Save\""));
    assert!(message.contains("Turn off Guide mode"));
}

#[test]
fn dry_run_blocks_actions_and_lets_reads_through() {
    let click = Call::parse(r#"{"tool":"click_control","args":{"name":"Save"}}"#).unwrap();
    let blocked = click.dry_run_block(true).expect("dry run blocks a click");
    match blocked {
        Outcome::Reply(text) => {
            assert!(text.starts_with("Dry run: I would"));
            assert!(text.contains("save"));
            assert!(text.contains("Nothing was done"));
        }
        _ => panic!("dry run must reply, not act"),
    }
    let read = Call::parse(r#"{"tool":"list_windows","args":{}}"#).unwrap();
    assert!(read.dry_run_block(true).is_none());
    assert!(click.dry_run_block(false).is_none());
}

#[test]
fn desktop_tools_parse_with_clear_labels_and_action_kinds() {
    let list = Call::parse(r#"{"tool":"list_windows","args":{}}"#).unwrap();
    assert_eq!(list.tool, Tool::ListWindows);
    assert!(list.label().contains("open windows"));
    assert!(!list.is_action());
    assert!(!list.is_acting());

    let focus = Call::parse(r#"{"tool":"focus_window","args":{"name":"Notepad"}}"#).unwrap();
    assert_eq!(focus.label(), "Switching to \"Notepad\"");
    assert!(focus.is_action());
    assert!(focus.is_acting());

    let open = Call::parse(r#"{"tool":"open","args":{"app":"notepad"}}"#).unwrap();
    assert_eq!(open.label(), "Opening \"notepad\"");
    assert!(open.is_action());

    let wait = Call::parse(r#"{"tool":"wait","args":{"seconds":1}}"#).unwrap();
    assert_eq!(wait.tool, Tool::Wait);
    assert_eq!(wait.wait_seconds(), 1.0);
    let capped = Call::parse(r#"{"tool":"wait","args":{"seconds":60}}"#).unwrap();
    assert_eq!(capped.wait_seconds(), 5.0);
    let batch_wait = Call::parse(
        r#"{"tool":"batch","actions":[{"tool":"wait","seconds":2},{"tool":"wait","seconds":3}]}"#,
    )
    .unwrap();
    assert_eq!(batch_wait.wait_seconds(), 5.0);
    assert!(!wait.is_action());
    assert!(wait.is_acting());
    let plan =
        Call::parse(r#"{"tool":"plan","args":{"steps":["Open settings","Pick grey","Save"]}}"#)
            .unwrap();
    assert_eq!(plan.tool, Tool::Plan);
    assert_eq!(plan.action_name(), "plan");
    assert!(!plan.is_action());
    assert!(!plan.is_acting());
    let parsed = match plan.execute(&mut RunState::new(None, "task"), &|| true) {
        super::Outcome::Plan(steps) => steps,
        other => panic!("unexpected plan outcome: {other:?}"),
    };
    assert_eq!(parsed, vec!["Open settings", "Pick grey", "Save"]);
    let stopped = Call::parse(r#"{"tool":"wait","args":{"seconds":5}}"#).unwrap();
    let started = std::time::Instant::now();
    let outcome = stopped.execute(&mut RunState::new(None, "wait"), &|| false);
    assert!(matches!(outcome, super::Outcome::Failed(_)));
    assert!(started.elapsed() < std::time::Duration::from_millis(300));
    assert_eq!(
        super::annotation_label("  one two\nthree four five six seven eight "),
        "one two three four five six"
    );
    assert!(super::annotation_label("").is_empty());
    let annotate = Call::parse(r#"{"tool":"annotate","args":{"x":10,"y":20,"width":80,"height":30,"label":"Save the file now"}}"#).unwrap();
    assert_eq!(annotate.tool, Tool::Annotate);
    assert!(annotate.is_acting());
    assert!(!annotate.is_action());
    assert!(!annotate.clears_annotations());
    let clear = Call::parse(r#"{"tool":"clear_annotations","args":{}}"#).unwrap();
    assert_eq!(clear.tool, Tool::ClearAnnotations);
    assert!(clear.is_acting());
    let focus = Call::parse(r#"{"tool":"focus_window","args":{"name":"Notepad"}}"#).unwrap();
    assert!(focus.clears_annotations());
    assert!(Call::parse(r#"{"tool":"delete_everything","args":{}}"#).is_none());
    assert!(Call::parse(r#"{"tool":"screen_note","args":{}}"#).is_some());
    let _state = RunState::new(None, "open notepad");
}

#[test]
fn screen_note_builds_a_click_through_note_scene() {
    let call = Call::parse(
        r#"{"tool":"screen_note","args":{"title":"Recipe","lines":["Flour","Eggs","Flour",""],"persist":true}}"#,
    )
    .unwrap();
    assert_eq!(call.tool, Tool::ScreenNote);
    assert_eq!(call.action_name(), "screen_note");
    assert!(call.is_acting());
    assert!(!call.is_action());
    assert!(!call.clears_annotations());
    let outcome = call.execute(&mut RunState::new(None, "recipe"), &|| true);
    match outcome {
        super::Outcome::Annotate(scene) => {
            assert_eq!(scene["note"]["title"], "Recipe");
            assert_eq!(scene["note"]["lines"][0], "Flour");
            assert_eq!(scene["note"]["lines"].as_array().unwrap().len(), 2);
            assert_eq!(scene["note"]["persist"], true);
            assert_eq!(scene["seconds"], 900);
            assert!(scene["items"].as_array().unwrap().is_empty());
            assert!(scene["obstacles"].as_array().unwrap().is_empty());
        }
        other => panic!("unexpected screen_note outcome: {other:?}"),
    }
    let empty =
        Call::parse(r#"{"tool":"screen_note","args":{"title":"  ","lines":[""," "]}}"#).unwrap();
    assert!(matches!(
        empty.execute(&mut RunState::new(None, "note"), &|| true),
        super::Outcome::Failed(_)
    ));
}

#[test]
fn vision_search_and_click_tools_parse_and_stay_off_the_mutation_budget() {
    let search = Call::parse(r#"{"tool":"web_search","args":{"query":"exact quote"}}"#).unwrap();
    assert_eq!(search.tool, Tool::WebSearch);
    assert!(!search.is_action());
    assert!(!search.is_acting());
    let read = Call::parse(
        r#"{"tool":"read_url","args":{"url":"https://example.com/a","query":"quote"}}"#,
    )
    .unwrap();
    assert_eq!(read.tool, Tool::ReadUrl);
    assert!(!read.is_action());
    assert_eq!(read.target(), "https://example.com/a");
    let image =
        Call::parse(r#"{"tool":"find_image","args":{"query":"red panda","path":"Desktop"}}"#)
            .unwrap();
    assert_eq!(image.tool, Tool::FindImage);
    assert!(image.is_action());
    assert_eq!(image.label(), "Finding an image of \"red panda\"");
    let inspect =
        Call::parse(r#"{"tool":"inspect_screen","args":{"question":"what colour?"}}"#).unwrap();
    assert_eq!(inspect.tool, Tool::InspectScreen);
    assert!(!inspect.is_action());
    let click = Call::parse(r#"{"tool":"click_at","args":{"x":120,"y":80}}"#).unwrap();
    assert_eq!(click.tool, Tool::ClickAt);
    assert!(click.is_mutation());
    assert!(click.is_action());
    assert_eq!(click.target(), "window");
    let circle = Call::parse(
        r#"{"tool":"annotate","args":{"x":10,"y":20,"width":80,"height":30,"label":"Play","shape":"circle"}}"#,
    )
    .unwrap();
    assert_eq!(circle.shape_arg(), "circle");
    let square = Call::parse(
        r#"{"tool":"annotate","args":{"x":10,"y":20,"width":80,"height":30,"label":"Play"}}"#,
    )
    .unwrap();
    assert_eq!(square.shape_arg(), "box");
}

#[test]
fn sketch_keeps_short_polylines_and_drops_bad_points() {
    let call =
        Call::parse(r#"{"tool":"sketch","args":{"lines":[[[10,20],[30,40],[20000,5]],[[1,2]]]}}"#)
            .unwrap();
    assert_eq!(call.action_name(), "sketch");
    assert!(call.is_acting());
    assert!(!call.is_action());
    let lines = super::sketch_lines(&call.args);
    assert_eq!(lines, vec![vec![[10.0, 20.0], [30.0, 40.0]]]);
}

#[test]
fn computer_tools_parse_and_only_writes_and_commands_count_as_mutations() {
    for (raw, tool) in [
        (
            r#"{"tool":"run_command","args":{"command":"Get-Date","timeout":5}}"#,
            Tool::RunCommand,
        ),
        (
            r#"{"tool":"read_file","args":{"path":"Desktop/notes.txt"}}"#,
            Tool::ReadFile,
        ),
        (
            r#"{"tool":"write_file","args":{"path":"Desktop/notes.txt","text":"hi","append":true}}"#,
            Tool::WriteFile,
        ),
        (
            r#"{"tool":"list_folder","args":{"path":"downloads"}}"#,
            Tool::ListFolder,
        ),
    ] {
        let call = Call::parse(raw).unwrap();
        assert_eq!(call.tool, tool);
        assert!(call.is_acting());
    }
    let command = Call::parse(r#"{"tool":"run_command","args":{"command":"Get-Date"}}"#).unwrap();
    assert!(command.is_mutation());
    assert!(command.label().contains("Get-Date"));
    let write =
        Call::parse(r#"{"tool":"write_file","args":{"path":"Desktop/notes.txt","text":"hi"}}"#)
            .unwrap();
    assert!(write.is_mutation());
    assert!(write.is_action());
    let read = Call::parse(r#"{"tool":"read_file","args":{"path":"Desktop/notes.txt"}}"#).unwrap();
    assert!(!read.is_mutation());
    assert!(!read.is_action());
    let list = Call::parse(r#"{"tool":"list_folder","args":{}}"#).unwrap();
    assert!(!list.is_action());
    let right_click =
        Call::parse(r#"{"tool":"click_at","args":{"x":10,"y":20,"button":"right","count":2}}"#)
            .unwrap();
    assert_eq!(right_click.label(), "Right-clicking twice at 10, 20");
    let bad_button =
        Call::parse(r#"{"tool":"click_at","args":{"x":10,"y":20,"button":"middle"}}"#).unwrap();
    let mut state = RunState::new(None, "click it");
    assert!(matches!(
        bad_button.execute(&mut state, &|| true),
        super::Outcome::Failed(message) if message.contains("left or right")
    ));
    let bad_count = Call::parse(r#"{"tool":"click_at","args":{"x":10,"y":20,"count":3}}"#).unwrap();
    assert!(matches!(
        bad_count.execute(&mut state, &|| true),
        super::Outcome::Failed(message) if message.contains("count must be 1 or 2")
    ));
}

#[test]
fn drag_search_and_remind_parse_with_their_kinds_and_labels() {
    let drag = Call::parse(r#"{"tool":"drag","args":{"x1":10,"y1":20,"x2":110,"y2":20}}"#).unwrap();
    assert_eq!(drag.tool, Tool::Drag);
    assert!(drag.is_mutation());
    assert!(drag.is_action());
    assert_eq!(drag.label(), "Dragging from 10, 20 to 110, 20");
    assert_eq!(drag.target(), "window");
    let mut state = RunState::new(None, "drag it");
    assert!(matches!(
        drag.execute(&mut state, &|| true),
        super::Outcome::Failed(message) if message.contains("no window") || message.contains("Screen actions are off")
    ));
    let bad_drag =
        Call::parse(r#"{"tool":"drag","args":{"x1":10,"y1":20,"x2":200000,"y2":20}}"#).unwrap();
    assert!(matches!(
        bad_drag.execute(&mut state, &|| true),
        super::Outcome::Failed(message) if message.contains("outside the screen")
    ));
    let missing = Call::parse(r#"{"tool":"drag","args":{"x1":10}}"#).unwrap();
    assert!(matches!(
        missing.execute(&mut state, &|| true),
        super::Outcome::Failed(message) if message.contains("needs x1")
    ));
    let search =
        Call::parse(r#"{"tool":"search_files","args":{"query":"contract","path":"Documents"}}"#)
            .unwrap();
    assert_eq!(search.tool, Tool::SearchFiles);
    assert!(!search.is_mutation());
    assert!(!search.is_action());
    assert!(search.is_acting());
    assert_eq!(search.label(), "Searching files for \"contract\"");
    let remind =
        Call::parse(r#"{"tool":"remind","args":{"seconds":600,"text":"call Ana"}}"#).unwrap();
    assert_eq!(remind.tool, Tool::Remind);
    assert!(!remind.is_action());
    assert!(remind.is_acting());
    assert_eq!(remind.label(), "Setting a reminder: \"call Ana\"");
}

#[test]
fn batch_and_dense_control_ids_parse_without_the_model() {
    let call = Call::parse(
        r#"{"tool":"batch","actions":[{"tool":"click_control","id":2},{"tool":"type_text","text":"Ola"},{"tool":"press_key","keys":"tab"}]}"#,
    )
    .unwrap();
    assert_eq!(call.tool, Tool::Batch);
    assert!(call.is_batch());
    let inner = call.inner_calls();
    assert_eq!(inner.len(), 3);
    assert_eq!(inner[0].tool, Tool::ClickControl);
    assert_eq!(inner[0].target(), "#2");
    assert!(inner[0].label().contains("#2"));
    assert_eq!(call.action_count(), 3);
    assert_eq!(call.navigation_count(), 0);
    assert!(call.is_mutation());
    assert!(call.is_acting());
    assert_eq!(call.action_name(), "batch");
    assert_eq!(call.label(), "Running 3 actions in one batch");

    let array =
        Call::parse_many(r#"[{"tool":"click_control","id":1},{"tool":"type_text","text":"hi"}]"#)
            .unwrap();
    assert_eq!(array.len(), 2);
    assert!(Call::parse_many(r#"[{"tool":"batch","actions":[]}]"#).is_none());
    let nested =
        Call::parse(r#"{"tool":"batch","actions":[{"tool":"batch","actions":[]}]}"#).unwrap();
    assert!(matches!(
        nested.execute(&mut RunState::new(None, "x"), &|| true),
        super::Outcome::Failed(message) if message.contains("cannot contain")
    ));
    let dangerous =
        Call::parse(r#"{"tool":"batch","actions":[{"tool":"run_command","command":"calc"}]}"#)
            .unwrap();
    assert!(matches!(
        dangerous.execute(&mut RunState::new(None, "x"), &|| true),
        super::Outcome::Failed(message) if message.contains("only accepts quick actions")
    ));
    let empty = Call::parse(r#"{"tool":"batch","actions":[]}"#).unwrap();
    assert!(matches!(
        empty.execute(&mut RunState::new(None, "x"), &|| true),
        super::Outcome::Failed(message) if message.contains("at least one")
    ));
    let steps: Vec<serde_json::Value> = (0..17)
        .map(|_| serde_json::json!({"tool":"wait","seconds":1}))
        .collect();
    let too_many =
        Call::parse(&serde_json::json!({"tool":"batch","actions":steps}).to_string()).unwrap();
    assert!(matches!(
        too_many.execute(&mut RunState::new(None, "x"), &|| true),
        super::Outcome::Failed(message) if message.contains("at most 16")
    ));
}

#[test]
fn batch_guard_aborts_when_foreground_window_changes_or_user_stops() {
    use std::cell::Cell;
    let actions = vec![
        Call::parse(r#"{"tool":"click_control","id":1}"#).unwrap(),
        Call::parse(r#"{"tool":"type_text","text":"hello"}"#).unwrap(),
        Call::parse(r#"{"tool":"press_key","keys":"tab"}"#).unwrap(),
    ];
    let mut state = RunState::new(Some(1), "fill the form");
    let foreground = Cell::new(Some(10usize));
    let ran = Cell::new(0usize);
    let result = super::run_batch(
        &actions,
        &mut state,
        &|| true,
        &|| foreground.get(),
        &mut |action, _| {
            let index = ran.get();
            ran.set(index + 1);
            if index == 0 {
                foreground.set(None);
            }
            super::Outcome::Reply(format!("did {}", action.action_name()))
        },
    );
    match result {
        super::Outcome::Reply(text) => {
            assert!(text.contains("did click_control"), "{text}");
            assert!(text.contains("window in front changed"), "{text}");
            assert!(!text.contains("type_text"), "{text}");
            assert!(!text.contains("press_key"), "{text}");
        }
        other => panic!("unexpected batch outcome: {other:?}"),
    }
    assert_eq!(ran.get(), 1);

    let two = vec![
        Call::parse(r#"{"tool":"wait","seconds":1}"#).unwrap(),
        Call::parse(r#"{"tool":"wait","seconds":1}"#).unwrap(),
    ];
    let turns = Cell::new(0usize);
    let step = Cell::new(0usize);
    let keep = || {
        let current = turns.get();
        turns.set(current + 1);
        current == 0
    };
    let stopped = super::run_batch(&two, &mut state, &keep, &|| Some(10), &mut |_, _| {
        step.set(step.get() + 1);
        super::Outcome::Reply("waited".to_string())
    });
    assert!(matches!(
        stopped,
        super::Outcome::Failed(message) if message.contains("Stopped the batch after 1 of 2 actions")
    ));
    assert_eq!(step.get(), 1);
}

#[test]
fn browser_tabs_are_normal_controls_and_window_buttons_need_a_request() {
    assert!(super::browser_chrome_refusal(
        "Abre uma página do Ronaldo",
        "tab",
        "Ronaldo - Google Chrome"
    )
    .is_none());
    assert!(
        super::browser_chrome_refusal("Abre uma página do Ronaldo", "button", "Nova aba").is_none()
    );
    assert!(
        super::browser_chrome_refusal("Abre uma página do Ronaldo", "button", "Maximizar")
            .is_some()
    );
    assert!(
        super::browser_chrome_refusal("Abre uma página do Ronaldo", "button", "Anterior").is_some()
    );
    assert!(super::browser_chrome_refusal(
        "Abre uma página do Ronaldo",
        "button",
        "Recarregar página"
    )
    .is_some());
    assert!(super::browser_chrome_refusal("Maximiza a janela", "button", "Maximizar").is_none());
    assert!(super::browser_chrome_refusal("Clica em Enviar", "button", "Enviar").is_none());
    assert!(
        super::browser_chrome_refusal("Abre uma página do Facebook", "button", "Anterior")
            .is_some()
    );
    assert!(super::browser_chrome_refusal("Clica em Anterior", "button", "Anterior").is_none());
}

#[test]
fn inspect_screen_region_needs_four_screen_numbers() {
    let valid = super::Call::parse(
        r#"{"tool":"inspect_screen","args":{"question":"read it","region":"10,20,300,200","seconds_ago":5}}"#,
    )
    .expect("a call");
    assert_eq!(
        super::region_arg(&valid.args),
        Ok(Some(crate::screen::Rect {
            x: 10,
            y: 20,
            width: 300,
            height: 200,
        }))
    );
    let plain =
        super::Call::parse(r#"{"tool":"inspect_screen","args":{"question":"what is this?"}}"#)
            .expect("a call");
    assert_eq!(super::region_arg(&plain.args), Ok(None));
    for bad in [
        r#"{"region":"10,20,300"}"#,
        r#"{"region":"10,20,0,200"}"#,
        r#"{"region":"a,b,c,d"}"#,
        r#"{"region":4000000000000}"#,
    ] {
        let args: serde_json::Value = serde_json::from_str(bad).expect("json");
        assert!(super::region_arg(&args).is_err(), "{bad}");
    }
}
