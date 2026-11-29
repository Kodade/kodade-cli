# DRAFT. Agent integrations own only their own hook entries

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/integrations.rs` (`REPORT_PREFIX`, `report_command`, `merge_hook_settings`, `remove_hook_settings`, `grok_hooks`, `antigravity_hooks`, `codex_hooks`)

## Context
User-owned hooks and settings must survive installing, updating and removing
Ködade integrations.

## Decision
- Every Ködade-managed hook command carries `REPORT_PREFIX`
  (`KODADE_INTEGRATION=kodade-cli;`), deliberately distinct from a user's
  arbitrary `kodade-cli` invocation, so only our entries are ever replaced or removed.
- `merge_hook_settings` merges a hooks map into a Claude-style `settings.json`
  without dropping existing keys or re-adding a command already present. It
  replaces only our hooks (users can share an entry and its matcher) and removes
  empty obsolete managed events while unrelated values survive.
- `remove_hook_settings` removes only generated command entries, prunes empty
  event arrays, and keeps every user setting, matcher and sibling hook.
- Where an agent supports it, Ködade's entries live in a dedicated file so
  installation never rewrites a user's document: Grok merges every JSON file in
  its hooks directory; Codex hooks are a separate JSON document, preserving any
  existing `notify` command in config.toml; Antigravity discovers named hook
  blocks from `~/.gemini/config/hooks.json` and Ködade owns only its block.

## Consequences
Matching hooks by anything looser than the prefix can delete a user's hook. The
retired Stop-to-idle test (stale hook replaced, user hook kept) guards the merge.
