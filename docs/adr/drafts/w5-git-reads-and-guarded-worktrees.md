# DRAFT. Git branch reads stay in the filesystem and worktree mutations are delegated to git with guards

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/git.rs` (`branch_for`, `worktrees_include`/registered-worktree check, `worktree_add`, `worktree_remove`, branch-name validation)

## Context
Workspaces show their branch on the 2 s process tick (#22), so reading it must
be cheap and not spawn a process. Creating and removing worktrees touches git's
own bookkeeping, which can only be kept consistent by git itself. A hand-written
`.git` file can claim to be a worktree.

## Decision
- Branch reads are pure filesystem lookups of `.git/HEAD`, with no subprocess.
- Mutations (`worktree add`, `worktree remove`) shell out to `git`.
- To decide whether a path is a registered worktree, ask `git worktree list`
  rather than trusting a `.git` file; both paths are canonicalized before
  comparison.
- Branch names that look like paths and could escape the configured worktree
  base are rejected before `worktree_add` creates parent directories; git does
  full ref-name validation afterwards.
- Removal relies on git refusing to remove a path that is not a registered
  worktree, which preserves the invariant that an unregistered directory is
  never deleted. `force` only drops uncommitted changes.

## Consequences
Spawning git on every tick makes the process tick slow. Trusting a `.git` file,
or creating directories before validating the branch name, lets a crafted name
or checkout write or delete outside the worktree base.
