# DRAFT. Sidebar has three shapes and its rows reserve fixed cells

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/render.rs` (`SidebarMode`, `sidebar_width`, `content_area`, `draw_sidebar_row`, `sidebar_row_text`, `auto_color`, `workspace_color`)

## Context
The sidebar (#19) needs to give space back to panes without disappearing entirely, and a collapsed sidebar once drifted the pane grid by one column (#24) so `pane_cols` disagreed with what was drawn. Long workspace and agent labels must truncate without losing the state marker.

## Decision
- `prefix b` cycles `SidebarMode` full → compact → hidden → full. Full uses the configured width, clamped. Compact is a 3-column rail of workspace state dots. Hidden is a 1-column gutter, not zero columns, and the status bar shows a `prefix b · sidebar` hint for it (#24).
- Content width plus the sidebar or gutter width must cover the whole row, so `pane_cols` never drifts by the collapsed 1-column gutter.
- A workspace row always reserves a 1-cell swatch before its label, even when selected, so the label never shifts; on a selected row the swatch sits under the accent background.
- `sidebar_row_text` reserves the cell of the trailing state dot (leading space plus the single-column dot) so truncation drops label text, never the dot.
- A workspace swatch is its explicit `#rrggbb` color, or an auto color: an FNV-1a hash of the name picks from the theme ANSI palette indices 1–6 and 9–14, skipping black, white and grey so swatches stay visible on both backgrounds.
- The selected row's full, untruncated label is shown in the status bar so a clipped sidebar row stays legible.

## Consequences
Treating hidden as zero width, or truncating the dot together with the label, reintroduces the layout drift and the invisible state. Tests that guard it: `content_area_leaves_a_sidebar_or_gutter` (sidebar or gutter plus content covers the row), `sidebar_row_text_reserves_the_state_dot` (the result fits the width and ends with the dot), and `auto_color_is_stable_per_name` (colors come from the 1–6 and 9–14 bands).
