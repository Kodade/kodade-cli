# DRAFT. Scripted waits read panes by id at the socket seam, never through the layout

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/commands.rs` (`poll_pane`, `read_pane`), `crates/kodade-cli/src/main.rs` (`wait_output`, `pane`)

## Context
`agent wait` and `pane wait-output` must see panes in background tabs and
workspaces, and `pane wait-output` may need the daemon's durable scrollback.
`poll_pane` only exposes screen snapshots, and the layout alone hides panes that
are not on screen.

## Decision
- `poll_pane` polls `Query(Pane)` rather than the layout so a pane in a
  background tab or workspace is still visible. It returns false on timeout (the
  caller exits 2); a `None` timeout waits forever.
- `read_pane` fetches pane text exactly as `pane read` does, including
  scrollback when requested. Keeping it at the socket seam makes waits work for
  background tabs and workspaces too.
- `wait_output` reads through that same pane-id seam because it needs durable
  history when requested. It waits on a literal or regex match in the visible
  screen or scrollback. The pane id is never re-resolved, so if the pane is
  replaced the wait fails safely instead of attaching to a new pane.

## Consequences
Resolving the pane again by name on each poll would silently follow a
replacement pane; polling the layout would stop seeing background panes.
