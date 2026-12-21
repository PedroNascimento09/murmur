// SPDX-License-Identifier: AGPL-3.0-only
#![allow(dead_code)]
mod discovery;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use dictate_core::{EngineError, UnitState};
use serde::Serialize;

mod wire;
use wire::*;
mod driver;
mod pcm;
pub use pcm::encode_pcm16;

const DECLARED_LATENCY_MS: u32 = 1_500;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);
const LONG_REQUEST_TIMEOUT: Duration = Duration::from_secs(3_600);

#[derive(Clone)]
enum Origin {
    Binary {
        engine: std::path::PathBuf,
        models: std::path::PathBuf,
    },
    Python {
        python: String,
        models: std::path::PathBuf,
        dir: std::path::PathBuf,
    },
}

pub struct SidecarEngine {
    child: Child,
    stdin: ChildStdin,
    stdout: Receiver<String>,
    origin: Origin,
    warmup: bool,
    id: String,
    sample_rate: u32,
    seq: u64,
    stream_mode: String,
    recogniser: Option<String>,
}

use discovery::engine_candidates;

pub use discovery::{bundled_engine, python_for};

impl SidecarEngine {
    pub fn spawn(script_dir: &Path) -> Result<Self, EngineError> {
        Self::start(script_dir, true, None)
    }

    pub fn spawn_for(script_dir: &Path, stt: &str) -> Result<Self, EngineError> {
        Self::start(script_dir, true, Some(stt.to_string()))
    }

    pub fn spawn_offline(script_dir: &Path) -> Result<Self, EngineError> {
        Self::start(script_dir, false, None)
    }

    fn start(
        script_dir: &Path,
        warmup: bool,
        recogniser: Option<String>,
    ) -> Result<Self, EngineError> {
        let models = crate::models::models_root();
        let explicit = std::env::var_os("DICTATE_ENGINE").is_some();
        let candidates = engine_candidates();
        let mut failures = Vec::new();
        for engine in candidates {
            match Self::spawn_binary(&engine, &models, warmup, recogniser.as_deref()) {
                Ok(sidecar) => return Ok(sidecar),
                Err(error) => failures.push(format!("{}: {error}", engine.display())),
            }
        }
        if !explicit {
            let python = python_for(script_dir);
            match Self::spawn_python(script_dir, &python, &models, warmup, recogniser.as_deref()) {
                Ok(sidecar) => return Ok(sidecar),
                Err(error) => failures.push(format!("{python}: {error}")),
            }
        }
        Err(EngineError::Unavailable(if failures.is_empty() {
            "no engine was found".to_string()
        } else {
            format!("no engine started: {}", failures.join("; "))
        }))
    }

    fn spawn_binary(
        engine: &Path,
        models: &Path,
        warmup: bool,
        recogniser: Option<&str>,
    ) -> Result<Self, EngineError> {
        let origin = Origin::Binary {
            engine: engine.to_path_buf(),
            models: models.to_path_buf(),
        };
        let child = Self::launch(&origin, warmup, recogniser)?;
        Self::handshake(child, origin, warmup, recogniser.map(str::to_string))
    }

    fn spawn_python(
        script_dir: &Path,
        python: &str,
        models: &Path,
        warmup: bool,
        recogniser: Option<&str>,
    ) -> Result<Self, EngineError> {
        let origin = Origin::Python {
            python: discovery::quiet_python(python),
            models: models.to_path_buf(),
            dir: script_dir.to_path_buf(),
        };
        let child = Self::launch(&origin, warmup, recogniser)?;
        Self::handshake(child, origin, warmup, recogniser.map(str::to_string))
    }

    fn launch(
        origin: &Origin,
        warmup: bool,
        recogniser: Option<&str>,
    ) -> Result<Child, EngineError> {
        let mut command = match origin {
            Origin::Binary { engine, .. } => Command::new(engine),
            Origin::Python { python, dir, .. } => {
                let mut command = Command::new(python);
                command.arg("serve.py").current_dir(dir);
                command
            }
        };
        let models = match origin {
            Origin::Binary { models, .. } | Origin::Python { models, .. } => models,
        };
        command
            .env("DICTATE_MODELS_DIR", models)
            .env("DICTATE_CASCADE_SOURCE", "auto")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        if !warmup {
            command.env("DICTATE_CASCADE_WARMUP", "0");
        }
        for (name, value) in recogniser_environment(recogniser) {
            command.env(name, value);
        }
        if matches!(origin, Origin::Python { .. }) {
            crate::config::apply_huggingface(&mut command);
        }
        crate::quiet::hide(&mut command);
        command
            .spawn()
            .map_err(|error| EngineError::Unavailable(format!("cannot start the engine: {error}")))
    }

    fn restart(&mut self) -> Result<(), EngineError> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let child = Self::launch(&self.origin, self.warmup, self.recogniser.as_deref())?;
        let fresh = Self::handshake(
            child,
            self.origin.clone(),
            self.warmup,
            self.recogniser.clone(),
        )?;
        *self = fresh;
        Ok(())
    }

    fn quick_health(&mut self) -> bool {
        if !matches!(self.child.try_wait(), Ok(None)) {
            return false;
        }
        if self
            .stdin
            .write_all(b"{\"op\":\"hello\"}\n")
            .and_then(|()| self.stdin.flush())
            .is_err()
        {
            return false;
        }
        let deadline = Instant::now() + Duration::from_millis(600);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            match self.stdout.recv_timeout(left) {
                Ok(line) => {
                    if let Ok(answer) = serde_json::from_str::<Response>(&line) {
                        if answer.op == "hello" {
                            return true;
                        }
                        if answer.op == "error" {
                            return false;
                        }
                    }
                }
                Err(_) => return false,
            }
        }
    }

    fn watchdog(&mut self) -> Result<(), EngineError> {
        if self.quick_health() {
            return Ok(());
        }
        self.restart()
    }

    fn handshake(
        mut child: Child,
        origin: Origin,
        warmup: bool,
        recogniser: Option<String>,
    ) -> Result<Self, EngineError> {
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| EngineError::Unavailable("sidecar stdin is closed".to_string()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| EngineError::Unavailable("sidecar stdout is closed".to_string()))?;
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if sender.send(line.clone()).is_err() {
                            break;
                        }
                    }
                }
            }
        });

        let mut engine = Self {
            child,
            stdin,
            stdout: receiver,
            origin,
            warmup,
            id: "sidecar".to_string(),
            sample_rate: 16_000,
            seq: 0,
            stream_mode: "unknown".to_string(),
            recogniser,
        };

        let hello = engine.request(&Request {
            op: "hello",
            seq: None,
            ..Default::default()
        })?;
        if hello.op == "error" {
            return Err(EngineError::Unavailable(
                hello
                    .error
                    .unwrap_or_else(|| "sidecar rejected hello".to_string()),
            ));
        }
        engine.id = hello.engine.unwrap_or_else(|| "sidecar".to_string());
        if let Some(rate) = hello.sample_rate {
            engine.sample_rate = rate;
        }
        Ok(engine)
    }

    pub fn stream(&mut self, samples: &[f32]) -> Result<Vec<StreamEvent>, EngineError> {
        self.seq += 1;
        self.exchange("stream", Some(encode_pcm16(samples)))
    }

    pub fn stream_window(
        &mut self,
        samples: &[f32],
        segment: f32,
    ) -> Result<Vec<StreamEvent>, EngineError> {
        self.watchdog()?;
        self.seq += 1;
        let response = self.request(&WindowRequest {
            op: "stream",
            seq: self.seq,
            pcm16: encode_pcm16(samples),
            segment,
        })?;
        if response.op == "error" {
            return Err(EngineError::Unavailable(
                response
                    .error
                    .unwrap_or_else(|| "sidecar reported an error".to_string()),
            ));
        }
        if let Some(mode) = response.mode {
            self.stream_mode = mode;
        }
        Ok(response.events)
    }

    pub fn close_stream(&mut self) -> Result<Vec<StreamEvent>, EngineError> {
        self.seq += 1;
        self.exchange("stream_close", None)
    }

    pub fn dictate(&mut self, pcm16: &[u8]) -> Result<String, EngineError> {
        self.dictate_timed(pcm16).map(|(text, _)| text)
    }

    pub fn dictate_timed(&mut self, pcm16: &[u8]) -> Result<(String, Vec<Word>), EngineError> {
        self.watchdog()?;
        self.seq += 1;
        let response = self.request(&Request {
            op: "dictate",
            seq: Some(self.seq),
            pcm16: Some(BASE64.encode(pcm16)),
            ..Default::default()
        })?;
        if response.op == "error" {
            return Err(EngineError::Unavailable(
                response
                    .error
                    .unwrap_or_else(|| "sidecar reported an error".to_string()),
            ));
        }
        Ok((response.text.unwrap_or_default(), response.words))
    }

    pub fn write(
        &mut self,
        pcm16: &[u8],
        target: Option<&str>,
        clean: Option<&str>,
    ) -> Result<(String, String), EngineError> {
        self.watchdog()?;
        self.seq += 1;
        let response = self.request(&Request {
            op: "write",
            seq: Some(self.seq),
            pcm16: Some(BASE64.encode(pcm16)),
            target,
            clean,
        })?;
        if response.op == "error" {
            return Err(EngineError::Unavailable(
                response
                    .error
                    .unwrap_or_else(|| "sidecar reported an error".to_string()),
            ));
        }
        let text = response.text.unwrap_or_default();
        let translation = response.translation.unwrap_or_else(|| text.clone());
        Ok((text, translation))
    }

    pub fn clean_text(
        &mut self,
        text: &str,
        clean: Option<&str>,
        language: Option<&str>,
    ) -> Result<String, EngineError> {
        if text.trim().is_empty() {
            return Err(EngineError::Rejected("text must not be empty".to_string()));
        }
        self.watchdog()?;
        self.seq += 1;
        let response = self.request(&CleanRequest {
            op: "clean",
            seq: self.seq,
            text,
            clean,
            language,
        })?;
        if response.op == "error" {
            return Err(EngineError::Unavailable(
                response
                    .error
                    .unwrap_or_else(|| "sidecar reported an error".to_string()),
            ));
        }
        let edited = response.text.unwrap_or_default();
        if edited.trim().is_empty() {
            return Err(EngineError::Rejected(
                "the engine returned no text".to_string(),
            ));
        }
        Ok(edited)
    }

    pub fn stream_mode(&self) -> &str {
        &self.stream_mode
    }

    pub fn loaded(&mut self) -> Result<Vec<String>, EngineError> {
        let response = self.request(&Request {
            op: "loaded",
            seq: None,
            ..Default::default()
        })?;
        if response.op == "error" {
            return Err(EngineError::Unavailable(response.error.unwrap_or_else(
                || "the engine did not say what is loaded".to_string(),
            )));
        }
        Ok(response
            .units
            .iter()
            .filter_map(|value| value.as_str().map(str::to_string))
            .collect())
    }

    pub fn lifecycle_report(&mut self) -> Result<Vec<UnitState>, EngineError> {
        let response = self.request(&Request {
            op: "lifecycle",
            seq: None,
            ..Default::default()
        })?;
        if response.op == "error" {
            return Err(EngineError::Unavailable(response.error.unwrap_or_else(
                || "the engine did not say what it holds".to_string(),
            )));
        }
        response
            .units
            .iter()
            .map(|value| {
                let wire: WireUnit = serde_json::from_value(value.clone())
                    .map_err(|error| EngineError::Rejected(error.to_string()))?;
                Ok(UnitState {
                    unit: wire.unit,
                    loaded: wire.state == "loaded",
                    idle_seconds: wire.idle_seconds,
                    policy: wire.policy,
                    policy_origin: wire.policy_origin,
                })
            })
            .collect()
    }

    fn switch(&mut self, op: &str, unit: &str) -> Result<(), EngineError> {
        let response = self.request(&UnitRequest { op, unit })?;
        if response.op == "error" {
            return Err(EngineError::Unavailable(
                response
                    .error
                    .unwrap_or_else(|| format!("the engine did not {op} {unit}")),
            ));
        }
        Ok(())
    }

    fn exchange(
        &mut self,
        op: &str,
        pcm16: Option<String>,
    ) -> Result<Vec<StreamEvent>, EngineError> {
        self.watchdog()?;
        let response = self.request(&Request {
            op,
            seq: Some(self.seq),
            pcm16,
            ..Default::default()
        })?;
        if response.op == "error" {
            return Err(EngineError::Unavailable(
                response
                    .error
                    .unwrap_or_else(|| "sidecar reported an error".to_string()),
            ));
        }
        if let Some(mode) = response.mode {
            self.stream_mode = mode;
        }
        Ok(response.events)
    }

    fn request<T: Serialize>(&mut self, request: &T) -> Result<Response, EngineError> {
        let value = serde_json::to_value(request)
            .map_err(|error| EngineError::Rejected(error.to_string()))?;
        let expected = value.get("seq").and_then(serde_json::Value::as_u64);
        let timeout = match value.get("op").and_then(serde_json::Value::as_str) {
            Some("dictate" | "write" | "clean") => LONG_REQUEST_TIMEOUT,
            Some("hello") => Duration::from_secs(5),
            _ => REQUEST_TIMEOUT,
        };
        let mut line = serde_json::to_string(&value)
            .map_err(|error| EngineError::Rejected(error.to_string()))?;
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|()| self.stdin.flush())
            .map_err(|error| EngineError::Unavailable(format!("sidecar write failed: {error}")))?;

        let mut skipped = 0;
        loop {
            let response = self
                .stdout
                .recv_timeout(timeout)
                .map_err(|error| match error {
                    std::sync::mpsc::RecvTimeoutError::Timeout => {
                        EngineError::Unavailable("the engine did not answer in time".to_string())
                    }
                    std::sync::mpsc::RecvTimeoutError::Disconnected => {
                        EngineError::Unavailable("sidecar exited without answering".to_string())
                    }
                })?;
            if response.trim().is_empty() {
                skipped += 1;
                if skipped > 5 {
                    return Err(EngineError::Unavailable(
                        "sidecar exited without answering".to_string(),
                    ));
                }
                continue;
            }
            match serde_json::from_str::<Response>(&response) {
                Ok(parsed) => {
                    if expected.is_some() && parsed.seq != expected {
                        continue;
                    }
                    return Ok(parsed);
                }
                Err(_) => {
                    skipped += 1;
                    if skipped > 5 {
                        let line: String = response.trim().chars().take(200).collect();
                        return Err(EngineError::Unavailable(format!(
                            "the engine wrote something that is not an answer: {line}"
                        )));
                    }
                    continue;
                }
            }
        }
    }
}

fn on_off(value: bool) -> String {
    if value { "1" } else { "0" }.to_string()
}

/// The recogniser the settings name, handed to the engine at start: the
/// backend and, for Whisper, the size faster-whisper loads. A setting that
/// never reached the process was the reason choosing Whisper changed nothing.
fn recogniser_environment(recogniser: Option<&str>) -> Vec<(&'static str, String)> {
    let config = crate::config::load();
    let chosen = recogniser.unwrap_or(&config.stt);
    let mut pairs = crate::config::engine_variables(chosen);
    let device = crate::inference::resolve(chosen, &config.compute, &config.inference);
    pairs.push(("DICTATE_CASCADE_DEVICE", device.backend.to_string()));
    let vad = crate::vad::check(&config.vad).unwrap_or_else(|_| "silero".to_string());
    pairs.push(("DICTATE_CASCADE_VAD", vad));
    pairs.push((
        "DICTATE_CASCADE_REMOVE_FILLERS",
        on_off(config.remove_fillers),
    ));
    pairs.push((
        "DICTATE_CASCADE_APPLY_CORRECTIONS",
        on_off(config.apply_corrections),
    ));
    pairs.push((
        "DICTATE_CASCADE_PRESERVE_TECHNICAL",
        on_off(config.preserve_technical),
    ));
    pairs
}

#[cfg(test)]
mod live_tests {
    use super::*;
    #[test]
    fn an_explicit_recogniser_reaches_the_engine() {
        let pairs = recogniser_environment(Some("whisper-small"));
        assert!(pairs
            .iter()
            .any(|(name, value)| *name == "DICTATE_CASCADE_STT" && value == "whisper"));
        assert!(pairs
            .iter()
            .any(|(name, value)| *name == "DICTATE_CASCADE_MODEL" && value == "small"));
        assert!(pairs.iter().any(|(name, value)| {
            *name == "DICTATE_CASCADE_DEVICE"
                && ["cpu", "cuda", "directml", "vulkan"].contains(&value.as_str())
        }));
        assert!(pairs.iter().any(|(name, value)| {
            *name == "DICTATE_CASCADE_VAD" && ["silero", "energy", "off"].contains(&value.as_str())
        }));
    }
}
