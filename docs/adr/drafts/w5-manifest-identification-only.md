# DRAFT. Bundled manifests identify by process only unless a title matcher is long enough to be safe

- Status: Accepted
- Date: 2026-11-29
- Code: `crates/kodade-cli-daemon/manifests/*.toml`, `crates/kodade-cli-daemon/src/agent.rs` (manifest tests), `crates/kodade-cli-daemon/src/manifest.rs` (`ManifestSource`, `load_with_overrides`)

## Context
Manifests for agents that have not been observed in a real session carry no
screen rules, only a process name and an optional title substring. Screen rules
guessed from documentation would report `blocked` for benign output. A short
title substring (under 5 characters, such as "Amp" or "Pi") matches ordinary
terminal titles case-sensitively and false-positives. User overrides replace a
bundled manifest with the same name, and reload has to be all-or-nothing.

## Decision
- A manifest without confirmed prompt strings ships identification only
  (process, optionally title) and no screen rules; detection then falls to the
  output heuristic, so a benign screen never reports `blocked`.
- A title matcher is omitted when the substring is shorter than 5 characters
  (amp, kimi, pi, qwen-code).
- A user override replaces the bundled manifest of the same name but never
  mutates the copy compiled into the binary.
- Reload loads bundled plus override manifests in one pass and swaps them in
  only if all validate, so a bad override leaves the running set untouched; the
  loader takes the override directory as an argument so tests need not change
  the process home directory.
- The sources used for the identification-only manifests: amp
  https://ampcode.com/manual, cline https://github.com/cline/cline, copilot
  https://docs.github.com/en/copilot/concepts/agents/about-copilot-cli,
  cursor-agent https://cursor.com/docs/cli/overview, droid
  https://docs.factory.ai/cli/getting-started/overview, hermes
  https://github.com/NousResearch, kimi https://github.com/MoonshotAI/kimi-cli,
  pi https://withpi.ai, qwen-code https://github.com/QwenLM/qwen-code. The
  others (antigravity, devin, kilo, kiro, maki, muse, qodercli) use their
  documented CLI entrypoint only.

## Consequences
Adding screen rules from guesses, or a three-letter title matcher, makes idle
panes of unrelated programs report attention states. The agent.rs manifest test
that checks every new manifest against a benign screen guards the first rule.
