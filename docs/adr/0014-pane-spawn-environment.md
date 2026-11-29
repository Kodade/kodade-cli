# 0014. Panes spawn through the login shell with a fixed routing environment

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/src/lib.rs` (`Pane::spawn`, `SpawnSpec`, `Workspace` (`env`)), `crates/kodade-cli-proto/src/lib.rs` (`WorkspaceInfo`/`SessionFile` env)

## Context
Panes host official agent CLIs that must keep their own environment and
credentials handling, and scripts inside a pane call back into the daemon.

## Decision
- Commands run through the user's login shell so agent CLIs keep their env and
  credential handling; `exec` replaces the shell with the target.
- A workspace's `env` is explicit, inherited only by panes created in that
  workspace, and deliberately never global. It is copied into a pane at spawn;
  later changes never reach already-running panes.
- Panes render through Ködade's terminal, independent of the host's terminfo
  installation, so `TERM` is set accordingly. Explicit workspace overrides
  remain available.
- Ködade's routing identity (session/pane variables) is applied after workspace
  env and stays authoritative over it.
- Scripts inside a pane call the same binary that hosts them.

## Consequences
Skipping the login shell breaks agent auth/env; letting workspace env override
the routing identity misroutes hooks; a global environment would leak one
workspace's settings into another.
