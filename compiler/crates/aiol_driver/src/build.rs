//! Builds: lowering to AIR and running the backends.

use crate::Compilation;
use aiol_air::Air;
use std::path::{Path, PathBuf};

pub use aiol_codegen_js::Entry;

/// Lower a checked compilation to AIR.
pub fn lower(comp: &Compilation) -> Air {
    let prog = comp.program.as_ref().expect("checked program");
    let src = |span: aiol_diag::Span| comp.sources.get(span.file).slice(span).to_string();
    let mut air = aiol_air::lower(prog, &src);
    let m = &comp.manifest;
    air.policy = aiol_air::Policy { fs_read: m.fs_read.clone(), fs_write: m.fs_write.clone(), net_hosts: m.net_hosts.clone() };
    air
}

/// The JavaScript program (runtime included).
pub fn js(comp: &Compilation, air: &Air, entry: &Entry) -> String {
    let _ = comp;
    aiol_codegen_js::generate(air, entry)
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// `aiol build --target web` → `dist/web/{index.html, app.js}`.
pub fn build_web(comp: &Compilation, out_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let air = lower(comp);
    let script = js(comp, &air, &Entry::Main { prog_name: comp.manifest.name.clone() });
    let app = out_dir.join("app.js");
    let index = out_dir.join("index.html");
    write(&app, &script)?;
    write(&index, &aiol_codegen_js::html_page(&comp.manifest.name, "app.js"))?;
    let mut out = vec![index, app];
    copy_public(&comp.root.join("public"), out_dir, &mut out)?;
    Ok(out)
}

/// The package's `public/` folder goes into the web build as it is (`public/data.json` is served
/// as `data.json`, next to the page): pictures, data files, anything the page fetches.
fn copy_public(public: &Path, out_dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    fn walk(dir: &Path, rel: &Path, out_dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
        let mut entries: Vec<_> = std::fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let (path, rel) = (e.path(), rel.join(e.file_name()));
            if path.is_dir() {
                walk(&path, &rel, out_dir, out)?;
                continue;
            }
            if rel == Path::new("index.html") || rel == Path::new("app.js") {
                return Err(format!("public/{} would replace the page's own {}; rename it", rel.display(), rel.display()));
            }
            let to = out_dir.join(&rel);
            if let Some(d) = to.parent() {
                std::fs::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
            }
            std::fs::copy(&path, &to).map_err(|e| format!("cannot copy {} to {}: {e}", path.display(), to.display()))?;
            out.push(to);
        }
        Ok(())
    }
    if public.is_dir() {
        walk(public, Path::new(""), out_dir, out)?;
    }
    Ok(())
}

/// A Node.js script for `aiol run --target node` / `aiol test --target web`.
pub fn build_node(comp: &Compilation, entry: &Entry, out: &Path) -> Result<PathBuf, String> {
    let air = lower(comp);
    write(out, &js(comp, &air, entry))?;
    Ok(out.to_path_buf())
}

/// The C program (runtime included).
pub fn c_source(air: &Air, entry: &aiol_codegen_c::Entry) -> String {
    aiol_codegen_c::generate(air, entry)
}

/// The host operating system as an AIOL target name.
pub fn host_target() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

fn on_path(exe: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&paths).any(|d| {
        let p = d.join(exe);
        p.is_file() || (cfg!(windows) && d.join(format!("{exe}.exe")).is_file())
    })
}

/// A C compiler command for `target`: the system compiler for the host,
/// otherwise `zig cc` (or MinGW for Windows) for cross builds.
pub fn c_compiler(target: &str) -> Result<Vec<String>, String> {
    let host = host_target();
    let zig_target = match target {
        "windows" => "x86_64-windows-gnu",
        "linux" => "x86_64-linux-gnu",
        "macos" => "x86_64-macos",
        _ => return Err(format!("`{target}` is not a native target")),
    };
    if target == host {
        if let Ok(cc) = std::env::var("CC") {
            if !cc.trim().is_empty() {
                return Ok(cc.split_whitespace().map(String::from).collect());
            }
        }
        for c in ["cc", "gcc", "clang"] {
            if on_path(c) {
                return Ok(vec![c.into()]);
            }
        }
    }
    if on_path("zig") {
        return Ok(vec!["zig".into(), "cc".into(), "-target".into(), zig_target.into()]);
    }
    if target == "windows" && on_path("x86_64-w64-mingw32-gcc") {
        return Ok(vec!["x86_64-w64-mingw32-gcc".into()]);
    }
    // `pip install ziglang` provides zig as a Python module.
    for py in ["python3", "python"] {
        if on_path(py) {
            let ok = std::process::Command::new(py).args(["-c", "import ziglang"]).output().map(|o| o.status.success()).unwrap_or(false);
            if ok {
                return Ok(vec![py.into(), "-m".into(), "ziglang".into(), "cc".into(), "-target".into(), zig_target.into()]);
            }
        }
    }
    if target == host {
        Err("no C compiler found: install gcc or clang (or zig), or set CC".into())
    } else {
        Err(format!("cross-compiling to {target} needs zig: install it from https://ziglang.org or with `pip install ziglang`"))
    }
}

/// Compile C source to a native executable.
pub fn compile_c(source: &str, target: &str, c_path: &Path, exe: &Path, release: bool) -> Result<(), String> {
    write(c_path, source)?;
    let cc = c_compiler(target)?;
    let mut cmd = std::process::Command::new(&cc[0]);
    cmd.args(&cc[1..]);
    cmd.arg(if release { "-O2" } else { "-O1" });
    cmd.args(["-std=gnu11", "-w", "-o"]);
    cmd.arg(exe);
    cmd.arg(c_path);
    cmd.arg("-lm");
    match target {
        "windows" => {
            cmd.args(["-lwinhttp", "-lshell32", "-lws2_32"]);
        }
        "linux" => {
            cmd.args(["-ldl", "-pthread"]);
        }
        "macos" => {
            cmd.arg("-pthread");
        }
        _ => {}
    }
    run_cc(cmd, &cc, exe)
}

/// The executable file name for a target.
pub fn exe_name(name: &str, target: &str) -> String {
    if target == "windows" {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// `aiol build --target linux|windows|macos` → `dist/<target>/<name>[.exe]`.
pub fn build_native(comp: &Compilation, target: &str, out_dir: &Path, release: bool) -> Result<PathBuf, String> {
    let air = lower(comp);
    if air.main_view {
        return build_desktop(comp, &air, target, out_dir, release);
    }
    let src = c_source(&air, &aiol_codegen_c::Entry::Main);
    let exe = out_dir.join(exe_name(&comp.manifest.name, target));
    let c_path = comp.root.join(".aiol").join("build").join(target).join(format!("{}.c", comp.manifest.name));
    compile_c(&src, target, &c_path, &exe, release)?;
    Ok(exe)
}

/// A native test executable for the host.
pub fn build_native_tests(comp: &Compilation) -> Result<PathBuf, String> {
    let air = lower(comp);
    let src = c_source(&air, &aiol_codegen_c::Entry::Tests);
    let target = host_target();
    let dir = comp.root.join(".aiol").join("test");
    let exe = dir.join(exe_name(&format!("{}-tests", comp.manifest.name), target));
    compile_c(&src, target, &dir.join("tests.c"), &exe, false)?;
    Ok(exe)
}

/// A command that runs the package's tests on `target` (`native` or `web`;
/// `native` falls back to node when there is no C compiler).
pub fn test_command(comp: &Compilation, target: &str) -> Result<std::process::Command, String> {
    let node_ok = || std::process::Command::new("node").arg("--version").output().map(|o| o.status.success()).unwrap_or(false);
    let target = if target == "native" && c_compiler(host_target()).is_err() && node_ok() { "web" } else { target };
    match target {
        "web" | "node" => {
            let script = comp.root.join(".aiol").join("test").join("tests.cjs");
            build_node(comp, &Entry::Tests, &script)?;
            let mut c = std::process::Command::new("node");
            c.arg(script);
            Ok(c)
        }
        "native" => Ok(std::process::Command::new(build_native_tests(comp)?)),
        t => Err(format!("tests run on `native` or `web`, not `{t}`")),
    }
}

// ------------------------------------------------------------------ desktop windows

const GTK_SHELL: &str = include_str!("../../../runtime/shell/gtk.c");

/// Bytes as a C array body (an app's page can pass the 64 KiB a string literal may hold).
fn c_bytes(b: &[u8]) -> String {
    let mut out = String::with_capacity(b.len() * 5);
    for (i, x) in b.iter().enumerate() {
        out.push_str(&format!("{x},"));
        if i % 32 == 31 {
            out.push('\n');
        }
    }
    out
}

/// A shell's C source with the app's page, id and title filled in.
fn shell_source(template: &str, comp: &Compilation, air: &Air) -> String {
    let name = &comp.manifest.name;
    let script = aiol_codegen_js::generate(air, &Entry::Main { prog_name: name.clone() });
    let title = comp.manifest.display_name.clone().unwrap_or_else(|| name.clone());
    let html = aiol_codegen_js::html_page_inline(&title, &script);
    let app_id = comp.manifest.app_id.clone().unwrap_or_else(|| format!("dev.aiol.{name}"));
    template
        .replace("/*AIOL_HTML*/", &c_bytes(html.as_bytes()))
        .replace("/*AIOL_APP_ID*/", &aiol_codegen_c::c_str(&app_id))
        .replace("/*AIOL_TITLE*/", &aiol_codegen_c::c_str(&title))
}

/// An app whose entry is `view Main`, as a window: the web build in the system's web view.
fn build_desktop(comp: &Compilation, air: &Air, target: &str, out_dir: &Path, release: bool) -> Result<PathBuf, String> {
    let exe = out_dir.join(exe_name(&comp.manifest.name, target));
    let dir = comp.root.join(".aiol").join("build").join(target);
    if std::fs::read_dir(comp.root.join("public")).is_ok_and(|mut d| d.next().is_some()) {
        return Err("a window app does not carry the `public/` folder yet, so the page could not fetch those files; build `--target web` for now".into());
    }
    match target {
        "linux" => {
            if host_target() != "linux" {
                return Err("a Linux window app is built on Linux (it links GTK and WebKitGTK); build `--target web` here, or build on Linux".into());
            }
            let pc = std::process::Command::new("pkg-config").args(["--cflags", "--libs", "gtk+-3.0", "webkit2gtk-4.1"]).output();
            let flags = match pc {
                Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
                _ => return Err("a window app needs the WebKitGTK development files: `sudo apt install libwebkit2gtk-4.1-dev pkg-config` (Fedora: `sudo dnf install webkit2gtk4.1-devel`)".into()),
            };
            let src = shell_source(GTK_SHELL, comp, air);
            let c_path = dir.join(format!("{}-window.c", comp.manifest.name));
            write(&c_path, &src)?;
            let cc = c_compiler("linux")?;
            let mut cmd = std::process::Command::new(&cc[0]);
            cmd.args(&cc[1..]).arg(if release { "-O2" } else { "-O1" }).args(["-std=gnu11", "-w", "-o"]).arg(&exe).arg(&c_path);
            cmd.args(flags.split_whitespace());
            run_cc(cmd, &cc, &exe)?;
            Ok(exe)
        }
        "windows" => build_webview2(comp, air, &dir, &exe, release),
        t => Err(format!("window apps are built for `web`, `linux` and `windows` for now, not `{t}`")),
    }
}

fn run_cc(mut cmd: std::process::Command, cc: &[String], exe: &Path) -> Result<(), String> {
    if let Some(dir) = exe.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let out = cmd.output().map_err(|e| format!("cannot run {}: {e}", cc.join(" ")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let short: String = err.lines().take(30).collect::<Vec<_>>().join("\n");
        return Err(format!("C compiler failed ({}):\n{short}", cc.join(" ")));
    }
    Ok(())
}

const WEBVIEW2_SHELL: &str = include_str!("../../../runtime/shell/webview2.c");

/// Windows: a Win32 window with WebView2 (no SDK needed; zig or MinGW cross-builds it).
fn build_webview2(comp: &Compilation, air: &Air, dir: &Path, exe: &Path, release: bool) -> Result<PathBuf, String> {
    let src = shell_source(WEBVIEW2_SHELL, comp, air);
    let c_path = dir.join(format!("{}-window.c", comp.manifest.name));
    write(&c_path, &src)?;
    let cc = c_compiler("windows")?;
    let mut cmd = std::process::Command::new(&cc[0]);
    cmd.args(&cc[1..]).arg(if release { "-O2" } else { "-O1" }).args(["-std=gnu11", "-w", "-o"]).arg(exe).arg(&c_path);
    cmd.args(["-Wl,--subsystem,windows", "-lole32", "-lshell32", "-lshlwapi", "-ladvapi32", "-luser32"]);
    run_cc(cmd, &cc, exe)?;
    Ok(exe.to_path_buf())
}
