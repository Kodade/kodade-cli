# DRAFT. Per-machine client state is keyed by endpoint, and only the selected endpoint drives the canvas

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::run_loop`, `endpoint_layouts`, `endpoint_notifiers`, `pending_notifications`, `sidebar_flat`, `DragState`)

## Context
One client can hold several machine endpoints. Daemon-local ids (pane,
workspace) collide across machines, and a saved machine's event carries its
remote Unix socket path, which is not usable locally.

## Decision
- Per-machine snapshots stay available while a disconnected endpoint
  reconnects. The canvas always renders the selected endpoint only; background
  machines keep cached snapshots, but only the selected endpoint is allowed to
  alter the active canvas.
- Notifications are keyed by endpoint so colliding pane ids can never make
  `NotificationJump` target another daemon; unread notifications are retained
  while another endpoint is selected.
- Flat sidebar rows for every endpoint cache wrap daemon-local ids with the
  endpoint, so collision-free input routing is preserved.
- A mouse press belongs to the pane and endpoint that received it even if focus
  changes before crossterm reports its release (`DragState`).
- A saved machine's connected event carries its remote Unix path; its worker
  immediately reconnects and then publishes the forwarded local socket instead,
  and the local endpoint is handled separately.

## Consequences
Keying anything by bare `PaneId` or `WorkspaceId` mixes machines; letting a
background endpoint update the canvas flickers the view between machines.
