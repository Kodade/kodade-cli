# DRAFT. Unsafe blocks in the daemon rely on scalar syscall arguments and fd/pid ownership rules

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`terminate_owned_child`, `ReaderControl` (`Drop`), `Pane` (`adopted` child fields), `run_import`, `Session::import_handoff`, `Pane::import_handoff`, `read_pty`)

## Context
The daemon calls `kill`, `poll` and wraps raw descriptors received over
SCM_RIGHTS. Each `unsafe` block depends on an invariant the compiler cannot see.

## Decision
These invariants must hold at every `unsafe` site:
- `kill` takes scalar arguments. For an owned child the pid is the unreaped
  child just checked: PID reuse cannot occur before its wait handle is dropped,
  and SIGKILL covers `portable-pty`'s failed-SIGHUP path.
- An adopted child has no wait handle in this daemon, so it is signalled only
  when its pid is positive (checked on adoption: 0 or negative values would
  address process groups) and its start identity still matches the one captured
  during handoff. Both `kill` call sites repeat that pid and identity recheck.
- `run_import`: the fds were just taken from SCM_RIGHTS and the importer takes
  sole ownership. `Session::import_handoff` and `Pane::import_handoff` are
  `unsafe fn`: every descriptor must be open and owned by the caller, who must
  not use or close it afterwards. `into_raw_fd` releases our ownership to the pane.
- `read_pty`: the `poll` call receives one initialized `pollfd` that outlives it.

## Consequences
Weakening the pid/identity checks risks signalling an unrelated process or a
process group. Accepting a non-positive pid is rejected by
`import_never_adopts_a_non_positive_child_pid`; adopted-child cleanup is covered
by `closing_an_adopted_pane_terminates_a_signal_ignoring_child` (which retains
the original master and wait handle, since closing the imported master alone
cannot end that process).
