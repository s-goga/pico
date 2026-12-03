# Piko: desktop client for xray-core

Piko is a small, fast desktop GUI for [xray-core](https://github.com/XTLS/Xray-core) on macOS, Windows and Linux.
Users add subscriptions by URL, pick a server, and connect through the **system proxy** or a **local port only**. **TUN** is planned but not built.

- **Stack:** Tauri 2. The backend is Rust (edition 2024, tokio, reqwest with rustls). The frontend is Vue 3 (`<script setup>`, TypeScript, Pinia, Vite, Vitest).
- **Core:** xray-core runs as a **sidecar process** (`externalBin: binaries/xray`, plus `resources/geo*.dat`). It is not linked in as a library.
- **Why xray, not sing-box:** the providers need **XHTTP**, which sing-box lacks. Don't propose switching.
- **Tauri plugins:** `single-instance`, `updater` (driven from Rust only, so no JS package or capability), and `autostart`. Autostart is registered but has no UI or capability yet.

## Commands

The Taskfile is the entry point (`task --list`). The package manager is **pnpm**.

```sh
task setup                # pnpm install --frozen-lockfile + fetch pinned xray (sha256-verified)
task dev                  # pnpm tauri dev (hot reload)
task test                 # cargo test (src-tauri) + pnpm test (vitest, jsdom)
task lint                 # cargo clippy -D warnings + vue-tsc --noEmit
task build                # bundles for the current OS; build:macos|windows|linux ARCH=...
task build PRESET=path    # bake a preset into the build (see Presets)
task xray [TARGET=triple] # (re)download the xray sidecar
task version V=1.2.3      # set the version in tauri.conf.json, Cargo.toml/.lock, package.json
task updater:key          # generate the updater signing key, write its pubkey to tauri.conf.json
task icons                # regenerate all app icons from branding/logo.svg
task rebrand NAME="X" [ID=com.x]
task deps:linux           # apt packages needed to build on Debian/Ubuntu
task clean / clean:all    # clean:all also removes xray binaries, geo data and node_modules
```

- **Any `cargo` command (build, test, clippy) needs the host's xray sidecar.** `tauri-build` checks `externalBin`. Run `node scripts/fetch-xray.mjs --if-missing` first. Tasks do this through `xray-if-missing`, so keep that order in new tasks.
- **Single Rust test:** `cd src-tauri && cargo test <name>`. One test runs `xray run -test` on generated configs. It is skipped when `src-tauri/binaries/xray-<host-triple>` is missing.
- **Frontend tests** live in `src/__tests__/*.spec.ts`, and Node-script tests in `scripts/*.test.mjs`. Run both with `pnpm test`.
- **The release `.app` does not pick up frontend edits until it is rebuilt.** To check UI changes, use `task dev` or `pnpm tauri build --bundles app`.
- **Browser preview without Tauri:** run `pnpm dev`, then open `http://localhost:1420/?tab=servers|subs|settings|logs[&conn=on][&stale=1][&ping=1][&lang=ru][&about][&update=1|deb]`.
  - `src/dev/mock.ts` fakes the backend with `mockIPC` and the design's sample data.
  - `src/main.ts` loads it only in dev and outside Tauri, so it never ships in builds.
  - Compare UI against the design with headless-Chrome screenshots of these URLs.

## Layout

```
src-tauri/
  build.rs          exports APP_NAME/APP_SLUG/TARGET_TRIPLE; embeds the preset as OUT_DIR/preset.json
  tauri.conf.json   productName, bundle id, window chrome, CSP, externalBin, updater pubkey
  tauri.updater.conf.json   overlay adding signed updater bundles; Taskfile passes it only when TAURI_SIGNING_PRIVATE_KEY is set
  capabilities/     default.json (core:default + core:window:allow-start-dragging)
  src/
    lib.rs          Tauri commands, tray, startup recovery, auto-refresh loop, Ctx (shared state), panic hook
    model.rs        Server, Subscription, Settings, AppState (serde, camelCase JSON)
    subscription/   mod.rs fetch (UA, HWID headers, retries); links.rs (vless/vmess/trojan/ss);
                    stream.rs (transport/security -> streamSettings); tests.rs
    config_gen.rs   Server + Settings + Runtime -> full xray config (mixed inbound, routing, stats, metrics, access log)
    core.rs         sidecar: `xray run -test` before swapping config, spawn, watchdog w/ backoff, readiness, kill_stale
    sysproxy.rs     OS proxy on/off; saves the previous proxy and restores it (only if still ours)
    storage.rs      state.json, atomic write (tmp + fsync + rename); corrupt file -> .bad + defaults
    preset.rs       build-time defaults/subscriptions
    about.rs        About dialog: platform info, github_repo(), open URL/folder (no opener plugin)
    tray_glyph.rs   Windows/Linux tray icon: tray.svg glyph sized for DPI, white/black for the taskbar theme
    updater.rs      auto-updates: endpoint from branding/about.json, check loop, download → disconnect → install → restart
    i18n.rs         tray/app-menu strings (en/ru)
    access_log.rs   parses xray access-log lines for the Logs screen
src/
  main.ts           app bootstrap (+ dev mock loader)
  api.ts            typed invoke() wrappers; must mirror Rust command names/args (camelCase)
  stores/app.ts     Pinia store: state, core status, pings, traffic speed, connect/toggle
  App.vue           shell: sidebar, nav, status card with mascot, toasts
  components/       AboutDialog (opened by logo click, tray "About…", macOS app menu; event "show-about")
  views/            ServersView, SubscriptionsView, SettingsView, LogsView
  i18n/             index.ts (t()), en.ts (source of truth), ru.ts
  dev/mock.ts       browser-preview backend
  __tests__/        vitest specs
  style.css         design tokens (CSS vars) + shared .pk-* classes
scripts/            fetch-xray.mjs, rebrand.mjs, icons.mjs, version.mjs, updater-key.mjs,
                    updater-manifest.mjs (+ .test.mjs; writes latest.json in CI). Node, cross-platform
branding/           logo.svg (UI logo + all icons; padded for macOS .icns, full-bleed for Windows/Linux), tray.svg (tray glyph: macOS template image; Windows/Linux tinted by tray_glyph.rs), about.json (About links + update repo),
                    defaults.example.json (preset template), defaults.json (gitignored preset)
design/             source design files (.afdesign, svg)
.github/workflows/release.yml   CI matrix (macOS universal on an Intel runner, Windows x64, Linux x64/arm64), draft release + latest.json on v* tag
README.md, BRANDING.md          user docs; BRANDING.md covers rebrand + presets
```

## Invariants (keep these)

- **Never break a working connection with a bad config.** Every generated config passes `xray run -test` before it replaces `core/config.json`.
- **Always restore the system proxy.** Restore happens on disconnect, on quit (`RunEvent::Exit`/`ExitRequested`), in the panic hook (it still runs with `panic = "abort"`), and at the next startup if `saved_proxy` is set.
  - `sysproxy::restore` leaves the proxy alone if someone else has changed it since.
- **Never leave an orphaned xray.** `kill_on_drop` doesn't run on abort or SIGKILL, so the supervisor writes `core/xray.pid`.
  - `core::kill_stale` runs at startup, in `Core::start` before the port check, and in the panic hook.
  - It kills only a process whose command line is `run … <core>/config.json`. On Windows it checks the image name instead.
- **The selected server is not the active server.** `Ctx.active` is the server the running core uses. It is emitted to the UI as `active-server`, and the "Connected" badge follows it.
  - `select_server` rolls the selection back if the hot-switch is rejected and the old core is still running.
  - When a refresh removes the selected server, pick a replacement: the same name in that subscription, else its first server. With `reconnectOnUpdate` on (the default), reconnect. With it off, the status card offers "reconnect".
- **A failed subscription refresh keeps the last good server list.** It only sets `last_error`.
- **Parsers never panic on bad input.** Skip unknown schemes and report them in `skipped`. Shadowsocks plugins and the h2 transport are unsupported on purpose, because xray lacks them.
- **Server ids** are the sha256 of the share link (or of the outbound JSON), so they stay stable across refreshes.
- **The app name has a single source:** `productName` in `src-tauri/tauri.conf.json`.
  - Rust gets it through `APP_NAME`/`APP_SLUG` from `build.rs`. The UI uses `getName()`.
  - Never hardcode "Piko". Rename with `task rebrand`.
- **The bundle id `pro.gogin.pico` stays the same** even though the name is "Piko". Changing it moves the user data directory.
- **Presets** come from `PICO_PRESET` (`task build PRESET=…`), else from `branding/defaults.json`. They are embedded at build time.
  - Preset settings overlay `Settings::base()`. Preset subscriptions are added on first run only.
  - Unknown keys fail `task build`, which runs the `preset::` tests first.
  - `hwid` can't be preset.
  - `Settings` uses `#[serde(default = "Settings::base")]` to avoid recursion with `Default`, which applies the preset.
  - The preset is plain text inside the binary, so never put personal URLs in public builds. CI reads it from the secret `PICO_PRESET_JSON`.
- **Subscription HTTP:**
  - The User-Agent is set per request: a global default, with an optional per-subscription override.
  - With `sendHwid` on, requests also send `x-hwid`, `x-device-os`, `x-ver-os` and `x-device-model`. The HWID is a random UUID created once per install.
  - The client honours only proxy env vars, so it never goes through our own system proxy.
- **Traffic stats:** xray `metrics` listens on a random local port. The `traffic` command reads `/debug/vars` through a `no_proxy()` client, and the UI computes speed from the deltas.
- **Auto-updates** (`updater.rs`) use tauri-plugin-updater with minisign-signed bundles and `latest.json` from GitHub Releases.
  - **The repo has a single source:** `github` in `branding/about.json` gives the endpoint `…/releases/latest/download/latest.json`. If it is empty, updates are off. `PICO_UPDATER_ENDPOINT` overrides it for local tests.
  - **Install order:** download and verify while still connected, persist `resume_after_update`, `disconnect_inner`, install, `app.restart()`. On failure, clear the flag and reconnect. On Windows the install exits the process itself, so `on_before_exit` runs `emergency_cleanup` (the same as the panic hook).
  - **Startup** takes `resume_after_update` and reconnects once.
  - **Self-install** works on macOS, Windows and the Linux AppImage. `.deb`/`.rpm` and dev builds get `canInstall: false`, and the UI opens the release page.
  - **`requireSignedVersion` is on.** The signature must carry the version, which blocks downgrade replays.
  - **The private key** is `~/.tauri/piko.key` locally and the CI secret `TAURI_SIGNING_PRIVATE_KEY`. If it is lost, existing installs can never update again. Never commit it.
  - **Releasing:** `task version V=x.y.z`, commit, tag `vx.y.z`, push. CI checks the tag against the version and attaches `latest.json`. **Publishing the draft ships the update.**
- **Adding a backend command takes four steps:**
  1. Add the `#[tauri::command]`.
  2. Register it in `generate_handler!`.
  3. Add a typed wrapper in `src/api.ts`.
  4. Add a case in `src/dev/mock.ts`.

## Frontend conventions

- **The UI must match the Piko App design** (light theme, navy sidebar). Reuse the CSS variables and `.pk-*` classes from `style.css`.
- **Fonts** (Nunito, Onest, JetBrains Mono) are bundled through `@fontsource`. Never add Google Fonts or other remote assets: the CSP blocks them and the app must work offline.
- **Mascots** live in `src/assets/piko/`: `peek` = disconnected, `laptop` = connecting, `cool` = connected, `joy` = About dialog.
- **Don't `structuredClone()` reactive state.** It throws on Vue proxies. Use the JSON `clone()` in `SettingsView.vue`.
- **Flex-column `<label>`s split mixed text and `<code>` into separate rows.** Wrap the label text in a single element.
- **WebKit's default button font is smaller than Chrome's.** `style.css` sets `button { font-size: 13.333px }`.
- **i18n (en + ru)** is in-house in `src/i18n/`, with no vue-i18n. Every UI string goes through `t("section.key", { n, ... })`.
  - `en.ts` is the source of truth. `ru.ts` must have exactly the same keys, and keys are typed, so `vue-tsc` fails on a missing key or a typo.
  - Plurals are `{ one, few, many, other }` objects, chosen from `params.n` with `Intl.PluralRules`. Russian needs all four forms.
  - `settings.language` is `"auto"` (follow the OS) or a code like `"ru"`. It can be preset and applies immediately.
  - Tray strings live in `src-tauri/src/i18n.rs` (`tr()`), and `update_settings` relabels the tray.
  - Backend error messages stay English on purpose.
  - Russian runs longer than English, so check new strings with `?lang=ru`.
- **Settings save themselves** with a 450 ms debounce and apply on the next connect.
- **Window chrome:** on macOS, `titleBarStyle: Overlay` + `trafficLightPosition` put the traffic lights over the sidebar's 40px strip.
  - Drag regions use `data-tauri-drag-region`, which needs the `core:window:allow-start-dragging` capability.

## Status

- **TUN is not implemented.** `connect` returns an error for `mode: "tun"`, and the UI shows TUN disabled. The plan:
  - Use xray's `tun` inbound, with `tun2socks` as a fallback.
  - Run a privileged helper: an SMAppService daemon on macOS, a service on Windows, polkit or `setcap` on Linux.
  - Prevent DNS leaks with DoH or fake-DNS.
  - Exclude the server IP from the tunnel's routes.
- **Windows and Linux builds have never run.** `cargo check --target x86_64-pc-windows-msvc` fails on macOS (ring needs MSVC), so CI or a Windows machine is the real test. Watch the `#[cfg(windows)]` `creation_flags` in `core.rs` and the system proxy behaviour.
- **The repo has no commits yet.** The remote is `https://github.com/s-goga/pico`, and CI needs the repo pushed there.
- **Not done yet:**
  - URL-test latency through xray (pings currently measure TCP connect only)
  - code signing / notarization
- **xray version** is pinned in `scripts/fetch-xray.mjs` (`XRAY_VERSION`, currently v26.11.9). After bumping it, run `task test`.

## Working expectations

- **Goal:** a robust, fast, lightweight app. Keep dependencies minimal.
- **Cross-platform tooling** goes in Node scripts or the Taskfile, never bash or Python.
- **Verify behaviour instead of assuming it:**
  - Run `task test` and `task lint`.
  - Screenshot UI changes through the browser preview.
  - Rebuild the release bundle when the user is testing it.
