// SPDX-License-Identifier: AGPL-3.0-only
const NOTE_LIMIT: usize = 4000;
const COPY_LIMIT: usize = 20_000;
const QUERY_LIMIT: usize = 200;
const ENTRY_CHARS: usize = 240;
const LIST_DEFAULT: usize = 5;
const LIST_MAX: usize = 10;
const CALLS_PER_STEP: usize = 4;
const BATCH_MAX: usize = 16;
const NOTE_TITLE_CHARS: usize = 80;
const NOTE_LINE_CHARS: usize = 220;
const NOTE_LINES_MAX: usize = 12;
const SKETCH_LINES_MAX: usize = 6;
const SKETCH_POINTS_MAX: usize = 64;
const SECOND_AGO_MAX: f64 = 30.0;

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

fn background_mode(request: &str) -> bool {
    crate::config::load().silent_actions || crate::screen::background_request(request)
}

fn with_effect(done: String, effect: &str) -> String {
    format!("{done} [effect: {effect}]")
}

fn verify_click(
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

fn ocr_click(state: &mut RunState, window: usize, reference: &str) -> Option<Outcome> {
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

    fn dry_run_block(&self, dry_run: bool) -> Option<Outcome> {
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

    pub fn execute(&self, state: &mut RunState, keep_going: &dyn Fn() -> bool) -> Outcome {
        if let Some(blocked) = self.dry_run_block(crate::config::load().dry_run) {
            return blocked;
        }
        if crate::config::load().guide_mode && self.is_action() {
            match self.tool {
                Tool::ClickControl | Tool::ClickAt | Tool::ClickMark => {
                    if let Some(reference) = control_reference(&self.args) {
                        if let Some(window) = state.window {
                            if crate::screen::allowed() {
                                if let Ok((rect, control)) =
                                    crate::screen::locate(window, &reference)
                                {
                                    let label = annotation_label(&control);
                                    return Outcome::Annotate(serde_json::json!({
                                        "x": rect.x, "y": rect.y, "width": rect.width,
                                        "height": rect.height, "label": label, "shape": "circle",
                                    }));
                                }
                            }
                        }
                    }
                    return Outcome::Reply(guide_blocked(&self.label()));
                }
                _ => return Outcome::Reply(guide_blocked(&self.label())),
            }
        }
        match self.tool {
            Tool::SaveNote => match text_arg(&self.args, "text") {
                Some(text) if text.chars().count() <= NOTE_LIMIT => match crate::notes::add(text) {
                    Ok(_) => Outcome::Done {
                        text: "Saved to notes.".to_string(),
                        action: "note",
                    },
                    Err(error) => Outcome::Reply(format!("The note could not be saved: {error}")),
                },
                Some(_) => Outcome::Reply(format!(
                    "The note is longer than {NOTE_LIMIT} characters; shorten it."
                )),
                None => Outcome::Reply("save_note needs the text to save.".to_string()),
            },
            Tool::Copy => match text_arg(&self.args, "text") {
                Some(text) if text.chars().count() <= COPY_LIMIT => {
                    match crate::clipboard::keep(text) {
                        Ok(()) => Outcome::Done {
                            text: "Copied to clipboard.".to_string(),
                            action: "copy",
                        },
                        Err(error) => {
                            Outcome::Reply(format!("The text could not be copied: {error}"))
                        }
                    }
                }
                Some(_) => Outcome::Reply(format!(
                    "The text is longer than {COPY_LIMIT} characters; shorten it."
                )),
                None => Outcome::Reply("copy needs the text to copy.".to_string()),
            },
            Tool::SearchDictations => match text_arg(&self.args, "query") {
                Some(query) => {
                    let query: String = query.chars().take(QUERY_LIMIT).collect();
                    let hits = crate::history::search(&query, limit_arg(&self.args));
                    Outcome::Reply(entries_text(&hits))
                }
                None => Outcome::Reply("search_dictations needs a query.".to_string()),
            },
            Tool::RecentDictations => {
                let entries = crate::history::recent(limit_arg(&self.args));
                Outcome::Reply(entries_text(&entries))
            }
            Tool::ReadScreen => match state.window {
                Some(window) => match crate::screen::read(window) {
                    Ok(screen) => Outcome::Reply(crate::screen::describe(&screen)),
                    Err(error) => Outcome::Reply(error),
                },
                None => Outcome::Reply(crate::screen::NO_WINDOW.to_string()),
            },
            Tool::ClickControl => match control_reference(&self.args) {
                Some(reference) => match state.window {
                    Some(window) if crate::screen::allowed() => {
                        let by_id = reference.trim().starts_with('#');
                        if !by_id && crate::screen::sparse(window) {
                            if let Some(outcome) = ocr_click(state, window, &reference) {
                                return outcome;
                            }
                        }
                        let control = match crate::screen::control_of(window, &reference) {
                            Ok(control) => control,
                            Err(error) => {
                                if by_id || error.starts_with("More than one") {
                                    return Outcome::Failed(error);
                                }
                                return ocr_click(state, window, &reference)
                                    .unwrap_or(Outcome::Failed(error));
                            }
                        };
                        let name = control.name.clone();
                        if let Some(app) = crate::insert::app_of_window(window) {
                            if crate::desktop::browser_app(&app) {
                                if let Some(reason) =
                                    browser_chrome_refusal(&state.request, &control.kind, &name)
                                {
                                    return Outcome::Failed(reason);
                                }
                            }
                        }
                        if crate::screen::is_destructive(&name) {
                            return match crate::screen::ask(window, &reference) {
                                Ok(text) => Outcome::Confirm(text),
                                Err(error) => Outcome::Failed(error),
                            };
                        }
                        let region = crate::screen::rect(window, &reference).ok();
                        let before = crate::screen::ui_state(window);
                        let mark = crate::eyes::mark(window);
                        let silent = background_mode(&state.request);
                        let clicked = if silent {
                            crate::screen::click_with(window, &reference, true)
                        } else {
                            crate::screen::click(window, &reference)
                        };
                        match clicked {
                            Ok(done) => {
                                let region =
                                    region.or_else(|| crate::screen::rect(window, &reference).ok());
                                if !silent {
                                    if let Some(rect) = region {
                                        let x = rect.x + rect.width / 2;
                                        let y = rect.y + rect.height / 2;
                                        let shown = crate::pointer::snapshot();
                                        let near = shown["visible"].as_bool() == Some(true)
                                            && (shown["x"].as_i64().unwrap_or(0) - i64::from(x))
                                                .abs()
                                                <= 6
                                            && (shown["y"].as_i64().unwrap_or(0) - i64::from(y))
                                                .abs()
                                                <= 6;
                                        if !near {
                                            crate::pointer::show_at(x, y);
                                        }
                                    }
                                }
                                if !crate::screen::window_open(window) {
                                    state.window = crate::insert::foreground()
                                        .ok()
                                        .map(|(handle, _)| handle)
                                        .filter(|handle| {
                                            *handle != 0 && !crate::screen::own_window(*handle)
                                        });
                                    return Outcome::Reply(done);
                                }
                                verify_click(state, window, &name, done, &mark, region, before)
                            }
                            Err(error) => {
                                if by_id {
                                    Outcome::Failed(error)
                                } else {
                                    ocr_click(state, window, &reference)
                                        .unwrap_or(Outcome::Failed(error))
                                }
                            }
                        }
                    }
                    Some(_) => Outcome::Failed(crate::screen::OFF.to_string()),
                    None => Outcome::Failed(crate::screen::NO_WINDOW.to_string()),
                },
                None => {
                    Outcome::Failed("click_control needs the name or id of a control.".to_string())
                }
            },
            Tool::TypeText => match text_arg(&self.args, "text") {
                Some(text) => match state.window {
                    Some(window) if crate::screen::allowed() => {
                        match crate::screen::ask_sensitive_type(window, text) {
                            Ok(Some(question)) => return Outcome::Confirm(question),
                            Ok(None) => {}
                            Err(error) => return Outcome::Failed(error),
                        }
                        let request = state.request.clone();
                        let silent = background_mode(&request);
                        let before = crate::screen::ui_state(window);
                        let focus = if silent || crate::screen::editable_focused(window) {
                            None
                        } else {
                            match crate::screen::focus_editable(window) {
                                Ok(note) => note,
                                Err(error) => return Outcome::Failed(error),
                            }
                        };
                        let navigate = !silent
                            && crate::screen::focused_control(window)
                                .as_ref()
                                .is_some_and(crate::screen::is_navigation_field)
                            && crate::screen::navigate_requested(&request);
                        let mark = navigate.then(|| crate::eyes::mark(window));
                        if navigate {
                            let _ = crate::screen::press_key(window, "ctrl+a");
                        }
                        let typed = if silent {
                            crate::screen::type_text_with(window, text, true)
                        } else {
                            crate::screen::type_text(window, text)
                        };
                        match typed {
                            Ok(done) => {
                                crate::task_undo::record(crate::task_undo::Step::Text { window });
                                let after = crate::screen::ui_state(window);
                                let quiet = crate::eyes::Visual {
                                    changed: false,
                                    opened: false,
                                };
                                let effect = crate::eyes::action_effect(
                                    before.as_ref(),
                                    after.as_ref(),
                                    &quiet,
                                );
                                let done = match focus {
                                    Some(note) => format!("{done} {note}"),
                                    None => done,
                                };
                                if navigate {
                                    match crate::screen::press_key(window, "enter") {
                                        Ok(_) => {
                                            if let Some(mark) = mark.as_ref() {
                                                let _ =
                                                    crate::eyes::settled_quiet(mark, None, 180, 1500);
                                            }
                                            Outcome::Reply(with_effect(
                                                format!(
                                                    "{done} Pressed Enter to search or open it."
                                                ),
                                                "confirmed",
                                            ))
                                        }
                                        Err(error) => Outcome::Failed(format!(
                                            "{done} The text was typed, but Enter could not be pressed: {error}"
                                        )),
                                    }
                                } else {
                                    Outcome::Reply(with_effect(done, effect))
                                }
                            }
                            Err(error) => Outcome::Failed(error),
                        }
                    }
                    Some(_) => Outcome::Failed(crate::screen::OFF.to_string()),
                    None => Outcome::Failed(crate::screen::NO_WINDOW.to_string()),
                },
                None => {
                    let blank = self
                        .args
                        .get("text")
                        .and_then(|value| value.as_str())
                        .is_some_and(str::is_empty);
                    if blank {
                        match state.window {
                            Some(window) if crate::screen::allowed() => {
                                match crate::screen::clear_text(window) {
                                    Ok(done) => Outcome::Reply(done),
                                    Err(error) => Outcome::Failed(error),
                                }
                            }
                            Some(_) => Outcome::Failed(crate::screen::OFF.to_string()),
                            None => Outcome::Failed(crate::screen::NO_WINDOW.to_string()),
                        }
                    } else {
                        Outcome::Failed(
                            "type_text needs non-empty text. To clear a field, click it, press_key ctrl+a, then press_key backspace."
                                .to_string(),
                        )
                    }
                }
            },
            Tool::PressKey => match text_arg(&self.args, "keys") {
                Some(keys) => match state.window {
                    Some(window) if crate::screen::allowed() => {
                        match crate::screen::ask_send_key(window, keys) {
                            Ok(Some(question)) => return Outcome::Confirm(question),
                            Ok(None) => {}
                            Err(error) => return Outcome::Failed(error),
                        }
                        if keys.trim().eq_ignore_ascii_case("ctrl+a") {
                            let _ = crate::screen::focus_text_target(window);
                        }
                        match crate::screen::press_key(window, keys) {
                            Ok(done) => Outcome::Reply(done),
                            Err(error) => Outcome::Failed(error),
                        }
                    }
                    Some(_) => Outcome::Failed(crate::screen::OFF.to_string()),
                    None => Outcome::Failed(crate::screen::NO_WINDOW.to_string()),
                },
                None => Outcome::Failed("press_key needs the key to press.".to_string()),
            },
            Tool::Scroll => {
                crate::writer::remember_scroll(self);
                let direction = text_arg(&self.args, "direction").unwrap_or("down");
                let amount = self
                    .args
                    .get("amount")
                    .and_then(|value| value.as_u64())
                    .map(|value| value as u32)
                    .unwrap_or(crate::screen::SCROLL_DEFAULT);
                match state.window {
                    Some(window) if crate::screen::allowed() => {
                        let silent = background_mode(&state.request);
                        let before = crate::screen::read(window)
                            .ok()
                            .and_then(|screen| screen.scroll);
                        let scrolled = match crate::screen::scroll_cooperative(
                            window, direction, amount, keep_going,
                        ) {
                            Ok(done) => Ok(done),
                            Err(error) if !silent && keep_going() => {
                                match crate::screen::scroll_wheel_cooperative(
                                    window, direction, amount, keep_going,
                                ) {
                                    Ok(done) => Ok(done),
                                    Err(_) => Err(error),
                                }
                            }
                            Err(error) => Err(error),
                        };
                        match scrolled {
                            Ok(done) => {
                                let after = crate::screen::read(window)
                                    .ok()
                                    .and_then(|screen| screen.scroll);
                                let result = match (before, after) {
                                    (Some(left), Some(right)) if left != right => {
                                        with_effect(done, "confirmed")
                                    }
                                    (Some(_), Some(_)) => with_effect(done, "no_visible_change"),
                                    _ => done,
                                };
                                Outcome::Reply(result)
                            }
                            Err(error) => Outcome::Failed(error),
                        }
                    }
                    Some(_) => Outcome::Failed(crate::screen::OFF.to_string()),
                    None => Outcome::Failed(crate::screen::NO_WINDOW.to_string()),
                }
            }
            Tool::ListWindows => {
                if !crate::screen::allowed() {
                    return Outcome::Reply(crate::screen::OFF.to_string());
                }
                match crate::desktop::list() {
                    Ok(list) => Outcome::Reply(crate::desktop::windows_text(&list, 12)),
                    Err(error) => Outcome::Reply(error),
                }
            }
            Tool::FocusWindow => match text_arg(&self.args, "name") {
                Some(name) if crate::screen::allowed() => {
                    let found = crate::desktop::list()
                        .and_then(|list| crate::desktop::pick_window(&list, name));
                    match found {
                        Ok(window) => {
                            let previous = crate::insert::foreground()
                                .ok()
                                .map(|(handle, _)| handle)
                                .unwrap_or(0);
                            match crate::desktop::focus(window.handle) {
                                Ok(done) => {
                                    crate::insert::pointer_on_front();
                                    crate::task_undo::record(crate::task_undo::Step::Focus {
                                        previous,
                                    });
                                    state.window = Some(window.handle);
                                    crate::screen::invalidate();
                                    let screen = crate::screen::read(window.handle)
                                        .map(|screen| {
                                            format!("\n\n{}", crate::screen::describe(&screen))
                                        })
                                        .unwrap_or_default();
                                    Outcome::Reply(format!("{done}{screen}"))
                                }
                                Err(error) => Outcome::Failed(error),
                            }
                        }
                        Err(error) => Outcome::Failed(error),
                    }
                }
                Some(_) => Outcome::Failed(crate::screen::OFF.to_string()),
                None => {
                    Outcome::Failed("focus_window needs the name or title of a window.".to_string())
                }
            },
            Tool::Open => {
                if !crate::screen::allowed() {
                    return Outcome::Reply(crate::screen::OFF.to_string());
                }
                let mut app = text_arg(&self.args, "app");
                let mut url = text_arg(&self.args, "url");
                let folder = text_arg(&self.args, "folder");
                let query = text_arg(&self.args, "query");
                if let Some(name) = app {
                    let lower = name.trim().to_ascii_lowercase();
                    if lower.starts_with("http://")
                        || lower.starts_with("https://")
                        || lower.starts_with("mailto:")
                    {
                        if url.is_none() {
                            url = Some(name);
                        }
                        app = None;
                    }
                }
                let browser = match app {
                    None => true,
                    Some(name) => {
                        let name = crate::desktop::normalize(name);
                        [
                            "google",
                            "chrome",
                            "edge",
                            "firefox",
                            "brave",
                            "opera",
                            "vivaldi",
                            "browser",
                            "navegador",
                        ]
                        .iter()
                        .any(|word| name.contains(word))
                    }
                };
                let search = query.map(crate::desktop::search_url);
                let (app, url, folder) = if url.is_some() {
                    (None, url, None)
                } else if let Some(search) = search.as_deref() {
                    if folder.is_none() && browser {
                        (None, Some(search), None)
                    } else if app.is_some() {
                        (app, None, None)
                    } else {
                        (None, None, folder)
                    }
                } else if app.is_some() {
                    (app, None, None)
                } else {
                    (None, None, folder)
                };
                let before = crate::insert::foreground()
                    .ok()
                    .map(|(handle, _)| handle)
                    .unwrap_or(0);
                let mark = crate::eyes::mark(before);
                match crate::desktop::prepare_open(app, url, folder) {
                    Ok(prepared) => {
                        let carries_secret = prepared
                            .mentions
                            .iter()
                            .any(|mention| crate::secure::secret_like(mention));
                        if !carries_secret && crate::desktop::approved(&prepared, &state.request) {
                            match crate::desktop::perform(&prepared) {
                                Ok(outcome) => {
                                    if outcome.window.is_some() {
                                        state.window = outcome.window;
                                    }
                                    crate::eyes::settled_quiet(&mark, None, 180, 1_500);
                                    crate::insert::pointer_on_front();
                                    crate::screen::invalidate();
                                    Outcome::Reply(outcome.message)
                                }
                                Err(error) => Outcome::Failed(error),
                            }
                        } else {
                            Outcome::Confirm(if carries_secret {
                                crate::desktop::ask_open_secret(&prepared)
                            } else {
                                crate::desktop::ask_open(&prepared)
                            })
                        }
                    }
                    Err(error) => Outcome::Failed(error),
                }
            }
            Tool::CloseWindow => {
                if !crate::screen::allowed() {
                    return Outcome::Failed(crate::screen::OFF.to_string());
                }
                let name = text_arg(&self.args, "name");
                let target = match name {
                    Some(name) => match crate::desktop::list()
                        .and_then(|list| crate::desktop::pick_close_window(&list, name))
                    {
                        Ok(window) => window,
                        Err(error) => return Outcome::Failed(error),
                    },
                    None => match state.window {
                        Some(handle) => crate::desktop::list()
                            .ok()
                            .and_then(|list| list.into_iter().find(|item| item.handle == handle))
                            .unwrap_or(crate::desktop::WindowInfo {
                                handle,
                                app: String::new(),
                                title: "the front window".to_string(),
                            }),
                        None => return Outcome::Failed(crate::screen::NO_WINDOW.to_string()),
                    },
                };
                let label = if target.app.is_empty() {
                    format!("\"{}\"", target.title)
                } else if target.title.eq_ignore_ascii_case(&target.app) {
                    format!("\"{}\"", target.app)
                } else {
                    format!("{}: \"{}\"", target.app, target.title)
                };
                if !crate::desktop::approved_close(&state.request, name) {
                    return Outcome::Confirm(crate::desktop::ask_close(target.handle, &label));
                }
                match crate::desktop::close(target.handle, &label) {
                    Ok(done) => {
                        crate::screen::invalidate();
                        let still_open = crate::screen::window_open(target.handle);
                        if state.window == Some(target.handle) || !still_open {
                            let front = crate::insert::foreground()
                                .ok()
                                .map(|(handle, _)| handle)
                                .filter(|handle| *handle != 0 && *handle != target.handle);
                            if !still_open {
                                if state.window == Some(target.handle) {
                                    state.window =
                                        front.filter(|handle| !crate::screen::own_window(*handle));
                                }
                            } else if let Some(front) = front {
                                if crate::insert::same_process(front, target.handle) {
                                    state.window = Some(front);
                                }
                            }
                        }
                        Outcome::Reply(done)
                    }
                    Err(error) => Outcome::Failed(error),
                }
            }
            Tool::WaitFor => {
                let target = text_arg(&self.args, "target")
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if target.is_empty() {
                    return Outcome::Failed("wait_for needs a short target text.".to_string());
                }
                let timeout = self
                    .args
                    .get("timeout_ms")
                    .and_then(|value| value.as_u64())
                    .unwrap_or(8_000)
                    .clamp(100, crate::eyes::WAIT_CAP_MS);
                match crate::eyes::wait_for(&target, timeout, keep_going) {
                    crate::eyes::WaitResult::Found => {
                        Outcome::Reply(format!("Found \"{target}\"."))
                    }
                    crate::eyes::WaitResult::Timeout => {
                        Outcome::Failed(format!("Timed out waiting for \"{target}\"."))
                    }
                    crate::eyes::WaitResult::Cancelled("stopped") => {
                        Outcome::Failed("Stopped waiting.".to_string())
                    }
                    crate::eyes::WaitResult::Cancelled("foreground_changed") => Outcome::Failed(
                        "Stopped waiting because the foreground window changed.".to_string(),
                    ),
                    crate::eyes::WaitResult::Cancelled(reason) => {
                        Outcome::Failed(format!("Stopped waiting: {reason}."))
                    }
                }
            }
            Tool::ReadFrom => {
                let window = self
                    .args
                    .get("window")
                    .and_then(|value| value.as_u64())
                    .map(|value| value as usize);
                let target = text_arg(&self.args, "name")
                    .or_else(|| text_arg(&self.args, "app"))
                    .unwrap_or("")
                    .to_string();
                match crate::transfer::read_from(window, &target) {
                    Ok(result) => Outcome::Reply(result.summary()),
                    Err(error) => Outcome::Failed(error),
                }
            }
            Tool::Wait => {
                let seconds = self
                    .args
                    .get("seconds")
                    .and_then(|value| value.as_f64())
                    .unwrap_or(1.0)
                    .clamp(0.5, 5.0);
                let deadline =
                    std::time::Instant::now() + std::time::Duration::from_secs_f64(seconds);
                while std::time::Instant::now() < deadline {
                    if !keep_going() {
                        return Outcome::Failed("Stopped waiting.".to_string());
                    }
                    let left = deadline.saturating_duration_since(std::time::Instant::now());
                    std::thread::sleep(left.min(std::time::Duration::from_millis(50)));
                }
                Outcome::Reply(format!("Waited {seconds:.1} seconds."))
            }
            Tool::Plan => {
                let steps = plan_steps(&self.args);
                if steps.is_empty() {
                    Outcome::Failed("plan needs one or more short steps.".to_string())
                } else {
                    Outcome::Plan(steps)
                }
            }
            Tool::Annotate => {
                if !crate::screen::allowed() {
                    return Outcome::Failed(crate::screen::OFF.to_string());
                }
                let label = annotation_label(text_arg(&self.args, "label").unwrap_or(""));
                let seconds = self
                    .args
                    .get("seconds")
                    .and_then(|value| value.as_u64())
                    .map(|value| value.clamp(2, 60) as u32)
                    .unwrap_or_else(|| crate::config::load().annotation_seconds.clamp(2, 60));
                let mut items: Vec<serde_json::Value> = Vec::new();
                if let Some(reference) = control_reference(&self.args) {
                    let Some(window) = state.window else {
                        return Outcome::Failed(crate::screen::NO_WINDOW.to_string());
                    };
                    match crate::screen::locate(window, &reference) {
                        Ok((rect, control)) => {
                            let text = if label.is_empty() {
                                annotation_label(&control)
                            } else {
                                label
                            };
                            items.push(serde_json::json!({
                                "x": rect.x,
                                "y": rect.y,
                                "width": rect.width,
                                "height": rect.height,
                                "label": text,
                                "shape": self.shape_arg(),
                            }));
                        }
                        Err(error) => match crate::screen::window_bounds(window)
                            .and_then(|_| crate::eyes::router::ocr_find(window, &reference))
                        {
                            Some(rect) => {
                                let text = if label.is_empty() {
                                    annotation_label(&reference)
                                } else {
                                    label
                                };
                                state.fallback = Some("ocr_fallback");
                                items.push(serde_json::json!({
                                    "x": rect.x,
                                    "y": rect.y,
                                    "width": rect.width,
                                    "height": rect.height,
                                    "label": text,
                                    "shape": self.shape_arg(),
                                }));
                            }
                            None => return Outcome::Failed(error),
                        },
                    }
                } else {
                    let rect = ("x", "y", "width", "height");
                    let x = self.args.get(rect.0).and_then(|value| value.as_i64());
                    let y = self.args.get(rect.1).and_then(|value| value.as_i64());
                    let width = self.args.get(rect.2).and_then(|value| value.as_i64());
                    let height = self.args.get(rect.3).and_then(|value| value.as_i64());
                    let (Some(x), Some(y), Some(width), Some(height)) = (x, y, width, height)
                    else {
                        return Outcome::Failed(
                            "annotate needs a control name or a rectangle with x, y, width and height."
                                .to_string(),
                        );
                    };
                    if !(1..=10_000).contains(&width) || !(1..=10_000).contains(&height) {
                        return Outcome::Failed(
                            "the annotation rectangle needs a width and height from 1 to 10000."
                                .to_string(),
                        );
                    }
                    let text = if label.is_empty() {
                        "Here".to_string()
                    } else {
                        label
                    };
                    items.push(serde_json::json!({
                        "x": x,
                        "y": y,
                        "width": width,
                        "height": height,
                        "label": text,
                        "shape": self.shape_arg(),
                    }));
                }
                let scene = serde_json::json!({
                    "window": state.window,
                    "seconds": seconds,
                    "items": items,
                });
                Outcome::Annotate(scene)
            }
            Tool::Sketch => {
                let lines = sketch_lines(&self.args);
                if lines.is_empty() {
                    return Outcome::Failed(
                        "sketch needs lines: an array of polylines, each with at least two [x, y] screen points."
                            .to_string(),
                    );
                }
                let seconds = self
                    .args
                    .get("seconds")
                    .and_then(|value| value.as_u64())
                    .map(|value| value.clamp(2, 60) as u32)
                    .unwrap_or_else(|| crate::config::load().annotation_seconds.clamp(2, 60));
                let scene = serde_json::json!({
                    "window": state.window,
                    "seconds": seconds,
                    "items": [],
                    "sketch": { "lines": lines },
                });
                Outcome::Annotate(scene)
            }
            Tool::ScreenNote => {
                let title = text_arg(&self.args, "title")
                    .map(|raw| note_text(raw, NOTE_TITLE_CHARS))
                    .unwrap_or_default();
                let lines = note_lines(&self.args);
                if title.is_empty() && lines.is_empty() {
                    return Outcome::Failed(
                        "screen_note needs a title or one or more lines.".to_string(),
                    );
                }
                let persist = self
                    .args
                    .get("persist")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false);
                let max_seconds = if persist { 1800 } else { 60 };
                let seconds = self
                    .args
                    .get("seconds")
                    .and_then(|value| value.as_u64())
                    .map(|value| value.clamp(2, max_seconds) as u32)
                    .unwrap_or_else(|| {
                        if persist {
                            900
                        } else {
                            crate::config::load().annotation_seconds.clamp(2, 60)
                        }
                    });
                let obstacles = state
                    .window
                    .map(crate::screen::obstacles)
                    .unwrap_or_default();
                let obstacles_json: Vec<serde_json::Value> = obstacles
                    .iter()
                    .map(|rect| {
                        serde_json::json!({
                            "x": rect.x,
                            "y": rect.y,
                            "width": rect.width,
                            "height": rect.height,
                        })
                    })
                    .collect();
                let scene = serde_json::json!({
                    "window": state.window,
                    "seconds": seconds,
                    "items": [],
                    "obstacles": obstacles_json,
                    "note": { "title": title, "lines": lines, "persist": persist },
                });
                Outcome::Annotate(scene)
            }
            Tool::ClearAnnotations => Outcome::Cleared,
            Tool::InspectScreen => {
                let Some(window) = state.window else {
                    return Outcome::Failed(crate::screen::NO_WINDOW.to_string());
                };
                let question = text_arg(&self.args, "question")
                    .unwrap_or(&state.request)
                    .to_string();
                let region = match region_arg(&self.args) {
                    Ok(region) => region,
                    Err(error) => return Outcome::Failed(error),
                };
                let seconds_ago = match self.args.get("seconds_ago") {
                    None | Some(serde_json::Value::Null) => None,
                    Some(value) => match value.as_f64() {
                        Some(number) if (0.0..=SECOND_AGO_MAX).contains(&number) => Some(number),
                        _ => {
                            return Outcome::Failed(
                                "seconds_ago needs a number from 0 to 30.".to_string(),
                            )
                        }
                    },
                };
                match crate::eyes::router::inspect(
                    window,
                    &question,
                    region,
                    seconds_ago,
                    keep_going,
                ) {
                    Ok(answer) => Outcome::Reply(answer),
                    Err(error) => Outcome::Failed(error),
                }
            }
            Tool::WebSearch => match text_arg(&self.args, "query") {
                Some(query) => {
                    let limit = self
                        .args
                        .get("limit")
                        .and_then(|value| value.as_u64())
                        .map(|value| value as usize)
                        .unwrap_or(5);
                    match crate::writer::web::search(query, limit, keep_going) {
                        Ok(hits) => Outcome::Reply(search_text(&hits)),
                        Err(error) => Outcome::Failed(error),
                    }
                }
                None => Outcome::Failed("web_search needs a query.".to_string()),
            },
            Tool::ReadUrl => match text_arg(&self.args, "url") {
                Some(url) => {
                    let query = text_arg(&self.args, "query");
                    match crate::writer::web::read(url, query, keep_going) {
                        Ok(page) => Outcome::Reply(page_text(&page)),
                        Err(error) => Outcome::Failed(error),
                    }
                }
                None => Outcome::Failed("read_url needs a web address.".to_string()),
            },
            Tool::FindImage => {
                if !crate::screen::allowed() {
                    return Outcome::Failed(crate::screen::OFF.to_string());
                }
                let Some(query) = text_arg(&self.args, "query") else {
                    return Outcome::Failed(
                        "find_image needs a description of the image.".to_string(),
                    );
                };
                let found = match crate::writer::images::find(query, keep_going) {
                    Ok(found) => found,
                    Err(error) => return Outcome::Failed(error),
                };
                let path = match crate::writer::images::save(
                    &found,
                    query,
                    text_arg(&self.args, "path"),
                ) {
                    Ok(path) => path,
                    Err(error) => return Outcome::Failed(error),
                };
                let (width, height, pixels) = crate::writer::images::clipboard_pixels(&found);
                match crate::clipboard::keep_image(width, height, pixels) {
                    Ok(()) => Outcome::Reply(format!(
                        "Found a {width}x{height} image and copied it to the clipboard, ready to paste with ctrl+v. Saved to {}. Source: {}",
                        path.display(),
                        found.source
                    )),
                    Err(error) => Outcome::Reply(format!(
                        "Saved a {width}x{height} image to {}, but it could not be copied to the clipboard: {error}. Source: {}",
                        path.display(),
                        found.source
                    )),
                }
            }
            Tool::ClickMark => {
                let id = self
                    .args
                    .get("id")
                    .or_else(|| self.args.get("mark"))
                    .and_then(|value| {
                        value.as_u64().or_else(|| {
                            value
                                .as_str()
                                .and_then(|text| text.trim().trim_start_matches('#').parse().ok())
                        })
                    });
                let Some(id) = id.filter(|id| *id > 0) else {
                    return Outcome::Failed("click_mark needs a positive mark id.".to_string());
                };
                let Some(window) = state.window else {
                    return Outcome::Failed(crate::screen::NO_WINDOW.to_string());
                };
                if !crate::screen::allowed() {
                    return Outcome::Failed(crate::screen::OFF.to_string());
                }
                match crate::eyes::router::mark_center(window, id as usize) {
                    Ok((x, y)) => match crate::screen::click_now(window, x, y, false, 1) {
                        Ok(done) => Outcome::Reply(format!("{done} (mark {id})")),
                        Err(error) => Outcome::Failed(error),
                    },
                    Err(error) => Outcome::Failed(error),
                }
            }
            Tool::ClickAt => {
                let x = self.args.get("x").and_then(|value| value.as_i64());
                let y = self.args.get("y").and_then(|value| value.as_i64());
                let (Some(x), Some(y)) = (x, y) else {
                    return Outcome::Failed("click_at needs x and y in screen pixels.".to_string());
                };
                if !(-100_000..=100_000).contains(&x) || !(-100_000..=100_000).contains(&y) {
                    return Outcome::Failed("the click point is outside the screen.".to_string());
                }
                let right = match text_arg(&self.args, "button") {
                    None => false,
                    Some(button) if button.eq_ignore_ascii_case("left") => false,
                    Some(button) if button.eq_ignore_ascii_case("right") => true,
                    Some(_) => {
                        return Outcome::Failed(
                            "click_at button must be left or right.".to_string(),
                        );
                    }
                };
                let count = match self.args.get("count") {
                    None => 1u8,
                    Some(value) if value.as_u64() == Some(1) => 1u8,
                    Some(value) if value.as_u64() == Some(2) => 2u8,
                    Some(_) => {
                        return Outcome::Failed("click_at count must be 1 or 2.".to_string());
                    }
                };
                match state.window {
                    Some(window) if crate::screen::allowed() => {
                        if crate::screen::click_requested(&state.request) {
                            match crate::screen::click_now(window, x as i32, y as i32, right, count)
                            {
                                Ok(done) => Outcome::Reply(done),
                                Err(error) => Outcome::Failed(error),
                            }
                        } else {
                            match crate::screen::ask_point(window, x as i32, y as i32, right, count)
                            {
                                Ok(text) => Outcome::Confirm(text),
                                Err(error) => Outcome::Failed(error),
                            }
                        }
                    }
                    Some(_) => Outcome::Failed(crate::screen::OFF.to_string()),
                    None => Outcome::Failed(crate::screen::NO_WINDOW.to_string()),
                }
            }
            Tool::RunCommand => {
                if !crate::screen::allowed() {
                    return Outcome::Failed(crate::screen::OFF.to_string());
                }
                let Some(command) = text_arg(&self.args, "command") else {
                    return Outcome::Failed("run_command needs a command.".to_string());
                };
                let timeout = self
                    .args
                    .get("timeout")
                    .and_then(|value| value.as_u64())
                    .unwrap_or(15);
                match crate::pc::prepare_command(command, timeout) {
                    Ok(prepared) => {
                        if crate::pc::approved(&prepared, &state.request) {
                            match crate::pc::perform(&prepared, keep_going) {
                                Ok(output) => Outcome::Reply(output),
                                Err(error) => Outcome::Failed(error),
                            }
                        } else {
                            Outcome::Confirm(crate::pc::ask(prepared))
                        }
                    }
                    Err(error) => Outcome::Failed(error),
                }
            }
            Tool::ReadFile => {
                if !crate::screen::allowed() {
                    return Outcome::Failed(crate::screen::OFF.to_string());
                }
                match text_arg(&self.args, "path") {
                    Some(path) => match crate::pc::read_file(path) {
                        Ok(text) => Outcome::Reply(text),
                        Err(error) => Outcome::Failed(error),
                    },
                    None => Outcome::Failed("read_file needs a path.".to_string()),
                }
            }
            Tool::WriteFile => {
                if !crate::screen::allowed() {
                    return Outcome::Failed(crate::screen::OFF.to_string());
                }
                let Some(path) = text_arg(&self.args, "path") else {
                    return Outcome::Failed("write_file needs a path.".to_string());
                };
                let Some(text) = self.args.get("text").and_then(|value| value.as_str()) else {
                    return Outcome::Failed("write_file needs the text to write.".to_string());
                };
                let append = self
                    .args
                    .get("append")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false);
                match crate::pc::prepare_write(path, text, append) {
                    Ok(prepared) => {
                        if crate::pc::approved(&prepared, &state.request) {
                            match crate::pc::perform(&prepared, keep_going) {
                                Ok(done) => Outcome::Reply(done),
                                Err(error) => Outcome::Failed(error),
                            }
                        } else {
                            Outcome::Confirm(crate::pc::ask(prepared))
                        }
                    }
                    Err(error) => Outcome::Failed(error),
                }
            }
            Tool::ListFolder => {
                if !crate::screen::allowed() {
                    return Outcome::Failed(crate::screen::OFF.to_string());
                }
                match crate::pc::list_folder(text_arg(&self.args, "path")) {
                    Ok(text) => Outcome::Reply(text),
                    Err(error) => Outcome::Failed(error),
                }
            }
            Tool::Drag => {
                let coordinate = |name: &str| self.args.get(name).and_then(|value| value.as_i64());
                let points = (
                    coordinate("x1"),
                    coordinate("y1"),
                    coordinate("x2"),
                    coordinate("y2"),
                );
                let (Some(x1), Some(y1), Some(x2), Some(y2)) = points else {
                    return Outcome::Failed(
                        "drag needs x1, y1, x2 and y2 in screen pixels.".to_string(),
                    );
                };
                if [x1, y1, x2, y2]
                    .iter()
                    .any(|value| !(-100_000..=100_000).contains(value))
                {
                    return Outcome::Failed("the drag points are outside the screen.".to_string());
                }
                match state.window {
                    Some(window) if crate::screen::allowed() => {
                        if crate::screen::drag_requested(&state.request) {
                            match crate::screen::drag_now(
                                window, x1 as i32, y1 as i32, x2 as i32, y2 as i32,
                            ) {
                                Ok(done) => Outcome::Reply(done),
                                Err(error) => Outcome::Failed(error),
                            }
                        } else {
                            match crate::screen::ask_drag(
                                window, x1 as i32, y1 as i32, x2 as i32, y2 as i32,
                            ) {
                                Ok(text) => Outcome::Confirm(text),
                                Err(error) => Outcome::Failed(error),
                            }
                        }
                    }
                    Some(_) => Outcome::Failed(crate::screen::OFF.to_string()),
                    None => Outcome::Failed(crate::screen::NO_WINDOW.to_string()),
                }
            }
            Tool::SearchFiles => {
                if !crate::screen::allowed() {
                    return Outcome::Failed(crate::screen::OFF.to_string());
                }
                match text_arg(&self.args, "query") {
                    Some(query) => {
                        match crate::pc::search_files(query, text_arg(&self.args, "path")) {
                            Ok(text) => Outcome::Reply(text),
                            Err(error) => Outcome::Failed(error),
                        }
                    }
                    None => Outcome::Failed("search_files needs a word to look for.".to_string()),
                }
            }
            Tool::Remind => {
                if !crate::screen::allowed() {
                    return Outcome::Failed(crate::screen::OFF.to_string());
                }
                let Some(text) =
                    text_arg(&self.args, "text").or_else(|| text_arg(&self.args, "message"))
                else {
                    return Outcome::Failed("remind needs the text of the reminder.".to_string());
                };
                let seconds = match self.args.get("seconds").and_then(|value| value.as_u64()) {
                    Some(seconds) => seconds,
                    None => match self.args.get("minutes").and_then(|value| value.as_f64()) {
                        Some(minutes) if minutes.is_finite() && minutes > 0.0 => {
                            (minutes * 60.0).round() as u64
                        }
                        _ => {
                            return Outcome::Failed("remind needs seconds or minutes.".to_string())
                        }
                    },
                };
                match crate::reminders::add(seconds, text) {
                    Ok(reminder) => Outcome::Reply(format!(
                        "Reminder set in {}: {}",
                        crate::reminders::duration_label(seconds),
                        reminder.text
                    )),
                    Err(error) => Outcome::Failed(error),
                }
            }
            Tool::Finish => match text_arg(&self.args, "text") {
                Some(text) => Outcome::Reply(text.to_string()),
                None => Outcome::Reply("Done.".to_string()),
            },
            Tool::Batch => execute_batch(self, state, keep_going),
        }
    }

    fn shape_arg(&self) -> &'static str {
        if text_arg(&self.args, "shape").is_some_and(|shape| shape.eq_ignore_ascii_case("circle")) {
            "circle"
        } else {
            "box"
        }
    }
}

mod helpers;
use helpers::*;

#[cfg(test)]
mod tests;
