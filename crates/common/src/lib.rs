pub mod config;
pub mod ipc;
pub mod protocol;

pub const DEFAULT_DISCOVERY_PORT: u16 = 53318;
pub const DEFAULT_TRANSFER_PORT: u16 = 53319;
pub const DISCOVERY_MULTICAST_ADDR: &str = "224.0.0.167";

#[cfg(not(target_os = "macos"))]
pub const DEFAULT_DATA_DIR: &str = "/var/lib/periferical-sharing";
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_SOCKET_PATH: &str = "/run/periferical-sharing/daemon.sock";

#[cfg(target_os = "macos")]
pub const DEFAULT_DATA_DIR: &str = "/Library/Application Support/periferical-sharing";
#[cfg(target_os = "macos")]
pub const DEFAULT_SOCKET_PATH: &str = "/tmp/periferical-sharing.sock";

pub fn default_data_dir() -> std::path::PathBuf {
    if let Ok(dir) = std::env::var("PERIFERICAL_SHARING_DATA_DIR") {
        return std::path::PathBuf::from(dir);
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let user_dir = std::path::PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("periferical-sharing");
            if unsafe { libc::geteuid() } != 0 {
                return user_dir;
            }
        }
        std::path::PathBuf::from(DEFAULT_DATA_DIR)
    }
    #[cfg(not(target_os = "macos"))]
    {
        if unsafe { libc::geteuid() } != 0 {
            if let Some(home) = std::env::var_os("HOME") {
                return std::path::PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("periferical-sharing");
            }
        }
        std::path::PathBuf::from(DEFAULT_DATA_DIR)
    }
}

pub fn default_socket_path() -> std::path::PathBuf {
    if let Ok(sock) = std::env::var("PERIFERICAL_SHARING_SOCKET") {
        return std::path::PathBuf::from(sock);
    }
    #[cfg(target_os = "macos")]
    {
        std::path::PathBuf::from(DEFAULT_SOCKET_PATH)
    }
    #[cfg(not(target_os = "macos"))]
    {
        if unsafe { libc::geteuid() } != 0 {
            let root_sock = std::path::Path::new(DEFAULT_SOCKET_PATH);
            if root_sock.exists() {
                return root_sock.to_path_buf();
            }
            return std::path::PathBuf::from("/tmp/periferical-sharing.sock");
        }
        std::path::PathBuf::from(DEFAULT_SOCKET_PATH)
    }
}
