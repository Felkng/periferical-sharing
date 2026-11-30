use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// UDP announcement packet broadcast on the local Wi-Fi/LAN.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryBeacon {
    pub protocol_version: u8,
    pub device_id: String,
    pub alias: String,
    pub os: String,
    pub transfer_port: u16,
    pub fingerprint: String,
    #[serde(default)]
    pub is_reply: bool,
}

impl DiscoveryBeacon {
    pub const CURRENT_VERSION: u8 = 1;
}

/// Compact representation of a Linux input_event (evdev).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct WireInputEvent {
    pub ev_type: u16,
    pub code: u16,
    pub value: i32,
}

impl WireInputEvent {
    pub fn to_bytes(&self) -> [u8; 8] {
        let mut buf = [0u8; 8];
        buf[0..2].copy_from_slice(&self.ev_type.to_be_bytes());
        buf[2..4].copy_from_slice(&self.code.to_be_bytes());
        buf[4..8].copy_from_slice(&self.value.to_be_bytes());
        buf
    }

    pub fn from_bytes(buf: [u8; 8]) -> Self {
        Self {
            ev_type: u16::from_be_bytes([buf[0], buf[1]]),
            code: u16::from_be_bytes([buf[2], buf[3]]),
            value: i32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]),
        }
    }
}

/// Messages sent over the TLS TCP connection between two machines.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NetMessage {
    Hello {
        device_id: String,
        alias: String,
        fingerprint: String,
        transfer_port: u16,
    },
    PairRequest {
        device_id: String,
        alias: String,
        fingerprint: String,
        transfer_port: u16,
    },
    PairResponse {
        accepted: bool,
        device_id: String,
        alias: String,
        fingerprint: String,
        reason: Option<String>,
    },
    AuthOk {
        device_id: String,
        alias: String,
    },
    AuthRejected {
        reason: String,
    },
    ControlAcquire {
        #[serde(default)]
        share_audio: bool,
        #[serde(default)]
        audio_port: u16,
    },
    ControlRelease,
    RequestRelease,
    Ping {
        ts: i64,
    },
    Pong {
        ts: i64,
    },
}

/// Frame type tag for multiplexed TLS stream.
pub const FRAME_JSON: u8 = 0x01;
pub const FRAME_INPUT_EVENT: u8 = 0x02;

/// Computes full SHA-256 hex fingerprint of DER certificate bytes.
pub fn cert_fingerprint_full(der: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(der);
    hex::encode_upper(hasher.finalize())
}

/// Formats a human-friendly 8-character pairing code (e.g. "A3F9-82C1") from full fingerprint.
pub fn short_fingerprint(full_hex: &str) -> String {
    let clean: String = full_hex.chars().take(8).collect();
    if clean.len() == 8 {
        format!("{}-{}", &clean[0..4], &clean[4..8])
    } else {
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_input_event_roundtrip() {
        let ev = WireInputEvent {
            ev_type: 1,
            code: 25,
            value: 1,
        };
        let bytes = ev.to_bytes();
        assert_eq!(WireInputEvent::from_bytes(bytes), ev);
    }

    #[test]
    fn fingerprint_formatting() {
        let full = cert_fingerprint_full(b"test-der-bytes");
        assert_eq!(full.len(), 64);
        let short = short_fingerprint(&full);
        assert_eq!(short.len(), 9);
        assert_eq!(&short[4..5], "-");
    }
}
