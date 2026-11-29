# DRAFT. `theme = auto` keeps the current theme on reload

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::apply_theme`, `App::reload_config`)

## Context
`prefix R` re-reads `config.toml` and the theme without detaching. The
automatic theme detects the terminal background with an OSC 11 query, and that
query cannot run while the TUI owns the terminal.

## Decision
When the theme is `auto`, reload keeps the current resolved theme instead of
re-querying the terminal.

## Consequences
Re-running the OSC 11 query mid-session would race the input reader.
