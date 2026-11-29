# 0056. Remote attach runs entirely through the user's ssh, with no credential handling

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/remote.rs` (`resolve_socket`, `connect_endpoint`, `Tunnel`, `control_path`, `control_opts`, `run_session`, `run_doctor`, the `*_args` builders), `crates/kodade-cli/src/machines.rs`, `crates/kodade-cli/src/guide.rs`

## Context
`--remote` must work for any host the user can already `ssh` to, without
Ködade storing passwords, keys or tokens (#23), and without new dependencies.
Credentials are never proxied. The bundled guide must work before config,
inherited context or transport exist.

## Decision
- Everything runs through the user's `ssh` (their config, agent and keys). A
  multiplexed control master (`ControlPersist`) keeps the extra `ssh`
  round-trips cheap. OpenSSH's Unix-to-Unix `-L` forwarding bridges the remote
  socket to a local one that the rest of the CLI treats exactly like a local
  daemon.
- Saved SSH machine profiles are local client state only; OpenSSH remains
  responsible for credentials, host keys and connection multiplexing.
- `resolve_socket` is the single funnel: local sessions return the daemon socket
  directly; `--remote` sets up or reuses the forward and returns its local end.
  Every socket-using path goes through it so `--remote` applies uniformly (#23).
- All `ssh` calls share one control-path template (`%C` expands to a
  per-connection hash) so they multiplex over one connection.
- `connect_endpoint` steps: verify the remote `kodade-cli` runs (failing with
  the install hint, which mirrors the README), start the remote daemon detached
  (the command backgrounds the daemon with `nohup`, so a second daemon that
  finds the session owned exits on its own and the ssh exit status stays zero; a
  non-zero status or an ssh failure is a real start failure and is reported),
  ask for the remote socket path (`-s NAME` scopes it to the session), forward
  it to a fresh local socket, then wait up to `TUNNEL_TIMEOUT` for the forwarded
  socket to accept connections.
- Dropping a `Tunnel` ends forwarding and clears the local socket; the control
  master is left for `ControlPersist` to reap so re-running `--remote`
  reconnects without a fresh handshake.
- Remote `session` verbs run on the host over the control connection; `session ls`
  output is prefixed with `host:` so each session's machine is clear (#23).
- `run_doctor` diagnoses a remote endpoint without installing or starting its
  daemon.

## Consequences
Adding a credential store or an SSH library would break the "your ssh, your
keys" promise. The `*_args` tests pin the exact ssh argument shapes.
