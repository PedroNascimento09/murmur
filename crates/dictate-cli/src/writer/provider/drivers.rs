// SPDX-License-Identifier: AGPL-3.0-only
use super::{
    capabilities_for, run_anthropic, run_cli, run_cli_vision, run_gemini, run_openai_messages,
    run_openai_request, AgentProvider, ProviderCapabilities,
};
use base64::Engine as _;

pub(super) struct LocalDriver;

impl AgentProvider for LocalDriver {
    fn id(&self) -> String {
        "local".to_string()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        capabilities_for(&crate::config::load())
    }

    fn chat(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        crate::generate::chat(system, turns, keep, emit)
    }

    fn chat_json(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        crate::generate::chat_json(system, turns, keep, emit)
    }

    fn look(
        &self,
        capture: &crate::vision::Capture,
        system: &str,
        prompt: &str,
        keep: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        let encoded = base64::engine::general_purpose::STANDARD.encode(&capture.jpeg);
        if crate::generate::has_vision_projector() {
            return crate::generate::chat_vision(system, prompt, &encoded, keep);
        }
        if crate::generate::vision::available() {
            return crate::generate::vision::chat(system, prompt, &encoded, keep);
        }
        Err("No screen vision model is installed. Install it in AI Writer.".to_string())
    }
}

pub(super) struct OpenAiDriver {
    pub(super) name: String,
    pub(super) url: String,
    pub(super) model: String,
    pub(super) api_key: String,
    pub(super) max_tokens: usize,
}

impl AgentProvider for OpenAiDriver {
    fn id(&self) -> String {
        self.name.clone()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        capabilities_for(&crate::config::load())
    }

    fn chat(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        run_openai_messages(
            &self.url,
            &self.model,
            &self.api_key,
            self.max_tokens,
            system,
            turns,
            keep,
            emit,
        )
    }

    fn look(
        &self,
        capture: &crate::vision::Capture,
        system: &str,
        prompt: &str,
        keep: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        let image = format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&capture.jpeg)
        );
        run_openai_request(
            &self.url,
            &self.model,
            &self.api_key,
            self.max_tokens,
            system,
            &[("user", prompt)],
            keep,
            &mut |_| {},
            Some(&image),
        )
    }
}

pub(super) struct AnthropicDriver {
    pub(super) url: String,
    pub(super) model: String,
    pub(super) api_key: String,
    pub(super) max_tokens: usize,
}

impl AgentProvider for AnthropicDriver {
    fn id(&self) -> String {
        "anthropic".to_string()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        capabilities_for(&crate::config::load())
    }

    fn chat(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        run_anthropic(
            &self.url,
            &self.model,
            &self.api_key,
            self.max_tokens,
            system,
            turns,
            None,
            keep,
            emit,
        )
    }

    fn look(
        &self,
        capture: &crate::vision::Capture,
        system: &str,
        prompt: &str,
        keep: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        let image = format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&capture.jpeg)
        );
        run_anthropic(
            &self.url,
            &self.model,
            &self.api_key,
            self.max_tokens,
            system,
            &[("user", prompt)],
            Some(&image),
            keep,
            &mut |_| {},
        )
    }
}

pub(super) struct GeminiDriver {
    pub(super) base: String,
    pub(super) model: String,
    pub(super) api_key: String,
    pub(super) max_tokens: usize,
}

impl AgentProvider for GeminiDriver {
    fn id(&self) -> String {
        "gemini".to_string()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        capabilities_for(&crate::config::load())
    }

    fn chat(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        run_gemini(
            &self.base,
            &self.model,
            &self.api_key,
            self.max_tokens,
            system,
            turns,
            None,
            keep,
            emit,
        )
    }

    fn look(
        &self,
        capture: &crate::vision::Capture,
        system: &str,
        prompt: &str,
        keep: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        let image = format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&capture.jpeg)
        );
        run_gemini(
            &self.base,
            &self.model,
            &self.api_key,
            self.max_tokens,
            system,
            &[("user", prompt)],
            Some(&image),
            keep,
            &mut |_| {},
        )
    }
}

pub(super) struct CliDriver {
    pub(super) command: String,
}

impl AgentProvider for CliDriver {
    fn id(&self) -> String {
        "cli".to_string()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        capabilities_for(&crate::config::load())
    }

    fn chat(
        &self,
        system: &str,
        turns: &[(&str, &str)],
        keep: &dyn Fn() -> bool,
        emit: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        run_cli(&self.command, system, turns, keep, emit)
    }

    fn look(
        &self,
        capture: &crate::vision::Capture,
        system: &str,
        prompt: &str,
        keep: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        run_cli_vision(&self.command, system, prompt, &capture.jpeg, keep)
    }
}
