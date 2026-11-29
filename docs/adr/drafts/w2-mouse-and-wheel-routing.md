# DRAFT. Mouse and wheel input have fixed owners: panes only when they asked for it

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::handle_mouse`, `App::passthrough`, `pane_consumes_mouse`, `App::handle_layout`)

## Context
Pane apps can enable mouse reporting, while the client also owns selection,
scrollback and menus (#12).

## Decision
- `passthrough` forwards a mouse event verbatim, as SGR (1006) bytes, to a pane
  app that enabled mouse reporting and returns true when the pane consumed it.
  The tab bar, sidebar, borders, the context menu and ctrl/cmd-clicks stay
  local.
- Shift-wheel always reserves local history. Once local history is open, both
  wheel directions stay local until the user reaches the live screen. Sending
  a wheel event to the pane would otherwise reset scrollback before it can
  scroll down.
- Over the copied pane, wheel input moves copy mode's viewport (backed by the
  daemon) instead of the pane's. Other panes keep normal wheel routing.
- A mouse selection belongs to one pane's current output: it is dropped when
  focus moves, when its pane goes away, or (opt-in) when the pane redraws.

## Consequences
Forwarding every wheel event to the pane breaks local scrollback; keeping a
selection across focus changes copies text from the wrong pane.
