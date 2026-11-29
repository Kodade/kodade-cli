# DRAFT. The socket protocol is versioned at attach time and evolves by additive, defaulted fields

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-proto/src/lib.rs` (`PROTOCOL_VERSION`, `SCHEMA_VERSION`, `ClientMessage::Hello`, `ServerMessage::Welcome`, `QueryKind::Version`, `LayoutSnapshot`, `SessionFile`, the module doc)

## Context
Client and daemon are separate binaries that can be different versions, and
`--remote` attaches to a daemon on another host. A stale binary must fail fast
instead of misbehaving (#23). Older daemons and clients still talk to newer ones.

## Decision
- Each JSON message is UTF-8 and terminated by one newline. Message payloads that
  contain byte streams use serde's JSON byte-array representation.
- `PROTOCOL_VERSION` is bumped whenever a client and daemon can no longer
  understand each other. Both ends compare it at attach time: the client sends
  it in `Hello`, the daemon answers in `Welcome`. A client that sees an
  unexpected daemon version aborts before touching the terminal.
- `Hello.version` is `#[serde(default)]`. A pre-#23 client that never sent the
  field decodes as version 0, so the daemon can report a clean mismatch instead
  of failing to parse. `Welcome.version` defaults the same way.
- `Query(Version)` is a cheap probe: the daemon replies with
  `ServerMessage::Version` and nothing else, so `--remote` can check
  compatibility before attaching.
- `SCHEMA_VERSION` is reported by `Query(Schema)`. Bump it when a message changes
  shape in a way an older client cannot ignore.
- New fields on shared types are added with `#[serde(default)]` (and
  `skip_serializing_if` where useful) so older peers keep decoding: sidebar
  `color` (#19), `branch` and `parent` (#22), `LayoutSnapshot.restored` (#9),
  `Screen.links`, the hook `native_session`, `detected` on agent info. Older
  daemons omit them and clients treat a missing value as the default.
- `SessionFile` is in the proto crate because it also travels on the wire
  (`layout export` / `layout apply`, #16). Unknown fields are ignored and every
  field has a default so a partially written or older file still loads.
- `LayoutSnapshot` is a daemon-owned tree with terminal-independent pane
  contents. The daemon never sends pixels; each client chooses how to draw.
  `Screen.contents` stays plain text for copy mode and `pane read`; `rows` carries
  the styled cells. Attribute bits are flags so a styled row stays small on the wire.
- Per-client projections do not mutate shared state: `SetCompactView` shows only
  the focused pane for that client while the shared tab tree and its PTYs stay intact.
- Event routing: `Subscribe` turns a connection into an event stream (#16);
  `Notification` is pushed to attached clients that have not subscribed when a known agent
  transitions into `blocked` or `done` (#10), and subscribed clients get the same
  payload as `Event::Notification`. `Notification.seq` is monotonic per session so
  clients can drop duplicates, and ids resolve against the latest snapshot.
- Script-facing mutations (`ClosePaneId` and friends) are atomic: target
  resolution and action share one dispatch. `ApplyLayout` keeps panes whose ids
  are still alive and spawns the rest.

## Consequences
Removing `#[serde(default)]` from any of these fields breaks attaching to older
daemons. A shape change without a version bump makes old clients fail
obscurely. The schema test and `client_message_name`/`server_message_name`
exhaustive matches keep the name lists in step with the enums.
