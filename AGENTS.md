# kodade-cli

Ködade CLI is a lightweight terminal workspace (TUI multiplexer) for agent
CLIs: workspaces, tabs, and panes with agent-state awareness, mouse support,
and persistent sessions. It is the terminal-native companion to the Ködade
desktop app and follows the herdr layout model. "Done" for v1 is a single
binary that a Ködade user can run over SSH or in any terminal and manage
several agent panes without the desktop app.

## Status
v0.3.0 supports Linux/macOS on arm64 and x86_64. It adds independent clients,
command/attention palettes, guarded agent automation, machine workspaces,
extensions, live integrations, images, compact views, verified updates,
theme-aware terminal queries, and Unix live daemon handoff. Windows remains
deferred. Graphics has a bounded Kitty subset; underline rendering is basic
only. Existing v0.2.1 daemons require a separately named v0.3.0 session.
The competitive ledger and release evidence live in
docs/features/herdr-parity/PLAN.md; release process: docs/RELEASING.md.

## Commands
```bash
cargo build
cargo run
cargo test
cargo fmt && cargo clippy
python3 scripts/check-comments.py
```

## Architecture
Rust workspace: `kodade-cli-proto` (socket types), `kodade-cli-daemon` (PTY host, session state, agent detection), `kodade-cli` (ratatui client + scripting CLI). See docs/DEVELOPMENT.md. v0.2.0 milestone plan and binding design decisions: docs/features/v0-2-parity/PLAN.md.

## Conventions & Gotchas
- Köd[Name] uses the umlaut in prose, docs, comments, and UI strings. ASCII
  only in filenames, identifiers, binary names, and URLs.
- Rust project — the desktop app's "keep Rust thin" rule does not apply here;
  this is all Rust by design.
- Wrap official agent CLIs through the user's login shell; never proxy
  credentials.
- Progressive disclosure: clear defaults, visible state, escape hatches.
- No code comments. `scripts/check-comments.py` fails CI on new ones (ratchet
  baseline `scripts/comment-baseline.json`, which only shrinks). Put the reason
  in a name, a test, or an ADR in `docs/adr/`. Burn down old ones with the
  repo skill `delete-comment`.

## Out of Scope
- KödWork background tasks, GitHub/review integration, KödChat — desktop-app
  surfaces, not CLI surfaces.
- No hosted service, no telemetry, no credential handling.
- Not an estimating tool; general-purpose ADE companion.
