// SPDX-License-Identifier: AGPL-3.0-only
pub fn compose(text: &str, trailing_space: bool, submit: bool) -> (String, bool) {
    let trimmed = text.trim_end();
    if trimmed.is_empty() {
        return (text.to_string(), false);
    }
    if submit {
        return (trimmed.to_string(), true);
    }
    if trailing_space {
        return (format!("{trimmed} "), false);
    }
    (text.to_string(), false)
}

#[cfg(test)]
mod tests {
    use super::compose;

    #[test]
    fn nothing_is_added_by_default() {
        assert_eq!(
            compose("Send the invoice.", false, false),
            ("Send the invoice.".to_string(), false)
        );
    }

    #[test]
    fn a_trailing_space_keeps_the_next_sentence_apart() {
        assert_eq!(
            compose("Send the invoice.", true, false),
            ("Send the invoice. ".to_string(), false)
        );
    }

    #[test]
    fn a_second_space_is_not_added() {
        assert_eq!(
            compose("Send the invoice.  ", true, false),
            ("Send the invoice. ".to_string(), false)
        );
    }

    #[test]
    fn sending_wins_over_the_space() {
        assert_eq!(
            compose("Send the invoice. ", false, true),
            ("Send the invoice.".to_string(), true)
        );
    }

    #[test]
    fn an_empty_dictation_neither_gains_a_space_nor_sends() {
        assert_eq!(compose("", true, true), (String::new(), false));
        assert_eq!(compose("   ", true, true), ("   ".to_string(), false));
    }
}
