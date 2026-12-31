//! `http.listen` / `next` / `reply` (the `serve` effect) on the native backend: requests are
//! parsed, a reply goes out with its headers, and the runtime keeps a bad reply or a missing one
//! from breaking the response.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};

const SERVER: &str = r#"use std.env
use std.http
use std.http.{Reply}
use std.io

pub fn main() uses io, env, serve {
  let server = match http.listen(0) {
    Ok(s) => s
    Err(e) => {
      io.print("error: ${e}")
      env.exit(1)
    }
  }
  io.print("port ${server.port()}")
  var count = 0
  loop {
    let req = server.next()
    count += 1
    if req.path == "/go" {
      server.reply(Reply { status: 302, headers: ["location": req.query["to"] ?? "/"] })
    } else if req.path == "/none" {
      continue
    } else if req.path == "/bin" {
      server.reply(Reply { status: 200, body_bytes: Bytes.from_list([req.body_bytes.len(), 0, 255]).ok().map(|b| b + req.body_bytes) })
    } else {
      let q = req.query.entries().map(|(k, v)| "${k}=${v}").join("&")
      server.reply(Reply { status: 201, body: "${count} ${req.method} ${req.path} ${q} ${req.headers["x-n"] ?? "-"} ${req.body}" })
    }
  }
}
"#;

struct Kill(std::process::Child);

impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn send(port: u16, raw: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(raw.as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn a_server_answers_one_request_at_a_time() {
    let dir = std::env::temp_dir().join(format!("aiol-serve-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("aiol.toml"), "[package]\nname = \"srv\"\nversion = \"0.1.0\"\n\n[capabilities]\nallow = [\"io\", \"env\", \"serve\"]\n").unwrap();
    std::fs::write(dir.join("src/main.aiol"), SERVER).unwrap();
    let aiol = env!("CARGO_BIN_EXE_aiol");
    let out = Command::new(aiol).args(["build", "--target", "linux"]).current_dir(&dir).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let child = Command::new(dir.join("dist/linux/srv")).stdout(Stdio::piped()).spawn().unwrap();
    let mut child = Kill(child);
    let mut first = String::new();
    BufReader::new(child.0.stdout.as_mut().unwrap()).read_line(&mut first).unwrap();
    let port: u16 = first.trim().strip_prefix("port ").unwrap().parse().unwrap();

    let r = send(port, "POST /a/b%20c?x=1&y=a+b%26c HTTP/1.1\r\nHost: x\r\nX-N: 7\r\nContent-Length: 5\r\n\r\nhello");
    assert!(r.starts_with("HTTP/1.1 201 Created\r\n"), "{r}");
    assert!(r.contains("content-type: text/plain; charset=utf-8\r\n"), "{r}");
    assert!(r.ends_with("\r\n\r\n1 POST /a/b%20c x=1&y=a b&c 7 hello"), "{r}");

    let r = send(port, "GET /go?to=/there HTTP/1.1\r\n\r\n");
    assert!(r.starts_with("HTTP/1.1 302 Found\r\nlocation: /there\r\n"), "{r}");

    // A header value with a line break is not sent.
    let r = send(port, "GET /go?to=/x%0d%0aSet-Cookie:%20a=1 HTTP/1.1\r\n\r\n");
    assert!(r.starts_with("HTTP/1.1 500 "), "{r}");
    assert!(!r.to_lowercase().contains("set-cookie"), "{r}");

    // A request left without a reply gets 500 when the program asks for the next one.
    let mut pending = TcpStream::connect(("127.0.0.1", port)).unwrap();
    pending.write_all(b"GET /none HTTP/1.1\r\n\r\n").unwrap();
    let mut got = String::new();
    pending.read_to_string(&mut got).unwrap();
    assert!(got.starts_with("HTTP/1.1 500 "), "{got}");

    // Not HTTP: 400, and the server keeps going.
    let r = send(port, "hello\r\n\r\n");
    assert!(r.starts_with("HTTP/1.1 400 "), "{r}");
    let r = send(port, "GET /last HTTP/1.1\r\n\r\n");
    assert!(r.ends_with("5 GET /last  - "), "{r}");

    // A body of bytes comes in and goes out as is.
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(b"POST /bin HTTP/1.1\r\nContent-Length: 3\r\n\r\n\xff\x00\x80").unwrap();
    let mut got = Vec::new();
    s.read_to_end(&mut got).unwrap();
    let text = String::from_utf8_lossy(&got).to_string();
    assert!(text.contains("content-type: application/octet-stream\r\ncontent-length: 6\r\n"), "{text}");
    assert!(got.ends_with(b"\r\n\r\n\x03\x00\xff\xff\x00\x80"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
