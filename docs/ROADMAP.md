# Roadmap

## Done

- Full duplex companion: live heard words in the card and console, instant `pause`, `stop`, `clear` and `continue` barge-in on live partials, and typed orders that steer a running task in the same session as voice.
- Python sidecar checks in CI: pytest, ruff, mypy.
- Catalog validation in CI: `scripts/validate_catalog.py`.
- CodeQL static analysis for Rust and Python.
- YAML issue forms for bug reports and feature requests.
- Release provenance: GitHub attests every release asset. Verify with `gh attestation verify`.
- Docs live in `docs/` and link from the README.
- Benchmarks policy and measured results in `docs/BENCHMARKS.md`.
- Test modules split out of `screen.rs` and `writer/provider.rs`; driver code split into `writer/provider/drivers.rs`; screen describe and destructive logic split into `screen/describe.rs`.
- `clippy::pedantic` enabled in `Cargo.toml`, with the noisy lints listed as allowed.

- README comparison table against OpenAI Skydive and Freefall, with the date the facts were checked.
- `docs/llms.txt` with short product facts for other agents and tools.
- Home shows **Slow on this PC** with a link to the speech or AI page when a measured median is 3 seconds or more.
- The Murmur console shows **Planning** and **Acting** as separate states, offers **Try again** when a typed request fails, and the companion announces its status to screen readers and closes after 10 minutes without speech.
- A finished task shows its steps, times, and why it ended in History; **Ask again** puts the request back in the Ask field.
- Opt-in **Wait for Hey Murmur** switch on the Murmur page: when on, the companion only answers orders that start with Hey Murmur, Olá Murmur or Murmur. It is off by default and the companion still starts from the shortcut keys, so no new background listening is added.

- **Never capture these apps:** `excluded_apps` on the AI Writer page and `POST /settings`; those windows pause screen capture and are refused like password manager windows.
- **Readiness report:** `murmur doctor`, the Settings health check and `GET /doctor` write `readiness.json` in the data folder, with no keys, audio or typed text.
- **Software bill of materials:** each release publishes `sbom.cdx.json` from `Cargo.lock` and `engines/cascade/requirements.txt`.

## Open items

1. **Code signing:** buy or use a code-signing certificate, then add two GitHub secrets: `WINDOWS_PFX_BASE64` (the `.pfx`, base64) and `WINDOWS_PFX_PASSWORD`. `release.yml` runs the `signtool sign` steps only when the secrets exist. Until then SmartScreen can show a warning.
2. **GitHub labels:** the YAML issue forms use `good first issue` and `help wanted`. Create both labels in the repository.
3. **Demo recording:** record a short real walkthrough of dictation landing in an app and add it to the README when available.
4. **Live desktop benchmark:** run `scripts/osworld_harness.py` with Murmur running and commit the JSON report to `docs/BENCHMARKS.md`. No live run is recorded yet.
5. **Live screen-vision measurement:** install a vision profile and measure load time, idle unload and answer latency on slot 8178, plus Set-of-Mark click accuracy. Unit tests cover the rules only.
