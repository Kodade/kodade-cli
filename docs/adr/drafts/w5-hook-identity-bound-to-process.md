# DRAFT. Hook state is bound to the observed foreground process and `done` sticks until output

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/agent.rs` (`HookReport`, hook selection in `select_state`)

## Context
Ködade lifecycle adapters report agent state by hook. Adapter callbacks often
run under Node or Python rather than the agent executable, so the process that
reports is not the one the manifest names. A hook identity that survives a
process replacement would label whatever program runs next in the pane as the
agent. A `done` report has no natural expiry: nothing happens until the user
types, so decaying it would hide a finished agent. Notifications (#10) need to
know an agent is present even when no manifest matches.

## Decision
- A hook report records the foreground process evidence (PID and process) seen
  when it arrived. Its identity is accepted only for that same observed
  process, never for a later arbitrary foreground program, including a
  replacement Node process whose PID differs from the one the adapter captured.
- Missing process evidence fails closed. The spawn command never stands in for
  a later foreground process.
- A hook report is authoritative while it is live. `working`, `blocked` and
  `idle` reports expire after `HOOK_TTL` (30 s) and decay to the screen rule.
- `done` has no TTL. It sticks until the pane emits PTY output after the
  report (or a newer report arrives), then detection falls back to the screen
  rule or heuristic. A very old `done` still wins while no output has arrived.
- A live hook report counts as proof that an agent is present for notifications
  (#10), even without a manifest match, and the pane knows whether identity came
  from the hook or from a manifest.

## Consequences
Relaxing the process check lets any program started after an agent inherit its
state. Giving `done` a TTL makes finished agents revert to idle while the user
is away. The tests around hook TTL, `done` release on output and replacement
Node processes in `agent.rs` guard these rules.
