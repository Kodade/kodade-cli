# DRAFT. The attached client follows a renamed session's socket

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`Update::SessionRenamed`)

## Context
`session rename` moves the daemon's socket (#16).

## Decision
The client follows the rename and updates its stored socket so one-shot
requests, such as copy mode's `ReadPane`, keep working.

## Consequences
Keeping the old path breaks copy mode after a rename.
