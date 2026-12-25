// SPDX-License-Identifier: AGPL-3.0-only
#![cfg_attr(windows, windows_subsystem = "windows")]
use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dictate_core::{EchoEngine, Engine};

mod activity;
mod autostart_cmd;
mod chunk;
mod cleanup;
mod cli_extra;
mod clipboard;
mod commands;
mod computer_audio;
mod config;
mod config_cmd;
mod coordinator;
mod demo;
mod desktop;
mod devices;
mod dictate;
mod doctor;
mod early_intent;
mod eyes;
mod finish;
mod generate;
mod history;
mod hygiene;
mod inference;
mod inline;
mod insert;
mod install;
mod intelligence;
mod language;
mod mcp;
mod memory;
mod models;
mod notes;
mod pc;
mod perf;
mod pointer;
mod quiet;
mod refine;
mod reflex;
mod reminders;
mod screen;
mod secure;
mod serve;
mod sidecar;
mod skills;
mod snippets;
mod style;
mod task;
mod task_undo;
mod transfer;
mod ui_sounds;
mod update;
mod vad;
mod vision;
mod writer;

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const ENGINE_LATENCY_MS: u32 = 1_500;

fn main() -> ExitCode {
    let sessions = dictate_core::sessions::Log::default_log();
    dictate_core::sessions::install_hook(sessions.clone());
    let session = sessions.begin();
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("serve") {
        hygiene::start();
    }
    let outcome = match args.first().map(String::as_str) {
        Some("app") => cli_extra::app_command(&args[1..]),
        Some("serve") => cli_extra::serve_command(&args[1..]),
        Some("undo") => undo_command(),
        Some("autostart") => autostart_cmd::command(&args[1..]),
        Some("update") => cli_extra::update_command(&args[1..]),
        Some("config") => config_cmd::command(&args[1..]),
        Some("doctor") => doctor::command(),
        Some("mcp") => mcp::command(),
        Some("demo") => demo::command(),
        Some("snippet") => snippets::command(&args[1..]),
        Some("models") => models_command(&args[1..]),
        Some("--version" | "-V") => {
            println!("murmur {VERSION}");
            Ok(())
        }
        Some("--help" | "-h") | None => {
            print_help();
            Ok(())
        }
        Some(other) => Err(format!("unknown command: {other}")),
    };

    session.finish();
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn print_help() {
    println!("murmur {VERSION} - local dictation with post-processing and Murmur");
    println!();
    println!("usage: murmur <command>");
    println!();
    println!("commands:");
    println!("  app                          open the Murmur window");
    println!("  serve [--port N] [--token T] local authenticated api on 127.0.0.1");
    println!("  undo                         take back what the last dictation wrote");
    println!("  autostart [on|off]           start Murmur when you sign in");
    println!(
        "  snippet add|list|remove [cue] [text]  say a cue and Murmur types the phrase you saved"
    );
    println!(
        "  config [--stt ID] [--from X] [--port N]  show or write the defaults in the config file"
    );
    println!("  models [list|use ID|remove ID]  list, pick or delete a local model");
    println!("  doctor                         check engine, models, microphone and writer, and name each fix");
    println!("  demo                           try Murmur with no model and no key: instant commands plus Notepad");
    println!(
        "  mcp                            let other agents on this computer use Murmur over stdio"
    );
    println!("  update [--check|--rollback]  check, install or restore the previous release");
    println!();
    println!("audio never leaves this machine.");
}

pub(crate) fn set_language(from: &str) -> Result<(), String> {
    if !config::check_language(from) {
        return Err(format!(
            "--from needs a two letter language code, got {from}"
        ));
    }
    Ok(())
}

pub(crate) fn build_engine(name: &str, stt: &str) -> Result<Box<dyn Engine>, String> {
    match name {
        "echo" => Ok(Box::new(EchoEngine::new("echo", ENGINE_LATENCY_MS, 1.0))),
        "cascade" => spawn_sidecar("DICTATE_CASCADE_DIR", &crate::models::cascade_dir(), stt),
        other => Err(format!("unknown engine: {other}, expected echo or cascade")),
    }
}

fn spawn_sidecar(variable: &str, fallback: &Path, stt: &str) -> Result<Box<dyn Engine>, String> {
    let dir = env::var(variable)
        .map(PathBuf::from)
        .unwrap_or_else(|_| fallback.to_path_buf());
    let engine = sidecar::SidecarEngine::spawn_for(&dir, stt).map_err(|error| error.to_string())?;
    Ok(Box::new(engine))
}

fn models_command(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None | Some("list") => {
            for model in crate::models::status() {
                let state = if model.installed {
                    "installed"
                } else {
                    "missing  "
                };
                println!("{state}  {:28}  {}", model.id, model.name);
            }
            if let Some(installing) = crate::models::installing() {
                println!("downloading {installing}");
            }
            Ok(())
        }
        Some("remove") => {
            let id = args.get(1).ok_or("remove needs a model id")?;
            crate::models::remove(id)?;
            println!("removed {id}");
            Ok(())
        }
        Some("use") => {
            let id = args.get(1).ok_or("use needs a model id")?;
            if crate::generate::model(id).is_some() {
                crate::generate::set_active(id)?;
            } else {
                crate::config::check_stt(id)?;
                let mut config = config::load();
                config.stt = id.to_string();
                config::save(&config)?;
            }
            println!("using {id}");
            Ok(())
        }
        Some(other) => Err(format!("unknown models action: {other}")),
    }
}

fn undo_command() -> Result<(), String> {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    let text = std::fs::read_to_string(serve::address_path()).map_err(|_| {
        "Murmur is not running, so there is no dictation to undo. Start Murmur and dictate first."
            .to_string()
    })?;
    let address: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| "the running address is unreadable".to_string())?;
    let port = address
        .get("port")
        .and_then(serde_json::Value::as_u64)
        .and_then(|port| u16::try_from(port).ok())
        .ok_or_else(|| "the running address is unreadable".to_string())?;
    let token = address
        .get("token")
        .and_then(serde_json::Value::as_str)
        .filter(|token| !token.is_empty())
        .ok_or_else(|| "the running address carries no token".to_string())?;
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|_| "Murmur is not answering, so there is no dictation to undo.".to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let request = format!("POST /undo HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|error| error.to_string())?;
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .map_err(|error| error.to_string())?;
    if answer.starts_with("HTTP/1.1 200") {
        println!("undone");
        Ok(())
    } else {
        Err(answer
            .lines()
            .last()
            .unwrap_or("undo failed")
            .trim()
            .to_string())
    }
}
