# DRAFT. Image paste targets the selected daemon and opens files without blocking

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/image_paste.rs` (`read_file`)

## Context
The clipboard stays on this client while the image goes to the selected daemon. A clipboard action must not hang on a FIFO or device path.

## Decision
Open the path with `O_NONBLOCK` on Unix, which also closes the metadata/open race, then check the opened file rather than the path.

## Consequences
Checking metadata first and opening later reintroduces the race, and a blocking open on a FIFO hangs the action.
