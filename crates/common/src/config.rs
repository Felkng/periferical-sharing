use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::{DEFAULT_DISCOVERY_PORT, DEFAULT_TRANSFER_PORT};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShortcutConfig {
    /// Key names in evdev-like canonical format, e.g. ["LEFTMETA", "LEFTCTRL", "P"]
    pub keys: Vec<String>,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            keys: vec![
                "LEFTMETA".to_string(),
                "LEFTCTRL".to_string(),
                "P".to_string(),
            ],
        }
    }
}

impl ShortcutConfig {
    pub fn display_label(&self) -> String {
        self.keys
            .iter()
            .map(|k| match k.as_str() {
                "LEFTMETA" | "RIGHTMETA" => {
                    if cfg!(target_os = "macos") {
                        "Cmd".to_string()
                    } else {
                        "Super".to_string()
                    }
                }
                "LEFTCTRL" | "RIGHTCTRL" => "Ctrl".to_string(),
                "LEFTALT" | "RIGHTALT" => {
                    if cfg!(target_os = "macos") {
                        "Option".to_string()
                    } else {
                        "Alt".to_string()
                    }
                }
                "LEFTSHIFT" | "RIGHTSHIFT" => "Shift".to_string(),
                other => other.to_string(),
            })
            .collect::<Vec<_>>()
            .join(" + ")
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeripheralsConfig {
    #[serde(default = "default_true")]
    pub share_keyboard: bool,
    #[serde(default = "default_true")]
    pub share_mouse: bool,
    #[serde(default)]
    pub share_audio: bool,
    #[serde(default)]
    pub disabled_devices: Vec<String>,
    #[serde(default)]
    pub preferred_audio_sink: Option<String>,
}

impl Default for PeripheralsConfig {
    fn default() -> Self {
        Self {
            share_keyboard: true,
            share_mouse: true,
            share_audio: false,
            disabled_devices: Vec::new(),
            preferred_audio_sink: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub device_id: String,
    pub alias: String,
    pub discovery_port: u16,
    pub transfer_port: u16,
    pub shortcut: ShortcutConfig,
    pub default_target_id: Option<String>,
    #[serde(default)]
    pub peripherals: PeripheralsConfig,
}

impl AppConfig {
    pub fn new_default() -> Self {
        let fallback_host = if cfg!(target_os = "macos") {
            "macbook".to_string()
        } else {
            "arch-linux".to_string()
        };
        let host = hostname::get()
            .ok()
            .and_then(|h| h.into_string().ok())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback_host);

        Self {
            device_id: Uuid::new_v4().to_string(),
            alias: host,
            discovery_port: DEFAULT_DISCOVERY_PORT,
            transfer_port: DEFAULT_TRANSFER_PORT,
            shortcut: ShortcutConfig::default(),
            default_target_id: None,
            peripherals: PeripheralsConfig::default(),
        }
    }

    pub fn load_or_create(data_dir: &Path) -> Result<Self> {
        let path = Self::file_path(data_dir);
        if path.exists() {
            let content = fs::read_to_string(&path)
                .with_context(|| format!("failed reading config at {}", path.display()))?;
            let cfg: AppConfig = serde_json::from_str(&content)
                .with_context(|| format!("failed parsing config at {}", path.display()))?;
            Ok(cfg)
        } else {
            let cfg = Self::new_default();
            cfg.save(data_dir)?;
            Ok(cfg)
        }
    }

    pub fn save(&self, data_dir: &Path) -> Result<()> {
        fs::create_dir_all(data_dir)?;
        let path = Self::file_path(data_dir);
        atomic_write_json(&path, self)
    }

    pub fn file_path(data_dir: &Path) -> PathBuf {
        data_dir.join("config.json")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrustedPeer {
    pub device_id: String,
    pub alias: String,
    pub fingerprint: String,
    pub last_ip: Option<String>,
    pub transfer_port: u16,
    pub auto_connect: bool,
    pub paired_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PeersStore {
    pub peers: Vec<TrustedPeer>,
}

impl PeersStore {
    pub fn load_or_create(data_dir: &Path) -> Result<Self> {
        let path = Self::file_path(data_dir);
        if path.exists() {
            let content = fs::read_to_string(&path)
                .with_context(|| format!("failed reading peers at {}", path.display()))?;
            let store: PeersStore = serde_json::from_str(&content)
                .with_context(|| format!("failed parsing peers at {}", path.display()))?;
            Ok(store)
        } else {
            let store = PeersStore::default();
            store.save(data_dir)?;
            Ok(store)
        }
    }

    pub fn save(&self, data_dir: &Path) -> Result<()> {
        fs::create_dir_all(data_dir)?;
        let path = Self::file_path(data_dir);
        atomic_write_json(&path, self)
    }

    pub fn file_path(data_dir: &Path) -> PathBuf {
        data_dir.join("peers.json")
    }

    pub fn upsert(&mut self, peer: TrustedPeer) {
        if let Some(existing) = self.peers.iter_mut().find(|p| p.device_id == peer.device_id) {
            *existing = peer;
        } else {
            self.peers.push(peer);
        }
    }

    pub fn remove(&mut self, device_id: &str) -> bool {
        let before = self.peers.len();
        self.peers.retain(|p| p.device_id != device_id);
        self.peers.len() != before
    }

    pub fn find(&self, device_id: &str) -> Option<&TrustedPeer> {
        self.peers.iter().find(|p| p.device_id == device_id)
    }

    pub fn find_by_fingerprint(&self, fp: &str) -> Option<&TrustedPeer> {
        self.peers.iter().find(|p| p.fingerprint == fp)
    }
}

fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_string_pretty(value)?;
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_default_label() {
        let sc = ShortcutConfig::default();
        let expected = if cfg!(target_os = "macos") {
            "Cmd + Ctrl + P"
        } else {
            "Super + Ctrl + P"
        };
        assert_eq!(sc.display_label(), expected);
    }

    #[test]
    fn config_and_peers_roundtrip() {
        let dir = std::env::temp_dir().join(format!("ps_test_{}", Uuid::new_v4()));
        let cfg = AppConfig::load_or_create(&dir).unwrap();
        let loaded = AppConfig::load_or_create(&dir).unwrap();
        assert_eq!(cfg.device_id, loaded.device_id);
        assert_eq!(cfg.shortcut, loaded.shortcut);

        let mut store = PeersStore::load_or_create(&dir).unwrap();
        store.upsert(TrustedPeer {
            device_id: "peer-1".into(),
            alias: "Notebook".into(),
            fingerprint: "AABB-CCDD".into(),
            last_ip: Some("192.168.1.50".into()),
            transfer_port: DEFAULT_TRANSFER_PORT,
            auto_connect: true,
            paired_at: Utc::now(),
        });
        store.save(&dir).unwrap();

        let reloaded = PeersStore::load_or_create(&dir).unwrap();
        assert_eq!(reloaded.peers.len(), 1);
        assert_eq!(reloaded.peers[0].alias, "Notebook");
        let _ = fs::remove_dir_all(&dir);
    }
}
