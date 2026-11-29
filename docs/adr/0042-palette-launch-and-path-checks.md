# 0042. Palette actions never recurse or own the UI task, launch commands go to the daemon, and PATH checks never execute anything

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::activate_palette`, `config::Action::CommandCenter`), `crates/kodade-cli/src/palette.rs` (`with_plugin_context`), `crates/kodade-cli/src/doctor.rs` (`tool_check`)

## Context
The command center can run any bound action and extension commands that spawn
child processes. The client PATH can differ from the attached daemon's, notably
over SSH, and diagnostics should be safe to run on any machine.

## Decision
- A command-center invocation must never recurse into itself, so
  `CommandCenter` is excluded from what the palette can run.
- A palette action must never own the UI task: child stdio stays off the raw
  terminal and completion is reaped in a background `tokio::spawn`.
- The palette's entry commands for the most-used bundled manifests are the
  reliable, documented ones and are sent to the attached daemon instead of
  probing this client's PATH, which keeps remote sessions honest. The palette
  knows no TUI state beyond the live binding table.
- `doctor` checks PATH without running an executable or interpreting shell syntax.

## Consequences
Running the palette from the palette nests overlays; a child that inherits the
terminal corrupts the TUI. Probing the client PATH advertises agents a remote
daemon cannot start.
