// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

pub(super) fn serve_command(args: &[String]) -> Result<(), String> {
    let stored = config::load();
    let mut port = stored.port;
    let mut token = None;
    let mut engine = stored.engine.clone();
    let mut stt = stored.stt.clone();
    let mut from = stored.from.clone();
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "--from" => {
                index += 1;
                from = args.get(index).cloned().ok_or("--from needs a value")?;
            }
            "--port" => {
                index += 1;
                port = args
                    .get(index)
                    .ok_or("--port needs a value")?
                    .parse()
                    .map_err(|_| "port must be a number".to_string())?;
            }
            "--token" => {
                index += 1;
                token = Some(args.get(index).ok_or("--token needs a value")?.clone());
            }
            "--engine" => {
                index += 1;
                engine = args.get(index).cloned().ok_or("--engine needs a value")?;
            }
            "--stt" => {
                index += 1;
                stt = args.get(index).cloned().ok_or("--stt needs a value")?;
            }
            other => return Err(format!("unknown option: {other}")),
        }
        index += 1;
    }

    set_language(&from)?;
    config::check_stt(&stt)?;
    let token = match token {
        Some(token) => token,
        None => match std::env::var("DICTATE_TOKEN") {
            Ok(token) if !token.trim().is_empty() => token,
            _ => serve::new_token()?,
        },
    };
    serve::run(port, token, engine, stt, from)
}

pub(super) fn update_command(args: &[String]) -> Result<(), String> {
    let mut check = false;
    let mut rollback = false;
    for argument in args {
        match argument.as_str() {
            "--check" => check = true,
            "--rollback" => rollback = true,
            other => return Err(format!("unknown option: {other}")),
        }
    }
    if check && rollback {
        return Err("choose either --check or --rollback".to_string());
    }
    if rollback {
        update::rollback()?;
        println!("  restoring the previous version one second after this exits");
        return Ok(());
    }

    let latest = update::latest()?;
    if !update::is_newer(VERSION, &latest.version) {
        println!(
            "murmur {VERSION} is up to date, the latest release is {}",
            latest.version
        );
        return Ok(());
    }

    println!("murmur {VERSION} can update to {}", latest.version);
    if !latest.notes_url.is_empty() {
        println!("  notes      {}", latest.notes_url);
    }
    if check {
        return Ok(());
    }

    let staging = update::install(&latest)?;
    println!("  staged     {}", staging.display());
    update::schedule_replacement(&staging)?;
    println!("  replacing every program one second after this exits");
    Ok(())
}

pub(super) fn app_command(args: &[String]) -> Result<(), String> {
    let stored = config::load();
    let mut engine = stored.engine.clone();
    let mut stt = stored.stt.clone();
    let mut from = stored.from.clone();
    let mut hidden = false;
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "--hidden" => hidden = true,
            "--from" => {
                index += 1;
                from = args.get(index).cloned().ok_or("--from needs a value")?;
            }
            "--port" => return Err(
                "the Murmur window picks its own port; use murmur serve --port for the local api"
                    .to_string(),
            ),
            "--engine" => {
                index += 1;
                engine = args.get(index).cloned().ok_or("--engine needs a value")?;
            }
            "--stt" => {
                index += 1;
                stt = args.get(index).cloned().ok_or("--stt needs a value")?;
            }
            other => return Err(format!("unknown option: {other}")),
        }
        index += 1;
    }

    set_language(&from)?;
    config::check_stt(&stt)?;
    let mut current = config::load();
    if current.engine != engine || current.stt != stt || current.from != from {
        current.engine = engine;
        current.stt = stt;
        current.from = from;
        config::save(&current)?;
    }

    let window = install::window_binary().ok_or_else(|| {
        "the Dictate window is not beside this program; install the latest release".to_string()
    })?;
    let mut command = crate::quiet::command(&window);
    if hidden || stored.start_hidden {
        command.arg("--hidden");
    }
    command
        .spawn()
        .map_err(|error| format!("cannot open {}: {error}", window.display()))?;
    Ok(())
}
