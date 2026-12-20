// SPDX-License-Identifier: AGPL-3.0-only
/// Guesses the language of a transcript from the words it holds.
///
/// Parakeet transcribes every language it knows without naming the one it
/// heard, so the guess is made from the first segment's function words and
/// the letters they carry. A recogniser that reports a language of its own
/// never comes through here.
use serde::Serialize;

const WORDS: &[(&str, &[&str])] = &[
    (
        "en",
        &[
            "the", "and", "is", "are", "was", "were", "of", "you", "it", "that", "this", "with",
            "for", "have", "has", "not", "but", "from", "they", "we", "he", "she", "will", "would",
            "what", "when", "there", "my", "your", "as", "be", "been", "do", "does", "did", "so",
            "if", "then", "than", "or", "an", "i", "him", "her", "them", "its", "which", "who",
            "just", "very", "about", "into", "over", "after", "before", "because", "while",
            "where", "on", "at", "in", "to", "here", "off", "up", "out", "one", "two",
        ],
    ),
    (
        "pt",
        &[
            "não", "nao", "que", "com", "para", "por", "mais", "como", "mas", "foi", "ser", "está",
            "esta", "tem", "têm", "você", "voce", "ele", "ela", "nós", "nos", "isso", "este",
            "essa", "ao", "aos", "das", "dos", "pelo", "pela", "muito", "quando", "onde", "também",
            "tambem", "já", "ja", "sim", "aqui", "depois", "antes", "sempre", "nunca", "fazer",
            "dizer", "pode", "vamos", "estou", "sou", "são", "sao", "um", "uma", "é", "o", "os",
            "as", "em", "da", "do", "no", "na", "eu", "meu", "minha", "seu", "sua", "lhe",
        ],
    ),
    (
        "es",
        &[
            "el", "los", "las", "por", "con", "para", "del", "su", "sus", "al", "más", "mas",
            "pero", "está", "están", "muy", "cuando", "donde", "porque", "todo", "hay", "ser",
            "este", "esta", "yo", "nosotros", "ellos", "ella", "también", "tambien", "siempre",
            "nunca", "hacer", "decir", "puede", "un", "una", "es", "que", "se", "en", "de", "la",
            "le",
        ],
    ),
    (
        "fr",
        &[
            "les", "des", "une", "est", "et", "dans", "pour", "avec", "sur", "pas", "plus", "qui",
            "aux", "cette", "ces", "il", "elle", "nous", "vous", "ils", "elles", "mais", "comme",
            "très", "tres", "tout", "faire", "dire", "peut", "sont", "être", "etre", "avoir",
            "aussi", "toujours", "jamais", "le", "la", "un", "ce", "au",
        ],
    ),
    (
        "de",
        &[
            "der", "die", "das", "und", "ist", "sind", "ein", "eine", "einen", "mit", "für", "fur",
            "auf", "nicht", "ich", "du", "er", "sie", "wir", "ihr", "aber", "auch", "wie", "wenn",
            "dass", "noch", "nur", "sehr", "kann", "wird", "werden", "haben", "hat", "sein", "aus",
            "bei", "nach", "über", "uber",
        ],
    ),
    (
        "it",
        &[
            "il", "lo", "gli", "le", "di", "che", "è", "un", "una", "per", "con", "non", "sono",
            "questo", "questa", "molto", "anche", "come", "ma", "più", "piu", "quando", "dove",
            "perché", "perche", "fare", "dire", "può", "puo", "sempre", "mai", "della", "degli",
            "nel", "nella",
        ],
    ),
    (
        "nl",
        &[
            "het", "een", "en", "van", "dat", "die", "niet", "met", "voor", "op", "ik", "je",
            "hij", "zij", "wij", "jullie", "maar", "ook", "als", "dan", "nog", "alleen", "heel",
            "kan", "wordt", "worden", "hebben", "heeft", "zijn", "uit", "bij", "naar", "over",
            "de",
        ],
    ),
];

/// Letters that belong to one of the languages above, so a single `ã` or `ñ`
/// in a short sentence says as much as a whole word.
const LETTERS: &[(&str, &[char])] = &[
    ("pt", &['ã', 'õ', 'ç']),
    ("es", &['ñ', '¿', '¡']),
    ("de", &['ß']),
    ("fr", &['œ']),
];

pub const MOST: usize = 8;
pub const KNOWN: [&str; 7] = ["en", "pt", "es", "fr", "de", "it", "nl"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Guess {
    pub language: String,
    pub score: f32,
    pub words: usize,
}

fn fold(text: &str) -> Vec<String> {
    text.split(|character: char| !character.is_alphanumeric() && character != '\'')
        .filter(|word| !word.is_empty())
        .map(|word| word.to_lowercase())
        .collect()
}

/// Scores every preferred language Dictate can tell apart and returns the
/// highest, with the earlier language winning a tie. A sentence with no
/// function word of any of them returns `None` instead of a coin toss.
pub fn guess(text: &str, preferred: &[String]) -> Option<Guess> {
    let words = fold(text);
    if words.len() < 2 {
        return None;
    }
    let lowered = text.to_lowercase();
    let mut best: Option<Guess> = None;
    for language in preferred {
        let Some((_, table)) = WORDS.iter().find(|(code, _)| code == language) else {
            continue;
        };
        let hits = words
            .iter()
            .filter(|word| table.contains(&word.as_str()))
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

#[cfg(test)]
mod tests {
    use super::{check_list, guess};

    fn codes(list: &[&str]) -> Vec<String> {
        list.iter().map(|code| code.to_string()).collect()
    }

    #[test]
    fn a_sentence_is_read_in_the_language_of_its_words() {
        let english = guess(
            "The eight o'clock train leaves from platform three.",
            &codes(&["pt", "en"]),
        );
        assert_eq!(english.map(|guess| guess.language), Some("en".to_string()));
        let portuguese = guess(
            "O comboio das oito parte da plataforma três.",
            &codes(&["pt", "en"]),
        );
        assert_eq!(
            portuguese.map(|guess| guess.language),
            Some("pt".to_string())
        );
    }

    #[test]
    fn a_name_alone_is_not_guessed() {
        assert!(guess("Dictatew", &codes(&["pt", "en"])).is_none());
    }

    #[test]
    fn a_list_refuses_a_word_that_is_not_a_code() {
        assert_eq!(
            check_list(&codes(&["PT", "en", "pt"])),
            Ok(codes(&["pt", "en"]))
        );
        assert!(check_list(&codes(&["english"])).is_err());
    }
}
