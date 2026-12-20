//! Cross-platform native shell interface (`Platform` trait + shared `Config`).

use std::path::PathBuf;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[derive(Debug, Clone)]
pub struct Config {
    pub title: String,
    pub app_id: String,
    pub version: String,
    pub width: f64,
    pub height: f64,
    pub min_width: f64,
    pub min_height: f64,
    /// `"unified"` (full-bleed transparent titlebar, default) or `"standard"`.
    pub titlebar: String,
    /// `"under-window"` (default), `"hud"`, `"sidebar"`, or `"none"`.
    pub vibrancy: String,
    pub web_dir: Option<PathBuf>,
    pub dev_url: Option<String>,
    pub host_url: Option<String>,
    pub host_token: Option<String>,
    pub remote_url: Option<String>,
    pub update_url: Option<String>,
    pub update_pubkey: Option<String>,
    pub inspector: bool,
    /// Automated test mode: allow `smokeDone` IPC and exit with error if timeout (ms) elapses.
    pub smoke_ms: Option<u64>,
}

pub fn run(config: Config) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::run(config)
    }
    #[cfg(target_os = "windows")]
    {
        windows::run(config)
    }
    #[cfg(target_os = "linux")]
    {
        linux::run(config)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = config;
        Err("mote-desktop: unsupported operating system".into())
    }
}

pub fn mime_for(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" | "cjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "webmanifest" => "application/manifest+json; charset=utf-8",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
