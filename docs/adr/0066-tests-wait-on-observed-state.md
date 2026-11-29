# 0066. Tests and smoke scripts synchronise on observed output, not fixed delays or prompt races

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`mod tests`, `wait_for_fixture_text`), `crates/kodade-cli/tests/agent_automation.rs` (`prompt_when_guard_ready`), `scripts/handoff-tui-smoke.py`, `scripts/terminal-colors-tui-smoke.py`, `scripts/terminal-keyboard-tui-smoke.py`, `scripts/terminal-links-tui-smoke.py`, `scripts/terminal_frames.py`, `scripts/smoke-test.py`, `scripts/startup-directory-tui-smoke.py`, `scripts/history-smoke-test.py`, `scripts/plugin-smoke.sh`, `scripts/plugin-context-tui-smoke.py`, `.github/workflows/release.yml` (checksum step)

## Context
The daemon tests and the smoke scripts race real daemons, PTYs, login shells and
attached clients, whose prompts and profile output arrive at unpredictable
times:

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
- Shell exit can outlive the CLI reply, so `smoke-test.py` and
  `handoff-tui-smoke.py` keep shell history outside the temporary `HOME`. A pane
  shell can still be writing `.bash_history` (macOS `/bin/sh`) after
  `kill-session` returns and while the temporary directory is being removed.
- Detach can finish between the predicate and the exit check
  (`startup-directory-tui-smoke.py`).
- The history smoke stops its daemon with SIGTERM, which reaches only the daemon
  it started; it must not use `kill-session`, which intentionally deletes the
  state under test.
- The plugin-context smoke finds its click target from the cursor position the
  client itself drew in front of the marker, so no sidebar width or header height
  is assumed.
- The release workflow polls `gh release view --json assets` until `SHA256SUMS` is
  listed, up to a named deadline, instead of retrying a download a fixed number
  of times.
- The plugin smoke waits for its own pane's hook to finish before comparing
  post-disable log size, because an earlier in-flight hook may legitimately
  append to the log after `disable` returns.

## Decision
- Every wait in a smoke script is on observable evidence of the state it needs.
- Daemon tests use a quiet command so the interactive login-shell prompt cannot
  race the synthetic terminal output a test injects; the reader keeps the
  original parser, so shell profile output cannot race the synthetic parser a
  regression test controls.
- Where the first worker call can return before a pause is requested, exercise
  the blocked state deterministically with a second waiting thread.
- When asserting routing identities, replace interactive login shells with quiet
  recorders and key readiness on termios setup; terminal echo cannot satisfy the
  assertions.
- Retain the original master and wait handle when testing adopted-pane cleanup,
  since closing the imported master alone cannot end the process.
- Daemon tests that wait for child output re-read the pane each time the
  session's update channel fires, bounded by a named deadline constant
  (`FIXTURE_TEXT_DEADLINE`, `NOTIFICATION_DEADLINE`), never on a sleep tick.
- Agent automation tests do not sleep out the process-metadata cache
  ([0013](0013-git-and-process-metadata-cache.md)) after a pane starts. A fresh
  pane's cached identity can lag the guard's fresh one, and the daemon then
  rejects the prompt without writing anything
  ([0011](0011-guarded-agent-prompts.md)). `prompt_when_guard_ready` repeats
  the prompt only on that rejection, so the daemon itself reports when the
  guard is ready.

## Consequences
Replacing the smoke waits with sleeps makes the smokes flaky under load and on
macOS; using `kill-session` in the history smoke destroys the state it asserts
on. Reverting the daemon tests to interactive shells makes the history-anchoring,
pause and routing tests flaky.
