import { invoke } from "@tauri-apps/api/core";

export type ProxyMode = "system" | "tun" | "manual";

export interface Server {
  id: string;
  name: string;
  address: string;
  port: number;
  protocol: string;
  network: string;
  security: string;
}

export interface TrafficInfo {
  upload: number;
  download: number;
  total: number;
  expire: number;
}

export interface Subscription {
  id: string;
  name: string;
  url: string;
  updatedAt: number;
  lastError: string | null;
  traffic: TrafficInfo | null;
  updateIntervalH: number;
  userAgent: string | null;
  servers: Server[];
}

export interface Settings {
  mixedPort: number;
  allowLan: boolean;
  mode: ProxyMode;
  userAgent: string;
  sendHwid: boolean;
  hwid: string;
  bypassLan: boolean;
  directDomains: string[];
  /** Follow a subscription update that replaced the connected server. */
  reconnectOnUpdate: boolean;
  dnsServers: string[];
  logLevel: string;
  /** "auto" (OS language) or a locale code: "en", "ru". */
  language: string;
  /** Check for app updates in the background. */
  checkUpdates: boolean;
}

export interface AppState {
  subscriptions: Subscription[];
  settings: Settings;
  selectedServer: string | null;
  savedProxy: unknown | null;
  resumeAfterUpdate: boolean;
}

export type CoreStatus =
  | { state: "stopped" }
  | { state: "starting" }
  | { state: "running"; pid: number }
  | { state: "restarting"; attempt: number; reason: string };

export interface RefreshReport {
  subscription: Subscription;
  skipped: string[];
}

export interface Traffic {
  up: number;
  down: number;
}

export interface AccessEntry {
  time: string;
  date: string;
  from: string;
  network: string;
  host: string;
  port: string;
  route: string;
  raw: string | null;
}

export interface AboutInfo {
  version: string;
  build: string | null;
  core: string;
  platform: string;
  dataDir: string;
}

export interface UpdateAvailable {
  version: string;
  notes: string | null;
  date: string | null;
  /** False where the app can't replace itself (Linux .deb/.rpm): open `url` instead. */
  canInstall: boolean;
  /** Release page. */
  url: string;
}

export interface UpdateProgress {
  downloaded: number;
  total: number | null;
}

export const api = {
  getState: () => invoke<AppState>("get_state"),
  updateSettings: (settings: Settings) => invoke<AppState>("update_settings", { settings }),
  regenerateHwid: () => invoke<string>("regenerate_hwid"),
  addSubscription: (url: string, name?: string, userAgent?: string) =>
    invoke<RefreshReport>("add_subscription", { url, name: name || null, userAgent: userAgent || null }),
  updateSubscription: (id: string, name: string, userAgent: string | null, updateIntervalH: number) =>
    invoke<void>("update_subscription", { id, name, userAgent, updateIntervalH }),
  refreshSubscription: (id: string) => invoke<RefreshReport>("refresh_subscription", { id }),
  removeSubscription: (id: string) => invoke<void>("remove_subscription", { id }),
  selectServer: (id: string) => invoke<void>("select_server", { id }),
  connect: () => invoke<void>("connect"),
  disconnect: () => invoke<void>("disconnect"),
  coreStatus: () => invoke<CoreStatus>("core_status"),
  activeServer: () => invoke<string | null>("active_server"),
  coreVersion: () => invoke<string>("core_version"),
  readLog: (lines = 300) => invoke<string>("read_log", { lines }),
  readAccessLog: (lines = 500) => invoke<AccessEntry[]>("read_access_log", { lines }),
  traffic: () => invoke<Traffic | null>("traffic"),
  pingServers: (ids: string[]) => invoke<void>("ping_servers", { ids }),
  aboutInfo: () => invoke<AboutInfo>("about_info"),
  updateCheck: () => invoke<UpdateAvailable | null>("update_check"),
  /** Downloads, installs and restarts; resolves only if it failed. */
  updateInstall: () => invoke<void>("update_install"),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  openDataDir: () => invoke<void>("open_data_dir"),
};

export function errText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
