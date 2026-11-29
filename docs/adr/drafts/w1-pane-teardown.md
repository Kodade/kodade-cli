# DRAFT. Closing a pane terminates its child with bounded, escalating waits

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Pane`, `child_exited_within`, `terminate_owned_child`, `Pane` (`Drop`))

## Context
The PTY reader thread only sees EOF when the child process ends. A stuck wait
during pane close would hold up a session close or Tokio runtime shutdown (the
daemon and the test runtime would otherwise wait forever).

## Decision
- Dropping a pane terminates its process so the PTY reader thread exits; the
  pane keeps the child handle for that reason.
- `child_exited_within` polls without letting a process-library implementation
  turn teardown into an unbounded wait. `portable-pty`'s Unix `kill` starts with
  SIGHUP and can return before its SIGKILL fallback, so the daemon keeps control
  of the final escalation.
- A failed status query does not establish that the process is gone: escalate
  and leave the waiter with the child handle.
- `terminate_owned_child` ends an owned child without letting a stuck wait block
  close or shutdown; the detached waiter still reaps a killed child once the
  platform reports its exit.

## Consequences
Replacing this with a plain `kill` + `wait` can hang session close on a child
that ignores SIGHUP. `closing_hup_and_term_ignoring_pty_child_is_bounded_and_reaps_it`
guards it.
