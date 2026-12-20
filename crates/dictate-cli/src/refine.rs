// SPDX-License-Identifier: AGPL-3.0-only
const RUN: usize = 6;
const MARKS: &str = ".,!?;:\"'()[]{}—–-…";

pub fn text(input: &str) -> String {
    let words = collapse_words(input);
    collapse_blocks(&words).trim().to_string()
}

fn bare(word: &str) -> &str {
    word.trim_matches(|mark: char| MARKS.contains(mark))
}

fn collapse_words(input: &str) -> String {
    let parts: Vec<&str> = input.split_whitespace().collect();
    if parts.len() < RUN {
        return input.to_string();
    }
    let mut out: Vec<&str> = Vec::with_capacity(parts.len());
    let mut run = 1usize;
    for (index, word) in parts.iter().enumerate() {
        if index > 0 {
            let same = bare(parts[index - 1]).to_lowercase() == bare(word).to_lowercase();
            run = if same { run + 1 } else { 1 };
        }
        if run == 1 {
            out.push(word);
        }
    }
    if out.len() == parts.len() {
        input.to_string()
    } else {
        out.join(" ")
    }
}

fn collapse_blocks(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut at = 0usize;
    while at < chars.len() {
        let room = (chars.len() - at) / RUN;
        let mut taken = false;
        if room >= 2 {
            for len in (2..=room.min(60)).rev() {
                let block = &chars[at..at + len];
                if block.iter().all(|one| one.is_whitespace()) {
                    continue;
                }
                let mut count = 1usize;
                while at + len * (count + 1) <= chars.len()
                    && chars[at + len * count..at + len * (count + 1)] == *block
                {
                    count += 1;
                }
                if count >= RUN {
                    out.extend(block.iter());
                    at += len * count;
                    taken = true;
                    break;
                }
            }
        }
        if !taken {
            out.push(chars[at]);
            at += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::text;

    #[test]
    fn a_repeated_word_becomes_one() {
        assert_eq!(
            text("the the the the the the the meeting starts"),
            "the meeting starts"
        );
    }

    #[test]
    fn a_short_repeat_is_left_alone() {
        assert_eq!(text("that that is fine"), "that that is fine");
        assert_eq!(text("no no no"), "no no no");
    }

    #[test]
    fn punctuation_does_not_hide_a_repeat() {
        assert_eq!(text("Sim, sim, sim, sim, sim, sim, sim."), "Sim,");
    }

    #[test]
    fn a_character_loop_becomes_one_copy() {
        assert_eq!(text("okokokokokok"), "ok");
        assert_eq!(text("lalalalalalalalala"), "la");
    }

    #[test]
    fn a_normal_sentence_is_untouched() {
        let line = "Send the invoice to the client before noon, and copy Ana.";
        assert_eq!(text(line), line);
    }

    #[test]
    fn empty_text_stays_empty() {
        assert_eq!(text("   "), "");
    }
}
