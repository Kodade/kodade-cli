# DRAFT. Persistence follows layout mutations only, and restore never overwrites a native resume

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Session`, `Session::notify`, `track_pane_agent`, `load_session`, `persist_loop`, `history_loop`, `save_history`, `Session::restore`, `resume_command`, `native_resume_argv`)

## Context
The session file is rewritten while PTYs produce output continuously, and
restored panes may resume an agent conversation that owns its first output.

## Decision
- A persist generation counter is bumped by every layout-changing mutation
  through `notify`, never by PTY output (output only sends on `updates`).
  `persist_loop` watches it, debounced, so scrollback churn is not saved. It
  lives on `Session` rather than `SessionState` so `notify` can bump it without
  re-locking state; several handlers call `notify` while holding that lock. Every
  mutation funnels through `notify`, directly or via `resize`. Retiring an agent
  conversation is also a persistence mutation, even when its pane is hidden and
  terminal-output persistence is disabled. The loop's wait also bounds retries
  when a write fails without another notification.
- `history_loop` persists a bounded replay at most every two seconds after
  output or layout changes, independent of layout persistence, and never writes
  terminal text by default. Output can change cwd/title without a layout
  mutation, so `save_history` publishes that exact identity first; a crash
  between the two writes then safely rejects the old replay.
- `load_session` restores from the state file when present and valid; a corrupt
  or foreign file is moved aside and a clean session starts.
- On restore, a native resume owns its pane's first output, so the replay of
  saved terminal contents is applied only to plain-shell restorations.
- `resume_command` uses an explicit native conversation reference per pane. The
  old manifest `--last` fallback is deliberately not used: two agents in one cwd
  would restore the same session. A duplicate or foreign reference becomes a
  plain shell. `codex resume ID` launches the interactive TUI; `codex exec resume`
  is non-interactive and must never be used for a pane.
- A deliberately killed session must not be recreated by a pending background
  publisher.

## Consequences
Bumping the generation from the PTY path rewrites the file on every output
burst. Using `--last` or `codex exec resume` restores the wrong or a
non-interactive session. Guarded by `resume_command_uses_unique_explicit_native_sessions`,
`verified_native_resume_contracts_use_reported_ids` and
`kill_session_delivers_backpressured_shutdown_before_dropping_handlers`.
