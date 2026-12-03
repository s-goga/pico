# Piko

A lightweight desktop GUI for [xray-core](https://github.com/XTLS/Xray-core), built with Tauri 2, Rust and Vue 3.
For renaming, build-time presets (default settings and subscriptions) and update signing, see [BRANDING.md](BRANDING.md).

## Build

Requirements: Rust (stable), Node 24 with pnpm, and [Task](https://taskfile.dev) (`brew install go-task` or `winget install Task.Task`).
On Linux, also run `task deps:linux` to install the system packages Tauri needs.

```sh
task setup          # pnpm install + fetch the pinned xray-core (sha256-verified)
task dev            # run with hot reload
task test           # Rust tests (incl. `xray run -test` on generated configs) + UI tests
task build          # bundles for the current OS -> src-tauri/target/<triple>/release/bundle/
task build:macos    ARCH=universal|arm64|x64   -> .app, .dmg
task build:windows  ARCH=x64|arm64             -> NSIS .exe (+ .msi on x64)
task build:linux    ARCH=x64|arm64             -> .deb, .rpm, .AppImage
```

Tauri can only build bundles for the OS it runs on. To get all three at once, push a tag `v*` (or run the workflow manually). `.github/workflows/release.yml` then builds macOS, Windows and Linux on GitHub runners and creates a draft release.

### Releases and auto-updates

```sh
task version V=0.2.0      # sets the version in tauri.conf.json, Cargo.toml/.lock, package.json
git commit -am "v0.2.0" && git tag v0.2.0 && git push --follow-tags
```

CI checks that the tag matches the version, signs the updater bundles (`TAURI_SIGNING_PRIVATE_KEY` secret) and attaches `latest.json`. Installed apps see the update only after you **publish** the draft release. They check at startup and every 6 hours (Settings → "Check for app updates"), or from About. macOS, Windows and the Linux AppImage update in place and reconnect. `.deb`/`.rpm` installs get a link to the release page. Setup: [BRANDING.md → Auto-updates](BRANDING.md#auto-updates).

## Layout

- `src-tauri/src/subscription/`: fetches subscriptions (User-Agent, optional HWID headers, retries) and parses them
  (vless incl. Reality/Vision/XHTTP, vmess, trojan, ss, base64 bodies, Xray JSON).
- `src-tauri/src/config_gen.rs`: turns a server plus settings into a full xray config.
- `src-tauri/src/core.rs`: runs xray as a sidecar. Configs are checked with `xray run -test` before use; a watchdog restarts xray with backoff.
- `src-tauri/src/sysproxy.rs`: sets the system proxy, saves the previous settings, and restores them after a crash.
- `src-tauri/src/preset.rs`: build-time defaults and subscriptions.
- `scripts/`: `fetch-xray.mjs` (downloads xray) and `rebrand.mjs` (renames the app), both cross-platform Node.
- `src/`: the Vue 3 + Pinia UI.
