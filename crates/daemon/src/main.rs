mod discovery;
mod input;
mod ipc;
mod net;
mod state;
mod tls;

use anyhow::Result;
use common::config::{AppConfig, PeersStore};
use common::{DEFAULT_DATA_DIR, DEFAULT_SOCKET_PATH};
use std::path::PathBuf;
use tokio::sync::mpsc;
use tokio_rustls::TlsAcceptor;
use tracing::{error, info};

use crate::input::VirtualOutput;
use crate::state::AppState;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "periferical_sharingd=info".into()),
        )
        .init();

    let _ = rustls::crypto::ring::default_provider().install_default();

    let data_dir = std::env::var("PERIFERICAL_SHARING_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(DEFAULT_DATA_DIR));
    let socket_path = std::env::var("PERIFERICAL_SHARING_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(DEFAULT_SOCKET_PATH));

    let config = AppConfig::load_or_create(&data_dir)?;
    let peers = PeersStore::load_or_create(&data_dir)?;
    let identity = tls::load_or_create_identity(&data_dir, &config.device_id)?;

    info!(
        "Starting periferical-sharingd alias='{}' id={} fingerprint={}",
        config.alias,
        config.device_id,
        common::protocol::short_fingerprint(&identity.fingerprint)
    );

    let (input_cmd_tx, input_cmd_rx) = mpsc::channel(64);
    let state = AppState::new(
        data_dir,
        config,
        peers,
        identity.fingerprint,
        input_cmd_tx,
    );
    let virtual_out = VirtualOutput::new();
    let acceptor = TlsAcceptor::from(identity.server_config);

    // Spawn core background subsystems
    let s_input = state.clone();
    tokio::spawn(async move {
        input::run_input_manager(s_input, input_cmd_rx).await;
    });

    let s_disc = state.clone();
    tokio::spawn(async move {
        if let Err(e) = discovery::run_discovery(s_disc).await {
            error!("Discovery task failed: {}", e);
        }
    });

    let s_tls = state.clone();
    let v_tls = virtual_out.clone();
    tokio::spawn(async move {
        if let Err(e) = net::run_tls_server(s_tls, acceptor, v_tls).await {
            error!("TLS server failed: {}", e);
        }
    });

    let s_auto = state.clone();
    let v_auto = virtual_out.clone();
    tokio::spawn(async move {
        net::run_auto_connector(s_auto, v_auto).await;
    });

    let s_ipc = state.clone();
    let v_ipc = virtual_out.clone();
    let sock_clone = socket_path.clone();
    tokio::spawn(async move {
        if let Err(e) = ipc::run_ipc_server(s_ipc, v_ipc, &sock_clone).await {
            error!("IPC server failed: {}", e);
        }
    });

    // Wait for SIGINT / SIGTERM and always release grabbed devices cleanly
    tokio::signal::ctrl_c().await?;
    info!("Shutting down periferical-sharingd, releasing peripherals...");
    state.release_control().await;
    let _ = std::fs::remove_file(&socket_path);
    Ok(())
}
