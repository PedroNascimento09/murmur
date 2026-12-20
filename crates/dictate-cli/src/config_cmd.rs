// SPDX-License-Identifier: AGPL-3.0-only
use crate::{config, set_language, update};

pub(crate) fn command(args: &[String]) -> Result<(), String> {
    let mut config = config::load();
    let mut written = false;
    let mut index = 0;
    while index < args.len() {
        let option = args[index].as_str();
        index += 1;
        let value = args
            .get(index)
            .cloned()
            .ok_or(format!("{option} needs a value"))?;
        match option {
            "--engine" => config.engine = value,
            "--stt" => {
                config::check_stt(&value)?;
                config.stt = value;
            }
            "--inference" => config.inference = crate::inference::check(&value)?,
            "--vad" => config.vad = crate::vad::check(&value)?,
            "--microphone" => config.microphone = config::check_microphone(&value)?,
            "--always-on" => config.always_on = flag(&value, "always on")?,
            "--trailing-space" => config.trailing_space = flag(&value, "the trailing space")?,
            "--submit" => config.submit = flag(&value, "sent")?,
            "--mute" => config.mute_playing = flag(&value, "muting what plays")?,
            "--dictate" => config.dictation_enabled = flag(&value, "dictation")?,
            "--remove-fillers" => config.remove_fillers = flag(&value, "removing fillers")?,
            "--corrections" => config.apply_corrections = flag(&value, "corrections")?,
            "--keep-terms" => config.preserve_technical = flag(&value, "keeping technical terms")?,
            "--echo-cancel" => config.echo_cancel = flag(&value, "echo cancellation")?,
            "--compact-island" => config.compact_island = flag(&value, "a compact island")?,
            "--hold-threshold" => {
                let ms: u32 = value
                    .trim_end_matches("ms")
                    .parse()
                    .map_err(|_| "the tap threshold is a number of milliseconds".to_string())?;
                if ms > 5_000 {
                    return Err("a tap is at most five seconds".to_string());
                }
                config.hold_threshold_ms = ms;
            }
            "--tap-record" => config.tap_records = flag(&value, "tap to record")?,
            "--insert" => config.insert_mode = crate::insert::check_mode(&value)?,
            "--start-hidden" => config.start_hidden = flag(&value, "starting hidden")?,
            "--fillers" => {
                let mut kept: Vec<String> = Vec::new();
                for filler in value.split(',') {
                    if filler.trim().is_empty() {
                        continue;
                    }
                    let word = crate::cleanup::check_filler(filler)?;
                    if !kept.contains(&word) {
                        kept.push(word);
                    }
                }
                config.fillers = kept;
            }
            "--from" => {
                let code = value.trim().to_ascii_lowercase();
                if !config::check_language(&code) {
                    return Err("--from needs a two letter language code".to_string());
                }
                config.from = code;
            }
            "--languages" => {
                config.languages = crate::language::check_list(&crate::language::split(&value))?
            }
            "--auto-language" => config.auto_language = flag(&value, "language detection")?,
            "--shortcut" => config.shortcut = dictate_core::Shortcut::parse(&value)?.text(),
            "--port" => {
                config.port = value
                    .parse()
                    .map_err(|_| "port must be a number".to_string())?
            }
            "--channel" => config.update_channel = update::check_channel(&value)?,
            "--chunk" => {
                let seconds: u32 = value
                    .trim_end_matches('s')
                    .parse()
                    .map_err(|_| "seconds must be a number".to_string())?;
                config.chunk = crate::chunk::check(seconds)?;
            }
            "--device" => {
                let number: usize = value
                    .parse()
                    .map_err(|_| "device must be a number".to_string())?;
                config.device = Some(number);
            }
            "--hf-token" => {
                if value.trim().is_empty() {
                    dictate_core::settings::clear_secret("hf_token")?;
                    config.hf_token.clear();
                } else {
                    config.hf_token = value;
                }
            }
            "--show" => {}
            other => return Err(format!("unknown option: {other}")),
        }
        written = true;
    }

    if written {
        let path = config::save(&config)?;
        println!("written to {}", path.display());
    }
    set_language(&config.from).ok();
    println!("engine       {}", config.engine);
    println!("recogniser   {}", config.stt);
    println!("language     {}", config.from);
    println!("port         {}", config.port);
    println!("style        {}", display(&config.style));
    println!("shortcut     {}", config.shortcut);
    println!("hands free   {}", config.hands_free);
    println!("insert       {}", config.insert_mode);
    println!("inference    {}", config.inference);
    println!("vad          {}", config.vad);
    println!("config file  {}", config::path().display());
    Ok(())
}

fn flag(value: &str, label: &str) -> Result<bool, String> {
    match value {
        "on" | "true" | "yes" => Ok(true),
        "off" | "false" | "no" => Ok(false),
        _ => Err(format!("{label} is either on or off")),
    }
}

fn display(value: &str) -> &str {
    if value.is_empty() {
        "off"
    } else {
        value
    }
}
