# Changelog

All notable changes to Murmur are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Python sidecar quality checks in CI (pytest, ruff, mypy).
- Catalog validation in CI for `catalog/models.json`, `catalog/hashes.json` and manifests.
- CodeQL static analysis for Rust and Python.
- YAML issue forms for bug reports and feature requests.
- GitHub Pages docs site from `docs/`.
- Release provenance attestations for the installer and the update archive.
- Demo GIF in the README.
- `clippy::pedantic` in the workspace lint configuration.
- Split `screen.rs` and `writer/provider.rs` into smaller modules.

### Changed

- Sidecar licence metadata now matches AGPL-3.0-only.
- Security policy names supported versions and a 7-day acknowledgement.

### Security

- Updated `serde_json`, `url`, `cookie` and `zip` to versions without known advisories reported by `cargo audit`.

## [0.1.0] - 2026-12-20

First public release.

### Added

- Dictation into any app with push-to-talk and hands-free modes, paste/type/clipboard delivery, undo, history, notes, and live captions.
- Cleanup page: filler removal, grammar and punctuation, tone, personal vocabulary, snippets, and optional model-backed rewriting.
- AI Writer at the cursor, with BYOM providers: local GGUF, Ollama/LM Studio/LocalAI, cloud APIs, and CLI agents.
- Murmur desktop co-pilot: local reflex rules, accessibility tree, OCR and vision on demand, on-screen notes, task memory, confirmations, and instant stop.
- Local-first speech recognition with Parakeet, Whisper, Moonshine, and SenseVoice models, Silero VAD, and a bundled engine.
- Windows installer, in-app updates from GitHub Releases, and SHA-256 checksums.
- Receipt-sequenced clipboard paste that restores your clipboard after the target app reads the text, with privacy markers for clipboard history and cloud sync.

### Notes

- Windows 10 and 11 x64. The installer is unsigned, so SmartScreen can show a warning.
- No telemetry. The only automatic network call is the update check.
