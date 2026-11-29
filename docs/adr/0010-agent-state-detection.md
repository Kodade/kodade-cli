# 0010. Agent state is one session-wide, atomic, generation-guarded detection per pane, bound to the observed process

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Pane`, `PaneState::transition`, `Pane::detect`, `detect_fresh`, `detect_with_evidence`, `track_agent_identity`, `Session::pane_snapshot`, `Session::prompt_agent`, `trusted_hook_agent`, `state_since_after`, `reload_manifests`, `snapshot_for`), `crates/kodade-cli-daemon/src/agent.rs` (`HookState`, `hook_is_current`, `hook_matches_wrapper`)

## Context
Many clients snapshot concurrently, the same agent label can describe two
different processes in a row, and automation writes prompts into panes.
Ködade lifecycle adapters report agent state by hook, but adapter callbacks
often run under Node or Python rather than the agent executable, so the process
that reports is not the one the manifest names. A hook identity that survives a
process replacement would label whatever program runs next in the pane as the
agent. A `done` report has no natural expiry: nothing happens until the user
types, so decaying it would hide a finished agent. Notifications (#10) need to
know an agent is present even when no manifest matches.

## Decision
- Detection state and its start time change as one atomic transition, and
  `transition` returns the previous state with the age together, so concurrent
  snapshots cannot publish the same change twice and notification queuing is
  idempotent. `state_since` moves to now only on a real state change; the age
  keeps growing otherwise. Age is tracked once per snapshot, after detection
  settles.
- Each recognized foreground agent has a generation: the first known agent gets
  1; a shell or replacement followed by a new agent always gets a later value.
  The label alone cannot separate two consecutive Codex processes or a shell
  retaining an old OSC title, so the live foreground PID/process is included
  when the platform exposes it. Guarded prompts validate expected identity and
  generation immediately before writing, so stale guards fail closed and the
  query/write race is closed (see [0011](0011-guarded-agent-prompts.md)).
  Guarded automation calls `detect_fresh`, which probes the process group now
  rather than trusting the ordinary 2 s cache.
- The foreground process-group leader comes from `portable-pty` via the PTY;
  `ps` turns the pid into a basename without sysctl. Unavailable leaders fall
  back to the login-shell process captured at spawn, with the OSC title as
  evidence. A hook-backed adapter can run under Node/Python; once it exits to a
  shell, a stale title is ignored. A native session belongs to the foreground
  agent process; once it exits or is replaced, its old conversation must not
  resurrect.
- A hook report records the foreground process evidence (PID and process) seen
  when it arrived. Its identity is accepted only for that same observed
  process, never for a later arbitrary foreground program, including a
  replacement Node process whose PID differs from the one the adapter captured.
  Missing process evidence fails closed; the spawn command never stands in for
  a later foreground process.
- Hook reports retire the previous foreground identity first, so its next
  detection cannot erase a new id, and they are authoritative lifecycle
  transitions even before the next snapshot updates the sidebar. Hook `source`
  is user-supplied text, so identity is accepted only from fixed adapter/source
  pairs (`trusted_hook_agent`).
- A hook report is authoritative while it is live. `working`, `blocked` and
  `idle` reports expire after `HOOK_TTL` (30 s) and decay to the screen rule.
  `done` has no TTL: it sticks until the pane emits PTY output after the report
  (or a newer report arrives), then detection falls back to the screen rule or
  heuristic. A very old `done` still wins while no output has arrived.
- A live hook report counts as proof that an agent is present for notifications
  (#10), even without a manifest match, and the pane knows whether identity came
  from the hook or from a manifest.
- Detection rules: `reload_manifests` parses the whole replacement set before
  taking the active cache lock, so a bad local override leaves running detection
  untouched until the user fixes it and retries. The lock on `Session` is
  replaced only after a complete successful parse.

## Consequences
Splitting the state/time update or dropping the generation lets two clients
double-notify and lets stale guards write into the wrong agent. Relaxing the
process check lets any program started after an agent inherit its state, and
giving `done` a TTL makes finished agents revert to idle while the user is away.
Guarded by the transition, generation and guarded-prompt tests in `lib.rs`, and
by the hook TTL, `done` release on output and replacement-Node-process tests in
`agent.rs`.
