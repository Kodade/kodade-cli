# DRAFT. Agent automation addresses panes by guarded identity and submits a prompt in one write

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/automation.rs` (`prompt`, `has_fresh_activity`), `crates/kodade-cli/tests/agent_automation.rs`

## Context
Scripts must drive agents without racing a focus change, mixing frames from concurrent scripts, treating a shell as an idle agent, or accepting a stale Done state for a new prompt.

## Decision
- Targeting and prompt lifecycle rules live in one module; callers never focus a pane just to address it. A named target is resolved once, and rejects shells and unknown processes before any write. If the pane was removed or replaced the status query fails and that error goes to the script instead of resolving the name a second time.
- Starting a command in a new pane is the only start path, so automation never mistakes a busy interactive shell for an idle agent.
- The identity captured before a prompt is rechecked by the daemon on every write, and the waiter refuses a pane whose identity changes afterward (for example a Node-based hook agent whose process exits and leaves a replacement shell with the sticky hook state). The guard rejects a login shell still mid-exec-handoff rather than writing to an identity it did not inspect.
- A prompt is written under one PTY writer lock so concurrent scripts cannot interleave bracketed-paste frames. Bracketed paste inserts text without submitting, so the Enter goes in the same guarded write, making the whole prompt one ordered PTY submission. Larger input should use files.
- `--wait` and `--until` accept a settled state only after fresh output or a transition to working: a repaint or echoed prompt is not enough, and a sticky Done baseline must not satisfy the next prompt. A revision counter keeps a Working-then-Done lifecycle visible even if both reports land between polls.

## Consequences
The integration tests use a fake agent that needs no network or API but exercises the real child-CLI hook path, PTY parser, guarded prompt protocol and polling; the daemon injects `KODADE_BIN`, `KODADE_PANE` and `KODADE_SESSION`. Tests in `agent_automation.rs` cover the blocked-agent rejection (nothing is pasted), the documented timeout status, an agent that changes its OSC identity after submission, and Pi/OMP-style hooks that report from Node without OSC.
