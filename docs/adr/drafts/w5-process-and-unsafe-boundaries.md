# DRAFT. Process, socket and PTY helpers carry narrow unsafe invariants and refuse to touch paths they do not own

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/proc.rs`, `crates/kodade-cli-daemon/src/pty_io.rs`, `crates/kodade-cli-daemon/src/socket_safety.rs`, `crates/kodade-cli-daemon/src/plugins.rs`

## Context
The daemon inspects foreign processes, duplicates PTY descriptors, creates
sockets in user-writable runtime directories and runs plugin hooks. Each unsafe
call needs a stated invariant, and path handling must not follow attacker
controlled links.

## Decision
- Foreground working directory: Linux reads `/proc/<pid>/cwd`; macOS shells out
  to `lsof` because it has no procfs. Callers cache the result in `Pane`, so one
  lookup per tick is acceptable. A login shell reports argv0 as `-zsh`, so the
  basename strips a leading `-`.
- Kernel start time is the identity for a PID. A daemon that adopts a PTY cannot
  `waitpid` its original child, so cleanup compares this value before signalling
  a potentially reused PID. `proc_pidinfo` is given a buffer writable for
  `size` bytes, the exact size of `proc_bsdinfo`, and reports how many bytes it
  filled; the struct is read only when that equals `size`.
- PTY IO: `fcntl` with `F_DUPFD_CLOEXEC`, `F_GETFL` and `F_SETFL` take scalar
  arguments and report bad descriptors; the duplicate is fresh and unowned by
  anything else; `poll` gets one initialized `pollfd` that lives through the
  call.
- Socket directories: redirected application and runtime ancestors are
  rejected, but macOS system aliases (`/tmp`, `/var`) are OS-managed and
  expected in standard runtime paths. Only the dedicated leaf directory belongs
  to the daemon, so ancestors are never chmod-ed; legacy 0755 and 0777 leaves
  are migrated without following a swapped symlink. The effective uid
  (`geteuid`, no arguments, cannot fail) is the owner every private path must
  have. The startup lock serializes competing cold starts from stale probing
  through binding; `flock` operates on a descriptor owned by the lock file,
  which outlives the call, and releases when the returned file is dropped.
- Plugin hooks: the registry is reloaded on every event so disable, unlink and
  manifest changes take effect without interrupting live PTYs, and a broken
  plugin is reported and skipped rather than blocking the session. The
  `pre_exec` closure calls only `setpgid`, which is async-signal-safe, and
  touches no locks, allocation or captured state after fork. A shell may exit
  while a background child still owns the output pipe, and hooks are bounded
  units of work, so the whole process group is killed once the hook finishes;
  the kill and probe calls take scalars, and the pid is the hook's process
  group created by `setpgid` (signal 0 only probes for the group).

## Consequences
Following symlinks in runtime directories, chmod-ing ancestors, or trusting a
recycled PID lets another user redirect the daemon's sockets or kill unrelated
processes. Hooks that outlive their shell leak processes for the session.
