// SPDX-License-Identifier: AGPL-3.0-only
//! Learned action recipes per app. A task that finishes cleanly leaves its
//! working action sequence here, so the same request can replay in Rust with
//! no model tokens, or be offered to the model as a one-line hint.
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_SKILLS: usize = 60;
const MAX_ACTIONS: usize = 12;
const HINT_CHARS: usize = 220;
const HINT_MATCH: f32 = 0.6;

/// Only these tools are learned and replayed. Anything that asks for
/// confirmation (write_file, run_command, closes) is never stored.
const LEARNABLE: &[&str] = &[
    "click_control",
    "type_text",
    "press_key",
    "click_at",
    "drag",
    "scroll",
    "focus_window",
    "wait",
];

static LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq)]
pub struct Skill {
    pub process: String,
    pub intent: String,
    pub actions: Vec<serde_json::Value>,
    pub uses: u32,
}

pub fn normalize(text: &str) -> String {
    let mut out = String::new();
    for word in text.to_lowercase().split_whitespace() {
        let clean: String = word.chars().filter(|c| c.is_alphanumeric()).collect();
        if clean.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&clean);
    }
    out
}

fn tokens(text: &str) -> BTreeSet<String> {
    normalize(text).split(' ').map(str::to_string).collect()
}

fn overlap(left: &str, right: &str) -> f32 {
    let a = tokens(left);
    let b = tokens(right);
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let shared = a.intersection(&b).count() as f32;
    let total = a.len().max(b.len()) as f32;
    shared / total
}

fn skills_path() -> PathBuf {
    crate::config::data_root().join("skills.json")
}

fn load_at(path: &Path) -> Vec<Skill> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    let Some(rows) = value.get("skills").and_then(|rows| rows.as_array()) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| {
            let process = row.get("process")?.as_str()?.to_string();
            let intent = row.get("intent")?.as_str()?.to_string();
            let actions = row.get("actions")?.as_array()?.to_vec();
            let uses = row.get("uses").and_then(|uses| uses.as_u64()).unwrap_or(0) as u32;
            (!process.is_empty() && !intent.is_empty() && !actions.is_empty()).then_some(Skill {
                process,
                intent,
                actions,
                uses,
            })
        })
        .collect()
}

fn save_at(path: &Path, skills: &[Skill]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let rows: Vec<serde_json::Value> = skills
        .iter()
        .map(|skill| {
            serde_json::json!({
                "process": skill.process,
                "intent": skill.intent,
                "actions": skill.actions,
                "uses": skill.uses,
            })
        })
        .collect();
    let body = serde_json::json!({ "skills": rows }).to_string();
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, body).map_err(|error| error.to_string())?;
    fs::rename(&tmp, path).map_err(|error| error.to_string())
}

/// Keeps only replay-safe calls of a finished task and stores the sequence
/// under its app and normalized request.
fn mentions_password(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::String(text) => text == crate::screen::PASSWORD_MASK,
        serde_json::Value::Array(items) => items.iter().any(mentions_password),
        serde_json::Value::Object(map) => map.iter().any(|(key, item)| {
            (key == "password" && item.as_bool() == Some(true)) || mentions_password(item)
        }),
        _ => false,
    }
}

fn redact_value(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::String(text) => serde_json::Value::String(crate::secure::redact(text)),
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(redact_value).collect())
        }
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), redact_value(item)))
                .collect(),
        ),
        other => other.clone(),
    }
}

pub fn learn(process: &str, request: &str, actions: &[serde_json::Value]) -> bool {
    learn_at(&skills_path(), process, request, actions)
}

fn learn_at(path: &Path, process: &str, request: &str, actions: &[serde_json::Value]) -> bool {
    if actions.iter().any(mentions_password) {
        return false;
    }
    let process = normalize(process);
    let intent = normalize(request);
    if process.is_empty() || intent.is_empty() {
        return false;
    }
    let mut kept: Vec<serde_json::Value> = actions
        .iter()
        .filter(|action| {
            action
                .get("tool")
                .and_then(|tool| tool.as_str())
                .is_some_and(|tool| LEARNABLE.contains(&tool))
        })
        .take(MAX_ACTIONS)
        .map(redact_value)
        .collect();
    let mutates = kept.iter().any(|action| {
        action
            .get("tool")
            .and_then(|tool| tool.as_str())
            .is_some_and(|tool| tool != "wait")
    });
    if kept.len() < 2 || !mutates {
        return false;
    }
    kept.shrink_to_fit();
    let Ok(_guard) = LOCK.lock() else {
        return false;
    };
    let mut skills = load_at(path);
    if let Some(slot) = skills
        .iter_mut()
        .find(|skill| skill.process == process && skill.intent == intent)
    {
        slot.actions = kept;
        slot.uses = slot.uses.saturating_add(1);
    } else {
        skills.push(Skill {
            process,
            intent,
            actions: kept,
            uses: 1,
        });
        if skills.len() > MAX_SKILLS {
            let drop = skills.len() - MAX_SKILLS;
            skills.drain(..drop);
        }
    }
    save_at(path, &skills).is_ok()
}

pub fn find_at(path: &Path, process: &str, request: &str) -> Option<Skill> {
    let process = normalize(process);
    let intent = normalize(request);
    load_at(path)
        .into_iter()
        .find(|skill| skill.process == process && skill.intent == intent)
}

fn best_hint_at(path: &Path, process: &str, request: &str) -> Option<Skill> {
    let process = normalize(process);
    let intent = normalize(request);
    load_at(path)
        .into_iter()
        .filter(|skill| skill.process == process)
        .map(|skill| {
            let score = overlap(&skill.intent, &intent);
            (score, skill)
        })
        .filter(|(score, _)| *score >= HINT_MATCH)
        .max_by(|(left, a), (right, b)| left.total_cmp(right).then_with(|| a.uses.cmp(&b.uses)))
        .map(|(_, skill)| skill)
}

pub fn find(process: &str, request: &str) -> Option<Skill> {
    find_at(&skills_path(), process, request)
}

pub(crate) fn clear_at(path: &Path) -> Result<(), String> {
    let _guard = LOCK
        .lock()
        .map_err(|_| "The learned recipes could not be cleared.".to_string())?;
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// One line the model can follow when the window changed slightly and the
/// exact replay cannot be trusted.
pub fn hint(process: &str, request: &str) -> Option<String> {
    let skill = best_hint_at(&skills_path(), process, request)?;
    let steps: Vec<String> = skill
        .actions
        .iter()
        .map(|action| {
            let tool = action
                .get("tool")
                .and_then(|tool| tool.as_str())
                .unwrap_or("?");
            match action.get("args") {
                Some(args) if args.as_object().is_some_and(|map| !map.is_empty()) => {
                    format!("{tool} {}", args)
                }
                _ => tool.to_string(),
            }
        })
        .collect();
    let line = format!(
        "A sequence that worked before on this app for a similar request: {}. Use it if it still fits the current screen.",
        steps.join(" then ")
    );
    Some(line.chars().take(HINT_CHARS).collect())
}

pub fn record_use(process: &str, request: &str) {
    let process = normalize(process);
    let intent = normalize(request);
    let Ok(_guard) = LOCK.lock() else {
        return;
    };
    let path = skills_path();
    let mut skills = load_at(&path);
    if let Some(slot) = skills
        .iter_mut()
        .find(|skill| skill.process == process && skill.intent == intent)
    {
        slot.uses = slot.uses.saturating_add(1);
        let _ = save_at(&path, &skills);
    }
}

/// Serializes a call into the stored shape. Returns `None` for tools that
/// must never be replayed.
pub fn action_json(tool: &str, args: &serde_json::Value) -> Option<serde_json::Value> {
    LEARNABLE
        .contains(&tool)
        .then_some(serde_json::json!({ "tool": tool, "args": args }))
}

fn number(value: &serde_json::Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_i64().map(|n| n as f64))
}

fn fraction(value: f64, origin: i32, size: i32) -> Option<f64> {
    if size <= 0 || !value.is_finite() {
        return None;
    }
    let ratio = (value - f64::from(origin)) / f64::from(size);
    ((-0.05..=1.05).contains(&ratio))
        .then_some((ratio.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0)
}

fn nearest_anchor(
    x: f64,
    y: f64,
    anchors: &[(String, crate::screen::Rect)],
) -> Option<serde_json::Value> {
    let mut best: Option<(f64, &str, i32, i32)> = None;
    for (name, rect) in anchors {
        if name.trim().is_empty() || rect.width <= 0 || rect.height <= 0 {
            continue;
        }
        let cx = f64::from(rect.x) + f64::from(rect.width) / 2.0;
        let cy = f64::from(rect.y) + f64::from(rect.height) / 2.0;
        let dx = (x - cx).round() as i32;
        let dy = (y - cy).round() as i32;
        let distance = f64::from(dx).powi(2) + f64::from(dy).powi(2);
        if distance > 640_000.0 {
            continue;
        }
        if best.as_ref().is_none_or(|(score, ..)| distance < *score) {
            best = Some((distance, name, dx, dy));
        }
    }
    best.map(|(_, name, dx, dy)| serde_json::json!({ "name": name, "dx": dx, "dy": dy }))
}

pub fn relativize_anchored(
    action: &serde_json::Value,
    rect: &crate::screen::Rect,
    anchors: &[(String, crate::screen::Rect)],
) -> serde_json::Value {
    let tool = action
        .get("tool")
        .and_then(|tool| tool.as_str())
        .unwrap_or("");
    let Some(args) = action.get("args").and_then(|args| args.as_object()) else {
        return action.clone();
    };
    let mut next = args.clone();
    if tool == "click_at" {
        let x = args.get("x").and_then(number);
        let y = args.get("y").and_then(number);
        if let (Some(x), Some(y)) = (x, y) {
            if let Some(rx) = fraction(x, rect.x, rect.width) {
                if let Some(ry) = fraction(y, rect.y, rect.height) {
                    next.remove("x");
                    next.remove("y");
                    next.insert("rx".to_string(), serde_json::json!(rx));
                    next.insert("ry".to_string(), serde_json::json!(ry));
                    if let Some(anchor) = nearest_anchor(x, y, anchors) {
                        next.insert("anchor".to_string(), anchor);
                    }
                }
            }
        }
    } else if tool == "drag" {
        let coords = ["x1", "y1", "x2", "y2"].map(|name| args.get(name).and_then(number));
        if coords.iter().all(Option::is_some) {
            let (x1, y1) = (coords[0].unwrap_or(0.0), coords[1].unwrap_or(0.0));
            let (x2, y2) = (coords[2].unwrap_or(0.0), coords[3].unwrap_or(0.0));
            let rx1 = fraction(x1, rect.x, rect.width);
            let ry1 = fraction(y1, rect.y, rect.height);
            let rx2 = fraction(x2, rect.x, rect.width);
            let ry2 = fraction(y2, rect.y, rect.height);
            if let (Some(rx1), Some(ry1), Some(rx2), Some(ry2)) = (rx1, ry1, rx2, ry2) {
                for name in ["x1", "y1", "x2", "y2"] {
                    next.remove(name);
                }
                for (name, value) in [("rx1", rx1), ("ry1", ry1), ("rx2", rx2), ("ry2", ry2)] {
                    next.insert(name.to_string(), serde_json::json!(value));
                }
                if let Some(anchor) = nearest_anchor(x1, y1, anchors) {
                    next.insert("anchor1".to_string(), anchor);
                }
                if let Some(anchor) = nearest_anchor(x2, y2, anchors) {
                    next.insert("anchor2".to_string(), anchor);
                }
            }
        }
    }
    serde_json::json!({ "tool": tool, "args": next })
}

#[cfg(test)]
pub fn relativize(action: &serde_json::Value, rect: &crate::screen::Rect) -> serde_json::Value {
    relativize_anchored(action, rect, &[])
}

fn inside(fraction: f64, size: i32) -> i32 {
    ((fraction * f64::from(size)).round() as i32).clamp(0, size - 1)
}

fn anchored_point(
    anchor: &serde_json::Value,
    rect: &crate::screen::Rect,
    locate: &dyn Fn(&str) -> Option<crate::screen::Rect>,
) -> Option<(i32, i32)> {
    let name = anchor.get("name")?.as_str()?;
    let dx = anchor.get("dx")?.as_i64()? as i32;
    let dy = anchor.get("dy")?.as_i64()? as i32;
    let area = locate(name)?;
    if area.width <= 0 || area.height <= 0 {
        return None;
    }
    let x = area.x + area.width / 2 + dx;
    let y = area.y + area.height / 2 + dy;
    if x < rect.x || y < rect.y || x >= rect.x + rect.width || y >= rect.y + rect.height {
        return None;
    }
    Some((x, y))
}

pub fn expand_anchored(
    args: &serde_json::Value,
    rect: &crate::screen::Rect,
    locate: &dyn Fn(&str) -> Option<crate::screen::Rect>,
) -> Option<serde_json::Value> {
    let legacy = expand(args, rect)?;
    let Some(map) = args.as_object() else {
        return Some(legacy);
    };
    let mut next = legacy.as_object()?.clone();
    if let Some(anchor) = map.get("anchor") {
        if let Some((x, y)) = anchored_point(anchor, rect, locate) {
            next.insert("x".to_string(), serde_json::json!(x));
            next.insert("y".to_string(), serde_json::json!(y));
        }
    }
    for (anchor_key, x_key, y_key) in [("anchor1", "x1", "y1"), ("anchor2", "x2", "y2")] {
        if let Some(anchor) = map.get(anchor_key) {
            if let Some((x, y)) = anchored_point(anchor, rect, locate) {
                next.insert(x_key.to_string(), serde_json::json!(x));
                next.insert(y_key.to_string(), serde_json::json!(y));
            }
        }
    }
    Some(serde_json::Value::Object(next))
}

pub fn expand(args: &serde_json::Value, rect: &crate::screen::Rect) -> Option<serde_json::Value> {
    let map = args.as_object()?;
    let mut next = map.clone();
    if map.contains_key("rx") && map.contains_key("ry") {
        let rx = number(&map["rx"])?;
        let ry = number(&map["ry"])?;
        if !(0.0..=1.0).contains(&rx)
            || !(0.0..=1.0).contains(&ry)
            || rect.width <= 0
            || rect.height <= 0
        {
            return None;
        }
        next.remove("rx");
        next.remove("ry");
        next.insert(
            "x".to_string(),
            serde_json::json!(rect.x + inside(rx, rect.width)),
        );
        next.insert(
            "y".to_string(),
            serde_json::json!(rect.y + inside(ry, rect.height)),
        );
    } else if map.contains_key("rx1") {
        let rx1 = number(map.get("rx1")?)?;
        let ry1 = number(map.get("ry1")?)?;
        let rx2 = number(map.get("rx2")?)?;
        let ry2 = number(map.get("ry2")?)?;
        for value in [rx1, ry1, rx2, ry2] {
            if !(0.0..=1.0).contains(&value) || rect.width <= 0 || rect.height <= 0 {
                return None;
            }
        }
        for name in ["rx1", "ry1", "rx2", "ry2"] {
            next.remove(name);
        }
        for (name, fx, fy) in [("1", rx1, ry1), ("2", rx2, ry2)] {
            next.insert(
                format!("x{name}"),
                serde_json::json!(rect.x + inside(fx, rect.width)),
            );
            next.insert(
                format!("y{name}"),
                serde_json::json!(rect.y + inside(fy, rect.height)),
            );
        }
    }
    Some(serde_json::Value::Object(next))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("murmur-skills-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("skills.json")
    }

    #[test]
    fn normalization_ignores_case_punctuation_and_spacing() {
        assert_eq!(
            normalize("  Abre o Bloco de Notas! "),
            "abre o bloco de notas"
        );
        assert_eq!(normalize("Open   Notepad."), "open notepad");
    }

    #[test]
    fn a_recipe_round_trips_and_matches_exactly() {
        let path = temp("roundtrip");
        let actions = vec![
            serde_json::json!({"tool": "click_control", "args": {"name": "File"}}),
            serde_json::json!({"tool": "type_text", "args": {"text": "hello"}}),
        ];
        assert!(save_at(
            &path,
            &[Skill {
                process: "notepad".to_string(),
                intent: "write hello".to_string(),
                actions: actions.clone(),
                uses: 1,
            }]
        )
        .is_ok());
        let found = find_at(&path, "Notepad", "Write hello!").unwrap();
        assert_eq!(found.actions, actions);
        assert!(find_at(&path, "chrome", "write hello").is_none());
    }

    #[test]
    fn hints_need_a_close_request_and_other_tools_are_refused() {
        let path = temp("hint");
        let _ = fs::remove_file(&path);
        let actions = vec![
            serde_json::json!({"tool": "click_control", "args": {"name": "Save"}}),
            serde_json::json!({"tool": "type_text", "args": {"text": "x"}}),
        ];
        let _guard = LOCK.lock().unwrap();
        save_at(
            &path,
            &[Skill {
                process: "notepad".to_string(),
                intent: "click save then type x".to_string(),
                actions,
                uses: 2,
            }],
        )
        .unwrap();
        assert!(best_hint_at(&path, "notepad", "click save and type x").is_some());
        assert!(best_hint_at(&path, "notepad", "open a browser page").is_none());
        assert!(action_json("run_command", &serde_json::json!({"command": "x"})).is_none());
        assert!(action_json("write_file", &serde_json::json!({"path": "x"})).is_none());
        assert!(action_json("click_control", &serde_json::json!({"name": "OK"})).is_some());
    }

    #[test]
    fn anchor_moves_the_click_with_a_shifted_control() {
        let rect = crate::screen::Rect {
            x: 0,
            y: 0,
            width: 1200,
            height: 800,
        };
        let click = serde_json::json!({"tool": "click_at", "args": {"x": 650, "y": 320}});
        let anchors = vec![(
            "Subject".to_string(),
            crate::screen::Rect {
                x: 200,
                y: 300,
                width: 100,
                height: 40,
            },
        )];
        let stored = relativize_anchored(&click, &rect, &anchors);
        assert_eq!(stored["args"]["anchor"]["name"], "Subject");
        assert_eq!(stored["args"]["anchor"]["dx"], 400);
        assert_eq!(stored["args"]["anchor"]["dy"], 0);
        let moved_anchor = crate::screen::Rect {
            x: 500,
            y: 420,
            width: 100,
            height: 40,
        };
        let expanded = expand_anchored(&stored["args"], &rect, &|name| {
            (name == "Subject").then_some(moved_anchor)
        })
        .unwrap();
        assert_eq!(expanded["x"], serde_json::json!(950));
        assert_eq!(expanded["y"], serde_json::json!(440));
        let fallback = expand_anchored(&stored["args"], &rect, &|_| None).unwrap();
        assert_eq!(fallback["x"], serde_json::json!(650));
    }

    #[test]
    fn click_points_are_stored_relative_and_expanded_to_the_current_window() {
        let rect = crate::screen::Rect {
            x: 100,
            y: 50,
            width: 1000,
            height: 500,
        };
        let click =
            serde_json::json!({"tool": "click_at", "args": {"x": 600, "y": 300, "button": "left"}});
        let stored = relativize(&click, &rect);
        let args = stored["args"].as_object().unwrap();
        assert!(!args.contains_key("x"));
        assert_eq!(args["rx"], serde_json::json!(0.5));
        assert_eq!(args["ry"], serde_json::json!(0.5));
        let moved = crate::screen::Rect {
            x: 0,
            y: 0,
            width: 2000,
            height: 1000,
        };
        let expanded = expand(&stored["args"], &moved).unwrap();
        assert_eq!(expanded["x"], serde_json::json!(1000));
        assert_eq!(expanded["y"], serde_json::json!(500));
        assert_eq!(expanded["button"], serde_json::json!("left"));
        let drag = serde_json::json!({"tool": "drag", "args": {"x1": 100, "y1": 50, "x2": 1100, "y2": 550}});
        let saved = relativize(&drag, &rect);
        assert_eq!(saved["args"]["rx1"], serde_json::json!(0.0));
        assert_eq!(saved["args"]["ry2"], serde_json::json!(1.0));
        let back = expand(&saved["args"], &moved).unwrap();
        assert_eq!(back["x2"], serde_json::json!(1999));
        assert_eq!(back["y2"], serde_json::json!(999));
        let legacy = serde_json::json!({"x": 10, "y": 20});
        assert_eq!(expand(&legacy, &moved).unwrap(), legacy);
        let outside = crate::screen::Rect {
            x: 0,
            y: 0,
            width: 0,
            height: 10,
        };
        assert!(expand(&stored["args"], &outside).is_none());
    }

    #[test]
    fn learning_needs_two_safe_steps_with_a_real_action() {
        let path = temp("learn");
        let only_wait = vec![
            serde_json::json!({"tool": "wait", "args": {"seconds": 1}}),
            serde_json::json!({"tool": "wait", "args": {"seconds": 1}}),
        ];
        assert!(!learn_at(&path, "notepad", "wait twice", &only_wait));
        let unsafe_only = vec![
            serde_json::json!({"tool": "run_command", "args": {"command": "dir"}}),
            serde_json::json!({"tool": "write_file", "args": {"path": "a", "text": "b"}}),
        ];
        assert!(!learn_at(&path, "notepad", "run and write", &unsafe_only));
        let mixed = vec![
            serde_json::json!({"tool": "click_control", "args": {"name": "File"}}),
            serde_json::json!({"tool": "run_command", "args": {"command": "dir"}}),
            serde_json::json!({"tool": "type_text", "args": {"text": "hi"}}),
        ];
        assert!(!learn_at(&path, "notepad", "run and write", &unsafe_only));
        assert!(learn_at(&path, "notepad", "save hi", &mixed));
        let saved = find_at(&path, "notepad", "save hi").unwrap();
        assert_eq!(saved.actions.len(), 2);
        assert!(saved
            .actions
            .iter()
            .all(|action| action["tool"] != "run_command"));
    }

    #[test]
    fn password_actions_are_never_learned() {
        let masked = vec![serde_json::json!({
            "tool": "type_text",
            "args": { "text": "[password]" }
        })];
        assert!(mentions_password(&masked[0]));
        let flagged = [serde_json::json!({
            "tool": "type_text",
            "args": { "text": "secret", "password": true }
        })];
        assert!(mentions_password(&flagged[0]));
        let normal = [serde_json::json!({
            "tool": "type_text",
            "args": { "text": "hello" }
        })];
        assert!(!mentions_password(&normal[0]));
        assert!(!learn("notepad", "type secret", &masked));
    }

    #[test]
    fn secrets_are_redacted_before_a_recipe_is_saved() {
        let path = temp("redact");
        let calls = vec![
            serde_json::json!({"tool": "click_control", "args": {"name": "Field"}}),
            serde_json::json!({"tool": "type_text", "args": {"text": "key sk-abcdefgh12345678"}}),
        ];
        assert!(learn_at(&path, "notepad", "paste key", &calls));
        let saved = find_at(&path, "notepad", "paste key").unwrap();
        let text = serde_json::to_string(&saved.actions).unwrap();
        assert!(text.contains("[redacted]"), "{text}");
        assert!(!text.contains("abcdefgh12345678"), "{text}");
    }
}
