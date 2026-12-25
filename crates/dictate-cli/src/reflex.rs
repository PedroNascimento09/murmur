// SPDX-License-Identifier: AGPL-3.0-only

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    Enter,
    Escape,
    Tab,
    Space,
    Home,
    End,
    NextTab,
    PrevTab,
    ZoomIn,
    ZoomOut,
    NewTab,
}

impl Key {
    pub fn name(self) -> &'static str {
        match self {
            Key::Left => "left",
            Key::Right => "right",
            Key::Up => "up",
            Key::Down => "down",
            Key::PageUp => "page up",
            Key::PageDown => "page down",
            Key::Backspace => "backspace",
            Key::Delete => "delete",
            Key::Enter => "enter",
            Key::Escape => "escape",
            Key::Tab => "tab",
            Key::Space => "space",
            Key::Home => "home",
            Key::End => "end",
            Key::NextTab => "next tab",
            Key::PrevTab => "previous tab",
            Key::ZoomIn => "zoom in",
            Key::ZoomOut => "zoom out",
            Key::NewTab => "new tab",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reflex {
    Pause,
    Stop,
    Resume,
    Clear,
    ResetMemory,
    UndoTask,
    Key(Key),
    Click { right: bool, count: u8 },
    Type(String),
}

fn plain(character: char) -> char {
    match character {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        other => other,
    }
}

pub fn normalise(text: &str) -> String {
    text.trim_matches(|character: char| {
        character.is_whitespace()
            || matches!(
                character,
                '.' | ',' | '!' | '?' | ';' | ':' | '-' | '—' | '–'
            )
    })
    .chars()
    .flat_map(char::to_lowercase)
    .map(plain)
    .collect::<String>()
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
}

pub fn is_undo_task(text: &str) -> bool {
    matches!(classify(text), Some(Reflex::UndoTask))
}

const TYPE_VERBS: &[&str] = &[
    "type",
    "escreve",
    "escrever",
    "digita",
    "digitar",
    "escribe",
    "escribir",
    "ecris",
    "ecrire",
    "tape",
    "taper",
    "tippe",
    "tipper",
    "schreibe",
    "schreiben",
    "scrivi",
    "scrivere",
];

const TYPE_ARTICLES: &[&str] = &[
    "a", "an", "the", "my", "some", "this", "that", "new", "um", "uma", "o", "os", "as", "meu",
    "minha", "este", "esta", "esse", "essa", "un", "une", "le", "la", "les", "mon", "ma", "der",
    "die", "das", "ein", "eine", "il", "lo", "gli", "i",
];

const TYPE_TASK_WORDS: &[&str] = &[
    "and", "then", "in", "into", "on", "onto", "to", "with", "for", "from", "at", "about", "after",
    "before", "until", "so", "that", "which", "if", "e", "depois", "para", "com", "sem", "em",
    "no", "na", "nos", "nas", "que", "se", "de", "do", "da", "sobre", "por", "y", "luego", "con",
    "en", "del", "hasta", "et", "puis", "pour", "avec", "dans", "du", "sur", "par", "und", "dann",
    "mit", "auf", "zu", "dass", "wenn", "von", "uber", "fur", "poi", "per", "che", "di", "sul",
];

fn click_command(text: &str) -> Option<Reflex> {
    let phrase = normalise(text)
        .replace('-', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    const PHRASES: &[&str] = &[
        "click",
        "click here",
        "click there",
        "click it",
        "click that",
        "double click",
        "doubleclick",
        "right click",
        "rightclick",
        "clica",
        "clique",
        "clicar",
        "clica aqui",
        "clique aqui",
        "duplo clique",
        "clique duplo",
        "clique direito",
        "clica com o botao direito",
        "clic",
        "haz clic",
        "doble clic",
        "clic derecho",
        "clique ici",
        "double clique",
        "clic droit",
        "klick",
        "klicke",
        "doppelklick",
        "rechtsklick",
        "clicca",
        "clicca qui",
        "doppio clic",
        "clic destro",
    ];
    if !PHRASES.contains(&phrase.as_str()) {
        return None;
    }
    let tokens: Vec<&str> = phrase.split(' ').collect();
    let right = tokens.iter().any(|token| {
        matches!(
            *token,
            "right"
                | "rightclick"
                | "direito"
                | "derecho"
                | "droit"
                | "rechts"
                | "rechtsklick"
                | "destro"
        )
    });
    let double = tokens.iter().any(|token| {
        matches!(
            *token,
            "double" | "doubleclick" | "duplo" | "doble" | "doppelklick" | "doppio"
        )
    });
    Some(Reflex::Click {
        right,
        count: if double { 2 } else { 1 },
    })
}

fn quoted_text(text: &str) -> Option<&str> {
    let first = text.chars().next()?;
    let last = text.chars().next_back()?;
    let close = match first {
        '"' => '"',
        '\'' => '\'',
        '“' => '”',
        '‘' => '’',
        '«' => '»',
        _ => return None,
    };
    if text.chars().count() < 2 || last != close {
        return None;
    }
    Some(&text[first.len_utf8()..text.len() - last.len_utf8()])
}

fn type_command(text: &str) -> Option<Reflex> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    let split = trimmed.find(char::is_whitespace)?;
    let verb = &trimmed[..split];
    let rest = trimmed[split..].trim();
    if rest.is_empty() || !TYPE_VERBS.contains(&normalise(verb).as_str()) {
        return None;
    }
    let quoted = quoted_text(rest);
    let body = match quoted {
        Some(body) => body,
        None => {
            if rest.chars().any(|character| {
                matches!(character, '"' | '\'' | '“' | '”' | '«' | '»' | '‘' | '’')
            }) {
                return None;
            }
            rest.trim_end_matches('.').trim_end()
        }
    };
    if body.trim().is_empty() || body.chars().count() > 4000 || body.chars().any(char::is_control) {
        return None;
    }
    if quoted.is_none() {
        if body
            .chars()
            .any(|character| matches!(character, ',' | ';' | ':' | '!' | '?'))
        {
            return None;
        }
        let folded = crate::desktop::normalize(body);
        let words: Vec<&str> = folded.split_whitespace().collect();
        if words.is_empty()
            || TYPE_ARTICLES.contains(&words[0])
            || words.iter().any(|word| TYPE_TASK_WORDS.contains(word))
        {
            return None;
        }
    }
    Some(Reflex::Type(body.to_string()))
}

pub fn classify(text: &str) -> Option<Reflex> {
    if let Some(click) = click_command(text) {
        return Some(click);
    }
    if let Some(typed) = type_command(text) {
        return Some(typed);
    }
    match normalise(text).as_str() {
        "para" | "pausa" | "pause" | "wait" | "espera" | "attends" | "warte" | "aspetta" => {
            Some(Reflex::Pause)
        }
        "stop" | "halt" | "detente" | "stopp" | "ferma" => Some(Reflex::Stop),
        "continua" | "segue" | "resume" | "continue" | "go on" | "keep going" | "sigue"
        | "reprends" | "reprend" | "weiter" => Some(Reflex::Resume),
        "limpa" | "apaga anotacoes" | "clear" | "clear screen" | "clear the screen"
        | "clear annotations" | "clear overlay" | "hide" | "hide annotations" | "limpia"
        | "efface" | "effacer" | "loschen" | "cancella" => Some(Reflex::Clear),
        "reset memory" | "reset your memory" | "forget everything" | "limpa a memoria"
        | "limpa memoria" | "esquece tudo" | "apaga a memoria" => Some(Reflex::ResetMemory),
        "undo last task"
        | "undo the last task"
        | "undo last actions"
        | "undo task"
        | "desfaz a ultima tarefa"
        | "desfazer a ultima tarefa"
        | "desfaz ultima tarefa"
        | "anula a ultima tarefa"
        | "reverte a ultima tarefa"
        | "reverter a ultima tarefa" => Some(Reflex::UndoTask),
        "esquerda" | "left" | "izquierda" | "gauche" | "links" | "sinistra" => {
            Some(Reflex::Key(Key::Left))
        }
        "direita" | "right" | "derecha" | "droite" | "rechts" | "destra" => {
            Some(Reflex::Key(Key::Right))
        }
        "cima" | "sobe" | "up" | "arriba" | "haut" | "oben" | "su" => Some(Reflex::Key(Key::Up)),
        "baixo" | "desce" | "down" | "abajo" | "bas" | "unten" | "giu" => {
            Some(Reflex::Key(Key::Down))
        }
        "scroll up" | "page up" | "scroll up a bit" | "sobe um pouco" => {
            Some(Reflex::Key(Key::PageUp))
        }
        "scroll down" | "page down" | "scroll down a bit" | "desce um pouco" => {
            Some(Reflex::Key(Key::PageDown))
        }
        "apaga" | "backspace" => Some(Reflex::Key(Key::Backspace)),
        "delete" => Some(Reflex::Key(Key::Delete)),
        "enter" | "return" | "intro" | "entree" | "eingabe" | "invio" => {
            Some(Reflex::Key(Key::Enter))
        }
        "esc" | "escape" | "echap" | "echappe" => Some(Reflex::Key(Key::Escape)),
        "tab" | "aba" | "tabulador" => Some(Reflex::Key(Key::Tab)),
        "space" | "spacebar" | "espaco" | "espacio" | "espace" | "leertaste" | "spazio" => {
            Some(Reflex::Key(Key::Space))
        }
        "home" | "inicio" | "debut" | "anfang" | "inizio" => Some(Reflex::Key(Key::Home)),
        "end" | "fim" | "fin" | "ende" => Some(Reflex::Key(Key::End)),
        "next tab" | "proxima aba" | "aba seguinte" | "siguiente pestana" | "proxima pestana"
        | "onglet suivant" | "nachster tab" | "scheda successiva" => {
            Some(Reflex::Key(Key::NextTab))
        }
        "previous tab" | "aba anterior" | "pestana anterior" | "onglet precedent"
        | "vorheriger tab" | "scheda precedente" => Some(Reflex::Key(Key::PrevTab)),
        "zoom in" | "aumentar zoom" | "aumenta o zoom" | "zoom mais" | "zoom avant"
        | "zoom avanti" => Some(Reflex::Key(Key::ZoomIn)),
        "zoom out" | "reduzir zoom" | "diminuir zoom" | "zoom menos" | "reducir zoom"
        | "zoom arriere" | "zoom indietro" => Some(Reflex::Key(Key::ZoomOut)),
        "new tab" | "nova aba" | "nueva pestana" | "nouvel onglet" | "neuer tab"
        | "nuova scheda" => Some(Reflex::Key(Key::NewTab)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_french_german_and_italian_commands_are_recognised() {
        assert_eq!(classify("espera"), Some(Reflex::Pause));
        assert_eq!(classify("attends"), Some(Reflex::Pause));
        assert_eq!(classify("warte"), Some(Reflex::Pause));
        assert_eq!(classify("aspetta"), Some(Reflex::Pause));
        assert_eq!(classify("detente"), Some(Reflex::Stop));
        assert_eq!(classify("stopp"), Some(Reflex::Stop));
        assert_eq!(classify("ferma"), Some(Reflex::Stop));
        assert_eq!(classify("sigue"), Some(Reflex::Resume));
        assert_eq!(classify("reprends"), Some(Reflex::Resume));
        assert_eq!(classify("weiter"), Some(Reflex::Resume));
        assert_eq!(classify("limpia"), Some(Reflex::Clear));
        assert_eq!(classify("efface"), Some(Reflex::Clear));
        assert_eq!(classify("löschen"), Some(Reflex::Clear));
        assert_eq!(classify("cancella"), Some(Reflex::Clear));
        assert_eq!(classify("izquierda"), Some(Reflex::Key(Key::Left)));
        assert_eq!(classify("gauche"), Some(Reflex::Key(Key::Left)));
        assert_eq!(classify("links"), Some(Reflex::Key(Key::Left)));
        assert_eq!(classify("sinistra"), Some(Reflex::Key(Key::Left)));
        assert_eq!(classify("derecha"), Some(Reflex::Key(Key::Right)));
        assert_eq!(classify("droite"), Some(Reflex::Key(Key::Right)));
        assert_eq!(classify("rechts"), Some(Reflex::Key(Key::Right)));
        assert_eq!(classify("destra"), Some(Reflex::Key(Key::Right)));
        assert_eq!(classify("arriba"), Some(Reflex::Key(Key::Up)));
        assert_eq!(classify("haut"), Some(Reflex::Key(Key::Up)));
        assert_eq!(classify("oben"), Some(Reflex::Key(Key::Up)));
        assert_eq!(classify("su"), Some(Reflex::Key(Key::Up)));
        assert_eq!(classify("abajo"), Some(Reflex::Key(Key::Down)));
        assert_eq!(classify("bas"), Some(Reflex::Key(Key::Down)));
        assert_eq!(classify("unten"), Some(Reflex::Key(Key::Down)));
        assert_eq!(classify("giù"), Some(Reflex::Key(Key::Down)));
        assert_eq!(classify("intro"), Some(Reflex::Key(Key::Enter)));
        assert_eq!(classify("entrée"), Some(Reflex::Key(Key::Enter)));
        assert_eq!(classify("eingabe"), Some(Reflex::Key(Key::Enter)));
        assert_eq!(classify("invio"), Some(Reflex::Key(Key::Enter)));
        assert_eq!(classify("suivant"), None);
        assert_eq!(
            classify("siguiente pestaña"),
            Some(Reflex::Key(Key::NextTab))
        );
        assert_eq!(
            classify("pestaña anterior"),
            Some(Reflex::Key(Key::PrevTab))
        );
        assert_eq!(classify("nouvel onglet"), Some(Reflex::Key(Key::NewTab)));
        assert_eq!(classify("reducir zoom"), Some(Reflex::Key(Key::ZoomOut)));
    }

    #[test]
    fn click_and_type_instant_commands_keep_their_text() {
        assert_eq!(
            classify("click"),
            Some(Reflex::Click {
                right: false,
                count: 1
            })
        );
        assert_eq!(
            classify("Double click."),
            Some(Reflex::Click {
                right: false,
                count: 2
            })
        );
        assert_eq!(
            classify("right-click"),
            Some(Reflex::Click {
                right: true,
                count: 1
            })
        );
        assert_eq!(
            classify("duplo clique"),
            Some(Reflex::Click {
                right: false,
                count: 2
            })
        );
        assert_eq!(
            classify("clique direito"),
            Some(Reflex::Click {
                right: true,
                count: 1
            })
        );
        assert_eq!(
            classify("type \"Hello, world!\""),
            Some(Reflex::Type("Hello, world!".to_string()))
        );
        assert_eq!(
            classify("escreve Bom dia"),
            Some(Reflex::Type("Bom dia".to_string()))
        );
        assert_eq!(
            classify("digita \"Olá, Ana.\""),
            Some(Reflex::Type("Olá, Ana.".to_string()))
        );
        assert_eq!(
            classify("type hello world."),
            Some(Reflex::Type("hello world".to_string()))
        );
        assert_eq!(
            classify("escribe hola"),
            Some(Reflex::Type("hola".to_string()))
        );
        assert_eq!(
            classify("tippe bonjour"),
            Some(Reflex::Type("bonjour".to_string()))
        );
        assert_eq!(
            classify("écris merci"),
            Some(Reflex::Type("merci".to_string()))
        );
        assert_eq!(
            classify("scrivi ciao"),
            Some(Reflex::Type("ciao".to_string()))
        );
        assert_eq!(classify("type a reply to Ana"), None);
        assert_eq!(classify("type the report"), None);
        assert_eq!(classify("type hello and close"), None);
        assert_eq!(classify("type hello, world!"), None);
        assert_eq!(classify("type"), None);
        assert_eq!(classify("click on the Save button"), None);
    }

    #[test]
    fn pure_commands_in_portuguese_and_english_are_recognised() {
        assert_eq!(classify("para"), Some(Reflex::Pause));
        assert_eq!(classify("pausa"), Some(Reflex::Pause));
        assert_eq!(classify("pause"), Some(Reflex::Pause));
        assert_eq!(classify("stop"), Some(Reflex::Stop));
        assert_eq!(classify("continua"), Some(Reflex::Resume));
        assert_eq!(classify("resume"), Some(Reflex::Resume));
        assert_eq!(classify("segue"), Some(Reflex::Resume));
        assert_eq!(classify("limpa"), Some(Reflex::Clear));
        assert_eq!(classify("apaga anotações"), Some(Reflex::Clear));
        assert_eq!(classify("clear"), Some(Reflex::Clear));
        assert_eq!(classify("esquerda"), Some(Reflex::Key(Key::Left)));
        assert_eq!(classify("left"), Some(Reflex::Key(Key::Left)));
        assert_eq!(classify("direita"), Some(Reflex::Key(Key::Right)));
        assert_eq!(classify("right"), Some(Reflex::Key(Key::Right)));
        assert_eq!(classify("cima"), Some(Reflex::Key(Key::Up)));
        assert_eq!(classify("sobe"), Some(Reflex::Key(Key::Up)));
        assert_eq!(classify("baixo"), Some(Reflex::Key(Key::Down)));
        assert_eq!(classify("desce"), Some(Reflex::Key(Key::Down)));
        assert_eq!(classify("apaga"), Some(Reflex::Key(Key::Backspace)));
        assert_eq!(classify("enter"), Some(Reflex::Key(Key::Enter)));
        assert_eq!(classify("esc"), Some(Reflex::Key(Key::Escape)));
        assert_eq!(classify("undo last task"), Some(Reflex::UndoTask));
        assert_eq!(classify("desfaz a última tarefa"), Some(Reflex::UndoTask));
    }

    #[test]
    fn accents_case_and_punctuation_are_ignored() {
        assert_eq!(classify("  PÁRA!  "), Some(Reflex::Pause));
        assert_eq!(classify("Apaga anotações."), Some(Reflex::Clear));
        assert_eq!(classify("ESC?"), Some(Reflex::Key(Key::Escape)));
    }

    #[test]
    fn phrases_with_more_words_are_not_reflexes() {
        assert_eq!(classify("para de meter azul e usa cinzento"), None);
        assert_eq!(classify("clear the background and use grey"), None);
        assert_eq!(classify("apaga tudo"), None);
        assert_eq!(classify("esquerda direita"), None);
        assert_eq!(classify(""), None);
        assert_eq!(classify("   "), None);
    }

    #[test]
    fn every_english_voice_command_is_recognised() {
        assert_eq!(classify("stop"), Some(Reflex::Stop));
        assert_eq!(classify("pause"), Some(Reflex::Pause));
        assert_eq!(classify("halt"), Some(Reflex::Stop));
        assert_eq!(classify("wait"), Some(Reflex::Pause));
        for command in ["continue", "resume", "go on", "keep going"] {
            assert_eq!(classify(command), Some(Reflex::Resume), "{command}");
        }
        for command in ["clear", "clear screen", "clear annotations", "hide"] {
            assert_eq!(classify(command), Some(Reflex::Clear), "{command}");
        }
        assert_eq!(classify("left"), Some(Reflex::Key(Key::Left)));
        assert_eq!(classify("right"), Some(Reflex::Key(Key::Right)));
        assert_eq!(classify("up"), Some(Reflex::Key(Key::Up)));
        assert_eq!(classify("down"), Some(Reflex::Key(Key::Down)));
        assert_eq!(classify("scroll down"), Some(Reflex::Key(Key::PageDown)));
        assert_eq!(classify("scroll up"), Some(Reflex::Key(Key::PageUp)));
        assert_eq!(classify("delete"), Some(Reflex::Key(Key::Delete)));
        assert_eq!(classify("backspace"), Some(Reflex::Key(Key::Backspace)));
        assert_eq!(classify("enter"), Some(Reflex::Key(Key::Enter)));
        assert_eq!(classify("escape"), Some(Reflex::Key(Key::Escape)));
    }

    #[test]
    fn instant_browser_and_navigation_commands_are_recognised() {
        assert_eq!(classify("next tab"), Some(Reflex::Key(Key::NextTab)));
        assert_eq!(classify("próxima aba"), Some(Reflex::Key(Key::NextTab)));
        assert_eq!(classify("previous tab"), Some(Reflex::Key(Key::PrevTab)));
        assert_eq!(classify("aba anterior"), Some(Reflex::Key(Key::PrevTab)));
        assert_eq!(classify("zoom in"), Some(Reflex::Key(Key::ZoomIn)));
        assert_eq!(classify("aumentar zoom"), Some(Reflex::Key(Key::ZoomIn)));
        assert_eq!(classify("zoom out"), Some(Reflex::Key(Key::ZoomOut)));
        assert_eq!(classify("reduzir zoom"), Some(Reflex::Key(Key::ZoomOut)));
        assert_eq!(classify("new tab"), Some(Reflex::Key(Key::NewTab)));
        assert_eq!(classify("nova aba"), Some(Reflex::Key(Key::NewTab)));
        assert_eq!(classify("tab"), Some(Reflex::Key(Key::Tab)));
        assert_eq!(classify("space"), Some(Reflex::Key(Key::Space)));
        assert_eq!(classify("home"), Some(Reflex::Key(Key::Home)));
        assert_eq!(classify("end"), Some(Reflex::Key(Key::End)));
        assert_eq!(classify("return"), Some(Reflex::Key(Key::Enter)));
        assert_eq!(
            classify("scroll down a bit"),
            Some(Reflex::Key(Key::PageDown))
        );
        assert_eq!(classify("desce um pouco"), Some(Reflex::Key(Key::PageDown)));
        assert_eq!(classify("sobe um pouco"), Some(Reflex::Key(Key::PageUp)));
        assert_eq!(classify("next tab and close it"), None);
        assert_eq!(classify("zoom in on the photo and save it"), None);
    }

    #[test]
    fn compound_english_instructions_never_fire_a_reflex() {
        for phrase in [
            "stop using blue, use gray instead and continue",
            "clear the notes and write a summary",
            "keep going and open the file",
            "scroll down and read the next item",
            "wait for the page to load",
        ] {
            assert_eq!(classify(phrase), None, "{phrase}");
        }
    }
}
