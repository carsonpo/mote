//! Builds the wasm batteries (`../batteries/*/lib.rs`) with `rustc` alone and
//! leaves each as `$OUT_DIR/<name>.wasm` for the compiler to embed. Nothing is
//! downloaded and no crate is used; the wasm target must be installed.

use std::path::PathBuf;
use std::process::Command;

/// The icon set (`../icons/lucide.txt`: a name, a tab, what goes inside the
/// `<svg>`) as a sorted table for the compiler to look names up in.
fn icons() {
    let text = std::fs::read_to_string("../icons/lucide.txt").expect("icons/lucide.txt is missing");
    let mut all: Vec<(&str, &str)> = text.lines().filter_map(|l| l.split_once('\t')).collect();
    all.sort();
    let mut o = String::from("pub static ICONS: &[(&str, &str)] = &[\n");
    for (name, body) in all {
        o.push_str(&format!("(r#\"{name}\"#, r#\"{body}\"#),\n"));
    }
    o.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("icons.rs"), o).unwrap();
}

/// The runtime's Mote sources (`../runtime/**/*.mote`) as a table for the
/// compiler to embed: each file's path under `runtime/` and its text.
fn runtime_mote() {
    fn walk(dir: &std::path::Path, rel: &str, all: &mut Vec<(String, PathBuf)>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut es: Vec<_> = rd.flatten().collect();
        es.sort_by_key(|e| e.file_name());
        for e in es {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            if path.is_dir() {
                walk(&path, &format!("{rel}{name}/"), all);
            } else if name.ends_with(".mote") {
                all.push((format!("{rel}{name}"), path.canonicalize().unwrap()));
            }
        }
    }
    let mut all = Vec::new();
    walk(std::path::Path::new("../runtime"), "", &mut all);
    let mut o = String::from("pub static RUNTIME_MOTE: &[(&str, &str)] = &[\n");
    for (rel, path) in all {
        o.push_str(&format!("({rel:?}, include_str!({:?})),\n", path.display().to_string()));
    }
    o.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("runtime_mote.rs"), o).unwrap();
}

fn main() {
    // (The plot battery's `rare` charts are compiled into the compiler's tests too.)
    println!("cargo::rustc-check-cfg=cfg(rare)");
    println!("cargo:rerun-if-changed=../runtime");
    runtime_mote();
    println!("cargo:rerun-if-changed=../batteries");
    println!("cargo:rerun-if-changed=../build/wasm");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../icons");
    println!("cargo:rerun-if-env-changed=MOTE_WASM_DIR");
    println!("cargo:rerun-if-env-changed=MOTE_FLINT_BATTERIES");
    icons();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let wasm_override_dir: Option<PathBuf> = std::env::var_os("MOTE_WASM_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            if std::env::var("MOTE_FLINT_BATTERIES").ok().as_deref() == Some("1") {
                Some(PathBuf::from("../build/wasm"))
            } else {
                None
            }
        });
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    // Whole-program optimisation for all. argon2id is built for speed (a
    // slow KDF is a weak one, and size barely differs) and so is img (a 20 MP
    // JPEG decodes a third faster); zip is built for size, which makes it a
    // third smaller and about a tenth slower. re is built for size: every page
    // that uses a pattern carries it, and built for speed it is an eighth
    // larger and hardly faster (bench/re).
    for (name, opt) in [
        ("argon2", "opt-level=3"),
        ("zip", "opt-level=s"),
        ("img", "opt-level=3"),
        ("mp4", "opt-level=s"),
        ("aud", "opt-level=3"),
        ("scan", "opt-level=3"),
        ("search", "opt-level=3"),
        ("syntax", "opt-level=3"),
        ("font", "opt-level=s"),
        ("xlsx", "opt-level=s"),
        // (The largest: written for size, as every page that makes or reads a PDF carries it.)
        ("pdf", "opt-level=z"),
        ("re", "opt-level=s"),
        // (With the `re` engine in it, for a grammar's patterns: for size, as `re` is.)
        ("grammar", "opt-level=s"),
        // Charts: every page with one carries it, so for size; its work is a few steps a pixel
        // (bench/charts). `layouts` is the same with the rarer charts kept (`--cfg rare`): the
        // round ones, the statistical and financial ones, treemap, sunburst and Sankey.
        ("plot", "opt-level=z"),
        ("layouts", "opt-level=z"),
        // ML-KEM-768 and the proof-of-work search: for speed, as argon2id is (both are small).
        ("mlkem", "opt-level=3"),
        ("pow", "opt-level=3"),
        // HTML read and cleaned: for size, as a page that shows letters carries it.
        ("html", "opt-level=s"),
        // The legacy multi-byte character sets: for size (mostly its tables, read once).
        ("charsets", "opt-level=s"),
    ] {
        if let Some(ref dir) = wasm_override_dir {
            let prebuilt = dir.join(format!("{name}.wasm"));
            if prebuilt.exists() {
                println!("cargo:rerun-if-changed={}", prebuilt.display());
                std::fs::copy(&prebuilt, out.join(format!("{name}.wasm"))).unwrap_or_else(|e| {
                    panic!("could not copy Flint wasm battery {}: {e}", prebuilt.display())
                });
                continue;
            }
        }
        let src = format!("../batteries/{name}/lib.rs");
        // (The fuller chart battery is the plot battery's code with its rarer charts kept: `rare`.)
        let cfg: &[&str] = if name == "layouts" { &["--cfg", "rare"] } else { &[] };
        let status = Command::new(&rustc)
            .args(["--target", "wasm32-unknown-unknown", "--crate-type", "cdylib", "--edition", "2021"])
            .args(cfg)
            .args(["-C", opt, "-C", "lto=fat", "-C", "panic=abort", "-C", "strip=symbols"])
            .args(["-C", "debuginfo=0", "-A", "dead_code"])
            .args(["--crate-name", name, "-o"])
            .arg(out.join(format!("{name}.wasm")))
            .arg(&src)
            .status();
        match status {
            Ok(s) if s.success() => {}
            _ => panic!(
                "could not build the {name} battery ({src}) for wasm.\n\
                 The wasm target may be missing: run `rustup target add wasm32-unknown-unknown`."
            ),
        }
    }
}
