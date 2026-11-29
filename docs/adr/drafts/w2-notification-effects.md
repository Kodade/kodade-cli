# DRAFT. Agent notifications use common escapes and a detached sound command

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/app.rs` (`App::new` (jump hint), `App::handle_notification`, `spawn_sound`)

## Context
Agent notifications (#10) have effects: toast, bell, system notification and
sound. The jump chord is user-configurable, and #14 found an `o`/`O`
collision.

## Decision
- System notifications emit OSC 777 (rxvt/foot) and OSC 9 (iTerm2/WezTerm),
  which together cover the common desktop-notification escapes.
- The sound command runs through `sh -c`, fully detached with null stdio, so it
  never touches the TUI or blocks the render loop.
- The toast tells the user which chord jumps to the pane, read from the live
  binding (which defaults to `N` because of #14's `o`/`O` collision).

## Consequences
A sound command with inherited stdio draws over the TUI; a hard-coded jump
chord in the toast lies after a remap.
