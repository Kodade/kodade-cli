# DRAFT. Smoke scripts synchronise on observed output, not fixed delays

- Status: Accepted
- Date: 2026-11-29
- Code: `scripts/handoff-tui-smoke.py`, `scripts/terminal-colors-tui-smoke.py`, `scripts/terminal-keyboard-tui-smoke.py`, `scripts/terminal-links-tui-smoke.py`, `scripts/terminal_frames.py`, `scripts/smoke-test.py`, `scripts/startup-directory-tui-smoke.py`, `scripts/history-smoke-test.py`, `scripts/plugin-smoke.sh`

## Context
The smokes race real daemons, PTYs and attached clients:

- Daemon readiness does not prove an attached client has reconnected after a
  daemon replacement; input sent while the client is offline is intentionally
  dropped. A fresh child-output row reaching the rendered TUI proves the
  replacement daemon reached the actual client (handoff, colors and keyboard
  smokes). A fixed delay can expire mid-reconnect and drop the start of the
  following command.
- PTY reads may coalesce adjacent draws or end midway through the next one, so
  the links smoke observes a completed synchronized frame (`terminal_frames.py`)
  without requiring idle time. The buffered-writer regression test in
  `terminal.rs` proves `END` is flushed before the next draw; a PTY transcript
  cannot prove flush timing.
- The keyboard recorder publishes its raw and hex views in separate writes, so
  the smoke waits until both report the same complete capture rather than
  accepting raw bytes while the matching hex write is still racing.
- Shell exit can outlive the CLI reply, so `smoke-test.py` keeps shell history
  outside the temporary `HOME`.
- Detach can finish between the predicate and the exit check
  (`startup-directory-tui-smoke.py`).
- The history smoke stops its daemon with SIGTERM, which reaches only the daemon
  it started; it must not use `kill-session`, which intentionally deletes the
  state under test.
- The plugin smoke waits for its own pane's hook to finish before comparing
  post-disable log size, because an earlier in-flight hook may legitimately
  append to the log after `disable` returns.

## Decision
Every wait in a smoke script is on observable evidence of the state it needs.

## Consequences
Replacing these with sleeps makes the smokes flaky under load and on macOS;
using `kill-session` in the history smoke destroys the state it asserts on.
