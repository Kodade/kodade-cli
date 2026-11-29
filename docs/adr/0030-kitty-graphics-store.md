# 0030. The Kitty graphics store consumes commands itself, tracks placeholders in vt100's coordinate space and applies transfers atomically

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/graphics.rs` (`Store`, the APC/placeholder observer, handoff serialization, `place`/transmit handling), `crates/kodade-cli-daemon/src/terminal_modes.rs`, `crates/kodade-cli-daemon/src/lib.rs` (`Session::set_cell_pixels`), `crates/kodade-cli-proto/src/lib.rs` (`CellPixels`), `crates/kodade-cli/src/app.rs` (`terminal_cell_pixels`)

## Context
Graphics escape commands must not reach the host terminal, and the terminal that
displays the pane is not necessarily the one that ran the program. vt100 does
not model Kitty's protocol, so the store watches the byte stream next to it.

## Decision
- Escape commands are consumed by the bounded store and never forwarded.
- The APC prefix and terminator may each straddle PTY reads, so the observer
  keeps partial state across reads.
- The observer parses only controls that move images, with vt100's own parser
  grammar. An OSC/DCS dispatch at ESC finishes the string while leaving the
  parser inside the new escape sequence until the next byte arrives, and the
  observer follows that.
- Unicode placeholders: vt100 treats Kitty's dedicated placeholder as a
  combining character. The decoder runs beside vt100 so metadata survives, and
  the visible cell is substituted with a blank one-cell glyph that keeps its
  style so the grid position stays observable to the renderer.
- Row and column come from Kitty's ordered diacritic table; the index in the
  table, not the codepoint value, is the image-grid coordinate.
- Placeholder cells use logical rows: zero is the live viewport's top and
  negative rows are retained normal-screen history. After a resize, virtual
  cells are shifted to stay in vt100's coordinate space; the inactive grid has
  no observable cursor delta, so its placeholders are conservatively reset.
- A terminal erase removes text cells while virtual placement definitions
  survive for a later placeholder redraw.
- Every virtual cell keeps a render entry. Relative placements use the top-left
  visible placeholder as their parent anchor.
- `a=T` transfers and places in one command. Every placement failure (crop,
  quota) is validated before image data is replaced, so a rejected command is
  atomic from the pane's perspective.
- Re-transmitting an image deletes its old placements, including descendants:
  relative placements share their parent's lifetime even when they belong to
  another image.
- The JSON handoff format cannot encode tuple map keys, so the store stays
  optimized for terminal updates and serializes its sparse virtual grid as
  explicit rows.
- Cell pixel size comes from the attached client. `Hello` and `Resize` carry an
  optional `cell_pixels`, computed by the client from the terminal's reported
  window size (`TIOCGWINSZ`/XTWINOPS pixels divided by cells). The session keeps
  the last reported size and applies it to every pane's store, including panes
  opened later, and the store carries it across a live handoff. A client that
  reports nothing, or a zero dimension, leaves `FALLBACK_CELL_PIXELS` (8x16) in
  place. The same size sizes automatic column or row counts, preserving the
  crop's aspect ratio, and bounds the `X`/`Y` pixel offsets.

## Consequences
Forwarding the commands, using the codepoint instead of the table index, or
replacing image data before validating the placement breaks images after
scrollback, resize, erase or a rejected transfer. The store's unit tests for
relative placements, erase, resize and handoff round-trips guard this, and
`automatic_dimensions_follow_the_reported_cell_pixel_size` guards a non-8x16 cell.
