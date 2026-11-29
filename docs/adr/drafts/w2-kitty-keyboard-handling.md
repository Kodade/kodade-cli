# DRAFT. Key encoding follows what the pane negotiated and what the terminal reports

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::handle_key`, `bytes`, `bytes_for_mode`, `kitty_functional_key`)

## Context
Terminals differ in how they report keys: Kitty-protocol flags change what
arrives, and legacy terminals have fixed byte sequences.

## Decision
- Flag 8 reports bare modifier presses (Shift, Ctrl, …) as their own key
  events. They never select a binding and must not cancel prefix mode or an
  overlay while the user is mid-chord (for example `prefix` then `?`).
- Kitty terminals without alternate-key reporting deliver Shift+A as the base
  letter plus SHIFT; `bytes` recovers the capital the user typed.
- `bytes_for_mode` encodes only modes a pane explicitly negotiated; legacy
  terminals retain the historical bytes. Text and the legacy Enter / Tab /
  Backspace escape hatches have no releases, and event reporting alone must not
  duplicate a legacy control character.
- Kitty keeps non-text keys in CSI's conventional functional forms
  (`kitty_functional_key`); the same forms carry modifier and event-type
  parameters when negotiated.

## Consequences
Treating modifier-only events as keys cancels prefix mode on flag-8 terminals;
sending Kitty encodings to non-negotiating panes garbles input.
