# DRAFT. Attention alerts are one per pane and survive only while the pane still has the causing state

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/notify.rs` (`Notifier`: `handle`, `acknowledge`), `crates/kodade-cli/src/attention.rs`

## Context
Notifications (#10) arrive from the daemon while the user may be on another endpoint, workspace or tab. `LayoutSnapshot::panes` only holds the active tab, and the inbox may update many times per second.

## Decision
- Keep a single unread entry per pane, freshest on top, and compute effects as a pure function so `app.rs` only performs side effects.
- An alert that arrived while its endpoint was not selected is retained without terminal effects or the focused-pane filter, because the user could not see that endpoint when it fired.
- Alerts are kept only while their pane still has the state that caused them; background panes are reconciled through the daemon-owned sidebar agent metadata.
- The attention inbox rebuilds rows from the live snapshot without stealing the user's place.
- Marking items seen does not change daemon state; a new state transition creates a fresh notification.

## Consequences
Dropping reconciliation leaves stale alerts for panes that are no longer blocked.
