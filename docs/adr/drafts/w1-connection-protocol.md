# DRAFT. Client connections: bounded request lines, version-gated handshake, newest-only snapshots

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`MAX_CLIENT_LINE`, `serve_client`)

## Context
Clients speak newline-delimited JSON on the session socket.

## Decision
- `MAX_CLIENT_LINE` permits the largest encoded 8 MiB PNG plus the protocol
  envelope without buffering an unbounded peer line.
- A client whose protocol version differs cannot be served; it is told plainly
  and the connection closes so it fails fast. A version probe is answered and
  the connection stays open for follow-ups on the same socket.
- Read-only messages are answered directly and never touch state.
- PTY output is bursty; one newest snapshot per frame is enough, so snapshots
  are coalesced rather than queued.

## Consequences
Raising or removing the line limit allows memory exhaustion by a peer; serving a
mismatched client misbehaves. Guarded by `version_mismatch_is_rejected_and_probe_answered`.
