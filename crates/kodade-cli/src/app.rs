use anyhow::{anyhow, Result};
use crossterm::{
    event::{
        self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
        MouseEventKind,
    },
    execute,
};
use kodade_cli_proto::{
    AgentStateKind, CellPixels, ClientMessage, Direction, KeyboardModes, LayoutSnapshot,
    Notification, PaneId, Screen, ServerMessage, SidebarTabInfo, SplitAxis, WorkspaceId,
    WorkspaceInfo,
};
use ratatui::{backend::CrosstermBackend, layout::Rect, style::Color, Frame, Terminal};
#[cfg(test)]
use ratatui::{TerminalOptions, Viewport};
use std::{
    collections::HashMap,
    collections::{BTreeMap, HashSet},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

use crate::{
    attention, config,
    endpoints::{EndpointId, Manager, Router},
    help, input, mode, notify,
    overlay::{self, Overlay, OverlayEvent, OverlayRow, OverlayTarget},
    palette, paste,
    picker::{self, PickTarget},
    render,
    render::SidebarMode,
    selection::{self, Selection, SelectionMode},
    settings, state,
};

enum CenterOverlay {
    Palette(palette::Palette),
    Attention(attention::Attention),
    Welcome(Overlay),
}

impl CenterOverlay {
    fn overlay(&self) -> &Overlay {
        match self {
            Self::Palette(palette) => &palette.overlay,
            Self::Attention(attention) => &attention.overlay,
            Self::Welcome(overlay) => overlay,
        }
    }
}

const MULTI_CLICK: Duration = Duration::from_millis(400);

const WORKSPACE_COLORS: [&str; 8] = [
    "#e7a33b", "#d95b5b", "#a8c87f", "#7aa2f7", "#bb9af7", "#7dcfff", "#e0af68", "#9ece6a",
];

const NOTE_TTL: Duration = Duration::from_secs(5);
const TOAST_TTL: Duration = Duration::from_secs(6);

type Term = Terminal<CrosstermBackend<std::io::Stdout>>;

pub enum Update {
    Clipboard { pane: PaneId, text: String },
    RequestError(String),
    Layout(LayoutSnapshot),
    Session(String),
    Notification(Notification),
    SessionRenamed { name: String, socket: PathBuf },
    EndpointFailed { reason: String },
    EndpointConnected { session: String, socket: PathBuf },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Detach,
}

struct Confirm {
    message: String,
    on_yes: ClientMessage,
}

struct Note {
    text: String,
    expiry: Instant,
    color: Color,
}

struct DragState {
    direction: Direction,
    vertical: bool,
    last: u16,
}

#[derive(Clone)]
struct ForwardedKey {
    endpoint: EndpointId,
    pane: PaneId,
    keyboard: KeyboardModes,
}

pub struct App {
    graphics: crate::graphics::Renderer,
    image_clipboard: crate::image_paste::Clipboard,
    layout: Option<LayoutSnapshot>,
    endpoint_layouts: BTreeMap<EndpointId, LayoutSnapshot>,
    endpoint_labels: BTreeMap<EndpointId, String>,
    endpoints: Manager,
    selected_endpoint: EndpointId,
    view_needs_resize: bool,
    endpoint_contexts: BTreeMap<EndpointId, (String, PathBuf)>,
    machine_profiles: Vec<crate::machines::MachineProfile>,
    local_session: String,
    catalog_checked: Instant,
    prefix: bool,
    forwarded_keys: HashMap<(KeyCode, KeyModifiers), ForwardedKey>,
    rename: bool,
    new_workspace: bool,
    worktree_new: bool,
    worktree_confirm: Option<(WorkspaceId, String)>,
    name: String,
    rename_target: Option<mode::MenuTarget>,
    drag: Option<DragState>,
    sidebar_mode: SidebarMode,
    collapsed: HashSet<WorkspaceId>,
    collapsed_by_endpoint: BTreeMap<EndpointId, HashSet<WorkspaceId>>,
    ui_state: state::State,
    onboarding_decided: bool,
    seeded_ids: HashSet<WorkspaceId>,
    auto_hidden: bool,
    navigate: Option<usize>,
    copy: Option<mode::CopyMode>,
    menu: Option<mode::Menu>,
    confirm: Option<Confirm>,
    resize: bool,
    focused_pane: Option<PaneId>,
    last_pane: Option<PaneId>,
    settings: Option<Overlay>,
    picker: Option<picker::Picker>,
    help: Option<help::HelpOverlay>,
    center: Option<CenterOverlay>,
    help_seen: bool,
    note: Option<Note>,
    paste_buffer: String,
    notifier: notify::Notifier,
    endpoint_notifiers: BTreeMap<EndpointId, notify::Notifier>,
    pending_notifications: BTreeMap<EndpointId, Vec<Notification>>,
    session_name: String,
    socket: PathBuf,
    flash_until: Option<Instant>,
    sidebar_hidden_at: Option<Instant>,
    last_title: String,
    selection: Option<Selection>,
    selecting: bool,
    selected_text: Option<(EndpointId, PaneId, String)>,
    last_click: Option<(Instant, u16, u16, u8)>,
    mouse_capture: bool,
    config: config::Config,
    theme: config::Theme,
    plugin_results: mpsc::UnboundedReceiver<String>,
    clipboard: crate::clipboard::Clipboard,
    plugin_result_tx: mpsc::UnboundedSender<String>,
    remote_endpoint: bool,
    primary_remote: bool,
}

const FLASH: Duration = Duration::from_secs(1);
const SIDEBAR_HINT: Duration = Duration::from_secs(3);

pub(crate) fn terminal_cell_pixels() -> Option<CellPixels> {
    let size = crossterm::terminal::window_size().ok()?;
    CellPixels::from_window(size.columns, size.rows, size.width, size.height)
}

fn welcome_overlay() -> Overlay {
    Overlay::new(
        "welcome to Ködade · any key opens command center · ? for help",
        vec![
            OverlayRow::new(
                " start an agent",
                "Codex · Claude · Gemini · OpenCode · Pi",
                OverlayTarget::None,
            ),
            OverlayRow::new(
                " organize work",
                "split panes · tabs · workspaces",
                OverlayTarget::None,
            ),
            OverlayRow::new(
                " stay in flow",
                "blocked work appears in prefix A",
                OverlayTarget::None,
            ),
        ],
    )
}

fn should_offer_onboarding(layout: &LayoutSnapshot) -> bool {
    !layout.restored
        && layout.workspaces.len() == 1
        && layout.tabs.len() == 1
        && layout.panes.len() == 1
        && layout.panes[0].agent.is_none()
}

impl App {
    pub fn new(config: &config::Config, session: &str, socket: PathBuf) -> Self {
        let jump_hint = config
            .chords_for(config::Action::NotificationJump)
            .into_iter()
            .next()
            .unwrap_or_else(|| "N".to_string());
        let ui_state = state::State::load();
        let onboarding_decided = ui_state.onboarding_seen;
        let (plugin_result_tx, plugin_results) = mpsc::unbounded_channel();
        Self {
            layout: None,
            endpoint_layouts: BTreeMap::new(),
            endpoint_labels: BTreeMap::from([(EndpointId::Local, "Local".into())]),
            endpoints: Manager::new(&[], Instant::now()),
            selected_endpoint: EndpointId::Local,
            endpoint_contexts: BTreeMap::from([(
                EndpointId::Local,
                (session.to_string(), socket.clone()),
            )]),
            machine_profiles: Vec::new(),
            local_session: session.to_string(),
            catalog_checked: Instant::now(),
            view_needs_resize: false,
            graphics: crate::graphics::Renderer::default(),
            image_clipboard: crate::image_paste::Clipboard::default(),
            prefix: false,
            forwarded_keys: HashMap::new(),
            rename: false,
            new_workspace: false,
            worktree_new: false,
            worktree_confirm: None,
            name: String::new(),
            rename_target: None,
            drag: None,
            sidebar_mode: if config.sidebar {
                SidebarMode::Full
            } else {
                config_collapsed_mode(config)
            },
            collapsed: HashSet::new(),
            collapsed_by_endpoint: BTreeMap::from([(EndpointId::Local, HashSet::new())]),
            ui_state,
            onboarding_decided,
            seeded_ids: HashSet::new(),
            auto_hidden: false,
            navigate: None,
            copy: None,
            menu: None,
            confirm: None,
            resize: false,
            focused_pane: None,
            last_pane: None,
            settings: None,
            picker: None,
            help: None,
            center: None,
            help_seen: help::state_seen(),
            note: None,
            paste_buffer: String::new(),
            notifier: notify::Notifier::new(config, jump_hint),
            endpoint_notifiers: BTreeMap::new(),
            pending_notifications: BTreeMap::new(),
            session_name: session.to_string(),
            socket,
            flash_until: None,
            sidebar_hidden_at: None,
            last_title: String::new(),
            selection: None,
            selecting: false,
            selected_text: None,
            last_click: None,
            mouse_capture: config.mouse,
            theme: config.resolve_theme(),
            config: config.clone(),
            plugin_results,
            clipboard: crate::clipboard::Clipboard::default(),
            plugin_result_tx,
            remote_endpoint: false,
            primary_remote: false,
        }
    }

    pub fn set_remote_endpoint(&mut self, remote: bool) {
        self.remote_endpoint = remote;
        self.primary_remote = remote;
    }

    pub fn configure_machines(&mut self, machines: &[crate::machines::MachineProfile]) {
        self.machine_profiles = machines.to_vec();
        self.endpoint_labels.extend(machines.iter().map(|machine| {
            (
                EndpointId::Machine(machine.id.clone()),
                machine.label.clone(),
            )
        }));
        self.endpoints = Manager::new(machines, Instant::now());
    }

    async fn sync_machine_catalog(
        &mut self,
        router: &mut Router,
        updates: &mpsc::Sender<crate::endpoints::UpdatePacket>,
        term: &Term,
    ) {
        if self.primary_remote || self.catalog_checked.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.catalog_checked = Instant::now();
        let Ok(catalog) = crate::machines::load() else {
            return;
        };
        if catalog.machines == self.machine_profiles {
            return;
        }
        let prior = std::mem::replace(&mut self.machine_profiles, catalog.machines);
        let mut selection_restarted = false;
        for profile in &prior {
            let id = EndpointId::Machine(profile.id.clone());
            if !self
                .machine_profiles
                .iter()
                .any(|next| next.id == profile.id && next.enabled)
            {
                selection_restarted |= id == self.selected_endpoint;
                router.unregister(&id);
                self.endpoint_layouts.remove(&id);
                self.endpoint_contexts.remove(&id);
            }
        }
        for profile in self
            .machine_profiles
            .iter()
            .filter(|profile| profile.enabled)
        {
            let id = EndpointId::Machine(profile.id.clone());
            if prior.iter().any(|old| old == profile) {
                continue;
            }
            selection_restarted |= id == self.selected_endpoint;
            router.unregister(&id);
            self.endpoint_layouts.remove(&id);
            self.endpoint_contexts.remove(&id);
            let (sender, receiver) = mpsc::channel(64);
            router.register(id.clone(), sender);
            let Ok(size) = term.size() else { continue };
            crate::endpoints::spawn_machine(
                profile.clone(),
                self.local_session.clone(),
                self.pane_cols(size.width),
                size.height,
                self.theme_colors(),
                router.updates(id.clone(), updates.clone()),
                receiver,
            );
        }
        self.endpoints
            .reconcile(&self.machine_profiles, Instant::now());
        if !router.ids().contains(&self.selected_endpoint) {
            self.select_endpoint(EndpointId::Local, router);
        } else if selection_restarted {
            self.select_endpoint(self.selected_endpoint.clone(), router);
        }
    }

    fn select_next_endpoint(&mut self, router: &mut Router) {
        let ids = router.ids();
        let Some(index) = ids.iter().position(|id| id == router.selected()) else {
            return;
        };
        let next = ids[(index + 1) % ids.len()].clone();
        self.select_endpoint(next, router);
    }

    fn select_endpoint(&mut self, next: EndpointId, router: &mut Router) {
        let previous = self.selected_endpoint.clone();
        self.collapsed_by_endpoint
            .insert(previous.clone(), self.collapsed.clone());
        let replacement_notifier = self.new_notifier();
        self.endpoint_notifiers.insert(
            previous,
            std::mem::replace(&mut self.notifier, replacement_notifier),
        );
        router.select(next.clone());
        self.selected_endpoint = next.clone();
        self.view_needs_resize = true;
        self.remote_endpoint = self.primary_remote || next != EndpointId::Local;
        self.notifier = self
            .endpoint_notifiers
            .remove(&next)
            .unwrap_or_else(|| self.new_notifier());
        self.copy = None;
        self.confirm = None;
        self.menu = None;
        self.picker = None;
        self.center = None;
        self.rename = false;
        self.rename_target = None;
        self.new_workspace = false;
        self.worktree_new = false;
        self.worktree_confirm = None;
        self.navigate = None;
        self.clear_selection();
        self.focused_pane = None;
        self.last_pane = None;
        self.collapsed = self
            .collapsed_by_endpoint
            .get(&next)
            .cloned()
            .unwrap_or_default();
        self.seeded_ids.clear();
        if let Some((session, socket)) = self.endpoint_contexts.get(&next).cloned() {
            self.session_name = session;
            self.socket = socket;
        } else {
            self.socket = PathBuf::new();
        }
        if let Some(layout) = self.endpoint_layouts.get(&next).cloned() {
            self.handle_layout(layout);
        } else {
            self.layout = None;
        }
        let pending = self.replay_pending_notifications();
        let label = self
            .endpoints
            .endpoint(&next)
            .map(|endpoint| endpoint.label.clone())
            .or_else(|| self.endpoint_labels.get(&next).cloned())
            .unwrap_or_else(|| "endpoint".into());
        self.set_note(format!("machine: {label}"));
        if !pending.is_empty() {
            self.set_note(format!(
                "machine: {label} · {} pending notification(s)",
                pending.len()
            ));
        }
    }

    fn machine_rows(&self) -> Vec<(EndpointId, String, String, bool)> {
        self.endpoints
            .sidebar_machines()
            .into_iter()
            .filter(|machine| machine.status != "disabled")
            .map(|machine| {
                (
                    machine.id.clone(),
                    machine.label,
                    machine.status,
                    machine.id == self.selected_endpoint,
                )
            })
            .collect()
    }

    fn endpoint_layout_rows(&self) -> Vec<(EndpointId, String, String, LayoutSnapshot)> {
        self.endpoint_layouts
            .iter()
            .map(|(id, layout)| {
                let endpoint = self.endpoints.endpoint(id);
                (
                    id.clone(),
                    endpoint
                        .map(|item| item.label.clone())
                        .unwrap_or_else(|| "endpoint".into()),
                    endpoint.map(|item| item.status.label()).unwrap_or_default(),
                    layout.clone(),
                )
            })
            .collect()
    }

    fn new_notifier(&self) -> notify::Notifier {
        let jump_hint = self
            .config
            .chords_for(config::Action::NotificationJump)
            .into_iter()
            .next()
            .unwrap_or_else(|| "N".into());
        notify::Notifier::new(&self.config, jump_hint)
    }

    fn replay_pending_notifications(&mut self) -> Vec<Notification> {
        if self.layout.is_none() {
            return Vec::new();
        }
        let pending = self
            .pending_notifications
            .remove(&self.selected_endpoint)
            .unwrap_or_default();
        for notification in &pending {
            self.notifier.record_unseen(notification);
        }
        if let Some(layout) = &self.layout {
            self.notifier.reconcile(layout);
        }
        pending
    }

    fn collapse_state_key(&self) -> String {
        match &self.selected_endpoint {
            EndpointId::Local => self.session_name.clone(),
            EndpointId::Machine(id) => format!("{}::machine:{id}", self.session_name),
        }
    }

    fn set_note(&mut self, text: impl Into<String>) {
        let color = self.theme.done;
        self.set_note_full(text, NOTE_TTL, color);
    }

    fn report_state_write(&mut self, result: std::io::Result<()>) {
        if let Err(error) = result {
            let color = self.theme.blocked;
            self.set_note_full(
                format!(" could not save UI state: {error}"),
                NOTE_TTL,
                color,
            );
        }
    }

    fn set_note_full(&mut self, text: impl Into<String>, ttl: Duration, color: Color) {
        self.note = Some(Note {
            text: text.into(),
            expiry: Instant::now() + ttl,
            color,
        });
    }

    fn note(&self) -> Option<(&str, Color)> {
        self.note
            .as_ref()
            .filter(|note| note.expiry > Instant::now())
            .map(|note| (note.text.as_str(), note.color))
    }

    fn sidebar_width(&self) -> u16 {
        render::sidebar_width(self.sidebar_mode, &self.config)
    }

    pub fn apply_auto_hide(&mut self, cols: u16) {
        if self.compact_enabled(cols) {
            self.sidebar_mode = SidebarMode::Hidden;
            self.auto_hidden = true;
            self.sidebar_hidden_at = Some(Instant::now());
            return;
        }
        let below = cols < self.config.sidebar_auto_hide_below;
        if below && self.sidebar_mode == SidebarMode::Full {
            self.sidebar_mode = config_collapsed_mode(&self.config);
            self.auto_hidden = true;
            if self.sidebar_mode == SidebarMode::Hidden {
                self.sidebar_hidden_at = Some(Instant::now());
            }
        } else if !below && self.auto_hidden {
            self.sidebar_mode = SidebarMode::Full;
            self.auto_hidden = false;
        }
    }

    pub fn theme_colors(&self) -> Option<kodade_cli_proto::TerminalColors> {
        std::env::var_os("NO_COLOR")
            .filter(|value| !value.is_empty())
            .is_none()
            .then(|| self.theme.terminal_colors())
    }

    pub fn pane_cols(&self, cols: u16) -> u16 {
        pane_cols(cols, self.sidebar_width())
    }

    pub fn compact_enabled(&self, cols: u16) -> bool {
        match self.config.compact_view {
            config::CompactViewMode::Auto => cols < config::COMPACT_VIEW_AUTO_BELOW,
            config::CompactViewMode::On => true,
            config::CompactViewMode::Off => false,
        }
    }

    pub fn handle_layout(&mut self, layout: LayoutSnapshot) {
        if self.layout.is_none() && !self.onboarding_decided {
            let offer_onboarding = should_offer_onboarding(&layout);
            self.onboarding_decided = true;
            if offer_onboarding && self.center.is_none() {
                self.center = Some(CenterOverlay::Welcome(welcome_overlay()));
            } else {
                self.dismiss_onboarding();
            }
        }
        if let Some(selection) = &self.selection {
            let pane = layout.panes.iter().find(|pane| pane.id == selection.pane);
            let changed = self
                .pane_screen(selection.pane)
                .zip(pane)
                .is_some_and(|(old, new)| old.contents != new.screen.contents);
            if pane.is_none() || (changed && self.config.clear_on_output) {
                self.clear_selection();
            }
        }
        let focused = layout.panes.iter().find(|pane| pane.focused).map(|p| p.id);
        if focused != self.focused_pane {
            if let Some(previous) = self.focused_pane {
                self.last_pane = Some(previous);
            }
            self.focused_pane = focused;
            self.clear_selection();
        }
        self.layout = Some(layout);
        self.seed_collapsed();
        if let Some(layout) = &self.layout {
            self.notifier.reconcile(layout);
        }
        if matches!(self.center, Some(CenterOverlay::Attention(_))) {
            if let Some(layout) = &self.layout {
                if let Some(CenterOverlay::Attention(attention)) = &mut self.center {
                    attention.refresh(self.notifier.unread(), layout);
                }
            }
        }
    }

    fn seed_collapsed(&mut self) {
        let Some(layout) = &self.layout else { return };
        let ids: HashSet<WorkspaceId> = layout.workspaces.iter().map(|w| w.id).collect();
        let names = self.ui_state.collapsed_for(&self.collapse_state_key());
        for workspace in &layout.workspaces {
            if self.seeded_ids.insert(workspace.id) && names.contains(&workspace.name) {
                self.collapsed.insert(workspace.id);
            }
        }
        self.seeded_ids.retain(|id| ids.contains(id));
        self.collapsed.retain(|id| ids.contains(id));
        self.collapsed_by_endpoint
            .insert(self.selected_endpoint.clone(), self.collapsed.clone());
    }

    fn persist_collapsed(&mut self) {
        let Some(layout) = &self.layout else { return };
        let names = layout
            .workspaces
            .iter()
            .filter(|workspace| self.collapsed.contains(&workspace.id))
            .map(|workspace| workspace.name.clone())
            .collect();
        self.ui_state = state::State::load();
        let saved = self
            .ui_state
            .set_collapsed(&self.collapse_state_key(), names);
        self.report_state_write(saved);
        self.collapsed_by_endpoint
            .insert(self.selected_endpoint.clone(), self.collapsed.clone());
    }

    pub fn handle_session(&mut self, session: String) {
        self.session_name = session;
    }

    fn handle_notification(&mut self, notification: Notification, term: &mut Term) -> Result<()> {
        let effects = {
            let Some(layout) = self.layout.as_ref() else {
                return Ok(());
            };
            self.notifier.handle(&notification, layout)
        };
        let color = note_color(&self.theme, notification.state);
        for effect in effects {
            match effect {
                notify::Effect::Toast(text) => self.set_note_full(text, TOAST_TTL, color),
                notify::Effect::Bell => {
                    execute!(term.backend_mut(), crossterm::style::Print("\x07"))?;
                }
                notify::Effect::Osc777 { title, body } => {
                    execute!(
                        term.backend_mut(),
                        crossterm::style::Print(format!("\x1b]777;notify;{title};{body}\x07")),
                        crossterm::style::Print(format!("\x1b]9;{body}\x07")),
                    )?;
                }
                notify::Effect::Sound(command) => spawn_sound(&command),
            }
        }
        Ok(())
    }

    async fn notification_jump(&mut self, writer: &mut Router) -> Result<()> {
        match self.notifier.pop_unread() {
            Some(notification) => {
                write(
                    writer,
                    &ClientMessage::FocusPaneId {
                        id: notification.pane,
                    },
                )
                .await?;
            }
            None => self.set_note(" no notifications"),
        }
        Ok(())
    }

    async fn fetch_pane_lines(&self, pane: PaneId) -> Option<Vec<String>> {
        let reply = crate::commands::request(
            &self.socket,
            ClientMessage::ReadPane {
                id: pane,
                scrollback: true,
                lines: None,
            },
        )
        .await
        .ok()?;
        match reply {
            ServerMessage::PaneText { text, .. } => {
                Some(text.split('\n').map(str::to_string).collect())
            }
            _ => None,
        }
    }

    async fn refresh_copy(&mut self) {
        let Some(cm) = &self.copy else { return };
        if cm.refreshed_at.elapsed() < Duration::from_millis(500) {
            return;
        }
        let (pane, height) = (cm.pane, cm.height);
        if let Some(lines) = self.fetch_pane_lines(pane).await {
            if let Some(cm) = &mut self.copy {
                cm.refresh(lines, height);
            }
        }
    }

    pub fn draw(&self, frame: &mut Frame) {
        let Some(layout) = &self.layout else { return };
        let prefix_hint = help::prefix_hint(&self.config);
        let attach = help::attach_hint(&self.config);
        let first_attach_hint = (!self.help_seen).then_some(attach.as_str());
        let worktree_prompt = self
            .worktree_confirm
            .as_ref()
            .map(|(_, branch)| format!("remove worktree {branch}? y/n/k(eep)"));
        let confirm = worktree_prompt
            .as_deref()
            .or_else(|| self.confirm.as_ref().map(|c| c.message.as_str()));
        let machines = self.machine_rows();
        let endpoint_layouts = self.endpoint_layout_rows();
        render::render(
            frame,
            layout,
            &render::Ui {
                compact: self.compact_enabled(frame.area().width),
                sidebar_mode: self.sidebar_mode,
                sidebar_width: self.sidebar_width(),
                collapsed: &self.collapsed,
                agents_panel: self.config.sidebar_agents_panel,
                prefix: self.prefix,
                rename: self.rename,
                new_workspace: self.new_workspace,
                worktree_new: self.worktree_new,
                name: &self.name,
                navigate: self.navigate,
                copy: self.copy.as_ref(),
                menu: self.menu.as_ref(),
                resize: self.resize,
                confirm,
                settings: self.settings.as_ref(),
                note: self.note(),
                session: &self.session_name,
                status_right: &self.config.status_right,
                flash: self.flash_active(),
                sidebar_hint: self.sidebar_hint_active(),
                selection: self.selection.as_ref(),
                prefix_hint: &prefix_hint,
                first_attach_hint,
                help: self.help.as_ref().map(|state| &state.overlay),
                picker: self.picker.as_ref(),
                center: self.center.as_ref().map(CenterOverlay::overlay),
                machines: &machines,
                endpoint_layouts: &endpoint_layouts,
                endpoint_collapsed: &self.collapsed_by_endpoint,
            },
            &self.theme,
        )
    }

    fn open_help(&mut self) {
        self.help = Some(help::overlay(&self.config));
        if !self.help_seen {
            self.help_seen = true;
            let saved = help::mark_seen();
            self.report_state_write(saved);
        }
    }

    fn dismiss_onboarding(&mut self) {
        if !self.ui_state.onboarding_seen {
            self.ui_state.onboarding_seen = true;
            let saved = self.ui_state.save();
            self.report_state_write(saved);
        }
    }

    fn flash_active(&self) -> bool {
        self.flash_until.is_some_and(|until| Instant::now() < until)
    }

    fn sidebar_hint_active(&self) -> bool {
        self.sidebar_mode == SidebarMode::Hidden
            && self
                .sidebar_hidden_at
                .is_some_and(|at| at.elapsed() < SIDEBAR_HINT)
    }

    fn sync_title(&mut self, term: &mut Term) -> Result<()> {
        let Some(title) = self.window_title() else {
            return Ok(());
        };
        if title != self.last_title {
            write!(term.backend_mut(), "\x1b]0;{title}\x07")?;
            term.backend_mut().flush()?;
            self.last_title = title;
        }
        Ok(())
    }

    fn window_title(&self) -> Option<String> {
        let layout = self.layout.as_ref()?;
        let workspace = layout
            .workspaces
            .iter()
            .find(|workspace| workspace.active)
            .map(|workspace| workspace.name.as_str())
            .unwrap_or("");
        let tab = self.active_tab().map(|tab| tab.name.as_str()).unwrap_or("");
        Some(
            self.config
                .window_title
                .replace("{session}", &self.session_name)
                .replace("{workspace}", workspace)
                .replace("{tab}", tab),
        )
    }

    pub async fn run(
        &mut self,
        term: &mut Term,
        writer: &mut Router,
        rx: &mut mpsc::Receiver<crate::endpoints::UpdatePacket>,
        updates: &mpsc::Sender<crate::endpoints::UpdatePacket>,
    ) -> Result<()> {
        let result = self.run_loop(term, writer, rx, updates).await;
        let cleanup = self.graphics.clear(term.backend_mut());
        result.and(cleanup)
    }

    async fn run_loop(
        &mut self,
        term: &mut Term,
        writer: &mut Router,
        rx: &mut mpsc::Receiver<crate::endpoints::UpdatePacket>,
        updates: &mpsc::Sender<crate::endpoints::UpdatePacket>,
    ) -> Result<()> {
        loop {
            while let Some(copy) = self.clipboard.completed() {
                if let Some(sequence) = copy.sequence {
                    term.backend_mut().write_all(sequence.as_bytes())?;
                    term.backend_mut().flush()?;
                }
                if copy.notify {
                    self.set_note(if copy.truncated {
                        " copied (truncated to 100KB)"
                    } else {
                        " copied"
                    });
                }
            }
            while let Ok(note) = self.plugin_results.try_recv() {
                self.set_note(note);
            }
            self.sync_machine_catalog(writer, updates, term).await;
            if let Some(notice) = writer.take_notice() {
                self.set_note(notice);
            }
            if let Some(note) = self.image_clipboard.poll() {
                self.set_note(note);
            }
            let mut layout_changed = false;
            while let Ok(packet) = rx.try_recv() {
                if !writer.accepts(&packet) {
                    continue;
                }
                let crate::endpoints::UpdatePacket {
                    endpoint, update, ..
                } = packet;
                if let Update::Layout(layout) = &update {
                    self.endpoint_layouts
                        .insert(endpoint.clone(), layout.clone());
                    self.endpoints.update(&endpoint);
                }
                if let Update::EndpointFailed { reason } = &update {
                    writer.mark_offline(&endpoint);
                    self.endpoints
                        .failed(&endpoint, Instant::now(), reason.clone());
                    if endpoint == EndpointId::Local {
                        if reason == "local endpoint shut down" {
                            return Ok(());
                        }
                        if reason == "local endpoint disconnected"
                            || reason.starts_with("local endpoint disconnected: ")
                        {
                            return Err(anyhow!(reason.clone()));
                        }
                    }
                }
                if let Update::EndpointConnected { session, socket } = &update {
                    writer.mark_online(endpoint.clone());
                    let size = term.size()?;
                    writer.send_to(
                        &endpoint,
                        ClientMessage::SetCompactView {
                            enabled: self.compact_enabled(size.width),
                        },
                    )?;
                    writer.send_to(
                        &endpoint,
                        ClientMessage::Resize {
                            cols: self.pane_cols(size.width),
                            rows: size.height,
                            cell_pixels: terminal_cell_pixels(),
                        },
                    )?;
                    self.endpoint_contexts
                        .insert(endpoint.clone(), (session.clone(), socket.clone()));
                }
                if endpoint == EndpointId::Local {
                    if let Update::SessionRenamed { name, socket } = &update {
                        self.local_session = name.clone();
                        self.endpoint_contexts
                            .insert(endpoint.clone(), (name.clone(), socket.clone()));
                    }
                }
                if let Update::Notification(notification) = &update {
                    if endpoint != *writer.selected() {
                        let pending = self
                            .pending_notifications
                            .entry(endpoint.clone())
                            .or_default();
                        pending.retain(|item| item.pane != notification.pane);
                        if pending.len() == 64 {
                            pending.remove(0);
                        }
                        pending.push(notification.clone());
                    }
                }
                if &endpoint != writer.selected() {
                    continue;
                }
                match update {
                    Update::Clipboard { pane, text } => {
                        let _ = pane;
                        self.clipboard
                            .request(text, endpoint != EndpointId::Local, false);
                    }
                    Update::Layout(layout) => {
                        self.handle_layout(layout);
                        self.replay_pending_notifications();
                        layout_changed = true;
                    }
                    Update::Session(session) => self.handle_session(session),
                    Update::Notification(notification) => {
                        self.handle_notification(notification, term)?
                    }
                    Update::SessionRenamed { name, socket } => {
                        self.handle_session(name);
                        if endpoint == EndpointId::Local {
                            self.socket = socket;
                        }
                    }
                    Update::EndpointFailed { reason } => self.set_note(reason),
                    Update::RequestError(message) => self.set_note(message),
                    Update::EndpointConnected { session, socket } => {
                        self.handle_session(session);
                        self.socket = socket;
                    }
                }
            }
            if layout_changed {
                self.refresh_copy().await;
            }
            if self.view_needs_resize {
                self.send_resize(writer, term).await?;
                self.view_needs_resize = false;
            }
            self.sync_title(term)?;
            crate::terminal::begin_synchronized_output(term.backend_mut())?;
            let frame_result = (|| -> Result<()> {
                term.draw(|frame| self.draw(frame))?;
                let area = self.content_area(term)?;
                let hidden = self.center.is_some()
                    || self.help.is_some()
                    || self.settings.is_some()
                    || self.picker.is_some()
                    || self.menu.is_some()
                    || self.copy.is_some()
                    || self.flash_active();
                let layout = self.layout.as_ref().filter(|_| !hidden);
                let rects = layout
                    .map(|layout| render::pane_rects_for(layout, area))
                    .unwrap_or_default();
                self.graphics
                    .draw(term.backend_mut(), &self.socket, layout, &rects)?;
                Ok(())
            })();
            let close_result = crate::terminal::end_synchronized_output(term.backend_mut());
            frame_result?;
            close_result?;
            if !event::poll(Duration::from_millis(16))? {
                continue;
            }
            match event::read()? {
                Event::Resize(cols, rows) => {
                    self.apply_auto_hide(cols);
                    let compact = self.compact_enabled(cols);
                    let pane_cols = self.pane_cols(cols);
                    write(
                        writer,
                        &ClientMessage::Resize {
                            cols: pane_cols,
                            rows,
                            cell_pixels: terminal_cell_pixels(),
                        },
                    )
                    .await?;
                    write(writer, &ClientMessage::SetCompactView { enabled: compact }).await?
                }
                Event::Key(key) => {
                    if self.handle_key(key, writer, term).await? == Flow::Detach {
                        return Ok(());
                    }
                }
                Event::Mouse(mouse) => {
                    if self.handle_mouse(mouse, writer, term).await? == Flow::Detach {
                        return Ok(());
                    }
                }
                Event::Paste(text) => self.handle_paste_event(text, writer).await?,
                _ => {}
            }
        }
    }

    pub async fn handle_key(
        &mut self,
        key: KeyEvent,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<Flow> {
        if key.kind == KeyEventKind::Release {
            if let Some(owner) = self.forwarded_keys.remove(&(key.code, key.modifiers)) {
                if let Some(bytes) = bytes_for_mode(key, owner.keyboard) {
                    writer.send_to(
                        &owner.endpoint,
                        ClientMessage::SendToPane {
                            id: owner.pane,
                            bytes,
                        },
                    )?;
                }
            }
            return Ok(Flow::Continue);
        }
        if matches!(key.code, KeyCode::Modifier(_)) {
            return Ok(Flow::Continue);
        }
        let keyboard = self.focused_keyboard();
        self.clear_selection();
        if self.worktree_confirm.is_some() {
            self.handle_worktree_confirm_key(key, writer).await?;
        } else if self.confirm.is_some() {
            self.handle_confirm_key(key, writer).await?;
        } else if self.rename {
            self.handle_rename_key(key, writer).await?;
        } else if self.new_workspace {
            self.handle_new_workspace_key(key, writer).await?;
        } else if self.worktree_new {
            self.handle_worktree_new_key(key, writer).await?;
        } else if self.copy.is_some() {
            self.handle_copy_key(key, writer, term).await?;
        } else if self.menu.is_some() {
            self.handle_menu_key(key, writer).await?;
        } else if self.help.is_some() {
            self.handle_help_key(key);
        } else if self.center.is_some() {
            return self.handle_center_key(key, writer, term).await;
        } else if self.settings.is_some() {
            self.handle_settings_key(key, writer, term).await?;
        } else if self.picker.is_some() {
            self.handle_picker_key(key, writer).await?;
        } else if let Some(current) = self.navigate {
            self.handle_navigate_key(key, current, writer, term).await?;
        } else if self.resize {
            self.handle_resize_key(key, writer).await?;
        } else if self.prefix {
            return self.handle_prefix_key(key, writer, term).await;
        } else if config::normalize_key(key) == self.config.prefix {
            self.prefix = true;
        } else if key.kind == KeyEventKind::Press {
            if let Some(command) = self.config.command(key, true).cloned() {
                return self.run_configured_command(command, writer).await;
            }
            if let Some(action) = self.config.global_action(key) {
                return self.run_action(action, writer, term).await;
            }
            if let Some(bytes) = bytes_for_mode(key, keyboard) {
                write(writer, &ClientMessage::Input { bytes }).await?;
                if key.kind == KeyEventKind::Press
                    && bytes_for_mode(
                        KeyEvent::new_with_kind(key.code, key.modifiers, KeyEventKind::Release),
                        keyboard,
                    )
                    .is_some()
                {
                    if let Some(pane) = self.focused_pane {
                        self.forwarded_keys.insert(
                            (key.code, key.modifiers),
                            ForwardedKey {
                                endpoint: self.selected_endpoint.clone(),
                                pane,
                                keyboard,
                            },
                        );
                    }
                }
            }
        } else if let Some(bytes) = bytes_for_mode(key, keyboard) {
            write(writer, &ClientMessage::Input { bytes }).await?;
        }
        Ok(Flow::Continue)
    }

    fn focused_keyboard(&self) -> KeyboardModes {
        self.layout
            .as_ref()
            .and_then(|layout| {
                self.focused_pane
                    .and_then(|id| layout.panes.iter().find(|pane| pane.id == id))
            })
            .map(|pane| pane.screen.keyboard)
            .unwrap_or_default()
    }

    async fn handle_rename_key(&mut self, key: KeyEvent, writer: &mut Router) -> Result<()> {
        match key.code {
            KeyCode::Enter => {
                let name = std::mem::take(&mut self.name);
                let message = match self.rename_target.take() {
                    Some(mode::MenuTarget::Pane(id)) => ClientMessage::RenamePaneId { id, name },
                    Some(mode::MenuTarget::Tab(id)) => ClientMessage::RenameTabId { id, name },
                    Some(mode::MenuTarget::Workspace(id)) => {
                        ClientMessage::RenameWorkspaceId { id, name }
                    }
                    None => ClientMessage::RenamePane { name },
                };
                write(writer, &message).await?;
                self.rename = false
            }
            KeyCode::Esc => {
                self.name.clear();
                self.rename = false
            }
            KeyCode::Backspace => {
                self.name.pop();
            }
            KeyCode::Char(c) => self.name.push(c),
            _ => {}
        }
        Ok(())
    }

    async fn handle_confirm_key(&mut self, key: KeyEvent, writer: &mut Router) -> Result<()> {
        let confirm = self.confirm.take().expect("confirm exists");
        if matches!(key.code, KeyCode::Char('y') | KeyCode::Char('Y')) {
            write(writer, &confirm.on_yes).await?;
        }
        Ok(())
    }

    async fn handle_new_workspace_key(&mut self, key: KeyEvent, writer: &mut Router) -> Result<()> {
        match key.code {
            KeyCode::Enter => {
                let input = std::mem::take(&mut self.name);
                let focused_cwd = self
                    .layout
                    .as_ref()
                    .and_then(|layout| layout.panes.iter().find(|pane| pane.focused))
                    .and_then(|pane| pane.cwd.clone());
                let (name, root) = parse_workspace_prompt(
                    &input,
                    focused_cwd.as_deref(),
                    dirs::home_dir().as_deref(),
                );
                write(
                    writer,
                    &ClientMessage::NewWorkspace {
                        name,
                        root,
                        env: HashMap::new(),
                    },
                )
                .await?;
                self.new_workspace = false;
            }
            KeyCode::Esc => {
                self.name.clear();
                self.new_workspace = false;
            }
            KeyCode::Backspace => {
                self.name.pop();
            }
            KeyCode::Char(c) => self.name.push(c),
            _ => {}
        }
        Ok(())
    }

    async fn handle_worktree_new_key(&mut self, key: KeyEvent, writer: &mut Router) -> Result<()> {
        match key.code {
            KeyCode::Enter => {
                let input = std::mem::take(&mut self.name);
                self.worktree_new = false;
                let mut parts = input.split_whitespace();
                let Some(branch) = parts.next().map(str::to_owned) else {
                    return Ok(());
                };
                let from = parts.next().map(str::to_owned);
                let repo_root = self
                    .active_workspace()
                    .and_then(|workspace| workspace.root.clone());
                match repo_root {
                    Some(repo_root) => {
                        write(
                            writer,
                            &ClientMessage::NewWorktreeWorkspace {
                                repo_root,
                                branch,
                                from,
                                path: None,
                            },
                        )
                        .await?;
                    }
                    None => self.set_note(" active workspace has no repo to branch"),
                }
            }
            KeyCode::Esc => {
                self.name.clear();
                self.worktree_new = false;
            }
            KeyCode::Backspace => {
                self.name.pop();
            }
            KeyCode::Char(c) => self.name.push(c),
            _ => {}
        }
        Ok(())
    }

    async fn handle_worktree_confirm_key(
        &mut self,
        key: KeyEvent,
        writer: &mut Router,
    ) -> Result<()> {
        let (id, _) = self
            .worktree_confirm
            .take()
            .expect("worktree confirm exists");
        match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                write(
                    writer,
                    &ClientMessage::RemoveWorktreeWorkspace { id, keep: false },
                )
                .await?;
            }
            KeyCode::Char('k') | KeyCode::Char('K') => {
                write(
                    writer,
                    &ClientMessage::RemoveWorktreeWorkspace { id, keep: true },
                )
                .await?;
            }
            _ => {}
        }
        Ok(())
    }

    async fn handle_resize_key(&mut self, key: KeyEvent, writer: &mut Router) -> Result<()> {
        let (direction, cells) = match key.code {
            KeyCode::Esc | KeyCode::Enter => {
                self.resize = false;
                return Ok(());
            }
            KeyCode::Char('h') | KeyCode::Left => (Direction::Left, 1),
            KeyCode::Char('j') | KeyCode::Down => (Direction::Down, 1),
            KeyCode::Char('k') | KeyCode::Up => (Direction::Up, 1),
            KeyCode::Char('l') | KeyCode::Right => (Direction::Right, 1),
            KeyCode::Char('H') => (Direction::Left, 5),
            KeyCode::Char('J') => (Direction::Down, 5),
            KeyCode::Char('K') => (Direction::Up, 5),
            KeyCode::Char('L') => (Direction::Right, 5),
            _ => return Ok(()),
        };
        write(writer, &ClientMessage::ResizePane { direction, cells }).await
    }

    async fn handle_copy_key(
        &mut self,
        key: KeyEvent,
        writer: &mut Router,
        _term: &mut Term,
    ) -> Result<()> {
        let Some(mut cm) = self.copy.take() else {
            return Ok(());
        };

        if let Some(mut prompt) = cm.prompt.take() {
            match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    cm.set_search(&prompt.input, prompt.forward);
                    cm.search_jump(prompt.forward);
                }
                KeyCode::Backspace => {
                    prompt.input.pop();
                    cm.prompt = Some(prompt);
                }
                KeyCode::Char(c) => {
                    prompt.input.push(c);
                    cm.prompt = Some(prompt);
                }
                _ => cm.prompt = Some(prompt),
            }
            self.copy = Some(cm);
            return Ok(());
        }

        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let pending_g = cm.pending_g;
        cm.pending_g = false;
        let mut keep = true;

        match key.code {
            KeyCode::Esc => {
                if cm.search.is_some() {
                    cm.clear_search();
                } else if cm.anchor.is_some() {
                    cm.anchor = None;
                } else {
                    keep = false;
                }
            }
            KeyCode::Char('q') => keep = false,

            KeyCode::Char('v') if ctrl => {
                cm.select = mode::SelectKind::Block;
                cm.anchor = Some(cm.cursor);
            }
            KeyCode::Char('b') if ctrl => cm.page(false),
            KeyCode::Char('f') if ctrl => cm.page(true),
            KeyCode::Char('u') if ctrl => cm.half_page(false),
            KeyCode::Char('d') if ctrl => cm.half_page(true),

            KeyCode::Char('v') => {
                cm.select = mode::SelectKind::Char;
                cm.anchor = Some(cm.cursor);
            }
            KeyCode::Char('V') => {
                cm.select = mode::SelectKind::Line;
                cm.anchor = Some(cm.cursor);
            }

            KeyCode::Char('y') => {
                let text = cm.yank_text();
                self.paste_buffer = text.clone();
                self.clipboard
                    .request(text, self.selected_endpoint != EndpointId::Local, true);
                self.set_note(" copying");
                keep = false;
            }

            KeyCode::Char('e') => {
                if self.open_in_editor(&cm, writer).await? {
                    keep = false;
                }
            }

            KeyCode::Char('/') => {
                cm.prompt = Some(mode::Prompt {
                    forward: true,
                    input: String::new(),
                })
            }
            KeyCode::Char('?') => {
                cm.prompt = Some(mode::Prompt {
                    forward: false,
                    input: String::new(),
                })
            }
            KeyCode::Char('n') => {
                if let Some(forward) = cm.search.as_ref().map(|s| s.forward) {
                    cm.search_jump(forward);
                }
            }
            KeyCode::Char('N') => {
                if let Some(forward) = cm.search.as_ref().map(|s| s.forward) {
                    cm.search_jump(!forward);
                }
            }

            KeyCode::Up | KeyCode::Char('k') => cm.move_rows(-1),
            KeyCode::Down | KeyCode::Char('j') => cm.move_rows(1),
            KeyCode::Left | KeyCode::Char('h') => cm.move_cols(-1),
            KeyCode::Right | KeyCode::Char('l') => cm.move_cols(1),
            KeyCode::Char('0') => cm.goto_line_start(),
            KeyCode::Char('$') => cm.goto_line_end(),
            KeyCode::Char('^') => cm.goto_first_nonblank(),

            KeyCode::Char('w') => cm.next_word(false),
            KeyCode::Char('W') => cm.next_word(true),
            KeyCode::Char('b') => cm.prev_word(false),
            KeyCode::Char('B') => cm.prev_word(true),
            KeyCode::Char('E') => cm.end_word(true),

            KeyCode::Char('{') => cm.paragraph(false),
            KeyCode::Char('}') => cm.paragraph(true),
            KeyCode::Char('g') => {
                if pending_g {
                    cm.goto_top();
                } else {
                    cm.pending_g = true;
                }
            }
            KeyCode::Char('G') => cm.goto_bottom(),

            KeyCode::Char('H') => cm.viewport_top(),
            KeyCode::Char('M') => cm.viewport_middle(),
            KeyCode::Char('L') => cm.viewport_bottom(),
            KeyCode::PageUp => cm.page(false),
            KeyCode::PageDown => cm.page(true),
            _ => {}
        }
        if keep {
            self.copy = Some(cm);
        }
        Ok(())
    }

    async fn open_in_editor(&mut self, cm: &mode::CopyMode, writer: &mut Router) -> Result<bool> {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("kodade-cli-{}-{}.txt", cm.pane.0, ts));
        if std::fs::write(&path, cm.lines.join("\n")).is_err() {
            self.set_note(" could not write copy-mode temp file");
            return Ok(false);
        }
        let editor = std::env::var("EDITOR").unwrap_or_else(|_| "vi".into());
        write(
            writer,
            &ClientMessage::NewPane {
                workspace: None,
                tab: None,
                split: Some(SplitAxis::Vertical),
                command: Some(vec![editor, path.to_string_lossy().into_owned()]),
                name: Some("editor".into()),
                context: None,
            },
        )
        .await?;
        Ok(true)
    }

    async fn handle_menu_key(&mut self, key: KeyEvent, writer: &mut Router) -> Result<()> {
        match key.code {
            KeyCode::Esc => self.menu = None,
            KeyCode::Up | KeyCode::Char('k') => {
                if let Some(menu) = &mut self.menu {
                    menu.move_by(-1)
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Some(menu) = &mut self.menu {
                    menu.move_by(1)
                }
            }
            KeyCode::Enter => self.execute_menu(writer).await?,
            _ => {}
        }
        Ok(())
    }

    async fn handle_navigate_key(
        &mut self,
        key: KeyEvent,
        current: usize,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<()> {
        let rows = self.sidebar_flat();
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.navigate = None;
                if !self.config.sidebar {
                    self.sidebar_mode = config_collapsed_mode(&self.config);
                    self.send_resize(writer, term).await?;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.navigate = self.move_selectable(&rows, current, true);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.navigate = self.move_selectable(&rows, current, false);
            }
            KeyCode::Char('*') => {
                self.collapsed.clear();
                self.persist_collapsed();
            }
            KeyCode::Enter => {
                let Some(target) = rows.get(current).and_then(|row| row.target.clone()) else {
                    return Ok(());
                };
                match target {
                    render::SidebarTarget::Workspace(id) => {
                        self.toggle_collapsed(id);
                        write(writer, &ClientMessage::SelectWorkspace { id }).await?;
                    }
                    render::SidebarTarget::Endpoint(id) => {
                        self.select_endpoint(id, writer);
                        self.navigate = None;
                    }
                    render::SidebarTarget::Scoped(endpoint, inner)
                        if matches!(*inner, render::SidebarTarget::Workspace(_)) =>
                    {
                        self.select_endpoint(endpoint, writer);
                        let render::SidebarTarget::Workspace(id) = *inner else {
                            unreachable!("guarded workspace target")
                        };
                        self.toggle_collapsed(id);
                        write(writer, &ClientMessage::SelectWorkspace { id }).await?;
                    }
                    other => {
                        self.activate_sidebar(writer, other).await?;
                        self.navigate = None;
                    }
                }
            }
            KeyCode::Char('?') => {
                self.navigate = None;
                self.open_help();
            }
            _ => {}
        }
        Ok(())
    }

    fn sidebar_flat(&self) -> Vec<render::SidebarRow> {
        render::sidebar_rows_for_endpoints(
            &self.endpoint_layout_rows(),
            &self.collapsed_by_endpoint,
            self.config.sidebar_agents_panel,
            &self.machine_rows(),
        )
        .into_flat()
    }

    fn first_selectable_row(&self) -> Option<usize> {
        self.sidebar_flat()
            .iter()
            .position(|row| row.target.is_some())
    }

    fn move_selectable(
        &self,
        rows: &[render::SidebarRow],
        current: usize,
        up: bool,
    ) -> Option<usize> {
        let mut index = current;
        loop {
            index = if up {
                match index.checked_sub(1) {
                    Some(i) => i,
                    None => return Some(current),
                }
            } else {
                let next = index + 1;
                if next >= rows.len() {
                    return Some(current);
                }
                next
            };
            if rows.get(index).is_some_and(|row| row.target.is_some()) {
                return Some(index);
            }
        }
    }

    fn toggle_collapsed(&mut self, id: WorkspaceId) {
        if !self.collapsed.insert(id) {
            self.collapsed.remove(&id);
        }
        self.persist_collapsed();
    }

    async fn handle_prefix_key(
        &mut self,
        key: KeyEvent,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<Flow> {
        self.prefix = false;
        if config::normalize_key(key) == self.config.prefix {
            write(
                writer,
                &ClientMessage::Input {
                    bytes: bytes_for_mode(key, self.focused_keyboard()).unwrap_or_default(),
                },
            )
            .await?;
            return Ok(Flow::Continue);
        }
        if let Some(command) = self.config.command(key, false).cloned() {
            return self.run_configured_command(command, writer).await;
        }
        let Some(action) = self.config.action(key) else {
            let chord = config::render_chord(config::normalize_key(key));
            self.set_note(format!(" unbound: {chord} · prefix ? for help"));
            return Ok(Flow::Continue);
        };
        self.run_action(action, writer, term).await
    }

    async fn run_configured_command(
        &mut self,
        command: config::ConfiguredCommand,
        writer: &mut Router,
    ) -> Result<Flow> {
        if self.remote_endpoint {
            self.set_note(" configured commands are local-only for remote sessions");
            return Ok(Flow::Continue);
        }
        let context = self.plugin_context(None);
        if !context.supports_contexts(&command.contexts) {
            self.set_note(format!(" command {} is not applicable here", command.label));
            return Ok(Flow::Continue);
        }
        let cwd = command
            .cwd
            .clone()
            .or(context.cwd.clone())
            .unwrap_or_else(|| PathBuf::from("."));
        if command.pane {
            let workspace = context.workspace.clone().unwrap_or_default();
            let pane = context.pane.clone().unwrap_or_default();
            let args = crate::plugins::pane_command(
                "configured-command",
                &cwd,
                &command.command,
                Some(&command.label),
                &workspace,
                &pane,
            );
            write(
                writer,
                &ClientMessage::NewPane {
                    workspace: None,
                    tab: None,
                    split: None,
                    command: Some(args),
                    name: Some(command.label),
                    context: Some(Box::new(context)),
                },
            )
            .await?;
            return Ok(Flow::Continue);
        }
        let plugin = crate::plugins::LoadedPlugin {
            manifest: kodade_cli_proto::PluginManifest {
                manifest_version: 1,
                id: "configured-command".into(),
                name: "Configured command".into(),
                version: "1".into(),
                min_kodade_version: None,
                build: None,
                actions: vec![],
                startup: vec![],
                events: vec![],
                panes: vec![],
                link_handlers: vec![],
            },
            installed: crate::plugins::InstalledPlugin {
                path: cwd,
                linked: true,
                enabled: true,
                version: "1".into(),
            },
        };
        let action = kodade_cli_proto::PluginAction {
            id: command.label.clone(),
            name: command.label.clone(),
            command: command.command,
            description: String::new(),
            pane: false,
            contexts: command.contexts,
        };
        let session = self.session_name.clone();
        let socket = self.socket.clone();
        let results = self.plugin_result_tx.clone();
        let label = command.label.clone();
        tokio::spawn(async move {
            let note = match crate::plugins::run_action_with_context(
                &plugin,
                &action,
                &context,
                &session,
                &socket,
                Duration::from_secs(30),
            )
            .await
            {
                Ok(status) if status.success() => format!(" command {label} complete"),
                Ok(status) => format!(" command {label} failed: {status}"),
                Err(error) => format!(" command {label} failed: {error}"),
            };
            let _ = results.send(note);
        });
        self.set_note(format!(" command {} started", command.label));
        Ok(Flow::Continue)
    }

    async fn run_action(
        &mut self,
        action: config::Action,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<Flow> {
        match action {
            config::Action::ScrollUp | config::Action::ScrollDown => {
                if let Some(layout) = &self.layout {
                    if let Some(pane) = layout.panes.iter().find(|pane| pane.focused) {
                        let page = pane.screen.rows.len().clamp(1, i16::MAX as usize) as i16;
                        let delta = if matches!(action, config::Action::ScrollUp) {
                            page
                        } else {
                            -page
                        };
                        write(writer, &ClientMessage::ScrollPane { id: pane.id, delta }).await?;
                    }
                }
            }
            config::Action::DisplayPanes => {
                self.flash_until = Some(Instant::now() + FLASH);
            }
            config::Action::MouseToggle => {
                self.mouse_capture = !self.mouse_capture;
                set_mouse_capture(term, self.mouse_capture)?;
                self.set_note(if self.mouse_capture {
                    " mouse capture on"
                } else {
                    " mouse capture off · prefix m to re-enable"
                });
            }
            config::Action::SidebarToggle => {
                self.sidebar_mode = self.sidebar_mode.next();
                self.auto_hidden = false;
                if self.sidebar_mode == SidebarMode::Hidden {
                    self.sidebar_hidden_at = Some(Instant::now());
                }
                self.send_resize(writer, term).await?;
            }
            config::Action::ReloadConfig => {
                self.reload_config(term)?;
                write(
                    writer,
                    &ClientMessage::SetTerminalColors {
                        colors: self.theme_colors(),
                    },
                )
                .await?;
            }
            config::Action::Settings => {
                self.settings = Some(settings::overlay(&self.config, 0));
            }
            config::Action::Help => self.open_help(),
            config::Action::WorkspacePicker => {
                if let Some(layout) = &self.layout {
                    self.picker = Some(picker::Picker::new(
                        "workspaces · type to filter · esc closes",
                        picker::workspace_items(layout),
                    ));
                }
            }
            config::Action::Goto => {
                if let Some(layout) = &self.layout {
                    self.picker = Some(picker::Picker::new(
                        "go to · type to filter · esc closes",
                        picker::goto_items(layout),
                    ));
                }
            }
            config::Action::CommandCenter => {
                self.center = Some(CenterOverlay::Palette(
                    palette::Palette::with_plugin_context(&self.config, &self.plugin_context(None)),
                ));
            }
            config::Action::Attention => {
                if let Some(layout) = &self.layout {
                    self.center = Some(CenterOverlay::Attention(attention::Attention::new(
                        self.notifier.unread(),
                        layout,
                    )));
                }
            }
            config::Action::Navigate => {
                let widened = self.sidebar_mode != SidebarMode::Full;
                self.sidebar_mode = SidebarMode::Full;
                self.auto_hidden = false;
                self.navigate = self.first_selectable_row();
                if widened {
                    self.send_resize(writer, term).await?;
                }
            }
            config::Action::CopyMode => {
                let target = self
                    .layout
                    .as_ref()
                    .and_then(|layout| layout.panes.iter().find(|pane| pane.focused))
                    .map(|pane| (pane.id, pane.screen.rows.len().max(1)));
                if let Some((id, height)) = target {
                    let lines = self.fetch_pane_lines(id).await.unwrap_or_default();
                    self.copy = Some(mode::CopyMode::new(id, lines, height));
                }
            }
            config::Action::Rename => self.rename = true,
            config::Action::NewWorkspace => self.new_workspace = true,
            config::Action::WorktreeNew => self.worktree_new = true,
            config::Action::Detach => return Ok(Flow::Detach),
            config::Action::ResizeMode => self.resize = true,
            config::Action::RenameTab => {
                if let Some(id) = self.active_tab().map(|tab| tab.id) {
                    self.rename = true;
                    self.rename_target = Some(mode::MenuTarget::Tab(id));
                }
            }
            config::Action::RenameWorkspace => {
                if let Some(id) = self.active_workspace().map(|workspace| workspace.id) {
                    self.rename = true;
                    self.rename_target = Some(mode::MenuTarget::Workspace(id));
                }
            }
            config::Action::CloseTab => {
                if let Some(prompt) = self.active_tab().map(|tab| {
                    (
                        ClientMessage::CloseTab { id: tab.id },
                        close_tab_prompt(tab),
                    )
                }) {
                    let (message, prompt) = prompt;
                    match prompt {
                        Some(prompt) => {
                            self.confirm = Some(Confirm {
                                message: prompt,
                                on_yes: message,
                            })
                        }
                        None => write(writer, &message).await?,
                    }
                }
            }
            config::Action::CloseWorkspace => {
                let worktree = self
                    .active_workspace()
                    .filter(|workspace| workspace.parent.is_some())
                    .map(|workspace| {
                        (
                            workspace.id,
                            workspace
                                .branch
                                .clone()
                                .unwrap_or_else(|| workspace.name.clone()),
                        )
                    });
                if let Some(worktree) = worktree {
                    self.worktree_confirm = Some(worktree);
                } else if let Some(prompt) = self.active_workspace().map(|workspace| {
                    (
                        ClientMessage::CloseWorkspace { id: workspace.id },
                        close_workspace_prompt(workspace),
                    )
                }) {
                    let (message, prompt) = prompt;
                    match prompt {
                        Some(prompt) => {
                            self.confirm = Some(Confirm {
                                message: prompt,
                                on_yes: message,
                            })
                        }
                        None => write(writer, &message).await?,
                    }
                }
            }
            config::Action::LastPane => {
                if let Some(id) = self.last_pane {
                    write(writer, &ClientMessage::FocusPaneId { id }).await?
                }
            }
            config::Action::PasteBuffer => {
                if self.paste_buffer.is_empty() {
                    self.set_note(" paste buffer empty");
                } else {
                    let text = self.paste_buffer.clone();
                    self.send_paste(&text, writer).await?;
                }
            }
            config::Action::PasteImage => {
                if let Some(pane) = self.focused_pane {
                    if self.image_clipboard.start(self.socket.clone(), pane) {
                        self.set_note(" reading clipboard image…");
                    }
                }
            }
            config::Action::NotificationJump => self.notification_jump(writer).await?,
            config::Action::NextMachine => self.select_next_endpoint(writer),
            other => {
                if let Some(message) = other.message() {
                    write(writer, &message).await?
                }
            }
        }
        Ok(Flow::Continue)
    }

    fn handle_help_key(&mut self, key: KeyEvent) {
        let Some(mut state) = self.help.take() else {
            return;
        };
        let plain = key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT;
        let close = matches!(key.code, KeyCode::Esc)
            || (plain && key.code == KeyCode::Char('?'))
            || (plain
                && key.code == KeyCode::Char('q')
                && state
                    .overlay
                    .filter
                    .as_deref()
                    .unwrap_or_default()
                    .is_empty());
        if close {
            return;
        }
        if overlay::overlay_key(&mut state.overlay, key) == OverlayEvent::Filtered {
            state.apply_filter();
        }
        self.help = Some(state);
    }

    async fn handle_settings_key(
        &mut self,
        key: KeyEvent,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<()> {
        let Some(mut menu) = self.settings.take() else {
            return Ok(());
        };
        match overlay::overlay_key(&mut menu, key) {
            OverlayEvent::Cancel => return Ok(()),
            OverlayEvent::Select => {
                let Some(OverlayTarget::Index(index)) =
                    menu.current().map(|row| row.target.clone())
                else {
                    self.settings = Some(menu);
                    return Ok(());
                };
                let setting = settings::SETTINGS[index];
                settings::toggle(&mut self.config, setting);
                self.apply_setting(setting, writer, term).await?;
                if let Err(error) = settings::write(&config::config_path(), &self.config) {
                    self.set_note(format!(" config write failed: {error}"));
                }
                self.settings = Some(settings::overlay(&self.config, menu.selected));
            }
            _ => self.settings = Some(menu),
        }
        Ok(())
    }

    async fn handle_picker_key(&mut self, key: KeyEvent, writer: &mut Router) -> Result<()> {
        let Some(mut picker) = self.picker.take() else {
            return Ok(());
        };
        match overlay::overlay_key(&mut picker.overlay, key) {
            OverlayEvent::Cancel => return Ok(()),
            OverlayEvent::Select => {
                if let Some(target) = picker.current_target() {
                    self.activate_pick(target, writer).await?;
                    return Ok(());
                }
                self.picker = Some(picker);
            }
            OverlayEvent::Filtered => {
                picker.apply_filter();
                self.picker = Some(picker);
            }
            _ => self.picker = Some(picker),
        }
        Ok(())
    }

    async fn handle_center_key(
        &mut self,
        key: KeyEvent,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<Flow> {
        let Some(mut center) = self.center.take() else {
            return Ok(Flow::Continue);
        };
        if matches!(center, CenterOverlay::Welcome(_)) {
            match key.code {
                KeyCode::Esc => {
                    self.dismiss_onboarding();
                    return Ok(Flow::Continue);
                }
                KeyCode::Char('?') => {
                    self.dismiss_onboarding();
                    self.open_help();
                    return Ok(Flow::Continue);
                }
                _ => {
                    self.dismiss_onboarding();
                    self.center = Some(CenterOverlay::Palette(
                        palette::Palette::with_plugin_context(
                            &self.config,
                            &self.plugin_context(None),
                        ),
                    ));
                    return Ok(Flow::Continue);
                }
            }
        }
        if matches!(center, CenterOverlay::Attention(_))
            && matches!(key.code, KeyCode::Char('a') | KeyCode::Char('A'))
        {
            self.notifier.acknowledge_all();
            self.set_note(" attention acknowledged");
            return Ok(Flow::Continue);
        }
        let event = overlay::overlay_key(
            match &mut center {
                CenterOverlay::Palette(palette) => &mut palette.overlay,
                CenterOverlay::Attention(attention) => &mut attention.overlay,
                CenterOverlay::Welcome(_) => unreachable!(),
            },
            key,
        );
        match event {
            OverlayEvent::Cancel => {}
            OverlayEvent::Filtered => {
                if let CenterOverlay::Palette(palette) = &mut center {
                    palette.apply_filter();
                }
                self.center = Some(center);
            }
            OverlayEvent::Select => match center {
                CenterOverlay::Palette(palette) => {
                    if let Some(target) = palette.current_target() {
                        return self.activate_palette(target, writer, term).await;
                    }
                }
                CenterOverlay::Attention(attention) => {
                    if let Some(pane) = attention.current_pane() {
                        write(writer, &ClientMessage::FocusPaneId { id: pane }).await?;
                        self.notifier.acknowledge(pane);
                    }
                }
                CenterOverlay::Welcome(_) => unreachable!(),
            },
            _ => self.center = Some(center),
        }
        Ok(Flow::Continue)
    }

    async fn activate_palette(
        &mut self,
        target: palette::PaletteTarget,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<Flow> {
        match target {
            palette::PaletteTarget::Action(action) => {
                if !matches!(action, config::Action::CommandCenter) {
                    return self.run_action(action, writer, term).await;
                }
            }
            palette::PaletteTarget::Agent { name, command } => {
                write(
                    writer,
                    &ClientMessage::NewPane {
                        workspace: None,
                        tab: None,
                        split: None,
                        command: Some(command),
                        name: Some(name),
                        context: None,
                    },
                )
                .await?;
            }
            palette::PaletteTarget::Shell => {
                write(
                    writer,
                    &ClientMessage::NewPane {
                        workspace: None,
                        tab: None,
                        split: None,
                        command: None,
                        name: None,
                        context: None,
                    },
                )
                .await?;
            }
            palette::PaletteTarget::PluginAction {
                plugin,
                directory: _,
                action,
                command: _,
                pane: _,
            } => {
                if self.remote_endpoint {
                    self.set_note(" plugin actions are local-only for remote sessions");
                    return Ok(Flow::Continue);
                }
                let (live_plugin, live_action) = match crate::plugins::action(&plugin, &action) {
                    Ok(action) => action,
                    Err(error) => {
                        self.set_note(format!(" plugin {plugin}/{action}: {error}"));
                        return Ok(Flow::Continue);
                    }
                };
                let plugin_for_run = live_plugin.clone();
                let action_for_run = live_action.clone();
                let context = self.plugin_context(None);
                if !context.supports(&live_action) {
                    self.set_note(format!(" plugin {plugin}/{action} is not applicable here"));
                    return Ok(Flow::Continue);
                }
                let directory = live_plugin.installed.path;
                let command = live_action.command;
                let pane = live_action.pane;
                let workspace = self
                    .active_workspace()
                    .map(|workspace| workspace.name.clone())
                    .unwrap_or_default();
                let focused_pane = self
                    .focused_pane
                    .map(|pane| pane.0.to_string())
                    .unwrap_or_default();
                if pane {
                    write(
                        writer,
                        &ClientMessage::NewPane {
                            workspace: None,
                            tab: None,
                            split: None,
                            command: Some(crate::plugins::pane_command(
                                &plugin,
                                &directory,
                                &command,
                                Some(&action),
                                &workspace,
                                &focused_pane,
                            )),
                            name: Some(format!("plugin · {plugin} · {action}")),
                            context: Some(Box::new(context)),
                        },
                    )
                    .await?;
                } else {
                    let session = self.session_name.clone();
                    let socket = self.socket.clone();
                    let result_tx = self.plugin_result_tx.clone();
                    let context = context.clone();
                    let note = format!(" plugin {plugin}/{action} started");
                    tokio::spawn(async move {
                        let message = match crate::plugins::run_action_with_context(
                            &plugin_for_run,
                            &action_for_run,
                            &context,
                            &session,
                            &socket,
                            Duration::from_secs(30),
                        )
                        .await
                        {
                            Ok(status) if status.success() => {
                                format!(" plugin {plugin}/{action} complete")
                            }
                            Ok(status) => format!(" plugin {plugin}/{action} failed: {status}"),
                            Err(error) => format!(" plugin {plugin}/{action} failed: {error}"),
                        };
                        let _ = result_tx.send(message);
                    });
                    self.set_note(note);
                }
            }
            palette::PaletteTarget::PluginUnavailable(error) => {
                self.set_note(format!(" plugin registry error: {error}"));
            }
            palette::PaletteTarget::ConfiguredCommand(index) => {
                if let Some(command) = self.config.commands.get(index).cloned() {
                    return self.run_configured_command(command, writer).await;
                }
                self.set_note(" configured command is stale; reload config");
            }
        }
        Ok(Flow::Continue)
    }

    async fn activate_pick(&mut self, target: PickTarget, writer: &mut Router) -> Result<()> {
        match target {
            PickTarget::Workspace(id) => {
                write(writer, &ClientMessage::SelectWorkspace { id }).await?;
            }
            PickTarget::Tab(id) => {
                if let Some(workspace) = self.workspace_of_tab(id) {
                    write(writer, &ClientMessage::SelectWorkspace { id: workspace }).await?;
                }
                write(writer, &ClientMessage::SelectTab { id }).await?;
            }
            PickTarget::Pane(id) => {
                write(writer, &ClientMessage::FocusPaneId { id }).await?;
            }
        }
        Ok(())
    }

    fn workspace_of_tab(
        &self,
        tab: kodade_cli_proto::TabId,
    ) -> Option<kodade_cli_proto::WorkspaceId> {
        self.layout
            .as_ref()?
            .workspaces
            .iter()
            .find_map(|workspace| {
                workspace
                    .tabs
                    .iter()
                    .any(|candidate| candidate.id == tab)
                    .then_some(workspace.id)
            })
    }

    async fn apply_setting(
        &mut self,
        setting: settings::Setting,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<()> {
        match setting {
            settings::Setting::Theme => {
                let config = self.config.clone();
                self.apply_theme(&config);
                write(
                    writer,
                    &ClientMessage::SetTerminalColors {
                        colors: self.theme_colors(),
                    },
                )
                .await?;
                if config.theme == config::ThemeChoice::Auto {
                    self.set_note(" auto resolves on next start");
                }
            }
            settings::Setting::Mouse => {
                self.mouse_capture = self.config.mouse;
                set_mouse_capture(term, self.mouse_capture)?;
            }
            settings::Setting::Sidebar => {
                self.sidebar_mode = if self.config.sidebar {
                    SidebarMode::Full
                } else {
                    config_collapsed_mode(&self.config)
                };
                self.auto_hidden = false;
                self.send_resize(writer, term).await?;
            }
            settings::Setting::CopyOnSelect | settings::Setting::Notify => {}
        }
        Ok(())
    }

    fn reload_config(&mut self, term: &mut Term) -> Result<()> {
        match config::Config::load_checked() {
            Ok(config) => {
                self.apply_theme(&config);
                if config.mouse != self.mouse_capture {
                    self.mouse_capture = config.mouse;
                    set_mouse_capture(term, self.mouse_capture)?;
                }
                let note = match config.warnings.first() {
                    Some(warning) => format!(" config reloaded · {warning}"),
                    None => " config reloaded".into(),
                };
                self.config = config;
                self.apply_auto_hide(term.size()?.width);
                self.view_needs_resize = true;
                self.set_note(note);
            }
            Err(error) => self.set_note(format!(" config error: {error} · previous config kept")),
        }
        Ok(())
    }

    fn apply_theme(&mut self, config: &config::Config) {
        if config.theme != config::ThemeChoice::Auto {
            self.theme = config.resolve_theme();
        }
    }

    async fn send_resize(&self, writer: &mut Router, term: &mut Term) -> Result<()> {
        let size = term.size()?;
        write(
            writer,
            &ClientMessage::Resize {
                cols: self.pane_cols(size.width),
                rows: size.height,
                cell_pixels: terminal_cell_pixels(),
            },
        )
        .await?;
        write(
            writer,
            &ClientMessage::SetCompactView {
                enabled: self.compact_enabled(size.width),
            },
        )
        .await
    }

    async fn handle_paste(&mut self, text: String, writer: &mut Router) -> Result<()> {
        let text = if self.config.paste_sanitize {
            paste::sanitize(&text)
        } else {
            text
        };
        self.paste_buffer = text.clone();
        self.send_paste(&text, writer).await
    }

    async fn handle_paste_event(&mut self, text: String, writer: &mut Router) -> Result<()> {
        if let Some(CenterOverlay::Palette(palette)) = &mut self.center {
            if let Some(filter) = &mut palette.overlay.filter {
                filter.push_str(&text);
            }
            palette.apply_filter();
            return Ok(());
        }
        if self.center.is_some() {
            return Ok(());
        }
        self.handle_paste(text, writer).await
    }

    async fn send_paste(&self, text: &str, writer: &mut Router) -> Result<()> {
        let bracketed = self
            .layout
            .as_ref()
            .and_then(|layout| layout.panes.iter().find(|pane| pane.focused))
            .map(|pane| pane.screen.bracketed_paste)
            .unwrap_or(false);
        let bytes = paste::wrap(text, bracketed);
        let chunks = paste::chunks(&bytes, paste::CHUNK_SIZE);
        for chunk in chunks {
            writer
                .send_awaiting(ClientMessage::Input { bytes: chunk })
                .await?;
        }
        Ok(())
    }

    pub async fn handle_mouse(
        &mut self,
        mouse: MouseEvent,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<Flow> {
        if !self.mouse_capture || self.layout.is_none() {
            return Ok(Flow::Continue);
        }
        if self.center.is_some() {
            return self.center_mouse(mouse, writer, term).await;
        }
        if self.settings.is_some() {
            self.settings_mouse(mouse, writer, term).await?;
            return Ok(Flow::Continue);
        }
        if self.picker.is_some() {
            self.picker_mouse(mouse, writer, term).await?;
            return Ok(Flow::Continue);
        }
        if self.help.is_some() {
            if let MouseEventKind::Down(_) = mouse.kind {
                let area = term.size().map(|s| Rect::new(0, 0, s.width, s.height))?;
                let inside = self.help.as_ref().is_some_and(|state| {
                    overlay::contains(area, &state.overlay, mouse.column, mouse.row)
                });
                if !inside {
                    self.help = None;
                }
            }
            return Ok(Flow::Continue);
        }
        let size = term.size()?;
        if self.compact_enabled(size.width)
            && self.menu.is_none()
            && self.confirm.is_none()
            && self.copy.is_none()
            && !self.rename
            && !self.new_workspace
            && !self.worktree_new
            && mouse.kind == MouseEventKind::Down(MouseButton::Left)
        {
            let area = self.content_area(term)?;
            if let Some((_, _, action)) =
                render::compact_controls(area, self.machine_rows().len() > 1)
                    .into_iter()
                    .find(|(rect, _, _)| rect.contains((mouse.column, mouse.row).into()))
            {
                return self.run_action(action, writer, term).await;
            }
        }
        if self.menu.is_some() && is_wheel(mouse.kind) {
            return Ok(Flow::Continue);
        }
        if let Some(copy_pane) = self.copy.as_ref().map(|copy| copy.pane) {
            let area = self.content_area(term)?;
            let current = self.layout.as_ref().expect("layout present");
            let rects = render::pane_rects_for(current, area);
            if let Some(delta) =
                copy_wheel_delta(&rects, copy_pane, mouse, self.config.scroll_lines)
            {
                if let Some(copy) = &mut self.copy {
                    copy.scroll_viewport(delta);
                }
                return Ok(Flow::Continue);
            }
        }
        if self.passthrough(mouse, writer, term).await? {
            return Ok(Flow::Continue);
        }
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.mouse_left_down(mouse, writer, term).await?
            }
            MouseEventKind::Down(MouseButton::Right) => self.mouse_right_down(mouse, term)?,
            MouseEventKind::Drag(MouseButton::Left) if self.selecting => {
                self.drag_selection(mouse, term)?;
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(dragging) = &mut self.drag {
                    let now = if dragging.vertical {
                        mouse.column
                    } else {
                        mouse.row
                    };
                    let cells = input::drag_delta(dragging.last, now);
                    if cells != 0 {
                        let direction = dragging.direction;
                        dragging.last = now;
                        write(writer, &ClientMessage::ResizePane { direction, cells }).await?;
                    }
                }
            }
            MouseEventKind::Up(MouseButton::Left) => {
                self.drag = None;
                self.finish_selection(Some(term))?;
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let area = self.content_area(term)?;
                let current = self.layout.as_ref().expect("layout present");
                let rects = render::pane_rects_for(current, area);
                if let Some(id) = input::pane_at(&rects, mouse.column, mouse.row) {
                    let delta = wheel_delta(mouse.kind, self.config.scroll_lines)
                        .expect("wheel event has a scroll delta");
                    write(writer, &ClientMessage::ScrollPane { id, delta }).await?;
                }
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    async fn center_mouse(
        &mut self,
        mouse: MouseEvent,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<Flow> {
        if matches!(
            mouse.kind,
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
        ) {
            let key = if matches!(mouse.kind, MouseEventKind::ScrollUp) {
                KeyCode::Up
            } else {
                KeyCode::Down
            };
            return self
                .handle_center_key(KeyEvent::from(key), writer, term)
                .await;
        }
        if !matches!(
            mouse.kind,
            MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Down(MouseButton::Right)
        ) {
            return Ok(Flow::Continue);
        }
        let size = term.size()?;
        let area = Rect::new(0, 0, size.width, size.height);
        let overlay = self.center.as_ref().expect("center open").overlay();
        let row = matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
            .then(|| overlay::row_at(area, overlay, mouse.column, mouse.row))
            .flatten();
        match row {
            Some(index) => {
                if let Some(center) = &mut self.center {
                    match center {
                        CenterOverlay::Palette(palette) => palette.overlay.selected = index,
                        CenterOverlay::Attention(attention) => attention.overlay.selected = index,
                        CenterOverlay::Welcome(_) => {}
                    }
                }
                return self
                    .handle_center_key(KeyEvent::from(KeyCode::Enter), writer, term)
                    .await;
            }
            None => {
                let was_welcome = matches!(self.center, Some(CenterOverlay::Welcome(_)));
                self.center = None;
                if was_welcome {
                    self.dismiss_onboarding();
                }
            }
        }
        Ok(Flow::Continue)
    }

    async fn mouse_left_down(
        &mut self,
        mouse: MouseEvent,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<()> {
        let area_width = term.size()?.width;
        if let Some(menu) = &mut self.menu {
            if let Some(selected) = mode::menu_hit(menu, mouse.column, mouse.row, area_width) {
                menu.selected = selected;
                self.execute_menu(writer).await?;
            } else {
                self.menu = None;
            }
            return Ok(());
        }
        let size = term.size()?;
        let frame_area = Rect::new(0, 0, size.width, size.height);
        let content_area = render::content_area(frame_area, self.sidebar_mode, &self.config);
        if mouse.column < content_area.x {
            match self.sidebar_mode {
                SidebarMode::Full => {
                    let model = render::sidebar_rows_for_endpoints(
                        &self.endpoint_layout_rows(),
                        &self.collapsed_by_endpoint,
                        self.config.sidebar_agents_panel,
                        &self.machine_rows(),
                    );
                    let place = render::sidebar_layout(size.height, &model, self.navigate);
                    if let Some((_, row)) = render::sidebar_row_at(&model, &place, mouse.row) {
                        if let Some(target) = row.target.clone() {
                            self.activate_sidebar(writer, target).await?;
                        }
                    }
                }
                SidebarMode::Compact => {
                    let layout = self.layout.as_ref().expect("layout present");
                    if let Some(id) = render::rail_workspace_at(layout, mouse.row) {
                        write(writer, &ClientMessage::SelectWorkspace { id }).await?;
                    }
                }
                SidebarMode::Hidden => {
                    self.sidebar_mode = SidebarMode::Full;
                    self.send_resize(writer, term).await?;
                }
            }
            return Ok(());
        }
        let current = self.layout.as_ref().expect("layout present");
        let rects = render::pane_rects_for(current, content_area);
        if let Some(border) = input::border_at(&rects, mouse.column, mouse.row) {
            write(writer, &ClientMessage::FocusPaneId { id: border.pane }).await?;
            self.drag = Some(DragState {
                direction: border.direction,
                vertical: border.vertical,
                last: if border.vertical {
                    mouse.column
                } else {
                    mouse.row
                },
            });
        } else if mouse.row == 0 && !self.compact_enabled(size.width) {
            if let Some(id) =
                input::tab_at(&render::tab_spans_for(current, content_area), mouse.column)
            {
                write(writer, &ClientMessage::SelectTab { id }).await?;
            }
        } else if let Some((id, (col, row))) = pane_cell_at(&rects, mouse.column, mouse.row) {
            write(writer, &ClientMessage::FocusPaneId { id }).await?;
            if mouse
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER)
            {
                self.clear_selection();
                self.open_link(id, row as usize, col as usize, writer)
                    .await?;
                return Ok(());
            }
            let mode = match self.click_count(mouse.column, mouse.row) {
                2 => SelectionMode::Word,
                3 => SelectionMode::Line,
                _ => SelectionMode::Char,
            };
            let started = self
                .pane_screen(id)
                .map(|screen| Selection::new(id, (row as usize, col as usize), mode, screen));
            self.selection = started;
            self.selecting = self.selection.is_some();
        } else if input::pane_at(&rects, mouse.column, mouse.row).is_none() {
            self.clear_selection();
        }
        Ok(())
    }

    async fn passthrough(
        &mut self,
        mouse: MouseEvent,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<bool> {
        if !self.config.passthrough
            || self.menu.is_some()
            || self.copy.is_some()
            || matches!(mouse.kind, MouseEventKind::Moved)
            || mouse
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER)
        {
            return Ok(false);
        }
        let content = self.content_area(term)?;
        let current = self.layout.as_ref().expect("layout present");
        let rects = render::pane_rects_for(current, content);
        let Some((id, (col, row))) = pane_cell_at(&rects, mouse.column, mouse.row) else {
            return Ok(false);
        };
        let Some(pane) = current.panes.iter().find(|pane| pane.id == id) else {
            return Ok(false);
        };
        if !pane_consumes_mouse(
            mouse.kind,
            mouse.modifiers,
            pane.screen.mouse_reporting,
            pane.scroll_offset,
        ) {
            return Ok(false);
        }
        let bytes = selection::sgr_mouse(mouse.kind, mouse.modifiers, col, row);
        write(writer, &ClientMessage::SendToPane { id, bytes }).await?;
        Ok(true)
    }

    fn drag_selection(&mut self, mouse: MouseEvent, term: &mut Term) -> Result<()> {
        let content = self.content_area(term)?;
        let Some(mut selection) = self.selection.take() else {
            self.selecting = false;
            return Ok(());
        };
        let current = self.layout.as_ref().expect("layout present");
        let rect = render::pane_rects_for(current, content)
            .into_iter()
            .find(|(id, _)| *id == selection.pane)
            .map(|(_, rect)| rect);
        if let Some((col, row)) = rect.map(|rect| clamped_cell(rect, mouse.column, mouse.row)) {
            if let Some(screen) = self.pane_screen(selection.pane) {
                selection.set_head((row as usize, col as usize), screen);
            }
        }
        self.selection = Some(selection);
        Ok(())
    }

    fn finish_selection(&mut self, term: Option<&mut Term>) -> Result<()> {
        self.selecting = false;
        let Some(selection) = self.selection.clone() else {
            return Ok(());
        };
        if selection.is_click() {
            self.selection = None;
            return Ok(());
        }
        let text = match self.pane_screen(selection.pane) {
            Some(screen) => selection.text(screen),
            None => String::new(),
        };
        if text.is_empty() {
            self.selection = None;
            return Ok(());
        }
        self.paste_buffer = text.clone();
        self.selected_text = Some((self.selected_endpoint.clone(), selection.pane, text.clone()));
        if self.config.copy_on_select {
            let term = term.ok_or_else(|| anyhow!("terminal unavailable for selection copy"))?;
            let (payload, truncated) = mode::osc52(&text);
            execute!(term.backend_mut(), crossterm::style::Print(payload))?;
            term.backend_mut().flush()?;
            self.set_note(if truncated {
                " copied (truncated to 100KB)"
            } else {
                " copied"
            });
        }
        Ok(())
    }

    fn click_count(&mut self, column: u16, row: u16) -> u8 {
        let now = Instant::now();
        let count = match self.last_click {
            Some((at, last_column, last_row, count))
                if last_column == column
                    && last_row == row
                    && now.duration_since(at) < MULTI_CLICK =>
            {
                (count + 1).min(3)
            }
            _ => 1,
        };
        self.last_click = Some((now, column, row, count));
        count
    }

    async fn open_link(
        &mut self,
        pane: PaneId,
        row: usize,
        col: usize,
        writer: &mut Router,
    ) -> Result<()> {
        let url = self
            .pane_screen(pane)
            .and_then(|screen| selection::link_at(screen, row, col));
        let Some(url) = url else {
            self.set_note(" no link here");
            return Ok(());
        };
        if !self.remote_endpoint {
            match crate::plugins::link_handler(&url) {
                Ok(Some((plugin, handler, action))) => {
                    let context = self.plugin_context(Some(url.clone()));
                    if context.supports(&action) {
                        if action.pane {
                            let workspace = context.workspace.clone().unwrap_or_default();
                            let focused = context.pane.clone().unwrap_or_default();
                            let command = crate::plugins::pane_command(
                                &plugin.manifest.id,
                                &plugin.installed.path,
                                &action.command,
                                Some(&action.id),
                                &workspace,
                                &focused,
                            );
                            write(
                                writer,
                                &ClientMessage::NewPane {
                                    workspace: None,
                                    tab: None,
                                    split: None,
                                    command: Some(command),
                                    name: Some(format!(
                                        "plugin · {} · {}",
                                        plugin.manifest.id, action.name
                                    )),
                                    context: Some(Box::new(context)),
                                },
                            )
                            .await?;
                            self.set_note(format!(" plugin {} handling {}", handler.title, url));
                            return Ok(());
                        }
                        let session = self.session_name.clone();
                        let socket = self.socket.clone();
                        let results = self.plugin_result_tx.clone();
                        let plugin_id = plugin.manifest.id.clone();
                        let action_id = action.id.clone();
                        tokio::spawn(async move {
                            let message = match crate::plugins::run_action_with_context(
                                &plugin,
                                &action,
                                &context,
                                &session,
                                &socket,
                                Duration::from_secs(30),
                            )
                            .await
                            {
                                Ok(status) if status.success() => {
                                    format!(" plugin {plugin_id}/{action_id} complete")
                                }
                                Ok(status) => {
                                    format!(" plugin {plugin_id}/{action_id} failed: {status}")
                                }
                                Err(error) => {
                                    format!(" plugin {plugin_id}/{action_id} failed: {error}")
                                }
                            };
                            let _ = results.send(message);
                        });
                        self.set_note(format!(" plugin {} handling {}", handler.title, url));
                        return Ok(());
                    }
                }
                Err(error) => self.set_note(format!(" plugin URL handler unavailable: {error}")),
                Ok(None) => {}
            }
        }
        let spawned = Command::new(&self.config.link_command)
            .arg(&url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match spawned {
            Ok(child) => {
                drop(child);
                self.set_note(format!(" opened {url}"));
            }
            Err(error) => self.set_note(format!(" open failed: {error}")),
        }
        Ok(())
    }

    fn pane_screen(&self, pane: PaneId) -> Option<&Screen> {
        self.layout
            .as_ref()?
            .panes
            .iter()
            .find(|candidate| candidate.id == pane)
            .map(|candidate| &candidate.screen)
    }

    fn clear_selection(&mut self) {
        self.selection = None;
        self.selecting = false;
    }

    async fn settings_mouse(
        &mut self,
        mouse: MouseEvent,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<()> {
        if !matches!(
            mouse.kind,
            MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Down(MouseButton::Right)
        ) {
            return Ok(());
        }
        let size = term.size()?;
        let area = Rect::new(0, 0, size.width, size.height);
        let menu = self.settings.as_ref().expect("settings overlay open");
        let row = matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
            .then(|| overlay::row_at(area, menu, mouse.column, mouse.row))
            .flatten();
        match row {
            Some(index) => {
                if let Some(menu) = &mut self.settings {
                    menu.selected = index;
                }
                self.handle_settings_key(KeyEvent::from(KeyCode::Enter), writer, term)
                    .await?;
            }
            None => self.settings = None,
        }
        Ok(())
    }

    async fn picker_mouse(
        &mut self,
        mouse: MouseEvent,
        writer: &mut Router,
        term: &mut Term,
    ) -> Result<()> {
        if !matches!(
            mouse.kind,
            MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Down(MouseButton::Right)
        ) {
            return Ok(());
        }
        let size = term.size()?;
        let area = Rect::new(0, 0, size.width, size.height);
        let overlay = &self.picker.as_ref().expect("picker open").overlay;
        let row = matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
            .then(|| overlay::row_at(area, overlay, mouse.column, mouse.row))
            .flatten();
        match row {
            Some(index) => {
                if let Some(picker) = &mut self.picker {
                    picker.overlay.selected = index;
                }
                self.handle_picker_key(KeyEvent::from(KeyCode::Enter), writer)
                    .await?;
            }
            None => self.picker = None,
        }
        Ok(())
    }

    fn mouse_right_down(&mut self, mouse: MouseEvent, term: &mut Term) -> Result<()> {
        let size = term.size()?;
        let content = render::content_area(
            Rect::new(0, 0, size.width, size.height),
            self.sidebar_mode,
            &self.config,
        );
        let in_sidebar = mouse.column < content.x;
        let target = if in_sidebar && self.sidebar_mode == SidebarMode::Full {
            let model = render::sidebar_rows_for_endpoints(
                &self.endpoint_layout_rows(),
                &self.collapsed_by_endpoint,
                self.config.sidebar_agents_panel,
                &self.machine_rows(),
            );
            let place = render::sidebar_layout(size.height, &model, self.navigate);
            render::sidebar_row_at(&model, &place, mouse.row)
                .and_then(|(_, row)| row.target.clone())
                .and_then(|target| match target {
                    render::SidebarTarget::Endpoint(_) | render::SidebarTarget::Scoped(_, _) => {
                        None
                    }
                    render::SidebarTarget::Workspace(id) => Some(mode::MenuTarget::Workspace(id)),
                    render::SidebarTarget::Tab(id) => Some(mode::MenuTarget::Tab(id)),
                    render::SidebarTarget::Pane(id) => Some(mode::MenuTarget::Pane(id)),
                })
        } else if in_sidebar && self.sidebar_mode == SidebarMode::Compact {
            let layout = self.layout.as_ref().expect("layout present");
            render::rail_workspace_at(layout, mouse.row).map(mode::MenuTarget::Workspace)
        } else {
            let current = self.layout.as_ref().expect("layout present");
            input::pane_at(
                &render::pane_rects_for(current, content),
                mouse.column,
                mouse.row,
            )
            .map(mode::MenuTarget::Pane)
        };
        self.menu = target.map(|target| mode::Menu {
            target,
            x: mouse.column,
            y: mouse.row,
            selected: 0,
        });
        Ok(())
    }

    async fn activate_sidebar(
        &mut self,
        writer: &mut Router,
        target: render::SidebarTarget,
    ) -> Result<()> {
        match target {
            render::SidebarTarget::Endpoint(id) => self.select_endpoint(id, writer),
            render::SidebarTarget::Scoped(endpoint, inner) => {
                self.select_endpoint(endpoint, writer);
                write(writer, &sidebar_message(*inner)).await?;
            }
            target => write(writer, &sidebar_message(target)).await?,
        }
        Ok(())
    }

    async fn execute_menu(&mut self, writer: &mut Router) -> Result<()> {
        let menu = self.menu.take().expect("menu exists");
        if let mode::MenuTarget::Pane(id) = menu.target {
            write(writer, &ClientMessage::FocusPaneId { id }).await?;
        }
        match menu.action() {
            mode::MenuAction::Rename => {
                self.rename = true;
                self.rename_target = Some(menu.target);
            }
            mode::MenuAction::SplitRight => write(writer, &ClientMessage::SplitRight).await?,
            mode::MenuAction::SplitDown => write(writer, &ClientMessage::SplitDown).await?,
            mode::MenuAction::Zoom => write(writer, &ClientMessage::ZoomPane).await?,
            mode::MenuAction::BreakToTab => write(writer, &ClientMessage::BreakPane).await?,
            mode::MenuAction::Equalize => write(writer, &ClientMessage::EqualizeLayout).await?,
            mode::MenuAction::MoveLeft | mode::MenuAction::MoveRight => {
                if let mode::MenuTarget::Tab(id) = menu.target {
                    write(writer, &ClientMessage::SelectTab { id }).await?;
                    let delta = if matches!(menu.action(), mode::MenuAction::MoveLeft) {
                        -1
                    } else {
                        1
                    };
                    write(writer, &ClientMessage::MoveTab { delta }).await?;
                }
            }
            mode::MenuAction::Color => {
                if let mode::MenuTarget::Workspace(id) = menu.target {
                    let color = self.next_workspace_color(id);
                    write(writer, &ClientMessage::SetWorkspaceColor { id, color }).await?;
                }
            }
            mode::MenuAction::Close => {
                let message = match menu.target {
                    mode::MenuTarget::Pane(_) => ClientMessage::ClosePane,
                    mode::MenuTarget::Tab(id) => ClientMessage::CloseTab { id },
                    mode::MenuTarget::Workspace(id) => ClientMessage::CloseWorkspace { id },
                };
                write(writer, &message).await?;
            }
            mode::MenuAction::Help => self.open_help(),
        }
        Ok(())
    }

    fn next_workspace_color(&self, id: WorkspaceId) -> Option<String> {
        let current = self
            .layout
            .as_ref()?
            .workspaces
            .iter()
            .find(|workspace| workspace.id == id)
            .and_then(|workspace| workspace.color.as_deref());
        let index = current
            .and_then(|hex| WORKSPACE_COLORS.iter().position(|preset| *preset == hex))
            .map(|position| (position + 1) % WORKSPACE_COLORS.len())
            .unwrap_or(0);
        Some(WORKSPACE_COLORS[index].to_string())
    }

    fn active_workspace(&self) -> Option<&WorkspaceInfo> {
        self.layout
            .as_ref()?
            .workspaces
            .iter()
            .find(|workspace| workspace.active)
    }

    fn active_tab(&self) -> Option<&SidebarTabInfo> {
        let layout = self.layout.as_ref()?;
        self.active_workspace()?
            .tabs
            .iter()
            .find(|tab| tab.id == layout.active_tab)
    }

    fn plugin_context(&self, clicked_url: Option<String>) -> crate::plugins::InvocationContext {
        let layout = self.layout.as_ref();
        let workspace = self.active_workspace();
        let pane = layout.and_then(|layout| layout.panes.iter().find(|pane| pane.focused));
        crate::plugins::InvocationContext {
            endpoint: match &self.selected_endpoint {
                EndpointId::Local => "local".into(),
                EndpointId::Machine(id) => format!("machine:{id}"),
            },
            workspace: workspace.map(|workspace| workspace.name.clone()),
            workspace_id: workspace.map(|workspace| workspace.id.0.to_string()),
            tab: self.active_tab().map(|tab| tab.name.clone()),
            tab_id: layout.map(|layout| layout.active_tab.0.to_string()),
            pane: pane.map(|pane| pane.id.0.to_string()),
            cwd: pane.and_then(|pane| pane.cwd.clone()),
            selected_text: self.selected_text.as_ref().and_then(
                |(endpoint, selected_pane, text)| {
                    (endpoint == &self.selected_endpoint
                        && pane.is_some_and(|pane| pane.id == *selected_pane))
                    .then(|| text.clone())
                },
            ),
            clicked_url,
        }
    }

    fn content_area(&self, term: &Term) -> Result<Rect> {
        let size = term.size()?;
        Ok(render::content_area(
            Rect::new(0, 0, size.width, size.height),
            self.sidebar_mode,
            &self.config,
        ))
    }
}

fn pane_cell_at(rects: &[(PaneId, Rect)], column: u16, row: u16) -> Option<(PaneId, (u16, u16))> {
    rects.iter().find_map(|(id, rect)| {
        let inner = inner_area(*rect);
        inner
            .contains((column, row).into())
            .then(|| (*id, (column - inner.x, row - inner.y)))
    })
}

fn clamped_cell(rect: Rect, column: u16, row: u16) -> (u16, u16) {
    let inner = inner_area(rect);
    let last_column = inner.width.saturating_sub(1);
    let last_row = inner.height.saturating_sub(1);
    (
        column.saturating_sub(inner.x).min(last_column),
        row.saturating_sub(inner.y).min(last_row),
    )
}

fn inner_area(rect: Rect) -> Rect {
    Rect::new(
        rect.x.saturating_add(1),
        rect.y.saturating_add(1),
        rect.width.saturating_sub(2),
        rect.height.saturating_sub(2),
    )
}

fn wheel_delta(kind: MouseEventKind, lines: i16) -> Option<i16> {
    let lines = lines.max(1);
    match kind {
        MouseEventKind::ScrollUp => Some(lines),
        MouseEventKind::ScrollDown => Some(-lines),
        _ => None,
    }
}

fn is_wheel(kind: MouseEventKind) -> bool {
    wheel_delta(kind, 1).is_some()
}

fn pane_consumes_mouse(
    kind: MouseEventKind,
    modifiers: KeyModifiers,
    mouse_reporting: bool,
    scroll_offset: usize,
) -> bool {
    mouse_reporting
        && !(is_wheel(kind) && (scroll_offset > 0 || modifiers.contains(KeyModifiers::SHIFT)))
}

fn copy_wheel_delta(
    rects: &[(PaneId, Rect)],
    copy_pane: PaneId,
    mouse: MouseEvent,
    lines: i16,
) -> Option<isize> {
    (input::pane_at(rects, mouse.column, mouse.row) == Some(copy_pane))
        .then(|| wheel_delta(mouse.kind, lines))
        .flatten()
        .map(|delta| -(delta as isize))
}

fn set_mouse_capture(term: &mut Term, enabled: bool) -> Result<()> {
    if enabled {
        execute!(term.backend_mut(), event::EnableMouseCapture)?;
    } else {
        execute!(term.backend_mut(), event::DisableMouseCapture)?;
    }
    Ok(())
}

pub fn pane_cols(cols: u16, sidebar_width: u16) -> u16 {
    cols.saturating_sub(sidebar_width).max(1)
}

fn config_collapsed_mode(config: &config::Config) -> SidebarMode {
    match config.sidebar_collapsed {
        config::CollapsedMode::Compact => SidebarMode::Compact,
        config::CollapsedMode::Hidden => SidebarMode::Hidden,
    }
}

fn close_tab_prompt(tab: &SidebarTabInfo) -> Option<String> {
    let working = tab
        .agents
        .iter()
        .filter(|agent| agent.state == AgentStateKind::Working)
        .count();
    (working > 0).then(|| {
        format!(
            "close tab \"{}\" with {working} working {}? y/n",
            tab.name,
            plural(working)
        )
    })
}

fn close_workspace_prompt(workspace: &WorkspaceInfo) -> Option<String> {
    let active = workspace
        .tabs
        .iter()
        .flat_map(|tab| &tab.agents)
        .filter(|agent| {
            matches!(
                agent.state,
                AgentStateKind::Working | AgentStateKind::Blocked
            )
        })
        .count();
    (active > 0).then(|| {
        format!(
            "close workspace \"{}\" with {active} active {}? y/n",
            workspace.name,
            plural(active)
        )
    })
}

fn plural(count: usize) -> &'static str {
    if count == 1 {
        "agent"
    } else {
        "agents"
    }
}

fn parse_workspace_prompt(
    input: &str,
    focused_cwd: Option<&Path>,
    home: Option<&Path>,
) -> (String, Option<PathBuf>) {
    let mut parts = input.split_whitespace();
    let first = parts.next();
    let second = parts.next();
    let is_pathish = |token: &str| token.starts_with('~') || token.contains('/');
    let (name_token, path_token) = match (first, second) {
        (Some(name), Some(path)) => (Some(name), Some(path)),
        (Some(one), None) if is_pathish(one) => (None, Some(one)),
        (Some(one), None) => (Some(one), None),
        (None, _) => (None, None),
    };
    let root = path_token
        .map(|token| expand_tilde(token, home))
        .or_else(|| focused_cwd.map(PathBuf::from));
    let name = name_token
        .map(str::to_owned)
        .or_else(|| {
            root.as_deref()
                .and_then(Path::file_name)
                .and_then(|base| base.to_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "workspace".to_owned());
    (name, root)
}

fn expand_tilde(token: &str, home: Option<&Path>) -> PathBuf {
    match (token.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ if token == "~" => home
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(token)),
        _ => PathBuf::from(token),
    }
}

fn sidebar_message(target: render::SidebarTarget) -> ClientMessage {
    match target {
        render::SidebarTarget::Endpoint(_) | render::SidebarTarget::Scoped(_, _) => {
            unreachable!("endpoint targets are handled before encoding")
        }
        render::SidebarTarget::Workspace(id) => ClientMessage::SelectWorkspace { id },
        render::SidebarTarget::Tab(id) => ClientMessage::SelectTab { id },
        render::SidebarTarget::Pane(id) => ClientMessage::FocusPaneId { id },
    }
}

async fn write(writer: &mut Router, message: &ClientMessage) -> Result<()> {
    if matches!(message, ClientMessage::SetTerminalColors { .. }) {
        writer.broadcast(message.clone());
        Ok(())
    } else {
        writer.send(message.clone())
    }
}

fn note_color(theme: &config::Theme, state: AgentStateKind) -> Color {
    match state {
        AgentStateKind::Blocked => theme.blocked,
        AgentStateKind::Working => theme.working,
        AgentStateKind::Done => theme.done,
        AgentStateKind::Idle | AgentStateKind::Unknown => theme.idle,
    }
}

fn spawn_sound(command: &str) {
    let _ = Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn bytes(k: KeyEvent) -> Option<Vec<u8>> {
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    let mut b = match k.code {
        KeyCode::Char(c) if k.modifiers.contains(KeyModifiers::CONTROL) => {
            vec![(c.to_ascii_lowercase() as u8) & 0x1f]
        }
        KeyCode::Char(c) if k.modifiers.contains(KeyModifiers::SHIFT) && c.is_alphabetic() => {
            c.to_uppercase().collect::<String>().into_bytes()
        }
        KeyCode::Char(c) => c.to_string().into_bytes(),
        code => crate::keys::from_code(code)?.to_vec(),
    };
    if alt {
        b.insert(0, 27)
    }
    Some(b)
}

pub fn bytes_for_mode(k: KeyEvent, modes: KeyboardModes) -> Option<Vec<u8>> {
    let functional = kitty_functional_key(k.code).is_some();
    let disambiguated = modes.kitty_flags & 1 != 0
        && match k.code {
            KeyCode::Esc => true,
            KeyCode::Char(_) => k
                .modifiers
                .intersects(KeyModifiers::ALT | KeyModifiers::CONTROL),
            _ => false,
        };
    if k.kind == KeyEventKind::Release
        && (modes.kitty_flags & 2 == 0 || !(functional || disambiguated))
    {
        return None;
    }
    if modes.kitty_flags & 1 != 0 || (modes.kitty_flags & 2 != 0 && functional) {
        let code = match k.code {
            KeyCode::Char(c) => c as u32,
            KeyCode::Enter => 13,
            KeyCode::Tab => 9,
            KeyCode::Backspace => 127,
            KeyCode::Esc => 27,
            KeyCode::Up | KeyCode::Down | KeyCode::Right | KeyCode::Left => 0,
            _ if kitty_functional_key(k.code).is_some() => 0,
            _ if k.kind == KeyEventKind::Release => return None,
            _ => return bytes(k),
        };
        let encoded = functional
            || match k.code {
                KeyCode::Char(_) => k
                    .modifiers
                    .intersects(KeyModifiers::ALT | KeyModifiers::CONTROL),
                KeyCode::Esc => true,
                _ => !k.modifiers.is_empty(),
            };
        if !encoded && k.kind != KeyEventKind::Release {
            return bytes(k);
        }
        let mut modifier = 1;
        if k.modifiers.contains(KeyModifiers::SHIFT) {
            modifier += 1;
        }
        if k.modifiers.contains(KeyModifiers::ALT) {
            modifier += 2;
        }
        if k.modifiers.contains(KeyModifiers::CONTROL) {
            modifier += 4;
        }
        let event = if modes.kitty_flags & 2 == 0 {
            ""
        } else {
            match k.kind {
                KeyEventKind::Press => "",
                KeyEventKind::Repeat => ":2",
                KeyEventKind::Release => ":3",
            }
        };
        if let Some((number, final_byte)) = kitty_functional_key(k.code) {
            return Some(format!("\x1b[{number};{modifier}{event}{final_byte}").into_bytes());
        }
        return Some(format!("\x1b[{code};{modifier}{event}u").into_bytes());
    }
    let modify_other_keys = match modes.modify_other_keys {
        1 => k.modifiers.contains(KeyModifiers::ALT),
        2 => !k.modifiers.is_empty(),
        _ => false,
    };
    if modify_other_keys {
        if let Some(c) = match k.code {
            KeyCode::Char(c) => Some(c as u32),
            KeyCode::Enter => Some(13),
            _ => None,
        } {
            let mut modifier = 1;
            if k.modifiers.contains(KeyModifiers::SHIFT) {
                modifier += 1;
            }
            if k.modifiers.contains(KeyModifiers::ALT) {
                modifier += 2;
            }
            if k.modifiers.contains(KeyModifiers::CONTROL) {
                modifier += 4;
            }
            return Some(format!("\x1b[27;{modifier};{c}~").into_bytes());
        }
    }
    bytes(k)
}

fn kitty_functional_key(code: KeyCode) -> Option<(u8, char)> {
    Some(match code {
        KeyCode::Up => (1, 'A'),
        KeyCode::Down => (1, 'B'),
        KeyCode::Right => (1, 'C'),
        KeyCode::Left => (1, 'D'),
        KeyCode::Home => (1, 'H'),
        KeyCode::End => (1, 'F'),
        KeyCode::Insert => (2, '~'),
        KeyCode::Delete => (3, '~'),
        KeyCode::PageUp => (5, '~'),
        KeyCode::PageDown => (6, '~'),
        KeyCode::F(1) => (1, 'P'),
        KeyCode::F(2) => (1, 'Q'),
        KeyCode::F(3) => (1, 'R'),
        KeyCode::F(4) => (1, 'S'),
        KeyCode::F(5) => (15, '~'),
        KeyCode::F(6) => (17, '~'),
        KeyCode::F(7) => (18, '~'),
        KeyCode::F(8) => (19, '~'),
        KeyCode::F(9) => (20, '~'),
        KeyCode::F(10) => (21, '~'),
        KeyCode::F(11) => (23, '~'),
        KeyCode::F(12) => (24, '~'),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enhanced_keyboard_encodes_shift_enter_and_event_types() {
        let modes = KeyboardModes {
            kitty_flags: 3,
            modify_other_keys: 0,
        };
        let shift_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT);
        assert_eq!(
            bytes_for_mode(shift_enter, modes),
            Some(b"\x1b[13;2u".to_vec())
        );
        let repeat =
            KeyEvent::new_with_kind(KeyCode::Enter, KeyModifiers::SHIFT, KeyEventKind::Repeat);
        assert_eq!(
            bytes_for_mode(repeat, modes),
            Some(b"\x1b[13;2:2u".to_vec())
        );
        let release =
            KeyEvent::new_with_kind(KeyCode::Enter, KeyModifiers::SHIFT, KeyEventKind::Release);
        assert_eq!(bytes_for_mode(release, modes), None);
        let ctrl_release = KeyEvent::new_with_kind(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL,
            KeyEventKind::Release,
        );
        assert_eq!(
            bytes_for_mode(ctrl_release, modes),
            Some(b"\x1b[99;5:3u".to_vec())
        );
        assert_eq!(
            bytes_for_mode(
                ctrl_release,
                KeyboardModes {
                    kitty_flags: 1,
                    modify_other_keys: 0,
                },
            ),
            None
        );
        assert_eq!(
            bytes_for_mode(
                release,
                KeyboardModes {
                    kitty_flags: 1,
                    modify_other_keys: 0
                }
            ),
            None
        );
    }

    #[test]
    fn kitty_arrows_use_the_functional_csi_form() {
        let modes = KeyboardModes {
            kitty_flags: 3,
            modify_other_keys: 0,
        };
        assert_eq!(
            bytes_for_mode(KeyEvent::new(KeyCode::Up, KeyModifiers::CONTROL), modes),
            Some(b"\x1b[1;5A".to_vec())
        );
        assert_eq!(
            bytes_for_mode(
                KeyEvent::new_with_kind(KeyCode::Left, KeyModifiers::NONE, KeyEventKind::Release),
                modes,
            ),
            Some(b"\x1b[1;1:3D".to_vec())
        );
    }

    #[test]
    fn kitty_functional_keys_keep_modifiers_and_event_types() {
        let modes = KeyboardModes {
            kitty_flags: 3,
            modify_other_keys: 0,
        };
        assert_eq!(
            bytes_for_mode(KeyEvent::new(KeyCode::Home, KeyModifiers::CONTROL), modes),
            Some(b"\x1b[1;5H".to_vec())
        );
        assert_eq!(
            bytes_for_mode(
                KeyEvent::new_with_kind(KeyCode::Delete, KeyModifiers::ALT, KeyEventKind::Release),
                modes,
            ),
            Some(b"\x1b[3;3:3~".to_vec())
        );
        assert_eq!(
            bytes_for_mode(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT), modes),
            Some(b"\x1b[15;2~".to_vec())
        );
    }

    #[test]
    fn kitty_unmodified_functional_keys_preserve_repeat_events() {
        for flags in [2, 3] {
            let modes = KeyboardModes {
                kitty_flags: flags,
                modify_other_keys: 0,
            };
            for (code, expected) in [
                (KeyCode::Up, "\x1b[1;1:2A"),
                (KeyCode::Home, "\x1b[1;1:2H"),
                (KeyCode::F(1), "\x1b[1;1:2P"),
                (KeyCode::Delete, "\x1b[3;1:2~"),
            ] {
                assert_eq!(
                    bytes_for_mode(
                        KeyEvent::new_with_kind(code, KeyModifiers::NONE, KeyEventKind::Repeat),
                        modes,
                    ),
                    Some(expected.as_bytes().to_vec()),
                );
            }
        }
    }

    #[test]
    fn kitty_text_and_legacy_control_releases_do_not_type_twice() {
        for flags in [0, 1, 2, 3] {
            let modes = KeyboardModes {
                kitty_flags: flags,
                modify_other_keys: 0,
            };
            for (code, modifiers) in [
                (KeyCode::Char('A'), KeyModifiers::SHIFT),
                (KeyCode::Char('x'), KeyModifiers::NONE),
                (KeyCode::Enter, KeyModifiers::SHIFT),
                (KeyCode::Tab, KeyModifiers::CONTROL),
                (KeyCode::Backspace, KeyModifiers::ALT),
            ] {
                assert_eq!(
                    bytes_for_mode(
                        KeyEvent::new_with_kind(code, modifiers, KeyEventKind::Release),
                        modes,
                    ),
                    None,
                );
            }
            if flags != 3 {
                assert_eq!(
                    bytes_for_mode(
                        KeyEvent::new_with_kind(
                            KeyCode::Char('c'),
                            KeyModifiers::CONTROL,
                            KeyEventKind::Release,
                        ),
                        modes,
                    ),
                    None,
                );
            }
        }
    }

    #[test]
    fn event_types_without_disambiguation_do_not_duplicate_legacy_input() {
        let modes = KeyboardModes {
            kitty_flags: 2,
            modify_other_keys: 0,
        };
        let press = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE);
        let release = KeyEvent::new_with_kind(
            KeyCode::Char('x'),
            KeyModifiers::NONE,
            KeyEventKind::Release,
        );
        assert_eq!(bytes_for_mode(press, modes), Some(b"x".to_vec()));
        assert_eq!(bytes_for_mode(release, modes), None);
    }

    #[test]
    fn modify_other_keys_preserves_legacy_level_one_behavior() {
        let alt = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT);
        let shift = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::SHIFT);
        assert_eq!(
            bytes_for_mode(
                alt,
                KeyboardModes {
                    kitty_flags: 0,
                    modify_other_keys: 1
                }
            ),
            Some(b"\x1b[27;3;120~".to_vec())
        );
        assert_eq!(
            bytes_for_mode(
                shift,
                KeyboardModes {
                    kitty_flags: 0,
                    modify_other_keys: 1
                }
            ),
            Some(b"X".to_vec())
        );
    }

    #[test]
    fn shift_on_a_base_letter_recovers_the_typed_capital() {
        let shifted = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::SHIFT);
        assert_eq!(bytes(shifted), Some(b"A".to_vec()));
        assert_eq!(
            bytes_for_mode(shifted, KeyboardModes::default()),
            Some(b"A".to_vec())
        );
        let punct = KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE);
        assert_eq!(bytes(punct), Some(b"?".to_vec()));
    }

    #[test]
    fn auto_hide_collapses_at_80_columns_and_restores_when_widened() {
        let mut config = config::Config::default();
        config.copy_on_select = false;
        let mut app = App::new(&config, "work", PathBuf::from("/tmp/kodade-test.sock"));
        app.apply_auto_hide(80);
        assert_eq!(app.sidebar_mode, SidebarMode::Compact);
        assert!(app.auto_hidden);
        app.apply_auto_hide(120);
        assert_eq!(app.sidebar_mode, SidebarMode::Full);
        assert!(!app.auto_hidden);
    }

    #[test]
    fn compact_view_auto_projects_only_narrow_terminals() {
        let mut config = config::Config::default();
        let app = App::new(
            &config,
            "compact-test",
            PathBuf::from("/tmp/kodade-test.sock"),
        );
        assert!(app.compact_enabled(config::COMPACT_VIEW_AUTO_BELOW - 1));
        assert!(!app.compact_enabled(config::COMPACT_VIEW_AUTO_BELOW));
        config.compact_view = config::CompactViewMode::On;
        let app = App::new(
            &config,
            "compact-test",
            PathBuf::from("/tmp/kodade-test.sock"),
        );
        assert!(app.compact_enabled(200));
        config.compact_view = config::CompactViewMode::Off;
        let app = App::new(
            &config,
            "compact-test",
            PathBuf::from("/tmp/kodade-test.sock"),
        );
        assert!(!app.compact_enabled(1));
    }

    #[test]
    fn local_app_sidebar_has_one_workspace_heading() {
        let config = config::Config::default();
        let mut app = App::new(&config, "work", PathBuf::from("/tmp/kodade-test.sock"));
        app.endpoints.update(&EndpointId::Local);
        app.endpoint_layouts
            .insert(EndpointId::Local, layout_named(&["project"]));
        let rows = app.sidebar_flat();
        assert_eq!(
            rows.iter().filter(|row| row.label == "workspaces").count(),
            1
        );
        assert!(!rows
            .iter()
            .any(|row| row.label == "machines" || row.label == "Local workspaces"));
        assert!(rows.iter().any(|row| row.label.contains("project")));
    }

    #[test]
    fn sidebar_toggle_cycles_full_compact_hidden() {
        let config = config::Config::default();
        let mut app = App::new(&config, "work", PathBuf::from("/tmp/kodade-test.sock"));
        assert_eq!(app.sidebar_mode, SidebarMode::Full);
        app.sidebar_mode = app.sidebar_mode.next();
        assert_eq!(app.sidebar_mode, SidebarMode::Compact);
        app.sidebar_mode = app.sidebar_mode.next();
        assert_eq!(app.sidebar_mode, SidebarMode::Hidden);
        app.sidebar_mode = app.sidebar_mode.next();
        assert_eq!(app.sidebar_mode, SidebarMode::Full);
    }

    #[test]
    fn onboarding_only_offers_on_the_first_plain_shell_snapshot() {
        let mut plain = layout_named(&["work"]);
        plain.tabs = vec![kodade_cli_proto::TabInfo {
            id: kodade_cli_proto::TabId(1),
            name: "shell".into(),
            active: true,
            state: AgentStateKind::Idle,
        }];
        plain.panes = vec![kodade_cli_proto::PaneSnapshot {
            id: PaneId(1),
            title: "zsh".into(),
            focused: true,
            scroll_offset: 0,
            screen: Screen::default(),
            agent: None,
            agent_generation: 0,
            activity_revision: 0,
            state: AgentStateKind::Idle,
            state_reason: String::new(),
            state_age_secs: 0,
            cwd: None,
        }];
        assert!(should_offer_onboarding(&plain));
        plain.panes[0].agent = Some("Codex".into());
        assert!(!should_offer_onboarding(&plain));
        plain.panes[0].agent = None;
        plain.restored = true;
        assert!(!should_offer_onboarding(&plain));
    }

    #[test]
    fn eligible_welcome_is_not_persisted_until_dismissed() {
        let config = config::Config::default();
        let mut app = App::new(
            &config,
            "welcome-test",
            PathBuf::from("/tmp/kodade-test.sock"),
        );
        app.ui_state.onboarding_seen = false;
        app.onboarding_decided = false;
        let mut plain = layout_named(&["work"]);
        plain.tabs = vec![kodade_cli_proto::TabInfo {
            id: kodade_cli_proto::TabId(1),
            name: "shell".into(),
            active: true,
            state: AgentStateKind::Idle,
        }];
        plain.panes = vec![kodade_cli_proto::PaneSnapshot {
            id: PaneId(1),
            title: "zsh".into(),
            focused: true,
            scroll_offset: 0,
            screen: Screen::default(),
            agent: None,
            agent_generation: 0,
            activity_revision: 0,
            state: AgentStateKind::Idle,
            state_reason: String::new(),
            state_age_secs: 0,
            cwd: None,
        }];
        app.handle_layout(plain);
        assert!(matches!(app.center, Some(CenterOverlay::Welcome(_))));
        assert!(app.onboarding_decided);
        assert!(!app.ui_state.onboarding_seen);
    }

    #[tokio::test]
    async fn palette_activation_sends_agent_and_shell_and_propagates_detach() {
        let config = config::Config::default();
        let mut app = App::new(
            &config,
            "palette-test",
            PathBuf::from("/tmp/kodade-test.sock"),
        );
        let mut term = Terminal::with_options(
            CrosstermBackend::new(std::io::stdout()),
            ratatui::TerminalOptions {
                viewport: ratatui::Viewport::Fixed(Rect::new(0, 0, 120, 30)),
            },
        )
        .unwrap();

        let (mut writer, mut daemon) = test_router();
        assert_eq!(
            app.activate_palette(
                palette::PaletteTarget::Agent {
                    name: "Codex".into(),
                    command: vec!["codex".into()],
                },
                &mut writer,
                &mut term,
            )
            .await
            .unwrap(),
            Flow::Continue
        );
        let message = daemon.recv().await.unwrap();
        assert!(matches!(
            message,
            ClientMessage::NewPane { command: Some(command), name: Some(name), .. }
                if command == vec!["codex"] && name == "Codex"
        ));

        let (mut writer, mut daemon) = test_router();
        app.activate_palette(palette::PaletteTarget::Shell, &mut writer, &mut term)
            .await
            .unwrap();
        let message = daemon.recv().await.unwrap();
        assert!(matches!(
            message,
            ClientMessage::NewPane {
                command: None,
                name: None,
                ..
            }
        ));

        assert_eq!(
            app.activate_palette(
                palette::PaletteTarget::Action(config::Action::Detach),
                &mut writer,
                &mut term,
            )
            .await
            .unwrap(),
            Flow::Detach
        );
    }

    #[tokio::test]
    async fn modal_paste_filters_the_palette_without_writing_to_the_daemon() {
        let config = config::Config::default();
        let mut app = App::new(
            &config,
            "paste-test",
            PathBuf::from("/tmp/kodade-test.sock"),
        );
        app.center = Some(CenterOverlay::Palette(palette::Palette::new(&config)));
        let (mut writer, mut daemon) = test_router();

        app.handle_paste_event("codex".into(), &mut writer)
            .await
            .unwrap();
        let CenterOverlay::Palette(palette) = app.center.as_ref().unwrap() else {
            panic!("palette remains open")
        };
        assert_eq!(palette.overlay.filter.as_deref(), Some("codex"));
        assert!(matches!(
            palette.current_target(),
            Some(palette::PaletteTarget::Agent { .. })
        ));
        assert!(daemon.try_recv().is_err());
    }

    #[tokio::test]
    async fn large_paste_arrives_complete_and_in_order_through_a_small_queue() {
        let config = config::Config::default();
        let mut app = App::new(&config, "paste-big", PathBuf::from("/tmp/kodade-test.sock"));
        let (mut writer, mut daemon) = test_router();
        let text: String = (0..paste::CHUNK_SIZE * 24)
            .map(|index| char::from(b'a' + (index % 26) as u8))
            .collect();
        let consumer = tokio::spawn(async move {
            let mut received = Vec::new();
            while let Some(message) = daemon.recv().await {
                let ClientMessage::Input { bytes } = message else {
                    panic!("only input expected")
                };
                received.extend(bytes);
                tokio::task::yield_now().await;
            }
            received
        });

        app.handle_paste(text.clone(), &mut writer).await.unwrap();
        drop(writer);

        let received = consumer.await.unwrap();
        let expected = paste::wrap(&text, false);
        assert!(
            received == expected,
            "received {} bytes, expected {}",
            received.len(),
            expected.len()
        );
    }

    #[tokio::test]
    async fn state_write_failure_shows_a_notice_and_the_ui_keeps_running() {
        let config = config::Config::default();
        let mut app = App::new(
            &config,
            "state-fail",
            PathBuf::from("/tmp/kodade-test.sock"),
        );
        let (mut writer, _daemon) = test_router();
        assert!(app.note().is_none());

        app.report_state_write(Err(std::io::Error::other("read-only file system")));

        let (text, color) = app.note().expect("failure is reported");
        assert!(text.contains("could not save UI state"), "{text}");
        assert!(text.contains("read-only file system"), "{text}");
        assert_eq!(color, app.theme.blocked);
        app.handle_paste_event("still typing".into(), &mut writer)
            .await
            .expect("the UI keeps handling input");
        app.report_state_write(Ok(()));
    }

    #[tokio::test]
    async fn keyboard_palette_selection_propagates_detach() {
        let config = config::Config::default();
        let mut app = App::new(&config, "key-test", PathBuf::from("/tmp/kodade-test.sock"));
        let mut palette = palette::Palette::new(&config);
        palette.overlay.filter = Some("detach".into());
        palette.apply_filter();
        app.center = Some(CenterOverlay::Palette(palette));
        let (mut writer, _daemon) = test_router();
        let mut term = Terminal::with_options(
            CrosstermBackend::new(std::io::stdout()),
            ratatui::TerminalOptions {
                viewport: ratatui::Viewport::Fixed(Rect::new(0, 0, 120, 30)),
            },
        )
        .unwrap();

        assert_eq!(
            app.handle_center_key(KeyEvent::from(KeyCode::Enter), &mut writer, &mut term)
                .await
                .unwrap(),
            Flow::Detach
        );
    }

    fn test_router() -> (Router, mpsc::Receiver<ClientMessage>) {
        let (tx, rx) = mpsc::channel(8);
        let mut router = Router::new(EndpointId::Local);
        router.register(EndpointId::Local, tx);
        router.mark_online(EndpointId::Local);
        (router, rx)
    }

    fn keyboard_layout(pane: PaneId, keyboard: KeyboardModes) -> LayoutSnapshot {
        let mut layout = layout_named(&["keyboard"]);
        layout.tabs = vec![kodade_cli_proto::TabInfo {
            id: kodade_cli_proto::TabId(1),
            name: "shell".into(),
            active: true,
            state: AgentStateKind::Idle,
        }];
        layout.tree = kodade_cli_proto::LayoutTree::Leaf { pane };
        layout.panes = vec![kodade_cli_proto::PaneSnapshot {
            id: pane,
            title: "shell".into(),
            focused: true,
            scroll_offset: 0,
            screen: Screen {
                keyboard,
                ..Screen::default()
            },
            agent: Some("shell".into()),
            agent_generation: 0,
            activity_revision: 0,
            state: AgentStateKind::Idle,
            state_reason: String::new(),
            state_age_secs: 0,
            cwd: None,
        }];
        layout
    }

    #[tokio::test]
    async fn key_release_stays_with_the_pane_that_received_its_press() {
        let config = config::Config::default();
        let mut app = App::new(&config, "keyboard-test", PathBuf::from("/tmp/kodade.sock"));
        app.handle_layout(keyboard_layout(
            PaneId(1),
            KeyboardModes {
                kitty_flags: 3,
                modify_other_keys: 0,
            },
        ));
        let (local_tx, mut local_rx) = mpsc::channel(8);
        let (remote_tx, mut remote_rx) = mpsc::channel(8);
        let remote = EndpointId::Machine("other".into());
        let mut writer = Router::new(EndpointId::Local);
        writer.register(EndpointId::Local, local_tx);
        writer.register(remote.clone(), remote_tx);
        writer.mark_online(EndpointId::Local);
        writer.mark_online(remote.clone());
        let mut term = Terminal::with_options(
            CrosstermBackend::new(std::io::stdout()),
            TerminalOptions {
                viewport: Viewport::Fixed(Rect::new(0, 0, 120, 30)),
            },
        )
        .unwrap();
        let press = KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT);
        app.handle_key(press, &mut writer, &mut term).await.unwrap();
        assert_eq!(
            local_rx.recv().await,
            Some(ClientMessage::Input {
                bytes: b"\x1b[1;2A".to_vec()
            })
        );
        app.selected_endpoint = remote;
        app.focused_pane = Some(PaneId(99));
        let release =
            KeyEvent::new_with_kind(KeyCode::Up, KeyModifiers::SHIFT, KeyEventKind::Release);
        app.handle_key(release, &mut writer, &mut term)
            .await
            .unwrap();
        assert_eq!(
            local_rx.recv().await,
            Some(ClientMessage::SendToPane {
                id: PaneId(1),
                bytes: b"\x1b[1;2:3A".to_vec()
            })
        );
        assert!(remote_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn prefix_press_and_release_are_both_swallowed() {
        let config = config::Config::default();
        let mut app = App::new(&config, "keyboard-test", PathBuf::from("/tmp/kodade.sock"));
        app.handle_layout(keyboard_layout(
            PaneId(1),
            KeyboardModes {
                kitty_flags: 3,
                modify_other_keys: 0,
            },
        ));
        app.prefix = true;
        let (mut writer, mut daemon) = test_router();
        let mut term = Terminal::with_options(
            CrosstermBackend::new(std::io::stdout()),
            TerminalOptions {
                viewport: Viewport::Fixed(Rect::new(0, 0, 120, 30)),
            },
        )
        .unwrap();
        let press = KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT);
        app.handle_key(press, &mut writer, &mut term).await.unwrap();
        let release =
            KeyEvent::new_with_kind(KeyCode::Enter, KeyModifiers::SHIFT, KeyEventKind::Release);
        app.handle_key(release, &mut writer, &mut term)
            .await
            .unwrap();
        assert!(daemon.try_recv().is_err());
    }

    #[tokio::test]
    async fn bare_modifier_press_keeps_prefix_mode_armed() {
        use crossterm::event::ModifierKeyCode;

        let config = config::Config::default();
        let mut app = App::new(&config, "keyboard-test", PathBuf::from("/tmp/kodade.sock"));
        app.handle_layout(keyboard_layout(PaneId(1), KeyboardModes::default()));
        app.prefix = true;
        let (mut writer, mut daemon) = test_router();
        let mut term = Terminal::with_options(
            CrosstermBackend::new(std::io::stdout()),
            TerminalOptions {
                viewport: Viewport::Fixed(Rect::new(0, 0, 120, 30)),
            },
        )
        .unwrap();
        let shift = KeyEvent::new(
            KeyCode::Modifier(ModifierKeyCode::LeftShift),
            KeyModifiers::SHIFT,
        );
        app.handle_key(shift, &mut writer, &mut term).await.unwrap();
        assert!(app.prefix, "modifier press must not cancel prefix mode");
        let question = KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE);
        app.handle_key(question, &mut writer, &mut term)
            .await
            .unwrap();
        assert!(app.help.is_some(), "prefix ? must open the help overlay");
        assert!(daemon.try_recv().is_err());
    }

    #[tokio::test]
    async fn cached_sidebar_target_routes_colliding_pane_to_owning_endpoint() {
        let config = config::Config::default();
        let mut app = App::new(
            &config,
            "sidebar-route-test",
            PathBuf::from("/tmp/kodade-test.sock"),
        );
        let (local_tx, mut local_rx) = mpsc::channel(8);
        let (remote_tx, mut remote_rx) = mpsc::channel(8);
        let remote = EndpointId::Machine("m1".into());
        let mut router = Router::new(EndpointId::Local);
        router.register(EndpointId::Local, local_tx);
        router.register(remote.clone(), remote_tx);
        router.mark_online(EndpointId::Local);
        router.mark_online(remote.clone());

        app.activate_sidebar(
            &mut router,
            render::SidebarTarget::Scoped(
                remote.clone(),
                Box::new(render::SidebarTarget::Pane(PaneId(1))),
            ),
        )
        .await
        .unwrap();

        assert_eq!(router.selected(), &remote);
        assert_eq!(
            remote_rx.recv().await,
            Some(ClientMessage::FocusPaneId { id: PaneId(1) })
        );
        assert!(local_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn background_notifications_with_colliding_panes_replay_per_endpoint() {
        let config = config::Config::default();
        let mut app = App::new(
            &config,
            "notification-route-test",
            PathBuf::from("/tmp/kodade-test.sock"),
        );
        let remote = EndpointId::Machine("m1".into());
        let mut live = layout_named(&["remote"]);
        live.workspaces[0]
            .tabs
            .push(kodade_cli_proto::SidebarTabInfo {
                id: kodade_cli_proto::TabId(1),
                name: "agents".into(),
                state: AgentStateKind::Blocked,
                agents: vec![kodade_cli_proto::AgentInfo {
                    pane: PaneId(1),
                    name: "agent".into(),
                    state: AgentStateKind::Blocked,
                    state_age_secs: 0,
                    detected: true,
                }],
            });
        app.endpoint_layouts.insert(remote.clone(), live);
        app.endpoint_contexts.insert(
            remote.clone(),
            ("remote".into(), PathBuf::from("/tmp/remote.sock")),
        );
        let notification = Notification {
            pane: PaneId(1),
            workspace: WorkspaceId(1),
            tab: kodade_cli_proto::TabId(1),
            agent: "agent".into(),
            state: AgentStateKind::Blocked,
            seq: 1,
        };
        app.notifier.record_unseen(&notification);
        app.pending_notifications
            .insert(remote.clone(), vec![notification.clone()]);

        let (local_tx, mut local_rx) = mpsc::channel(8);
        let (remote_tx, mut remote_rx) = mpsc::channel(8);
        let mut router = Router::new(EndpointId::Local);
        router.register(EndpointId::Local, local_tx);
        router.register(remote.clone(), remote_tx);
        router.mark_online(EndpointId::Local);
        router.mark_online(remote.clone());

        app.select_endpoint(remote.clone(), &mut router);
        app.notification_jump(&mut router).await.unwrap();
        assert_eq!(
            remote_rx.recv().await,
            Some(ClientMessage::FocusPaneId { id: PaneId(1) })
        );
        assert!(local_rx.try_recv().is_err());

        app.select_endpoint(EndpointId::Local, &mut router);
        app.notification_jump(&mut router).await.unwrap();
        assert_eq!(
            local_rx.recv().await,
            Some(ClientMessage::FocusPaneId { id: PaneId(1) })
        );
    }

    #[tokio::test]
    async fn remote_palette_plugin_action_is_explicitly_local_only() {
        let config = config::Config::default();
        let mut app = App::new(&config, "remote", PathBuf::from("/tmp/kodade-test.sock"));
        app.set_remote_endpoint(true);
        let mut term = Terminal::with_options(
            CrosstermBackend::new(std::io::stdout()),
            TerminalOptions {
                viewport: Viewport::Fixed(Rect::new(0, 0, 80, 24)),
            },
        )
        .unwrap();
        let (mut writer, mut daemon) = test_router();
        app.activate_palette(
            palette::PaletteTarget::PluginAction {
                plugin: "demo".into(),
                directory: PathBuf::from("/tmp"),
                action: "run".into(),
                command: "false".into(),
                pane: false,
            },
            &mut writer,
            &mut term,
        )
        .await
        .unwrap();
        assert!(app.note().unwrap().0.contains("local-only"));
        assert!(daemon.try_recv().is_err());
    }

    fn layout_named(names: &[&str]) -> LayoutSnapshot {
        let workspaces = names
            .iter()
            .enumerate()
            .map(|(i, name)| WorkspaceInfo {
                id: kodade_cli_proto::WorkspaceId(i as u64 + 1),
                name: (*name).into(),
                active: i == 0,
                state: AgentStateKind::Idle,
                root: None,
                color: None,
                branch: None,
                parent: None,
                tabs: Vec::new(),
            })
            .collect();
        LayoutSnapshot {
            active_workspace: kodade_cli_proto::WorkspaceId(1),
            active_tab: kodade_cli_proto::TabId(1),
            workspaces,
            tabs: Vec::new(),
            tree: kodade_cli_proto::LayoutTree::Leaf { pane: PaneId(1) },
            panes: Vec::new(),
            zoomed: false,
            restored: false,
        }
    }

    #[tokio::test]
    async fn configured_command_starts_without_blocking_the_tui() {
        let config = config::Config::default();
        let mut app = App::new(
            &config,
            "command-test",
            PathBuf::from("/tmp/kodade-test.sock"),
        );
        let (mut writer, mut daemon) = test_router();
        app.run_configured_command(
            config::ConfiguredCommand {
                label: "fixture".into(),
                key: "prefix+f".into(),
                command: "true".into(),
                pane: false,
                cwd: None,
                contexts: vec![],
            },
            &mut writer,
        )
        .await
        .unwrap();
        assert!(app.note().unwrap().0.contains("fixture started"));
        assert!(daemon.try_recv().is_err());
    }

    #[test]
    fn mouse_selection_reaches_command_context_only_for_its_endpoint_and_pane() {
        let mut config = config::Config::default();
        config.copy_on_select = false;
        let mut app = App::new(
            &config,
            "selection-test",
            PathBuf::from("/tmp/kodade-test.sock"),
        );
        let screen = Screen {
            contents: "selected".into(),
            rows: vec![vec![kodade_cli_proto::Run {
                text: "selected".into(),
                fg: kodade_cli_proto::CellColor::Default,
                bg: kodade_cli_proto::CellColor::Default,
                attrs: 0,
            }]],
            ..Default::default()
        };
        let mut layout = layout_named(&["work"]);
        layout.tabs = vec![kodade_cli_proto::TabInfo {
            id: kodade_cli_proto::TabId(1),
            name: "tab".into(),
            active: true,
            state: AgentStateKind::Idle,
        }];
        layout.panes = vec![kodade_cli_proto::PaneSnapshot {
            id: PaneId(1),
            title: "shell".into(),
            focused: true,
            scroll_offset: 0,
            screen: screen.clone(),
            agent: None,
            agent_generation: 0,
            activity_revision: 0,
            state: AgentStateKind::Idle,
            state_reason: String::new(),
            state_age_secs: 0,
            cwd: Some(PathBuf::from("/tmp/work")),
        }];
        app.layout = Some(layout);
        let mut selection = Selection::new(PaneId(1), (0, 0), SelectionMode::Char, &screen);
        selection.set_head((0, 7), &screen);
        app.selection = Some(selection);
        app.selecting = true;
        app.finish_selection(None).unwrap();
        assert_eq!(
            app.plugin_context(None).selected_text.as_deref(),
            Some("selected")
        );
        app.selected_endpoint = EndpointId::Machine("other".into());
        assert_eq!(app.plugin_context(None).selected_text, None);
    }

    #[test]
    fn seed_collapsed_reconciles_newly_appearing_workspaces() {
        use kodade_cli_proto::WorkspaceId;
        let config = config::Config::default();
        let mut app = App::new(
            &config,
            "seed-test-session",
            PathBuf::from("/tmp/kodade-test.sock"),
        );
        app.ui_state
            .collapsed
            .insert("seed-test-session".into(), vec!["beta".into()]);
        app.handle_layout(layout_named(&["alpha"]));
        assert!(app.collapsed.is_empty());
        app.handle_layout(layout_named(&["alpha", "beta"]));
        assert!(app.collapsed.contains(&WorkspaceId(2)));
        app.collapsed.remove(&WorkspaceId(2));
        app.handle_layout(layout_named(&["alpha", "beta"]));
        assert!(!app.collapsed.contains(&WorkspaceId(2)));
        app.collapsed.insert(WorkspaceId(2));
        app.handle_layout(layout_named(&["alpha"]));
        assert!(!app.collapsed.contains(&WorkspaceId(2)));
    }

    #[test]
    fn pane_cols_reserve_the_sidebar() {
        let width = render::sidebar_width(SidebarMode::Full, &config::Config::default());
        assert_eq!(pane_cols(100, width), 100 - width.min(100));
        assert_eq!(pane_cols(1, width), 1);
    }

    fn agent(state: AgentStateKind) -> kodade_cli_proto::AgentInfo {
        kodade_cli_proto::AgentInfo {
            pane: PaneId(1),
            name: "claude".into(),
            state,
            state_age_secs: 0,
            detected: true,
        }
    }

    #[test]
    fn close_prompts_appear_only_for_busy_agents() {
        let tab = |states: &[AgentStateKind]| SidebarTabInfo {
            id: kodade_cli_proto::TabId(2),
            name: "agents".into(),
            state: AgentStateKind::Idle,
            agents: states.iter().copied().map(agent).collect(),
        };
        assert_eq!(close_tab_prompt(&tab(&[AgentStateKind::Idle])), None);
        assert_eq!(
            close_tab_prompt(&tab(&[AgentStateKind::Working, AgentStateKind::Working])),
            Some("close tab \"agents\" with 2 working agents? y/n".into())
        );
        let workspace = WorkspaceInfo {
            id: kodade_cli_proto::WorkspaceId(1),
            name: "main".into(),
            active: true,
            state: AgentStateKind::Blocked,
            root: None,
            color: None,
            branch: None,
            parent: None,
            tabs: vec![tab(&[AgentStateKind::Blocked, AgentStateKind::Idle])],
        };
        assert_eq!(close_tab_prompt(&workspace.tabs[0]), None);
        assert_eq!(
            close_workspace_prompt(&workspace),
            Some("close workspace \"main\" with 1 active agent? y/n".into())
        );
    }

    #[test]
    fn workspace_prompt_parses_name_and_path() {
        let home = Path::new("/Users/keith");
        let cwd = Path::new("/Users/keith/src/repo");
        assert_eq!(
            parse_workspace_prompt("api ~/src/api", Some(cwd), Some(home)),
            (
                "api".to_owned(),
                Some(PathBuf::from("/Users/keith/src/api"))
            )
        );
        assert_eq!(
            parse_workspace_prompt("api", Some(cwd), Some(home)),
            (
                "api".to_owned(),
                Some(PathBuf::from("/Users/keith/src/repo"))
            )
        );
        assert_eq!(
            parse_workspace_prompt("/tmp/thing", Some(cwd), Some(home)),
            ("thing".to_owned(), Some(PathBuf::from("/tmp/thing")))
        );
        assert_eq!(
            parse_workspace_prompt("", Some(cwd), Some(home)),
            (
                "repo".to_owned(),
                Some(PathBuf::from("/Users/keith/src/repo"))
            )
        );
    }

    #[test]
    fn pane_cells_skip_the_border_and_clamp_on_overshoot() {
        let rects = [(PaneId(1), Rect::new(0, 1, 20, 10))];
        assert_eq!(pane_cell_at(&rects, 0, 1), None);
        assert_eq!(pane_cell_at(&rects, 1, 2), Some((PaneId(1), (0, 0))));
        assert_eq!(pane_cell_at(&rects, 18, 9), Some((PaneId(1), (17, 7))));
        assert_eq!(pane_cell_at(&rects, 19, 9), None);
        assert_eq!(clamped_cell(rects[0].1, 200, 200), (17, 7));
        assert_eq!(clamped_cell(rects[0].1, 0, 0), (0, 0));
    }

    #[test]
    fn wheel_deltas_clamp_invalid_config_and_keep_direction() {
        assert_eq!(wheel_delta(MouseEventKind::ScrollUp, 3), Some(3));
        assert_eq!(wheel_delta(MouseEventKind::ScrollDown, 3), Some(-3));
        assert_eq!(wheel_delta(MouseEventKind::ScrollUp, 0), Some(1));
        assert_eq!(wheel_delta(MouseEventKind::Moved, 3), None);
    }

    #[test]
    fn wheel_up_moves_copy_mode_toward_older_lines() {
        let mut copy =
            mode::CopyMode::new(PaneId(1), (0..20).map(|line| line.to_string()).collect(), 5);
        let before = copy.cursor.row;
        let bottom_top = copy.top;
        let rects = [
            (PaneId(1), Rect::new(0, 0, 10, 10)),
            (PaneId(2), Rect::new(10, 0, 10, 10)),
        ];
        let over_copy = MouseEvent {
            kind: MouseEventKind::ScrollUp,
            column: 2,
            row: 2,
            modifiers: KeyModifiers::NONE,
        };
        copy.scroll_viewport(copy_wheel_delta(&rects, PaneId(1), over_copy, 3).unwrap());
        assert_eq!(copy.cursor.row, before - 3);
        assert_eq!(copy.top, bottom_top - 3);
        let over_other_pane = MouseEvent {
            column: 12,
            ..over_copy
        };
        assert_eq!(
            copy_wheel_delta(&rects, PaneId(1), over_other_pane, 3),
            None
        );
        let down = MouseEvent {
            kind: MouseEventKind::ScrollDown,
            ..over_copy
        };
        copy.scroll_viewport(copy_wheel_delta(&rects, PaneId(1), down, 99).unwrap());
        assert_eq!(copy.top, bottom_top);
        copy.scroll_viewport(copy_wheel_delta(&rects, PaneId(1), over_copy, i16::MAX).unwrap());
        assert_eq!(copy.top, 0);
    }

    #[test]
    fn shift_wheel_is_reserved_for_local_history_but_shift_click_is_not() {
        let shifted_wheel = MouseEvent {
            kind: MouseEventKind::ScrollUp,
            column: 0,
            row: 0,
            modifiers: KeyModifiers::SHIFT,
        };
        let shifted_click = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 0,
            row: 0,
            modifiers: KeyModifiers::SHIFT,
        };
        assert!(!pane_consumes_mouse(
            shifted_wheel.kind,
            shifted_wheel.modifiers,
            true,
            0
        ));
        assert!(pane_consumes_mouse(
            shifted_click.kind,
            shifted_click.modifiers,
            true,
            0
        ));
        assert!(!pane_consumes_mouse(
            MouseEventKind::ScrollDown,
            KeyModifiers::NONE,
            true,
            2
        ));
        assert!(pane_consumes_mouse(
            MouseEventKind::ScrollDown,
            KeyModifiers::NONE,
            true,
            0
        ));
    }

    #[test]
    fn key_bytes_encode_control_and_alt() {
        assert_eq!(
            bytes(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some(vec![3])
        );
        assert_eq!(
            bytes(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::ALT)),
            Some(vec![27, b'b'])
        );
        assert_eq!(
            bytes(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)),
            Some(b"\x1b[A".to_vec())
        );
    }
}
