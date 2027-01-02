use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use vox_core::ComputeBackend;

/// Snapshot of detected hardware acceleration and resolved runtime paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComputeEnvironment {
    pub preferred_backend: ComputeBackend,
    pub metal_available: bool,
    pub cuda_driver_detected: bool,
    pub cuda_path_effective: Option<PathBuf>,
    pub cuda_path_is_manual: bool,
    pub llama_server_effective: Option<PathBuf>,
    pub llama_server_is_manual: bool,
    pub llama_devices: Vec<String>,
    pub llama_has_gpu_backend: bool,
}

impl ComputeEnvironment {
    /// Probes local Metal/CUDA availability, resolves `llama-server` and CUDA runtime paths
    /// (honoring optional user overrides), and queries `llama-server --list-devices` when present.
    pub fn probe(
        manual_llama_server: Option<&str>,
        manual_cuda_path: Option<&str>,
    ) -> Self {
        let metal_available = cfg!(target_os = "macos");
        let cuda_driver_detected = detect_cuda_driver();
        let (cuda_path_effective, cuda_path_is_manual) =
            match resolve_cuda_bin_dir(manual_cuda_path) {
                Some((p, is_manual)) => (Some(p), is_manual),
                None => (None, false),
            };
        let (llama_server_effective, llama_server_is_manual) =
            match resolve_llama_server_path(manual_llama_server) {
                Some((p, is_manual)) => (Some(p), is_manual),
                None => (None, false),
            };

        let llama_devices = llama_server_effective
            .as_deref()
            .map(|bin| probe_llama_gpu_devices(bin, cuda_path_effective.as_deref()))
            .unwrap_or_default();

        let llama_has_gpu_backend = (metal_available && llama_server_effective.is_some())
            || !llama_devices.is_empty()
            || llama_server_effective
                .as_deref()
                .and_then(Path::parent)
                .is_some_and(dir_has_llama_gpu_dll);

        let preferred_backend = if metal_available {
            ComputeBackend::Metal
        } else if cuda_driver_detected || cuda_path_effective.is_some() {
            ComputeBackend::Cuda
        } else {
            ComputeBackend::Cpu
        };

        Self {
            preferred_backend,
            metal_available,
            cuda_driver_detected,
            cuda_path_effective,
            cuda_path_is_manual,
            llama_server_effective,
            llama_server_is_manual,
            llama_devices,
            llama_has_gpu_backend,
        }
    }
}

pub fn llama_exe_name() -> &'static str {
    if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    }
}

/// Resolves a manual or auto-discovered `llama-server` executable path.
/// Returns `(path, is_manual)`.
pub fn resolve_llama_server_path(manual: Option<&str>) -> Option<(PathBuf, bool)> {
    if let Some(raw) = manual.map(str::trim).filter(|s| !s.is_empty())
        && let Some(resolved) = normalize_llama_binary_candidate(Path::new(raw))
    {
        return Some((resolved, true));
    }

    if let Ok(env_val) = std::env::var("VOXDOCK_LLAMA_SERVER") {
        let trimmed = env_val.trim();
        if !trimmed.is_empty()
            && let Some(resolved) = normalize_llama_binary_candidate(Path::new(trimmed))
        {
            return Some((resolved, false));
        }
    }

    let exe_name = llama_exe_name();
    if let Ok(cur_exe) = std::env::current_exe()
        && let Some(dir) = cur_exe.parent()
    {
        let sibling = dir.join(exe_name);
        if sibling.is_file() {
            return Some((sibling, false));
        }
    }

    #[cfg(target_os = "macos")]
    for candidate in [
        "/opt/homebrew/bin/llama-server",
        "/usr/local/bin/llama-server",
    ] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Some((p, false));
        }
    }

    #[cfg(target_os = "windows")]
    if let Some(found) = discover_windows_llama_server(exe_name) {
        return Some((found, false));
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let p = dir.join(exe_name);
            if p.is_file() {
                return Some((p, false));
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn discover_windows_llama_server(exe_name: &str) -> Option<PathBuf> {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let winget_link = Path::new(&local_app_data)
            .join("Microsoft")
            .join("WinGet")
            .join("Links")
            .join(exe_name);
        if winget_link.is_file() {
            return Some(winget_link);
        }
        let packages_dir = Path::new(&local_app_data)
            .join("Microsoft")
            .join("WinGet")
            .join("Packages");
        if let Ok(entries) = std::fs::read_dir(&packages_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if name
                    .to_str()
                    .is_some_and(|n| n.to_ascii_lowercase().contains("llamacpp"))
                {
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
            }
        }
    }
    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        let scoop_shim = Path::new(&user_profile)
            .join("scoop")
            .join("shims")
            .join(exe_name);
        if scoop_shim.is_file() {
            return Some(scoop_shim);
        }
    }
    None
}

/// Accepts either the direct executable path or its containing directory.
pub fn normalize_llama_binary_candidate(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    if path.is_dir() {
        let candidate = path.join(llama_exe_name());
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Resolves a manual or auto-discovered CUDA runtime `bin` directory.
/// Returns `(dir, is_manual)`.
pub fn resolve_cuda_bin_dir(manual: Option<&str>) -> Option<(PathBuf, bool)> {
    if let Some(raw) = manual.map(str::trim).filter(|s| !s.is_empty())
        && let Some(dir) = normalize_cuda_dir_candidate(Path::new(raw))
    {
        return Some((dir, true));
    }

    for env_key in ["VOXDOCK_CUDA_PATH", "CUDA_PATH"] {
        if let Ok(val) = std::env::var(env_key) {
            let trimmed = val.trim();
            if !trimmed.is_empty()
                && let Some(dir) = normalize_cuda_dir_candidate(Path::new(trimmed))
            {
                return Some((dir, false));
            }
        }
    }

    // Check versioned CUDA_PATH_V* environment variables (e.g. CUDA_PATH_V12_6).
    let mut versioned_env: Vec<(String, String)> = std::env::vars()
        .filter(|(k, v)| k.starts_with("CUDA_PATH_V") && !v.trim().is_empty())
        .collect();
    versioned_env.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, val) in versioned_env {
        if let Some(dir) = normalize_cuda_dir_candidate(Path::new(val.trim())) {
            return Some((dir, false));
        }
    }

    #[cfg(target_os = "windows")]
    if let Some(found) = scan_windows_cuda_toolkit_root(Path::new(
        r"C:\Program Files\NVIDIA GPU Computing Toolkit\CUDA",
    )) {
        return Some((found, false));
    }

    // Bundled runtime DLLs next to current executable (portable / installer layout).
    if let Ok(cur_exe) = std::env::current_exe()
        && let Some(dir) = cur_exe.parent()
        && dir_has_cuda_runtime_dll(dir)
    {
        return Some((dir.to_path_buf(), false));
    }

    None
}

/// Normalizes a CUDA root path (e.g. `.../CUDA/v12.6`) to its `bin/` directory when present,
/// or keeps the directory as-is when pointing directly at `bin/` or a DLL folder.
pub fn normalize_cuda_dir_candidate(path: &Path) -> Option<PathBuf> {
    if !path.is_dir() {
        return None;
    }
    let bin = path.join("bin");
    if bin.is_dir() {
        Some(bin)
    } else {
        Some(path.to_path_buf())
    }
}

/// Prepends `cuda_bin` to `PATH` so child `vox-worker` / `llama-server` processes resolve
/// `cudart64_*.dll` / `cublas64_*.dll` without modifying system-wide environment variables.
pub fn build_augmented_path_env(
    cuda_bin: Option<&Path>,
    existing_path: Option<&OsStr>,
) -> Option<OsString> {
    let dir = cuda_bin?;
    let mut paths = vec![dir.to_path_buf()];
    if let Some(existing) = existing_path {
        for p in std::env::split_paths(existing) {
            if p != dir {
                paths.push(p);
            }
        }
    }
    std::env::join_paths(paths).ok()
}

pub fn scan_windows_cuda_toolkit_root(root: &Path) -> Option<PathBuf> {
    if !root.is_dir() {
        return None;
    }
    let mut versions: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    versions.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    for ver in versions {
        if let Some(bin) = normalize_cuda_dir_candidate(&ver) {
            return Some(bin);
        }
    }
    None
}

fn detect_cuda_driver() -> bool {
    #[cfg(target_os = "windows")]
    {
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        Path::new(&system_root)
            .join("System32")
            .join("nvcuda.dll")
            .is_file()
    }
    #[cfg(target_os = "linux")]
    {
        [
            "/usr/lib/x86_64-linux-gnu/libcuda.so.1",
            "/usr/lib64/libcuda.so.1",
            "/usr/lib/libcuda.so.1",
        ]
        .iter()
        .any(|p| Path::new(p).exists())
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        false
    }
}

fn dir_has_cuda_runtime_dll(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            e.file_name()
                .to_str()
                .map(|n| n.to_ascii_lowercase())
                .is_some_and(|n| {
                    n.ends_with(".dll")
                        && (n.starts_with("cudart")
                            || n.starts_with("cublas")
                            || n == "ggml-cuda.dll")
                })
        })
}

fn dir_has_llama_gpu_dll(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            e.file_name()
                .to_str()
                .map(|n| n.to_ascii_lowercase())
                .is_some_and(|n| {
                    n == "ggml-cuda.dll" || n == "ggml-vulkan.dll" || n == "ggml-metal.dylib"
                })
        })
}

fn probe_llama_gpu_devices(bin: &Path, cuda_bin: Option<&Path>) -> Vec<String> {
    let mut cmd = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if let Some(aug_path) = build_augmented_path_env(cuda_bin, std::env::var_os("PATH").as_deref())
    {
        cmd.env("PATH", aug_path);
    }
    cmd.arg("--list-devices")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let Ok(output) = cmd.output() else {
        return Vec::new();
    };
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    parse_llama_list_devices(&combined)
}

/// Parses `llama-server --list-devices` output and extracts non-CPU accelerator lines
/// (e.g. `CUDA0: NVIDIA GeForce RTX 3080 ...`, `Metal: Apple M3 Pro`, `Vulkan0: ...`).
pub fn parse_llama_list_devices(raw: &str) -> Vec<String> {
    let mut devices = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if trimmed.is_empty()
            || lower.starts_with("available devices")
            || lower.starts_with("cpu")
            || lower.contains("ggml_metal_init")
        {
            continue;
        }
        if (lower.starts_with("cuda")
            || lower.starts_with("metal")
            || lower.starts_with("mtl")
            || lower.starts_with("vulkan")
            || lower.starts_with("rocm")
            || lower.starts_with("sycl"))
            && trimmed.contains(':')
        {
            devices.push(trimmed.to_string());
        }
    }
    devices
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn normalizes_cuda_root_and_llama_dir_candidates() {
        let root = tempdir().unwrap();
        let v126 = root.path().join("v12.6");
        let v126_bin = v126.join("bin");
        let v124_bin = root.path().join("v12.4").join("bin");
        std::fs::create_dir_all(&v126_bin).unwrap();
        std::fs::create_dir_all(&v124_bin).unwrap();

        assert_eq!(normalize_cuda_dir_candidate(&v126), Some(v126_bin.clone()));
        assert_eq!(
            normalize_cuda_dir_candidate(&v126_bin),
            Some(v126_bin.clone())
        );
        assert_eq!(scan_windows_cuda_toolkit_root(root.path()), Some(v126_bin));

        let llama_dir = tempdir().unwrap();
        let bin = llama_dir.path().join(llama_exe_name());
        std::fs::write(&bin, b"stub").unwrap();
        assert_eq!(
            normalize_llama_binary_candidate(llama_dir.path()),
            Some(bin.clone())
        );
        assert_eq!(normalize_llama_binary_candidate(&bin), Some(bin));
    }

    #[test]
    fn parses_llama_server_list_devices_output() {
        let sample = "\
Available devices:
  CUDA0: NVIDIA GeForce RTX 3080 Laptop GPU (16384 MiB, 15200 MiB free)
  MTL0: Apple M3 Pro (18432 MiB)
  CPU: host CPU
";
        let devs = parse_llama_list_devices(sample);
        assert_eq!(devs.len(), 2);
        assert!(devs[0].starts_with("CUDA0:"));
        assert!(devs[1].starts_with("MTL0:"));
    }

    #[test]
    fn prepends_cuda_bin_to_path_without_duplicates() {
        let dir = PathBuf::from("/opt/cuda/bin");
        let existing = std::env::join_paths([PathBuf::from("/usr/bin"), dir.clone()]).unwrap();
        let aug = build_augmented_path_env(Some(&dir), Some(existing.as_os_str())).unwrap();
        let parts: Vec<PathBuf> = std::env::split_paths(&aug).collect();
        assert_eq!(parts, vec![dir, PathBuf::from("/usr/bin")]);
    }
}
