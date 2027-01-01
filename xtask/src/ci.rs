use crate::check_loc;
use anyhow::{Context, Result, bail};
use std::path::Path;
use std::process::Command;

pub fn run_pre_commit(root: &Path) -> Result<()> {
    check_loc::run(root)?;
    run_cargo(
        root,
        &[
            "clippy",
            "-q",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    run_cargo(
        root,
        &[
            "test",
            "-p",
            "vox-core",
            "-p",
            "vox-i18n",
            "-p",
            "vox-store",
            "-p",
            "vox-audio",
            "-p",
            "vox-os",
            "-p",
            "vox-models",
            "-p",
            "xtask",
        ],
    )?;
    Ok(())
}

pub fn run_ci(root: &Path) -> Result<()> {
    check_loc::run(root)?;
    run_cargo(
        root,
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    run_cargo(root, &["build", "--bin", "vox-worker"])?;
    run_cargo(root, &["test", "--workspace", "--all-targets"])?;
    Ok(())
}

pub fn run_check(root: &Path) -> Result<()> {
    run_cargo(root, &["check", "--workspace", "--all-targets"])
}

pub fn run_test(root: &Path) -> Result<()> {
    run_cargo(root, &["build", "--bin", "vox-worker"])?;
    run_cargo(root, &["test", "--workspace", "--all-targets"])
}

fn run_cargo(root: &Path, args: &[&str]) -> Result<()> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let status = Command::new(&cargo)
        .current_dir(root)
        .args(args)
        .status()
        .with_context(|| format!("failed to execute `{cargo} {}`", args.join(" ")))?;
    if !status.success() {
        bail!(
            "command `{cargo} {}` failed with status {status}",
            args.join(" ")
        );
    }
    Ok(())
}
