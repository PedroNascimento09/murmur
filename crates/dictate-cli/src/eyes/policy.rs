// SPDX-License-Identifier: AGPL-3.0-only
use std::time::{Duration, Instant};

use super::{UiaEvent, UiaKind};

pub(crate) const OFFER_TTL: Duration = Duration::from_secs(20);
const OFFER_COOLDOWN: Duration = Duration::from_secs(60);
const SILENCE_WINDOW: Duration = Duration::from_secs(300);
const USER_IDLE_MS: u64 = 1500;
const TITLE_CHARS: usize = 80;

const ERROR_WORDS: &[&str] = &[
    "error",
    "erro",
    "failed",
    "failure",
    "falhou",
    "falha",
    "problem",
    "problema",
    "warning",
    "aviso",
    "cannot",
    "unable",
    "denied",
    "negado",
    "exception",
    "crash",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OfferReason {
    ErrorDialog,
    RepeatedDialog,
}

impl OfferReason {
    pub(crate) fn name(self) -> &'static str {
        match self {
            OfferReason::ErrorDialog => "error_dialog",
            OfferReason::RepeatedDialog => "repeated_dialog",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Offer {
    pub(crate) reason: OfferReason,
    pub(crate) window: usize,
    pub(crate) message: String,
}

pub(crate) struct Policy {
    seen: Vec<(String, Instant)>,
    offered: Vec<(String, Instant)>,
    last_offer: Option<Instant>,
    quiet_until: Option<Instant>,
}

impl Policy {
    pub(crate) fn new() -> Self {
        Self {
            seen: Vec::new(),
            offered: Vec::new(),
            last_offer: None,
            quiet_until: None,
        }
    }

    pub(crate) fn silence_for(&mut self, period: Duration) {
        self.quiet_until = Some(Instant::now() + period);
    }

    pub(crate) fn observe(
        &mut self,
        event: &UiaEvent,
        now: Instant,
        busy: bool,
        allowed: bool,
        idle_ms: u64,
    ) -> Option<Offer> {
        if busy || !allowed || idle_ms < USER_IDLE_MS {
            return None;
        }
        if self.quiet_until.is_some_and(|until| now < until) {
            return None;
        }
        if self
            .last_offer
            .is_some_and(|last| now < last + OFFER_COOLDOWN)
        {
            return None;
        }
        if !matches!(event.kind, UiaKind::WindowOpened | UiaKind::Notification) {
            return None;
        }
        let title: String = event
            .name
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(TITLE_CHARS)
            .collect();
        if title.is_empty() {
            return None;
        }
        let key = title.to_lowercase();
        self.seen.retain(|(_, at)| now < *at + SILENCE_WINDOW);
        self.offered.retain(|(_, at)| now < *at + SILENCE_WINDOW);
        let previous = self.seen.iter().filter(|(name, _)| *name == key).count();
        self.seen.push((key.clone(), now));
        let repeated = previous >= 1;
        let error = is_error(&event.name) || is_error(&event.detail);
        if !error && !repeated {
            return None;
        }
        if self.offered.iter().any(|(name, _)| *name == key) {
            return None;
        }
        let reason = if error {
            OfferReason::ErrorDialog
        } else {
            OfferReason::RepeatedDialog
        };
        let message = match reason {
            OfferReason::ErrorDialog => {
                format!("A window called \"{title}\" shows an error. Ask Murmur to read it.")
            }
            OfferReason::RepeatedDialog => {
                format!("The window \"{title}\" opened again. Ask Murmur what it wants.")
            }
        };
        self.last_offer = Some(now);
        self.offered.push((key, now));
        Some(Offer {
            reason,
            window: event.window,
            message,
        })
    }
}

fn is_error(text: &str) -> bool {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .any(|token| {
            let token = token.to_lowercase();
            ERROR_WORDS.iter().any(|word| token.starts_with(word))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(name: &str, window: usize) -> UiaEvent {
        UiaEvent {
            kind: UiaKind::WindowOpened,
            window,
            name: name.to_string(),
            detail: String::new(),
        }
    }

    fn context() -> (Instant, bool, bool, u64) {
        (Instant::now(), false, true, 5000)
    }

    #[test]
    fn an_error_window_offers_help_once() {
        let mut policy = Policy::new();
        let (now, busy, allowed, idle) = context();
        let offer = policy
            .observe(&opened("Export failed", 10), now, busy, allowed, idle)
            .expect("an offer");
        assert_eq!(offer.reason, OfferReason::ErrorDialog);
        assert_eq!(offer.window, 10);
        assert!(offer.message.contains("Export failed"));
        assert!(policy
            .observe(&opened("Export failed", 10), now, busy, allowed, idle)
            .is_none());
    }

    #[test]
    fn a_plain_window_is_ignored_until_it_opens_twice() {
        let mut policy = Policy::new();
        let now = Instant::now();
        assert!(policy
            .observe(&opened("Settings", 20), now, false, true, 5000)
            .is_none());
        let offer = policy
            .observe(
                &opened("Settings", 21),
                now + Duration::from_secs(5),
                false,
                true,
                5000,
            )
            .expect("the second opens an offer");
        assert_eq!(offer.reason, OfferReason::RepeatedDialog);
        assert_eq!(offer.window, 21);
    }

    #[test]
    fn silence_rules_block_offers() {
        let mut policy = Policy::new();
        let now = Instant::now();
        assert!(policy
            .observe(&opened("Error", 1), now, true, true, 5000)
            .is_none());
        assert!(policy
            .observe(&opened("Error", 1), now, false, false, 5000)
            .is_none());
        assert!(policy
            .observe(&opened("Error", 1), now, false, true, 200)
            .is_none());
        policy.silence_for(Duration::from_secs(30));
        assert!(policy
            .observe(&opened("Error", 1), now, false, true, 5000)
            .is_none());
    }

    #[test]
    fn offers_wait_a_minute_and_titles_do_not_repeat() {
        let mut policy = Policy::new();
        let now = Instant::now();
        let first = opened("Update error", 1);
        assert!(policy.observe(&first, now, false, true, 5000).is_some());
        assert!(policy
            .observe(
                &opened("Something failed", 2),
                now + Duration::from_secs(30),
                false,
                true,
                5000
            )
            .is_none());
        assert!(policy
            .observe(
                &opened("Update error", 1),
                now + Duration::from_secs(70),
                false,
                true,
                5000
            )
            .is_none());
        assert!(policy
            .observe(
                &opened("Something failed", 2),
                now + Duration::from_secs(70),
                false,
                true,
                5000
            )
            .is_some());
    }

    #[test]
    fn error_words_are_matched_in_portuguese_and_english() {
        assert!(is_error("Falhou a ligacao"));
        assert!(is_error("Não foi possível: erro"));
        assert!(is_error("Failed to save"));
        assert!(!is_error("Bloco de notas"));
        assert!(!is_error("Ferramentas"));
    }
}
