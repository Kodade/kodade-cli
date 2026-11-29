# DRAFT. Smoke scripts keep Unix socket paths under the macOS 104-byte limit

- Status: Accepted
- Date: 2026-11-29
- Code: `scripts/terminal-keyboard-tui-smoke.py`, `scripts/ssh-smoke-test.py`

## Context
macOS limits Unix-domain socket paths to 104 bytes. Its default temporary
directory is already long enough to exceed that once the session socket suffix
is added. OpenSSH's `ControlPath=.../cm-%C` expands to a long hashed name and
hits the same limit.

## Decision
The keyboard smoke creates `XDG_RUNTIME_DIR` (the session socket directory)
under `/tmp` instead of the default temporary directory. The SSH smoke keeps
its `ControlPath=.../cm-%C` below the Unix socket limit.

## Consequences
Using the default temporary directory on macOS makes the socket path too long to bind.
