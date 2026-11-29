# 0024. Runtime socket directories are private, owner-checked and never follow redirected ancestors

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/socket_safety.rs`

## Context
The daemon creates sockets in user-writable runtime directories. Path handling
must not follow attacker-controlled links, and competing cold starts must not
race on stale-socket probing and binding.

## Decision
- Redirected application and runtime ancestors are rejected, but macOS system
  aliases (`/tmp`, `/var`) are OS-managed and expected in standard runtime paths.
- Only the dedicated leaf directory belongs to the daemon, so ancestors are never
  chmod-ed; legacy 0755 and 0777 leaves are migrated without following a swapped
  symlink.
- The effective uid (`geteuid`, no arguments, cannot fail) is the owner every
  private path must have.
- The startup lock serializes competing cold starts from stale probing through
  binding; `flock` operates on a descriptor owned by the lock file, which
  outlives the call, and releases when the returned file is dropped.

## Consequences
Following symlinks in runtime directories, chmod-ing ancestors, or trusting a
path another user owns lets another user redirect the daemon's sockets.
