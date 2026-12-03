//! In-app updates: minisign-signed GitHub release artifacts + `latest.json`
//! (written by `scripts/updater-manifest.mjs` in CI), via tauri-plugin-updater.
//!
//! Order matters for the app's invariants: the update is downloaded and its
//! signature verified while the connection keeps running; only then is the
//! proxy restored and xray stopped, the update installed and the app restarted.
//! `AppState.resume_after_update` makes the new version reconnect on startup.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::Ctx;
use crate::core::CoreStatus;

/// The repository (`github`) is the single source of the update endpoint.
const ABOUT_JSON: &str = include_str!("../../branding/about.json");

const FIRST_CHECK: Duration = Duration::from_secs(30);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAvailable {
    pub version: String,
    pub notes: Option<String>,
    /// RFC 3339 publish date from the manifest, if any.
    pub date: Option<String>,
    /// False where the app can't replace itself (Linux .deb/.rpm, dev builds):
    /// the UI offers `url` (the release page) instead.
    pub can_install: bool,
    pub url: String,
}

#[derive(Serialize, Clone)]
struct Progress {
    downloaded: u64,
    total: Option<u64>,
}

/// The update found by the last check, and whether one is being installed.
#[derive(Default)]
pub struct Pending {
    update: std::sync::Mutex<Option<Update>>,
    installing: AtomicBool,
}

fn repo_of(about_json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(about_json).ok()?;
    crate::about::github_repo(v.get("github")?.as_str()?)
}

/// `latest.json` of the newest published release; `None` disables updates.
/// `PICO_UPDATER_ENDPOINT` overrides it (local testing); the signature check
/// against the bundled public key still applies.
pub fn endpoint() -> Option<String> {
    if let Ok(e) = std::env::var("PICO_UPDATER_ENDPOINT")
        && !e.trim().is_empty()
    {
        return Some(e.trim().to_string());
    }
    endpoint_for(ABOUT_JSON)
}

fn endpoint_for(about_json: &str) -> Option<String> {
    repo_of(about_json)
        .map(|r| format!("https://github.com/{r}/releases/latest/download/latest.json"))
}

fn release_page(about_json: &str, version: &str) -> String {
    match repo_of(about_json) {
        Some(r) => format!("https://github.com/{r}/releases/tag/v{version}"),
        None => String::new(),
    }
}

/// Whether this build can replace itself: not a dev build, and on Linux only
/// the AppImage (a package manager owns .deb/.rpm files).
fn can_install() -> bool {
    can_install_for(
        cfg!(debug_assertions),
        cfg!(target_os = "linux"),
        tauri::utils::platform::bundle_type(),
    )
}

fn can_install_for(
    debug: bool,
    linux: bool,
    bundle: Option<tauri::utils::config::BundleType>,
) -> bool {
    use tauri::utils::config::BundleType;
    !debug && (!linux || matches!(bundle, Some(BundleType::AppImage)))
}

fn info_of(u: &Update) -> UpdateAvailable {
    UpdateAvailable {
        version: u.version.clone(),
        notes: u.body.clone().filter(|b| !b.trim().is_empty()),
        date: u
            .raw_json
            .get("pub_date")
            .and_then(|d| d.as_str())
            .map(str::to_string),
        can_install: can_install(),
        url: release_page(ABOUT_JSON, &u.version),
    }
}

/// Asks the endpoint for a newer version. Emits `update-available` with the
/// result (or `null`) and shows/hides the tray item.
pub async fn check(app: &AppHandle) -> Result<Option<UpdateAvailable>, String> {
    let Some(ep) = endpoint() else {
        return Err("updates are not configured for this build".into());
    };
    let url = ep
        .parse()
        .map_err(|e| format!("bad update endpoint: {e}"))?;
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let found = app
        .updater_builder()
        // Windows exits the process right after starting the installer.
        // `install` has already disconnected; this is the safety net.
        .on_before_exit(move || crate::emergency_cleanup(&data))
        .endpoints(vec![url])
        .map_err(|e| e.to_string())?
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?;
    let info = found.as_ref().map(info_of);
    *app.state::<Pending>().update.lock().unwrap() = found;
    crate::set_tray_update(app, info.as_ref().map(|i| i.version.as_str()));
    let _ = app.emit("update-available", info.clone());
    Ok(info)
}

/// Downloads, verifies and installs the pending update, then restarts.
/// Only returns on failure; the connection is restored in that case.
pub async fn install(app: AppHandle, ctx: Arc<Ctx>) -> Result<(), String> {
    let pending = app.state::<Pending>();
    let update = pending
        .update
        .lock()
        .unwrap()
        .clone()
        .ok_or("no update available; check again")?;
    if !can_install() {
        return Err("this build can't update itself; download the new version".into());
    }
    if pending.installing.swap(true, Ordering::SeqCst) {
        return Err("an update is already being installed".into());
    }
    let res = install_inner(&app, &ctx, update).await;
    pending.installing.store(false, Ordering::SeqCst);
    res
}

async fn install_inner(app: &AppHandle, ctx: &Arc<Ctx>, update: Update) -> Result<(), String> {
    // 1. Download + verify while still connected: no downtime if this fails.
    let (mut got, mut last) = (0u64, 0u64);
    let bytes = update
        .download(
            |n, total| {
                got += n as u64;
                // ~every 256 KiB is plenty for a progress bar.
                if got - last >= 256 * 1024 || total == Some(got) {
                    last = got;
                    let _ = app.emit(
                        "update-progress",
                        Progress {
                            downloaded: got,
                            total,
                        },
                    );
                }
            },
            || {},
        )
        .await
        .map_err(|e| format!("download failed: {e}"))?;

    // 2. Remember the connection, then release the proxy and stop xray.
    let was_connected = ctx.core.status() != CoreStatus::Stopped;
    set_resume(ctx, was_connected).await;
    crate::disconnect_inner(app, ctx).await;

    // 3. Install. Windows runs the installer and exits the process here
    //    (after `on_before_exit`); the installer restarts the app.
    let res = tauri::async_runtime::spawn_blocking(move || update.install(bytes))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r.map_err(|e| e.to_string()));
    match res {
        // macOS / Linux: the bundle was replaced; start the new version.
        Ok(()) => app.restart(),
        Err(e) => {
            set_resume(ctx, false).await;
            if was_connected && let Err(ce) = crate::connect_inner(app, ctx).await {
                let _ = app.emit("error", ce);
            }
            Err(format!("install failed: {e}"))
        }
    }
}

async fn set_resume(ctx: &Ctx, on: bool) {
    let mut st = ctx.state.lock().await;
    if st.resume_after_update != on {
        st.resume_after_update = on;
        ctx.persist(&st);
    }
}

/// Periodic check (when `checkUpdates` is on); failures are only logged.
pub async fn check_loop(app: AppHandle, ctx: Arc<Ctx>) {
    if endpoint().is_none() {
        return;
    }
    tokio::time::sleep(FIRST_CHECK).await;
    loop {
        if ctx.state.lock().await.settings.check_updates
            && let Err(e) = check(&app).await
        {
            log::warn!("update check: {e}");
        }
        tokio::time::sleep(CHECK_EVERY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::utils::config::BundleType;

    #[test]
    fn endpoint_from_about_json() {
        let a = r#"{"github": "https://github.com/s-goga/pico"}"#;
        assert_eq!(
            endpoint_for(a).as_deref(),
            Some("https://github.com/s-goga/pico/releases/latest/download/latest.json")
        );
        assert_eq!(
            release_page(a, "1.2.3"),
            "https://github.com/s-goga/pico/releases/tag/v1.2.3"
        );
        assert_eq!(endpoint_for(r#"{"github": ""}"#), None);
        assert_eq!(endpoint_for(r#"{}"#), None);
        assert_eq!(endpoint_for("not json"), None);
        // The bundled about.json must yield a valid endpoint.
        assert!(endpoint_for(ABOUT_JSON).is_some());
    }

    #[test]
    fn install_support() {
        assert!(can_install_for(false, false, None));
        assert!(can_install_for(false, true, Some(BundleType::AppImage)));
        assert!(!can_install_for(false, true, Some(BundleType::Deb)));
        assert!(!can_install_for(false, true, Some(BundleType::Rpm)));
        assert!(!can_install_for(false, true, None));
        assert!(!can_install_for(true, false, None));
    }
}
