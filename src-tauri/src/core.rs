//! xray sidecar: validate config, spawn, supervise with backoff restarts.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tokio::process::Command;
use tokio::sync::watch;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum CoreStatus {
    Stopped,
    Starting,
    Running { pid: u32 },
    Restarting { attempt: u32, reason: String },
}

pub struct Core {
    xray: PathBuf,
    assets: PathBuf,
    dir: PathBuf,
    status: Arc<Mutex<CoreStatus>>,
    cancel: tokio::sync::Mutex<Option<(watch::Sender<bool>, tokio::task::JoinHandle<()>)>>,
    on_status: Arc<dyn Fn(CoreStatus) + Send + Sync>,
}

const MAX_LOG: u64 = 2 * 1024 * 1024;
/// Pid of the running xray, so a run that died without cleanup (panic=abort,
/// SIGKILL, power loss) can kill the orphan that still holds the port.
const PID_FILE: &str = "xray.pid";
const LOG_FILE: &str = "xray.log";
const ACCESS_LOG_FILE: &str = "access.log";
/// How often a running core's logs are checked against `MAX_LOG`.
const TRIM_EVERY: Duration = Duration::from_secs(60);

impl Core {
    pub fn new(
        xray: PathBuf,
        assets: PathBuf,
        dir: PathBuf,
        on_status: impl Fn(CoreStatus) + Send + Sync + 'static,
    ) -> Self {
        Self {
            xray,
            assets,
            dir,
            status: Arc::new(Mutex::new(CoreStatus::Stopped)),
            cancel: tokio::sync::Mutex::new(None),
            on_status: Arc::new(on_status),
        }
    }

    pub fn status(&self) -> CoreStatus {
        self.status.lock().unwrap().clone()
    }

    pub fn log_path(&self) -> PathBuf {
        self.dir.join(LOG_FILE)
    }

    pub fn access_log_path(&self) -> PathBuf {
        self.dir.join(ACCESS_LOG_FILE)
    }

    fn set(&self, s: CoreStatus) {
        set_status(&self.status, &self.on_status, s);
    }

    pub async fn version(&self) -> Result<String, String> {
        let out = self
            .cmd()
            .arg("version")
            .output()
            .await
            .map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()
            .unwrap_or_default()
            .to_string())
    }

    fn cmd(&self) -> Command {
        let mut c = Command::new(&self.xray);
        c.env("XRAY_LOCATION_ASSET", &self.assets)
            .kill_on_drop(true)
            .stdin(Stdio::null());
        #[cfg(windows)]
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        c
    }

    /// Validates `config` with `xray run -test`; only then replaces the active
    /// config and (re)starts the supervised process. Waits until `port` accepts
    /// connections so callers know the proxy actually works.
    pub async fn start(&self, config: &Value, port: u16) -> Result<(), String> {
        tokio::fs::create_dir_all(&self.dir)
            .await
            .map_err(|e| e.to_string())?;
        let next = self.dir.join("config.next.json");
        let active = self.dir.join("config.json");
        let bytes = serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?;
        tokio::fs::write(&next, bytes)
            .await
            .map_err(|e| e.to_string())?;

        let out = self
            .cmd()
            .args(["run", "-test", "-c"])
            .arg(&next)
            .output()
            .await
            .map_err(|e| format!("cannot run xray: {e}"))?;
        if !out.status.success() {
            let msg = String::from_utf8_lossy(&out.stdout).to_string()
                + &String::from_utf8_lossy(&out.stderr);
            return Err(format!("config rejected by xray:\n{}", tail(&msg, 12)));
        }

        self.stop().await;
        // An orphan from a run that died without cleanup would hold the port.
        let dir = self.dir.clone();
        let _ = tokio::task::spawn_blocking(move || kill_stale(&dir)).await;
        // Old core is gone (kill waits for exit): anything still listening on
        // the port is another program, and the readiness check below would
        // mistake it for ours.
        if port_in_use(port).await {
            return Err(format!("port {port} is already in use by another program"));
        }
        tokio::fs::rename(&next, &active)
            .await
            .map_err(|e| e.to_string())?;
        rotate_log(&self.log_path());
        rotate_log(&self.access_log_path());
        self.set(CoreStatus::Starting);

        let (tx, rx) = watch::channel(false);
        let handle = tokio::spawn(supervise(
            self.cmd_template(),
            active,
            self.dir.clone(),
            rx,
            self.status.clone(),
            self.on_status.clone(),
        ));
        *self.cancel.lock().await = Some((tx, handle));

        // Readiness: inbound port is listening.
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .is_ok()
            {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let log = std::fs::read_to_string(self.log_path()).unwrap_or_default();
        self.stop().await;
        Err(format!(
            "xray did not open port {port}:\n{}",
            tail(&log, 12)
        ))
    }

    fn cmd_template(&self) -> (PathBuf, PathBuf) {
        (self.xray.clone(), self.assets.clone())
    }

    pub async fn stop(&self) {
        if let Some((tx, handle)) = self.cancel.lock().await.take() {
            let _ = tx.send(true);
            let _ = tokio::time::timeout(Duration::from_secs(5), handle).await;
        }
        self.set(CoreStatus::Stopped);
    }
}

fn set_status(m: &Mutex<CoreStatus>, cb: &Arc<dyn Fn(CoreStatus) + Send + Sync>, s: CoreStatus) {
    let changed = {
        let mut cur = m.lock().unwrap();
        let changed = *cur != s;
        *cur = s.clone();
        changed
    };
    if changed {
        cb(s);
    }
}

async fn supervise(
    (xray, assets): (PathBuf, PathBuf),
    config: PathBuf,
    dir: PathBuf,
    mut cancel: watch::Receiver<bool>,
    status: Arc<Mutex<CoreStatus>>,
    cb: Arc<dyn Fn(CoreStatus) + Send + Sync>,
) {
    let (log, access_log, pid_file) = (
        dir.join(LOG_FILE),
        dir.join(ACCESS_LOG_FILE),
        dir.join(PID_FILE),
    );
    let mut backoff = Duration::from_secs(1);
    let mut attempt = 0u32;
    loop {
        let spawned = (|| {
            let f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log)?;
            let mut c = Command::new(&xray);
            c.args(["run", "-c"])
                .arg(&config)
                .env("XRAY_LOCATION_ASSET", &assets)
                .stdin(Stdio::null())
                .stdout(f.try_clone()?)
                .stderr(f)
                .kill_on_drop(true);
            #[cfg(windows)]
            c.creation_flags(0x0800_0000);
            c.spawn()
        })();

        let reason = match spawned {
            Ok(mut child) => {
                if let Some(pid) = child.id()
                    && let Err(e) = std::fs::write(&pid_file, pid.to_string())
                {
                    log::warn!("cannot write {}: {e}", pid_file.display());
                }
                set_status(
                    &status,
                    &cb,
                    CoreStatus::Running {
                        pid: child.id().unwrap_or(0),
                    },
                );
                let started = Instant::now();
                let mut trim = tokio::time::interval(TRIM_EVERY);
                trim.tick().await; // first tick is immediate
                loop {
                    tokio::select! {
                        _ = cancel.changed() => {
                            let _ = child.kill().await;
                            let _ = std::fs::remove_file(&pid_file);
                            return;
                        }
                        _ = trim.tick() => {
                            trim_log(&log);
                            trim_log(&access_log);
                        }
                        r = child.wait() => {
                            if started.elapsed() > Duration::from_secs(60) {
                                backoff = Duration::from_secs(1);
                                attempt = 0;
                            }
                            break match r {
                                Ok(st) => format!("xray exited ({st})"),
                                Err(e) => format!("wait failed: {e}"),
                            };
                        }
                    }
                }
            }
            Err(e) => format!("spawn failed: {e}"),
        };

        attempt += 1;
        log::warn!("{reason}; restarting in {backoff:?}");
        set_status(&status, &cb, CoreStatus::Restarting { attempt, reason });
        tokio::select! {
            _ = cancel.changed() => return,
            _ = tokio::time::sleep(backoff) => {}
        }
        backoff = (backoff * 2).min(Duration::from_secs(30));
    }
}

fn rotate_log(p: &Path) {
    if std::fs::metadata(p)
        .map(|m| m.len() > MAX_LOG)
        .unwrap_or(false)
    {
        let _ = std::fs::rename(p, p.with_extension("log.1"));
    }
}

/// Keeps a log that a running process appends to under `MAX_LOG`: copies it
/// to `*.log.1`, then truncates in place. Renaming would not work: Windows
/// refuses to rename an open file, and on Unix the writer would keep writing
/// to the renamed one. Writers use O_APPEND, so after truncation they continue
/// at the new end instead of leaving a hole.
fn trim_log(p: &Path) {
    if !std::fs::metadata(p).is_ok_and(|m| m.len() > MAX_LOG) {
        return;
    }
    let _ = std::fs::copy(p, p.with_extension("log.1"));
    if let Err(e) = std::fs::OpenOptions::new()
        .write(true)
        .open(p)
        .and_then(|f| f.set_len(0))
    {
        log::warn!("cannot trim {}: {e}", p.display());
    }
}

/// Kills an xray left running by a previous run of the app (see `PID_FILE`).
/// Blocking. Only a process whose command line is `xray run -c <dir>/config.json`
/// is killed, so a reused pid never takes down an unrelated program.
pub fn kill_stale(dir: &Path) {
    let pid_file = dir.join(PID_FILE);
    let Ok(s) = std::fs::read_to_string(&pid_file) else {
        return;
    };
    let config = dir.join("config.json");
    if let Ok(pid) = s.trim().parse::<u32>()
        && pid != 0
        && is_our_xray(pid, &config)
    {
        log::warn!("killing xray (pid {pid}) left running by a previous run");
        kill_pid(pid);
        // Wait for it to go away so its port is free for the next start.
        for _ in 0..30 {
            if !is_our_xray(pid, &config) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let _ = std::fs::remove_file(&pid_file);
}

/// Command line of a live process, args joined by spaces.
#[cfg(target_os = "linux")]
fn cmdline(pid: u32) -> Option<String> {
    let b = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    Some(String::from_utf8_lossy(&b).replace('\0', " "))
}

#[cfg(all(unix, not(target_os = "linux")))]
fn cmdline(pid: u32) -> Option<String> {
    let out = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "args="])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !s.is_empty()).then_some(s)
}

#[cfg(unix)]
fn is_our_xray(pid: u32, config: &Path) -> bool {
    cmdline(pid).is_some_and(|c| c.contains(" run ") && c.contains(&*config.to_string_lossy()))
}

#[cfg(unix)]
fn kill_pid(pid: u32) {
    let _ = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status();
}

/// Windows has no cheap way to read another process's command line, so the
/// image name is checked; the pid file itself is only ever written by us.
#[cfg(windows)]
fn is_our_xray(pid: u32, _config: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .creation_flags(0x0800_0000)
        .output()
        .is_ok_and(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_ascii_lowercase()
                .starts_with("\"xray.exe\"")
        })
}

#[cfg(windows)]
fn kill_pid(pid: u32) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .creation_flags(0x0800_0000)
        .status();
}

async fn port_in_use(port: u16) -> bool {
    matches!(
        tokio::time::timeout(
            Duration::from_millis(300),
            tokio::net::TcpStream::connect(("127.0.0.1", port))
        )
        .await,
        Ok(Ok(_))
    )
}

/// Last `max` bytes of a file, starting at a line boundary; "" if missing.
pub async fn read_tail(p: &Path, max: u64) -> String {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let Ok(mut f) = tokio::fs::File::open(p).await else {
        return String::new();
    };
    let len = f.metadata().await.map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(max);
    let mut buf = Vec::new();
    if f.seek(std::io::SeekFrom::Start(start)).await.is_err()
        || f.read_to_end(&mut buf).await.is_err()
    {
        return String::new();
    }
    let body = if start > 0 {
        // Drop the partial first line (may also be a split UTF-8 char).
        match buf.iter().position(|&b| b == b'\n') {
            Some(i) => &buf[i + 1..],
            None => &[][..],
        }
    } else {
        &buf[..]
    };
    String::from_utf8_lossy(body).into_owned()
}

pub fn tail(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Sidecar location: Tauri places `externalBin` next to the main executable.
pub fn bundled_xray() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let name = if cfg!(windows) { "xray.exe" } else { "xray" };
    let p = dir.join(name);
    p.exists().then_some(p)
}

#[cfg(test)]
pub fn find_bundled_xray_for_tests() -> Option<PathBuf> {
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("binaries")
        .join(format!("xray-{}{ext}", env!("TARGET_TRIPLE")));
    p.exists().then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "{}-core-{}-{name}",
            env!("APP_SLUG"),
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[tokio::test]
    async fn read_tail_starts_at_a_line() {
        let d = tmp("tail");
        let p = d.join("x.log");
        let line = "ёжик line\n"; // multi-byte, so a cut can split a char
        std::fs::write(&p, line.repeat(1000)).unwrap();
        let s = read_tail(&p, 105).await;
        assert!(!s.is_empty() && s.len() <= 105);
        assert!(s.lines().all(|l| l == "ёжик line"), "{s:?}");
        assert_eq!(read_tail(&p, 1 << 20).await, line.repeat(1000));
        assert_eq!(read_tail(&d.join("missing"), 10).await, "");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn trim_keeps_appending_writer_consistent() {
        let d = tmp("trim");
        let p = d.join("x.log");
        let mut w = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&p)
            .unwrap();
        let chunk = vec![b'a'; 64 * 1024];
        while std::fs::metadata(&p).unwrap().len() <= MAX_LOG {
            w.write_all(&chunk).unwrap();
        }
        trim_log(&p);
        assert!(std::fs::metadata(p.with_extension("log.1")).unwrap().len() > MAX_LOG);
        w.write_all(b"after\n").unwrap();
        let s = std::fs::read(&p).unwrap();
        assert_eq!(s, b"after\n", "writer continues at the new end, no hole");
        trim_log(&p); // under the limit: untouched
        assert_eq!(std::fs::read(&p).unwrap(), b"after\n");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A foreign listener on the port must fail `start`, not pass readiness.
    #[tokio::test]
    async fn start_refuses_a_taken_port() {
        let Some(xray) = find_bundled_xray_for_tests() else {
            eprintln!("xray binary not found, skipping");
            return;
        };
        let d = tmp("port");
        let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = other.local_addr().unwrap().port();
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
        let core = Core::new(xray, assets, d.clone(), |_| {});
        let cfg = serde_json::json!({
            "inbounds": [{ "listen": "127.0.0.1", "port": port, "protocol": "mixed" }],
            "outbounds": [{ "protocol": "freedom" }]
        });
        let err = core.start(&cfg, port).await.unwrap_err();
        assert!(err.contains("already in use"), "{err}");
        assert_eq!(core.status(), CoreStatus::Stopped);
        drop(other);
        // Free again: the same config now starts and is ready.
        core.start(&cfg, port).await.unwrap();
        assert!(matches!(core.status(), CoreStatus::Running { .. }));
        core.stop().await;
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Runs xray the way a crashed app would have left it: own config in
    /// `dir/config.json`, its pid in `dir/xray.pid`, nobody to kill it.
    #[cfg(unix)]
    fn orphan(xray: &Path, dir: &Path, port: u16) -> std::process::Child {
        let cfg = serde_json::json!({
            "inbounds": [{ "listen": "127.0.0.1", "port": port, "protocol": "mixed" }],
            "outbounds": [{ "protocol": "freedom" }]
        });
        let config = dir.join("config.json");
        std::fs::write(&config, cfg.to_string()).unwrap();
        let mut child = std::process::Command::new(xray)
            .args(["run", "-c"])
            .arg(&config)
            .env(
                "XRAY_LOCATION_ASSET",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("resources"),
            )
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        std::fs::write(dir.join(PID_FILE), child.id().to_string()).unwrap();
        for _ in 0..50 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return child;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = child.kill();
        let _ = child.wait();
        panic!("orphan xray did not open its port");
    }

    fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    /// A crashed run's xray keeps the port: the next start must kill it
    /// instead of failing with "port already in use".
    #[cfg(unix)]
    #[tokio::test]
    async fn start_replaces_an_orphaned_core() {
        let Some(xray) = find_bundled_xray_for_tests() else {
            eprintln!("xray binary not found, skipping");
            return;
        };
        let d = tmp("orphan");
        let port = free_port();
        let mut old = orphan(&xray, &d, port);
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
        let core = Core::new(xray, assets, d.clone(), |_| {});
        let cfg = serde_json::json!({
            "inbounds": [{ "listen": "127.0.0.1", "port": port, "protocol": "mixed" }],
            "outbounds": [{ "protocol": "freedom" }]
        });
        core.start(&cfg, port).await.unwrap();
        assert!(old.try_wait().unwrap().is_some(), "orphan was killed");
        let CoreStatus::Running { pid } = core.status() else {
            panic!("not running: {:?}", core.status());
        };
        let written = std::fs::read_to_string(d.join(PID_FILE)).unwrap();
        assert_eq!(written, pid.to_string(), "pid file tracks the new core");
        core.stop().await;
        assert!(
            !d.join(PID_FILE).exists(),
            "clean stop removes the pid file"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A pid file whose pid now belongs to another program (pid reuse after
    /// reboot) must not kill that program.
    #[cfg(unix)]
    #[test]
    fn kill_stale_spares_foreign_processes() {
        let d = tmp("foreign");
        let mut other = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        std::fs::write(d.join(PID_FILE), other.id().to_string()).unwrap();
        kill_stale(&d);
        assert!(other.try_wait().unwrap().is_none(), "foreign process alive");
        assert!(!d.join(PID_FILE).exists(), "stale pid file removed");
        other.kill().unwrap();
        let _ = other.wait();
        // Garbage or a dead pid: no panic, file removed.
        std::fs::write(d.join(PID_FILE), "nope").unwrap();
        kill_stale(&d);
        assert!(!d.join(PID_FILE).exists());
        kill_stale(&d); // no file at all
        let _ = std::fs::remove_dir_all(&d);
    }
}
