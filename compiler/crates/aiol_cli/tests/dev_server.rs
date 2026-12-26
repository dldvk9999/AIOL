//! `aiol run --target web`: the dev server injects its page script, tells open pages
//! about new builds, and reports compile errors instead of serving a broken build.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const APP: &str = "use std.ui.{Text}\n\npub view Main() {\n  state n = 0\n  Text(\"n = ${n}\")\n}\n";

fn get(port: u16, path: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out
}

/// Read server-sent events until one named `want` arrives.
fn wait_event(r: &mut BufReader<TcpStream>, want: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut line = String::new();
    while Instant::now() < deadline {
        line.clear();
        if r.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        if line.trim_end() == format!("event: {want}") {
            let mut data = String::new();
            r.read_line(&mut data).unwrap();
            return data.trim_end().trim_start_matches("data: ").to_string();
        }
    }
    panic!("no `{want}` event");
}

/// Stops the server even when an assertion fails.
struct Kill(std::process::Child);

impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn the_dev_server_reloads_on_save_and_reports_errors() {
    let dir = std::env::temp_dir().join(format!("aiol-dev-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("aiol.toml"), "[package]\nname = \"devapp\"\n\n[capabilities]\nallow = [\"ui\"]\n").unwrap();
    std::fs::write(dir.join("src/main.aiol"), APP).unwrap();
    let mut child = Kill(Command::new(env!("CARGO_BIN_EXE_aiol")).args(["run", "--target", "web"]).current_dir(&dir).stderr(Stdio::piped()).spawn().unwrap());
    let mut err = BufReader::new(child.0.stderr.take().unwrap());
    let mut first = String::new();
    err.read_line(&mut first).unwrap();
    let port: u16 = first.split("http://127.0.0.1:").nth(1).and_then(|r| r.split('/').next()).and_then(|p| p.parse().ok()).unwrap_or_else(|| panic!("{first}"));
    std::thread::spawn(move || for _ in err.lines() {});

    let index = get(port, "/");
    assert!(index.contains("<script src=\"/__aiol/dev.js\"></script>"), "{index}");
    assert!(get(port, "/__aiol/dev.js").contains("__aiolHotSnapshot"));

    let mut ev = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(ev, "GET /__aiol/events HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    ev.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let mut r = BufReader::new(ev);
    let v1 = wait_event(&mut r, "hello");

    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(dir.join("src/main.aiol"), APP.replace("\"n = ", "\"count = ")).unwrap();
    let v2 = wait_event(&mut r, "reload");
    assert_ne!(v1, v2);
    assert!(std::fs::read_to_string(dir.join("dist/web/app.js")).unwrap().contains("count = "));

    std::fs::write(dir.join("src/main.aiol"), APP.replace("state n = 0", "state n = 0 +")).unwrap();
    let report = wait_event(&mut r, "build-error");
    assert!(report.contains("error"), "{report}");
    assert!(std::fs::read_to_string(dir.join("dist/web/app.js")).unwrap().contains("count = "), "the last good build stays");

    drop(child);
    let _ = std::fs::remove_dir_all(&dir);
}
