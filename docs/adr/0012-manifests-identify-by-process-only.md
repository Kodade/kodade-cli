# 0012. Bundled manifests identify by process only unless a title matcher is long enough to be safe

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/manifests/*.toml`, `crates/kodade-cli-daemon/src/agent.rs` (manifest tests), `crates/kodade-cli-daemon/src/manifest.rs` (`ManifestSource`, `load_from`)

## Context
Manifests for agents that have not been observed in a real session carry no
screen rules, only a process name and an optional title substring. Nine such
manifests (amp, cline, copilot, cursor-agent, droid, hermes, kimi, pi,
qwen-code) were later given rules from captures or shipped strings. Screen rules
guessed from documentation would report `blocked` for benign output. A short
title substring (under 5 characters, such as "Amp" or "Pi") matches ordinary
terminal titles case-sensitively and false-positives. User overrides replace a
bundled manifest with the same name, and reload has to be all-or-nothing.

## Decision
- A manifest without confirmed prompt strings ships identification only
  (process, optionally title) and no screen rules; detection then falls to the
  output heuristic, so a benign screen never reports `blocked`. Seven bundled
  manifests (antigravity, devin, kilo, kiro, maki, muse, qodercli) remain in
  this state.
- A title matcher is omitted when the substring is shorter than 5 characters
  (amp, kimi, pi, qwen-code).
- A user override replaces the bundled manifest of the same name but never
  mutates the copy compiled into the binary.
- Reload loads bundled plus override manifests in one pass and swaps them in
  only if all validate, so a bad override leaves the running set untouched; the
  loader takes the override directory as an argument so tests need not change
  the process home directory.
- Screen rules are added only from a screen captured in a real session or
  from literal strings in the agent's shipped artifact or official source,
  and each rule is exercised by a test against that screen. Captures use no
  credentials: the CLI is installed into a scratch prefix with its own HOME,
  never logged in, and the agents that accept a custom OpenAI-compatible
  endpoint are pointed at a local mock server with a placeholder key.
- A rule is only useful when its needle lands in the bottom eight lines of a
  full-size screen. Cline's "Thinking... (esc to cancel)" row sits above a
  tall blank gap and never reaches the window, so it has no working rule.

## Per-agent sources and outcomes
Versions are the ones installed on 2026-11-29. Source repositories are
shallow clones at the commit shown.

| Agent | Rules | Evidence |
| --- | --- | --- |
| qwen-code | blocked, working | Captured qwen 0.29.0 against a local mock endpoint: working row `(Ns · esc to cancel)`, permission dialog `Waiting for user confirmation...`. Strings also in QwenLM/qwen-code @ d038c00fa7874883d019573b5d6b0e614fd5ca96 |
| pi | working | Captured pi 0.73.1 against a local mock endpoint: `Working...`. Source badlogic/pi-mono @ 741ea775cbcedc2ba0cc464936a8e116eab4e18d. Pi has no built-in permission prompt, so no blocked rule |
| cline | blocked | Captured cline 3.0.76 against a local mock endpoint with `--auto-approve false`: `Cline needs permission` and `[y] Approve   [n] Deny`. Source cline/cline @ d92f9393acec3f7f6d8b2bdf59f2c7e1d23ccb87. No working rule, see above |
| kimi | blocked, working | Captured Kimi Code 2.8.1 (the `kimi` binary; `kimi-cli` is unmaintained) against a local mock endpoint: approval panel, `Trust this folder?` dialog, moon loader. Source MoonshotAI/kimi-code @ c90910b77b2a7cfd82d3ed398f82361e4155020f (`approval-panel.ts`, `moon-loader.ts`) |
| hermes | blocked, working | Captured hermes v0.23.5 against a local mock endpoint: dangerous-command panel hint line and busy placeholder. The classic-prompt strings (`Choice [o/s/D]:`, `msg=interrupt ...`) come from NousResearch/hermes-agent @ 4b8866474cc77db7ae114af514ef0f7bf4fac236 `locales/en.yaml` and are not captured |
| copilot | blocked | Captured copilot 1.0.117 up to its folder-trust dialog; the CLI needs a GitHub login for anything further and its bundle is compressed, so permission and working strings are unavailable |
| amp | blocked | amp 0.0.1795968032-gdb44de stops at a login prompt. `Allow All for This Session` and `Reject with feedback` are literals in the shipped binary; test uses a screen built from them |
| cursor-agent | blocked, working | cursor-agent 2026.11.22-e9042b2 stops at a login prompt. `Run (once)`, `Waiting for approval...` and `ctrl+c to stop` are literals in its shipped `7000.index.js`; test uses a screen built from them |
| droid | blocked | droid 1.23.0 stops at a login prompt. `Yes, allow`, `Yes, and always allow` and `No, cancel all` are the confirmation option labels in the shipped binary; no working string was unambiguous, so no working rule; test uses a screen built from them |

Captured and constructed screens live in
`crates/kodade-cli-daemon/tests/screens/` and are checked by
`real_and_source_screens_resolve_to_the_expected_state`, together with idle
screens that must not match.

## Consequences
Adding screen rules from guesses, or a three-letter title matcher, makes idle
panes of unrelated programs report attention states. The agent.rs manifest test
that checks every new manifest against a benign screen guards the first rule.
