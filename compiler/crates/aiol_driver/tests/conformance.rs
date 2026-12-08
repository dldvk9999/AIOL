//! Runs `tests/conformance` (AIOL tests) on the C and JavaScript backends,
//! plus the bundled examples' tests. Backends whose toolchain is missing
//! (C compiler, node) are skipped.

use aiol_driver::{build, frontend, FrontOptions};
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().unwrap()
}

/// A fresh empty directory to run tests in (they may create files).
fn scratch() -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!("aiol-conf-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run_both(pkg: &Path) {
    let comp = frontend(pkg, &FrontOptions::default()).expect("frontend");
    let errors: Vec<String> = comp.diags.items.iter().filter(|d| d.is_error()).map(|d| aiol_diag::render_text(d, &comp.sources)).collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    if build::c_compiler(build::host_target()).is_ok() {
        let exe = build::build_native_tests(&comp).expect("native test build");
        let dir = scratch();
        let out = Command::new(exe).current_dir(&dir).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(out.status.success(), "native tests failed:\n{}", String::from_utf8_lossy(&out.stdout));
    }
    if Command::new("node").arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
        let script = comp.root.join(".aiol/test/tests.cjs");
        build::build_node(&comp, &build::Entry::Tests, &script).unwrap();
        let dir = scratch();
        let out = Command::new("node").arg(script).current_dir(&dir).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(out.status.success(), "js tests failed:\n{}", String::from_utf8_lossy(&out.stdout));
    }
}

#[test]
fn conformance_suite() {
    run_both(&repo().join("compiler/tests/conformance"));
}

#[test]
fn host_effects() {
    run_both(&repo().join("compiler/tests/host"));
}

#[test]
fn weather_example() {
    run_both(&repo().join("examples/weather-cli"));
}
