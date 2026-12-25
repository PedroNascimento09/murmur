// SPDX-License-Identifier: AGPL-3.0-only

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

pub(crate) fn covering_blocker(area: Rect, windows: &[(Rect, &str)]) -> Option<String> {
    windows
        .iter()
        .find(|(rect, _)| {
            rect.x <= area.x
                && rect.y <= area.y
                && rect.x.saturating_add(rect.width) >= area.x.saturating_add(area.width)
                && rect.y.saturating_add(rect.height) >= area.y.saturating_add(area.height)
        })
        .map(|(_, title)| {
            if title.trim().is_empty() {
                "another window".to_string()
            } else {
                title.trim().to_string()
            }
        })
}

pub(crate) fn click_blocked(area: Rect, windows: &[(bool, Rect, &str)]) -> Option<String> {
    let visible: Vec<(Rect, &str)> = windows
        .iter()
        .filter(|(click_through, _, _)| !click_through)
        .map(|(_, rect, title)| (*rect, *title))
        .collect();
    covering_blocker(area, &visible)
}

impl Way {
    pub(super) fn label(self) -> &'static str {
        match self {
            Way::Up => "up",
            Way::Down => "down",
            Way::Left => "left",
            Way::Right => "right",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub label: String,
    pub vk: u16,
    pub mods: crate::insert::KeyModifiers,
}

const KEY_LIST: &str = "letters, digits, F1 to F12, Tab, Enter, Escape, Space, Backspace, Delete, Insert, Home, End, Page Up, Page Down, the arrow keys, volume and media keys, plus, minus, comma, period, slash and the other punctuation keys, and combinations with Ctrl, Alt, Shift or Win";

pub(crate) fn key_name(name: &str) -> Option<(u16, String)> {
    const NAMED: &[(&str, u16, &str)] = &[
        ("tab", 0x09, "Tab"),
        ("enter", 0x0D, "Enter"),
        ("return", 0x0D, "Enter"),
        ("escape", 0x1B, "Escape"),
        ("esc", 0x1B, "Escape"),
        ("space", 0x20, "Space"),
        ("spacebar", 0x20, "Space"),
        ("backspace", 0x08, "Backspace"),
        ("delete", 0x2E, "Delete"),
        ("del", 0x2E, "Delete"),
        ("insert", 0x2D, "Insert"),
        ("ins", 0x2D, "Insert"),
        ("home", 0x24, "Home"),
        ("end", 0x23, "End"),
        ("pageup", 0x21, "Page Up"),
        ("pgup", 0x21, "Page Up"),
        ("pagedown", 0x22, "Page Down"),
        ("pgdn", 0x22, "Page Down"),
        ("up", 0x26, "Up"),
        ("down", 0x28, "Down"),
        ("left", 0x25, "Left"),
        ("right", 0x27, "Right"),
        ("plus", 0xBB, "Plus"),
        ("equals", 0xBB, "Equals"),
        ("minus", 0xBD, "Minus"),
        ("comma", 0xBC, "Comma"),
        ("period", 0xBE, "Period"),
        ("slash", 0xBF, "Slash"),
        ("semicolon", 0xBA, "Semicolon"),
        ("quote", 0xDE, "Quote"),
        ("leftbracket", 0xDB, "Left Bracket"),
        ("rightbracket", 0xDD, "Right Bracket"),
        ("backslash", 0xDC, "Backslash"),
        ("grave", 0xC0, "Grave"),
        ("mute", 0xAD, "Mute"),
        ("volumedown", 0xAE, "Volume Down"),
        ("volumeup", 0xAF, "Volume Up"),
        ("nexttrack", 0xB0, "Next Track"),
        ("prevtrack", 0xB1, "Previous Track"),
        ("stopmedia", 0xB2, "Stop Media"),
        ("playpause", 0xB3, "Play/Pause"),
    ];
    if let Some((_, vk, label)) = NAMED.iter().find(|(key, _, _)| *key == name) {
        return Some((*vk, (*label).to_string()));
    }
    if let Some(rest) = name.strip_prefix('f') {
        if let Ok(number) = rest.parse::<u16>() {
            if (1..=12).contains(&number) {
                let vk = 0x70 + number - 1;
                return Some((vk, format!("F{number}")));
            }
        }
    }
    let bytes = name.as_bytes();
    if bytes.len() == 1 {
        let ch = bytes[0];
        if ch.is_ascii_lowercase() {
            let upper = ch.to_ascii_uppercase();
            return Some((u16::from(upper), (upper as char).to_string()));
        }
        if ch.is_ascii_digit() {
            return Some((u16::from(ch), (ch as char).to_string()));
        }
    }
    None
}

pub fn key_of(keys: &str) -> Result<Key, String> {
    let folded: String = keys
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase()
        .replace("arrow", "");
    if folded.is_empty() {
        return Err(format!("press_key needs a key. Murmur presses {KEY_LIST}."));
    }
    let parts: Vec<&str> = folded.split('+').collect();
    if parts.iter().any(|part| part.is_empty()) {
        return Err(format!(
            "press_key does not understand \"{keys}\". Use a key or a combination like ctrl+a. Murmur presses {KEY_LIST}."
        ));
    }
    let main = parts[parts.len() - 1];
    let mut mods = crate::insert::KeyModifiers::default();
    for modifier in &parts[..parts.len() - 1] {
        let slot = match *modifier {
            "ctrl" | "control" => &mut mods.ctrl,
            "alt" | "option" => &mut mods.alt,
            "shift" => &mut mods.shift,
            "win" | "windows" | "meta" | "super" | "cmd" => &mut mods.win,
            _ => {
                return Err(format!(
                    "press_key does not understand the modifier \"{modifier}\" in \"{keys}\". Use ctrl, alt, shift or win."
                ));
            }
        };
        if *slot {
            return Err(format!("press_key lists a modifier twice in \"{keys}\"."));
        }
        *slot = true;
    }
    let Some((vk, name)) = key_name(main) else {
        return Err(format!(
            "press_key does not press \"{keys}\". Murmur presses {KEY_LIST}."
        ));
    };
    let mut label = String::new();
    if mods.ctrl {
        label.push_str("Ctrl+");
    }
    if mods.alt {
        label.push_str("Alt+");
    }
    if mods.shift {
        label.push_str("Shift+");
    }
    if mods.win {
        label.push_str("Win+");
    }
    label.push_str(&name);
    Ok(Key { label, vk, mods })
}

pub fn way_of(direction: &str) -> Result<Way, String> {
    match direction.trim().to_ascii_lowercase().as_str() {
        "up" => Ok(Way::Up),
        "down" => Ok(Way::Down),
        "left" => Ok(Way::Left),
        "right" => Ok(Way::Right),
        other => Err(format!(
            "scroll needs up, down, left or right, and \"{other}\" is none of them."
        )),
    }
}
