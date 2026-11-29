# 0006. Session sockets: public name, private hook link, atomic rename, safe stale-socket removal

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Session`, `socket_dir`, `hook_socket_path`, `remove_stale_socket`, `run`, `load_session`, `rename_session`, `Replacement`), `crates/kodade-cli-proto/src/lib.rs` (`Event::SessionRenamed`), `crates/kodade-cli/src/app.rs` (`Update::SessionRenamed`)

## Context
Each live session is one `<session>.sock` that `session ls` scans, and agent
hooks inside panes must keep reaching their daemon across renames and live
upgrades. Two daemons can race for a name, and `session rename` moves the
socket under attached clients (#16). Path length limits are in
[0007](0007-unix-socket-path-limit.md).

## Decision
- `socket_dir` holds one `<session>.sock` per live session. `session ls` scans
  its direct `*.sock` children, so it is part of the public surface; hook
  transport is deliberately kept out of it. The hook socket path is keyed by
  PID: unique among concurrent daemons and comfortably under sockaddr limits.
- The per-daemon hook link injected into every pane survives a session rename,
  so already-running agent hooks keep reaching the daemon. The bound socket
  path is stored on `Session` because `session rename` renames the file in
  place; teardown reads it there, not the start value. The session name sits
  behind a lock for the same reason (#16).
- On startup the socket name wins over whatever the state file recorded (it may
  have been renamed or copied), so `save` and teardown stay on that path; this
  is applied before restored panes inherit their environment. A PID-reused stale
  socket is removed only after this process has exclusively bound the public
  session name; a live socket never is. Binding succeeding means no live daemon
  owns the session, so restore is safe.
- `remove_stale_socket` probes with a datagram socket. BSD can return
  ECONNREFUSED for a full stream listen backlog; a datagram probe does not
  enqueue a stream connection, and a live stream endpoint reports EPROTOTYPE
  even when its accept queue is saturated.
- `rename_session` links then unlinks instead of `exists()` + `rename`:
  `hard_link` fails when the target exists, so two daemons cannot race onto one
  name. The listener stays bound to the inode, so it answers on both paths until
  the old one is unlinked.
- `Event::SessionRenamed` carries the new socket path. The attached client
  follows the rename and updates its stored socket so one-shot requests, such
  as copy mode's `ReadPane`, keep working. Shells spawned before the rename keep
  the old `KODADE_SESSION` / `KODADE_SOCKET` values.

## Consequences
Moving hook sockets into the public directory would make `session ls` list
them; probing with a stream socket can misreport a busy live daemon as stale;
keeping the old socket path in the client breaks copy mode after a rename.
