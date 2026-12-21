// SPDX-License-Identifier: AGPL-3.0-only
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, Url, WebviewWindow};

const WINDOW_LABEL: &str = "overlay";
const LABEL_WORDS: usize = 6;
const LABEL_CHARS: usize = 48;
const MARGIN: f64 = 8.0;
const GAP: f64 = 10.0;
const BOX_PAD: f64 = 2.0;
const CIRCLE_PAD: f64 = 6.0;
const ARROW_GAP: f64 = 4.0;
const FADE_MS: u64 = 360;
const NOTE_MARGIN: f64 = 14.0;
const NOTE_MAX_LINES: usize = 12;
const NOTE_LINE_CHARS: usize = 220;
const NOTE_TITLE_CHARS: usize = 80;
const NOTE_PERSIST_SECONDS: u64 = 900;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Scene {
    #[serde(default)]
    pub window: Option<usize>,
    #[serde(default)]
    pub seconds: Option<u64>,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub obstacles: Vec<Rect>,
    #[serde(default)]
    pub note: Option<Note>,
    #[serde(default)]
    pub tip: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Note {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub lines: Vec<String>,
    #[serde(default)]
    pub persist: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Item {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub shape: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Shape {
    Box {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    },
    Circle {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    },
    Label {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        text: String,
        font: f64,
    },
    Arrow {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    },
    Panel {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    },
    Text {
        x: f64,
        y: f64,
        text: String,
        font: f64,
        bold: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Viewport {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Layout {
    pub view: Viewport,
    pub shapes: Vec<Shape>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

fn overlap(a: Area, b: Area) -> f64 {
    let width = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let height = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    if width > 0.0 && height > 0.0 {
        width * height
    } else {
        0.0
    }
}

fn clamp_point(value: f64, low: f64, high: f64) -> f64 {
    if high < low {
        f64::midpoint(low, high)
    } else {
        value.clamp(low, high)
    }
}

fn clean_label(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let joined = clean
        .split_whitespace()
        .take(LABEL_WORDS)
        .collect::<Vec<_>>()
        .join(" ");
    if joined.chars().count() <= LABEL_CHARS {
        joined
    } else {
        let mut out: String = joined.chars().take(LABEL_CHARS - 1).collect();
        out.push('…');
        out
    }
}

fn clipped_target(item: &Item, bounds: Bounds) -> Option<Area> {
    if item.width <= 0 || item.height <= 0 {
        return None;
    }
    let left = i64::from(item.x).max(i64::from(bounds.x));
    let top = i64::from(item.y).max(i64::from(bounds.y));
    let right = (i64::from(item.x) + i64::from(item.width))
        .min(i64::from(bounds.x) + i64::from(bounds.width));
    let bottom = (i64::from(item.y) + i64::from(item.height))
        .min(i64::from(bounds.y) + i64::from(bounds.height));
    if right <= left || bottom <= top {
        return None;
    }
    Some(Area {
        x: left as f64,
        y: top as f64,
        w: (right - left) as f64,
        h: (bottom - top) as f64,
    })
}

fn label_size(raw: &str, bounds: Bounds, scale: f64) -> (String, f64, f64, f64) {
    let mut text = clean_label(raw);
    if text.is_empty() {
        text = "Here".to_string();
    }
    let font = 14.0 * scale;
    let pad_x = 10.0 * scale;
    let height = 30.0 * scale;
    let max_width = (f64::from(bounds.width) - 2.0 * MARGIN * scale)
        .min(300.0 * scale)
        .max(44.0 * scale);
    let char_width = (font * 0.58).max(1.0);
    let fitted = ((max_width - 2.0 * pad_x) / char_width).floor().max(3.0) as usize;
    if text.chars().count() > fitted {
        let mut clipped: String = text.chars().take(fitted.saturating_sub(1)).collect();
        clipped.push('…');
        text = clipped;
    }
    let width = (text.chars().count() as f64 * char_width + 2.0 * pad_x)
        .max(44.0 * scale)
        .min(max_width);
    (text, width, height, font)
}

fn place_label(
    target: Area,
    width: f64,
    height: f64,
    bounds: Area,
    scale: f64,
    occupied: &[Area],
) -> Area {
    let margin = MARGIN * scale;
    let min_x = bounds.x + margin;
    let max_x = (bounds.x + bounds.w - margin - width).max(min_x);
    let min_y = bounds.y + margin;
    let max_y = (bounds.y + bounds.h - margin - height).max(min_y);
    let extended = Area {
        x: target.x - BOX_PAD * scale,
        y: target.y - BOX_PAD * scale,
        w: target.w + 2.0 * BOX_PAD * scale,
        h: target.h + 2.0 * BOX_PAD * scale,
    };
    let extras: [f64; 7] = [0.0, 10.0, 22.0, 38.0, 60.0, 90.0, 130.0];
    let mut best: Option<(f64, Area)> = None;
    for (extra_index, extra) in extras.iter().enumerate() {
        let gap = GAP * scale + extra * scale;
        let cx = target.x + (target.w - width) / 2.0;
        let cy = target.y + (target.h - height) / 2.0;
        let raw = [
            (cx, target.y - gap - height),
            (cx, target.y + target.h + gap),
            (target.x + target.w + gap, cy),
            (target.x - gap - width, cy),
            (target.x, target.y - gap - height),
            (target.x + target.w - width, target.y - gap - height),
            (target.x, target.y + target.h + gap),
            (target.x + target.w - width, target.y + target.h + gap),
            (target.x + target.w + gap, target.y),
            (target.x + target.w + gap, target.y + target.h - height),
            (target.x - gap - width, target.y),
            (target.x - gap - width, target.y + target.h - height),
        ];
        for (index, (raw_x, raw_y)) in raw.into_iter().enumerate() {
            let candidate = Area {
                x: raw_x.clamp(min_x, max_x),
                y: raw_y.clamp(min_y, max_y),
                w: width,
                h: height,
            };
            let hit_target = overlap(candidate, extended);
            let hit_other: f64 = occupied
                .iter()
                .map(|other| overlap(candidate, *other))
                .sum();
            let penalty = hit_target * 1_000_000.0 + hit_other * 1_000.0;
            if penalty == 0.0 && hit_target == 0.0 && hit_other == 0.0 {
                return candidate;
            }
            let score = penalty + extra * 0.5 + index as f64 * 0.01 + extra_index as f64 * 0.0001;
            if best.as_ref().is_none_or(|(known, _)| score < *known) {
                best = Some((score, candidate));
            }
        }
    }
    best.map_or(
        Area {
            x: min_x,
            y: min_y,
            w: width,
            h: height,
        },
        |(_, area)| area,
    )
}

fn arrow_for(label: Area, target: Area, bounds: Area, scale: f64) -> Shape {
    let pad = 8.0 * scale;
    let gap = ARROW_GAP * scale;
    let lx_low = label.x + pad.min(label.w * 0.25);
    let lx_high = label.x + label.w - pad.min(label.w * 0.25);
    let ly_low = label.y + pad.min(label.h * 0.25);
    let ly_high = label.y + label.h - pad.min(label.h * 0.25);
    let tx_low = target.x + pad.min(target.w * 0.25);
    let tx_high = target.x + target.w - pad.min(target.w * 0.25);
    let ty_low = target.y + pad.min(target.h * 0.25);
    let ty_high = target.y + target.h - pad.min(target.h * 0.25);
    let mid_x = target.x + target.w / 2.0;
    let mid_y = target.y + target.h / 2.0;
    let (x1, y1, x2, y2) = if label.y + label.h <= target.y + 0.5 {
        (
            clamp_point(mid_x, lx_low, lx_high),
            label.y + label.h,
            clamp_point(mid_x, tx_low, tx_high),
            target.y - gap,
        )
    } else if label.y >= target.y + target.h - 0.5 {
        (
            clamp_point(mid_x, lx_low, lx_high),
            label.y,
            clamp_point(mid_x, tx_low, tx_high),
            target.y + target.h + gap,
        )
    } else if label.x + label.w <= target.x + 0.5 {
        (
            label.x + label.w,
            clamp_point(mid_y, ly_low, ly_high),
            target.x - gap,
            clamp_point(mid_y, ty_low, ty_high),
        )
    } else if label.x >= target.x + target.w - 0.5 {
        (
            label.x,
            clamp_point(mid_y, ly_low, ly_high),
            target.x + target.w + gap,
            clamp_point(mid_y, ty_low, ty_high),
        )
    } else {
        (
            clamp_point(mid_x, lx_low, lx_high),
            label.y + label.h,
            clamp_point(mid_x, tx_low, tx_high),
            target.y - gap,
        )
    };
    let margin = BOX_PAD * scale;
    let min_x = bounds.x + margin;
    let max_x = bounds.x + bounds.w - margin;
    let min_y = bounds.y + margin;
    let max_y = bounds.y + bounds.h - margin;
    Shape::Arrow {
        x1: clamp_point(x1, min_x, max_x) - bounds.x,
        y1: clamp_point(y1, min_y, max_y) - bounds.y,
        x2: clamp_point(x2, min_x, max_x) - bounds.x,
        y2: clamp_point(y2, min_y, max_y) - bounds.y,
    }
}

fn clean_note_text(raw: &str, max_chars: usize) -> String {
    let clean: String = raw
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let joined = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() <= max_chars {
        joined
    } else {
        let mut out: String = joined.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn wrap_note_text(text: &str, max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.max(4);
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let word_len = word.chars().count();
        if word_len > max_chars {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            let chars: Vec<char> = word.chars().collect();
            for chunk in chars.chunks(max_chars) {
                lines.push(chunk.iter().collect());
            }
            continue;
        }
        let next_len = current.chars().count() + usize::from(!current.is_empty()) + word_len;
        if current.is_empty() {
            current.push_str(word);
        } else if next_len <= max_chars {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn clip_obstacle(rect: Rect, monitor: Area) -> Option<Area> {
    if rect.width <= 0 || rect.height <= 0 {
        return None;
    }
    let left = f64::from(rect.x).max(monitor.x);
    let top = f64::from(rect.y).max(monitor.y);
    let right = (f64::from(rect.x) + f64::from(rect.width)).min(monitor.x + monitor.w);
    let bottom = (f64::from(rect.y) + f64::from(rect.height)).min(monitor.y + monitor.h);
    if right <= left || bottom <= top {
        return None;
    }
    Some(Area {
        x: left,
        y: top,
        w: right - left,
        h: bottom - top,
    })
}

/// 2D anti-occlusion score for a candidate note rectangle. Overlapping the
/// target or its circle costs most, then interactive UIA controls, then edges.
fn note_score(
    candidate: Area,
    monitor: Area,
    obstacles: &[Area],
    targets: &[Area],
    scale: f64,
) -> f64 {
    let obstacle_overlap: f64 = obstacles
        .iter()
        .map(|obstacle| overlap(candidate, *obstacle))
        .sum();
    let target_overlap: f64 = targets
        .iter()
        .map(|target| overlap(candidate, *target))
        .sum();
    let edge_gap = (candidate.x - monitor.x)
        .min(monitor.x + monitor.w - (candidate.x + candidate.w))
        .min(candidate.y - monitor.y)
        .min(monitor.y + monitor.h - (candidate.y + candidate.h))
        .max(0.0);
    let bottom_gap = (monitor.y + monitor.h - (candidate.y + candidate.h)).max(0.0);
    obstacle_overlap * 1_000_000.0
        + target_overlap * 4_000_000.0
        + 600.0 * scale / (edge_gap + 1.0)
        + bottom_gap * 0.03
}

fn place_note(
    width: f64,
    height: f64,
    monitor: Area,
    obstacles: &[Area],
    targets: &[Area],
    scale: f64,
) -> Area {
    let margin = NOTE_MARGIN * scale;
    let min_x = monitor.x + margin;
    let max_x = (monitor.x + monitor.w - margin - width).max(min_x);
    let min_y = monitor.y + margin;
    let max_y = (monitor.y + monitor.h - margin - height).max(min_y);
    let mut xs: Vec<f64> = vec![min_x, max_x, monitor.x + (monitor.w - width) / 2.0];
    let mut ys: Vec<f64> = vec![min_y, max_y, monitor.y + (monitor.h - height) / 2.0];
    for step in 1..16 {
        let t = step as f64 / 16.0;
        xs.push(min_x + (max_x - min_x) * t);
    }
    for step in 1..10 {
        let t = step as f64 / 10.0;
        ys.push(min_y + (max_y - min_y) * t);
    }
    let mut best: Option<(f64, Area)> = None;
    for x in &xs {
        for y in &ys {
            let candidate = Area {
                x: x.clamp(min_x, max_x),
                y: y.clamp(min_y, max_y),
                w: width,
                h: height,
            };
            let score = note_score(candidate, monitor, obstacles, targets, scale);
            if best.as_ref().is_none_or(|(known, _)| score < *known) {
                best = Some((score, candidate));
            }
        }
    }
    best.map_or(
        Area {
            x: min_x,
            y: min_y,
            w: width,
            h: height,
        },
        |(_, area)| area,
    )
}

fn note_shapes(
    note: &Note,
    monitor: Bounds,
    obstacles: &[Rect],
    extra: &[Area],
    scale: f64,
    frame: Area,
) -> Option<Vec<Shape>> {
    let title = clean_note_text(&note.title, NOTE_TITLE_CHARS);
    let body: Vec<String> = note
        .lines
        .iter()
        .take(NOTE_MAX_LINES)
        .map(|line| clean_note_text(line, NOTE_LINE_CHARS))
        .filter(|line| !line.is_empty())
        .collect();
    if title.is_empty() && body.is_empty() {
        return None;
    }
    let monitor_area = Area {
        x: f64::from(monitor.x),
        y: f64::from(monitor.y),
        w: f64::from(monitor.width.max(1)),
        h: f64::from(monitor.height.max(1)),
    };
    let margin = NOTE_MARGIN * scale;
    let avail_w = (monitor_area.w - 2.0 * margin).max(120.0);
    let avail_h = (monitor_area.h - 2.0 * margin).max(120.0);
    let pad_x = 16.0 * scale;
    let pad_y = 13.0 * scale;
    let title_font = 16.5 * scale;
    let title_line = 25.0 * scale;
    let line_font = 14.5 * scale;
    let line_h = 21.0 * scale;
    let gap = 6.0 * scale;
    let panel_w = (360.0 * scale).min(avail_w).max(120.0_f64.min(avail_w));
    let inner_w = (panel_w - 2.0 * pad_x).max(40.0);
    let max_body_chars = ((inner_w / (line_font * 0.53)).floor() as usize).clamp(8, 96);
    let max_title_chars = ((inner_w / (title_font * 0.56)).floor() as usize).clamp(8, 72);
    let mut title_lines: Vec<String> = if title.is_empty() {
        Vec::new()
    } else {
        wrap_note_text(&title, max_title_chars)
    };
    if title_lines.len() > 2 {
        title_lines.truncate(2);
        if let Some(last) = title_lines.last_mut() {
            while last.chars().count() >= max_title_chars {
                last.pop();
            }
            let mut clipped = last.trim_end().to_string();
            clipped.push('…');
            *last = clipped;
        }
    }
    let bullets = body.len() > 1;
    let mut wrapped_body: Vec<String> = Vec::new();
    for raw in &body {
        let prefix = if bullets { "• " } else { "" };
        let width = max_body_chars.saturating_sub(prefix.chars().count()).max(6);
        for (index, part) in wrap_note_text(raw, width).into_iter().enumerate() {
            if index == 0 {
                wrapped_body.push(format!("{prefix}{part}"));
            } else {
                wrapped_body.push(format!("{}{part}", " ".repeat(prefix.chars().count())));
            }
        }
    }
    let fixed_h = pad_y * 2.0
        + title_lines.len() as f64 * title_line
        + if !title_lines.is_empty() && !wrapped_body.is_empty() {
            gap
        } else {
            0.0
        };
    let room_for_body = (avail_h - fixed_h).max(line_h);
    let max_body_lines = ((room_for_body / line_h).floor() as usize).max(1);
    if wrapped_body.len() > max_body_lines {
        wrapped_body.truncate(max_body_lines);
        if let Some(last) = wrapped_body.last_mut() {
            while last.chars().count() >= max_body_chars {
                last.pop();
            }
            let mut clipped = last.trim_end().to_string();
            clipped.push('…');
            *last = clipped;
        }
    }
    let panel_h = (fixed_h + wrapped_body.len() as f64 * line_h).min(avail_h);
    let obstacle_areas: Vec<Area> = obstacles
        .iter()
        .filter_map(|rect| clip_obstacle(*rect, monitor_area))
        .collect();
    let placed = place_note(
        panel_w,
        panel_h,
        monitor_area,
        &obstacle_areas,
        extra,
        scale,
    );
    let mut shapes = vec![Shape::Panel {
        x: placed.x - frame.x,
        y: placed.y - frame.y,
        w: panel_w,
        h: panel_h,
    }];
    let inner_x = placed.x + pad_x - frame.x;
    let mut cursor = placed.y + pad_y;
    for line in &title_lines {
        shapes.push(Shape::Text {
            x: inner_x,
            y: cursor + title_line / 2.0 - frame.y,
            text: line.clone(),
            font: title_font,
            bold: true,
        });
        cursor += title_line;
    }
    if !title_lines.is_empty() && !wrapped_body.is_empty() {
        cursor += gap;
    }
    for line in &wrapped_body {
        shapes.push(Shape::Text {
            x: inner_x,
            y: cursor + line_h / 2.0 - frame.y,
            text: line.clone(),
            font: line_font,
            bold: false,
        });
        cursor += line_h;
    }
    Some(shapes)
}

pub fn layout_for(scene: &Scene, bounds: Bounds, scale: f64, monitor: Bounds) -> Layout {
    let scale = if scale.is_finite() {
        scale.clamp(0.5, 4.0)
    } else {
        1.0
    };
    let width = bounds.width.max(1);
    let height = bounds.height.max(1);
    let screen = Area {
        x: f64::from(bounds.x),
        y: f64::from(bounds.y),
        w: f64::from(width),
        h: f64::from(height),
    };
    let mut targets: Vec<(Area, String, bool)> = Vec::new();
    for item in &scene.items {
        let Some(area) = clipped_target(item, bounds) else {
            continue;
        };
        let label = item.label.as_deref().map(clean_label).unwrap_or_default();
        let circle = item
            .shape
            .as_deref()
            .is_some_and(|shape| shape.eq_ignore_ascii_case("circle"));
        targets.push((area, label, circle));
    }
    let mut shapes: Vec<Shape> = Vec::new();
    for (area, _, circle) in &targets {
        if *circle {
            let pad = CIRCLE_PAD * scale;
            shapes.push(Shape::Circle {
                x: area.x - screen.x - pad,
                y: area.y - screen.y - pad,
                w: area.w + 2.0 * pad,
                h: area.h + 2.0 * pad,
            });
        } else {
            shapes.push(Shape::Box {
                x: area.x - screen.x,
                y: area.y - screen.y,
                w: area.w,
                h: area.h,
            });
        }
    }
    let mut occupied: Vec<Area> = targets
        .iter()
        .map(|(area, _, _)| Area {
            x: area.x - BOX_PAD * scale,
            y: area.y - BOX_PAD * scale,
            w: area.w + 2.0 * BOX_PAD * scale,
            h: area.h + 2.0 * BOX_PAD * scale,
        })
        .collect();
    for (target, raw, _) in &targets {
        if raw.trim().is_empty() {
            continue;
        }
        let (text, label_w, label_h, font) = label_size(raw, bounds, scale);
        let placed = place_label(*target, label_w, label_h, screen, scale, &occupied);
        occupied.push(Area {
            x: placed.x - BOX_PAD * scale,
            y: placed.y - BOX_PAD * scale,
            w: placed.w + 2.0 * BOX_PAD * scale,
            h: placed.h + 2.0 * BOX_PAD * scale,
        });
        let arrow = arrow_for(placed, *target, screen, scale);
        shapes.push(Shape::Label {
            x: placed.x - screen.x,
            y: placed.y - screen.y,
            w: placed.w,
            h: placed.h,
            text,
            font,
        });
        shapes.push(arrow);
    }
    if let Some(note) = scene.note.as_ref() {
        let target_areas: Vec<Area> = targets.iter().map(|(area, _, _)| *area).collect();
        if let Some(note_shapes) = note_shapes(
            note,
            monitor,
            &scene.obstacles,
            &target_areas,
            scale,
            screen,
        ) {
            shapes.extend(note_shapes);
        }
    }
    Layout {
        view: Viewport {
            width: f64::from(width),
            height: f64::from(height),
        },
        shapes,
    }
}

struct State {
    generation: u64,
    active: bool,
    ready: bool,
    persistent: bool,
    tip: bool,
    targets: Vec<Rect>,
    script: Option<String>,
}

static STATE: Mutex<State> = Mutex::new(State {
    generation: 0,
    active: false,
    ready: false,
    persistent: false,
    tip: false,
    targets: Vec::new(),
    script: None,
});

#[cfg(windows)]
fn window_process(owner: Option<usize>) -> Option<u32> {
    extern "system" {
        fn GetForegroundWindow() -> *mut core::ffi::c_void;
        fn GetWindowThreadProcessId(window: *mut core::ffi::c_void, process: *mut u32) -> u32;
    }
    unsafe {
        let window = owner.map_or_else(
            || GetForegroundWindow(),
            |raw| raw as *mut core::ffi::c_void,
        );
        if window.is_null() {
            return None;
        }
        let mut process = 0u32;
        GetWindowThreadProcessId(window, &raw mut process);
        (process != 0).then_some(process)
    }
}

#[cfg(not(windows))]
fn window_process(_owner: Option<usize>) -> Option<u32> {
    None
}

#[cfg(windows)]
fn foreground_process() -> Option<u32> {
    window_process(None)
}

#[cfg(not(windows))]
fn foreground_process() -> Option<u32> {
    None
}

#[cfg(windows)]
fn monitor_bounds(owner: Option<usize>) -> Option<Bounds> {
    #[repr(C)]
    struct NativeRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct MonitorInfo {
        size: u32,
        monitor: NativeRect,
        work: NativeRect,
        flags: u32,
    }
    extern "system" {
        fn GetForegroundWindow() -> *mut core::ffi::c_void;
        fn MonitorFromWindow(window: *mut core::ffi::c_void, flags: u32) -> *mut core::ffi::c_void;
        fn GetMonitorInfoW(monitor: *mut core::ffi::c_void, info: *mut MonitorInfo) -> i32;
    }
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    unsafe {
        let window = owner.map_or_else(
            || GetForegroundWindow(),
            |raw| raw as *mut core::ffi::c_void,
        );
        if window.is_null() {
            return None;
        }
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return None;
        }
        let empty = || NativeRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let mut info = MonitorInfo {
            size: std::mem::size_of::<MonitorInfo>() as u32,
            monitor: empty(),
            work: empty(),
            flags: 0,
        };
        if GetMonitorInfoW(monitor, &raw mut info) == 0 {
            return None;
        }
        let width = info.work.right - info.work.left;
        let height = info.work.bottom - info.work.top;
        if width <= 0 || height <= 0 {
            return None;
        }
        Some(Bounds {
            x: info.work.left,
            y: info.work.top,
            width,
            height,
        })
    }
}

#[cfg(not(windows))]
fn monitor_bounds(_owner: Option<usize>) -> Option<Bounds> {
    None
}

#[cfg(windows)]
fn monitor_scale(owner: Option<usize>) -> Option<f64> {
    extern "system" {
        fn GetForegroundWindow() -> *mut core::ffi::c_void;
        fn MonitorFromWindow(window: *mut core::ffi::c_void, flags: u32) -> *mut core::ffi::c_void;
        fn GetDpiForMonitor(
            monitor: *mut core::ffi::c_void,
            dpi_type: i32,
            dpi_x: *mut u32,
            dpi_y: *mut u32,
        ) -> i32;
    }
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const MDT_EFFECTIVE_DPI: i32 = 0;
    unsafe {
        let window = owner.map_or_else(
            || GetForegroundWindow(),
            |raw| raw as *mut core::ffi::c_void,
        );
        if window.is_null() {
            return None;
        }
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return None;
        }
        let mut dpi_x = 0u32;
        let mut dpi_y = 0u32;
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &raw mut dpi_x, &raw mut dpi_y) != 0
            || dpi_x == 0
        {
            return None;
        }
        Some(f64::from(dpi_x) / 96.0)
    }
}

#[cfg(not(windows))]
fn monitor_scale(_owner: Option<usize>) -> Option<f64> {
    None
}

#[cfg(windows)]
fn virtual_bounds() -> Bounds {
    extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
    }
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;
    let (x, y, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if width > 0 && height > 0 {
        Bounds {
            x,
            y,
            width,
            height,
        }
    } else {
        Bounds {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }
    }
}

#[cfg(not(windows))]
fn virtual_bounds() -> Bounds {
    Bounds {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    }
}

fn address(handle: &AppHandle) -> Option<(u16, String)> {
    handle
        .try_state::<crate::Address>()
        .and_then(|address| address.0.lock().ok().and_then(|slot| slot.clone()))
}

static CURSOR_ON: AtomicBool = AtomicBool::new(false);
static CURSOR_STARTED: AtomicBool = AtomicBool::new(false);

fn cursor_from_engine(port: u16, token: &str) -> Option<serde_json::Value> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    let request = format!(
        "GET /agent/cursor HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    let (head, body) = response.split_once("\r\n\r\n")?;
    if !head.lines().next().unwrap_or("").contains(" 200 ") {
        return None;
    }
    serde_json::from_str(body.trim()).ok()
}

pub fn hide_cursor(handle: &AppHandle) {
    CURSOR_ON.store(false, Ordering::SeqCst);
    if let Some(window) = handle.get_webview_window(WINDOW_LABEL) {
        let _ = window.eval("window.murmurOverlay&&window.murmurOverlay.cursor({visible:false})");
        let scene_active = STATE.lock().is_ok_and(|state| state.active);
        if !scene_active {
            let _ = window.hide();
        }
    }
}

/// Polls the engine for the Murmur pointer and draws it on the overlay window
/// whenever an action moves or clicks.
pub fn start_cursor_watch(handle: AppHandle) {
    if CURSOR_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut shown = false;
        loop {
            if !crate::companion::visible(&handle) {
                if shown || CURSOR_ON.load(Ordering::SeqCst) {
                    shown = false;
                    hide_cursor(&handle);
                }
                std::thread::sleep(Duration::from_millis(40));
                continue;
            }
            let Some((port, token)) = address(&handle) else {
                std::thread::sleep(Duration::from_millis(120));
                continue;
            };
            let Some(state) = cursor_from_engine(port, &token) else {
                std::thread::sleep(Duration::from_millis(80));
                continue;
            };
            let visible = state
                .get("visible")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            if visible {
                let bounds = virtual_bounds();
                let window = if shown {
                    if let Some(window) = handle.get_webview_window(WINDOW_LABEL) {
                        Some(window)
                    } else {
                        shown = false;
                        ensure_window(&handle, bounds).ok()
                    }
                } else {
                    ensure_window(&handle, bounds).ok()
                };
                let Some(window) = window else {
                    std::thread::sleep(Duration::from_millis(80));
                    continue;
                };
                let scale = window.scale_factor().unwrap_or(1.0);
                let scale = if scale > 0.0 { scale } else { 1.0 };
                let x = state
                    .get("x")
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(0)
                    .saturating_sub(i64::from(bounds.x)) as f64
                    / scale;
                let y = state
                    .get("y")
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(0)
                    .saturating_sub(i64::from(bounds.y)) as f64
                    / scale;
                let payload = serde_json::json!({
                    "x": x,
                    "y": y,
                    "down": state.get("down").and_then(serde_json::Value::as_bool).unwrap_or(false),
                    "pulse": state.get("pulse").and_then(serde_json::Value::as_u64).unwrap_or(0),
                    "label": state.get("label").and_then(|value| value.as_str()).unwrap_or("Murmur"),
                    "visible": true,
                });
                if !shown {
                    let _ = window.show();
                    #[cfg(windows)]
                    if let Ok(raw) = window.hwnd() {
                        dictate_core::focus::no_activate(raw.0 as usize, true);
                    }
                }
                CURSOR_ON.store(true, Ordering::SeqCst);
                shown = true;
                let _ = window.eval(format!(
                    "window.murmurOverlay&&window.murmurOverlay.cursor({payload})"
                ));
                std::thread::sleep(Duration::from_millis(16));
            } else {
                if shown || CURSOR_ON.load(Ordering::SeqCst) {
                    shown = false;
                    hide_cursor(&handle);
                }
                std::thread::sleep(Duration::from_millis(24));
            }
        }
    });
}

fn ensure_window(handle: &AppHandle, bounds: Bounds) -> Result<WebviewWindow, String> {
    let window = if let Some(window) = handle.get_webview_window(WINDOW_LABEL) {
        window
    } else {
        let url = Url::parse("about:blank").map_err(|error| error.to_string())?;
        let built = tauri::WebviewWindowBuilder::new(
            handle,
            WINDOW_LABEL,
            tauri::WebviewUrl::External(url),
        )
        .title("Murmur Overlay")
        .inner_size(640.0, 360.0)
        .min_inner_size(8.0, 8.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .focused(false)
        .transparent(true)
        .background_color(tauri::window::Color(0, 0, 0, 0))
        .build()
        .map_err(|error| format!("cannot create the overlay window: {error}"))?;
        built
    };
    let loaded = window.url().is_ok_and(|url| url.path() == "/overlay");
    if !loaded {
        let Some((port, token)) = address(handle) else {
            return Err("the engine address is not ready for the overlay".to_string());
        };
        let url = Url::parse(&format!("http://127.0.0.1:{port}/overlay?t={token}"))
            .map_err(|error| format!("cannot build the overlay address: {error}"))?;
        if let Ok(mut state) = STATE.lock() {
            state.ready = false;
        }
        window
            .navigate(url)
            .map_err(|error| format!("cannot open the overlay page: {error}"))?;
    }
    let _ = window.set_size(PhysicalSize::new(
        bounds.width.max(1) as u32,
        bounds.height.max(1) as u32,
    ));
    let _ = window.set_position(PhysicalPosition::new(bounds.x, bounds.y));
    let _ = window.set_ignore_cursor_events(true);
    let _ = window.set_always_on_top(true);
    #[cfg(windows)]
    if let Ok(raw) = window.hwnd() {
        dictate_core::focus::no_activate(raw.0 as usize, true);
    }
    Ok(window)
}

fn is_current(generation: u64) -> bool {
    STATE
        .lock()
        .is_ok_and(|state| state.active && state.generation == generation)
}

fn watch(
    handle: AppHandle,
    generation: u64,
    owner: Option<usize>,
    owner_process: Option<u32>,
    persistent: bool,
    seconds: u64,
) {
    let started = Instant::now();
    let mut last_focus = Instant::now();
    loop {
        if !is_current(generation) {
            return;
        }
        let elapsed = started.elapsed();
        if elapsed >= Duration::from_secs(seconds) {
            if let Some(window) = handle.get_webview_window(WINDOW_LABEL) {
                let _ = window.eval("window.murmurOverlay&&window.murmurOverlay.fade()");
            }
            std::thread::sleep(Duration::from_millis(FADE_MS));
            if is_current(generation) {
                clear(&handle, "timeout");
            }
            return;
        }
        if elapsed >= Duration::from_millis(260)
            && last_focus.elapsed() >= Duration::from_millis(140)
        {
            last_focus = Instant::now();
            if let Some(owner) = owner {
                if dictate_core::focus::foreground() != Some(owner) {
                    let changed = if persistent {
                        match owner_process {
                            Some(process) => foreground_process() != Some(process),
                            None => true,
                        }
                    } else {
                        true
                    };
                    if changed && is_current(generation) {
                        clear(&handle, if persistent { "app" } else { "focus" });
                        return;
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(80));
    }
}

pub fn prepare(handle: &AppHandle) -> Result<(), String> {
    let bounds = virtual_bounds();
    let window = ensure_window(handle, bounds)?;
    let _ = window.hide();
    start_cursor_watch(handle.clone());
    Ok(())
}

#[tauri::command]
pub fn overlay_show(handle: AppHandle, scene: serde_json::Value) -> Result<(), String> {
    let scene: Scene = serde_json::from_value(scene).map_err(|error| error.to_string())?;
    let has_items = scene
        .items
        .iter()
        .any(|item| item.width > 0 && item.height > 0);
    let has_note = scene.note.as_ref().is_some_and(|note| {
        !clean_note_text(&note.title, NOTE_TITLE_CHARS).is_empty()
            || note
                .lines
                .iter()
                .any(|line| !clean_note_text(line, NOTE_LINE_CHARS).is_empty())
    });
    if !has_items && !has_note {
        clear(&handle, "empty");
        return Ok(());
    }
    let bounds = virtual_bounds();
    let owner = scene
        .window
        .filter(|raw| *raw != 0)
        .or_else(dictate_core::focus::foreground);
    let monitor = monitor_bounds(owner).unwrap_or(bounds);
    let window = ensure_window(&handle, bounds)?;
    let scale = monitor_scale(owner)
        .or_else(|| window.scale_factor().ok())
        .unwrap_or(1.0);
    let geometry = layout_for(&scene, bounds, scale, monitor);
    let persistent = has_note && scene.note.as_ref().is_some_and(|note| note.persist);
    let fallback_seconds = if persistent {
        NOTE_PERSIST_SECONDS
    } else {
        u64::from(dictate_core::settings::load().annotation_seconds)
    };
    let seconds = scene
        .seconds
        .unwrap_or(fallback_seconds)
        .clamp(2, if persistent { 1800 } else { 60 });
    let payload = serde_json::json!({ "view": geometry.view, "shapes": geometry.shapes });
    let script = format!("window.murmurOverlay&&window.murmurOverlay.show({payload})");
    let targets: Vec<Rect> = scene
        .items
        .iter()
        .filter(|item| item.width > 0 && item.height > 0)
        .map(|item| Rect {
            x: item.x,
            y: item.y,
            width: item.width,
            height: item.height,
        })
        .collect();
    let (generation, ready) = {
        let mut state = STATE
            .lock()
            .map_err(|_| "the overlay state is unavailable".to_string())?;
        state.generation = state.generation.wrapping_add(1);
        state.active = true;
        state.persistent = persistent;
        state.tip = scene.tip;
        state.targets = targets;
        state.script = Some(script.clone());
        (state.generation, state.ready)
    };
    if ready {
        let _ = window.eval(&script);
    }
    let _ = window.show();
    #[cfg(windows)]
    if let Ok(raw) = window.hwnd() {
        dictate_core::focus::reveal(raw.0 as usize);
    }
    let worker = handle.clone();
    let owner_process = if persistent {
        window_process(owner)
    } else {
        None
    };
    std::thread::spawn(move || {
        watch(
            worker,
            generation,
            owner,
            owner_process,
            persistent,
            seconds,
        );
    });
    Ok(())
}

#[tauri::command]
pub fn overlay_ready(handle: AppHandle) {
    let script = {
        let Ok(mut state) = STATE.lock() else {
            return;
        };
        state.ready = true;
        state.script.clone()
    };
    if let Some(window) = handle.get_webview_window(WINDOW_LABEL) {
        if let Some(script) = script {
            let _ = window.eval(&script);
        }
    }
}

#[tauri::command]
pub fn overlay_clear(handle: AppHandle) {
    clear(&handle, "clear");
}

pub fn clear(handle: &AppHandle, _reason: &str) {
    if let Ok(mut state) = STATE.lock() {
        state.generation = state.generation.wrapping_add(1);
        state.active = false;
        state.persistent = false;
        state.tip = false;
        state.targets.clear();
        state.script = None;
    }
    if let Some(window) = handle.get_webview_window(WINDOW_LABEL) {
        let _ = window.eval("window.murmurOverlay&&window.murmurOverlay.clear()");
        if !CURSOR_ON.load(Ordering::SeqCst) {
            let _ = window.hide();
        }
    }
}

pub fn dismiss_transient(handle: &AppHandle, reason: &str) -> bool {
    let transient = STATE
        .lock()
        .is_ok_and(|state| state.active && !state.persistent);
    if transient {
        clear(handle, reason);
    }
    transient
}

pub fn dismiss_tip(handle: &AppHandle, reason: &str) -> bool {
    let tip = STATE.lock().is_ok_and(|state| state.active && state.tip);
    if tip {
        clear(handle, reason);
    }
    tip
}

pub fn click_target(handle: &AppHandle, x: i32, y: i32) -> bool {
    let hit = STATE.lock().is_ok_and(|state| {
        state.active
            && state.targets.iter().any(|rect| {
                x >= rect.x
                    && x < rect.x.saturating_add(rect.width)
                    && y >= rect.y
                    && y < rect.y.saturating_add(rect.height)
            })
    });
    if hit {
        clear(handle, "target_clicked");
    }
    hit
}

#[cfg(test)]
mod tests {
    use super::{layout_for, note_score, Area, Bounds, Item, Layout, Note, Rect, Scene, Shape};

    fn layout(scene: &Scene, bounds: Bounds, scale: f64) -> Layout {
        layout_for(scene, bounds, scale, bounds)
    }

    fn scene(items: Vec<Item>) -> Scene {
        Scene {
            window: None,
            seconds: Some(8),
            items,
            obstacles: Vec::new(),
            note: None,
            tip: false,
        }
    }

    fn item(x: i32, y: i32, width: i32, height: i32, label: &str) -> Item {
        Item {
            x,
            y,
            width,
            height,
            label: Some(label.to_string()),
            shape: None,
        }
    }

    fn rect_of(shape: &Shape) -> (f64, f64, f64, f64) {
        match shape {
            Shape::Box { x, y, w, h }
            | Shape::Circle { x, y, w, h }
            | Shape::Label { x, y, w, h, .. }
            | Shape::Panel { x, y, w, h } => (*x, *y, *w, *h),
            Shape::Arrow { .. } | Shape::Text { .. } => (0.0, 0.0, 0.0, 0.0),
        }
    }

    fn overlaps(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
        let width = (a.0 + a.2).min(b.0 + b.2) - a.0.max(b.0);
        let height = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
        width > 0.01 && height > 0.01
    }

    fn inside(shape: (f64, f64, f64, f64), bounds: Bounds) -> bool {
        shape.0 >= -0.01
            && shape.1 >= -0.01
            && shape.0 + shape.2 <= f64::from(bounds.width) + 0.01
            && shape.1 + shape.3 <= f64::from(bounds.height) + 0.01
    }

    #[test]
    fn a_label_never_covers_its_target_or_leaves_the_screen() {
        let bounds = Bounds {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let result = layout(
            &scene(vec![item(900, 500, 120, 40, "Save the file now")]),
            bounds,
            1.0,
        );
        let box_shape = &result.shapes[0];
        let label = result
            .shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Label {
                    x, y, w, h, text, ..
                } => Some(((*x, *y, *w, *h), text.clone())),
                _ => None,
            })
            .expect("label");
        assert_eq!(label.1, "Save the file now");
        assert!(inside(label.0, bounds));
        assert!(!overlaps(label.0, rect_of(box_shape)));
        let arrow = result
            .shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Arrow { x1, y1, x2, y2 } => Some((*x1, *y1, *x2, *y2)),
                _ => None,
            })
            .expect("arrow");
        assert!(arrow.0 >= 0.0 && arrow.0 <= 1920.0 && arrow.1 >= 0.0 && arrow.1 <= 1080.0);
        assert!(arrow.2 >= 0.0 && arrow.2 <= 1920.0 && arrow.3 >= 0.0 && arrow.3 <= 1080.0);
        let target = rect_of(box_shape);
        let inside_target = arrow.2 > target.0 + 1.0
            && arrow.2 < target.0 + target.2 - 1.0
            && arrow.3 > target.1 + 1.0
            && arrow.3 < target.1 + target.3 - 1.0;
        assert!(!inside_target, "arrow tip must stay outside the target");
    }

    #[test]
    fn corner_targets_get_a_label_inside_the_screen() {
        let bounds = Bounds {
            x: 0,
            y: 0,
            width: 1366,
            height: 768,
        };
        for (x, y) in [(0, 0), (1240, 0), (0, 728), (1240, 728)] {
            let result = layout(
                &scene(vec![item(x, y, 120, 36, "Click here to continue")]),
                bounds,
                1.0,
            );
            let target = rect_of(&result.shapes[0]);
            let label = result
                .shapes
                .iter()
                .find_map(|shape| match shape {
                    Shape::Label { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
                    _ => None,
                })
                .expect("label");
            assert!(
                inside(label, bounds),
                "label outside for ({x},{y}): {label:?}"
            );
            assert!(
                !overlaps(label, target),
                "label covers target for ({x},{y})"
            );
        }
    }

    #[test]
    fn multi_annotations_keep_their_labels_apart_and_on_negative_monitors() {
        let bounds = Bounds {
            x: -1920,
            y: 0,
            width: 3840,
            height: 1080,
        };
        let result = layout(
            &scene(vec![
                item(-1200, 400, 140, 40, "First control"),
                item(-900, 400, 140, 40, "Second control"),
                item(200, 400, 140, 40, "Third control"),
            ]),
            bounds,
            1.0,
        );
        let labels: Vec<(f64, f64, f64, f64)> = result
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Label { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
                _ => None,
            })
            .collect();
        assert_eq!(labels.len(), 3);
        let boxes: Vec<(f64, f64, f64, f64)> = result
            .shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Box { .. }))
            .map(rect_of)
            .collect();
        for (index, label) in labels.iter().enumerate() {
            assert!(inside(*label, bounds));
            for other in labels.iter().skip(index + 1) {
                assert!(!overlaps(*label, *other));
            }
            for target in &boxes {
                assert!(!overlaps(*label, *target));
            }
        }
    }

    #[test]
    fn scaled_labels_stay_inside_negative_monitors() {
        let bounds = Bounds {
            x: -1920,
            y: -200,
            width: 3840,
            height: 1400,
        };
        let result = layout(
            &scene(vec![
                item(-1800, -150, 160, 48, "First control"),
                item(1500, 1100, 160, 48, "Second control"),
            ]),
            bounds,
            1.5,
        );
        let labels: Vec<(f64, f64, f64, f64)> = result
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Label { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
                _ => None,
            })
            .collect();
        assert_eq!(labels.len(), 2);
        for label in &labels {
            assert!(inside(*label, bounds));
        }
        assert!(!overlaps(labels[0], labels[1]));
        assert!(result.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Label { font, .. } if (*font - 21.0).abs() < 0.01
        )));
    }

    #[test]
    fn labels_are_short_plain_and_safe() {
        let bounds = Bounds {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        let result = layout(
            &scene(vec![item(
                300,
                250,
                100,
                30,
                "one two\nthree four five six seven eight",
            )]),
            bounds,
            1.0,
        );
        let text = result
            .shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Label { text, .. } => Some(text.clone()),
                _ => None,
            })
            .expect("label");
        assert_eq!(text, "one two three four five six");
        assert_eq!(result.view.width, 800.0);
    }

    #[test]
    fn a_note_goes_to_a_free_side_of_the_active_monitor() {
        let frame = Bounds {
            x: -1920,
            y: 0,
            width: 3840,
            height: 1080,
        };
        let monitor = Bounds {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let note = Note {
            title: "Pancakes".to_string(),
            lines: vec![
                "200 g flour".to_string(),
                "2 eggs".to_string(),
                "300 ml milk".to_string(),
            ],
            persist: true,
        };
        let mut scene = scene(Vec::new());
        scene.note = Some(note);
        scene.obstacles = vec![
            Rect {
                x: 0,
                y: 0,
                width: 520,
                height: 1080,
            },
            Rect {
                x: 1400,
                y: 0,
                width: 520,
                height: 1080,
            },
        ];
        let result = layout_for(&scene, frame, 1.0, monitor);
        let panel = result
            .shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Panel { x, y, w, h } => Some((*x, *y, *w, *h)),
                _ => None,
            })
            .expect("note panel");
        assert!(inside(panel, frame));
        let global = (
            panel.0 + f64::from(frame.x),
            panel.1 + f64::from(frame.y),
            panel.2,
            panel.3,
        );
        assert!(global.0 >= f64::from(monitor.x) - 0.01);
        assert!(global.0 + global.2 <= f64::from(monitor.x + monitor.width) + 0.01);
        assert!(global.1 >= f64::from(monitor.y) - 0.01);
        assert!(global.1 + global.3 <= f64::from(monitor.y + monitor.height) + 0.01);
        for obstacle in &scene.obstacles {
            let obstacle = (
                f64::from(obstacle.x),
                f64::from(obstacle.y),
                f64::from(obstacle.width),
                f64::from(obstacle.height),
            );
            assert!(!overlaps(global, obstacle), "the note covers a control");
        }
        let texts: Vec<&str> = result
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text { text, bold, .. } => Some((text.as_str(), *bold)),
                _ => None,
            })
            .map(|(text, _)| text)
            .collect();
        assert!(texts.contains(&"Pancakes"));
        assert!(texts.iter().any(|text| text.contains("200 g flour")));
        let bold = result.shapes.iter().any(|shape| {
            matches!(
                shape,
                Shape::Text { text, bold: true, .. } if text == "Pancakes"
            )
        });
        assert!(bold);
    }

    #[test]
    fn a_long_note_stays_inside_the_monitor() {
        let bounds = Bounds {
            x: 0,
            y: 0,
            width: 1366,
            height: 768,
        };
        let note = Note {
            title: "A very long title for a small screen note that keeps wrapping".to_string(),
            lines: (0..12)
                .map(|index| format!("Step {index}: {}", "word ".repeat(80)))
                .collect(),
            persist: false,
        };
        let mut scene = scene(Vec::new());
        scene.note = Some(note);
        let result = layout_for(&scene, bounds, 1.0, bounds);
        let panel = result
            .shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Panel { x, y, w, h } => Some((*x, *y, *w, *h)),
                _ => None,
            })
            .expect("note panel");
        assert!(inside(panel, bounds));
        for shape in &result.shapes {
            if let Shape::Text { x, y, .. } = shape {
                assert!(*x >= panel.0 && *x <= panel.0 + panel.2);
                assert!(*y >= panel.1 && *y <= panel.1 + panel.3);
            }
        }
    }

    #[test]
    fn a_circle_item_draws_a_ring_around_the_control() {
        let bounds = Bounds {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        let mut target = item(200, 150, 120, 40, "Save");
        target.shape = Some("circle".to_string());
        let result = layout(&scene(vec![target]), bounds, 1.0);
        let circle = result
            .shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Circle { x, y, w, h } => Some((*x, *y, *w, *h)),
                _ => None,
            })
            .expect("circle shape");
        assert!(circle.0 < 200.0 && circle.1 < 150.0);
        assert!(circle.0 + circle.2 > 320.0 && circle.1 + circle.3 > 190.0);
        assert!(!result
            .shapes
            .iter()
            .any(|shape| matches!(shape, Shape::Box { .. })));
        assert!(result
            .shapes
            .iter()
            .any(|shape| matches!(shape, Shape::Label { text, .. } if text == "Save")));
    }

    #[test]
    fn an_empty_note_is_ignored() {
        let bounds = Bounds {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        let mut scene = scene(Vec::new());
        scene.note = Some(Note {
            title: "  ".to_string(),
            lines: vec![String::new(), "\n".to_string()],
            persist: true,
        });
        let result = layout(&scene, bounds, 1.0);
        assert!(result.shapes.is_empty());
    }

    #[test]
    fn note_and_circle_stay_clear_on_a_negative_monitor_at_150_percent() {
        let frame = Bounds {
            x: -2560,
            y: -360,
            width: 5120,
            height: 1440,
        };
        let monitor = Bounds {
            x: -1920,
            y: -200,
            width: 1920,
            height: 1080,
        };
        let mut circle = item(-820, 220, 140, 46, "OK");
        circle.shape = Some("circle".to_string());
        let mut scene = scene(vec![circle]);
        scene.note = Some(Note {
            title: "Check".to_string(),
            lines: vec!["Filled name".to_string(), "Press OK".to_string()],
            persist: false,
        });
        scene.obstacles = vec![
            Rect {
                x: -1920,
                y: 0,
                width: 620,
                height: 1080,
            },
            Rect {
                x: -420,
                y: 0,
                width: 420,
                height: 1080,
            },
        ];
        let result = layout_for(&scene, frame, 1.5, monitor);
        let panel = result
            .shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Panel { x, y, w, h } => Some((*x, *y, *w, *h)),
                _ => None,
            })
            .expect("note panel");
        let panel_global = (
            panel.0 + f64::from(frame.x),
            panel.1 + f64::from(frame.y),
            panel.2,
            panel.3,
        );
        assert!(panel_global.0 >= f64::from(monitor.x) - 0.01);
        assert!(panel_global.0 + panel_global.2 <= f64::from(monitor.x + monitor.width) + 0.01);
        assert!(panel_global.1 >= f64::from(monitor.y) - 0.01);
        assert!(panel_global.1 + panel_global.3 <= f64::from(monitor.y + monitor.height) + 0.01);
        for obstacle in &scene.obstacles {
            let obstacle = (
                f64::from(obstacle.x),
                f64::from(obstacle.y),
                f64::from(obstacle.width),
                f64::from(obstacle.height),
            );
            assert!(
                !overlaps(panel_global, obstacle),
                "the note covers a control"
            );
        }
        let ring = result
            .shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Circle { x, y, w, h } => Some((*x, *y, *w, *h)),
                _ => None,
            })
            .expect("circle ring");
        let ring_global = (
            ring.0 + f64::from(frame.x),
            ring.1 + f64::from(frame.y),
            ring.2,
            ring.3,
        );
        assert!((ring.2 - 158.0).abs() < 0.01, "ring width {}", ring.2);
        assert!((ring.3 - 64.0).abs() < 0.01, "ring height {}", ring.3);
        assert!(ring_global.0 <= -820.0 && ring_global.1 <= 220.0);
        assert!(ring_global.0 + ring_global.2 >= -680.0);
        assert!(ring_global.1 + ring_global.3 >= 266.0);
        assert!(
            !overlaps(panel_global, ring_global),
            "the note covers the circle"
        );
        assert!(result
            .shapes
            .iter()
            .any(|shape| matches!(shape, Shape::Label { text, .. } if text == "OK")));
    }

    #[test]
    fn note_scoring_prefers_free_space_over_targets_controls_and_edges() {
        let monitor = Area {
            x: -1920.0,
            y: -200.0,
            w: 1920.0,
            h: 1080.0,
        };
        let obstacles = [Area {
            x: -1920.0,
            y: -200.0,
            w: 500.0,
            h: 1080.0,
        }];
        let targets = [Area {
            x: -900.0,
            y: 200.0,
            w: 160.0,
            h: 50.0,
        }];
        let over_target = Area {
            x: -900.0,
            y: 200.0,
            w: 240.0,
            h: 100.0,
        };
        let over_control = Area {
            x: -1900.0,
            y: 0.0,
            w: 240.0,
            h: 100.0,
        };
        let clear = Area {
            x: -520.0,
            y: 520.0,
            w: 240.0,
            h: 100.0,
        };
        let target = note_score(over_target, monitor, &obstacles, &targets, 1.5);
        let control = note_score(over_control, monitor, &obstacles, &targets, 1.5);
        let free = note_score(clear, monitor, &obstacles, &targets, 1.5);
        assert!(
            free < control && control < target,
            "free {free} control {control} target {target}"
        );
        let near_edge = Area {
            x: -1900.0,
            y: 500.0,
            w: 100.0,
            h: 60.0,
        };
        let far_from_edge = Area {
            x: -1000.0,
            y: 480.0,
            w: 100.0,
            h: 60.0,
        };
        assert!(
            note_score(far_from_edge, monitor, &[], &[], 1.5)
                < note_score(near_edge, monitor, &[], &[], 1.5)
        );
    }
}
