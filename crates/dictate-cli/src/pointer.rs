// SPDX-License-Identifier: AGPL-3.0-only
//! Shared state of the on-screen Murmur pointer. Mouse actions update it so the
//! overlay window can draw Murmur's own cursor instead of the system pointer.

use std::sync::Mutex;

struct Pointer {
    x: i32,
    y: i32,
    down: bool,
    pulse: u64,
    label: &'static str,
    visible: bool,
}

static POINTER: Mutex<Option<Pointer>> = Mutex::new(None);

fn update(change: impl FnOnce(&mut Pointer)) {
    if let Ok(mut slot) = POINTER.lock() {
        let pointer = slot.get_or_insert_with(|| Pointer {
            x: 0,
            y: 0,
            down: false,
            pulse: 0,
            label: "Murmur",
            visible: false,
        });
        change(pointer);
    }
}

pub fn move_to(x: i32, y: i32) {
    update(|pointer| {
        pointer.x = x;
        pointer.y = y;
        pointer.visible = true;
    });
}

pub fn down(pressed: bool) {
    update(|pointer| {
        pointer.down = pressed;
        if pressed {
            pointer.pulse = pointer.pulse.wrapping_add(1);
        }
        pointer.visible = true;
    });
}

pub fn show_at(x: i32, y: i32) {
    update(|pointer| {
        pointer.x = x;
        pointer.y = y;
        pointer.pulse = pointer.pulse.wrapping_add(1);
        pointer.visible = true;
    });
}

pub fn hide() {
    update(|pointer| {
        pointer.visible = false;
        pointer.down = false;
    });
}

pub fn snapshot() -> serde_json::Value {
    let pointer = POINTER.lock().ok().and_then(|slot| {
        slot.as_ref().map(|pointer| {
            let visible = pointer.visible;
            (
                pointer.x,
                pointer.y,
                pointer.down && visible,
                pointer.pulse,
                pointer.label,
                visible,
            )
        })
    });
    match pointer {
        Some((x, y, down, pulse, label, visible)) => serde_json::json!({
            "x": x,
            "y": y,
            "down": down,
            "pulse": pulse,
            "label": label,
            "visible": visible,
        }),
        None => serde_json::json!({
            "x": 0,
            "y": 0,
            "down": false,
            "pulse": 0,
            "label": "Murmur",
            "visible": false,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::{down, hide, move_to, show_at, snapshot};

    #[test]
    fn the_pointer_snapshot_tracks_moves_presses_and_hiding() {
        move_to(420, 680);
        let moved = snapshot();
        assert_eq!(moved["visible"], true);
        assert_eq!(moved["x"], 420);
        assert_eq!(moved["y"], 680);
        let before = moved["pulse"].as_u64().unwrap_or(0);
        down(true);
        let pressed = snapshot();
        assert_eq!(pressed["down"], true);
        assert_eq!(pressed["pulse"].as_u64().unwrap_or(0), before + 1);
        down(false);
        assert_eq!(snapshot()["down"], false);
        hide();
        assert_eq!(snapshot()["visible"], false);
        show_at(300, 240);
        let shown = snapshot();
        assert_eq!(shown["visible"], true);
        assert_eq!(shown["x"], 300);
        assert_eq!(shown["y"], 240);
        hide();
        assert_eq!(snapshot()["visible"], false);
    }
}
