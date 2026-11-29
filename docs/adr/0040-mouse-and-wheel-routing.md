# 0040. Mouse and wheel input have fixed owners: panes only when they asked for it, with SGR 1006 passthrough

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::handle_mouse`, `App::passthrough`, `pane_consumes_mouse`, `App::handle_layout`), `crates/kodade-cli/src/selection.rs` (`link_at`, `sgr_mouse`)

## Context
Pane apps can enable mouse reporting, while the client also owns selection,
scrollback and menus (#12). Link labels commonly contain no URL text at all, and
pane apps that enabled mouse reporting expect SGR (1006) sequences.

## Decision
- `passthrough` forwards a mouse event verbatim, as SGR (1006) bytes, to a pane
  app that enabled mouse reporting and returns true when the pane consumed it.
  The tab bar, sidebar, borders, the context menu and ctrl/cmd-clicks stay
  local.
- Coordinates passed to the encoder are pane-relative and zero-based; SGR is
  one-based, so both get `+1`. Button numbers: 0 left, 1 middle, 2 right, +32
  while dragging, 64/65 wheel. Modifier bits: 4 shift, 8 alt, 16 ctrl.
- Shift-wheel always reserves local history. Once local history is open, both
  wheel directions stay local until the user reaches the live screen. Sending
  a wheel event to the pane would otherwise reset scrollback before it can
  scroll down.
- Over the copied pane, wheel input moves copy mode's viewport (backed by the
  daemon) instead of the pane's. Other panes keep normal wheel routing.
- A mouse selection belongs to one pane's current output: it is dropped when
  focus moves, when its pane goes away, or (opt-in) when the pane redraws.
  Selection ranges have an exclusive end column, so character mode includes the
  cell under the pointer.
- The exact URI an OSC 8 producer assigned to a cell takes precedence over any
  URL found in visible text.

## Consequences
Forwarding every wheel event to the pane breaks local scrollback; keeping a
selection across focus changes copies text from the wrong pane; reversing the
link precedence breaks hyperlinks whose label is plain text.
