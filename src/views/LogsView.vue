<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { useApp } from "../stores/app";
import { api, type AccessEntry } from "../api";
import { t } from "../i18n";

const app = useApp();
const entries = ref<AccessEntry[]>([]);
const q = ref("");
const follow = ref(true);
const box = ref<HTMLDivElement>();
let timer: number | undefined;

async function load() {
  entries.value = await api.readAccessLog(500).catch(() => []);
  if (follow.value) {
    await nextTick();
    box.value?.scrollTo(0, box.value.scrollHeight);
  }
}

onMounted(() => {
  load();
  timer = window.setInterval(() => follow.value && load(), 1500);
});
onUnmounted(() => clearInterval(timer));
watch(follow, (f) => f && load());

const rows = computed(() => {
  const needle = q.value.trim().toLowerCase();
  return entries.value.filter(
    (e) => !needle || (e.raw ?? `${e.from} ${e.host}:${e.port}`).toLowerCase().includes(needle),
  );
});
const date = computed(() => [...entries.value].reverse().find((e) => e.date)?.date ?? "");
const status = computed(() =>
  app.connected
    ? follow.value
      ? { dot: "#2ED39B", text: t("logs.live") }
      : { dot: "#F5A524", text: t("logs.paused") }
    : { dot: "#6F7AA0", text: t("logs.offline") },
);
const routeColor = (r: string) => (r === "direct" ? "#2ED39B" : r === "block" ? "#FF6B8A" : "#5EA2FF");
const from = (f: string) => f.replace(/^127\.0\.0\.1/, "localhost");
</script>

<template>
  <header class="pk-header" data-tauri-drag-region>
    <div class="title" data-tauri-drag-region><h1>{{ t("nav.logs") }}</h1><span class="pk-count">{{ t("logs.subtitle") }}</span></div>
    <label class="pk-search" style="width: 180px">
      <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><circle cx="7" cy="7" r="4.8" /><line x1="10.6" y1="10.6" x2="14" y2="14" /></svg>
      <input v-model="q" :placeholder="t('logs.filter')" />
    </label>
    <div class="follow" @click="follow = !follow">
      <div class="pk-toggle sm" :class="{ on: follow }"><div /></div>
      {{ t("logs.follow") }}
    </div>
    <button class="pk-btn" @click="load">
      <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M13.5 8A5.5 5.5 0 1 1 11.8 4" /><path d="M12.5 1.5v3h-3" /></svg>
      {{ t("logs.refresh") }}
    </button>
  </header>
  <div class="panel mono">
    <div class="cols">
      <span>{{ t("logs.time") }}{{ date ? ` · ${date}` : "" }}</span><span>{{ t("logs.source") }}</span><span>{{ t("logs.destination") }}</span><span style="text-align: right">{{ t("logs.route") }}</span>
    </div>
    <div ref="box" class="lines">
      <template v-for="(e, i) in rows" :key="i">
        <div v-if="e.raw" class="line raw">{{ e.raw }}</div>
        <div v-else class="line">
          <span class="t">{{ e.time }}</span>
          <span class="from">{{ from(e.from) }}</span>
          <span class="dest">
            <span v-if="e.network" class="net">{{ e.network }}</span>
            <span class="host">{{ e.host }}</span><span v-if="e.port" class="t">:{{ e.port }}</span>
          </span>
          <span class="route" :style="{ color: routeColor(e.route) }" :title="`mixed-in → ${e.route}`">→ {{ e.route }}</span>
        </div>
      </template>
      <div v-if="!rows.length" class="none">{{ t(entries.length ? "logs.noMatch" : "logs.empty") }}</div>
    </div>
    <div class="foot">
      <span class="dot" :style="{ background: status.dot }" /><span>{{ status.text }}</span><span style="margin-left: auto">{{ t("logs.lines", { n: rows.length }) }}</span>
    </div>
  </div>
</template>

<style scoped>
.title { display: flex; align-items: baseline; gap: 8px; margin-right: auto; }
.follow { display: flex; align-items: center; gap: 7px; height: 30px; padding: 0 4px; cursor: pointer; font-size: 12.5px; font-weight: 500; color: var(--ink-2); }
.panel {
  flex: 1; min-height: 0; margin: 12px 14px 14px; border-radius: 12px; background: var(--navy); display: flex; flex-direction: column;
  overflow: hidden; font-size: 11.5px; user-select: text;
}
.cols, .line { display: grid; grid-template-columns: 96px 112px minmax(0, 1fr) 64px; gap: 10px; }
.cols {
  padding: 8px 14px; font-family: "Onest", sans-serif; font-size: 10.5px; font-weight: 600; letter-spacing: .06em;
  text-transform: uppercase; color: #5D6890; border-bottom: 1px solid rgba(255, 255, 255, .06);
}
.lines { flex: 1; overflow: auto; padding: 4px 0 8px; }
.line { align-items: center; height: 22px; padding: 0 14px; white-space: nowrap; }
.line:hover { background: rgba(255, 255, 255, .04); }
.line.raw { display: block; height: auto; min-height: 22px; line-height: 22px; color: #F5A524; white-space: pre-wrap; word-break: break-all; }
.t { color: #6F7AA0; }
.from { color: #A9B2D0; overflow: hidden; text-overflow: ellipsis; }
.dest { display: flex; align-items: center; gap: 6px; min-width: 0; color: #fff; }
.host { overflow: hidden; text-overflow: ellipsis; }
.dest .t { margin-left: -6px; }
.net { font-size: 10px; color: #8FB8FF; background: rgba(31, 122, 245, .18); border-radius: 4px; padding: 0 4px; }
.route { text-align: right; }
.none { padding: 24px 14px; color: #6F7AA0; font-family: "Onest", sans-serif; }
.foot {
  display: flex; align-items: center; gap: 8px; padding: 6px 14px; border-top: 1px solid rgba(255, 255, 255, .06);
  font-family: "Onest", sans-serif; font-size: 11px; color: #6F7AA0;
}
.dot { width: 6px; height: 6px; border-radius: 50%; }
</style>
