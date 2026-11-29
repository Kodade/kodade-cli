# DRAFT. Pickers rank blocked agents first and share one activation target

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/picker.rs` (`fuzzy_score`, `filter`, `PickTarget`, `PickerItem`)

## Context
The workspace switcher (`prefix w`) and goto palette (`prefix g`) list workspaces, tabs and agent panes. An agent waiting on the user is the most urgent thing in the list, and mouse clicks and `enter` must activate a row the same way. A tab can live in a workspace that is not active.

## Decision
- `fuzzy_score` is a case-insensitive subsequence score: every matched char scores 1, a char at a word start +3 (after space, `›`, `·`, `/`, `-`, `_`, `.`), a char contiguous with the previous match +2, so tighter word-aligned matches outrank scattered ones. An empty query matches everything with score 0.
- `filter` sorts by blocked first, then score descending, then original order. An empty query keeps original order but still floats blocked rows to the top.
- Rows activate through the overlay's own target enum so mouse clicks and `enter` share one path. A tab target carries only the tab id; the app resolves and selects its workspace first, because the tab can be in an inactive workspace.

## Consequences
Changing the weights or the blocked-first rule changes which row is under the cursor when the user presses `enter`. The picker unit tests cover: contiguous word-start beats scattered, non-subsequence returns `None`, empty query matches everything, blocked rows lead.
