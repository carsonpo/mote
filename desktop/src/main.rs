//! `mote-desktop`: thin native desktop shell for Mote apps.
//!
//! Launches either from a packaged `.app` bundle (auto-discovering `../Resources/app.json`,
//! `../Resources/web/`, and `../Resources/desktop/host[.js]`) or via explicit CLI flags
//! from `mote dev --desktop` / tests.

mod host;
mod json;
mod platform;
mod updater;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut title = String::from("Mote");
    let mut app_id = String::new();
    let mut version = String::from("1.0.0");
    let mut width = 1120.0_f64;
    let mut height = 760.0_f64;
    let mut min_width = 640.0_f64;
    let mut min_height = 440.0_f64;
    let mut titlebar = String::from("unified");
    let mut vibrancy = String::from("under-window");
    let mut web_dir: Option<PathBuf> = None;
    let mut dev_url: Option<String> = None;
    let mut host_path: Option<PathBuf> = None;
    let mut host_url: Option<String> = None;
    let mut host_token: Option<String> = None;
    let mut remote_url: Option<String> = None;
    let mut update_url: Option<String> = None;
    let mut update_pubkey: Option<String> = None;
    let mut inspector = false;
    let mut smoke_ms: Option<u64> = None;

    // Auto-discover bundle resources across macOS (.app/Contents/Resources), Windows (./resources), and Linux (../share/...).
    if let Ok(exe) = std::env::current_exe() {
        let mut candidates = Vec::new();
        if let Some(p) = exe.parent() {
            candidates.push(p.join("resources"));
            if let Some(pp) = p.parent() {
                candidates.push(pp.join("Resources"));
                candidates.push(pp.join("share"));
                if let Some(stem) = exe.file_stem().and_then(|s| s.to_str()) {
                    candidates.push(pp.join("share").join(stem.to_ascii_lowercase()));
                }
            }
        }
        if let Some(resources) = candidates
            .into_iter()
            .find(|d| d.join("app.json").is_file())
        {
            if let Ok(raw) = std::fs::read_to_string(resources.join("app.json")) {
                if let Ok(val) = json::parse(&raw) {
                    if let Some(t) = val.get("title").and_then(|v| v.as_str()) {
                        title = t.to_string();
                    }
                    if let Some(id) = val.get("appId").and_then(|v| v.as_str()) {
                        app_id = id.to_string();
                    }
                    if let Some(ver) = val.get("version").and_then(|v| v.as_str()) {
                        if !ver.is_empty() {
                            version = ver.to_string();
                        }
                    }
                    if let Some(w) = val.get("width").and_then(|v| v.as_f64()) {
                        width = w;
                    }
                    if let Some(h) = val.get("height").and_then(|v| v.as_f64()) {
                        height = h;
                    }
                    if let Some(mw) = val.get("minWidth").and_then(|v| v.as_f64()) {
                        min_width = mw;
                    }
                    if let Some(mh) = val.get("minHeight").and_then(|v| v.as_f64()) {
                        min_height = mh;
                    }
                    if let Some(tb) = val.get("titlebar").and_then(|v| v.as_str()) {
                        if !tb.is_empty() {
                            titlebar = tb.to_string();
                        }
                    }
                    if let Some(vb) = val.get("vibrancy").and_then(|v| v.as_str()) {
                        if !vb.is_empty() {
                            vibrancy = vb.to_string();
                        }
                    }
                    if let Some(r) = val.get("remote").and_then(|v| v.as_str()) {
                        if !r.is_empty() {
                            remote_url = Some(r.to_string());
                        }
                    }
                    if let Some(u) = val.get("updateUrl").and_then(|v| v.as_str()) {
                        if !u.is_empty() {
                            update_url = Some(u.to_string());
                        }
                    }
                    if let Some(pk) = val.get("updatePubkey").and_then(|v| v.as_str()) {
                        if !pk.is_empty() {
                            update_pubkey = Some(pk.to_string());
                        }
                    }
                }
            }
            let bundled_web = resources.join("web");
            if bundled_web.is_dir() {
                web_dir = Some(bundled_web);
            }
            let bin_name = if cfg!(target_os = "windows") {
                "host.exe"
            } else {
                "host"
            };
            let bundled_bin = resources.join("desktop").join(bin_name);
            let bundled_js = resources.join("desktop").join("host.js");
            if bundled_bin.is_file() {
                host_path = Some(bundled_bin);
            } else if bundled_js.is_file() {
                host_path = Some(bundled_js);
            }
        }
    }

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--title" if i + 1 < args.len() => {
                title = args[i + 1].clone();
                i += 2;
            }
            "--app-id" if i + 1 < args.len() => {
                app_id = args[i + 1].clone();
                i += 2;
            }
            "--width" if i + 1 < args.len() => {
                if let Ok(w) = args[i + 1].parse() {
                    width = w;
                }
                i += 2;
            }
            "--height" if i + 1 < args.len() => {
                if let Ok(h) = args[i + 1].parse() {
                    height = h;
                }
                i += 2;
            }
            "--web" if i + 1 < args.len() => {
                web_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--dev-url" if i + 1 < args.len() => {
                dev_url = Some(args[i + 1].clone());
                i += 2;
            }
            "--host" if i + 1 < args.len() => {
                host_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--host-url" if i + 1 < args.len() => {
                host_url = Some(args[i + 1].clone());
                i += 2;
            }
            "--host-token" if i + 1 < args.len() => {
                host_token = Some(args[i + 1].clone());
                i += 2;
            }
            "--remote" if i + 1 < args.len() => {
                remote_url = Some(args[i + 1].clone());
                i += 2;
            }
            "--inspector" => {
                inspector = true;
                i += 1;
            }
            "--smoke" if i + 1 < args.len() => {
                if let Ok(ms) = args[i + 1].parse() {
                    smoke_ms = Some(ms);
                }
                i += 2;
            }
            "--help" | "-h" => {
                println!(
                    "mote-desktop: native shell for Mote desktop apps\n\
                     \n\
                     Flags:\n\
                       --web <dir>          directory containing index.html & assets (served as mote://app/)\n\
                       --dev-url <url>      load from mote dev HTTP server instead of mote://app/\n\
                       --host <path>        desktop/host.js (or compiled binary) to supervise\n\
                       --host-url <url>     pre-started local host URL (used by mote dev --desktop)\n\
                       --host-token <tok>   pre-started local host token\n\
                       --remote <url>       remote server URL for hybrid desktop+cloud apps\n\
                       --title <title>      window title\n\
                       --width <n>          window width (default 1120)\n\
                       --height <n>         window height (default 760)\n\
                       --app-id <id>        app identifier for OS data folder\n\
                       --inspector          enable Web Inspector\n"
                );
                return ExitCode::SUCCESS;
            }
            other => {
                // macOS LaunchServices sometimes passes `-psn_0_...` on double-click; ignore safely.
                if other.starts_with("-psn_") {
                    i += 1;
                    continue;
                }
                eprintln!("mote-desktop: unknown argument `{other}`");
                return ExitCode::from(2);
            }
        }
    }

    if app_id.is_empty() {
        app_id = title.clone();
    }
    if dev_url.is_none() && web_dir.is_none() {
        eprintln!("mote-desktop: pass --web <dir> or --dev-url <url> (or run inside a packaged .app bundle)");
        return ExitCode::from(2);
    }

    // Spawn the local desktop host if a host script/binary is configured and none was pre-started.
    if host_url.is_none() {
        if let Some(hp) = &host_path {
            match host::HostProcess::spawn(hp, &app_id) {
                Ok(proc) => {
                    host_url = Some(proc.url.clone());
                    host_token = Some(proc.token.clone());
                    host::set_active(proc);
                }
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::FAILURE;
                }
            }
        }
    }

    let cfg = platform::Config {
        title,
        app_id,
        version,
        width,
        height,
        min_width,
        min_height,
        titlebar,
        vibrancy,
        web_dir,
        dev_url,
        host_url,
        host_token,
        remote_url,
        update_url,
        update_pubkey,
        inspector,
        smoke_ms,
    };

    let result = platform::run(cfg);
    host::shutdown_active();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
