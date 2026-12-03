# Branding and presets

## Name and icon

| What | Where |
|---|---|
| App name | `productName` in `src-tauri/tauri.conf.json` (currently **Piko**) |
| Bundle id | `identifier` in `src-tauri/tauri.conf.json` (currently `pro.gogin.pico`) |
| Logo / icon source | `branding/logo.svg`: square, full-bleed artwork (Affinity source: `design/logo.afdesign`) |
| Tray / menu bar icon | `branding/tray.svg`: single-colour glyph, any aspect ratio (only its shape is used) |
| Accent colour | `--accent` in `src/style.css` |

Everything else reads the name from `productName` when the app is built or run:
- Rust gets `APP_NAME` and `APP_SLUG` from `build.rs`. These feed the tray tooltip, the window title and the default User-Agent, `<slug>/<version>`.
- The UI gets the name from `getName()`. It is shown in the sidebar and as the document title.

The logo has two uses:
- **In the UI:** the sidebar and the About dialog show `logo.svg` as-is, clipped to a rounded square.
- **As the app icon:** `task icons` (`scripts/icons.mjs`) makes two shapes and runs `tauri icon`, which writes every size into `src-tauri/icons`. Run it after you change the logo, and commit the regenerated icons.
  - **macOS** (`icon.icns`): the macOS icon grid, an 824px rounded square with transparent padding on a 1024px canvas, as the Dock expects.
  - **Windows and Linux** (`icon.ico`, the PNGs): a nearly full-bleed rounded tile, so the icon is as large as other apps in the taskbar and Explorer. The `.ico` holds an exact render for every size Windows uses at common display scalings (16–256 px), so it never gets resized and blurred.

If `logo.svg` is missing, `branding/icon.png` is used as-is, as a fallback.

`task icons` also renders `tray.svg` to `src-tauri/icons/tray.png` (36px, i.e. 18pt @2x). On macOS that PNG is a *template* image: the system tints it to match light or dark menu bars. For Windows and Linux it also renders the glyph at each tray size (`src-tauri/icons/tray/<px>.png`, 16–48 px). The app picks the size for the display scaling and tints it white on a dark taskbar or black on a light one (Windows: the "default Windows mode" setting), and updates it when the theme or scaling changes. Linux always gets white.

```sh
task icons                                         # icons only
task rebrand NAME="New Name"                       # name only, regenerates icons
task rebrand NAME="New Name" ID=com.example.app    # name + bundle id
```

Changing the bundle id moves the app's data directory. Subscriptions and settings saved under the old id are not carried over.

## About dialog links

`branding/about.json` holds the About dialog's links: `website`, `github` and `telegram`. Links left empty are hidden.
- `github` (`https://github.com/owner/repo`) also enables **auto-updates**. The app reads `https://github.com/owner/repo/releases/latest/download/latest.json`, which CI attaches to every release, so only published releases count (not drafts or pre-releases). Without `github`, the updater, the update banner and the About button are all off. See [Auto-updates](#auto-updates).
- The version comes from `tauri.conf.json` / `Cargo.toml`. A version with `-` (e.g. `1.1.0-beta.1`) shows the **Beta** badge, otherwise **Stable**.
- Set `PICO_BUILD` at build time to show a build number, "Version 1.0.3 (41)". CI sets it to the run number.

## Preset: default settings and subscriptions

You can bake default settings and subscriptions into a build:

1. Copy `branding/defaults.example.json` to `branding/defaults.json` and edit it. This file is gitignored because subscription URLs usually contain a personal token.
2. Build as usual: `task build`. To use another file: `task build PRESET=path/to/file.json`, or set the `PICO_PRESET` env var.
3. In CI, put the file's contents into the repository secret `PICO_PRESET_JSON`.

```json
{
  "settings": { "userAgent": "pico/0.1.0", "sendHwid": true, "mixedPort": 10808 },
  "subscriptions": [{ "url": "https://provider.example/sub/TOKEN", "name": "Main", "userAgent": null, "updateIntervalH": 12 }]
}
```

How presets behave:
- **`settings`**: any subset of the settings keys. These are the keys of `Settings` in `src-tauri/src/model.rs`, in camelCase. Values in the preset replace the built-in defaults. They apply to fresh installs, and also fill any setting a user has cleared, such as an empty User-Agent. Unknown keys or wrong value types fail the build, because `task build` runs the preset check first. `hwid` can't be preset, since it must be unique per install.
- **`subscriptions`**: added on **first launch only**, when the app has no saved data yet. They load in the background and are retried every 10 minutes while offline. If a user deletes one, it stays deleted.
- **Security:** the preset is compiled into the binary as plain text. Anyone who has the installer can extract the subscription URL. If you publish builds, for example from a public repository's CI, don't preset personal subscription URLs.

## Auto-updates

Updates are signed with your own key, and the app only installs files that the matching public key verifies. A rebranded app (or a fork) needs its own key and repo:

1. `task updater:key` creates `~/.tauri/<app>.key` and writes its public key to `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`. Commit that change.
2. Add repository secrets `TAURI_SIGNING_PRIVATE_KEY` (the key file's contents) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (empty unless you set one when generating).
3. Set `github` in `branding/about.json` to the repo the releases are published in.

**Back up the private key.** If it is lost, installed copies can never update again: users have to download a new build by hand.
