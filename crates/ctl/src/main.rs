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
#[command(name = "periferical-sharing-ctl", about = "CLI de controle do periferical-sharing")]
struct Cli {
    #[arg(long, env = "PERIFERICAL_SHARING_SOCKET", default_value_os_t = default_socket_path())]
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
                                    "  * {} [{}] ({}) id={}\n    -> Aceitar: periferical-sharing-ctl accept {}\n    -> Recusar: periferical-sharing-ctl reject {}",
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

async fn watch_notify(socket: &PathBuf) -> Result<()> {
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
                                    handle_event_notify(ev);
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

fn handle_event_notify(ev: DaemonEvent) {
    match ev {
        DaemonEvent::ControlSwitched {
            remote: true,
            target_alias,
        } => {
            let name = target_alias.unwrap_or_else(|| "Dispositivo remoto".to_string());
            send_notification(
                "normal",
                "Periferical Sharing",
                &format!("Teclado e mouse ativos em: {}", name),
            );
        }
        DaemonEvent::ControlSwitched { remote: false, .. } => {
            send_notification(
                "low",
                "Periferical Sharing",
                "Teclado e mouse retornaram para este computador",
            );
        }
        DaemonEvent::PairRequestReceived { request } => {
            send_notification(
                "critical",
                "Pedido de Pareamento",
                &format!(
                    "{} ({}) quer parear. Código: {}. Abra o Periferical Sharing para aceitar.",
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
            send_notification("normal", "Periferical Sharing", &body);
        }
        DaemonEvent::StateChanged { .. } => {}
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
            .args(["-a", "Periferical Sharing", "-u", urgency, title, body])
            .spawn();
    }
}
