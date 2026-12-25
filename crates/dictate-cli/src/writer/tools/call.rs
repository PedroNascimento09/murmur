// SPDX-License-Identifier: AGPL-3.0-only
use super::helpers::*;

mod exec;

pub(super) const NOTE_LIMIT: usize = 4000;
pub(super) const COPY_LIMIT: usize = 20_000;
pub(super) const QUERY_LIMIT: usize = 200;
pub(super) const ENTRY_CHARS: usize = 240;
pub(super) const LIST_DEFAULT: usize = 5;
pub(super) const LIST_MAX: usize = 10;
pub(super) const CALLS_PER_STEP: usize = 4;
pub(super) const BATCH_MAX: usize = 16;
pub(super) const NOTE_TITLE_CHARS: usize = 80;
pub(super) const NOTE_LINE_CHARS: usize = 220;
pub(super) const NOTE_LINES_MAX: usize = 12;
pub(super) const SKETCH_LINES_MAX: usize = 6;
pub(super) const SKETCH_POINTS_MAX: usize = 64;
pub(super) const SECOND_AGO_MAX: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    SaveNote,
    Copy,
    SearchDictations,
    RecentDictations,
    ReadScreen,
    ClickControl,
    TypeText,
    PressKey,
    Scroll,
    ListWindows,
    FocusWindow,
    Open,
    CloseWindow,
    Wait,
    WaitFor,
    ReadFrom,
    Plan,
    Annotate,
    Sketch,
    ScreenNote,
    ClearAnnotations,
    InspectScreen,
    WebSearch,
    ReadUrl,
    FindImage,
    ClickAt,
    ClickMark,
    RunCommand,
    ReadFile,
    WriteFile,
    ListFolder,
    Drag,
    SearchFiles,
    Remind,
    Finish,
    Batch,
}

#[derive(Debug)]
pub struct RunState {
    pub window: Option<usize>,
    pub request: String,
    /// Set by a tool that reached its target through the OCR fallback, so
    /// the loop can log the action as `ocr_fallback`.
    pub fallback: Option<&'static str>,
    /// True inside a batch: clicks skip the screen settle between actions
    /// (only the batch foreground check runs), so a batch does not pay one
    /// visual wait per action like a chain of single calls does.
    pub batching: bool,
}

impl RunState {
    pub fn new(window: Option<usize>, request: &str) -> Self {
        Self {
            window,
            request: request.to_string(),
            fallback: None,
            batching: false,
        }
    }
}

pub(super) fn background_mode(request: &str) -> bool {
    crate::config::load().silent_actions || crate::screen::background_request(request)
}

pub(super) fn with_effect(done: String, effect: &str) -> String {
    format!("{done} [effect: {effect}]")
}

pub(super) fn verify_click(
    state: &mut RunState,
    window: usize,
    name: &str,
    done: String,
    mark: &crate::eyes::Mark,
    region: Option<crate::screen::Rect>,
    before: Option<crate::screen::UiState>,
) -> Outcome {
    if state.batching {
        return Outcome::Reply(done);
    }
    let settling = crate::screen::navigation_target(window, name);
    let visual = if settling {
        crate::eyes::settled_quiet(mark, region, 250, 2_500)
    } else {
        crate::eyes::settled(mark, region, 160)
    };
    if visual.opened {
        let modal = crate::insert::foreground()
            .ok()
            .map(|(handle, _)| handle)
            .filter(|handle| *handle != 0)
            .unwrap_or(window);
        crate::task_undo::record(crate::task_undo::Step::Escape { window: modal });
    }
    let after = crate::screen::ui_state(window);
    let effect = crate::eyes::action_effect(before.as_ref(), after.as_ref(), &visual);
    if visual.changed || effect == "confirmed" || !settling {
        return Outcome::Reply(with_effect(done, effect));
    }
    let enter_mark = crate::eyes::mark(window);
    if crate::screen::reflex_key(window, crate::reflex::Key::Enter).is_ok()
        && crate::eyes::settled(&enter_mark, region, 140).changed
    {
        return Outcome::Reply(with_effect(
            format!(
                "{done} The click showed no change, so Enter was pressed and the screen changed."
            ),
            "confirmed",
        ));
    }
    if let Some(outcome) = ocr_click(state, window, name) {
        return match outcome {
            Outcome::Reply(text) => Outcome::Reply(with_effect(
                format!("{done} The click showed no change; {text}"),
                "no_visible_change",
            )),
            other => other,
        };
    }
    Outcome::Reply(with_effect(done, "no_visible_change"))
}

pub(super) fn ocr_click(state: &mut RunState, window: usize, reference: &str) -> Option<Outcome> {
    if crate::screen::is_destructive(reference) {
        return None;
    }
    let rect = crate::eyes::router::ocr_find(window, reference)?;
    let x = rect.x + rect.width / 2;
    let y = rect.y + rect.height / 2;
    let mark = crate::eyes::mark(window);
    match crate::screen::click_now(window, x, y, false, 1) {
        Ok(done) => {
            if state.batching {
                state.fallback = Some("ocr_fallback");
                return Some(Outcome::Reply(format!(
                    "{done} (found by its text on screen after the control tree missed it)"
                )));
            }
            let visual = crate::eyes::settled(&mark, Some(rect), 160);
            if visual.opened {
                let modal = crate::insert::foreground()
                    .ok()
                    .map(|(handle, _)| handle)
                    .filter(|handle| *handle != 0)
                    .unwrap_or(window);
                crate::task_undo::record(crate::task_undo::Step::Escape { window: modal });
            }
            state.fallback = Some("ocr_fallback");
            Some(Outcome::Reply(format!(
                "{done} (found by its text on screen after the control tree missed it)"
            )))
        }
        Err(_) => None,
    }
}

/// Reads a streamed JSON reply of tool calls and hands back each call as
/// soon as its object is complete, so the agent can act before the model
/// finishes writing the rest.
pub struct StreamCalls {
    buf: String,
    scan: usize,
    stage: Stage,
    in_array: bool,
    depth: i32,
    in_string: bool,
    escaped: bool,
    object_start: usize,
    calls: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Start,
    InArray,
    InObject,
    AfterObject,
    AfterArray,
    Failed,
}

impl StreamCalls {
    pub fn new() -> Self {
        Self {
            buf: String::new(),
            scan: 0,
            stage: Stage::Start,
            in_array: false,
            depth: 0,
            in_string: false,
            escaped: false,
            object_start: 0,
            calls: 0,
        }
    }

    pub fn text(&self) -> &str {
        &self.buf
    }

    pub fn failed(&self) -> bool {
        self.stage == Stage::Failed
    }

    /// True while the reply looks like a JSON tool call or array of calls.
    pub fn is_tool_like(&self) -> bool {
        let trimmed = self.buf.trim_start();
        trimmed.is_empty() || trimmed.starts_with('{') || trimmed.starts_with('[')
    }

    /// Scans the new text and returns the calls that just closed, in order.
    /// Once the reply stops looking like tool calls it returns nothing more.
    pub fn push(&mut self, piece: &str) -> Vec<Call> {
        if self.stage == Stage::Failed {
            return Vec::new();
        }
        self.buf.push_str(piece);
        let mut ready = Vec::new();
        let mut index = self.scan;
        while index < self.buf.len() {
            let byte = self.buf.as_bytes()[index];
            if self.in_string {
                if self.escaped {
                    self.escaped = false;
                } else if byte == b'\\' {
                    self.escaped = true;
                } else if byte == b'"' {
                    self.in_string = false;
                }
                index += 1;
                continue;
            }
            if byte.is_ascii_whitespace() {
                index += 1;
                continue;
            }
            match self.stage {
                Stage::Start => {
                    if byte == b'{' {
                        self.stage = Stage::InObject;
                        self.object_start = index;
                        self.depth = 1;
                    } else if byte == b'[' {
                        self.stage = Stage::InArray;
                        self.in_array = true;
                    } else {
                        self.stage = Stage::Failed;
                        break;
                    }
                }
                Stage::InArray => {
                    if byte == b',' {
                        index += 1;
                        continue;
                    }
                    if byte == b'{' {
                        if self.calls >= CALLS_PER_STEP {
                            self.stage = Stage::Failed;
                            break;
                        }
                        self.stage = Stage::InObject;
                        self.object_start = index;
                        self.depth = 1;
                    } else if byte == b']' {
                        self.stage = Stage::AfterArray;
                    } else {
                        self.stage = Stage::Failed;
                        break;
                    }
                }
                Stage::InObject => {
                    if byte == b'"' {
                        self.in_string = true;
                    } else if byte == b'{' || byte == b'[' {
                        self.depth += 1;
                    } else if byte == b'}' || byte == b']' {
                        self.depth -= 1;
                        if self.depth <= 0 {
                            let slice = &self.buf[self.object_start..=index];
                            let call = serde_json::from_str::<serde_json::Value>(slice)
                                .ok()
                                .and_then(call_from)
                                .filter(|call| call.tool != Tool::Batch);
                            let Some(call) = call else {
                                self.stage = Stage::Failed;
                                break;
                            };
                            self.calls += 1;
                            ready.push(call);
                            self.stage = if self.in_array {
                                Stage::InArray
                            } else {
                                Stage::AfterObject
                            };
                        }
                    }
                }
                Stage::AfterObject => {
                    if byte == b',' {
                        index += 1;
                        continue;
                    }
                    if byte == b'{' {
                        if self.calls >= CALLS_PER_STEP {
                            self.stage = Stage::Failed;
                            break;
                        }
                        self.stage = Stage::InObject;
                        self.object_start = index;
                        self.depth = 1;
                    } else {
                        self.stage = Stage::Failed;
                        break;
                    }
                }
                Stage::AfterArray => {
                    self.stage = Stage::Failed;
                    break;
                }
                Stage::Failed => break,
            }
            index += 1;
        }
        if self.stage != Stage::Failed {
            self.scan = index;
        }
        ready
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub tool: Tool,
    pub args: serde_json::Value,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Reply(String),
    Failed(String),
    Plan(Vec<String>),
    Annotate(serde_json::Value),
    Cleared,
    Done { text: String, action: &'static str },
    Confirm(String),
}

impl Call {
    #[cfg(test)]
    pub(crate) fn parse(output: &str) -> Option<Call> {
        let body = plain_json(output);
        if !body.starts_with('{') {
            return None;
        }
        let value: serde_json::Value = serde_json::from_str(body).ok()?;
        call_from(value)
    }

    pub fn parse_many(output: &str) -> Option<Vec<Call>> {
        let body = plain_json(output);
        if body.starts_with('[') {
            let value: serde_json::Value = serde_json::from_str(body).ok()?;
            let items = value.as_array()?;
            if items.is_empty() || items.len() > CALLS_PER_STEP {
                return None;
            }
            let mut calls = Vec::new();
            for item in items {
                let call = call_from(item.clone())?;
                if call.tool == Tool::Batch {
                    return None;
                }
                calls.push(call);
            }
            return Some(calls);
        }
        if !body.starts_with('{') {
            return None;
        }
        let mut rest = body;
        let mut calls = Vec::new();
        loop {
            rest = rest.trim_start_matches(|character: char| {
                character.is_whitespace() || character == ','
            });
            if rest.is_empty() {
                break;
            }
            let (value, used) = {
                let mut stream =
                    serde_json::Deserializer::from_str(rest).into_iter::<serde_json::Value>();
                let value = stream.next()?.ok()?;
                (value, stream.byte_offset())
            };
            calls.push(call_from(value)?);
            if calls.len() > CALLS_PER_STEP {
                return None;
            }
            rest = &rest[used..];
        }
        (!calls.is_empty()).then_some(calls)
    }

    pub(crate) fn control_ref(&self) -> Option<String> {
        control_reference(&self.args)
    }

    pub(crate) fn from_action(tool: &str, args: serde_json::Value) -> Option<Call> {
        let value = serde_json::json!({ "tool": tool, "args": args });
        call_from(value)
    }

    pub fn inner_calls(&self) -> Vec<Call> {
        if self.tool != Tool::Batch {
            return vec![self.clone()];
        }
        batch_actions(&self.args).unwrap_or_default()
    }

    #[cfg(test)]
    pub fn is_batch(&self) -> bool {
        self.tool == Tool::Batch
    }

    pub fn action_count(&self) -> usize {
        if self.tool == Tool::Batch {
            batch_actions(&self.args)
                .map(|inner| inner.iter().filter(|call| call.is_mutation()).count())
                .unwrap_or(1)
        } else {
            usize::from(self.is_mutation())
        }
    }

    pub fn navigation_count(&self) -> usize {
        if self.tool == Tool::Batch {
            batch_actions(&self.args)
                .map(|inner| inner.iter().filter(|call| call.is_navigation()).count())
                .unwrap_or(0)
        } else {
            usize::from(self.is_navigation())
        }
    }

    pub fn label(&self) -> String {
        match self.tool {
            Tool::SaveNote => "Saving a note".to_string(),
            Tool::Copy => "Copying the text".to_string(),
            Tool::SearchDictations => "Searching your dictations".to_string(),
            Tool::RecentDictations => "Reading your last dictations".to_string(),
            Tool::ReadScreen => "Reading the window".to_string(),
            Tool::ClickControl => match control_reference(&self.args) {
                Some(reference) => format!(
                    "Pressing \"{}\"",
                    reference.chars().take(40).collect::<String>()
                ),
                None => "Pressing a control".to_string(),
            },
            Tool::TypeText => "Typing the text".to_string(),
            Tool::PressKey => match text_arg(&self.args, "keys") {
                Some(keys) => format!("Pressing {keys}"),
                None => "Pressing a key".to_string(),
            },
            Tool::Scroll => match text_arg(&self.args, "direction") {
                Some(direction) => format!("Scrolling {direction}"),
                None => "Scrolling".to_string(),
            },
            Tool::ListWindows => "Looking at open windows".to_string(),
            Tool::FocusWindow => match text_arg(&self.args, "name") {
                Some(name) => format!(
                    "Switching to \"{}\"",
                    name.chars().take(40).collect::<String>()
                ),
                None => "Switching windows".to_string(),
            },
            Tool::Open => {
                let target = text_arg(&self.args, "app")
                    .or_else(|| text_arg(&self.args, "url"))
                    .or_else(|| text_arg(&self.args, "folder"));
                match target {
                    Some(name) => {
                        format!("Opening \"{}\"", name.chars().take(40).collect::<String>())
                    }
                    None => "Opening it".to_string(),
                }
            }
            Tool::CloseWindow => match text_arg(&self.args, "name") {
                Some(name) => format!("Closing \"{}\"", name.chars().take(40).collect::<String>()),
                None => "Closing the window".to_string(),
            },
            Tool::Wait => "Waiting a moment".to_string(),
            Tool::WaitFor => match text_arg(&self.args, "target") {
                Some(target) => format!(
                    "Waiting for \"{}\"",
                    target.chars().take(40).collect::<String>()
                ),
                None => "Waiting for a target".to_string(),
            },
            Tool::ReadFrom => match text_arg(&self.args, "name")
                .or_else(|| text_arg(&self.args, "app"))
            {
                Some(name) => format!("Reading \"{}\"", name.chars().take(40).collect::<String>()),
                None => "Reading another window".to_string(),
            },
            Tool::Plan => "Planning the steps".to_string(),
            Tool::Annotate => match text_arg(&self.args, "label") {
                Some(label) => format!(
                    "Showing \"{}\"",
                    annotation_label(label).chars().take(40).collect::<String>()
                ),
                None => "Showing on the screen".to_string(),
            },
            Tool::Sketch => "Drawing on the screen".to_string(),
            Tool::ScreenNote => match text_arg(&self.args, "title") {
                Some(title) => format!(
                    "Showing note \"{}\"",
                    note_text(title, NOTE_TITLE_CHARS)
                        .chars()
                        .take(40)
                        .collect::<String>()
                ),
                None => "Showing a note on the screen".to_string(),
            },
            Tool::ClearAnnotations => "Clearing highlights and notes".to_string(),
            Tool::InspectScreen => "Looking at the screen".to_string(),
            Tool::ClickMark => "Clicking the marked item".to_string(),
            Tool::WebSearch => match text_arg(&self.args, "query") {
                Some(query) => format!(
                    "Searching the web for \"{}\"",
                    query.chars().take(40).collect::<String>()
                ),
                None => "Searching the web".to_string(),
            },
            Tool::ReadUrl => "Reading a web page".to_string(),
            Tool::FindImage => match text_arg(&self.args, "query") {
                Some(query) => format!(
                    "Finding an image of \"{}\"",
                    query.chars().take(40).collect::<String>()
                ),
                None => "Finding an image".to_string(),
            },
            Tool::ClickAt => match (
                self.args.get("x").and_then(|value| value.as_i64()),
                self.args.get("y").and_then(|value| value.as_i64()),
            ) {
                (Some(x), Some(y)) => format!("{} {x}, {y}", click_verb(&self.args)),
                _ => "Clicking at a point".to_string(),
            },
            Tool::RunCommand => match text_arg(&self.args, "command") {
                Some(command) => format!(
                    "Running \"{}\"",
                    command.chars().take(40).collect::<String>()
                ),
                None => "Running a command".to_string(),
            },
            Tool::ReadFile => match text_arg(&self.args, "path") {
                Some(path) => format!("Reading \"{}\"", path.chars().take(40).collect::<String>()),
                None => "Reading a file".to_string(),
            },
            Tool::WriteFile => match text_arg(&self.args, "path") {
                Some(path) => format!("Writing \"{}\"", path.chars().take(40).collect::<String>()),
                None => "Writing a file".to_string(),
            },
            Tool::ListFolder => "Listing a folder".to_string(),
            Tool::Drag => match (
                self.args.get("x1").and_then(|value| value.as_i64()),
                self.args.get("y1").and_then(|value| value.as_i64()),
                self.args.get("x2").and_then(|value| value.as_i64()),
                self.args.get("y2").and_then(|value| value.as_i64()),
            ) {
                (Some(x1), Some(y1), Some(x2), Some(y2)) => {
                    format!("Dragging from {x1}, {y1} to {x2}, {y2}")
                }
                _ => "Dragging on screen".to_string(),
            },
            Tool::SearchFiles => match text_arg(&self.args, "query") {
                Some(query) => format!(
                    "Searching files for \"{}\"",
                    query.chars().take(40).collect::<String>()
                ),
                None => "Searching files".to_string(),
            },
            Tool::Remind => match text_arg(&self.args, "text") {
                Some(text) => format!(
                    "Setting a reminder: \"{}\"",
                    text.chars().take(40).collect::<String>()
                ),
                None => "Setting a reminder".to_string(),
            },
            Tool::Finish => "Finishing".to_string(),
            Tool::Batch => {
                let count = batch_actions(&self.args)
                    .map(|inner| inner.len())
                    .unwrap_or(0);
                format!("Running {count} actions in one batch")
            }
        }
    }

    pub fn action_name(&self) -> &'static str {
        match self.tool {
            Tool::SaveNote => "save_note",
            Tool::Copy => "copy",
            Tool::SearchDictations => "search_dictations",
            Tool::RecentDictations => "recent_dictations",
            Tool::ReadScreen => "read_screen",
            Tool::ClickControl => "click_control",
            Tool::TypeText => "type_text",
            Tool::PressKey => "press_key",
            Tool::Scroll => "scroll",
            Tool::ListWindows => "list_windows",
            Tool::FocusWindow => "focus_window",
            Tool::Open => "open",
            Tool::CloseWindow => "close_window",
            Tool::Wait => "wait",
            Tool::WaitFor => "wait_for",
            Tool::ReadFrom => "read_from",
            Tool::Plan => "plan",
            Tool::Annotate => "annotate",
            Tool::Sketch => "sketch",
            Tool::ScreenNote => "screen_note",
            Tool::ClearAnnotations => "clear_annotations",
            Tool::InspectScreen => "inspect_screen",
            Tool::WebSearch => "web_search",
            Tool::ReadUrl => "read_url",
            Tool::FindImage => "find_image",
            Tool::ClickAt => "click_at",
            Tool::ClickMark => "click_mark",
            Tool::RunCommand => "run_command",
            Tool::ReadFile => "read_file",
            Tool::WriteFile => "write_file",
            Tool::ListFolder => "list_folder",
            Tool::Drag => "drag",
            Tool::SearchFiles => "search_files",
            Tool::Remind => "remind",
            Tool::Finish => "finish",
            Tool::Batch => "batch",
        }
    }

    pub fn clears_annotations(&self) -> bool {
        matches!(self.tool, Tool::FocusWindow | Tool::Open | Tool::Scroll)
    }

    pub fn target(&self) -> String {
        match self.tool {
            Tool::ClickControl | Tool::Annotate => {
                control_reference(&self.args).unwrap_or_else(|| "control".to_string())
            }
            Tool::Batch => "batch".to_string(),
            Tool::FocusWindow => text_arg(&self.args, "name")
                .map(str::to_string)
                .unwrap_or_else(|| "window".to_string()),
            Tool::Open => text_arg(&self.args, "app")
                .or_else(|| text_arg(&self.args, "url"))
                .or_else(|| text_arg(&self.args, "folder"))
                .map(str::to_string)
                .unwrap_or_else(|| "target".to_string()),
            Tool::CloseWindow => text_arg(&self.args, "name")
                .map(str::to_string)
                .unwrap_or_else(|| "window".to_string()),
            Tool::TypeText | Tool::PressKey | Tool::Scroll | Tool::ClickAt | Tool::Drag => {
                "window".to_string()
            }
            Tool::ReadUrl => text_arg(&self.args, "url")
                .map(str::to_string)
                .unwrap_or_default(),
            Tool::RunCommand => text_arg(&self.args, "command")
                .map(str::to_string)
                .unwrap_or_default(),
            Tool::ReadFile | Tool::WriteFile => text_arg(&self.args, "path")
                .map(str::to_string)
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    pub fn wait_seconds(&self) -> f64 {
        match self.tool {
            Tool::Wait => self
                .args
                .get("seconds")
                .and_then(|value| value.as_f64())
                .unwrap_or(1.0)
                .clamp(0.5, 5.0),
            Tool::Batch => batch_actions(&self.args)
                .map(|actions| actions.iter().map(Call::wait_seconds).sum())
                .unwrap_or(0.0),
            _ => 0.0,
        }
    }

    pub fn is_mutation(&self) -> bool {
        if self.tool == Tool::Batch {
            return batch_actions(&self.args)
                .map(|inner| inner.iter().any(|call| call.is_mutation()))
                .unwrap_or(false);
        }
        matches!(
            self.tool,
            Tool::ClickControl
                | Tool::TypeText
                | Tool::PressKey
                | Tool::ClickAt
                | Tool::ClickMark
                | Tool::Drag
                | Tool::CloseWindow
                | Tool::RunCommand
                | Tool::WriteFile
                | Tool::FindImage
        )
    }

    pub fn is_navigation(&self) -> bool {
        if self.tool == Tool::Batch {
            return batch_actions(&self.args)
                .map(|inner| inner.iter().any(|call| call.is_navigation()))
                .unwrap_or(false);
        }
        matches!(self.tool, Tool::Scroll | Tool::FocusWindow | Tool::Open)
    }

    pub fn is_action(&self) -> bool {
        self.is_mutation() || self.is_navigation()
    }

    pub(super) fn dry_run_block(&self, dry_run: bool) -> Option<Outcome> {
        if dry_run && self.is_action() {
            return Some(Outcome::Reply(format!(
                "Dry run: I would {}. Nothing was done.",
                self.label().to_lowercase()
            )));
        }
        None
    }

    pub fn is_acting(&self) -> bool {
        matches!(
            self.tool,
            Tool::ClickControl
                | Tool::TypeText
                | Tool::PressKey
                | Tool::Scroll
                | Tool::FocusWindow
                | Tool::Open
                | Tool::CloseWindow
                | Tool::Wait
                | Tool::Annotate
                | Tool::Sketch
                | Tool::ScreenNote
                | Tool::ClearAnnotations
                | Tool::ClickAt
                | Tool::ClickMark
                | Tool::RunCommand
                | Tool::ReadFile
                | Tool::WriteFile
                | Tool::ListFolder
                | Tool::Drag
                | Tool::SearchFiles
                | Tool::Remind
                | Tool::FindImage
        ) || self.tool == Tool::Batch
    }

    pub(super) fn shape_arg(&self) -> &'static str {
        if text_arg(&self.args, "shape").is_some_and(|shape| shape.eq_ignore_ascii_case("circle")) {
            "circle"
        } else {
            "box"
        }
    }
}
