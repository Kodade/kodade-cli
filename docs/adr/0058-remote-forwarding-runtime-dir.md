# 0058. Remote forwarding sockets live in a short, private, owner-only runtime directory

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/remote.rs` (`runtime_dir`, `ensure_runtime_dir`, `ForwardPath`, `local_socket_path`)

## Context
Unix socket paths are capped by `sockaddr_un`: 104 bytes on macOS and 108 on
Linux. OpenSSH expands the control path's `%C` to 40 bytes and appends a
temporary suffix. Forwarding sockets in a shared or predictable directory can be
hijacked by another local user.

## Decision
- `runtime_dir` uses the `ssh` directory beside the session socket, but only
  while that path is at most `MAX_RUNTIME_DIR_BYTES` (currently 35), derived as
  `SUN_PATH_MIN_BYTES` (104) minus `SSH_CONTROL_HASH_BYTES` (40, the expanded
  `%C`) minus `SSH_CONTROL_NAME_AND_TEMP_SUFFIX_BYTES` (29: the `/cm-` file
  name, OpenSSH's temporary suffix, the terminating NUL and headroom).
  Otherwise it falls back to `/tmp/kodade-ssh-<uid>`.
- `ensure_runtime_dir` creates the directory with mode 0700 and refuses it
  unless it is a real directory owned by the effective uid with no group or
  other permission bits.
- Every forward owns a short, private directory (`ForwardPath`), even for the
  same host and session; the allocated directory is owned by this instance only
  and removed on drop.
- SAFETY (both `libc::geteuid` calls): it takes no arguments, touches no memory
  and cannot fail.

## Consequences
Raising `MAX_RUNTIME_DIR_BYTES`, or sharing one directory across forwards, risks
`ssh` failing with a "too long for Unix domain socket" error or another user
squatting on a path.
