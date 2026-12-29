use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn find_webview2_loader(root: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                if name.starts_with("webview2-com-sys") {
                    let candidate = path.join("x64").join("WebView2Loader.dll");
                    if candidate.exists() {
                        return Some(candidate);
                    }
                    let alt = path.join("target").join("x64").join("WebView2Loader.dll");
                    if alt.exists() {
                        return Some(alt);
                    }
                }
            }
            if let Some(found) = find_webview2_loader(&path) {
                return Some(found);
            }
        }
    }
    None
}

fn main() {
    let target = env::var("TARGET").unwrap_or_default();
    let out_dir = env::var("OUT_DIR").unwrap_or_default();

    tauri_build::build();

    if target.contains("windows-gnu") && !out_dir.is_empty() {
        let out_path = PathBuf::from(&out_dir);
        if let Some(profile_dir) = out_path.ancestors().nth(3) {
            let dest = profile_dir.join("WebView2Loader.dll");
            if !dest.exists() {
                let cargo_home = env::var("CARGO_HOME")
                    .map(PathBuf::from)
                    .or_else(|_| env::var("USERPROFILE").map(|u| PathBuf::from(u).join(".cargo")))
                    .ok();
                if let Some(ch) = cargo_home {
                    let registry_src = ch.join("registry").join("src");
                    if let Some(dll) = find_webview2_loader(&registry_src) {
                        let _ = fs::copy(dll, dest);
                    }
                }
            }
        }
    }
}
