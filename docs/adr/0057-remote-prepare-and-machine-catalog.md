# 0057. Remote install is explicit and verified, remote argv is quoted, and a machine is saved only after it is known usable

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/remote.rs` (`prepare_machine`, `prepare_machine_with_fetch`, `upload_args`, `upload_to_child`, `remote_word`), `crates/kodade-cli/src/main.rs` (machine preparation, `machines::Catalog`)

## Context
OpenSSH joins the remote argv into one shell command, so unquoted words are
re-parsed by the remote shell. Installing a binary on someone's machine must
never happen implicitly. `machine add` can prepare a remote (install and check
it) before saving it.

## Decision
- `prepare_machine` runs only from `machine add --install` or
  `machine prepare --install`; no reconnect path calls it.
- `prepare_machine_with_fetch` exists only so tests can replace release
  retrieval. Every caller still goes through release metadata selection, SHA256
  validation, archive extraction and remote staged verification.
- `upload_args` interpolates the expected size, SHA256 and version into a remote
  script. Those values come from a verified local artifact or package metadata
  and are constrained to digits or a semantic version before interpolation.
- `upload_to_child` drains diagnostics while uploading, because a remote process
  may fill stderr before reading stdin. One deadline covers both backpressure and
  process completion.
- A Windows remote (`uname` reporting `Windows`, `MINGW`, `MSYS` or `CYGWIN`) and a
  Windows local platform both fail with `update::WINDOWS_UNSUPPORTED`, which
  names Windows, until Windows release archives ship.
- `remote_word` quotes every word that is not purely `[A-Za-z0-9_./:@%+-]`.
- Catalog constraints are validated on a candidate catalog before an explicit
  preparation runs, but the candidate is not written to disk until the remote is
  known usable.

## Consequences
Removing the quoting or the pre-interpolation constraints turns a hostile
version string or argument into remote command injection. Not draining stderr
can deadlock the install. A failed preparation leaves the saved catalog
unchanged; saving first would leave a broken machine entry behind.
