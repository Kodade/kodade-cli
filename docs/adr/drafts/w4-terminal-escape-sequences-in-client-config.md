# DRAFT. The terminal background is queried with OSC 11 only for the auto theme, before raw mode

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/config.rs` (`terminal_background`, `Config::resolve_theme`, `NotifyToast`)

## Context
Auto theme choice needs the host terminal's background, but a terminal query can
hang, pollute input, or be unsupported (#24).

## Decision
- OSC 11 runs only for `ThemeChoice::Auto`. Named, `dark` and `light` themes
  resolve fixed built-ins and never query the terminal (#24).
- The reply is `ESC ] 11 ; rgb:rrrr/gggg/bbbb BEL`. The query is sent and read
  before the TUI enters raw mode.
- The read is guarded by `libc::poll` on stdin with a 100 ms timeout so a
  silent terminal cannot stall startup. SAFETY: the `pollfd` is one initialized
  entry that outlives the call.
- `NotifyToast::System` emits OSC 777 / OSC 9 so the host terminal raises a
  desktop notification.

## Consequences
Querying for non-auto themes makes startup depend on the terminal answering.
The test that named/dark/light arms do not query guards this.
