// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub(super) fn front(_window: usize) -> bool {
    false
}

pub(super) fn password_rects(_window: usize) -> Vec<Rect> {
    Vec::new()
}

pub(super) fn read(_window: usize) -> Result<Screen, String> {
    Err("Reading the screen is Windows only for now.".to_string())
}

pub(super) fn click(_window: usize, _control: &Control) -> Result<String, String> {
    Err("Pressing a control is Windows only for now.".to_string())
}

pub(super) fn click_pattern(_window: usize, _control: &Control) -> Result<String, String> {
    Err("Pressing a control in the background is Windows only for now.".to_string())
}

pub(super) fn type_pattern(_window: usize, _text: &str) -> Result<String, String> {
    Err("Typing in the background is Windows only for now.".to_string())
}

pub(super) fn scroll(_window: usize, _way: Way, _large: bool) -> Result<(), String> {
    Err("Scrolling a window is Windows only for now.".to_string())
}

pub(super) fn rect(_window: usize, _control: &Control) -> Result<Rect, String> {
    Err("Showing a control on screen is Windows only for now.".to_string())
}

pub(super) fn on_monitor(_x: i32, _y: i32) -> bool {
    true
}

pub(super) fn bounds(_window: usize) -> Result<Rect, String> {
    Err("Reading the screen is Windows only for now.".to_string())
}

pub(super) fn click_at(
    _window: usize,
    _x: i32,
    _y: i32,
    _right: bool,
    _count: u8,
) -> Result<String, String> {
    Err("Clicking on screen is Windows only for now.".to_string())
}

pub(super) fn drag(
    _window: usize,
    _x1: i32,
    _y1: i32,
    _x2: i32,
    _y2: i32,
) -> Result<String, String> {
    Err("Dragging on screen is Windows only for now.".to_string())
}

pub(super) fn obstacles(_window: usize) -> Result<Vec<Rect>, String> {
    Ok(Vec::new())
}

pub(super) fn editable(_window: usize) -> Result<bool, String> {
    Ok(false)
}

pub(super) fn focused_value(_window: usize) -> Option<String> {
    None
}
