#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use common::config::ShortcutConfig;
use common::ipc::{DaemonEvent, DaemonStatus, IpcRequest, IpcResponse};
use common::DEFAULT_SOCKET_PATH;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

fn socket_path() -> PathBuf {
    std::env::var("PERIFERICAL_SHARING_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(DEFAULT_SOCKET_PATH))
}

async fn ipc_call(req: &IpcRequest) -> Result<IpcResponse, String> {
    let path = socket_path();
    let mut stream = UnixStream::connect(&path).await.map_err(|_| {
        format!(
            "Daemon periferical-sharingd offline ({}). Execute: sudo systemctl start periferical-sharingd",
            path.display()
        )
    })?;
    let mut line = serde_json::to_string(req).map_err(|e| e.to_string())?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    stream.flush().await.map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    reader
        .read_line(&mut reply)
        .await
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&reply).map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_status() -> Result<DaemonStatus, String> {
    match ipc_call(&IpcRequest::GetStatus).await? {
        IpcResponse::Ok {
            data: Some(status), ..
        } => Ok(status),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Resposta vazia do daemon".to_string()),
    }
}

#[tauri::command]
async fn refresh_discovery() -> Result<DaemonStatus, String> {
    match ipc_call(&IpcRequest::RefreshDiscovery).await? {
        IpcResponse::Ok {
            data: Some(status), ..
        } => Ok(status),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Resposta vazia do daemon".to_string()),
    }
}

#[tauri::command]
async fn pair_device(device_id: String) -> Result<String, String> {
    match ipc_call(&IpcRequest::Pair { device_id }).await? {
        IpcResponse::Ok { message, .. } => {
            Ok(message.unwrap_or_else(|| "Pareado com sucesso".to_string()))
        }
        IpcResponse::Error { message } => Err(message),
    }
}

#[tauri::command]
async fn respond_pair(request_id: String, accept: bool) -> Result<String, String> {
    match ipc_call(&IpcRequest::RespondPair { request_id, accept }).await? {
        IpcResponse::Ok { message, .. } => Ok(message.unwrap_or_else(|| "Atualizado".to_string())),
        IpcResponse::Error { message } => Err(message),
    }
}

#[tauri::command]
async fn unpair_device(device_id: String) -> Result<String, String> {
    match ipc_call(&IpcRequest::Unpair { device_id }).await? {
        IpcResponse::Ok { message, .. } => Ok(message.unwrap_or_else(|| "Removido".to_string())),
        IpcResponse::Error { message } => Err(message),
    }
}

#[tauri::command]
async fn set_default_target(device_id: Option<String>) -> Result<String, String> {
    match ipc_call(&IpcRequest::SetDefaultTarget { device_id }).await? {
        IpcResponse::Ok { message, .. } => Ok(message.unwrap_or_else(|| "Salvo".to_string())),
        IpcResponse::Error { message } => Err(message),
    }
}

#[tauri::command]
async fn toggle_control(target_device_id: Option<String>) -> Result<String, String> {
    match ipc_call(&IpcRequest::ToggleControl { target_device_id }).await? {
        IpcResponse::Ok { message, .. } => Ok(message.unwrap_or_else(|| "Alternado".to_string())),
        IpcResponse::Error { message } => Err(message),
    }
}

#[tauri::command]
async fn update_config(
    alias: Option<String>,
    shortcut_keys: Option<Vec<String>>,
) -> Result<String, String> {
    let shortcut = shortcut_keys.map(|keys| ShortcutConfig { keys });
    match ipc_call(&IpcRequest::UpdateConfig { alias, shortcut }).await? {
        IpcResponse::Ok { message, .. } => Ok(message.unwrap_or_else(|| "Salvo".to_string())),
        IpcResponse::Error { message } => Err(message),
    }
}

fn spawn_event_bridge(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let path = socket_path();
            if let Ok(mut stream) = UnixStream::connect(&path).await {
                let mut req = serde_json::to_string(&IpcRequest::Subscribe).unwrap();
                req.push('\n');
                if stream.write_all(req.as_bytes()).await.is_ok() {
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    loop {
                        line.clear();
                        match reader.read_line(&mut line).await {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {
                                if let Ok(ev) = serde_json::from_str::<DaemonEvent>(&line) {
                                    let _ = app.emit("daemon-event", ev);
                                }
                            }
                        }
                    }
                }
            }
            let _ = app.emit("daemon-offline", true);
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

fn main() {
    // Workaround for Wayland/Hyprland WebKitGTK DMA-BUF blank screen issues on some GPUs
    if std::env::var("WEBKIT_DISABLE_DMABUF_RENDERER").is_err() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }

    tauri::Builder::default()
        .setup(|app| {
            spawn_event_bridge(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            refresh_discovery,
            pair_device,
            respond_pair,
            unpair_device,
            set_default_target,
            toggle_control,
            update_config,
        ])
        .run(tauri::generate_context!())
        .expect("error while running periferical-sharing");
}
