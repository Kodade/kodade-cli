# DRAFT. Clipboard writes are bounded, client-owned, and fall back to OSC 52

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/clipboard.rs` (`Clipboard`, `native_payload`, `run_native`), `crates/kodade-cli/tests/clipboard_tui.rs`

## Context
The attached client, not the daemon, owns the clipboard. Native backends can stall. `clip.exe` reads redirected input through the active console code page, so its documented pipe interface cannot promise UTF-8 survives unchanged.

## Decision
- Keep one active write plus the newest queued request, without blocking rendering.
- `clip.exe` payloads are UTF-16LE with a BOM, which makes the encoding explicit.
- A remote (SSH) endpoint never selects a native program; the decision is deterministic and does not mutate the process environment.
- A stalled host backend is cut off after a two-second cap and the TUI falls back to OSC 52 on its own controlling PTY.

## Consequences
`clipboard_tui.rs` runs the TUI under `script`, which supplies the controlling PTY crossterm requires (a pipe makes the TUI reject raw mode before it receives copies), and kills the fixture's whole process group on cleanup. See also the process-group ADR.
