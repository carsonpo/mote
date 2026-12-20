//! Local desktop host supervisor: generates a per-launch 256-bit secret token,
//! spawns the Mote desktop host (`bun host.js --port 0` or standalone binary),
//! reads the bound `127.0.0.1:<port>` address, and tears down the host cleanly on exit.

use crate::json;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

static ACTIVE_HOST: Mutex<Option<HostProcess>> = Mutex::new(None);

pub fn set_active(proc: HostProcess) {
    if let Ok(mut guard) = ACTIVE_HOST.lock() {
        *guard = Some(proc);
    }
}

pub fn shutdown_active() {
    if let Ok(mut guard) = ACTIVE_HOST.lock() {
        if let Some(mut proc) = guard.take() {
            proc.shutdown();
        }
    }
}

pub struct HostProcess {
    pub url: String,
    pub token: String,
    child: Option<Child>,
    #[cfg(target_os = "windows")]
    job: usize,
}

impl HostProcess {
    pub fn spawn(host_path: &Path, app_id: &str) -> Result<Self, String> {
        let token = random_token()?;
        let data_dir = default_data_dir(app_id);
        let _ = std::fs::create_dir_all(&data_dir);

        let is_script = matches!(
            host_path.extension().and_then(|e| e.to_str()),
            Some("js" | "mjs" | "cjs" | "ts")
        );
        let mut cmd = if is_script {
            let bun = find_bun().ok_or_else(|| {
                "mote-desktop: could not find `bun` on PATH, ~/.bun/bin, or /opt/homebrew/bin"
                    .to_string()
            })?;
            let mut c = Command::new(bun);
            c.arg(host_path);
            c
        } else {
            Command::new(host_path)
        };

        cmd.args(["--port", "0"])
            .env("MOTE_DESKTOP_TOKEN", &token)
            .env("MOTE_DATA", &data_dir)
            .env("MOTE_PARENT_PID", std::process::id().to_string())
            .env(
                "MOTE_LOG",
                std::env::var("MOTE_LOG").unwrap_or_else(|_| "info".into()),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());

        // Linux kernel-level parent-death signal: guarantees child receives SIGTERM if shell crashes.
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::process::CommandExt;
            extern "C" {
                fn prctl(option: i32, arg2: usize, arg3: usize, arg4: usize, arg5: usize) -> i32;
            }
            unsafe {
                cmd.pre_exec(|| {
                    const PR_SET_PDEATHSIG: i32 = 1;
                    const SIGTERM: usize = 15;
                    let _ = prctl(PR_SET_PDEATHSIG, SIGTERM, 0, 0, 0);
                    Ok(())
                });
            }
        }

        let mut child = cmd.spawn().map_err(|e| {
            format!(
                "mote-desktop: failed to start host {}: {e}",
                host_path.display()
            )
        })?;

        // Windows Job Object guard: kills host immediately if shell process exits or crashes.
        #[cfg(target_os = "windows")]
        let job_handle = attach_windows_job(&child);

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "mote-desktop: host stdout unavailable".to_string())?;

        let (tx, rx) = mpsc::channel::<Result<String, String>>();
        std::thread::spawn(move || {
            let mut sent = false;
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(l) => {
                        if !sent {
                            if let Some(addr) = extract_listening_address(&l) {
                                let _ = tx.send(Ok(addr));
                                sent = true;
                                continue;
                            }
                        }
                        if !l.is_empty() {
                            eprintln!("[host] {l}");
                        }
                    }
                    Err(e) => {
                        if !sent {
                            let _ = tx.send(Err(format!("host stdout read error: {e}")));
                            sent = true;
                        }
                        break;
                    }
                }
            }
            if !sent {
                let _ = tx.send(Err(
                    "host exited before reporting its listening address".into()
                ));
            }
        });

        let url = match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Ok(addr)) => addr,
            Ok(Err(e)) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("mote-desktop: {e}"));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("mote-desktop: timed out waiting 15s for desktop host to start".into());
            }
        };

        Ok(HostProcess {
            url,
            token,
            child: Some(child),
            #[cfg(target_os = "windows")]
            job: job_handle,
        })
    }

    pub fn shutdown(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        #[cfg(unix)]
        {
            let _ = Command::new("kill")
                .args(["-TERM", &child.id().to_string()])
                .stderr(Stdio::null())
                .status();
            for _ in 0..150 {
                if !matches!(child.try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        #[cfg(target_os = "windows")]
        if self.job != 0 {
            extern "system" {
                fn CloseHandle(h: usize) -> i32;
            }
            unsafe {
                let _ = CloseHandle(self.job);
            }
            self.job = 0;
        }
    }
}

#[cfg(target_os = "windows")]
fn attach_windows_job(child: &Child) -> usize {
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    struct IoCounters {
        _data: [u64; 6],
    }
    #[repr(C)]
    struct BasicLimitInfo {
        per_proc_time: i64,
        per_job_time: i64,
        limit_flags: u32,
        min_ws: usize,
        max_ws: usize,
        active_limit: u32,
        affinity: usize,
        priority: u32,
        sched_class: u32,
    }
    #[repr(C)]
    struct ExtLimitInfo {
        basic: BasicLimitInfo,
        io: IoCounters,
        proc_mem: usize,
        job_mem: usize,
        peak_proc_mem: usize,
        peak_job_mem: usize,
    }
    extern "system" {
        fn CreateJobObjectW(attrs: *const core::ffi::c_void, name: *const u16) -> usize;
        fn SetInformationJobObject(
            job: usize,
            class: u32,
            info: *const core::ffi::c_void,
            len: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: usize, proc_handle: usize) -> i32;
        fn CloseHandle(h: usize) -> i32;
    }
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job == 0 {
            return 0;
        }
        let mut info: ExtLimitInfo = std::mem::zeroed();
        // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x2000
        info.basic.limit_flags = 0x2000;
        // JobObjectExtendedLimitInformation = 9
        let ok = SetInformationJobObject(
            job,
            9,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<ExtLimitInfo>() as u32,
        );
        if ok != 0 && AssignProcessToJobObject(job, child.as_raw_handle() as usize) != 0 {
            return job;
        }
        let _ = CloseHandle(job);
        0
    }
}

impl Drop for HostProcess {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn extract_listening_address(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    let val = json::parse(trimmed).ok()?;
    if val.get("kind").and_then(|v| v.as_str()) == Some("listening")
        || val.get("event").and_then(|v| v.as_str()) == Some("listening")
        || val.get("what").and_then(|v| v.as_str()) == Some("listening")
        || trimmed.contains("\"listening\"")
    {
        if let Some(addr) = val.get("address").and_then(|v| v.as_str()) {
            if addr.starts_with("http://127.0.0.1:") {
                return Some(addr.to_string());
            }
        }
    }
    None
}

fn random_token() -> Result<String, String> {
    let mut buf = [0u8; 32];
    #[cfg(unix)]
    {
        use std::io::Read;
        let mut f = std::fs::File::open("/dev/urandom")
            .map_err(|e| format!("failed to open /dev/urandom: {e}"))?;
        f.read_exact(&mut buf)
            .map_err(|e| format!("failed to read random token: {e}"))?;
    }
    #[cfg(not(unix))]
    {
        // Fallback entropy for non-Unix platforms (Windows will use BCryptGenRandom in Phase C).
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let pid = std::process::id() as u128;
        let mut s = now ^ (pid << 64) ^ 0x9e37_79b9_7f4a_7c15_u128;
        for chunk in buf.chunks_mut(8) {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            chunk.copy_from_slice(&(s as u64).to_le_bytes());
        }
    }
    let mut hex = String::with_capacity(64);
    for b in buf {
        hex.push_str(&format!("{b:02x}"));
    }
    Ok(hex)
}

fn default_data_dir(app_id: &str) -> PathBuf {
    let safe: String = app_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let safe = if safe.is_empty() {
        "mote-app".to_string()
    } else {
        safe
    };
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library/Application Support")
                .join(safe);
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join(safe);
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".local/share").join(safe);
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join(safe);
        }
    }
    std::env::temp_dir().join(format!("mote-data-{safe}"))
}

fn find_bun() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("MOTE_BUN") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let cand = dir.join("bun");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let mut candidates = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(PathBuf::from(&home).join(".bun/bin/bun"));
        candidates.push(PathBuf::from(&home).join(".local/bin/bun"));
    }
    candidates.push(PathBuf::from("/opt/homebrew/bin/bun"));
    candidates.push(PathBuf::from("/usr/local/bin/bun"));
    candidates.into_iter().find(|p| p.is_file())
}
