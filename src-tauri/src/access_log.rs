//! Parses xray access-log lines for the Logs screen, e.g.
//! `2026/12/02 19:27:54.978000 from tcp:127.0.0.1:54070 accepted tcp:www.google.com:443 [mixed-in >> proxy]`

use serde::Serialize;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// `HH:MM:SS.mmm`
    pub time: String,
    /// `MM/DD`
    pub date: String,
    pub from: String,
    /// "tcp", "udp" or "" (HTTP proxy requests carry no network prefix).
    pub network: String,
    pub host: String,
    pub port: String,
    /// Outbound tag the request was routed to (proxy / direct / block).
    pub route: String,
    /// Set for lines that aren't access entries (errors etc.), shown raw.
    pub raw: Option<String>,
}

pub fn parse(line: &str) -> Option<Entry> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    parse_access(line).or_else(|| {
        Some(Entry {
            time: String::new(),
            date: String::new(),
            from: String::new(),
            network: String::new(),
            host: String::new(),
            port: String::new(),
            route: String::new(),
            raw: Some(line.to_string()),
        })
    })
}

fn parse_access(line: &str) -> Option<Entry> {
    let mut it = line.splitn(3, ' ');
    let date = it.next()?; // 2026/12/02
    let time = it.next()?; // 19:27:54.978000
    let rest = it.next()?.strip_prefix("from ")?;
    let (from, rest) = rest.split_once(" accepted ")?;
    let (dest, route) = match rest.rsplit_once(" [") {
        Some((d, r)) => (d, r.trim_end_matches(']')),
        None => (rest, ""),
    };
    let route = route
        .rsplit(['>', '-'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_string();

    let (network, dest) = match dest.split_once(':') {
        Some((n @ ("tcp" | "udp"), d)) => (n.to_string(), d),
        _ => (String::new(), dest),
    };
    // "http://example.com/" or "//host:443" or "host:443"
    let dest = dest
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_start_matches("//");
    let dest = dest.split('/').next().unwrap_or(dest);
    let (host, port) = match dest.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => (h, p),
        _ => (dest, if line.contains("http://") { "80" } else { "" }),
    };
    let from = from.trim_start_matches("tcp:").trim_start_matches("udp:");
    let d: Vec<&str> = date.split('/').collect();
    Some(Entry {
        time: time.get(..12).unwrap_or(time).to_string(),
        date: if d.len() == 3 {
            format!("{}/{}", d[1], d[2])
        } else {
            String::new()
        },
        from: from.to_string(),
        network,
        host: host.trim_matches(['[', ']']).to_string(),
        port: port.to_string(),
        route,
        raw: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xray_lines() {
        let e = parse("2026/12/02 19:27:54.978000 from tcp:127.0.0.1:54070 accepted tcp:www.google.com:443 [mixed-in >> proxy]").unwrap();
        assert_eq!(
            (e.time.as_str(), e.date.as_str()),
            ("19:27:54.978", "12/02")
        );
        assert_eq!(
            (e.from.as_str(), e.network.as_str()),
            ("127.0.0.1:54070", "tcp")
        );
        assert_eq!(
            (e.host.as_str(), e.port.as_str(), e.route.as_str()),
            ("www.google.com", "443", "proxy")
        );

        let e = parse("2026/12/02 19:27:59.971747 from 127.0.0.1:54074 accepted http://example.com/ [mixed-in -> direct]").unwrap();
        assert_eq!(
            (
                e.host.as_str(),
                e.port.as_str(),
                e.route.as_str(),
                e.network.as_str()
            ),
            ("example.com", "80", "direct", "")
        );

        let e = parse("2026/12/02 18:52:11.642 from 127.0.0.1:53363 accepted //gdmf.apple.com:443 [mixed-in -> proxy]").unwrap();
        assert_eq!(
            (e.host.as_str(), e.port.as_str()),
            ("gdmf.apple.com", "443")
        );

        let e = parse("2026/12/02 19:00:00 [Warning] core: Xray started").unwrap();
        assert!(e.raw.is_some());
        assert!(parse("   ").is_none());
    }
}
