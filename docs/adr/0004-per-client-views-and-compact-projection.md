# 0004. Each socket connection has an independent view; legacy mutations stage it under one lock

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`ClientView`, `Session` (`view_dispatch`), `handle_script`, `handle_view`, `set_view_terminal_colors`, `snapshot_for`, `build_file_stable`, `pane_sizes`, `snapshot_at`, `serve_client`), `crates/kodade-cli/src/app.rs` (`App::compact_enabled`)

## Context
Several clients can attach to one session. Mutation code was written against one
global selection, and PTY size is a single value per pane.

## Decision
- `ClientView` holds selection and viewport state for one connection. It is never
  persisted and is dropped with the connection, so a detached client cannot
  change a later client's view. The stored session selection stays the
  scripting/persistence default.
- A request from an attached client is run through the legacy global mutation
  implementation by temporarily installing only that client's selection under
  `view_dispatch`. The staging must not escape to another socket or into
  persisted state; persisted/script projections are read without observing
  another connection's staging (`build_file_stable`). Everything that needs the
  selection to stay put holds `view_dispatch` (for example workspace launch, so
  simultaneous launches cannot create duplicates).
- One-shot CLI requests share the persisted selection until a `Hello` creates an
  interactive view, preserving focus-then-act script flows.
- The foreground application's size is set before delivering input, since it
  may inspect its PTY as soon as the write wakes it. A view-changing operation
  becomes the PTY size arbiter, under the same dispatch lock, so another client
  cannot publish dimensions between arbitration and dispatch. Read-only queries
  do not resize a session another client is using. The client draws a one-cell
  border on every side of each pane, which `pane_sizes` accounts for.
- Terminal colors: an interactive view's palette is published to the pane a
  focus or creation command selects during dispatch; CLI/script connections
  never render a palette, so their absent report must not clear the interactive
  view's palette.
- Snapshots: detection stays session-wide; only selection and scrollback are
  viewer state. Compact clients still get every pane's identity for the switcher
  while the projected tree controls visibility and physical sizing. The parser
  stays at its live screen between snapshots; a view's scroll offset is
  installed only long enough to render its own historical viewport.
- Compact view (`SetCompactView`) is a daemon-side per-client projection: it
  shows only the focused pane for that client while the shared tab tree and its
  PTYs stay intact. It is never a shared zoom mutation, so one client narrowing
  its terminal does not change what other clients see. The width threshold
  leaves enough room for a usable shell.
- `serve_client` observes pending clipboard copies under the old focus before
  applying a focus change, so hidden writes cannot become visible because the
  input message won the tick race. A rejected interactive action (for example a
  dirty worktree removal) is reported to the attached TUI so it is not stranded;
  one-shot callers still get the Error as their reply.

## Consequences
Dropping the staging lock or sharing the selection lets one client move
another's focus, scroll, size or clipboard. Implementing compact as a zoom
mutation would resize every attached client. Guarded by
`two_socket_clients_keep_selection_scroll_and_size_independent`.
