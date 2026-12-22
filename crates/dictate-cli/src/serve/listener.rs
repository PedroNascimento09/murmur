// SPDX-License-Identifier: AGPL-3.0-only
use std::fs;
use std::io::Read;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::http::respond_json;
use super::session::Session;
use super::{handle, Flow};

pub struct Server {
    pub address: String,
    pub token: String,
}

impl Server {
    pub fn app_url(&self) -> String {
        format!("{}/#t={}", self.address, self.token)
    }
}

pub fn address_path() -> PathBuf {
    crate::config::data_root().join("address.json")
}

fn write_address(port: u16, token: &str) {
    let path = address_path();
    let Some(root) = path.parent() else {
        return;
    };
    let _ = fs::create_dir_all(root);
    let text = serde_json::json!({ "port": port, "token": token }).to_string();
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        if let Ok(mut file) = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)
        {
            let _ = file.write_all(text.as_bytes());
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
    }
    #[cfg(not(unix))]
    {
        let _ = fs::write(&path, text);
        restrict_owner_only(&path);
    }
}

#[cfg(windows)]
fn restrict_owner_only(path: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let Ok(user) = std::env::var("USERNAME") else {
        return;
    };
    if user.is_empty() || user.contains(['&', '|', '>', '<', '^', '%']) {
        return;
    }
    let _ = Command::new("icacls")
        .arg(path)
        .arg("/inheritance:r")
        .arg("/grant:r")
        .arg(format!("{user}:F"))
        .creation_flags(0x0800_0000)
        .status();
}

fn warm(session: &Arc<Session>) {
    let session = Arc::clone(session);
    std::thread::spawn(move || {
        session.warm();
        session.mark_ready();
    });
}

pub fn start(
    port: u16,
    token: String,
    engine: String,
    stt: String,
    from: String,
) -> Result<Server, String> {
    if std::env::var("DICTATE_APP_GUARD").is_ok() {
        exit_with_parent();
    }
    let session = Arc::new(Session::open(engine, stt, from)?);
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|error| format!("cannot bind 127.0.0.1:{port}: {error}"))?;
    let address = format!("http://127.0.0.1:{port}");
    super::power::spawn(Arc::clone(&session));
    {
        let shared = token.clone();
        let listening = Arc::clone(&session);
        std::thread::spawn(move || listen(listener, shared, port, listening));
    }
    std::thread::spawn(|| {
        let _ = crate::devices::detect();
    });
    crate::reminders::start();
    crate::eyes::start();
    crate::coordinator::observe();
    warm(&session);
    write_address(port, &token);
    println!("listening on {address}");
    if std::env::var_os("DICTATE_APP_GUARD").is_none() {
        println!("  token      {token}");
    }
    {
        let chosen = session.chosen();
        println!("  engine     {} on {}", session.engine_id(), chosen.stt);
        println!("  language   {}", chosen.from);
    }
    println!("  input      16 kHz mono wav, POST /dictate");
    Ok(Server { address, token })
}

pub fn run(
    port: u16,
    token: String,
    engine: String,
    stt: String,
    from: String,
) -> Result<(), String> {
    let server = start(port, token, engine, stt, from)?;
    if std::env::var_os("DICTATE_APP_GUARD").is_some() {
        println!("  api        {}", server.address);
    } else {
        println!("  api        {}", server.app_url());
    }
    loop {
        std::thread::park();
    }
}

fn exit_with_parent() {
    std::thread::spawn(|| {
        let mut sink = [0u8; 64];
        let mut stdin = std::io::stdin();
        while matches!(stdin.read(&mut sink), Ok(read) if read > 0) {}
        leave();
    });
}

fn leave() -> ! {
    crate::generate::stop();
    std::process::exit(0);
}

static OPEN: AtomicUsize = AtomicUsize::new(0);
const MAX_OPEN: usize = 64;

struct Open;

impl Drop for Open {
    fn drop(&mut self) {
        OPEN.fetch_sub(1, Ordering::Relaxed);
    }
}

fn listen(listener: TcpListener, token: String, port: u16, session: Arc<Session>) {
    let started = Instant::now();
    for stream in listener.incoming() {
        let mut stream = match stream {
            Ok(stream) => stream,
            Err(error) => {
                eprintln!("accept failed: {error}");
                continue;
            }
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
        if OPEN.fetch_add(1, Ordering::Relaxed) >= MAX_OPEN {
            OPEN.fetch_sub(1, Ordering::Relaxed);
            let _ = respond_json(
                &mut stream,
                "503 Service Unavailable",
                "{\"error\":\"too many open connections\"}",
            );
            continue;
        }
        let open = Open;
        let token = token.clone();
        let session = Arc::clone(&session);
        std::thread::spawn(move || {
            let _open = open;
            match handle(&mut stream, &token, port, &session, started) {
                Ok(Flow::Serve) => {}
                Ok(Flow::Stop) => leave(),
                Err(error) => eprintln!("request failed: {error}"),
            }
        });
    }
}
