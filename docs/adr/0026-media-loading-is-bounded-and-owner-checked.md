# 0026. Daemon-side image loading is bounded, owner-checked and race-resistant, with its unsafe calls scoped to one mapping

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/graphics/media.rs` (file loader, ownership check, `shm_open`/`mmap` reader), `scripts/graphics-media-smoke.py`

## Context
Media for Kitty graphics is loaded on the daemon machine, independent of
clients, from paths a program in the pane chooses. That path can be a symlink,
a pseudo file, a FIFO swapped in after a check, another user's file, or a POSIX
shared-memory object.

## Decision
- The loader reads one byte beyond the limit; a read that reaches it means the
  source is too large, which tells a full valid image from a decompression-bomb
  style input.
- Symlinks are resolved as the Kitty protocol requires, then pseudo files are
  excluded.
- Metadata alone races a producer replacing a file with a FIFO, so the type and
  size checks run on the opened descriptor.
- A pane may only consume media it owns. Ownership is verified on the
  descriptor after opening, so a rename between pathname checks cannot
  substitute another user's file.
- Shared memory: the name is a NUL-terminated string that outlives the
  `shm_open` call, which reads nothing else; the returned descriptor is new and
  uniquely owned, so `File` may close it. After opening, the descriptor stays
  valid and `shm_unlink` leaves no path behind. BSD shared-memory descriptors
  support mapping but not ordinary `read(2)`, so they are read through `mmap`.
- `mmap` invariants: `sysconf` takes a scalar and touches no memory. The
  kernel picks the address; the descriptor is open, the length non-zero and the
  offset page-aligned, and the result is checked against `MAP_FAILED`. The
  slice (delta + size equals length) stays inside the mapping and is copied
  before `munmap`, which receives exactly the mapping and length `mmap`
  returned with no borrow remaining.
- The graphics media smoke declares only `shm_open`'s fixed arguments (name,
  flags) in `shm_open.argtypes`: `shm_open` is variadic on Darwin/arm64, and
  through `ctypes`/libffi the `mode_t` argument must be passed in the variadic
  area, not in an ordinary argument register.

## Consequences
Checking path metadata instead of the descriptor, or dropping the ownership
check, lets a pane read other users' files or hang on a FIFO. Reading from the
mapping after `munmap`, or passing different arguments to `munmap`, is
undefined behaviour. Declaring all three `shm_open` arguments as fixed in the
smoke breaks the call on macOS arm64 only.
