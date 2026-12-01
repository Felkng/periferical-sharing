import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Radio,
  Laptop,
  Settings,
  ShieldCheck,
  Wifi,
  WifiOff,
  Keyboard,
  Mouse,
  Headphones,
  Mic,
  SlidersHorizontal,
  ArrowLeftRight,
  Star,
  Trash2,
  Link2,
  Check,
  X,
  RefreshCw,
} from "lucide-react";
import type {
  AudioDeviceInfo,
  DaemonEvent,
  DaemonStatus,
  PendingPairRequest,
  PeripheralsConfig,
} from "./types";

type Tab = "radar" | "saved" | "peripherals" | "settings";

const SHORTCUT_PRESETS: { label: string; keys: string[] }[] = [
  { label: "Super + Ctrl + P", keys: ["LEFTMETA", "LEFTCTRL", "P"] },
  { label: "Super + F12", keys: ["LEFTMETA", "F12"] },
  { label: "Ctrl + Alt + P", keys: ["LEFTCTRL", "LEFTALT", "P"] },
  { label: "ScrollLock", keys: ["SCROLLLOCK"] },
];

export default function App() {
  const [tab, setTab] = useState<Tab>("radar");
  const [status, setStatus] = useState<DaemonStatus | null>(null);
  const [offlineMsg, setOfflineMsg] = useState<string | null>(null);
  const [toast, setToast] = useState<{ text: string; kind: "ok" | "err" } | null>(null);
  const [pairingId, setPairingId] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [audioDevices, setAudioDevices] = useState<AudioDeviceInfo[]>([]);
  const [aliasDraft, setAliasDraft] = useState("");
  const [shortcutDraft, setShortcutDraft] = useState<string[]>(["LEFTMETA", "LEFTCTRL", "P"]);
  const [savingSettings, setSavingSettings] = useState(false);

  const showToast = (text: string, kind: "ok" | "err" = "ok") => {
    setToast({ text, kind });
    setTimeout(() => setToast(null), 3800);
  };

  const fetchStatus = async (syncDrafts = false) => {
    try {
      const st = await invoke<DaemonStatus>("get_status");
      setStatus(st);
      setOfflineMsg(null);
      if (syncDrafts) {
        setAliasDraft(st.alias);
        setShortcutDraft(st.shortcut.keys);
      }
    } catch (err) {
      setOfflineMsg(String(err));
    }
  };

  const handleRefresh = async () => {
    setRefreshing(true);
    try {
      const st = await invoke<DaemonStatus>("refresh_discovery");
      setStatus(st);
      setOfflineMsg(null);
      setTimeout(() => {
        fetchStatus(false);
      }, 650);
    } catch (err) {
      setOfflineMsg(String(err));
    } finally {
      setTimeout(() => setRefreshing(false), 650);
    }
  };

  useEffect(() => {
    fetchStatus(true);

    // Automatic periodic refresh safety net alongside real-time IPC events
    const pollTimer = setInterval(() => {
      fetchStatus(false);
    }, 3000);

    const unlistenEvent = listen<DaemonEvent>("daemon-event", (e) => {
      const payload = e.payload;
      if (payload.event === "state_changed") {
        setStatus(payload.status);
        setOfflineMsg(null);
      } else if (payload.event === "pair_completed") {
        showToast(
          payload.accepted
            ? `Pareado com ${payload.alias} com sucesso!`
            : `Pareamento com ${payload.alias} recusado.`,
          payload.accepted ? "ok" : "err"
        );
      } else if (payload.event === "control_switched") {
        showToast(
          payload.remote
            ? `Periféricos ativos em ${payload.target_alias ?? "dispositivo remoto"}`
            : "Periféricos retornaram para este computador",
          "ok"
        );
      }
    });

    const unlistenOffline = listen("daemon-offline", () => {
      setOfflineMsg(
        "Daemon peripherical-sharingd offline. Inicie o serviço com: brew services start peripherical-sharing (macOS) ou sudo systemctl start peripherical-sharingd (Linux)"
      );
    });

    return () => {
      clearInterval(pollTimer);
      unlistenEvent.then((f) => f());
      unlistenOffline.then((f) => f());
    };
  }, []);

  const handlePair = async (deviceId: string) => {
    setPairingId(deviceId);
    try {
      const msg = await invoke<string>("pair_device", { deviceId });
      showToast(msg, "ok");
    } catch (err) {
      showToast(String(err), "err");
    } finally {
      setPairingId(null);
    }
  };

  const handleRespondPair = async (req: PendingPairRequest, accept: boolean) => {
    try {
      const msg = await invoke<string>("respond_pair", {
        requestId: req.request_id,
        accept,
      });
      showToast(msg, accept ? "ok" : "err");
    } catch (err) {
      showToast(String(err), "err");
    }
  };

  const handleUnpair = async (deviceId: string) => {
    try {
      const msg = await invoke<string>("unpair_device", { deviceId });
      showToast(msg, "ok");
    } catch (err) {
      showToast(String(err), "err");
    }
  };

  const handleSetDefault = async (deviceId: string) => {
    try {
      const msg = await invoke<string>("set_default_target", { deviceId });
      showToast(msg, "ok");
    } catch (err) {
      showToast(String(err), "err");
    }
  };

  const handleToggle = async (targetDeviceId?: string) => {
    try {
      const msg = await invoke<string>("toggle_control", {
        targetDeviceId: targetDeviceId ?? null,
      });
      showToast(msg, "ok");
    } catch (err) {
      showToast(String(err), "err");
    }
  };

  const fetchAudioDevices = async () => {
    try {
      const list = await invoke<AudioDeviceInfo[]>("list_audio_devices");
      setAudioDevices(list);
    } catch {
      setAudioDevices([]);
    }
  };

  const handleUpdatePeripherals = async (next: PeripheralsConfig) => {
    try {
      const st = await invoke<DaemonStatus>("update_peripherals", {
        peripherals: next,
      });
      setStatus(st);
      showToast("Preferências de periféricos atualizadas", "ok");
      if (next.share_audio) {
        fetchAudioDevices();
      }
    } catch (err) {
      showToast(String(err), "err");
    }
  };

  const handleToggleInputDevice = (deviceId: string) => {
    if (!status) return;
    const current = status.peripherals.disabled_devices;
    const isDisabled = current.includes(deviceId);
    const nextDisabled = isDisabled
      ? current.filter((id) => id !== deviceId)
      : [...current, deviceId];
    handleUpdatePeripherals({
      ...status.peripherals,
      disabled_devices: nextDisabled,
    });
  };

  const handleSaveSettings = async () => {
    setSavingSettings(true);
    try {
      const msg = await invoke<string>("update_config", {
        alias: aliasDraft,
        shortcutKeys: shortcutDraft,
      });
      showToast(msg, "ok");
    } catch (err) {
      showToast(String(err), "err");
    } finally {
      setSavingSettings(false);
    }
  };

  const pendingReq = status?.pending_requests[0] ?? null;

  return (
    <div className="layout">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-icon">
            <Keyboard size={20} />
          </div>
          <div>
            <div className="brand-title">Peripherical</div>
            <div className="brand-sub">Sharing</div>
          </div>
        </div>

        <nav className="nav">
          <button
            className={`nav-btn ${tab === "radar" ? "active" : ""}`}
            onClick={() => setTab("radar")}
          >
            <Radio size={18} />
            <span>Rede Local</span>
            {status && status.discovered.length > 0 && (
              <span className="badge">{status.discovered.length}</span>
            )}
          </button>

          <button
            className={`nav-btn ${tab === "saved" ? "active" : ""}`}
            onClick={() => setTab("saved")}
          >
            <Laptop size={18} />
            <span>Salvos</span>
            {status && status.saved_peers.length > 0 && (
              <span className="badge">{status.saved_peers.length}</span>
            )}
          </button>

          <button
            className={`nav-btn ${tab === "peripherals" ? "active" : ""}`}
            onClick={() => {
              fetchAudioDevices();
              setTab("peripherals");
            }}
          >
            <SlidersHorizontal size={18} />
            <span>Periféricos</span>
          </button>

          <button
            className={`nav-btn ${tab === "settings" ? "active" : ""}`}
            onClick={() => {
              if (status) {
                setAliasDraft(status.alias);
                setShortcutDraft(status.shortcut.keys);
              }
              setTab("settings");
            }}
          >
            <Settings size={18} />
            <span>Configurações</span>
          </button>
        </nav>

        <div className="sidebar-footer">
          <div className={`daemon-pill ${offlineMsg ? "offline" : "online"}`}>
            {offlineMsg ? <WifiOff size={14} /> : <Wifi size={14} />}
            <span>{offlineMsg ? "Daemon offline" : "Serviço ativo"}</span>
          </div>
          {status && (
            <div className="shortcut-hint">
              <span>Atalho:</span>
              <kbd>{status.shortcut_label}</kbd>
            </div>
          )}
        </div>
      </aside>

      <main className="content">
        {offlineMsg ? (
          <div className="offline-card">
            <WifiOff size={36} />
            <h2>Serviço em segundo plano offline</h2>
            <p>{offlineMsg}</p>
            <button className="btn primary" onClick={() => fetchStatus(true)}>
              <RefreshCw size={16} />
              Tentar reconectar
            </button>
          </div>
        ) : !status ? (
          <div className="offline-card">
            <div className="radar-dot" />
            <p>Conectando ao daemon local...</p>
          </div>
        ) : (
          <>
            {tab === "radar" && (
              <section className="page">
                <div className="hero-card">
                  <div className="radar-visual">
                    <span className="pulse-ring" />
                    <span className="pulse-ring delay" />
                    <div className="radar-core">
                      <Radio size={26} />
                    </div>
                  </div>
                  <div className="hero-info">
                    <div className="hero-eyebrow">ESTE COMPUTADOR</div>
                    <h1>{status.alias}</h1>
                    <div className="meta-row">
                      <span className="chip">
                        <ShieldCheck size={14} />
                        {status.short_fingerprint}
                      </span>
                      <span className="chip">
                        IP: {status.local_ips.join(", ") || "sem rede"}
                      </span>
                      <span className="chip accent">
                        <Keyboard size={14} />
                        {status.shortcut_label}
                      </span>
                    </div>
                  </div>
                  <div className="hero-status">
                    {status.active_remote_target_alias ? (
                      <button className="btn danger" onClick={() => handleToggle()}>
                        <ArrowLeftRight size={16} />
                        Voltar de {status.active_remote_target_alias}
                      </button>
                    ) : status.receiving_from_alias ? (
                      <button className="btn danger" onClick={() => handleToggle()}>
                        <ArrowLeftRight size={16} />
                        Devolver para {status.receiving_from_alias}
                      </button>
                    ) : (
                      <div className="local-pill">Controle Local</div>
                    )}
                  </div>
                </div>

                <div className="section-header-row">
                  <div className="section-header">
                    <h2>Dispositivos na mesma rede Wi-Fi</h2>
                    <span className="muted">
                      Descoberta automática na porta UDP {status.discovery_port}
                    </span>
                  </div>
                  <button
                    className="btn ghost"
                    disabled={refreshing}
                    onClick={handleRefresh}
                    title="Procurar dispositivos agora"
                  >
                    <RefreshCw size={15} className={refreshing ? "spin" : ""} />
                    <span>{refreshing ? "Buscando..." : "Atualizar"}</span>
                  </button>
                </div>

                {status.discovered.length === 0 ? (
                  <div className="empty-box">
                    <Radio size={28} />
                    <p>Procurando outros computadores com Peripherical Sharing na rede...</p>
                    <span className="muted">
                      Certifique-se de que o serviço esteja rodando no notebook conectado ao mesmo Wi-Fi.
                    </span>
                  </div>
                ) : (
                  <div className="cards-grid">
                    {status.discovered.map((peer) => (
                      <div key={peer.device_id} className="device-card">
                        <div className="device-icon">
                          <Laptop size={22} />
                        </div>
                        <div className="device-body">
                          <div className="device-name">{peer.alias}</div>
                          <div className="device-meta">
                            <span>{peer.os}</span>
                            <span>•</span>
                            <span>{peer.ip}</span>
                            <span>•</span>
                            <span className="mono">{peer.short_fingerprint}</span>
                          </div>
                        </div>
                        <div className="device-actions">
                          {peer.paired ? (
                            <span className={`status-tag ${peer.connected ? "connected" : ""}`}>
                              {peer.connected ? "Conectado" : "Pareado"}
                            </span>
                          ) : (
                            <button
                              className="btn primary"
                              disabled={pairingId === peer.device_id}
                              onClick={() => handlePair(peer.device_id)}
                            >
                              <Link2 size={15} />
                              {pairingId === peer.device_id ? "Aguardando..." : "Parear"}
                            </button>
                          )}
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </section>
            )}

            {tab === "saved" && (
              <section className="page">
                <div className="section-header-row">
                  <div className="section-header">
                    <h2>Dispositivos Salvos</h2>
                    <span className="muted">
                      Reconectam automaticamente em segundo plano ao iniciar o sistema
                    </span>
                  </div>
                  <button
                    className="btn ghost"
                    disabled={refreshing}
                    onClick={handleRefresh}
                    title="Atualizar status"
                  >
                    <RefreshCw size={15} className={refreshing ? "spin" : ""} />
                    <span>Atualizar</span>
                  </button>
                </div>

                {status.saved_peers.length === 0 ? (
                  <div className="empty-box">
                    <Laptop size={28} />
                    <p>Nenhum computador pareado ainda.</p>
                    <span className="muted">
                      Vá até a aba Rede Local para parear com o seu notebook.
                    </span>
                  </div>
                ) : (
                  <div className="cards-grid">
                    {status.saved_peers.map((item) => (
                      <div key={item.peer.device_id} className="device-card">
                        <div className={`device-icon ${item.connected ? "active" : ""}`}>
                          <Laptop size={22} />
                        </div>
                        <div className="device-body">
                          <div className="device-name">
                            {item.peer.alias}
                            {item.is_default_target && (
                              <span className="default-pill">Alvo padrão</span>
                            )}
                          </div>
                          <div className="device-meta">
                            <span className={`dot ${item.connected ? "on" : "off"}`} />
                            <span>
                              {item.connected
                                ? "Conectado (TLS)"
                                : item.online
                                ? "Online"
                                : "Offline"}
                            </span>
                            <span>•</span>
                            <span>{item.current_ip ?? "sem IP"}</span>
                            <span>•</span>
                            <span className="mono">{item.short_fingerprint}</span>
                          </div>
                        </div>
                        <div className="device-actions">
                          {item.connected && (
                            <button
                              className={`btn ${
                                status.active_remote_target_id === item.peer.device_id ||
                                status.receiving_from_alias === item.peer.alias
                                  ? "danger"
                                  : "primary"
                              }`}
                              onClick={() => handleToggle(item.peer.device_id)}
                            >
                              <ArrowLeftRight size={15} />
                              {status.active_remote_target_id === item.peer.device_id ||
                              status.receiving_from_alias === item.peer.alias
                                ? "Devolver"
                                : "Alternar"}
                            </button>
                          )}
                          {!item.is_default_target && (
                            <button
                              className="btn ghost"
                              title="Definir como alvo padrão do atalho"
                              onClick={() => handleSetDefault(item.peer.device_id)}
                            >
                              <Star size={16} />
                            </button>
                          )}
                          <button
                            className="btn ghost danger-text"
                            title="Remover pareamento"
                            onClick={() => handleUnpair(item.peer.device_id)}
                          >
                            <Trash2 size={16} />
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </section>
            )}

            {tab === "peripherals" && (
              <section className="page">
                <div className="section-header-row">
                  <div className="section-header">
                    <h2>Periféricos Compartilhados</h2>
                    <span className="muted">
                      Escolha quais categorias e dispositivos físicos são enviados ao alternar com {status.shortcut_label}
                    </span>
                  </div>
                  <button
                    className="btn ghost"
                    onClick={() => {
                      fetchStatus(false);
                      fetchAudioDevices();
                    }}
                  >
                    <RefreshCw size={15} />
                    <span>Atualizar</span>
                  </button>
                </div>

                <div className="category-grid">
                  <div
                    className={`category-card ${status.peripherals.share_keyboard ? "on" : ""}`}
                    onClick={() =>
                      handleUpdatePeripherals({
                        ...status.peripherals,
                        share_keyboard: !status.peripherals.share_keyboard,
                      })
                    }
                  >
                    <div className="category-top">
                      <div className="device-icon active">
                        <Keyboard size={20} />
                      </div>
                      <span
                        className={`switch ${status.peripherals.share_keyboard ? "checked" : ""}`}
                      />
                    </div>
                    <div className="category-title">Teclado</div>
                    <div className="muted">Teclas e atalhos físicos</div>
                  </div>

                  <div
                    className={`category-card ${status.peripherals.share_mouse ? "on" : ""}`}
                    onClick={() =>
                      handleUpdatePeripherals({
                        ...status.peripherals,
                        share_mouse: !status.peripherals.share_mouse,
                      })
                    }
                  >
                    <div className="category-top">
                      <div className="device-icon active">
                        <Mouse size={20} />
                      </div>
                      <span
                        className={`switch ${status.peripherals.share_mouse ? "checked" : ""}`}
                      />
                    </div>
                    <div className="category-title">Mouse</div>
                    <div className="muted">Cursor, cliques e scroll</div>
                  </div>

                  <div
                    className={`category-card ${status.peripherals.share_audio ? "on" : ""}`}
                    onClick={() =>
                      handleUpdatePeripherals({
                        ...status.peripherals,
                        share_audio: !status.peripherals.share_audio,
                      })
                    }
                  >
                    <div className="category-top">
                      <div className="device-icon active">
                        <Headphones size={20} />
                      </div>
                      <span
                        className={`switch ${status.peripherals.share_audio ? "checked" : ""}`}
                      />
                    </div>
                    <div className="category-title">Fone / Áudio</div>
                    <div className="muted">PipeWire LAN (porta 4713)</div>
                  </div>
                </div>

                <div className="section-header">
                  <h2>Teclados e Mouses Detectados</h2>
                  <span className="muted">
                    Desative dispositivos específicos que você quer manter sempre locais
                  </span>
                </div>

                {status.input_devices.length === 0 ? (
                  <div className="empty-box">
                    <Keyboard size={24} />
                    <p>Nenhum dispositivo de entrada físico detectado.</p>
                  </div>
                ) : (
                  <div className="cards-grid">
                    {status.input_devices.map((dev) => (
                      <div key={dev.id} className="device-card">
                        <div className={`device-icon ${dev.enabled ? "active" : ""}`}>
                          {dev.kind === "mouse" ? <Mouse size={20} /> : <Keyboard size={20} />}
                        </div>
                        <div className="device-body">
                          <div className="device-name">
                            {dev.name}
                            <span className="default-pill">
                              {dev.kind === "combo"
                                ? "Teclado + Mouse"
                                : dev.kind === "mouse"
                                ? "Mouse"
                                : "Teclado"}
                            </span>
                          </div>
                          <div className="device-meta">
                            <span className="mono">{dev.path}</span>
                          </div>
                        </div>
                        <button
                          className="toggle-btn"
                          onClick={() => handleToggleInputDevice(dev.id)}
                          aria-label={`Alternar ${dev.name}`}
                        >
                          <span className={`switch ${dev.enabled ? "checked" : ""}`} />
                        </button>
                      </div>
                    ))}
                  </div>
                )}

                <div className="section-header">
                  <h2>Fones de Ouvido e Áudio (PipeWire)</h2>
                  <span className="muted">
                    {status.peripherals.share_audio
                      ? "Servidor de áudio PipeWire ativo na rede local (porta TCP 4713)"
                      : "Ative o card Fone / Áudio acima para expor seu headset na rede local"}
                  </span>
                </div>

                {audioDevices.length === 0 ? (
                  <div className="empty-box">
                    <Headphones size={24} />
                    <p>Nenhum dispositivo de áudio PipeWire listado.</p>
                  </div>
                ) : (
                  <div className="cards-grid">
                    {audioDevices.map((aud) => (
                      <div key={aud.name} className="device-card">
                        <div className={`device-icon ${aud.is_default ? "active" : ""}`}>
                          {aud.kind === "output" ? <Headphones size={20} /> : <Mic size={20} />}
                        </div>
                        <div className="device-body">
                          <div className="device-name">
                            {aud.description}
                            {aud.is_default && <span className="default-pill">Padrão</span>}
                          </div>
                          <div className="device-meta">
                            <span>{aud.kind === "output" ? "Saída de áudio" : "Microfone"}</span>
                          </div>
                        </div>
                        {aud.kind === "output" && !aud.is_default && (
                          <button
                            className="btn ghost"
                            onClick={() =>
                              handleUpdatePeripherals({
                                ...status.peripherals,
                                preferred_audio_sink: aud.name,
                              })
                            }
                          >
                            Usar este fone
                          </button>
                        )}
                      </div>
                    ))}
                  </div>
                )}
              </section>
            )}

            {tab === "settings" && (
              <section className="page">
                <div className="section-header">
                  <h2>Configurações</h2>
                  <span className="muted">
                    As alterações são aplicadas imediatamente no daemon em segundo plano
                  </span>
                </div>

                <div className="settings-card">
                  <div className="field">
                    <label>Nome deste computador na rede</label>
                    <input
                      type="text"
                      value={aliasDraft}
                      onChange={(e) => setAliasDraft(e.target.value)}
                      placeholder="Ex.: PC-Principal ou Notebook"
                    />
                  </div>

                  <div className="field">
                    <label>Atalho global para alternar periféricos</label>
                    <div className="preset-grid">
                      {SHORTCUT_PRESETS.map((preset) => {
                        const selected =
                          JSON.stringify(shortcutDraft) === JSON.stringify(preset.keys);
                        return (
                          <button
                            key={preset.label}
                            className={`preset-btn ${selected ? "selected" : ""}`}
                            onClick={() => setShortcutDraft(preset.keys)}
                          >
                            <Keyboard size={15} />
                            <span>{preset.label}</span>
                          </button>
                        );
                      })}
                    </div>
                    <span className="muted">
                      O atalho funciona nos dois sentidos (PC para Notebook e Notebook para PC), sem troca acidental pelas bordas da tela.
                    </span>
                  </div>

                  <div className="settings-actions">
                    <button
                      className="btn primary"
                      disabled={savingSettings}
                      onClick={handleSaveSettings}
                    >
                      <Check size={16} />
                      {savingSettings ? "Salvando..." : "Salvar configurações"}
                    </button>
                  </div>
                </div>

                <div className="info-box">
                  <h3>Execução automática em segundo plano</h3>
                  <p>
                    Você pode fechar esta janela quando quiser. O daemon{" "}
                    <code>peripherical-sharingd</code> permanece ativo no sistema consumindo pouca memória e reconecta automaticamente aos seus dispositivos salvos.
                  </p>
                </div>
              </section>
            )}
          </>
        )}
      </main>

      {pendingReq && (
        <div className="modal-backdrop">
          <div className="modal">
            <div className="modal-icon">
              <ShieldCheck size={28} />
            </div>
            <h3>Pedido de Pareamento</h3>
            <p>
              <strong>{pendingReq.alias}</strong> ({pendingReq.ip}) deseja parear com este computador.
            </p>
            <div className="fingerprint-box">
              <span>Código de segurança TLS</span>
              <strong>{pendingReq.short_fingerprint}</strong>
            </div>
            <div className="modal-actions">
              <button
                className="btn ghost"
                onClick={() => handleRespondPair(pendingReq, false)}
              >
                <X size={16} />
                Recusar
              </button>
              <button
                className="btn primary"
                onClick={() => handleRespondPair(pendingReq, true)}
              >
                <Check size={16} />
                Aceitar e Salvar
              </button>
            </div>
          </div>
        </div>
      )}

      {toast && <div className={`toast ${toast.kind}`}>{toast.text}</div>}
    </div>
  );
}
