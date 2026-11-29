# DRAFT. The graphics media smoke declares shm_open's fixed arguments on Darwin

- Status: Accepted
- Date: 2026-11-29
- Code: `scripts/graphics-media-smoke.py`

## Context
`shm_open` is variadic on Darwin/arm64. Through `ctypes`/libffi, the `mode_t`
argument must be passed in the variadic area, not in an ordinary argument
register.

## Decision
The script sets `shm_open.argtypes` to only its fixed arguments (name, flags) so
libffi passes `mode_t` in the variadic area.

## Consequences
Declaring all three arguments as fixed breaks the call on macOS arm64 only.
