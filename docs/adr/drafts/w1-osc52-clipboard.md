# DRAFT. OSC 52 clipboard writes are one-shot and only for the focused pane of the attached client

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Session::view_clipboard`, `PtyCallbacks`, `Session::clipboard_cursor`)

## Context
Panes can request clipboard writes with OSC 52. Delivering them late or to the
wrong client would expose or overwrite clipboard data.

## Decision
A copy request is consumed once, only for the connection whose focused pane
produced it; it is neither replayed nor exposed through queries. Each
connection's cursor advances for every pane at once, so a request from a hidden
pane is dropped and never delivered after a later focus. OSC 52 queries invoke
the separate paste callback and never replace the pending copy request.

## Consequences
Per-session clipboard state would leak between attached clients; guarded by
`pane_clipboard_is_one_shot_and_validated_for_the_attached_view` and
`osc52_callback_keeps_only_bounded_copy_requests`.
