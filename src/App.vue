<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { getName } from "@tauri-apps/api/app";
import { listen } from "@tauri-apps/api/event";
import { useApp } from "./stores/app";
import { t } from "./i18n";
import ServersView from "./views/ServersView.vue";
import SubscriptionsView from "./views/SubscriptionsView.vue";
import SettingsView from "./views/SettingsView.vue";
import LogsView from "./views/LogsView.vue";
import AboutDialog from "./components/AboutDialog.vue";
import logoImg from "../branding/logo.svg";
import coolImg from "./assets/piko/cool.png";
import laptopImg from "./assets/piko/laptop.png";
import peekImg from "./assets/piko/peek.png";

const app = useApp();
type Tab = "servers" | "subs" | "settings" | "logs";
const initialTab = new URLSearchParams(location.search).get("tab") as Tab | null;
const tab = ref<Tab>(initialTab ?? "servers");
// Opened from the logo, the tray menu and the macOS app menu ("show-about").
const aboutOpen = ref(new URLSearchParams(location.search).has("about"));
// App name comes from `productName` in tauri.conf.json (see BRANDING.md).
const appName = ref("");
// macOS draws its traffic lights over the sidebar (titleBarStyle: Overlay).
const isMac = navigator.userAgent.includes("Mac");

const now = ref(Date.now());
let clock: number | undefined;
onMounted(() => {
  getName().then((n) => (appName.value = document.title = n));
  listen("show-about", () => (aboutOpen.value = true));
  app.init().then(() => {
    if (!app.state?.subscriptions.length && !initialTab) tab.value = "subs";
  });
  clock = window.setInterval(() => (now.value = Date.now()), 1000);
});
onUnmounted(() => clearInterval(clock));

type Conn = "on" | "connecting" | "off";
const conn = computed<Conn>(() =>
  app.connected ? "on" : app.connecting || app.status.state === "starting" || app.status.state === "restarting" ? "connecting" : "off",
);
const mascot = computed(() => (conn.value === "on" ? coolImg : conn.value === "connecting" ? laptopImg : peekImg));
const statusView = computed(() =>
  conn.value === "on"
    ? { label: t("status.protected"), dot: "#2ED39B" }
    : app.status.state === "restarting"
      ? { label: t("status.reconnecting"), dot: "#F5A524" }
      : conn.value === "connecting"
        ? { label: t("status.connecting"), dot: "#F5A524" }
        : { label: t("status.disconnected"), dot: "#6F7AA0" },
);
const timer = computed(() => {
  const s = app.connectedAt ? Math.max(0, Math.floor((now.value - app.connectedAt) / 1000)) : 0;
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(Math.floor(s / 3600))}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}`;
});
function rate(bps: number) {
  return bps >= 1024 * 1024 ? `${(bps / 1024 / 1024).toFixed(1)} ${t("units.mbps")}` : `${Math.round(bps / 1024)} ${t("units.kbps")}`;
}

// Sidebar update banner: shown once a background/About check found a newer version.
const updateBusy = computed(() => app.updatePhase === "downloading" || app.updatePhase === "installing");
const updateBtn = computed(() => {
  const p = app.updateProgress;
  if (app.updatePhase === "downloading") return p === null ? t("about.downloading", { p: "" }) : `${Math.round(p * 100)}%`;
  if (app.updatePhase === "installing") return t("about.installing");
  return t(app.update?.canInstall ? "status.updateBtn" : "status.downloadBtn");
});

const nav = computed(() => [
  { id: "servers" as Tab, label: t("nav.servers"), count: app.servers.length },
  { id: "subs" as Tab, label: t("nav.subs"), count: app.state?.subscriptions.length ?? 0 },
  { id: "settings" as Tab, label: t("nav.settings") },
  { id: "logs" as Tab, label: t("nav.logs") },
]);
</script>

<template>
  <div class="frame">
    <aside>
      <div class="titlebar" :class="{ mac: isMac }" data-tauri-drag-region />
      <div class="brand" data-tauri-drag-region>
        <div class="brand-btn" :title="t('about.title')" @click="aboutOpen = true">
          <div class="logo"><img :src="logoImg" alt="" /></div>
          <div class="wordmark">{{ appName }}</div>
        </div>
      </div>
      <nav>
        <div v-for="n in nav" :key="n.id" class="nav-item" :class="{ active: tab === n.id }" @click="tab = n.id">
          <svg v-if="n.id === 'servers'" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="8" cy="8" r="6.2" /><ellipse cx="8" cy="8" rx="2.6" ry="6.2" /><line x1="1.8" y1="8" x2="14.2" y2="8" /></svg>
          <svg v-else-if="n.id === 'subs'" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"><path d="M8 2 14 5 8 8 2 5Z" /><path d="M2 8l6 3 6-3" /><path d="M2 11l6 3 6-3" /></svg>
          <svg v-else-if="n.id === 'settings'" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><line x1="2" y1="4.5" x2="14" y2="4.5" /><line x1="2" y1="11.5" x2="14" y2="11.5" /><circle cx="10.5" cy="4.5" r="1.8" :fill="tab === n.id ? '#1F7AF5' : '#0B1533'" /><circle cx="5.5" cy="11.5" r="1.8" :fill="tab === n.id ? '#1F7AF5' : '#0B1533'" /></svg>
          <svg v-else width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="1.8" y="2.5" width="12.4" height="11" rx="2" /><path d="M4.5 6.5 6.5 8 4.5 9.5" /><line x1="8" y1="10" x2="11" y2="10" /></svg>
          <span class="nav-label">{{ n.label }}</span>
          <span v-if="n.count !== undefined" class="nav-count">{{ n.count }}</span>
          <span v-if="n.id === 'logs' && conn === 'on'" class="live-dot" />
        </div>
      </nav>
      <div class="spacer" data-tauri-drag-region />
      <div v-if="app.update" class="update" :title="app.update.notes || (app.update.canInstall ? t('status.updateHint') : '')">
        <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="8" r="6.3" /><path d="M8 4.8v5.6M5.6 8.2 8 10.6l2.4-2.4" /></svg>
        <div class="update-text">
          <span>{{ t("status.update") }}</span>
          <span>{{ t("status.updateVersion", { v: app.update.version }) }}</span>
        </div>
        <button class="update-btn" :disabled="updateBusy" @click="app.installUpdate()">
          <span v-if="updateBusy" class="spinner small" />{{ updateBtn }}
        </button>
        <div v-if="app.updatePhase === 'downloading' && app.updateProgress !== null" class="update-bar" :style="{ width: `${app.updateProgress * 100}%` }" />
      </div>
      <div class="status-card">
        <div class="status-row">
          <div class="mascot"><img :src="mascot" alt="" /></div>
          <div class="status-text">
            <div class="status-label"><span class="dot" :style="{ background: statusView.dot }" />{{ statusView.label }}</div>
            <div class="status-sub" :title="app.selected ? `${app.selected.title} · ${t(`modes.${app.state!.settings.mode}.label`)}` : ''">
              <template v-if="app.selected">{{ app.selected.flag }} {{ app.selected.title }} · {{ app.modeLabel }}</template>
              <template v-else>{{ t("status.noServer") }}</template>
            </div>
            <button v-if="app.pendingSwitch" class="apply" :title="t('status.serverUpdatedHint')" @click="app.reconnect()">
              {{ t("status.serverUpdated") }}
            </button>
          </div>
        </div>
        <div v-if="conn === 'on'" class="stats">
          <div><span>{{ t("status.time") }}</span><span>{{ timer }}</span></div>
          <div><span>{{ t("status.down") }}</span><span>{{ rate(app.speed.down) }}</span></div>
          <div><span>{{ t("status.up") }}</span><span>{{ rate(app.speed.up) }}</span></div>
        </div>
        <button class="conn-btn" :class="conn" :disabled="!app.selected && conn === 'off'" @click="app.toggle()">
          <span v-if="conn === 'connecting'" class="spinner" />
          {{ t(conn === "on" ? "status.disconnect" : conn === "connecting" ? "status.connectingBtn" : "status.connect") }}
        </button>
      </div>
    </aside>

    <main>
      <template v-if="app.state">
        <ServersView v-if="tab === 'servers'" @go-subs="tab = 'subs'" />
        <SubscriptionsView v-else-if="tab === 'subs'" @go-settings="tab = 'settings'" />
        <SettingsView v-else-if="tab === 'settings'" />
        <LogsView v-else />
      </template>
      <transition name="about">
        <AboutDialog v-if="aboutOpen" :app-name="appName" @close="aboutOpen = false" />
      </transition>
      <transition name="toast">
        <div v-if="app.error" class="toast bad">
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6"><circle cx="8" cy="8" r="6.3" /><line x1="8" y1="4.6" x2="8" y2="8.8" /><circle cx="8" cy="11.2" r=".4" fill="currentColor" /></svg>
          <pre>{{ app.error }}</pre>
          <button @click="app.error = null">×</button>
        </div>
        <div v-else-if="app.notice" class="toast ok">
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 8.5 6.5 11.5 12.5 4.5" /></svg>
          <pre>{{ app.notice }}</pre>
        </div>
      </transition>
    </main>
  </div>
</template>

<style scoped>
.frame { display: flex; height: 100vh; background: #F5F6FA; }
aside { width: 264px; flex-shrink: 0; background: var(--navy); display: flex; flex-direction: column; color: #E8ECF8; }
.titlebar { height: 14px; flex-shrink: 0; }
.titlebar.mac { height: 40px; }
.brand { display: flex; align-items: center; padding: 6px 20px 20px; }
.brand-btn { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; cursor: pointer; }
.logo { width: 48px; height: 48px; border-radius: 13px; overflow: hidden; flex-shrink: 0; background: var(--navy-2); }
.logo img { width: 100%; height: 100%; display: block; pointer-events: none; }
.wordmark { font-family: "Nunito", sans-serif; font-weight: 900; font-size: 30px; line-height: 1; letter-spacing: -.02em; color: #fff; white-space: nowrap; pointer-events: none; }
nav { display: flex; flex-direction: column; gap: 2px; padding: 0 10px; }
.nav-item {
  display: flex; align-items: center; gap: 10px; height: 34px; padding: 0 10px; border-radius: 9px; cursor: pointer;
  font-size: 13px; font-weight: 500; color: #A9B2D0;
}
.nav-item:hover { background: rgba(255, 255, 255, .06); }
.nav-item.active { background: var(--blue); color: #fff; }
.nav-label { flex: 1; }
.nav-count { font-size: 11px; opacity: .7; font-variant-numeric: tabular-nums; }
.live-dot { width: 6px; height: 6px; border-radius: 50%; background: #2ED39B; animation: pk-pulse 1.6s infinite; }
.spacer { flex: 1; }
.status-card {
  margin: 10px; padding: 12px; border-radius: 14px; background: var(--navy-2); border: 1px solid rgba(255, 255, 255, .06);
  display: flex; flex-direction: column; gap: 10px;
}
.status-row { display: flex; align-items: center; gap: 10px; }
.mascot {
  width: 44px; height: 44px; border-radius: 12px; background: #EEF2FF; flex-shrink: 0;
  display: flex; align-items: center; justify-content: center; overflow: hidden;
}
.mascot img { width: 40px; height: 40px; object-fit: contain; display: block; }
.status-text { min-width: 0; display: flex; flex-direction: column; gap: 3px; }
.status-label { display: flex; align-items: center; gap: 6px; font-size: 13px; font-weight: 600; color: #fff; }
.dot { width: 7px; height: 7px; border-radius: 50%; }
.status-sub { font-size: 12px; color: #A9B2D0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.apply {
  align-self: flex-start; margin-top: 2px; padding: 0; border: none; background: none; cursor: pointer;
  font-size: 11px; color: #F5A524; text-decoration: underline; text-underline-offset: 2px; text-align: left; white-space: nowrap;
}
.apply:hover { color: #FFC35C; }
.stats { display: grid; grid-template-columns: 1fr 1fr 1fr; gap: 6px; font-family: var(--mono); font-size: 11px; }
.stats > div { display: flex; flex-direction: column; gap: 2px; }
.stats > div > span:first-child { color: #6F7AA0; font-family: "Onest", sans-serif; font-size: 10px; }
.stats > div > span:last-child { color: #E8ECF8; white-space: nowrap; }
.conn-btn {
  height: 36px; border-radius: 10px; border: none; cursor: pointer; font-size: 13px; font-weight: 600;
  display: flex; align-items: center; justify-content: center; gap: 8px; color: #fff;
}
.conn-btn.off { background: var(--blue); box-shadow: 0 6px 16px -4px rgba(31, 122, 245, .6); }
.conn-btn.connecting { background: var(--blue); }
.conn-btn.on { background: rgba(255, 255, 255, .08); box-shadow: inset 0 0 0 1px rgba(255, 255, 255, .14); }
.conn-btn:disabled { opacity: .5; cursor: default; box-shadow: none; }
.spinner {
  width: 12px; height: 12px; border-radius: 50%; border: 2px solid rgba(255, 255, 255, .35); border-top-color: #fff;
  animation: pk-spin .8s linear infinite; box-sizing: border-box;
}
.update {
  position: relative; overflow: hidden; margin: 0 10px; padding: 8px 8px 8px 10px; border-radius: 12px;
  background: rgba(31, 122, 245, .14); border: 1px solid rgba(31, 122, 245, .35);
  display: flex; align-items: center; gap: 8px; color: #8FB8FF;
}
.update svg { flex-shrink: 0; }
.update-text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.update-text span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.update-text span:first-child { font-size: 12px; font-weight: 600; color: #E8ECF8; }
.update-text span:last-child { font-size: 11px; color: #A9B2D0; }
.update-btn {
  flex-shrink: 0; height: 24px; padding: 0 10px; border-radius: 7px; border: none; background: var(--blue); color: #fff;
  font-size: 11.5px; font-weight: 600; cursor: pointer; display: flex; align-items: center; gap: 6px; font-variant-numeric: tabular-nums;
}
.update-btn:hover:not(:disabled) { background: #1A6FE0; }
.update-btn:disabled { cursor: default; opacity: .85; }
.update-bar { position: absolute; left: 0; bottom: 0; height: 2px; background: var(--blue); transition: width .2s; }
.spinner.small { width: 9px; height: 9px; border-width: 1.5px; }
main { flex: 1; min-width: 0; display: flex; flex-direction: column; position: relative; }
.toast {
  position: absolute; right: 16px; bottom: 16px; max-width: 440px; display: flex; align-items: flex-start; gap: 8px;
  padding: 10px 12px; border-radius: 10px; background: #fff; font-size: 12.5px;
  box-shadow: 0 0 0 1px rgba(14, 24, 56, .08), 0 12px 32px -8px rgba(14, 24, 56, .25);
}
.toast svg { flex-shrink: 0; margin-top: 1px; }
.toast pre { margin: 0; flex: 1; white-space: pre-wrap; word-break: break-word; font: inherit; max-height: 180px; overflow: auto; user-select: text; }
.toast.bad { color: var(--red); }
.toast.ok { color: var(--green); }
.toast button { border: none; background: none; color: var(--muted); font-size: 16px; line-height: 1; cursor: pointer; padding: 0 2px; }
.about-enter-active, .about-leave-active { transition: opacity .15s; }
.about-enter-active :deep(.card), .about-leave-active :deep(.card) { transition: transform .15s; }
.about-enter-from, .about-leave-to { opacity: 0; }
.about-enter-from :deep(.card), .about-leave-to :deep(.card) { transform: scale(.97); }
.toast-enter-active, .toast-leave-active { transition: opacity .15s, transform .15s; }
.toast-enter-from, .toast-leave-to { opacity: 0; transform: translateY(6px); }
</style>
