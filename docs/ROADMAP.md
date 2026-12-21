# Roadmap to 5 stars

## Done

- Python sidecar checks in CI: pytest, ruff, mypy.
- Catalog validation in CI: `scripts/validate_catalog.py`.
- CodeQL static analysis for Rust and Python.
- YAML issue forms for bug reports and feature requests.
- Release provenance: GitHub attests every release asset. Verify with `gh attestation verify`.
- Docs live in `docs/` and link from the README. No docs site.- Benchmarks policy and measured results in `docs/BENCHMARKS.md`.
- Test modules split out of `screen.rs` and `writer/provider.rs`; driver code split into `writer/provider/drivers.rs`; screen describe and destructive logic split into `screen/describe.rs`.
- `clippy::pedantic` enabled in `Cargo.toml`, with the noisy lints listed as allowed.

## Needs a person

1. **Code signing:** buy or use a code-signing certificate, then add two GitHub secrets: `WINDOWS_PFX_BASE64` (the `.pfx`, base64) and `WINDOWS_PFX_PASSWORD`. `release.yml` already has the `signtool sign` step and it runs only when the secrets exist. Until then SmartScreen warns.
2. **GitHub labels:** the YAML issue forms use `good first issue` and `help wanted`. Create both labels in the repo.
3. **Demo recording:** the README GIF cycles static screenshots today. Replace `docs/images/demo.gif` with a real 15-second recording of dictation landing in an app when you have one.
