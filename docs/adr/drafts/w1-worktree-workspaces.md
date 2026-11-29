# DRAFT. Worktree workspaces only remove registered worktrees and fail before touching the session

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Session::open_worktree_workspace`, `Session::remove_worktree_workspace`, `Session::close_workspace`)

## Context
Worktree workspaces (#22) delete a directory on close, and the user's panes may
be sitting in it.

## Decision
- Opening an already-registered linked worktree only reads its directory;
  cleanup still goes through Git's registered-worktree checks.
- A directory is removed only when it is a registered worktree of a known main
  repo, so nothing outside a worktree is deleted.
- Removal is attempted before the session changes: a dirty or otherwise
  unremovable checkout is refused and leaves the workspace and its panes
  available to fix the problem. Git can remove a registered worktree even while
  a pane has it as its cwd on supported Unix platforms.
- Closing the last workspace resets it (tabs replaced by a fresh one) instead of
  removing it, so no `WorkspaceClosed` event is emitted.

## Consequences
Removing after closing panes loses the user's session on a git failure;
removing unregistered paths could delete user data. Guarded by
`failed_worktree_removal_keeps_its_workspace_open`.
