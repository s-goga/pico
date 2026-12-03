<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { api, errText, type AboutInfo } from "../api";
import { t } from "../i18n";
import { useApp } from "../stores/app";
import links from "../../branding/about.json";
import logoImg from "../../branding/logo.svg";
import joyImg from "../assets/piko/joy.png";

const props = defineProps<{ appName: string }>();
const emit = defineEmits<{ close: [] }>();

const info = ref<AboutInfo | null>(null);
const showLicenses = ref(false);
const copied = ref(false);
const app = useApp();
const upToDate = ref(false);
const updateError = ref("");

const year = new Date().getFullYear();
const channel = computed(() => (info.value?.version.includes("-") ? t("about.beta") : t("about.stable")));
const version = computed(() =>
  info.value ? t("about.version", { v: info.value.version + (info.value.build ? ` (${info.value.build})` : "") }) : "",
);
// Links come from branding/about.json; empty ones are hidden.
const footer = computed(() =>
  (["website", "github", "telegram"] as const).filter((k) => links[k]).map((k) => ({ label: t(`about.${k}`), url: links[k] })),
);

const LICENSES = [
  { name: "Xray-core", license: "MPL-2.0", url: "https://github.com/XTLS/Xray-core" },
  { name: "Tauri", license: "MIT / Apache-2.0", url: "https://tauri.app" },
  { name: "Vue, Pinia", license: "MIT", url: "https://vuejs.org" },
  { name: "Onest, Nunito, JetBrains Mono", license: "SIL OFL 1.1", url: "https://fontsource.org" },
  { name: "GeoIP / GeoSite (v2fly)", license: "CC BY-SA 4.0 / MIT", url: "https://github.com/v2fly/geoip" },
];

function infoText() {
  const i = info.value;
  if (!i) return "";
  return [
    `${props.appName} ${i.version}${i.build ? ` (${i.build})` : ""} · ${channel.value}`,
    `${t("about.core")}: ${i.core}`,
    `${t("about.platform")}: ${i.platform}`,
    `${t("about.dataFolder")}: ${i.dataDir}`,
  ].join("\n");
}

async function copy() {
  const text = infoText();
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    // Older WebViews: fall back to a hidden textarea.
    const ta = Object.assign(document.createElement("textarea"), { value: text });
    document.body.append(ta);
    ta.select();
    document.execCommand("copy");
    ta.remove();
  }
  copied.value = true;
  setTimeout(() => (copied.value = false), 1500);
}

// One button: check → "Update to x.y.z" (or "Download" where the app can't
// replace itself) → download progress → restart.
async function onUpdate() {
  updateError.value = "";
  if (app.update) {
    updateError.value = (await app.installUpdate()) ?? "";
    return;
  }
  try {
    if (!(await app.checkUpdate())) {
      upToDate.value = true;
      setTimeout(() => (upToDate.value = false), 3000);
    }
  } catch (e) {
    updateError.value = errText(e);
  }
}

const updating = computed(() => app.updatePhase !== "idle");
const checkLabel = computed(() => {
  const u = app.update;
  const p = app.updateProgress;
  switch (app.updatePhase) {
    case "checking": return t("about.checking");
    case "downloading": return t("about.downloading", { p: p === null ? "" : `${Math.round(p * 100)}%` });
    case "installing": return t("about.installing");
  }
  if (u) return t(u.canInstall ? "about.install" : "about.download", { v: u.version });
  return upToDate.value ? t("about.upToDate") : t("about.check");
});

function open(url: string) {
  api.openUrl(url).catch((e) => (updateError.value = errText(e)));
}

const onKey = (e: KeyboardEvent) => e.key === "Escape" && emit("close");
onMounted(async () => {
  window.addEventListener("keydown", onKey);
  info.value = await api.aboutInfo().catch(() => null);
});
onUnmounted(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="backdrop" @mousedown.self="emit('close')">
    <div class="card" role="dialog" aria-modal="true" :aria-label="t('about.title')">
      <div class="head">
        <img class="joy" :src="joyImg" alt="" />
        <button class="close" :title="t('about.close')" @click="emit('close')">
          <svg width="12" height="12" viewBox="0 0 12 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M2 2l8 8M10 2l-8 8" /></svg>
        </button>
        <div class="icon"><img :src="logoImg" alt="" /></div>
        <div class="title">
          <div class="name">{{ appName }}</div>
          <div class="ver">
            <span>{{ version }}</span>
            <span v-if="info" class="badge">{{ channel }}</span>
          </div>
        </div>
      </div>

      <div v-if="!showLicenses" class="body">
        <div class="rows">
          <span>{{ t("about.core") }}</span><span class="mono">{{ info?.core }}</span>
          <span>{{ t("about.platform") }}</span><span class="mono">{{ info?.platform }}</span>
          <span>{{ t("about.dataFolder") }}</span>
          <span class="mono link-ish" :title="`${info?.dataDir ?? ''}\n${t('about.openFolder')}`" @click="api.openDataDir()">{{ info?.dataDir }}</span>
        </div>
        <div class="actions" :class="{ single: !links.github }">
          <button v-if="links.github" class="btn primary" :disabled="updating" :title="app.update?.notes ?? ''" @click="onUpdate">
            <span v-if="updating" class="spin" />{{ checkLabel }}
          </button>
          <button class="btn" :disabled="!info" @click="copy">
            <svg v-if="!copied" width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><rect x="5.5" y="5.5" width="8" height="8" rx="1.8" /><path d="M10.5 3.2V3.5A1.5 1.5 0 0 0 9 2H4A2 2 0 0 0 2 4v5a1.5 1.5 0 0 0 1.5 1.5h.3" /></svg>
            <svg v-else width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="var(--green)" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 8.5 6.5 11.5 12.5 4.5" /></svg>
            {{ copied ? t("about.copied") : t("about.copy") }}
          </button>
        </div>
        <div v-if="updateError" class="error">{{ updateError }}</div>
      </div>

      <div v-else class="body licenses">
        <div v-for="l in LICENSES" :key="l.name" class="lic">
          <a @click="open(l.url)">{{ l.name }}</a><span class="mono">{{ l.license }}</span>
        </div>
      </div>

      <div class="foot">
        <a v-for="l in footer" :key="l.url" @click="open(l.url)">{{ l.label }}</a>
        <a @click="showLicenses = !showLicenses">{{ showLicenses ? t("about.back") : t("about.licenses") }}</a>
        <span class="copy">© {{ year }} {{ appName }}</span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.backdrop {
  position: fixed; inset: 0; z-index: 50; display: flex; align-items: center; justify-content: center;
  background: rgba(11, 21, 51, .35);
}
.card {
  width: 384px; border-radius: 14px; background: #fff; overflow: hidden;
  box-shadow: 0 0 0 1px rgba(14, 24, 56, .08), 0 24px 60px -12px rgba(14, 24, 56, .45);
}
.head { position: relative; height: 90px; background: #EEF1FB; display: flex; align-items: center; gap: 15px; padding: 0 18px; overflow: hidden; }
.icon { width: 56px; height: 56px; border-radius: 14px; overflow: hidden; background: var(--navy); flex-shrink: 0; position: relative; }
.icon img { width: 100%; height: 100%; display: block; }
.title { display: flex; flex-direction: column; gap: 4px; position: relative; min-width: 0; }
.name { font-family: "Nunito", sans-serif; font-weight: 900; font-size: 23px; line-height: 1.1; color: var(--ink); }
.ver { display: flex; align-items: center; gap: 7px; font-size: 13px; color: var(--muted-2); white-space: nowrap; }
.badge { padding: 2px 7px; border-radius: 6px; background: #fff; font-size: 11px; font-weight: 600; color: var(--ink-2); }
.joy { position: absolute; right: 2px; top: 8px; width: 104px; pointer-events: none; }
.close {
  position: absolute; top: 9px; right: 11px; z-index: 1; width: 28px; height: 28px; border-radius: 9px; border: none;
  background: rgba(255, 255, 255, .85); color: var(--ink-2); display: flex; align-items: center; justify-content: center; cursor: pointer;
}
.close:hover { background: #fff; color: var(--ink); }
.body { padding: 16px 18px 14px; display: flex; flex-direction: column; gap: 16px; }
.rows { display: grid; grid-template-columns: 106px minmax(0, 1fr); row-gap: 12px; align-items: baseline; font-size: 12.5px; }
.rows > span:nth-child(odd) { color: var(--muted); }
.rows .mono { font-size: 12px; color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; user-select: text; }
.link-ish { cursor: pointer; }
.link-ish:hover { color: var(--blue) !important; }
.actions { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
.actions.single { grid-template-columns: 1fr; }
.btn {
  height: 32px; border-radius: 8px; border: 1px solid #D6DBE8; background: #fff; color: var(--ink); font-size: 12.5px; font-weight: 600;
  display: flex; align-items: center; justify-content: center; gap: 7px; cursor: pointer; white-space: nowrap;
}
.btn:hover:not(:disabled) { background: #F5F7FC; }
.btn.primary { border: none; background: var(--blue); color: #fff; }
.btn.primary:hover:not(:disabled) { background: #1A6FE0; }
.btn:disabled { opacity: .6; cursor: default; }
.spin { width: 10px; height: 10px; border-radius: 50%; border: 2px solid rgba(255, 255, 255, .4); border-top-color: #fff; animation: pk-spin .8s linear infinite; }
.error { margin-top: -8px; font-size: 11.5px; color: var(--red); }
.licenses { gap: 9px; }
.lic { display: flex; justify-content: space-between; gap: 12px; font-size: 12.5px; }
.lic .mono { font-size: 11.5px; color: var(--muted-2); white-space: nowrap; }
.foot { display: flex; align-items: center; gap: 15px; padding: 10px 18px 12px; border-top: 1px solid var(--line-2); font-size: 12.5px; }
a { color: var(--blue); cursor: pointer; }
a:hover { text-decoration: underline; }
.copy { margin-left: auto; color: var(--muted); }
</style>
