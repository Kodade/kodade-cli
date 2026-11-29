# DRAFT. Num Lock and Caps Lock do not disable the prefix key

- Status: Accepted
- Date: 2026-11-29
- Code: `scripts/terminal-keyboard-tui-smoke.py`

## Context
Foot reports Num Lock (128) and Caps Lock (64) in the Kitty keyboard protocol
modifier fields of key events.

## Decision
Neither lock state may disable the prefix or the command that follows it.

## Consequences
The keyboard smoke sends the prefix sequence with the lock bits set and fails if
the prefix stops working.
