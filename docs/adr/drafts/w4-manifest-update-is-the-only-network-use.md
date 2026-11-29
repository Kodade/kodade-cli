# DRAFT. Manifest refresh is the only network use, shells out to curl, and validates before replacing

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/integrations.rs` (`update_manifests`, `curl`)

## Context
Ködade has no hosted service and no telemetry. Detection manifests still need a
way to refresh between releases.

## Decision
`update_manifests` is opt-in: it downloads the manifest index and each listed
file from the repo's `main` into the user override directory, and it is the only
command that ever touches the network. Fetching uses the system `curl` so no
HTTP crate enters the dependency set. Everything is downloaded and validated
before a working installation is changed.

## Consequences
Adding a network call elsewhere breaks the no-telemetry promise. Writing files
as they download can leave a half-updated override set.
