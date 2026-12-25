# FAQ

## What is Murmur

Murmur is a Windows app with two modes: voice dictation into any app, and a desktop assistant that can see the screen and act in apps with you. It is local-first and open source under AGPL-3.0-only.

## Is Murmur free

Yes. It is free and open source under AGPL-3.0-only. You bring your own model. Local models are free. Cloud providers charge according to their own plans.

## Does my voice leave my PC

Not in local mode. Speech recognition runs on your PC. A request goes to a cloud provider only when you configure that provider and use it.

## Does Murmur collect data

No. There is no telemetry, no analytics, and no crash reporting. The only automatic network call is the update check to GitHub Releases.

## Which models can I use

Speech: Parakeet, Whisper, Moonshine, and SenseVoice. Reasoning: local GGUF models, Ollama, LM Studio, LocalAI, cloud APIs (OpenAI, Anthropic, Gemini, OpenRouter, Groq, Mistral, and more), or CLI agents (`claude`, `codex`, `opencode`, `kilocode`, `gemini`).

## Which Windows versions are supported

Windows 10 and 11, x64. The global hotkeys, island, companion dot, screen annotations, and desktop actions are Windows-only for now.

## How do updates work

Murmur checks GitHub Releases when it starts. It shows the new version with its notes and installs only after you press **Update now** and then **Restart Murmur**. It verifies the Ed25519 signature of `SHA256SUMS.txt`, then the download against the signed checksums.

## How do I report a bug or a security issue

- Bugs and features: open an issue from the templates.
- Security issues: use the private vulnerability report in the **Security** tab. See `SECURITY.md`.

## How do I contribute

See `CONTRIBUTING.md`. Keep changes small, follow `AGENTS.md`, and run the checks before you push.
