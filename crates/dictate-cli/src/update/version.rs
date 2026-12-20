// SPDX-License-Identifier: AGPL-3.0-only

use std::cmp::Ordering;

use super::*;
pub fn is_newer(current: &str, candidate: &str) -> bool {
    compare(current, candidate) == Ordering::Less
}
/// Whether this install still owes the person the notes of the release it is
/// running: the feed's newest release is the one on disk, it says something,
/// and this version was not already dismissed.
pub fn whats_new(running: &str, latest: &Latest, seen: &str) -> bool {
    latest.version == running && !latest.notes.trim().is_empty() && seen != running
}
pub(crate) struct Version<'a> {
    numbers: Vec<u32>,
    prerelease: Option<&'a str>,
}
impl<'a> Version<'a> {
    fn parse(text: &'a str) -> Self {
        let text = text.trim().trim_start_matches('v');
        let (numbers, prerelease) = match text.split_once('-') {
            Some((numbers, prerelease)) => (numbers, Some(prerelease)),
            None => (text, None),
        };
        let mut numbers: Vec<u32> = numbers
            .split(['.', '+'])
            .filter_map(|part| part.parse::<u32>().ok())
            .collect();
        while numbers.len() < 3 {
            numbers.push(0);
        }
        Self {
            numbers,
            prerelease,
        }
    }
}
pub(crate) fn compare(left: &str, right: &str) -> Ordering {
    let left = Version::parse(left);
    let right = Version::parse(right);
    for index in 0..left.numbers.len().max(right.numbers.len()) {
        let a = *left.numbers.get(index).unwrap_or(&0);
        let b = *right.numbers.get(index).unwrap_or(&0);
        if a != b {
            return a.cmp(&b);
        }
    }
    match (left.prerelease, right.prerelease) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => compare_prerelease(a, b),
    }
}
pub(crate) fn compare_prerelease(left: &str, right: &str) -> Ordering {
    let mut left = left.split('.');
    let mut right = right.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(a), Some(b)) => {
                let order = match (a.parse::<u32>(), b.parse::<u32>()) {
                    (Ok(a), Ok(b)) => a.cmp(&b),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => a.cmp(b),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}
