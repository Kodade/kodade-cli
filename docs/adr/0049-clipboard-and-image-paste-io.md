# 0049. Clipboard writes are bounded, client-owned and fall back to OSC 52; image paste opens files without blocking

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/clipboard.rs` (`Clipboard`, `native_payload`, `run_native`), `crates/kodade-cli/tests/clipboard_tui.rs`, `crates/kodade-cli/src/image_paste.rs` (`read_file`)

## Context
The attached client, not the daemon, owns the clipboard. Native backends can
stall. `clip.exe` reads redirected input through the active console code page,
so its documented pipe interface cannot promise UTF-8 survives unchanged. The
clipboard stays on this client while an image goes to the selected daemon, and a
clipboard action must not hang on a FIFO or device path.

## Decision
- Keep one active write plus the newest queued request, without blocking
  rendering.
- `clip.exe` payloads are UTF-16LE with a BOM, which makes the encoding explicit.
- A remote (SSH) endpoint never selects a native program; the decision is
  deterministic and does not mutate the process environment.
- A stalled host backend is cut off after a two-second cap and the TUI falls back
  to OSC 52 on its own controlling PTY (helpers are killed by process group, see
  [0025](0025-helper-process-groups.md)).
- Image paste opens the path with `O_NONBLOCK` on Unix, which also closes the
  metadata/open race, then checks the opened file rather than the path.

## Consequences
Checking metadata first and opening later reintroduces the race, and a blocking
open on a FIFO hangs the action. `clipboard_tui.rs` runs the TUI under `script`,
which supplies the controlling PTY crossterm requires (a pipe makes the TUI
reject raw mode before it receives copies), and kills the fixture's whole process
group on cleanup.
