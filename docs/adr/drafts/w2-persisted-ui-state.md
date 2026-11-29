# DRAFT. UI state is merged into the state file and reconciled by workspace name

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/help.rs` (`mark_seen`), `crates/kodade-cli/src/app.rs` (`App::seed_collapsed`, `App::persist_collapsed`, `seeded_ids`, `collapsed_by_endpoint`)

## Context
The state file holds sidebar collapse state (#19) and `help_seen` (#6). More
than one writer touches it, and daemon workspace ids are only unique within one
machine.

## Decision
- `mark_seen` merges into the existing state file so other keys (sidebar
  collapse state) survive; only `help_seen` is touched. `persist_collapsed`
  reloads the state first so a concurrently written `help_seen` is preserved.
- Collapsed workspaces are persisted by name. `seed_collapsed` maps those names
  to ids so the sidebar reopens with the same workspaces folded. It runs on
  every snapshot but only seeds ids it has not seen yet (`seeded_ids`), so a
  workspace that first appears later is still reconciled while ones the user
  has since toggled are left alone. Ids for workspaces that have gone away are
  dropped.
- Collapse state is keyed by endpoint (`collapsed_by_endpoint`) because daemon
  workspace ids are only unique within one machine.

## Consequences
Overwriting the file wholesale loses the collapse state or the first-attach
flag; reseeding on every snapshot would undo the user's own toggles.
