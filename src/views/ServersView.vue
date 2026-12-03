<script setup lang="ts">
import { computed, ref } from "vue";
import { useApp, type Ping, type ServerRow } from "../stores/app";
import { t } from "../i18n";
import peekImg from "../assets/piko/peek.png";

const emit = defineEmits<{ goSubs: [] }>();
const app = useApp();
const q = ref("");
const sortPing = ref(false);

const groups = computed(() => {
  const needle = q.value.trim().toLowerCase();
  const num = (p: Ping | undefined) => (typeof p === "number" ? p : 1e9);
  return (app.state?.subscriptions ?? [])
    .map((sub) => {
      let rows = app.servers.filter(
        (s) => s.subId === sub.id && (!needle || s.name.toLowerCase().includes(needle) || s.address.toLowerCase().includes(needle)),
      );
      if (sortPing.value) rows = [...rows].sort((a, b) => num(app.pings[a.id]) - num(app.pings[b.id]));
      return { sub, rows };
    })
    .filter((g) => g.rows.length);
});
const visible = computed(() => groups.value.flatMap((g) => g.rows));

function hhmm(ts: number) {
  return ts ? new Date(ts * 1000).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" }) : t("servers.never");
}
function pingColor(v: Ping | undefined) {
  if (v === undefined || v === "pending") return "#A3A9BF";
  if (v === null) return "#C0C5D6";
  return v < 80 ? "#0E9F6E" : v < 170 ? "#C77B05" : "#E0335A";
}
function pingText(v: Ping | undefined) {
  return v === undefined ? "—" : v === "pending" ? "···" : v === null ? t("servers.timeout") : `${v} ${t("units.ms")}`;
}
function transport(s: ServerRow) {
  return [s.protocol === "shadowsocks" ? "ss" : s.protocol, s.network, s.security !== "none" ? s.security : ""].filter(Boolean).join(" · ");
}
// Lightning bolt marks the single fastest measured server (not the provider's own "⚡ best" entry).
const fastestId = computed(() => {
  let best: { id: string; ms: number } | null = null;
  for (const s of app.servers) {
    const p = app.pings[s.id];
    if (typeof p === "number" && !s.flag.startsWith("⚡") && (!best || p < best.ms)) best = { id: s.id, ms: p };
  }
  return best?.id;
});
const isFast = (s: ServerRow) => s.id === fastestId.value;
</script>

<template>
  <header class="pk-header" data-tauri-drag-region>
    <div class="title" data-tauri-drag-region><h1>{{ t("nav.servers") }}</h1><span class="pk-count">{{ app.servers.length }}</span></div>
    <label class="pk-search" style="width: 200px">
      <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><circle cx="7" cy="7" r="4.8" /><line x1="10.6" y1="10.6" x2="14" y2="14" /></svg>
      <input v-model="q" :placeholder="t('servers.search')" />
    </label>
    <div class="pk-seg">
      <button :class="{ on: !sortPing }" @click="sortPing = false">{{ t("servers.byName") }}</button>
      <button :class="{ on: sortPing }" @click="sortPing = true">{{ t("servers.byPing") }}</button>
    </div>
    <button class="pk-btn" :disabled="!visible.length" @click="app.ping(visible.map((s) => s.id))">
      <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="#1F7AF5" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9 1.5 3.5 9H8l-1 5.5L12.5 7H8z" /></svg>
      {{ t(app.testing ? "servers.testing" : "servers.test") }}
    </button>
  </header>

  <div class="cols"><span /><span>{{ t("servers.colLocation") }}</span><span>{{ t("servers.colAddress") }}</span><span>{{ t("servers.colTransport") }}</span><span style="text-align: right">{{ t("servers.colPing") }}</span></div>

  <div class="list">
    <template v-for="g in groups" :key="g.sub.id">
      <div class="group">
        <span class="group-name">{{ g.sub.name }}</span><span>·</span><span>{{ t("servers.count", { n: g.rows.length }) }}</span><span>·</span><span>{{ t("servers.updated", { time: hhmm(g.sub.updatedAt) }) }}</span>
      </div>
      <div
        v-for="s in g.rows" :key="s.id" class="row" :class="{ sel: s.id === app.state?.selectedServer }"
        @click="app.select(s.id)" @dblclick="app.connectTo(s.id)"
      >
        <div class="radio-cell"><div class="radio" /></div>
        <div class="loc">
          <span class="flag">{{ s.flag }}</span>
          <span class="name">{{ s.title }}</span>
          <svg v-if="isFast(s)" width="11" height="11" viewBox="0 0 16 16" style="flex-shrink: 0"><path d="M9 1.5 3.5 9H8l-1 5.5L12.5 7H8z" fill="#F5A524" /></svg>
          <span v-if="s.id === app.activeId && app.connected" class="pk-badge ok">{{ t("servers.connected") }}</span>
        </div>
        <div class="addr mono">{{ s.address }}:{{ s.port }}</div>
        <div><span class="chip mono">{{ transport(s) }}</span></div>
        <div class="ping mono" :style="{ color: pingColor(app.pings[s.id]) }">
          <span class="ping-dot" :style="{ background: pingColor(app.pings[s.id]), opacity: app.pings[s.id] === 'pending' || app.pings[s.id] === undefined ? 0 : 1 }" />
          {{ pingText(app.pings[s.id]) }}
        </div>
      </div>
    </template>

    <div v-if="!app.servers.length" class="empty">
      <img :src="peekImg" alt="" />
      <div class="empty-title">{{ t("servers.emptyTitle") }}</div>
      <div><a @click="emit('goSubs')">{{ t("servers.emptyLink") }}</a>{{ t("servers.emptyRest") }}</div>
    </div>
    <div v-else-if="!visible.length" class="empty">
      <img :src="peekImg" alt="" />
      <div class="empty-title">{{ t("servers.noMatchTitle") }}</div>
      <div>{{ t("servers.noMatch", { q }) }}</div>
    </div>
  </div>
</template>

<style scoped>
.title { display: flex; align-items: baseline; gap: 8px; margin-right: auto; }
.cols, .row { display: grid; grid-template-columns: 34px minmax(0, 1.3fr) minmax(0, 1.1fr) 132px 72px; column-gap: 12px; align-items: center; }
.cols {
  height: 30px; flex-shrink: 0; padding: 0 18px 0 12px; font-size: 10.5px; font-weight: 600; letter-spacing: .06em;
  text-transform: uppercase; color: var(--muted); border-bottom: 1px solid var(--line); background: #FAFBFD;
}
.list { flex: 1; overflow: auto; padding: 6px 8px 10px; }
.group { display: flex; align-items: center; gap: 8px; padding: 6px 10px 4px; font-size: 11px; color: var(--muted); }
.group-name { font-weight: 600; color: var(--ink-2); }
.row { height: 36px; padding: 0 10px 0 4px; border-radius: 9px; cursor: pointer; }
.row:hover { background: #EEF0F6; }
.row.sel { background: #EAF2FF; }
.row.sel:hover { background: #E2EDFF; }
.radio-cell { display: flex; justify-content: center; }
.radio { width: 14px; height: 14px; border-radius: 50%; box-sizing: border-box; border: 1.5px solid #C9D0E0; background: #fff; }
.row.sel .radio { border: 4.5px solid var(--blue); }
.loc { display: flex; align-items: center; gap: 8px; min-width: 0; }
.flag { font-size: 16px; line-height: 1; width: 20px; text-align: center; flex-shrink: 0; }
.name { font-size: 13px; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.row.sel .name { font-weight: 600; }
.addr { font-size: 11.5px; color: var(--muted-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.chip { font-size: 10.5px; color: var(--ink-2); background: #EEF1F7; border-radius: 5px; padding: 3px 6px; white-space: nowrap; }
.ping { display: flex; align-items: center; justify-content: flex-end; gap: 6px; font-size: 11.5px; font-variant-numeric: tabular-nums; }
.ping-dot { width: 6px; height: 6px; border-radius: 50%; }
.empty { display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 48px 0; color: var(--muted-2); font-size: 13px; }
.empty img { width: 84px; height: auto; }
.empty-title { font-weight: 600; color: var(--ink); }
</style>
