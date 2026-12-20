# Roadmap to 5 stars

## Done

- Python sidecar checks in CI: pytest, ruff, mypy.
- Catalog validation in CI: `scripts/validate_catalog.py`.
- CodeQL static analysis for Rust and Python.
- YAML issue forms for bug reports and feature requests.
- Release provenance: GitHub attests every release asset. Verify with `gh attestation verify`.
- Docs site: `docs/index.md` and `.github/workflows/pages.yml` publish `docs/` to GitHub Pages when Pages uses GitHub Actions.
- Benchmarks policy and measured results in `docs/BENCHMARKS.md`.
- Test modules split out of `screen.rs` and `writer/provider.rs`; driver code split into `writer/provider/drivers.rs`; screen describe and destructive logic split into `screen/describe.rs`.
- `clippy::pedantic` enabled in `Cargo.toml`, with the noisy lints listed as allowed.

## Needs a person

1. **GitHub Pages:** in repo Settings → Pages, set Source to "GitHub Actions" once. Then set the repo About URL to the published docs URL.
2. **Code signing:** buy or use a code-signing certificate. Add a `signtool sign` step to `release.yml` before the NSIS build. Until then SmartScreen warns.
3. **Release signing key:** for a second check beyond the SHA-256 file and the provenance attestation, add Sigstore/cosign or minisign to `release.yml` and verify it in `crates/dictate-cli/src/update/install.rs`.
4. **GitHub labels:** the YAML issue forms use `good first issue` and `help wanted`. Create both labels in the repo.
5. **Demo recording:** the README GIF cycles static screenshots today. Replace `docs/images/demo.gif` with a real 15-second recording of dictation landing in an app when you have one.
6. **Further splitting (optional):** `writer/provider.rs` is still about 1,900 lines; its HTTP run helpers can move to `writer/provider/http.rs` the same way drivers did.
