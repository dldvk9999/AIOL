//! `aiol ui tree` and `aiol ui test`: what a `view Main` app shows, as text. The app's web
//! build runs in a headless Chrome, Edge or Chromium (no driver: the page writes its widget
//! tree into itself and the browser's `--dump-dom` hands it back), inside a frame of the
//! asked size, so an agent can see the layout, run steps and catch layout mistakes.

use aiol_driver::Compilation;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const HOOK_JS: &str = include_str!("../../../runtime/js/ui_hook.js");
const TREE_JS: &str = include_str!("../../../runtime/js/ui_tree.js");

#[derive(Clone, Debug)]
pub struct TreeOpts {
    pub width: u32,
    pub height: u32,
    pub dark: bool,
    pub route: Option<String>,
    pub steps: Vec<String>,
}

impl Default for TreeOpts {
    fn default() -> Self {
        TreeOpts { width: 480, height: 720, dark: false, route: None, steps: Vec::new() }
    }
}

impl TreeOpts {
    /// Reads `--size WxH`, `--dark`, `--route R`, `--do STEPS` (steps split on `;`).
    pub fn parse(args: &[String]) -> Result<(TreeOpts, Vec<String>), String> {
        let mut o = TreeOpts::default();
        let mut rest = Vec::new();
        let mut i = 0;
        while i < args.len() {
            let s = args[i].as_str();
            let mut value = |name: &str| -> Result<String, String> {
                i += 1;
                args.get(i).cloned().ok_or_else(|| format!("{name} needs a value"))
            };
            match s {
                "--size" => o.set_size(&value("--size")?)?,
                "--route" => o.route = Some(value("--route")?),
                "--do" => o.steps.extend(split_steps(&value("--do")?)),
                "--dark" => o.dark = true,
                _ if s.starts_with("--size=") => o.set_size(&s[7..])?,
                _ if s.starts_with("--route=") => o.route = Some(s[8..].to_string()),
                _ if s.starts_with("--do=") => o.steps.extend(split_steps(&s[5..])),
                _ => rest.push(s.to_string()),
            }
            i += 1;
        }
        Ok((o, rest))
    }

    fn set_size(&mut self, s: &str) -> Result<(), String> {
        let (w, h) = s.split_once(['x', 'X']).ok_or_else(|| format!("--size is WIDTHxHEIGHT, like 480x720, not `{s}`"))?;
        self.width = w.trim().parse().map_err(|_| format!("bad width in `{s}`"))?;
        self.height = h.trim().parse().map_err(|_| format!("bad height in `{s}`"))?;
        if !(120..=4000).contains(&self.width) || !(120..=4000).contains(&self.height) {
            return Err(format!("--size {s}: each side is 120 to 4000 px"));
        }
        Ok(())
    }
}

/// `click "Add"; type TextField "milk"` → two steps (a `;` inside quotes stays).
pub fn split_steps(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut esc = false;
    for c in s.chars() {
        if esc {
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else if c == '"' {
            quoted = !quoted;
        } else if c == ';' && !quoted {
            if !cur.trim().is_empty() {
                out.push(cur.trim().to_string());
            }
            cur.clear();
            continue;
        }
        cur.push(c);
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

// ------------------------------------------------------------------ the browser

/// Chrome, Edge or Chromium: `AIOL_BROWSER`, then the usual names and install places.
pub fn find_browser() -> Result<PathBuf, String> {
    if let Ok(b) = std::env::var("AIOL_BROWSER") {
        if !b.trim().is_empty() {
            return Ok(PathBuf::from(b));
        }
    }
    let names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "chrome", "msedge", "microsoft-edge", "microsoft-edge-stable"];
    if let Some(paths) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&paths) {
            for n in names {
                for f in [n.to_string(), format!("{n}.exe")] {
                    let p = d.join(&f);
                    if p.is_file() {
                        return Ok(p);
                    }
                }
            }
        }
    }
    let mut places: Vec<PathBuf> = vec![
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into(),
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge".into(),
        "/Applications/Chromium.app/Contents/MacOS/Chromium".into(),
    ];
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(var) {
            places.push(Path::new(&base).join("Google/Chrome/Application/chrome.exe"));
            places.push(Path::new(&base).join("Microsoft/Edge/Application/msedge.exe"));
        }
    }
    places.into_iter().find(|p| p.is_file()).ok_or_else(|| {
        "`aiol ui tree` runs the app in a headless browser and found none: install Chrome, Edge or Chromium, or set AIOL_BROWSER to one".to_string()
    })
}

fn is_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("Uid:")).and_then(|l| l.split_whitespace().nth(1)).map(|u| u == "0"))
        .unwrap_or(false)
}

// ------------------------------------------------------------------ a small file server

struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

/// Generated files by path, then each folder in turn (the build, with the package's `public/`
/// files in it).
fn serve(files: HashMap<String, (Vec<u8>, &'static str)>, roots: Vec<PathBuf>) -> Result<Server, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("cannot open a local port: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let files = Arc::new(files);
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            if flag.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut s) = conn else { continue };
            let files = files.clone();
            let roots = roots.clone();
            std::thread::spawn(move || {
                let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                    if buf.len() > 65536 {
                        return;
                    }
                }
                let head = String::from_utf8_lossy(&buf);
                let path = head.split_whitespace().nth(1).unwrap_or("/").split(['?', '#']).next().unwrap_or("/").to_string();
                let path = if path == "/" { "/index.html".to_string() } else { path };
                let found = files.get(&path).cloned().or_else(|| {
                    let rel = path.trim_start_matches('/');
                    if rel.split('/').any(|p| p == ".." || p.is_empty()) {
                        return None;
                    }
                    roots.iter().find_map(|r| std::fs::read(r.join(rel)).ok()).map(|b| (b, content_type(rel)))
                });
                let (status, body, ty) = match found {
                    Some((b, t)) => ("200 OK", b, t),
                    None => ("404 Not Found", b"not found".to_vec(), "text/plain"),
                };
                let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Type: {ty}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            });
        }
    });
    Ok(Server { port, stop })
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

// ------------------------------------------------------------------ render

/// Builds the app for the web and renders it: the tree, its boxes, warnings and errors.
pub fn render(comp: &Compilation, opts: &TreeOpts) -> Result<Value, String> {
    if !comp.program.as_ref().map_or(false, |p| p.main_view) {
        return Err("`aiol ui tree` shows an app whose entry is `pub view Main` (in src/main.aiol)".into());
    }
    let dir = comp.root.join(".aiol").join("build").join("ui-tree");
    // A fresh folder, so a file taken out of `public/` is gone here too.
    let _ = std::fs::remove_dir_all(&dir);
    aiol_driver::build::build_web(comp, &dir)?;
    render_dir(&dir, vec![dir.clone()], opts)
}

/// Any web page: `dir/index.html` and the files beside it (`aiol ui tree --page dir`).
pub fn render_page(dir: &Path, opts: &TreeOpts) -> Result<Value, String> {
    if !dir.join("index.html").is_file() {
        return Err(format!("no index.html in {}", dir.display()));
    }
    render_dir(dir, vec![dir.to_path_buf()], opts)
}

/// The hook goes first in `<head>`, before any of the page's scripts.
fn with_hook(index: &str) -> String {
    let tag = format!("\n<script>\n{HOOK_JS}</script>\n");
    let lower = index.to_ascii_lowercase();
    match lower.find("<head").and_then(|i| lower[i..].find('>').map(|j| i + j + 1)) {
        Some(at) => format!("{}{tag}{}", &index[..at], &index[at..]),
        None => format!("{tag}{index}"),
    }
}

fn render_dir(dir: &Path, roots: Vec<PathBuf>, opts: &TreeOpts) -> Result<Value, String> {
    let browser = find_browser()?;
    let index = std::fs::read(dir.join("index.html")).map_err(|e| format!("cannot read index.html: {e}"))?;
    let index = with_hook(&String::from_utf8_lossy(&index));
    let route = opts.route.clone().unwrap_or_default();
    // `detail/3` and `/detail/3` mean `#/detail/3`, the Router's address.
    let route = if route.is_empty() || route.starts_with('#') { route } else { format!("#/{}", route.trim_start_matches('/')) };
    let config = json!({ "steps": opts.steps });
    let host = format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><style>html,body{{margin:0;background:#888}}iframe{{border:0;display:block}}</style></head>\n<body><iframe id=\"app\" width=\"{w}\" height=\"{h}\" src=\"/index.html{route}\"></iframe>\n<script>window.__aiolTreeConfig = {config};</script>\n<script src=\"/__aiol/tree.js\"></script>\n</body></html>\n",
        w = opts.width,
        h = opts.height,
        config = config.to_string().replace('<', "\\u003c"),
    );
    let mut files = HashMap::new();
    files.insert("/index.html".to_string(), (index.into_bytes(), "text/html; charset=utf-8"));
    files.insert("/__aiol/tree.html".to_string(), (host.into_bytes(), "text/html; charset=utf-8"));
    files.insert("/__aiol/tree.js".to_string(), (TREE_JS.as_bytes().to_vec(), "text/javascript; charset=utf-8"));
    let server = serve(files, roots)?;

    let profile = std::env::temp_dir().join(format!("aiol-ui-{}-{}", std::process::id(), server.port));
    let waits: u64 = opts.steps.iter().filter_map(|s| s.strip_prefix("wait ").and_then(|n| n.trim().parse::<u64>().ok())).sum();
    let budget = 15_000 + 6_000 * opts.steps.len() as u64 + waits;
    let mut cmd = Command::new(&browser);
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-background-networking",
        "--disable-component-update",
        "--disable-sync",
        "--disable-extensions",
        "--mute-audio",
        "--hide-scrollbars",
        "--force-device-scale-factor=1",
    ]);
    cmd.arg(format!("--user-data-dir={}", profile.display()));
    if is_root() {
        cmd.arg("--no-sandbox");
    }
    if opts.dark {
        cmd.arg("--force-dark-mode");
    }
    cmd.arg(format!("--window-size={},{}", opts.width + 40, opts.height + 40));
    cmd.arg(format!("--virtual-time-budget={budget}"));
    cmd.arg("--dump-dom").arg(format!("http://127.0.0.1:{}/__aiol/tree.html", server.port));
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
    let started = Instant::now();
    let mut child = cmd.spawn().map_err(|e| format!("cannot start {}: {e}", browser.display()))?;
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let out_t = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let err_t = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let limit = Duration::from_secs(60 + budget / 1000);
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if started.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_dir_all(&profile);
            return Err(format!("the browser did not finish in {}s", limit.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let dom = out_t.join().unwrap_or_default();
    let err = err_t.join().unwrap_or_default();
    drop(server);
    let _ = std::fs::remove_dir_all(&profile);
    let start_tag = "<script type=\"application/json\" id=\"aiol-ui-tree\">";
    let Some(body) = dom.split(start_tag).nth(1).and_then(|r| r.split("</script>").next()) else {
        let tail: Vec<&str> = err.lines().filter(|l| !l.trim().is_empty()).collect();
        let tail = tail[tail.len().saturating_sub(8)..].join("\n");
        return Err(format!("the page gave no tree back (browser: {})\n{tail}", browser.display()));
    };
    serde_json::from_str(body).map_err(|e| format!("bad tree from the page: {e}"))
}

// ------------------------------------------------------------------ text

fn quote(s: &str) -> String {
    let short: String = if s.chars().count() > 60 { s.chars().take(57).collect::<String>() + "…" } else { s.to_string() };
    serde_json::to_string(&short).unwrap_or_default()
}

fn bx(n: &Value) -> String {
    let b = |i: usize| n["box"][i].as_i64().unwrap_or(0);
    format!("@{},{} {}x{}", b(0), b(1), b(2), b(3))
}

/// One widget: `Button "Add" primary`, `Checkbox [x] "milk"`, `SegmentedControl ["All"*, "Done"]`.
fn widget(n: &Value) -> String {
    let w = n["w"].as_str().unwrap_or("?");
    let mut s = w.to_string();
    let text = |k: &str| n.get(k).and_then(|v| v.as_str());
    match w {
        "Checkbox" => {
            s.push_str(if n["checked"].as_bool() == Some(true) { " [x]" } else { " [ ]" });
            if let Some(t) = text("text") {
                s.push_str(&format!(" {}", quote(t)));
            }
        }
        "TextField" => {
            s.push_str(&format!(" {}", quote(text("value").unwrap_or(""))));
            if let Some(p) = text("placeholder") {
                s.push_str(&format!(" placeholder {}", quote(p)));
            }
        }
        "SegmentedControl" => {
            let sel = n["selected"].as_i64().unwrap_or(-1);
            let opts: Vec<String> = n["options"].as_array().map(|a| a.iter().enumerate().map(|(i, o)| format!("{}{}", quote(o.as_str().unwrap_or("")), if i as i64 == sel { "*" } else { "" })).collect()).unwrap_or_default();
            s.push_str(&format!(" [{}]", opts.join(", ")));
        }
        "Image" => {
            if n["decorative"].as_bool() == Some(true) {
                s.push_str(" decorative");
            } else {
                s.push_str(&format!(" alt {}", quote(text("alt").unwrap_or(""))));
            }
            if let Some(src) = text("src") {
                s.push_str(&format!(" {}", quote(src)));
            }
        }
        "Scroll" => {
            if let Some(h) = n["max_height"].as_i64() {
                s.push_str(&format!(" max_height {h}"));
            }
        }
        _ => {
            if let Some(t) = text("text") {
                s.push_str(&format!(" {}", quote(t)));
            }
        }
    }
    for k in ["style", "color"] {
        if let Some(v) = text(k) {
            s.push_str(&format!(" {v}"));
        }
    }
    for k in ["strike", "disabled"] {
        if n[k].as_bool() == Some(true) {
            s.push_str(&format!(" {k}"));
        }
    }
    s
}

/// The tree as text, for people and agents; without boxes (`boxes: false`) it is the same
/// on every machine, which makes it a snapshot.
pub fn format(v: &Value, boxes: bool) -> String {
    let mut out = String::new();
    let size = |i: usize| v["size"][i].as_i64().unwrap_or(0);
    let mut head = format!("{}x{} {}", size(0), size(1), if v["dark"].as_bool() == Some(true) { "dark" } else { "light" });
    if let Some(r) = v["route"].as_str().filter(|r| !r.is_empty()) {
        head.push_str(&format!(" {r}"));
    }
    out.push_str(&head);
    out.push('\n');
    let mut by_id: HashMap<i64, &Value> = HashMap::new();
    fn lines<'a>(nodes: &'a Value, depth: usize, boxes: bool, out: &mut String, by_id: &mut HashMap<i64, &'a Value>) {
        for n in nodes.as_array().into_iter().flatten() {
            if let Some(id) = n["id"].as_i64() {
                by_id.insert(id, n);
            }
            out.push_str(&"  ".repeat(depth));
            out.push_str(&widget(n));
            if boxes {
                out.push(' ');
                out.push_str(&bx(n));
            }
            out.push('\n');
            lines(&n["kids"], depth + 1, boxes, out, by_id);
        }
    }
    lines(&v["nodes"], 0, boxes, &mut out, &mut by_id);
    if v["nodes"].as_array().map_or(true, |a| a.is_empty()) {
        out.push_str("(nothing drawn)\n");
    }
    let steps = v["steps"].as_array().cloned().unwrap_or_default();
    if !steps.is_empty() {
        out.push_str("steps:\n");
        for s in &steps {
            let step = s["step"].as_str().unwrap_or("");
            if s["ok"].as_bool() == Some(true) {
                let note = s["note"].as_str().map(|n| format!(" ({n})")).unwrap_or_default();
                out.push_str(&format!("  ok    {step}{note}\n"));
            } else {
                out.push_str(&format!("  FAIL  {step}: {}\n", s["error"].as_str().unwrap_or("")));
            }
        }
    }
    if let Some(n) = v["held"].as_u64().filter(|&n| n > 0) {
        let s = if n == 1 { "" } else { "s" };
        out.push_str(&format!("network: {n} request{s} on hold (the step `online` lets them through)\n"));
    }
    let warnings = v["warnings"].as_array().cloned().unwrap_or_default();
    if !warnings.is_empty() {
        out.push_str(&format!("warnings ({}):\n", warnings.len()));
        for w in &warnings {
            let kind = w["kind"].as_str().unwrap_or("");
            let who = w["id"].as_i64().and_then(|id| by_id.get(&id)).map(|n| {
                let mut s = widget(n);
                if boxes {
                    s.push_str(&format!(" @{},{}", n["box"][0].as_i64().unwrap_or(0), n["box"][1].as_i64().unwrap_or(0)));
                }
                s
            });
            let other = w["other"].as_i64().and_then(|id| by_id.get(&id)).map(|n| format!(" {}", widget(n))).unwrap_or_default();
            match who {
                Some(who) => out.push_str(&format!("  {kind}: {who}{}: {}\n", if other.is_empty() { String::new() } else { format!(" and{other}") }, w["msg"].as_str().unwrap_or(""))),
                None => out.push_str(&format!("  {kind}: {}\n", w["msg"].as_str().unwrap_or(""))),
            }
        }
    }
    if v["idle"].as_bool() == Some(false) {
        out.push_str("note: the app was still busy (timers or requests) after 5s\n");
    }
    if let Some(o) = v["output"].as_str().filter(|o| !o.trim().is_empty()) {
        let printed: Vec<&str> = o.lines().collect();
        if !printed.is_empty() {
            out.push_str("printed:\n");
            for l in printed {
                out.push_str(&format!("  {l}\n"));
            }
        }
    }
    let errors = v["errors"].as_array().cloned().unwrap_or_default();
    if !errors.is_empty() {
        out.push_str("errors:\n");
        for e in &errors {
            out.push_str(&format!("  {}\n", e.as_str().unwrap_or("")));
        }
    }
    out
}

/// Something went wrong that a snapshot must not hide: a failed step or an error.
pub fn broken(v: &Value) -> Option<String> {
    if let Some(s) = v["steps"].as_array().into_iter().flatten().find(|s| s["ok"].as_bool() != Some(true)) {
        return Some(format!("step `{}` failed: {}", s["step"].as_str().unwrap_or(""), s["error"].as_str().unwrap_or("")));
    }
    v["errors"].as_array().and_then(|e| e.first()).map(|e| format!("the app reported: {}", e.as_str().unwrap_or("")))
}

// ------------------------------------------------------------------ snapshot tests

/// `tests/ui/<name>.ui`: optional `size WxH`, `dark`, `route R` lines, then one step a line
/// (`#` starts a comment). Its snapshot is `<name>.tree` beside it.
pub fn parse_ui_file(text: &str) -> Result<TreeOpts, String> {
    let mut o = TreeOpts::default();
    for (i, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let (word, rest) = l.split_once(char::is_whitespace).map(|(a, b)| (a, b.trim())).unwrap_or((l, ""));
        match word {
            "size" => o.set_size(rest).map_err(|e| format!("line {}: {e}", i + 1))?,
            "dark" => o.dark = true,
            "route" => o.route = Some(rest.to_string()),
            _ => o.steps.push(l.to_string()),
        }
    }
    Ok(o)
}

pub struct UiTestResult {
    pub name: String,
    pub ok: bool,
    pub message: String,
}

pub fn ui_test_files(root: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(root.join("tests").join("ui"))
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().map_or(false, |e| e == "ui")).collect())
        .unwrap_or_default();
    v.sort();
    v
}

pub fn run_ui_tests(comp: &Compilation, bless: bool, filter: Option<&str>) -> Result<Vec<UiTestResult>, String> {
    let mut results = Vec::new();
    for path in ui_test_files(&comp.root) {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        if filter.map_or(false, |f| !name.contains(f)) {
            continue;
        }
        let src = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let opts = match parse_ui_file(&src) {
            Ok(o) => o,
            Err(e) => {
                results.push(UiTestResult { name, ok: false, message: e });
                continue;
            }
        };
        let v = render(comp, &opts)?;
        let text = format(&v, false);
        if let Some(why) = broken(&v) {
            results.push(UiTestResult { name, ok: false, message: format!("{why}\n{text}") });
            continue;
        }
        let snap = path.with_extension("tree");
        let old = std::fs::read_to_string(&snap).ok();
        if bless || old.is_none() {
            std::fs::write(&snap, &text).map_err(|e| format!("cannot write {}: {e}", snap.display()))?;
            let msg = if old.as_deref() == Some(text.as_str()) { String::new() } else if old.is_none() { format!("new snapshot {}", rel(&snap, &comp.root)) } else { format!("updated {}", rel(&snap, &comp.root)) };
            results.push(UiTestResult { name, ok: true, message: msg });
        } else if old.as_deref() == Some(text.as_str()) {
            results.push(UiTestResult { name, ok: true, message: String::new() });
        } else {
            let diff = diff_lines(old.as_deref().unwrap_or(""), &text);
            results.push(UiTestResult { name, ok: false, message: format!("the screen differs from {} (`aiol ui test --bless` accepts it):\n{diff}", rel(&snap, &comp.root)) });
        }
    }
    Ok(results)
}

fn rel(p: &Path, root: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).display().to_string()
}

/// Lines only in the snapshot (`-`) and only on the screen now (`+`), with a line of context.
fn diff_lines(old: &str, new: &str) -> String {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let (n, m) = (a.len(), b.len());
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
        }
    }
    let mut ops: Vec<(char, &str)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            ops.push((' ', a[i]));
            i += 1;
            j += 1;
        } else if i < n && (j == m || lcs[i + 1][j] >= lcs[i][j + 1]) {
            ops.push(('-', a[i]));
            i += 1;
        } else {
            ops.push(('+', b[j]));
            j += 1;
        }
    }
    let near = |k: usize| ops[k.saturating_sub(1)..(k + 2).min(ops.len())].iter().any(|o| o.0 != ' ');
    let mut out = String::new();
    let mut gap = false;
    for (k, (c, l)) in ops.iter().enumerate() {
        if *c != ' ' || near(k) {
            if gap {
                out.push_str("  ...\n");
                gap = false;
            }
            out.push_str(&format!("{c} {l}\n"));
        } else {
            gap = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_split_on_semicolons_outside_quotes() {
        assert_eq!(split_steps(r#"type TextField "a; b"; click "Add";  "#), vec![r#"type TextField "a; b""#, r#"click "Add""#]);
        assert_eq!(split_steps(r#"type "x" "say \"hi\"; ok""#), vec![r#"type "x" "say \"hi\"; ok""#]);
    }

    #[test]
    fn a_ui_file_sets_the_window_then_lists_steps() {
        let o = parse_ui_file("# adds one\nsize 320x560\ndark\nroute detail/2\n\ntype TextField \"milk\"\nclick \"Add\"\n").unwrap();
        assert_eq!((o.width, o.height, o.dark), (320, 560, true));
        assert_eq!(o.route.as_deref(), Some("detail/2"));
        assert_eq!(o.steps, vec!["type TextField \"milk\"", "click \"Add\""]);
        assert!(parse_ui_file("size 10x10\n").is_err());
    }

    #[test]
    fn the_text_form_shows_widgets_steps_and_warnings() {
        let v = json!({
            "size": [480, 720], "dark": false, "route": "", "idle": true, "output": "", "errors": [],
            "nodes": [{ "w": "Column", "id": 0, "box": [0, 0, 480, 100], "kids": [
                { "w": "Text", "id": 1, "box": [16, 16, 448, 21], "text": "Done", "strike": true, "color": "muted" },
                { "w": "Checkbox", "id": 2, "box": [16, 40, 24, 24], "checked": true },
                { "w": "SegmentedControl", "id": 3, "box": [16, 70, 200, 34], "options": ["All", "Done"], "selected": 1 },
                { "w": "TextField", "id": 4, "box": [16, 110, 300, 34], "value": "", "placeholder": "Name" }
            ]}],
            "steps": [{ "step": "click \"Add\"", "ok": true }, { "step": "click \"Nope\"", "ok": false, "error": "no \"Nope\" on the screen" }],
            "warnings": [{ "kind": "contrast", "id": 1, "msg": "#999999 on #ffffff is 2.8:1, needs 4.5:1" }]
        });
        let text = format(&v, true);
        assert!(text.starts_with("480x720 light\nColumn @0,0 480x100\n"), "{text}");
        assert!(text.contains("  Text \"Done\" muted strike @16,16 448x21\n"), "{text}");
        assert!(text.contains("  Checkbox [x] @16,40 24x24\n"));
        assert!(text.contains("  SegmentedControl [\"All\", \"Done\"*]"));
        assert!(text.contains("  TextField \"\" placeholder \"Name\""));
        assert!(text.contains("  FAIL  click \"Nope\": no \"Nope\" on the screen\n"));
        assert!(text.contains("  contrast: Text \"Done\" muted strike @16,16: #999999 on #ffffff is 2.8:1, needs 4.5:1\n"), "{text}");
        let plain = format(&v, false);
        assert!(!plain.contains('@'), "{plain}");
        assert!(broken(&v).unwrap().contains("Nope"));
    }

    #[test]
    fn a_snapshot_diff_shows_removed_then_added_lines() {
        let d = diff_lines("a\nb\nc\nd\ne\nf\n", "a\nb\nc\nX\ne\nf\n");
        assert_eq!(d, "  ...\n  c\n- d\n+ X\n  e\n");
    }
}
