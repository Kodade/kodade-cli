# 0029. OSC 8 hyperlinks live in a parallel grid that mirrors vt100's retained rows

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/hyperlinks.rs` (hyperlink grid, resize and wide-glyph handling), `crates/kodade-cli-proto/src/lib.rs` (`Screen`)

## Context
vt100 deliberately exposes no hyperlink state, so OSC 8 targets have to be
tracked beside it, and any place where vt100 moves or clears cells must be
followed.

## Decision
- A small parallel grid keeps the hyperlink for each cell, with mutations that
  follow vt100's controls. Links ride to clients in `Screen.links` as exclusive
  horizontal ranges per row.
- The normal-grid rows mirror vt100's bounded scrollback, so a historical
  viewport never receives a URI from newer text.
- vt100 can reflow or discard rows on resize. Without its exact row mapping a
  retained target could attach to new text, so a size change resets both grids
  and the retained history instead of carrying targets over.
- vt100 clears the other half of a replaced wide glyph; the hyperlink
  ownership of that half is cleared before the new glyph is assigned.

## Consequences
Carrying targets across a resize makes links open the wrong URL for
text the user is looking at. The hyperlinks tests for scrollback, resize and
wide glyphs guard this.
