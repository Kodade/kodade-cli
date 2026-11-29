# 0048. Key bindings: one action table, prefix-relative by default, overrides replace defaults, one table renders every view

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/config.rs` (`ACTIONS`, `Action`, `Config::default`, `Config::apply_binding`, `parse_binding`, `parse_key_chord`, `normalize_key`, `render_chord`), `crates/kodade-cli/src/help.rs` (`help_table`, `is_global`, `chords_for`, the docs-table test), `scripts/terminal-keyboard-tui-smoke.py`

## Context
Chords come from config, from defaults, and from extensions, and the terminal
reports keys differently across protocols. Key bindings show up in the help
overlay (`prefix ?`), the status-bar prefix hint, `kodade-cli keys`, and the key
table in `docs/CONFIG.md` (#6). Separate copies drift when a binding is
remapped. Foot reports Num Lock (128) and Caps Lock (64) in the Kitty keyboard
protocol modifier fields of key events.

## Decision
- `ACTIONS` is the single source of truth for `Action::parse`, `config show`, the
  docs table and the help overlay (#6). `help_table(config)` is the single source
  of truth for the overlay, the status-bar hint, `kodade-cli keys` and the docs
  table. Everything in `help.rs` is pure so it can be unit-tested without a
  terminal. The Markdown table embedded in `docs/CONFIG.md` between the
  `<!-- keys:start -->` and `<!-- keys:end -->` markers is generated from it, and
  a test asserts the two stay in sync.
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
  modifiers, not the lock LEDs. Neither lock state may disable the prefix or the
  command that follows it.
- A chord rendered by `chords_for` fires on its own (global) when it carries a
  modifier, and is not written `prefix+...`. Prefixed chords render bare (`%`) or
  carry the `prefix+` marker (`prefix+ctrl+x`), so `is_global` never mistakes one
  for a global chord; global chords render as themselves.

## Consequences
Re-adding lock state breaks bindings on Kitty-protocol terminals; the keyboard
smoke sends the prefix sequence with the lock bits set and fails if the prefix
stops working. Reusing a taken default chord silently steals it. Hand-editing
the docs table or adding a fifth renderer outside `help_table` fails the
docs-sync test or lets the views disagree. The default-chord collision test and
the override tests guard these rules.
