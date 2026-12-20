// SPDX-License-Identifier: AGPL-3.0-only
#![allow(dead_code)]
use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use crate::config;

pub const IDS: [&str; 18] = [
    "parakeet",
    "parakeet-v2",
    "moonshine-base",
    "moonshine-tiny",
    "sensevoice",
    "whisper-torch-large-v3-turbo",
    "whisper-torch-large-v3",
    "whisperx",
    "whispercpp",
    "sherpa-whisper-tiny",
    "whisper-tiny",
    "whisper-small",
    "whisper-medium",
    "whisper-large-v2",
    "whisper-large-v3",
    "whisper-large-v3-turbo",
    "whisper-distil-large-v3",
    "whisper",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Parakeet,
    ParakeetV2,
    Moonshine(&'static str),
    SenseVoice,
    Torch(&'static str),
    WhisperCpp,
    WhisperX,
    Whisper(&'static str),
    SherpaWhisper,
}

pub struct Spec {
    pub id: &'static str,
    pub name: &'static str,
    pub licence: &'static str,
    pub bytes: u64,
    pub source: Source,
    pub default: bool,
}

const fn entry(
    id: &'static str,
    name: &'static str,
    licence: &'static str,
    bytes: u64,
    source: Source,
) -> Spec {
    Spec {
        id,
        name,
        licence,
        bytes,
        source,
        default: false,
    }
}

pub const SPECS: [Spec; 18] = [
    Spec {
        default: true,
        ..entry(
            "parakeet",
            "Parakeet TDT 0.6B v3 (int8)",
            "CC-BY-4.0",
            660_000_000,
            Source::Parakeet,
        )
    },
    entry(
        "parakeet-v2",
        "Parakeet TDT 0.6B v2 (int8)",
        "CC-BY-4.0",
        660_000_000,
        Source::ParakeetV2,
    ),
    entry(
        "moonshine-base",
        "Moonshine Base",
        "MIT",
        410_000_000,
        Source::Moonshine("base"),
    ),
    entry(
        "moonshine-tiny",
        "Moonshine Tiny",
        "MIT",
        96_000_000,
        Source::Moonshine("tiny"),
    ),
    entry(
        "sensevoice",
        "SenseVoice Small (int8)",
        "Apache-2.0",
        230_000_000,
        Source::SenseVoice,
    ),
    entry(
        "whisper-torch-large-v3-turbo",
        "Whisper Large v3 Turbo (PyTorch)",
        "MIT",
        1_620_000_000,
        Source::Torch("large-v3-turbo"),
    ),
    entry(
        "whisper-torch-large-v3",
        "Whisper Large v3 (PyTorch)",
        "MIT",
        3_090_000_000,
        Source::Torch("large-v3"),
    ),
    entry(
        "whisperx",
        "WhisperX Base",
        "MIT",
        460_000_000,
        Source::WhisperX,
    ),
    entry(
        "whispercpp",
        "whisper.cpp Base",
        "MIT",
        148_000_000,
        Source::WhisperCpp,
    ),
    entry(
        "sherpa-whisper-tiny",
        "Whisper Tiny (sherpa-onnx)",
        "MIT",
        290_000_000,
        Source::SherpaWhisper,
    ),
    entry(
        "whisper-tiny",
        "Whisper Tiny (faster-whisper)",
        "MIT",
        75_000_000,
        Source::Whisper("tiny"),
    ),
    entry(
        "whisper-small",
        "Whisper Small (faster-whisper)",
        "MIT",
        484_000_000,
        Source::Whisper("small"),
    ),
    entry(
        "whisper-medium",
        "Whisper Medium (faster-whisper)",
        "MIT",
        1_530_000_000,
        Source::Whisper("medium"),
    ),
    entry(
        "whisper-large-v2",
        "Whisper Large v2 (faster-whisper)",
        "MIT",
        3_090_000_000,
        Source::Whisper("large-v2"),
    ),
    entry(
        "whisper-large-v3",
        "Whisper Large v3 (faster-whisper)",
        "MIT",
        3_090_000_000,
        Source::Whisper("large-v3"),
    ),
    entry(
        "whisper-large-v3-turbo",
        "Whisper Large v3 Turbo (faster-whisper)",
        "MIT",
        1_620_000_000,
        Source::Whisper("large-v3-turbo"),
    ),
    entry(
        "whisper-distil-large-v3",
        "Whisper Distil Large v3 (faster-whisper)",
        "MIT",
        1_510_000_000,
        Source::Whisper("distil-large-v3"),
    ),
    entry(
        "whisper",
        "Whisper Base (faster-whisper)",
        "MIT",
        145_000_000,
        Source::Whisper("base"),
    ),
];

pub fn spec(id: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|entry| entry.id == id)
}

#[derive(Clone, Debug)]
pub struct Model {
    pub id: &'static str,
    pub name: String,
    pub kind: &'static str,
    pub feature: &'static str,
    pub licence: &'static str,
    pub bytes: u64,
    pub installed: bool,
}

pub fn models_root() -> PathBuf {
    if let Ok(configured) = env::var("DICTATE_MODELS_DIR") {
        return PathBuf::from(configured);
    }
    let configured = config::load().models_dir;
    if !configured.trim().is_empty() {
        return PathBuf::from(configured);
    }
    config::data_root().join("models")
}

pub fn cascade_dir() -> PathBuf {
    if let Ok(configured) = env::var("DICTATE_CASCADE_DIR") {
        return PathBuf::from(configured);
    }
    if let Ok(exe) = env::current_exe() {
        for base in exe.ancestors().skip(1).take(6) {
            let candidate = base.join("engines").join("cascade");
            if candidate.join("serve.py").is_file() {
                return candidate;
            }
        }
    }
    if let Ok(cwd) = env::current_dir() {
        for base in cwd.ancestors().take(6) {
            let candidate = base.join("engines").join("cascade");
            if candidate.join("serve.py").is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("engines").join("cascade")
}

pub fn python() -> String {
    crate::sidecar::python_for(&cascade_dir())
}

fn hf_hub() -> PathBuf {
    if let Ok(cache) = env::var("HF_HUB_CACHE") {
        return PathBuf::from(cache);
    }
    if let Ok(home) = env::var("HF_HOME") {
        return PathBuf::from(home).join("hub");
    }
    models_root().join("huggingface").join("hub")
}

/// The files a recogniser needs before it can run, or nothing when the files
/// are found by a runtime this code cannot look into beforehand.
pub fn paths_for(id: &str) -> Option<Vec<PathBuf>> {
    let root = models_root();
    let files: Vec<PathBuf> = match spec(id)?.source {
        Source::Parakeet => vec![
            root.join("parakeet").join("encoder.int8.onnx"),
            root.join("parakeet").join("decoder.int8.onnx"),
            root.join("parakeet").join("joiner.int8.onnx"),
            root.join("parakeet").join("tokens.txt"),
        ],
        Source::ParakeetV2 => vec![
            root.join("parakeet-v2").join("encoder.int8.onnx"),
            root.join("parakeet-v2").join("decoder.int8.onnx"),
            root.join("parakeet-v2").join("joiner.int8.onnx"),
            root.join("parakeet-v2").join("tokens.txt"),
        ],
        Source::Moonshine(size) => {
            let dir = root.join("moonshine").join(size);
            vec![
                dir.join("preprocess.onnx"),
                dir.join("encode.int8.onnx"),
                dir.join("uncached_decode.int8.onnx"),
                dir.join("cached_decode.int8.onnx"),
                dir.join("tokens.txt"),
            ]
        }
        Source::SenseVoice => vec![
            root.join("sensevoice").join("model.int8.onnx"),
            root.join("sensevoice").join("tokens.txt"),
        ],
        Source::Torch(size) => {
            let dir = root.join("torch-whisper").join(size);
            vec![
                dir.join("config.json"),
                dir.join("preprocessor_config.json"),
                dir.join("tokenizer.json"),
                dir.join("model.safetensors"),
            ]
        }
        Source::WhisperCpp => vec![
            root.join("whispercpp").join("ggml-base.bin"),
            root.join("whispercpp")
                .join("bin")
                .join("Release")
                .join("whisper-cli.exe"),
        ],
        Source::WhisperX => vec![
            root.join("whisperx-align").join("model.bin"),
            root.join("whisperx-align").join("config.json"),
        ],
        Source::SherpaWhisper => {
            let dir = root.join("stream").join("whisper-tiny");
            vec![
                dir.join("tiny-encoder.int8.onnx"),
                dir.join("tiny-decoder.int8.onnx"),
                dir.join("tokens.txt"),
            ]
        }
        Source::Whisper(size) => return whisper_paths(size),
    };
    Some(files)
}

fn whisper_paths(size: &str) -> Option<Vec<PathBuf>> {
    let repo = format!("models--Systran--faster-whisper-{size}");
    let snapshots = hf_hub().join(repo).join("snapshots");
    let folder = fs::read_dir(&snapshots)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.is_dir())?;
    Some(vec![
        folder.join("config.json"),
        folder.join("tokenizer.json"),
        folder.join("model.bin"),
    ])
}

fn present(paths: &[PathBuf]) -> Option<u64> {
    let mut bytes = 0;
    for path in paths {
        let meta = fs::metadata(path).ok()?;
        bytes += meta.len();
    }
    Some(bytes)
}

pub fn status() -> Vec<Model> {
    let mut rows: Vec<Model> = SPECS
        .iter()
        .map(|entry| {
            let bytes = match entry.source {
                Source::Whisper(size) => whisper_paths(size).and_then(|paths| present(&paths)),
                _ => paths_for(entry.id).and_then(|paths| present(&paths)),
            };
            Model {
                id: entry.id,
                name: entry.name.to_string(),
                kind: "stt",
                feature: "dictation",
                licence: entry.licence,
                bytes: bytes.unwrap_or(0),
                installed: bytes.is_some(),
            }
        })
        .collect();
    for entry in &crate::generate::MODELS {
        let (installed, bytes) = crate::generate::installed(entry.id);
        rows.push(Model {
            id: entry.id,
            name: entry.name.to_string(),
            kind: "llm",
            feature: "writer",
            licence: entry.licence,
            bytes,
            installed,
        });
    }
    rows
}

pub fn dictation_ready() -> bool {
    SPECS.iter().any(|entry| {
        let bytes = match entry.source {
            Source::Whisper(size) => whisper_paths(size).and_then(|paths| present(&paths)),
            _ => paths_for(entry.id).and_then(|paths| present(&paths)),
        };
        bytes.is_some()
    })
}

pub fn ready() -> bool {
    dictation_ready()
}

fn install_slot() -> &'static Mutex<Option<(String, Child)>> {
    static SLOT: OnceLock<Mutex<Option<(String, Child)>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn install_tail() -> &'static Mutex<Vec<String>> {
    static SLOT: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(Vec::new()))
}

fn install_error_slot() -> &'static Mutex<Option<String>> {
    static SLOT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn clear_finished(slot: &mut Option<(String, Child)>) {
    let status = slot
        .as_mut()
        .and_then(|(_, child)| child.try_wait().ok().flatten());
    let Some(status) = status else {
        return;
    };
    *slot = None;
    if status.success() {
        if let Ok(mut error) = install_error_slot().lock() {
            *error = None;
        }
        return;
    }
    let detail = install_tail().lock().ok().and_then(|lines| {
        lines
            .iter()
            .rev()
            .find(|line| !line.trim().is_empty())
            .cloned()
    });
    let message = match detail {
        Some(line) => {
            let text = line.to_ascii_lowercase();
            if text.contains("[pyi-")
                || text.contains("traceback")
                || text.contains("unhandled exception")
            {
                "The voice model did not download. Check the internet connection and try again."
                    .to_string()
            } else {
                format!("The model download failed: {line}")
            }
        }
        None => format!(
            "The model download failed with exit code {}. Run it again to see the error.",
            status
                .code()
                .map_or_else(|| "unknown".to_string(), |code| code.to_string())
        ),
    };
    if let Ok(mut error) = install_error_slot().lock() {
        *error = Some(message);
    }
}

pub fn installing() -> Option<String> {
    let mut slot = install_slot()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    clear_finished(&mut slot);
    slot.as_ref().map(|(id, _)| id.clone())
}

pub fn install_error() -> Option<String> {
    let mut slot = install_slot()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    clear_finished(&mut slot);
    install_error_slot()
        .lock()
        .ok()
        .and_then(|error| error.clone())
}

pub fn install(id: &str) -> Result<(), String> {
    if spec(id).is_none() {
        return Err(format!("unknown model {id}"));
    }
    if spec(id).is_some_and(|_| {
        let paths = paths_for(id);
        paths.is_some_and(|paths| present(&paths).is_some())
    }) {
        return Err(format!("{id} is already installed"));
    }
    if crate::generate::download_active() {
        return Err("another download is already running".to_string());
    }
    let mut slot = install_slot()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    clear_finished(&mut slot);
    if let Some((running, _)) = slot.as_ref() {
        return Err(format!("{running} is still downloading"));
    }
    let unit = if id == "whisper" { "whisper-base" } else { id };
    let mut command = match crate::sidecar::bundled_engine() {
        Some(engine) => {
            let mut command = Command::new(engine);
            command.arg("--download-models").arg("--only").arg(unit);
            command
        }
        None => {
            let script = cascade_dir().join("scripts").join("setup_models.py");
            if !script.is_file() {
                return Err(format!(
                    "the engine setup script was not found at {}",
                    script.display()
                ));
            }
            let mut command = Command::new(python());
            command
                .arg(&script)
                .arg("--only")
                .arg(unit)
                .current_dir(cascade_dir());
            command
        }
    };
    command
        .env("DICTATE_MODELS_DIR", models_root())
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::piped());
    config::apply_huggingface(&mut command);
    crate::quiet::hide(&mut command);
    if let Ok(mut lines) = install_tail().lock() {
        lines.clear();
    }
    if let Ok(mut error) = install_error_slot().lock() {
        *error = None;
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("cannot start the model download: {error}"))?;
    if let Some(stderr) = child.stderr.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Ok(mut lines) = install_tail().lock() {
                    if lines.len() == 6 {
                        lines.remove(0);
                    }
                    lines.push(line);
                }
            }
        });
    }
    *slot = Some((id.to_string(), child));
    Ok(())
}

pub fn cancel() -> bool {
    let mut slot = install_slot()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    clear_finished(&mut slot);
    if let Some((_, mut child)) = slot.take() {
        let _ = child.kill();
        let _ = child.wait();
        return true;
    }
    crate::generate::cancel_download()
}

pub fn remove(id: &str) -> Result<(), String> {
    if let Some(entry) = spec(id) {
        let folders: Vec<PathBuf> = match entry.source {
            Source::Parakeet => vec![models_root().join("parakeet")],
            Source::ParakeetV2 => vec![models_root().join("parakeet-v2")],
            Source::Moonshine(size) => vec![models_root().join("moonshine").join(size)],
            Source::SenseVoice => vec![models_root().join("sensevoice")],
            Source::Torch(size) => vec![models_root().join("torch-whisper").join(size)],
            Source::WhisperCpp => vec![models_root().join("whispercpp")],
            Source::WhisperX => vec![models_root().join("whisperx-align")],
            Source::SherpaWhisper => vec![models_root().join("stream").join("whisper-tiny")],
            Source::Whisper(size) => {
                return remove_whisper(size);
            }
        };
        let mut removed = false;
        for folder in folders {
            if folder.exists() {
                fs::remove_dir_all(&folder)
                    .map_err(|error| format!("{}: {error}", folder.display()))?;
                removed = true;
            }
        }
        return if removed {
            Ok(())
        } else {
            Err(format!("{id} is not installed"))
        };
    }
    if let Some(entry) = crate::generate::model(id) {
        let file = crate::generate::model_file(entry.id);
        let partial = PathBuf::from(format!("{}.part", file.display()));
        let mut removed = false;
        for path in [file, partial] {
            if path.is_file() {
                fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))?;
                removed = true;
            }
        }
        return if removed {
            Ok(())
        } else {
            Err(format!("{id} is not installed"))
        };
    }
    Err(format!("unknown model {id}"))
}

fn remove_whisper(size: &str) -> Result<(), String> {
    let repo = hf_hub().join(format!("models--Systran--faster-whisper-{size}"));
    if repo.exists() {
        fs::remove_dir_all(&repo).map_err(|error| format!("{}: {error}", repo.display()))?;
        Ok(())
    } else {
        Err(format!("whisper-{size} is not installed"))
    }
}

/// The folder a bundled engine carries its weights in, if a release placed one
/// beside this binary.
pub fn bundled_dir() -> Option<PathBuf> {
    let root = crate::sidecar::bundled_engine()?;
    let parent = root.parent()?;
    let models = parent.join("models");
    models.is_dir().then_some(models)
}

pub fn dir_has_models(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|entries| entries.filter_map(Result::ok).next().is_some())
        .unwrap_or(false)
}
