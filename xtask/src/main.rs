mod check_loc;
mod ci;
mod macos_bundle;
mod windows_bundle;

use anyhow::{Result, bail};
use std::env;
use std::path::PathBuf;

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let root = workspace_root()?;

    match args.first().map(String::as_str) {
        Some("check-loc") => check_loc::run(&root),
        Some("pre-commit") => ci::run_pre_commit(&root),
        Some("ci") => ci::run_ci(&root),
        Some("check") => ci::run_check(&root),
        Some("test") => ci::run_test(&root),
        Some("bundle-macos") => {
            let opts = macos_bundle::BundleOptions::parse(&args[1..])?;
            macos_bundle::run(&root, &opts)
        }
        Some("bundle-windows") => {
            let opts = windows_bundle::WinBundleOptions::parse(&args[1..])?;
            windows_bundle::run(&root, &opts)
        }
        Some("--help" | "-h") | None => {
            print_usage();
            Ok(())
        }
        Some(cmd) => bail!("Unknown xtask command: '{cmd}'. Run `cargo xtask --help`."),
    }
}

fn workspace_root() -> Result<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()
        .ok_or_else(|| anyhow::anyhow!("xtask must live directly under the workspace root"))?;
    Ok(root.to_path_buf())
}

fn print_usage() {
    println!(
        "VoxDock xtask runner\n\
         \n\
         Usage:\n\
         \tcargo xtask check-loc                                           Enforce <= 500 LOC per handwritten .rs file (zero exemptions)\n\
         \tcargo xtask pre-commit                                          Fast local gate (check-loc + clippy + core unit tests)\n\
         \tcargo xtask ci                                                  Full CI gate (check-loc + clippy -D warnings + workspace tests)\n\
         \tcargo xtask check                                               Run cargo check across workspace\n\
         \tcargo xtask test                                                Run cargo test across workspace\n\
         \tcargo xtask bundle-macos [--install] [--dmg] [--adhoc] [--identity NAME]  Build/sign macOS Release VoxDock.app & optional DMG\n\
         \tcargo xtask bundle-windows [--cuda] [--zip] [--installer] [--llama-dir DIR]  Build Windows bundle, ZIP & Inno Setup installer (auto-bundles llama-server.exe + DLLs)"
    );
}
