# DRAFT. Auto-hide collapses the sidebar by width; a deliberate choice clears it

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::apply_auto_hide`, `App::apply_setting`, `SidebarMode`, `auto_hidden`), `crates/kodade-cli/src/main.rs` (`tui`)

## Context
The sidebar takes columns from the panes (#19); the daemon is told the pane
width in `Hello` and `Resize`.

## Decision
- A full sidebar collapses under the `sidebar.auto_hide_below` column threshold
  and is restored once the terminal is wide enough again, but only while
  `auto_hidden` is set.
- A deliberate toggle (cycling full → compact → hidden → full, or flipping the
  setting) clears `auto_hidden`, so a later widening resize does not override
  the user's choice.
- `tui` collapses the sidebar before the first `Hello`, so a narrow launch
  starts with the right pane width.

## Consequences
Dropping `auto_hidden` makes a resize undo a hide the user chose; sending
`Hello` first gives the daemon a pane width that is immediately wrong.
