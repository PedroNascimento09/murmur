// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use dictate_core::{Engine, EngineOutput, Frame};

impl Engine for SidecarEngine {
    fn id(&self) -> &str {
        &self.id
    }

    fn target_languages(&self) -> Vec<String> {
        Vec::new()
    }

    fn latency_ms(&self) -> u32 {
        DECLARED_LATENCY_MS
    }

    fn process(&mut self, _input: &Frame) -> Result<EngineOutput, EngineError> {
        Err(EngineError::Rejected(
            "audio translation is not part of Dictate".to_string(),
        ))
    }

    fn dictate(&mut self, pcm16: &[u8]) -> Result<String, EngineError> {
        SidecarEngine::dictate(self, pcm16)
    }

    fn dictate_timed(
        &mut self,
        pcm16: &[u8],
    ) -> Result<(String, Vec<dictate_core::engine::TranscriptWord>), EngineError> {
        SidecarEngine::dictate_timed(self, pcm16).map(|(text, words)| {
            let words = words
                .into_iter()
                .map(|word| dictate_core::engine::TranscriptWord {
                    word: word.word,
                    start: word.start,
                    end: word.end,
                })
                .collect();
            (text, words)
        })
    }

    fn write(
        &mut self,
        pcm16: &[u8],
        target: Option<&str>,
        clean: Option<&str>,
    ) -> Result<(String, String), EngineError> {
        SidecarEngine::write(self, pcm16, target, clean)
    }

    fn stream(
        &mut self,
        samples: &[f32],
    ) -> Result<Vec<dictate_core::engine::StreamPiece>, EngineError> {
        SidecarEngine::stream(self, samples).map(pieces)
    }

    fn stream_window(
        &mut self,
        samples: &[f32],
        segment: f32,
    ) -> Result<Vec<dictate_core::engine::StreamPiece>, EngineError> {
        SidecarEngine::stream_window(self, samples, segment).map(pieces)
    }

    fn close_stream(&mut self) -> Result<Vec<dictate_core::engine::StreamPiece>, EngineError> {
        SidecarEngine::close_stream(self).map(pieces)
    }

    fn clean_text(
        &mut self,
        text: &str,
        clean: Option<&str>,
        language: Option<&str>,
    ) -> Result<String, EngineError> {
        SidecarEngine::clean_text(self, text, clean, language)
    }

    fn loaded_units(&mut self) -> Option<Vec<String>> {
        SidecarEngine::loaded(self).ok()
    }

    fn lifecycle(&mut self) -> Option<Vec<UnitState>> {
        SidecarEngine::lifecycle_report(self).ok()
    }

    fn load_unit(&mut self, unit: &str) -> Result<(), EngineError> {
        SidecarEngine::switch(self, "load", unit)
    }

    fn unload_unit(&mut self, unit: &str) -> Result<(), EngineError> {
        SidecarEngine::switch(self, "unload", unit)
    }
}

impl Drop for SidecarEngine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
