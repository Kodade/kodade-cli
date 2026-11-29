# DRAFT. Terminal-facing data on the wire is scoped, bounded, and opt-in

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-proto/src/lib.rs` (`ServerMessage::Clipboard`, `TerminalColors`, `standard_xterm_rgb`, `CellColor`, `ClientMessage::SetTerminalColors`, `PasteImage`, `QueryKind::Image`, `ImageData`, `SessionSettings`, `Event::SessionRenamed`)

## Context
Panes run arbitrary programs that emit OSC sequences, images and clipboard
requests, while several clients can be attached to one session.

## Decision
- An OSC 52 clipboard write is delivered only to the attached client currently
  viewing that pane.
- `TerminalColors` are the colors the attached client actually uses; the daemon
  retains them only to answer read-only terminal color queries from that pane.
  `SetTerminalColors` never changes terminal colors. Slots 0-15 follow the
  client theme (`Indexed(0..16)` maps through the theme's `[ansi]` palette);
  16-255 use the fixed xterm extension in `standard_xterm_rgb` so every client
  renders and answers queries identically.
- `PasteImage` uploads a bounded PNG and pastes its private path without
  submitting input. Layouts carry image metadata only; `QueryKind::Image`
  fetches pixel data when a revision changes. Image data is validated base64,
  bounded to 8 MiB decoded per image. Placements carry a pixel offset from the
  cell's upper-left corner.
- `[session]` features (persisted scrollback, resumed agents) are opt-in because
  they can retain terminal data.
- OSC 8 links ride in `Screen.links` as exclusive horizontal ranges per row.
- `SessionRenamed` carries the new socket path. Shells spawned before the rename
  keep the old `KODADE_SESSION` / `KODADE_SOCKET` values.

## Consequences
Broadcasting clipboard writes or retaining terminal data by default would leak
between clients and into persisted state.
