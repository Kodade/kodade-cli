# DRAFT. Client config and state writes preserve what the user already has

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/atomic_file.rs` (`write`), `crates/kodade-cli/src/settings.rs` (`write`), `crates/kodade-cli/src/state.rs` (`State`, `load`, `to_toml`)

## Context
Dotfile users symlink their config. The settings menu edits a file people also edit by hand. The state file is small UI memory shared by several features (#6 help-seen flag, #19 collapsed workspaces), not session layout, which the daemon persists.

## Decision
- Config replacement never truncates the original and follows existing config symlinks instead of replacing them.
- The settings menu writes through `toml_edit`, so comments, formatting and unknown keys survive. It keeps whatever shape the file uses: a `[sidebar]` table stores `show`, otherwise a bare `sidebar = true` boolean (the 0.1 alias); `mouse` stays a bare boolean unless `copy_on_select` needs the table form; `notify` is a bare boolean unless the file already uses a table. Existing values are reused with their decor and missing keys are appended. A missing table is created as a real table and an existing inline table is left alone.
- The state file has a single loader. Every known field is `#[serde(default)]`, unknown keys are captured in a flattened `extra` map and written back, and a missing or malformed file starts empty. New features add `#[serde(default)]` fields.
- Serialization goes through a `toml::Value` so scalar keys are ordered before tables; serializing the struct directly errors when a flattened scalar follows the `collapsed` table.

## Consequences
Replacing a symlink or rewriting the file wholesale destroys user comments and other features' keys. Tests round-trip unknown keys and valid TOML.
