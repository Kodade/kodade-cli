use std::fmt::Write as _;

use crate::{
    config::{Action, Config},
    overlay::{Overlay, OverlayRow, OverlayTarget},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Panes,
    Tabs,
    Workspaces,
    Modes,
    Other,
}

impl Group {
    pub const ORDER: &'static [Group] = &[
        Group::Panes,
        Group::Tabs,
        Group::Workspaces,
        Group::Modes,
        Group::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Group::Panes => "panes",
            Group::Tabs => "tabs",
            Group::Workspaces => "workspaces",
            Group::Modes => "modes",
            Group::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpRow {
    pub action: &'static str,
    pub label: String,
    pub chords: Vec<String>,
    pub global: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpGroup {
    pub group: Group,
    pub rows: Vec<HelpRow>,
}

pub fn help_table(config: &Config) -> Vec<HelpGroup> {
    Group::ORDER
        .iter()
        .map(|&group| {
            let rows = Config::actions()
                .iter()
                .filter(|(_, action)| group_of(*action) == group)
                .map(|(name, action)| {
                    let chords = config.chords_for(*action);
                    let global = chords.iter().any(|chord| is_global(chord));
                    HelpRow {
                        action: name,
                        label: label_of(*action),
                        chords,
                        global,
                    }
                })
                .collect();
            HelpGroup { group, rows }
        })
        .collect()
}

fn is_global(chord: &str) -> bool {
    !chord.starts_with("prefix+") && (chord.contains("ctrl+") || chord.contains("alt+"))
}

fn joined(row: &HelpRow) -> String {
    if row.chords.is_empty() {
        return "unbound".to_string();
    }
    row.chords
        .iter()
        .map(|chord| {
            if is_global(chord) {
                format!("{chord} (global)")
            } else {
                chord.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub struct HelpOverlay {
    full: Vec<OverlayRow>,
    entries: Vec<(String, OverlayRow)>,
    pub overlay: Overlay,
}

impl HelpOverlay {
    pub fn apply_filter(&mut self) {
        let query = self.overlay.filter.clone().unwrap_or_default();
        self.overlay.rows = if query.is_empty() {
            self.full.clone()
        } else {
            let needle = query.to_lowercase();
            self.entries
                .iter()
                .filter(|(key, _)| key.contains(&needle))
                .map(|(_, row)| row.clone())
                .collect()
        };
        let last = self.overlay.rows.len().saturating_sub(1);
        if self.overlay.selected > last {
            self.overlay.selected = last;
        }
    }
}

pub fn overlay(config: &Config) -> HelpOverlay {
    let mut full = Vec::new();
    let mut entries = Vec::new();
    for group in help_table(config) {
        if group.rows.is_empty() {
            continue;
        }
        full.push(OverlayRow::new(
            format!("— {} —", group.group.label()),
            String::new(),
            OverlayTarget::None,
        ));
        for row in &group.rows {
            let display = OverlayRow::new(
                format!(" {}", row.label),
                format!("{} ", joined(row)),
                OverlayTarget::None,
            );
            let key = format!("{} {} {}", row.action, row.label, joined(row)).to_lowercase();
            full.push(display.clone());
            entries.push((key, display));
        }
    }
    let mut overlay = Overlay::new("help · type to filter · esc closes", full.clone());
    overlay.filter = Some(String::new());
    HelpOverlay {
        full,
        entries,
        overlay,
    }
}

const HINT_ACTIONS: &[Action] = &[
    Action::SplitRight,
    Action::SplitDown,
    Action::NewTab,
    Action::ClosePane,
    Action::Zoom,
    Action::Navigate,
    Action::NextPane,
    Action::WorkspacePicker,
    Action::NewWorkspace,
    Action::Rename,
    Action::Detach,
    Action::Settings,
    Action::Help,
];

pub fn prefix_hint(config: &Config) -> String {
    HINT_ACTIONS
        .iter()
        .filter_map(|action| {
            config
                .chords_for(*action)
                .into_iter()
                .next()
                .map(|chord| chord.trim_start_matches("prefix+").to_string())
        })
        .take(12)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn attach_hint(config: &Config) -> String {
    let prefix = crate::config::render_chord(config.prefix);
    let help_chord = config
        .chords_for(Action::Help)
        .into_iter()
        .next()
        .map(|chord| chord.trim_start_matches("prefix+").to_string())
        .unwrap_or_else(|| "?".to_string());
    format!("{prefix} {help_chord} for help")
}

pub fn keys_text(config: &Config) -> String {
    let table = help_table(config);
    let width = table
        .iter()
        .flat_map(|group| group.rows.iter())
        .map(|row| row.label.chars().count())
        .max()
        .unwrap_or(0);
    let mut out = String::new();
    for group in table {
        if group.rows.is_empty() {
            continue;
        }
        let _ = writeln!(out, "{}", group.group.label().to_uppercase());
        for row in group.rows {
            let _ = writeln!(out, "  {:<width$}  {}", row.label, joined(&row));
        }
        out.push('\n');
    }
    while out.ends_with('\n') {
        out.pop();
    }
    out.push('\n');
    out
}

pub fn keys_json(config: &Config) -> String {
    let rows = help_table(config)
        .into_iter()
        .flat_map(|group| {
            let name = group.group.label();
            group.rows.into_iter().map(move |row| KeyEntry {
                group: name,
                action: row.action,
                label: row.label,
                chords: row.chords,
                global: row.global,
            })
        })
        .collect::<Vec<_>>();
    serde_json::to_string_pretty(&rows).expect("key entries serialize")
}

#[derive(serde::Serialize)]
struct KeyEntry {
    group: &'static str,
    action: &'static str,
    label: String,
    chords: Vec<String>,
    global: bool,
}

#[cfg(test)]
pub fn markdown_table(config: &Config) -> String {
    let mut out = String::from("| Action name | Default |\n|---|---|\n");
    for group in help_table(config) {
        for row in group.rows {
            let chords = if row.chords.is_empty() {
                "unbound".to_string()
            } else {
                row.chords
                    .iter()
                    .map(|chord| format!("`{chord}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let _ = writeln!(out, "| `{}` | {} |", row.action, chords);
        }
    }
    out
}

pub fn state_seen() -> bool {
    seen_at(&crate::config::state_path())
}

fn seen_at(path: &std::path::Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|source| source.parse::<toml::Table>().ok())
        .and_then(|table| table.get("help_seen").and_then(toml::Value::as_bool))
        .unwrap_or(false)
}

pub fn mark_seen() -> std::io::Result<()> {
    write_seen(&crate::config::state_path())
}

fn write_seen(path: &std::path::Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut table = std::fs::read_to_string(path)
        .ok()
        .and_then(|source| source.parse::<toml::Table>().ok())
        .unwrap_or_default();
    table.insert("help_seen".into(), toml::Value::Boolean(true));
    let text = toml::to_string(&table).map_err(std::io::Error::other)?;
    std::fs::write(path, text)
}

fn group_of(action: Action) -> Group {
    use Action::*;
    match action {
        SplitRight | SplitDown | ClosePane | Zoom | Rename | FocusUp | FocusDown | FocusLeft
        | FocusRight | ResizeUp | ResizeDown | ResizeLeft | ResizeRight | SwapUp | SwapDown
        | SwapLeft | SwapRight | NextPane | PrevPane | LastPane | BreakPane | LayoutEven
        | DisplayPanes => Group::Panes,
        NewTab | NextTab | PrevTab | SelectTabIndex(_) | CloseTab | RenameTab | MoveTabLeft
        | MoveTabRight => Group::Tabs,
        WorkspaceNext | WorkspacePrev | WorkspacePicker | NewWorkspace | WorktreeNew
        | RenameWorkspace | CloseWorkspace => Group::Workspaces,
        Navigate | Goto | CommandCenter | Attention | CopyMode | ScrollUp | ScrollDown
        | ResizeMode | Settings | Help => Group::Modes,
        Detach | SidebarToggle | ReloadConfig | PasteBuffer | PasteImage | MouseToggle
        | NotificationJump | NextMachine => Group::Other,
    }
}

fn label_of(action: Action) -> String {
    use Action::*;
    match action {
        SplitRight => "split right".into(),
        SplitDown => "split down".into(),
        ClosePane => "close pane".into(),
        NewTab => "new tab".into(),
        NextTab => "next tab".into(),
        PrevTab => "previous tab".into(),
        Zoom => "zoom pane".into(),
        Detach => "detach".into(),
        Rename => "rename pane".into(),
        WorkspaceNext => "next workspace".into(),
        WorkspacePicker => "workspace picker".into(),
        Goto => "go to".into(),
        NewWorkspace => "new workspace".into(),
        WorktreeNew => "new worktree workspace".into(),
        SidebarToggle => "toggle sidebar".into(),
        FocusUp => "focus up".into(),
        FocusDown => "focus down".into(),
        FocusLeft => "focus left".into(),
        FocusRight => "focus right".into(),
        ResizeUp => "resize up".into(),
        ResizeDown => "resize down".into(),
        ResizeLeft => "resize left".into(),
        ResizeRight => "resize right".into(),
        Navigate => "navigate".into(),
        CopyMode => "copy mode".into(),
        CommandCenter => "command center".into(),
        Attention => "attention center".into(),
        ScrollUp => "scroll history up".into(),
        ScrollDown => "scroll history down".into(),
        SelectTabIndex(index) => format!("select tab {index}"),
        CloseTab => "close tab".into(),
        RenameTab => "rename tab".into(),
        RenameWorkspace => "rename workspace".into(),
        CloseWorkspace => "close workspace".into(),
        SwapUp => "swap up".into(),
        SwapDown => "swap down".into(),
        SwapLeft => "swap left".into(),
        SwapRight => "swap right".into(),
        MoveTabLeft => "move tab left".into(),
        MoveTabRight => "move tab right".into(),
        NextPane => "next pane".into(),
        PrevPane => "previous pane".into(),
        LastPane => "last pane".into(),
        WorkspacePrev => "previous workspace".into(),
        ResizeMode => "resize mode".into(),
        BreakPane => "break pane to tab".into(),
        LayoutEven => "even layout".into(),
        ReloadConfig => "reload config".into(),
        Settings => "settings".into(),
        Help => "help".into(),
        DisplayPanes => "show pane ids".into(),
        PasteBuffer => "paste buffer".into(),
        PasteImage => "paste clipboard image".into(),
        MouseToggle => "toggle mouse capture".into(),
        NotificationJump => "jump to notification".into(),
        NextMachine => "next machine".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn remapped() -> Config {
        let toml = r#"
[keys]
split_right = ["ctrl+alt+v"]
help = ["F1"]
"#;
        Config::from_toml_str(toml)
    }

    #[test]
    fn table_reflects_remapped_chords_not_defaults() {
        let config = remapped();
        let split = help_table(&config)
            .into_iter()
            .flat_map(|group| group.rows)
            .find(|row| row.action == "split_right")
            .expect("split_right present");
        assert_eq!(split.chords, vec!["ctrl+alt+v".to_string()]);
        assert!(split.global);
        assert!(!split.chords.iter().any(|chord| chord == "%"));
    }

    #[test]
    fn attach_hint_tracks_the_prefix() {
        assert_eq!(attach_hint(&Config::default()), "ctrl+b ? for help");
        let config = Config::from_toml_str("[keys]\nprefix = \"ctrl+space\"\n");
        assert_eq!(attach_hint(&config), "ctrl+space ? for help");
    }

    #[test]
    fn prefix_hint_tracks_the_bindings() {
        let default = prefix_hint(&Config::default());
        assert!(default.starts_with("% \" c x z"));
        let hint = prefix_hint(&remapped());
        assert!(hint.starts_with("ctrl+alt+v"));
        assert!(default.split(' ').count() <= 12);
    }

    #[test]
    fn overlay_has_a_header_per_group_plus_a_row_per_action() {
        let config = Config::default();
        let state = overlay(&config);
        let headers = Group::ORDER.len();
        let actions = Config::actions().len();
        assert_eq!(state.overlay.rows.len(), headers + actions);
        assert_eq!(state.entries.len(), actions);
        let mut state = state;
        state.overlay.filter = Some("workspace".into());
        state.apply_filter();
        assert!(state.overlay.rows.iter().all(|row| row
            .label
            .to_lowercase()
            .contains("workspace")
            || row.hint.to_lowercase().contains("workspace")));
        assert!(!state.overlay.rows.is_empty());
    }

    #[test]
    fn keys_text_groups_and_aligns() {
        let text = keys_text(&Config::default());
        assert!(text.starts_with("PANES\n"));
        assert!(text.contains("split right"));
        assert!(text.contains("MODES\n"));
        assert!(text.contains("help"));
    }

    #[test]
    fn keys_json_is_an_array_of_entries() {
        let json = keys_json(&Config::default());
        let value: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        let array = value.as_array().expect("array");
        assert_eq!(array.len(), Config::actions().len());
        assert!(array
            .iter()
            .any(|entry| entry["action"] == "split_right" && entry["group"] == "panes"));
    }

    #[test]
    fn state_file_round_trips_and_tolerates_junk() {
        let dir = std::env::temp_dir().join("kodade-cli-help-state");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("state");
        assert!(!seen_at(&path));
        write_seen(&path).expect("write");
        assert!(seen_at(&path));
        std::fs::write(&path, "not = valid = toml").expect("write junk");
        assert!(!seen_at(&path));
    }

    #[test]
    fn marking_help_seen_reports_an_unwritable_state_path() {
        let dir =
            std::env::temp_dir().join(format!("kodade-help-unwritable-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, "a file, not a directory").expect("blocker file");
        assert!(write_seen(&blocker.join("state")).is_err());
    }

    #[test]
    fn docs_table_matches_the_embedded_table() {
        let docs = include_str!("../../../docs/CONFIG.md");
        let start = docs
            .find("<!-- keys:start -->")
            .expect("keys:start marker present");
        let end = docs
            .find("<!-- keys:end -->")
            .expect("keys:end marker present");
        let embedded = docs[start + "<!-- keys:start -->".len()..end].trim();
        let generated = markdown_table(&Config::default());
        assert_eq!(embedded, generated.trim());
    }
}
