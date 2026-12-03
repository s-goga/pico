//! About dialog backend: platform info, the GitHub repo parser (used by the
//! updater) and a tiny opener for links/folders (no opener plugin needed).
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutInfo {
    pub version: String,
    /// CI build number (`PICO_BUILD` at compile time), if any.
    pub build: Option<&'static str>,
    pub core: String,
    pub platform: String,
    pub data_dir: String,
}

/// "macOS 15.1 · arm64"
pub fn platform() -> String {
    let os = match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => other,
    };
    let ver = os_info::get().version().to_string();
    let ver = ver.strip_suffix(".0").unwrap_or(&ver).to_string();
    if ver.is_empty() || ver == "Unknown" {
        format!("{os} · {arch}")
    } else {
        format!("{os} {ver} · {arch}")
    }
}

/// "Xray 26.11.9 (Xray, Penetrates Everything.) ..." -> "Xray-core 26.11.9"
pub fn core_label(version_line: &str) -> String {
    match version_line.split_whitespace().nth(1) {
        Some(v) => format!("Xray-core {v}"),
        None => "Xray-core".into(),
    }
}

/// Shortens the home directory to "~".
pub fn tilde(path: &std::path::Path, home: Option<&std::path::Path>) -> String {
    match home.and_then(|h| path.strip_prefix(h).ok()) {
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => path.display().to_string(),
    }
}

/// `https://github.com/owner/repo[...]` or `owner/repo` -> `owner/repo`.
pub fn github_repo(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches('/');
    let s = s
        .strip_prefix("https://github.com/")
        .or_else(|| s.strip_prefix("http://github.com/"))
        .unwrap_or(s);
    let mut it = s.split('/');
    let (owner, repo) = (it.next()?, it.next()?.trim_end_matches(".git"));
    let ok = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    (ok(owner) && ok(repo)).then(|| format!("{owner}/{repo}"))
}

/// Opens a URL in the default browser or a folder in the file manager.
pub fn open(target: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(windows)]
    let mut cmd = std::process::Command::new("explorer");
    #[cfg(not(any(target_os = "macos", windows)))]
    let mut cmd = std::process::Command::new("xdg-open");
    let mut child = cmd.arg(target).spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repos() {
        assert_eq!(
            github_repo("https://github.com/o/r").as_deref(),
            Some("o/r")
        );
        assert_eq!(
            github_repo("https://github.com/o/r.git/").as_deref(),
            Some("o/r")
        );
        assert_eq!(github_repo("o/r-x_1").as_deref(), Some("o/r-x_1"));
        assert_eq!(github_repo(""), None);
        assert_eq!(github_repo("https://evil.example/../x"), None);
        assert_eq!(github_repo("o/r?x=1"), None);
    }

    #[test]
    fn labels() {
        assert_eq!(
            core_label("Xray 26.11.9 (Xray, Penetrates Everything.) 1a2b"),
            "Xray-core 26.11.9"
        );
        let p = std::path::Path::new("/Users/u/Library/Application Support/x");
        assert_eq!(
            tilde(p, Some(std::path::Path::new("/Users/u"))),
            format!(
                "~{}Library/Application Support/x",
                std::path::MAIN_SEPARATOR
            )
        );
        assert!(platform().contains(" · "));
    }
}
