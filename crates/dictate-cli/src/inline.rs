// SPDX-License-Identifier: AGPL-3.0-only
//! Spoken inline commands inside a dictation: a translation request at the
//! start ("translate to Portuguese: ..."), or a tone or list request at the
//! end ("... make this formal", "... em tópicos").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Translate(String),
    Formal,
    Casual,
    Bullets,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub action: Option<Action>,
    pub body: String,
}

const LANGUAGES: &[(&str, &str)] = &[
    ("ingles", "English"),
    ("english", "English"),
    ("portugues", "Portuguese"),
    ("portuguese", "Portuguese"),
    ("espanhol", "Spanish"),
    ("spanish", "Spanish"),
    ("frances", "French"),
    ("french", "French"),
    ("alemao", "German"),
    ("german", "German"),
    ("italiano", "Italian"),
    ("italian", "Italian"),
    ("neerlandes", "Dutch"),
    ("dutch", "Dutch"),
    ("polaco", "Polish"),
    ("polish", "Polish"),
    ("russo", "Russian"),
    ("russian", "Russian"),
    ("japones", "Japanese"),
    ("japanese", "Japanese"),
    ("coreano", "Korean"),
    ("korean", "Korean"),
    ("chines", "Chinese"),
    ("chinese", "Chinese"),
    ("arabe", "Arabic"),
    ("arabic", "Arabic"),
];

fn fold(raw: &str) -> String {
    let mut out = String::new();
    for character in raw.to_lowercase().chars() {
        let lower = character;
        let plain = match lower {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            _ => lower,
        };
        if plain.is_alphanumeric() {
            out.push(plain);
        }
    }
    out
}

struct Word<'a> {
    raw: &'a str,
    folded: String,
    start: usize,
    end: usize,
}

fn words(text: &str) -> Vec<Word<'_>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (at, character) in text.char_indices() {
        if character.is_whitespace() {
            if let Some(from) = start.take() {
                let raw = &text[from..at];
                out.push(Word {
                    raw,
                    folded: fold(raw),
                    start: from,
                    end: at,
                });
            }
        } else if start.is_none() {
            start = Some(at);
        }
    }
    if let Some(from) = start {
        let raw = &text[from..];
        out.push(Word {
            raw,
            folded: fold(raw),
            start: from,
            end: text.len(),
        });
    }
    out
}

fn language_of(phrase: &str) -> Option<String> {
    for word in phrase.split_whitespace() {
        let key = fold(word);
        if let Some((_, name)) = LANGUAGES.iter().find(|(alias, _)| *alias == key) {
            return Some((*name).to_string());
        }
    }
    None
}

fn trim_body(text: &str) -> &str {
    text.trim().trim_start_matches([':', ',', '-', '—']).trim()
}

fn prefix_action(text: &str, listed: &[Word<'_>]) -> Option<Parsed> {
    let first = listed.first()?.folded.as_str();
    if !matches!(
        first,
        "traduz" | "traduza" | "traduzir" | "translate" | "traduce" | "traduis" | "ubersetze"
    ) {
        return None;
    }
    let mut index = 1;
    while index < listed.len()
        && matches!(
            listed[index].folded.as_str(),
            "isto" | "isso" | "this" | "it" | "o" | "the" | "texto" | "text" | "tudo" | "all"
        )
    {
        index += 1;
    }
    let connector = listed.get(index)?.folded.as_str();
    if !matches!(
        connector,
        "para" | "to" | "into" | "em" | "in" | "al" | "en" | "auf"
    ) {
        return None;
    }
    index += 1;
    let after_connector = listed.get(index)?.start;
    let rest = &text[after_connector..];
    if let Some(colon) = rest.find(':') {
        let phrase = &rest[..colon];
        let body = trim_body(&rest[colon + 1..]);
        if body.is_empty() {
            return None;
        }
        let name = language_of(phrase).or_else(|| {
            let clean = phrase.trim();
            (!clean.is_empty()).then_some(capitalize(clean))
        })?;
        return Some(Parsed {
            action: Some(Action::Translate(name)),
            body: body.to_string(),
        });
    }
    let mut language: Option<String> = None;
    let mut body_start = after_connector;
    let mut taken = 0;
    for word in listed.iter().skip(index) {
        let key = fold(word.raw);
        if let Some((_, name)) = LANGUAGES.iter().find(|(alias, _)| *alias == key) {
            language = Some((*name).to_string());
            taken += 1;
            body_start = word.end;
            if taken >= 2 {
                break;
            }
        } else if taken == 0 {
            if let Some((_, name)) = LANGUAGES
                .iter()
                .find(|(alias, _)| key.starts_with(alias) && key.len() <= alias.len() + 3)
            {
                language = Some((*name).to_string());
                taken += 1;
                body_start = word.end;
            } else {
                return None;
            }
        } else {
            break;
        }
    }
    let language = language?;
    let body = trim_body(&text[body_start..]);
    if body.is_empty() {
        return None;
    }
    Some(Parsed {
        action: Some(Action::Translate(language)),
        body: body.to_string(),
    })
}

fn capitalize(text: &str) -> String {
    let mut chars = text.trim().chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn suffix_action(text: &str, listed: &[Word<'_>]) -> Option<(Action, String)> {
    let patterns: &[(&[&str], Action)] = &[
        (&["torna", "isto", "mais", "formal"], Action::Formal),
        (&["torna", "mais", "formal"], Action::Formal),
        (&["deixa", "isto", "mais", "formal"], Action::Formal),
        (&["deixa", "mais", "formal"], Action::Formal),
        (&["poe", "isto", "mais", "formal"], Action::Formal),
        (&["make", "this", "formal"], Action::Formal),
        (&["make", "it", "formal"], Action::Formal),
        (&["in", "a", "formal", "tone"], Action::Formal),
        (&["torna", "isto", "mais", "casual"], Action::Casual),
        (&["torna", "mais", "casual"], Action::Casual),
        (&["deixa", "isto", "mais", "casual"], Action::Casual),
        (&["make", "this", "casual"], Action::Casual),
        (&["make", "it", "casual"], Action::Casual),
        (&["em", "topicos"], Action::Bullets),
        (&["em", "topico"], Action::Bullets),
        (&["em", "bullets"], Action::Bullets),
        (&["em", "pontos"], Action::Bullets),
        (&["em", "lista", "de", "topicos"], Action::Bullets),
        (&["em", "forma", "de", "topicos"], Action::Bullets),
        (&["transforma", "isto", "em", "topicos"], Action::Bullets),
        (&["poe", "isto", "em", "topicos"], Action::Bullets),
        (&["in", "bullet", "points"], Action::Bullets),
        (&["into", "bullets"], Action::Bullets),
        (&["as", "bullets"], Action::Bullets),
        (&["into", "a", "list"], Action::Bullets),
        (&["as", "a", "list"], Action::Bullets),
    ];
    for (pattern, action) in patterns {
        if listed.len() <= pattern.len() {
            continue;
        }
        let start = listed.len() - pattern.len();
        if listed[start..]
            .iter()
            .zip(pattern.iter())
            .all(|(word, wanted)| word.folded == *wanted)
        {
            let body = text[..listed[start].start]
                .trim_end_matches(|character: char| {
                    character.is_whitespace() || matches!(character, ',' | ';' | ':' | '—' | '-')
                })
                .trim();
            if body.is_empty() {
                continue;
            }
            return Some((action.clone(), body.to_string()));
        }
    }
    None
}

/// Finds one inline action at the start or the end of the dictation. The
/// words around the action become the body to transform.
pub fn parse(text: &str) -> Parsed {
    let listed = words(text);
    if listed.len() < 3 {
        return Parsed {
            action: None,
            body: text.trim().to_string(),
        };
    }
    if let Some(parsed) = prefix_action(text, &listed) {
        return parsed;
    }
    if let Some((action, body)) = suffix_action(text, &listed) {
        return Parsed {
            action: Some(action),
            body,
        };
    }
    Parsed {
        action: None,
        body: text.trim().to_string(),
    }
}

/// Runs the action on the body. Translation goes through the active writer
/// provider; local rules handle tone and lists.
pub fn run(action: &Action, body: &str) -> Result<String, String> {
    match action {
        Action::Translate(language) => {
            let system = format!(
                "Translate the user's text into {language}. Output only the translation: no quotes, no notes, no explanations."
            );
            let answer =
                crate::writer::provider::chat(&system, &[("user", body)], &|| true, &mut |_| {})?;
            let clean = answer
                .trim()
                .trim_matches('"')
                .trim_matches('`')
                .trim()
                .to_string();
            if clean.is_empty() {
                return Err("the translation came back empty".to_string());
            }
            Ok(clean)
        }
        Action::Formal => Ok(crate::style::command(body, "formal")?),
        Action::Casual => Ok(crate::style::command(body, "casual")?),
        Action::Bullets => Ok(crate::style::command(body, "bullets")?),
    }
}

#[cfg(test)]
mod tests {
    use super::{parse, Action};

    #[test]
    fn a_prefix_asks_for_a_translation() {
        let parsed = parse("traduz para inglês: bom dia a todos");
        assert_eq!(
            parsed.action,
            Some(Action::Translate("English".to_string()))
        );
        assert_eq!(parsed.body, "bom dia a todos");
        let parsed = parse("Translate to Portuguese: good morning everyone");
        assert_eq!(
            parsed.action,
            Some(Action::Translate("Portuguese".to_string()))
        );
        assert_eq!(parsed.body, "good morning everyone");
        let parsed = parse("traduz isto para francês bom dia");
        assert_eq!(parsed.action, Some(Action::Translate("French".to_string())));
        assert_eq!(parsed.body, "bom dia");
    }

    #[test]
    fn a_suffix_asks_for_a_tone_or_a_list() {
        let parsed = parse("precisamos de enviar o relatório amanhã, torna isto mais formal");
        assert_eq!(parsed.action, Some(Action::Formal));
        assert_eq!(parsed.body, "precisamos de enviar o relatório amanhã");
        let parsed = parse("buy milk, call the bank, pay rent em tópicos");
        assert_eq!(parsed.action, Some(Action::Bullets));
        assert_eq!(parsed.body, "buy milk, call the bank, pay rent");
        let parsed = parse("hey can we talk make this casual");
        assert_eq!(parsed.action, Some(Action::Casual));
        assert_eq!(parsed.body, "hey can we talk");
    }

    #[test]
    fn a_plain_dictation_stays_untouched() {
        let parsed = parse("olá isto é uma frase normal");
        assert_eq!(parsed.action, None);
        assert_eq!(parsed.body, "olá isto é uma frase normal");
        let parsed = parse("this text is not a command");
        assert_eq!(parsed.action, None);
        let parsed = parse("traduz para o lado errado");
        assert_eq!(parsed.action, None);
    }
}
