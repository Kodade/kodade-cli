use std::time::Duration;

use kodade_cli_proto::{AgentStateKind, DETECTION_SCREEN_LINES};

use crate::manifest::{matching_rule, Manifest};

pub const HOOK_TTL: Duration = Duration::from_secs(30);
pub const OUTPUT_WORKING_WINDOW: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct HookState {
    pub state: AgentStateKind,
    pub source: String,
    pub agent: Option<String>,
    pub process_pid: Option<i32>,
    pub process_name: Option<String>,
    pub age: Duration,
    pub output_since_report: bool,
}

fn hook_is_current(hook: &HookState) -> bool {
    if hook.state == AgentStateKind::Done {
        !hook.output_since_report
    } else {
        hook.age <= HOOK_TTL
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    pub agent: Option<String>,
    pub state: AgentStateKind,
    pub reason: String,
    pub from_hook: bool,
    pub identity_from_hook: bool,
}

pub fn detect(
    manifests: &[Manifest],
    process: Option<&str>,
    process_pid: Option<i32>,
    title: &str,
    screen: &str,
    output_age: Duration,
    hook: Option<HookState>,
) -> Detection {
    let manifest = manifests
        .iter()
        .find(|manifest| manifest.identifies(process, title));
    let agent = manifest.map(|manifest| manifest.display.clone());
    if let Some(hook) = hook.filter(hook_is_current) {
        let hook_agent = (agent.is_none() && hook_matches_wrapper(process, process_pid, &hook))
            .then(|| hook.agent.clone())
            .flatten();
        let identity_from_hook = hook_agent.is_some();
        let agent = agent.or(hook_agent);
        let sticky = if hook.state == AgentStateKind::Done {
            " sticky until output"
        } else {
            ""
        };
        return Detection {
            agent,
            state: hook.state,
            reason: format!(
                "hook report {}s ago ({}){sticky}",
                hook.age.as_secs(),
                hook.source
            ),
            from_hook: true,
            identity_from_hook,
        };
    }
    let Some(manifest) = manifest else {
        let state = if process.map(is_shell).unwrap_or(true) {
            AgentStateKind::Idle
        } else {
            AgentStateKind::Unknown
        };
        return Detection {
            agent: None,
            state,
            reason: format!(
                "process {} is not a known agent",
                process.unwrap_or("shell")
            ),
            from_hook: false,
            identity_from_hook: false,
        };
    };
    if let Some(rule) = matching_rule(manifest, screen, DETECTION_SCREEN_LINES) {
        let needle = rule
            .any
            .iter()
            .find(|needle| screen.contains(*needle))
            .unwrap_or(&rule.any[0]);
        return Detection {
            agent: Some(manifest.display.clone()),
            state: rule.state.into(),
            reason: format!("manifest rule '{needle}' matched"),
            from_hook: false,
            identity_from_hook: false,
        };
    }
    let (state, reason) = if output_age < OUTPUT_WORKING_WINDOW {
        (AgentStateKind::Working, "recent output")
    } else {
        (AgentStateKind::Idle, "idle")
    };
    Detection {
        agent: Some(manifest.display.clone()),
        state,
        reason: format!(
            "process {} {reason} {}s",
            process.unwrap_or("title"),
            output_age.as_secs()
        ),
        from_hook: false,
        identity_from_hook: false,
    }
}

pub(crate) fn is_shell(process: &str) -> bool {
    matches!(process, "sh" | "bash" | "zsh" | "fish" | "nu")
}

fn hook_matches_wrapper(process: Option<&str>, process_pid: Option<i32>, hook: &HookState) -> bool {
    let Some(process) = process else {
        return false;
    };
    let (Some(process_pid), Some(hook_pid)) = (process_pid, hook.process_pid) else {
        return false;
    };
    matches!(process, "node" | "nodejs" | "python" | "python3")
        && hook.process_name.as_deref() == Some(process)
        && hook_pid == process_pid
}

pub fn rollup(states: impl IntoIterator<Item = AgentStateKind>) -> AgentStateKind {
    states
        .into_iter()
        .min_by_key(urgency)
        .unwrap_or(AgentStateKind::Unknown)
}

fn urgency(state: &AgentStateKind) -> u8 {
    match state {
        AgentStateKind::Blocked => 0,
        AgentStateKind::Working => 1,
        AgentStateKind::Done => 2,
        AgentStateKind::Idle => 3,
        AgentStateKind::Unknown => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{Manifest, ManifestState, Rule};

    fn manifest() -> Manifest {
        Manifest {
            name: "codex".into(),
            display: "Codex".into(),
            process: vec!["codex".into()],
            title: vec![],
            resume: Some("codex resume".into()),
            rules: vec![Rule {
                state: ManifestState::Blocked,
                any: vec!["y/n".into()],
            }],
            source: crate::manifest::ManifestSource::Builtin,
        }
    }

    #[test]
    fn hook_has_precedence_and_working_expires() {
        let detected = detect(
            &[manifest()],
            Some("codex"),
            None,
            "",
            "y/n",
            Duration::from_secs(10),
            Some(HookState {
                state: AgentStateKind::Working,
                source: "claude".into(),
                agent: None,
                process_pid: None,
                process_name: None,
                age: Duration::from_secs(4),
                output_since_report: false,
            }),
        );
        assert_eq!(detected.state, AgentStateKind::Working);
        let expired = detect(
            &[manifest()],
            Some("codex"),
            None,
            "",
            "y/n",
            Duration::from_secs(10),
            Some(HookState {
                state: AgentStateKind::Working,
                source: "claude".into(),
                agent: None,
                process_pid: None,
                process_name: None,
                age: Duration::from_secs(31),
                output_since_report: false,
            }),
        );
        assert_eq!(expired.state, AgentStateKind::Blocked);
    }

    #[test]
    fn done_sticks_without_ttl_until_new_output() {
        let sticky = detect(
            &[manifest()],
            Some("codex"),
            None,
            "",
            "y/n",
            Duration::from_secs(10),
            Some(HookState {
                state: AgentStateKind::Done,
                source: "claude".into(),
                agent: None,
                process_pid: None,
                process_name: None,
                age: Duration::from_secs(600),
                output_since_report: false,
            }),
        );
        assert_eq!(sticky.state, AgentStateKind::Done);
        let released = detect(
            &[manifest()],
            Some("codex"),
            None,
            "",
            "y/n",
            Duration::from_secs(10),
            Some(HookState {
                state: AgentStateKind::Done,
                source: "claude".into(),
                agent: None,
                process_pid: None,
                process_name: None,
                age: Duration::from_secs(2),
                output_since_report: true,
            }),
        );
        assert_eq!(released.state, AgentStateKind::Blocked);
    }

    #[test]
    fn recognized_hook_identifies_a_wrapper_but_not_its_exit_shell() {
        let hook = HookState {
            state: AgentStateKind::Working,
            source: "kodade:pi".into(),
            agent: Some("Pi".into()),
            process_pid: Some(42),
            process_name: Some("node".into()),
            age: Duration::ZERO,
            output_since_report: false,
        };
        assert_eq!(
            detect(
                &[],
                Some("node"),
                Some(42),
                "",
                "",
                Duration::ZERO,
                Some(hook.clone())
            )
            .agent
            .as_deref(),
            Some("Pi")
        );
        assert_eq!(
            detect(
                &[],
                Some("sh"),
                Some(42),
                "",
                "",
                Duration::ZERO,
                Some(hook)
            )
            .agent,
            None
        );
    }

    #[test]
    fn hook_identity_rejects_a_different_or_unrecognized_process() {
        let hook = HookState {
            state: AgentStateKind::Done,
            source: "kodade:pi".into(),
            agent: Some("Pi".into()),
            process_pid: Some(42),
            process_name: Some("node".into()),
            age: Duration::ZERO,
            output_since_report: false,
        };
        assert!(detect(
            &[],
            Some("sleep"),
            Some(99),
            "",
            "",
            Duration::ZERO,
            Some(hook.clone())
        )
        .agent
        .is_none());
        assert!(detect(
            &[],
            Some("node"),
            None,
            "",
            "",
            Duration::ZERO,
            Some(hook.clone())
        )
        .agent
        .is_none());
        assert!(detect(
            &[],
            Some("node"),
            Some(43),
            "",
            "",
            Duration::ZERO,
            Some(hook.clone())
        )
        .agent
        .is_none());
        let mut replacement = hook;
        replacement.process_name = Some("nodejs".into());
        assert!(detect(
            &[],
            Some("node"),
            Some(42),
            "",
            "",
            Duration::ZERO,
            Some(replacement)
        )
        .agent
        .is_none());
    }

    #[test]
    fn title_identifies_an_agent_started_through_a_shell() {
        let mut titled = manifest();
        titled.title = vec!["Codex".into()];
        assert_eq!(
            detect(
                &[titled],
                Some("sh"),
                None,
                "Codex",
                "",
                Duration::ZERO,
                None,
            )
            .agent,
            Some("Codex".into())
        );
    }

    #[test]
    fn rollup_prioritizes_attention() {
        assert_eq!(
            rollup([
                AgentStateKind::Idle,
                AgentStateKind::Done,
                AgentStateKind::Working,
                AgentStateKind::Blocked
            ]),
            AgentStateKind::Blocked
        );
    }

    fn parse(source: &str) -> Manifest {
        toml::from_str(source).expect("built-in manifest parses")
    }

    #[test]
    fn new_manifests_identify_without_false_blocked() {
        let cases = [
            (
                include_str!("../manifests/cursor-agent.toml"),
                "cursor-agent",
                "Cursor Agent",
            ),
            (
                include_str!("../manifests/copilot.toml"),
                "copilot",
                "Copilot",
            ),
            (include_str!("../manifests/cline.toml"), "cline", "Cline"),
            (include_str!("../manifests/amp.toml"), "amp", "Amp"),
            (include_str!("../manifests/droid.toml"), "droid", "Droid"),
            (include_str!("../manifests/kimi.toml"), "kimi", "Kimi"),
            (include_str!("../manifests/qwen-code.toml"), "qwen", "Qwen"),
            (include_str!("../manifests/pi.toml"), "pi", "Pi"),
            (include_str!("../manifests/hermes.toml"), "hermes", "Hermes"),
        ];
        for (source, process, title) in cases {
            let manifest = parse(source);
            assert!(
                manifest.identifies(Some(process), ""),
                "{process} identified by process name"
            );
            if !manifest.title.is_empty() {
                assert!(
                    manifest.identifies(None, title),
                    "{process} identified by title substring"
                );
            }
            let screen = "Working on your request...\nreading files\nediting src/main.rs\n";
            let detected = detect(
                std::slice::from_ref(&manifest),
                Some(process),
                None,
                title,
                screen,
                Duration::ZERO,
                None,
            );
            assert_eq!(
                detected.agent.as_deref(),
                Some(manifest.display.as_str()),
                "{process} resolves to its display name"
            );
            assert_ne!(
                detected.state,
                AgentStateKind::Blocked,
                "manifest must not report blocked on a benign screen"
            );
        }
    }

    macro_rules! screen {
        ($name:literal) => {
            include_str!(concat!("../tests/screens/", $name, ".txt"))
        };
    }

    const AMP_APPROVAL: &str = "\
 Approval Required
 Bash: rm -rf ./build

 Allow
 Reject with feedback
 Allow All for This Session
 Allow All for Every Session
";
    const CURSOR_APPROVAL: &str = "\
 $ rm -rf ./build

 Run (once) (y)
 Add Shell(rm) to allowlist? (tab)
 Skip (esc or n)
";
    const CURSOR_WORKING: &str = "\
 Reading src/main.rs

 → Add a follow-up                                          ctrl+c to stop
";
    const DROID_APPROVAL: &str = "\
 Execute: rm -rf ./build

 > Yes, allow
   Yes, and always allow low impact commands
   No, cancel all
";

    #[test]
    fn real_and_source_screens_resolve_to_the_expected_state() {
        let cases: [(&str, &str, &str, &str, AgentStateKind); 28] = [
            (
                include_str!("../manifests/qwen-code.toml"),
                "qwen",
                "",
                screen!("qwen-idle"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/qwen-code.toml"),
                "qwen",
                "",
                screen!("qwen-working"),
                AgentStateKind::Working,
            ),
            (
                include_str!("../manifests/qwen-code.toml"),
                "qwen",
                "",
                screen!("qwen-blocked"),
                AgentStateKind::Blocked,
            ),
            (
                include_str!("../manifests/pi.toml"),
                "pi",
                "",
                screen!("pi-idle"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/pi.toml"),
                "pi",
                "",
                screen!("pi-working"),
                AgentStateKind::Working,
            ),
            (
                include_str!("../manifests/cline.toml"),
                "cline",
                "",
                screen!("cline-idle"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/cline.toml"),
                "cline",
                "",
                screen!("cline-blocked"),
                AgentStateKind::Blocked,
            ),
            (
                include_str!("../manifests/kimi.toml"),
                "kimi",
                "",
                screen!("kimi-idle"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/kimi.toml"),
                "kimi",
                "",
                screen!("kimi-working"),
                AgentStateKind::Working,
            ),
            (
                include_str!("../manifests/kimi.toml"),
                "kimi",
                "",
                screen!("kimi-blocked"),
                AgentStateKind::Blocked,
            ),
            (
                include_str!("../manifests/kimi.toml"),
                "kimi",
                "",
                screen!("kimi-trust"),
                AgentStateKind::Blocked,
            ),
            (
                include_str!("../manifests/hermes.toml"),
                "hermes",
                "",
                screen!("hermes-idle"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/hermes.toml"),
                "hermes",
                "",
                screen!("hermes-working"),
                AgentStateKind::Working,
            ),
            (
                include_str!("../manifests/hermes.toml"),
                "hermes",
                "",
                screen!("hermes-blocked"),
                AgentStateKind::Blocked,
            ),
            (
                include_str!("../manifests/copilot.toml"),
                "copilot",
                "",
                screen!("copilot-idle"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/copilot.toml"),
                "copilot",
                "",
                screen!("copilot-trust"),
                AgentStateKind::Blocked,
            ),
            (
                include_str!("../manifests/amp.toml"),
                "amp",
                "",
                screen!("amp-login"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/amp.toml"),
                "amp",
                "",
                AMP_APPROVAL,
                AgentStateKind::Blocked,
            ),
            (
                include_str!("../manifests/cursor-agent.toml"),
                "cursor-agent",
                "",
                screen!("cursor-login"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/cursor-agent.toml"),
                "cursor-agent",
                "",
                CURSOR_APPROVAL,
                AgentStateKind::Blocked,
            ),
            (
                include_str!("../manifests/cursor-agent.toml"),
                "cursor-agent",
                "",
                CURSOR_WORKING,
                AgentStateKind::Working,
            ),
            (
                include_str!("../manifests/droid.toml"),
                "droid",
                "",
                screen!("droid-login"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/droid.toml"),
                "droid",
                "",
                DROID_APPROVAL,
                AgentStateKind::Blocked,
            ),
            (
                include_str!("../manifests/pi.toml"),
                "pi",
                "",
                screen!("qwen-blocked"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/hermes.toml"),
                "hermes",
                "",
                screen!("qwen-working"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/cline.toml"),
                "cline",
                "",
                screen!("kimi-blocked"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/amp.toml"),
                "amp",
                "",
                screen!("cline-blocked"),
                AgentStateKind::Idle,
            ),
            (
                include_str!("../manifests/droid.toml"),
                "droid",
                "",
                screen!("hermes-blocked"),
                AgentStateKind::Idle,
            ),
        ];
        let mut mismatches = Vec::new();
        for (index, (source, process, title, screen, expected)) in cases.into_iter().enumerate() {
            let manifest = parse(source);
            let detected = detect(
                std::slice::from_ref(&manifest),
                Some(process),
                None,
                title,
                screen,
                Duration::from_secs(30),
                None,
            );
            if detected.state != expected {
                mismatches.push(format!(
                    "case {index} ({process}): expected {expected:?}, got {:?} ({})",
                    detected.state, detected.reason
                ));
            }
        }
        assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    }

    #[test]
    fn screen_rule_beats_output_heuristic_and_unknown_processes_stay_unknown() {
        let rule = detect(
            &[manifest()],
            Some("codex"),
            None,
            "",
            "continue? y/n",
            Duration::ZERO,
            None,
        );
        assert_eq!(rule.state, AgentStateKind::Blocked);
        let unknown = detect(
            &[manifest()],
            Some("vim"),
            None,
            "",
            "",
            Duration::from_secs(3),
            None,
        );
        assert_eq!(unknown.state, AgentStateKind::Unknown);
    }
}
