// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub fn check_filler(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err("a filler word cannot be empty".to_string());
    }
    if trimmed.chars().count() > 40 {
        return Err("a filler phrase is at most forty characters".to_string());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("a filler phrase has characters Murmur cannot use".to_string());
    }
    Ok(trimmed.to_lowercase())
}

pub fn backtrack(text: &str) -> Cleaned {
    let mut changes = Vec::new();
    let out = drop_retracted(text, &mut changes);
    Cleaned { text: out, changes }
}

pub fn clean_more(text: &str, language: &str, punctuation: &str, fillers: &[String]) -> Cleaned {
    let stored = crate::config::load();
    clean_with(text, language, punctuation, fillers, &stored)
}

pub(crate) fn clean_with(
    text: &str,
    language: &str,
    punctuation: &str,
    fillers: &[String],
    stored: &dictate_core::settings::Config,
) -> Cleaned {
    let base = language.split(['-', '_']).next().unwrap_or("");
    let english = base == "en";
    let mut changes = Vec::new();
    let mut out = text.to_string();
    out = drop_retracted(&out, &mut changes);
    if stored.remove_fillers {
        out = drop_hesitations(&out, english, &mut changes);
        out = drop_fillers(&out, fillers, &mut changes);
    }
    if stored.apply_corrections {
        if english {
            out = collapse_stutters(&out, &mut changes);
            out = fix_pronoun(&out, &mut changes);
        }
        out = tidy_spaces(&out);
        if punctuation != "off" {
            out = tidy_punctuation(&out, base == "fr", &mut changes);
            let closed = crate::dictate::sentence(out.clone());
            if closed != out {
                changes.push(Change::new("sentence", &out, &closed));
                out = closed;
            }
        }
        if let Some(listed) = auto_list(&out, language) {
            changes.push(Change::new("list", &out, &listed));
            out = listed;
        }
    }
    if stored.apply_corrections && !stored.preserve_technical {
        out = unshout(&out, english, &mut changes);
    }
    Cleaned { text: out, changes }
}

const RETRACT: &[&str] = &[
    "scratch that",
    "never mind",
    "no wait",
    "forget that",
    "disregard that",
    "esquece isso",
    "deixa la",
    "olvida eso",
    "oublie ca",
    "vergiss das",
    "dimentica",
];

fn drop_retracted(text: &str, changes: &mut Vec<Change>) -> String {
    let lower = text.to_lowercase();
    let mut cut: Option<usize> = None;
    for phrase in RETRACT {
        if let Some(at) = lower.find(phrase) {
            cut = Some(match cut {
                Some(previous) => previous.min(at),
                None => at,
            });
        }
    }
    let Some(at) = cut else {
        return text.to_string();
    };
    let rest = {
        let phrase_end = RETRACT
            .iter()
            .find(|phrase| lower[at..].starts_with(**phrase))
            .map(|phrase| at + phrase.len())
            .unwrap_or(at);
        text[phrase_end..].trim_start_matches([' ', ',', ';', ':', '-'])
    };
    if rest.is_empty() {
        changes.push(Change::new("backtrack", text, ""));
        return String::new();
    }
    let merged = rest.to_string();
    changes.push(Change::new("backtrack", text, &merged));
    merged
}

pub fn as_json(changes: &[Change]) -> String {
    let rows: Vec<serde_json::Value> = changes
        .iter()
        .take(8)
        .map(|change| {
            serde_json::json!({
                "rule": change.rule,
                "before": clip(&change.before),
                "after": clip(&change.after),
            })
        })
        .collect();
    serde_json::Value::Array(rows).to_string()
}

pub const HOOK_TIMEOUT: Duration = Duration::from_secs(30);

pub fn configured() -> Option<String> {
    if let Ok(configured) = std::env::var("DICTATE_CLEAN_HOOK") {
        let trimmed = configured.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let path: PathBuf = crate::config::data_root()
        .join("hooks")
        .join("transcription");
    if path.is_file() {
        return Some(path.to_string_lossy().to_string());
    }
    None
}
