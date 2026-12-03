//! OS system proxy, with save/restore of the user's previous settings.
//! All functions are blocking (they shell out on macOS/Linux).

use sysproxy::Sysproxy;

use crate::model::SavedProxy;

/// macOS/Linux: comma-separated, CIDR ranges allowed.
const BYPASS_UNIX: &str = "localhost,127.0.0.1,::1,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,*.local";
/// Windows `ProxyOverride`: semicolon-separated wildcards, no CIDR.
const BYPASS_WINDOWS: &str = "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;\
172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;\
172.31.*;192.168.*;*.local;<local>";
const BYPASS: &str = if cfg!(windows) {
    BYPASS_WINDOWS
} else {
    BYPASS_UNIX
};

pub fn current() -> Result<SavedProxy, String> {
    let p = Sysproxy::get_system_proxy().map_err(|e| e.to_string())?;
    Ok(SavedProxy {
        enable: p.enable,
        host: p.host,
        port: p.port,
        bypass: p.bypass,
        our_port: 0,
    })
}

/// Enables our proxy; returns what was there before (with `our_port` set)
/// so it can be restored.
pub fn enable(port: u16) -> Result<SavedProxy, String> {
    let mut prev = current().unwrap_or(SavedProxy {
        enable: false,
        host: String::new(),
        port: 0,
        bypass: String::new(),
        our_port: 0,
    });
    // A stale proxy of our own (crash) must not be "restored" later.
    if is_ours(&prev, port) {
        prev.enable = false;
    }
    point_to(port)?;
    prev.our_port = port;
    Ok(prev)
}

/// Points the OS proxy at our port without capturing the previous state
/// (used when the port changes while our proxy is already on).
pub fn point_to(port: u16) -> Result<(), String> {
    Sysproxy {
        enable: true,
        host: "127.0.0.1".into(),
        port,
        bypass: BYPASS.into(),
    }
    .set_system_proxy()
    .map_err(|e| format!("cannot set system proxy: {e}"))
}

/// Restores `prev`, but only if the current proxy is still ours — never
/// clobber a proxy another app or the user configured meanwhile.
pub fn restore(prev: &SavedProxy, our_port: u16) -> Result<(), String> {
    if !should_restore(current().ok().as_ref(), our_port) {
        return Ok(());
    }
    Sysproxy {
        enable: prev.enable,
        host: prev.host.clone(),
        port: prev.port,
        bypass: prev.bypass.clone(),
    }
    .set_system_proxy()
    .map_err(|e| format!("cannot restore system proxy: {e}"))
}

/// False only when someone else's proxy is active now.
fn should_restore(cur: Option<&SavedProxy>, our_port: u16) -> bool {
    match cur {
        Some(c) => !c.enable || is_ours(c, our_port),
        None => true, // can't read it: restoring is the safer default
    }
}

fn is_ours(p: &SavedProxy, port: u16) -> bool {
    p.enable && p.port == port && matches!(p.host.as_str(), "127.0.0.1" | "localhost")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proxy(enable: bool, host: &str, port: u16) -> SavedProxy {
        SavedProxy {
            enable,
            host: host.into(),
            port,
            bypass: String::new(),
            our_port: 0,
        }
    }

    #[test]
    fn restore_decision() {
        assert!(should_restore(
            Some(&proxy(true, "127.0.0.1", 10808)),
            10808
        ));
        assert!(should_restore(
            Some(&proxy(true, "localhost", 10808)),
            10808
        ));
        // Someone else's proxy (another app, or the user) stays.
        assert!(!should_restore(Some(&proxy(true, "10.0.0.1", 3128)), 10808));
        // Ours, but on a port we no longer think is ours: treated as foreign,
        // which is why callers must pass the port actually set (`our_port`).
        assert!(!should_restore(
            Some(&proxy(true, "127.0.0.1", 10808)),
            2080
        ));
        assert!(should_restore(Some(&proxy(false, "", 0)), 10808));
        assert!(should_restore(None, 10808));
    }

    #[test]
    fn bypass_formats() {
        assert!(!BYPASS_WINDOWS.contains(',') && !BYPASS_WINDOWS.contains('/'));
        assert!(BYPASS_WINDOWS.contains("<local>") && BYPASS_WINDOWS.contains("172.31.*"));
        assert!(!BYPASS_UNIX.contains(';'));
        assert_eq!(BYPASS_WINDOWS.matches("172.").count(), 16);
    }
}
