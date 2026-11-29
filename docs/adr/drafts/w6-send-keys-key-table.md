# DRAFT. One tmux-style key table serves the TUI and `pane send-keys`

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/keys.rs` (`parse`, the named-key table)

## Context
A key binding and a script must drive an agent identically, and tmux users expect tmux names (`Enter`, `Escape`, `C-c`, `M-x`, `F5`).

## Decision
- Both call sites emit the same bytes for the same key.
- `M-x` is Escape followed by the key, so it composes with the rest of the table; `@`..`_` covers ctrl-space through ctrl-underscore, letters included.
- A single capitalized word is the shape of every table name. A token with that shape (or `C-…` / `M-…`) that is not a key is an error, because failing is better than silently typing it; text with spaces or lowercase starts is literal. `--literal` is the escape hatch for capitalized text, and joins arguments with spaces as the shell wrote them.

## Consequences
Test `literal_text_passes_through_but_bad_key_names_error` guards the rule.
