<script setup lang="ts">
import { reactive, ref } from "vue";
import { useApp } from "../stores/app";
import { api, type Subscription } from "../api";
import { t } from "../i18n";

const emit = defineEmits<{ goSettings: [] }>();
const app = useApp();
const form = reactive({ url: "", name: "", ua: "" });
const adding = ref(false);
const editing = ref<string | null>(null);
const edit = reactive({ name: "", ua: "", interval: 12 });
const refreshing = ref<string | null>(null);

const p2 = (n: number) => String(n).padStart(2, "0");
function dateTime(ts: number) {
  if (!ts) return t("subs.never");
  const d = new Date(ts * 1000);
  return `${p2(d.getDate())}/${p2(d.getMonth() + 1)}/${d.getFullYear()}, ${p2(d.getHours())}:${p2(d.getMinutes())}`;
}
function date(ts: number) {
  const d = new Date(ts * 1000);
  return `${p2(d.getDate())}/${p2(d.getMonth() + 1)}/${d.getFullYear()}`;
}
function daysLeft(ts: number) {
  const d = Math.ceil((ts * 1000 - Date.now()) / 86400000);
  return d < 0 ? t("subs.expired") : d === 0 ? t("subs.today") : t("subs.daysLeft", { n: d });
}
function gb(b: number) {
  const g = b / 1024 ** 3;
  return `${g >= 100 ? g.toFixed(0) : g.toFixed(1)} ${t("units.gb")}`;
}
function initials(name: string) {
  const letters = name.replace(/[^\p{L}\p{N}]/gu, "");
  return (letters.slice(0, 2) || "?").toLowerCase();
}
function summary(servers: number, skipped: string[]) {
  return t("servers.count", { n: servers }) + (skipped.length ? " · " + t("subs.skipped", { n: skipped.length }) : "");
}

async function add() {
  if (!form.url.trim() || adding.value) return;
  adding.value = true;
  const r = await app.run(() => api.addSubscription(form.url, form.name, form.ua));
  adding.value = false;
  if (r) {
    app.flash(t("subs.added", { name: r.subscription.name, servers: summary(r.subscription.servers.length, r.skipped) }));
    Object.assign(form, { url: "", name: "", ua: "" });
    await app.reload();
  }
}

async function refresh(s: Subscription) {
  if (refreshing.value) return;
  refreshing.value = s.id;
  const r = await app.run(() => api.refreshSubscription(s.id));
  refreshing.value = null;
  if (r) app.flash(t("subs.refreshed", { name: s.name, servers: summary(r.subscription.servers.length, r.skipped) }));
  await app.reload();
}

async function remove(s: Subscription) {
  await app.run(() => api.removeSubscription(s.id));
  await app.reload();
}

function startEdit(s: Subscription) {
  editing.value = editing.value === s.id ? null : s.id;
  Object.assign(edit, { name: s.name, ua: s.userAgent ?? "", interval: s.updateIntervalH });
}

async function saveEdit(s: Subscription) {
  await app.run(() => api.updateSubscription(s.id, edit.name, edit.ua || null, edit.interval));
  editing.value = null;
  await app.reload();
}
</script>

<template>
  <header class="pk-header" data-tauri-drag-region>
    <h1>{{ t("nav.subs") }}</h1><span class="pk-count">{{ app.state?.subscriptions.length }}</span>
  </header>
  <div class="body">
    <form class="pk-card add" @submit.prevent="add">
      <div class="add-grid">
        <input v-model="form.url" class="pk-field mono" placeholder="https://provider.example/sub/…" />
        <input v-model="form.name" class="pk-field" :placeholder="t('subs.name')" />
        <input v-model="form.ua" class="pk-field" :placeholder="t('subs.userAgent')" :title="t('subs.uaDefault', { ua: app.state?.settings.userAgent ?? '' })" />
        <button class="add-btn" :class="{ ready: form.url.trim() }" :disabled="adding">
          <span v-if="adding" class="spin-sm" />{{ t(adding ? "subs.adding" : "subs.add") }}
        </button>
      </div>
      <div class="hint">
        <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6"><circle cx="8" cy="8" r="6.3" /><line x1="8" y1="7.2" x2="8" y2="11.2" /><circle cx="8" cy="4.9" r=".4" fill="currentColor" /></svg>
        <span>{{ t(app.state?.settings.sendHwid ? "subs.hwidSent" : "subs.hwidNotSent") }} —</span>
        <a @click.prevent="emit('goSettings')">{{ t("subs.changeInSettings") }}</a>
      </div>
    </form>

    <section v-for="s in app.state?.subscriptions" :key="s.id" class="pk-card sub">
      <div class="sub-head">
        <div class="avatar">{{ initials(s.name) }}</div>
        <div class="sub-title">
          <div class="row">
            <span class="sub-name">{{ s.name }}</span>
            <span v-if="s.lastError" class="pk-badge bad">{{ t("subs.failed") }}</span>
            <span v-else-if="!s.updatedAt" class="pk-badge" style="color: var(--amber); background: #FFF4DE">{{ t("subs.loading") }}</span>
            <span v-else class="pk-badge ok">{{ t("subs.active") }}</span>
          </div>
          <div class="sub-url mono" :title="s.url">{{ s.url }}</div>
        </div>
        <div class="actions">
          <button class="pk-btn" @click="refresh(s)">
            <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" :style="{ animation: refreshing === s.id ? 'pk-spin .8s linear infinite' : 'none' }"><path d="M13.5 8A5.5 5.5 0 1 1 11.8 4" /><path d="M12.5 1.5v3h-3" /></svg>
            {{ t(refreshing === s.id ? "subs.updating" : "subs.update") }}
          </button>
          <button class="pk-btn" @click="startEdit(s)">{{ t("subs.edit") }}</button>
          <button class="pk-btn danger" @click="remove(s)">{{ t("subs.delete") }}</button>
        </div>
      </div>

      <div v-if="s.lastError" class="sub-error">{{ t("subs.keepingList", { err: s.lastError }) }}</div>

      <form v-if="editing === s.id" class="edit" @submit.prevent="saveEdit(s)">
        <label><span>{{ t("subs.editName") }}</span><input v-model="edit.name" class="pk-field" /></label>
        <label><span>{{ t("subs.userAgent") }}</span><input v-model="edit.ua" class="pk-field" :placeholder="t('subs.uaDefault', { ua: app.state?.settings.userAgent ?? '' })" /></label>
        <label><span>{{ t("subs.editInterval") }}</span><input v-model.number="edit.interval" type="number" min="1" class="pk-field" /></label>
        <div class="edit-actions">
          <button type="button" class="pk-btn" @click="editing = null">{{ t("subs.cancel") }}</button>
          <button class="pk-btn primary">{{ t("subs.save") }}</button>
        </div>
      </form>

      <div class="facts">
        <div><span>{{ t("subs.servers") }}</span><span>{{ s.servers.length }}</span></div>
        <div><span>{{ t("subs.updated") }}</span><span class="tnum">{{ dateTime(s.updatedAt) }}</span></div>
        <div><span>{{ t("subs.autoUpdate") }}</span><span>{{ t("subs.every", { n: s.updateIntervalH }) }}</span></div>
        <div>
          <span>{{ t("subs.userAgent") }}</span>
          <span class="mono ua" :class="{ dim: !s.userAgent }" :title="s.userAgent ?? app.state?.settings.userAgent">{{ s.userAgent ?? app.state?.settings.userAgent }}</span>
        </div>
        <div>
          <span>{{ t("subs.expires") }}</span>
          <span v-if="s.traffic?.expire" class="exp">{{ date(s.traffic.expire) }}<span class="left">{{ daysLeft(s.traffic.expire) }}</span></span>
          <span v-else>{{ t("subs.neverCap") }}</span>
        </div>
      </div>
      <div v-if="s.traffic?.total" class="traffic">
        <span>{{ t("subs.traffic") }}</span>
        <div class="bar"><div :style="{ width: Math.min(100, ((s.traffic.upload + s.traffic.download) / s.traffic.total) * 100) + '%' }" /></div>
        <span class="tnum">{{ gb(s.traffic.upload + s.traffic.download) }} / {{ gb(s.traffic.total) }}</span>
      </div>
    </section>
  </div>
</template>

<style scoped>
.body { flex: 1; overflow: auto; padding: 16px 18px; display: flex; flex-direction: column; gap: 12px; }
.add { padding: 12px; display: flex; flex-direction: column; gap: 8px; }
.add-grid { display: grid; grid-template-columns: minmax(0, 2.2fr) minmax(0, 1fr) minmax(0, 1fr) auto; gap: 8px; }
.add-btn {
  height: 32px; padding: 0 16px; border: none; border-radius: 8px; font-size: 12.5px; font-weight: 600; cursor: pointer;
  background: #A9C8F7; color: #fff; display: flex; align-items: center; gap: 6px;
}
.add-btn.ready { background: var(--blue); }
.spin-sm { width: 10px; height: 10px; border-radius: 50%; border: 2px solid rgba(255, 255, 255, .4); border-top-color: #fff; animation: pk-spin .8s linear infinite; }
.hint { display: flex; align-items: center; gap: 6px; font-size: 11.5px; color: var(--muted); }
.sub { overflow: hidden; }
.sub-head { display: flex; align-items: center; gap: 12px; padding: 12px 12px 12px 14px; }
.avatar {
  width: 36px; height: 36px; border-radius: 10px; background: var(--navy); color: #fff; display: flex; align-items: center;
  justify-content: center; font-family: "Nunito", sans-serif; font-weight: 900; font-size: 14px; flex-shrink: 0;
}
.sub-title { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
.row { display: flex; align-items: center; gap: 8px; }
.sub-name { font-size: 14px; font-weight: 700; }
.sub-url { font-size: 11.5px; color: var(--muted-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; user-select: text; }
.actions { display: flex; gap: 6px; flex-shrink: 0; }
.sub-error { margin: -4px 14px 10px 62px; font-size: 11.5px; color: var(--red); }
.edit {
  display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.3fr) 130px auto; gap: 8px; align-items: end;
  padding: 12px 14px; border-top: 1px solid var(--line-2);
}
.edit label { display: flex; flex-direction: column; gap: 4px; }
.edit label span { font-size: 10.5px; color: var(--muted); }
.edit-actions { display: flex; gap: 6px; }
.edit-actions .pk-btn { height: 32px; }
.facts { display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); border-top: 1px solid var(--line-2); background: #FAFBFD; }
.facts > div { padding: 9px 14px; display: flex; flex-direction: column; gap: 3px; min-width: 0; overflow: hidden; }
.facts > div + div { border-left: 1px solid var(--line-2); }
.facts > div > span:first-child { font-size: 10.5px; color: var(--muted); }
.facts > div > span:last-child { font-size: 12.5px; font-weight: 600; }
.facts .ua { font-size: 12px; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.facts .ua.dim { color: var(--muted-2); }
.tnum { font-variant-numeric: tabular-nums; }
.exp { display: flex; flex-wrap: wrap; column-gap: 5px; }
.left { font-weight: 500; color: var(--amber); }
.traffic {
  display: flex; align-items: center; gap: 10px; padding: 8px 14px; border-top: 1px solid var(--line-2); background: #FAFBFD;
  font-size: 10.5px; color: var(--muted);
}
.traffic .tnum { font-size: 11.5px; font-weight: 600; color: var(--ink); }
.bar { flex: 1; height: 5px; border-radius: 3px; background: #E6EAF2; overflow: hidden; }
.bar > div { height: 100%; background: var(--blue); border-radius: 3px; }
</style>
