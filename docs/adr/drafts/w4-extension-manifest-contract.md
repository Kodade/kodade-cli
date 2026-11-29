# DRAFT. Extension manifests are small, shell-run, and validated by both processes

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-proto/src/lib.rs` (`PluginManifest`, `validate_plugin_manifest`, `InvocationContext`, `ClientMessage::NewPane`, `ReloadManifests`, `QueryKind::Manifests`, `ManifestInfo`)

## Context
The CLI and the detached daemon both execute extension commands. If each
validated differently they would accept different extension contracts.

## Decision
- The manifest stays deliberately small: commands run through the user's shell;
  Ködade supplies only session, workspace and pane context.
- `validate_plugin_manifest` lives beside the shared schema and runs before
  either the client or the detached daemon executes a manifest.
- An empty `contexts` list preserves the original always-available action
  behavior. `build` runs only for a managed GitHub installation.
- `InvocationContext` travels with `NewPane`; the daemon creates and owns the
  private context file for the whole pane lifetime, only after the request is
  accepted.
- `ReloadManifests` re-reads bundled and user override detection manifests
  without a restart; the old set stays active when the replacement is invalid.
  `QueryKind::Manifests` is metadata (bundled vs user override), not screen rules.

## Consequences
Moving validation out of the proto crate lets the two processes diverge.
Creating the context file before acceptance leaks files for rejected panes.
