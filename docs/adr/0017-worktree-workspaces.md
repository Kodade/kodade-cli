# 0017. Worktree workspaces read git from the filesystem, delegate mutations to git, and only remove registered worktrees

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Session::open_worktree_workspace`, `Session::remove_worktree_workspace`, `Session::close_workspace`), `crates/kodade-cli-daemon/src/git.rs` (`current_branch`, `branch_of`, `registered_worktree`, `worktree_add`, `worktree_remove`, branch-name validation)

## Context
Worktree workspaces (#22) delete a directory on close, and the user's panes may
be sitting in it. Workspaces show their branch on the 2 s process tick (#22), so
reading it must be cheap and not spawn a process. Creating and removing
worktrees touches git's own bookkeeping, which can only be kept consistent by
git itself. A hand-written `.git` file can claim to be a worktree.

## Decision
- Branch reads are pure filesystem lookups of `.git/HEAD`, with no subprocess.
- Mutations (`worktree add`, `worktree remove`) shell out to `git`.
- Opening an already-registered linked worktree only reads its directory;
  cleanup still goes through Git's registered-worktree checks.
- A directory is removed only when it is a registered worktree of a known main
  repo, so nothing outside a worktree is deleted. To decide whether a path is
  registered, ask `git worktree list` rather than trusting a `.git` file; both
  paths are canonicalized before comparison. Removal relies on git refusing to
  remove a path that is not a registered worktree, which preserves the
  invariant that an unregistered directory is never deleted. `force` only drops
  uncommitted changes.
- Branch names that look like paths and could escape the configured worktree
  base are rejected before `worktree_add` creates parent directories; git does
  full ref-name validation afterwards.
- Removal is attempted before the session changes: a dirty or otherwise
  unremovable checkout is refused and leaves the workspace and its panes
  available to fix the problem. Git can remove a registered worktree even while
  a pane has it as its cwd on supported Unix platforms.
- Closing the last workspace resets it (tabs replaced by a fresh one) instead of
  removing it, so no `WorkspaceClosed` event is emitted.

## Consequences
Removing after closing panes loses the user's session on a git failure;
removing unregistered paths could delete user data. Spawning git on every tick
makes the process tick slow. Trusting a `.git` file, or creating directories
before validating the branch name, lets a crafted name or checkout write or
delete outside the worktree base. Guarded by
`failed_worktree_removal_keeps_its_workspace_open`.
