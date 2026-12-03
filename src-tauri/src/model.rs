use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One proxy endpoint. `outbound` is a ready-to-use xray outbound object
/// (without `tag`), so the config generator never has to re-interpret links.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    /// Stable id: sha256 of the source (link or JSON), truncated.
    pub id: String,
    pub name: String,
    pub address: String,
    pub port: u16,
    pub protocol: String,
    pub network: String,
    pub security: String,
    pub outbound: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TrafficInfo {
    pub upload: u64,
    pub download: u64,
    pub total: u64,
    /// Unix seconds, 0 = never expires.
    pub expire: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: String,
    pub name: String,
    pub url: String,
    /// Unix seconds of the last *successful* refresh.
    pub updated_at: u64,
    pub last_error: Option<String>,
    pub traffic: Option<TrafficInfo>,
    /// Hours, from `profile-update-interval` header or user setting.
    pub update_interval_h: u32,
    /// Overrides `Settings::user_agent` for this subscription.
    #[serde(default)]
    pub user_agent: Option<String>,
    pub servers: Vec<Server>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    #[default]
    System,
    Tun,
    /// Only open local SOCKS/HTTP port, don't touch OS settings.
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default = "Settings::base")]
pub struct Settings {
    pub mixed_port: u16,
    pub allow_lan: bool,
    pub mode: ProxyMode,
    pub user_agent: String,
    /// Send device identification headers (x-hwid etc.) with subscription
    /// requests. Some panels (e.g. Remnawave) use it for device limits.
    pub send_hwid: bool,
    /// Stable per-install id; generated on first start.
    pub hwid: String,
    /// Route private/LAN ranges and these domains direct.
    pub bypass_lan: bool,
    pub direct_domains: Vec<String>,
    /// A subscription update removed the server we're connected to (new key,
    /// SNI, ...): switch to its replacement at once instead of waiting for a
    /// manual reconnect.
    pub reconnect_on_update: bool,
    pub dns_servers: Vec<String>,
    pub log_level: String,
    /// UI language: "auto" (follow the OS) or a locale code ("en", "ru").
    pub language: String,
    /// Check for app updates in the background (startup + every 6 h).
    pub check_updates: bool,
}

/// Defaults = built-in values overlaid with the build-time preset.
impl Default for Settings {
    fn default() -> Self {
        crate::preset::apply_settings(Self::base(), &crate::preset::get().settings)
            .unwrap_or_else(|_| Self::base())
    }
}

impl Settings {
    /// Built-in defaults, without the preset.
    pub fn base() -> Self {
        Self {
            mixed_port: 10808,
            allow_lan: false,
            mode: ProxyMode::System,
            user_agent: format!("{}/{}", env!("APP_SLUG"), env!("CARGO_PKG_VERSION")),
            send_hwid: false,
            hwid: String::new(),
            bypass_lan: true,
            direct_domains: vec![],
            reconnect_on_update: true,
            dns_servers: vec!["https://1.1.1.1/dns-query".into(), "8.8.8.8".into()],
            log_level: "warning".into(),
            language: "auto".into(),
            check_updates: true,
        }
    }
}

/// Everything persisted to disk, written atomically as one JSON file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppState {
    pub subscriptions: Vec<Subscription>,
    pub settings: Settings,
    pub selected_server: Option<String>,
    /// System proxy as it was before we enabled ours. Present while our
    /// proxy is active; if found on startup the previous run died without
    /// cleaning up and we restore it.
    pub saved_proxy: Option<SavedProxy>,
    /// Set just before an update installs while connected: the new version
    /// reconnects on startup and clears it.
    pub resume_after_update: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedProxy {
    pub enable: bool,
    pub host: String,
    pub port: u16,
    pub bypass: String,
    /// Port our proxy was set to (0 in state files written before this field).
    #[serde(default)]
    pub our_port: u16,
}

impl SavedProxy {
    /// The port we pointed the OS at; `fallback` for legacy state without it.
    pub fn port_or(&self, fallback: u16) -> u16 {
        if self.our_port != 0 {
            self.our_port
        } else {
            fallback
        }
    }
}

impl AppState {
    pub fn find_server(&self, id: &str) -> Option<&Server> {
        self.subscriptions
            .iter()
            .flat_map(|s| s.servers.iter())
            .find(|s| s.id == id)
    }
}
