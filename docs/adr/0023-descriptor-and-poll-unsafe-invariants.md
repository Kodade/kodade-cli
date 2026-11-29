# 0023. Descriptor, poll and SCM_RIGHTS unsafe blocks rely on stated ownership invariants

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`run_import`, `Session::import_handoff`, `Pane::import_handoff`, `read_pty`), `crates/kodade-cli-daemon/src/handoff.rs` (master adapter, `send`/`recv`), `crates/kodade-cli-daemon/src/pty_io.rs`

## Context
The daemon wraps raw descriptors received over SCM_RIGHTS, duplicates PTY
descriptors and polls them. Each `unsafe` block depends on an invariant the
compiler cannot see. This repo has no code comments, so the invariants live here.

## Decision
These invariants must hold at every `unsafe` site:
- `run_import`: the fds were just taken from SCM_RIGHTS and the importer takes
  sole ownership. `Session::import_handoff` and `Pane::import_handoff` are
  `unsafe fn`: every descriptor must be open and owned by the caller, who must
  not use or close it afterwards. `into_raw_fd` releases our ownership to the pane.
- `read_pty`: the `poll` call receives a two-element array of initialized
  `pollfd`s (PTY and `ReaderWake`) that outlives it; both descriptors are owned
  by the reader's `File` and its `ReaderControl`, which outlive the call.
- PTY IO (`pty_io.rs`): `fcntl` with `F_DUPFD_CLOEXEC`, `F_GETFL` and `F_SETFL`
  take scalar arguments and report bad descriptors; the duplicate is fresh and
  unowned by anything else; `poll` gets one initialized `pollfd` that lives
  through the call.
- Handoff transport: a received descriptor wrapped in the master adapter must be
  open and no longer owned or used by the caller (the wrapper takes sole
  ownership). `ioctl` calls use a descriptor owned by the file and an
  initialized or writable `winsize` that outlives the call. `tcgetpgrp` takes
  the descriptor by value and reports non-TTY descriptors. `CMSG_SPACE` is pure
  arithmetic for at most 64 descriptors; a zeroed `msghdr` is a valid empty
  message; the control buffer is sized with `CMSG_SPACE` so the first header and
  its data fit, and `iov` and control outlive `sendmsg`/`recvmsg`. On receive,
  the control buffer is initialized up to `msg_controllen`, the `CMSG_*` walk
  stays inside it, and each SCM_RIGHTS payload is read as whole `c_int`s within
  the header's declared length. `fcntl` takes scalars on a just-received open
  descriptor; `close` only takes the integer of a descriptor the caller owns.

## Consequences
Violating any of these is undefined behaviour or a double close of a PTY master.
Signalling invariants for `kill` are in
[0022](0022-adopted-child-signalling.md); the handoff flow is
[0020](0020-live-handoff-staging-and-rollback.md).
