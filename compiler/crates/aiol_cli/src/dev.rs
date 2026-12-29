//! `aiol run --target web`: serves `dist/web`, watches the package and rebuilds it when a
//! source file changes. The page (through `/__aiol/dev.js`) then reloads itself and keeps
//! its views' `state`, or shows the compiler's errors over the last good build.

use aiol_driver::{build, FrontOptions};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// The page's side of the dev server: listens for builds, keeps state across reloads.
const DEV_CLIENT: &str = r#"window.__aiolDev = 1;
(() => {
  let version = null, overlay = null;
  const show = (text) => {
    if (!overlay) {
      overlay = document.createElement("pre");
      overlay.id = "aiol-dev-errors";
      overlay.setAttribute("role", "alert");
      overlay.style.cssText = "position:fixed;left:0;right:0;bottom:0;max-height:60vh;overflow:auto;margin:0;padding:12px 16px;background:#2b1111;color:#ffd7d7;font:13px/1.45 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;white-space:pre-wrap;z-index:2147483647;border-top:3px solid #c62828";
      document.body.appendChild(overlay);
    }
    overlay.textContent = text;
  };
  const hide = () => { if (overlay) { overlay.remove(); overlay = null; } };
  const reload = () => {
    try {
      const states = window.__aiolHotSnapshot ? window.__aiolHotSnapshot() : null;
      sessionStorage.setItem("aiol:hot", JSON.stringify({ states, y: window.scrollY }));
    } catch (e) {}
    location.reload();
  };
  const connect = () => {
    const es = new EventSource("/__aiol/events");
    es.addEventListener("hello", (e) => { if (version !== null && e.data !== version) reload(); else version = e.data; });
    es.addEventListener("reload", (e) => { version = e.data; reload(); });
    es.addEventListener("build-error", (e) => show(JSON.parse(e.data)));
    es.addEventListener("build-ok", hide);
    es.onerror = () => { es.close(); setTimeout(connect, 1000); };
  };
  connect();
})();
"#;

struct Shared {
    version: String,
    error: Option<String>,
    clients: Vec<TcpStream>,
}

fn sse(s: &mut TcpStream, event: &str, data: &str) -> bool {
    let mut msg = format!("event: {event}\n");
    for line in data.split('\n') {
        msg.push_str("data: ");
        msg.push_str(line);
        msg.push('\n');
    }
    msg.push('\n');
    s.write_all(msg.as_bytes()).and_then(|_| s.flush()).is_ok()
}

fn broadcast(shared: &Mutex<Shared>, event: &str, data: &str) {
    let mut sh = shared.lock().unwrap();
    sh.clients.retain_mut(|c| sse(c, event, data));
}

/// Every file under `dir` (the `public/` folder, copied into the build as it is).
fn walk_all(dir: &Path, out: &mut Vec<(PathBuf, u64, Option<SystemTime>)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(md) = e.metadata() else { continue };
        if md.is_dir() {
            walk_all(&p, out);
        } else {
            out.push((p, md.len(), md.modified().ok()));
        }
    }
}

/// What the watcher compares: every source file (and `public/` file) with its size and change time.
fn fingerprint(root: &Path) -> Vec<(PathBuf, u64, Option<SystemTime>)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, u64, Option<SystemTime>)>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(md) = e.metadata() else { continue };
            if md.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "aiol") {
                out.push((p, md.len(), md.modified().ok()));
            }
        }
    }
    let mut out = Vec::new();
    walk(&root.join("src"), &mut out);
    walk_all(&root.join("public"), &mut out);
    if let Ok(md) = std::fs::metadata(root.join("aiol.toml")) {
        out.push((root.join("aiol.toml"), md.len(), md.modified().ok()));
    }
    out.sort();
    out
}

/// Check and build; on errors keep the last good build and return the report.
fn rebuild(root: &Path, dist: &Path, targets: &[String]) -> Result<(), String> {
    let comp = aiol_driver::frontend(root, &FrontOptions { targets: targets.to_vec(), ..Default::default() })?;
    if comp.has_errors() {
        let mut text = String::new();
        for d in comp.diags.items.iter().filter(|d| d.is_error()) {
            text.push_str(&aiol_diag::render_text(d, &comp.sources));
            text.push('\n');
        }
        text.push_str(&format!("{} error(s): the page keeps the last build that worked", comp.diags.error_count()));
        return Err(text);
    }
    build::build_web(&comp, dist).map(|_| ())
}

fn watch(root: PathBuf, dist: PathBuf, targets: Vec<String>, shared: Arc<Mutex<Shared>>, stamp: String) {
    let mut last = fingerprint(&root);
    let mut n = 1u64;
    let mut ticks = 0u32;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        ticks += 1;
        if ticks % 60 == 0 {
            // A comment line finds closed tabs.
            let mut sh = shared.lock().unwrap();
            sh.clients.retain_mut(|c| c.write_all(b": ping\n\n").is_ok());
        }
        let now = fingerprint(&root);
        if now == last {
            continue;
        }
        last = now;
        match rebuild(&root, &dist, &targets) {
            Ok(()) => {
                n += 1;
                let v = format!("{stamp}-{n}");
                eprintln!("rebuilt: reloading the page");
                {
                    let mut sh = shared.lock().unwrap();
                    sh.version = v.clone();
                    sh.error = None;
                }
                broadcast(&shared, "build-ok", "");
                broadcast(&shared, "reload", &v);
            }
            Err(text) => {
                eprintln!("{text}");
                shared.lock().unwrap().error = Some(text.clone());
                broadcast(&shared, "build-error", &serde_json::Value::String(text).to_string());
            }
        }
    }
}

fn respond(mut s: TcpStream, dist: &Path, shared: &Mutex<Shared>) {
    let mut line = String::new();
    {
        let mut r = BufReader::new(&s);
        if r.read_line(&mut line).is_err() {
            return;
        }
        // Read the headers so the browser sees a clean close.
        let mut h = String::new();
        while r.read_line(&mut h).is_ok_and(|n| n > 2) {
            h.clear();
        }
    }
    let path = line.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("/").to_string();
    if path == "/__aiol/events" {
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: keep-alive\r\n\r\n";
        if s.write_all(head.as_bytes()).is_err() {
            return;
        }
        let mut sh = shared.lock().unwrap();
        let version = sh.version.clone();
        if !sse(&mut s, "hello", &version) {
            return;
        }
        if let Some(e) = sh.error.clone() {
            sse(&mut s, "build-error", &serde_json::Value::String(e).to_string());
        }
        sh.clients.push(s);
        return;
    }
    let (status, body, ctype): (&str, Vec<u8>, &str) = if path == "/__aiol/dev.js" {
        ("200 OK", DEV_CLIENT.as_bytes().to_vec(), "text/javascript; charset=utf-8")
    } else {
        let rel = if path == "/" { "index.html".to_string() } else { path.trim_start_matches('/').to_string() };
        let file = dist.join(&rel);
        let safe = !rel.split('/').any(|c| c == "..");
        match (safe, std::fs::read(&file)) {
            (true, Ok(b)) => {
                let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
                let ct = match ext {
                    "html" => "text/html; charset=utf-8",
                    "js" => "text/javascript; charset=utf-8",
                    "css" => "text/css; charset=utf-8",
                    "json" => "application/json",
                    "svg" => "image/svg+xml",
                    "png" => "image/png",
                    "jpg" | "jpeg" => "image/jpeg",
                    "wasm" => "application/wasm",
                    _ => "application/octet-stream",
                };
                let b = if rel == "index.html" { String::from_utf8_lossy(&b).replace("<script src=\"app.js\">", "<script src=\"/__aiol/dev.js\"></script>\n<script src=\"app.js\">").into_bytes() } else { b };
                ("200 OK", b, ct)
            }
            _ => ("404 Not Found", b"not found".to_vec(), "text/plain"),
        }
    };
    let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
    let _ = s.write_all(&body);
}

/// Serve `dist` (already built) on the first free port from 8080, rebuilding on changes.
pub fn serve(root: PathBuf, dist: PathBuf, targets: Vec<String>) -> ! {
    let mut listener = None;
    for port in 8080..8100 {
        if let Ok(l) = TcpListener::bind(("127.0.0.1", port)) {
            listener = Some((l, port));
            break;
        }
    }
    let Some((listener, port)) = listener else {
        eprintln!("error: no free port between 8080 and 8099");
        std::process::exit(1);
    };
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0).to_string();
    let shared = Arc::new(Mutex::new(Shared { version: format!("{stamp}-1"), error: None, clients: Vec::new() }));
    eprintln!("serving {} at http://127.0.0.1:{port}/  (watching src/: the page reloads on save and keeps its state; Ctrl+C to stop)", dist.display());
    {
        let (root, dist, shared) = (root.clone(), dist.clone(), shared.clone());
        std::thread::spawn(move || watch(root, dist, targets, shared, stamp));
    }
    for stream in listener.incoming() {
        let Ok(s) = stream else { continue };
        let (dist, shared) = (dist.clone(), shared.clone());
        std::thread::spawn(move || respond(s, &dist, &shared));
    }
    std::process::exit(0)
}
