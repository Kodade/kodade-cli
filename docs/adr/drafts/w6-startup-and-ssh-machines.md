# DRAFT. Session selection rules, daemon startup race, and OpenSSH-owned credentials

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/connection.rs` (`uses_launch_directory`, `inherited_context`, `connect_with_command`), `crates/kodade-cli/src/guide.rs`, `crates/kodade-cli/src/machines.rs`

## Context
Credentials are never proxied. The bundled guide must work before config, inherited context or transport exist.

## Decision
- Only a plain local launch (no subcommand, explicit session, inherited context, remote or socket) chooses a workspace from its calling directory. Inherited pane context applies only when no explicit endpoint was selected.
- When several starters race to start the daemon, connecting to the winner counts as success.
- Saved SSH machine profiles are local client state only; OpenSSH remains responsible for credentials, host keys and connection multiplexing.

## Consequences
Honouring inherited context over an explicit endpoint sends commands to the wrong daemon.
