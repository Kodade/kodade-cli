# DRAFT. Updates are verified end to end and staged beside the destination

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/update.rs` (`verify`, `verified_binary`, `extract_binary`)

## Context
Published archives are checked before extraction, and package-managed installs only get guidance because the package manager owns the installed files. The caller owns transport and atomic replacement on a remote host.

## Decision
- Verify the archive against the expected SHA-256 checksum before extracting the one executable.
- The staged file lives beside the destination so the final rename cannot cross filesystems.
- After selecting the tar member, consume the rest of the gzip stream so an archive cannot hide an oversized payload after it.

## Consequences
Staging in a temp directory breaks the atomic rename across mounts, and skipping the stream drain accepts oversized trailing payloads.
