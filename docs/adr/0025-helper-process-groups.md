# 0025. Spawned helpers run in their own process group and are killed by group

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/plugins.rs`, `crates/kodade-cli/src/clipboard.rs` (`run_native`), `crates/kodade-cli/src/plugins.rs` (`install`)

## Context
A clipboard backend, an extension installer or a plugin hook may fork. Killing
only the direct child on timeout would orphan a writer or a build that keeps
running unattended. The installer's leader can also exit on TERM while a
grandchild ignores it. A shell may exit while a background child still owns the
output pipe, and hooks are bounded units of work.

## Decision
- Each helper is spawned with a `pre_exec` closure that calls `setpgid` and
  nothing else, so it becomes its own group leader. On timeout the client
  signals the negative pid, which targets the whole group (including shell
  descendants of a plugin build). The installer checks the group independently
  with signal 0 after TERM and always escalates after the grace period. The
  clipboard guard is disarmed only after a successful wait.
- Daemon plugin hooks: the registry is reloaded on every event so disable,
  unlink and manifest changes take effect without interrupting live PTYs, and a
  broken plugin is reported and skipped rather than blocking the session. The
  whole process group is killed once the hook finishes. Hooks run on a small
  runtime the plugin module owns, so an event emitted from a synchronous caller
  fires its hooks the same way as one emitted inside the daemon's runtime.
- Every `unsafe` block rests on these invariants: the `pre_exec` closure calls
  only `setpgid`, which is async-signal-safe, and touches no locks, allocation
  or captured state after fork; `libc::kill` takes scalar arguments only; the
  group id is the leader's pid, created by `setpgid` in `pre_exec`; signal 0
  only probes for the group.

## Consequences
Dropping the group kill leaves orphaned backends, builds and hook processes
after a timeout or for the session. Adding anything but `setpgid` to `pre_exec`
risks deadlock after fork.
