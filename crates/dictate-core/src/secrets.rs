// SPDX-License-Identifier: AGPL-3.0-only
//! Keys that must never sit in the settings file: API keys and tokens.
//! Windows keeps them in the Credential Manager; other systems use a private
//! file under the data folder.

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
mod platform {
    use super::wide;
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    struct CredentialW {
        flags: u32,
        kind: u32,
        target_name: *mut u16,
        comment: *mut u16,
        last_written: FileTime,
        blob_size: u32,
        blob: *mut u8,
        persist: u32,
        attribute_count: u32,
        attributes: *mut c_void,
        target_alias: *mut u16,
        user_name: *mut u16,
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn CredReadW(
            target: *const u16,
            kind: u32,
            flags: u32,
            credential: *mut *mut CredentialW,
        ) -> i32;
        fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32;
        fn CredDeleteW(target: *const u16, kind: u32, flags: u32) -> i32;
        fn CredFree(buffer: *mut c_void);
    }

    const CRED_TYPE_GENERIC: u32 = 1;
    const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
    const ERROR_NOT_FOUND: i32 = 1168;

    pub fn get(name: &str) -> Result<Option<String>, String> {
        let target = wide(name);
        let mut credential: *mut CredentialW = ptr::null_mut();
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &raw mut credential) } == 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_NOT_FOUND) {
                return Ok(None);
            }
            return Err(format!(
                "cannot read {name} from the system credential store: {error}"
            ));
        }
        let value = unsafe {
            let entry = &*credential;
            if entry.blob.is_null() || entry.blob_size == 0 {
                String::new()
            } else {
                let bytes = std::slice::from_raw_parts(entry.blob, entry.blob_size as usize);
                String::from_utf8(bytes.to_vec())
                    .map_err(|_| format!("the stored {name} is not valid UTF-8"))?
            }
        };
        unsafe { CredFree(credential.cast()) };
        Ok(Some(value))
    }

    pub fn set(name: &str, value: &str) -> Result<(), String> {
        if value.len() > 2400 {
            return Err(format!(
                "{name} is too long for the system credential store"
            ));
        }
        let mut target = wide(name);
        let mut blob = value.as_bytes().to_vec();
        let credential = CredentialW {
            flags: 0,
            kind: CRED_TYPE_GENERIC,
            target_name: target.as_mut_ptr(),
            comment: ptr::null_mut(),
            last_written: FileTime { low: 0, high: 0 },
            blob_size: blob.len() as u32,
            blob: blob.as_mut_ptr(),
            persist: CRED_PERSIST_LOCAL_MACHINE,
            attribute_count: 0,
            attributes: ptr::null_mut(),
            target_alias: ptr::null_mut(),
            user_name: ptr::null_mut(),
        };
        if unsafe { CredWriteW(&raw const credential, 0) } == 0 {
            return Err(format!(
                "cannot save {name} in the system credential store: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }

    pub fn delete(name: &str) -> Result<(), String> {
        let target = wide(name);
        if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_NOT_FOUND) {
                return Err(format!(
                    "cannot remove {name} from the system credential store: {error}"
                ));
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod platform {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;

    fn store_path() -> PathBuf {
        crate::settings::data_root().join("secrets.json")
    }

    fn read_all() -> BTreeMap<String, String> {
        fs::read_to_string(store_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn write_all(entries: &BTreeMap<String, String>) -> Result<(), String> {
        let path = store_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(entries).map_err(|error| error.to_string())?;
        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            file.write_all(text.as_bytes())
                .map_err(|error| format!("{}: {error}", path.display()))?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
                .map_err(|error| format!("{}: {error}", path.display()))?;
        }
        #[cfg(not(unix))]
        {
            fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        Ok(())
    }

    pub fn get(name: &str) -> Result<Option<String>, String> {
        Ok(read_all().get(name).cloned())
    }

    pub fn set(name: &str, value: &str) -> Result<(), String> {
        if value.len() > 2400 {
            return Err(format!("{name} is too long for the credential store"));
        }
        let mut entries = read_all();
        entries.insert(name.to_string(), value.to_string());
        write_all(&entries)
    }

    pub fn delete(name: &str) -> Result<(), String> {
        let mut entries = read_all();
        if entries.remove(name).is_some() {
            write_all(&entries)?;
        }
        Ok(())
    }
}

pub fn get(name: &str) -> Result<Option<String>, String> {
    platform::get(name)
}

pub fn set(name: &str, value: &str) -> Result<(), String> {
    platform::set(name, value)
}

pub fn delete(name: &str) -> Result<(), String> {
    platform::delete(name)
}

#[cfg(test)]
mod tests {
    use super::{delete, get, set};

    #[test]
    fn a_secret_round_trips_and_is_removed() {
        let name = format!("murmur.test.secret.{}", std::process::id());
        set(&name, "value-123").expect("store secret");
        assert_eq!(
            get(&name).expect("read secret").as_deref(),
            Some("value-123")
        );
        delete(&name).expect("delete secret");
        assert_eq!(get(&name).expect("read deleted secret"), None);
    }
}
