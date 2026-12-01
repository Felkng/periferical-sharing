use anyhow::{anyhow, Context, Result};
use clap::{Parser, Subcommand};
use common::default_socket_path;
use common::ipc::{DaemonEvent, IpcRequest, IpcResponse};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

#[derive(Parser)]
#[command(name = "peripherical-sharing-ctl", about = "CLI de controle do peripherical-sharing")]
struct Cli {
    #[arg(long, env = "PERIPHERICAL_SHARING_SOCKET", default_value_os_t = default_socket_path())]
    socket: PathBuf,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Mostra o status atual do daemon, peers e controle de periféricos
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Alterna o controle dos periféricos entre este PC e o dispositivo pareado
    Toggle {
        #[arg(long)]
        target: Option<String>,
    },
    /// Devolve imediatamente os periféricos para este computador
    Release,
    /// Solicita pareamento com um device_id descoberto na rede
    Pair { device_id: String },
    /// Aceita uma solicitação de pareamento recebida
    Accept {
        /// request_id ou device_id da solicitação. Se omitido, aceita a primeira solicitação pendente.
        id: Option<String>,
    },
    /// Recusa uma solicitação de pareamento recebida
    Reject {
        /// request_id ou device_id da solicitação. Se omitido, recusa a primeira solicitação pendente.
        id: Option<String>,
    },
    /// Remove um dispositivo da lista de pareados
    Unpair { device_id: String },
    /// Escuta eventos do daemon e exibe notificações nativas (notify-send / swaync)
    WatchNotify,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::WatchNotify => watch_notify(&cli.socket).await,
        Commands::Status { json } => {
            let resp = send_request(&cli.socket, &IpcRequest::GetStatus).await?;
            match resp {
                IpcResponse::Ok { data: Some(st), .. } => {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&st)?);
                    } else {
                        println!("Dispositivo: {} ({})", st.alias, st.short_fingerprint);
                        println!("IPs locais:  {}", st.local_ips.join(", "));
                        println!("Atalho:      {}", st.shortcut_label);
                        if let Some(ref alias) = st.active_remote_target_alias {
                            println!("Controle:    REMOTO -> {}", alias);
                        } else if let Some(ref from) = st.receiving_from_alias {
                            println!("Controle:    RECEBENDO DE {}", from);
                        } else {
                            println!("Controle:    LOCAL");
                        }
                        println!("Pareados ({}):", st.saved_peers.len());
                        for p in &st.saved_peers {
                            let state = if p.connected {
                                "conectado"
                            } else if p.online {
                                "online"
                            } else {
                                "offline"
                            };
                            println!(
                                "  - {} [{}] ({}) {}",
                                p.peer.alias,
                                p.short_fingerprint,
                                state,
                                p.current_ip.as_deref().unwrap_or("-")
                            );
                        }
                        println!("Descobertos na rede ({}):", st.discovered.len());
                        for d in &st.discovered {
                            println!(
                                "  - {} [{}] ({}) id={}",
                                d.alias, d.short_fingerprint, d.ip, d.device_id
                            );
                        }
                        if !st.pending_requests.is_empty() {
                            println!("\nSolicitações de pareamento pendentes ({}):", st.pending_requests.len());
                            for req in &st.pending_requests {
                                println!(
                                    "  * {} [{}] ({}) id={}\n    -> Aceitar: peripherical-sharing-ctl accept {}\n    -> Recusar: peripherical-sharing-ctl reject {}",
                                    req.alias, req.short_fingerprint, req.ip, req.device_id, req.request_id, req.request_id
                                );
                            }
                        }
                    }
                    Ok(())
                }
                IpcResponse::Error { message } => Err(anyhow!(message)),
                _ => Ok(()),
            }
        }
        Commands::Toggle { target } => {
            let resp = send_request(
                &cli.socket,
                &IpcRequest::ToggleControl {
                    target_device_id: target,
                },
            )
            .await?;
            print_simple(resp)
        }
        Commands::Release => {
            let resp = send_request(&cli.socket, &IpcRequest::ReleaseControl).await?;
            print_simple(resp)
        }
        Commands::Pair { device_id } => {
            let resp = send_request(&cli.socket, &IpcRequest::Pair { device_id }).await?;
            print_simple(resp)
        }
        Commands::Accept { id } => {
            let req_id = resolve_pending_request_id(&cli.socket, id).await?;
            let resp = send_request(
                &cli.socket,
                &IpcRequest::RespondPair {
                    request_id: req_id,
                    accept: true,
                },
            )
            .await?;
            print_simple(resp)
        }
        Commands::Reject { id } => {
            let req_id = resolve_pending_request_id(&cli.socket, id).await?;
            let resp = send_request(
                &cli.socket,
                &IpcRequest::RespondPair {
                    request_id: req_id,
                    accept: false,
                },
            )
            .await?;
            print_simple(resp)
        }
        Commands::Unpair { device_id } => {
            let resp = send_request(&cli.socket, &IpcRequest::Unpair { device_id }).await?;
            print_simple(resp)
        }
    }
}

async fn resolve_pending_request_id(socket: &PathBuf, id: Option<String>) -> Result<String> {
    let resp = send_request(socket, &IpcRequest::GetStatus).await?;
    let status = match resp {
        IpcResponse::Ok { data: Some(st), .. } => st,
        IpcResponse::Error { message } => return Err(anyhow!(message)),
        _ => return Err(anyhow!("Não foi possível obter status do daemon")),
    };

    if let Some(target) = id {
        if let Some(found) = status
            .pending_requests
            .iter()
            .find(|r| r.request_id == target || r.device_id == target)
        {
            return Ok(found.request_id.clone());
        }
        return Ok(target);
    }

    match status.pending_requests.len() {
        0 => Err(anyhow!("Nenhum pedido de pareamento pendente no momento.")),
        1 => Ok(status.pending_requests[0].request_id.clone()),
        _ => {
            let list = status
                .pending_requests
                .iter()
                .map(|r| format!("  - {} [{}] id={} (req={})", r.alias, r.short_fingerprint, r.device_id, r.request_id))
                .collect::<Vec<_>>()
                .join("\n");
            Err(anyhow!(
                "Existem múltiplos pedidos de pareamento pendentes. Especifique o ID:\n{}",
                list
            ))
        }
    }
}

fn print_simple(resp: IpcResponse) -> Result<()> {
    match resp {
        IpcResponse::Ok { message, .. } => {
            if let Some(m) = message {
                println!("{}", m);
            }
            Ok(())
        }
        IpcResponse::Error { message } => Err(anyhow!(message)),
    }
}

async fn send_request(socket: &PathBuf, req: &IpcRequest) -> Result<IpcResponse> {
    let mut stream = UnixStream::connect(socket)
        .await
        .with_context(|| format!("Não foi possível conectar ao daemon em {}", socket.display()))?;
    let mut line = serde_json::to_string(req)?;
    line.push('\n');
    stream.write_all(line.as_bytes()).await?;
    stream.flush().await?;

    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    reader.read_line(&mut reply).await?;
    let resp: IpcResponse = serde_json::from_str(&reply)?;
    Ok(resp)
}

const REMOTE_AUDIO_SINK_NAME: &str = "peripherical_sharing_remote";

#[derive(Default)]
struct AudioBridgeState {
    prev_default_sink: Option<String>,
    tunnel_module_id: Option<String>,
}

async fn watch_notify(socket: &PathBuf) -> Result<()> {
    let mut audio_state = AudioBridgeState::default();
    loop {
        match UnixStream::connect(socket).await {
            Ok(mut stream) => {
                let mut req = serde_json::to_string(&IpcRequest::Subscribe)?;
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
                                    handle_event_notify(ev, &mut audio_state).await;
                                }
                            }
                        }
                    }
                }
            }
            Err(_) => {}
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

async fn handle_event_notify(ev: DaemonEvent, audio: &mut AudioBridgeState) {
    match ev {
        DaemonEvent::ControlSwitched {
            remote: true,
            target_alias,
        } => {
            let name = target_alias.unwrap_or_else(|| "Dispositivo remoto".to_string());
            send_notification(
                "normal",
                "Peripherical Sharing",
                &format!("Teclado e mouse ativos em: {}", name),
            );
        }
        DaemonEvent::ControlSwitched { remote: false, .. } => {
            send_notification(
                "low",
                "Peripherical Sharing",
                "Teclado e mouse retornaram para este computador",
            );
        }
        DaemonEvent::RemoteAudioChanged {
            active: true,
            server_ip: Some(ip),
            port,
            alias,
        } => {
            enable_remote_audio_tunnel(audio, &ip, port).await;
            let host = alias.unwrap_or(ip);
            send_notification(
                "low",
                "Áudio Compartilhado",
                &format!("Saída de áudio redirecionada para {}", host),
            );
        }
        DaemonEvent::RemoteAudioChanged { active: false, .. }
        | DaemonEvent::RemoteAudioChanged {
            active: true,
            server_ip: None,
            ..
        } => {
            disable_remote_audio_tunnel(audio);
        }
        DaemonEvent::PairRequestReceived { request } => {
            send_notification(
                "critical",
                "Pedido de Pareamento",
                &format!(
                    "{} ({}) quer parear. Código: {}. Abra o Peripherical Sharing para aceitar.",
                    request.alias, request.ip, request.short_fingerprint
                ),
            );
        }
        DaemonEvent::PairCompleted { alias, accepted } => {
            let body = if accepted {
                format!("Pareamento com {} concluído e salvo!", alias)
            } else {
                format!("Pareamento com {} foi recusado.", alias)
            };
            send_notification("normal", "Peripherical Sharing", &body);
        }
        DaemonEvent::StateChanged { status } => {
            sync_local_tcp_audio_server(&status.peripherals);
        }
    }
}

fn sync_local_tcp_audio_server(peripherals: &common::config::PeripheralsConfig) {
    let Ok(out) = Command::new("pactl")
        .args(["list", "short", "modules"])
        .output()
    else {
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

async fn enable_remote_audio_tunnel(audio: &mut AudioBridgeState, server_ip: &str, port: u16) {
    // Save current local default sink if not already our remote tunnel
    if audio.prev_default_sink.is_none() {
        if let Ok(out) = Command::new("pactl").args(["get-default-sink"]).output() {
            let current = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !current.is_empty() && current != REMOTE_AUDIO_SINK_NAME {
                audio.prev_default_sink = Some(current);
            }
        }
    }

    // Remove any existing tunnel module first
    unload_existing_tunnels();

    let server_arg = format!("server=tcp:{}:{}", server_ip, port);
    let sink_arg = format!("sink_name={}", REMOTE_AUDIO_SINK_NAME);
    if let Ok(out) = Command::new("pactl")
        .args([
            "load-module",
            "module-tunnel-sink",
            &server_arg,
            &sink_arg,
            "sink_properties=device.description=Peripherical_Sharing_Audio",
        ])
        .output()
    {
        let mod_id = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !mod_id.is_empty() && mod_id.chars().all(|c| c.is_ascii_digit()) {
            audio.tunnel_module_id = Some(mod_id);
        }
    }

    // Give PipeWire a moment to expose the new tunnel sink, then route all streams to it
    tokio::time::sleep(Duration::from_millis(250)).await;
    let _ = Command::new("pactl")
        .args(["set-default-sink", REMOTE_AUDIO_SINK_NAME])
        .output();
    move_all_sink_inputs(REMOTE_AUDIO_SINK_NAME);
}

fn disable_remote_audio_tunnel(audio: &mut AudioBridgeState) {
    if let Some(prev) = audio.prev_default_sink.take() {
        let _ = Command::new("pactl")
            .args(["set-default-sink", &prev])
            .output();
        move_all_sink_inputs(&prev);
    }
    if let Some(id) = audio.tunnel_module_id.take() {
        let _ = Command::new("pactl").args(["unload-module", &id]).output();
    }
    unload_existing_tunnels();
}

fn unload_existing_tunnels() {
    if let Ok(out) = Command::new("pactl")
        .args(["list", "short", "modules"])
        .output()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if line.contains("module-tunnel-sink") && line.contains(REMOTE_AUDIO_SINK_NAME) {
                if let Some(id) = line.split_whitespace().next() {
                    let _ = Command::new("pactl").args(["unload-module", id]).output();
                }
            }
        }
    }
}

fn move_all_sink_inputs(target_sink: &str) {
    if let Ok(out) = Command::new("pactl")
        .args(["list", "short", "sink-inputs"])
        .output()
    {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some(id) = line.split_whitespace().next() {
                let _ = Command::new("pactl")
                    .args(["move-sink-input", id, target_sink])
                    .output();
            }
        }
    }
}

fn send_notification(urgency: &str, title: &str, body: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = urgency;
        let escaped_title = title.replace('\\', "\\\\").replace('"', "\\\"");
        let escaped_body = body.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!(
            "display notification \"{}\" with title \"{}\"",
            escaped_body, escaped_title
        );
        let _ = Command::new("osascript")
            .args(["-e", &script])
            .spawn();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = Command::new("notify-send")
            .args(["-a", "Peripherical Sharing", "-u", urgency, title, body])
            .spawn();
    }
}
