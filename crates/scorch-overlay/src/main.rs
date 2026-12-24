// SPDX-License-Identifier: MPL-2.0
//! Prepare a checkout of the exact Servo revision used by Scorch.
use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const REVISION: &str = include_str!("../../../engine/servo-revision.txt");
const PATCH: &str = include_str!("../../../engine/servo.patch");
const COPIES: &[(&str, &str)] = &[
    ("engine/ignite_flow.rs", "components/net/ignite_flow.rs"),
    (
        "engine/ignite_flow_tests.rs",
        "components/net/tests/ignite_flow.rs",
    ),
    (
        "engine/ignite_runtime.rs",
        "components/net/ignite_runtime.rs",
    ),
    (
        "engine/ignite_texture.rs",
        "components/paint/ignite_texture.rs",
    ),
    ("assets/icons/png/scorch-64.png", "resources/servo_64.png"),
    ("assets/icons/scorch.ico", "resources/servo.ico"),
];

// The checkout may live inside Scorch or in a separate directory.
// Both inputs are canonical, so '..' never traverses a symlink here.
fn crates_path(checkout: &Path, crates: &Path) -> Result<String> {
    let mut base = checkout;
    let mut relative = PathBuf::new();
    while !crates.starts_with(base) {
        base = base
            .parent()
            .ok_or("checkout and crates must share a volume")?;
        relative.push("..");
    }
    relative.push(crates.strip_prefix(base)?);
    let path = relative.to_str().ok_or("non-UTF-8 crate path")?;
    if path.contains('"') || path.chars().any(char::is_control) {
        return Err("invalid Cargo manifest path".into());
    }
    Ok(path.replace(std::path::MAIN_SEPARATOR, "/"))
}

fn git_apply(checkout: &Path, patch: &str, options: &[&str]) -> Result<Output> {
    let mut child = Command::new("git")
        .current_dir(checkout)
        .arg("apply")
        .args(options)
        .arg("-")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let written = child.stdin.take().unwrap().write_all(patch.as_bytes());
    let output = child.wait_with_output()?;
    written?;
    Ok(output)
}

fn prepare(root: &Path, checkout: &Path) -> Result<()> {
    if !checkout.join(".git").exists() {
        return Err("expected Servo Git checkout at the supplied path".into());
    }
    let head = Command::new("git")
        .current_dir(checkout)
        .args(["rev-parse", "--verify", "HEAD"])
        .output()?;
    let actual = std::str::from_utf8(&head.stdout)?.trim();
    let expected = REVISION.trim();
    if !head.status.success() || actual != expected {
        return Err(format!("expected Servo {expected}, got {actual}").into());
    }

    // Read every source before touching the checkout. Git checks the entire
    // patch as one unit and leaves incompatible edits alone.
    let mut copies = Vec::new();
    for (src, dst) in COPIES {
        let dest = checkout.join(dst);
        let parent = dest.parent().unwrap().canonicalize()?;
        if !parent.starts_with(checkout) || dest.is_symlink() {
            return Err(format!("invalid destination {dst}").into());
        }
        copies.push((fs::read(root.join(src))?, dest));
    }
    let path = crates_path(checkout, &root.join("crates"))?;
    let patch = PATCH
        .replace("\r\n", "\n")
        .replace("@SCORCH_CRATES@", &path);
    let applied = git_apply(checkout, &patch, &["--reverse", "--check"])?;
    if !applied.status.success() {
        let result = git_apply(checkout, &patch, &[])?;
        if !result.status.success() {
            return Err(String::from_utf8_lossy(&result.stderr).into_owned().into());
        }
    }
    for (bytes, dest) in copies {
        if fs::read(&dest).ok().as_ref() != Some(&bytes) {
            fs::write(dest, bytes)?;
        }
    }
    println!("Scorch overlay applied to Servo {actual}");
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let usage = "usage: cargo run -p scorch-overlay -- <servo-checkout>";
    let checkout = PathBuf::from(args.next().ok_or(usage)?);
    if args.next().is_some() {
        return Err(usage.into());
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    prepare(&root.canonicalize()?, &checkout.canonicalize()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_dependencies_work_inside_or_beside_the_repo() {
        let base = std::env::current_dir().unwrap();
        let repo = base.join("scorch");
        let crates = repo.join("crates");
        let nested = crates_path(&repo.join("upstream-servo"), &crates).unwrap();
        let sibling = crates_path(&base.join("Servo checkout"), &crates).unwrap();
        assert_eq!(nested, "../crates");
        assert_eq!(sibling, "../scorch/crates");
    }

    #[test]
    fn reject_wrong_revision_before_writing() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let error = prepare(&root, &root).unwrap_err();
        assert!(error.to_string().contains("expected Servo"));
    }
}
