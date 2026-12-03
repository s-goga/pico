mod about;
mod access_log;
mod config_gen;
mod core;
mod i18n;
mod model;
mod preset;
mod storage;
mod subscription;
mod sysproxy;
mod tray_glyph;
mod updater;

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tokio::sync::Mutex;

use crate::core::{Core, CoreStatus};
use crate::model::{AppState, ProxyMode, Settings, Subscription};
use crate::storage::Storage;
use crate::subscription::FetchOpts;

pub struct Ctx {
    state: Mutex<AppState>,
    storage: Storage,
    core: Core,
    http: reqwest::Client,
    /// Serializes connect/disconnect so they never interleave.
    conn: Mutex<()>,
    /// xray metrics port of the running core (traffic counters).
    metrics_port: std::sync::Mutex<Option<u16>>,
    /// Never proxied: talks only to the local metrics endpoint.
    local_http: reqwest::Client,
    /// Server the running core was started with. Can differ from
    /// `selected_server` (a subscription update replaced it while
    /// `reconnect_on_update` is off), so the UI shows this one as connected.
    active: std::sync::Mutex<Option<String>>,
}

type Res<T> = Result<T, String>;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Ctx {
    fn active(&self) -> Option<String> {
        self.active.lock().unwrap().clone()
    }

    fn set_active(&self, app: &AppHandle, id: Option<String>) {
        let mut a = self.active.lock().unwrap();
        if *a != id {
            *a = id.clone();
            let _ = app.emit("active-server", id);
        }
    }

    fn persist(&self, st: &AppState) {
        if let Err(e) = self.storage.save(st) {
            log::error!("saving state failed: {e}");
        }
    }
}

// ---------- state / settings ----------

#[tauri::command]
async fn get_state(ctx: State<'_, Arc<Ctx>>) -> Res<AppState> {
    Ok(ctx.state.lock().await.clone())
}

#[tauri::command]
async fn update_settings(
    app: AppHandle,
    ctx: State<'_, Arc<Ctx>>,
    settings: Settings,
) -> Res<AppState> {
    let mut st = ctx.state.lock().await;
    let mut settings = settings;
    if settings.hwid.trim().is_empty() {
        settings.hwid = st.settings.hwid.clone();
    }
    if settings.user_agent.trim().is_empty() {
        settings.user_agent = Settings::default().user_agent;
    }
    let relabel = st.settings.language != settings.language;
    st.settings = settings;
    ctx.persist(&st);
    if relabel {
        i18n::set(&st.settings.language);
        update_tray(&app, !matches!(ctx.core.status(), CoreStatus::Stopped));
    }
    Ok(st.clone())
}

#[tauri::command]
async fn regenerate_hwid(ctx: State<'_, Arc<Ctx>>) -> Res<String> {
    let mut st = ctx.state.lock().await;
    st.settings.hwid = uuid::Uuid::new_v4().to_string();
    ctx.persist(&st);
    Ok(st.settings.hwid.clone())
}

// ---------- subscriptions ----------

fn opts_for(st: &AppState, sub_ua: Option<&str>) -> FetchOpts {
    FetchOpts {
        user_agent: sub_ua
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&st.settings.user_agent)
            .to_string(),
        hwid: st.settings.send_hwid.then(|| st.settings.hwid.clone()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RefreshReport {
    subscription: Subscription,
    skipped: Vec<String>,
}

#[tauri::command]
async fn add_subscription(
    ctx: State<'_, Arc<Ctx>>,
    url: String,
    name: Option<String>,
    user_agent: Option<String>,
) -> Res<RefreshReport> {
    let url = url.trim().to_string();
    let parsed = url::Url::parse(&url).map_err(|e| format!("invalid URL: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("subscription URL must be http(s)".into());
    }
    let opts = {
        let st = ctx.state.lock().await;
        if st.subscriptions.iter().any(|s| s.url == url) {
            return Err("this subscription is already added".into());
        }
        opts_for(&st, user_agent.as_deref())
    };
    // Fetch first: a subscription that can't be loaded is not added.
    let f = subscription::fetch(&ctx.http, &url, &opts)
        .await
        .map_err(|e| e.to_string())?;
    let sub = Subscription {
        id: uuid::Uuid::new_v4().to_string(),
        name: name
            .filter(|n| !n.trim().is_empty())
            .or(f.title)
            .unwrap_or_else(|| parsed.host_str().unwrap_or("Subscription").to_string()),
        url,
        updated_at: now(),
        last_error: None,
        traffic: f.traffic,
        update_interval_h: f.update_interval_h.unwrap_or(12).max(1),
        user_agent: user_agent.filter(|s| !s.trim().is_empty()),
        servers: f.decoded.servers,
    };
    let mut st = ctx.state.lock().await;
    st.subscriptions.push(sub.clone());
    if st.selected_server.is_none() {
        st.selected_server = sub.servers.first().map(|s| s.id.clone());
    }
    ctx.persist(&st);
    Ok(RefreshReport {
        subscription: sub,
        skipped: f.decoded.skipped,
    })
}

#[tauri::command]
async fn update_subscription(
    ctx: State<'_, Arc<Ctx>>,
    id: String,
    name: String,
    user_agent: Option<String>,
    update_interval_h: u32,
) -> Res<()> {
    let mut st = ctx.state.lock().await;
    let sub = st
        .subscriptions
        .iter_mut()
        .find(|s| s.id == id)
        .ok_or("not found")?;
    if !name.trim().is_empty() {
        sub.name = name.trim().into();
    }
    sub.user_agent = user_agent.filter(|s| !s.trim().is_empty());
    sub.update_interval_h = update_interval_h.max(1);
    ctx.persist(&st);
    Ok(())
}

/// Refreshes one subscription. On failure the last good server list is kept.
/// If the update removed the selected server, a replacement is selected, and
/// with `reconnect_on_update` a running connection follows it.
async fn refresh_one(app: &AppHandle, ctx: &Ctx, id: &str) -> Res<RefreshReport> {
    let (url, opts) = {
        let st = ctx.state.lock().await;
        let sub = st
            .subscriptions
            .iter()
            .find(|s| s.id == id)
            .ok_or("not found")?;
        (sub.url.clone(), opts_for(&st, sub.user_agent.as_deref()))
    };
    let result = subscription::fetch(&ctx.http, &url, &opts).await;
    let report = {
        let mut guard = ctx.state.lock().await;
        let st: &mut AppState = &mut guard;
        let sub = st
            .subscriptions
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or("removed meanwhile")?;
        let f = match result {
            Ok(f) => f,
            Err(e) => {
                sub.last_error = Some(e.to_string());
                ctx.persist(st);
                return Err(e.to_string());
            }
        };
        let selected_name = st
            .selected_server
            .as_ref()
            .and_then(|sel| sub.servers.iter().find(|s| &s.id == sel))
            .map(|s| s.name.clone());
        sub.servers = f.decoded.servers;
        sub.traffic = f.traffic.or(sub.traffic.take());
        if let Some(h) = f.update_interval_h {
            sub.update_interval_h = h.max(1);
        }
        sub.updated_at = now();
        sub.last_error = None;
        let report = RefreshReport {
            subscription: sub.clone(),
            skipped: f.decoded.skipped,
        };
        let gone = st
            .selected_server
            .as_ref()
            .is_none_or(|sel| st.find_server(sel).is_none());
        if gone {
            st.selected_server =
                replacement(selected_name.as_deref(), &report.subscription.servers);
        }
        ctx.persist(st);
        report
    };
    follow_active(app, ctx).await;
    Ok(report)
}

/// Successor of a server that vanished from its subscription: the one with
/// the same name (providers rotate keys/SNI but keep names), else the first.
fn replacement(old_name: Option<&str>, servers: &[model::Server]) -> Option<String> {
    old_name
        .and_then(|n| servers.iter().find(|s| s.name == n))
        .or(servers.first())
        .map(|s| s.id.clone())
}

/// The running core's server no longer exists: move the connection to the
/// selected server if the user wants that. Otherwise the old config keeps
/// working until they reconnect (the UI offers it).
async fn follow_active(app: &AppHandle, ctx: &Ctx) {
    let Some(active) = ctx.active() else {
        return;
    };
    let switch = {
        let st = ctx.state.lock().await;
        st.settings.reconnect_on_update
            && st.find_server(&active).is_none()
            && st.selected_server.is_some()
    };
    if switch {
        log::info!("server {active} was removed by an update; reconnecting");
        if let Err(e) = connect_inner(app, ctx).await {
            log::error!("reconnect after update: {e}");
            let _ = app.emit("error", e);
        }
    }
}

#[tauri::command]
async fn refresh_subscription(
    app: AppHandle,
    ctx: State<'_, Arc<Ctx>>,
    id: String,
) -> Res<RefreshReport> {
    refresh_one(&app, &ctx, &id).await
}

#[tauri::command]
async fn remove_subscription(ctx: State<'_, Arc<Ctx>>, id: String) -> Res<()> {
    let mut st = ctx.state.lock().await;
    st.subscriptions.retain(|s| s.id != id);
    if let Some(sel) = st.selected_server.clone()
        && st.find_server(&sel).is_none()
    {
        st.selected_server = None;
    }
    ctx.persist(&st);
    Ok(())
}

// ---------- connection ----------

#[tauri::command]
async fn select_server(app: AppHandle, ctx: State<'_, Arc<Ctx>>, id: String) -> Res<()> {
    let prev = {
        let mut st = ctx.state.lock().await;
        st.find_server(&id).ok_or("server not found")?;
        let prev = st.selected_server.replace(id.clone());
        ctx.persist(&st);
        prev
    };
    // Hot-switch if connected.
    if !matches!(ctx.core.status(), CoreStatus::Stopped)
        && let Err(e) = connect_inner(&app, &ctx).await
    {
        // Rejected config: the old core still runs the old server, so keep
        // showing that one as selected. (If the core stopped, keep the new
        // choice: there is nothing else running and the user may retry.)
        if ctx.active().is_some_and(|a| a != id) {
            let mut st = ctx.state.lock().await;
            if st.selected_server.as_deref() == Some(id.as_str()) {
                st.selected_server = prev;
                ctx.persist(&st);
            }
        }
        return Err(e);
    }
    Ok(())
}

#[tauri::command]
async fn connect(app: AppHandle, ctx: State<'_, Arc<Ctx>>) -> Res<()> {
    connect_inner(&app, &ctx).await
}

async fn connect_inner(app: &AppHandle, ctx: &Ctx) -> Res<()> {
    let _g = ctx.conn.lock().await;
    let metrics_port = free_port().map_err(|e| format!("no free local port: {e}"))?;
    let rt = config_gen::Runtime {
        access_log: ctx.core.access_log_path(),
        metrics_port,
    };
    let (id, cfg, settings) = {
        let st = ctx.state.lock().await;
        let id = st.selected_server.clone().ok_or("no server selected")?;
        let server = st
            .find_server(&id)
            .ok_or("selected server no longer exists")?;
        let cfg = config_gen::generate(server, &st.settings, &rt);
        (id, cfg, st.settings.clone())
    };
    if settings.mode == ProxyMode::Tun {
        return Err("TUN mode is not implemented yet; use System proxy".into());
    }
    if let Err(e) = ctx.core.start(&cfg, settings.mixed_port).await {
        // A rejected config leaves the old core running (keep its proxy);
        // any later failure has stopped it: don't leave the OS on a dead port.
        if ctx.core.status() == CoreStatus::Stopped {
            ctx.set_active(app, None);
            restore_proxy(ctx).await;
            update_tray(app, false);
        }
        return Err(e);
    }
    *ctx.metrics_port.lock().unwrap() = Some(metrics_port);
    ctx.set_active(app, Some(id));

    if settings.mode == ProxyMode::System {
        let port = settings.mixed_port;
        let saved = ctx.state.lock().await.saved_proxy.clone();
        let res = match proxy_action(saved.as_ref(), port) {
            ProxyAction::Keep => Ok(Ok(None)),
            ProxyAction::Enable => {
                tokio::task::spawn_blocking(move || sysproxy::enable(port).map(Some)).await
            }
            ProxyAction::Repoint => {
                tokio::task::spawn_blocking(move || {
                    sysproxy::point_to(port).map(|()| {
                        let mut s = saved.expect("repoint implies a saved proxy");
                        s.our_port = port;
                        Some(s)
                    })
                })
                .await
            }
        }
        .map_err(|e| e.to_string())?;
        match res {
            Ok(Some(saved)) => {
                let mut st = ctx.state.lock().await;
                st.saved_proxy = Some(saved);
                ctx.persist(&st);
            }
            Ok(None) => {}
            Err(e) => {
                ctx.core.stop().await;
                ctx.set_active(app, None);
                restore_proxy(ctx).await;
                update_tray(app, false);
                return Err(e);
            }
        }
    } else {
        restore_proxy(ctx).await;
    }
    update_tray(app, true);
    Ok(())
}

#[tauri::command]
async fn disconnect(app: AppHandle, ctx: State<'_, Arc<Ctx>>) -> Res<()> {
    disconnect_inner(&app, &ctx).await;
    Ok(())
}

async fn disconnect_inner(app: &AppHandle, ctx: &Ctx) {
    let _g = ctx.conn.lock().await;
    restore_proxy(ctx).await;
    ctx.core.stop().await;
    ctx.set_active(app, None);
    update_tray(app, false);
}

#[derive(Debug, PartialEq)]
enum ProxyAction {
    /// Not ours yet: save the user's proxy, then set ours.
    Enable,
    /// Ours, but on another port (port changed while connected).
    Repoint,
    Keep,
}

fn proxy_action(saved: Option<&model::SavedProxy>, port: u16) -> ProxyAction {
    match saved {
        None => ProxyAction::Enable,
        // Legacy state (our_port = 0): we can't know, so re-assert.
        Some(s) if s.our_port == port => ProxyAction::Keep,
        Some(_) => ProxyAction::Repoint,
    }
}

async fn restore_proxy(ctx: &Ctx) {
    let (saved, port) = {
        let st = ctx.state.lock().await;
        let Some(saved) = st.saved_proxy.clone() else {
            return;
        };
        let port = saved.port_or(st.settings.mixed_port);
        (saved, port)
    };
    match tokio::task::spawn_blocking(move || sysproxy::restore(&saved, port)).await {
        Ok(Ok(())) => {
            let mut st = ctx.state.lock().await;
            st.saved_proxy = None;
            ctx.persist(&st);
        }
        Ok(Err(e)) => log::error!("{e}"),
        Err(e) => log::error!("restore task: {e}"),
    }
}

#[tauri::command]
fn core_status(ctx: State<'_, Arc<Ctx>>) -> CoreStatus {
    ctx.core.status()
}

/// Id of the server the running core uses; None when disconnected.
#[tauri::command]
fn active_server(ctx: State<'_, Arc<Ctx>>) -> Option<String> {
    ctx.active()
}

#[tauri::command]
async fn core_version(ctx: State<'_, Arc<Ctx>>) -> Res<String> {
    ctx.core.version().await
}

#[tauri::command]
async fn about_info(app: AppHandle, ctx: State<'_, Arc<Ctx>>) -> Res<about::AboutInfo> {
    let core = ctx.core.version().await.unwrap_or_default();
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(about::AboutInfo {
        // The same version the updater compares against (tauri.conf.json).
        version: app.package_info().version.to_string(),
        build: option_env!("PICO_BUILD").filter(|b| !b.is_empty()),
        core: about::core_label(&core),
        platform: about::platform(),
        data_dir: about::tilde(&data, app.path().home_dir().ok().as_deref()),
    })
}

#[tauri::command]
async fn update_check(app: AppHandle) -> Res<Option<updater::UpdateAvailable>> {
    updater::check(&app).await
}

/// Downloads and installs the pending update, then restarts the app.
#[tauri::command]
async fn update_install(app: AppHandle, ctx: State<'_, Arc<Ctx>>) -> Res<()> {
    updater::install(app, ctx.inner().clone()).await
}

/// Opens an http(s) link in the default browser.
#[tauri::command]
fn open_url(url: String) -> Res<()> {
    let ok = url::Url::parse(&url).is_ok_and(|u| matches!(u.scheme(), "https" | "http"));
    if !ok {
        return Err("only http(s) links can be opened".into());
    }
    about::open(&url).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_data_dir(app: AppHandle) -> Res<()> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    about::open(&dir.to_string_lossy()).map_err(|e| e.to_string())
}

#[tauri::command]
async fn read_log(ctx: State<'_, Arc<Ctx>>, lines: Option<usize>) -> Res<String> {
    let s = core::read_tail(&ctx.core.log_path(), 128 * 1024).await;
    Ok(core::tail(&s, lines.unwrap_or(300)))
}

fn free_port() -> std::io::Result<u16> {
    Ok(std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Traffic {
    /// Cumulative bytes since the core started, all outbounds.
    up: u64,
    down: u64,
}

/// Traffic counters from xray's metrics endpoint; None when not connected.
#[tauri::command]
async fn traffic(ctx: State<'_, Arc<Ctx>>) -> Res<Option<Traffic>> {
    let Some(port) = *ctx.metrics_port.lock().unwrap() else {
        return Ok(None);
    };
    if matches!(ctx.core.status(), CoreStatus::Stopped) {
        return Ok(None);
    }
    let url = format!("http://127.0.0.1:{port}/debug/vars");
    let v: serde_json::Value = match ctx.local_http.get(url).send().await {
        Ok(r) => r.json().await.map_err(|e| e.to_string())?,
        Err(_) => return Ok(None), // restarting
    };
    let (mut up, mut down) = (0, 0);
    if let Some(obs) = v["stats"]["outbound"].as_object() {
        for o in obs.values() {
            up += o["uplink"].as_u64().unwrap_or(0);
            down += o["downlink"].as_u64().unwrap_or(0);
        }
    }
    Ok(Some(Traffic { up, down }))
}

/// Last `lines` access-log entries, parsed.
#[tauri::command]
async fn read_access_log(
    ctx: State<'_, Arc<Ctx>>,
    lines: Option<usize>,
) -> Res<Vec<access_log::Entry>> {
    let s = core::read_tail(&ctx.core.access_log_path(), 256 * 1024).await;
    let n = lines.unwrap_or(500);
    let all: Vec<&str> = s.lines().collect();
    Ok(all[all.len().saturating_sub(n)..]
        .iter()
        .filter_map(|l| access_log::parse(l))
        .collect())
}

// ---------- latency ----------

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Ping {
    id: String,
    ms: Option<u32>,
}

/// TCP connect latency to each server, 32 in parallel, 3 s timeout.
/// Results stream to the UI as `ping` events.
#[tauri::command]
async fn ping_servers(app: AppHandle, ctx: State<'_, Arc<Ctx>>, ids: Vec<String>) -> Res<()> {
    let targets: Vec<(String, String, u16)> = {
        let st = ctx.state.lock().await;
        ids.iter()
            .filter_map(|id| {
                st.find_server(id)
                    .map(|s| (s.id.clone(), s.address.clone(), s.port))
            })
            .collect()
    };
    let sem = Arc::new(tokio::sync::Semaphore::new(32));
    let mut set = tokio::task::JoinSet::new();
    for (id, host, port) in targets {
        let sem = sem.clone();
        let app = app.clone();
        set.spawn(async move {
            let _p = sem.acquire().await;
            let t = Instant::now();
            let ok = tokio::time::timeout(
                Duration::from_secs(3),
                tokio::net::TcpStream::connect((host.as_str(), port)),
            )
            .await
            .map(|r| r.is_ok())
            .unwrap_or(false);
            let ms = ok.then(|| t.elapsed().as_millis() as u32);
            let _ = app.emit("ping", Ping { id, ms });
        });
    }
    while set.join_next().await.is_some() {}
    Ok(())
}

// ---------- tray ----------

struct TrayItems {
    menu: Menu<tauri::Wry>,
    /// "Update to x.y.z…": in the menu only while an update is available.
    update: MenuItem<tauri::Wry>,
    update_version: std::sync::Mutex<Option<String>>,
    toggle: MenuItem<tauri::Wry>,
    show: MenuItem<tauri::Wry>,
    about: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

/// "About Piko" in the macOS app menu (replaces the native about panel).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
struct AppMenuAbout(MenuItem<tauri::Wry>);

fn about_label() -> String {
    format!("{} {}", i18n::tr("about"), env!("APP_NAME"))
}

fn show_about(app: &AppHandle) {
    show_main(app);
    let _ = app.emit("show-about", ());
}

#[cfg(target_os = "macos")]
fn build_app_menu(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::MenuItemKind;
    let menu = Menu::default(app)?;
    if let Some(MenuItemKind::Submenu(sub)) = menu.items()?.first() {
        sub.remove_at(0)?;
        let about = MenuItem::with_id(app, "app-about", about_label(), true, None::<&str>)?;
        sub.insert(&about, 0)?;
        app.manage(AppMenuAbout(about));
    }
    app.set_menu(menu)?;
    app.on_menu_event(|app, ev| {
        if ev.id() == "app-about" {
            show_about(app);
        }
    });
    Ok(())
}

fn tooltip(connected: bool) -> String {
    let state = i18n::tr(if connected {
        "connected"
    } else {
        "disconnected"
    });
    format!("{}: {state}", env!("APP_NAME"))
}

/// Sets tray labels for the connection state in the current language.
fn update_tray(app: &AppHandle, connected: bool) {
    if let Some(items) = app.try_state::<TrayItems>() {
        let _ = items
            .toggle
            .set_text(i18n::tr(if connected { "disconnect" } else { "connect" }));
        let _ = items.show.set_text(i18n::tr("open"));
        let _ = items.about.set_text(format!("{}…", i18n::tr("about")));
        let _ = items.quit.set_text(i18n::tr("quit"));
        if let Some(v) = items.update_version.lock().unwrap().as_deref() {
            let _ = items.update.set_text(update_label(v));
        }
    }
    if let Some(item) = app.try_state::<AppMenuAbout>() {
        let _ = item.0.set_text(about_label());
    }
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(tooltip(connected)));
    }
    let _ = app.emit("connection", connected);
}

/// Shows "Update to {version}…" at the top of the tray menu, or removes it.
fn set_tray_update(app: &AppHandle, version: Option<&str>) {
    let Some(items) = app.try_state::<TrayItems>() else {
        return;
    };
    let mut shown = items.update_version.lock().unwrap();
    match (version, shown.is_some()) {
        (Some(v), was) => {
            let _ = items.update.set_text(update_label(v));
            if !was {
                let _ = items.menu.insert(&items.update, 0);
            }
        }
        (None, true) => {
            let _ = items.menu.remove(&items.update);
        }
        (None, false) => {}
    }
    *shown = version.map(str::to_string);
}

fn update_label(version: &str) -> String {
    format!("{} {version}…", i18n::tr("updateTo"))
}

/// Scale factor of the display the taskbar is on (the primary one).
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn display_scale(app: &AppHandle) -> f64 {
    app.primary_monitor()
        .ok()
        .flatten()
        .map_or(1.0, |m| m.scale_factor())
}

/// Re-tints/re-sizes the Windows/Linux tray glyph (theme or DPI changed).
#[cfg_attr(target_os = "macos", allow(unused_variables))]
fn refresh_tray_icon(app: &AppHandle) {
    #[cfg(not(target_os = "macos"))]
    if let (Some(tray), Ok(img)) = (
        app.tray_by_id("main"),
        tray_glyph::image(display_scale(app)),
    ) {
        let _ = tray.set_icon(Some(img));
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(app, "toggle", i18n::tr("connect"), true, None::<&str>)?;
    let show = MenuItem::with_id(app, "show", i18n::tr("open"), true, None::<&str>)?;
    let about = MenuItem::with_id(
        app,
        "about",
        format!("{}…", i18n::tr("about")),
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", i18n::tr("quit"), true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &toggle,
            &show,
            &about,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let update = MenuItem::with_id(app, "update", "", true, None::<&str>)?;
    app.manage(TrayItems {
        menu: menu.clone(),
        update,
        update_version: Default::default(),
        toggle: toggle.clone(),
        show: show.clone(),
        about: about.clone(),
        quit: quit.clone(),
    });
    // macOS: monochrome template glyph (branding/tray.svg via `task icons`), tinted
    // by the system for light/dark menu bars. Elsewhere: the same glyph, sized
    // for the display and tinted for the taskbar by us (see tray_glyph.rs).
    #[cfg(target_os = "macos")]
    let builder = TrayIconBuilder::with_id("main").icon_templated(tauri::image::Image::from_bytes(
        include_bytes!("../icons/tray.png"),
    )?);
    #[cfg(not(target_os = "macos"))]
    let builder = TrayIconBuilder::with_id("main").icon(tray_glyph::image(display_scale(app))?);
    builder
        .tooltip(tooltip(false))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| {
            let app = app.clone();
            match ev.id.as_ref() {
                "show" => show_main(&app),
                "about" | "update" => show_about(&app),
                "toggle" => {
                    tauri::async_runtime::spawn(async move {
                        let ctx = app.state::<Arc<Ctx>>().inner().clone();
                        if matches!(ctx.core.status(), CoreStatus::Stopped) {
                            if let Err(e) = connect_inner(&app, &ctx).await {
                                let _ = app.emit("error", e);
                                show_main(&app);
                            }
                        } else {
                            disconnect_inner(&app, &ctx).await;
                        }
                    });
                }
                "quit" => {
                    tauri::async_runtime::spawn(async move {
                        let ctx = app.state::<Arc<Ctx>>().inner().clone();
                        disconnect_inner(&app, &ctx).await;
                        app.exit(0);
                    });
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                ..
            } = ev
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

// ---------- background ----------

/// Refreshes subscriptions whose update interval has elapsed.
async fn auto_refresh(app: AppHandle, ctx: Arc<Ctx>) {
    loop {
        let due: Vec<String> = {
            let st = ctx.state.lock().await;
            st.subscriptions
                .iter()
                .filter(|s| now().saturating_sub(s.updated_at) >= s.update_interval_h as u64 * 3600)
                .map(|s| s.id.clone())
                .collect()
        };
        let any = !due.is_empty();
        for id in due {
            if let Err(e) = refresh_one(&app, &ctx, &id).await {
                log::warn!("auto refresh {id}: {e}");
            }
        }
        if any {
            let _ = app.emit("state-changed", ());
        }
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
}

/// Synchronous last-resort cleanup from the on-disk state, for exits that
/// skip the normal path (panic hook; Windows updater exiting the process).
fn emergency_cleanup(data: &std::path::Path) {
    let (st, _) = Storage::new(data).load();
    if let Some(saved) = st.saved_proxy {
        let _ = sysproxy::restore(&saved, saved.port_or(st.settings.mixed_port));
    }
    core::kill_stale(&data.join("core"));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_main(app)
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let handle = app.handle().clone();
            let data = app.path().app_data_dir()?;
            let storage = Storage::new(&data);
            let (mut st, first_run) = storage.load();
            if first_run {
                log::info!(
                    "first run: {} preset subscription(s)",
                    st.subscriptions.len()
                );
            }

            // Previous run died while our system proxy was on: put it back.
            if let Some(saved) = st.saved_proxy.take() {
                log::warn!("restoring system proxy left by a previous run");
                if let Err(e) = sysproxy::restore(&saved, saved.port_or(st.settings.mixed_port)) {
                    log::error!("{e}");
                    st.saved_proxy = Some(saved);
                }
            }
            // An update installed while connected: reconnect once we're up.
            let resume = std::mem::take(&mut st.resume_after_update);
            let _ = storage.save(&st);

            // A previous run that died (panic=abort, SIGKILL) left xray running.
            core::kill_stale(&data.join("core"));

            let xray = core::bundled_xray().ok_or("xray binary not found next to the app")?;
            let assets = app.path().resource_dir()?.join("resources");
            let emitter = handle.clone();
            let core = Core::new(xray, assets, data.join("core"), move |s| {
                let _ = emitter.emit("core-status", s);
            });

            i18n::set(&st.settings.language);
            let ctx = Arc::new(Ctx {
                state: Mutex::new(st),
                storage,
                core,
                http: subscription::http_client()?,
                conn: Mutex::new(()),
                metrics_port: std::sync::Mutex::new(None),
                local_http: reqwest::Client::builder()
                    .no_proxy()
                    .timeout(Duration::from_secs(2))
                    .build()?,
                active: std::sync::Mutex::new(None),
            });
            app.manage(ctx.clone());

            // Last-resort cleanup: panic=abort still runs the hook, but not
            // kill_on_drop, so the xray child would outlive us.
            let panic_data = data.clone();
            let prev_hook = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                emergency_cleanup(&panic_data);
                prev_hook(info);
            }));

            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_title(env!("APP_NAME"));
            }
            build_tray(&handle)?;
            #[cfg(target_os = "macos")]
            build_app_menu(&handle)?;
            app.manage(updater::Pending::default());
            tauri::async_runtime::spawn(auto_refresh(handle.clone(), ctx.clone()));
            tauri::async_runtime::spawn(updater::check_loop(handle.clone(), ctx.clone()));
            if resume {
                let app = handle.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = connect_inner(&app, &ctx).await {
                        let _ = app.emit("error", e);
                    }
                });
            }
            Ok(())
        })
        .on_window_event(|w, ev| match ev {
            // Closing the window keeps the app in the tray.
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = w.hide();
            }
            // Light/dark mode or display scaling changed: match the tray glyph.
            WindowEvent::ThemeChanged(_) | WindowEvent::ScaleFactorChanged { .. } => {
                refresh_tray_icon(w.app_handle())
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            update_settings,
            regenerate_hwid,
            add_subscription,
            update_subscription,
            refresh_subscription,
            remove_subscription,
            select_server,
            connect,
            disconnect,
            core_status,
            active_server,
            core_version,
            about_info,
            update_check,
            update_install,
            open_url,
            open_data_dir,
            read_log,
            read_access_log,
            traffic,
            ping_servers,
        ])
        .build(tauri::generate_context!())
        .expect("error while building app")
        .run(|app, ev| {
            if let tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit = ev {
                // Synchronous cleanup on any exit path (Cmd+Q, logout, ...).
                if let Some(ctx) = app.try_state::<Arc<Ctx>>() {
                    let ctx = ctx.inner().clone();
                    tauri::async_runtime::block_on(async {
                        restore_proxy(&ctx).await;
                        ctx.core.stop().await;
                    });
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SavedProxy;

    fn saved(our_port: u16) -> SavedProxy {
        SavedProxy {
            enable: false,
            host: String::new(),
            port: 0,
            bypass: String::new(),
            our_port,
        }
    }

    #[test]
    fn proxy_actions() {
        assert_eq!(proxy_action(None, 10808), ProxyAction::Enable);
        assert_eq!(proxy_action(Some(&saved(10808)), 10808), ProxyAction::Keep);
        assert_eq!(
            proxy_action(Some(&saved(10808)), 2080),
            ProxyAction::Repoint
        );
        assert_eq!(proxy_action(Some(&saved(0)), 2080), ProxyAction::Repoint);
    }

    fn server(id: &str, name: &str) -> model::Server {
        model::Server {
            id: id.into(),
            name: name.into(),
            address: "1.2.3.4".into(),
            port: 443,
            protocol: "vless".into(),
            network: "raw".into(),
            security: "reality".into(),
            outbound: serde_json::json!({}),
        }
    }

    #[test]
    fn replacement_prefers_same_name() {
        let list = [server("a", "🇩🇪 DE"), server("b", "🇵🇱 PL")];
        // Key rotated: same name, new id.
        assert_eq!(replacement(Some("🇵🇱 PL"), &list).as_deref(), Some("b"));
        // Renamed or dropped: first server.
        assert_eq!(replacement(Some("🇫🇮 FI"), &list).as_deref(), Some("a"));
        assert_eq!(replacement(None, &list).as_deref(), Some("a"));
        assert_eq!(replacement(Some("x"), &[]), None);
    }

    #[test]
    fn settings_without_reconnect_flag_default_on() {
        // state.json from before the setting existed.
        let s: Settings = serde_json::from_str(r#"{"mixedPort":2080}"#).unwrap();
        assert!(s.reconnect_on_update);
        assert_eq!(s.mixed_port, 2080);
    }

    #[test]
    fn saved_port_fallback() {
        assert_eq!(saved(2080).port_or(10808), 2080);
        assert_eq!(saved(0).port_or(10808), 10808, "legacy state");
        // Old state.json without the field still loads.
        let s: SavedProxy =
            serde_json::from_str(r#"{"enable":true,"host":"h","port":1,"bypass":""}"#).unwrap();
        assert_eq!(s.our_port, 0);
    }
}
