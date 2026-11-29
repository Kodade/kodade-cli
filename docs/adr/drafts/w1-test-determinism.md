# DRAFT. Daemon tests avoid shell-prompt and thread races with quiet commands and explicit ordering

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`mod tests`)

## Context
Tests drive real PTYs and login shells whose prompts and profile output arrive
at unpredictable times.

## Decision
- Use a quiet command so the interactive login-shell prompt cannot race the
  synthetic terminal output a test injects; the reader keeps the original parser,
  so shell profile output cannot race the synthetic parser a regression test
  controls.
- Where the first worker call can return before a pause is requested, exercise
  the blocked state deterministically with a second waiting thread.
- When asserting routing identities, replace interactive login shells with quiet
  recorders and key readiness on termios setup; terminal echo cannot satisfy the
  assertions.
- Retain the original master and wait handle when testing adopted-pane cleanup,
  since closing the imported master alone cannot end the process.

## Consequences
Reverting to interactive shells makes the history-anchoring, pause and routing
tests flaky.
