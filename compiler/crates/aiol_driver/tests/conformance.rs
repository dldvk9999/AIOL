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

/// Ill-formed UTF-8 from stdin, files and arguments becomes U+FFFD on both backends, the same
/// way (WHATWG decoding), and never swallows the bytes after it.
#[test]
fn invalid_utf8_input_is_replaced() {
    let pkg = scratch();
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(pkg.join("aiol.toml"), "[package]\nname = \"lossy\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::write(
        pkg.join("src/main.aiol"),
        "use std.io\nuse std.env\nuse std.fs\n\nfn show(s: Str) -> Str {\n  s.code_points().map(|c| \"${c}\").join(\",\")\n}\n\npub fn main() uses io, env, fs {\n  io.print(show(io.read_all()))\n  io.print(show(fs.read_text(\"in.txt\").unwrap_or(\"?\")))\n  io.print(show(env.args().get(1) ?? \"?\"))\n}\n",
    )
    .unwrap();
    // Lone continuation, truncated 3-byte sequence, overlong, surrogate, invalid lead, valid é, EOF inside a sequence.
    let bad: &[u8] = b"a\x80b\xe2\x82c\xc0\xafd\xed\xa0\x80e\xff\xc3\xa9\xf0\x9f";
    let want = "97,65533,98,65533,99,65533,65533,100,65533,65533,65533,101,65533,233,65533";
    std::fs::write(pkg.join("in.txt"), bad).unwrap();
    let arg = "x\u{e9}y"; // arguments must be valid OS strings here; checks they pass through
    let expect = format!("{want}\n{want}\n120,233,121\n");
    let comp = frontend(&pkg, &FrontOptions::default()).expect("frontend");
    assert!(comp.diags.items.iter().all(|d| !d.is_error()), "{:?}", comp.diags.items.iter().map(|d| aiol_diag::render_text(d, &comp.sources)).collect::<Vec<_>>());
    let run = |mut c: Command| {
        use std::io::Write;
        let mut p = c.arg(arg).current_dir(&pkg).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
        p.stdin.take().unwrap().write_all(bad).unwrap();
        String::from_utf8(p.wait_with_output().unwrap().stdout).unwrap()
    };
    if build::c_compiler(build::host_target()).is_ok() {
        let exe = build::build_native(&comp, build::host_target(), &pkg.join("dist"), false).expect("native build");
        assert_eq!(run(Command::new(exe)), expect, "native");
    }
    if Command::new("node").arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
        let script = pkg.join("main.cjs");
        build::build_node(&comp, &build::Entry::Main { prog_name: "lossy".into() }, &script).unwrap();
        let mut c = Command::new("node");
        c.arg(&script);
        assert_eq!(run(c), expect, "js");
    }
    let _ = std::fs::remove_dir_all(&pkg);
}
