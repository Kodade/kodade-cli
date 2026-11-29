# 0031. ANSI indices 0-15 come from the theme, 16-255 are fixed xterm, and every client answers colour queries identically

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/render.rs` (`cell_color`, `fg_color`, `bg_color`), `crates/kodade-cli-proto/src/lib.rs` (`TerminalColors`, `standard_xterm_rgb`, `CellColor`, `ClientMessage::SetTerminalColors`), `crates/kodade-cli/themes/kodade-light.toml`

## Context
Pane content is colored by the program inside it using indexed colors. The theme
(#8) can restyle the chrome, but a client-side setting must not change how a
pane's program appears in another client. The dark palette's state and ANSI
colours also lack contrast on the light background `#faf9f5`.

## Decision
- Indexed colors 0-15 come from the theme `[ansi]` palette (`Indexed(0..16)`
  maps through it); 16-255 use the fixed `standard_xterm_rgb` table from
  `kodade-cli-proto`, so every client renders and answers queries identically.
  Default foreground and background fall back to the theme's text and pane
  background.
- `TerminalColors` are the colors the attached client actually uses; the daemon
  retains them only to answer read-only terminal color queries from that pane.
  `SetTerminalColors` never changes terminal colors.
- `kodade-light` uses darkened versions of the dark theme's state and ANSI
  colours.

## Consequences
Making 16-255 themeable would let a client change pane appearance. Copying dark
values into the light theme makes status text hard to read.
`runs_map_colors_through_the_theme_and_attributes_to_modifiers` asserts 0-15
follow the theme and 16+ are fixed xterm RGB.
