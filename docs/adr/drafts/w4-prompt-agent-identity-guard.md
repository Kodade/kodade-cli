# DRAFT. Prompting an agent verifies its identity atomically in the daemon

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-proto/src/lib.rs` (`ClientMessage::PromptAgent`, `PaneSnapshot.agent_generation`, `PaneSnapshot.activity_revision`, `NativeSession`, `WorkspaceInfo`/`SessionFile` env)

## Context
Scripts send prompts to agent panes. A query followed by a write leaves a gap
in which the pane can be replaced by a shell or another agent.

## Decision
- `PromptAgent` atomically verifies a recognized agent identity, then writes to
  its pane, so a query/write gap cannot send input to a replacement.
- `agent_generation` changes whenever the recognized foreground-agent identity
  changes. A prompt carries it back to the daemon as the identity guard.
- `activity_revision` increments when the pane enters Working or Blocked, so
  prompt waiters can observe a fast lifecycle that completes between polling ticks.
- `NativeSession` values are data: they are later passed as individual argv
  entries, never interpolated into a shell string. Hooks report them, and older
  clients omit the field and keep decoding.
- A workspace's `env` is explicit, inherited only by panes created in that
  workspace, and deliberately never global.

## Consequences
Replacing the guard with a read-then-write sequence reintroduces mis-delivered
prompts. Building resume commands by string concatenation would make a
conversation id an injection vector.
