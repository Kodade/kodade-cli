# 0061. Script targets resolve by session-global ids and explicit identity; waits read panes by id at the socket seam

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/commands.rs` (`resolve_agent_target`, `resolve_tab_anywhere`, `poll_pane`, `read_pane`), `crates/kodade-cli/src/main.rs` (`contextual_agent_target`, `wait_output`, `pane`)

## Context
Scripting verbs accept ids, names and agent labels. Resolution must be global
where ids are global, cheap on the wire, and safe against typing into the wrong
session. `agent wait` and `pane wait-output` must see panes in background tabs
and workspaces, and `pane wait-output` may need the daemon's durable scrollback.
`poll_pane` only exposes screen snapshots, and the layout alone hides panes that
are not on screen.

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
- `poll_pane` polls `Query(Pane)` rather than the layout so a pane in a
  background tab or workspace is still visible. It returns false on timeout (the
  caller exits 2); a `None` timeout waits forever.
- `read_pane` fetches pane text exactly as `pane read` does, including
  scrollback when requested. Keeping it at the socket seam makes waits work for
  background tabs and workspaces too.
- `wait_output` reads through that same pane-id seam because it needs durable
  history when requested. It waits on a literal or regex match in the visible
  screen or scrollback. The pane id is never re-resolved, so if the pane is
  replaced the wait fails safely instead of attaching to a new pane.

## Consequences
Scoping a tab lookup to the active workspace breaks `pane move --tab`; resolving
`current` from the focused pane would let a script act on the wrong pane.
Resolving the pane again by name on each poll would silently follow a
replacement pane; polling the layout would stop seeing background panes.
