# 0041. Modals own paste, pasted text is stripped of escapes and control bytes, and bracketed panes get paste markers

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::handle_paste_event`, `App::send_paste`), `crates/kodade-cli/src/endpoints.rs` (`Router::send_awaiting`), `crates/kodade-cli/src/paste.rs` (`sanitize`, `strip_escape`, `wrap`, `chunks`)

## Context
A paste can arrive while an overlay is open, and the daemon writes pane input
as-is. Pasted text can carry escape sequences, such as an OSC 52 clipboard write
or a CSI cursor move, and stray control bytes. A malicious paste must not drive
the terminal. This mirrors the desktop app's `paste.ts`.

## Decision
- A modal owns paste just as it owns keys. Only the command center uses text
  input; every other center route deliberately consumes the paste.
- `sanitize` applies, in order:
  1. normalize `\r\n` to `\n` first, so the later CR strip cannot split a line;
  2. drop each `ESC` sequence in full: a CSI (`ESC [ ... final`, final byte
     0x40-0x7e after parameter and intermediate bytes), an OSC (`ESC ] ...` ended
     by BEL 0x07 or ST `ESC \\`), or any other two-byte `ESC x` escape;
  3. drop remaining C0 control characters (0x00-0x1f), including a lone CR,
     except `\n` and `\t`.
- `send_paste` frames text for the focused pane via `wrap`. Bracketed-paste panes
  get the paste markers so the program can tell a paste from typing (the daemon
  writes the bytes without adding any); otherwise `\n` becomes `\r`, the byte a
  terminal sends for Enter. `chunks` splits at 64 KB (`CHUNK_SIZE`), and
  each chunk goes through `Router::send_awaiting`, which waits for space in the
  endpoint's bounded writer queue instead of dropping or sleeping, so a large
  paste arrives complete and in order at the writer's own pace.

## Consequences
Forwarding a paste past an open modal types it into the pane behind it. Skipping
sanitizing lets pasted text write the host clipboard or move the cursor. Ordinary input keeps `send`'s non-blocking `try_send`, which reports a busy
connection rather than stalling typing; only paste waits. Tests cover the OSC 52
and CSI cases, a 200 KB paste (three full 64 KB chunks plus the tail), and a
1.5 MB paste through an 8-slot queue that must arrive complete and in order.
