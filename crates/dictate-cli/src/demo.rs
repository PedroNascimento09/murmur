// SPDX-License-Identifier: AGPL-3.0-only

pub fn samples() -> Vec<(&'static str, String)> {
    [
        "next tab",
        "zoom in",
        "próxima aba",
        "desce um pouco",
        "stop",
    ]
    .iter()
    .map(|phrase| {
        let name = match crate::reflex::classify(phrase) {
            Some(crate::reflex::Reflex::Key(key)) => format!("key:{}", key.name()),
            Some(crate::reflex::Reflex::Pause) => "pause".to_string(),
            Some(crate::reflex::Reflex::Stop) => "stop".to_string(),
            Some(crate::reflex::Reflex::Click { right, count }) => match (right, count) {
                (true, _) => "click:right".to_string(),
                (false, 2) => "click:double".to_string(),
                _ => "click".to_string(),
            },
            Some(crate::reflex::Reflex::Type(text)) => format!("type:{text}"),
            Some(_) => "command".to_string(),
            None => "none".to_string(),
        };
        (*phrase, name)
    })
    .collect()
}

pub fn run() -> String {
    let mut out = String::from("Murmur demo - no model, no key and no network needed.\n\n");
    out.push_str("1. Instant voice commands (no model call):\n");
    for (phrase, name) in samples() {
        out.push_str(&format!("   \"{phrase}\" -> {name}\n"));
    }
    out.push_str("\n2. Open Notepad and type a demo line:\n");
    match crate::desktop::prepare_open(Some("notepad"), None, None) {
        Ok(prepared) => match crate::desktop::perform(&prepared) {
            Ok(outcome) => match outcome.window {
                Some(window) => {
                    let text =
                        "Hello from the Murmur demo. This text was typed with no model and no key.";
                    match crate::screen::type_text(window, text) {
                        Ok(done) => out.push_str(&format!("   {done}\n")),
                        Err(error) => out.push_str(&format!(
                            "   Notepad is open, but the demo line was not typed: {error}\n"
                        )),
                    }
                }
                None => {
                    out.push_str("   Notepad opened. Bring it to the front to see the demo line.\n")
                }
            },
            Err(error) => out.push_str(&format!("   Notepad did not open: {error}\n")),
        },
        Err(error) => out.push_str(&format!("   Notepad is not available: {error}\n")),
    }
    out.push_str("\n3. Next steps:\n   murmur doctor   check this computer and name each fix\n   murmur app      open the Murmur window\n   murmur mcp      let other agents on this computer use Murmur\n");
    out
}

pub(crate) fn command() -> Result<(), String> {
    print!("{}", run());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::samples;

    #[test]
    fn demo_samples_are_real_instant_commands() {
        let found: Vec<_> = samples();
        assert!(found
            .iter()
            .any(|(phrase, name)| *phrase == "next tab" && name == "key:next tab"));
        assert!(found
            .iter()
            .any(|(phrase, name)| *phrase == "zoom in" && name == "key:zoom in"));
        assert!(found
            .iter()
            .any(|(phrase, name)| *phrase == "stop" && name == "stop"));
        assert!(found.iter().all(|(_, name)| name != "none"));
    }
}
