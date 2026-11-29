# DRAFT. A machine is saved to the catalog only after the remote is known usable

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/main.rs` (machine preparation, `machines::Catalog`)

## Context
`machine add` can prepare a remote (install and check it) before saving it.

## Decision
Catalog constraints are validated on a candidate catalog before an explicit
preparation runs, but the candidate is not written to disk until the remote is
known usable.

## Consequences
A failed preparation leaves the saved catalog unchanged; saving first would
leave a broken machine entry behind.
