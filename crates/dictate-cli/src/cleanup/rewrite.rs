// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub(crate) fn clip(text: &str) -> String {
    if text.chars().count() <= 80 {
        return text.to_string();
    }
    text.chars().take(77).collect::<String>() + "..."
}

pub(crate) fn words(text: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start: Option<usize> = None;
    for (at, character) in text.char_indices() {
        let part = character.is_alphanumeric() || matches!(character, '\'' | '’');
        match (part, start) {
            (true, None) => start = Some(at),
            (false, Some(begin)) => {
                ranges.push((begin, at));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(begin) = start {
        ranges.push((begin, text.len()));
    }
    ranges
}

pub(crate) fn remove(text: &str, spans: &[(usize, usize)]) -> String {
    if spans.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, end) in spans {
        if *start < at {
            continue;
        }
        out.push_str(&text[at..*start]);
        at = *end;
    }
    out.push_str(&text[at..]);
    out
}

pub(crate) fn drop_hesitations(text: &str, english: bool, changes: &mut Vec<Change>) -> String {
    let mut spans = Vec::new();
    for (start, end) in words(text) {
        let word = text[start..end].to_lowercase();
        let filler = matches!(word.as_str(), "uh" | "uhm" | "umm" | "erm" | "hmm")
            || (english && matches!(word.as_str(), "um" | "er"));
        if !filler {
            continue;
        }
        let mut stop = end;
        let rest = &text[end..];
        if let Some(first) = rest.chars().next() {
            if matches!(first, ',' | ';') {
                let after = end + first.len_utf8();
                let next = text[after..].chars().next();
                if next.map(char::is_whitespace).unwrap_or(true) {
                    stop = after;
                }
            }
        }
        changes.push(Change::new("hesitation", &text[start..stop], ""));
        spans.push((start, stop));
    }
    remove(text, &spans)
}

pub(crate) fn drop_fillers(text: &str, fillers: &[String], changes: &mut Vec<Change>) -> String {
    let mut cues: Vec<Vec<String>> = fillers
        .iter()
        .map(|filler| {
            filler
                .split_whitespace()
                .map(|word| {
                    word.trim_matches(|mark: char| ".,!?;:".contains(mark))
                        .to_lowercase()
                })
                .filter(|word| !word.is_empty())
                .collect::<Vec<String>>()
        })
        .filter(|cue| !cue.is_empty())
        .collect();
    if cues.is_empty() {
        return text.to_string();
    }
    cues.sort_by_key(|cue| std::cmp::Reverse(cue.len()));
    let ranges = words(text);
    let folded: Vec<String> = ranges
        .iter()
        .map(|(start, end)| {
            text[*start..*end]
                .trim_matches(|mark: char| ".,!?;:".contains(mark))
                .to_lowercase()
        })
        .collect();
    let mut spans = Vec::new();
    let mut index = 0;
    while index < ranges.len() {
        let hit = cues.iter().find(|cue| {
            index + cue.len() <= ranges.len() && folded[index..index + cue.len()] == cue[..]
        });
        match hit {
            Some(cue) => {
                let start = ranges[index].0;
                let stop = ranges[index + cue.len() - 1].1;
                changes.push(Change::new("filler", &text[start..stop], ""));
                spans.push((start, stop));
                index += cue.len();
            }
            None => index += 1,
        }
    }
    remove(text, &spans)
}

pub(crate) fn collapse_stutters(text: &str, changes: &mut Vec<Change>) -> String {
    let ranges = words(text);
    let mut spans = Vec::new();
    let mut index = 0;
    while index + 1 < ranges.len() {
        let (first_start, first_end) = ranges[index];
        let (second_start, second_end) = ranges[index + 1];
        let first = text[first_start..first_end].to_lowercase();
        let second = text[second_start..second_end].to_lowercase();
        let between = text[first_end..second_start].trim();
        if first == second && SHORT.contains(&first.as_str()) && matches!(between, "" | "," | "-") {
            changes.push(Change::new(
                "stutter",
                &text[first_start..second_end],
                text[first_end..second_end].trim(),
            ));
            spans.push((first_start, second_start));
            index += 2;
            continue;
        }
        index += 1;
    }
    remove(text, &spans)
}

pub(crate) fn fix_pronoun(text: &str, changes: &mut Vec<Change>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    let mut recorded = false;
    for (start, end) in words(text) {
        let word = &text[start..end];
        let lower = word.to_lowercase();
        let pronoun = lower == "i" || lower.starts_with("i'");
        if !pronoun || !word.starts_with('i') {
            continue;
        }
        let fixed = format!("I{}", &word[1..]);
        out.push_str(&text[at..start]);
        out.push_str(&fixed);
        at = end;
        if !recorded {
            changes.push(Change::new("pronoun", word, &fixed));
            recorded = true;
        }
    }
    out.push_str(&text[at..]);
    out
}

pub(crate) fn unshout(text: &str, english: bool, changes: &mut Vec<Change>) -> String {
    let letters: Vec<char> = text
        .chars()
        .filter(|character| character.is_alphabetic())
        .collect();
    if letters.len() < 2 || letters.iter().any(|character| character.is_lowercase()) {
        return text.to_string();
    }
    let _ = english;
    let lowered = fix_pronoun(&text.to_lowercase(), &mut Vec::new());
    let fixed = crate::dictate::sentence(lowered);
    changes.push(Change::new("shouting", text, &fixed));
    fixed
}

pub(crate) fn tidy_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut spaced = false;
    for character in text.chars() {
        match character {
            ' ' | '\t' => {
                if spaced {
                    continue;
                }
                spaced = true;
                out.push(' ');
            }
            '\n' => {
                while out.ends_with(' ') {
                    out.pop();
                }
                spaced = false;
                out.push('\n');
            }
            other => {
                spaced = false;
                out.push(other);
            }
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out.trim_start().to_string()
}

pub(crate) fn tidy_punctuation(text: &str, french: bool, changes: &mut Vec<Change>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut tightened = false;
    for character in text.chars() {
        let keeps_space = french && matches!(character, '?' | '!' | ';' | ':');
        if matches!(character, ',' | '.' | ';' | ':' | '!' | '?') && !keeps_space {
            while out.ends_with(' ') {
                out.pop();
                tightened = true;
            }
        }
        out.push(character);
    }
    if tightened {
        changes.push(Change::new("spacing", text, &out));
    }
    out
}
