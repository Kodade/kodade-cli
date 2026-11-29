# 0059. The client chooses its session, connects, handshakes and frames messages before it touches the terminal

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/main.rs` (`main`, `attach`, `tui`, `handshake`), `crates/kodade-cli/src/commands.rs` (`request`, `REQUEST_TIMEOUT`), `crates/kodade-cli/src/app.rs` (`write`), `crates/kodade-cli/src/connection.rs` (`uses_launch_directory`, `inherited_context`, `connect_with_command`)

## Context
`kodade-cli` runs either locally or against a host over SSH (`--remote`, #23).
Several things go wrong if connection setup is casual: a destructive scripting
verb that spawns a daemon as a side effect, a forwarded socket that gets a
local daemon started in its place, a protocol mismatch discovered after the
terminal is already in raw mode, an SSH forward that closes before the request
is sent, or a half-open daemon that hangs a scripting verb forever.

## Decision
- Commands that never open a session socket run locally; `session` verbs pass
  through to the host when `--remote` is set.
- Only a plain local launch (no subcommand, explicit session, inherited context,
  remote or socket) chooses a workspace from its calling directory. Inherited
  pane context applies only when no explicit endpoint was selected.
- `--remote` sets up the SSH forward once. The tunnel guard (`_tunnel`) must
  outlive every request so the forward stays open; dropping it removes the
  socket.
- Only creation operations start a missing local session. Read-only and
  destructive commands never create a new session as a side effect.
- `attach` spawns a daemon in the background only when the socket is this
  host's own socket path and nothing answers. A `--remote` tunnel socket differs
  from the local path and must not trigger a local daemon;
  `remote::resolve_socket` already ensured the remote daemon is up. When several
  starters race to start the daemon, connecting to the winner counts as success.
- The config is loaded only in the command arms that use it, so `config
  validate` does not print its warnings twice.
- `tui` sends a versioned `Hello` and `handshake` verifies that the daemon
  speaks our protocol (reading the opening `Welcome`, treating a version
  mismatch or an `Error` reply as a rejection) before the terminal is put in
  raw mode. A mismatch prints a clean message and exits 1 with no half-drawn
  screen (#23).
- The TUI subscribes so it learns about session-level changes (a rename moves
  the socket under it). Subscribed connections receive notifications as
  `Event::Notification` instead of `ServerMessage::Notification`.
- `request` resolves its socket through the caller (`remote::resolve_socket`),
  so `--remote` transparently redirects every scripting command through the
  forwarded local socket (#23).
- One request is capped at `REQUEST_TIMEOUT` (10 s, connect plus first reply
  line) so a half-open daemon cannot hang a scripting verb forever.
- The client writes one encoded message per socket write so the framing stays
  newline-delimited.

## Consequences
Moving the handshake after raw mode, dropping `_tunnel` early, letting
destructive verbs create sessions, or batching several messages in one write
each breaks `--remote`, leaves the terminal garbled on a version mismatch, or
corrupts the wire framing. Honouring inherited context over an explicit endpoint
sends commands to the wrong daemon.
