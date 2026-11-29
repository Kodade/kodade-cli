# DRAFT. Compact view is a per-client projection, never a shared zoom mutation

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::compact_enabled`)

## Context
Several independent clients can attach to one session.

## Decision
A compact view is a daemon-side per-client projection. It is never a shared
zoom mutation, so one client narrowing its terminal does not change what other
clients see. The width threshold leaves enough room for a usable shell.

## Consequences
Implementing compact as a zoom mutation would resize every attached client.
