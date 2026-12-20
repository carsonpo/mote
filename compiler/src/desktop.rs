//! Desktop app packaging (`mote build --desktop`) and shell discovery (`mote dev --desktop`).

use crate::diag::json_str;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Locates the `mote-desktop` native shell binary, building it from `desktop/Cargo.toml`
/// automatically when running from a Mote repository checkout.
pub fn find_shell() -> Result<PathBuf, String> {
    if let Ok(explicit) = std::env::var("MOTE_DESKTOP_BIN") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Ok(p);
        }
    }
    let bin_name = if cfg!(target_os = "windows") { "mote-desktop.exe" } else { "mote-desktop" };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside = dir.join(bin_name);
            if beside.is_file() {
                return Ok(beside);
            }
        }
        // Walk up from `compiler/target/{debug,release}/mote` to find `<repo>/desktop/`.
        for anc in exe.ancestors() {
            let desktop_dir = anc.join("desktop");
            let cargo_toml = desktop_dir.join("Cargo.toml");
            if cargo_toml.is_file() {
                let built = desktop_dir.join("target").join("release").join(bin_name);
                if built.is_file() {
                    return Ok(built);
                }
                eprintln!("mote: building desktop shell ({})…", cargo_toml.display());
                let status = Command::new("cargo")
                    .args(["build", "--release", "--manifest-path"])
                    .arg(&cargo_toml)
                    .status()
                    .map_err(|e| format!("failed to run cargo for desktop shell: {e}"))?;
                if !status.success() {
                    return Err("building `desktop/` native shell failed".into());
                }
                if built.is_file() {
                    return Ok(built);
                }
            }
        }
    }
    let manifest_parent = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
    if let Some(repo) = manifest_parent {
        let built = repo.join("desktop").join("target").join("release").join(bin_name);
        if built.is_file() {
            return Ok(built);
        }
    }
    Err("could not find `mote-desktop` shell binary (build `desktop/` with `cargo build --release` or set MOTE_DESKTOP_BIN)".into())
}

/// Generates a 256-bit random hex token for authenticating the desktop WebView to its local host.
pub fn random_token() -> String {
    let mut buf = [0u8; 32];
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            let _ = f.read_exact(&mut buf);
        }
    }
    if buf.iter().all(|&b| b == 0) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        let mut s = now ^ ((std::process::id() as u128) << 64) ^ 0x9e37_79b9_7f4a_7c15_u128;
        for chunk in buf.chunks_mut(8) {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            chunk.copy_from_slice(&(s as u64).to_le_bytes());
        }
    }
    let mut hex = String::with_capacity(64);
    for b in buf {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

fn sanitize_name(title: &str) -> String {
    let clean: String = title.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_')).collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        "MoteApp".to_string()
    } else {
        trimmed.to_string()
    }
}

fn bundle_id(title: &str) -> String {
    let slug: String =
        title.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "app" } else { slug };
    format!("dev.mote.{slug}")
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Packages a macOS `.app` bundle at `<out>/<AppName>.app` containing the native shell,
/// `Info.plist`, `Resources/app.json`, `Resources/web/` (HTML + split route chunks + assets),
/// and `Resources/desktop/host[.js]` (or a compiled standalone host binary with `--standalone`).
pub fn package_macos(
    out: &Path,
    title: &str,
    web_files: &[(String, Vec<u8>)],
    desktop_host: Option<(&str, Option<&str>)>,
    remote: Option<&str>,
    standalone: bool,
) -> Result<PathBuf, String> {
    let shell = find_shell()?;
    let app_name = sanitize_name(title);
    let exec_name = app_name.replace(' ', "");
    let exec_name = if exec_name.is_empty() { "MoteApp".to_string() } else { exec_name };
    let bundle = out.join(format!("{app_name}.app"));
    let contents = bundle.join("Contents");
    let macos_dir = contents.join("MacOS");
    let resources = contents.join("Resources");
    let web_dir = resources.join("web");
    let desktop_dir = resources.join("desktop");

    if bundle.exists() {
        let _ = std::fs::remove_dir_all(&bundle);
    }
    std::fs::create_dir_all(&macos_dir)
        .and_then(|_| std::fs::create_dir_all(&web_dir))
        .map_err(|e| format!("can't create {}: {e}", bundle.display()))?;

    let bin_dst = macos_dir.join(&exec_name);
    std::fs::copy(&shell, &bin_dst).map_err(|e| format!("can't copy desktop shell to {}: {e}", bin_dst.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&bin_dst, std::fs::Permissions::from_mode(0o755));
    }

    let id = bundle_id(title);
    // Write macOS Retina AppIcon.icns from `icon-512.png` or `icon.png` (pure-Rust ICNS `ic09` wrapper).
    let icon_png = web_files
        .iter()
        .find(|(n, _)| n == "icon-512.png")
        .or_else(|| web_files.iter().find(|(n, _)| n == "icon.png"))
        .map(|(_, b)| b.as_slice());
    let has_icon = if let Some(png) = icon_png {
        let mut icns = Vec::with_capacity(png.len() + 16);
        let chunk_len = (png.len() + 8) as u32;
        let total_len = chunk_len + 8;
        icns.extend_from_slice(b"icns");
        icns.extend_from_slice(&total_len.to_be_bytes());
        icns.extend_from_slice(b"ic09");
        icns.extend_from_slice(&chunk_len.to_be_bytes());
        icns.extend_from_slice(png);
        std::fs::write(resources.join("AppIcon.icns"), icns).is_ok()
    } else {
        false
    };
    let icon_entry = if has_icon { "  <key>CFBundleIconFile</key>\n  <string>AppIcon</string>\n" } else { "" };
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>{name}</string>
  <key>CFBundleDisplayName</key>
  <string>{name}</string>
  <key>CFBundleExecutable</key>
  <string>{exec}</string>
  <key>CFBundleIdentifier</key>
  <string>{id}</string>
{icon_entry}  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>1.0.0</string>
  <key>CFBundleVersion</key>
  <string>1</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSAppTransportSecurity</key>
  <dict>
    <key>NSAllowsLocalNetworking</key>
    <true/>
  </dict>
</dict>
</plist>
"#,
        name = xml_esc(title),
        exec = xml_esc(&exec_name),
        id = xml_esc(&id),
    );
    std::fs::write(contents.join("Info.plist"), plist).map_err(|e| format!("can't write Info.plist: {e}"))?;

    let remote_field = match remote {
        Some(r) => format!(",\"remote\":{}", json_str(r)),
        None => String::new(),
    };
    let app_json = format!(
        "{{\"title\":{},\"appId\":{},\"width\":1120,\"height\":760{remote_field}}}\n",
        json_str(title),
        json_str(&id)
    );
    std::fs::write(resources.join("app.json"), app_json).map_err(|e| format!("can't write app.json: {e}"))?;

    for (name, bytes) in web_files {
        // Never copy server-only artifacts into the WebView web directory.
        if name.starts_with("server/") || name == "sw.js" {
            continue;
        }
        let dst = web_dir.join(name);
        if let Some(p) = dst.parent() {
            std::fs::create_dir_all(p).map_err(|e| format!("can't create {}: {e}", p.display()))?;
        }
        std::fs::write(&dst, bytes).map_err(|e| format!("can't write {}: {e}", dst.display()))?;
    }

    if let Some((host_js, host_map)) = desktop_host {
        std::fs::create_dir_all(&desktop_dir).map_err(|e| format!("can't create {}: {e}", desktop_dir.display()))?;
        let js_path = desktop_dir.join("host.js");
        std::fs::write(&js_path, host_js).map_err(|e| format!("can't write {}: {e}", js_path.display()))?;
        if let Some(map) = host_map {
            let _ = std::fs::write(desktop_dir.join("host.js.map"), map);
        }
        if standalone {
            let bin_out = desktop_dir.join("host");
            let status = Command::new("bun")
                .args(["build", "--compile"])
                .arg(&js_path)
                .arg("--outfile")
                .arg(&bin_out)
                .status()
                .map_err(|e| format!("`bun build --compile` failed to start: {e}"))?;
            if !status.success() {
                return Err("`bun build --compile` failed while building standalone desktop host".into());
            }
            let _ = std::fs::remove_file(&js_path);
        }
    }

    Ok(bundle)
}
