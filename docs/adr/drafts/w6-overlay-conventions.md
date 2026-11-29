# DRAFT. Overlays derive scrolling from the selection and measure in display cells

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/overlay.rs` (`Overlay`, `handle_key`, `render_overlay`)

## Context
Overlays are tested without a terminal, CJK labels are two cells wide, and filter boxes must stay typable.

## Decision
- The overlay carries no scroll state: the visible window is derived from `selected` at render time, so key handling is pure and the selection is always on screen.
- Arrows and ctrl+n / ctrl+p always move the selection; `j` / `k` only when the overlay has no filter.
- Widths are display cells so wide labels cannot overflow the border, and a recognisable action label is preserved on narrow terminals: a long secondary hint must not consume the interactive row.

## Consequences
Tests cover the window, click mapping, the surviving right border and ctrl+n/p while filtering.
