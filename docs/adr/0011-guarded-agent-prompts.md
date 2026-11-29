# 0011. Agent automation addresses panes by guarded identity and submits a prompt in one write

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-proto/src/lib.rs` (`MAX_PROMPT_BYTES`, `ClientMessage::PromptAgent`, `PaneSnapshot.agent_generation`, `PaneSnapshot.activity_revision`, `NativeSession`), `crates/kodade-cli/src/automation.rs` (`prompt`, `has_fresh_activity`), `crates/kodade-cli/tests/agent_automation.rs`

## Context
Scripts send prompts to agent panes. A query followed by a write leaves a gap
in which the pane can be replaced by a shell or another agent. Scripts must
drive agents without racing a focus change, mixing frames from concurrent
scripts, treating a shell as an idle agent, or accepting a stale Done state for
a new prompt.

## Decision
- `PromptAgent` atomically verifies a recognized agent identity in the daemon,
  then writes to its pane, so a query/write gap cannot send input to a
  replacement. The identity captured before a prompt is rechecked by the daemon
  on every write, and the waiter refuses a pane whose identity changes
  afterward (for example a Node-based hook agent whose process exits and leaves
  a replacement shell with the sticky hook state). The guard rejects a login
  shell still mid-exec-handoff rather than writing to an identity it did not
  inspect.
- `agent_generation` changes whenever the recognized foreground-agent identity
  changes. A prompt carries it back to the daemon as the identity guard.
- `activity_revision` increments when the pane enters Working or Blocked, so
  prompt waiters can observe a fast lifecycle that completes between polling
  ticks.
- Targeting and prompt lifecycle rules live in one module; callers never focus
  a pane just to address it. A named target is resolved once, and rejects shells
  and unknown processes before any write. If the pane was removed or replaced
  the status query fails and that error goes to the script instead of resolving
  the name a second time.
- Starting a command in a new pane is the only start path, so automation never
  mistakes a busy interactive shell for an idle agent.
- A prompt is written under one PTY writer lock so concurrent scripts cannot
  interleave bracketed-paste frames. Bracketed paste inserts text without
  submitting, so the Enter goes in the same guarded write, making the whole
  prompt one ordered PTY submission. The size cap, `MAX_PROMPT_BYTES` (64
  KiB), is defined once in `kodade-cli-proto` and enforced by both the CLI and
  the daemon. Larger input should use files.
- `--wait` and `--until` accept a settled state only after fresh output or a
  transition to working: a repaint or echoed prompt is not enough, and a sticky
  Done baseline must not satisfy the next prompt. The revision counter keeps a
  Working-then-Done lifecycle visible even if both reports land between polls.
- `NativeSession` values are data: they are later passed as individual argv
  entries, never interpolated into a shell string (see
  [0018](0018-persistence-follows-layout-mutations.md)). Hooks report them, and
  older clients omit the field and keep decoding.

## Consequences
Replacing the guard with a read-then-write sequence reintroduces mis-delivered
prompts. Building resume commands by string concatenation would make a
conversation id an injection vector. The integration tests use a fake agent that
needs no network or API but exercises the real child-CLI hook path, PTY parser,
guarded prompt protocol and polling; the daemon injects `KODADE_BIN`,
`KODADE_PANE` and `KODADE_SESSION`. Tests in `agent_automation.rs` cover the
blocked-agent rejection (nothing is pasted), the documented timeout status, an
agent that changes its OSC identity after submission, and Pi/OMP-style hooks
that report from Node without OSC.
