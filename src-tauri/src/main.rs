#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use common::config::{PeripheralsConfig, ShortcutConfig};
use common::default_socket_path;
use common::ipc::{DaemonEvent, DaemonStatus, IpcRequest, IpcResponse};
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

fn socket_path() -> PathBuf {
    default_socket_path()
}

async fn ipc_call(req: &IpcRequest) -> Result<IpcResponse, String> {
    let path = socket_path();
    let mut stream = UnixStream::connect(&path).await.map_err(|_| {
        if cfg!(target_os = "macos") {
            format!(
                "Daemon peripherical-sharingd offline ({}). Execute: brew services start peripherical-sharing",
                path.display()
            )
        } else {
            format!(
                "Daemon peripherical-sharingd offline ({}). Execute: sudo systemctl start peripherical-sharingd",
                path.display()
            )
        }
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

#[derive(Debug, Clone, Serialize)]
struct AudioDeviceInfo {
    name: String,
    description: String,
    kind: String, // "output" | "input"
    is_default: bool,
}

fn sync_pipewire_audio_sharing(peripherals: &PeripheralsConfig) {
    #[cfg(target_os = "linux")]
    {
        let Ok(out) = Command::new("pactl").args(["list", "short", "modules"]).output() else {
            return;
        };
        let modules_txt = String::from_utf8_lossy(&out.stdout);
        let tcp_lines: Vec<&str> = modules_txt
            .lines()
            .filter(|l| l.contains("module-native-protocol-tcp"))
            .collect();

        if peripherals.share_audio {
            let already_ok = tcp_lines
                .iter()
                .any(|l| l.contains("port=4713") && l.contains("auth-anonymous=1"));
            if !already_ok {
                for line in &tcp_lines {
                    if let Some(id) = line.split_whitespace().next() {
                        let _ = Command::new("pactl").args(["unload-module", id]).output();
                    }
                }
                let _ = Command::new("pactl")
                    .args([
                        "load-module",
                        "module-native-protocol-tcp",
                        "port=4713",
                        "auth-anonymous=1",
                        "auth-ip-acl=127.0.0.1;192.168.0.0/16;10.0.0.0/8",
                    ])
                    .output();
            }
            if let Some(ref sink) = peripherals.preferred_audio_sink {
                let _ = Command::new("pactl")
                    .args(["set-default-sink", sink])
                    .output();
            }
        } else {
            for line in &tcp_lines {
                if let Some(id) = line.split_whitespace().next() {
                    let _ = Command::new("pactl").args(["unload-module", id]).output();
                }
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = peripherals;
    }
}

#[tauri::command]
async fn list_audio_devices() -> Result<Vec<AudioDeviceInfo>, String> {
    #[cfg(target_os = "linux")]
    {
        let default_sink = Command::new("pactl")
            .args(["get-default-sink"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        let default_source = Command::new("pactl")
            .args(["get-default-source"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();

        let mut devices = Vec::new();

        for (cmd_kind, kind_label, def_name) in [
            ("sinks", "output", &default_sink),
            ("sources", "input", &default_source),
        ] {
            if let Ok(out) = Command::new("pactl")
                .args(["-f", "json", "list", cmd_kind])
                .output()
            {
                if let Ok(arr) = serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout) {
                    for item in arr {
                        let name = item
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string();
                        if name.is_empty() || name.ends_with(".monitor") {
                            continue;
                        }
                        let description = item
                            .get("description")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&name)
                            .to_string();
                        devices.push(AudioDeviceInfo {
                            is_default: &name == def_name,
                            name,
                            description,
                            kind: kind_label.to_string(),
                        });
                    }
                }
            }
        }

        Ok(devices)
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(Vec::new())
    }
}

#[tauri::command]
async fn update_peripherals(peripherals: PeripheralsConfig) -> Result<DaemonStatus, String> {
    sync_pipewire_audio_sharing(&peripherals);
    match ipc_call(&IpcRequest::UpdatePeripherals { peripherals }).await? {
        IpcResponse::Ok {
            data: Some(status), ..
        } => Ok(status),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Resposta vazia do daemon".to_string()),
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
    #[cfg(target_os = "linux")]
    {
        // Workaround for Wayland/Hyprland WebKitGTK DMA-BUF blank screen issues on some GPUs
        if std::env::var("WEBKIT_DISABLE_DMABUF_RENDERER").is_err() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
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
            update_peripherals,
            list_audio_devices,
        ])
        .run(tauri::generate_context!())
        .expect("error while running peripherical-sharing");
}
