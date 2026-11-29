# DRAFT. Test and runtime sockets use short paths under /tmp

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/local_endpoint.rs` (tests), `crates/kodade-cli/tests/agent_automation.rs`

## Context
A Unix socket path must fit `sockaddr_un`. On macOS the default temporary directory is long enough that `TMPDIR` paths alone can consume most of it.

## Decision
Tests create their sockets under `/tmp` on every platform, macOS included.

## Consequences
Using `std::env::temp_dir()` makes the socket tests fail on macOS with an over-long path.
