//! Builds xray `streamSettings` from share-link style parameters
//! (the `?type=..&security=..` query of vless/trojan links, or the
//! normalized fields of a vmess JSON link).

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::ParseError;

pub type Params = HashMap<String, String>;

fn get<'a>(p: &'a Params, k: &str) -> Option<&'a str> {
    p.get(k).map(|s| s.trim()).filter(|s| !s.is_empty())
}

fn csv(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

fn truthy(p: &Params, k: &str) -> bool {
    matches!(get(p, k), Some("1" | "true" | "True" | "TRUE"))
}

/// Returns (streamSettings, network, security).
pub fn build(p: &Params) -> Result<(Value, String, String), ParseError> {
    let mut ss = Map::new();
    let path = get(p, "path");
    let host = get(p, "host");

    let network = match get(p, "type")
        .unwrap_or("tcp")
        .to_ascii_lowercase()
        .as_str()
    {
        "tcp" | "raw" => {
            if get(p, "headerType") == Some("http") {
                let mut req = Map::new();
                req.insert("path".into(), json!(csv(path.unwrap_or("/"))));
                if let Some(h) = host {
                    req.insert("headers".into(), json!({ "Host": csv(h) }));
                }
                ss.insert(
                    "rawSettings".into(),
                    json!({ "header": { "type": "http", "request": req } }),
                );
            }
            "raw"
        }
        "ws" => {
            let mut s = Map::new();
            s.insert("path".into(), json!(path.unwrap_or("/")));
            if let Some(h) = host {
                s.insert("host".into(), json!(h));
            }
            ss.insert("wsSettings".into(), Value::Object(s));
            "ws"
        }
        "httpupgrade" => {
            let mut s = Map::new();
            s.insert("path".into(), json!(path.unwrap_or("/")));
            if let Some(h) = host {
                s.insert("host".into(), json!(h));
            }
            ss.insert("httpupgradeSettings".into(), Value::Object(s));
            "httpupgrade"
        }
        "grpc" => {
            let mut s = Map::new();
            s.insert(
                "serviceName".into(),
                json!(get(p, "serviceName").unwrap_or("")),
            );
            s.insert("multiMode".into(), json!(get(p, "mode") == Some("multi")));
            if let Some(a) = get(p, "authority") {
                s.insert("authority".into(), json!(a));
            }
            ss.insert("grpcSettings".into(), Value::Object(s));
            "grpc"
        }
        "xhttp" | "splithttp" => {
            let mut s = Map::new();
            s.insert("path".into(), json!(path.unwrap_or("/")));
            if let Some(h) = host {
                s.insert("host".into(), json!(h));
            }
            s.insert("mode".into(), json!(get(p, "mode").unwrap_or("auto")));
            if let Some(extra) = get(p, "extra") {
                let v: Value = serde_json::from_str(extra)
                    .map_err(|e| ParseError::Invalid(format!("xhttp extra is not JSON: {e}")))?;
                s.insert("extra".into(), v);
            }
            ss.insert("xhttpSettings".into(), Value::Object(s));
            "xhttp"
        }
        "kcp" | "mkcp" => {
            let mut s = Map::new();
            s.insert(
                "header".into(),
                json!({ "type": get(p, "headerType").unwrap_or("none") }),
            );
            if let Some(seed) = get(p, "seed") {
                s.insert("seed".into(), json!(seed));
            }
            ss.insert("kcpSettings".into(), Value::Object(s));
            "kcp"
        }
        other => return Err(ParseError::Unsupported(format!("transport '{other}'"))),
    };

    let fp = get(p, "fp").unwrap_or("chrome");
    let security = match get(p, "security")
        .unwrap_or("none")
        .to_ascii_lowercase()
        .as_str()
    {
        "tls" => {
            let mut t = Map::new();
            if let Some(sni) = get(p, "sni").or(host) {
                t.insert("serverName".into(), json!(sni));
            }
            if let Some(alpn) = get(p, "alpn") {
                t.insert("alpn".into(), json!(csv(alpn)));
            }
            t.insert("fingerprint".into(), json!(fp));
            if truthy(p, "allowInsecure") || truthy(p, "insecure") {
                t.insert("allowInsecure".into(), json!(true));
            }
            ss.insert("tlsSettings".into(), Value::Object(t));
            "tls"
        }
        "reality" => {
            let pbk =
                get(p, "pbk").ok_or_else(|| ParseError::Invalid("reality without pbk".into()))?;
            let mut r = Map::new();
            if let Some(sni) = get(p, "sni") {
                r.insert("serverName".into(), json!(sni));
            }
            r.insert("fingerprint".into(), json!(fp));
            r.insert("publicKey".into(), json!(pbk));
            r.insert("shortId".into(), json!(get(p, "sid").unwrap_or("")));
            if let Some(spx) = get(p, "spx") {
                r.insert("spiderX".into(), json!(spx));
            }
            if let Some(pqv) = get(p, "pqv") {
                r.insert("mldsa65Verify".into(), json!(pqv));
            }
            ss.insert("realitySettings".into(), Value::Object(r));
            "reality"
        }
        "none" | "" => "none",
        other => return Err(ParseError::Unsupported(format!("security '{other}'"))),
    };

    ss.insert("network".into(), json!(network));
    ss.insert("security".into(), json!(security));
    Ok((Value::Object(ss), network.into(), security.into()))
}
