# 0045. Agent notifications use common escapes and a detached sound command, and alerts are one per pane and reconciled

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::new` (jump hint), `App::handle_notification`, `spawn_sound`), `crates/kodade-cli/src/notify.rs` (`Notifier`: `handle`, `acknowledge`), `crates/kodade-cli/src/attention.rs`, `crates/kodade-cli/src/config.rs` (`NotifyToast`)

## Context
Agent notifications (#10) have effects: toast, bell, system notification and
sound. The jump chord is user-configurable, and #14 found an `o`/`O` collision.
Notifications arrive from the daemon while the user may be on another endpoint,
workspace or tab. `LayoutSnapshot::panes` only holds the active tab, and the
inbox may update many times per second.

## Decision
- System notifications (`NotifyToast::System`) emit OSC 777 (rxvt/foot) and OSC 9
  (iTerm2/WezTerm), which together cover the common desktop-notification
  escapes.
- The sound command runs through `sh -c`, fully detached with null stdio, so it
  never touches the TUI or blocks the render loop.
- The toast tells the user which chord jumps to the pane, read from the live
  binding (which defaults to `N` because of #14's `o`/`O` collision).
- Keep a single unread entry per pane, freshest on top, and compute effects as a
  pure function so `app.rs` only performs side effects.
- An alert that arrived while its endpoint was not selected is retained without
  terminal effects or the focused-pane filter, because the user could not see
  that endpoint when it fired.
- Alerts are kept only while their pane still has the state that caused them;
  background panes are reconciled through the daemon-owned sidebar agent
  metadata. The attention inbox rebuilds rows from the live snapshot without
  stealing the user's place.
- Marking items seen does not change daemon state; a new state transition
  creates a fresh notification.

## Consequences
A sound command with inherited stdio draws over the TUI; a hard-coded jump
chord in the toast lies after a remap; dropping reconciliation leaves stale
alerts for panes that are no longer blocked.
