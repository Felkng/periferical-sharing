use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::config::{PeripheralsConfig, ShortcutConfig, TrustedPeer};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InputDeviceKind {
    Keyboard,
    Mouse,
    Combo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InputDeviceInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub kind: InputDeviceKind,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredPeer {
    pub device_id: String,
    pub alias: String,
    pub os: String,
    pub ip: String,
    pub transfer_port: u16,
    pub fingerprint: String,
    pub short_fingerprint: String,
    pub paired: bool,
    pub connected: bool,
    pub last_seen: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedPeerStatus {
    pub peer: TrustedPeer,
    pub short_fingerprint: String,
    pub online: bool,
    pub connected: bool,
    pub current_ip: Option<String>,
    pub is_default_target: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingPairRequest {
    pub request_id: String,
    pub device_id: String,
    pub alias: String,
    pub ip: String,
    pub fingerprint: String,
    pub short_fingerprint: String,
    pub transfer_port: u16,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonStatus {
    pub device_id: String,
    pub alias: String,
    pub local_ips: Vec<String>,
    pub fingerprint: String,
    pub short_fingerprint: String,
    pub discovery_port: u16,
    pub transfer_port: u16,
    pub shortcut: ShortcutConfig,
    pub shortcut_label: String,
    pub active_remote_target_id: Option<String>,
    pub active_remote_target_alias: Option<String>,
    pub receiving_from_alias: Option<String>,
    pub default_target_id: Option<String>,
    pub peripherals: PeripheralsConfig,
    pub input_devices: Vec<InputDeviceInfo>,
    pub discovered: Vec<DiscoveredPeer>,
    pub saved_peers: Vec<SavedPeerStatus>,
    pub pending_requests: Vec<PendingPairRequest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum IpcRequest {
    GetStatus,
    RefreshDiscovery,
    Pair { device_id: String },
    RespondPair { request_id: String, accept: bool },
    Unpair { device_id: String },
    SetDefaultTarget { device_id: Option<String> },
    ToggleControl { target_device_id: Option<String> },
    ReleaseControl,
    UpdateConfig {
        alias: Option<String>,
        shortcut: Option<ShortcutConfig>,
    },
    UpdatePeripherals {
        peripherals: PeripheralsConfig,
    },
    Subscribe,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum IpcResponse {
    Ok {
        message: Option<String>,
        data: Option<DaemonStatus>,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum DaemonEvent {
    StateChanged {
        status: DaemonStatus,
    },
    ControlSwitched {
        remote: bool,
        target_alias: Option<String>,
    },
    RemoteAudioChanged {
        active: bool,
        server_ip: Option<String>,
        port: u16,
        alias: Option<String>,
    },
    PairRequestReceived {
        request: PendingPairRequest,
    },
    PairCompleted {
        alias: String,
        accepted: bool,
    },
}
