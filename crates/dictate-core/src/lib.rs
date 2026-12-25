// SPDX-License-Identifier: AGPL-3.0-only
pub mod audio;
pub mod autostart;
pub mod device;
pub mod engine;
pub mod focus;
pub mod gain;
pub mod hotkey;
pub mod latency;
pub mod pipeline;
pub mod resample;
pub mod ring;
pub mod secrets;
pub mod sessions;
pub mod settings;
pub mod shortcut;
pub mod vad;
pub mod wav;

pub use audio::{AudioFormat, FormatError, Frame};
pub use engine::{EchoEngine, Engine, EngineError, EngineOutput, UnitState};
pub use latency::LatencyBudget;
pub use pipeline::{Pipeline, PipelineConfig, PipelineError, PipelineOutput};
pub use resample::{ResampleError, Resampler};
pub use ring::RingBuffer;
pub use settings::Config;
pub use shortcut::Shortcut;
pub use vad::{rms, VoiceGate};
pub use wav::{Wav, WavError};
