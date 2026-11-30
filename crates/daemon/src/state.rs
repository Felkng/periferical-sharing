use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use common::config::{AppConfig, PeersStore, PeripheralsConfig, ShortcutConfig, TrustedPeer};
use common::ipc::{
    DaemonEvent, DaemonStatus, DiscoveredPeer, InputDeviceInfo, PendingPairRequest,
    SavedPeerStatus,
};
use common::protocol::{short_fingerprint, NetMessage, WireInputEvent};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, oneshot, RwLock};
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub enum OutboundFrame {
    Json(NetMessage),
    Input(WireInputEvent),
}

#[derive(Debug, Clone)]
pub enum InputCommand {
    GrabAndForward {
        tx: mpsc::Sender<OutboundFrame>,
    },
    Release,
    UpdateShortcut(ShortcutConfig),
    UpdatePeripherals(PeripheralsConfig),
}

#[derive(Debug, Clone)]
pub struct DiscoveredEntry {
    pub device_id: String,
    pub alias: String,
    pub os: String,
    pub ip: String,
    pub transfer_port: u16,
    pub fingerprint: String,
    pub last_seen: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct PeerConnection {
    pub alias: String,
    pub ip: String,
    pub tx: mpsc::Sender<OutboundFrame>,
}

pub struct PendingPairEntry {
    pub request: PendingPairRequest,
    pub responder: oneshot::Sender<bool>,
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub config: RwLock<AppConfig>,
    pub peers: RwLock<PeersStore>,
    pub fingerprint: String,
    pub discovered: RwLock<HashMap<String, DiscoveredEntry>>,
    pub connections: RwLock<HashMap<String, PeerConnection>>,
    pub pending_pairs: RwLock<HashMap<String, PendingPairEntry>>,
    pub input_devices: RwLock<Vec<InputDeviceInfo>>,
    pub active_remote_target: RwLock<Option<String>>,
    pub receiving_from: RwLock<Option<String>>,
    pub receiving_from_id: RwLock<Option<String>>,
    pub events_tx: broadcast::Sender<DaemonEvent>,
    pub refresh_discovery_tx: broadcast::Sender<()>,
    pub input_cmd_tx: mpsc::Sender<InputCommand>,
}

impl AppState {
    pub fn new(
        data_dir: PathBuf,
        config: AppConfig,
        peers: PeersStore,
        fingerprint: String,
        input_cmd_tx: mpsc::Sender<InputCommand>,
    ) -> Arc<Self> {
        let (events_tx, _) = broadcast::channel(128);
        let (refresh_discovery_tx, _) = broadcast::channel(16);
        Arc::new(Self {
            data_dir,
            config: RwLock::new(config),
            peers: RwLock::new(peers),
            fingerprint,
            discovered: RwLock::new(HashMap::new()),
            connections: RwLock::new(HashMap::new()),
            pending_pairs: RwLock::new(HashMap::new()),
            input_devices: RwLock::new(Vec::new()),
            active_remote_target: RwLock::new(None),
            receiving_from: RwLock::new(None),
            receiving_from_id: RwLock::new(None),
            events_tx,
            refresh_discovery_tx,
            input_cmd_tx,
        })
    }

    pub async fn emit_state_changed(&self) {
        let status = self.build_status().await;
        let _ = self.events_tx.send(DaemonEvent::StateChanged { status });
    }

    pub async fn build_status(&self) -> DaemonStatus {
        let cfg = self.config.read().await.clone();
        let peers = self.peers.read().await.clone();
        let discovered_map = self.discovered.read().await.clone();
        let conns = self.connections.read().await.clone();
        let pending_map = self.pending_pairs.read().await;
        let active_target_id = self.active_remote_target.read().await.clone();
        let receiving_from = self.receiving_from.read().await.clone();

        let active_remote_target_alias = active_target_id.as_ref().and_then(|id| {
            conns
                .get(id)
                .map(|c| c.alias.clone())
                .or_else(|| peers.find(id).map(|p| p.alias.clone()))
        });

        let mut discovered: Vec<DiscoveredPeer> = discovered_map
            .values()
            .map(|d| DiscoveredPeer {
                device_id: d.device_id.clone(),
                alias: d.alias.clone(),
                os: d.os.clone(),
                ip: d.ip.clone(),
                transfer_port: d.transfer_port,
                short_fingerprint: short_fingerprint(&d.fingerprint),
                fingerprint: d.fingerprint.clone(),
                paired: peers.find(&d.device_id).is_some(),
                connected: conns.contains_key(&d.device_id),
                last_seen: d.last_seen,
            })
            .collect();
        discovered.sort_by(|a, b| a.alias.cmp(&b.alias));

        let mut saved_peers: Vec<SavedPeerStatus> = peers
            .peers
            .iter()
            .map(|p| {
                let disc = discovered_map.get(&p.device_id);
                let conn = conns.get(&p.device_id);
                SavedPeerStatus {
                    short_fingerprint: short_fingerprint(&p.fingerprint),
                    online: disc.is_some() || conn.is_some(),
                    connected: conn.is_some(),
                    current_ip: conn
                        .map(|c| c.ip.clone())
                        .or_else(|| disc.map(|d| d.ip.clone()))
                        .or_else(|| p.last_ip.clone()),
                    is_default_target: cfg.default_target_id.as_deref() == Some(&p.device_id),
                    peer: p.clone(),
                }
            })
            .collect();
        saved_peers.sort_by(|a, b| a.peer.alias.cmp(&b.peer.alias));

        let mut pending_requests: Vec<PendingPairRequest> = pending_map
            .values()
            .map(|e| e.request.clone())
            .collect();
        pending_requests.sort_by(|a, b| a.received_at.cmp(&b.received_at));

        let mut input_devices = self.input_devices.read().await.clone();
        for d in &mut input_devices {
            d.enabled = !cfg.peripherals.disabled_devices.contains(&d.id);
        }
        input_devices.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.path.cmp(&b.path)));

        DaemonStatus {
            device_id: cfg.device_id,
            alias: cfg.alias,
            local_ips: local_ipv4_addrs(),
            short_fingerprint: short_fingerprint(&self.fingerprint),
            fingerprint: self.fingerprint.clone(),
            discovery_port: cfg.discovery_port,
            transfer_port: cfg.transfer_port,
            shortcut_label: cfg.shortcut.display_label(),
            shortcut: cfg.shortcut,
            active_remote_target_id: active_target_id,
            active_remote_target_alias,
            receiving_from_alias: receiving_from,
            default_target_id: cfg.default_target_id,
            peripherals: cfg.peripherals,
            input_devices,
            discovered,
            saved_peers,
            pending_requests,
        }
    }

    pub async fn save_trusted_peer(&self, peer: TrustedPeer) -> Result<()> {
        let mut peers = self.peers.write().await;
        peers.upsert(peer.clone());
        peers.save(&self.data_dir)?;
        drop(peers);

        let mut cfg = self.config.write().await;
        if cfg.default_target_id.is_none() {
            cfg.default_target_id = Some(peer.device_id);
            cfg.save(&self.data_dir)?;
        }
        drop(cfg);
        self.emit_state_changed().await;
        Ok(())
    }

    pub async fn unpair_peer(&self, device_id: &str) -> Result<()> {
        let was_active = self.active_remote_target.read().await.as_deref() == Some(device_id);
        if was_active {
            self.release_control().await;
        }
        self.connections.write().await.remove(device_id);

        let mut peers = self.peers.write().await;
        if !peers.remove(device_id) {
            return Err(anyhow!("Dispositivo não encontrado na lista de pareados"));
        }
        peers.save(&self.data_dir)?;
        drop(peers);

        let mut cfg = self.config.write().await;
        if cfg.default_target_id.as_deref() == Some(device_id) {
            cfg.default_target_id = self.peers.read().await.peers.first().map(|p| p.device_id.clone());
            cfg.save(&self.data_dir)?;
        }
        drop(cfg);
        self.emit_state_changed().await;
        Ok(())
    }

    pub async fn toggle_control(&self, explicit_target: Option<String>) -> Result<String> {
        let current = self.active_remote_target.read().await.clone();
        if current.is_some() {
            self.release_control().await;
            return Ok("Controle retornado para este computador".to_string());
        }

        // If this machine is currently receiving peripherals from another machine,
        // ask that remote sender to release control back to itself.
        if let Some(sender_id) = self.receiving_from_id.read().await.clone() {
            if let Some(conn) = self.connections.read().await.get(&sender_id).cloned() {
                let _ = conn
                    .tx
                    .send(OutboundFrame::Json(NetMessage::RequestRelease))
                    .await;
                return Ok(format!("Controle devolvido para {}", conn.alias));
            }
        }

        let target_id = if let Some(id) = explicit_target {
            id
        } else {
            let cfg_target = self.config.read().await.default_target_id.clone();
            let conns = self.connections.read().await;
            if let Some(ref id) = cfg_target {
                if conns.contains_key(id) {
                    id.clone()
                } else if let Some(first) = conns.keys().next() {
                    first.clone()
                } else {
                    return Err(anyhow!("Nenhum dispositivo pareado está conectado no momento"));
                }
            } else if let Some(first) = conns.keys().next() {
                first.clone()
            } else {
                return Err(anyhow!("Nenhum dispositivo pareado está conectado no momento"));
            }
        };

        let conn = self
            .connections
            .read()
            .await
            .get(&target_id)
            .cloned()
            .ok_or_else(|| anyhow!("Dispositivo alvo não está conectado"))?;

        let share_audio = self.config.read().await.peripherals.share_audio;
        let _ = conn
            .tx
            .send(OutboundFrame::Json(NetMessage::ControlAcquire {
                share_audio,
                audio_port: 4713,
            }))
            .await;
        *self.active_remote_target.write().await = Some(target_id.clone());
        let _ = self
            .input_cmd_tx
            .send(InputCommand::GrabAndForward {
                tx: conn.tx.clone(),
            })
            .await;

        info!("Switched peripherals to remote peer {}", conn.alias);
        let _ = self.events_tx.send(DaemonEvent::ControlSwitched {
            remote: true,
            target_alias: Some(conn.alias.clone()),
        });
        self.emit_state_changed().await;
        Ok(format!("Periféricos alternados para {}", conn.alias))
    }

    pub async fn release_control(&self) {
        let prev = self.active_remote_target.write().await.take();
        let _ = self.input_cmd_tx.send(InputCommand::Release).await;
        if let Some(target_id) = prev {
            if let Some(conn) = self.connections.read().await.get(&target_id) {
                let _ = conn.tx.send(OutboundFrame::Json(NetMessage::ControlRelease)).await;
            }
            info!("Returned peripherals to local machine");
            let _ = self.events_tx.send(DaemonEvent::ControlSwitched {
                remote: false,
                target_alias: None,
            });
            self.emit_state_changed().await;
        }
    }

    pub async fn handle_peer_disconnected(&self, device_id: &str) {
        self.connections.write().await.remove(device_id);
        let was_active = self.active_remote_target.read().await.as_deref() == Some(device_id);
        if was_active {
            warn!("Active remote target {} disconnected, triggering failsafe release!", device_id);
            self.release_control().await;
        } else {
            self.emit_state_changed().await;
        }
    }
}

pub fn local_ipv4_addrs() -> Vec<String> {
    let mut ips = Vec::new();
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            if iface.is_loopback() {
                continue;
            }
            if let IpAddr::V4(v4) = iface.ip() {
                let s = v4.to_string();
                if !s.starts_with("172.17.") && !s.starts_with("172.18.") && !s.starts_with("169.254.") {
                    ips.push(s);
                }
            }
        }
    }
    ips.sort();
    ips.dedup();
    ips
}
