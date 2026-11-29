use std::{collections::HashMap, fs, io, path::Path};

use serde::{Deserialize, Serialize};

use crate::config::state_path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub help_seen: bool,
    #[serde(default)]
    pub onboarding_seen: bool,
    #[serde(default)]
    pub collapsed: HashMap<String, Vec<String>>,
    #[serde(flatten)]
    extra: HashMap<String, toml::Value>,
}

impl State {
    pub fn load() -> Self {
        fs::read_to_string(state_path())
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn to_toml(&self) -> Result<String, toml::ser::Error> {
        let value = toml::Value::try_from(self)?;
        toml::to_string(&value)
    }

    pub fn save(&self) -> io::Result<()> {
        self.save_to(&state_path())
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = self.to_toml().map_err(io::Error::other)?;
        fs::write(path, text)
    }

    pub fn check_writable(path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map(drop)
    }

    pub fn collapsed_for(&self, session: &str) -> Vec<String> {
        self.collapsed.get(session).cloned().unwrap_or_default()
    }

    pub fn set_collapsed(&mut self, session: &str, names: Vec<String>) -> io::Result<()> {
        if names.is_empty() {
            self.collapsed.remove(session);
        } else {
            self.collapsed.insert(session.to_string(), names);
        }
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapsed_round_trips_per_session() {
        let mut state = State::default();
        state
            .collapsed
            .insert("work".into(), vec!["api".into(), "web".into()]);
        let text = toml::to_string(&state).expect("serialize");
        let back: State = toml::from_str(&text).expect("parse");
        assert_eq!(back.collapsed_for("work"), vec!["api", "web"]);
        assert!(back.collapsed_for("other").is_empty());
    }

    #[test]
    fn set_collapsed_clears_empty_sessions() {
        let mut state = State::default();
        state.collapsed.insert("work".into(), vec!["api".into()]);
        state.collapsed.insert("work".into(), Vec::new());
        state.collapsed.retain(|_, names| !names.is_empty());
        assert!(state.collapsed_for("work").is_empty());
    }

    #[test]
    fn unknown_keys_survive_a_collapse_toggle() {
        let source = "help_seen = true\nfuture_flag = 7\n";
        let mut state: State = toml::from_str(source).expect("parse");
        state.collapsed.insert("work".into(), vec!["api".into()]);
        let text = state.to_toml().expect("serialize");
        let back: State = toml::from_str(&text).expect("re-parse");
        assert!(back.help_seen);
        assert_eq!(back.collapsed_for("work"), vec!["api"]);
        assert_eq!(
            back.extra
                .get("future_flag")
                .and_then(toml::Value::as_integer),
            Some(7)
        );
    }

    #[test]
    fn missing_or_bad_state_starts_empty() {
        let bad: Result<State, _> = toml::from_str("not = [valid");
        assert!(bad.is_err());
        assert!(State::default().collapsed.is_empty());
        assert!(!State::default().help_seen);
    }

    fn unwritable_path() -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kodade-state-unwritable-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("temp dir");
        let blocker = dir.join("blocker");
        fs::write(&blocker, "a file, not a directory").expect("blocker file");
        blocker.join("state")
    }

    #[test]
    fn saving_to_an_unwritable_path_reports_the_error() {
        let state = State::default();
        let path = unwritable_path();
        assert!(state.save_to(&path).is_err());
        assert!(State::check_writable(&path).is_err());
    }

    #[test]
    fn saving_to_a_writable_path_succeeds_and_round_trips() {
        let dir =
            std::env::temp_dir().join(format!("kodade-state-writable-{}", std::process::id()));
        let path = dir.join("nested").join("state");
        let state = State {
            help_seen: true,
            ..State::default()
        };
        state.save_to(&path).expect("save");
        State::check_writable(&path).expect("writable");
        let back: State = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(back.help_seen);
        let _ = fs::remove_dir_all(&dir);
    }
}
