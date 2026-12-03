//! Subscription download and decoding.

mod links;
mod stream;

use std::time::Duration;

use base64::Engine;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::model::{Server, TrafficInfo};

pub use links::parse_link;

#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("invalid: {0}")]
    Invalid(String),
}

const LENIENT: GeneralPurposeConfig = GeneralPurposeConfig::new()
    .with_decode_padding_mode(DecodePaddingMode::Indifferent)
    .with_decode_allow_trailing_bits(true);
const B64_STD: GeneralPurpose = GeneralPurpose::new(&alphabet::STANDARD, LENIENT);
const B64_URL: GeneralPurpose = GeneralPurpose::new(&alphabet::URL_SAFE, LENIENT);

/// Decodes standard or URL-safe base64, padded or not, ignoring whitespace.
pub(crate) fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.is_empty() {
        return None;
    }
    B64_STD
        .decode(&clean)
        .or_else(|_| B64_URL.decode(&clean))
        .ok()
}

pub(crate) fn server_id(source: &str) -> String {
    let h = Sha256::digest(source.as_bytes());
    h[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Result of decoding a subscription body.
#[derive(Debug, Default)]
pub struct Decoded {
    pub servers: Vec<Server>,
    /// Entries that were skipped, with reasons (for the UI / logs).
    pub skipped: Vec<String>,
}

/// Decodes any supported subscription body format.
pub fn parse_body(body: &str) -> Decoded {
    let body = body.trim_start_matches('\u{feff}').trim();
    if (body.starts_with('{') || body.starts_with('['))
        && let Ok(v) = serde_json::from_str::<Value>(body)
    {
        return parse_json_configs(&v);
    }
    let text = if body.contains("://") {
        body.to_string()
    } else {
        match b64_decode(body).and_then(|b| String::from_utf8(b).ok()) {
            Some(t) => t,
            None => {
                return Decoded {
                    servers: vec![],
                    skipped: vec!["body is neither links, base64 nor JSON".into()],
                };
            }
        }
    };

    let mut out = Decoded::default();
    for line in text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        match parse_link(line) {
            Ok(s) => {
                if !out.servers.iter().any(|x| x.id == s.id) {
                    out.servers.push(s);
                }
            }
            Err(e) => out.skipped.push(format!("{e}: {}", truncate(line, 48))),
        }
    }
    out
}

fn truncate(s: &str, n: usize) -> String {
    match s.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

const PROXY_PROTOCOLS: &[&str] = &["vless", "vmess", "trojan", "shadowsocks"];

/// Full xray JSON config(s): take the first proxy outbound of each config.
fn parse_json_configs(v: &Value) -> Decoded {
    let configs: Vec<&Value> = match v {
        Value::Array(a) => a.iter().collect(),
        other => vec![other],
    };
    let mut out = Decoded::default();
    for (i, cfg) in configs.into_iter().enumerate() {
        let Some(ob) = cfg
            .get("outbounds")
            .and_then(Value::as_array)
            .and_then(|obs| {
                obs.iter().find(|o| {
                    o.get("protocol")
                        .and_then(Value::as_str)
                        .is_some_and(|p| PROXY_PROTOCOLS.contains(&p))
                })
            })
        else {
            out.skipped.push(format!("config #{i}: no proxy outbound"));
            continue;
        };
        let mut ob = ob.clone();
        if let Some(o) = ob.as_object_mut() {
            o.remove("tag");
            // dialerProxy chains refer to outbounds we don't carry over.
            if let Some(ss) = o.get_mut("streamSettings").and_then(Value::as_object_mut)
                && let Some(so) = ss.get_mut("sockopt").and_then(Value::as_object_mut)
            {
                so.remove("dialerProxy");
            }
        }
        let protocol = ob["protocol"].as_str().unwrap_or_default().to_string();
        let settings = &ob["settings"];
        let first = settings["vnext"]
            .get(0)
            .or_else(|| settings["servers"].get(0))
            .unwrap_or(settings);
        let address = first["address"].as_str().unwrap_or_default().to_string();
        let port = first["port"].as_u64().unwrap_or(0) as u16;
        if address.is_empty() || port == 0 {
            out.skipped
                .push(format!("config #{i}: outbound without address/port"));
            continue;
        }
        let ss = &ob["streamSettings"];
        let network = ss["network"].as_str().unwrap_or("raw").to_string();
        let security = ss["security"].as_str().unwrap_or("none").to_string();
        let name = cfg["remarks"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| format!("{address}:{port}"));
        let id = server_id(&serde_json::to_string(&ob).unwrap_or_default());
        if out.servers.iter().any(|s| s.id == id) {
            continue;
        }
        out.servers.push(Server {
            id,
            name,
            address,
            port,
            protocol,
            network,
            security,
            outbound: ob,
        });
    }
    out
}

/// `subscription-userinfo: upload=1; download=2; total=3; expire=4`
pub fn parse_userinfo(h: &str) -> TrafficInfo {
    let mut t = TrafficInfo::default();
    for part in h.split(';') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        let v: u64 = v
            .trim()
            .parse::<f64>()
            .map(|f| f.max(0.0) as u64)
            .unwrap_or(0);
        match k.trim().to_ascii_lowercase().as_str() {
            "upload" => t.upload = v,
            "download" => t.download = v,
            "total" => t.total = v,
            "expire" => t.expire = v,
            _ => {}
        }
    }
    t
}

/// `profile-title: base64:<b64>` or plain text.
pub fn parse_title(h: &str) -> Option<String> {
    let h = h.trim();
    let t = match h.strip_prefix("base64:") {
        Some(b) => String::from_utf8(b64_decode(b)?).ok()?,
        None => h.to_string(),
    };
    let t = t.trim().to_string();
    (!t.is_empty()).then_some(t)
}

#[derive(Debug)]
pub struct Fetched {
    pub decoded: Decoded,
    pub title: Option<String>,
    pub traffic: Option<TrafficInfo>,
    pub update_interval_h: Option<u32>,
}

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("server returned HTTP {0}")]
    Status(u16),
    #[error("no usable servers found ({0})")]
    Empty(String),
}

/// Per-request options: who we say we are.
#[derive(Debug, Clone)]
pub struct FetchOpts {
    pub user_agent: String,
    pub hwid: Option<String>,
}

pub fn http_client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
}

/// Device headers understood by common panels (Remnawave, Marzban forks).
pub fn hwid_headers(hwid: &str) -> Vec<(&'static str, String)> {
    let info = os_info::get();
    let os = match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    };
    vec![
        ("x-hwid", hwid.to_string()),
        ("x-device-os", os.to_string()),
        ("x-ver-os", info.version().to_string()),
        ("x-device-model", format!("{os} {}", std::env::consts::ARCH)),
    ]
}

/// Downloads and decodes a subscription, retrying transient failures.
pub async fn fetch(
    client: &reqwest::Client,
    url: &str,
    opts: &FetchOpts,
) -> Result<Fetched, FetchError> {
    let mut last: Option<FetchError> = None;
    for attempt in 0..3u32 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(500 * 2u64.pow(attempt))).await;
        }
        match fetch_once(client, url, opts).await {
            Ok(f) => return Ok(f),
            // Retrying won't fix a 4xx or an unparsable body.
            Err(e @ FetchError::Status(400..=499)) | Err(e @ FetchError::Empty(_)) => {
                return Err(e);
            }
            Err(e) => last = Some(e),
        }
    }
    Err(last.expect("at least one attempt"))
}

async fn fetch_once(
    client: &reqwest::Client,
    url: &str,
    opts: &FetchOpts,
) -> Result<Fetched, FetchError> {
    let mut req = client
        .get(url)
        .header(reqwest::header::USER_AGENT, &opts.user_agent);
    if let Some(hwid) = &opts.hwid {
        for (k, v) in hwid_headers(hwid) {
            req = req.header(k, v);
        }
    }
    let resp = req.send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(FetchError::Status(status.as_u16()));
    }
    let hdr = |n: &str| {
        resp.headers()
            .get(n)
            .and_then(|v| v.to_str().ok())
            .map(String::from)
    };
    let traffic = hdr("subscription-userinfo").map(|h| parse_userinfo(&h));
    let title = hdr("profile-title").and_then(|h| parse_title(&h));
    let update_interval_h = hdr("profile-update-interval").and_then(|h| h.trim().parse().ok());
    let body = resp.text().await?;
    let decoded = parse_body(&body);
    if decoded.servers.is_empty() {
        let why = decoded
            .skipped
            .first()
            .cloned()
            .unwrap_or_else(|| "empty body".into());
        return Err(FetchError::Empty(format!(
            "{why}; if the provider serves a web page, try another User-Agent in Settings"
        )));
    }
    Ok(Fetched {
        decoded,
        title,
        traffic,
        update_interval_h,
    })
}

#[cfg(test)]
pub(crate) mod tests;
