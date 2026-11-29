# DRAFT. Modals own paste, and bracketed panes get paste markers

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::handle_paste_event`, `App::send_paste`)

## Context
A paste can arrive while an overlay is open, and the daemon writes pane input
as-is.

## Decision
- A modal owns paste just as it owns keys. Only the command center uses text
  input; every other center route deliberately consumes the paste.
- `send_paste` frames text for the focused pane. Bracketed-paste panes get the
  paste markers; the daemon writes the bytes without adding any.

## Consequences
Forwarding a paste past an open modal types it into the pane behind it.
