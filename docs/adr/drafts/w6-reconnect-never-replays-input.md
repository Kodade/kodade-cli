# DRAFT. A reconnect never replays input and shows a restored view only after it is acknowledged

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/endpoints.rs` (`Router`, `Manager`, `connect_machine`), `crates/kodade-cli/src/local_endpoint.rs` (`spawn`, `reconnect`, `read_restored_view`), `crates/kodade-cli/src/reconnect_view.rs`

## Context
Keystrokes queued while a transport was down would otherwise land in whatever pane is selected after a reconnect or a daemon live upgrade, including a different SSH session. The endpoint model is transport-free so a bad machine cannot block rendering, input or reconnect scheduling elsewhere; workers own the sockets.

## Decision
- Input is deliberately lossy at the router: it is only admitted for online endpoints, and a message that races setup is discarded.
- Dropping the registered sender tells an idle or reconnecting worker to exit and discards queued input, so disabling a machine cannot replay stale keystrokes.
- A reconnect never replays pending input, including keys queued before the renderer saw the disconnect event. The local endpoint also discards requests queued against the retired connection and retains only viewport state.
- Theme colors describe this TUI, so every endpoint keeps them for its next reconnect whether selected or not.
- After a live upgrade, a subsequent upgrade can pause dispatch before Hello is processed; only its explicit commit notice permits a reconnect. An arbitrary EOF or write error is never a retry, but a retiring peer's queued lifecycle notice is consumed even if it closed its write side.
- Restoration is acknowledged by the ordered reply to the last restore command. Version replies still work while dispatch is paused, so they cannot acknowledge commands rejected during the pause, and a read-only probe that succeeds while every restore mutation was rejected must not publish the view. If another committed upgrade interrupts restoration, keep the original acknowledged view and the original overall deadline, and replay no input.
- Intermediate focus (both panes can be visible in snapshots with the wrong focus) is hidden until the ordered reply proves all restoration commands ran.

## Consequences
Replaying queued keys or publishing an unacknowledged view sends keystrokes to the wrong session or flashes the wrong focus. Tests guarding it: `reconnect_hides_intermediate_focus_until_restore_acknowledged`, `overlapping_upgrades_during_hello_and_restore_keep_acknowledged_focus`.
