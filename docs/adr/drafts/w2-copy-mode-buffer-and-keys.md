# DRAFT. Copy mode owns a throttled full-history buffer and keeps `e` for the editor

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::handle_layout`, `App::refresh_copy`, `App::handle_copy_key`)

## Context
Copy mode browses scrollback with vi motions and can yank to a clipboard or
open the buffer in an editor.

## Decision
- The copy-mode buffer is refreshed separately and throttled in the event loop
  when the pane produced new output, not from the visible screen on every
  layout, so a busy pane does not flood the socket.
- Yank goes through the local clipboard, with OSC 52 retained for SSH and for
  hosts without clipboard tools.
- `e` opens the buffer in an editor in a NEW pane, never the agent's pane.
  Because `e` is the editor, word-end is `E` (WORD-wise).

## Consequences
Refreshing on every snapshot floods the daemon; opening the editor in the
agent's pane would type into the agent.
