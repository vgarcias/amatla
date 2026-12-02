//! Build-time facts for the "About" screen:
//! - the git commit and its date (AMATLA_COMMIT, AMATLA_COMMIT_DATE);
//! - the name, version, license and license text of every third-party crate built
//!   for the target (OUT_DIR/third_party.rs), from `cargo metadata`; if that fails,
//!   from Cargo.lock and Cargo's local source cache.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.lock");
    for p in ["../.git/HEAD", "../.git/refs/heads", "../.git/packed-refs"] {
        if Path::new(p).exists() {
            println!("cargo:rerun-if-changed={p}");
        }
    }

    let git = |args: &[&str]| -> Option<String> {
        let out = Command::new("git").args(args).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
        (!s.is_empty()).then_some(s)
    };
    let commit = git(&["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "unknown".into());
    let date = git(&["log", "-1", "--format=%cs"]).unwrap_or_default();
    println!("cargo:rustc-env=AMATLA_COMMIT={commit}");
    println!("cargo:rustc-env=AMATLA_COMMIT_DATE={date}");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out_dir.join("third_party.rs"), third_party()).unwrap();

    windows_icon();
}

/// Embed the logo as the icon of Amatla.exe (Explorer, taskbar, Alt+Tab).
#[cfg(windows)]
fn windows_icon() {
    println!("cargo:rerun-if-changed=packaging/amatla.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("packaging/amatla.ico")
        .set("ProductName", "Amatla")
        .set("FileDescription", "Amatla")
        .set("LegalCopyright", "© 2026 Victor Garcia Sanchez. MIT License.");
    if let Err(e) = res.compile() {
        // Without the Windows resource compiler the app still builds, only without the icon.
        println!("cargo:warning=Could not embed the Windows icon: {e}");
    }
}

#[cfg(not(windows))]
fn windows_icon() {}

/// (name, version, crate folder) of every third-party crate.
fn crate_dirs() -> Vec<(String, String, PathBuf)> {
    let own = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let target = std::env::var("TARGET").unwrap_or_default();
    let meta = Command::new(cargo)
        .args(["metadata", "--offline", "--locked", "--format-version", "1", "--filter-platform", &target])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok());
    if let Some(packages) = meta.as_ref().and_then(|m| m["packages"].as_array()) {
        return packages
            .iter()
            .filter(|p| !p["source"].is_null())
            .filter_map(|p| {
                let dir = Path::new(p["manifest_path"].as_str()?).parent()?.to_path_buf();
                Some((p["name"].as_str()?.to_string(), p["version"].as_str()?.to_string(), dir))
            })
            .collect();
    }
    // Fallback: every locked crate whose source is on disk (may include other platforms').
    let lock = std::fs::read_to_string("Cargo.lock").unwrap_or_default();
    let roots = registry_roots();
    lock.split("[[package]]")
        .skip(1)
        .filter_map(|block| {
            let field = |key: &str| {
                block.lines().find_map(|l| {
                    l.trim().strip_prefix(key)?.trim_start().strip_prefix('=')?.trim().strip_prefix('"')?.strip_suffix('"').map(str::to_string)
                })
            };
            let (name, version) = (field("name")?, field("version")?);
            if name == own || field("source").is_none() {
                return None;
            }
            let dir = roots.iter().map(|r| r.join(format!("{name}-{version}"))).find(|d| d.is_dir())?;
            Some((name, version, dir))
        })
        .collect()
}

/// Rust source with `CRATES: &[(name, version, license, text index)]` and `TEXTS: &[&str]`.
fn third_party() -> String {
    let mut crates: Vec<(String, String, String, usize)> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();

    for (name, version, dir) in crate_dirs() {
        let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
        let license = manifest_field(&manifest, "license").unwrap_or_else(|| "see license file".into());

        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_file())
                    .filter(|p| {
                        let n = p.file_name().unwrap().to_string_lossy().to_uppercase();
                        ["LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE"].iter().any(|k| n.starts_with(k))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(f) = manifest_field(&manifest, "license-file") {
            let p = dir.join(f);
            if p.is_file() && !files.contains(&p) {
                files.push(p);
            }
        }
        files.sort();
        let mut text = String::new();
        for f in &files {
            if let Ok(t) = std::fs::read_to_string(f) {
                if files.len() > 1 {
                    let _ = writeln!(text, "── {} ──", f.file_name().unwrap().to_string_lossy());
                }
                text.push_str(t.trim());
                text.push_str("\n\n");
            }
        }
        if text.is_empty() {
            text = format!("License: {license}\n(The crate ships no license file.)");
        }
        let idx = *seen.entry(text.clone()).or_insert_with(|| {
            texts.push(text);
            texts.len() - 1
        });
        crates.push((name, version, license, idx));
    }
    crates.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()).then(a.1.cmp(&b.1)));

    let mut src = String::from("pub static CRATES: &[(&str, &str, &str, usize)] = &[\n");
    for (n, v, l, i) in &crates {
        let _ = writeln!(src, "    ({n:?}, {v:?}, {l:?}, {i}),");
    }
    src.push_str("];\npub static TEXTS: &[&str] = &[\n");
    for t in &texts {
        let _ = writeln!(src, "    {t:?},");
    }
    src.push_str("];\n");
    src
}

/// A `key = "value"` line of a Cargo.toml.
fn manifest_field(manifest: &str, key: &str) -> Option<String> {
    manifest.lines().find_map(|l| {
        let rest = l.trim().strip_prefix(key)?.trim_start().strip_prefix('=')?.trim();
        Some(rest.trim_matches('"').to_string())
    })
}

/// Cargo's unpacked registry sources: $CARGO_HOME/registry/src/*.
fn registry_roots() -> Vec<PathBuf> {
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| {
        std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|h| PathBuf::from(h).join(".cargo"))
    });
    let Some(home) = home else { return Vec::new() };
    std::fs::read_dir(home.join("registry").join("src"))
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default()
}
