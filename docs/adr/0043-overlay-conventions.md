# 0043. Overlays derive scrolling from the selection, measure in display cells, and share one exclusive route

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/overlay.rs` (`Overlay`, `handle_key`, `render_overlay`), `crates/kodade-cli/src/app.rs` (`CenterOverlay`)

## Context
Overlays are tested without a terminal, CJK labels are two cells wide, and filter
boxes must stay typable. The command center, attention inbox and first-run
welcome must not overlap.

## Decision
- The command center, attention inbox and first-run welcome are one
  mutually-exclusive overlay route (`CenterOverlay`), so presentation modes cannot
  overlap.
- The overlay carries no scroll state: the visible window is derived from
  `selected` at render time, so key handling is pure and the selection is always
  on screen.
- Arrows and ctrl+n / ctrl+p always move the selection; `j` / `k` only when the
  overlay has no filter.
- `render_overlay` and `render_picker` share one row renderer (`render_rows`). A
  picker row adds a leading state dot and dims unselected hints; both cap a hint
  at half the row so it cannot consume the label.
- Widths are display cells so wide labels cannot overflow the border, and a
  recognisable action label is preserved on narrow terminals: a long secondary
  hint must not consume the interactive row.

## Consequences
`truncate_ellipsis` cuts by display width too, so wide characters never exceed
their column budget. Tests cover the window, click mapping, the surviving right border and ctrl+n/p
while filtering.
