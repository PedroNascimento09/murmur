// SPDX-License-Identifier: AGPL-3.0-only
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

mod language;
pub use language::{partner_language, system_language};

use crate::shortcut::HANDS_FREE as DEFAULT_HANDS_FREE;
use crate::shortcut::{
    COMMAND as DEFAULT_COMMAND, DEFAULT as DEFAULT_SHORTCUT, UNDO as DEFAULT_UNDO,
};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub engine: String,
    pub stt: String,
    /// The language a dictation is spoken in, a two letter code.
    pub from: String,
    pub style: String,
    pub snippets: BTreeMap<String, String>,
    pub shortcut: String,
    pub hands_free: String,
    pub command: String,
    pub copy_shortcut: String,
    pub undo: String,
    pub name: String,
    /// Works out the language of every dictation instead of trusting `from`.
    #[serde(default)]
    pub auto_language: bool,
    /// The languages the guess may pick, first is the fallback; empty means
    /// `from`.
    #[serde(default)]
    pub languages: Vec<String>,
    pub history_days: u32,
    /// How many dictations to keep at most; 0 keeps every one still in
    /// `history_days`.
    #[serde(default)]
    pub history_keep: u32,
    pub port: u16,
    pub update_channel: String,
    /// A Hugging Face read token, handed to the engines so gated weights can
    /// download; empty means the engines run without a token.
    #[serde(default)]
    pub hf_token: String,
    pub locale: String,
    pub device: Option<usize>,
    pub compute: String,
    /// Which backend reads the speech: `auto`, `cuda`, `directml`, `vulkan`
    /// or `cpu`.
    #[serde(default = "default_inference")]
    pub inference: String,
    /// What decides where speech starts and ends: `silero`, `energy` or `off`.
    #[serde(default = "default_vad")]
    pub vad: String,
    /// Which microphone a dictation reads: a device name, empty for the
    /// system default.
    #[serde(default)]
    pub microphone: String,
    /// Keeps the microphone open and writes each utterance when it ends.
    #[serde(default)]
    pub always_on: bool,
    /// Leaves a space after the inserted sentence, so the next one does not
    /// stick to it.
    #[serde(default)]
    pub trailing_space: bool,
    /// Presses Enter after the sentence lands, to send a chat message or run a
    /// command.
    #[serde(default)]
    pub submit: bool,
    /// Silences what is playing while a dictation records, then restores it.
    #[serde(default)]
    pub mute_playing: bool,
    /// Milliseconds a press must last before it counts as a hold; 0 uses the
    /// built in 250 ms.
    #[serde(default)]
    pub hold_threshold_ms: u32,
    /// A press shorter than the threshold starts recording instead of only
    /// opening the panel, which the next press stops.
    #[serde(default)]
    pub tap_records: bool,
    /// How the text lands: `type` writes it key by key, `paste` sets the
    /// clipboard and presses the paste chord.
    #[serde(default = "default_insert")]
    pub insert_mode: String,
    /// Writes the words into the field while the person speaks, then replaces
    /// them with the final sentence.
    #[serde(default)]
    pub live_type: bool,
    /// Opens the window without showing it when Dictate starts.
    #[serde(default)]
    pub start_hidden: bool,
    /// Words dropped from a dictation beside the built in hesitations.
    #[serde(default)]
    pub fillers: Vec<String>,
    #[serde(default = "default_enabled")]
    pub dictation_enabled: bool,
    #[serde(default = "default_enabled")]
    pub remove_fillers: bool,
    #[serde(default = "default_enabled")]
    pub apply_corrections: bool,
    #[serde(default)]
    pub preserve_technical: bool,
    /// The browser cancels the computer's own audio out of the microphone
    /// signal while dictating, only the web capture hears it.
    #[serde(default)]
    pub echo_cancel: bool,
    /// The island shows only the sound level and the elapsed seconds, no live
    /// text, while the key is held.
    #[serde(default)]
    pub compact_island: bool,
    /// The version whose release notes were already shown once, empty before
    /// the first update this install saw.
    #[serde(default)]
    pub whats_new_seen: String,
    /// The first-run screens are finished, so they never show again.
    #[serde(default)]
    pub onboarding_done: bool,
    pub unload: u32,
    /// Seconds of one block in a long recording; 0 keeps it in one piece.
    #[serde(default = "default_chunk")]
    pub chunk: u32,
    /// How quiet audio must be before Dictate cuts it at the edges, in
    /// decibels below full scale; -60 cuts less, -20 cuts more.
    #[serde(default = "default_silence_db")]
    pub silence_db: f32,
    /// The card the writer uses, by the name llama.cpp lists; empty lets it
    /// pick the first usable one.
    #[serde(default)]
    pub writer_device: String,
    /// `local` uses llama-server; `openai`, `openrouter`, `ollama` and
    /// `custom` use an OpenAI-compatible endpoint; `cli` runs an agent CLI.
    #[serde(default)]
    pub writer_provider: String,
    #[serde(default)]
    pub writer_base_url: String,
    #[serde(default)]
    pub writer_model: String,
    #[serde(default)]
    pub writer_api_key: String,
    #[serde(default)]
    pub writer_command: String,
    /// `auto`, `on` or `off`: whether screenshots go to the active model for
    /// visual questions; auto guesses from the provider and the model name.
    #[serde(default)]
    pub writer_vision: String,
    /// 0 picks a safe default: 4096 for local models, 8192 for external ones.
    #[serde(default)]
    pub writer_context_window: u32,
    /// Lets the writer read the captured window and press safe controls. Off
    /// until the person turns it on.
    #[serde(default)]
    pub writer_actions: bool,
    /// Frontier planner mode: the chosen cloud provider plans and sees the
    /// screen, so screen and voice leave this PC. Off keeps everything local
    /// unless a cloud provider is already chosen. Needs a non-local provider.
    #[serde(default)]
    pub skydive_mode: bool,
    /// Guide mode: Murmur points at controls with an annotation but does not
    /// click, type, open or run anything, like Skydive guide mode.
    #[serde(default)]
    pub guide_mode: bool,
    /// Extra rules the person writes for the writer and Murmur, for example
    /// which app to prefer. Empty adds nothing to the prompt.
    #[serde(default)]
    pub writer_instructions: String,
    #[serde(default)]
    pub writer: bool,
    #[serde(default)]
    pub writer_review: bool,
    /// Seconds an on-screen annotation stays before it fades out, 2 to 60.
    #[serde(default = "default_annotation_seconds")]
    pub annotation_seconds: u32,
    /// Murmur may show a short help note when a window shows an error or opens
    /// again; off keeps the screen quiet.
    #[serde(default = "default_enabled")]
    pub show_tips: bool,
    /// Keeps the last four frames of the front window in memory, so screen
    /// questions can look back. Off captures the screen only for a question.
    #[serde(default = "default_enabled")]
    pub screen_memory: bool,
    /// `deliberate` glides slowly so each move is easy to follow; `normal`
    /// glides visibly to each click; `fast` moves it in the shortest time
    /// that still reaches hover targets.
    #[serde(default)]
    pub cursor_speed: String,
    /// Uses UI Automation patterns to act on controls without moving the
    /// pointer or taking focus from the window in front.
    #[serde(default)]
    pub silent_actions: bool,
    /// Reads short Murmur replies aloud with the local Windows speech engine.
    #[serde(default)]
    pub voice_replies: bool,
    pub manage_memory: bool,
    /// Per-process tone rules, keyed by the process name in lower case, for
    /// example `outlook.exe` -> `formal`; empty or `off` turns the rule off.
    #[serde(default)]
    pub app_styles: BTreeMap<String, String>,
    pub policies: BTreeMap<String, u32>,
    pub models_dir: String,
    pub intelligence: Intelligence,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Intelligence {
    pub mode: String,
    pub clean: String,
    pub allow_cloud: bool,
    pub provider: String,
    pub model: String,
    pub base_url: String,
    pub local_url: String,
    pub local_model: String,
    pub prompt: String,
    /// Dictation cleanup may use the provider above; when off, cleanup falls
    /// back to local rules.
    #[serde(default = "default_enabled")]
    pub cleanup_llm: bool,
}

impl Default for Intelligence {
    fn default() -> Self {
        Self {
            mode: "auto".to_string(),
            clean: "light".to_string(),
            allow_cloud: false,
            provider: String::new(),
            model: String::new(),
            base_url: String::new(),
            local_url: String::new(),
            local_model: String::new(),
            prompt: String::new(),
            cleanup_llm: true,
        }
    }
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut value = serde_json::to_value(self).map_err(|_| std::fmt::Error)?;
        if let Some(map) = value.as_object_mut() {
            for field in SECRET_FIELDS {
                let set = map
                    .get(field)
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|text| !text.trim().is_empty());
                map.insert(
                    field.to_string(),
                    serde_json::Value::String(if set { "[REDACTED]" } else { "" }.to_string()),
                );
            }
        }
        value.fmt(f)
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            engine: "cascade".to_string(),
            stt: "parakeet".to_string(),
            from: "en".to_string(),
            style: String::new(),
            snippets: BTreeMap::new(),
            shortcut: DEFAULT_SHORTCUT.to_string(),
            hands_free: DEFAULT_HANDS_FREE.to_string(),
            command: DEFAULT_COMMAND.to_string(),
            copy_shortcut: String::new(),
            undo: DEFAULT_UNDO.to_string(),
            name: String::new(),
            auto_language: false,
            languages: Vec::new(),
            history_days: 0,
            history_keep: 0,
            port: 8787,
            update_channel: "stable".to_string(),
            hf_token: String::new(),
            locale: "en".to_string(),
            device: None,
            compute: "auto".to_string(),
            inference: default_inference(),
            vad: default_vad(),
            microphone: String::new(),
            always_on: false,
            trailing_space: false,
            submit: false,
            mute_playing: false,
            hold_threshold_ms: 0,
            tap_records: true,
            insert_mode: default_insert(),
            live_type: false,
            start_hidden: false,
            fillers: Vec::new(),
            dictation_enabled: true,
            remove_fillers: true,
            apply_corrections: true,
            preserve_technical: false,
            echo_cancel: false,
            compact_island: false,
            whats_new_seen: String::new(),
            onboarding_done: false,
            unload: 30,
            chunk: default_chunk(),
            silence_db: default_silence_db(),
            writer_device: String::new(),
            writer_provider: String::new(),
            writer_base_url: String::new(),
            writer_model: String::new(),
            writer_api_key: String::new(),
            writer_command: String::new(),
            writer_vision: String::new(),
            writer_context_window: 0,
            writer_actions: false,
            skydive_mode: false,
            guide_mode: false,
            writer_instructions: String::new(),
            writer: false,
            writer_review: false,
            annotation_seconds: default_annotation_seconds(),
            show_tips: true,
            screen_memory: true,
            cursor_speed: "normal".to_string(),
            silent_actions: false,
            voice_replies: false,
            manage_memory: true,
            app_styles: BTreeMap::new(),
            policies: BTreeMap::new(),
            models_dir: String::new(),
            intelligence: Intelligence::default(),
        }
    }
}

fn default_chunk() -> u32 {
    6
}

fn default_annotation_seconds() -> u32 {
    8
}

fn default_silence_db() -> f32 {
    -45.0
}

fn default_insert() -> String {
    "type".to_string()
}

fn default_inference() -> String {
    "auto".to_string()
}

fn default_vad() -> String {
    "silero".to_string()
}

impl Config {
    /// The languages a guess may pick, in the order that breaks a tie. An
    /// empty list follows the spoken language in use.
    pub fn preferred_languages(&self) -> Vec<String> {
        let mut kept: Vec<String> = Vec::new();
        for code in &self.languages {
            let code = code.trim().to_ascii_lowercase();
            let right = code.len() == 2 && code.chars().all(|letter| letter.is_ascii_alphabetic());
            if right && !kept.contains(&code) {
                kept.push(code);
            }
        }
        if kept.is_empty() {
            kept.push(self.from.to_ascii_lowercase());
        }
        kept
    }
}

pub fn check_compute(value: &str) -> Result<String, String> {
    let wanted = value.trim().to_ascii_lowercase();
    match wanted.as_str() {
        "auto" | "cpu" => Ok(wanted),
        _ => Err("the processor setting is either auto or cpu".to_string()),
    }
}

pub fn check_device(value: &str) -> Result<String, String> {
    let wanted = value.trim().to_ascii_lowercase();
    match wanted.as_str() {
        "auto" | "cpu" | "cuda" | "rocm" | "vulkan" | "metal" => Ok(wanted),
        _ => Err(format!(
            "{wanted} is not a device; pick auto, cpu, cuda, rocm, vulkan or metal"
        )),
    }
}

fn default_enabled() -> bool {
    true
}

/// A copy of Dictate carried on a stick: a file named `dictate.portable` beside the
/// executable keeps everything the app writes in a folder beside it, so
/// nothing lands in the home folder and the stick can be unplugged whole.
pub fn portable_root(exe: &std::path::Path) -> Option<PathBuf> {
    let folder = exe.parent()?;
    if folder.join("dictate.portable").is_file() {
        Some(folder.join("dictate-data"))
    } else {
        None
    }
}

pub fn data_root() -> PathBuf {
    if let Ok(configured) = env::var("DICTATE_DATA_DIR") {
        return PathBuf::from(configured);
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(root) = portable_root(&exe) {
            return root;
        }
    }
    if cfg!(target_os = "windows") {
        if let Ok(appdata) = env::var("APPDATA") {
            return PathBuf::from(appdata).join("murmur");
        }
    }
    if cfg!(target_os = "macos") {
        let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("murmur");
    }
    if let Ok(xdg) = env::var("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("murmur");
    }
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".local")
        .join("share")
        .join("murmur")
}

pub fn path() -> PathBuf {
    if let Ok(configured) = env::var("DICTATE_CONFIG") {
        return PathBuf::from(configured);
    }
    data_root().join("config.json")
}

const SECRET_FIELDS: [&str; 2] = ["writer_api_key", "hf_token"];

fn secret_name(field: &str) -> String {
    format!("murmur.{field}")
}

fn secret_field(config: &Config, field: &str) -> String {
    match field {
        "writer_api_key" => config.writer_api_key.clone(),
        _ => config.hf_token.clone(),
    }
}

fn set_secret_field(config: &mut Config, field: &str, value: String) {
    match field {
        "writer_api_key" => config.writer_api_key = value,
        _ => config.hf_token = value,
    }
}

fn writer_provider_name(config: &Config) -> String {
    let name = config.writer_provider.trim().to_ascii_lowercase();
    if name.is_empty() {
        "local".to_string()
    } else {
        name
    }
}

fn writer_key_name(provider: &str) -> String {
    let name = provider.trim().to_ascii_lowercase();
    let name = if name.is_empty() {
        "local"
    } else {
        name.as_str()
    };
    format!("murmur.writer_api_key.{name}")
}

/// The stored key for one writer provider, empty when none is saved.
pub fn writer_key(provider: &str) -> String {
    crate::secrets::get(&writer_key_name(provider))
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Removes a stored key from the system credential store.
pub fn clear_secret(field: &str) -> Result<(), String> {
    if !SECRET_FIELDS.contains(&field) {
        return Err(format!("unknown secret {field}"));
    }
    crate::secrets::delete(&secret_name(field))
}

struct Cached {
    path: PathBuf,
    modified: Option<SystemTime>,
    len: u64,
    config: Config,
}

static CACHE: Mutex<Option<Cached>> = Mutex::new(None);

fn stamp(path: &Path) -> (Option<SystemTime>, u64) {
    fs::metadata(path).map_or((None, 0), |meta| (meta.modified().ok(), meta.len()))
}

/// Reads the settings, reusing the last copy while the file is unchanged.
/// Every dictation reads the settings several times, and reading secrets from
/// the system store on each read costs more than the request itself.
pub fn load() -> Config {
    let path = path();
    let (modified, len) = stamp(&path);
    if let Ok(cache) = CACHE.lock() {
        if let Some(entry) = cache.as_ref() {
            if entry.path == path && entry.modified == modified && entry.len == len {
                return entry.config.clone();
            }
        }
    }
    let mut config: Config = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let mut migrate = false;
    for field in SECRET_FIELDS {
        match crate::secrets::get(&secret_name(field)) {
            Ok(Some(value)) => set_secret_field(&mut config, field, value),
            Ok(None) => {
                let plain = secret_field(&config, field).trim().to_string();
                if !plain.is_empty() {
                    set_secret_field(&mut config, field, plain);
                    migrate = true;
                }
            }
            Err(_) => {}
        }
    }
    let active_key = writer_key(&writer_provider_name(&config));
    if !active_key.trim().is_empty() {
        config.writer_api_key = active_key;
    }
    if migrate {
        let _ = save(&config);
    }
    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some(Cached {
            path,
            modified,
            len,
            config: config.clone(),
        });
    }
    config
}

pub fn save(config: &Config) -> Result<PathBuf, String> {
    let path = path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    let mut stored = config.clone();
    for field in SECRET_FIELDS {
        let value = secret_field(config, field).trim().to_string();
        if field == "writer_api_key" {
            if value.is_empty() {
                let _ = crate::secrets::delete(&secret_name(field));
                set_secret_field(&mut stored, field, String::new());
            } else {
                let provider = writer_provider_name(config);
                crate::secrets::set(&writer_key_name(&provider), &value).map_err(|error| {
                    format!("cannot save the API key in the system credential store: {error}")
                })?;
                let _ = crate::secrets::set(&secret_name(field), &value);
                set_secret_field(&mut stored, field, String::new());
            }
            continue;
        }
        if value.is_empty() {
            set_secret_field(&mut stored, field, String::new());
            continue;
        }
        crate::secrets::set(&secret_name(field), &value).map_err(|error| {
            format!("cannot save {field} in the system credential store: {error}")
        })?;
        set_secret_field(&mut stored, field, String::new());
    }
    let text = serde_json::to_string_pretty(&stored).map_err(|error| error.to_string())? + "\n";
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
        fs::write(&path, &text).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    if let Ok(mut cache) = CACHE.lock() {
        *cache = None;
    }
    Ok(path)
}

#[cfg(test)]
mod tests;
