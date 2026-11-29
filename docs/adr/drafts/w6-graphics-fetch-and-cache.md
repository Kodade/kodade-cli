# DRAFT. Image revisions are fetched separately and only unused ones are evicted

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/graphics.rs` (`draw`)

## Context
Images are large, panes redraw often, and a slow image must not delay input.

## Decision
Fetch image revisions separately from layouts and map them into pane bounds after the cell frame. Queries run independently; `None` hides placements while a modal covers the canvas. Evict only unused revisions so two large visible panes never thrash.

## Consequences
Evicting visible revisions makes two large images re-fetch every frame.
