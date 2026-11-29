# DRAFT. A live upgrade hands PTYs over in staged steps and rolls back until ownership transfers

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`CapturedHandoff`, `Replacement`, `ReaderControl`, `Session::capture_handoff`, `Session::upgrade`, `import_handoff`, `run_import`, `Pane::capture_handoff`, `Pane::import_handoff`, `read_pty`, `finish_session`)

## Context
A source daemon passes its PTY masters (SCM_RIGHTS), layout, terminal state and
sockets to a replacement daemon without ending the agents running in the panes.
Until the replacement acknowledges ownership, the source must be able to carry
on exactly as before, so every step before that point has to be undoable.

## Decision
- Reader pause: a handoff pauses each PTY reader and waits for its
  acknowledgement before any other process receives a duplicated master. The
  reader publishes the acknowledgement before it waits, so a caller that sees it
  knows no read is in flight. `read_pty` re-checks for a pause that arrived while
  `poll` was asleep and acknowledges it before consuming the readable bytes.
  `ReaderControl` returns false once teardown begins.
- Capture: layout ids and runtime state are snapshotted only after every source
  reader has acknowledged its pause. Each pane captures only bounded,
  replayable terminal state. `CapturedHandoff` is the rollback authority: dropping
  it on any validation, transfer or importer failure resumes every reader before
  the source serves again. The upgrade freezes source mutation and transfers
  ownership only after the target reports readiness, and the target's own
  cleanup runs before the capture guard resumes the source (`captured` drops
  after the method so the target is gone and aliases are restored first).
- Terminal state: a pane's terminal handoff inspects cloned grids so capturing
  an editor's alternate screen cannot mutate its live parser or discard the
  shell beneath it. Graphics tracking follows cell movement, clear, reset and
  alternate-buffer changes while vt100 keeps interpreting controls. An incomplete
  control sequence is replayed after `Modes` are restored, because the mode
  parser already consumed that suffix when rebuilding its DCS state. The
  parser state borrowed for byte-by-byte tracking is put back before the
  complete frame is frozen, since `snapshot` reads callback-owned metadata.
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

## Consequences
Removing any acknowledgment or reordering these stages can leave two daemons
reading one PTY, lose terminal replies, or kill agents on a rollback. Tests such
as `retiring_daemon_waits_for_backpressured_client_upgrade_notice` guard the
exit path, including that a committed epoch produces `Upgrading`, not
`Shutdown`, even when model shutdown wins the select before the upgrade broadcast
is consumed.
