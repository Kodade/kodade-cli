# DRAFT. Each agent integration uses only that agent's documented hook surface

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli/src/integrations.rs` (`devin_hooks`, `mastra_hooks`, `grok_hooks`, `antigravity_report_command`, `copilot_hooks`, `copilot_dir`, `gemini_hooks`, `omp_agent_dir`, `integrate_kilo`, `integrate_hermes`, `pi_extension`, `kilo_plugin`, `hermes_plugin`, `opencode_plugin`, `integrate_list`)

## Context
Agents expose different, sometimes thin, lifecycle surfaces. Ködade must not
guess beyond what each documents, or it would misreport state or resume the
wrong conversation.

## Decision
- An integration is "available" when the agent's config directory exists.
- Devin's hook configuration is Claude-compatible; every payload carries a stable
  root `session_id`, which `report_command` records from stdin via `--hook-json`.
- Mastra Code stores flat command entries in its global hooks document.
- Grok's documented event table separates lifecycle, active work and
  attention/failure events; the complete mapping lives in our owned file.
- Antigravity command hooks consume JSON on stdin and expect a JSON object on
  stdout. Its lifecycle exposes no resume command, so it reports state only and
  deliberately does not persist `conversationId`.
- Copilot CLI uses independently loaded, versioned hook documents, and replaces
  its whole user configuration root (including the hook directory) when
  `COPILOT_HOME` is set.
- Gemini has its own lifecycle event names (geminicli.com/docs/hooks/); its
  notification event covers tool permission requests.
- OMP keeps Pi-compatible agent resources under its own config directory;
  `omp config path` reports `~/.omp/agent` by default and `PI_CONFIG_DIR`
  selects a different relative directory.
- Kilo auto-loads TypeScript plugins from its global `plugin/` directory. It
  documents lifecycle events but no CLI flag to resume a specific session ID, so
  the adapter reports lifecycle only and omits the native ID.
- Hermes discovers Python plugins in `~/.hermes/plugins/`; callbacks use its
  documented `session_id`, session start/end, LLM start/end and approval
  lifecycle, without parsing payloads. Spawn preserves the interactive TUI.
- Pi 0.85.1's installed extension documentation verifies the lifecycle events
  and the global extension location; the extension stays silent outside a TUI pane.
- OpenCode documents auto-loaded local plugins and `session.status` events, so
  the adapter reports only the documented busy/idle states.

## Consequences
Adding resume or extra states for these agents needs their docs to change first.
Upstream changes (new Pi version, a Kilo resume flag) are the trigger to revisit.
