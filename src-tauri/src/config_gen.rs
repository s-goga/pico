//! Server + Settings -> complete xray config.

use serde_json::{Value, json};

use crate::model::{Server, Settings};

pub const PROXY_TAG: &str = "proxy";

/// Per-run paths/ports chosen by the app (not user settings).
pub struct Runtime {
    /// xray access log (parsed for the Logs screen).
    pub access_log: std::path::PathBuf,
    /// Local port of xray's metrics endpoint (`/debug/vars`, traffic counters).
    pub metrics_port: u16,
}

pub fn generate(server: &Server, settings: &Settings, rt: &Runtime) -> Value {
    let mut proxy = server.outbound.clone();
    proxy["tag"] = json!(PROXY_TAG);

    let listen = if settings.allow_lan {
        "0.0.0.0"
    } else {
        "127.0.0.1"
    };

    let mut rules = vec![];
    if settings.bypass_lan {
        rules.push(json!({ "type": "field", "ip": ["geoip:private"], "outboundTag": "direct" }));
        rules.push(
            json!({ "type": "field", "domain": ["geosite:private"], "outboundTag": "direct" }),
        );
    }
    let direct: Vec<&str> = settings
        .direct_domains
        .iter()
        .map(|d| d.trim())
        .filter(|d| !d.is_empty())
        .collect();
    if !direct.is_empty() {
        rules.push(json!({ "type": "field", "domain": direct, "outboundTag": "direct" }));
    }

    json!({
        "log": { "loglevel": settings.log_level, "access": rt.access_log },
        "stats": {},
        "metrics": { "tag": "metrics", "listen": format!("127.0.0.1:{}", rt.metrics_port) },
        "policy": { "system": { "statsOutboundUplink": true, "statsOutboundDownlink": true } },
        "dns": { "servers": settings.dns_servers },
        "inbounds": [{
            "tag": "mixed-in",
            "listen": listen,
            "port": settings.mixed_port,
            "protocol": "mixed",
            "settings": { "auth": "noauth", "udp": true },
            "sniffing": { "enabled": true, "destOverride": ["http", "tls", "quic"], "routeOnly": true }
        }],
        "outbounds": [
            proxy,
            { "tag": "direct", "protocol": "freedom" },
            { "tag": "block", "protocol": "blackhole" }
        ],
        "routing": { "domainStrategy": "IPIfNonMatch", "rules": rules }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subscription::parse_link;

    /// Validates generated configs with the real xray binary (`xray run -test`).
    /// Skipped when the sidecar has not been downloaded (scripts/fetch-xray.sh).
    #[test]
    fn generated_configs_pass_xray_test() {
        let Some(xray) = crate::core::find_bundled_xray_for_tests() else {
            eprintln!("xray binary not found, skipping");
            return;
        };
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
        let dir =
            std::env::temp_dir().join(format!("{}-test-{}", env!("APP_SLUG"), std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let ss = format!(
            "ss://{}@5.6.7.8:8388#ss",
            base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "aes-256-gcm:pw")
        );
        let links = [
            crate::subscription::tests::VLESS_REALITY,
            crate::subscription::tests::VLESS_XHTTP,
            crate::subscription::tests::TROJAN_GRPC,
            ss.as_str(),
        ];
        let settings = Settings {
            direct_domains: vec!["domain:example.org".into()],
            ..Default::default()
        };
        for (i, l) in links.iter().enumerate() {
            let rt = Runtime {
                access_log: dir.join("access.log"),
                metrics_port: 19090,
            };
            let cfg = generate(&parse_link(l).unwrap(), &settings, &rt);
            let path = dir.join(format!("{i}.json"));
            std::fs::write(&path, serde_json::to_vec_pretty(&cfg).unwrap()).unwrap();
            let out = std::process::Command::new(&xray)
                .args(["run", "-test", "-c"])
                .arg(&path)
                .env("XRAY_LOCATION_ASSET", &assets)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "xray rejected config for {l}:\n{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
