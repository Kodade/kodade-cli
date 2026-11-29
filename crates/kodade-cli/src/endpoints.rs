use anyhow::{anyhow, Context, Result};
use kodade_cli_proto::{decode, encode, ClientMessage, ServerMessage, PROTOCOL_VERSION};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use crate::{app, machines::MachineProfile, remote};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    sync::mpsc,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EndpointId {
    Local,
    Machine(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Connecting,
    Online,
    Offline { retry: u8 },
    Attention(String),
    Disabled,
}

impl Status {
    pub fn label(&self) -> String {
        match self {
            Self::Connecting => "connecting".into(),
            Self::Online => "online".into(),
            Self::Offline { retry } => format!("offline · retry {}", retry + 1),
            Self::Attention(reason) => format!("attention · {reason}"),
            Self::Disabled => "disabled".into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Endpoint {
    pub label: String,
    pub status: Status,
}

#[derive(Debug)]
pub struct Manager {
    endpoints: BTreeMap<EndpointId, Endpoint>,
}

#[derive(Debug, Clone)]
pub struct SidebarMachine {
    pub id: EndpointId,
    pub label: String,
    pub status: String,
}

pub struct UpdatePacket {
    pub endpoint: EndpointId,
    pub generation: u64,
    pub update: app::Update,
}

#[derive(Clone)]
pub struct Updates {
    endpoint: EndpointId,
    generation: u64,
    tx: mpsc::Sender<UpdatePacket>,
}
impl Updates {
    pub async fn send(&self, update: app::Update) -> Result<()> {
        self.tx
            .send(UpdatePacket {
                endpoint: self.endpoint.clone(),
                generation: self.generation,
                update,
            })
            .await
            .map_err(|_| anyhow!("UI closed"))
    }
}

#[derive(Debug)]
pub struct Router {
    selected: EndpointId,
    senders: BTreeMap<EndpointId, mpsc::Sender<ClientMessage>>,
    online: std::collections::BTreeSet<EndpointId>,
    generations: BTreeMap<EndpointId, u64>,
    next_generation: u64,
    notice: std::cell::RefCell<Option<String>>,
}

impl Router {
    pub fn new(selected: EndpointId) -> Self {
        Self {
            selected,
            senders: BTreeMap::new(),
            online: std::collections::BTreeSet::new(),
            generations: BTreeMap::new(),
            next_generation: 0,
            notice: std::cell::RefCell::new(None),
        }
    }

    pub fn register(&mut self, id: EndpointId, sender: mpsc::Sender<ClientMessage>) {
        self.next_generation += 1;
        self.generations.insert(id.clone(), self.next_generation);
        self.online.remove(&id);
        self.senders.insert(id, sender);
    }

    pub fn unregister(&mut self, id: &EndpointId) {
        self.senders.remove(id);
        self.generations.remove(id);
        self.online.remove(id);
        if &self.selected == id {
            self.selected = EndpointId::Local;
        }
    }

    pub fn updates(&self, endpoint: EndpointId, tx: mpsc::Sender<UpdatePacket>) -> Updates {
        Updates {
            generation: self.generations[&endpoint],
            endpoint,
            tx,
        }
    }

    pub fn accepts(&self, packet: &UpdatePacket) -> bool {
        self.generations.get(&packet.endpoint) == Some(&packet.generation)
    }

    pub fn take_notice(&self) -> Option<String> {
        self.notice.borrow_mut().take()
    }

    pub fn mark_online(&mut self, id: EndpointId) {
        self.online.insert(id);
    }

    pub fn mark_offline(&mut self, id: &EndpointId) {
        self.online.remove(id);
    }

    pub fn select(&mut self, id: EndpointId) {
        self.selected = id;
    }
    pub fn selected(&self) -> &EndpointId {
        &self.selected
    }

    pub fn ids(&self) -> Vec<EndpointId> {
        self.senders.keys().cloned().collect()
    }

    pub fn send(&self, message: ClientMessage) -> Result<()> {
        self.send_to(&self.selected, message)
    }

    pub async fn send_awaiting(&self, message: ClientMessage) -> Result<()> {
        if !self.online.contains(&self.selected) {
            *self.notice.borrow_mut() = Some("input not sent · machine is disconnected".into());
            return Ok(());
        }
        self.senders
            .get(&self.selected)
            .ok_or_else(|| anyhow!("selected endpoint is offline"))?
            .send(message)
            .await
            .map_err(|_| anyhow!("machine connection closed"))
    }

    pub fn broadcast(&self, message: ClientMessage) {
        for sender in self.senders.values() {
            let _ = sender.try_send(message.clone());
        }
    }

    pub fn send_to(&self, endpoint: &EndpointId, message: ClientMessage) -> Result<()> {
        if !self.online.contains(endpoint) {
            *self.notice.borrow_mut() = Some("input not sent · machine is disconnected".into());
            return Ok(());
        }
        match self
            .senders
            .get(endpoint)
            .ok_or_else(|| anyhow!("selected endpoint is offline"))?
            .try_send(message)
        {
            Ok(()) => Ok(()),
            Err(mpsc::error::TrySendError::Full(_) | mpsc::error::TrySendError::Closed(_)) => {
                *self.notice.borrow_mut() =
                    Some("input not sent · machine connection is busy".into());
                Ok(())
            }
        }
    }
}

pub fn spawn_machine(
    profile: MachineProfile,
    session: String,
    cols: u16,
    rows: u16,
    colors: Option<kodade_cli_proto::TerminalColors>,
    updates: Updates,
    commands: mpsc::Receiver<ClientMessage>,
) {
    tokio::spawn(async move {
        let mut commands = commands;
        let mut retry = 0u8;
        let mut viewport = crate::local_endpoint::Viewport {
            cols,
            rows,
            compact: false,
            colors,
        };
        let mut view = crate::reconnect_view::View::default();
        let mut remote_session = profile.session.clone().unwrap_or(session);
        loop {
            let result = connect_machine(
                &profile,
                &remote_session,
                &mut viewport,
                &mut view,
                &updates,
                &mut commands,
            )
            .await;
            if commands.is_closed() {
                return;
            }
            if let Ok(Some(renamed)) = result {
                remote_session = renamed;
                retry = 0;
                continue;
            }
            let detail = result
                .err()
                .map(|error| error.to_string())
                .unwrap_or_else(|| "connection closed".into());
            let _ = updates
                .send(app::Update::EndpointFailed { reason: detail })
                .await;
            let delay = Duration::from_secs(1u64 << retry.min(6));
            retry = retry.saturating_add(1).min(6);
            let sleep = tokio::time::sleep(delay);
            tokio::pin!(sleep);
            loop {
                tokio::select! {
                    _ = &mut sleep => break,
                    message = commands.recv() => match message {
                        Some(message) => viewport.apply(&message),
                        None => return,
                    },
                }
            }
        }
    });
}

async fn connect_machine(
    profile: &MachineProfile,
    session: &str,
    viewport: &mut crate::local_endpoint::Viewport,
    view: &mut crate::reconnect_view::View,
    updates: &Updates,
    commands: &mut mpsc::Receiver<ClientMessage>,
) -> Result<Option<String>> {
    let (socket, _tunnel) = tokio::select! {
        result = tokio::time::timeout(Duration::from_secs(12), remote::connect_endpoint(&profile.target, session)) => {
            result.context("SSH endpoint setup timed out")??
        }
        command = commands.recv() => match command {
            None => return Err(anyhow!("endpoint command channel closed")),
            Some(message) => {
                viewport.apply(&message);
                return Err(anyhow!("endpoint input discarded during setup"));
            }
        },
    };
    let stream = tokio::time::timeout(Duration::from_secs(5), UnixStream::connect(&socket))
        .await
        .context("connect forwarded endpoint socket timed out")?
        .context("connect forwarded endpoint socket")?;
    let (reader, mut writer) = stream.into_split();
    write_endpoint(
        &mut writer,
        &ClientMessage::Hello {
            cols: viewport.cols,
            rows: viewport.rows,
            version: PROTOCOL_VERSION,
        },
    )
    .await?;
    let mut lines = BufReader::new(reader).lines();
    let connected_session = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let line = lines
                .next_line()
                .await?
                .ok_or_else(|| anyhow!("endpoint closed during handshake"))?;
            match decode::<ServerMessage>(line.as_bytes())? {
                ServerMessage::Welcome { session, version } if version == PROTOCOL_VERSION => {
                    break Ok(session)
                }
                ServerMessage::Welcome { version, .. } => {
                    return Err(anyhow!("protocol version mismatch: {version}"))
                }
                ServerMessage::Error { message } => return Err(anyhow!(message)),
                _ => {}
            }
        }
    })
    .await
    .context("endpoint handshake timed out")??;
    write_endpoint(
        &mut writer,
        &ClientMessage::SetCompactView {
            enabled: viewport.compact,
        },
    )
    .await?;
    write_endpoint(
        &mut writer,
        &ClientMessage::SetTerminalColors {
            colors: viewport.colors.clone(),
        },
    )
    .await?;
    for message in view.restore() {
        write_endpoint(&mut writer, &message).await?;
    }
    while let Ok(message) = commands.try_recv() {
        viewport.apply(&message);
    }
    write_endpoint(
        &mut writer,
        &ClientMessage::Resize {
            cols: viewport.cols,
            rows: viewport.rows,
        },
    )
    .await?;
    write_endpoint(
        &mut writer,
        &ClientMessage::SetTerminalColors {
            colors: viewport.colors.clone(),
        },
    )
    .await?;
    write_endpoint(
        &mut writer,
        &ClientMessage::SetCompactView {
            enabled: viewport.compact,
        },
    )
    .await?;
    updates
        .send(app::Update::EndpointConnected {
            session: connected_session.clone(),
            socket: socket.clone(),
        })
        .await
        .map_err(|_| anyhow!("UI closed"))?;
    write_endpoint(&mut writer, &ClientMessage::Subscribe).await?;
    loop {
        tokio::select! {
            command = commands.recv() => {
                let command = command.ok_or_else(|| anyhow!("endpoint command channel closed"))?;
                if let ClientMessage::Resize { cols: next_cols, rows: next_rows } = command {
                    viewport.apply(&command);
                    write_endpoint(&mut writer, &ClientMessage::Resize { cols: next_cols, rows: next_rows }).await?;
                    continue;
                }
                viewport.apply(&command);
                write_endpoint(&mut writer, &command).await?;
            }
            line = lines.next_line() => {
                let line = line?.ok_or_else(|| anyhow!("endpoint closed"))?;
                let update = match decode(line.as_bytes()) {
                    Ok(ServerMessage::Layout(layout)) => { view.observe(&layout); Some(app::Update::Layout(layout)) },
                    Ok(ServerMessage::Upgrading) => {
                        updates.send(app::Update::EndpointFailed { reason: "daemon upgrading; reconnecting".into() }).await?;
                        return Ok(Some(connected_session));
                    }
                    Ok(ServerMessage::Clipboard { pane, text }) => Some(app::Update::Clipboard { pane, text }),
                    Ok(ServerMessage::Welcome { session, .. }) => Some(app::Update::Session(session)),
                    Ok(ServerMessage::Notification(notification)) | Ok(ServerMessage::Event(kodade_cli_proto::Event::Notification(notification))) => Some(app::Update::Notification(notification)),
                    Ok(ServerMessage::Event(kodade_cli_proto::Event::SessionRenamed { name, socket })) => {
                        updates.send(app::Update::SessionRenamed { name: name.clone(), socket }).await.map_err(|_| anyhow!("UI closed"))?;
                        return Ok(Some(name));
                    }
                    Ok(ServerMessage::Error { message }) => Some(app::Update::RequestError(message)),
                    Ok(ServerMessage::Shutdown) => return Err(anyhow!("endpoint shut down")),
                    _ => None,
                };
                if let Some(update) = update { updates.send(update).await.map_err(|_| anyhow!("UI closed"))?; }
            }
        }
    }
}

async fn write_endpoint(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    message: &ClientMessage,
) -> Result<()> {
    tokio::time::timeout(Duration::from_secs(5), writer.write_all(&encode(message)?))
        .await
        .context("endpoint write timed out")?
        .context("endpoint write")
}

impl Manager {
    pub fn new(profiles: &[MachineProfile], _now: Instant) -> Self {
        let mut endpoints = BTreeMap::new();
        endpoints.insert(
            EndpointId::Local,
            Endpoint {
                label: "Local".into(),
                status: Status::Connecting,
            },
        );
        for profile in profiles {
            let id = EndpointId::Machine(profile.id.clone());
            endpoints.insert(
                id.clone(),
                Endpoint {
                    label: profile.label.clone(),
                    status: if profile.enabled {
                        Status::Connecting
                    } else {
                        Status::Disabled
                    },
                },
            );
        }
        Self { endpoints }
    }
    pub fn endpoint(&self, id: &EndpointId) -> Option<&Endpoint> {
        self.endpoints.get(id)
    }

    pub fn sidebar_machines(&self) -> Vec<SidebarMachine> {
        self.endpoints
            .iter()
            .map(|(id, endpoint)| SidebarMachine {
                id: id.clone(),
                label: endpoint.label.clone(),
                status: endpoint.status.label(),
            })
            .collect()
    }

    pub fn reconcile(&mut self, profiles: &[MachineProfile], _now: Instant) {
        self.endpoints.retain(|id, _| {
            matches!(id, EndpointId::Local)
                || profiles
                    .iter()
                    .any(|profile| EndpointId::Machine(profile.id.clone()) == *id)
        });
        for profile in profiles {
            let id = EndpointId::Machine(profile.id.clone());
            match self.endpoints.get_mut(&id) {
                Some(endpoint) => {
                    endpoint.label = profile.label.clone();
                    if !profile.enabled {
                        endpoint.status = Status::Disabled;
                    }
                }
                None => {
                    self.endpoints.insert(
                        id,
                        Endpoint {
                            label: profile.label.clone(),
                            status: if profile.enabled {
                                Status::Connecting
                            } else {
                                Status::Disabled
                            },
                        },
                    );
                }
            }
        }
    }
    pub fn update(&mut self, id: &EndpointId) {
        if let Some(e) = self.endpoints.get_mut(id) {
            e.status = Status::Online;
        }
    }
    pub fn failed(&mut self, id: &EndpointId, _now: Instant, reason: String) {
        if let Some(e) = self.endpoints.get_mut(id) {
            let retry = match e.status {
                Status::Offline { retry } => retry.saturating_add(1).min(6),
                _ => 0,
            };
            e.status = Status::Offline { retry };
            if reason.contains("password") || reason.contains("host key") {
                e.status = Status::Attention(reason);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machines::MachineProfile;
    fn profile() -> MachineProfile {
        MachineProfile {
            id: "m1".into(),
            label: "Build".into(),
            target: "build".into(),
            session: None,
            enabled: true,
        }
    }
    #[test]
    fn failures_keep_cached_state_and_backoff_independently() {
        let now = Instant::now();
        let id = EndpointId::Machine("m1".into());
        let mut m = Manager::new(&[profile()], now);
        m.failed(&id, now, "network down".into());
        assert!(matches!(
            m.endpoint(&id).unwrap().status,
            Status::Offline { retry: 0 }
        ));
        m.failed(&id, now + Duration::from_secs(1), "network down".into());
        assert!(matches!(
            m.endpoint(&id).unwrap().status,
            Status::Offline { retry: 1 }
        ));
    }
    #[test]
    fn disabled_endpoint_stays_disabled() {
        let now = Instant::now();
        let id = EndpointId::Machine("m1".into());
        let m = Manager::new(
            &[MachineProfile {
                enabled: false,
                ..profile()
            }],
            now,
        );
        assert!(matches!(m.endpoint(&id).unwrap().status, Status::Disabled));
    }

    #[tokio::test]
    async fn selected_router_never_leaks_input_to_another_machine() {
        let machine = EndpointId::Machine("m1".into());
        let (local_tx, mut local_rx) = mpsc::channel(1);
        let (machine_tx, mut machine_rx) = mpsc::channel(1);
        let mut router = Router::new(EndpointId::Local);
        router.register(EndpointId::Local, local_tx);
        router.register(machine.clone(), machine_tx);
        router.mark_online(EndpointId::Local);
        router.mark_online(machine.clone());
        router
            .send(ClientMessage::Input {
                bytes: b"local".to_vec(),
            })
            .unwrap();
        router.select(machine);
        router
            .send(ClientMessage::Input {
                bytes: b"remote".to_vec(),
            })
            .unwrap();
        assert!(
            matches!(local_rx.recv().await, Some(ClientMessage::Input { bytes }) if bytes == b"local")
        );
        assert!(
            matches!(machine_rx.recv().await, Some(ClientMessage::Input { bytes }) if bytes == b"remote")
        );
    }

    #[tokio::test]
    async fn broadcast_retains_terminal_colors_for_each_endpoint() {
        let (local_tx, mut local_rx) = mpsc::channel(1);
        let (machine_tx, mut machine_rx) = mpsc::channel(1);
        let mut router = Router::new(EndpointId::Local);
        router.register(EndpointId::Local, local_tx);
        router.register(EndpointId::Machine("m1".into()), machine_tx);
        let colors = kodade_cli_proto::TerminalColors {
            foreground: [0x3f, 0x3b, 0x34],
            background: [0xfa, 0xf9, 0xf5],
            cursor: [0x9d, 0x57, 0x29],
            palette: [[0x9d, 0x57, 0x29]; 16],
        };

        router.broadcast(ClientMessage::SetTerminalColors {
            colors: Some(colors.clone()),
        });

        assert!(
            matches!(local_rx.recv().await, Some(ClientMessage::SetTerminalColors { colors: Some(received) }) if received == colors)
        );
        assert!(
            matches!(machine_rx.recv().await, Some(ClientMessage::SetTerminalColors { colors: Some(received) }) if received == colors)
        );
    }

    #[tokio::test]
    async fn replacing_a_worker_rejects_its_queued_layout_and_status() {
        let endpoint = EndpointId::Machine("m1".into());
        let (tx, mut rx) = mpsc::channel(4);
        let (commands, _) = mpsc::channel(4);
        let mut router = Router::new(endpoint.clone());
        router.register(endpoint.clone(), commands);
        let old = router.updates(endpoint.clone(), tx.clone());
        old.send(app::Update::EndpointFailed {
            reason: "stale failure".into(),
        })
        .await
        .unwrap();
        router.unregister(&endpoint);
        let (commands, _) = mpsc::channel(4);
        router.register(endpoint.clone(), commands);
        let current = router.updates(endpoint, tx);
        current
            .send(app::Update::RequestError("recoverable".into()))
            .await
            .unwrap();
        assert!(!router.accepts(&rx.recv().await.unwrap()));
        assert!(router.accepts(&rx.recv().await.unwrap()));
    }

    #[test]
    fn full_or_offline_input_is_visible_to_the_user() {
        let (tx, _rx) = mpsc::channel(1);
        let mut router = Router::new(EndpointId::Local);
        router.register(EndpointId::Local, tx);
        router
            .send(ClientMessage::Input { bytes: vec![1] })
            .unwrap();
        assert!(router.take_notice().unwrap().contains("disconnected"));
        router.mark_online(EndpointId::Local);
        router
            .send(ClientMessage::Input { bytes: vec![2] })
            .unwrap();
        router
            .send(ClientMessage::Input { bytes: vec![3] })
            .unwrap();
        assert!(router.take_notice().unwrap().contains("busy"));
    }

    #[test]
    fn removing_selected_machine_returns_input_to_local() {
        let machine = EndpointId::Machine("m1".into());
        let (local_tx, _local_rx) = mpsc::channel(1);
        let (machine_tx, _machine_rx) = mpsc::channel(1);
        let mut router = Router::new(EndpointId::Local);
        router.register(EndpointId::Local, local_tx);
        router.register(machine.clone(), machine_tx);
        router.select(machine.clone());
        router.unregister(&machine);
        assert_eq!(router.selected(), &EndpointId::Local);
    }

    #[tokio::test]
    async fn awaited_send_waits_for_queue_space_instead_of_dropping() {
        let (tx, mut rx) = mpsc::channel(1);
        let mut router = Router::new(EndpointId::Local);
        router.register(EndpointId::Local, tx);
        router.mark_online(EndpointId::Local);
        let send_all = async {
            for byte in 0..5u8 {
                router
                    .send_awaiting(ClientMessage::Input { bytes: vec![byte] })
                    .await
                    .unwrap();
            }
        };
        let receive_all = async {
            let mut received = Vec::new();
            for _ in 0..5 {
                match rx.recv().await {
                    Some(ClientMessage::Input { bytes }) => received.extend(bytes),
                    other => panic!("unexpected {other:?}"),
                }
            }
            received
        };
        let ((), received) = tokio::join!(send_all, receive_all);
        assert_eq!(received, vec![0, 1, 2, 3, 4]);
        assert!(router.take_notice().is_none());
    }

    #[tokio::test]
    async fn awaited_send_reports_a_disconnected_machine_without_blocking() {
        let (tx, _rx) = mpsc::channel(1);
        let mut router = Router::new(EndpointId::Local);
        router.register(EndpointId::Local, tx);
        router
            .send_awaiting(ClientMessage::Input { bytes: vec![1] })
            .await
            .unwrap();
        assert!(router.take_notice().unwrap().contains("disconnected"));
    }
}
