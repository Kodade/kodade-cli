# 0036. Copy mode draws plain-text history from a throttled full-history buffer and keeps `e` for the editor

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/render.rs` (`render_copy`, `copy_line`, `pane_lines`, `run_spans`, `render_cursor`), `crates/kodade-cli/src/mode.rs` (`CopyMode`), `crates/kodade-cli/src/app.rs` (`App::handle_layout`, `App::refresh_copy`, `App::handle_copy_key`)

## Context
Copy mode (#7) navigates the joined scrollback and screen as plain lines in
absolute line coordinates, with vi motions, yank and an editor handoff. The live
screen carries per-cell colors, but scrollback fetched for copy mode is text
only, and a mouse selection (#12) must highlight only in the pane it started in.

## Decision
- The copy-mode buffer is refreshed separately and throttled in the event loop
  when the pane produced new output, not from the visible screen on every
  layout, so a busy pane does not flood the socket.
- The copy-mode pane draws its own plain-text viewport: history lines from `top`,
  selection in `theme.selection`, search matches in `theme.accent`, cursor cell
  reversed. Priority is cursor, then selection, then search match, then base
  text. A cursor resting at or past end-of-line gets a trailing highlighted
  cell. The frozen cell colors of the live screen are deliberately not
  reproduced.
- Every other pane draws the styled live screen through `pane_lines`, shared with
  copy mode's line splitting so both look the same, plus any live mouse
  selection, whose runs are split where the selection starts or ends.
- The block cursor is drawn only on the live focused pane, inside the pane
  border.
- Yank goes through the local clipboard, with OSC 52 retained for SSH and for
  hosts without clipboard tools.
- `e` opens the buffer in an editor in a NEW pane, never the agent's pane.
  Because `e` is the editor, word-end is `E` (WORD-wise).

## Consequences
Refreshing on every snapshot floods the daemon; opening the editor in the
agent's pane would type into the agent. Adding colors to copy mode needs styled
scrollback from the daemon first. The copy-mode tests in `mode.rs` cover motion,
search and yank text; `selected_cells_take_the_theme_selection_background`
covers selection splitting.
