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
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reflex {
    Pause,
    Stop,
    Resume,
    Clear,
    ResetMemory,
    UndoTask,
    Key(Key),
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

pub fn classify(text: &str) -> Option<Reflex> {
    match normalise(text).as_str() {
        "para" | "pausa" | "pause" | "wait" => Some(Reflex::Pause),
        "stop" | "halt" => Some(Reflex::Stop),
        "continua" | "segue" | "resume" | "continue" | "go on" | "keep going" => {
            Some(Reflex::Resume)
        }
        "limpa" | "apaga anotacoes" | "clear" | "clear screen" | "clear the screen"
        | "clear annotations" | "clear overlay" | "hide" | "hide annotations" => {
            Some(Reflex::Clear)
        }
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
        "esquerda" | "left" => Some(Reflex::Key(Key::Left)),
        "direita" | "right" => Some(Reflex::Key(Key::Right)),
        "cima" | "sobe" | "up" => Some(Reflex::Key(Key::Up)),
        "baixo" | "desce" | "down" => Some(Reflex::Key(Key::Down)),
        "scroll up" | "page up" => Some(Reflex::Key(Key::PageUp)),
        "scroll down" | "page down" => Some(Reflex::Key(Key::PageDown)),
        "apaga" | "backspace" => Some(Reflex::Key(Key::Backspace)),
        "delete" => Some(Reflex::Key(Key::Delete)),
        "enter" => Some(Reflex::Key(Key::Enter)),
        "esc" | "escape" => Some(Reflex::Key(Key::Escape)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
