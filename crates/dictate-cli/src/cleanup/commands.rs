// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

const ORDINALS_EN: [&str; 5] = ["first", "second", "third", "fourth", "fifth"];
const ORDINALS_PT: [&str; 5] = ["primeiro", "segundo", "terceiro", "quarto", "quinto"];

pub(crate) fn auto_list(text: &str, language: &str) -> Option<String> {
    let base = language.split(['-', '_']).next().unwrap_or("");
    let markers: &[&str] = match base {
        "pt" => &ORDINALS_PT,
        "en" => &ORDINALS_EN,
        _ => return None,
    };
    let trimmed = text.trim();
    let ranges = words(trimmed);
    let mut starts: Vec<(usize, usize)> = Vec::new();
    for (start, end) in ranges {
        if starts.len() >= markers.len() {
            break;
        }
        if trimmed[start..end].to_lowercase() != markers[starts.len()] {
            continue;
        }
        let after = trimmed[end..].trim_start();
        if !after.starts_with(',') {
            continue;
        }
        starts.push((start, trimmed.len() - after.len() + 1));
    }
    if starts.len() < 2 || starts[0].0 != 0 {
        return None;
    }
    let items: Vec<String> = starts
        .iter()
        .enumerate()
        .map(|(index, (_, from))| {
            let to = starts
                .get(index + 1)
                .map(|next| next.0)
                .unwrap_or(trimmed.len());
            trimmed[*from..to]
                .trim()
                .trim_end_matches([',', '.', ';'])
                .trim()
                .to_string()
        })
        .filter(|item| !item.is_empty())
        .map(|item| upper_first(&item))
        .collect();
    if items.len() < 2 {
        return None;
    }
    Some(
        items
            .iter()
            .enumerate()
            .map(|(index, item)| format!("{}. {item}", index + 1))
            .collect::<Vec<String>>()
            .join("\n"),
    )
}

fn upper_first(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spoken_enumeration_becomes_a_numbered_list() {
        assert_eq!(
            auto_list("first, buy milk, second, eggs", "en").unwrap(),
            "1. Buy milk\n2. Eggs"
        );
        assert_eq!(
            auto_list("primeiro, comprar leite, segundo, ovos", "pt").unwrap(),
            "1. Comprar leite\n2. Ovos"
        );
    }

    #[test]
    fn an_ordinal_that_is_not_a_list_stays_a_sentence() {
        assert!(auto_list("the second time was better", "en").is_none());
        assert!(auto_list("first, buy milk", "en").is_none());
        assert!(auto_list("first, buy milk, second, eggs", "fr").is_none());
    }
}
