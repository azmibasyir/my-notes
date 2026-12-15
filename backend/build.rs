//! Embeds release metadata into the binary so the frontend can show which
//! commit is actually deployed.

use std::path::Path;
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (!value.is_empty()).then_some(value)
}

fn rerun_on_head_change() {
    let git_dir = Path::new("../.git");
    if !git_dir.exists() {
        return;
    }
    println!("cargo:rerun-if-changed=../.git/HEAD");
    if let Ok(head) = std::fs::read_to_string(git_dir.join("HEAD"))
        && let Some(ref_path) = head.trim().strip_prefix("ref: ")
    {
        println!("cargo:rerun-if-changed=../.git/{ref_path}");
    }
}

fn main() {
    // Build scripts run with the package directory (`backend/`) as cwd.
    rerun_on_head_change();
    println!("cargo:rerun-if-changed=build.rs");

    let commit = git(&["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=APP_GIT_COMMIT={commit}");

    if let Some(date) = git(&["show", "-s", "--format=%cI", "HEAD"]) {
        println!("cargo:rustc-env=APP_GIT_COMMIT_DATE={date}");
    }
}
