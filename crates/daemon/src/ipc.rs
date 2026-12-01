use anyhow::Result;
use common::ipc::{DaemonEvent, IpcRequest, IpcResponse};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tracing::{debug, info};

use crate::input::VirtualOutput;
use crate::net::initiate_pair;
use crate::state::{AppState, InputCommand};

pub async fn run_ipc_server(
    state: Arc<AppState>,
    virtual_out: Arc<VirtualOutput>,
    socket_path: &Path,
) -> Result<()> {
    if let Some(parent) = socket_path.parent() {
        fs::create_dir_all(parent)?;
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o755));
    }
    if socket_path.exists() {
        let _ = fs::remove_file(socket_path);
    }

    let listener = UnixListener::bind(socket_path)?;
    // Allow desktop user apps (Tauri UI & CLI) to connect to the system daemon socket
    let _ = fs::set_permissions(socket_path, fs::Permissions::from_mode(0o666));
    info!("IPC Unix socket listening on {}", socket_path.display());

    loop {
        let (stream, _) = listener.accept().await?;
        let state_c = state.clone();
        let vout_c = virtual_out.clone();
        tokio::spawn(async move {
            if let Err(e) = handle_ipc_client(stream, state_c, vout_c).await {
                debug!("IPC client closed: {}", e);
            }
        });
    }
}

async fn handle_ipc_client(
    stream: UnixStream,
    state: Arc<AppState>,
    virtual_out: Arc<VirtualOutput>,
) -> Result<()> {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();

    let n = reader.read_line(&mut line).await?;
    if n == 0 {
        return Ok(());
    }

    let req: IpcRequest = match serde_json::from_str(&line) {
        Ok(r) => r,
        Err(e) => {
            send_resp(
                &mut write_half,
                &IpcResponse::Error {
                    message: format!("Requisição IPC inválida: {}", e),
                },
            )
            .await?;
            return Ok(());
        }
    };

    if matches!(req, IpcRequest::Subscribe) {
        let mut rx = state.events_tx.subscribe();
        let initial = DaemonEvent::StateChanged {
            status: state.build_status().await,
        };
        let mut payload = serde_json::to_string(&initial)?;
        payload.push('\n');
        write_half.write_all(payload.as_bytes()).await?;

        while let Ok(ev) = rx.recv().await {
            let mut s = serde_json::to_string(&ev)?;
            s.push('\n');
            if write_half.write_all(s.as_bytes()).await.is_err() {
                break;
            }
        }
        return Ok(());
    }

    let resp = match req {
        IpcRequest::GetStatus => IpcResponse::Ok {
            message: None,
            data: Some(state.build_status().await),
        },
        IpcRequest::RefreshDiscovery => {
            let _ = state.refresh_discovery_tx.send(());
            IpcResponse::Ok {
                message: Some("Varredura da rede disparada".to_string()),
                data: Some(state.build_status().await),
            }
        }
        IpcRequest::Pair { device_id } => {
            match initiate_pair(state.clone(), virtual_out.clone(), &device_id).await {
                Ok(msg) => IpcResponse::Ok {
                    message: Some(msg),
                    data: Some(state.build_status().await),
                },
                Err(e) => IpcResponse::Error {
                    message: e.to_string(),
                },
            }
        }
        IpcRequest::RespondPair { request_id, accept } => {
            let mut map = state.pending_pairs.write().await;
            let key = if map.contains_key(&request_id) {
                Some(request_id)
            } else {
                map.iter()
                    .find(|(_, v)| v.request.device_id == request_id)
                    .map(|(k, _)| k.clone())
            };
            let entry = key.and_then(|k| map.remove(&k));
            match entry {
                Some(e) => {
                    let _ = e.responder.send(accept);
                    let msg = if accept {
                        format!("Pareamento com {} aceito e salvo", e.request.alias)
                    } else {
                        format!("Pareamento com {} recusado", e.request.alias)
                    };
                    drop(map);
                    state.emit_state_changed().await;
                    IpcResponse::Ok {
                        message: Some(msg),
                        data: Some(state.build_status().await),
                    }
                }
                None => IpcResponse::Error {
                    message: "Solicitação de pareamento não encontrada ou expirada (limite de 60s)".to_string(),
                },
            }
        }
        IpcRequest::Unpair { device_id } => match state.unpair_peer(&device_id).await {
            Ok(()) => IpcResponse::Ok {
                message: Some("Dispositivo removido dos pareados".to_string()),
                data: Some(state.build_status().await),
            },
            Err(e) => IpcResponse::Error {
                message: e.to_string(),
            },
        },
        IpcRequest::SetDefaultTarget { device_id } => {
            let mut cfg = state.config.write().await;
            cfg.default_target_id = device_id;
            let res = cfg.save(&state.data_dir);
            drop(cfg);
            state.emit_state_changed().await;
            match res {
                Ok(()) => IpcResponse::Ok {
                    message: Some("Alvo padrão atualizado".to_string()),
                    data: Some(state.build_status().await),
                },
                Err(e) => IpcResponse::Error {
                    message: e.to_string(),
                },
            }
        }
        IpcRequest::ToggleControl { target_device_id } => {
            match state.toggle_control(target_device_id).await {
                Ok(msg) => IpcResponse::Ok {
                    message: Some(msg),
                    data: Some(state.build_status().await),
                },
                Err(e) => IpcResponse::Error {
                    message: e.to_string(),
                },
            }
        }
        IpcRequest::ReleaseControl => {
            state.release_control().await;
            IpcResponse::Ok {
                message: Some("Controle liberado para este computador".to_string()),
                data: Some(state.build_status().await),
            }
        }
        IpcRequest::UpdateConfig { alias, shortcut } => {
            let mut cfg = state.config.write().await;
            if let Some(a) = alias {
                let trimmed = a.trim().to_string();
                if !trimmed.is_empty() {
                    cfg.alias = trimmed;
                }
            }
            if let Some(sc) = shortcut.clone() {
                if !sc.keys.is_empty() {
                    cfg.shortcut = sc;
                }
            }
            let res = cfg.save(&state.data_dir);
            let updated_sc = cfg.shortcut.clone();
            drop(cfg);

            if shortcut.is_some() {
                let _ = state
                    .input_cmd_tx
                    .send(InputCommand::UpdateShortcut(updated_sc))
                    .await;
            }
            state.emit_state_changed().await;
            match res {
                Ok(()) => IpcResponse::Ok {
                    message: Some("Configurações salvas".to_string()),
                    data: Some(state.build_status().await),
                },
                Err(e) => IpcResponse::Error {
                    message: e.to_string(),
                },
            }
        }
        IpcRequest::UpdatePeripherals { peripherals } => {
            let mut cfg = state.config.write().await;
            cfg.peripherals = peripherals.clone();
            let res = cfg.save(&state.data_dir);
            drop(cfg);

            let _ = state
                .input_cmd_tx
                .send(InputCommand::UpdatePeripherals(peripherals))
                .await;
            state.emit_state_changed().await;
            match res {
                Ok(()) => IpcResponse::Ok {
                    message: Some("Preferências de periféricos salvas".to_string()),
                    data: Some(state.build_status().await),
                },
                Err(e) => IpcResponse::Error {
                    message: e.to_string(),
                },
            }
        }
        IpcRequest::Subscribe => unreachable!(),
    };

    send_resp(&mut write_half, &resp).await?;
    Ok(())
}

async fn send_resp<W: AsyncWriteExt + Unpin>(w: &mut W, resp: &IpcResponse) -> Result<()> {
    let mut s = serde_json::to_string(resp)?;
    s.push('\n');
    w.write_all(s.as_bytes()).await?;
    w.flush().await?;
    Ok(())
}
