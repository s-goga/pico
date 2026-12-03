// Dev-only browser preview: stands in for the Rust backend so the UI can be
// opened with `pnpm dev` in a normal browser (design review, screenshots).
// Loaded only when not running inside Tauri; never part of the app bundle.
// URL params: ?tab=servers|subs|settings|logs  &conn=on  &stale=1  &ping=1  &lang=en|ru  &about
//             &update=1 (a newer version is found; "deb" = can't self-install)
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";

const S: [string, string, string, number | null][] = [
  ["⚡️ Лучший", "203.0.113.201", "tls", 38], ["🇵🇱 Польша", "203.0.113.213", "tls", 44],
  ["🇮🇳 Индия", "198.51.100.65", "tls", 168], ["🇺🇸 США", "198.51.100.65", "tls", 121],
  ["🇹🇷 Турция", "198.51.100.65", "tls", 74], ["🇸🇬 Сингапур", "198.51.100.65", "tls", 196],
  ["🇰🇿 Казахстан", "198.51.100.65", "tls", 63], ["🇰🇷 Корея", "198.51.100.65", "tls", 212],
  ["🇯🇵 Токио", "198.51.100.65", "tls", 231], ["🇭🇰 Гонконг", "198.51.100.65", "tls", 188],
  ["🇩🇪 Германия", "198.51.100.71", "tls", 52], ["🇳🇱 Нидерланды", "198.51.100.72", "tls", 49],
  ["🇫🇮 Финляндия", "198.51.100.73", "tls", 41], ["🇸🇪 Швеция", "198.51.100.74", "tls", 57],
  ["🇫🇷 Франция", "198.51.100.75", "tls", 61], ["🇬🇧 Великобритания", "198.51.100.76", "tls", 66],
  ["🇱🇻 Латвия", "198.51.100.77", "tls", null], ["🇪🇪 Эстония", "198.51.100.78", "tls", 46],
  ["🇦🇪 ОАЭ", "198.51.100.79", "tls", 143],
];
const params = new URLSearchParams(location.search);
const servers = S.map(([name, address, security], i) => ({
  id: "s" + i, name, address, port: 443, protocol: "vless", network: "grpc", security, outbound: {},
}));
const now = Math.floor(Date.now() / 1000);
const state = {
  subscriptions: [{
    id: "sub1", name: "Provider", url: "https://provider.example/sub/3f9a1c7e2b", updatedAt: now - 1500,
    lastError: null, traffic: { upload: 0, download: 0, total: 0, expire: now + 37 * 86400 }, updateIntervalH: 1,
    userAgent: "Happ/2.0", servers,
  }],
  settings: {
    mixedPort: 10808, allowLan: false, mode: "system", userAgent: "piko/0.1.0", sendHwid: false,
    hwid: "6f1c2a9e-0d4b-4c39-9a51-1e2f3b4c5d6e", bypassLan: true, directDomains: [], reconnectOnUpdate: true,
    dnsServers: ["https://1.1.1.1/dns-query", "8.8.8.8"], logLevel: "warning",
    language: params.get("lang") ?? "auto", checkUpdates: true,
  },
  selectedServer: "s0",
  savedProxy: null,
  resumeAfterUpdate: false,
};
const update = params.has("update")
  ? { version: "0.2.0", notes: "Faster startup\nFixes", date: "2026-12-01T10:00:00Z", canInstall: params.get("update") !== "deb",
      url: "https://github.com/s-goga/pico/releases/tag/v0.2.0" }
  : null;
/** Fake download: progress events, then "restart" (the page reloads). */
function fakeInstall() {
  const total = 12_000_000;
  for (let i = 1; i <= 10; i++) setTimeout(() => emit("update-progress", { downloaded: (total * i) / 10, total }), i * 250);
  return new Promise<null>((r) => setTimeout(() => r(null), 4000));
}
const on = params.get("conn") === "on";
const hosts = ["tcp:gdmf.apple.com:443", "//gateway.icloud.com:443", "//api.github.com:443", "tcp:mail.example.ru:993", "//www.youtube.com:443", "//t.me:443"];
const log = Array.from({ length: 16 }, (_, i) => {
  const h = hosts[i % hosts.length];
  const tcp = h.startsWith("tcp:");
  const raw = h.replace(/^tcp:|^\/\//, "");
  const j = raw.lastIndexOf(":");
  return { time: `18:52:${String(11 + i * 3).padStart(2, "0")}.642`, date: "12/02", from: `127.0.0.1:${53363 + i}`,
    network: tcp ? "tcp" : "", host: raw.slice(0, j), port: raw.slice(j + 1), route: i % 5 === 3 ? "direct" : "proxy", raw: null };
});
let bytes = { up: 0, down: 0 };

mockWindows("main");
mockIPC((cmd, args: any) => {
  switch (cmd) {
    case "plugin:app|name": return "Piko";
    case "get_state": return JSON.parse(JSON.stringify(state));
    case "core_status": return on ? { state: "running", pid: 1 } : { state: "stopped" };
    // &stale=1: connected to a server that an update replaced (reconnect hint).
    case "active_server": return on ? (params.has("stale") ? "gone" : state.selectedServer) : null;
    case "core_version": return "Xray 26.11.9";
    case "about_info": return { version: "0.1.0", build: "41", core: "Xray-core 26.11.9", platform: "macOS 15.1 · arm64",
      dataDir: "~/Library/Application Support/pro.gogin.pico" };
    case "update_check": return update;
    case "update_install": return fakeInstall();
    case "traffic": bytes = { up: bytes.up + 180_000, down: bytes.down + 2_500_000 }; return on ? bytes : null;
    case "read_access_log": return log;
    case "ping_servers":
      (args.ids as string[]).forEach((id, i) => setTimeout(() => emit("ping", { id, ms: S[+id.slice(1)][3] }), 200 + i * 60));
      return null;
    case "update_settings": state.settings = args.settings; return JSON.parse(JSON.stringify(state));
    case "select_server": state.selectedServer = args.id; return null;
    default: return null;
  }
}, { shouldMockEvents: true });

if (params.get("ping") === "1") setTimeout(() => S.forEach((s, i) => emit("ping", { id: "s" + i, ms: s[3] })), 300);

// Background check found a version (as the backend does ~30 s after start).
if (update) setTimeout(() => emit("update-available", update), 500);
