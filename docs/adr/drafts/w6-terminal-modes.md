# DRAFT. Terminal modes: frames end synchronized output explicitly and keyboard enhancement keeps shifted keys

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/terminal.rs` (`end_synchronized_output`, `enter`, `restore`)

## Context
Terminals such as Foot wait indefinitely to display content if a frame's synchronized-output END is buffered until the next BEGIN. A failed frame or detached client must never leave the host terminal waiting for a terminator. Without alternate keys in the keyboard-enhancement flags, Shift+A arrives as base key `a` plus SHIFT and typed text loses its shift.

## Decision
- Present each frame now: write END right after ratatui flushes its draw, and make sure it leaves the buffer while no later BEGIN or draw exists to flush it accidentally.
- Establish ownership of terminal state before any further fallible setup so an error leaves it restorable.
- Request alternate keys when enabling keyboard enhancement.
- On restore, try every operation even if a disconnected output fails an earlier one.

## Consequences
Test `completed_frame_reaches_a_buffered_terminal_before_the_next_frame` guards the flush. Batching END with the next frame hangs Foot-like terminals.
