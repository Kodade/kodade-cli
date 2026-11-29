# DRAFT. Workspace mutations keep a working tab, spawn before locking, and roll back on failure

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Session::new_pane_message`, `Session::close_pane`, `Session::move_pane_to_tab`, `Session::apply_layout`, `Session::build_applied_workspaces`)

## Context
Several handlers hold the session state lock, and lookups such as `active_tab`
assume every workspace has a tab.

## Decision
- A workspace is never left without a working tab. Moving a pane out of a
  workspace's only tab replaces it with a fresh shell tab (a tab left empty by a
  move is closed); moving within the same workspace would destroy the target
  tab, so that is an error. Empty workspaces made `active_tab` panic and poison
  the lock.
- Spawns and id allocation happen before the state lock is taken, because id
  allocation also reads session state and `tab_id` locks state: the tab id is
  allocated up front, the replacement pane is spawned before locking, and
  `move_pane_to_tab` decides up front whether the source workspace would empty.
- `apply_layout` keeps live panes, spawns missing ones through the same path as
  cold restore (saved command via login shell in the saved cwd), and closes
  the rest. A spawn failure leaves the session untouched: state was never
  modified, so dropping the panes spawned so far restores the pre-apply world.

## Consequences
Doing spawns under the lock deadlocks; letting a workspace go empty panics.
Guarded by `moving_a_workspaces_last_pane_leaves_it_a_working_tab`.
