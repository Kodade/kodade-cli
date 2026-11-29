# 0054. Extension manifests are small, shell-run and validated by both processes; context goes by file and runs only on the client

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-proto/src/lib.rs` (`PluginManifest`, `validate_plugin_manifest`, `InvocationContext`, `ClientMessage::NewPane`, `ReloadManifests`, `QueryKind::Manifests`, `ManifestInfo`), `crates/kodade-cli/src/plugins.rs` (`run_action_with_context`, `pane_command`), `crates/kodade-cli/src/app.rs` (`App::set_remote_endpoint`, `App::open_link`)

## Context
The CLI and the detached daemon both execute extension commands. If each
validated differently they would accept different extension contracts. Plugin
commands run through a shell and context such as pane titles or paths is
user-controlled. Extension directories and plugin executables live on the client
filesystem; a forwarded (`--remote`) socket or a URL from a remote endpoint has
no meaning there.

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
- Data supplied to an extension command is serialized to a private file and
  exposed through the environment; it is never expanded into the plugin's shell
  command. The fixed wrapper moves into the plugin directory before running the
  declared command. The daemon supplies `KODADE_PANE` for the newly created pane,
  so the originating focus is kept in a separate variable and a plugin never
  mistakes the new pane for the one that launched it.
- `ReloadManifests` re-reads bundled and user override detection manifests
  without a restart; the old set stays active when the replacement is invalid.
  `QueryKind::Manifests` is metadata (bundled vs user override), not screen rules.
- Extension directories live on the client filesystem. A forwarded socket must
  never make the palette execute one locally by accident, so
  `set_remote_endpoint` records that the endpoint is remote. Plugin executables
  are local: a URL from a remote endpoint must not accidentally carry that
  endpoint's filesystem context into a local extension, so for remote endpoints
  `open_link` preserves the normal opener (`ui.link_command`) instead.

## Consequences
Moving validation out of the proto crate lets the two processes diverge.
Creating the context file before acceptance leaks files for rejected panes.
Interpolating context into the command line is a shell-injection hole, and
treating a remote endpoint as local would run local executables on remote data.
