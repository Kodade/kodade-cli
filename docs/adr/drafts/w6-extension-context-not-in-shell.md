# DRAFT. Extension context is passed by file and environment, never interpolated into shell source

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/plugins.rs` (`run_action_with_context`, `pane_command`)

## Context
Plugin commands run through a shell and context such as pane titles or paths is user-controlled.

## Decision
Data supplied to an extension command is serialized to a private file and exposed through the environment; it is never expanded into the plugin's shell command. The fixed wrapper moves into the plugin directory before running the declared command. The daemon supplies `KODADE_PANE` for the newly created pane, so the originating focus is kept in a separate variable and a plugin never mistakes the new pane for the one that launched it.

## Consequences
Interpolating context into the command line is a shell-injection hole.
