# 0013. Git and process metadata are refreshed on a two-second cache, not per snapshot

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Workspace`, `Session::snapshot_for`, `Session::refresh_workspace_metadata`, `Session::close_workspace`, `Pane::refresh_process`)

## Context
Snapshots are produced per frame for each attached client; filesystem and
process lookups (`ps`, `lsof`/procfs, canonicalizing worktree paths) are too
expensive to repeat that often.

## Decision
Git-derived sidebar metadata (parent relationships) is refreshed together at
most every two seconds and read from the cache; snapshot rendering does no
filesystem work beyond that refresh. The foreground process name and cwd are
cached the same way: at most once per two seconds, with one `ps` and one `lsof`
(or one procfs read) per pane per tick, from the PTY's process-group leader.
Closing a workspace invalidates the metadata so no cached child presents a
dangling parent for the cache interval. Guarded automation bypasses the process
cache (see [0010](0010-agent-state-detection.md)).

## Consequences
Per-frame lookups burn CPU on every client frame; a cache that is not
invalidated shows dangling parents.
