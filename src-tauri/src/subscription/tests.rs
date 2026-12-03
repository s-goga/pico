use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};

use super::*;

pub const VLESS_REALITY: &str = "vless://b831381d-6324-4d53-ad4f-8cda48b30811@1.2.3.4:443?encryption=none&flow=xtls-rprx-vision&security=reality&sni=www.microsoft.com&fp=chrome&pbk=SbVKOEMjK0sIlbwg4akyBg5mL5KZwwB-ed4eEE7YnRc&sid=6ba85179e30d4fc2&type=tcp#DE%20Reality";
pub const VLESS_XHTTP: &str = "vless://b831381d-6324-4d53-ad4f-8cda48b30811@cdn.example.com:443?encryption=none&security=tls&sni=cdn.example.com&alpn=h2%2Chttp%2F1.1&fp=firefox&type=xhttp&host=cdn.example.com&path=%2Fxh%3Fed%3D2048&mode=packet-up&extra=%7B%22xPaddingBytes%22%3A%22100-1000%22%7D#NL%20XHTTP";
pub const TROJAN_GRPC: &str =
    "trojan://p%40ss@[2001:db8::1]:8443?type=grpc&serviceName=tun&sni=t.example.com#Trojan%20v6";

fn vmess_link() -> String {
    let j = r#"{"v":"2","ps":"VMess WS","add":"v.example.com","port":"443","id":"b831381d-6324-4d53-ad4f-8cda48b30811","aid":"0","scy":"auto","net":"ws","type":"none","host":"v.example.com","path":"/ws","tls":"tls","sni":"v.example.com","alpn":"","fp":"chrome"}"#;
    format!("vmess://{}", STANDARD.encode(j))
}

#[test]
fn vless_reality_vision() {
    let s = parse_link(VLESS_REALITY).unwrap();
    assert_eq!(s.name, "DE Reality");
    assert_eq!((s.address.as_str(), s.port), ("1.2.3.4", 443));
    assert_eq!(
        (s.network.as_str(), s.security.as_str()),
        ("raw", "reality")
    );
    let user = &s.outbound["settings"]["vnext"][0]["users"][0];
    assert_eq!(user["flow"], "xtls-rprx-vision");
    let r = &s.outbound["streamSettings"]["realitySettings"];
    assert_eq!(
        r["publicKey"],
        "SbVKOEMjK0sIlbwg4akyBg5mL5KZwwB-ed4eEE7YnRc"
    );
    assert_eq!(r["shortId"], "6ba85179e30d4fc2");
    assert_eq!(r["serverName"], "www.microsoft.com");
}

#[test]
fn vless_xhttp_with_extra() {
    let s = parse_link(VLESS_XHTTP).unwrap();
    assert_eq!(s.network, "xhttp");
    let x = &s.outbound["streamSettings"]["xhttpSettings"];
    assert_eq!(x["path"], "/xh?ed=2048");
    assert_eq!(x["mode"], "packet-up");
    assert_eq!(x["extra"]["xPaddingBytes"], "100-1000");
    let t = &s.outbound["streamSettings"]["tlsSettings"];
    assert_eq!(t["alpn"], serde_json::json!(["h2", "http/1.1"]));
    assert_eq!(t["fingerprint"], "firefox");
}

#[test]
fn trojan_grpc_ipv6() {
    let s = parse_link(TROJAN_GRPC).unwrap();
    assert_eq!(s.address, "2001:db8::1");
    assert_eq!(s.port, 8443);
    assert_eq!(s.security, "tls"); // implied
    assert_eq!(s.outbound["settings"]["servers"][0]["password"], "p@ss");
    assert_eq!(
        s.outbound["streamSettings"]["grpcSettings"]["serviceName"],
        "tun"
    );
}

#[test]
fn vmess_ws_tls() {
    let s = parse_link(&vmess_link()).unwrap();
    assert_eq!(s.name, "VMess WS");
    assert_eq!(s.network, "ws");
    assert_eq!(s.security, "tls");
    assert_eq!(s.outbound["streamSettings"]["wsSettings"]["path"], "/ws");
    assert_eq!(s.outbound["settings"]["vnext"][0]["port"], 443);
}

#[test]
fn ss_variants() {
    // SIP002 with base64 userinfo (url-safe, no padding)
    let ui = URL_SAFE_NO_PAD.encode("chacha20-ietf-poly1305:secret");
    let s = parse_link(&format!("ss://{ui}@5.6.7.8:8388#SS%201")).unwrap();
    assert_eq!(s.outbound["settings"]["servers"][0]["password"], "secret");
    assert_eq!(s.name, "SS 1");
    // SIP002 plain (2022 methods)
    let s =
        parse_link("ss://2022-blake3-aes-128-gcm:YWJjZGVmZ2hpamtsbW5vcA%3D%3D@5.6.7.8:8388/?#x")
            .unwrap();
    assert_eq!(
        s.outbound["settings"]["servers"][0]["password"],
        "YWJjZGVmZ2hpamtsbW5vcA=="
    );
    // Legacy
    let s = parse_link(&format!(
        "ss://{}#old",
        STANDARD.encode("aes-256-gcm:pw@9.9.9.9:443")
    ))
    .unwrap();
    assert_eq!((s.address.as_str(), s.port), ("9.9.9.9", 443));
    // Plugins are not supported by xray
    assert!(matches!(
        parse_link(&format!(
            "ss://{ui}@5.6.7.8:8388/?plugin=obfs-local%3Bobfs%3Dhttp#p"
        )),
        Err(ParseError::Unsupported(_))
    ));
}

#[test]
fn malformed_links_do_not_panic() {
    for l in [
        "vless://",
        "vless://@:443",
        "vless://id@host",
        "vless://id@host:99999",
        "vless://id@host:443?security=reality",
        "vless://id@host:443?type=xhttp&extra=%7Bbad",
        "vmess://!!!",
        "vmess://e30",
        "trojan://@h:1",
        "ss://",
        "ss://@:",
        "hysteria2://pw@h:443",
        "garbage",
    ] {
        assert!(parse_link(l).is_err(), "should reject {l}");
    }
}

#[test]
fn body_base64_and_plain() {
    let plain = format!(
        "{VLESS_REALITY}\n\n{}\r\nhysteria2://x@y:1\n{VLESS_REALITY}\n",
        vmess_link()
    );
    for body in [
        plain.clone(),
        STANDARD.encode(&plain),
        URL_SAFE_NO_PAD.encode(&plain),
    ] {
        let d = parse_body(&body);
        assert_eq!(d.servers.len(), 2, "dedupes and keeps valid ones");
        assert_eq!(d.skipped.len(), 1);
    }
    // base64 wrapped in lines, as some panels do
    let wrapped: String = STANDARD
        .encode(&plain)
        .as_bytes()
        .chunks(76)
        .map(|c| format!("{}\n", std::str::from_utf8(c).unwrap()))
        .collect();
    assert_eq!(parse_body(&wrapped).servers.len(), 2);
    assert!(parse_body("<html>nope</html>").servers.is_empty());
    assert!(parse_body("").servers.is_empty());
}

#[test]
fn body_json_configs() {
    let body = r#"[
      {"remarks":"JSON 1","outbounds":[
        {"tag":"proxy","protocol":"vless","settings":{"vnext":[{"address":"a.example","port":443,"users":[{"id":"b831381d-6324-4d53-ad4f-8cda48b30811","encryption":"none"}]}]},
         "streamSettings":{"network":"xhttp","security":"tls","sockopt":{"dialerProxy":"frag"}}},
        {"tag":"direct","protocol":"freedom"}]},
      {"remarks":"no proxy","outbounds":[{"protocol":"freedom"}]}
    ]"#;
    let d = parse_body(body);
    assert_eq!(d.servers.len(), 1);
    let s = &d.servers[0];
    assert_eq!((s.name.as_str(), s.network.as_str()), ("JSON 1", "xhttp"));
    assert!(s.outbound.get("tag").is_none());
    assert!(
        s.outbound["streamSettings"]["sockopt"]
            .get("dialerProxy")
            .is_none()
    );
    assert_eq!(d.skipped.len(), 1);
}

#[test]
fn headers() {
    let t = parse_userinfo("upload=100; download=2e3; total=10737418240; expire=1767225600");
    assert_eq!(
        (t.upload, t.download, t.total, t.expire),
        (100, 2000, 10737418240, 1767225600)
    );
    assert_eq!(
        parse_title(&format!("base64:{}", STANDARD.encode("Мой VPN"))).as_deref(),
        Some("Мой VPN")
    );
    assert_eq!(parse_title("Plain").as_deref(), Some("Plain"));
    assert_eq!(parse_title("  "), None);
}
