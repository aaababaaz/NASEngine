use std::fs;
use std::path::Path;
use std::process::Command;

fn git_stdout(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn git_dirty() -> Option<bool> {
    let worktree_clean = Command::new("git")
        .args(["diff", "--quiet"])
        .status()
        .ok()?
        .success();
    if !worktree_clean {
        return Some(true);
    }
    let index_clean = Command::new("git")
        .args(["diff", "--cached", "--quiet"])
        .status()
        .ok()?
        .success();
    Some(!index_clean)
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    // Re-run when HEAD moves.
    let head_path = Path::new(".git/HEAD");
    if let Ok(head) = fs::read_to_string(head_path) {
        println!("cargo:rerun-if-changed=.git/HEAD");
        if let Some(r) = head.trim().strip_prefix("ref:").map(str::trim) {
            if !r.is_empty() {
                println!("cargo:rerun-if-changed=.git/{}", r);
            }
        }
    }

    let sha = git_stdout(&["rev-parse", "--short=12", "HEAD"]).unwrap_or_else(|| "unknown".into());
    let describe =
        git_stdout(&["describe", "--tags", "--dirty", "--always"]).unwrap_or_else(|| sha.clone());
    let dirty = git_dirty().unwrap_or(false);

    println!("cargo:rustc-env=NAS_ENGINE_GIT_SHA={}", sha);
    println!("cargo:rustc-env=NAS_ENGINE_GIT_DESCRIBE={}", describe);
    println!(
        "cargo:rustc-env=NAS_ENGINE_GIT_DIRTY={}",
        if dirty { "true" } else { "false" }
    );
}
