# DRAFT. Agent state is one session-wide, atomic, generation-guarded detection per pane

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Pane`, `PaneState::transition`, `Pane::detect`, `detect_fresh`, `detect_with_evidence`, `track_agent_identity`, `Session::pane_snapshot`, `Session::prompt_agent`, `trusted_hook_agent`, `state_since_after`, `reload_manifests`, `snapshot_for`)

## Context
Many clients snapshot concurrently, the same agent label can describe two
different processes in a row, and automation writes prompts into panes.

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
  query/write race is closed. Guarded automation calls `detect_fresh`, which
  probes the process group now rather than trusting the ordinary 2 s cache.
- The foreground process-group leader comes from `portable-pty` via the PTY;
  `ps` turns the pid into a basename without sysctl. Unavailable leaders fall
  back to the login-shell process captured at spawn, with the OSC title as
  evidence. A hook-backed adapter can run under Node/Python; once it exits to a
  shell, a stale title is ignored. A `done` report is released once the pane
  prints anything new. A native session belongs to the foreground agent
  process; once it exits or is replaced, its old conversation must not resurrect.
- Hook reports retire the previous foreground identity first, so its next
  detection cannot erase a new id, and they are authoritative lifecycle
  transitions even before the next snapshot updates the sidebar. Hook `source`
  is user-supplied text, so identity is accepted only from fixed adapter/source
  pairs (`trusted_hook_agent`).
- Detection rules: `reload_manifests` parses the whole replacement set before
  taking the active cache lock, so a bad local override leaves running detection
  untouched until the user fixes it and retries. The lock on `Session` is
  replaced only after a complete successful parse.

## Consequences
Splitting the state/time update or dropping the generation lets two clients
double-notify and lets stale guards write into the wrong agent. Guarded by the
transition, generation and guarded-prompt tests in `lib.rs`.
