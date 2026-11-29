# 0022. Children are signalled only by a verified pid: owned children by handle, adopted ones by pid and kernel start time

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`terminate_owned_child`, `ReaderControl` (`Drop`), `Pane` (`adopted` child fields)), `crates/kodade-cli-daemon/src/proc.rs`

## Context
The daemon calls `kill` on children. After a live handoff
([0020](0020-live-handoff-staging-and-rollback.md)) it holds a PTY whose
original child it cannot `waitpid`, and a recycled PID could be an unrelated
process or, for zero or negative values, a process group. Foreground process
inspection also differs by platform.

## Decision
- `kill` takes scalar arguments. For an owned child the pid is the unreaped
  child just checked: PID reuse cannot occur before its wait handle is dropped,
  and SIGKILL covers `portable-pty`'s failed-SIGHUP path.
- An adopted child has no wait handle in this daemon, so it is signalled only
  when its pid is positive (checked on adoption: 0 or negative values would
  address process groups) and its start identity still matches the one captured
  during handoff. Both `kill` call sites repeat that pid and identity recheck.
- Kernel start time is the identity for a PID. Cleanup compares this value
  before signalling a potentially reused PID. `proc_pidinfo` is given a buffer
  writable for `size` bytes, the exact size of `proc_bsdinfo`, and reports how
  many bytes it filled; the struct is read only when that equals `size`.
- Foreground working directory: Linux reads `/proc/<pid>/cwd`; macOS shells out
  to `lsof` because it has no procfs. Callers cache the result in `Pane`, so one
  lookup per tick is acceptable. A login shell reports argv0 as `-zsh`, so the
  basename strips a leading `-`.

## Consequences
Weakening the pid/identity checks risks signalling an unrelated process or a
process group, and trusting a recycled PID kills unrelated processes. Accepting
a non-positive pid is rejected by `import_never_adopts_a_non_positive_child_pid`;
adopted-child cleanup is covered by
`closing_an_adopted_pane_terminates_a_signal_ignoring_child` (which retains the
original master and wait handle, since closing the imported master alone cannot
end that process).
