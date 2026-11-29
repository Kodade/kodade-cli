# 0027. The status bar reads host name and local time through libc

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/render.rs` (`hostname`, `local_hh_mm`)

## Context
The right-side status widgets show the host name and a local `HH:MM`. The standard library offers neither, and a date or time crate would be a dependency for two values drawn on every frame.

## Decision
`hostname` calls `libc::gethostname` once into a 256-byte buffer and caches the result in a `OnceLock`. `local_hh_mm` calls `libc::localtime_r` on `libc::time(null)`. The unsafe invariants: the buffer is valid for its full length and `gethostname` NUL-terminates it (the code also stops at the first NUL and falls back to an empty name on error); `localtime_r` writes only into a zeroed `tm` owned by the function, and `time` accepts a null pointer.

## Consequences
Both calls are reentrant and allocation-free apart from the returned string. Replacing them with a crate is a dependency decision, not a cleanup.
