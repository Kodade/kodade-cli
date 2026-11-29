# 0005. Notifications are a bounded ring; subscribers receive session events live

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Session` (`notifications`, `notify_seq`, `events`, `subscribers`), `push_notification`, `notify_high_water`, `should_notify`, `serve_client`, `SubscriberGuard`, `SUBSCRIBER_TICK`, `subscriber_tick`), `crates/kodade-cli-proto/src/lib.rs` (`ClientMessage::Subscribe`, `ServerMessage::Notification`, `Event::Notification`)

## Context
Agents entering `blocked`/`done` raise notifications (#10) and `kodade-cli
events` streams session events (#16) possibly with no TUI attached.

## Decision
- Notifications live in a ring of 64, newest last, so a long-lived session never
  grows the queue unbounded. Each attached client drains it by `seq` after its
  next snapshot. `seq` is monotonic per session so clients can drop duplicates;
  a client records the high-water mark at attach time and only receives
  notifications raised after it connected, so the spawn-time backlog never
  replays. Notification ids resolve against the latest snapshot.
- Only genuine transitions into `blocked`/`done` for a pane with a known agent
  qualify (`should_notify`). The initial detection (`last` is `None`) and
  same-state ticks never notify.
- `Subscribe` turns a connection into an event stream (#16). `Notification` is
  pushed to attached clients that have not subscribed; subscribed clients get
  the same payload as `Event::Notification` (`ServerMessage::Notification` stays
  for plain attached clients).
- Events are not buffered: a connection that is not subscribed when an event
  fires never sees it, and a slow subscriber just misses events rather than
  stalling the session.
- Detection only runs inside `snapshot`, so while any connection is subscribed
  (counted once per connection, decremented by `SubscriberGuard` however the loop
  exits) `subscriber_tick` snapshots on a timer; otherwise an events stream with
  no attached TUI would never see a state change.
- The session name sits behind a lock because `session rename` moves it (#16).

## Consequences
Buffering events or dropping the tick changes who sees transitions. Guarded by
`blocked_transition_reaches_attached_client` and the subscriber tests.
