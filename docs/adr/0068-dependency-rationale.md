# 0068. Why the less obvious dependencies are in Cargo.toml

- Status: Accepted
- Date: 2026-11-29
- Code: `Cargo.toml` (workspace dependencies)

## Context
These dependencies carry a constraint that their names do not show.

## Decision
- `clap_complete` generates the zsh/bash/fish completion scripts from the same
  command tree as the CLI, so the shipped completions cannot drift from it (#16).
- `toml_edit` merges the Codex `notify` entry into `config.toml` without dropping
  the user's own comments; #20 reuses it.
- `tokio` multiplexes clients while the blocking PTY reader runs on its blocking
  pool.
- `vt100` makes the daemon the durable owner of screen and scrollback state.
- A second parser observes the same terminal controls as `vt100` so image
  anchors stay attached to text.
- `base64` encodes bounded Kitty image transfers without copying raw terminal
  escape sequences.
- The PNG decoder validates uploads with bounded decompression before an
  attachment is retained.
- `unicode-width` measures display cells in the client as well as the daemon, so
  menu width and label truncation count wide characters as two columns.

## Consequences
Swapping any of these for a hand-written or lighter equivalent reintroduces the
drift, comment loss, state ownership or unbounded-decode problems above.
