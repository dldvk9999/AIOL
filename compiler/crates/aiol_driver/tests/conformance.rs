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

/// `[capabilities.fs]` and `[capabilities.net]` in aiol.toml: on both backends, a path outside the
/// listed folders (through `..` or a symbolic link) is `Denied`, and so is a host that is not
/// listed, also when a redirect leads there: the refused host gets no request at all.
#[cfg(unix)]
#[test]
fn scoped_capabilities_refuse_paths_and_hosts_outside() {
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};
    let pkg = scratch();
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(
        pkg.join("aiol.toml"),
        "[package]\nname = \"scoped\"\nversion = \"0.1.0\"\n\n[capabilities]\nallow = [\"io\", \"env\", \"fs\", \"net\"]\n\n[capabilities.fs]\nread = [\"public\"]\nwrite = [\"out\"]\n\n[capabilities.net]\nhosts = [\"localhost\"]\n",
    )
    .unwrap();
    std::fs::write(
        pkg.join("src/main.aiol"),
        r#"use std.io
use std.env
use std.fs
use std.http

pub fn main() uses io, env, fs, net {
  let args = env.args()
  for p in args.slice(1, args.len()) {
    if p.starts_with("http") {
      match Url.parse(p) {
        Ok(u) => match http.get(u) {
          Ok(r) => io.print("get ${r.status} ${r.body} ${r.body_bytes.to_hex()}")
          Err(e) => io.print("get ${e}")
        }
        Err(_) => io.print("bad url")
      }
    } else if let Some(q) = p.strip_prefix("w:") {
      io.print("write ${q}: ${fs.write_text(q, "x")}")
    } else if let Some(q) = p.strip_prefix("d:") {
      io.print("mkdir ${q}: ${fs.create_dir(q)}")
    } else if let Some(q) = p.strip_prefix("rm:") {
      io.print("rm ${q}: ${fs.remove(q)}")
    } else if let Some(q) = p.strip_prefix("ls:") {
      io.print("ls ${q}: ${fs.list_dir(q)}")
    } else {
      io.print("read ${p}: ${fs.read_text(p)} ${fs.exists(p)}")
    }
  }
}
"#,
    )
    .unwrap();
    let comp = frontend(&pkg, &FrontOptions::default()).expect("frontend");
    assert!(comp.diags.items.iter().all(|d| !d.is_error()), "{:?}", comp.diags.items.iter().map(|d| aiol_diag::render_text(d, &comp.sources)).collect::<Vec<_>>());

    // A server that redirects `/redir?to=X` to X and answers anything else with `fine`.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = hits.clone();
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let Ok(mut s) = s else { continue };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            }
            let head = String::from_utf8_lossy(&buf).to_string();
            let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
            log.lock().unwrap().push(path.clone());
            let reply = match path.strip_prefix("/redir?to=") {
                Some(to) => format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                None => "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nfine".to_string(),
            };
            let _ = s.write_all(reply.as_bytes());
        }
    });

    let args: Vec<String> = [
        "public/a.txt",
        "public/link",
        "public/../secret.txt",
        "public/sub/../a.txt",
        "ls:public/sub",
        "ls:.",
        "w:out/new.txt",
        "w:out/evil",
        "w:out/../x",
        "w:public/a.txt",
        "d:out/a/b",
        "d:x/../out/c",
        "d:out/ldir",
        "d:out/back\\slash",
        "rm:out/evil",
        "rm:secret.txt",
    ]
    .iter()
    .map(|s| s.to_string())
    .chain([
        format!("http://localhost:{port}/ok"),
        format!("http://127.0.0.1:{port}/ok"),
        format!("http://localhost:{port}/redir?to=http://127.0.0.1:{port}/ok"),
        format!("http://localhost:{port}/redir?to=/ok"),
        format!("http://localhost@127.0.0.1:{port}/ok"),
        format!("http://localhost:{port}/redir?to=mailto:a@b"),
        format!("http://localhost.:{port}/ok"),
    ])
    .collect();
    let expect = [
        "read public/a.txt: Ok(\"hi\") true",
        "read public/link: Err(Denied(path: \"public/link\")) false",
        "read public/../secret.txt: Err(Denied(path: \"public/../secret.txt\")) false",
        "read public/sub/../a.txt: Ok(\"hi\") true",
        "ls public/sub: Ok([\"keep\"])",
        "ls .: Err(Denied(path: \".\"))",
        "write out/new.txt: Ok(())",
        "write out/evil: Err(Denied(path: \"out/evil\"))",
        "write out/../x: Err(Denied(path: \"out/../x\"))",
        "write public/a.txt: Err(Denied(path: \"public/a.txt\"))",
        "mkdir out/a/b: Ok(())",
        "mkdir x/../out/c: Err(Denied(path: \"x/../out/c\"))",
        "mkdir out/ldir: Err(Denied(path: \"out/ldir\"))",
        "mkdir out/back\\slash: Ok(())",
        "rm out/evil: Ok(())",
        "rm secret.txt: Err(Denied(path: \"secret.txt\"))",
        "get 200 fine 66696e65",
        "get Denied(host: \"127.0.0.1\")",
        "get Denied(host: \"127.0.0.1\")",
        "get 200 fine 66696e65",
        "get Denied(host: \"127.0.0.1\")",
        "get Network(message: \"only http and https URLs can be fetched\")",
        "get Denied(host: \"localhost.\")",
    ]
    .join("\n")
        + "\n";
    let want_hits = vec![
        "/ok".to_string(),
        format!("/redir?to=http://127.0.0.1:{port}/ok"),
        "/redir?to=/ok".to_string(),
        "/ok".to_string(),
        "/redir?to=mailto:a@b".to_string(),
    ];

    let setup = |dir: &Path| {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir.join("public/sub")).unwrap();
        std::fs::create_dir_all(dir.join("out")).unwrap();
        std::fs::write(dir.join("public/a.txt"), "hi").unwrap();
        std::fs::write(dir.join("public/sub/keep"), "").unwrap();
        std::fs::write(dir.join("secret.txt"), "secret").unwrap();
        std::os::unix::fs::symlink("../secret.txt", dir.join("public/link")).unwrap();
        std::os::unix::fs::symlink("../secret.txt", dir.join("out/evil")).unwrap();
        std::os::unix::fs::symlink("../public", dir.join("out/ldir")).unwrap();
    };
    let check = |name: &str, mut c: Command, dir: &Path| {
        hits.lock().unwrap().clear();
        for v in ["http_proxy", "HTTP_PROXY", "https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] {
            c.env_remove(v);
        }
        let out = c.args(&args).current_dir(dir).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), expect, "{name}: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(*hits.lock().unwrap(), want_hits, "{name}: requests the server got");
        assert_eq!(std::fs::read_to_string(dir.join("secret.txt")).unwrap(), "secret", "{name}");
        assert!(!dir.join("x").exists() && dir.join("out/new.txt").exists() && dir.join("out/a/b").is_dir(), "{name}");
        assert!(dir.join("out/back\\slash").is_dir() && !dir.join("out/back").exists(), "{name}: `\\` is part of a name");
    };
    let run_dir = pkg.join("run");
    if build::c_compiler(build::host_target()).is_ok() {
        let exe = build::build_native(&comp, build::host_target(), &pkg.join("dist"), false).expect("native build");
        setup(&run_dir);
        check("native", Command::new(exe), &run_dir);
    }
    if Command::new("node").arg("--version").output().map(|o| o.status.success()).unwrap_or(false) {
        let script = pkg.join("main.cjs");
        build::build_node(&comp, &build::Entry::Main { prog_name: "scoped".into() }, &script).unwrap();
        setup(&run_dir);
        let mut c = Command::new("node");
        c.arg(&script);
        check("js", c, &run_dir);
    }
    let _ = std::fs::remove_dir_all(&pkg);
}
