// SPDX-License-Identifier: AGPL-3.0-only
pub(crate) mod vision;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const HOST: &str = "127.0.0.1";
const PORT: u16 = 8177;
const IDLE_SECONDS: u64 = 600;
const RUNTIME_TAG: &str = "b13526";
pub struct Projector {
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    pub file: &'static str,
}

pub struct WriterModel {
    pub id: &'static str,
    pub name: &'static str,
    pub tag: &'static str,
    pub ram_gb: u32,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    pub file: &'static str,
    pub licence: &'static str,
    pub note: &'static str,
    pub projector: Option<Projector>,
}

pub static MODELS: [WriterModel; 12] = [
    WriterModel {
        id: "writer",
        name: "Qwen3 4B",
        tag: "Balanced",
        ram_gb: 8,
        url: "https://huggingface.co/unsloth/Qwen3-4B-GGUF/resolve/main/Qwen3-4B-Q4_K_M.gguf",
        bytes: 2_497_281_312,
        sha256: "f6f851777709861056efcdad3af01da38b31223a3ba26e61a4f8bf3a2195813a",
        file: "model.gguf",
        licence: "Apache-2.0",
        note: "Good all-round writer for most computers.",
        projector: None,
    },
    WriterModel {
        id: "qwen3-0.6b",
        name: "Qwen3 0.6B",
        tag: "Fast",
        ram_gb: 4,
        url: "https://huggingface.co/unsloth/Qwen3-0.6B-GGUF/resolve/main/Qwen3-0.6B-Q4_K_M.gguf",
        bytes: 396_705_472,
        sha256: "ac2d97712095a558e31573f62f466a3f9d93990898b0ec79d7c974c1780d524a",
        file: "qwen3-0.6b.gguf",
        licence: "Apache-2.0",
        note: "The lightest model; fits a laptop with little memory.",
        projector: None,
    },
    WriterModel {
        id: "gemma-3-1b",
        name: "Gemma 3 1B",
        tag: "Fast",
        ram_gb: 4,
        url: "https://huggingface.co/unsloth/gemma-3-1b-it-GGUF/resolve/main/gemma-3-1b-it-Q4_K_M.gguf",
        bytes: 806_058_272,
        sha256: "8270790f3ab69fdfe860b7b64008d9a19986d8df7e407bb018184caa08798ebd",
        file: "gemma-3-1b.gguf",
        licence: "Gemma",
        note: "Google's small model, under the Gemma terms.",
        projector: None,
    },
    WriterModel {
        id: "llama-3.2-1b",
        name: "Llama 3.2 1B",
        tag: "Fast",
        ram_gb: 4,
        url: "https://huggingface.co/unsloth/Llama-3.2-1B-Instruct-GGUF/resolve/main/Llama-3.2-1B-Instruct-Q4_K_M.gguf",
        bytes: 807_694_368,
        sha256: "3f5a22426976ab26cfe84dba63c1d08391717abb1af893e10f1b2968d862dcc1",
        file: "llama-3.2-1b.gguf",
        licence: "Llama-3.2",
        note: "Meta's smallest model, under the Llama 3.2 licence.",
        projector: None,
    },
    WriterModel {
        id: "qwen3-1.7b",
        name: "Qwen3 1.7B",
        tag: "Fast",
        ram_gb: 4,
        url: "https://huggingface.co/unsloth/Qwen3-1.7B-GGUF/resolve/main/Qwen3-1.7B-Q4_K_M.gguf",
        bytes: 1_107_409_472,
        sha256: "b139949c5bd74937ad8ed8c8cf3d9ffb1e99c866c823204dc42c0d91fa181897",
        file: "qwen3-1.7b.gguf",
        licence: "Apache-2.0",
        note: "A small Qwen that fits beside dictation in memory.",
        projector: None,
    },
    WriterModel {
        id: "llama-3.2-3b",
        name: "Llama 3.2 3B",
        tag: "Balanced",
        ram_gb: 6,
        url: "https://huggingface.co/unsloth/Llama-3.2-3B-Instruct-GGUF/resolve/main/Llama-3.2-3B-Instruct-Q4_K_M.gguf",
        bytes: 2_019_377_600,
        sha256: "6c99cc00ae910f6a532a80022cb4bc1939094527a089c29294b841c0bd87f74d",
        file: "llama-3.2-3b.gguf",
        licence: "Llama-3.2",
        note: "Meta's 3B model, stronger on long text than the 1B.",
        projector: None,
    },
    WriterModel {
        id: "phi-4-mini",
        name: "Phi-4 mini",
        tag: "Balanced",
        ram_gb: 8,
        url: "https://huggingface.co/unsloth/Phi-4-mini-instruct-GGUF/resolve/main/Phi-4-mini-instruct-Q4_K_M.gguf",
        bytes: 2_491_874_272,
        sha256: "88c00229914083cd112853aab84ed51b87bdf6b9ce42f532d8c85c7c63b1730a",
        file: "phi-4-mini.gguf",
        licence: "MIT",
        note: "Microsoft's compact model, under the MIT licence.",
        projector: None,
    },
    WriterModel {
        id: "gemma-3-4b",
        name: "Gemma 3 4B",
        tag: "Vision",
        ram_gb: 8,
        url: "https://huggingface.co/unsloth/gemma-3-4b-it-GGUF/resolve/main/gemma-3-4b-it-Q4_K_M.gguf",
        bytes: 2_489_894_016,
        sha256: "04a43a22e8d2003deda5acc262f68ec1005fa76c735a9962a8c77042a74a7d19",
        file: "gemma-3-4b.gguf",
        licence: "Gemma",
        note: "Google's 4B model; reads screenshots too, with an 851 MB projector.",
        projector: Some(Projector {
            url: "https://huggingface.co/unsloth/gemma-3-4b-it-GGUF/resolve/main/mmproj-F16.gguf",
            bytes: 851_251_328,
            sha256: "731199e016ec5f227b8293fef839899472e0ee4c51adf5f9e5cb66f6558fa142",
            file: "gemma-3-4b-projector.gguf",
        }),
    },
    WriterModel {
        id: "mistral-7b",
        name: "Mistral 7B Instruct",
        tag: "Strong",
        ram_gb: 12,
        url: "https://huggingface.co/bartowski/Mistral-7B-Instruct-v0.3-GGUF/resolve/main/Mistral-7B-Instruct-v0.3-Q4_K_M.gguf",
        bytes: 4_372_812_000,
        sha256: "1270d22c0fbb3d092fb725d4d96c457b7b687a5f5a715abe1e818da303e562b6",
        file: "mistral-7b.gguf",
        licence: "Apache-2.0",
        note: "Mistral's 7B instruct model; a careful writer of long text.",
        projector: None,
    },
    WriterModel {
        id: "llama-3.1-8b",
        name: "Llama 3.1 8B",
        tag: "Strong",
        ram_gb: 12,
        url: "https://huggingface.co/unsloth/Llama-3.1-8B-Instruct-GGUF/resolve/main/Llama-3.1-8B-Instruct-Q4_K_M.gguf",
        bytes: 4_920_739_200,
        sha256: "b3bdbf23b47d7e6bb791c99b206deb169cd5a96362a9e3399028df2faacdc506",
        file: "llama-3.1-8b.gguf",
        licence: "Llama-3.1",
        note: "Meta's 8B model; stronger writing, slower to start.",
        projector: None,
    },
    WriterModel {
        id: "gemma-writer",
        name: "Gemma 4 E4B",
        tag: "Vision + High precision",
        ram_gb: 16,
        url: "https://huggingface.co/unsloth/gemma-4-E4B-it-GGUF/resolve/main/gemma-4-E4B-it-Q4_K_M.gguf",
        bytes: 4_977_171_584,
        sha256: "85a896a047553e842f25297ee5b031d64ff30147d9c4af17b1e4b394cd1fab87",
        file: "gemma.gguf",
        licence: "Apache-2.0",
        note: "Google's Gemma 4; reads screenshots too, with a 990 MB projector.",
        projector: Some(Projector {
            url: "https://huggingface.co/unsloth/gemma-4-E4B-it-GGUF/resolve/main/mmproj-F16.gguf",
            bytes: 990_372_672,
            sha256: "ddf46c21d7078e95338cfc22306b19b276a29a5ad089023449dd54d4b6170a51",
            file: "gemma-4-e4b-projector.gguf",
        }),
    },
    WriterModel {
        id: "qwen3-8b",
        name: "Qwen3 8B",
        tag: "Strong",
        ram_gb: 12,
        url: "https://huggingface.co/unsloth/Qwen3-8B-GGUF/resolve/main/Qwen3-8B-Q4_K_M.gguf",
        bytes: 5_027_784_512,
        sha256: "120307ba529eb2439d6c430d94104dabd578497bc7bfe7e322b5d9933b449bd4",
        file: "qwen3-8b.gguf",
        licence: "Apache-2.0",
        note: "Alibaba's 8B model; the strongest of the Qwen3 set here.",
        projector: None,
    },
];

pub fn model(id: &str) -> Option<&'static WriterModel> {
    MODELS.iter().find(|entry| entry.id == id)
}

fn total_bytes(entry: &WriterModel) -> u64 {
    entry.bytes
        + entry
            .projector
            .as_ref()
            .map_or(0, |projector| projector.bytes)
}

pub fn size(id: &str) -> u64 {
    model(id).map_or(0, total_bytes)
}

fn active_path() -> PathBuf {
    writer_dir().join("active")
}

pub fn active() -> &'static WriterModel {
    let want = fs::read_to_string(active_path())
        .map(|text| text.trim().to_string())
        .unwrap_or_default();
    if let Some(entry) = model(&want) {
        if installed(entry.id).0 {
            return entry;
        }
    }
    MODELS
        .iter()
        .find(|entry| installed(entry.id).0)
        .unwrap_or(&MODELS[0])
}

pub fn set_active(id: &str) -> Result<(), String> {
    let entry = model(id).ok_or_else(|| format!("there is no writer model called {id}"))?;
    if !installed(entry.id).0 {
        return Err(format!("{} is not installed yet", entry.name));
    }
    fs::write(active_path(), entry.id)
        .map_err(|error| format!("the writer choice could not be saved: {error}"))?;
    stop();
    Ok(())
}

pub fn writer_dir() -> PathBuf {
    crate::models::models_root().join("writer")
}

fn bin_dir() -> PathBuf {
    writer_dir().join("bin")
}

pub fn model_file(id: &str) -> PathBuf {
    writer_dir().join(model(id).map(|entry| entry.file).unwrap_or("model.gguf"))
}

fn file_done(path: &Path, bytes: u64) -> bool {
    path.metadata()
        .map(|meta| meta.len() >= bytes)
        .unwrap_or(false)
}

pub fn has_vision_projector() -> bool {
    active()
        .projector
        .as_ref()
        .is_some_and(|projector| file_done(&writer_dir().join(projector.file), projector.bytes))
}

fn server_binary() -> Option<PathBuf> {
    find_binary(&bin_dir()).or_else(|| which("llama-server"))
}

fn server_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "llama-server.exe"
    } else {
        "llama-server"
    }
}

fn which(program: &str) -> Option<PathBuf> {
    let paths = std::env::var("PATH").ok()?;
    for folder in std::env::split_paths(&paths) {
        let candidate = folder.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn find_binary(folder: &Path) -> Option<PathBuf> {
    let name = server_name();
    let direct = folder.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(folder)
        .map(|read| read.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    entries.sort();
    entries
        .iter()
        .find(|path| path.is_dir() && path.join(name).is_file())
        .map(|path| path.join(name))
}

fn part_path(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    target.with_file_name(format!("{name}.part"))
}

/// The download in the air right now. A stopped download leaves its partial
/// file, so the page can show what arrived and the next attempt resumes.
fn download_slot() -> &'static Mutex<Option<Child>> {
    static SLOT: OnceLock<Mutex<Option<Child>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn downloading_id() -> &'static Mutex<Option<&'static str>> {
    static SLOT: OnceLock<Mutex<Option<&'static str>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

pub fn downloading(id: &str) -> bool {
    installing().load(Ordering::SeqCst)
        && downloading_id().lock().ok().and_then(|slot| *slot) == Some(id)
}

/// True from the moment a download slot is claimed until its worker releases it.
pub fn download_busy() -> bool {
    installing().load(Ordering::SeqCst) || download_active()
}

/// Claims the single model download slot before the worker thread starts, so
/// the page sees the download at once and a second click on the same model is a no-op.
pub fn reserve_download(id: &'static str) -> Result<bool, String> {
    let Ok(mut slot) = downloading_id().lock() else {
        return Err("another download is already running".to_string());
    };
    if installing().load(Ordering::SeqCst) {
        return if *slot == Some(id) {
            Ok(false)
        } else {
            Err("another download is already running".to_string())
        };
    }
    installing().store(true, Ordering::SeqCst);
    *slot = Some(id);
    Ok(true)
}

pub(super) fn release_download(id: &'static str) {
    if let Ok(mut slot) = downloading_id().lock() {
        if *slot == Some(id) {
            *slot = None;
        }
        installing().store(false, Ordering::SeqCst);
    }
}

pub fn download_active() -> bool {
    let Ok(mut slot) = download_slot().lock() else {
        return false;
    };
    let Some(child) = slot.as_mut() else {
        return false;
    };
    matches!(child.try_wait(), Ok(None))
}

pub fn cancel_download() -> bool {
    let Ok(mut slot) = download_slot().lock() else {
        return false;
    };
    let Some(mut child) = slot.take() else {
        return false;
    };
    let _ = child.kill();
    let _ = child.wait();
    true
}

fn download_file(url: &str, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("{} could not be created: {error}", parent.display()))?;
    }
    let part = part_path(target);
    let child = crate::quiet::command("curl")
        .args(["-fsSL", "-C", "-", "-o"])
        .arg(&part)
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("cannot start the download: {error}"))?;
    {
        let mut slot = download_slot()
            .lock()
            .map_err(|_| "the download state is locked".to_string())?;
        *slot = Some(child);
    }
    let status = loop {
        std::thread::sleep(std::time::Duration::from_millis(80));
        let mut slot = download_slot()
            .lock()
            .map_err(|_| "the download state is locked".to_string())?;
        let Some(child) = slot.as_mut() else {
            return Err("The download was cancelled.".to_string());
        };
        match child.try_wait() {
            Ok(Some(status)) => {
                *slot = None;
                break status;
            }
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                *slot = None;
                return Err(format!("the download could not be watched: {error}"));
            }
        }
    };
    if !status.success() {
        return Err(
            "the download did not finish; the part that arrived stays for the next attempt"
                .to_string(),
        );
    }
    fs::rename(&part, target)
        .map_err(|error| format!("{} could not be finished: {error}", target.display()))?;
    Ok(())
}

fn runtime_release() -> Result<(String, String), String> {
    let (suffix, sha256) = match std::env::consts::OS {
        "windows" => (
            "win-vulkan-x64.zip",
            "c33bd0cfc352f926aed876feee6648c48e95ca96c06e4bf4a2d8024ff1ceeb61",
        ),
        "macos" => (
            "macos-arm64.tar.gz",
            "4e5908c1dcbea76e7465485be630e2799a56dab5015f1fbed447546a7f7c40d5",
        ),
        "linux" => (
            "ubuntu-vulkan-x64.tar.gz",
            "74df2d5a31d1a462fb4da7dc9cdfcccdd42b8ad3fe2ac6deddd9c77b6f32f3e8",
        ),
        other => return Err(format!("there is no pinned Murmur runtime for {other}")),
    };
    let name = format!("llama-{RUNTIME_TAG}-bin-{suffix}");
    Ok((
        format!("https://github.com/ggml-org/llama.cpp/releases/download/{RUNTIME_TAG}/{name}"),
        sha256.to_string(),
    ))
}

fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = fs::File::open(path)
        .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn extract(zip: &Path, into: &Path) -> Result<(), String> {
    fs::create_dir_all(into)
        .map_err(|error| format!("{} could not be created: {error}", into.display()))?;
    let output = if cfg!(target_os = "windows") {
        crate::quiet::command("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Expand-Archive -Force -Path $env:DICTATE_ZIP -DestinationPath $env:DICTATE_OUT",
            ])
            .env("DICTATE_ZIP", zip)
            .env("DICTATE_OUT", into)
            .output()
    } else if archive_is_tar(zip) {
        crate::quiet::command("tar")
            .args(["-xzf"])
            .arg(zip)
            .arg("-C")
            .arg(into)
            .output()
    } else {
        crate::quiet::command("unzip")
            .args(["-q", "-o"])
            .arg(zip)
            .arg("-d")
            .arg(into)
            .output()
    }
    .map_err(|error| format!("cannot unpack the runtime: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "the runtime could not be unpacked: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

fn archive_is_tar(zip: &Path) -> bool {
    zip.to_string_lossy().ends_with(".tar.gz")
}

fn download_runtime() -> Result<(), String> {
    let (url, sha256) = runtime_release()?;
    let zip = bin_dir().join(if url.ends_with(".zip") {
        "runtime.zip"
    } else {
        "runtime.tar.gz"
    });
    download_file(&url, &zip)?;
    if sha256_file(&zip)? != sha256 {
        let _ = fs::remove_file(&zip);
        return Err(
            "the runtime download did not match its pinned SHA-256 and was removed; try again"
                .to_string(),
        );
    }
    let staged = bin_dir().join("runtime");
    extract(&zip, &staged)?;
    let _ = fs::remove_file(&zip);
    match server_binary() {
        Some(_) => Ok(()),
        None => Err(
            "the runtime unpacked without llama-server; the layout changed upstream".to_string(),
        ),
    }
}

fn server_running() -> &'static Mutex<Option<&'static str>> {
    static SLOT: OnceLock<Mutex<Option<&'static str>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn running_id() -> Option<&'static str> {
    server_running().lock().ok().and_then(|slot| *slot)
}

fn running_context() -> &'static Mutex<Option<usize>> {
    static SLOT: OnceLock<Mutex<Option<usize>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn last_use() -> &'static Mutex<Option<Instant>> {
    static SLOT: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn touched() {
    if let Ok(mut slot) = last_use().lock() {
        *slot = Some(Instant::now());
    }
}

fn installing() -> &'static AtomicBool {
    static FLAG: OnceLock<AtomicBool> = OnceLock::new();
    FLAG.get_or_init(|| AtomicBool::new(false))
}

fn start_error() -> &'static Mutex<Option<String>> {
    static SLOT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn starting() -> &'static AtomicBool {
    static FLAG: OnceLock<AtomicBool> = OnceLock::new();
    FLAG.get_or_init(|| AtomicBool::new(false))
}

fn server_slot() -> &'static Mutex<Option<Child>> {
    static SLOT: OnceLock<Mutex<Option<Child>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn healthy_head(head: &str) -> bool {
    head.contains("200") || head.contains("no slot available")
}

fn healthy() -> bool {
    probe(
        &format!("GET /health HTTP/1.1\r\nHost: {HOST}\r\nConnection: close\r\n\r\n"),
        Duration::from_millis(600),
    )
    .map(|head| healthy_head(&head))
    .unwrap_or(false)
}

fn wait_port_free() {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if TcpStream::connect((HOST, PORT)).is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn probe(request: &str, timeout: Duration) -> Result<String, String> {
    let mut stream = TcpStream::connect((HOST, PORT))
        .map_err(|error| format!("the writer is not answering: {error}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    stream
        .write_all(request.as_bytes())
        .map_err(|error| error.to_string())?;
    let mut answer = String::new();
    use std::io::Read;
    stream
        .read_to_string(&mut answer)
        .map_err(|error| error.to_string())?;
    Ok(answer)
}

/// How many layers go to the graphics card. `auto` is the default: the card
/// takes what fits and the processor takes the rest. `0` forces the
/// processor, a number forces that many layers.
fn layers() -> String {
    match std::env::var("DICTATE_WRITER_GPU") {
        Ok(value) if value.trim().eq_ignore_ascii_case("auto") => "auto".to_string(),
        Ok(value) => value
            .trim()
            .parse::<u32>()
            .map(|n| n.min(999))
            .map_or_else(|_| "auto".to_string(), |n| n.to_string()),
        Err(_) => "auto".to_string(),
    }
}

fn start(entry: &WriterModel) -> Result<(), String> {
    let binary = server_binary()
        .ok_or("the writer runtime is not installed; install a writer model again")?;
    let model = model_file(entry.id);
    if !model.is_file() {
        return Err("the writer model is missing; install a writer model again".to_string());
    }
    if TcpStream::connect((HOST, PORT)).is_ok() {
        return Err(format!(
            "port {PORT} is already in use by another program; close that program and press Prepare again"
        ));
    }
    let device = crate::config::load().writer_device.trim().to_string();
    let mut command = crate::quiet::command(&binary);
    if !device.is_empty() {
        command.args(["--device", &device]);
    }
    let window = crate::writer::provider::local_context_window().to_string();
    command.args(["-m"]).arg(&model);
    if draft_choice(entry.id, installed("qwen3-0.6b").0, total_ram()) {
        if let Some(draft) = crate::generate::model("qwen3-0.6b") {
            let path = writer_dir().join(draft.file);
            if path.is_file() {
                command.arg("--model-draft").arg(path);
            }
        }
    }
    if let Some(projector) = entry.projector.as_ref() {
        let path = writer_dir().join(projector.file);
        if path.is_file() {
            command.arg("--mmproj").arg(path);
        }
    }
    command
        .args([
            "-c",
            &window,
            "-ngl",
            &layers(),
            "--host",
            HOST,
            "--port",
            &PORT.to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(parent) = binary.parent() {
        command.current_dir(parent);
    }
    let child = command
        .spawn()
        .map_err(|error| format!("the writer could not start: {error}"))?;
    let mut slot = server_slot()
        .lock()
        .map_err(|_| "the writer state is locked".to_string())?;
    *slot = Some(child);
    drop(slot);
    let deadline = Instant::now() + Duration::from_secs(90);
    while Instant::now() < deadline {
        if healthy() {
            if let Ok(mut slot) = server_running().lock() {
                *slot = Some(entry.id);
            }
            if let Ok(mut context) = running_context().lock() {
                *context = Some(crate::writer::provider::local_context_window());
            }
            return Ok(());
        }
        let mut slot = server_slot()
            .lock()
            .map_err(|_| "the writer state is locked".to_string())?;
        match slot.as_mut() {
            Some(child) => match child.try_wait() {
                Ok(Some(_)) => {
                    *slot = None;
                    return Err("the writer stopped while loading; this machine may not have a usable graphics card for it".to_string());
                }
                Ok(None) => {}
                Err(error) => return Err(format!("the writer could not be watched: {error}")),
            },
            None => return Err("the writer state was lost".to_string()),
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    stop();
    Err("the writer took too long to start".to_string())
}

pub fn ensure() -> Result<(), String> {
    ensure_for(active().id)
}

/// Why the writer cannot start yet, or `None` when its model and runtime are
/// both on disk. Nothing downloads behind the user's back: models come only
/// from the model list that asks first.
pub fn missing() -> Option<String> {
    let entry = active();
    if !installed(entry.id).0 {
        return Some("No writer model is installed. Install one on the Murmur page.".to_string());
    }
    if server_binary().is_none() {
        return Some("The Murmur runtime is not installed. Install a model again.".to_string());
    }
    None
}

pub fn mark_starting() {
    if let Ok(mut slot) = start_error().lock() {
        *slot = None;
    }
    starting().store(true, Ordering::Relaxed);
}

fn ensure_lock() -> &'static Mutex<()> {
    static SLOT: OnceLock<Mutex<()>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(()))
}

pub fn ensure_for(id: &str) -> Result<(), String> {
    let _guard = ensure_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    mark_starting();
    let result = ensure_inner(id);
    starting().store(false, Ordering::Relaxed);
    if let Some(reason) = result.as_ref().err() {
        if let Ok(mut slot) = start_error().lock() {
            *slot = Some(reason.clone());
        }
    }
    result
}

fn ensure_inner(id: &str) -> Result<(), String> {
    let target = model(id).ok_or_else(|| format!("there is no writer model called {id}"))?;
    let window = crate::writer::provider::local_context_window();
    if healthy()
        && running_id() == Some(target.id)
        && running_context().lock().ok().and_then(|slot| *slot) == Some(window)
    {
        return Ok(());
    }
    if let Some(reason) = missing() {
        return Err(reason);
    }
    unload_idle();
    stop();
    wait_port_free();
    start(target)
}

/// Runs the writer model download after `reserve_download` claimed the slot.
pub fn download_reserved(id: &'static str) -> Result<(), String> {
    let Some(target) = model(id) else {
        release_download(id);
        return Err(format!("there is no writer model called {id}"));
    };
    let result: Result<(), String> = (|| {
        if installed(target.id).0 {
            return Ok(());
        }
        if server_binary().is_none() {
            download_runtime()?;
        }
        download_pinned(
            &writer_dir().join(target.file),
            target.url,
            target.bytes,
            target.sha256,
        )?;
        if let Some(projector) = target.projector.as_ref() {
            download_pinned(
                &writer_dir().join(projector.file),
                projector.url,
                projector.bytes,
                projector.sha256,
            )?;
        }
        Ok(())
    })();
    release_download(id);
    result
}

fn download_pinned(target: &Path, url: &str, bytes: u64, sha256: &str) -> Result<(), String> {
    if file_done(target, bytes) {
        return Ok(());
    }
    let part = part_path(target);
    if fs::metadata(&part).is_ok_and(|meta| meta.len() >= bytes) {
        let _ = fs::remove_file(&part);
    }
    download_file(url, target)?;
    if sha256_file(target)? != sha256 {
        let _ = fs::remove_file(target);
        return Err(
            "the model download did not match its pinned SHA-256 and was removed; try again"
                .to_string(),
        );
    }
    Ok(())
}

fn draft_choice(active: &str, draft_installed: bool, ram_bytes: u64) -> bool {
    active != "qwen3-0.6b" && draft_installed && ram_bytes >= 16 * 1024 * 1024 * 1024
}

/// Picks the strongest local writer model this computer can hold while Windows,
/// dictation and other apps still have room. Ordered by quality.
fn recommendation_for(ram_bytes: u64) -> &'static str {
    let gb = ram_bytes / 1_000_000_000;
    if gb >= 16 {
        "gemma-writer"
    } else if gb >= 12 {
        "qwen3-8b"
    } else if gb >= 8 {
        "writer"
    } else if gb >= 6 {
        "llama-3.2-3b"
    } else {
        "qwen3-0.6b"
    }
}

pub fn recommended() -> &'static str {
    recommendation_for(total_ram())
}

fn total_ram() -> u64 {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() {
            return status.ullTotalPhys;
        }
    }
    0
}

fn request_body(system: &str, turns: &[(&str, &str)]) -> String {
    let mut messages = vec![serde_json::json!({ "role": "system", "content": system })];
    for (role, content) in turns {
        messages.push(serde_json::json!({ "role": role, "content": content }));
    }
    serde_json::json!({
        "messages": messages,
        "stream": true,
        "cache_prompt": true,
        "temperature": 0.3,
        "max_tokens": 1536,
        "chat_template_kwargs": { "enable_thinking": false }
    })
    .to_string()
}

fn request_body_json(system: &str, turns: &[(&str, &str)]) -> String {
    let mut body: serde_json::Value =
        serde_json::from_str(&request_body(system, turns)).unwrap_or(serde_json::Value::Null);
    if let Some(map) = body.as_object_mut() {
        let route = crate::writer::route_mode_active();
        let grammar = if route {
            crate::writer::grammar::route_grammar()
        } else {
            crate::writer::grammar::tool_grammar()
        };
        map.insert("grammar".to_string(), serde_json::Value::String(grammar));
        if route {
            map.insert("max_tokens".to_string(), serde_json::json!(48));
        }
    }
    body.to_string()
}

pub fn chat(
    system: &str,
    turns: &[(&str, &str)],
    keep_going: impl Fn() -> bool,
    mut on_token: impl FnMut(&str),
) -> Result<String, String> {
    ensure()?;
    touched();
    stream(&request_body(system, turns), keep_going, &mut on_token)
}

/// Same as `chat`, with a JSON grammar that keeps tool decisions valid.
pub fn chat_json(
    system: &str,
    turns: &[(&str, &str)],
    keep_going: impl Fn() -> bool,
    mut on_token: impl FnMut(&str),
) -> Result<String, String> {
    ensure()?;
    touched();
    stream(&request_body_json(system, turns), keep_going, &mut on_token)
}

/// Sends a one-token prompt to load the model and fill the KV cache with the
/// shared system prefix before the person has finished speaking.
pub fn warm_prefix(system: &str) -> Result<(), String> {
    if system.trim().is_empty() {
        return Ok(());
    }
    ensure()?;
    touched();
    let body = serde_json::json!({
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": "ok" }
        ],
        "stream": true,
        "cache_prompt": true,
        "temperature": 0.0,
        "max_tokens": 1,
        "chat_template_kwargs": { "enable_thinking": false }
    })
    .to_string();
    stream(&body, || true, &mut |_| {})?;
    Ok(())
}

pub(super) fn request_body_vision(system: &str, prompt: &str, image_base64: &str) -> String {
    let image = format!("data:image/jpeg;base64,{image_base64}");
    serde_json::json!({
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": [
                { "type": "text", "text": prompt },
                { "type": "image_url", "image_url": { "url": image } }
            ]}
        ],
        "stream": true,
        "cache_prompt": true,
        "temperature": 0.3,
        "max_tokens": 1536,
        "chat_template_kwargs": { "enable_thinking": false }
    })
    .to_string()
}

pub fn chat_vision(
    system: &str,
    prompt: &str,
    image_base64: &str,
    keep_going: impl Fn() -> bool,
) -> Result<String, String> {
    ensure()?;
    touched();
    stream(
        &request_body_vision(system, prompt, image_base64),
        keep_going,
        &mut |_| {},
    )
}

fn sse_token(line: &str) -> Option<String> {
    let data = line.strip_prefix("data:")?.trim();
    if data.is_empty() || data == "[DONE]" {
        return None;
    }
    let json: serde_json::Value = serde_json::from_str(data).ok()?;
    let token = json
        .get("choices")
        .and_then(|choices| choices.get(0))
        .and_then(|first| first.get("delta"))
        .and_then(|delta| delta.get("content"))?
        .as_str()?;
    (!token.is_empty()).then(|| token.to_string())
}

fn file_progress(path: &Path, bytes: u64) -> (bool, u64) {
    let full = path.metadata().map(|meta| meta.len()).unwrap_or(0);
    let partial = part_path(path)
        .metadata()
        .map(|meta| meta.len())
        .unwrap_or(0);
    (full >= bytes, full + partial)
}

pub fn installed(id: &str) -> (bool, u64) {
    let Some(entry) = model(id) else {
        return (false, 0);
    };
    let (model_done, model_have) = file_progress(&writer_dir().join(entry.file), entry.bytes);
    let Some(projector) = entry.projector.as_ref() else {
        return (model_done, model_have);
    };
    let (projector_done, projector_have) =
        file_progress(&writer_dir().join(projector.file), projector.bytes);
    (model_done && projector_done, model_have + projector_have)
}

pub fn progress(id: &str) -> f32 {
    let (_, bytes) = installed(id);
    let size = model(id).map_or(0, total_bytes);
    if size == 0 {
        return 0.0;
    }
    (bytes as f32 / size as f32).min(1.0)
}

pub fn idle_seconds() -> Option<u64> {
    last_use()
        .lock()
        .ok()
        .and_then(|slot| *slot)
        .map(|at| at.elapsed().as_secs())
}

pub fn unload_idle() {
    if crate::coordinator::busy() {
        return;
    }
    if !healthy() || running_id().is_none() {
        return;
    }
    if idle_seconds().is_some_and(|seconds| seconds >= IDLE_SECONDS) {
        stop();
    }
}

pub fn stop() {
    if let Ok(mut slot) = server_slot().lock() {
        if let Some(mut child) = slot.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    if let Ok(mut slot) = server_running().lock() {
        *slot = None;
    }
}

pub fn ready() -> bool {
    let alive = server_slot()
        .lock()
        .ok()
        .and_then(|mut slot| {
            slot.as_mut()
                .map(|child| child.try_wait().ok().flatten().is_none())
        })
        .unwrap_or(false);
    alive && running_id().is_some()
}

pub fn state() -> serde_json::Value {
    let entry = active();
    let (done, bytes) = installed(entry.id);
    let rows: Vec<serde_json::Value> = MODELS
        .iter()
        .map(|item| {
            let (full, have) = installed(item.id);
            serde_json::json!({
                "id": item.id,
                "name": item.name,
                "tag": item.tag,
                "ram_gb": item.ram_gb,
                "note": item.note,
                "licence": item.licence,
                "vision": item.projector.is_some(),
                "recommended": item.id == recommended(),
                "installed": full,
                "download": downloading(item.id) && !full,
                "progress": progress(item.id),
                "bytes": have,
                "size": total_bytes(item),
            })
        })
        .collect();
    let devices: Vec<String> = crate::devices::detect()
        .accelerators
        .into_iter()
        .filter(|card| card.usable)
        .map(|card| card.name)
        .collect();
    serde_json::json!({
        "ready": ready(),
        "loading": starting().load(Ordering::Relaxed),
        "error": start_error().lock().ok().and_then(|slot| slot.clone()),
        "device": crate::config::load().writer_device,
        "devices": devices,
        "idle_seconds": idle_seconds(),
        "active": entry.id,
        "recommended": recommended(),
        "ram_gb": total_ram() / 1_000_000_000,
        "model": entry.name,
        "runtime": server_binary().is_some(),
        "download": downloading(entry.id) && !done,
        "progress": progress(entry.id),
        "bytes": bytes,
        "models": rows,
    })
}

fn read_line_retry(
    reader: &mut BufReader<TcpStream>,
    line: &mut Vec<u8>,
    keep_going: &dyn Fn() -> bool,
) -> Result<usize, String> {
    line.clear();
    loop {
        if !keep_going() {
            return Err("The writer stopped.".to_string());
        }
        let (chunk, used, done) = {
            let available = match reader.fill_buf() {
                Ok(bytes) => bytes,
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        || error.kind() == std::io::ErrorKind::TimedOut =>
                {
                    continue;
                }
                Err(error) => return Err(error.to_string()),
            };
            if available.is_empty() {
                return Ok(0);
            }
            if let Some(position) = available.iter().position(|byte| *byte == b'\n') {
                let used = position + 1;
                (available[..used].to_vec(), used, true)
            } else {
                let used = available.len();
                (available.to_vec(), used, false)
            }
        };
        reader.consume(used);
        line.extend_from_slice(&chunk);
        if done {
            return Ok(used);
        }
    }
}

fn stream(
    body: &str,
    keep_going: impl Fn() -> bool,
    on_token: &mut impl FnMut(&str),
) -> Result<String, String> {
    stream_on(PORT, body, keep_going, on_token)
}

pub(super) fn stream_on(
    port: u16,
    body: &str,
    keep_going: impl Fn() -> bool,
    on_token: &mut impl FnMut(&str),
) -> Result<String, String> {
    let label = if port == PORT {
        "the writer"
    } else {
        "the screen vision model"
    };
    let head = format!(
        "POST /v1/chat/completions HTTP/1.1\r\nHost: {HOST}:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let mut stream = TcpStream::connect((HOST, port))
        .map_err(|error| format!("{label} is not answering: {error}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(25)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    stream
        .write_all(head.as_bytes())
        .map_err(|error| error.to_string())?;
    stream
        .write_all(body.as_bytes())
        .map_err(|error| error.to_string())?;
    let mut reader = BufReader::new(stream);
    let mut raw = Vec::new();
    read_line_retry(&mut reader, &mut raw, &keep_going)?;
    let head = String::from_utf8_lossy(&raw).to_string();
    if !head.contains("200") {
        let mut rest = Vec::new();
        let _ = read_line_retry(&mut reader, &mut rest, &|| true);
        return Err(format!(
            "{label} refused the request: {head}{}",
            String::from_utf8_lossy(&rest)
        ));
    }
    let mut full = String::new();
    loop {
        if !keep_going() {
            return Err(format!(
                "The {} stopped.",
                if port == PORT {
                    "writer"
                } else {
                    "screen vision model"
                }
            ));
        }
        let mut raw = Vec::new();
        match read_line_retry(&mut reader, &mut raw, &keep_going) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) if error == "The writer stopped." => {
                return Err(format!(
                    "The {} stopped.",
                    if port == PORT {
                        "writer"
                    } else {
                        "screen vision model"
                    }
                ))
            }
            Err(error) => return Err(format!("{label} stopped early: {error}")),
        }
        let line = String::from_utf8_lossy(&raw);
        if let Some(token) = sse_token(&line) {
            full.push_str(&token);
            on_token(&token);
        }
    }
    Ok(full)
}

#[cfg(test)]
mod tests {
    use super::{request_body, sse_token};

    #[test]
    fn a_token_is_read_from_a_streamed_line() {
        let line = "data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}";
        assert_eq!(sse_token(line), Some("hello".to_string()));
    }

    #[test]
    fn done_and_garbage_lines_carry_no_token() {
        assert_eq!(sse_token("data: [DONE]"), None);
        assert_eq!(sse_token(": keep-alive"), None);
        assert_eq!(sse_token("data: not json"), None);
        assert_eq!(sse_token("data: {\"choices\":[{\"delta\":{}}]}"), None);
        assert_eq!(
            sse_token("data: {\"choices\":[{\"delta\":{\"content\":\"\"}}]}"),
            None
        );
    }

    #[test]
    fn every_local_model_carries_a_plain_tag_and_ram_need() {
        for entry in &super::MODELS {
            assert!(!entry.tag.is_empty(), "{}", entry.id);
            assert!(entry.ram_gb >= 4, "{}", entry.id);
        }
        assert_eq!(
            super::model("qwen3-0.6b").map(|entry| entry.ram_gb),
            Some(4)
        );
        assert_eq!(
            super::model("gemma-writer").map(|entry| entry.tag),
            Some("Vision + High precision")
        );
    }

    #[test]
    fn the_model_is_told_not_to_think_first() {
        let body: serde_json::Value =
            serde_json::from_str(&request_body("system", &[("user", "hello")])).unwrap();
        assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
        assert_eq!(body["cache_prompt"], true);
        assert!(body.get("grammar").is_none());
        let guarded: serde_json::Value =
            serde_json::from_str(&super::request_body_json("system", &[("user", "hello")]))
                .unwrap();
        let grammar = guarded["grammar"].as_str().unwrap();
        assert!(grammar.starts_with("root ::= ws (call | callarray) ws"));
        assert!(grammar.contains("quickarray ::="));
        assert!(grammar.contains("\"\\\"click_at\\\"\""));
        assert_eq!(guarded["stream"], true);
    }

    #[test]
    fn the_recommendation_fits_the_memory_this_pc_has() {
        let gb = 1_000_000_000u64;
        assert_eq!(super::recommendation_for(4 * gb), "qwen3-0.6b");
        assert_eq!(super::recommendation_for(6 * gb), "llama-3.2-3b");
        assert_eq!(super::recommendation_for(8 * gb), "writer");
        assert_eq!(super::recommendation_for(12 * gb), "qwen3-8b");
        assert_eq!(super::recommendation_for(16 * gb), "gemma-writer");
        for ram in [4u64, 6, 8, 12, 16] {
            let entry = super::model(super::recommendation_for(ram * gb)).unwrap();
            assert!(
                u64::from(entry.ram_gb) <= ram,
                "{} does not fit {ram} GB",
                entry.id
            );
        }
    }

    #[test]
    fn the_draft_model_only_helps_when_a_tiny_model_fits() {
        let gb = 1024 * 1024 * 1024;
        assert!(!super::draft_choice("writer", false, 32 * gb));
        assert!(!super::draft_choice("writer", true, 8 * gb));
        assert!(super::draft_choice("writer", true, 16 * gb));
        assert!(!super::draft_choice("qwen3-0.6b", true, 32 * gb));
        let vision: serde_json::Value = serde_json::from_str(&super::request_body_vision(
            "system",
            "what is this?",
            "aa==",
        ))
        .unwrap();
        assert_eq!(vision["cache_prompt"], true);
    }

    #[test]
    fn the_card_takes_what_fits_by_default() {
        std::env::remove_var("DICTATE_WRITER_GPU");
        assert_eq!(super::layers(), "auto");
        std::env::set_var("DICTATE_WRITER_GPU", "Auto");
        assert_eq!(super::layers(), "auto");
        std::env::set_var("DICTATE_WRITER_GPU", "12");
        assert_eq!(super::layers(), "12");
        std::env::set_var("DICTATE_WRITER_GPU", "nonsense");
        assert_eq!(super::layers(), "auto");
        std::env::remove_var("DICTATE_WRITER_GPU");
    }

    #[test]
    fn the_writer_table_pins_every_model() {
        use std::collections::BTreeSet;
        assert_eq!(super::MODELS.len(), 12);
        assert_eq!(super::MODELS[0].id, "writer");
        assert_eq!(
            super::model("writer").map(|entry| entry.name),
            Some("Qwen3 4B")
        );
        assert_eq!(
            super::model("gemma-writer").map(|entry| entry.name),
            Some("Gemma 4 E4B")
        );
        let mut ids = BTreeSet::new();
        let mut files = BTreeSet::new();
        for entry in &super::MODELS {
            assert!(ids.insert(entry.id), "duplicate id {}", entry.id);
            assert!(files.insert(entry.file), "duplicate file {}", entry.file);
            assert!(entry.bytes > 0, "{}", entry.id);
            assert_eq!(entry.sha256.len(), 64, "{}", entry.id);
            assert!(entry.url.starts_with("https://"), "{}", entry.id);
            assert!(!entry.licence.is_empty(), "{}", entry.id);
            assert!(!entry.note.is_empty(), "{}", entry.id);
            if let Some(projector) = entry.projector.as_ref() {
                assert!(
                    files.insert(projector.file),
                    "duplicate file {}",
                    projector.file
                );
                assert_eq!(projector.sha256.len(), 64, "{}", entry.id);
                assert!(projector.bytes > 0, "{}", entry.id);
            }
        }
        assert_eq!(super::size("gemma-3-4b"), 2_489_894_016 + 851_251_328);
        assert!(super::model("nope").is_none());
    }

    #[test]
    fn the_request_carries_the_words_and_the_system_prompt() {
        let body: serde_json::Value = serde_json::from_str(&request_body(
            "You are a writing assistant.",
            &[("user", "write a poem about the sea")],
        ))
        .unwrap();
        assert_eq!(body["stream"], true);
        assert_eq!(body["messages"][1]["content"], "write a poem about the sea");
        assert_eq!(
            body["messages"][0]["content"],
            "You are a writing assistant."
        );
    }

    #[test]
    fn extra_turns_follow_the_user_message() {
        let body: serde_json::Value = serde_json::from_str(&request_body(
            "system",
            &[
                ("user", "save this"),
                ("assistant", "{\"tool\":\"save_note\"}"),
                ("user", "Tool result: Saved to notes."),
            ],
        ))
        .unwrap();
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[2]["role"], "assistant");
        assert_eq!(messages[3]["role"], "user");
    }

    #[test]
    fn health_accepts_ready_or_busy_headers() {
        assert!(super::healthy_head("HTTP/1.1 200 OK\r\n"));
        assert!(super::healthy_head("HTTP/1.1 503 no slot available"));
        assert!(!super::healthy_head("HTTP/1.1 404 Not Found"));
    }

    #[test]
    fn the_vision_request_carries_the_image() {
        let body: serde_json::Value =
            serde_json::from_str(&super::request_body_vision("system", "what is it?", "AAAA"))
                .unwrap();
        assert_eq!(body["messages"][1]["content"][0]["type"], "text");
        assert_eq!(body["messages"][1]["content"][1]["type"], "image_url");
        assert_eq!(
            body["messages"][1]["content"][1]["image_url"]["url"],
            "data:image/jpeg;base64,AAAA"
        );
    }
}
