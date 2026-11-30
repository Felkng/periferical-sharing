use anyhow::{anyhow, Result};
use chrono::Utc;
use common::config::TrustedPeer;
use common::ipc::{DaemonEvent, PendingPairRequest};
use common::protocol::{
    short_fingerprint, NetMessage, WireInputEvent, FRAME_INPUT_EVENT, FRAME_JSON,
};
use rustls::pki_types::ServerName;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio_rustls::{TlsAcceptor, TlsConnector};
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::input::VirtualOutput;
use crate::state::{AppState, OutboundFrame, PeerConnection, PendingPairEntry};
use crate::tls::build_client_config;

enum IncomingFrame {
    Json(NetMessage),
    Input(WireInputEvent),
}

async fn write_frame<W: AsyncWrite + Unpin>(w: &mut W, frame: &OutboundFrame) -> Result<()> {
    match frame {
        OutboundFrame::Json(msg) => {
            let payload = serde_json::to_vec(msg)?;
            let len = payload.len() as u32;
            let mut header = [0u8; 5];
            header[0] = FRAME_JSON;
            header[1..5].copy_from_slice(&len.to_be_bytes());
            w.write_all(&header).await?;
            w.write_all(&payload).await?;
            w.flush().await?;
        }
        OutboundFrame::Input(ev) => {
            let mut buf = [0u8; 9];
            buf[0] = FRAME_INPUT_EVENT;
            buf[1..9].copy_from_slice(&ev.to_bytes());
            w.write_all(&buf).await?;
        }
    }
    Ok(())
}

async fn read_frame<R: AsyncRead + Unpin>(r: &mut R) -> Result<IncomingFrame> {
    let mut tag = [0u8; 1];
    r.read_exact(&mut tag).await?;
    match tag[0] {
        FRAME_JSON => {
            let mut len_buf = [0u8; 4];
            r.read_exact(&mut len_buf).await?;
            let len = u32::from_be_bytes(len_buf) as usize;
            if len > 1024 * 1024 {
                return Err(anyhow!("JSON frame too large: {}", len));
            }
            let mut payload = vec![0u8; len];
            r.read_exact(&mut payload).await?;
            let msg: NetMessage = serde_json::from_slice(&payload)?;
            Ok(IncomingFrame::Json(msg))
        }
        FRAME_INPUT_EVENT => {
            let mut buf = [0u8; 8];
            r.read_exact(&mut buf).await?;
            Ok(IncomingFrame::Input(WireInputEvent::from_bytes(buf)))
        }
        other => Err(anyhow!("Unknown frame tag: 0x{:02x}", other)),
    }
}

pub async fn run_tls_server(
    state: Arc<AppState>,
    acceptor: TlsAcceptor,
    virtual_out: Arc<VirtualOutput>,
) -> Result<()> {
    let port = state.config.read().await.transfer_port;
    let listener = TcpListener::bind(("0.0.0.0", port)).await?;
    info!("TLS transfer server listening on TCP 0.0.0.0:{}", port);

    loop {
        let (stream, addr) = listener.accept().await?;
        let _ = stream.set_nodelay(true);
        let acceptor = acceptor.clone();
        let state = state.clone();
        let vout = virtual_out.clone();

        tokio::spawn(async move {
            if let Err(e) = handle_incoming_tcp(stream, addr, acceptor, state, vout).await {
                debug!("Incoming TLS connection {} ended: {}", addr, e);
            }
        });
    }
}

async fn handle_incoming_tcp(
    stream: TcpStream,
    addr: SocketAddr,
    acceptor: TlsAcceptor,
    state: Arc<AppState>,
    virtual_out: Arc<VirtualOutput>,
) -> Result<()> {
    let tls_stream = acceptor.accept(stream).await?;
    let (mut reader, mut writer) = tokio::io::split(tls_stream);
    let peer_ip = addr.ip().to_string();

    let first = read_frame(&mut reader).await?;
    let IncomingFrame::Json(msg) = first else {
        return Err(anyhow!("Expected JSON handshake first"));
    };

    match msg {
        NetMessage::PairRequest {
            device_id,
            alias,
            fingerprint,
            transfer_port,
        } => {
            info!("Received PairRequest from {} ({}) at {}", alias, device_id, peer_ip);
            let request_id = Uuid::new_v4().to_string();
            let (tx_decision, rx_decision) = oneshot::channel();
            let req = PendingPairRequest {
                request_id: request_id.clone(),
                device_id: device_id.clone(),
                alias: alias.clone(),
                ip: peer_ip.clone(),
                short_fingerprint: short_fingerprint(&fingerprint),
                fingerprint: fingerprint.clone(),
                transfer_port,
                received_at: Utc::now(),
            };
            state.pending_pairs.write().await.insert(
                request_id.clone(),
                PendingPairEntry {
                    request: req.clone(),
                    responder: tx_decision,
                },
            );
            let _ = state
                .events_tx
                .send(DaemonEvent::PairRequestReceived { request: req });
            state.emit_state_changed().await;

            let accepted = tokio::time::timeout(Duration::from_secs(60), rx_decision)
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or(false);

            state.pending_pairs.write().await.remove(&request_id);

            let cfg = state.config.read().await.clone();
            let resp = NetMessage::PairResponse {
                accepted,
                device_id: cfg.device_id,
                alias: cfg.alias,
                fingerprint: state.fingerprint.clone(),
                reason: if accepted {
                    None
                } else {
                    Some("Pareamento recusado ou tempo esgotado".to_string())
                },
            };
            write_frame(&mut writer, &OutboundFrame::Json(resp)).await?;

            let _ = state.events_tx.send(DaemonEvent::PairCompleted {
                alias: alias.clone(),
                accepted,
            });

            if accepted {
                state
                    .save_trusted_peer(TrustedPeer {
                        device_id: device_id.clone(),
                        alias: alias.clone(),
                        fingerprint,
                        last_ip: Some(peer_ip.clone()),
                        transfer_port,
                        auto_connect: true,
                        paired_at: Utc::now(),
                    })
                    .await?;
                run_peer_session(state, virtual_out, device_id, alias, peer_ip, reader, writer)
                    .await?;
            } else {
                state.emit_state_changed().await;
            }
        }
        NetMessage::Hello {
            device_id,
            alias,
            fingerprint,
            transfer_port,
        } => {
            let trusted = state.peers.read().await.find(&device_id).cloned();
            let Some(peer) = trusted else {
                write_frame(
                    &mut writer,
                    &OutboundFrame::Json(NetMessage::AuthRejected {
                        reason: "Dispositivo não pareado".to_string(),
                    }),
                )
                .await?;
                return Ok(());
            };
            if peer.fingerprint != fingerprint {
                write_frame(
                    &mut writer,
                    &OutboundFrame::Json(NetMessage::AuthRejected {
                        reason: "Fingerprint TLS inválido".to_string(),
                    }),
                )
                .await?;
                return Ok(());
            }

            // Update last IP/alias
            {
                let mut peers = state.peers.write().await;
                if let Some(p) = peers.peers.iter_mut().find(|p| p.device_id == device_id) {
                    p.last_ip = Some(peer_ip.clone());
                    p.alias = alias.clone();
                    p.transfer_port = transfer_port;
                    let _ = peers.save(&state.data_dir);
                }
            }

            let cfg = state.config.read().await.clone();
            write_frame(
                &mut writer,
                &OutboundFrame::Json(NetMessage::AuthOk {
                    device_id: cfg.device_id,
                    alias: cfg.alias,
                }),
            )
            .await?;

            run_peer_session(state, virtual_out, device_id, alias, peer_ip, reader, writer).await?;
        }
        _ => {
            return Err(anyhow!("Unexpected initial message"));
        }
    }
    Ok(())
}

pub async fn initiate_pair(
    state: Arc<AppState>,
    virtual_out: Arc<VirtualOutput>,
    target_device_id: &str,
) -> Result<String> {
    let disc = state
        .discovered
        .read()
        .await
        .get(target_device_id)
        .cloned()
        .ok_or_else(|| anyhow!("Dispositivo não encontrado no radar da rede"))?;

    let (client_cfg, captured_fp) = build_client_config();
    let connector = TlsConnector::from(client_cfg);
    let tcp = tokio::time::timeout(
        Duration::from_secs(5),
        TcpStream::connect((disc.ip.as_str(), disc.transfer_port)),
    )
    .await
    .map_err(|_| anyhow!("Tempo esgotado ao conectar em {}", disc.ip))??;
    let _ = tcp.set_nodelay(true);

    let server_name = ServerName::try_from("localhost".to_string())?;
    let tls_stream = connector.connect(server_name, tcp).await?;

    let remote_tls_fp = captured_fp
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| anyhow!("Não foi possível ler o fingerprint TLS do peer"))?;

    if remote_tls_fp != disc.fingerprint {
        return Err(anyhow!(
            "Fingerprint TLS não corresponde ao anúncio da rede"
        ));
    }

    let (mut reader, mut writer) = tokio::io::split(tls_stream);
    let cfg = state.config.read().await.clone();
    write_frame(
        &mut writer,
        &OutboundFrame::Json(NetMessage::PairRequest {
            device_id: cfg.device_id,
            alias: cfg.alias,
            fingerprint: state.fingerprint.clone(),
            transfer_port: cfg.transfer_port,
        }),
    )
    .await?;

    let reply = tokio::time::timeout(Duration::from_secs(65), read_frame(&mut reader))
        .await
        .map_err(|_| anyhow!("Tempo esgotado aguardando confirmação no outro dispositivo"))??;

    match reply {
        IncomingFrame::Json(NetMessage::PairResponse {
            accepted: true,
            device_id,
            alias,
            fingerprint,
            ..
        }) => {
            if fingerprint != remote_tls_fp {
                return Err(anyhow!("Fingerprint divergente na confirmação"));
            }
            state
                .save_trusted_peer(TrustedPeer {
                    device_id: device_id.clone(),
                    alias: alias.clone(),
                    fingerprint,
                    last_ip: Some(disc.ip.clone()),
                    transfer_port: disc.transfer_port,
                    auto_connect: true,
                    paired_at: Utc::now(),
                })
                .await?;

            let _ = state.events_tx.send(DaemonEvent::PairCompleted {
                alias: alias.clone(),
                accepted: true,
            });

            let state_bg = state.clone();
            let vout_bg = virtual_out.clone();
            let ip_bg = disc.ip.clone();
            let alias_bg = alias.clone();
            tokio::spawn(async move {
                let _ = run_peer_session(
                    state_bg, vout_bg, device_id, alias_bg, ip_bg, reader, writer,
                )
                .await;
            });

            Ok(format!("Pareado com {} com sucesso", alias))
        }
        IncomingFrame::Json(NetMessage::PairResponse {
            accepted: false,
            reason,
            ..
        }) => Err(anyhow!(
            "{}",
            reason.unwrap_or_else(|| "Pareamento recusado".to_string())
        )),
        _ => Err(anyhow!("Resposta inesperada durante pareamento")),
    }
}

pub async fn run_auto_connector(state: Arc<AppState>, virtual_out: Arc<VirtualOutput>) {
    let mut interval = tokio::time::interval(Duration::from_secs(3));
    loop {
        interval.tick().await;
        let own_id = state.config.read().await.device_id.clone();
        let peers = state.peers.read().await.peers.clone();

        for peer in peers {
            if !peer.auto_connect {
                continue;
            }
            if state.connections.read().await.contains_key(&peer.device_id) {
                continue;
            }

            let target_ip_port = {
                let disc = state.discovered.read().await;
                if let Some(d) = disc.get(&peer.device_id) {
                    Some((d.ip.clone(), d.transfer_port))
                } else {
                    peer.last_ip.clone().map(|ip| (ip, peer.transfer_port))
                }
            };

            let Some((ip, port)) = target_ip_port else {
                continue;
            };

            // Avoid both sides racing at the exact same millisecond:
            // smaller device_id connects immediately; larger connects if peer is discovered.
            if own_id > peer.device_id && state.discovered.read().await.contains_key(&peer.device_id)
            {
                continue;
            }

            let state_c = state.clone();
            let vout_c = virtual_out.clone();
            tokio::spawn(async move {
                if let Err(e) = connect_trusted_peer(state_c, vout_c, peer, ip, port).await {
                    debug!("Auto-connect attempt failed: {}", e);
                }
            });
        }
    }
}

async fn connect_trusted_peer(
    state: Arc<AppState>,
    virtual_out: Arc<VirtualOutput>,
    peer: TrustedPeer,
    ip: String,
    port: u16,
) -> Result<()> {
    if state.connections.read().await.contains_key(&peer.device_id) {
        return Ok(());
    }

    let (client_cfg, captured_fp) = build_client_config();
    let connector = TlsConnector::from(client_cfg);
    let tcp = tokio::time::timeout(
        Duration::from_secs(3),
        TcpStream::connect((ip.as_str(), port)),
    )
    .await??;
    let _ = tcp.set_nodelay(true);

    let server_name = ServerName::try_from("localhost".to_string())?;
    let tls_stream = connector.connect(server_name, tcp).await?;

    let remote_fp = captured_fp
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| anyhow!("Missing remote TLS fingerprint"))?;

    if remote_fp != peer.fingerprint {
        return Err(anyhow!("Trusted peer fingerprint mismatch"));
    }

    let (mut reader, mut writer) = tokio::io::split(tls_stream);
    let cfg = state.config.read().await.clone();
    write_frame(
        &mut writer,
        &OutboundFrame::Json(NetMessage::Hello {
            device_id: cfg.device_id,
            alias: cfg.alias,
            fingerprint: state.fingerprint.clone(),
            transfer_port: cfg.transfer_port,
        }),
    )
    .await?;

    match read_frame(&mut reader).await? {
        IncomingFrame::Json(NetMessage::AuthOk { alias, .. }) => {
            run_peer_session(state, virtual_out, peer.device_id, alias, ip, reader, writer).await
        }
        IncomingFrame::Json(NetMessage::AuthRejected { reason }) => {
            Err(anyhow!("Auth rejected: {}", reason))
        }
        _ => Err(anyhow!("Unexpected auth reply")),
    }
}

async fn run_peer_session<R, W>(
    state: Arc<AppState>,
    virtual_out: Arc<VirtualOutput>,
    device_id: String,
    alias: String,
    ip: String,
    mut reader: R,
    mut writer: W,
) -> Result<()>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (tx, mut rx) = mpsc::channel::<OutboundFrame>(512);
    {
        let mut conns = state.connections.write().await;
        conns.insert(
            device_id.clone(),
            PeerConnection {
                alias: alias.clone(),
                ip: ip.clone(),
                tx: tx.clone(),
            },
        );
    }
    info!("Connected to trusted peer {} ({}) at {}", alias, device_id, ip);
    state.emit_state_changed().await;

    // Writer + keepalive task
    let writer_handle = tokio::spawn(async move {
        let mut ping_interval = tokio::time::interval(Duration::from_secs(5));
        loop {
            tokio::select! {
                maybe_frame = rx.recv() => {
                    let Some(frame) = maybe_frame else { break; };
                    if write_frame(&mut writer, &frame).await.is_err() {
                        break;
                    }
                }
                _ = ping_interval.tick() => {
                    let ping = OutboundFrame::Json(NetMessage::Ping { ts: Utc::now().timestamp() });
                    if write_frame(&mut writer, &ping).await.is_err() {
                        break;
                    }
                }
            }
        }
    });

    // Reader loop
    let mut receiving_active = false;
    loop {
        match tokio::time::timeout(Duration::from_secs(15), read_frame(&mut reader)).await {
            Ok(Ok(IncomingFrame::Input(ev))) => {
                if let Err(e) = virtual_out.emit(ev) {
                    warn!("uinput emit error: {}", e);
                }
            }
            Ok(Ok(IncomingFrame::Json(msg))) => match msg {
                NetMessage::ControlAcquire {
                    share_audio,
                    audio_port,
                } => {
                    receiving_active = true;
                    *state.receiving_from.write().await = Some(alias.clone());
                    *state.receiving_from_id.write().await = Some(device_id.clone());
                    if share_audio {
                        let port = if audio_port == 0 { 4713 } else { audio_port };
                        let _ = state.events_tx.send(DaemonEvent::RemoteAudioChanged {
                            active: true,
                            server_ip: Some(ip.clone()),
                            port,
                            alias: Some(alias.clone()),
                        });
                    }
                    state.emit_state_changed().await;
                }
                NetMessage::ControlRelease => {
                    receiving_active = false;
                    virtual_out.release_all_modifiers();
                    *state.receiving_from.write().await = None;
                    *state.receiving_from_id.write().await = None;
                    let _ = state.events_tx.send(DaemonEvent::RemoteAudioChanged {
                        active: false,
                        server_ip: None,
                        port: 4713,
                        alias: None,
                    });
                    state.emit_state_changed().await;
                }
                NetMessage::RequestRelease => {
                    info!("Peer {} requested peripheral control release", alias);
                    state.release_control().await;
                }
                NetMessage::Ping { ts } => {
                    let _ = tx.send(OutboundFrame::Json(NetMessage::Pong { ts })).await;
                }
                NetMessage::Pong { .. } => {}
                _ => {}
            },
            Ok(Err(e)) => {
                debug!("Peer {} read closed: {}", alias, e);
                break;
            }
            Err(_) => {
                warn!("Peer {} keepalive timeout", alias);
                break;
            }
        }
    }

    writer_handle.abort();
    if receiving_active {
        virtual_out.release_all_modifiers();
        *state.receiving_from.write().await = None;
        *state.receiving_from_id.write().await = None;
        let _ = state.events_tx.send(DaemonEvent::RemoteAudioChanged {
            active: false,
            server_ip: None,
            port: 4713,
            alias: None,
        });
    }
    state.handle_peer_disconnected(&device_id).await;
    Ok(())
}
