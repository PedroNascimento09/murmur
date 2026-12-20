// SPDX-License-Identifier: AGPL-3.0-only
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const MAX_TOKEN_FAILURES: u32 = 8;
const TOKEN_WINDOW_SECS: u64 = 60;

fn token_failures() -> &'static Mutex<(u32, Instant)> {
    static FAILURES: OnceLock<Mutex<(u32, Instant)>> = OnceLock::new();
    FAILURES.get_or_init(|| Mutex::new((0, Instant::now())))
}

pub(crate) fn token_attempt_allowed() -> bool {
    let mut state = token_failures()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if state.1.elapsed().as_secs() >= TOKEN_WINDOW_SECS {
        *state = (0, Instant::now());
    }
    state.0 < MAX_TOKEN_FAILURES
}

pub(crate) fn record_token_failure() {
    let mut state = token_failures()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if state.1.elapsed().as_secs() >= TOKEN_WINDOW_SECS {
        *state = (0, Instant::now());
    }
    state.0 = state.0.saturating_add(1);
}

pub(crate) fn clear_token_failures() {
    let mut state = token_failures()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    *state = (0, Instant::now());
}

pub fn new_token() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    getrandom(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn getrandom(bytes: &mut [u8]) -> Result<(), String> {
    #[cfg(windows)]
    {
        #[link(name = "bcrypt")]
        extern "system" {
            fn BCryptGenRandom(
                algorithm: *mut core::ffi::c_void,
                buffer: *mut u8,
                length: u32,
                flags: u32,
            ) -> i32;
        }
        let status = unsafe {
            BCryptGenRandom(
                core::ptr::null_mut(),
                bytes.as_mut_ptr(),
                bytes.len() as u32,
                0x0000_0002,
            )
        };
        if status == 0 {
            return Ok(());
        }
        Err("cannot generate a secure token".to_string())
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        let mut file = std::fs::File::open("/dev/urandom")
            .map_err(|_| "cannot generate a secure token".to_string())?;
        file.read_exact(bytes)
            .map_err(|_| "cannot generate a secure token".to_string())
    }
}

pub(crate) fn credential(headers: &[(String, String)]) -> Option<String> {
    headers
        .iter()
        .find_map(|(name, value)| match name.as_str() {
            "authorization" => value
                .strip_prefix("Bearer ")
                .map(|candidate| candidate.trim().to_string()),
            "x-dictate-token" => Some(value.clone()),
            _ => None,
        })
}

pub(crate) fn authorised(headers: &[(String, String)], token: &str) -> bool {
    let Some(value) = credential(headers) else {
        return false;
    };
    constant_time_eq(&value, token)
}

pub(crate) fn constant_time_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_without_short_circuiting_on_length() {
        assert!(!constant_time_eq("abc", "ab"));
        assert!(constant_time_eq("abc", "abc"));
    }

    #[test]
    fn a_fresh_token_is_long_and_hex() {
        let token = new_token().unwrap();
        assert_eq!(token.len(), 48);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
