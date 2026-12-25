// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Guess {
    pub language: String,
    pub score: f32,
    pub words: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Detection {
    pub primary: Option<Guess>,
    pub languages: Vec<String>,
}

fn plain_char(character: char) -> char {
    match character {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        'ý' | 'ÿ' | 'Ý' => 'y',
        'č' | 'Č' => 'c',
        'ď' | 'Ď' => 'd',
        'ě' | 'Ě' => 'e',
        'ł' | 'Ł' => 'l',
        'ň' | 'Ň' => 'n',
        'ř' | 'Ř' => 'r',
        'š' | 'Š' => 's',
        'ť' | 'Ť' => 't',
        'ů' | 'Ů' => 'u',
        'ž' | 'Ž' => 'z',
        'ą' | 'Ą' => 'a',
        'ć' | 'Ć' => 'c',
        'ę' | 'Ę' => 'e',
        'ś' | 'Ś' => 's',
        'ź' | 'Ź' => 'z',
        'ż' | 'Ż' => 'z',
        'ă' | 'Ă' => 'a',
        'ș' | 'Ș' => 's',
        'ț' | 'Ț' => 't',
        'ő' | 'Ő' => 'o',
        'ű' | 'Ű' => 'u',
        'ğ' | 'Ğ' => 'g',
        'ı' | 'İ' => 'i',
        'ş' | 'Ş' => 's',
        'ľ' | 'Ľ' | 'ĺ' | 'Ĺ' => 'l',
        'ŕ' | 'Ŕ' => 'r',
        other => other,
    }
}

fn fold_word(word: &str) -> String {
    word.chars()
        .flat_map(char::to_lowercase)
        .map(plain_char)
        .collect()
}

fn fold(text: &str) -> Vec<String> {
    text.split(|character: char| !character.is_alphanumeric() && character != '\'')
        .filter(|word| !word.is_empty())
        .map(fold_word)
        .collect()
}

fn table_has(language: &str, word: &str) -> bool {
    WORDS
        .iter()
        .find(|(code, _)| *code == language)
        .is_some_and(|(_, table)| table.iter().any(|entry| fold_word(entry) == word))
}

fn is_kana(character: char) -> bool {
    matches!(character as u32,
        0x3040..=0x309f | 0x30a0..=0x30ff | 0x31f0..=0x31ff | 0xff66..=0xff9d)
}

fn is_hangul(character: char) -> bool {
    matches!(character as u32, 0xac00..=0xd7af | 0x1100..=0x11ff | 0x3130..=0x318f)
}

fn is_han(character: char) -> bool {
    matches!(character as u32, 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff)
}

fn is_cyrillic(character: char) -> bool {
    matches!(character as u32, 0x0400..=0x052f)
}

fn is_greek(character: char) -> bool {
    matches!(character as u32, 0x0370..=0x03ff | 0x1f00..=0x1fff)
}

fn is_arabic(character: char) -> bool {
    matches!(character as u32, 0x0600..=0x06ff | 0x0750..=0x077f | 0x08a0..=0x08ff)
}

fn is_devanagari(character: char) -> bool {
    matches!(character as u32, 0x0900..=0x097f | 0xa8e0..=0xa8ff)
}

fn script_language(text: &str, preferred: &[String]) -> Option<String> {
    let allowed = |code: &str| preferred.iter().any(|kept| kept == code);
    let mut kana = 0usize;
    let mut han = 0usize;
    let mut hangul = 0usize;
    let mut cyrillic = 0usize;
    let mut ukrainian = false;
    let mut greek = 0usize;
    let mut arabic = 0usize;
    let mut devanagari = 0usize;
    for character in text.chars() {
        if is_kana(character) {
            kana += 1;
        } else if is_hangul(character) {
            hangul += 1;
        } else if is_han(character) {
            han += 1;
        } else if is_cyrillic(character) {
            cyrillic += 1;
            if matches!(character, 'і' | 'ї' | 'є' | 'ґ' | 'І' | 'Ї' | 'Є' | 'Ґ') {
                ukrainian = true;
            }
        } else if is_greek(character) {
            greek += 1;
        } else if is_arabic(character) {
            arabic += 1;
        } else if is_devanagari(character) {
            devanagari += 1;
        }
    }
    let mut candidates: Vec<(&str, usize)> = Vec::new();
    if kana > 0 && allowed("ja") {
        candidates.push(("ja", kana + han));
    } else if han > 0 && allowed("zh") {
        candidates.push(("zh", han));
    }
    if hangul > 0 && allowed("ko") {
        candidates.push(("ko", hangul));
    }
    if cyrillic > 0 {
        if ukrainian && allowed("uk") {
            candidates.push(("uk", cyrillic));
        } else if allowed("ru") {
            candidates.push(("ru", cyrillic));
        }
    }
    if greek > 0 && allowed("el") {
        candidates.push(("el", greek));
    }
    if arabic > 0 && allowed("ar") {
        candidates.push(("ar", arabic));
    }
    if devanagari > 0 && allowed("hi") {
        candidates.push(("hi", devanagari));
    }
    candidates
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(code, _)| code.to_string())
}

/// Scores every preferred language Dictate can tell apart and returns the
/// highest, with the earlier language winning a tie. A sentence with no
/// function word of any of them returns `None` instead of a coin toss.
const TECH_EN: &[&str] = &[
    "deploy",
    "commit",
    "branch",
    "merge",
    "push",
    "pull",
    "request",
    "rebase",
    "stash",
    "build",
    "release",
    "bug",
    "fix",
    "hotfix",
    "patch",
    "issue",
    "ticket",
    "review",
    "server",
    "client",
    "frontend",
    "backend",
    "api",
    "docker",
    "container",
    "repo",
    "repository",
    "pipeline",
    "workflow",
    "log",
    "logs",
    "script",
    "test",
    "tests",
    "tag",
    "readme",
    "config",
    "cache",
    "token",
    "endpoint",
    "webhook",
    "runtime",
];

const FUNCTION_EN: &[&str] = &[
    "the", "is", "are", "to", "for", "with", "where", "click", "open", "write", "this", "that",
    "of", "in", "on", "and", "please", "close", "type", "press", "what", "when", "how", "show",
    "find", "does", "do", "not", "my", "it", "a", "an", "from", "into",
];

/// Deterministic tiebreaker for short or mixed PT/EN phrases. Isolated English
/// technical loanwords stay in the user's usual language, but a dominant
/// English function-word structure switches the phrase to English.
fn short_tiebreak(text: &str, preferred: &[String]) -> Option<String> {
    let words = fold(text);
    if words.is_empty() {
        return None;
    }
    let chars = text.chars().count();
    if words.len() >= 5 && chars >= 28 {
        return None;
    }
    let usual = preferred.first()?;
    if usual == "en" {
        return None;
    }
    let functional = words
        .iter()
        .filter(|word| FUNCTION_EN.contains(&word.as_str()))
        .count();
    let usual_hits = words.iter().filter(|word| table_has(usual, word)).count();
    let loans = words
        .iter()
        .filter(|word| TECH_EN.contains(&word.as_str()))
        .count();
    if functional >= 2 && functional > usual_hits {
        return Some("en".to_string());
    }
    if functional == 1 && usual_hits == 0 && loans == 0 && words.len() <= 4 {
        return Some("en".to_string());
    }
    if usual != "pt" {
        return None;
    }
    let lowered = text.to_lowercase();
    let accented = LETTERS
        .iter()
        .find(|(code, _)| code == usual)
        .is_some_and(|(_, letters)| letters.iter().any(|letter| lowered.contains(*letter)));
    if loans > 0 || usual_hits > 0 || accented {
        return Some(usual.clone());
    }
    None
}

pub fn guess(text: &str, preferred: &[String]) -> Option<Guess> {
    let words = fold(text);
    if let Some(language) = script_language(text, preferred) {
        return Some(Guess {
            language,
            score: 1.0,
            words: words.len().max(1),
        });
    }
    if words.is_empty() {
        return None;
    }
    let generic = guess_generic(text, preferred);
    let Some(code) = short_tiebreak(text, preferred) else {
        return generic;
    };
    match generic {
        Some(found) if found.language != "en" => Some(found),
        Some(found) if found.language == code => Some(found),
        Some(found) => Some(Guess {
            language: code,
            score: 1.0,
            words: found.words,
        }),
        None => Some(Guess {
            language: code,
            score: 1.0,
            words: words.len(),
        }),
    }
}

fn guess_generic(text: &str, preferred: &[String]) -> Option<Guess> {
    let words = fold(text);
    if words.len() < 2 {
        return None;
    }
    let lowered = text.to_lowercase();
    let mut best: Option<Guess> = None;
    for language in preferred {
        if !WORDS.iter().any(|(code, _)| code == language) {
            continue;
        }
        let hits = words
            .iter()
            .filter(|word| table_has(language, word))
            .count();
        let letters = LETTERS
            .iter()
            .find(|(code, _)| code == language)
            .map(|(_, letters)| {
                letters
                    .iter()
                    .filter(|letter| lowered.contains(**letter))
                    .count()
            })
            .unwrap_or(0);
        let score = (hits as f32 + letters as f32 * 0.5) / words.len() as f32;
        if score <= 0.0 {
            continue;
        }
        if best.as_ref().is_none_or(|kept| score > kept.score) {
            best = Some(Guess {
                language: language.clone(),
                score: (score * 1000.0).round() / 1000.0,
                words: words.len(),
            });
        }
    }
    best
}

fn add_language(counts: &mut Vec<(String, usize)>, code: &str, weight: usize) {
    if code.is_empty() {
        return;
    }
    if let Some(entry) = counts.iter_mut().find(|(kept, _)| kept == code) {
        entry.1 += weight;
    } else {
        counts.push((code.to_string(), weight));
    }
}

/// Finds the main language of a transcript and every other language that
/// appears in it, so a person can switch language inside one sentence.
pub fn detect(text: &str, preferred: &[String]) -> Detection {
    let primary = guess(text, preferred);
    let mut counts: Vec<(String, usize)> = Vec::new();
    let mut primary_code = String::new();
    if let Some(guess) = &primary {
        primary_code.clone_from(&guess.language);
        add_language(&mut counts, &guess.language, 1000);
    }
    if let Some(code) = script_language(text, preferred) {
        if code != primary_code {
            add_language(&mut counts, &code, 20);
        }
    }
    let words = fold(text);
    for word in &words {
        let matches: Vec<&String> = preferred
            .iter()
            .filter(|language| table_has(language, word))
            .collect();
        if matches.len() == 1 {
            add_language(&mut counts, matches[0], 1);
        }
    }
    for segment in text.split(|character: char| {
        matches!(character, '.' | '!' | '?' | '\n' | ';' | ':' | '—' | '–')
    }) {
        if let Some(guess) = guess(segment, preferred) {
            if guess.language != primary_code {
                add_language(&mut counts, &guess.language, 2);
            }
        }
    }
    counts.sort_by(|(left_code, left_weight), (right_code, right_weight)| {
        let left_primary = *left_code == primary_code;
        let right_primary = *right_code == primary_code;
        right_primary
            .cmp(&left_primary)
            .then_with(|| right_weight.cmp(left_weight))
            .then_with(|| {
                let left_index = preferred
                    .iter()
                    .position(|code| code == left_code)
                    .unwrap_or(usize::MAX);
                let right_index = preferred
                    .iter()
                    .position(|code| code == right_code)
                    .unwrap_or(usize::MAX);
                left_index.cmp(&right_index)
            })
    });
    let languages: Vec<String> = counts
        .into_iter()
        .map(|(code, _)| code)
        .filter(|code| preferred.iter().any(|kept| kept == code))
        .take(4)
        .collect();
    Detection { primary, languages }
}

/// Reads the preferred languages a person typed, as `pt, en`. An empty list
/// is allowed and means the pair in use, from then to.
pub fn check_list(codes: &[String]) -> Result<Vec<String>, String> {
    let mut kept: Vec<String> = Vec::new();
    for code in codes {
        let code = code.trim().to_ascii_lowercase();
        if code.is_empty() {
            continue;
        }
        if !crate::config::check_language(&code) {
            return Err(format!(
                "\"{code}\" is not a language; write two letter codes such as pt, en or es"
            ));
        }
        if !KNOWN.contains(&code.as_str()) {
            return Err(format!(
                "Dictate tells {known} apart; a guess can never be {code}",
                known = KNOWN.join(", ")
            ));
        }
        if !kept.contains(&code) {
            kept.push(code);
        }
    }
    if kept.len() > MOST {
        return Err(format!(
            "Dictate detects up to {MOST} languages; {kept_len} were given",
            kept_len = kept.len()
        ));
    }
    Ok(kept)
}

/// Splits a comma or space separated list into codes, for the command line.
pub fn split(text: &str) -> Vec<String> {
    text.split([',', ' ', ';'])
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .map(|code| code.to_string())
        .collect()
}
