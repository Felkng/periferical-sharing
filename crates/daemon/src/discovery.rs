use anyhow::Result;
use chrono::Utc;
use common::protocol::DiscoveryBeacon;
use common::DISCOVERY_MULTICAST_ADDR;
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::UdpSocket;
use tracing::{debug, info, warn};

use crate::state::{AppState, DiscoveredEntry};

async fn build_beacon(state: &AppState, is_reply: bool) -> DiscoveryBeacon {
    let cfg = state.config.read().await.clone();
    let os_name = if cfg!(target_os = "macos") {
        "macOS".to_string()
    } else {
        std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|content| {
                for line in content.lines() {
                    if let Some(name) = line.strip_prefix("PRETTY_NAME=") {
                        return Some(name.trim_matches('"').to_string());
                    }
                }
                None
            })
            .unwrap_or_else(|| "Linux".to_string())
    };
    DiscoveryBeacon {
        protocol_version: DiscoveryBeacon::CURRENT_VERSION,
        device_id: cfg.device_id,
        alias: cfg.alias,
        os: os_name,
        transfer_port: cfg.transfer_port,
        fingerprint: state.fingerprint.clone(),
        is_reply,
    }
}

async fn broadcast_announcement(udp: &UdpSocket, state: &AppState, port: u16) {
    let beacon = build_beacon(state, false).await;
    let Ok(payload) = serde_json::to_vec(&beacon) else {
        return;
    };
    let multicast_target = SocketAddr::new(
        IpAddr::V4(DISCOVERY_MULTICAST_ADDR.parse::<Ipv4Addr>().unwrap()),
        port,
    );
    let broadcast_target = SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), port);

    let _ = udp.send_to(&payload, multicast_target).await;
    let _ = udp.send_to(&payload, broadcast_target).await;
    for bcast in subnet_broadcast_addrs(port) {
        let _ = udp.send_to(&payload, bcast).await;
    }
}

pub async fn run_discovery(state: Arc<AppState>) -> Result<()> {
    let port = state.config.read().await.discovery_port;
    let socket = bind_udp_discovery_socket(port)?;
    let udp = Arc::new(UdpSocket::from_std(socket)?);

    info!("LAN discovery listening on UDP 0.0.0.0:{}", port);

    // Announcer task (periodic every 2s + immediate on manual RefreshDiscovery)
    let state_ann = state.clone();
    let udp_ann = udp.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        let mut refresh_rx = state_ann.refresh_discovery_tx.subscribe();
        loop {
            tokio::select! {
                _ = interval.tick() => {
                    broadcast_announcement(&udp_ann, &state_ann, port).await;
                }
                _ = refresh_rx.recv() => {
                    debug!("Manual discovery refresh triggered");
                    broadcast_announcement(&udp_ann, &state_ann, port).await;
                }
            }
        }
    });

    // Stale peer pruner task
    let state_prune = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(3));
        loop {
            interval.tick().await;
            let now = Utc::now();
            let mut changed = false;
            {
                let mut map = state_prune.discovered.write().await;
                let before = map.len();
                map.retain(|_, v| (now - v.last_seen).num_seconds() <= 10);
                if map.len() != before {
                    changed = true;
                }
            }
            if changed {
                state_prune.emit_state_changed().await;
            }
        }
    });

    // Listener loop
    let mut buf = [0u8; 2048];
    loop {
        match udp.recv_from(&mut buf).await {
            Ok((n, addr)) => {
                let Ok(beacon) = serde_json::from_slice::<DiscoveryBeacon>(&buf[..n]) else {
                    continue;
                };
                if beacon.protocol_version != DiscoveryBeacon::CURRENT_VERSION {
                    continue;
                }
                let own_id = state.config.read().await.device_id.clone();
                if beacon.device_id == own_id {
                    continue;
                }

                // LocalSend-style unicast reply so asymmetric Wi-Fi/LAN routers never hide peers
                if !beacon.is_reply {
                    let reply_beacon = build_beacon(&state, true).await;
                    if let Ok(payload) = serde_json::to_vec(&reply_beacon) {
                        let unicast_target = SocketAddr::new(addr.ip(), port);
                        let _ = udp.send_to(&payload, unicast_target).await;
                    }
                }

                let ip = addr.ip().to_string();
                let mut changed = false;
                {
                    let mut map = state.discovered.write().await;
                    let entry = map.get(&beacon.device_id);
                    if entry.map(|e| (&e.ip, &e.alias)) != Some((&ip, &beacon.alias)) {
                        changed = true;
                        info!(
                            "Discovered peer {} ({}) at {} (reply={})",
                            beacon.alias, beacon.device_id, ip, beacon.is_reply
                        );
                    }
                    map.insert(
                        beacon.device_id.clone(),
                        DiscoveredEntry {
                            device_id: beacon.device_id.clone(),
                            alias: beacon.alias.clone(),
                            os: beacon.os,
                            ip: ip.clone(),
                            transfer_port: beacon.transfer_port,
                            fingerprint: beacon.fingerprint,
                            last_seen: Utc::now(),
                        },
                    );
                }

                // Update last_ip for paired peers automatically when DHCP changes
                {
                    let mut peers = state.peers.write().await;
                    if let Some(p) = peers
                        .peers
                        .iter_mut()
                        .find(|p| p.device_id == beacon.device_id)
                    {
                        if p.last_ip.as_deref() != Some(&ip) || p.alias != beacon.alias {
                            p.last_ip = Some(ip);
                            p.alias = beacon.alias;
                            p.transfer_port = beacon.transfer_port;
                            let _ = peers.save(&state.data_dir);
                            changed = true;
                        }
                    }
                }

                if changed {
                    state.emit_state_changed().await;
                }
            }
            Err(e) => {
                warn!("UDP discovery recv error: {}", e);
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    }
}

fn bind_udp_discovery_socket(port: u16) -> Result<std::net::UdpSocket> {
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    sock.set_reuse_address(true)?;
    sock.set_broadcast(true)?;
    sock.set_nonblocking(true)?;
    let addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port);
    sock.bind(&addr.into())?;

    let mcast: Ipv4Addr = DISCOVERY_MULTICAST_ADDR.parse()?;
    let mut joined_any = false;
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            if iface.is_loopback() {
                continue;
            }
            if let IpAddr::V4(v4) = iface.ip() {
                let s = v4.to_string();
                if s.starts_with("172.17.") || s.starts_with("172.18.") || s.starts_with("169.254.")
                {
                    continue;
                }
                if sock.join_multicast_v4(&mcast, &v4).is_ok() {
                    joined_any = true;
                }
            }
        }
    }
    if !joined_any {
        let _ = sock.join_multicast_v4(&mcast, &Ipv4Addr::UNSPECIFIED);
    }

    Ok(sock.into())
}

fn subnet_broadcast_addrs(port: u16) -> Vec<SocketAddr> {
    let mut out = Vec::new();
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            if iface.is_loopback() {
                continue;
            }
            if let if_addrs::IfAddr::V4(v4) = iface.addr {
                let ip_str = v4.ip.to_string();
                if ip_str.starts_with("172.17.")
                    || ip_str.starts_with("172.18.")
                    || ip_str.starts_with("169.254.")
                {
                    continue;
                }
                if let Some(bcast) = v4.broadcast {
                    out.push(SocketAddr::new(IpAddr::V4(bcast), port));
                }
            }
        }
    }
    out
}
