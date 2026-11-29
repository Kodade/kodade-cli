# DRAFT. One binding table renders the overlay, hint, `keys` command and docs

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/help.rs` (`help_table`, `is_global`, the docs-table test)

## Context
Key bindings show up in the help overlay (`prefix ?`), the status-bar prefix
hint, `kodade-cli keys`, and the key table in `docs/CONFIG.md` (#6). Separate
copies drift when a binding is remapped.

## Decision
`help_table(config)` is the single source of truth for all four. Everything in
`help.rs` is pure so it can be unit-tested without a terminal. The Markdown
table embedded in `docs/CONFIG.md` between the `<!-- keys:start -->` and
`<!-- keys:end -->` markers is generated from it, and a test asserts the two
stay in sync.

A chord rendered by `chords_for` fires on its own (global) when it carries a
modifier, and is not written `prefix+…`. Prefixed chords are either bare (`%`)
or carry the `prefix+` marker, so `is_global` never mistakes one for a global
chord.

## Consequences
Hand-editing the docs table or adding a fifth renderer outside `help_table`
fails the docs-sync test or lets the views disagree.
