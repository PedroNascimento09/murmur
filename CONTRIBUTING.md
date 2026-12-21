# Contributing to Murmur

Thanks for helping make Murmur better. This guide covers the smallest path from a report or an idea to a merged change. First pull requests are welcome; ask in an issue if anything here is unclear.

## Ways to help

- **Report a bug.** Open a bug report issue. Include the Murmur version, Windows version, what you did, what you expected, and what happened. Do not paste API keys, tokens, or private dictation text.
- **Request a feature.** Open a feature request issue. Describe the problem first, then the behavior you want.
- **Improve docs.** README, `docs/COMMANDS.md`, and other guides are always welcome.
- **Fix code.** Pick a small issue, fork the repo, and open a pull request.

## Set up

Requirements: Windows 10/11 x64, Rust stable, Node 24, Python 3.11+ for the speech sidecar.

```sh
cd crates/dictate-cli/web
npm ci
npm run build
cd ../../..
cargo build
target/debug/dictate.exe app
```

## Rules

- Read `AGENTS.md` first. It is the rule list for every change in this repo.
- Keep changes small. One pull request, one problem.
- Code, identifiers, logs, and app strings are in English.
- Do not add telemetry, CDN loads, or network calls beyond the update check.
- Do not cut input validation, error handling, or privacy guarantees to save lines.
- Do not commit build output, models, recordings, local app data, keys, or `.env` files. The `.gitignore` already covers these.

## Checks before you push

Run the checks for the part you changed:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd crates/dictate-cli/web && npm run build && npm test
```

The web folder also runs without npm: `cd crates/dictate-cli/web && node build.mjs && node --test`. Both paths run the same build and tests, including the `window.js` and `app.css` size budgets.

Python sidecar changes: run the tests in `engines/cascade/tests` with `pytest` in the sidecar environment.

CI runs the same checks on every push and pull request. A red CI run needs a fix before merge.

## Pull requests

- Write a clear title and a short description: what changed, why, and how you tested it.
- Link the issue it fixes, if any.
- Screenshots or short recordings help for UI changes.
- Keep the diff free of unrelated edits and generated files.

## Releases

Murmur releases are cut by tagging `v<version>` to match the workspace version in `Cargo.toml`. The release workflow builds the installer, the in-app update archive, and `SHA256SUMS.txt`, then publishes them. Do not tag releases from a fork.

## License

By contributing, you agree that your changes are licensed under AGPL-3.0-only, the same license as the project. See `LICENSE` and `NOTICE`.
