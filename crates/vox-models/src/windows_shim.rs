//! Resolves Windows package-manager shims and links (WinGet portable shims / symlinks,
//! Scoop `.shim` launchers) to the real target `llama-server.exe` binary.
//!
//! Spawning a WinGet or Scoop shim with `CREATE_NO_WINDOW` only hides the outer shim
//! process; the shim itself spawns the real `llama-server.exe` without `CREATE_NO_WINDOW`,
//! causing Windows 11 Terminal / PowerShell console windows to flash briefly on screen.

use std::path::{Path, PathBuf};

/// Resolves a candidate executable path past Scoop `.shim` files and (on Windows)
/// symlinks / WinGet links so callers launch the real `llama-server.exe` directly with
/// `CREATE_NO_WINDOW`. On Unix, symlinks like `/opt/homebrew/bin/llama-server` are kept
/// intact so Homebrew upgrades do not invalidate the path.
pub(crate) fn resolve_executable_target(path: &Path) -> PathBuf {
    if let Some(target) = resolve_scoop_shim(path) {
        return strip_windows_verbatim_prefix(target);
    }

    #[cfg(target_os = "windows")]
    {
        if is_winget_links_path(path) {
            if let Ok(canon) = std::fs::canonicalize(path) {
                let clean = strip_windows_verbatim_prefix(canon);
                if !is_winget_links_path(&clean) && clean.is_file() {
                    return clean;
                }
            }
            if let Some(exe_name) = path.file_name().and_then(|n| n.to_str())
                && let Some(real) = find_in_winget_packages(exe_name)
            {
                return real;
            }
        }

        if let Ok(canon) = std::fs::canonicalize(path) {
            let clean = strip_windows_verbatim_prefix(canon);
            if clean.is_file() {
                return clean;
            }
        }
    }

    path.to_path_buf()
}

/// Discovers `llama-server.exe` in standard Windows package-manager locations, preferring
/// the real package binaries (`WinGet\Packages`, `scoop\apps`) over shims (`WinGet\Links`,
/// `scoop\shims`) so spawning never flashes a console window and sibling GPU DLLs are found.
#[cfg(target_os = "windows")]
pub(crate) fn discover_windows_llama_server(exe_name: &str) -> Option<PathBuf> {
    if let Some(found) = find_in_winget_packages(exe_name) {
        return Some(found);
    }
    if let Some(found) = find_in_scoop_apps(exe_name) {
        return Some(found);
    }
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let winget_link = Path::new(&local_app_data)
            .join("Microsoft")
            .join("WinGet")
            .join("Links")
            .join(exe_name);
        if winget_link.is_file() {
            return Some(resolve_executable_target(&winget_link));
        }
    }
    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        let scoop_shim = Path::new(&user_profile)
            .join("scoop")
            .join("shims")
            .join(exe_name);
        if scoop_shim.is_file() {
            return Some(resolve_executable_target(&scoop_shim));
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn is_winget_links_path(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    lower.contains(r"\winget\links\") || lower.contains("/winget/links/")
}

#[cfg(target_os = "windows")]
fn find_in_winget_packages(exe_name: &str) -> Option<PathBuf> {
    let local_app_data = std::env::var("LOCALAPPDATA").ok()?;
    let packages_dir = Path::new(&local_app_data)
        .join("Microsoft")
        .join("WinGet")
        .join("Packages");
    let entries = std::fs::read_dir(&packages_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_str().is_some_and(|n| {
            let lower = n.to_ascii_lowercase();
            lower.contains("llamacpp") || lower.contains("llama.cpp") || lower.contains("llama-cpp")
        }) {
            continue;
        }
        let pkg_root = entry.path();
        let direct = pkg_root.join(exe_name);
        if direct.is_file() {
            return Some(direct);
        }
        if let Ok(sub_entries) = std::fs::read_dir(&pkg_root) {
            for sub in sub_entries.flatten() {
                let nested = sub.path().join(exe_name);
                if nested.is_file() {
                    return Some(nested);
                }
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn find_in_scoop_apps(exe_name: &str) -> Option<PathBuf> {
    let user_profile = std::env::var("USERPROFILE").ok()?;
    let apps_dir = Path::new(&user_profile).join("scoop").join("apps");
    let entries = std::fs::read_dir(&apps_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name
            .to_str()
            .is_some_and(|n| n.to_ascii_lowercase().contains("llama"))
        {
            continue;
        }
        let current_dir = entry.path().join("current");
        let direct = current_dir.join(exe_name);
        if direct.is_file() {
            return Some(direct);
        }
        let nested_bin = current_dir.join("bin").join(exe_name);
        if nested_bin.is_file() {
            return Some(nested_bin);
        }
    }
    None
}

/// Resolves a Scoop shim (`foo.exe` paired with sibling `foo.shim` containing `path = ...`).
fn resolve_scoop_shim(exe_path: &Path) -> Option<PathBuf> {
    let shim_path = exe_path.with_extension("shim");
    if !shim_path.is_file() {
        return None;
    }
    let contents = std::fs::read_to_string(&shim_path).ok()?;
    let raw_target = parse_scoop_shim_target(&contents)?;
    let target = if raw_target.is_relative()
        && let Some(parent) = exe_path.parent()
    {
        parent.join(raw_target)
    } else {
        raw_target
    };
    if target.is_file() {
        Some(target)
    } else {
        None
    }
}

/// Parses `path = C:\...\llama-server.exe` (with or without quotes or UTF-8 BOM)
/// from a Scoop `.shim` file.
pub(crate) fn parse_scoop_shim_target(contents: &str) -> Option<PathBuf> {
    for line in contents.trim_start_matches('\u{feff}').lines() {
        let trimmed = line.trim();
        let Some((key, val)) = trimmed.split_once('=') else {
            continue;
        };
        if !key.trim().eq_ignore_ascii_case("path") {
            continue;
        }
        let cleaned = val.trim().trim_matches('"').trim_matches('\'').trim();
        if !cleaned.is_empty() {
            return Some(PathBuf::from(cleaned));
        }
    }
    None
}

/// Strips the Windows `\\?\` extended-length path prefix produced by `fs::canonicalize`
/// while converting `\\?\UNC\server\share` back to `\\server\share`.
pub(crate) fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(local) = raw.strip_prefix(r"\\?\") {
        return PathBuf::from(local);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_scoop_shim_target_and_resolves_sibling_shim() {
        let parsed = parse_scoop_shim_target(
            "\u{feff}path = \"C:\\Users\\demo\\scoop\\apps\\llama.cpp\\current\\llama-server.exe\"\nargs = \n",
        );
        assert_eq!(
            parsed,
            Some(PathBuf::from(
                r"C:\Users\demo\scoop\apps\llama.cpp\current\llama-server.exe"
            ))
        );

        let dir = tempfile::tempdir().unwrap();
        let real_bin = dir.path().join("real-llama-server.exe");
        let shim_exe = dir.path().join("llama-server.exe");
        let shim_cfg = dir.path().join("llama-server.shim");
        std::fs::write(&real_bin, b"real").unwrap();
        std::fs::write(&shim_exe, b"shim").unwrap();
        std::fs::write(&shim_cfg, format!("path = \"{}\"\n", real_bin.display())).unwrap();

        let resolved = resolve_executable_target(&shim_exe);
        assert_eq!(resolved, real_bin);
    }

    #[test]
    fn strips_windows_verbatim_prefixes() {
        assert_eq!(
            strip_windows_verbatim_prefix(PathBuf::from(r"\\?\C:\llama\llama-server.exe")),
            PathBuf::from(r"C:\llama\llama-server.exe")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(PathBuf::from(r"\\?\UNC\srv\share\llama.exe")),
            PathBuf::from(r"\\srv\share\llama.exe")
        );
    }
}
