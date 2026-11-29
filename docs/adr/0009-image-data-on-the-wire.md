# 0009. Image pixels travel in separate bounded queries and are cached per revision

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-proto/src/lib.rs` (`ClientMessage::PasteImage`, `QueryKind::Image`, `ImageData`, `SessionSettings`), `crates/kodade-cli/src/graphics.rs` (`draw`)

## Context
Images are large, panes redraw often, and a slow image must not delay input.
Panes run arbitrary programs, and several clients can be attached to one
session.

## Decision
- `PasteImage` uploads a bounded PNG and pastes its private path without
  submitting input.
- Layouts carry image metadata only; `QueryKind::Image` fetches pixel data when
  a revision changes. Image data is validated base64, bounded to 8 MiB decoded
  per image. Placements carry a pixel offset from the cell's upper-left corner.
- The client fetches image revisions separately from layouts and maps them into
  pane bounds after the cell frame. Queries run independently; `None` hides
  placements while a modal covers the canvas.
- The client evicts only unused revisions so two large visible panes never
  thrash.
- `[session]` features (persisted scrollback, resumed agents) are opt-in because
  they can retain terminal data (see [0019](0019-session-state-and-history-files.md)).

## Consequences
Evicting visible revisions makes two large images re-fetch every frame.
Retaining terminal data by default would leak into persisted state.
