// SPDX-License-Identifier: AGPL-3.0-only
pub const STYLES: [&str; 3] = ["formal", "casual", "excited"];

pub fn is_known(style: &str) -> bool {
    STYLES.contains(&style)
}

/// Built in tone per foreground process. A user override in `app_styles`
/// replaces or turns off any of these, keyed by the process name.
pub const APP_STYLES: [(&str, &str); 9] = [
    ("outlook.exe", "formal"),
    ("winword.exe", "formal"),
    ("thunderbird.exe", "formal"),
    ("discord.exe", "casual"),
    ("whatsapp.exe", "casual"),
    ("telegram.exe", "casual"),
    ("code.exe", "technical"),
    ("cursor.exe", "technical"),
    ("windowsterminal.exe", "technical"),
];

pub fn is_app_value(style: &str) -> bool {
    matches!(style, "" | "off" | "none" | "technical") || is_known(style)
}

fn process_key(process: &str) -> String {
    process
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn app_style(process: &str, overrides: &std::collections::BTreeMap<String, String>) -> String {
    let key = process_key(process);
    if key.is_empty() {
        return String::new();
    }
    if let Some(chosen) = overrides.get(&key) {
        let chosen = chosen.trim().to_ascii_lowercase();
        return if is_app_value(&chosen) && chosen != "off" && chosen != "none" {
            chosen
        } else {
            String::new()
        };
    }
    APP_STYLES
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, style)| style.to_string())
        .unwrap_or_default()
}

/// The extra instructions saved for the process in front, or an empty string.
pub fn app_instructions(
    process: &str,
    saved: &std::collections::BTreeMap<String, String>,
) -> String {
    let key = process_key(process);
    if key.is_empty() {
        return String::new();
    }
    saved
        .get(&key)
        .map(|text| text.trim().to_string())
        .unwrap_or_default()
}

/// The tone that applies to a dictation or writer request in `app`: an
/// explicit global style wins, then the per-app rule and user overrides.
pub fn resolve(app: &str, stored: &dictate_core::settings::Config) -> String {
    if is_known(&stored.style) {
        return stored.style.clone();
    }
    app_style(app, &stored.app_styles)
}

pub fn shape(text: &str, style: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    match style {
        "formal" => formal(trimmed),
        "casual" => casual(trimmed),
        "excited" => excited(trimmed),
        "technical" => technical(trimmed),
        _ => trimmed.to_string(),
    }
}

fn technical(text: &str) -> String {
    let kept: Vec<&str> = text
        .split_whitespace()
        .filter(|word| {
            let clean = word
                .trim_matches(|character: char| !character.is_alphanumeric())
                .to_ascii_lowercase();
            !FILLER.contains(&clean.as_str())
        })
        .collect();
    let joined = if kept.is_empty() {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        kept.join(" ")
    };
    let mut chars = joined.chars();
    let mut out = match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => return String::new(),
    };
    if out
        .chars()
        .last()
        .is_some_and(|last| last.is_alphanumeric())
    {
        out.push('.');
    }
    out
}

pub const COMMANDS: &[&str] = &[
    "formal",
    "casual",
    "excited",
    "uppercase",
    "lowercase",
    "title",
    "shorter",
    "bullets",
];

const FILLER: &[&str] = &[
    "um",
    "uh",
    "hmm",
    "ah",
    "like",
    "just",
    "very",
    "really",
    "basically",
    "actually",
    "so",
];

pub fn command(text: &str, command: &str) -> Result<String, String> {
    match command {
        "formal" | "casual" | "excited" => Ok(shape(text, command)),
        "uppercase" => Ok(text.to_uppercase()),
        "lowercase" => Ok(text.to_lowercase()),
        "title" => Ok(title(text)),
        "shorter" => Ok(shorter(text)),
        "bullets" => Ok(bullets(text)),
        name => Err(format!(
            "unknown command \"{name}\"; the choices are {}",
            COMMANDS.join(", ")
        )),
    }
}

fn title(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            let mut characters = word.chars();
            match characters.next() {
                Some(first) => {
                    let mut titled = first.to_uppercase().to_string();
                    titled.push_str(&characters.as_str().to_lowercase());
                    titled
                }
                None => word.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn shorter(text: &str) -> String {
    text.split_whitespace()
        .filter(|word| {
            let bare = word.to_lowercase();
            !FILLER.contains(&bare.trim_matches(|mark| ".,!?;".contains(mark)))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn bullets(text: &str) -> String {
    text.split(|mark| ".?!\n".contains(mark))
        .map(str::trim)
        .filter(|sentence| !sentence.is_empty())
        .map(|sentence| format!("- {sentence}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn formal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 1);
    let mut capitalise = true;
    for character in text.chars() {
        if character.is_alphanumeric() {
            if capitalise {
                out.extend(character.to_uppercase());
            } else {
                out.push(character);
            }
            capitalise = false;
            continue;
        }
        if matches!(character, '.' | '?' | '!') {
            capitalise = true;
        }
        out.push(character);
    }
    if out
        .chars()
        .last()
        .is_some_and(|last| last.is_alphanumeric())
    {
        out.push('.');
    }
    out
}

fn casual(text: &str) -> String {
    let first_word_is_i = text
        .split_whitespace()
        .next()
        .is_some_and(|word| word.trim_matches(|c: char| !c.is_alphanumeric()) == "I");
    let mut out = text.to_string();
    if !first_word_is_i {
        let mut chars = out.chars();
        if let Some(first) = chars.next() {
            let rest: String = chars.collect();
            out = first.to_lowercase().collect::<String>() + &rest;
        }
    }
    if out.ends_with('.') {
        out.pop();
    }
    out
}

fn excited(text: &str) -> String {
    let mut out = text.to_string();
    if out.ends_with('.') {
        out.pop();
    }
    if out
        .chars()
        .last()
        .is_some_and(|last| last.is_alphanumeric())
    {
        out.push('!');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn app_instructions_follow_the_process_name() {
        let mut saved = BTreeMap::new();
        saved.insert("notepad.exe".to_string(), "Short sentences".to_string());
        assert_eq!(
            app_instructions("C:\\Apps\\Notepad.EXE", &saved),
            "Short sentences"
        );
        assert_eq!(app_instructions("calc.exe", &saved), "");
        assert_eq!(app_instructions("", &saved), "");
    }

    #[test]
    fn formal_closes_the_sentence_and_capitalises_after_a_stop() {
        assert_eq!(
            shape("hey there. how are things", "formal"),
            "Hey there. How are things."
        );
    }

    #[test]
    fn casual_drops_the_first_cap_and_the_final_stop() {
        assert_eq!(
            shape("Hey, if you're free, let's talk.", "casual"),
            "hey, if you're free, let's talk"
        );
    }

    #[test]
    fn casual_keeps_a_lone_i_capitalised() {
        assert_eq!(shape("I am free.", "casual"), "I am free");
    }

    #[test]
    fn excited_turns_a_stop_into_an_exclamation_mark() {
        assert_eq!(
            shape("that is great. see you", "excited"),
            "that is great. see you!"
        );
    }

    #[test]
    fn unknown_styles_leave_the_text_alone() {
        assert_eq!(shape("  as dictated  ", "natural"), "as dictated");
    }

    #[test]
    fn a_command_mode_style_delegates_to_the_same_shaping() {
        assert_eq!(command("hello world", "uppercase").unwrap(), "HELLO WORLD");
        assert_eq!(command("HELLO WORLD", "lowercase").unwrap(), "hello world");
        assert_eq!(command("hello world", "title").unwrap(), "Hello World");
        assert_eq!(
            command("i think like we should just go", "shorter").unwrap(),
            "i think we should go"
        );
        assert_eq!(
            command("we ship. we test. we rest.", "bullets").unwrap(),
            "- we ship\n- we test\n- we rest"
        );
        assert_eq!(command("hey there", "formal").unwrap(), "Hey there.");
    }

    #[test]
    fn app_tones_follow_the_process_and_user_overrides() {
        let mut config = dictate_core::settings::Config::default();
        assert_eq!(resolve("Outlook.EXE", &config), "formal");
        assert_eq!(resolve("discord.exe", &config), "casual");
        assert_eq!(
            resolve("C:\\Program Files\\Cursor.exe", &config),
            "technical"
        );
        assert_eq!(resolve("notepad.exe", &config), "");
        config
            .app_styles
            .insert("discord.exe".to_string(), "formal".to_string());
        config
            .app_styles
            .insert("outlook.exe".to_string(), "off".to_string());
        assert_eq!(resolve("discord.exe", &config), "formal");
        assert_eq!(resolve("outlook.exe", &config), "");
        config.style = "excited".to_string();
        assert_eq!(resolve("code.exe", &config), "excited");
    }

    #[test]
    fn technical_tone_drops_fillers_and_keeps_the_facts() {
        assert_eq!(
            shape("so we basically need to, like, ship it today", "technical"),
            "We need to, ship it today."
        );
    }

    #[test]
    fn an_unknown_command_names_the_choices() {
        let error = command("hello", "whisper").unwrap_err();
        assert!(error.contains("unknown command"));
        assert!(error.contains("bullets"));
    }
}
