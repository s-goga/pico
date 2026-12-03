//! Crash-safe persistence: write to a temp file, fsync, rename.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::model::AppState;

pub struct Storage {
    path: PathBuf,
    /// Set when state.json exists but couldn't be read (permissions, I/O):
    /// saving would replace the user's data with defaults, so we don't.
    read_only: AtomicBool,
}

impl Storage {
    pub fn new(dir: &Path) -> Self {
        Self {
            path: dir.join("state.json"),
            read_only: AtomicBool::new(false),
        }
    }

    /// A corrupt file is kept as `state.json.bad` and defaults are used,
    /// so the app always starts. An unreadable file is left alone and this
    /// session doesn't save over it.
    /// Returns the state and whether this is the first launch (no state file).
    pub fn load(&self) -> (AppState, bool) {
        let (mut st, first_run) = match std::fs::read(&self.path) {
            Ok(b) => {
                let st = serde_json::from_slice(&b).unwrap_or_else(|e| {
                    log::error!("state.json is corrupt ({e}); starting fresh");
                    let _ = std::fs::rename(&self.path, self.path.with_extension("json.bad"));
                    AppState::default()
                });
                (st, false)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (AppState::default(), true),
            Err(e) => {
                log::error!(
                    "cannot read {} ({e}); using defaults without saving this session",
                    self.path.display()
                );
                self.read_only.store(true, Ordering::Relaxed);
                (AppState::default(), false)
            }
        };
        if st.settings.hwid.is_empty() {
            st.settings.hwid = uuid::Uuid::new_v4().to_string();
        }
        if first_run {
            st.subscriptions = crate::preset::initial_subscriptions();
        }
        (st, first_run)
    }

    pub fn save(&self, st: &AppState) -> std::io::Result<()> {
        if self.read_only.load(Ordering::Relaxed) {
            return Err(std::io::Error::other(
                "state.json was unreadable at startup; not overwriting it",
            ));
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&serde_json::to_vec_pretty(st)?)?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "{}-storage-{}-{name}",
            env!("APP_SLUG"),
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn state_from_older_version_gets_new_defaults() {
        let d = dir("older");
        std::fs::write(
            d.join("state.json"),
            r#"{"subscriptions":[],"selectedServer":null,"settings":{"mixedPort":2080,"language":"en"}}"#,
        )
        .unwrap();
        let (st, first) = Storage::new(&d).load();
        assert!(!first);
        assert_eq!(st.settings.mixed_port, 2080);
        assert!(st.settings.check_updates);
        assert!(!st.resume_after_update);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_file_is_first_run() {
        let d = dir("missing");
        let s = Storage::new(&d);
        let (st, first) = s.load();
        assert!(first);
        assert!(!st.settings.hwid.is_empty());
        s.save(&st).unwrap();
        let (again, first) = s.load();
        assert!(!first);
        assert_eq!(again.settings.hwid, st.settings.hwid);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn corrupt_file_is_moved_aside() {
        let d = dir("corrupt");
        std::fs::write(d.join("state.json"), b"{nope").unwrap();
        let s = Storage::new(&d);
        let (_, first) = s.load();
        assert!(!first, "a corrupt file is not a first run");
        assert_eq!(std::fs::read(d.join("state.json.bad")).unwrap(), b"{nope");
        s.save(&AppState::default()).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_file_is_never_overwritten() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("unreadable");
        let p = d.join("state.json");
        std::fs::write(&p, br#"{"selectedServer":"keep-me"}"#).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&p).is_ok() {
            eprintln!("running as root, skipping");
            return;
        }
        let s = Storage::new(&d);
        let (st, first) = s.load();
        assert!(!first, "preset subscriptions must not be added");
        assert!(s.save(&st).is_err());
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            std::fs::read(&p).unwrap(),
            br#"{"selectedServer":"keep-me"}"#
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
