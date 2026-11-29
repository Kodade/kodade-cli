use std::{collections::HashMap, fmt, path::PathBuf};

use serde::{de::DeserializeOwned, Deserialize, Serialize};

#[derive(Debug)]
pub enum ProtoError {
    Manifest(String),
    Session(String),
    Version(String),
    Json(serde_json::Error),
}

pub type Result<T> = std::result::Result<T, ProtoError>;

impl fmt::Display for ProtoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Manifest(message) | Self::Session(message) | Self::Version(message) => {
                formatter.write_str(message)
            }
            Self::Json(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for ProtoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for ProtoError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

macro_rules! reject {
    ($variant:ident, $($message:tt)+) => {
        return Err(ProtoError::$variant(format!($($message)+)))
    };
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginManifest {
    pub manifest_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub min_kodade_version: Option<String>,
    #[serde(default)]
    pub build: Option<String>,
    #[serde(default)]
    pub actions: Vec<PluginAction>,
    #[serde(default)]
    pub startup: Vec<PluginHook>,
    #[serde(default)]
    pub events: Vec<PluginEventHook>,
    #[serde(default)]
    pub panes: Vec<PluginPane>,
    #[serde(default)]
    pub link_handlers: Vec<PluginLinkHandler>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginAction {
    pub id: String,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub pane: bool,
    #[serde(default)]
    pub contexts: Vec<PluginActionContext>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginActionContext {
    Global,
    Workspace,
    Tab,
    Pane,
    Selection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginLinkHandler {
    pub id: String,
    pub title: String,
    pub pattern: String,
    pub action: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginHook {
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginEventHook {
    pub event: String,
    pub command: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvocationContext {
    pub endpoint: String,
    pub workspace: Option<String>,
    pub workspace_id: Option<String>,
    pub tab: Option<String>,
    pub tab_id: Option<String>,
    pub pane: Option<String>,
    pub cwd: Option<PathBuf>,
    pub selected_text: Option<String>,
    pub clicked_url: Option<String>,
}

impl InvocationContext {
    pub fn supports_contexts(&self, contexts: &[PluginActionContext]) -> bool {
        contexts.iter().all(|scope| match scope {
            PluginActionContext::Global => true,
            PluginActionContext::Workspace => self.workspace_id.is_some(),
            PluginActionContext::Tab => self.tab_id.is_some(),
            PluginActionContext::Pane => self.pane.is_some(),
            PluginActionContext::Selection => self
                .selected_text
                .as_ref()
                .is_some_and(|text| !text.is_empty()),
        })
    }

    pub fn supports(&self, action: &PluginAction) -> bool {
        action.contexts.is_empty() || self.supports_contexts(&action.contexts)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginPane {
    pub name: String,
    pub command: String,
}

pub fn validate_plugin_manifest(manifest: &PluginManifest, current_version: &str) -> Result<()> {
    if manifest.manifest_version != 1 {
        reject!(
            Manifest,
            "unsupported plugin manifest version {}",
            manifest.manifest_version
        );
    }
    if !plugin_id(&manifest.id) {
        reject!(
            Manifest,
            "plugin id must use lowercase letters, digits, '-' or '_'"
        );
    }
    if manifest.name.trim().is_empty() || manifest.version.trim().is_empty() {
        reject!(Manifest, "plugin name and version are required");
    }
    if let Some(required) = &manifest.min_kodade_version {
        if plugin_version_gt(required, current_version)? {
            reject!(Manifest, "plugin requires Ködade CLI {required} or newer");
        }
    }
    let mut action_ids = std::collections::HashSet::new();
    for action in &manifest.actions {
        if !plugin_id(&action.id)
            || action.name.trim().is_empty()
            || action.command.trim().is_empty()
            || !action_ids.insert(&action.id)
        {
            reject!(
                Manifest,
                "plugin actions need unique ids, names, and commands"
            );
        }
    }
    let action_ids: std::collections::HashSet<_> = manifest
        .actions
        .iter()
        .map(|action| action.id.as_str())
        .collect();
    let mut handler_ids = std::collections::HashSet::new();
    for handler in &manifest.link_handlers {
        if !plugin_id(&handler.id)
            || handler.title.trim().is_empty()
            || handler.pattern.trim().is_empty()
            || !action_ids.contains(handler.action.as_str())
            || !handler_ids.insert(&handler.id)
        {
            reject!(
                Manifest,
                "plugin link handlers need unique ids, a pattern, and a known action"
            );
        }
    }
    if manifest
        .panes
        .iter()
        .any(|pane| pane.name.trim().is_empty() || pane.command.trim().is_empty())
    {
        reject!(Manifest, "plugin panes need names and commands");
    }
    if manifest
        .startup
        .iter()
        .any(|hook| hook.command.trim().is_empty())
    {
        reject!(Manifest, "plugin hook command cannot be empty");
    }
    if manifest
        .events
        .iter()
        .any(|hook| hook.event.trim().is_empty() || hook.command.trim().is_empty())
    {
        reject!(Manifest, "plugin event hooks need an event and command");
    }
    Ok(())
}
fn plugin_id(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
}
fn plugin_version_gt(required: &str, current: &str) -> Result<bool> {
    fn parts(value: &str) -> Result<Vec<u64>> {
        value
            .split('.')
            .map(|part| {
                part.parse()
                    .map_err(|_| ProtoError::Version(format!("invalid version {value:?}")))
            })
            .collect()
    }
    Ok(parts(required)? > parts(current)?)
}

pub const PROTOCOL_VERSION: u32 = 2;
pub const MAX_PROMPT_BYTES: usize = 64 * 1024;
pub const DETECTION_SCREEN_LINES: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalColors {
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub cursor: [u8; 3],
    pub palette: [[u8; 3]; 16],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellPixels {
    pub width: u16,
    pub height: u16,
}

impl CellPixels {
    pub fn from_window(cols: u16, rows: u16, width: u16, height: u16) -> Option<Self> {
        if cols == 0 || rows == 0 {
            return None;
        }
        let cell = Self {
            width: width / cols,
            height: height / rows,
        };
        (cell.width > 0 && cell.height > 0).then_some(cell)
    }
}

pub fn standard_xterm_rgb(index: u8) -> Option<[u8; 3]> {
    match index {
        16..=231 => {
            const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
            let slot = index - 16;
            Some([
                LEVELS[(slot / 36) as usize],
                LEVELS[((slot / 6) % 6) as usize],
                LEVELS[(slot % 6) as usize],
            ])
        }
        232..=255 => {
            let gray = 8 + 10 * (index - 232);
            Some([gray; 3])
        }
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ClientMessage {
    Query(QueryKind),
    Subscribe,
    ApplyLayout(SessionFile),
    Hello {
        cols: u16,
        rows: u16,
        #[serde(default)]
        version: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cell_pixels: Option<CellPixels>,
    },
    Input {
        bytes: Vec<u8>,
    },
    Resize {
        cols: u16,
        rows: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cell_pixels: Option<CellPixels>,
    },
    SetCompactView {
        enabled: bool,
    },
    SetTerminalColors {
        colors: Option<TerminalColors>,
    },
    SplitRight,
    SplitDown,
    ClosePaneId {
        id: PaneId,
    },
    ZoomPaneId {
        id: PaneId,
    },
    SwapPaneId {
        id: PaneId,
        direction: Direction,
    },
    ResizePaneId {
        id: PaneId,
        direction: Direction,
        cells: i16,
    },
    ClosePane,
    CloseTab {
        id: TabId,
    },
    CloseWorkspace {
        id: WorkspaceId,
    },
    FocusPane {
        direction: Direction,
    },
    FocusPaneId {
        id: PaneId,
    },
    SendToPane {
        id: PaneId,
        bytes: Vec<u8>,
    },
    PasteImage {
        pane: PaneId,
        data: String,
    },
    PromptAgent {
        pane: PaneId,
        expected_agent: String,
        expected_generation: u64,
        bytes: Vec<u8>,
    },
    RenamePaneId {
        id: PaneId,
        name: String,
    },
    KillSession,
    Upgrade {
        binary: Option<PathBuf>,
    },
    NewTab,
    NextTab,
    PrevTab,
    SelectTab {
        id: TabId,
    },
    SelectTabIndex {
        index: u8,
    },
    MoveTab {
        delta: i8,
    },
    SwapPane {
        direction: Direction,
    },
    BreakPane,
    EqualizeLayout,
    FocusPaneCycle {
        forward: bool,
    },
    SelectWorkspaceDelta {
        delta: i8,
    },
    RenameTabId {
        id: TabId,
        name: String,
    },
    RenameWorkspaceId {
        id: WorkspaceId,
        name: String,
    },
    OpenDirectory {
        path: PathBuf,
    },
    NewWorkspace {
        name: String,
        root: Option<PathBuf>,
        #[serde(default)]
        env: HashMap<String, String>,
    },
    NewPane {
        workspace: Option<WorkspaceId>,
        tab: Option<TabId>,
        split: Option<SplitAxis>,
        command: Option<Vec<String>>,
        name: Option<String>,
        context: Option<Box<InvocationContext>>,
    },
    SelectWorkspace {
        id: WorkspaceId,
    },
    RenamePane {
        name: String,
    },
    RenameTab {
        name: String,
    },
    RenameWorkspace {
        name: String,
    },
    ResizePane {
        direction: Direction,
        cells: i16,
    },
    ScrollPane {
        id: PaneId,
        delta: i16,
    },
    ReadPane {
        id: PaneId,
        scrollback: bool,
        lines: Option<usize>,
    },
    ZoomPane,
    MovePaneToTab {
        pane: PaneId,
        tab: TabId,
    },
    RenameSession {
        name: String,
    },
    AgentState {
        pane: PaneId,
        state: AgentStateKind,
        source: String,
        #[serde(default)]
        native_session: Option<NativeSession>,
    },
    SetWorkspaceColor {
        id: WorkspaceId,
        color: Option<String>,
    },
    NewWorktreeWorkspace {
        repo_root: PathBuf,
        branch: String,
        from: Option<String>,
        #[serde(default)]
        path: Option<PathBuf>,
    },
    OpenWorktreeWorkspace {
        repo_root: PathBuf,
        path: PathBuf,
    },
    RemoveWorktreeWorkspace {
        id: WorkspaceId,
        keep: bool,
    },
    ReloadManifests,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QueryKind {
    Layout,
    Pane(PaneId),
    Image {
        pane: PaneId,
        id: u32,
        revision: u64,
    },
    Version,
    Session,
    Schema,
    Manifests,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestInfo {
    pub name: String,
    pub display: String,
    pub process: Vec<String>,
    pub title: Vec<String>,
    pub rules: usize,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ServerMessage {
    Clipboard {
        pane: PaneId,
        text: String,
    },
    ImagePasted {
        pane: PaneId,
        path: PathBuf,
    },
    Welcome {
        session: String,
        #[serde(default)]
        version: u32,
    },
    Version {
        version: u32,
    },
    Layout(LayoutSnapshot),
    Notification(Notification),
    PaneText {
        id: PaneId,
        text: String,
        scrollback_lines: usize,
    },
    Event(Event),
    Pane(PaneSnapshot),
    Image {
        pane: PaneId,
        image: ImageData,
    },
    Session(SessionFile),
    Schema {
        version: u32,
        client_messages: Vec<String>,
        server_messages: Vec<String>,
    },
    Manifests(Vec<ManifestInfo>),
    Error {
        message: String,
    },
    Upgrading,
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    AgentStateChanged {
        pane: PaneId,
        from: AgentStateKind,
        to: AgentStateKind,
    },
    PaneOpened {
        pane: PaneId,
    },
    PaneClosed {
        pane: PaneId,
    },
    TabOpened {
        tab: TabId,
    },
    TabClosed {
        tab: TabId,
    },
    TabRenamed {
        tab: TabId,
        name: String,
    },
    WorkspaceOpened {
        workspace: WorkspaceId,
    },
    WorkspaceClosed {
        workspace: WorkspaceId,
    },
    WorkspaceRenamed {
        workspace: WorkspaceId,
        name: String,
    },
    Notification(Notification),
    SessionRenamed {
        name: String,
        socket: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notification {
    pub pane: PaneId,
    pub workspace: WorkspaceId,
    pub tab: TabId,
    pub agent: String,
    pub state: AgentStateKind,
    pub seq: u64,
}

macro_rules! id_type {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub struct $name(pub u64);
    };
}

id_type!(WorkspaceId);
id_type!(TabId);
id_type!(PaneId);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplitAxis {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentStateKind {
    Blocked,
    Working,
    Done,
    Idle,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeSession {
    pub source: String,
    pub agent: String,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LayoutTree {
    Leaf {
        pane: PaneId,
    },
    Split {
        axis: SplitAxis,
        ratio: f32,
        first: Box<LayoutTree>,
        second: Box<LayoutTree>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub id: WorkspaceId,
    pub name: String,
    pub active: bool,
    pub state: AgentStateKind,
    pub root: Option<PathBuf>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub parent: Option<WorkspaceId>,
    pub tabs: Vec<SidebarTabInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarTabInfo {
    pub id: TabId,
    pub name: String,
    pub state: AgentStateKind,
    pub agents: Vec<AgentInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInfo {
    pub pane: PaneId,
    pub name: String,
    pub state: AgentStateKind,
    #[serde(default)]
    pub state_age_secs: u64,
    #[serde(default = "default_agent_info_detected")]
    pub detected: bool,
}

fn default_agent_info_detected() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabInfo {
    pub id: TabId,
    pub name: String,
    pub active: bool,
    pub state: AgentStateKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneSnapshot {
    pub id: PaneId,
    pub title: String,
    pub focused: bool,
    pub scroll_offset: usize,
    pub screen: Screen,
    pub agent: Option<String>,
    #[serde(default)]
    pub agent_generation: u64,
    #[serde(default)]
    pub activity_revision: u64,
    pub state: AgentStateKind,
    pub state_reason: String,
    #[serde(default)]
    pub state_age_secs: u64,
    pub cwd: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutSnapshot {
    pub active_workspace: WorkspaceId,
    pub active_tab: TabId,
    pub workspaces: Vec<WorkspaceInfo>,
    pub tabs: Vec<TabInfo>,
    pub tree: LayoutTree,
    pub panes: Vec<PaneSnapshot>,
    pub zoomed: bool,
    #[serde(default)]
    pub restored: bool,
}

pub const ATTR_BOLD: u8 = 1;
pub const ATTR_ITALIC: u8 = 2;
pub const ATTR_UNDERLINE: u8 = 4;
pub const ATTR_DIM: u8 = 8;
pub const ATTR_INVERSE: u8 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CellColor {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub text: String,
    pub fg: CellColor,
    pub bg: CellColor,
    pub attrs: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Screen {
    pub contents: String,
    pub cursor_row: u16,
    pub cursor_col: u16,
    pub cursor_visible: bool,
    pub rows: Vec<Vec<Run>>,
    pub bracketed_paste: bool,
    pub mouse_reporting: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graphics: Vec<ImagePlacement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<LinkRange>,
    #[serde(default)]
    pub keyboard: KeyboardModes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct KeyboardModes {
    pub kitty_flags: u8,
    pub modify_other_keys: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkRange {
    pub row: u16,
    pub start_col: u16,
    pub end_col: u16,
    pub uri: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageData {
    pub id: u32,
    pub revision: u64,
    pub format: u32,
    pub width: u32,
    pub height: u32,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImagePlacement {
    pub image: u32,
    pub revision: u64,
    pub placement: u32,
    pub row: i32,
    pub col: u16,
    pub cols: u16,
    pub rows: u16,
    pub source_x: u32,
    pub source_y: u32,
    pub source_width: u32,
    pub source_height: u32,
    pub x_offset: u32,
    pub y_offset: u32,
    pub z: i32,
}

pub const SESSION_FILE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSettings {
    #[serde(default)]
    pub resume_agents: bool,
    #[serde(default)]
    pub pane_history: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionFile {
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub active_workspace: u64,
    #[serde(default)]
    pub workspaces: Vec<WorkspaceFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceFile {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub root: Option<PathBuf>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default)]
    pub active_tab: u64,
    #[serde(default)]
    pub tabs: Vec<TabFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabFile {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub zoomed: bool,
    #[serde(default)]
    pub focused: u64,
    pub tree: LayoutTree,
    #[serde(default)]
    pub panes: Vec<PaneFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaneFile {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    #[serde(default)]
    pub command: Option<Vec<String>>,
    #[serde(default)]
    pub native_session: Option<NativeSession>,
}

impl SessionFile {
    pub fn validate(&self) -> Result<()> {
        use std::collections::HashSet;

        if self.version != SESSION_FILE_VERSION {
            reject!(Session, "unsupported session file version {}", self.version);
        }
        if self.workspaces.is_empty() {
            reject!(Session, "session file has no workspaces");
        }
        let mut workspace_ids = HashSet::new();
        let mut tab_ids = HashSet::new();
        let mut pane_ids = HashSet::new();
        for workspace in &self.workspaces {
            if !workspace_ids.insert(workspace.id) {
                reject!(Session, "duplicate workspace id {}", workspace.id);
            }
            if workspace.tabs.is_empty() {
                reject!(Session, "workspace {} has no tabs", workspace.id);
            }
            for tab in &workspace.tabs {
                if !tab_ids.insert(tab.id) {
                    reject!(Session, "duplicate tab id {}", tab.id);
                }
                if tab.panes.is_empty() {
                    reject!(Session, "tab {} has no panes", tab.id);
                }
                let mut known = HashSet::new();
                for pane in &tab.panes {
                    if !pane_ids.insert(pane.id) {
                        reject!(Session, "duplicate pane id {}", pane.id);
                    }
                    known.insert(pane.id);
                }
                let mut leaves = Vec::new();
                tree_leaves(&tab.tree, &mut leaves);
                if leaves.is_empty() {
                    reject!(Session, "tab {} has an empty tree", tab.id);
                }
                let reachable: HashSet<u64> = leaves.iter().copied().collect();
                if reachable.len() != leaves.len() {
                    reject!(Session, "tab {} names a pane twice in its tree", tab.id);
                }
                for leaf in &leaves {
                    if !known.contains(leaf) {
                        reject!(
                            Session,
                            "tab {} tree references unknown pane {leaf}",
                            tab.id
                        );
                    }
                }
                for pane in &tab.panes {
                    if !reachable.contains(&pane.id) {
                        reject!(
                            Session,
                            "tab {} has pane {} outside its tree",
                            tab.id,
                            pane.id
                        );
                    }
                }
            }
        }
        Ok(())
    }
}

pub fn tree_leaves(tree: &LayoutTree, output: &mut Vec<u64>) {
    match tree {
        LayoutTree::Leaf { pane } => output.push(pane.0),
        LayoutTree::Split { first, second, .. } => {
            tree_leaves(first, output);
            tree_leaves(second, output);
        }
    }
}

pub const SCHEMA_VERSION: u32 = 1;

pub const CLIENT_MESSAGE_NAMES: &[&str] = &[
    "Query",
    "Subscribe",
    "ApplyLayout",
    "Hello",
    "Input",
    "Resize",
    "SetCompactView",
    "SetTerminalColors",
    "SplitRight",
    "SplitDown",
    "ClosePaneId",
    "ZoomPaneId",
    "SwapPaneId",
    "ResizePaneId",
    "ClosePane",
    "CloseTab",
    "CloseWorkspace",
    "FocusPane",
    "FocusPaneId",
    "SendToPane",
    "PasteImage",
    "PromptAgent",
    "RenamePaneId",
    "KillSession",
    "Upgrade",
    "RenameSession",
    "NewTab",
    "NextTab",
    "PrevTab",
    "SelectTab",
    "SelectTabIndex",
    "MoveTab",
    "MovePaneToTab",
    "SwapPane",
    "BreakPane",
    "EqualizeLayout",
    "FocusPaneCycle",
    "SelectWorkspaceDelta",
    "RenameTabId",
    "RenameWorkspaceId",
    "OpenDirectory",
    "NewWorkspace",
    "NewPane",
    "SelectWorkspace",
    "RenamePane",
    "RenameTab",
    "RenameWorkspace",
    "ResizePane",
    "ScrollPane",
    "ReadPane",
    "ZoomPane",
    "AgentState",
    "SetWorkspaceColor",
    "NewWorktreeWorkspace",
    "OpenWorktreeWorkspace",
    "RemoveWorktreeWorkspace",
    "ReloadManifests",
];

pub const SERVER_MESSAGE_NAMES: &[&str] = &[
    "Clipboard",
    "ImagePasted",
    "Welcome",
    "Layout",
    "Notification",
    "PaneText",
    "Pane",
    "Image",
    "Version",
    "Event",
    "Session",
    "Schema",
    "Manifests",
    "Error",
    "Upgrading",
    "Shutdown",
];

pub fn client_message_name(message: &ClientMessage) -> &'static str {
    match message {
        ClientMessage::Query(_) => "Query",
        ClientMessage::Subscribe => "Subscribe",
        ClientMessage::ApplyLayout(_) => "ApplyLayout",
        ClientMessage::Hello { .. } => "Hello",
        ClientMessage::Input { .. } => "Input",
        ClientMessage::Resize { .. } => "Resize",
        ClientMessage::SetCompactView { .. } => "SetCompactView",
        ClientMessage::SetTerminalColors { .. } => "SetTerminalColors",
        ClientMessage::SplitRight => "SplitRight",
        ClientMessage::SplitDown => "SplitDown",
        ClientMessage::ClosePaneId { .. } => "ClosePaneId",
        ClientMessage::ZoomPaneId { .. } => "ZoomPaneId",
        ClientMessage::SwapPaneId { .. } => "SwapPaneId",
        ClientMessage::ResizePaneId { .. } => "ResizePaneId",
        ClientMessage::ClosePane => "ClosePane",
        ClientMessage::CloseTab { .. } => "CloseTab",
        ClientMessage::CloseWorkspace { .. } => "CloseWorkspace",
        ClientMessage::FocusPane { .. } => "FocusPane",
        ClientMessage::FocusPaneId { .. } => "FocusPaneId",
        ClientMessage::SendToPane { .. } => "SendToPane",
        ClientMessage::PasteImage { .. } => "PasteImage",
        ClientMessage::PromptAgent { .. } => "PromptAgent",
        ClientMessage::RenamePaneId { .. } => "RenamePaneId",
        ClientMessage::KillSession => "KillSession",
        ClientMessage::Upgrade { .. } => "Upgrade",
        ClientMessage::RenameSession { .. } => "RenameSession",
        ClientMessage::NewTab => "NewTab",
        ClientMessage::NextTab => "NextTab",
        ClientMessage::PrevTab => "PrevTab",
        ClientMessage::SelectTab { .. } => "SelectTab",
        ClientMessage::SelectTabIndex { .. } => "SelectTabIndex",
        ClientMessage::MoveTab { .. } => "MoveTab",
        ClientMessage::MovePaneToTab { .. } => "MovePaneToTab",
        ClientMessage::SwapPane { .. } => "SwapPane",
        ClientMessage::BreakPane => "BreakPane",
        ClientMessage::EqualizeLayout => "EqualizeLayout",
        ClientMessage::FocusPaneCycle { .. } => "FocusPaneCycle",
        ClientMessage::SelectWorkspaceDelta { .. } => "SelectWorkspaceDelta",
        ClientMessage::RenameTabId { .. } => "RenameTabId",
        ClientMessage::RenameWorkspaceId { .. } => "RenameWorkspaceId",
        ClientMessage::OpenDirectory { .. } => "OpenDirectory",
        ClientMessage::NewWorkspace { .. } => "NewWorkspace",
        ClientMessage::NewPane { .. } => "NewPane",
        ClientMessage::SelectWorkspace { .. } => "SelectWorkspace",
        ClientMessage::RenamePane { .. } => "RenamePane",
        ClientMessage::RenameTab { .. } => "RenameTab",
        ClientMessage::RenameWorkspace { .. } => "RenameWorkspace",
        ClientMessage::ResizePane { .. } => "ResizePane",
        ClientMessage::ScrollPane { .. } => "ScrollPane",
        ClientMessage::ReadPane { .. } => "ReadPane",
        ClientMessage::ZoomPane => "ZoomPane",
        ClientMessage::AgentState { .. } => "AgentState",
        ClientMessage::SetWorkspaceColor { .. } => "SetWorkspaceColor",
        ClientMessage::NewWorktreeWorkspace { .. } => "NewWorktreeWorkspace",
        ClientMessage::OpenWorktreeWorkspace { .. } => "OpenWorktreeWorkspace",
        ClientMessage::RemoveWorktreeWorkspace { .. } => "RemoveWorktreeWorkspace",
        ClientMessage::ReloadManifests => "ReloadManifests",
    }
}

pub fn server_message_name(message: &ServerMessage) -> &'static str {
    match message {
        ServerMessage::Clipboard { .. } => "Clipboard",
        ServerMessage::ImagePasted { .. } => "ImagePasted",
        ServerMessage::Welcome { .. } => "Welcome",
        ServerMessage::Layout(_) => "Layout",
        ServerMessage::Notification(_) => "Notification",
        ServerMessage::PaneText { .. } => "PaneText",
        ServerMessage::Pane(_) => "Pane",
        ServerMessage::Image { .. } => "Image",
        ServerMessage::Version { .. } => "Version",
        ServerMessage::Event(_) => "Event",
        ServerMessage::Session(_) => "Session",
        ServerMessage::Schema { .. } => "Schema",
        ServerMessage::Manifests(_) => "Manifests",
        ServerMessage::Error { .. } => "Error",
        ServerMessage::Upgrading => "Upgrading",
        ServerMessage::Shutdown => "Shutdown",
    }
}

pub fn schema_message() -> ServerMessage {
    ServerMessage::Schema {
        version: SCHEMA_VERSION,
        client_messages: CLIENT_MESSAGE_NAMES.iter().map(|s| s.to_string()).collect(),
        server_messages: SERVER_MESSAGE_NAMES.iter().map(|s| s.to_string()).collect(),
    }
}

pub fn encode<T: Serialize>(message: &T) -> Result<Vec<u8>> {
    let mut encoded = serde_json::to_vec(message)?;
    encoded.push(b'\n');
    Ok(encoded)
}

pub fn decode<T: DeserializeOwned>(line: &[u8]) -> Result<T> {
    Ok(serde_json::from_slice(line)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_round_trip_as_newline_delimited_json() {
        let message = ServerMessage::Layout(LayoutSnapshot {
            active_workspace: WorkspaceId(1),
            active_tab: TabId(2),
            workspaces: vec![WorkspaceInfo {
                id: WorkspaceId(1),
                name: "main".into(),
                active: true,
                state: AgentStateKind::Idle,
                root: Some(PathBuf::from("/tmp/repo")),
                color: None,
                branch: Some("main".into()),
                parent: None,
                tabs: vec![SidebarTabInfo {
                    id: TabId(2),
                    name: "shell".into(),
                    state: AgentStateKind::Idle,
                    agents: vec![AgentInfo {
                        pane: PaneId(3),
                        name: "zsh".into(),
                        state: AgentStateKind::Idle,
                        state_age_secs: 12,
                        detected: true,
                    }],
                }],
            }],
            tabs: vec![TabInfo {
                id: TabId(2),
                name: "shell".into(),
                active: true,
                state: AgentStateKind::Idle,
            }],
            tree: LayoutTree::Leaf { pane: PaneId(3) },
            panes: vec![PaneSnapshot {
                id: PaneId(3),
                title: "zsh".into(),
                focused: true,
                scroll_offset: 0,
                screen: Screen {
                    contents: "hi".into(),
                    cursor_row: 0,
                    cursor_col: 2,
                    cursor_visible: true,
                    rows: vec![vec![Run {
                        text: "hi".into(),
                        fg: CellColor::Indexed(2),
                        bg: CellColor::Rgb(1, 2, 3),
                        attrs: ATTR_BOLD | ATTR_UNDERLINE,
                    }]],
                    bracketed_paste: true,
                    mouse_reporting: false,
                    graphics: Vec::new(),
                    links: Vec::new(),
                    keyboard: KeyboardModes::default(),
                },
                agent: None,
                agent_generation: 0,
                activity_revision: 0,
                state: AgentStateKind::Idle,
                state_reason: "no agent process".into(),
                state_age_secs: 12,
                cwd: Some(PathBuf::from("/tmp/repo")),
            }],
            zoomed: false,
            restored: false,
        });

        let encoded = encode(&message).expect("message encodes");
        assert_eq!(encoded.last(), Some(&b'\n'));
        assert_eq!(
            decode::<ServerMessage>(&encoded).expect("message decodes"),
            message
        );
    }

    #[test]
    fn old_hello_without_version_decodes_as_zero() {
        let hello: ClientMessage =
            decode(br#"{"Hello":{"cols":80,"rows":24}}"#).expect("legacy hello decodes");
        assert_eq!(
            hello,
            ClientMessage::Hello {
                cols: 80,
                rows: 24,
                version: 0,
                cell_pixels: None,
            }
        );
    }

    #[test]
    fn cell_pixels_round_trip_and_default_to_absent() {
        let resize: ClientMessage =
            decode(br#"{"Resize":{"cols":80,"rows":24}}"#).expect("legacy resize decodes");
        assert_eq!(
            resize,
            ClientMessage::Resize {
                cols: 80,
                rows: 24,
                cell_pixels: None,
            }
        );
        assert_eq!(
            encode(&resize).unwrap(),
            b"{\"Resize\":{\"cols\":80,\"rows\":24}}\n"
        );
        let sized = ClientMessage::Resize {
            cols: 80,
            rows: 24,
            cell_pixels: Some(CellPixels {
                width: 10,
                height: 20,
            }),
        };
        assert_eq!(
            decode::<ClientMessage>(&encode(&sized).unwrap()).unwrap(),
            sized
        );
    }

    #[test]
    fn cell_pixels_come_from_a_reported_window_size_only() {
        assert_eq!(
            CellPixels::from_window(80, 24, 800, 480),
            Some(CellPixels {
                width: 10,
                height: 20,
            })
        );
        assert_eq!(CellPixels::from_window(80, 24, 0, 0), None);
        assert_eq!(CellPixels::from_window(0, 0, 800, 480), None);
    }

    #[test]
    fn version_query_and_reply_round_trip() {
        let query = ClientMessage::Query(QueryKind::Version);
        assert_eq!(
            decode::<ClientMessage>(&encode(&query).unwrap()).unwrap(),
            query
        );
        let reply = ServerMessage::Version {
            version: PROTOCOL_VERSION,
        };
        assert_eq!(
            decode::<ServerMessage>(&encode(&reply).unwrap()).unwrap(),
            reply
        );
    }

    fn every_client_message() -> Vec<ClientMessage> {
        let pane = PaneId(1);
        let tab = TabId(2);
        let workspace = WorkspaceId(3);
        vec![
            ClientMessage::Query(QueryKind::Layout),
            ClientMessage::Subscribe,
            ClientMessage::ApplyLayout(SessionFile {
                version: SESSION_FILE_VERSION,
                name: "demo".into(),
                active_workspace: 3,
                workspaces: Vec::new(),
            }),
            ClientMessage::Hello {
                cols: 80,
                rows: 24,
                version: PROTOCOL_VERSION,
                cell_pixels: None,
            },
            ClientMessage::Input { bytes: vec![1] },
            ClientMessage::Resize {
                cols: 80,
                rows: 24,
                cell_pixels: None,
            },
            ClientMessage::SetCompactView { enabled: true },
            ClientMessage::SetTerminalColors {
                colors: Some(TerminalColors {
                    foreground: [1, 2, 3],
                    background: [4, 5, 6],
                    cursor: [7, 8, 9],
                    palette: [[7, 8, 9]; 16],
                }),
            },
            ClientMessage::SplitRight,
            ClientMessage::SplitDown,
            ClientMessage::ClosePaneId { id: PaneId(1) },
            ClientMessage::ZoomPaneId { id: PaneId(1) },
            ClientMessage::SwapPaneId {
                id: PaneId(1),
                direction: Direction::Right,
            },
            ClientMessage::ResizePaneId {
                id: PaneId(1),
                direction: Direction::Right,
                cells: 5,
            },
            ClientMessage::ClosePane,
            ClientMessage::CloseTab { id: tab },
            ClientMessage::CloseWorkspace { id: workspace },
            ClientMessage::FocusPane {
                direction: Direction::Up,
            },
            ClientMessage::FocusPaneId { id: pane },
            ClientMessage::SendToPane {
                id: pane,
                bytes: vec![1],
            },
            ClientMessage::PasteImage {
                pane,
                data: "test".into(),
            },
            ClientMessage::PromptAgent {
                pane,
                expected_agent: "Codex".into(),
                expected_generation: 1,
                bytes: vec![1],
            },
            ClientMessage::RenamePaneId {
                id: pane,
                name: "a".into(),
            },
            ClientMessage::KillSession,
            ClientMessage::Upgrade { binary: None },
            ClientMessage::RenameSession { name: "a".into() },
            ClientMessage::NewTab,
            ClientMessage::NextTab,
            ClientMessage::PrevTab,
            ClientMessage::SelectTab { id: tab },
            ClientMessage::SelectTabIndex { index: 1 },
            ClientMessage::MoveTab { delta: 1 },
            ClientMessage::MovePaneToTab { pane, tab },
            ClientMessage::SwapPane {
                direction: Direction::Left,
            },
            ClientMessage::BreakPane,
            ClientMessage::EqualizeLayout,
            ClientMessage::FocusPaneCycle { forward: true },
            ClientMessage::SelectWorkspaceDelta { delta: 1 },
            ClientMessage::RenameTabId {
                id: tab,
                name: "a".into(),
            },
            ClientMessage::RenameWorkspaceId {
                id: workspace,
                name: "a".into(),
            },
            ClientMessage::OpenDirectory {
                path: "/tmp/project".into(),
            },
            ClientMessage::NewWorkspace {
                name: "a".into(),
                root: None,
                env: HashMap::new(),
            },
            ClientMessage::NewPane {
                workspace: None,
                tab: None,
                split: None,
                command: None,
                name: None,
                context: None,
            },
            ClientMessage::SelectWorkspace { id: workspace },
            ClientMessage::RenamePane { name: "a".into() },
            ClientMessage::RenameTab { name: "a".into() },
            ClientMessage::RenameWorkspace { name: "a".into() },
            ClientMessage::ResizePane {
                direction: Direction::Up,
                cells: 1,
            },
            ClientMessage::ScrollPane { id: pane, delta: 1 },
            ClientMessage::ReadPane {
                id: pane,
                scrollback: true,
                lines: Some(5),
            },
            ClientMessage::ZoomPane,
            ClientMessage::AgentState {
                pane,
                state: AgentStateKind::Idle,
                source: "test".into(),
                native_session: None,
            },
            ClientMessage::SetWorkspaceColor {
                id: workspace,
                color: Some("#e7a33b".into()),
            },
            ClientMessage::NewWorktreeWorkspace {
                repo_root: PathBuf::from("/tmp/repo"),
                branch: "feat-a".into(),
                from: Some("main".into()),
                path: None,
            },
            ClientMessage::OpenWorktreeWorkspace {
                repo_root: PathBuf::from("/tmp/repo"),
                path: PathBuf::from("/tmp/repo-worktree"),
            },
            ClientMessage::RemoveWorktreeWorkspace {
                id: workspace,
                keep: false,
            },
            ClientMessage::ReloadManifests,
        ]
    }

    fn every_server_message() -> Vec<ServerMessage> {
        let notification = Notification {
            pane: PaneId(1),
            workspace: WorkspaceId(3),
            tab: TabId(2),
            agent: "codex".into(),
            state: AgentStateKind::Blocked,
            seq: 1,
        };
        vec![
            ServerMessage::Clipboard {
                pane: PaneId(1),
                text: "copied".into(),
            },
            ServerMessage::ImagePasted {
                pane: PaneId(1),
                path: "/tmp/image.png".into(),
            },
            ServerMessage::Welcome {
                session: "demo".into(),
                version: PROTOCOL_VERSION,
            },
            ServerMessage::Version {
                version: PROTOCOL_VERSION,
            },
            ServerMessage::Layout(LayoutSnapshot {
                active_workspace: WorkspaceId(3),
                active_tab: TabId(2),
                workspaces: Vec::new(),
                tabs: Vec::new(),
                tree: LayoutTree::Leaf { pane: PaneId(1) },
                panes: Vec::new(),
                zoomed: false,
                restored: false,
            }),
            ServerMessage::Notification(notification.clone()),
            ServerMessage::PaneText {
                id: PaneId(1),
                text: "hi".into(),
                scrollback_lines: 1,
            },
            ServerMessage::Pane(PaneSnapshot {
                id: PaneId(1),
                title: "zsh".into(),
                focused: true,
                scroll_offset: 0,
                screen: Screen::default(),
                agent: None,
                agent_generation: 0,
                activity_revision: 0,
                state: AgentStateKind::Idle,
                state_reason: "no agent process".into(),
                state_age_secs: 0,
                cwd: None,
            }),
            ServerMessage::Image {
                pane: PaneId(1),
                image: ImageData {
                    id: 7,
                    revision: 1,
                    format: 24,
                    width: 1,
                    height: 1,
                    data: "AAAA".into(),
                },
            },
            ServerMessage::Event(Event::Notification(notification)),
            ServerMessage::Session(SessionFile {
                version: SESSION_FILE_VERSION,
                name: "demo".into(),
                active_workspace: 3,
                workspaces: Vec::new(),
            }),
            schema_message(),
            ServerMessage::Manifests(vec![ManifestInfo {
                name: "codex".into(),
                display: "Codex".into(),
                process: vec!["codex".into()],
                title: vec!["Codex".into()],
                rules: 2,
                source: "builtin".into(),
            }]),
            ServerMessage::Error {
                message: "boom".into(),
            },
            ServerMessage::Upgrading,
            ServerMessage::Shutdown,
        ]
    }

    #[test]
    fn schema_lists_every_message_exactly_once() {
        let client = every_client_message();
        assert_eq!(client.len(), CLIENT_MESSAGE_NAMES.len());
        for message in &client {
            let name = client_message_name(message);
            assert!(
                CLIENT_MESSAGE_NAMES.contains(&name),
                "{name} missing from CLIENT_MESSAGE_NAMES"
            );
        }
        let server = every_server_message();
        assert_eq!(server.len(), SERVER_MESSAGE_NAMES.len());
        for message in &server {
            let name = server_message_name(message);
            assert!(
                SERVER_MESSAGE_NAMES.contains(&name),
                "{name} missing from SERVER_MESSAGE_NAMES"
            );
        }
    }

    #[test]
    fn every_message_round_trips_through_json() {
        for message in every_client_message() {
            let encoded = encode(&message).expect("encode");
            assert_eq!(decode::<ClientMessage>(&encoded).expect("decode"), message);
        }
        for message in every_server_message() {
            let encoded = encode(&message).expect("encode");
            assert_eq!(decode::<ServerMessage>(&encoded).expect("decode"), message);
        }
    }
    fn sample_session_file() -> SessionFile {
        SessionFile {
            version: SESSION_FILE_VERSION,
            name: "demo".into(),
            active_workspace: 1,
            workspaces: vec![WorkspaceFile {
                id: 1,
                name: "one".into(),
                root: None,
                color: None,
                env: HashMap::new(),
                active_tab: 2,
                tabs: vec![TabFile {
                    id: 2,
                    name: "agents".into(),
                    zoomed: false,
                    focused: 3,
                    tree: LayoutTree::Split {
                        axis: SplitAxis::Horizontal,
                        ratio: 0.5,
                        first: Box::new(LayoutTree::Leaf { pane: PaneId(3) }),
                        second: Box::new(LayoutTree::Leaf { pane: PaneId(4) }),
                    },
                    panes: vec![
                        PaneFile {
                            id: 3,
                            title: "codex".into(),
                            cwd: None,
                            command: None,
                            native_session: None,
                        },
                        PaneFile {
                            id: 4,
                            title: "shell".into(),
                            cwd: None,
                            command: None,
                            native_session: None,
                        },
                    ],
                }],
            }],
        }
    }

    #[test]
    fn validate_rejects_duplicate_ids_anywhere_in_the_file() {
        sample_session_file().validate().expect("sample is valid");

        let mut file = sample_session_file();
        let mut second = file.workspaces[0].clone();
        second.tabs[0].id = 20;
        second.tabs[0].panes[0].id = 30;
        second.tabs[0].panes[1].id = 40;
        second.tabs[0].focused = 30;
        second.tabs[0].tree = LayoutTree::Split {
            axis: SplitAxis::Horizontal,
            ratio: 0.5,
            first: Box::new(LayoutTree::Leaf { pane: PaneId(30) }),
            second: Box::new(LayoutTree::Leaf { pane: PaneId(40) }),
        };
        file.workspaces.push(second);
        assert!(file.validate().is_err(), "duplicate workspace id accepted");

        let mut file = sample_session_file();
        let mut second = file.workspaces[0].clone();
        second.id = 10;
        second.tabs[0].id = 20;
        file.workspaces.push(second);
        let error = file.validate().expect_err("duplicate pane id accepted");
        assert!(error.to_string().contains("duplicate pane id"), "{error}");
    }

    #[test]
    fn old_pane_file_without_native_session_decodes() {
        let value = serde_json::json!({
            "id": 7,
            "title": "codex",
            "cwd": "/tmp",
            "command": ["codex"]
        });
        let pane: PaneFile = serde_json::from_value(value).expect("old pane decodes");
        assert_eq!(pane.id, 7);
        assert!(pane.native_session.is_none());
    }

    #[test]
    fn standard_xterm_palette_uses_stable_cube_and_gray_endpoints() {
        assert_eq!(standard_xterm_rgb(16), Some([0, 0, 0]));
        assert_eq!(standard_xterm_rgb(21), Some([0, 0, 255]));
        assert_eq!(standard_xterm_rgb(231), Some([255, 255, 255]));
        assert_eq!(standard_xterm_rgb(232), Some([8, 8, 8]));
        assert_eq!(standard_xterm_rgb(255), Some([238, 238, 238]));
        assert_eq!(standard_xterm_rgb(15), None);
    }

    #[test]
    fn validate_rejects_panes_outside_the_tree() {
        let mut file = sample_session_file();
        file.workspaces[0].tabs[0].tree = LayoutTree::Leaf { pane: PaneId(3) };
        let error = file.validate().expect_err("orphan pane accepted");
        assert!(error.to_string().contains("outside its tree"), "{error}");
    }

    #[test]
    fn proto_errors_are_typed_by_origin() {
        let mut file = sample_session_file();
        file.version = SESSION_FILE_VERSION + 1;
        assert!(matches!(file.validate(), Err(ProtoError::Session(_))));

        let manifest = |version: u32, minimum: Option<&str>| -> PluginManifest {
            serde_json::from_value(serde_json::json!({
                "manifest_version": version,
                "id": "fixture",
                "name": "Fixture",
                "version": "0.1.0",
                "min_kodade_version": minimum,
            }))
            .expect("manifest decodes")
        };
        assert!(matches!(
            validate_plugin_manifest(&manifest(2, None), "0.3.0"),
            Err(ProtoError::Manifest(_))
        ));
        assert!(matches!(
            validate_plugin_manifest(&manifest(1, Some("not.a.version")), "0.3.0"),
            Err(ProtoError::Version(_))
        ));

        let error = decode::<ServerMessage>(b"not json").expect_err("garbage decoded");
        assert!(matches!(error, ProtoError::Json(_)));
        assert!(std::error::Error::source(&error).is_some());
    }
}
