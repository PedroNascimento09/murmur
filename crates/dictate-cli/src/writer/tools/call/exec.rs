// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

impl Call {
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
                        let mark = navigate.then_some(crate::eyes::mark(window));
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
}
