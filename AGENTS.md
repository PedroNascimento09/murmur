# Agent rules

These rules apply to every change in this repository.

## Code

- Comments are allowed only for the licence line and non-obvious constraints that names and structure cannot carry. Remove comments that only repeat the code.
- All code, identifiers, filenames, logs, and user-facing app strings are written in English.
- Code must be optimized and genuinely good: the smallest change that fully works, no dead code, no speculative abstraction, no dependency for a few lines.
- Never cut input validation, error handling, or privacy guarantees to save lines.
- Run the relevant check before finishing: `cargo test`, `cargo clippy -- -D warnings`, `cargo fmt --check`, or the Python tests for sidecar changes.

## Product

- Claims stay honest and small: never promise perfect transcription, zero latency, or support that does not exist.
- Audio never leaves the machine in local mode. No telemetry, ever.
- Every claim about languages is limited to the models actually installed on the machine under test, and the claim names those languages and the measured result for each.

## App

- `dictate app` is the product surface. A person who has never opened a terminal must be able to dictate with it: one obvious control, plain words, no configuration file in sight.
- Every capability the CLI grows must be reachable in the app, and the app must show the real state: engine, model, microphone, last dictation, and any failure, in place and in a sentence a non-programmer understands.
- The interface is English, keyboard accessible, honest about what is running locally, and never leaves the user on a screen without a way forward.
- The app loads nothing from a CDN and makes no request except the ones the product needs. Checking for updates is the only allowed external call, and it carries no audio, no identifiers, and no telemetry.

## Updates

- The app tells the user which version it is on and checks for a newer version when it starts.
- It offers the update with the release notes next to it, never installing without a click.

## Local skills

When the local `.skills/` folder exists, use its skills in this order of precedence. That folder is local only and never committed.

- `.skills/i-have-adhd/skills/i-have-adhd/SKILL.md` — how a reply is shaped. Lead with the next action, number steps, cap lists at five, put one concrete next step at the end, no preamble and no closer. Code and documents are unaffected; this governs the chat answer.
- `.skills/ui-ux-pro-max-skill/.claude/skills/ui-ux-pro-max/SKILL.md` — read it before any interface work: layout, colour, typography, states, accessibility, and its pre-delivery checklist. Its searchable rules run as `python .skills/ui-ux-pro-max-skill/src/ui-ux-pro-max/scripts/search.py "<query>" --domain style|color|typography|ux|icons`. Its rules apply to `crates/dictate-cli/web`, `crates/dictate-app/ui` and the island.
- `.skills/humanizer/SKILL.md` — read it before writing prose a person reads: app copy. Remove the AI tells it lists, keep every fact and every number exactly as measured.
