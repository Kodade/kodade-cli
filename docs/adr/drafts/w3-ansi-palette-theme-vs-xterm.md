# DRAFT. ANSI indices 0-15 come from the theme, 16-255 are fixed xterm

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/render.rs` (`cell_color`, `fg_color`, `bg_color`)

## Context
Pane content is colored by the program inside it using indexed colors. The theme (#8) can restyle the chrome, but a client-side setting must not change how a pane's program appears in another client.

## Decision
Indexed colors 0–15 come from the theme `[ansi]` palette; 16–255 use the fixed `standard_xterm_rgb` table from `kodade-cli-proto`. Default foreground and background fall back to the theme's text and pane background.

## Consequences
Making 16–255 themeable would let a client change pane appearance. `runs_map_colors_through_the_theme_and_attributes_to_modifiers` asserts 0–15 follow the theme and 16+ are fixed xterm RGB.
