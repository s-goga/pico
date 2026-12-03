import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { setLocale, t } from "../i18n";
import { api, errText, type AppState, type CoreStatus, type Server, type UpdateAvailable, type UpdateProgress } from "../api";

export type Ping = number | null | "pending";
export type ServerRow = Server & { subId: string; subName: string; flag: string; title: string };

/** Splits a leading flag / emoji ("🇵🇱 Польша", "⚡️ Лучший") from a server name. */
const LEAD = /^\s*((?:\p{Regional_Indicator}{2})|(?:\p{Extended_Pictographic}️?(?:‍\p{Extended_Pictographic}️?)*))\s*/u;
export function splitFlag(name: string): { flag: string; title: string } {
  const m = LEAD.exec(name);
  return m ? { flag: m[1], title: name.slice(m[0].length) || name } : { flag: "🌐", title: name };
}

/** Proxy modes; labels/hints live in i18n under `modes.<id>`. */
export const MODES = ["system", "tun", "manual"] as const;

/** idle → (checking) → idle with `update` set → downloading → installing → app restarts. */
export type UpdatePhase = "idle" | "checking" | "downloading" | "installing";

export const useApp = defineStore("app", () => {
  const state = ref<AppState | null>(null);
  const status = ref<CoreStatus>({ state: "stopped" });
  const pings = ref<Record<string, Ping>>({});
  const pending = ref(0);
  const busy = ref(false);
  const error = ref<string | null>(null);
  const notice = ref<string | null>(null);
  const connectedAt = ref<number | null>(null);
  const speed = ref({ up: 0, down: 0 });
  /** Server the running core uses (backend `active-server`); null when disconnected. */
  const activeId = ref<string | null>(null);
  /** Newer app version found by the last check (background or About). */
  const update = ref<UpdateAvailable | null>(null);
  const updatePhase = ref<UpdatePhase>("idle");
  /** Download progress 0..1; null while the size is unknown. */
  const updateProgress = ref<number | null>(null);

  const servers = computed<ServerRow[]>(() =>
    (state.value?.subscriptions ?? []).flatMap((s) =>
      s.servers.map((srv) => ({ ...srv, subId: s.id, subName: s.name, ...splitFlag(srv.name) })),
    ),
  );
  const selected = computed(() => servers.value.find((s) => s.id === state.value?.selectedServer) ?? null);
  const connected = computed(() => status.value.state === "running");
  // Connected, but a subscription update replaced the server (auto-switch off):
  // the selection applies on the next connect.
  const pendingSwitch = computed(() =>
    connected.value && !!activeId.value && !!selected.value && activeId.value !== selected.value.id);
  const active = computed(() => status.value.state !== "stopped");
  const connecting = ref(false);
  const testing = computed(() => pending.value > 0);
  // Short form for the sidebar status card (`label` is used in Settings).
  const modeLabel = computed(() => (state.value ? t(`modes.${state.value.settings.mode}.short`) : ""));
  // Follows the Settings language ("auto" = OS language); applies immediately.
  watch(() => state.value?.settings.language, (l) => setLocale(l), { immediate: true });

  async function reload() {
    state.value = await api.getState();
  }

  async function run<T>(fn: () => Promise<T>): Promise<T | undefined> {
    busy.value = true;
    error.value = null;
    try {
      return await fn();
    } catch (e) {
      error.value = errText(e);
    } finally {
      busy.value = false;
    }
  }

  function flash(msg: string) {
    notice.value = msg;
    setTimeout(() => notice.value === msg && (notice.value = null), 4000);
  }

  // Connection timer + throughput (bytes/s from xray's cumulative counters).
  let last: { t: number; up: number; down: number } | null = null;
  let poll: number | undefined;
  watch(connected, (on) => {
    clearInterval(poll);
    last = null;
    speed.value = { up: 0, down: 0 };
    if (!on) return void (connectedAt.value = null);
    connectedAt.value ??= Date.now();
    poll = window.setInterval(async () => {
      const t = await api.traffic().catch(() => null);
      if (!t) return;
      const now = performance.now();
      if (last && t.up >= last.up && t.down >= last.down) {
        const dt = (now - last.t) / 1000;
        speed.value = { up: (t.up - last.up) / dt, down: (t.down - last.down) / dt };
      }
      last = { t: now, ...t };
    }, 1000);
  });

  async function init() {
    await listen<CoreStatus>("core-status", (e) => (status.value = e.payload));
    await listen<{ id: string; ms: number | null }>("ping", (e) => {
      if (pings.value[e.payload.id] === "pending") pending.value = Math.max(0, pending.value - 1);
      pings.value[e.payload.id] = e.payload.ms;
    });
    await listen<string>("error", (e) => (error.value = e.payload));
    await listen("state-changed", () => reload());
    await listen<string | null>("active-server", (e) => (activeId.value = e.payload));
    await listen<UpdateAvailable | null>("update-available", (e) => (update.value = e.payload));
    await listen<UpdateProgress>("update-progress", (e) => onUpdateProgress(e.payload));
    await reload();
    status.value = await api.coreStatus();
    activeId.value = await api.activeServer();
  }

  async function toggle() {
    if (active.value) return run(() => api.disconnect());
    connecting.value = true;
    try {
      await run(() => api.connect());
    } finally {
      connecting.value = false;
    }
  }

  /** Restarts the core on the selected server (hot switch). */
  async function reconnect() {
    await run(() => api.connect());
  }

  async function select(id: string) {
    await run(() => api.selectServer(id));
    await reload();
  }

  async function connectTo(id: string) {
    await select(id);
    if (!active.value) await toggle();
  }

  function onUpdateProgress(p: UpdateProgress) {
    updateProgress.value = p.total ? Math.min(1, p.downloaded / p.total) : null;
    if (p.total && p.downloaded >= p.total) updatePhase.value = "installing";
  }

  /** Asks for a newer version; throws on network/config errors. */
  async function checkUpdate(): Promise<UpdateAvailable | null> {
    updatePhase.value = "checking";
    try {
      return (update.value = await api.updateCheck());
    } finally {
      updatePhase.value = "idle";
    }
  }

  /**
   * Installs the found update; the app restarts and reconnects on success, so
   * this returns only on failure, with the error (also shown as a toast). Builds that can't replace
   * themselves (Linux .deb/.rpm) open the release page instead.
   */
  async function installUpdate(): Promise<string | null> {
    const u = update.value;
    if (!u || updatePhase.value !== "idle") return null;
    try {
      if (!u.canInstall) {
        await api.openUrl(u.url);
        return null;
      }
      updatePhase.value = "downloading";
      updateProgress.value = 0;
      await api.updateInstall();
      return null;
    } catch (e) {
      return (error.value = errText(e));
    } finally {
      updatePhase.value = "idle";
      updateProgress.value = null;
    }
  }

  async function ping(ids: string[]) {
    if (testing.value) return;
    for (const id of ids) pings.value[id] = "pending";
    pending.value = ids.length;
    try {
      await api.pingServers(ids);
    } finally {
      pending.value = 0;
    }
  }

  return { state, status, pings, testing, busy, error, notice, servers, selected, connected, active,
    activeId, pendingSwitch, update, updatePhase, updateProgress, checkUpdate, installUpdate, reconnect, connecting, connectedAt, speed, modeLabel, init, reload, run, flash, toggle, select, connectTo, ping };
});
