// SPDX-License-Identifier: AGPL-3.0-only
#![windows_subsystem = "windows"]

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::webview::{PermissionKind, PermissionResponse};
use tauri::{Manager, PhysicalPosition, PhysicalSize, RunEvent, Url, WebviewWindow};

mod companion;
mod input_watch;
mod island;
mod overlay;
mod presence;
mod surfaces;
mod theme;
use surfaces::place;
pub use surfaces::{fit_island, ISLAND_LIVE, ISLAND_OPTIONS};

const READY_TIMEOUT: Duration = Duration::from_secs(240);
const INSTANCE_PORT: u16 = 47_911;
const SERVER_PORT: u16 = 47_912;
const WAKE: &[u8] = b"dictate-show\n";

static INSTANCE: OnceLock<TcpListener> = OnceLock::new();

struct Engine(Mutex<Option<Child>>);

struct Address(Mutex<Option<(u16, String)>>);

fn main() {
    let listener = if let Some(listener) = claim_instance() {
        Some(listener)
    } else {
        if wake_running() {
            return;
        }
        let mut waited = 0;
        let mut found = None;
        while waited < 1200 && found.is_none() {
            std::thread::sleep(Duration::from_millis(200));
            waited += 200;
            if wake_running() {
                return;
            }
            found = claim_instance();
        }
        if found.is_none() {
            note("the window port is held by another program, so this copy opens alone");
        }
        found
    };
    if let Some(listener) = listener {
        let _ = INSTANCE.set(listener);
    }
    let app = tauri::Builder::default()
        .on_permission_request(|_webview, kind| match kind {
            PermissionKind::Microphone => PermissionResponse::Allow,
            _ => PermissionResponse::Default,
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .ok_or("the main window is missing")?;
            if std::env::args().any(|arg| arg == "--hidden") {
                let _ = window.hide();
            }
            app.manage(Engine(Mutex::new(None)));
            app.manage(Address(Mutex::new(None)));
            if let Err(error) = presence::install(app.handle()) {
                note(&format!("the tray presence is not available: {error}"));
            }
            island::listen(app.handle().clone());
            theme::apply(app.handle());
            input_watch::install(app.handle().clone());
            surfaces::watch_hits(app.handle().clone());
            lift_on_wake(app.handle().clone());
            let handle = app.handle().clone();
            let watcher = app.handle().clone();
            std::thread::spawn(move || watch_engine(watcher));
            std::thread::spawn(move || serve(handle, window));
            let live = app.handle().clone();
            std::thread::spawn(move || live_at_start(live));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            retry_engine,
            show_island,
            show_companion,
            hide_companion,
            companion_size,
            companion_visible,
            hide_island,
            open_folder,
            open_settings,
            overlay::overlay_show,
            overlay::overlay_clear,
            overlay::overlay_ready,
            island::island_focus,
            surfaces::surface_hit,
            theme::system_theme
        ])
        .build(tauri::generate_context!())
        .unwrap_or_else(|error| {
            eprintln!("cannot build the window: {error}");
            std::process::exit(1);
        });

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            stop(handle);
        }
    });
}

fn claim_instance() -> Option<TcpListener> {
    let listener = TcpListener::bind(("127.0.0.1", INSTANCE_PORT)).ok()?;
    no_inherit(&listener);
    Some(listener)
}

fn no_inherit(listener: &TcpListener) {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use std::os::windows::io::AsRawSocket;
        extern "system" {
            fn SetHandleInformation(object: *mut c_void, mask: u32, flags: u32) -> i32;
        }
        const HANDLE_FLAG_INHERIT: u32 = 1;
        let _ = unsafe {
            SetHandleInformation(
                listener.as_raw_socket() as *mut c_void,
                HANDLE_FLAG_INHERIT,
                0,
            )
        };
    }
    #[cfg(not(windows))]
    {
        let _ = listener;
    }
}

fn wake_running() -> bool {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", INSTANCE_PORT)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    if stream.write_all(WAKE).is_err() {
        return false;
    }
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .is_ok_and(|_| answer.starts_with("ok"))
}

fn lift_on_wake(handle: tauri::AppHandle) {
    let Some(listener) = INSTANCE.get() else {
        return;
    };
    let Ok(listener) = listener.try_clone() else {
        note(
            "the instance listener cannot be shared, so a second launch will not lift this window",
        );
        return;
    };
    no_inherit(&listener);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut line = String::new();
            let _ = stream.read_to_string(&mut line);
            if !line.starts_with("dictate-show") {
                continue;
            }
            let _ = stream.write_all(b"ok\n");
            let _ = stream.flush();
            match handle.get_webview_window("main") {
                Some(window) => {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
                None => note("a second launch found no main window to show"),
            }
        }
    });
}

fn serve(handle: tauri::AppHandle, window: WebviewWindow) {
    let (child, port, token) = match launch() {
        Ok(started) => started,
        Err(error) => {
            note(&error);
            return fail(&window);
        }
    };

    if let Some(engine) = handle.try_state::<Engine>() {
        if let Ok(mut slot) = engine.0.lock() {
            *slot = Some(child);
        }
    }

    if !ready(port) {
        note(&format!("the engine did not answer on port {port}"));
        stop(&handle);
        return fail(&window);
    }

    if let Some(address) = handle.try_state::<Address>() {
        if let Ok(mut slot) = address.0.lock() {
            *slot = Some((port, token.clone()));
        }
    }

    let _ = window.eval("document.documentElement.classList.add('leaving')");
    std::thread::sleep(Duration::from_millis(130));
    match Url::parse(&format!("http://127.0.0.1:{port}/#t={token}")) {
        Ok(url) => {
            if let Err(error) = window.navigate(url) {
                note(&format!("cannot open the app: {error}"));
                fail(&window);
            }
        }
        Err(error) => {
            note(&format!("cannot build the app address: {error}"));
            fail(&window);
        }
    }
    let overlay_handle = handle.clone();
    let _ = handle.run_on_main_thread(move || {
        if let Err(error) = overlay::prepare(&overlay_handle) {
            note(&format!("the overlay is not ready: {error}"));
        }
    });
}

pub fn undo_last(handle: &tauri::AppHandle) {
    let address = handle
        .try_state::<Address>()
        .and_then(|address| address.0.lock().ok().and_then(|slot| slot.clone()));
    let Some((port, token)) = address else {
        note("undo needs the engine address, which is not ready yet");
        return;
    };
    match post(port, &token, "/undo") {
        Ok(answer) => note(&format!("undo: {answer}")),
        Err(error) => note(&format!("undo: {error}")),
    }
}

#[tauri::command]
fn open_settings(handle: tauri::AppHandle, page: String) -> Result<(), String> {
    set_page(&handle, &page)
}

fn set_page(handle: &tauri::AppHandle, page: &str) -> Result<(), String> {
    let Some(window) = handle.get_webview_window("main") else {
        return Err("the main window is missing".to_string());
    };
    let hash = page.replace(['"', '\\'], "");
    window
        .eval(format!("location.hash = \"#/{hash}\";"))
        .map_err(|error| error.to_string())?;
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
    Ok(())
}

fn post(port: u16, token: &str, path: &str) -> Result<String, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|error| error.to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|error| error.to_string())?;
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .map_err(|error| error.to_string())?;
    Ok(answer.lines().last().unwrap_or("").trim().to_string())
}

fn live_at_start(handle: tauri::AppHandle) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        let address = handle
            .try_state::<Address>()
            .and_then(|address| address.0.lock().ok().and_then(|slot| slot.clone()));
        if let Some((port, token)) = address {
            let enabled = get(port, &token, "/settings")
                .ok()
                .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok())
                .and_then(|value| value.get("live_mode").and_then(serde_json::Value::as_bool))
                .unwrap_or(false);
            if enabled {
                crate::companion::listen(&handle, "center");
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn get(port: u16, token: &str, path: &str) -> Result<String, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|error| error.to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nx-dictate-token: {token}\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|error| error.to_string())?;
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .map_err(|error| error.to_string())?;
    answer
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
        .ok_or_else(|| "the engine sent no answer".to_string())
}

fn watch_engine(handle: tauri::AppHandle) {
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let exited = match handle.try_state::<Engine>() {
            Some(engine) => {
                let mut slot = engine
                    .0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                match slot.as_mut() {
                    Some(child) => match child.try_wait() {
                        Ok(Some(status)) => Some(status.success()),
                        Ok(None) => None,
                        Err(_) => Some(false),
                    },
                    None => None,
                }
            }
            None => None,
        };
        if let Some(success) = exited {
            if let Some(engine) = handle.try_state::<Engine>() {
                if let Ok(mut slot) = engine.0.lock() {
                    slot.take();
                }
            }
            if success {
                handle.exit(0);
                break;
            }
        }
    }
}

fn launch() -> Result<(Child, u16, String), String> {
    let token = fresh_token()?;
    if let Ok(child) = start(SERVER_PORT, &token) {
        Ok((child, SERVER_PORT, token))
    } else {
        let port = free_port()?;
        start(port, &token).map(|child| (child, port, token))
    }
}

fn start(port: u16, token: &str) -> Result<Child, String> {
    let mut child = spawn(port, token)?;
    if owned(port, token) {
        return Ok(child);
    }
    let _ = child.kill();
    let _ = child.wait();
    Err(format!("the engine did not answer on port {port}"))
}

fn spawn(port: u16, token: &str) -> Result<Child, String> {
    let log = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(std::env::temp_dir().join("dictate-engine.log"))
        .map_err(|error| format!("cannot write the engine log: {error}"))?;
    let mut command = Command::new(dictate_binary());
    command
        .arg("serve")
        .args(["--port", &port.to_string()])
        .env("DICTATE_TOKEN", token)
        .env("DICTATE_APP_PID", std::process::id().to_string())
        .env("DICTATE_APP_GUARD", "1")
        .stdin(Stdio::piped())
        .stdout(log.try_clone().map_err(|error| error.to_string())?)
        .stderr(log);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000 | 0x0000_0008);
    }

    command
        .spawn()
        .map_err(|error| format!("cannot start the engine: {error}"))
}

fn owned(port: u16, token: &str) -> bool {
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if settings_ready(port, token) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

fn settings_ready(port: u16, token: &str) -> bool {
    let mut stream = match TcpStream::connect(("127.0.0.1", port)) {
        Ok(stream) => stream,
        Err(_) => return false,
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let request = format!(
        "GET /settings HTTP/1.1\r\nHost: 127.0.0.1\r\nx-dictate-token: {token}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut response = String::new();
    if stream.read_to_string(&mut response).is_err() {
        return false;
    }
    response.starts_with("HTTP/1.1 200")
}

fn dictate_binary() -> PathBuf {
    let folder = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from));
    let name = if cfg!(windows) {
        "dictate.exe"
    } else {
        "dictate"
    };
    match folder {
        Some(folder) => {
            let beside = folder.join(name);
            if beside.is_file() {
                beside
            } else {
                PathBuf::from(name)
            }
        }
        None => PathBuf::from(name),
    }
}

fn free_port() -> Result<u16, String> {
    let listener =
        TcpListener::bind(("127.0.0.1", 0)).map_err(|error| format!("no free port: {error}"))?;
    listener
        .local_addr()
        .map(|address| address.port())
        .map_err(|error| error.to_string())
}

fn fresh_token() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).map_err(|_| "cannot generate a secure token".to_string())?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn ready(port: u16) -> bool {
    let deadline = Instant::now() + READY_TIMEOUT;
    while Instant::now() < deadline {
        if health_ready(port) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

fn health_ready(port: u16) -> bool {
    let mut stream = match TcpStream::connect(("127.0.0.1", port)) {
        Ok(stream) => stream,
        Err(_) => return false,
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let request = "GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut response = String::new();
    if stream.read_to_string(&mut response).is_err() {
        return false;
    }
    response.starts_with("HTTP/1.1 200")
}

#[tauri::command]
fn show_island(app: tauri::AppHandle, listen: Option<bool>) {
    if listen == Some(true) {
        crate::island::start(&app);
    } else {
        crate::island::show(&app);
    }
}

#[tauri::command]
fn show_companion(app: tauri::AppHandle, position: Option<String>) {
    let position = position.unwrap_or_else(|| "center".to_string());
    crate::companion::listen(&app, &position);
}

#[tauri::command]
fn hide_companion(app: tauri::AppHandle) {
    crate::companion::hide(&app);
}

#[tauri::command]
fn companion_size(app: tauri::AppHandle, open: bool) {
    crate::companion::fit(&app, open);
}

#[tauri::command]
fn companion_visible(app: tauri::AppHandle) -> bool {
    crate::companion::visible(&app)
}

#[tauri::command]
fn hide_island(app: tauri::AppHandle) {
    crate::island::hide(&app);
}

#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    let folder = std::path::PathBuf::from(path);
    if !folder.is_dir() {
        return Err("that folder does not exist".to_string());
    }
    #[cfg(target_os = "windows")]
    let spawned = std::process::Command::new("explorer").arg(&folder).spawn();
    #[cfg(target_os = "macos")]
    let spawned = std::process::Command::new("open").arg(&folder).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let spawned = std::process::Command::new("xdg-open").arg(&folder).spawn();
    spawned.map(|_| ()).map_err(|error| error.to_string())
}

#[tauri::command]
fn retry_engine(app: tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = window.set_min_size(Some(tauri::Size::Logical(tauri::LogicalSize::new(
        900.0, 620.0,
    ))));
    let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(1180.0, 820.0)));
    let _ = window.center();
    let handle = app.clone();
    std::thread::spawn(move || serve(handle, window));
}

fn fail(window: &WebviewWindow) {
    let _ = window.set_min_size(Some(tauri::Size::Logical(tauri::LogicalSize::new(
        420.0, 260.0,
    ))));
    let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(420.0, 260.0)));
    let _ = window.center();
    let local = if cfg!(windows) {
        "http://tauri.localhost/failed.html"
    } else {
        "tauri://localhost/failed.html"
    };
    if let Ok(url) = Url::parse(local) {
        if window.navigate(url).is_ok() {
            return;
        }
    }
    let Ok(mut url) = window.url() else {
        return;
    };
    url.set_path("/failed.html");
    let _ = window.navigate(url);
}

fn stop(handle: &tauri::AppHandle) {
    if let Some(engine) = handle.try_state::<Engine>() {
        if let Ok(mut slot) = engine.0.lock() {
            if let Some(mut child) = slot.take() {
                drop(child.stdin.take());
                let deadline = Instant::now() + Duration::from_millis(600);
                loop {
                    match child.try_wait() {
                        Ok(Some(_)) => break,
                        _ if Instant::now() >= deadline => {
                            let _ = child.kill();
                            let _ = child.wait();
                            break;
                        }
                        _ => std::thread::sleep(Duration::from_millis(40)),
                    }
                }
            }
        }
    }
}

fn note(line: &str) {
    let path = std::env::temp_dir().join("dictate.log");
    let stamp = now();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{stamp} {line}");
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_window_config_carries_a_content_security_policy() {
        let config =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tauri.conf.json"))
                .expect("the window config reads");
        assert!(
            !config.contains("\"csp\": null"),
            "the window allows any script"
        );
        assert!(
            config.contains("default-src 'self'"),
            "the policy names its default"
        );
        assert!(
            config.contains("object-src 'none'"),
            "the policy blocks plugins"
        );
        assert!(
            config.contains("frame-ancestors 'none'"),
            "the policy blocks framing"
        );
    }
}
