pub mod config;
pub mod ipc;
pub mod protocol;

pub const DEFAULT_DISCOVERY_PORT: u16 = 53318;
pub const DEFAULT_TRANSFER_PORT: u16 = 53319;
pub const DISCOVERY_MULTICAST_ADDR: &str = "224.0.0.167";
pub const DEFAULT_DATA_DIR: &str = "/var/lib/periferical-sharing";
pub const DEFAULT_SOCKET_PATH: &str = "/run/periferical-sharing/daemon.sock";
