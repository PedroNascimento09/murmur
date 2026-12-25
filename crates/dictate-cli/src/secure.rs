// SPDX-License-Identifier: AGPL-3.0-only
use std::time::Duration;

const CACHE_FOR: Duration = Duration::from_millis(500);
const MARK: &str = "[redacted]";
const TYPED_MARKER: &str = "The field now reads: \"";

fn sensitive_key(key: &str) -> bool {
    let key = key
        .trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_' && ch != '-')
        .to_ascii_lowercase();
    matches!(
        key.as_str(),
        "key"
            | "api_key"
            | "apikey"
            | "api-key"
            | "token"
            | "access_token"
            | "refresh_token"
            | "secret"
            | "client_secret"
            | "password"
            | "passwd"
            | "pwd"
            | "sig"
            | "signature"
            | "authorization"
            | "x-api-key"
            | "x-goog-api-key"
            | "accountkey"
    )
}

fn secret_prefix(core: &str) -> bool {
    let lower = core.to_ascii_lowercase();
    lower.starts_with("sk-")
        || lower.starts_with("xoxb-")
        || lower.starts_with("xoxp-")
        || lower.starts_with("xoxa-")
        || lower.starts_with("xoxr-")
        || lower.starts_with("ghp_")
        || lower.starts_with("gho_")
        || lower.starts_with("github_pat_")
        || lower.starts_with("vck_")
        || core.starts_with("AIza")
        || core.starts_with("AKIA")
        || (core.starts_with("eyJ") && core.matches('.').count() == 2 && core.len() >= 20)
}

fn core_bounds(token: &str) -> Option<(usize, usize)> {
    let start = token
        .char_indices()
        .find(|(_, ch)| ch.is_alphanumeric())
        .map(|(index, _)| index)?;
    let end = token
        .char_indices()
        .rev()
        .find(|(_, ch)| ch.is_alphanumeric() || matches!(ch, '=' | '%' | '/' | '*' | '_' | '-'))
        .map(|(index, ch)| index + ch.len_utf8())?;
    (start < end).then_some((start, end))
}

fn scrub_query(query: &str) -> String {
    let mut out = String::new();
    for (index, part) in query.split('&').enumerate() {
        if index > 0 {
            out.push('&');
        }
        if let Some((name, value)) = part.split_once('=') {
            if sensitive_key(name) && !value.is_empty() {
                out.push_str(name);
                out.push('=');
                out.push_str(MARK);
                continue;
            }
        }
        out.push_str(part);
    }
    out
}

fn scrub_pairs(core: &str) -> String {
    if let Some(at) = core.find('?') {
        let (base, rest) = (&core[..at], &core[at + 1..]);
        let (query, fragment) = rest
            .split_once('#')
            .map(|(query, fragment)| (query, Some(fragment)))
            .unwrap_or((rest, None));
        let mut out = format!("{base}?{}", scrub_query(query));
        if let Some(fragment) = fragment {
            out.push('#');
            out.push_str(fragment);
        }
        return out;
    }
    if let Some((name, value)) = core.split_once('=') {
        if sensitive_key(name) && !value.is_empty() && value != MARK {
            return format!("{name}={MARK}");
        }
        return core.to_string();
    }
    if let Some((name, value)) = core.split_once(':') {
        if !value.starts_with("//") && sensitive_key(name) && !value.is_empty() && value != MARK {
            return format!("{name}:{MARK}");
        }
    }
    core.to_string()
}

fn previous_secret(previous: &str) -> bool {
    let trimmed = previous.trim_matches(|ch: char| matches!(ch, '"' | '\'' | ',' | ';'));
    if matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "bearer" | "basic" | "authorization"
    ) {
        return true;
    }
    if let Some(key) = trimmed
        .strip_suffix(':')
        .or_else(|| trimmed.strip_suffix('='))
    {
        let key = key.trim_start_matches(|ch: char| !ch.is_ascii_alphanumeric());
        return sensitive_key(key);
    }
    false
}

fn scrub_token(token: &str, previous: &str) -> String {
    let Some((start, end)) = core_bounds(token) else {
        return token.to_string();
    };
    let prefix = &token[..start];
    let core = &token[start..end];
    let suffix = &token[end..];
    if matches!(core.to_ascii_lowercase().as_str(), "bearer" | "basic") {
        return token.to_string();
    }
    if previous_secret(previous) || secret_prefix(core) {
        return format!("{prefix}{MARK}{suffix}");
    }
    if let Some(sep) = core.find("://") {
        let rest = &core[sep + 3..];
        let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..host_end];
        if let Some(at) = authority.rfind('@') {
            if at > 0 && authority[..at].contains(':') && !authority[..at].contains(MARK) {
                return format!(
                    "{prefix}{}://{MARK}@{}{suffix}",
                    &core[..sep],
                    &rest[at + 1..]
                );
            }
        }
    }
    if core.contains('=') || core.contains(':') {
        let cleaned = scrub_pairs(core);
        if cleaned != core {
            return format!("{prefix}{cleaned}{suffix}");
        }
    }
    token.to_string()
}

/// Replaces API keys, tokens, authorization headers and URL credentials with
/// `[redacted]`, so a log or an error message never carries a secret.
pub fn redact(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(text.len());
    let mut previous = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        let Some(first) = rest.chars().next() else {
            break;
        };
        let boundary = rest
            .char_indices()
            .skip(1)
            .find(|(_, ch)| ch.is_whitespace() != first.is_whitespace())
            .map(|(index, _)| index)
            .unwrap_or(rest.len());
        let (chunk, tail) = rest.split_at(boundary);
        rest = tail;
        if first.is_whitespace() {
            out.push_str(chunk);
        } else {
            out.push_str(&scrub_token(chunk, &previous));
            previous = chunk.to_string();
        }
    }
    out
}

const SEALED_PREFIX: &str = "dpapi:";

#[cfg(windows)]
fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
    };
    let size = u32::try_from(data.len()).ok()?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: size,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let done = unsafe {
        if protect {
            CryptProtectData(
                &raw const input,
                windows_core::PCWSTR::null(),
                None,
                None,
                None,
                0,
                &mut output,
            )
        } else {
            CryptUnprotectData(&raw const input, None, None, None, None, 0, &mut output)
        }
    };
    if done.is_err() || output.pbData.is_null() {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let sealed = bytes.to_vec();
    unsafe {
        let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
    }
    Some(sealed)
}

/// Seals one history line for the current Windows account with DPAPI. Falls
/// back to plain text where DPAPI is not available.
pub fn seal(text: &str) -> String {
    #[cfg(windows)]
    {
        use base64::Engine;
        if let Some(bytes) = dpapi(text.as_bytes(), true) {
            return format!(
                "{SEALED_PREFIX}{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            );
        }
    }
    text.to_string()
}

/// Reads a sealed history line. Lines without the prefix are returned as they
/// are, so history written before sealing still opens.
pub fn unseal(line: &str) -> Option<String> {
    let Some(encoded) = line.strip_prefix(SEALED_PREFIX) else {
        return Some(line.to_string());
    };
    #[cfg(windows)]
    {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .ok()?;
        let plain = dpapi(&bytes, false)?;
        String::from_utf8(plain).ok()
    }
    #[cfg(not(windows))]
    {
        let _ = encoded;
        None
    }
}

/// True when the text carries something that looks like a password, key or
/// token. Murmur asks before it types this text into an app or opens it in a
/// web address.
pub fn secret_like(text: &str) -> bool {
    text.contains("PRIVATE KEY-----") || redact(text) != text
}

/// Redaction for logs: secrets and the value a typed field was read back with
/// are replaced, so text typed by the agent never lands on disk.
pub fn redact_log(text: &str) -> String {
    let clean = redact(text);
    match clean.find(TYPED_MARKER) {
        Some(at) => format!("{}The field now reads: [typed text]", &clean[..at]),
        None => clean,
    }
}

pub fn focused_is_password() -> bool {
    #[cfg(windows)]
    {
        win::cached()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{redact, redact_log, seal, secret_like, unseal};

    #[test]
    #[cfg(windows)]
    fn sealed_history_lines_open_again_and_hide_their_text() {
        let sealed = seal("{\"text\":\"segredo\"}");
        assert!(sealed.starts_with("dpapi:"));
        assert!(!sealed.contains("segredo"));
        assert_eq!(unseal(&sealed).as_deref(), Some("{\"text\":\"segredo\"}"));
    }

    #[test]
    fn plain_lines_and_damaged_sealed_lines_are_handled() {
        assert_eq!(
            unseal("{\"text\":\"olá\"}").as_deref(),
            Some("{\"text\":\"olá\"}")
        );
        assert_eq!(unseal("dpapi:not-base64!"), None);
        assert_eq!(unseal("dpapi:"), None);
    }

    #[test]
    fn secret_like_finds_keys_tokens_and_private_keys() {
        assert!(secret_like("sk-proj-abc123456789"));
        assert!(secret_like("ghp_abcdefghijklmnopqrstuvwxyz0123456789"));
        assert!(secret_like("password: hunter2"));
        assert!(secret_like("https://example.com/callback?token=abc123&x=1"));
        assert!(secret_like("-----BEGIN PRIVATE KEY-----\nabc"));
    }

    #[test]
    fn secret_like_leaves_ordinary_text_alone() {
        assert!(!secret_like("Hello Anna, see you at five."));
        assert!(!secret_like("https://github.com/PedroNascimento09/murmur"));
        assert!(!secret_like(""));
    }

    #[test]
    fn keys_tokens_and_auth_headers_are_redacted() {
        assert_eq!(
            redact("Authorization: Bearer abc123def456"),
            "Authorization: Bearer [redacted]"
        );
        assert_eq!(redact("key sk-abcdefgh12345678"), "key [redacted]");
        assert!(redact("token AIzaSyABCDEFGHIJKLMNOPQRSTUVWXYZ123").contains("[redacted]"));
        assert_eq!(
            redact("https://api.example.com/x?api_key=secretvalue&page=2"),
            "https://api.example.com/x?api_key=[redacted]&page=2"
        );
        assert_eq!(
            redact("https://user:hunter2@example.com/a"),
            "https://[redacted]@example.com/a"
        );
        assert_eq!(redact("password=hunter2, ok"), "password=[redacted], ok");
        assert!(redact("xoxb-1234567890-abcdef").contains("[redacted]"));
        assert!(redact("ghp_abcdefghijklmnopqrstuvwxyz123456").contains("[redacted]"));
    }

    #[test]
    fn ordinary_words_and_errors_stay_readable() {
        assert_eq!(
            redact("the server answered 401: invalid key"),
            "the server answered 401: invalid key"
        );
        assert_eq!(
            redact("opened https://example.com/docs"),
            "opened https://example.com/docs"
        );
        assert_eq!(redact("the writer stopped."), "the writer stopped.");
        assert_eq!(redact(""), "");
    }

    #[test]
    fn typed_field_values_never_reach_a_log() {
        let done = "Typed the text. The field now reads: \"my private message\" Focused the field.";
        let clean = redact_log(done);
        assert_eq!(clean, "Typed the text. The field now reads: [typed text]");
        assert!(!clean.contains("private"));
        assert_eq!(
            redact_log("Typed the text into Notepad."),
            "Typed the text into Notepad."
        );
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::sync::Mutex;
    use std::time::Instant;

    use super::CACHE_FOR;

    const S_OK: i32 = 0;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    const UIA_IS_PASSWORD: u32 = 7600;
    const VT_BOOL: u16 = 11;
    const ES_PASSWORD: u32 = 0x0020;
    const GWL_STYLE: i32 = -16;

    const CLSID_CUIAUTOMATION: Guid = Guid {
        data1: 0xFF48_DBA4,
        data2: 0x60EF,
        data3: 0x4201,
        data4: [0xAA, 0x87, 0x54, 0x10, 0x3E, 0xEF, 0x59, 0x4E],
    };

    const IID_IUIAUTOMATION: Guid = Guid {
        data1: 0x30CB_E57D,
        data2: 0xD9D0,
        data3: 0x452A,
        data4: [0xAB, 0x13, 0x7A, 0xC5, 0xAC, 0x48, 0x25, 0xEE],
    };

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct Variant {
        kind: u16,
        reserved: u16,
        reserved2: u16,
        reserved3: u16,
        data: [u64; 2],
    }

    impl Variant {
        fn empty() -> Self {
            Self {
                kind: 0,
                reserved: 0,
                reserved2: 0,
                reserved3: 0,
                data: [0; 2],
            }
        }

        fn is_true(&self) -> bool {
            self.kind == VT_BOOL && (self.data[0] as i64 as i32) != 0
        }
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            class: *const Guid,
            outer: *mut c_void,
            context: u32,
            interface: *const Guid,
            pointer: *mut *mut c_void,
        ) -> i32;
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct ThreadInfo {
        size: u32,
        flags: u32,
        active: *mut c_void,
        focus: *mut c_void,
        capture: *mut c_void,
        menu_owner: *mut c_void,
        move_size: *mut c_void,
        caret: *mut c_void,
        caret_rect: Rect,
    }

    impl ThreadInfo {
        fn empty() -> Self {
            Self {
                size: std::mem::size_of::<Self>() as u32,
                flags: 0,
                active: std::ptr::null_mut(),
                focus: std::ptr::null_mut(),
                capture: std::ptr::null_mut(),
                menu_owner: std::ptr::null_mut(),
                move_size: std::ptr::null_mut(),
                caret: std::ptr::null_mut(),
                caret_rect: Rect {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
            }
        }
    }

    #[repr(C)]
    struct LastInputInfo {
        size: u32,
        time: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn GetGUIThreadInfo(thread: u32, info: *mut ThreadInfo) -> i32;
        fn GetWindowLongW(window: *mut c_void, index: i32) -> i32;
        fn GetLastInputInfo(info: *mut LastInputInfo) -> i32;
    }

    fn focus_handle() -> usize {
        unsafe {
            let mut info = ThreadInfo::empty();
            if GetGUIThreadInfo(0, &mut info) == 0 {
                0
            } else {
                info.focus as usize
            }
        }
    }

    fn input_tick() -> u32 {
        let mut info = LastInputInfo {
            size: std::mem::size_of::<LastInputInfo>() as u32,
            time: 0,
        };
        if unsafe { GetLastInputInfo(&mut info) } != 0 {
            info.time
        } else {
            0
        }
    }

    fn release(object: *mut c_void) {
        if object.is_null() {
            return;
        }
        unsafe {
            let table = *(object as *const *const usize);
            let release: extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*table.add(2));
            release(object);
        }
    }

    fn focused_element(automation: *mut c_void) -> Option<*mut c_void> {
        unsafe {
            let table = *(automation as *const *const usize);
            let focused: extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
                std::mem::transmute(*table.add(8));
            let mut element: *mut c_void = std::ptr::null_mut();
            if focused(automation, &mut element) != S_OK || element.is_null() {
                return None;
            }
            Some(element)
        }
    }

    fn password(element: *mut c_void) -> bool {
        unsafe {
            let table = *(element as *const *const usize);
            let current: extern "system" fn(*mut c_void, u32, *mut Variant) -> i32 =
                std::mem::transmute(*table.add(10));
            let mut value = Variant::empty();
            current(element, UIA_IS_PASSWORD, &mut value) == S_OK && value.is_true()
        }
    }

    fn style_password() -> bool {
        unsafe {
            let mut info = ThreadInfo::empty();
            if GetGUIThreadInfo(0, &mut info) == 0 || info.focus.is_null() {
                return false;
            }
            let style = GetWindowLongW(info.focus, GWL_STYLE) as u32;
            style & ES_PASSWORD != 0
        }
    }

    fn read() -> bool {
        unsafe {
            let started = CoInitializeEx(
                std::ptr::null_mut(),
                COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
            );
            if started < 0 && started != -2147417850 {
                return false;
            }
            let mut automation: *mut c_void = std::ptr::null_mut();
            let created = CoCreateInstance(
                &CLSID_CUIAUTOMATION,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_IUIAUTOMATION,
                &mut automation,
            );
            if created < 0 || automation.is_null() {
                CoUninitialize();
                return false;
            }
            let answer = focused_element(automation)
                .map(|element| {
                    let answer = password(element);
                    release(element);
                    answer
                })
                .unwrap_or(false);
            release(automation);
            CoUninitialize();
            answer
        }
    }

    struct CacheEntry {
        window: usize,
        focus: usize,
        tick: u32,
        at: Instant,
        value: bool,
    }

    pub(super) fn cached() -> bool {
        static CACHE: Mutex<Option<CacheEntry>> = Mutex::new(None);
        let window = unsafe { GetForegroundWindow() } as usize;
        if window == 0 {
            return false;
        }
        let focus = focus_handle();
        let tick = input_tick();
        if let Ok(cache) = CACHE.lock() {
            if let Some(entry) = cache.as_ref() {
                if entry.window == window
                    && entry.focus == focus
                    && entry.tick == tick
                    && entry.at.elapsed() < CACHE_FOR
                {
                    return entry.value;
                }
            }
        }
        let answer = style_password() || read();
        if let Ok(mut cache) = CACHE.lock() {
            *cache = Some(CacheEntry {
                window,
                focus,
                tick,
                at: Instant::now(),
                value: answer,
            });
        }
        answer
    }

    #[cfg(test)]
    mod tests {
        use super::Variant;

        #[test]
        fn only_a_true_boolean_counts_as_a_password() {
            let mut value = Variant::empty();
            assert!(!value.is_true());
            value.kind = 11;
            value.data[0] = u64::MAX;
            assert!(value.is_true());
            value.data[0] = 0;
            assert!(!value.is_true());
            value.kind = 1;
            value.data[0] = u64::MAX;
            assert!(!value.is_true());
        }
    }
}
