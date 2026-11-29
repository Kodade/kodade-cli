# 0069. Typed errors in the proto library, anyhow at the binary and daemon boundaries

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-proto/src/lib.rs` (`ProtoError`), `Cargo.toml` (workspace `anyhow`)

## Context
Every crate returned untyped `anyhow` errors. The team is small and the errors
are reported to the user, not matched on, so a full error hierarchy across the
daemon and client would add code nobody reads. The proto crate is the one
library other crates link against, though, and its public functions
(`validate_plugin_manifest`, `SessionFile::validate`, `encode`, `decode`)
should not force a dependency choice on callers.

## Decision
- `kodade-cli-proto` returns `ProtoError`: `Manifest`, `Session` and `Version`
  carry the rejection message, `Json` wraps the `serde_json` error and is its
  `source`. Display text is unchanged.
- `ProtoError` implements `std::error::Error`, so `?` and `.context(..)` in the
  daemon and client keep working without changes.
- `kodade-cli-daemon` and `kodade-cli` keep `anyhow`. They are binaries'
  internals: errors end at a message printed or sent to the client.
- `kodade-cli-proto` has no `anyhow` dependency and `ProtoError` is
  hand-written, so no `thiserror` dependency is added.

## Consequences
A caller that needs to branch on a proto failure can match the variant. Adding a
new rejection reason inside an existing variant needs no API change.
