//! Runs the project lint gate as part of the test suite (P2-T8).
//!
//! A policy that lives only in CI is a policy agents learn to route around. This test
//! compiles the dependency-free linter with `rustc` and fails the suite on any finding,
//! so `cargo test` and the gate cannot disagree.

use std::path::{Path, PathBuf};
// policy-allow: L010 reason="test harness invokes rustc and the linter; never a request path"
use std::process::Command;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root above crates/lectern-api")
        .to_path_buf()
}

#[test]
fn policy_lint_reports_nothing() {
    let root = workspace_root();
    let build_dir = root.join("target/policy-lint");
    std::fs::create_dir_all(&build_dir).expect("build dir");
    let binary = build_dir.join("policy-lint");

    // policy-allow: L010 reason="test harness compiles the project linter; no request path"
    let compile = Command::new("rustc")
        .arg("--edition")
        .arg("2021")
        .arg("-O")
        .arg(root.join("tools/policy-lint/main.rs"))
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("run rustc");
    assert!(
        compile.status.success(),
        "policy-lint failed to compile:\n{}",
        String::from_utf8_lossy(&compile.stderr)
    );

    // policy-allow: L010 reason="test harness runs the project linter; no request path"
    let run = Command::new(&binary)
        .arg(&root)
        .output()
        .expect("run policy-lint");
    assert!(
        run.status.success(),
        "policy violations (docs/lint-policy.md):\n{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}
