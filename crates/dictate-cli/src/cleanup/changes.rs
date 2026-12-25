// SPDX-License-Identifier: AGPL-3.0-only
#[cfg(test)]
use super::clean_more;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub rule: &'static str,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cleaned {
    pub text: String,
    pub changes: Vec<Change>,
}

pub(crate) const SHORT: &[&str] = &[
    "a", "an", "and", "at", "but", "for", "he", "i", "in", "it", "my", "of", "on", "or", "she",
    "the", "they", "to", "we", "with", "you",
];

impl Change {
    pub(crate) fn new(rule: &'static str, before: &str, after: &str) -> Self {
        Self {
            rule,
            before: before.to_string(),
            after: after.to_string(),
        }
    }
}

#[cfg(test)]
pub fn clean(text: &str, language: &str) -> Cleaned {
    clean_more(text, language, "auto", &[])
}
