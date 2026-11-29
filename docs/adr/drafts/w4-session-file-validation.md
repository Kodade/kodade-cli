# DRAFT. A session file is accepted only if it describes one unambiguous layout

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-proto/src/lib.rs` (`SessionFile::validate`, `tree_leaves`, `PaneFile`, the validation tests)

## Context
`layout apply` adopts the ids in a file verbatim. Duplicate ids silently merge
two panes, and a pane entry no tree names is spawned but never drawn.

## Decision
A file is usable only if it has at least one workspace, tab and pane; every
tree leaf is backed by a pane entry; every pane entry is reachable from its
tab's tree; and no id is reused anywhere in the file. Ids are unique across the
whole file, not per tab or workspace: two workspaces sharing an id would
collapse into one on apply, and a repeated pane id in two tabs collides the
same way. Focused and active ids are still tolerated; callers fall back.

## Consequences
Relaxing uniqueness lets a hand-edited file corrupt a live session. The tests
that drop a second leaf while keeping its pane entry, and that repeat
workspace and pane ids, guard each rule.
