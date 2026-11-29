# 0035. Rendering and mouse hit-testing share one geometry computation

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/render.rs` (`tab_label`, `tab_bar_spans_only`, `tab_scroll_offset`, `tab_spans_for`, `render_menu`, `sidebar_row_at`), `crates/kodade-cli/src/mode.rs` (`menu_origin_x`, `grid`, `menu_width`, `MenuAction::label`), `crates/kodade-cli/src/input.rs` (`tab_spans`)

## Context
Clicks are mapped to screen elements by recomputing the layout, not by reading back what was drawn. Whenever render and input compute the same geometry independently they drift: a tab label one column wider than its hit span, a menu drawn flipped left but hit-tested at its click column, a mouse selection mapped to different cells than the copy buffer rows. Issues #12 (mouse selection), #24 (menu flip at the right edge, collapsed gutter) and the tab-bar scroll work hit this.

## Decision
Each piece of geometry has one function that both the renderer and the hit-tester call:
- Tab labels come from `tab_label`, and `input::tab_spans` mirrors the same geometry (`tab_spans(0, ..)` starts at column 0). The horizontal scroll offset from `tab_scroll_offset` is applied by both the tab bar render and `tab_spans_for`, including clipping tabs that scroll fully off the left or start past the right edge.
- The context menu origin is `menu_origin_x`: it flips left of the click when `x + menu_width()` would pass the right screen edge (#24). `render_menu` and `menu_hit` both use it, so hit-testing uses the flipped origin (for example 56..70 for a click at column 70 on an 80-column screen), never the click column (70..84). `menu_width` is the display width of the longest `MenuAction` label plus two cells, so adding a longer label widens the menu instead of clipping; a test asserts every label fits.
- Terminal contents become lines through `mode::grid`, shared by copy mode and mouse selection (#12), so screen coordinates map the same way in both.
- Sidebar rows are mapped back from a screen row with `sidebar_row_at`, used by clicks and right-clicks, over the same model the sidebar draws.

## Consequences
Changing a label, padding or width in only one place silently breaks clicks. Tests that guard it: `tab_bar_spans_match_hit_test_span_widths` (every hit-test span is exactly as wide as its rendered label), `tab_bar_scrolls_to_keep_the_active_tab_visible`, and `menu_flips_left_near_the_right_edge` in `mode.rs`.
