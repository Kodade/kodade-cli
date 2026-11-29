# 0051. Client state is one merged file, and config and state writes preserve what the user already has

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/atomic_file.rs` (`write`), `crates/kodade-cli/src/settings.rs` (`write`), `crates/kodade-cli/src/state.rs` (`State`, `load`, `to_toml`), `crates/kodade-cli/src/help.rs` (`mark_seen`), `crates/kodade-cli/src/app.rs` (`App::seed_collapsed`, `App::persist_collapsed`, `seeded_ids`, `collapsed_by_endpoint`)

## Context
Dotfile users symlink their config. The settings menu edits a file people also
edit by hand. The state file is small UI memory shared by several features (#6
help-seen flag, #19 collapsed workspaces), not session layout, which the daemon
persists. More than one writer touches it, and daemon workspace ids are only
unique within one machine.

## Decision
- Config replacement never truncates the original and follows existing config
  symlinks instead of replacing them.
- The settings menu writes through `toml_edit`, so comments, formatting and
  unknown keys survive. It keeps whatever shape the file uses: a `[sidebar]`
  table stores `show`, otherwise a bare `sidebar = true` boolean (the 0.1 alias);
  `mouse` stays a bare boolean unless `copy_on_select` needs the table form;
  `notify` is a bare boolean unless the file already uses a table. Existing
  values are reused with their decor and missing keys are appended. A missing
  table is created as a real table and an existing inline table is left alone.
- The state file has a single loader. Every known field is `#[serde(default)]`,
  unknown keys are captured in a flattened `extra` map and written back, and a
  missing or malformed file starts empty. New features add `#[serde(default)]`
  fields.
- Serialization goes through a `toml::Value` so scalar keys are ordered before
  tables; serializing the struct directly errors when a flattened scalar follows
  the `collapsed` table.
- `mark_seen` merges into the existing state file so other keys (sidebar collapse
  state) survive; only `help_seen` is touched. `persist_collapsed` reloads the
  state first so a concurrently written `help_seen` is preserved.
- Collapsed workspaces are persisted by name. `seed_collapsed` maps those names
  to ids so the sidebar reopens with the same workspaces folded. It runs on every
  snapshot but only seeds ids it has not seen yet (`seeded_ids`), so a workspace
  that first appears later is still reconciled while ones the user has since
  toggled are left alone. Ids for workspaces that have gone away are dropped.
- State writes are not silent: `State::save`, `State::set_collapsed` and
  `help::mark_seen` return `io::Result`, the app shows a status-bar notice
  (`App::report_state_write`) and keeps running, and `doctor` reports an
  unwritable state path as a warning. Losing UI memory never blocks the UI.
- Collapse state is keyed by endpoint (`collapsed_by_endpoint`) because daemon
  workspace ids are only unique within one machine.

## Consequences
Replacing a symlink or rewriting the file wholesale destroys user comments and
other features' keys, including the collapse state and the first-attach flag.
Reseeding on every snapshot would undo the user's own toggles. Tests round-trip
unknown keys and valid TOML.
