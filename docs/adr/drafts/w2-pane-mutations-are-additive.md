# DRAFT. Pane-targeted mutations are explicit and capability-checked

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/main.rs` (`pane`, `targeted_pane`)

## Context
Some `pane` subcommands send actions the daemon only applies to the focused
pane. Older daemons do not know the newer atomic mutations.

## Decision
- Pane-targeted actions the daemon only applies to the focused pane are
  prefixed with a `FocusPaneId` message, which is also what the equivalent key
  binding would do.
- `targeted_pane` requires the additive daemon capability before sending an
  atomic mutation.

## Consequences
Skipping the capability check sends an unknown message to an older daemon;
skipping `FocusPaneId` applies the action to whatever pane happens to be
focused.
