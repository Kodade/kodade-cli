# DRAFT. Mouse links prefer OSC 8, and passthrough uses SGR 1006 encoding

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/selection.rs` (`link_at`, `sgr_mouse`)

## Context
Link labels commonly contain no URL text at all, and pane apps that enabled mouse reporting expect SGR (1006) sequences.

## Decision
- The exact URI an OSC 8 producer assigned to a cell takes precedence over any URL found in visible text.
- Coordinates passed to the encoder are pane-relative and zero-based; SGR is one-based, so both get `+1`. Button numbers: 0 left, 1 middle, 2 right, +32 while dragging, 64/65 wheel. Modifier bits: 4 shift, 8 alt, 16 ctrl.
- Selection ranges have an exclusive end column, so character mode includes the cell under the pointer.

## Consequences
Reversing the link precedence breaks hyperlinks whose label is plain text.
