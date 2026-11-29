# 0021. Pane parser negotiation state is bounded, serializable and replayed so a handoff never double-answers or disturbs the client

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/terminal_modes.rs`, `crates/kodade-cli-daemon/src/terminal_replay.rs`, `crates/kodade-cli-daemon/src/terminal_colors.rs`, `crates/kodade-cli-daemon/src/lib.rs` (`Pane::snapshot`, `read_pty`)

## Context
During a live daemon handoff ([0020](0020-live-handoff-staging-and-rollback.md))
the new daemon needs everything about a pane's terminal that cannot be recreated
from a screen replay. vte's parser is intentionally not serializable, vt100
keeps margins and origin mode private, and hostile PTY output must not grow
state without bound.

## Decision
- A pane's terminal handoff inspects cloned grids so capturing an editor's
  alternate screen cannot mutate its live parser or discard the shell beneath
  it. Graphics tracking follows cell movement, clear, reset and alternate-buffer
  changes while vt100 keeps interpreting controls. An incomplete control
  sequence is replayed after `Modes` are restored, because the mode parser
  already consumed that suffix when rebuilding its DCS state. The parser state
  borrowed for byte-by-byte tracking is put back before the complete frame is
  frozen, since `snapshot` reads callback-owned metadata.
- Per-pane negotiation state is small and bounded. Pending bytes start at ESC;
  on handoff only the incomplete suffix is replayed into vt100, which
  reconstitutes the DCS capability state without issuing a completed query
  twice.
- Reader batches drain replies before their pause acknowledgement. Any
  synthetic or direct-parser reply stays queued in the source until commit
  succeeds; the source then exits and the importer writes the copied queue once
  before it begins reading.
- Boolean capabilities have no value. Styled or colored underlines (`Su`) are
  not represented by the pane renderer and stay unknown.
- Kitty keyboard protocol requires independent main and alternate-screen
  stacks; each stack is capped so hostile output cannot accumulate state.
  xterm modifyOtherKeys levels are 0, 1 and 2.
- Device and status replies only identify capabilities this parser implements,
  because applications probe before using enhanced input. DSR answers terminal
  OK and the cursor position. The xterm text-area character size query is
  answered; pixel size is deliberately unanswered because this terminal does
  not render pixel geometry.
- An ESC not followed by ST aborts an OSC/DCS string and starts an ordinary
  escape sequence in xterm and vte, and the parser does the same.
- OSC color queries: the VT parser owns framing, including split sequences;
  `terminal_colors` interprets only complete, otherwise-unhandled queries. The
  pending-query bound is large enough for one complete 256-slot OSC 4 palette
  scan while still bounding the state transferred during a handoff.
- Replay export uses only cloned parsers, so capturing a handoff never moves an
  attached client's scrollback viewport or alters its alternate buffer.
  Grids are formatted with absolute addressing before their modes are
  restored. DEC save/restore keeps each grid's cursor and origin-mode state.
  vt100's formatter preserves delayed wrapping by redrawing the last cell, and
  its CUP coordinates are absolute while DEC origin mode makes them
  margin-relative, so the export probes a clone with cursor addressing to learn
  margins and origin mode.
- History is walked backwards and stops at the byte budget so a large
  scrollback never allocates an unbounded ANSI copy. Delayed wrapping is
  committed before a formatter that addresses the row from column zero, and the
  temporary default cell is erased afterwards; a history row that wraps into
  the live grid gets a printable byte to commit the wrap, erased by screen
  replay. Every captured row moves into scrollback before the live grid is
  repainted, since clearing that grid must not erase the newest history rows.

## Consequences
Serializing parser internals, answering pixel size, or replaying a completed
query makes applications mis-detect capabilities or receive duplicate replies
after a handoff. The terminal_modes and terminal_replay tests guard these
sequences.
