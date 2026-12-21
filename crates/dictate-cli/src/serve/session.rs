// SPDX-License-Identifier: AGPL-3.0-only
#![allow(dead_code)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, RwLock};
use std::time::Duration;

use dictate_core::{AudioFormat, Pipeline, PipelineConfig, UnitState};

pub(crate) struct Chosen {
    pub engine: String,
    pub stt: String,
    pub from: String,
}

#[derive(Clone)]
struct Target {
    window: usize,
    app: String,
}

pub(crate) struct Lifecycle {
    pub manage: bool,
    pub units: Vec<UnitState>,
}

pub(crate) struct Session {
    pipeline: Mutex<Pipeline>,
    settings: RwLock<Chosen>,
    target: Mutex<Option<Target>>,
    live_text: Mutex<Option<String>>,
    busy: AtomicBool,
    known: Mutex<Option<Vec<UnitState>>>,
    ready: AtomicBool,
}

pub(crate) struct Working<'a>(&'a AtomicBool);

impl Drop for Working<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

fn build(from: &str, engine: &str, stt: &str) -> Result<Pipeline, String> {
    if !crate::config::check_language(from) {
        return Err(format!(
            "the spoken language needs a two letter code, got {from}"
        ));
    }
    crate::inference::configure(stt)?;
    let format = AudioFormat::mono(16_000).map_err(|error| error.to_string())?;
    Pipeline::new(
        PipelineConfig::new(format, format),
        crate::build_engine(engine, stt)?,
    )
    .map_err(|error| error.to_string())
}

impl Session {
    pub fn open(engine: String, stt: String, from: String) -> Result<Self, String> {
        crate::config::check_stt(&stt)?;
        let pipeline = build(&from, &engine, &stt)?;
        Ok(Self {
            pipeline: Mutex::new(pipeline),
            settings: RwLock::new(Chosen { engine, stt, from }),
            target: Mutex::new(None),
            live_text: Mutex::new(None),
            busy: AtomicBool::new(false),
            known: Mutex::new(None),
            ready: AtomicBool::new(false),
        })
    }

    pub fn chosen(&self) -> Chosen {
        let settings = self
            .settings
            .read()
            .unwrap_or_else(|error| error.into_inner());
        Chosen {
            engine: settings.engine.clone(),
            stt: settings.stt.clone(),
            from: settings.from.clone(),
        }
    }

    pub fn pipeline(&self) -> MutexGuard<'_, Pipeline> {
        self.pipeline
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    pub fn set_stt(&self, stt: &str) -> Result<(), String> {
        crate::config::check_stt(stt)?;
        let chosen = self.chosen();
        if chosen.stt == stt {
            return Ok(());
        }
        self.configure_engine(&chosen.engine, stt)
    }

    /// Replaces the running recogniser so the new speech model, inference
    /// backend, speech detector or engine takes effect without restarting the app.
    pub fn configure_engine(&self, engine: &str, stt: &str) -> Result<(), String> {
        crate::config::check_engine(engine)?;
        crate::config::check_stt(stt)?;
        let chosen = self.chosen();
        let mut pipeline = self.pipeline();
        let _ = pipeline.unload_unit("recognition");
        let replacement = build(&chosen.from, engine, stt)?;
        *pipeline = replacement;
        if let Ok(mut settings) = self.settings.write() {
            settings.engine = engine.to_string();
            settings.stt = stt.to_string();
        }
        Ok(())
    }

    pub fn set_language(&self, from: &str) -> Result<(), String> {
        if !crate::config::check_language(from) {
            return Err(format!(
                "the spoken language needs a two letter code, got {from}"
            ));
        }
        if let Ok(mut settings) = self.settings.write() {
            settings.from = from.to_string();
        }
        Ok(())
    }

    pub fn is_working(&self) -> bool {
        self.busy.load(Ordering::Relaxed)
    }

    pub fn working(&self) -> Working<'_> {
        self.busy.store(true, Ordering::Relaxed);
        Working(&self.busy)
    }

    pub fn ready(&self) -> bool {
        self.ready.load(Ordering::Relaxed)
    }

    pub fn mark_ready(&self) {
        self.ready.store(true, Ordering::Relaxed);
    }

    pub fn warm(&self) {
        let mut pipeline = self.pipeline();
        if let Err(error) = pipeline.load_unit("recognition") {
            println!("  warm       recognition stays cold: {error}");
        }
    }

    pub fn as_json(&self) -> serde_json::Value {
        let chosen = self.chosen();
        let target = self.target_app();
        serde_json::json!({
            "engine": chosen.engine,
            "stt": chosen.stt,
            "from": chosen.from,
            "to": chosen.from,
            "ready": self.ready(),
            "working": self.is_working(),
            "target": target,
        })
    }

    pub fn target_app(&self) -> Option<String> {
        self.target
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(|target| target.app.clone()))
    }

    pub fn captured_window(&self) -> Option<usize> {
        self.target
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(|target| target.window))
    }

    fn window(&self) -> Result<usize, String> {
        self.captured_window().ok_or_else(|| {
            "Dictate has no window to write in. Press the dictation key in a text field first."
                .to_string()
        })
    }

    pub fn reset_live(&self) {
        if let Ok(mut slot) = self.live_text.lock() {
            *slot = None;
        }
    }

    pub fn capture_target(&self) -> Result<bool, String> {
        let (window, app) = crate::insert::foreground()?;
        let own = crate::screen::own_window(window);
        if !own {
            refuse_password_field()?;
        }
        if let Ok(mut slot) = self.target.lock() {
            *slot = if own {
                None
            } else {
                Some(Target { window, app })
            };
        }
        Ok(!own)
    }

    pub fn undo(&self) -> Result<bool, String> {
        crate::insert::undo_last()
    }

    pub fn live_text(&self, text: &str, _replace: &str) -> Result<(), String> {
        let window = self.window()?;
        refuse_password_field()?;
        let previous = self
            .live_text
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
            .filter(|kept| !kept.is_empty());
        match previous {
            Some(kept) if kept == text => {}
            Some(kept) => crate::insert::replace_recorded(window, &kept, text)?,
            None => crate::insert::type_text(window, text)?,
        }
        if let Ok(mut slot) = self.live_text.lock() {
            *slot = Some(text.to_string());
        }
        Ok(())
    }

    pub fn insert_text(&self, text: &str, replace: &str, _latency_ms: u64) -> Result<(), String> {
        let recorded = self
            .live_text
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
            .filter(|kept| !kept.is_empty());
        if let Ok(mut slot) = self.live_text.lock() {
            *slot = None;
        }
        let live = recorded.clone();
        let raw = recorded.unwrap_or_else(|| replace.to_string());
        let mode = crate::config::load().insert_mode;
        if mode != "clipboard" {
            refuse_password_field()?;
        }
        if !raw.is_empty() {
            let window = self.window()?;
            if mode != "clipboard"
                && live.as_deref() == Some(text)
                && crate::insert::last_matches(window, text)
            {
                return Ok(());
            }
            return crate::insert::replace_with(window, &raw, text, &mode);
        }
        if mode == "clipboard" {
            return crate::clipboard::keep(text);
        }
        let window = self.window()?;
        match mode.as_str() {
            "paste" => crate::insert::paste(window, text),
            _ => crate::insert::type_text(window, text),
        }
    }

    pub fn press_enter(&self) -> Result<(), String> {
        let window = self.window()?;
        refuse_password_field()?;
        crate::insert::press_enter(window)
    }

    pub fn clean_text(
        &self,
        text: &str,
        clean: Option<&str>,
        language: Option<&str>,
    ) -> Result<String, String> {
        let mut pipeline = self.pipeline();
        pipeline
            .clean_text(text, clean, language)
            .map_err(|e| e.to_string())
    }

    pub fn write(
        &self,
        pcm16: &[u8],
        target: Option<&str>,
        clean: Option<&str>,
    ) -> Result<(String, String), String> {
        let mut pipeline = self.pipeline();
        pipeline
            .write(pcm16, target, clean)
            .map_err(|e| e.to_string())
    }

    pub fn stream_window(
        &self,
        samples: &[f32],
        segment: f32,
    ) -> Result<Vec<dictate_core::engine::StreamPiece>, String> {
        let mut pipeline = self.pipeline();
        pipeline
            .stream_window(samples, segment)
            .map_err(|e| e.to_string())
    }

    pub fn finish_stream(&self) -> Result<Vec<dictate_core::engine::StreamPiece>, String> {
        let mut pipeline = self.pipeline();
        pipeline.close_stream().map_err(|e| e.to_string())
    }

    pub fn lifecycle_snapshot(&self) -> Lifecycle {
        let manage = crate::config::load().manage_memory;
        let mut pipeline = self.pipeline();
        if let Some(units) = pipeline.lifecycle() {
            if let Ok(mut slot) = self.known.lock() {
                *slot = Some(units.clone());
            }
        }
        let units = pipeline
            .lifecycle()
            .or_else(|| self.known.lock().ok().and_then(|slot| slot.clone()))
            .unwrap_or_default();
        Lifecycle { manage, units }
    }

    pub fn release_idle(&self, keep: Duration) -> Vec<String> {
        if !crate::config::load().manage_memory || self.is_working() {
            return Vec::new();
        }
        let snapshot = self.lifecycle_snapshot();
        let mut released = Vec::new();
        for unit in snapshot.units {
            if !unit.loaded {
                continue;
            }
            if let Some(idle) = unit.idle_seconds {
                if idle >= keep.as_secs() {
                    let mut pipeline = self.pipeline();
                    if pipeline.unload_unit(&unit.unit).is_ok() {
                        released.push(unit.unit);
                    }
                }
            }
        }
        released
    }

    pub fn release_unless(&self, keep: Duration, active: bool) -> Vec<String> {
        if active {
            Vec::new()
        } else {
            self.release_idle(keep)
        }
    }

    pub fn load_unit(&self, unit: &str) -> Result<(), String> {
        let mut pipeline = self.pipeline();
        pipeline.load_unit(unit).map_err(|e| e.to_string())
    }

    pub fn unload_unit(&self, unit: &str) -> Result<(), String> {
        let mut pipeline = self.pipeline();
        pipeline.unload_unit(unit).map_err(|e| e.to_string())
    }

    pub fn engine_id(&self) -> String {
        self.pipeline().engine_id().to_string()
    }
}

fn refuse_password_field() -> Result<(), String> {
    if crate::secure::focused_is_password() {
        return Err(
            "The field in front is a password field. Dictate will not write in it.".to_string(),
        );
    }
    Ok(())
}

pub(crate) fn scale_volume(pcm: &mut [u8], decibels: f32) {
    let gain = 10.0_f32.powf(decibels / 20.0);
    for pair in pcm.chunks_exact_mut(2) {
        let sample = i16::from_le_bytes([pair[0], pair[1]]);
        let scaled = (sample as f32 * gain).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        pair.copy_from_slice(&scaled.to_le_bytes());
    }
}
