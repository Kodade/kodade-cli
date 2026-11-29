# DRAFT. Key bindings: one action table, prefix-relative by default, overrides replace defaults

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/config.rs` (`ACTIONS`, `Action`, `Config::default`, `Config::apply_binding`, `parse_binding`, `parse_key_chord`, `normalize_key`, `render_chord`)

## Context
Chords come from config, from defaults, and from extensions, and the terminal
reports keys differently across protocols.

## Decision
- `ACTIONS` is the single source of truth for `Action::parse`, `config show`, the
  docs table and the help overlay (#6).
- Defaults are all prefixed; global (unprefixed) chords are opt-in per config.
  Grammar (#20): `[prefix+][ctrl+][alt+][shift+]key` in any modifier order; a
  chord with ctrl or alt and no explicit `prefix+` is global. The prefix key and
  built-in defaults always parse as prefix-relative.
- An override replaces the action's defaults, aliases included. An empty array
  unbinds the action. If every listed chord is rejected, the defaults are kept
  rather than unbinding (a typo is not an unbind). Taking a chord away from
  another action is easy to do by accident, so the displacement warns. Built-in
  actions keep precedence over custom extension chords; the warning makes an
  ignored custom chord explicit rather than silently changing navigation.
- Default assignments follow earlier decisions: #17 took `w` for the workspace
  picker (next/prev cycling is on the global `alt+w`; prev stays unbound, remap
  `workspace_prev`); #14 took `R` for rename_workspace, so reload is
  `prefix+ctrl+r`; #14 took `o`/`O` for next/prev pane, so notification jump
  uses `N`. `move_tab_*` and `workspace_prev` ship unbound but stay remappable.
- `normalize_key`: `shift+x` and `X` are the same binding. Letters normalize to
  the uppercase character without SHIFT, so `l` and `L` stay distinct.
  Non-letters keep SHIFT because their unshifted character is a different key.
  Kitty-capable terminals report lock state even on unrelated keys, so
  CAPS_LOCK/NUM_LOCK state is removed: bindings describe the resulting key and
  modifiers, not the lock LEDs.
- `chords_for` renders prefixed chords bare (`%`) unless they carry a modifier
  (`prefix+ctrl+x`); global chords render as themselves.

## Consequences
Re-adding lock state breaks bindings on Kitty-protocol terminals. Reusing a
taken default chord silently steals it. The default-chord collision test and the
override tests guard these rules.
