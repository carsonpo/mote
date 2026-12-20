//! Desktop app packaging (`mote build --desktop`), `mote.toml [desktop]` config parsing,
//! cross-platform bundle generation (macOS `.app`/`.dmg`/codesign, Windows `.exe`/NSIS/MSIX,
//! Linux `.AppDir`/`.AppImage`/`.deb`), shell discovery (`mote dev --desktop`), and signed
//! update manifest generation (`mote sign-update`).

use crate::diag::json_str;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Parsed `[desktop]` settings from `mote.toml`.
#[derive(Debug, Clone)]
pub struct DesktopConfig {
    pub identifier: Option<String>,
    pub version: String,
    pub width: u32,
    pub height: u32,
    pub min_width: u32,
    pub min_height: u32,
    /// `"unified"` (full-bleed transparent titlebar, default) or `"standard"`.
    pub titlebar: String,
    /// `"under-window"` (default), `"hud"`, `"sidebar"`, or `"none"`.
    pub vibrancy: String,
    /// Optional deep-link URL scheme (e.g. `"motedesk"` -> `motedesk://...`).
    pub scheme: Option<String>,
    pub update_url: Option<String>,
    pub update_pubkey: Option<String>,
    pub sign_identity: Option<String>,
    pub entitlements: Option<PathBuf>,
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            identifier: None,
            version: "1.0.0".into(),
            width: 1120,
            height: 760,
            min_width: 640,
            min_height: 440,
            titlebar: "unified".into(),
            vibrancy: "under-window".into(),
            scheme: None,
            update_url: None,
            update_pubkey: None,
            sign_identity: None,
            entitlements: None,
        }
    }
}

/// Packaging options for `mote build --desktop`.
#[derive(Debug, Clone, Default)]
pub struct PackageOpts<'a> {
    pub target: Option<&'a str>,
    pub remote: Option<&'a str>,
    pub standalone: bool,
    pub dmg: bool,
    pub sign: Option<&'a str>,
    pub notarize: Option<&'a str>,
}

/// Reads optional `[desktop]` settings from the nearest `mote.toml` at or above `entry`.
pub fn load_config(entry: &Path) -> DesktopConfig {
    let mut cfg = DesktopConfig::default();
    let start = if entry.is_dir() { entry } else { entry.parent().unwrap_or(Path::new(".")) };
    let Some(toml_path) = start.ancestors().map(|d| d.join("mote.toml")).find(|p| p.is_file()) else {
        return cfg;
    };
    let Ok(text) = std::fs::read_to_string(&toml_path) else {
        return cfg;
    };
    let toml_dir = toml_path.parent().unwrap_or(Path::new("."));
    let mut in_desktop = false;
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_desktop = line == "[desktop]";
            continue;
        }
        if !in_desktop {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let key = k.trim();
        let val = v.trim();
        let unquoted = val
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| val.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')));
        match key {
            "identifier" | "id" => {
                if let Some(s) = unquoted {
                    if !s.is_empty() {
                        cfg.identifier = Some(s.to_string());
                    }
                }
            }
            "version" => {
                if let Some(s) = unquoted {
                    if !s.is_empty() {
                        cfg.version = s.to_string();
                    }
                }
            }
            "width" => {
                if let Ok(n) = val.parse::<u32>() {
                    cfg.width = n;
                }
            }
            "height" => {
                if let Ok(n) = val.parse::<u32>() {
                    cfg.height = n;
                }
            }
            "min_width" => {
                if let Ok(n) = val.parse::<u32>() {
                    cfg.min_width = n;
                }
            }
            "min_height" => {
                if let Ok(n) = val.parse::<u32>() {
                    cfg.min_height = n;
                }
            }
            "titlebar" => {
                if let Some(s) = unquoted {
                    cfg.titlebar = s.to_string();
                }
            }
            "vibrancy" => {
                if let Some(s) = unquoted {
                    cfg.vibrancy = s.to_string();
                }
            }
            "scheme" => {
                if let Some(s) = unquoted {
                    if !s.is_empty() {
                        cfg.scheme = Some(s.to_string());
                    }
                }
            }
            "update_url" => {
                if let Some(s) = unquoted {
                    if !s.is_empty() {
                        cfg.update_url = Some(s.to_string());
                    }
                }
            }
            "update_pubkey" => {
                if let Some(s) = unquoted {
                    if !s.is_empty() {
                        cfg.update_pubkey = Some(s.to_string());
                    }
                }
            }
            "sign_identity" => {
                if let Some(s) = unquoted {
                    if !s.is_empty() {
                        cfg.sign_identity = Some(s.to_string());
                    }
                }
            }
            "entitlements" => {
                if let Some(s) = unquoted {
                    if !s.is_empty() {
                        cfg.entitlements = Some(toml_dir.join(s));
                    }
                }
            }
            _ => {}
        }
    }
    cfg
}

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

fn bundle_id(title: &str, cfg: &DesktopConfig) -> String {
    if let Some(id) = &cfg.identifier {
        return id.clone();
    }
    let slug: String =
        title.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "app" } else { slug };
    format!("dev.mote.{slug}")
}

fn slug_of(title: &str) -> String {
    let s: String =
        title.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let s = s.trim_matches('-');
    if s.is_empty() {
        "mote-app".into()
    } else {
        s.into()
    }
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn build_app_json(title: &str, id: &str, cfg: &DesktopConfig, remote: Option<&str>) -> String {
    let mut fields = vec![
        format!("\"title\":{}", json_str(title)),
        format!("\"appId\":{}", json_str(id)),
        format!("\"version\":{}", json_str(&cfg.version)),
        format!("\"width\":{}", cfg.width),
        format!("\"height\":{}", cfg.height),
        format!("\"minWidth\":{}", cfg.min_width),
        format!("\"minHeight\":{}", cfg.min_height),
        format!("\"titlebar\":{}", json_str(&cfg.titlebar)),
        format!("\"vibrancy\":{}", json_str(&cfg.vibrancy)),
    ];
    if let Some(r) = remote {
        fields.push(format!("\"remote\":{}", json_str(r)));
    }
    if let Some(u) = &cfg.update_url {
        fields.push(format!("\"updateUrl\":{}", json_str(u)));
    }
    if let Some(pk) = &cfg.update_pubkey {
        fields.push(format!("\"updatePubkey\":{}", json_str(pk)));
    }
    format!("{{{}}}\n", fields.join(","))
}

fn write_web_and_host(
    web_dir: &Path,
    desktop_dir: &Path,
    web_files: &[(String, Vec<u8>)],
    desktop_host: Option<(&str, Option<&str>)>,
    standalone: bool,
    target_is_windows: bool,
) -> Result<(), String> {
    std::fs::create_dir_all(web_dir).map_err(|e| format!("can't create {}: {e}", web_dir.display()))?;
    for (name, bytes) in web_files {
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
        std::fs::create_dir_all(desktop_dir).map_err(|e| format!("can't create {}: {e}", desktop_dir.display()))?;
        let js_path = desktop_dir.join("host.js");
        std::fs::write(&js_path, host_js).map_err(|e| format!("can't write {}: {e}", js_path.display()))?;
        if let Some(map) = host_map {
            let _ = std::fs::write(desktop_dir.join("host.js.map"), map);
        }
        if standalone {
            let bin_out = desktop_dir.join(if target_is_windows { "host.exe" } else { "host" });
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
    Ok(())
}

/// Unified desktop packaging dispatcher (`macos`, `windows`, or `linux`).
pub fn package_desktop(
    entry: &Path,
    out: &Path,
    title: &str,
    web_files: &[(String, Vec<u8>)],
    desktop_host: Option<(&str, Option<&str>)>,
    opts: &PackageOpts<'_>,
) -> Result<(PathBuf, Vec<String>), String> {
    let cfg = load_config(entry);
    let target = opts.target.unwrap_or(if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    });
    match target {
        "macos" | "darwin" | "mac" => package_macos(out, title, web_files, desktop_host, &cfg, opts),
        "windows" | "win" | "win32" => package_windows(out, title, web_files, desktop_host, &cfg, opts),
        "linux" => package_linux(out, title, web_files, desktop_host, &cfg, opts),
        other => Err(format!("unknown --target `{other}` (use macos, windows, or linux)")),
    }
}

/// Packages a macOS `.app` bundle, optionally code-signs/notarizes it, and optionally wraps it in a `.dmg`.
pub fn package_macos(
    out: &Path,
    title: &str,
    web_files: &[(String, Vec<u8>)],
    desktop_host: Option<(&str, Option<&str>)>,
    cfg: &DesktopConfig,
    opts: &PackageOpts<'_>,
) -> Result<(PathBuf, Vec<String>), String> {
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

    let id = bundle_id(title, cfg);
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
    let url_types = match &cfg.scheme {
        Some(sc) => format!(
            "  <key>CFBundleURLTypes</key>\n  <array>\n    <dict>\n      <key>CFBundleURLName</key>\n      <string>{}</string>\n      <key>CFBundleURLSchemes</key>\n      <array>\n        <string>{}</string>\n      </array>\n    </dict>\n  </array>\n",
            xml_esc(&id),
            xml_esc(sc)
        ),
        None => String::new(),
    };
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
{icon_entry}{url_types}  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>{ver}</string>
  <key>CFBundleVersion</key>
  <string>{ver}</string>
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
        ver = xml_esc(&cfg.version),
    );
    std::fs::write(contents.join("Info.plist"), plist).map_err(|e| format!("can't write Info.plist: {e}"))?;

    let app_json = build_app_json(title, &id, cfg, opts.remote);
    std::fs::write(resources.join("app.json"), app_json).map_err(|e| format!("can't write app.json: {e}"))?;

    write_web_and_host(&web_dir, &desktop_dir, web_files, desktop_host, opts.standalone, false)?;

    let mut notes = vec![format!("launch it with: open {}", bundle.display())];

    // Optional macOS code signing (`--sign <identity>` or `mote.toml [desktop].sign_identity`).
    let sign_id = opts.sign.or(cfg.sign_identity.as_deref());
    if let Some(identity) = sign_id {
        let mut cmd = Command::new("codesign");
        cmd.args(["--deep", "--force", "--options", "runtime", "--sign", identity]);
        if identity != "-" {
            cmd.arg("--timestamp");
        }
        if let Some(ent) = &cfg.entitlements {
            cmd.arg("--entitlements").arg(ent);
        }
        cmd.arg(&bundle);
        let status = cmd.status().map_err(|e| format!("`codesign` failed to start: {e}"))?;
        if !status.success() {
            return Err(format!("`codesign` failed for identity `{identity}`"));
        }
        notes.push(format!("code-signed with identity `{identity}`"));
    }

    // Optional macOS `.dmg` disk image (`--dmg`).
    if opts.dmg {
        let dmg_name = format!("{app_name}-{}.dmg", cfg.version);
        let dmg_path = out.join(&dmg_name);
        let stage = out.join(".dmg-stage");
        let _ = std::fs::remove_dir_all(&stage);
        let _ = std::fs::remove_file(&dmg_path);
        std::fs::create_dir_all(&stage).map_err(|e| format!("can't create dmg staging dir: {e}"))?;
        let cp = Command::new("cp")
            .args(["-R"])
            .arg(&bundle)
            .arg(stage.join(format!("{app_name}.app")))
            .status()
            .map_err(|e| format!("failed to stage .app for .dmg: {e}"))?;
        if !cp.success() {
            let _ = std::fs::remove_dir_all(&stage);
            return Err("copying .app into .dmg staging failed".into());
        }
        #[cfg(unix)]
        {
            let _ = std::os::unix::fs::symlink("/Applications", stage.join("Applications"));
        }
        let hdi = Command::new("hdiutil")
            .args(["create", "-volname", title, "-srcfolder"])
            .arg(&stage)
            .args(["-ov", "-format", "UDZO"])
            .arg(&dmg_path)
            .status()
            .map_err(|e| format!("`hdiutil` failed to start: {e}"))?;
        let _ = std::fs::remove_dir_all(&stage);
        if !hdi.success() {
            return Err("`hdiutil create` failed while building .dmg".into());
        }
        if let Some(identity) = sign_id {
            if identity != "-" {
                let _ = Command::new("codesign")
                    .args(["--force", "--timestamp", "--sign", identity])
                    .arg(&dmg_path)
                    .status();
            }
        }
        notes.push(format!("disk image: {}", dmg_path.display()));
        if let Some(profile) = opts.notarize {
            let sub = Command::new("xcrun")
                .args(["notarytool", "submit"])
                .arg(&dmg_path)
                .args(["--keychain-profile", profile, "--wait"])
                .status()
                .map_err(|e| format!("`xcrun notarytool` failed to start: {e}"))?;
            if !sub.success() {
                return Err(format!("notarization failed for keychain profile `{profile}`"));
            }
            let _ = Command::new("xcrun").args(["stapler", "staple"]).arg(&dmg_path).status();
            notes.push(format!("notarized & stapled via profile `{profile}`"));
        }
    }

    Ok((bundle, notes))
}

/// Packages a Windows desktop bundle directory (`<AppName>-windows/`) containing the executable
/// (when built on Windows or `MOTE_DESKTOP_WIN_BIN` is set), `resources/`, an NSIS `installer.nsi`,
/// and an MSIX `AppxManifest.xml`.
pub fn package_windows(
    out: &Path,
    title: &str,
    web_files: &[(String, Vec<u8>)],
    desktop_host: Option<(&str, Option<&str>)>,
    cfg: &DesktopConfig,
    opts: &PackageOpts<'_>,
) -> Result<(PathBuf, Vec<String>), String> {
    let app_name = sanitize_name(title);
    let exec_name = app_name.replace(' ', "");
    let exec_name = if exec_name.is_empty() { "MoteApp".to_string() } else { exec_name };
    let id = bundle_id(title, cfg);
    let root = out.join(format!("{app_name}-windows"));
    let resources = root.join("resources");
    let web_dir = resources.join("web");
    let desktop_dir = resources.join("desktop");

    if root.exists() {
        let _ = std::fs::remove_dir_all(&root);
    }
    std::fs::create_dir_all(&web_dir).map_err(|e| format!("can't create {}: {e}", root.display()))?;

    let mut notes = Vec::new();
    let win_shell = std::env::var("MOTE_DESKTOP_WIN_BIN")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| if cfg!(target_os = "windows") { find_shell().ok() } else { None });
    if let Some(shell) = win_shell {
        let exe_dst = root.join(format!("{exec_name}.exe"));
        std::fs::copy(&shell, &exe_dst).map_err(|e| format!("can't copy Windows shell: {e}"))?;
        notes.push(format!("executable: {}", exe_dst.display()));
    } else {
        notes.push(format!(
            "cross-staged on non-Windows host: copy `mote-desktop.exe` to {}/{exec_name}.exe (or set MOTE_DESKTOP_WIN_BIN)",
            root.display()
        ));
    }

    let app_json = build_app_json(title, &id, cfg, opts.remote);
    std::fs::write(resources.join("app.json"), app_json).map_err(|e| format!("can't write app.json: {e}"))?;
    write_web_and_host(&web_dir, &desktop_dir, web_files, desktop_host, opts.standalone, true)?;

    // Write ready-to-build NSIS installer script (`installer.nsi`).
    let proto_reg = match &cfg.scheme {
        Some(sc) => format!(
            "  WriteRegStr HKCU \"Software\\Classes\\{sc}\" \"\" \"URL:{title} Protocol\"\n  WriteRegStr HKCU \"Software\\Classes\\{sc}\" \"URL Protocol\" \"\"\n  WriteRegStr HKCU \"Software\\Classes\\{sc}\\shell\\open\\command\" \"\" '\"$INSTDIR\\{exec_name}.exe\" \"%1\"'\n"
        ),
        None => String::new(),
    };
    let nsi = format!(
        r#"!define APP_NAME "{title}"
!define EXEC_NAME "{exec_name}.exe"
!define VERSION "{ver}"
Name "${{APP_NAME}}"
OutFile "{app_name}-${{VERSION}}-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\{app_name}"
RequestExecutionLevel user
Section "Install"
  SetOutPath "$INSTDIR"
  File /r "*.*"
  CreateShortcut "$SMPROGRAMS\${{APP_NAME}}.lnk" "$INSTDIR\${{EXEC_NAME}}"
{proto_reg}  WriteUninstaller "$INSTDIR\Uninstall.exe"
SectionEnd
Section "Uninstall"
  Delete "$SMPROGRAMS\${{APP_NAME}}.lnk"
  RMDir /r "$INSTDIR"
SectionEnd
"#,
        ver = cfg.version
    );
    std::fs::write(root.join("installer.nsi"), nsi).map_err(|e| format!("can't write installer.nsi: {e}"))?;

    // Write MSIX `AppxManifest.xml`.
    let appx = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities">
  <Identity Name="{id}" Publisher="CN=Mote" Version="{ver}.0" />
  <Properties>
    <DisplayName>{name}</DisplayName>
    <PublisherDisplayName>Mote</PublisherDisplayName>
    <Logo>resources\web\icon.png</Logo>
  </Properties>
  <Resources><Resource Language="en-us" /></Resources>
  <Dependencies><TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0" /></Dependencies>
  <Capabilities><rescap:Capability Name="runFullTrust" /></Capabilities>
  <Applications>
    <Application Id="App" Executable="{exec}.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="{name}" Description="{name}" BackgroundColor="transparent" Square150x150Logo="resources\web\icon.png" Square44x44Logo="resources\web\icon.png" />
    </Application>
  </Applications>
</Package>
"#,
        id = xml_esc(&id),
        ver = xml_esc(&cfg.version),
        name = xml_esc(title),
        exec = xml_esc(&exec_name),
    );
    std::fs::write(root.join("AppxManifest.xml"), appx).map_err(|e| format!("can't write AppxManifest.xml: {e}"))?;
    notes.push(format!("installer scripts: installer.nsi (NSIS) and AppxManifest.xml (MSIX)"));

    Ok((root, notes))
}

/// Packages a Linux `.AppDir` (plus `.AppImage` when `appimagetool` is installed) and `.deb` metadata.
pub fn package_linux(
    out: &Path,
    title: &str,
    web_files: &[(String, Vec<u8>)],
    desktop_host: Option<(&str, Option<&str>)>,
    cfg: &DesktopConfig,
    opts: &PackageOpts<'_>,
) -> Result<(PathBuf, Vec<String>), String> {
    let app_name = sanitize_name(title);
    let slug = slug_of(title);
    let id = bundle_id(title, cfg);
    let appdir = out.join(format!("{app_name}.AppDir"));
    let usr_bin = appdir.join("usr").join("bin");
    let share = appdir.join("usr").join("share").join(&slug);
    let web_dir = share.join("web");
    let desktop_dir = share.join("desktop");

    if appdir.exists() {
        let _ = std::fs::remove_dir_all(&appdir);
    }
    std::fs::create_dir_all(&usr_bin)
        .and_then(|_| std::fs::create_dir_all(&web_dir))
        .map_err(|e| format!("can't create {}: {e}", appdir.display()))?;

    let mut notes = Vec::new();
    let linux_shell = std::env::var("MOTE_DESKTOP_LINUX_BIN")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| if cfg!(target_os = "linux") { find_shell().ok() } else { None });
    if let Some(shell) = linux_shell {
        let bin_dst = usr_bin.join(&slug);
        std::fs::copy(&shell, &bin_dst).map_err(|e| format!("can't copy Linux shell: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&bin_dst, std::fs::Permissions::from_mode(0o755));
        }
    } else {
        notes.push(format!(
            "cross-staged on non-Linux host: copy Linux `mote-desktop` to {}/usr/bin/{slug} (or set MOTE_DESKTOP_LINUX_BIN)",
            appdir.display()
        ));
    }

    let app_json = build_app_json(title, &id, cfg, opts.remote);
    std::fs::write(share.join("app.json"), app_json).map_err(|e| format!("can't write app.json: {e}"))?;
    write_web_and_host(&web_dir, &desktop_dir, web_files, desktop_host, opts.standalone, false)?;

    // Copy icon.png to AppDir root for AppImage / desktop entry.
    if let Some((_, png)) =
        web_files.iter().find(|(n, _)| n == "icon-512.png").or_else(|| web_files.iter().find(|(n, _)| n == "icon.png"))
    {
        let _ = std::fs::write(appdir.join(format!("{slug}.png")), png);
        let _ = std::fs::write(appdir.join(".DirIcon"), png);
    }

    let mime_line = match &cfg.scheme {
        Some(sc) => format!("MimeType=x-scheme-handler/{sc};\n"),
        None => String::new(),
    };
    let desktop_entry = format!(
        "[Desktop Entry]\nType=Application\nName={title}\nExec={slug} %U\nIcon={slug}\nCategories=Utility;\n{mime_line}Terminal=false\n"
    );
    std::fs::write(appdir.join(format!("{slug}.desktop")), &desktop_entry)
        .map_err(|e| format!("can't write .desktop entry: {e}"))?;

    let apprun =
        format!("#!/bin/sh\nHERE=\"$(dirname \"$(readlink -f \"$0\")\")\"\nexec \"$HERE/usr/bin/{slug}\" \"$@\"\n");
    let apprun_path = appdir.join("AppRun");
    std::fs::write(&apprun_path, apprun).map_err(|e| format!("can't write AppRun: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&apprun_path, std::fs::Permissions::from_mode(0o755));
    }

    // Also emit Debian `.deb` control metadata beside AppDir for `dpkg-deb --build`.
    let deb_dir = out.join(format!("{slug}_{}_amd64", cfg.version));
    let _ = std::fs::create_dir_all(deb_dir.join("DEBIAN"));
    let control = format!(
        "Package: {slug}\nVersion: {}\nSection: utils\nPriority: optional\nArchitecture: amd64\nDepends: libgtk-3-0, libwebkit2gtk-4.1-0 | libwebkit2gtk-4.0-37\nMaintainer: {title}\nDescription: {title} (Mote native desktop application)\n",
        cfg.version
    );
    let _ = std::fs::write(deb_dir.join("DEBIAN").join("control"), control);
    notes.push(format!("AppDir + .deb control written in {}", out.display()));

    // Auto-run `appimagetool` if available on Linux.
    if cfg!(target_os = "linux") {
        let appimage = out.join(format!("{app_name}-{}.AppImage", cfg.version));
        if let Ok(st) = Command::new("appimagetool").arg(&appdir).arg(&appimage).status() {
            if st.success() {
                notes.push(format!("AppImage: {}", appimage.display()));
            }
        }
    }

    Ok((appdir, notes))
}

/// Generates an Ed25519 keypair or signs a desktop `latest.json` update manifest using Bun/Node WebCrypto.
pub fn run_sign_update(args: &[String]) -> Result<(), String> {
    let mut keygen = false;
    let mut archive: Option<String> = None;
    let mut version = String::new();
    let mut url = String::new();
    let mut notes = String::new();
    let mut key = String::new();
    let mut out_file: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--keygen" => {
                keygen = true;
                i += 1;
            }
            "--version" if i + 1 < args.len() => {
                version = args[i + 1].clone();
                i += 2;
            }
            "--url" if i + 1 < args.len() => {
                url = args[i + 1].clone();
                i += 2;
            }
            "--notes" if i + 1 < args.len() => {
                notes = args[i + 1].clone();
                i += 2;
            }
            "--key" if i + 1 < args.len() => {
                key = args[i + 1].clone();
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                out_file = Some(args[i + 1].clone());
                i += 2;
            }
            a if !a.starts_with('-') && archive.is_none() => {
                archive = Some(a.to_string());
                i += 1;
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }

    if keygen {
        let js = r#"
import crypto from "node:crypto";
const { publicKey, privateKey } = crypto.generateKeyPairSync("ed25519");
const pubDer = publicKey.export({ type: "spki", format: "der" });
const privDer = privateKey.export({ type: "pkcs8", format: "der" });
const pubHex = pubDer.subarray(pubDer.length - 32).toString("hex");
const privHex = privDer.subarray(privDer.length - 32).toString("hex");
console.log(JSON.stringify({ public: pubHex, private: privHex }, null, 2));
"#;
        let out = Command::new("bun").args(["-e", js]).output().map_err(|e| format!("`bun` failed: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        print!("{}", String::from_utf8_lossy(&out.stdout));
        return Ok(());
    }

    let archive = archive.ok_or_else(|| {
        "usage: mote sign-update --keygen\n       mote sign-update <archive.zip> --version 1.2.0 --url https://... --key <64-hex> [--notes ...] [--out latest.json]".to_string()
    })?;
    if version.is_empty() || url.is_empty() || key.len() != 64 {
        return Err("mote sign-update requires --version, --url, and --key (64-hex Ed25519 private seed)".into());
    }
    let js = r#"
import crypto from "node:crypto";
import fs from "node:fs";
const archive = process.env.MOTE_SU_ARCHIVE;
const version = process.env.MOTE_SU_VERSION;
const url = process.env.MOTE_SU_URL;
const notes = process.env.MOTE_SU_NOTES ?? "";
const seedHex = process.env.MOTE_SU_KEY;
const outFile = process.env.MOTE_SU_OUT ?? "";
const bytes = fs.readFileSync(archive);
const sha256 = crypto.createHash("sha256").update(bytes).digest("hex");
const pkcs8Prefix = Buffer.from("302e020100300506032b657004220420", "hex");
const keyObj = crypto.createPrivateKey({ key: Buffer.concat([pkcs8Prefix, Buffer.from(seedHex, "hex")]), format: "der", type: "pkcs8" });
const msg = Buffer.from(`${version}\n${url}\n${sha256}\n${notes}`, "utf8");
const sig = crypto.sign(null, msg, keyObj).toString("hex");
const manifest = JSON.stringify({ version, url, sha256, notes, sig }, null, 2) + "\n";
if (outFile) fs.writeFileSync(outFile, manifest);
else process.stdout.write(manifest);
"#;
    let out = Command::new("bun")
        .args(["-e", js])
        .env("MOTE_SU_ARCHIVE", &archive)
        .env("MOTE_SU_VERSION", &version)
        .env("MOTE_SU_URL", &url)
        .env("MOTE_SU_NOTES", &notes)
        .env("MOTE_SU_KEY", &key)
        .env("MOTE_SU_OUT", out_file.as_deref().unwrap_or(""))
        .output()
        .map_err(|e| format!("`bun` failed: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    if out_file.is_none() {
        print!("{}", String::from_utf8_lossy(&out.stdout));
    } else if let Some(f) = out_file {
        println!("wrote signed update manifest to {f}");
    }
    Ok(())
}
