export interface ShortcutConfig {
  keys: string[];
}

export interface PeripheralsConfig {
  share_keyboard: boolean;
  share_mouse: boolean;
  share_audio: boolean;
  disabled_devices: string[];
  preferred_audio_sink: string | null;
}

export type InputDeviceKind = "keyboard" | "mouse" | "combo";

export interface InputDeviceInfo {
  id: string;
  name: string;
  path: string;
  kind: InputDeviceKind;
  enabled: boolean;
}

export interface AudioDeviceInfo {
  name: string;
  description: string;
  kind: "output" | "input";
  is_default: boolean;
}

export interface DiscoveredPeer {
  device_id: string;
  alias: string;
  os: string;
  ip: string;
  transfer_port: number;
  fingerprint: string;
  short_fingerprint: string;
  paired: boolean;
  connected: boolean;
  last_seen: string;
}

export interface TrustedPeer {
  device_id: string;
  alias: string;
  fingerprint: string;
  last_ip: string | null;
  transfer_port: number;
  auto_connect: boolean;
  paired_at: string;
}

export interface SavedPeerStatus {
  peer: TrustedPeer;
  short_fingerprint: string;
  online: boolean;
  connected: boolean;
  current_ip: string | null;
  is_default_target: boolean;
}

export interface PendingPairRequest {
  request_id: string;
  device_id: string;
  alias: string;
  ip: string;
  fingerprint: string;
  short_fingerprint: string;
  transfer_port: number;
  received_at: string;
}

export interface DaemonStatus {
  device_id: string;
  alias: string;
  local_ips: string[];
  fingerprint: string;
  short_fingerprint: string;
  discovery_port: number;
  transfer_port: number;
  shortcut: ShortcutConfig;
  shortcut_label: string;
  active_remote_target_id: string | null;
  active_remote_target_alias: string | null;
  receiving_from_alias: string | null;
  default_target_id: string | null;
  peripherals: PeripheralsConfig;
  input_devices: InputDeviceInfo[];
  discovered: DiscoveredPeer[];
  saved_peers: SavedPeerStatus[];
  pending_requests: PendingPairRequest[];
}

export type DaemonEvent =
  | { event: "state_changed"; status: DaemonStatus }
  | { event: "control_switched"; remote: boolean; target_alias: string | null }
  | { event: "pair_request_received"; request: PendingPairRequest }
  | { event: "pair_completed"; alias: string; accepted: boolean };
