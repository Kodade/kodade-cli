# DRAFT. Smoke scripts tolerate macOS PTY and process-group behaviour

- Status: Accepted
- Date: 2026-11-29
- Code: `scripts/handoff-tui-smoke.py`, `scripts/terminal-keyboard-tui-smoke.py`, `scripts/terminal-links-tui-smoke.py`

## Context
The TUI smoke scripts drive a real client through a controlling PTY and run on
Linux and macOS. macOS differs in four ways that break a naive harness:

- When the session that owns a PTY ends, macOS detaches the slave side from that
  controlling session. The master remains the same PTY and still exposes its
  termios, so the scripts read termios from the master instead of the slave.
- A killed child can leave a defunct process behind in its group, and `killpg`
  is then rejected even though the leader has exited. The scripts signal only
  the child they own, never the group.
- If the host side of the PTY stops being read while cleanup writes its final
  terminal mode restores, macOS can block process exit on the queued output.
  The links smoke keeps draining the host PTY during cleanup.
- `TerminalModes` enters raw mode before `App::run` receives the opening daemon
  layout. On macOS the first host input can arrive in that gap and be lost, so
  the keyboard smoke waits for the rendered status bar before sending any key.

## Decision
Keep each accommodation in the harness: read termios from the master, signal
only the owned child, keep reading the host PTY through cleanup, and gate first
input on the rendered status bar.

## Consequences
Removing any of them makes the smokes pass on Linux and hang, flake or fail only
on macOS. The scripts are run in CI on both platforms.
