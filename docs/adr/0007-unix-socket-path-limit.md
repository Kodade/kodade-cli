# 0007. The stricter macOS 104-byte Unix socket path limit applies everywhere

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`MAX_UNIX_SOCKET_PATH_BYTES`, `staging_alias`), `crates/kodade-cli/src/local_endpoint.rs` (tests), `crates/kodade-cli/tests/agent_automation.rs`, `scripts/terminal-keyboard-tui-smoke.py`, `scripts/ssh-smoke-test.py`

## Context
macOS limits `sockaddr_un::sun_path` to 104 bytes, Linux allows 108. The macOS
default temporary directory is already long enough that `TMPDIR` paths alone
consume most of the limit, and exceed it once a session socket suffix is added.
OpenSSH's `ControlPath=.../cm-%C` expands to a long hashed name and hits the
same limit (the remote runtime directory is in
[0058](0058-remote-forwarding-runtime-dir.md)).

## Decision
- The stricter limit applies on every platform (`MAX_UNIX_SOCKET_PATH_BYTES`) so
  a session valid on one platform can be upgraded on both.
- When a handoff staging path would exceed it, `staging_alias` points a short,
  unpredictable name in sticky `/tmp` at the staging directory. Socket creation
  through the symlink still creates entries in the runtime directory, preserving
  same-filesystem atomic renames.
- Tests create their sockets under `/tmp` on every platform, macOS included;
  `std::env::temp_dir()` is not used.
- The keyboard smoke creates `XDG_RUNTIME_DIR` (the session socket directory)
  under `/tmp` instead of the default temporary directory. The SSH smoke keeps
  its `ControlPath=.../cm-%C` below the limit.

## Consequences
Using the looser Linux limit breaks cross-platform upgrades. Using
`std::env::temp_dir()` or the default temporary directory makes socket tests and
smokes fail on macOS with a path too long to bind.
