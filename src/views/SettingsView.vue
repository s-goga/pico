<script setup lang="ts">
import { reactive, ref, watch } from "vue";
import { useApp, MODES } from "../stores/app";
import { api, type Settings } from "../api";
import { LOCALES, t } from "../i18n";

const app = useApp();
// Plain deep copy: structuredClone() throws on Vue's reactive proxies.
const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v));
const s = reactive<Settings>(clone(app.state!.settings));
const directText = ref(s.directDomains.join("\n"));
const dnsText = ref(s.dnsServers.join("\n"));
const portText = ref(String(s.mixedPort));

const lines = (t: string) => t.split("\n").map((x) => x.trim()).filter(Boolean);

// Saved automatically (debounced); applies on next connect.
let timer: number | undefined;
let skipNext = false;
watch([s, directText, dnsText], () => {
  if (skipNext) return void (skipNext = false);
  clearTimeout(timer);
  timer = window.setTimeout(save, 450);
}, { deep: true });

async function save() {
  const next = { ...clone(s), directDomains: lines(directText.value), dnsServers: lines(dnsText.value) };
  const st = await app.run(() => api.updateSettings(next));
  if (st) app.state = st;
}

function onPort(e: Event) {
  const v = (e.target as HTMLInputElement).value.replace(/\D/g, "").slice(0, 5);
  portText.value = v;
  const n = Number(v);
  if (n >= 1 && n <= 65535) s.mixedPort = n;
}

function addDirect(v: string) {
  const cur = lines(directText.value);
  if (!cur.includes(v)) directText.value = [...cur, v].join("\n");
}

async function regen() {
  const id = await app.run(() => api.regenerateHwid());
  if (id) {
    skipNext = true;
    s.hwid = id;
    await app.reload();
  }
}
</script>

<template>
  <header class="pk-header" data-tauri-drag-region>
    <h1 style="margin-right: auto">{{ t("nav.settings") }}</h1>
    <span class="saved">{{ t("settings.saved") }}</span>
  </header>
  <div class="body">
    <div class="col">
      <section class="pk-card">
        <div class="pk-section-title head">{{ t("settings.connection") }}</div>
        <div class="mode">
          <span class="label">{{ t("settings.mode") }}</span>
          <div class="pk-seg modes">
            <button
              v-for="m in MODES" :key="m" type="button" :class="{ on: s.mode === m }"
              :disabled="m === 'tun'" :title="m === 'tun' ? t('settings.comingSoon') : ''" @click="s.mode = m"
            >{{ t(`modes.${m}.label`) }}</button>
          </div>
          <span class="sub">{{ t(`modes.${s.mode}.hint`) }}</span>
        </div>
        <div class="item">
          <div class="text"><span class="label">{{ t("settings.port") }}</span><span class="sub">127.0.0.1:{{ portText }}</span></div>
          <input :value="portText" class="port mono" @input="onPort" />
        </div>
        <div class="item click" @click="s.allowLan = !s.allowLan">
          <div class="text"><span class="label">{{ t("settings.allowLan") }}</span><span class="sub">{{ t("settings.allowLanSub") }}</span></div>
          <div class="pk-toggle" :class="{ on: s.allowLan }"><div /></div>
        </div>
        <div class="item click" @click="s.reconnectOnUpdate = !s.reconnectOnUpdate">
          <div class="text"><span class="label">{{ t("settings.reconnectOnUpdate") }}</span><span class="sub">{{ t("settings.reconnectOnUpdateSub") }}</span></div>
          <div class="pk-toggle" :class="{ on: s.reconnectOnUpdate }"><div /></div>
        </div>
        <div class="item click" @click="s.bypassLan = !s.bypassLan">
          <div class="text"><span class="label">{{ t("settings.bypassLan") }}</span><span class="sub">{{ t("settings.bypassLanSub") }}</span></div>
          <div class="pk-toggle" :class="{ on: s.bypassLan }"><div /></div>
        </div>
        <div class="item click" @click="s.checkUpdates = !s.checkUpdates">
          <div class="text"><span class="label">{{ t("settings.checkUpdates") }}</span><span class="sub">{{ t("settings.checkUpdatesSub") }}</span></div>
          <div class="pk-toggle" :class="{ on: s.checkUpdates }"><div /></div>
        </div>
      </section>

      <section class="pk-card">
        <div class="pk-section-title head" style="padding-bottom: 4px">{{ t("settings.privacy") }}</div>
        <div class="item click first" @click="s.sendHwid = !s.sendHwid">
          <div class="text"><span class="label">{{ t("settings.sendHwid") }}</span><span class="sub">{{ t("settings.sendHwidSub") }}</span></div>
          <div class="pk-toggle" :class="{ on: s.sendHwid }"><div /></div>
        </div>
        <div v-if="s.sendHwid" class="item">
          <div class="text"><span class="label">{{ t("settings.deviceId") }}</span><span class="sub mono hwid" :title="s.hwid">{{ s.hwid }}</span></div>
          <button class="pk-btn small" @click="regen">{{ t("settings.regenerate") }}</button>
        </div>
        <div class="item">
          <div class="text"><span class="label">{{ t("settings.defaultUa") }}</span><span class="sub">{{ t("settings.defaultUaSub") }}</span></div>
          <input v-model.lazy="s.userAgent" class="ua mono" />
        </div>
        <div class="item">
          <span class="label" style="flex: 1">{{ t("settings.language") }}</span>
          <div class="select">
            <select v-model="s.language">
              <option value="auto">{{ t("settings.languageAuto") }}</option>
              <option v-for="(name, code) in LOCALES" :key="code" :value="code">{{ name }}</option>
            </select>
            <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="#6A7290" stroke-width="1.5"><path d="M2 3.5 5 6.5 8 3.5" /></svg>
          </div>
        </div>
        <div class="item">
          <span class="label" style="flex: 1">{{ t("settings.logLevel") }}</span>
          <div class="select">
            <select v-model="s.logLevel">
              <option v-for="l in ['debug', 'info', 'warning', 'error', 'none']" :key="l" :value="l">{{ l }}</option>
            </select>
            <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="#6A7290" stroke-width="1.5"><path d="M2 3.5 5 6.5 8 3.5" /></svg>
          </div>
        </div>
      </section>
    </div>

    <section class="pk-card routing">
      <div class="pk-section-title head">{{ t("settings.routing") }}</div>
      <div class="block">
        <div class="block-head"><span class="label">{{ t("settings.directDomains") }}</span><span class="note">{{ t("settings.directNote") }}</span></div>
        <textarea v-model="directText" class="area mono" style="height: 132px" placeholder="domain:example.com&#10;geosite:cn" />
        <div class="chips">
          <button v-for="c in ['geosite:cn', 'geosite:private', 'domain:ru']" :key="c" class="chip mono" @click="addDirect(c)">+ {{ c }}</button>
        </div>
      </div>
      <div class="block sep">
        <div class="block-head"><span class="label">{{ t("settings.dns") }}</span><span class="note">{{ t("settings.dnsNote") }}</span></div>
        <textarea v-model="dnsText" class="area mono" style="height: 72px" />
      </div>
    </section>
  </div>
</template>

<style scoped>
.saved { font-size: 11.5px; color: var(--muted); }
.body { flex: 1; overflow: auto; padding: 16px 18px; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 12px; align-content: start; }
.col { display: flex; flex-direction: column; gap: 12px; }
.head { padding: 10px 14px 6px; }
.label { font-size: 13px; font-weight: 500; }
.sub { font-size: 11.5px; color: var(--muted); }
.mode { padding: 8px 14px 12px; display: flex; flex-direction: column; gap: 7px; }
.modes { display: grid; grid-template-columns: 1fr 1fr 1fr; }
.modes button { padding: 0 6px; }
.item { display: flex; align-items: center; gap: 12px; padding: 10px 14px; border-top: 1px solid var(--line-2); }
.item.first { border-top: none; }
.item.click { cursor: pointer; }
.text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
.hwid { font-size: 11px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; user-select: text; }
.port, .ua, .select select {
  height: 28px; border-radius: 7px; border: 1px solid var(--field-line); background: var(--field); color: var(--ink); outline: none;
}
.port { width: 76px; padding: 0 8px; font-size: 12px; text-align: right; box-sizing: border-box; }
.ua { width: 150px; padding: 0 8px; font-size: 11.5px; box-sizing: border-box; }
.port:focus, .ua:focus { border-color: var(--blue); background: #fff; }
.pk-btn.small { height: 28px; font-size: 12px; }
.select { position: relative; }
.select select { appearance: none; -webkit-appearance: none; padding: 0 28px 0 10px; font-size: 12.5px; cursor: pointer; }
.select svg { position: absolute; right: 10px; top: 9px; pointer-events: none; }
.routing { display: flex; flex-direction: column; }
.block { padding: 6px 14px 12px; display: flex; flex-direction: column; gap: 6px; }
.block.sep { padding: 10px 14px 14px; border-top: 1px solid var(--line-2); }
.block-head { display: flex; align-items: baseline; gap: 8px; }
.block-head .label { margin-right: auto; }
.note { font-size: 11px; color: var(--muted); }
.area {
  resize: vertical; padding: 8px 10px; border-radius: 8px; border: 1px solid var(--field-line); background: var(--field);
  font-size: 12px; line-height: 1.6; color: var(--ink); outline: none;
}
.area:focus { border-color: var(--blue); background: #fff; box-shadow: 0 0 0 3px rgba(31, 122, 245, .15); }
.chips { display: flex; gap: 6px; flex-wrap: wrap; }
.chip { height: 22px; padding: 0 8px; border-radius: 6px; border: 1px dashed #C9D0E0; background: #fff; font-size: 10.5px; color: var(--ink-2); cursor: pointer; }
.chip:hover { border-color: var(--blue); color: var(--blue); }
</style>
