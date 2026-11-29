# DRAFT. Launch commands go to the daemon and PATH checks never execute anything

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/palette.rs` (`with_plugin_context`), `crates/kodade-cli/src/doctor.rs` (`tool_check`)

## Context
The client PATH can differ from the attached daemon's, notably over SSH, and diagnostics should be safe to run on any machine.

## Decision
- The palette's entry commands for the most-used bundled manifests are the reliable, documented ones and are sent to the attached daemon instead of probing this client's PATH, which keeps remote sessions honest. The palette knows no TUI state beyond the live binding table.
- `doctor` checks PATH without running an executable or interpreting shell syntax.

## Consequences
Probing the client PATH advertises agents a remote daemon cannot start.
