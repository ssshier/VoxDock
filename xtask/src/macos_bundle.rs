use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const APP_NAME: &str = "VoxDock";
const BUNDLE_ID: &str = "com.voxdock.app";
const WORKER_ID: &str = "com.voxdock.app.worker";
const DEFAULT_LOCAL_CERT: &str = "VoxDock Local";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BundleOptions {
    pub install: bool,
    pub dmg: bool,
    pub force_adhoc: bool,
    pub identity: Option<String>,
}

impl BundleOptions {
    pub fn parse(args: &[String]) -> Result<Self> {
        let mut opts = Self::default();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--install" => opts.install = true,
                "--dmg" => opts.dmg = true,
                "--adhoc" => opts.force_adhoc = true,
                "--identity" => {
                    i += 1;
                    let Some(val) = args.get(i) else {
                        bail!("--identity requires a signing certificate name");
                    };
                    opts.identity = Some(val.clone());
                }
                other => bail!(
                    "Unknown flag for bundle-macos: '{other}'. Supported: --install, --dmg, --adhoc, --identity <NAME>"
                ),
            }
            i += 1;
        }
        Ok(opts)
    }
}

/// Builds the macOS Release `dist/VoxDock.app` bundle (`voxdock` + `vox-worker` + `voxdock.icns`),
/// validates `Info.plist` with `plutil -lint`, signs inside-out using either a persistent
/// local/Developer ID identity (so TCC permissions survive rebuilds) or ad-hoc (`--adhoc`),
/// optionally emits `dist/VoxDock-<ver>-macos-<arch>.{dmg,zip}` + `dist/SHA256SUMS`,
/// and optionally installs to `/Applications/VoxDock.app`.
pub fn run(root: &Path, opts: &BundleOptions) -> Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("`cargo xtask bundle-macos` is only supported on macOS");
    }

    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    run_cmd(
        root,
        &cargo,
        &[
            "build",
            "--locked",
            "--release",
            "--bin",
            "vox-worker",
            "--bin",
            "voxdock",
        ],
    )?;

    let version = read_workspace_version(root)?;
    let release_dir = root.join("target").join("release");
    let dist_dir = root.join("dist");
    let app_dir = dist_dir.join(format!("{APP_NAME}.app"));
    let contents_dir = app_dir.join("Contents");
    let macos_dir = contents_dir.join("MacOS");
    let resources_dir = contents_dir.join("Resources");

    if app_dir.exists() {
        fs::remove_dir_all(&app_dir)
            .with_context(|| format!("failed to clear {}", app_dir.display()))?;
    }
    fs::create_dir_all(&macos_dir)?;
    fs::create_dir_all(&resources_dir)?;

    let app_bin = release_dir.join("voxdock");
    let worker_bin = release_dir.join("vox-worker");
    let bundled_app = macos_dir.join("voxdock");
    let bundled_worker = macos_dir.join("vox-worker");
    fs::copy(&app_bin, &bundled_app)
        .with_context(|| format!("failed to copy {}", app_bin.display()))?;
    fs::copy(&worker_bin, &bundled_worker)
        .with_context(|| format!("failed to copy {}", worker_bin.display()))?;

    install_app_icon(root, &resources_dir)?;

    let plist_path = contents_dir.join("Info.plist");
    fs::write(&plist_path, render_info_plist(&version))?;
    fs::write(contents_dir.join("PkgInfo"), "APPL????")?;
    run_cmd(root, "plutil", &["-lint", plist_path.to_string_lossy().as_ref()])?;

    let identity = resolve_signing_identity(opts);
    println!(
        "Signing {APP_NAME}.app with identity: {}",
        identity_label(&identity)
    );

    // Inside-out signing: sign nested worker binary first, then main binary, then .app bundle.
    sign_target(&bundled_worker, WORKER_ID, &identity)?;
    sign_target(&bundled_app, BUNDLE_ID, &identity)?;
    sign_target(&app_dir, BUNDLE_ID, &identity)?;
    verify_signature(&app_dir)?;
    println!(
        "Built & signed {} (v{}, {}) at {}",
        APP_NAME,
        version,
        identity_label(&identity),
        app_dir.display()
    );
    if identity == "-" && !opts.force_adhoc {
        println!(
            "Tip: create a self-signed Code Signing cert named '{DEFAULT_LOCAL_CERT}' in Keychain Access \
             so macOS Accessibility/Input Monitoring permissions persist across rebuilds."
        );
    }

    if opts.dmg {
        let (dmg_path, zip_path, sums_path) = build_release_archives(&dist_dir, &app_dir, &version)?;
        println!("Created distributable DMG: {}", dmg_path.display());
        println!("Created distributable ZIP: {}", zip_path.display());
        println!("Updated checksums file:   {}", sums_path.display());
    }

    if opts.install {
        let dest = PathBuf::from("/Applications").join(format!("{APP_NAME}.app"));
        if dest.exists() {
            fs::remove_dir_all(&dest)
                .with_context(|| format!("failed to remove existing {}", dest.display()))?;
        }
        run_cmd(
            root,
            "ditto",
            &[
                app_dir.to_string_lossy().as_ref(),
                dest.to_string_lossy().as_ref(),
            ],
        )?;
        let _ = Command::new("xattr")
            .args(["-dr", "com.apple.quarantine"])
            .arg(&dest)
            .status();
        verify_signature(&dest)?;
        println!("Installed app to {}", dest.display());
    }

    Ok(())
}

fn install_app_icon(root: &Path, resources_dir: &Path) -> Result<()> {
    let icon_src = root.join("assets").join("icons").join("voxdock.icns");
    let icon_dest = resources_dir.join("voxdock.icns");
    if icon_src.is_file() {
        fs::copy(&icon_src, &icon_dest)
            .with_context(|| format!("failed to copy {}", icon_src.display()))?;
        return Ok(());
    }

    let svg_src = root.join("assets").join("icons").join("voxdock-icon.svg");
    if !svg_src.is_file() {
        return Ok(());
    }
    let tmp_dir = resources_dir.join(".icon-tmp");
    if tmp_dir.exists() {
        fs::remove_dir_all(&tmp_dir)?;
    }
    let png = tmp_dir.join("icon.png");
    let iconset = tmp_dir.join("VoxDock.iconset");
    fs::create_dir_all(&iconset)?;
    run_cmd(root, "sips", &["-s", "format", "png", svg_src.to_string_lossy().as_ref(), "--out", png.to_string_lossy().as_ref()])?;
    for size in [16u32, 32, 128, 256, 512] {
        let double = size * 2;
        let out_1x = iconset.join(format!("icon_{size}x{size}.png"));
        let out_2x = iconset.join(format!("icon_{size}x{size}@2x.png"));
        let s1 = size.to_string();
        let s2 = double.to_string();
        run_cmd(root, "sips", &["-z", &s1, &s1, png.to_string_lossy().as_ref(), "--out", out_1x.to_string_lossy().as_ref()])?;
        run_cmd(root, "sips", &["-z", &s2, &s2, png.to_string_lossy().as_ref(), "--out", out_2x.to_string_lossy().as_ref()])?;
    }
    run_cmd(root, "iconutil", &["-c", "icns", iconset.to_string_lossy().as_ref(), "-o", icon_dest.to_string_lossy().as_ref()])?;
    let _ = fs::remove_dir_all(&tmp_dir);
    Ok(())
}

fn macos_arch_label(arch: &str) -> &str {
    match arch {
        "aarch64" => "arm64",
        other => other,
    }
}

fn build_release_archives(
    dist_dir: &Path,
    app_dir: &Path,
    version: &str,
) -> Result<(PathBuf, PathBuf, PathBuf)> {
    let arch = macos_arch_label(std::env::consts::ARCH);
    let dmg_name = format!("{APP_NAME}-{version}-macos-{arch}.dmg");
    let zip_name = format!("{APP_NAME}-{version}-macos-{arch}.zip");
    let dmg_path = dist_dir.join(&dmg_name);
    let zip_path = dist_dir.join(&zip_name);
    let staging_dir = dist_dir.join(".dmg-staging");

    if staging_dir.exists() {
        fs::remove_dir_all(&staging_dir)?;
    }
    if dmg_path.exists() {
        fs::remove_file(&dmg_path)?;
    }
    if zip_path.exists() {
        fs::remove_file(&zip_path)?;
    }
    fs::create_dir_all(&staging_dir)?;

    let staged_app = staging_dir.join(format!("{APP_NAME}.app"));
    run_cmd(
        dist_dir,
        "ditto",
        &[
            app_dir.to_string_lossy().as_ref(),
            staged_app.to_string_lossy().as_ref(),
        ],
    )?;
    #[cfg(unix)]
    std::os::unix::fs::symlink("/Applications", staging_dir.join("Applications"))?;

    create_dmg_from_folder(dist_dir, &staging_dir, &dmg_path)?;
    let _ = fs::remove_dir_all(&staging_dir);

    run_cmd(
        dist_dir,
        "ditto",
        &["-c", "-k", "--sequesterRsrc", "--keepParent", app_dir.to_string_lossy().as_ref(), zip_path.to_string_lossy().as_ref()],
    )?;

    let sums_out = Command::new("shasum")
        .args(["-a", "256", &dmg_name, &zip_name])
        .current_dir(dist_dir)
        .output()
        .context("failed to run shasum -a 256")?;
    if !sums_out.status.success() {
        bail!("shasum failed ({})", sums_out.status);
    }
    let sums_path = dist_dir.join("SHA256SUMS");
    fs::write(&sums_path, sums_out.stdout)?;

    Ok((dmg_path, zip_path, sums_path))
}

fn create_dmg_from_folder(dist_dir: &Path, staging_dir: &Path, dmg_path: &Path) -> Result<()> {
    let staging = staging_dir.to_string_lossy();
    let dmg = dmg_path.to_string_lossy();

    // Prefer `diskutil image create from` (macOS 26+) to eliminate `hdiutil create` deprecation
    // warnings, while keeping `hdiutil create` fallback for older macOS releases.
    let diskutil_supported = Command::new("diskutil")
        .args(["image", "create", "from", "-h"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());

    if diskutil_supported {
        return run_cmd(
            dist_dir,
            "diskutil",
            &[
                "image",
                "create",
                "from",
                "--format",
                "UDZO",
                "--volumeName",
                APP_NAME,
                staging.as_ref(),
                dmg.as_ref(),
            ],
        );
    }

    run_cmd(
        dist_dir,
        "hdiutil",
        &[
            "create",
            "-volname",
            APP_NAME,
            "-srcfolder",
            staging.as_ref(),
            "-ov",
            "-format",
            "UDZO",
            dmg.as_ref(),
        ],
    )
}

fn identity_label(identity: &str) -> String {
    if identity == "-" {
        "ad-hoc (-)".to_string()
    } else {
        format!("certificate '{identity}'")
    }
}

fn resolve_signing_identity(opts: &BundleOptions) -> String {
    if opts.force_adhoc {
        return "-".to_string();
    }
    if let Some(ref explicit) = opts.identity {
        return explicit.clone();
    }
    if let Ok(env_id) = std::env::var("VOXDOCK_CODESIGN_IDENTITY") {
        let trimmed = env_id.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Ok(out) = Command::new("security")
        .args(["find-identity", "-v", "-p", "codesigning"])
        .output()
        && out.status.success()
    {
        let stdout = String::from_utf8_lossy(&out.stdout);
        if let Some(found) = pick_preferred_identity(&stdout) {
            return found;
        }
    }
    "-".to_string()
}

fn pick_preferred_identity(security_output: &str) -> Option<String> {
    let names: Vec<String> = security_output
        .lines()
        .filter_map(|line| {
            let start = line.find('"')?;
            let rest = &line[start + 1..];
            let end = rest.rfind('"')?;
            Some(rest[..end].to_string())
        })
        .collect();

    for preferred in [DEFAULT_LOCAL_CERT, "Developer ID Application", "VoxDock"] {
        if let Some(hit) = names.iter().find(|n| n.contains(preferred)) {
            return Some(hit.clone());
        }
    }
    None
}

fn sign_target(target: &Path, identifier: &str, identity: &str) -> Result<()> {
    let mut cmd = Command::new("codesign");
    cmd.args(["--force", "--sign", identity, "--identifier", identifier]);
    if identity != "-" {
        cmd.arg("--timestamp=none");
    }
    let status = cmd
        .arg(target)
        .status()
        .with_context(|| format!("failed to run codesign on {}", target.display()))?;
    if !status.success() {
        bail!("codesign failed for {} ({status})", target.display());
    }
    Ok(())
}

fn verify_signature(target: &Path) -> Result<()> {
    let status = Command::new("codesign")
        .args(["--verify", "--deep", "--strict", "--verbose=2"])
        .arg(target)
        .status()
        .with_context(|| format!("failed to verify codesign on {}", target.display()))?;
    if !status.success() {
        bail!("codesign verification failed for {} ({status})", target.display());
    }
    Ok(())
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
    let manifest = fs::read_to_string(root.join("Cargo.toml"))?;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("version = ") {
            return Ok(rest.trim().trim_matches('"').to_string());
        }
    }
    Ok("0.1.0".to_string())
}

fn render_info_plist(version: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>zh_CN</string>
    <key>CFBundleDisplayName</key>
    <string>{APP_NAME}</string>
    <key>CFBundleExecutable</key>
    <string>voxdock</string>
    <key>CFBundleIconFile</key>
    <string>voxdock.icns</string>
    <key>CFBundleIdentifier</key>
    <string>{BUNDLE_ID}</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>{APP_NAME}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>{version}</string>
    <key>CFBundleVersion</key>
    <string>{version}</string>
    <key>LSMinimumSystemVersion</key>
    <string>14.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSMicrophoneUsageDescription</key>
    <string>VoxDock 需要访问麦克风以在本地离线录制语音并完成语音听写与声音克隆。</string>
    <key>NSAppleEventsUsageDescription</key>
    <string>VoxDock 需要辅助功能与系统事件权限以将听写文本自动注入当前活动窗口。</string>
</dict>
</plist>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bundle_macos_flags() {
        let args: Vec<String> = vec![
            "--install",
            "--dmg",
            "--adhoc",
            "--identity",
            "VoxDock Local",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let opts = BundleOptions::parse(&args).unwrap();
        assert!(opts.install);
        assert!(opts.dmg);
        assert!(opts.force_adhoc);
        assert_eq!(opts.identity.as_deref(), Some("VoxDock Local"));
    }

    #[test]
    fn maps_rust_arch_to_macos_release_naming() {
        assert_eq!(macos_arch_label("aarch64"), "arm64");
        assert_eq!(macos_arch_label("x86_64"), "x86_64");
    }

    #[test]
    fn prefers_voxdock_local_or_developer_id_identity() {
        let out = r#"
  1) AAAA1111 "Apple Development: someone@example.com"
  2) BBBB2222 "VoxDock Local"
     2 valid identities found
"#;
        assert_eq!(
            pick_preferred_identity(out).as_deref(),
            Some("VoxDock Local")
        );
        assert_eq!(pick_preferred_identity("0 valid identities found"), None);
    }
}
