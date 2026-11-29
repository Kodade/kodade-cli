# 0020. A live upgrade hands PTYs over in staged steps and the source stays authoritative until the final commit

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`CapturedHandoff`, `Replacement`, `ReaderControl`, `Session::capture_handoff`, `Session::upgrade`, `import_handoff`, `run_import`, `Pane::capture_handoff`, `Pane::import_handoff`, `read_pty`, `finish_session`), `crates/kodade-cli-daemon/src/handoff.rs` (manifest, staging endpoint, `send`/`recv` descriptor transfer, commit handshake, master adapter)

## Context
A source daemon passes its PTY masters (SCM_RIGHTS), layout, terminal state and
sockets to a replacement daemon over a Unix socket without ending the agents
running in the panes. Until the replacement acknowledges ownership, the source
must be able to carry on exactly as before, so every step before that point has
to be undoable. If the import fails, the old daemon must still own every PTY and
every public socket alias. macOS and Linux differ in accept and descriptor
semantics. Terminal-state replay is [0021](0021-handoff-terminal-state-replay.md);
the unsafe descriptor invariants are [0023](0023-descriptor-and-poll-unsafe-invariants.md).

## Decision
- The source keeps each PTY master until a later commit handshake. SCM_RIGHTS
  duplicates descriptors, so a rejected import leaves running panes untouched.
- The handoff manifest is independently versioned. Version 2 adds parser-owned
  keyboard and capability state; older importers must reject it rather than
  silently drop a pane's negotiated input. Pane runtime data carries history as
  a bounded `history_ansi`; vt100's private state is never serialized.
- The source authenticates and sends the bounded JSON manifest before any
  descriptor, and sends duplicates only after the importer accepted it. The
  importer must import or close every descriptor it receives.
- Layout validation belongs to the importer, after it accepted the transport,
  so a new daemon can report a precise import error while the source still owns
  every PTY.
- The importer binds a temporary private endpoint. This must never be the
  public or hook socket alias; the source keeps those paths until its final
  commit, and switches them only after the importer acknowledges it has built
  its paused runtime and bound its listener.
- The final transfer of read and cleanup ownership is a separate step; until it
  succeeds a prepared target stays paused and the source may roll back.
- BSD `accept` inherits the listener's nonblocking mode. The authenticated
  handshake is blocking with deadlines on both sides, including macOS.
- Reader pause: a handoff pauses each PTY reader and waits for its
  acknowledgement before any other process receives a duplicated master. The
  reader publishes the acknowledgement before it waits, so a caller that sees it
  knows no read is in flight. `read_pty` re-checks for a pause that arrived while
  `poll` was asleep and acknowledges it before consuming the readable bytes.
  `ReaderControl` returns false once teardown begins.
- Reader wake: `read_pty` polls the PTY and a private wake socket (`ReaderWake`)
  with no timeout. `pause` and `shutdown` write one byte to the wake socket
  after changing the shared state, so an idle reader acknowledges at once
  instead of on a timer tick. The state under the lock stays authoritative; the
  byte only wakes `poll`, so a full or stale wake buffer is harmless and is
  drained before the state is re-checked. The PTY descriptor flags are never
  changed for this.
- Capture: layout ids and runtime state are snapshotted only after every source
  reader has acknowledged its pause. Each pane captures only bounded,
  replayable terminal state. `CapturedHandoff` is the rollback authority: dropping
  it on any validation, transfer or importer failure resumes every reader before
  the source serves again. The upgrade freezes source mutation and transfers
  ownership only after the target reports readiness, and the target's own
  cleanup runs before the capture guard resumes the source (`captured` drops
  after the method so the target is gone and aliases are restored first).
- Import: the importer starts every pane paused; the source keeps reading until
  the ownership stage commits. Terminal replies captured before a successful
  handoff are flushed before new PTY output is consumed; failed imports never
  flush them, so the source continues with its original queue.
- Importer ordering: SIGTERM handling is installed before readiness is
  acknowledged, so the default disposition never applies once the source
  releases ownership. A lost acknowledgment can still roll the source back, so
  the importer neither reads output nor takes deletion rights until it is
  released. Every fallible staging step finished before the acknowledgment, and
  the published listener is already registered with the replacement runtime.
- Source exit: the replacement owns the PTYs and public sockets, so the source
  avoids the master `Drop` (which writes EOT) and leaves the replacement's paths
  alone. Every tracked client handler acknowledges delivery by completing its
  terminal write; the listener waits for those, bounding stalled peers but never
  racing healthy clients against a fixed exit delay (elapsed time is not an ack).
  Final SIGTERM publication holds dispatch but is allowed to close.
- Linux marks a running executable as deleted after an atomic update; the
  original path then names the verified replacement, so the upgrade accepts it.
- Tests keep an unauthorized peer connected until authentication is checked; an
  early disconnect exercises a different error.

## Consequences
Removing any acknowledgment or reordering these stages can leave two daemons
reading one PTY, lose terminal replies, kill agents on a rollback, or leave a
session with no daemon owning its PTYs (committing earlier, or validating layout
inside the transport). The handoff tests (rejected import, unauthorized peer,
version mismatch) guard the flow, and tests such as
`retiring_daemon_waits_for_backpressured_client_upgrade_notice` guard the exit
path, including that a committed epoch produces `Upgrading`, not `Shutdown`,
even when model shutdown wins the select before the upgrade broadcast is
consumed.
