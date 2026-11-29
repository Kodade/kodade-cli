# DRAFT. CLI argument parsing stays compatible with agent hooks and agent flags

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/cli.rs` (`Cli`, `Command::Send`, `PaneCommand::SendKeys`, `AgentCommand::Report`, `AgentCommand::Rename`)

## Context
Installed agent integrations call the CLI from hooks, and users drive agent CLIs with values that look like flags. The integrations emit `agent report $PANE idle -s "$SESSION"`, with the session flag after the subcommand. Agent CLIs are driven with values such as `-y` or `--continue`, which the earlier hand-rolled parser accepted as text.

## Decision
- `--session`, `--remote` and `--socket` are `global = true`, so they parse before or after the subcommand and the hook command line keeps working.
- Free-text arguments (`send` TEXT, `pane send-keys` KEYS, `agent rename` NAME, and similar) use `allow_hyphen_values`, so leading hyphens are data. `--no-newline` is still recognised on either side of the text, and a `--` forces the next value through verbatim.

## Consequences
Tightening either rule breaks hooks already installed in users' agent configs and scripts that send flag-like text. Tests: the trailing `-s` report test, `text_and_name_accept_leading_hyphens`, and `parses_remote_flag_and_session_path`.
