# 0019. Session structure persists atomically and never includes scrollback; cold-restart history is opt-in, bounded and private

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/persist.rs` (snapshot write, `quarantine`, `write_session_file`, `write_private_file`, config readers), `crates/kodade-cli-daemon/src/history.rs`, `crates/kodade-cli-daemon/src/lib.rs` (`history_loop`, `save_history`)

## Context
Session layout persistence (#9) lets a cold-started daemon rebuild workspaces
with fresh panes. Terminal text can contain secrets. State files can be
corrupt, foreign or written concurrently by several processes. The shared
`config.toml` is read by both the client and the daemon (#20).

## Decision
- The daemon writes a versioned JSON snapshot of workspaces, tabs, trees, pane
  titles, cwds and spawn commands to a per-session state file, debounced so PTY
  output never triggers a write. Scrollback is never persisted in this file
  (secrets risk); only structure and metadata are.
- A bad state file is renamed aside to `<name>.json.broken` instead of being
  silently discarded, and a failure to rename must never stop startup.
- Every writer claims a unique same-directory temp file with `create_new`
  (a check followed by an open would race another process choosing the same
  candidate), syncs its content, renames it over the old state and syncs the
  directory. A concurrent writer's temp is never reused, overwritten or removed.
- The daemon reads only `[session] resume_agents` and `[worktrees] directory`
  from the shared config (the client owns the rest). Unknown keys and tables
  are ignored so either side can load the shared file. Any read or parse
  failure of `resume_agents` is treated as `false`, the safe default.
- Cold-restart terminal replay lives in `history.rs`. It is opt-in: nothing is
  written unless the caller opted in. Callers give the layout fingerprint and
  pane screens; the module owns validation, limits and atomic private
  publication. A complete layout identity is part of the file, which prevents
  replay against a copied or stale layout where fresh panes happen to receive
  the same numeric ids.
- Saving prefers the active screen: as much recent text as the record budget
  allows is kept, and a long scrollback must not discard a normal screen.
  Saved frames keep trailing blank cells so row widths recover the original
  terminal size before a newly attached client resizes the PTY.
- `history_loop` persists a bounded replay at most every two seconds after
  output or layout changes, independent of layout persistence, and never writes
  terminal text by default. Output can change cwd/title without a layout
  mutation, so `save_history` publishes that exact identity first; a crash
  between the two writes then safely rejects the old replay.
- `[session]` features (persisted scrollback, resumed agents) are opt-in because
  they can retain terminal data.
- Reading opens the target once, rejects non-regular inputs, then caps the
  actual bytes read. Metadata before a fresh open is not a safe size or type
  authority.

## Consequences
Persisting scrollback, trusting a pre-open `stat`, or opening a temp path
without `create_new` leaks terminal text or lets concurrent daemons corrupt each
other's state. The persist and history tests for corrupt files, concurrent temp
names and oversize input guard these rules.
