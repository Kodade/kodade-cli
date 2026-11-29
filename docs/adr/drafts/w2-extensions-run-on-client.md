# DRAFT. Extension and plugin executables never run for a remote endpoint

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::set_remote_endpoint`, `App::open_link`)

## Context
Extension directories and plugin executables live on the client filesystem. A
forwarded (`--remote`) socket or a URL from a remote endpoint has no meaning
there.

## Decision
- Extension directories live on the client filesystem. A forwarded socket must
  never make the palette execute one locally by accident, so
  `set_remote_endpoint` records that the endpoint is remote.
- Plugin executables are local. A URL from a remote endpoint must not
  accidentally carry that endpoint's filesystem context into a local extension,
  so for remote endpoints `open_link` preserves the normal opener
  (`ui.link_command`) instead.

## Consequences
Treating a remote endpoint as local would run local executables on remote data.
