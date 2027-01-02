use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const APP_NAME: &str = "VoxDock";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WinBundleOptions {
    pub cuda: bool,
    pub zip: bool,
    pub installer: bool,
    pub llama_dir: Option<PathBuf>,
}

impl WinBundleOptions {
    pub fn parse(args: &[String]) -> Result<Self> {
        let mut opts = Self::default();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--cuda" => opts.cuda = true,
                "--zip" => opts.zip = true,
                "--installer" => opts.installer = true,
                "--llama-dir" => {
                    i += 1;
                    let Some(val) = args.get(i) else {
                        bail!("--llama-dir requires a directory path containing llama-server.exe");
                    };
                    opts.llama_dir = Some(PathBuf::from(val));
                }
                other => bail!(
                    "Unknown flag for bundle-windows: '{other}'. Supported: --cuda, --zip, --installer, --llama-dir <DIR>"
                ),
            }
            i += 1;
        }
        Ok(opts)
    }
}

/// Builds the Windows Release portable bundle (`voxdock.exe` + `vox-worker.exe` + optional
/// `llama-server.exe` & sibling DLLs) under `dist/VoxDock-<ver>-windows-<arch>/` and
/// optionally packages a `.zip` archive and/or an Inno Setup 6 installer.
pub fn run(root: &Path, opts: &WinBundleOptions) -> Result<()> {
    if !cfg!(target_os = "windows") {
        bail!("`cargo xtask bundle-windows` must be run on Windows");
    }

    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let mut build_args = vec![
        "build",
        "--locked",
        "--release",
        "--bin",
        "vox-worker",
        "--bin",
        "voxdock",
    ];
    if opts.cuda {
        build_args.extend(["--features", "vox-worker/cuda"]);
    }
    run_cmd(root, &cargo, &build_args)?;

    let version = read_workspace_version(root)?;
    let arch = windows_arch_label(std::env::consts::ARCH);
    let suffix = installer_suffix(opts.cuda);
    let release_dir = root.join("target").join("release");
    let dist_dir = root.join("dist");
    let bundle_name = format!("{APP_NAME}-{version}-windows-{arch}{suffix}");
    let bundle_dir = dist_dir.join(&bundle_name);

    if bundle_dir.exists() {
        fs::remove_dir_all(&bundle_dir)
            .with_context(|| format!("failed to clear {}", bundle_dir.display()))?;
    }
    fs::create_dir_all(&bundle_dir)?;

    let app_bin = release_dir.join("voxdock.exe");
    let worker_bin = release_dir.join("vox-worker.exe");
    fs::copy(&app_bin, bundle_dir.join("voxdock.exe"))
        .with_context(|| format!("failed to copy {}", app_bin.display()))?;
    fs::copy(&worker_bin, bundle_dir.join("vox-worker.exe"))
        .with_context(|| format!("failed to copy {}", worker_bin.display()))?;

    let icon_src = root.join("assets").join("icons").join("voxdock.ico");
    if icon_src.is_file() {
        fs::copy(&icon_src, bundle_dir.join("voxdock.ico"))
            .with_context(|| format!("failed to copy {}", icon_src.display()))?;
    }

    if let Some(llama_src) = resolve_llama_runtime_dir(root, opts.llama_dir.as_deref())? {
        let copied = copy_llama_runtime(&llama_src, &bundle_dir)?;
        println!(
            "Bundled llama-server runtime ({copied} files) from {}",
            llama_src.display()
        );
    } else {
        println!(
            "Note: llama-server.exe not found (pass --llama-dir <DIR>, set VOXDOCK_LLAMA_DIR, \
             or place llama-server.exe + DLLs under assets/llama-server/windows/)."
        );
    }

    let readme = format!(
        "VoxDock v{version} (Windows {arch})\r\n\
         \r\n\
         Run voxdock.exe directly. Keep vox-worker.exe (and llama-server.exe / DLLs if bundled) in the same directory.\r\n\
         Custom fine-tuned GGUF polish models go in:\r\n\
           %USERPROFILE%\\.VoxDock\\models\\voxdock-polish-qwen3-0.6b\\\r\n\
           %USERPROFILE%\\.VoxDock\\models\\voxdock-polish-qwen3-1.7b\\\r\n"
    );
    fs::write(bundle_dir.join("README.txt"), readme)?;
    println!("Built Windows portable bundle at {}", bundle_dir.display());

    if opts.zip {
        let zip_path = dist_dir.join(format!("{bundle_name}.zip"));
        if zip_path.exists() {
            fs::remove_file(&zip_path)?;
        }
        let ps_cmd = format!(
            "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
            bundle_dir.display(),
            zip_path.display()
        );
        run_cmd(
            &dist_dir,
            "powershell",
            &["-NoProfile", "-NonInteractive", "-Command", &ps_cmd],
        )?;
        println!("Created Windows ZIP archive: {}", zip_path.display());
    }

    if opts.installer {
        let setup_path = build_inno_installer(
            root,
            &dist_dir,
            &bundle_dir,
            &app_bin,
            &worker_bin,
            &version,
            arch,
            suffix,
        )?;
        println!("Created Windows installer:   {}", setup_path.display());
    }

    Ok(())
}

fn resolve_llama_runtime_dir(root: &Path, explicit: Option<&Path>) -> Result<Option<PathBuf>> {
    if let Some(dir) = explicit {
        if !dir.join("llama-server.exe").is_file() {
            bail!(
                "--llama-dir '{}' does not contain llama-server.exe",
                dir.display()
            );
        }
        return Ok(Some(dir.to_path_buf()));
    }
    if let Ok(env_dir) = std::env::var("VOXDOCK_LLAMA_DIR") {
        let p = PathBuf::from(env_dir.trim());
        if p.join("llama-server.exe").is_file() {
            return Ok(Some(p));
        }
    }
    if let Ok(env_bin) = std::env::var("VOXDOCK_LLAMA_SERVER") {
        let p = resolve_windows_shim_for_bundle(Path::new(env_bin.trim()));
        if p.is_file()
            && let Some(parent) = p.parent()
        {
            return Ok(Some(parent.to_path_buf()));
        }
    }
    for rel in [
        "assets/llama-server/windows",
        "third_party/llama-server/windows",
    ] {
        let p = root.join(rel);
        if p.join("llama-server.exe").is_file() {
            return Ok(Some(p));
        }
    }
    if let Ok(out) = Command::new("where").arg("llama-server.exe").output()
        && out.status.success()
        && let Some(first) = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
    {
        let resolved = resolve_windows_shim_for_bundle(Path::new(first));
        if let Some(parent) = resolved.parent()
            && parent.join("llama-server.exe").is_file()
        {
            return Ok(Some(parent.to_path_buf()));
        }
    }
    Ok(None)
}

fn resolve_windows_shim_for_bundle(path: &Path) -> PathBuf {
    let shim_cfg = path.with_extension("shim");
    if shim_cfg.is_file()
        && let Ok(text) = fs::read_to_string(&shim_cfg)
    {
        for line in text.trim_start_matches('\u{feff}').lines() {
            if let Some((k, v)) = line.trim().split_once('=')
                && k.trim().eq_ignore_ascii_case("path")
            {
                let raw = PathBuf::from(v.trim().trim_matches('"').trim_matches('\'').trim());
                let target = if raw.is_relative()
                    && let Some(parent) = path.parent()
                {
                    parent.join(raw)
                } else {
                    raw
                };
                if target.is_file() {
                    return target;
                }
            }
        }
    }
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = resolved.to_string_lossy();
    if let Some(local) = raw.strip_prefix(r"\\?\") {
        return PathBuf::from(local);
    }
    resolved
}

fn copy_llama_runtime(src_dir: &Path, dest_dir: &Path) -> Result<usize> {
    let mut count = 0;
    let exe = src_dir.join("llama-server.exe");
    fs::copy(&exe, dest_dir.join("llama-server.exe"))
        .with_context(|| format!("failed to copy {}", exe.display()))?;
    count += 1;

    for entry in fs::read_dir(src_dir)
        .with_context(|| format!("failed to read llama runtime dir {}", src_dir.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
            && let Some(name) = path.file_name()
        {
            fs::copy(&path, dest_dir.join(name))
                .with_context(|| format!("failed to copy {}", path.display()))?;
            count += 1;
        }
    }
    Ok(count)
}

#[allow(clippy::too_many_arguments)]
fn build_inno_installer(
    root: &Path,
    dist_dir: &Path,
    bundle_dir: &Path,
    app_bin: &Path,
    worker_bin: &Path,
    version: &str,
    arch: &str,
    suffix: &str,
) -> Result<PathBuf> {
    let iss_script = root.join("scripts").join("windows-installer.iss");
    if !iss_script.is_file() {
        bail!("Inno Setup script not found at {}", iss_script.display());
    }
    let iscc = find_iscc_executable()?;
    let ver_arg = format!("/DAppVersion={version}");
    let arch_arg = format!("/DAppArch={arch}");
    let suffix_arg = format!("/DInstallerSuffix={suffix}");
    let bundle_arg = format!("/DBundleDir={}", bundle_dir.display());
    let app_arg = format!("/DAppExe={}", app_bin.display());
    let worker_arg = format!("/DWorkerExe={}", worker_bin.display());
    let out_arg = format!("/DOutputDir={}", dist_dir.display());
    let iss_arg = iss_script.to_string_lossy().to_string();

    run_cmd(
        root,
        iscc.to_string_lossy().as_ref(),
        &[
            &ver_arg,
            &arch_arg,
            &suffix_arg,
            &bundle_arg,
            &app_arg,
            &worker_arg,
            &out_arg,
            &iss_arg,
        ],
    )?;

    let setup_path = dist_dir.join(installer_filename(version, arch, suffix));
    if !setup_path.is_file() {
        bail!(
            "ISCC succeeded but expected installer was not found at {}",
            setup_path.display()
        );
    }
    Ok(setup_path)
}

fn find_iscc_executable() -> Result<PathBuf> {
    if let Ok(explicit) = std::env::var("ISCC_PATH") {
        let p = PathBuf::from(explicit.trim());
        if p.is_file() {
            return Ok(p);
        }
    }
    if let Ok(out) = Command::new("where").arg("ISCC.exe").output()
        && out.status.success()
        && let Some(first) = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
    {
        return Ok(PathBuf::from(first));
    }

    let mut candidates = Vec::new();
    for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(base) = std::env::var(env_key) {
            candidates.push(PathBuf::from(base).join("Inno Setup 6").join("ISCC.exe"));
        }
    }
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local_app)
                .join("Programs")
                .join("Inno Setup 6")
                .join("ISCC.exe"),
        );
    }

    for candidate in candidates {
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    bail!(
        "Inno Setup 6 (ISCC.exe) is required for `--installer`. \
         Install it via `winget install JRSoftware.InnoSetup` or `choco install innosetup`, \
         or set ISCC_PATH / put ISCC.exe on PATH."
    )
}

fn windows_arch_label(arch: &str) -> &str {
    match arch {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    }
}

fn installer_suffix(cuda: bool) -> &'static str {
    if cuda { "-cuda" } else { "" }
}

fn installer_filename(version: &str, arch: &str, suffix: &str) -> String {
    format!("{APP_NAME}-{version}-windows-{arch}{suffix}-setup.exe")
}

fn run_cmd(cwd: &Path, program: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .status()
        .with_context(|| format!("failed to spawn `{program}`"))?;
    if !status.success() {
        bail!("command `{program} {}` failed ({status})", args.join(" "));
    }
    Ok(())
}

fn read_workspace_version(root: &Path) -> Result<String> {
    let manifest = fs::read_to_string(PathBuf::from(root).join("Cargo.toml"))?;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("version = ") {
            return Ok(rest.trim().trim_matches('"').to_string());
        }
    }
    Ok("0.1.0".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bundle_windows_flags() {
        let args = vec![
            "--cuda".to_string(),
            "--zip".to_string(),
            "--installer".to_string(),
            "--llama-dir".to_string(),
            "C:\\tools\\llama".to_string(),
        ];
        let opts = WinBundleOptions::parse(&args).unwrap();
        assert!(opts.cuda);
        assert!(opts.zip);
        assert!(opts.installer);
        assert_eq!(opts.llama_dir, Some(PathBuf::from("C:\\tools\\llama")));
        assert!(WinBundleOptions::parse(&["--bad".to_string()]).is_err());
        assert!(WinBundleOptions::parse(&["--llama-dir".to_string()]).is_err());
    }

    #[test]
    fn copies_llama_server_and_sibling_dlls_only() {
        let src = tempfile::tempdir().unwrap();
        let dst = tempfile::tempdir().unwrap();
        fs::write(src.path().join("llama-server.exe"), b"exe").unwrap();
        fs::write(src.path().join("ggml.dll"), b"dll1").unwrap();
        fs::write(src.path().join("ggml-cuda.DLL"), b"dll2").unwrap();
        fs::write(src.path().join("README.md"), b"skip").unwrap();

        let copied = copy_llama_runtime(src.path(), dst.path()).unwrap();
        assert_eq!(copied, 3);
        assert!(dst.path().join("llama-server.exe").is_file());
        assert!(dst.path().join("ggml.dll").is_file());
        assert!(dst.path().join("ggml-cuda.DLL").is_file());
        assert!(!dst.path().join("README.md").exists());
    }

    #[test]
    fn maps_windows_arch_labels_and_installer_names() {
        assert_eq!(windows_arch_label("x86_64"), "x64");
        assert_eq!(windows_arch_label("aarch64"), "arm64");
        assert_eq!(
            installer_filename("0.1.0", "x64", installer_suffix(false)),
            "VoxDock-0.1.0-windows-x64-setup.exe"
        );
        assert_eq!(
            installer_filename("0.1.0", "x64", installer_suffix(true)),
            "VoxDock-0.1.0-windows-x64-cuda-setup.exe"
        );
    }
}
