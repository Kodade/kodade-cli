# DRAFT. Terminal parsing choices for vt100 titles, graphics, history text and synchronized output

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`PtyCallbacks`, `read_pty`, `graphics_text`, `utf8_tail`, `Pane::snapshot`)

## Context
Panes are parsed by vt100 inside the daemon, and clients only see what the
daemon publishes.

## Decision
- vt100 0.16 reports the OSC window title through callbacks instead of
  `Screen::title`, so `PtyCallbacks` captures it.
- Graphics follow cell movement while vt100 interprets all terminal controls;
  image state follows clear, reset and alternate-buffer changes.
- Text written to the private history record keeps the newest complete UTF-8
  suffix (`utf8_tail`), never cutting a scalar in half.
- Synchronized output (DECSET 2026) is atomic for clients but never indefinite:
  a malformed producer is released after one second while parsing continues.
  Pane output is parsed into the daemon-owned screen, so an app that forgets the
  DECRST terminator cannot leave the attached host waiting.

## Consequences
Reading `Screen::title` yields no title; unbounded synchronized output freezes
every client. Guarded by `pane_synchronized_output_holds_then_releases_a_frame`
and `pane_synchronized_output_control_is_not_replayed_to_the_host`.
