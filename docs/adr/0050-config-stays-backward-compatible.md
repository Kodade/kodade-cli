# 0050. config.toml keeps old shapes valid, warns on unknowns, and never blocks startup

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/config.rs` (`Section`, `FileConfig`, `SidebarTable`, `Config::load`, `Config::load_checked`, `Config::from_file`, `Theme`, `ThemeFile`, `AnsiFile`, `state_path`)

## Context
Users carry config files across releases and share them with herdr users.
Typos like `sidbar = true` otherwise silently do nothing, and a broken file must
not lock someone out of their terminal.

## Decision
- A setting that accepts a bare boolean (`sidebar = true`, `mouse = false`, the
  pre-0.2 shape) or a table stays valid forever via the untagged `Section`
  wrapper. A bare `sidebar = true` toggles visibility only. `[sidebar]` keys are
  all optional (#19). `capture` is an alias for `enabled`, matching herdr (#12).
- Anything the version does not know is collected by `#[serde(flatten)] extra`
  and reported as a warning.
- `Config::load` never fails: a broken file degrades to the defaults and warns.
  `load_checked` reports a missing or invalid TOML file as an error so live
  reload (`prefix R`) can keep the previous config.
- Unknown widget names warn and are skipped; the rest keep their order.
  Entries are applied in sorted order so warnings and overrides are deterministic.
- Theme files: the expanded schema (#8) is all optional so user themes with only the required fields
  keep loading; each new color falls back to an existing one (bg to `tabbar_bg`,
  selection to `border`, and so on). `name` and `surface` are no longer read:
  nothing displayed or drew them, and a theme file that still carries either key
  loads unchanged. A missing `[ansi]` table or key falls back
  to the standard xterm 16 colors. Built-in theme names resolve before the user
  themes directory.
- The client's own state file (`state_path`, first-attach hint and similar) is
  separate from the user-owned config so Ködade never rewrites their config.toml (#6).

## Consequences
Making a section table-only or erroring on unknown keys breaks existing user
files. The legacy-theme and pre-0.2 tests guard these shapes.
