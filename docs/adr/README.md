# Architecture decision records

Decisions that used to live in code comments, and new ones that the code alone
cannot explain. Code carries no comments (see `AGENTS.md`); the reason for a
non-obvious choice lives here instead.

| # | Decision |
|---|---|
| [0001](0001-wire-protocol-versioning-and-additive-fields.md) | The socket protocol is versioned at attach time and evolves by additive, defaulted fields |
| [0002](0002-client-line-limit-and-version-gated-handshake.md) | Client connections: bounded request lines, version-gated handshake, newest-only snapshots |
| [0003](0003-session-file-validation.md) | A session file is accepted only if it describes one unambiguous layout |
| [0004](0004-per-client-views-and-compact-projection.md) | Each socket connection has an independent view; legacy mutations stage it under one lock |
| [0005](0005-notification-ring-and-event-subscribers.md) | Notifications are a bounded ring; subscribers receive session events live |
| [0006](0006-session-sockets-and-rename.md) | Session sockets: public name, private hook link, atomic rename, safe stale-socket removal |
| [0007](0007-unix-socket-path-limit.md) | The stricter macOS 104-byte Unix socket path limit applies everywhere |
| [0008](0008-osc52-clipboard-is-one-shot.md) | OSC 52 clipboard writes are one-shot and only for the focused pane of the attached client |
| [0009](0009-image-data-on-the-wire.md) | Image pixels travel in separate bounded queries and are cached per revision |
| [0010](0010-agent-state-detection.md) | Agent state is one session-wide, atomic, generation-guarded detection per pane, bound to the observed process |
| [0011](0011-guarded-agent-prompts.md) | Agent automation addresses panes by guarded identity and submits a prompt in one write |
| [0012](0012-manifests-identify-by-process-only.md) | Bundled manifests identify by process only unless a title matcher is long enough to be safe |
| [0013](0013-git-and-process-metadata-cache.md) | Git and process metadata are refreshed on a two-second cache, not per snapshot |
| [0014](0014-pane-spawn-environment.md) | Panes spawn through the login shell with a fixed routing environment |
| [0015](0015-pane-teardown.md) | Closing a pane terminates its child with bounded, escalating waits |
| [0016](0016-workspace-mutation-invariants.md) | Workspace mutations keep a working tab, spawn before locking, and roll back on failure |
| [0017](0017-worktree-workspaces.md) | Worktree workspaces read git from the filesystem, delegate mutations to git, and only remove registered worktrees |
| [0018](0018-persistence-follows-layout-mutations.md) | Persistence follows layout mutations only, and restore never overwrites a native resume |
| [0019](0019-session-state-and-history-files.md) | Session structure persists atomically and never includes scrollback; cold-restart history is opt-in, bounded and private |
| [0020](0020-live-handoff-staging-and-rollback.md) | A live upgrade hands PTYs over in staged steps and the source stays authoritative until the final commit |
| [0021](0021-handoff-terminal-state-replay.md) | Pane parser negotiation state is bounded, serializable and replayed so a handoff never double-answers or disturbs the client |
| [0022](0022-adopted-child-signalling.md) | Children are signalled only by a verified pid: owned children by handle, adopted ones by pid and kernel start time |
| [0023](0023-descriptor-and-poll-unsafe-invariants.md) | Descriptor, poll and SCM_RIGHTS unsafe blocks rely on stated ownership invariants |
| [0024](0024-private-runtime-socket-directories.md) | Runtime socket directories are private, owner-checked and never follow redirected ancestors |
| [0025](0025-helper-process-groups.md) | Spawned helpers run in their own process group and are killed by group |
| [0026](0026-media-loading-is-bounded-and-owner-checked.md) | Daemon-side image loading is bounded, owner-checked and race-resistant, with its unsafe calls scoped to one mapping |
| [0027](0027-host-name-and-clock-via-libc.md) | The status bar reads host name and local time through libc |
| [0028](0028-vt100-parsing-choices.md) | Terminal parsing choices for vt100 titles, graphics, history text and synchronized output |
| [0029](0029-osc8-hyperlinks-parallel-grid.md) | OSC 8 hyperlinks live in a parallel grid that mirrors vt100's retained rows |
| [0030](0030-kitty-graphics-store.md) | The Kitty graphics store consumes commands itself, tracks placeholders in vt100's coordinate space and applies transfers atomically |
| [0031](0031-ansi-palette-and-terminal-colors.md) | ANSI indices 0-15 come from the theme, 16-255 are fixed xterm, and every client answers colour queries identically |
| [0032](0032-client-terminal-modes.md) | Terminal modes: frames end synchronized output explicitly and keyboard enhancement keeps shifted keys |
| [0033](0033-osc11-theme-query.md) | The terminal background is queried with OSC 11 only for the auto theme, before raw mode, and never again on reload |
| [0034](0034-kitty-keyboard-encoding.md) | Key encoding follows what the pane negotiated and what the terminal reports |
| [0035](0035-render-and-hit-test-share-geometry.md) | Rendering and mouse hit-testing share one geometry computation |
| [0036](0036-copy-mode.md) | Copy mode draws plain-text history from a throttled full-history buffer and keeps `e` for the editor |
| [0037](0037-sidebar-modes-and-layout.md) | The sidebar has three shapes, auto-hides by width, and its rows reserve fixed cells |
| [0038](0038-sidebar-row-model-and-targets.md) | Sidebar rows carry endpoint-qualified targets, headings carry none |
| [0039](0039-picker-ranking-and-targets.md) | Pickers rank blocked agents first and share one activation target |
| [0040](0040-mouse-and-wheel-routing.md) | Mouse and wheel input have fixed owners: panes only when they asked for it, with SGR 1006 passthrough |
| [0041](0041-paste-framing-and-sanitizing.md) | Modals own paste, pasted text is stripped of escapes and control bytes, and bracketed panes get paste markers |
| [0042](0042-palette-launch-and-path-checks.md) | Palette actions never recurse or own the UI task, launch commands go to the daemon, and PATH checks never execute anything |
| [0043](0043-overlay-conventions.md) | Overlays derive scrolling from the selection, measure in display cells, and share one exclusive route |
| [0044](0044-onboarding-decided-once.md) | The first-run welcome is decided once from the first snapshot |
| [0045](0045-agent-notifications.md) | Agent notifications use common escapes and a detached sound command, and alerts are one per pane and reconciled |
| [0046](0046-endpoint-keyed-client-state.md) | Per-machine client state is keyed by endpoint, and only the selected endpoint drives the canvas |
| [0047](0047-reconnect-never-replays-input.md) | A reconnect never replays input and shows a restored view only after it is acknowledged |
| [0048](0048-key-bindings-and-help-table.md) | Key bindings: one action table, prefix-relative by default, overrides replace defaults, one table renders every view |
| [0049](0049-clipboard-and-image-paste-io.md) | Clipboard writes are bounded, client-owned and fall back to OSC 52; image paste opens files without blocking |
| [0050](0050-config-stays-backward-compatible.md) | config.toml keeps old shapes valid, warns on unknowns, and never blocks startup |
| [0051](0051-state-file-and-config-writes.md) | Client state is one merged file, and config and state writes preserve what the user already has |
| [0052](0052-agent-integrations-documented-surfaces.md) | Each agent integration uses only that agent's documented hook surface |
| [0053](0053-agent-integrations-owned-entries.md) | Agent integrations own only their own hook entries |
| [0054](0054-extension-manifests-and-context.md) | Extension manifests are small, shell-run and validated by both processes; context goes by file and runs only on the client |
| [0055](0055-manifest-update-is-the-only-network-use.md) | Manifest refresh is the only network use, shells out to curl, and validates before replacing |
| [0056](0056-remote-attach-over-ssh.md) | Remote attach runs entirely through the user's ssh, with no credential handling |
| [0057](0057-remote-prepare-and-machine-catalog.md) | Remote install is explicit and verified, remote argv is quoted, and a machine is saved only after it is known usable |
| [0058](0058-remote-forwarding-runtime-dir.md) | Remote forwarding sockets live in a short, private, owner-only runtime directory |
| [0059](0059-client-connection-lifecycle.md) | The client chooses its session, connects, handshakes and frames messages before it touches the terminal |
| [0060](0060-cli-compat-with-agent-hooks.md) | CLI argument parsing stays compatible with agent hooks and agent flags |
| [0061](0061-script-target-resolution-and-waits.md) | Script targets resolve by session-global ids and explicit identity; waits read panes by id at the socket seam |
| [0062](0062-pane-mutations-explicit-and-atomic.md) | Pane-targeted mutations are atomic, explicit and capability-checked |
| [0063](0063-send-keys-key-table.md) | One tmux-style key table serves the TUI and `pane send-keys` |
| [0064](0064-update-verification.md) | Updates are verified end to end and staged beside the destination |
| [0065](0065-smoke-macos-pty-quirks.md) | Smoke scripts tolerate macOS PTY and process-group behaviour |
| [0066](0066-tests-wait-on-observed-state.md) | Tests and smoke scripts synchronise on observed output, not fixed delays or prompt races |
| [0067](0067-release-intel-cross-compile.md) | The release workflow cross-compiles Intel macOS on an arm64 runner |
| [0068](0068-dependency-rationale.md) | Why the less obvious dependencies are in Cargo.toml |
| [0069](0069-f-typed-errors-at-the-proto-boundary.md) | Typed errors in the proto library, anyhow at the binary and daemon boundaries |
