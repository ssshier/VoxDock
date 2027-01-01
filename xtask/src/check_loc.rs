use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_LOC: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocViolation {
    pub path: PathBuf,
    pub lines: usize,
}

pub fn run(workspace_root: &Path) -> Result<()> {
    verify_zero_baseline(workspace_root)?;
    let violations = scan_workspace(workspace_root, MAX_LOC)?;

    if !violations.is_empty() {
        eprintln!("LOC gate failed (limit: {MAX_LOC} lines per .rs file):");
        for v in &violations {
            eprintln!("  - {}: {} lines", v.path.display(), v.lines);
        }
        bail!("{} file(s) exceeded {MAX_LOC} LOC", violations.len());
    }

    println!("LOC check passed (all handwritten .rs files <= {MAX_LOC} lines, 0 exemptions).");
    Ok(())
}

fn verify_zero_baseline(workspace_root: &Path) -> Result<()> {
    let baseline = workspace_root.join("xtask/loc_baseline.txt");
    if !baseline.exists() {
        return Ok(());
    }
    let content = fs::read_to_string(&baseline)
        .with_context(|| format!("failed to read {}", baseline.display()))?;
    let active_entries: Vec<&str> = content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    if !active_entries.is_empty() {
        bail!(
            "xtask/loc_baseline.txt must stay at 0 exemptions, found {} entry/entries",
            active_entries.len()
        );
    }
    Ok(())
}

pub fn scan_workspace(workspace_root: &Path, limit: usize) -> Result<Vec<LocViolation>> {
    let mut violations = Vec::new();
    for dir_name in ["crates", "xtask"] {
        let dir = workspace_root.join(dir_name);
        if dir.exists() {
            collect_violations(&dir, workspace_root, limit, &mut violations)?;
        }
    }
    violations.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(violations)
}

fn collect_violations(
    dir: &Path,
    root: &Path,
    limit: usize,
    out: &mut Vec<LocViolation>,
) -> Result<()> {
    for entry in fs::read_dir(dir).with_context(|| format!("failed to read {}", dir.display()))? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(name, "target" | ".git") {
                continue;
            }
            collect_violations(&path, root, limit, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let lines = count_lines(&path)?;
            if lines > limit {
                let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                out.push(LocViolation { path: rel, lines });
            }
        }
    }
    Ok(())
}

fn count_lines(path: &Path) -> Result<usize> {
    let content =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    Ok(content.lines().count())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn passes_when_files_within_limit_and_baseline_empty() {
        let dir = tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("crates/demo/src")).unwrap();
        fs::create_dir_all(dir.path().join("xtask")).unwrap();
        fs::write(dir.path().join("xtask/loc_baseline.txt"), "# zero\n").unwrap();
        fs::write(
            dir.path().join("crates/demo/src/lib.rs"),
            "fn ok() {}\n".repeat(10),
        )
        .unwrap();

        assert!(run(dir.path()).is_ok());
    }

    #[test]
    fn fails_when_file_exceeds_limit() {
        let dir = tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("crates/demo/src")).unwrap();
        fs::write(
            dir.path().join("crates/demo/src/big.rs"),
            "let x = 1;\n".repeat(MAX_LOC + 1),
        )
        .unwrap();

        let violations = scan_workspace(dir.path(), MAX_LOC).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].lines, MAX_LOC + 1);
    }

    #[test]
    fn rejects_non_empty_baseline_exemptions() {
        let dir = tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("xtask")).unwrap();
        fs::write(
            dir.path().join("xtask/loc_baseline.txt"),
            "crates/demo/src/big.rs\n",
        )
        .unwrap();

        assert!(run(dir.path()).is_err());
    }
}
