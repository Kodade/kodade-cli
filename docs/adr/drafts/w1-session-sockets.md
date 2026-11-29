# DRAFT. Session sockets: public name, private hook link, bounded paths, safe stale-socket removal

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Session`, `socket_dir`, `hook_socket_path`, `remove_stale_socket`, `run`, `load_session`, `rename_session`, `Replacement`, `staging_alias`, `MAX_UNIX_SOCKET_PATH_BYTES`)

## Context
Each live session is one `<session>.sock` that `session ls` scans, and agent
hooks inside panes must keep reaching their daemon across renames and live
upgrades. Unix socket paths are length-limited and two daemons can race for a
name.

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
- macOS limits `sockaddr_un::sun_path` to 104 bytes, Linux allows 108. The
  stricter limit applies everywhere (`MAX_UNIX_SOCKET_PATH_BYTES`) so a session
  valid on one platform can be upgraded on both. When a staging path would
  exceed it, `staging_alias` points a short, unpredictable name in sticky `/tmp`
  at the staging directory; socket creation through the symlink still creates
  entries in the runtime directory, preserving same-filesystem atomic renames.

## Consequences
Moving hook sockets into the public directory would make `session ls` list
them; probing with a stream socket can misreport a busy live daemon as stale;
using the looser Linux limit breaks cross-platform upgrades.
