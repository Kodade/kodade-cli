# DRAFT. Pasted text is stripped of escapes and control bytes before it reaches a PTY

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/paste.rs` (`sanitize`, `strip_escape`, `wrap`, `chunks`)

## Context
Pasted text can carry escape sequences, such as an OSC 52 clipboard write or a CSI cursor move, and stray control bytes. A malicious paste must not drive the terminal. This mirrors the desktop app's `paste.ts`.

## Decision
`sanitize` applies, in order:
1. normalize `\r\n` to `\n` first, so the later CR strip cannot split a line;
2. drop each `ESC` sequence in full: a CSI (`ESC [ … final`, final byte 0x40–0x7e after parameter and intermediate bytes), an OSC (`ESC ] …` ended by BEL 0x07 or ST `ESC \\`), or any other two-byte `ESC x` escape;
3. drop remaining C0 control characters (0x00–0x1f), including a lone CR, except `\n` and `\t`.

`wrap` frames the bytes: bracketed mode wraps them in the paste markers so the program can tell a paste from typing; otherwise `\n` becomes `\r`, the byte a terminal sends for Enter. `chunks` splits at 64 KB (`CHUNK_SIZE`) so the socket writer can pace large pastes.

## Consequences
Skipping sanitizing lets pasted text write the host clipboard or move the cursor. Tests cover the OSC 52 and CSI cases and a 200 KB paste (three full 64 KB chunks plus the tail).
