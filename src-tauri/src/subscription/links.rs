//! Share-link parsers: vless://, vmess://, trojan://, ss://

use percent_encoding::percent_decode_str;
use serde_json::{Value, json};
use url::{Host, Url};

use super::stream::{self, Params};
use super::{ParseError, b64_decode, server_id};
use crate::model::Server;

pub fn parse_link(link: &str) -> Result<Server, ParseError> {
    let link = link.trim();
    let scheme = link
        .split_once("://")
        .map(|(s, _)| s.to_ascii_lowercase())
        .ok_or_else(|| ParseError::Invalid("not a link".into()))?;
    match scheme.as_str() {
        "vless" => parse_vless(link),
        "trojan" => parse_trojan(link),
        "vmess" => parse_vmess(link),
        "ss" => parse_ss(link),
        other => Err(ParseError::Unsupported(format!("scheme '{other}'"))),
    }
}

fn decode(s: &str) -> String {
    percent_decode_str(s).decode_utf8_lossy().into_owned()
}

fn host_port(u: &Url) -> Result<(String, u16), ParseError> {
    let host = match u.host() {
        Some(Host::Domain(d)) => d.to_string(),
        Some(Host::Ipv4(ip)) => ip.to_string(),
        Some(Host::Ipv6(ip)) => ip.to_string(),
        None => return Err(ParseError::Invalid("missing host".into())),
    };
    let port = u
        .port()
        .ok_or_else(|| ParseError::Invalid("missing port".into()))?;
    Ok((host, port))
}

fn name_of(u: &Url, address: &str, port: u16) -> String {
    u.fragment()
        .map(decode)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{address}:{port}"))
}

fn query(u: &Url) -> Params {
    u.query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

fn finish(
    link: &str,
    name: String,
    address: String,
    port: u16,
    protocol: &str,
    params: &Params,
    settings: Value,
) -> Result<Server, ParseError> {
    let (stream, network, security) = stream::build(params)?;
    Ok(Server {
        id: server_id(link),
        name,
        address,
        port,
        protocol: protocol.into(),
        network,
        security,
        outbound: json!({ "protocol": protocol, "settings": settings, "streamSettings": stream }),
    })
}

fn parse_vless(link: &str) -> Result<Server, ParseError> {
    let u = Url::parse(link).map_err(|e| ParseError::Invalid(e.to_string()))?;
    let (address, port) = host_port(&u)?;
    let id = decode(u.username());
    if id.is_empty() {
        return Err(ParseError::Invalid("vless without id".into()));
    }
    let p = query(&u);
    let mut user = json!({
        "id": id,
        "encryption": p.get("encryption").filter(|s| !s.is_empty()).map(String::as_str).unwrap_or("none"),
    });
    if let Some(flow) = p.get("flow").filter(|s| !s.is_empty()) {
        user["flow"] = json!(flow);
    }
    let settings = json!({ "vnext": [{ "address": address, "port": port, "users": [user] }] });
    let name = name_of(&u, &address, port);
    finish(link, name, address, port, "vless", &p, settings)
}

fn parse_trojan(link: &str) -> Result<Server, ParseError> {
    let u = Url::parse(link).map_err(|e| ParseError::Invalid(e.to_string()))?;
    let (address, port) = host_port(&u)?;
    let password = decode(u.username());
    if password.is_empty() {
        return Err(ParseError::Invalid("trojan without password".into()));
    }
    let mut p = query(&u);
    // Trojan is TLS by default.
    p.entry("security".into()).or_insert_with(|| "tls".into());
    let mut srv = json!({ "address": address, "port": port, "password": password });
    if let Some(flow) = p.get("flow").filter(|s| !s.is_empty()) {
        srv["flow"] = json!(flow);
    }
    let settings = json!({ "servers": [srv] });
    let name = name_of(&u, &address, port);
    finish(link, name, address, port, "trojan", &p, settings)
}

fn parse_vmess(link: &str) -> Result<Server, ParseError> {
    let body = &link["vmess://".len()..];
    let body = body.split('#').next().unwrap_or(body);
    let raw = b64_decode(body).ok_or_else(|| ParseError::Invalid("vmess: bad base64".into()))?;
    let v: Value = serde_json::from_slice(&raw)
        .map_err(|e| ParseError::Invalid(format!("vmess: bad json: {e}")))?;

    // Fields may be strings or numbers depending on the generator.
    let s = |k: &str| -> String {
        match v.get(k) {
            Some(Value::String(s)) => s.trim().to_string(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        }
    };
    let address = s("add");
    let port: u16 = s("port")
        .parse()
        .map_err(|_| ParseError::Invalid("vmess: bad port".into()))?;
    let id = s("id");
    if address.is_empty() || id.is_empty() {
        return Err(ParseError::Invalid("vmess: missing add/id".into()));
    }

    let net = match s("net").as_str() {
        "" => "tcp".to_string(),
        n => n.to_string(),
    };
    let mut p = Params::new();
    p.insert("type".into(), net.clone());
    p.insert("security".into(), s("tls"));
    p.insert("sni".into(), s("sni"));
    p.insert("alpn".into(), s("alpn"));
    p.insert("fp".into(), s("fp"));
    p.insert("host".into(), s("host"));
    p.insert("headerType".into(), s("type"));
    if net == "grpc" {
        p.insert("serviceName".into(), s("path"));
        p.insert("mode".into(), s("type"));
    } else {
        p.insert("path".into(), s("path"));
    }
    if net == "kcp" {
        p.insert("seed".into(), s("path"));
        p.remove("path");
    }
    if net == "xhttp" || net == "splithttp" {
        p.insert("mode".into(), s("type"));
    }

    let security = match s("scy").as_str() {
        "" => "auto".to_string(),
        x => x.to_string(),
    };
    let aid: u32 = s("aid").parse().unwrap_or(0);
    let settings = json!({ "vnext": [{ "address": address, "port": port,
        "users": [{ "id": id, "alterId": aid, "security": security }] }] });
    let name = match s("ps") {
        n if n.is_empty() => format!("{address}:{port}"),
        n => n,
    };
    finish(link, name, address, port, "vmess", &p, settings)
}

fn parse_ss(link: &str) -> Result<Server, ParseError> {
    let rest = &link["ss://".len()..];
    let (rest, frag) = match rest.split_once('#') {
        Some((r, f)) => (r, Some(decode(f))),
        None => (rest, None),
    };
    // Strip "/?plugin=..." / "?..." tail.
    let (core, q) = match rest.split_once('?') {
        Some((c, q)) => (c.trim_end_matches('/'), Some(q)),
        None => (rest.trim_end_matches('/'), None),
    };
    if let Some(q) = q
        && url::form_urlencoded::parse(q.as_bytes()).any(|(k, v)| k == "plugin" && !v.is_empty())
    {
        return Err(ParseError::Unsupported("shadowsocks plugin".into()));
    }

    let (userinfo, hostport) = match core.rsplit_once('@') {
        Some((ui, hp)) => {
            // SIP002: userinfo is base64(method:password) or percent-encoded method:password
            let ui = match b64_decode(ui).and_then(|b| String::from_utf8(b).ok()) {
                Some(s) if s.contains(':') => s,
                _ => decode(ui),
            };
            (ui, hp.to_string())
        }
        None => {
            // Legacy: base64(method:password@host:port)
            let dec = b64_decode(core)
                .and_then(|b| String::from_utf8(b).ok())
                .ok_or_else(|| ParseError::Invalid("ss: bad base64".into()))?;
            let (ui, hp) = dec
                .rsplit_once('@')
                .ok_or_else(|| ParseError::Invalid("ss: missing @".into()))?;
            (ui.to_string(), hp.to_string())
        }
    };
    let (method, password) = userinfo
        .split_once(':')
        .ok_or_else(|| ParseError::Invalid("ss: missing method".into()))?;

    // Parse host:port through Url to handle IPv6 brackets.
    let u = Url::parse(&format!("ss://x@{hostport}"))
        .map_err(|e| ParseError::Invalid(format!("ss: {e}")))?;
    let (address, port) = host_port(&u)?;
    let name = frag
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{address}:{port}"));
    let settings = json!({ "servers": [{ "address": address, "port": port,
        "method": method.to_ascii_lowercase(), "password": password }] });
    finish(
        link,
        name,
        address,
        port,
        "shadowsocks",
        &Params::new(),
        settings,
    )
}
