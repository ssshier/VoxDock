use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const APP_NAME: &str = "VoxDock";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WinBundleOptions {
    pub cuda: bool,
    pub zip: bool,
}

impl WinBundleOptions {
    pub fn parse(args: &[String]) -> Result<Self> {
        let mut opts = Self::default();
        for arg in args {
            match arg.as_str() {
                "--cuda" => opts.cuda = true,
                "--zip" => opts.zip = true,
                other => bail!(
                    "Unknown flag for bundle-windows: '{other}'. Supported: --cuda, --zip"
                ),
            }
        }
        Ok(opts)
    }
}

/// Builds the Windows Release portable bundle (`voxdock.exe` + `vox-worker.exe`)
/// under `dist/VoxDock-<ver>-windows-<arch>/` and optionally packages a `.zip` archive.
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
    let release_dir = root.join("target").join("release");
    let dist_dir = root.join("dist");
    let bundle_name = format!("{APP_NAME}-{version}-windows-{arch}");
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

    let readme = format!(
        "VoxDock v{version} (Windows {arch})\r\n\
         \r\n\
         Run voxdock.exe directly. Keep vox-worker.exe in the same directory.\r\n\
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

    Ok(())
}

fn windows_arch_label(arch: &str) -> &str {
    match arch {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    }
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
        let args = vec!["--cuda".to_string(), "--zip".to_string()];
        let opts = WinBundleOptions::parse(&args).unwrap();
        assert!(opts.cuda);
        assert!(opts.zip);
        assert!(WinBundleOptions::parse(&["--bad".to_string()]).is_err());
    }

    #[test]
    fn maps_windows_arch_labels() {
        assert_eq!(windows_arch_label("x86_64"), "x64");
        assert_eq!(windows_arch_label("aarch64"), "arm64");
    }
}
