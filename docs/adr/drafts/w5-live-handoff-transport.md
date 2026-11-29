# DRAFT. Live daemon handoff keeps the source authoritative until a final commit and passes descriptors with strict ownership

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/handoff.rs` (manifest, staging endpoint, `send`/`recv` descriptor transfer, commit handshake, master adapter)

## Context
A new daemon takes over running panes from an old one over a Unix socket with
SCM_RIGHTS. If the import fails, the old daemon must still own every PTY and
every public socket alias. macOS and Linux differ in accept and descriptor
semantics.

## Decision
- The source keeps each PTY master until a later commit handshake. SCM_RIGHTS
  duplicates descriptors, so a rejected import leaves running panes untouched.
- The handoff manifest is independently versioned. Version 2 adds parser-owned
  keyboard and capability state; older importers must reject it rather than
  silently drop a pane's negotiated input. Pane runtime data carries history as
  a bounded `history_ansi`; vt100's private state is never serialized.
- Layout validation belongs to the importer, after it accepted the transport,
  so a new daemon can report a precise import error while the source still owns
  every PTY.
- The importer must import or close every descriptor it receives.
- The importer binds a temporary private endpoint. This must never be the
  public or hook socket alias; the source keeps those paths until its final
  commit, and switches them only after the importer acknowledges it has built
  its paused runtime and bound its listener.
- The source authenticates and sends the bounded JSON manifest before any
  descriptor, and sends duplicates only after the importer accepted it.
- The final transfer of read and cleanup ownership is a separate step; until it
  succeeds a prepared target stays paused and the source may roll back.
- BSD `accept` inherits the listener's nonblocking mode. The authenticated
  handshake is blocking with deadlines on both sides, including macOS.
- Tests keep an unauthorized peer connected until authentication is checked; an
  early disconnect exercises a different error.
- Unsafe invariants: a received descriptor wrapped in the master adapter must
  be open and no longer owned or used by the caller (the wrapper takes sole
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
Committing earlier, or validating layout inside the transport, can leave a
session with no daemon owning its PTYs. The handoff tests (rejected import,
unauthorized peer, version mismatch) guard the flow.
