# DRAFT. Palette actions never recurse and never own the UI task

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::activate_palette`, `config::Action::CommandCenter`)

## Context
The command center can run any bound action and extension commands that spawn
child processes.

## Decision
- A command-center invocation must never recurse into itself, so
  `CommandCenter` is excluded from what the palette can run.
- A palette action must never own the UI task: child stdio stays off the raw
  terminal and completion is reaped in a background `tokio::spawn`.

## Consequences
Running the palette from the palette nests overlays; a child that inherits
the terminal corrupts the TUI.
