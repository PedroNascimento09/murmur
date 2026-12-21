// SPDX-License-Identifier: AGPL-3.0-only

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};

use super::*;

const WAIT_LIMIT: u32 = 30;

pub(super) fn check_script_paths(paths: &[&Path]) -> Result<(), String> {
    let forbidden: &[char] = if cfg!(target_os = "windows") {
        &['"', '%', '&', '|', '<', '>', '^', '!', '\r', '\n', '\0']
    } else {
        &['\'', '\r', '\n', '\0']
    };
    for path in paths {
        if path
            .to_string_lossy()
            .chars()
            .any(|ch| forbidden.contains(&ch))
        {
            return Err(format!(
                "the update cannot continue from a path with characters the replacement script cannot handle: {}",
                path.display()
            ));
        }
    }
    Ok(())
}

static STAGED: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

pub fn remember_stage(staging: &Path) {
    let mut slot = STAGED
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    *slot = Some(staging.to_path_buf());
}

fn wait_block(name: &str, pid: u32) -> String {
    format!(
        ":dictate_wait_{name}\r\n\
         for /f \"tokens=2 delims=,\" %%P in ('tasklist /FI \"PID eq {pid}\" /FO CSV /NH 2^>nul') do if \"%%~P\"==\"{pid}\" goto dictate_up_{name}\r\n\
         goto dictate_after_{name}\r\n\
         :dictate_up_{name}\r\n\
         set /a WAIT+=1\r\n\
         if %WAIT% GEQ {WAIT_LIMIT} goto dictate_timeout\r\n\
         ping -n 2 127.0.0.1 >nul\r\n\
         goto dictate_wait_{name}\r\n\
         :dictate_after_{name}\r\n"
    )
}

fn start_line(restart: &Path) -> String {
    let args = restart_args(restart);
    if args.is_empty() {
        format!("start \"\" \"{}\"\r\n", restart.display())
    } else {
        format!("start \"\" \"{}\" {args}\r\n", restart.display())
    }
}

fn restore_block(from: &Path, to: &Path, old: &Path, index: usize) -> String {
    format!(
        "if exist \"{old}\" goto dictate_restore_old_{index}\r\n\
         if not exist \"{from}\" call :dictate_drop \"{to}\"\r\n\
         goto dictate_restore_next_{index}\r\n\
         :dictate_restore_old_{index}\r\n\
         call :dictate_drop \"{to}\"\r\n\
         move /y \"{old}\" \"{to}\" >nul 2>nul\r\n\
         :dictate_restore_next_{index}\r\n",
        old = old.display(),
        from = from.display(),
        to = to.display()
    )
}

pub fn replacement_script(
    pid: u32,
    app_pid: Option<u32>,
    staging: &Path,
    install: &Path,
    restart: &Path,
) -> String {
    let mut script = String::from("@echo off\r\nsetlocal\r\nset \"WAIT=0\"\r\n");
    script.push_str(&wait_block("engine", pid));
    if let Some(app_pid) = app_pid {
        script.push_str("set \"WAIT=0\"\r\n");
        script.push_str(&wait_block("app", app_pid));
    }
    let payload = payloads(staging, install);
    for (index, (from, to)) in payload.iter().enumerate() {
        let old = format!("{}.old", to.display());
        script.push_str(&format!(
            "if exist \"{old}\" rmdir /s /q \"{old}\" >nul 2>nul\r\n\
             if exist \"{old}\" del /f /q \"{old}\" >nul 2>nul\r\n\
             if not exist \"{to}\" goto dictate_place_{index}\r\n\
             move /y \"{to}\" \"{old}\" >nul 2>nul\r\n\
             if errorlevel 1 goto dictate_restore\r\n\
             :dictate_place_{index}\r\n\
             move /y \"{from}\" \"{to}\" >nul 2>nul\r\n\
             if errorlevel 1 goto dictate_restore\r\n",
            from = from.display(),
            to = to.display(),
        ));
    }
    for (_, to) in &payload {
        let old = format!("{}.old", to.display());
        script.push_str(&format!(
            "if exist \"{old}\" rmdir /s /q \"{old}\" >nul 2>nul\r\n\
             if exist \"{old}\" del /f /q \"{old}\" >nul 2>nul\r\n"
        ));
    }
    script.push_str(&format!(
        "rmdir /s /q \"{}\" >nul 2>nul\r\n",
        staging.display()
    ));
    script.push_str(&start_line(restart));
    script.push_str("del /f /q \"%~f0\" >nul 2>nul\r\nexit /b 0\r\n\r\n:dictate_restore\r\n");
    script.push_str(">>\"%TEMP%\\dictate-update.log\" echo %date% %time% update failed, restoring the previous version\r\n");
    for (index, (from, to)) in payload.iter().enumerate() {
        let old = PathBuf::from(format!("{}.old", to.display()));
        script.push_str(&restore_block(from, to, &old, index));
    }
    script.push_str(&format!(
        "rmdir /s /q \"{}\" >nul 2>nul\r\n",
        staging.display()
    ));
    script.push_str(&start_line(restart));
    script.push_str("del /f /q \"%~f0\" >nul 2>nul\r\nexit /b 1\r\n\r\n:dictate_timeout\r\n");
    script.push_str(">>\"%TEMP%\\dictate-update.log\" echo %date% %time% update timed out\r\n");
    script.push_str("del /f /q \"%~f0\" >nul 2>nul\r\nexit /b 1\r\n\r\n:dictate_drop\r\n");
    script.push_str("if exist \"%~1\" rmdir /s /q \"%~1\" >nul 2>nul\r\nif exist \"%~1\" del /f /q \"%~1\" >nul 2>nul\r\nexit /b 0\r\n");
    script
}
pub fn unix_replacement_script(
    pid: u32,
    app_pid: Option<u32>,
    staging: &Path,
    install: &Path,
    restart: &Path,
) -> String {
    let mut script = String::from("#!/bin/sh\n");
    script.push_str(&format!(
        "while kill -0 {pid} 2>/dev/null; do sleep 1; done\n"
    ));
    if let Some(app_pid) = app_pid {
        script.push_str(&format!(
            "while kill -0 {app_pid} 2>/dev/null; do sleep 1; done\n"
        ));
    }
    for (from, to) in payloads(staging, install) {
        script.push_str(&format!(
            "rm -rf '{}'\nmv -f '{}' '{}'\n",
            to.display(),
            from.display(),
            to.display()
        ));
    }
    let args = restart_args(restart);
    if args.is_empty() {
        script.push_str(&format!(
            "nohup '{}' >/dev/null 2>&1 &\n",
            restart.display()
        ));
    } else {
        script.push_str(&format!(
            "nohup '{}' {args} >/dev/null 2>&1 &\n",
            restart.display()
        ));
    }
    script
}
fn install_folder() -> Result<(PathBuf, PathBuf), String> {
    let current = std::env::current_exe().map_err(|error| error.to_string())?;
    let install = current
        .parent()
        .ok_or_else(|| format!("{} has no folder", current.display()))?
        .to_path_buf();
    Ok((current, install))
}

fn spawn_script(staging: &Path, restart: &Path) -> Result<PathBuf, String> {
    let install = restart
        .parent()
        .ok_or_else(|| format!("{} has no folder", restart.display()))?
        .to_path_buf();
    check_script_paths(&[staging, &install, restart])?;
    let extension = if cfg!(target_os = "windows") {
        "cmd"
    } else {
        "sh"
    };
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let script = std::env::temp_dir().join(format!(
        "dictate-update-{}-{nonce}.{extension}",
        std::process::id()
    ));
    let app_pid = std::env::var("DICTATE_APP_PID")
        .ok()
        .and_then(|value| value.trim().parse::<u32>().ok());
    let body = if cfg!(target_os = "windows") {
        replacement_script(std::process::id(), app_pid, staging, &install, restart)
    } else {
        unix_replacement_script(std::process::id(), app_pid, staging, &install, restart)
    };
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&script)
        .map_err(|error| format!("cannot create the replacement script: {error}"))?;
    if let Err(error) = file.write_all(body.as_bytes()) {
        let _ = fs::remove_file(&script);
        return Err(format!("cannot write the replacement script: {error}"));
    }
    let program = if cfg!(target_os = "windows") {
        "cmd"
    } else {
        "sh"
    };
    let mut command = crate::quiet::command(program);
    if cfg!(target_os = "windows") {
        command.arg("/c");
    }
    command
        .arg(&script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("cannot start the replacement: {error}"))?;
    Ok(script)
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    if from.is_dir() {
        fs::create_dir_all(to).map_err(|error| format!("{}: {error}", to.display()))?;
        let entries = fs::read_dir(from).map_err(|error| format!("{}: {error}", from.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| error.to_string())?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else {
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        fs::copy(from, to).map_err(|error| format!("{}: {error}", from.display()))?;
    }
    Ok(())
}

fn remember_previous(staging: &Path, install: &Path) -> Result<(), String> {
    let backup = install.join("dictate.previous");
    if backup.exists() {
        if backup.is_dir() {
            fs::remove_dir_all(&backup)
                .map_err(|error| format!("{}: {error}", backup.display()))?;
        } else {
            fs::remove_file(&backup).map_err(|error| format!("{}: {error}", backup.display()))?;
        }
    }
    fs::create_dir_all(&backup).map_err(|error| format!("{}: {error}", backup.display()))?;
    for (_, to) in payloads(staging, install) {
        if to.is_dir() {
            let name = to
                .file_name()
                .ok_or_else(|| format!("{} has no name", to.display()))?;
            copy_tree(&to, &backup.join(name))?;
        } else if to.is_file() {
            let name = to
                .file_name()
                .ok_or_else(|| format!("{} has no name", to.display()))?;
            fs::copy(&to, backup.join(name))
                .map_err(|error| format!("{}: {error}", to.display()))?;
        }
    }
    Ok(())
}

pub(super) fn restart_path(current: &Path, app_launched: bool) -> PathBuf {
    if app_launched {
        if let Some(parent) = current.parent() {
            let window = parent.join(app_name());
            if window.is_file() {
                return window;
            }
        }
    }
    current.to_path_buf()
}

pub fn schedule_replacement(staging: &Path) -> Result<PathBuf, String> {
    let (current, install) = install_folder()?;
    let restart = restart_path(&current, std::env::var_os("DICTATE_APP_PID").is_some());
    if let Err(error) = remember_previous(staging, &install) {
        eprintln!("update: could not keep the previous version: {error}");
    }
    spawn_script(staging, &restart)
}

pub fn rollback() -> Result<(), String> {
    let (current, install) = install_folder()?;
    let backup = install.join("dictate.previous");
    if !backup.is_dir()
        || !payloads(&backup, &install)
            .iter()
            .any(|(from, _)| from.exists())
    {
        return Err("there is no previous version to restore".to_string());
    }
    spawn_script(&backup, &current)?;
    Ok(())
}

pub fn restart() -> Result<(), String> {
    let staging = STAGED
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
        .ok_or_else(|| "no update has been prepared yet".to_string())?;
    schedule_replacement(&staging)?;
    Ok(())
}
