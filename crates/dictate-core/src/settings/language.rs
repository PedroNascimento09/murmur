// SPDX-License-Identifier: AGPL-3.0-only
use std::env;

pub fn partner_language(language: &str) -> String {
    if language.eq_ignore_ascii_case("en") {
        "pt".to_string()
    } else {
        "en".to_string()
    }
}

pub fn system_language() -> String {
    #[cfg(windows)]
    {
        extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        let language = unsafe { GetUserDefaultUILanguage() } as u32;
        if let Some(code) = language_code(language & 0x3ff) {
            return code.to_string();
        }
    }
    for name in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = env::var(name) {
            let code = value
                .split(['_', '.', '-', '@'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if code.len() == 2 && code.chars().all(|letter| letter.is_ascii_alphabetic()) {
                return code;
            }
        }
    }
    "en".to_string()
}

#[cfg(windows)]
fn language_code(primary: u32) -> Option<&'static str> {
    Some(match primary {
        0x09 => "en",
        0x07 => "de",
        0x0a => "es",
        0x0c => "fr",
        0x10 => "it",
        0x13 => "nl",
        0x15 => "pl",
        0x16 => "pt",
        0x19 => "ru",
        0x1d => "sv",
        _ => return None,
    })
}
