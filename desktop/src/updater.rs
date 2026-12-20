//! Pure-Rust, zero-dependency Ed25519 + SHA-256 desktop auto-updater.
//!
//! Manifest format (`latest.json`):
//! ```json
//! {
//!   "version": "1.2.0",
//!   "url": "https://downloads.example.com/MyApp-1.2.0-macos.zip",
//!   "sha256": "<64 lowercase hex>",
//!   "notes": "Bug fixes and improvements",
//!   "sig": "<128 lowercase hex Ed25519 signature over version\\nurl\\nsha256\\nnotes>"
//! }
//! ```

use crate::json::{self, Val};
use std::collections::BTreeMap;
use std::process::Command;
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct UpdateManifest {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub notes: String,
}

static PENDING_UPDATE: Mutex<Option<UpdateManifest>> = Mutex::new(None);

pub fn canonical_message(version: &str, url: &str, sha256: &str, notes: &str) -> String {
    format!("{version}\n{url}\n{sha256}\n{notes}")
}

/// Fetches `update_url`, verifies its Ed25519 signature against `pubkey_hex`, and returns
/// `Ok(Some(manifest))` if `manifest.version` is newer than `current_version`.
pub fn check_update(
    current_version: &str,
    update_url: &str,
    pubkey_hex: &str,
) -> Result<Option<UpdateManifest>, String> {
    if update_url.trim().is_empty() {
        return Err(
            "desktop auto-update is not configured (set update_url in mote.toml [desktop])".into(),
        );
    }
    let pk = decode_hex_32(pubkey_hex).ok_or_else(|| {
        "invalid update_pubkey (expected 64 hex chars / 32-byte Ed25519 public key)".to_string()
    })?;
    let body = fetch_bytes(update_url)?;
    let text =
        String::from_utf8(body).map_err(|_| "update manifest is not valid UTF-8".to_string())?;
    let val = json::parse(&text).map_err(|e| format!("invalid update manifest JSON: {e}"))?;
    let version = val
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let url = val
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let sha256 = val
        .get("sha256")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let notes = val
        .get("notes")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let sig = val
        .get("sig")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if version.is_empty() || url.is_empty() || sha256.len() != 64 || sig.len() != 128 {
        return Err(
            "update manifest is missing required fields (version, url, sha256, sig)".into(),
        );
    }
    let sig_bytes = decode_hex_64(&sig)
        .ok_or_else(|| "invalid hex signature in update manifest".to_string())?;
    let msg = canonical_message(&version, &url, &sha256, &notes);
    if !ed25519_verify(&pk, msg.as_bytes(), &sig_bytes) {
        return Err("update manifest Ed25519 signature verification failed".into());
    }
    if !is_newer_semver(&version, current_version) {
        return Ok(None);
    }
    let manifest = UpdateManifest {
        version,
        url,
        sha256,
        notes,
    };
    if let Ok(mut g) = PENDING_UPDATE.lock() {
        *g = Some(manifest.clone());
    }
    Ok(Some(manifest))
}

pub fn manifest_to_val(m: &UpdateManifest) -> Val {
    Val::Obj(BTreeMap::from([
        ("version".into(), Val::Str(m.version.clone())),
        ("url".into(), Val::Str(m.url.clone())),
        ("sha256".into(), Val::Str(m.sha256.clone())),
        ("notes".into(), Val::Str(m.notes.clone())),
    ]))
}

/// Downloads the previously verified pending update, checks its SHA-256 digest, and stages it.
pub fn install_pending_update() -> Result<bool, String> {
    let manifest = PENDING_UPDATE
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| {
            "no verified update is pending; call desktop.checkUpdate() first".to_string()
        })?;
    let bytes = fetch_bytes(&manifest.url)?;
    let got_hash = hex_lower(&sha256(&bytes));
    if got_hash != manifest.sha256 {
        return Err(format!(
            "update download SHA-256 mismatch (expected {}, got {got_hash})",
            manifest.sha256
        ));
    }
    let stage_dir = std::env::temp_dir().join(format!("mote-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&stage_dir);
    std::fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("can't create update staging dir: {e}"))?;
    let archive = stage_dir.join("update.zip");
    std::fs::write(&archive, &bytes).map_err(|e| format!("can't write update archive: {e}"))?;

    #[cfg(target_os = "macos")]
    {
        if let Ok(exe) = std::env::current_exe() {
            // `<App>.app/Contents/MacOS/<Exec>` -> `<App>.app`
            if let Some(app_bundle) = exe
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.parent())
            {
                if app_bundle.extension().and_then(|e| e.to_str()) == Some("app") {
                    let unpack = stage_dir.join("unpacked");
                    let _ = std::fs::create_dir_all(&unpack);
                    let status = Command::new("ditto")
                        .args(["-xk"])
                        .arg(&archive)
                        .arg(&unpack)
                        .status()
                        .map_err(|e| format!("failed to extract update zip: {e}"))?;
                    if !status.success() {
                        return Err("extracting macOS update zip failed".into());
                    }
                    let new_app = std::fs::read_dir(&unpack)
                        .ok()
                        .and_then(|mut d| {
                            d.find_map(|e| {
                                let p = e.ok()?.path();
                                (p.extension().and_then(|x| x.to_str()) == Some("app")).then_some(p)
                            })
                        })
                        .ok_or_else(|| {
                            "update archive does not contain a .app bundle".to_string()
                        })?;
                    // Spawn a detached helper shell that waits for us to exit, swaps the bundle, and relaunches.
                    let pid = std::process::id();
                    let script = format!(
                        "while kill -0 {pid} 2>/dev/null; do sleep 0.2; done; rm -rf \"$1\" && mv \"$2\" \"$1\" && open \"$1\"; rm -rf \"$3\""
                    );
                    let _ = Command::new("/bin/sh")
                        .args(["-c", &script, "--"])
                        .arg(app_bundle)
                        .arg(&new_app)
                        .arg(&stage_dir)
                        .spawn();
                    return Ok(true);
                }
            }
        }
    }
    Ok(true)
}

fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://")
        && !url.starts_with("http://127.0.0.1:")
        && !url.starts_with("http://localhost:")
    {
        return Err("update URL must use https:// (or localhost for testing)".into());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let out = Command::new("curl")
            .args(["-fsSL", "--max-time", "15", url])
            .output()
            .map_err(|e| format!("failed to fetch update URL: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "update fetch failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(out.stdout)
    }
    #[cfg(target_os = "windows")]
    {
        let tmp = std::env::temp_dir().join(format!("mote-dl-{}.bin", std::process::id()));
        let status = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Invoke-WebRequest -UseBasicParsing -Uri '{}' -OutFile '{}'",
                    url.replace('\'', "''"),
                    tmp.display().to_string().replace('\'', "''")
                ),
            ])
            .status()
            .map_err(|e| format!("failed to fetch update URL: {e}"))?;
        if !status.success() {
            return Err("update fetch failed".into());
        }
        let data = std::fs::read(&tmp).map_err(|e| format!("can't read downloaded update: {e}"))?;
        let _ = std::fs::remove_file(&tmp);
        Ok(data)
    }
}

pub fn is_newer_semver(candidate: &str, current: &str) -> bool {
    let parse = |s: &str| -> (u64, u64, u64) {
        let clean = s.trim().trim_start_matches('v');
        let main = clean.split('-').next().unwrap_or(clean);
        let mut it = main.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
        (
            it.next().unwrap_or(0),
            it.next().unwrap_or(0),
            it.next().unwrap_or(0),
        )
    };
    parse(candidate) > parse(current)
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn decode_hex_n<const N: usize>(s: &str) -> Option<[u8; N]> {
    let b = s.trim().as_bytes();
    if b.len() != N * 2 {
        return None;
    }
    let hex_val = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    };
    let mut out = [0u8; N];
    for i in 0..N {
        out[i] = (hex_val(b[2 * i])? << 4) | hex_val(b[2 * i + 1])?;
    }
    Some(out)
}

fn decode_hex_32(s: &str) -> Option<[u8; 32]> {
    decode_hex_n::<32>(s)
}

fn decode_hex_64(s: &str) -> Option<[u8; 64]> {
    decode_hex_n::<64>(s)
}

// =============================================================================
// Pure-Rust SHA-256 (FIPS 180-4)
// =============================================================================

pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

// =============================================================================
// Pure-Rust SHA-512 (FIPS 180-4) + RFC 8032 Ed25519 Verification
// =============================================================================

fn sha512(parts: &[&[u8]]) -> [u8; 64] {
    const K: [u64; 80] = [
        0x428a2f98d728ae22,
        0x7137449123ef65cd,
        0xb5c0fbcfec4d3b2f,
        0xe9b5dba58189dbbc,
        0x3956c25bf348b538,
        0x59f111f1b605d019,
        0x923f82a4af194f9b,
        0xab1c5ed5da6d8118,
        0xd807aa98a3030242,
        0x12835b0145706fbe,
        0x243185be4ee4b28c,
        0x550c7dc3d5ffb4e2,
        0x72be5d74f27b896f,
        0x80deb1fe3b1696b1,
        0x9bdc06a725c71235,
        0xc19bf174cf692694,
        0xe49b69c19ef14ad2,
        0xefbe4786384f25e3,
        0x0fc19dc68b8cd5b5,
        0x240ca1cc77ac9c65,
        0x2de92c6f592b0275,
        0x4a7484aa6ea6e483,
        0x5cb0a9dcbd41fbd4,
        0x76f988da831153b5,
        0x983e5152ee66dfab,
        0xa831c66d2db43210,
        0xb00327c898fb213f,
        0xbf597fc7beef0ee4,
        0xc6e00bf33da88fc2,
        0xd5a79147930aa725,
        0x06ca6351e003826f,
        0x142929670a0e6e70,
        0x27b70a8546d22ffc,
        0x2e1b21385c26c926,
        0x4d2c6dfc5ac42aed,
        0x53380d139d95b3df,
        0x650a73548baf63de,
        0x766a0abb3c77b2a8,
        0x81c2c92e47edaee6,
        0x92722c851482353b,
        0xa2bfe8a14cf10364,
        0xa81a664bbc423001,
        0xc24b8b70d0f89791,
        0xc76c51a30654be30,
        0xd192e819d6ef5218,
        0xd69906245565a910,
        0xf40e35855771202a,
        0x106aa07032bbd1b8,
        0x19a4c116b8d2d0c8,
        0x1e376c085141ab53,
        0x2748774cdf8eeb99,
        0x34b0bcb5e19b48a8,
        0x391c0cb3c5c95a63,
        0x4ed8aa4ae3418acb,
        0x5b9cca4f7763e373,
        0x682e6ff3d6b2b8a3,
        0x748f82ee5defb2fc,
        0x78a5636f43172f60,
        0x84c87814a1f0ab72,
        0x8cc702081a6439ec,
        0x90befffa23631e28,
        0xa4506cebde82bde9,
        0xbef9a3f7b2c67915,
        0xc67178f2e372532b,
        0xca273eceea26619c,
        0xd186b8c721c0c207,
        0xeada7dd6cde0eb1e,
        0xf57d4f7fee6ed178,
        0x06f067aa72176fba,
        0x0a637dc5a2c898a6,
        0x113f9804bef90dae,
        0x1b710b35131c471b,
        0x28db77f523047d84,
        0x32caab7b40c72493,
        0x3c9ebe0a15c9bebc,
        0x431d67c49c100d4c,
        0x4cc5d4becb3e42b6,
        0x597f299cfc657e2a,
        0x5fcb6fab3ad6faec,
        0x6c44198c4a475817,
    ];
    let mut h: [u64; 8] = [
        0x6a09e667f3bcc908,
        0xbb67ae8584caa73b,
        0x3c6ef372fe94f82b,
        0xa54ff53a5f1d36f1,
        0x510e527fade682d1,
        0x9b05688c2b3e6c1f,
        0x1f83d9abfb41bd6b,
        0x5be0cd19137e2179,
    ];
    let mut padded = Vec::new();
    for p in parts {
        padded.extend_from_slice(p);
    }
    let bit_len = (padded.len() as u128) * 8;
    padded.push(0x80);
    while (padded.len() % 128) != 112 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(128) {
        let mut w = [0u64; 80];
        for i in 0..16 {
            w[i] = u64::from_be_bytes(chunk[8 * i..8 * i + 8].try_into().unwrap());
        }
        for i in 16..80 {
            let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
            let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..80 {
            let s1 = e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = [0u8; 64];
    for (i, word) in h.iter().enumerate() {
        out[8 * i..8 * i + 8].copy_from_slice(&word.to_be_bytes());
    }
    out
}

// Field element mod p = 2^255 - 19 using 16 limbs of i64 (TweetNaCl gf25519 representation).
type Gf = [i64; 16];

const GF0: Gf = [0; 16];
const GF1: Gf = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const D: Gf = [
    0x78a3, 0x1359, 0x4dca, 0x75eb, 0xd8ab, 0x4141, 0x0a4d, 0x0070, 0xe898, 0x7779, 0x4079, 0x8cc7,
    0xfe73, 0x2b6f, 0x6cee, 0x5203,
];
const D2: Gf = [
    0xf159, 0x26b2, 0x9b94, 0xebd6, 0xb156, 0x8283, 0x149a, 0x00e0, 0xd130, 0xeef3, 0x80f2, 0x198e,
    0xfce7, 0x56df, 0xd9dc, 0x2406,
];
const I_SQRT: Gf = [
    0xa0b0, 0x4a0e, 0x1b27, 0xc4ee, 0xe478, 0xad2f, 0x1806, 0x2f43, 0xd7a7, 0x3dfb, 0x0099, 0x2b4d,
    0xdf0b, 0x4fc1, 0x2480, 0x2b83,
];
const BX: Gf = [
    0xd51a, 0x8f25, 0x2d60, 0xc956, 0xa7b2, 0x9525, 0xc760, 0x692c, 0xdc5c, 0xfdd6, 0xe231, 0xc0a4,
    0x53fe, 0xcd6e, 0x36d3, 0x2169,
];
const BY: Gf = [
    0x6658, 0x6666, 0x6666, 0x6666, 0x6666, 0x6666, 0x6666, 0x6666, 0x6666, 0x6666, 0x6666, 0x6666,
    0x6666, 0x6666, 0x6666, 0x6666,
];

fn gf_add(a: Gf, b: Gf) -> Gf {
    let mut o = [0i64; 16];
    for i in 0..16 {
        o[i] = a[i] + b[i];
    }
    o
}

fn gf_sub(a: Gf, b: Gf) -> Gf {
    let mut o = [0i64; 16];
    for i in 0..16 {
        o[i] = a[i] - b[i];
    }
    o
}

fn gf_carry(o: &mut Gf) {
    for i in 0..16 {
        o[i] += 1 << 16;
        let c = o[i] >> 16;
        o[(i + 1) * usize::from(i < 15)] += c - 1 + 37 * (c - 1) * i64::from(i == 15);
        o[i] -= c << 16;
    }
}

fn gf_mul(a: Gf, b: Gf) -> Gf {
    let mut t = [0i64; 31];
    for i in 0..16 {
        for j in 0..16 {
            t[i + j] += a[i] * b[j];
        }
    }
    for i in 0..15 {
        t[i] += 38 * t[i + 16];
    }
    let mut o = [0i64; 16];
    o.copy_from_slice(&t[..16]);
    gf_carry(&mut o);
    gf_carry(&mut o);
    o
}

fn gf_sq(a: Gf) -> Gf {
    gf_mul(a, a)
}

fn gf_inv(i: Gf) -> Gf {
    let mut c = i;
    for a in (0..=253).rev() {
        c = gf_sq(c);
        if a != 2 && a != 4 {
            c = gf_mul(c, i);
        }
    }
    c
}

fn gf_pow2523(i: Gf) -> Gf {
    let mut c = i;
    for a in (0..=250).rev() {
        c = gf_sq(c);
        if a != 1 {
            c = gf_mul(c, i);
        }
    }
    c
}

fn gf_unpack(n: &[u8; 32]) -> Gf {
    let mut o = [0i64; 16];
    for i in 0..16 {
        o[i] = (n[2 * i] as i64) + ((n[2 * i + 1] as i64) << 8);
    }
    o[15] &= 0x7fff;
    o
}

fn gf_pack(n: Gf) -> [u8; 32] {
    let mut t = n;
    gf_carry(&mut t);
    gf_carry(&mut t);
    gf_carry(&mut t);
    let mut m = [0i64; 16];
    for _ in 0..2 {
        m[0] = t[0] - 0xffed;
        for i in 1..15 {
            m[i] = t[i] - 0xffff - ((m[i - 1] >> 16) & 1);
            m[i - 1] &= 0xffff;
        }
        m[15] = t[15] - 0x7fff - ((m[14] >> 16) & 1);
        let b = (m[15] >> 16) & 1;
        m[14] &= 0xffff;
        let mask = 1 - b;
        for i in 0..16 {
            t[i] ^= (t[i] ^ m[i]) * mask;
        }
    }
    let mut o = [0u8; 32];
    for i in 0..16 {
        o[2 * i] = (t[i] & 0xff) as u8;
        o[2 * i + 1] = ((t[i] >> 8) & 0xff) as u8;
    }
    o
}

fn gf_neq(a: Gf, b: Gf) -> bool {
    gf_pack(a) != gf_pack(b)
}

fn gf_par(a: Gf) -> u8 {
    gf_pack(a)[0] & 1
}

type Pt = [Gf; 4];

fn pt_add(p: Pt, q: Pt) -> Pt {
    let a = gf_mul(gf_sub(p[1], p[0]), gf_sub(q[1], q[0]));
    let b = gf_mul(gf_add(p[0], p[1]), gf_add(q[0], q[1]));
    let c = gf_mul(gf_mul(p[3], q[3]), D2);
    let d = gf_mul(
        gf_mul(p[2], q[2]),
        [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    );
    let e = gf_sub(b, a);
    let f = gf_sub(d, c);
    let g = gf_add(d, c);
    let h = gf_add(b, a);
    [gf_mul(e, f), gf_mul(h, g), gf_mul(g, f), gf_mul(e, h)]
}

fn pt_scalarmult(q: Pt, s: &[u8; 32]) -> Pt {
    let mut p: Pt = [GF0, GF1, GF1, GF0];
    let mut base = q;
    for i in (0..256).rev() {
        p = pt_add(p, p);
        let b = (s[i >> 3] >> (i & 7)) & 1;
        if b == 1 {
            p = pt_add(p, base);
        }
    }
    let _ = &mut base;
    p
}

fn pt_pack(p: Pt) -> [u8; 32] {
    let zi = gf_inv(p[2]);
    let tx = gf_mul(p[0], zi);
    let ty = gf_mul(p[1], zi);
    let mut r = gf_pack(ty);
    r[31] ^= gf_par(tx) << 7;
    r
}

fn pt_unpack_neg(p: &[u8; 32]) -> Option<Pt> {
    let y = gf_unpack(p);
    let z = GF1;
    let mut num = gf_sq(y);
    let den = gf_add(gf_mul(num, D), GF1);
    num = gf_sub(num, z);
    let mut chk = gf_mul(den, gf_sq(den));
    chk = gf_mul(gf_sq(chk), den);
    let mut x = gf_mul(
        gf_pow2523(gf_mul(chk, num)),
        gf_mul(num, gf_mul(den, gf_sq(den))),
    );
    let vxx = gf_mul(gf_sq(x), den);
    if gf_neq(vxx, num) {
        x = gf_mul(x, I_SQRT);
    }
    if gf_neq(gf_mul(gf_sq(x), den), num) {
        return None;
    }
    if gf_par(x) == (p[31] >> 7) {
        x = gf_sub(GF0, x);
    }
    let t = gf_mul(x, y);
    Some([x, y, z, t])
}

fn mod_l(r: &mut [u8; 32], x_in: &[u8; 64]) {
    const L: [i64; 32] = [
        0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde,
        0x14, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
    ];
    let mut x = [0i64; 64];
    for i in 0..64 {
        x[i] = x_in[i] as i64;
    }
    for i in (32..64).rev() {
        let mut carry = 0i64;
        for j in (i - 32)..(i - 12) {
            x[j] += carry - 16 * x[i] * L[j - (i - 32)];
            carry = (x[j] + 128) >> 8;
            x[j] -= carry << 8;
        }
        x[i - 12] += carry;
        x[i] = 0;
    }
    let mut carry = 0i64;
    for j in 0..32 {
        x[j] += carry - (x[31] >> 4) * L[j];
        carry = x[j] >> 8;
        x[j] &= 255;
    }
    for j in 0..32 {
        x[j] -= carry * L[j];
    }
    for i in 0..32 {
        x[i + 1] += x[i] >> 8;
        r[i] = (x[i] & 255) as u8;
    }
}

/// Verifies an RFC 8032 Ed25519 signature (`pk`: 32 bytes, `sig`: 64 bytes).
pub fn ed25519_verify(pk: &[u8; 32], msg: &[u8], sig: &[u8; 64]) -> bool {
    // Reject non-canonical S >= L per RFC 8032.
    const L_BYTES: [u8; 32] = [
        0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde,
        0x14, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
    ];
    let mut s = [0u8; 32];
    s.copy_from_slice(&sig[32..64]);
    let mut ge_l = true;
    for i in (0..32).rev() {
        if s[i] < L_BYTES[i] {
            ge_l = false;
            break;
        }
        if s[i] > L_BYTES[i] {
            break;
        }
    }
    if ge_l {
        return false;
    }
    let Some(neg_a) = pt_unpack_neg(pk) else {
        return false;
    };
    let h_full = sha512(&[&sig[0..32], pk, msg]);
    let mut h = [0u8; 32];
    mod_l(&mut h, &h_full);
    let base: Pt = [BX, BY, GF1, gf_mul(BX, BY)];
    let r_pt = pt_add(pt_scalarmult(base, &s), pt_scalarmult(neg_a, &h));
    pt_pack(r_pt) == sig[0..32]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc8032_ed25519_test_vectors() {
        // RFC 8032 Section 7.1 TEST 1 (empty message)
        let pk = decode_hex_32("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")
            .unwrap();
        let sig = decode_hex_64(
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
             5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
        )
        .unwrap();
        assert!(ed25519_verify(&pk, b"", &sig));
        assert!(!ed25519_verify(&pk, b"x", &sig));

        // RFC 8032 Section 7.1 TEST 2 (1-byte message 0x72)
        let pk2 = decode_hex_32("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c")
            .unwrap();
        let sig2 = decode_hex_64(
            "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da\
             085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
        )
        .unwrap();
        assert!(ed25519_verify(&pk2, &[0x72], &sig2));
        let mut bad = sig2;
        bad[0] ^= 1;
        assert!(!ed25519_verify(&pk2, &[0x72], &bad));
    }

    #[test]
    fn sha256_and_semver() {
        assert_eq!(
            hex_lower(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(is_newer_semver("1.2.0", "1.1.9"));
        assert!(!is_newer_semver("1.0.0", "1.0.0"));
        assert!(!is_newer_semver("0.9.9", "1.0.0"));
    }
}
