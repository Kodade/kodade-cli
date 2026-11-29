# DRAFT. Sidebar rows carry endpoint-qualified targets, headings carry none

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/render.rs` (`SidebarRow`, `SidebarTarget`, `SidebarKind`, `heading_row`, `sidebar_rows`, `sidebar_rows_for_endpoints`, `ordered_workspaces`, `agents_panel_rows`, `urgency`, `sidebar_layout`)

## Context
The sidebar is one flat, scrollable list used by drawing, keyboard navigation and mouse hit-testing (#19), and it now lists several machines (endpoints) and worktree workspaces (#22). Daemon-local ids are only unique within one daemon. An earlier fixed `SIDEBAR_HEADER_ROWS` offset made headings special cases for hit-testing.

## Decision
- Headings (`workspaces`, `agents`) are rows with no target, so navigation and hit-testing skip them without any offset constant.
- A target is qualified by the endpoint that owns its ids; endpoint rows lead the same model as workspaces and agents. Daemon-local ids can therefore collide across machines safely.
- Worktree workspaces nest under their parent repo workspace: each top-level workspace is followed immediately by its worktree children, indented one level and labelled by branch; a plain repo workspace shows its branch dimmed after the name (#22). A worktree whose parent is not open is emitted at top level.
- The agents panel lists every agent pane sorted by urgency (blocked, working, done, idle, unknown last) then age, and takes at most 40% of the sidebar height or the number of agent rows plus heading, whichever is smaller.
- Each section scrolls so its selected row stays visible; when the selection is in the agents panel the workspaces list holds at the bottom of its range rather than snapping to the top.

## Consequences
Reintroducing offsets for headings, or unqualified ids, breaks clicks across machines. A selected agent row past the panel height was once drawn off-panel and unreachable; `agents_panel_scrolls_and_hit_tests_its_selection` (selected agent is hit-testable on the panel's last line, the workspaces list holds its offset), `agents_panel_sorts_by_urgency`, `machine_targets_do_not_collide_with_daemon_ids` and `worktree_workspaces_nest_under_their_parent_with_branch_labels` guard that.
