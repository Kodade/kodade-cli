# DRAFT. Script targets resolve by session-global ids and explicit identity

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/commands.rs` (`resolve_agent_target`, `resolve_tab_anywhere`), `crates/kodade-cli/src/main.rs` (`contextual_agent_target`)

## Context
Scripting verbs accept ids, names and agent labels. Resolution must be global
where ids are global, cheap on the wire, and safe against typing into the wrong
session.

## Decision
- `resolve_agent_target` resolves a numeric pane id or a unique recognized-agent
  label / pane title; the caller then validates that the pane is an agent
  before sending input. Layout snapshots carry all recognized agents in sidebar
  metadata, but full pane titles travel on individual `Pane` queries, so only
  that small candidate set is queried. That keeps title resolution global
  without widening the wire protocol or relying on the focused tab.
- `resolve_tab_anywhere`: tab ids are global and a pane can move between
  workspaces, so `pane move --tab` cannot be scoped to the active workspace the
  way `-t` on `run` is.
- `current` is only meaningful inside a pane Ködade spawned. Reading its
  inherited identity prevents a shell command from accidentally targeting the
  TUI's globally focused pane, and a different session or remote is rejected
  (`contextual_agent_target`).

## Consequences
Scoping a tab lookup to the active workspace breaks `pane move --tab`; resolving
`current` from the focused pane would let a script act on the wrong pane.
