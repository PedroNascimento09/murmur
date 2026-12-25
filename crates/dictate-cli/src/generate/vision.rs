// SPDX-License-Identifier: AGPL-3.0-only
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

use super::{
    download_pinned, download_runtime, downloading, file_progress, layers, release_download,
    request_body_vision, reserve_download, server_binary, stream_on, writer_dir, HOST,
};

const VISION_PORT: u16 = 8178;
const VISION_IDLE_SECONDS: u64 = 120;
const VISION_CONTEXT: u32 = 4096;
const LOW_MEMORY_BYTES: u64 = 8_000_000_000;
const HIGH_MEMORY_BYTES: u64 = 16_000_000_000;

pub struct VisionFile {
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    pub file: &'static str,
}

pub struct VisionProfile {
    pub id: &'static str,
    pub name: &'static str,
    pub tag: &'static str,
    pub ram_gb: u32,
    pub note: &'static str,
    pub licence: &'static str,
    pub model: VisionFile,
    pub projector: VisionFile,
}

pub static PROFILES: [VisionProfile; 7] = [
    VisionProfile {
        id: "qwen25vl3b",
        name: "Qwen2.5-VL 3B",
        tag: "Vision + High precision",
        ram_gb: 16,
        note: "Reads screenshots, images and video well. Needs 16 GB of memory or more.",
        licence: "Apache-2.0",
        model: VisionFile {
            url: "https://huggingface.co/ggml-org/Qwen2.5-VL-3B-Instruct-GGUF/resolve/main/Qwen2.5-VL-3B-Instruct-Q4_K_M.gguf",
            bytes: 1_929_901_056,
            sha256: "d02fe9b69ad8cadbbd228e387667af66612c44bed29ffc8eb1e7caf9ac486c12",
            file: "vision-qwen25vl3b.gguf",
        },
        projector: VisionFile {
            url: "https://huggingface.co/ggml-org/Qwen2.5-VL-3B-Instruct-GGUF/resolve/main/mmproj-Qwen2.5-VL-3B-Instruct-Q8_0.gguf",
            bytes: 844_757_728,
            sha256: "980c9b2f78c04e6cff93d277ada09e768394f112d75db3b4e9dea8a69f9fb904",
            file: "vision-qwen25vl3b-projector.gguf",
        },
    },
    VisionProfile {
        id: "smolvlm2",
        name: "SmolVLM2 2.2B",
        tag: "Vision · small",
        ram_gb: 8,
        note: "A small vision model for computers with 8 to 16 GB of memory.",
        licence: "Apache-2.0",
        model: VisionFile {
            url: "https://huggingface.co/ggml-org/SmolVLM2-2.2B-Instruct-GGUF/resolve/main/SmolVLM2-2.2B-Instruct-Q4_K_M.gguf",
            bytes: 1_112_602_656,
            sha256: "0cf76814555b8665149075b74ab6b5c1d428ea1d3d01c1918c12012e8d7c9f58",
            file: "vision-smolvlm2.gguf",
        },
        projector: VisionFile {
            url: "https://huggingface.co/ggml-org/SmolVLM2-2.2B-Instruct-GGUF/resolve/main/mmproj-SmolVLM2-2.2B-Instruct-Q8_0.gguf",
            bytes: 592_523_200,
            sha256: "ae07ea1facd07dd3230c4483b63e8cda96c6944ad2481f33d531f79e892dd024",
            file: "vision-smolvlm2-projector.gguf",
        },
    },
    VisionProfile {
        id: "moondream2",
        name: "Moondream 2",
        tag: "Vision · fast",
        ram_gb: 16,
        note: "A fast vision model. Needs 16 GB of memory or more.",
        licence: "Apache-2.0",
        model: VisionFile {
            url: "https://huggingface.co/ggml-org/moondream2-20250414-GGUF/resolve/main/moondream2-text-model-f16_ct-vicuna.gguf",
            bytes: 2_839_535_072,
            sha256: "925bcb666baf69ed747e26121af287b16ae7764483be9548b1382f29783689a5",
            file: "vision-moondream2.gguf",
        },
        projector: VisionFile {
            url: "https://huggingface.co/ggml-org/moondream2-20250414-GGUF/resolve/main/moondream2-mmproj-f16-20250414.gguf",
            bytes: 909_777_984,
            sha256: "4cc1cb3660d87ff56432ebeb7884ad35d67c48c7b9f6b2856f305e39c38eed8f",
            file: "vision-moondream2-projector.gguf",
        },
    },
    VisionProfile {
        id: "smolvlm2-500m",
        name: "SmolVLM2 500M",
        tag: "Vision · tiny",
        ram_gb: 4,
        note: "The smallest vision model. Fits computers with 4 GB of memory and starts fast.",
        licence: "Apache-2.0",
        model: VisionFile {
            url: "https://huggingface.co/ggml-org/SmolVLM2-500M-Video-Instruct-GGUF/resolve/main/SmolVLM2-500M-Video-Instruct-Q8_0.gguf",
            bytes: 436_808_704,
            sha256: "6f67b8036b2469fcd71728702720c6b51aebd759b78137a8120733b4d66438bc",
            file: "vision-smolvlm2-500m.gguf",
        },
        projector: VisionFile {
            url: "https://huggingface.co/ggml-org/SmolVLM2-500M-Video-Instruct-GGUF/resolve/main/mmproj-SmolVLM2-500M-Video-Instruct-Q8_0.gguf",
            bytes: 108_785_184,
            sha256: "921dc7e259f308e5b027111fa185efcbf33db13f6e35749ddf7f5cdb60ef520b",
            file: "vision-smolvlm2-500m-projector.gguf",
        },
    },
    VisionProfile {
        id: "qwen2vl2b",
        name: "Qwen2-VL 2B",
        tag: "Vision · light",
        ram_gb: 8,
        note: "A light vision model that also fits 8 GB of memory. Good for simple screen questions.",
        licence: "Apache-2.0",
        model: VisionFile {
            url: "https://huggingface.co/ggml-org/Qwen2-VL-2B-Instruct-GGUF/resolve/main/Qwen2-VL-2B-Instruct-Q4_K_M.gguf",
            bytes: 986_046_944,
            sha256: "5745685d2e607a82a0696c1118e56a2a1ae0901da450fd9cd4f161c6b62867d7",
            file: "vision-qwen2vl2b.gguf",
        },
        projector: VisionFile {
            url: "https://huggingface.co/ggml-org/Qwen2-VL-2B-Instruct-GGUF/resolve/main/mmproj-Qwen2-VL-2B-Instruct-Q8_0.gguf",
            bytes: 709_883_360,
            sha256: "a0ad91f00a7a80dcf84d719a61b00ee2e07b71794f4ee2dfa81a254621a8c418",
            file: "vision-qwen2vl2b-projector.gguf",
        },
    },
    VisionProfile {
        id: "gemma3-4b",
        name: "Gemma 3 4B",
        tag: "Vision · Google",
        ram_gb: 16,
        note: "A general vision model from Google. Reads screenshots and images well. Needs 16 GB of memory or more.",
        licence: "Gemma Terms of Use",
        model: VisionFile {
            url: "https://huggingface.co/ggml-org/gemma-3-4b-it-GGUF/resolve/main/gemma-3-4b-it-Q4_K_M.gguf",
            bytes: 2_489_757_856,
            sha256: "882e8d2db44dc554fb0ea5077cb7e4bc49e7342a1f0da57901c0802ea21a0863",
            file: "vision-gemma3-4b.gguf",
        },
        projector: VisionFile {
            url: "https://huggingface.co/ggml-org/gemma-3-4b-it-GGUF/resolve/main/mmproj-model-f16.gguf",
            bytes: 851_251_104,
            sha256: "8c0fb064b019a6972856aaae2c7e4792858af3ca4561be2dbf649123ba6c40cb",
            file: "vision-gemma3-4b-projector.gguf",
        },
    },
    VisionProfile {
        id: "qwen25vl7b",
        name: "Qwen2.5-VL 7B",
        tag: "Vision · highest precision",
        ram_gb: 24,
        note: "The largest local vision model here. Slower to load, best on detailed screenshots. Needs 24 GB of memory or more.",
        licence: "Apache-2.0",
        model: VisionFile {
            url: "https://huggingface.co/ggml-org/Qwen2.5-VL-7B-Instruct-GGUF/resolve/main/Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf",
            bytes: 4_683_072_032,
            sha256: "9258bf05b12686d097ff3b6b18d968ab393649780aa2b3cd67fec43d50554392",
            file: "vision-qwen25vl7b.gguf",
        },
        projector: VisionFile {
            url: "https://huggingface.co/ggml-org/Qwen2.5-VL-7B-Instruct-GGUF/resolve/main/mmproj-Qwen2.5-VL-7B-Instruct-Q8_0.gguf",
            bytes: 853_119_712,
            sha256: "2ddb555391bae966e412deab9e07b58afa18bcc06930ba0f1c78a3695ab9e506",
            file: "vision-qwen25vl7b-projector.gguf",
        },
    },
];

pub fn profile(id: &str) -> Option<&'static VisionProfile> {
    PROFILES.iter().find(|entry| entry.id == id)
}

fn total_bytes(entry: &VisionProfile) -> u64 {
    entry.model.bytes + entry.projector.bytes
}

pub fn installed(id: &str) -> (bool, u64) {
    let Some(entry) = profile(id) else {
        return (false, 0);
    };
    let (model_done, model_have) =
        file_progress(&writer_dir().join(entry.model.file), entry.model.bytes);
    let (projector_done, projector_have) = file_progress(
        &writer_dir().join(entry.projector.file),
        entry.projector.bytes,
    );
    (model_done && projector_done, model_have + projector_have)
}

pub fn progress(id: &str) -> f32 {
    let Some(entry) = profile(id) else {
        return 0.0;
    };
    let (_, bytes) = installed(entry.id);
    let size = total_bytes(entry);
    if size == 0 {
        return 0.0;
    }
    (bytes as f32 / size as f32).min(1.0)
}

pub fn memory_bytes() -> u64 {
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
        0
    }
    #[cfg(not(windows))]
    {
        0
    }
}

fn compatible_for(bytes: u64, available: &dyn Fn(&str) -> bool) -> Option<&'static str> {
    for entry in &PROFILES {
        let needed = u64::from(entry.ram_gb).saturating_mul(1_000_000_000);
        if needed <= bytes.saturating_add(1_000_000_000) && available(entry.id) {
            return Some(entry.id);
        }
    }
    if bytes < LOW_MEMORY_BYTES {
        return None;
    }
    if bytes < HIGH_MEMORY_BYTES {
        Some("smolvlm2")
    } else {
        Some("qwen25vl3b")
    }
}

pub fn recommended_for(bytes: u64) -> Option<&'static str> {
    compatible_for(bytes, &|id| installed(id).0)
}

pub fn recommended() -> Option<&'static str> {
    recommended_for(memory_bytes())
}

pub fn selected() -> Option<&'static VisionProfile> {
    let chosen = crate::config::load().vision_model;
    if !chosen.is_empty() {
        if let Some(entry) = profile(&chosen) {
            if installed(entry.id).0 {
                return Some(entry);
            }
        }
    }
    if let Some(id) = recommended() {
        if let Some(entry) = profile(id) {
            if installed(entry.id).0 {
                return Some(entry);
            }
        }
    }
    PROFILES.iter().find(|entry| installed(entry.id).0)
}

pub fn available() -> bool {
    selected().is_some()
}

pub fn install(id: &str) -> Result<(), String> {
    let target =
        profile(id).ok_or_else(|| format!("there is no screen vision model called {id}"))?;
    if installed(target.id).0 {
        return Ok(());
    }
    if !reserve_download(target.id)? {
        return Ok(());
    }
    install_reserved(target.id)
}

/// Runs the vision download after `reserve_download` claimed the slot.
pub fn install_reserved(id: &'static str) -> Result<(), String> {
    let Some(target) = profile(id) else {
        release_download(id);
        return Err(format!("there is no screen vision model called {id}"));
    };
    let result = (|| {
        if installed(target.id).0 {
            return Ok(());
        }
        if server_binary().is_none() {
            download_runtime()?;
        }
        for file in [&target.model, &target.projector] {
            download_pinned(
                &writer_dir().join(file.file),
                file.url,
                file.bytes,
                file.sha256,
            )?;
        }
        Ok(())
    })();
    release_download(id);
    result
}

/// Installs the vision model this computer can run when none is ready yet, so
/// screen vision works right after AI Writer is set up.
pub fn auto_install() -> Option<Result<(), String>> {
    if selected().is_some() {
        return None;
    }
    let id = recommended()?;
    Some(install(id))
}

struct Running {
    id: &'static str,
    child: std::process::Child,
}

static SERVER: Mutex<Option<Running>> = Mutex::new(None);
static LAST_USE: Mutex<Option<Instant>> = Mutex::new(None);
static ERROR: Mutex<Option<String>> = Mutex::new(None);
static STARTING: AtomicBool = AtomicBool::new(false);
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
static REAPER: Once = Once::new();

fn healthy() -> bool {
    let request =
        format!("GET /health HTTP/1.1\r\nHost: {HOST}:{VISION_PORT}\r\nConnection: close\r\n\r\n");
    let Ok(mut stream) = TcpStream::connect((HOST, VISION_PORT)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut answer = String::new();
    stream.read_to_string(&mut answer).is_ok()
        && (answer.contains("200") || answer.contains("no slot available"))
}

fn touch() {
    if let Ok(mut slot) = LAST_USE.lock() {
        *slot = Some(Instant::now());
    }
}

fn idle_seconds() -> Option<u64> {
    LAST_USE
        .lock()
        .ok()
        .and_then(|slot| *slot)
        .map(|at| at.elapsed().as_secs())
}

pub fn stop() {
    if let Ok(mut slot) = SERVER.lock() {
        if let Some(mut running) = slot.take() {
            let _ = running.child.kill();
            let _ = running.child.wait();
        }
    }
}

fn tick() {
    let running = SERVER.lock().is_ok_and(|mut slot| {
        slot.as_mut()
            .is_some_and(|running| matches!(running.child.try_wait(), Ok(None)))
    });
    if !running {
        return;
    }
    let idle = idle_seconds().is_none_or(|seconds| seconds >= VISION_IDLE_SECONDS);
    let busy = crate::coordinator::busy() && IN_FLIGHT.load(Ordering::SeqCst) == 0;
    if idle || busy {
        stop();
    }
}

fn start_reaper() {
    REAPER.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("murmur-vision-reaper".to_string())
            .spawn(|| loop {
                std::thread::sleep(Duration::from_secs(5));
                tick();
            });
    });
}

fn spawn(target: &'static VisionProfile) -> Result<(), String> {
    let binary = server_binary()
        .ok_or_else(|| "the Murmur runtime is not installed; install a model again".to_string())?;
    let model = writer_dir().join(target.model.file);
    let projector = writer_dir().join(target.projector.file);
    if !model.is_file() || !projector.is_file() {
        return Err("the screen vision model files are missing; install it again".to_string());
    }
    stop();
    if TcpStream::connect((HOST, VISION_PORT)).is_ok() {
        return Err(format!(
            "port {VISION_PORT} is already in use by another program; close that program and try again"
        ));
    }
    let device = crate::config::load().writer_device.trim().to_string();
    let mut command = crate::quiet::command(&binary);
    if !device.is_empty() {
        command.args(["--device", &device]);
    }
    command
        .arg("-m")
        .arg(&model)
        .arg("--mmproj")
        .arg(&projector)
        .args([
            "-c",
            &VISION_CONTEXT.to_string(),
            "-ngl",
            &layers(),
            "--host",
            HOST,
            "--port",
            &VISION_PORT.to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(parent) = binary.parent() {
        command.current_dir(parent);
    }
    let child = command
        .spawn()
        .map_err(|error| format!("the screen vision model could not start: {error}"))?;
    if let Ok(mut slot) = SERVER.lock() {
        *slot = Some(Running {
            id: target.id,
            child,
        });
    }
    let deadline = Instant::now() + Duration::from_secs(90);
    while Instant::now() < deadline {
        if healthy() {
            if let Ok(mut slot) = ERROR.lock() {
                *slot = None;
            }
            return Ok(());
        }
        let exited = SERVER
            .lock()
            .map(|mut slot| {
                let Some(running) = slot.as_mut() else {
                    return true;
                };
                match running.child.try_wait() {
                    Ok(None) => false,
                    _ => {
                        *slot = None;
                        true
                    }
                }
            })
            .unwrap_or(true);
        if exited {
            return Err(
                "the screen vision model stopped while loading; this computer may not have enough memory for it"
                    .to_string(),
            );
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    stop();
    Err("the screen vision model took too long to start".to_string())
}

/// Starts the vision server in the background when it is installed and not
/// already running, so the first screen question does not pay the load time.
/// Does nothing when no vision model is installed.
pub fn warm() {
    if !available() {
        return;
    }
    let state = state();
    if state["ready"].as_bool() == Some(true) || state["loading"].as_bool() == Some(true) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("murmur-vision-warm".to_string())
        .spawn(|| {
            let _ = ensure();
        });
}

pub fn ensure() -> Result<&'static str, String> {
    let Some(target) = selected() else {
        return Err(
            "No screen vision model is installed. Install it in the app with \"See the screen in more detail\"."
                .to_string(),
        );
    };
    touch();
    start_reaper();
    let alive = SERVER.lock().ok().and_then(|mut slot| {
        slot.as_mut()
            .and_then(|running| matches!(running.child.try_wait(), Ok(None)).then_some(running.id))
    });
    if alive == Some(target.id) && healthy() {
        return Ok(target.id);
    }
    if let Ok(mut slot) = ERROR.lock() {
        *slot = None;
    }
    STARTING.store(true, Ordering::Relaxed);
    let result = spawn(target);
    STARTING.store(false, Ordering::Relaxed);
    if let Err(error) = &result {
        if let Ok(mut slot) = ERROR.lock() {
            *slot = Some(error.clone());
        }
    }
    result.map(|()| target.id)
}

pub fn chat(
    system: &str,
    prompt: &str,
    image_base64: &str,
    keep_going: impl Fn() -> bool,
) -> Result<String, String> {
    ensure()?;
    touch();
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    let result = stream_on(
        VISION_PORT,
        &request_body_vision(system, prompt, image_base64),
        keep_going,
        &mut |_| {},
    );
    IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    touch();
    result
}

pub fn state() -> serde_json::Value {
    let total = memory_bytes();
    let want = recommended_for(total);
    let active = selected().map(|entry| entry.id);
    let chosen = crate::config::load().vision_model;
    let rows: Vec<serde_json::Value> = PROFILES
        .iter()
        .map(|entry| {
            let (done, have) = installed(entry.id);
            serde_json::json!({
                "id": entry.id,
                "name": entry.name,
                "tag": entry.tag,
                "ram_gb": entry.ram_gb,
                "note": entry.note,
                "licence": entry.licence,
                "recommended": want == Some(entry.id),
                "installed": done,
                "download": downloading(entry.id) && !done,
                "progress": progress(entry.id),
                "bytes": have,
                "size": total_bytes(entry),
            })
        })
        .collect();
    let running = SERVER.lock().ok().and_then(|mut slot| {
        slot.as_mut()
            .and_then(|running| matches!(running.child.try_wait(), Ok(None)).then_some(running.id))
    });
    serde_json::json!({
        "available": active.is_some(),
        "selected": active,
        "chosen": chosen,
        "recommended": want,
        "ram_bytes": total,
        "profiles": rows,
        "active": running,
        "ready": running.is_some(),
        "loading": STARTING.load(Ordering::Relaxed),
        "idle_seconds": idle_seconds(),
        "error": ERROR.lock().ok().and_then(|slot| slot.clone()),
        "port": VISION_PORT,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn the_vision_table_pins_official_files_and_hashes() {
        assert_eq!(PROFILES.len(), 7);
        let mut ids = BTreeSet::new();
        let mut files = BTreeSet::new();
        for entry in &PROFILES {
            assert!(ids.insert(entry.id), "duplicate id {}", entry.id);
            assert!(!entry.note.is_empty());
            assert!(!entry.licence.is_empty());
            for file in [&entry.model, &entry.projector] {
                assert!(files.insert(file.file), "duplicate file {}", file.file);
                assert_eq!(file.sha256.len(), 64, "{}", entry.id);
                assert!(
                    file.sha256
                        .chars()
                        .all(|character| character.is_ascii_hexdigit()),
                    "{}",
                    entry.id
                );
                assert!(
                    file.url.starts_with("https://huggingface.co/ggml-org/"),
                    "{}",
                    entry.id
                );
                assert!(file.url.ends_with(".gguf"), "{}", entry.id);
                assert!(file.file.ends_with(".gguf"), "{}", entry.id);
                assert!(file.bytes > 0, "{}", entry.id);
            }
        }
        assert_eq!(
            total_bytes(profile("smolvlm2").expect("smolvlm2")),
            1_112_602_656 + 592_523_200
        );
        assert_eq!(
            total_bytes(profile("qwen25vl3b").expect("qwen25vl3b")),
            1_929_901_056 + 844_757_728
        );
        assert_eq!(
            total_bytes(profile("moondream2").expect("moondream2")),
            2_839_535_072 + 909_777_984
        );
        assert!(profile("nope").is_none());
    }

    #[test]
    fn the_recommendation_follows_installed_memory() {
        let none = |_id: &str| false;
        assert_eq!(compatible_for(0, &none), None);
        assert_eq!(compatible_for(7_999_999_999, &none), None);
        assert_eq!(compatible_for(8_000_000_000, &none), Some("smolvlm2"));
        assert_eq!(compatible_for(15_999_999_999, &none), Some("smolvlm2"));
        assert_eq!(compatible_for(16_000_000_000, &none), Some("qwen25vl3b"));
        assert_eq!(compatible_for(64_000_000_000, &none), Some("qwen25vl3b"));
    }

    #[test]
    fn an_installed_compatible_model_beats_a_download_suggestion() {
        let qwen = |id: &str| id == "qwen25vl3b";
        assert_eq!(compatible_for(15_999_999_999, &qwen), Some("qwen25vl3b"));
        assert_eq!(compatible_for(8_000_000_000, &qwen), Some("smolvlm2"));
        assert_eq!(compatible_for(4_000_000_000, &qwen), None);
        let small = |id: &str| id == "smolvlm2-500m";
        assert_eq!(compatible_for(4_000_000_000, &small), Some("smolvlm2-500m"));
    }

    #[cfg(windows)]
    #[test]
    fn the_machine_memory_is_read() {
        assert!(memory_bytes() > 0);
    }
}
