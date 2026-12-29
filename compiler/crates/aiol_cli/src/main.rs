//! `aiol` — the AIOL command line.

mod dev;
mod lsp;
mod mcp;
mod ui;

use aiol_driver::build;
use aiol_driver::{Compilation, FrontOptions};
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const LLM_CARD: &str = include_str!("../../../../docs/llm-card.md");

const USAGE: &str = "aiol — one language for Windows, Linux, Web, Android and iOS

usage: aiol <command> [path] [options]

commands:
  new <name> [--template cli|web|ui] create a package (ui: a `view Main` app)
  check [--target T|all] [--json]   type, effect and target checks
  build [--target T] [--release]    build (targets: linux, windows, macos, web)
  run [--target T] [-- args...]     build and run (web: serves dist/web, reloads on save keeping state)
  test [--target native|web] [--filter F] [--json]   (also tests/ui/*.ui, see ui test)
  fmt [--check]                     format source files
  fix                               apply auto-applicable fixes
  explain <code>                    explain a diagnostic code
  ui tree [--size WxH] [--dark] [--route R] [--do \"click 'Add'\"] [--json]
                                    a `view Main` app's screen as text: widgets, boxes,
                                    layout warnings (runs it in headless Chrome/Edge)
  ui test [--bless]                 compare tests/ui/*.ui screens with their .tree snapshots

queries (for agents; all take --json and -C <package dir>):
  query <symbol>                    signature, effects, doc and location
  refs <symbol>                     every reference to a symbol
  callers <fn>                      call sites of a function
  context <symbol> [--budget N]     minimal edit context (default 4000 tokens)
  edit <symbol> --replace-with F    replace a declaration (F = file or -), re-check
  std search \"<words>\"              find standard library functions
  mcp                               serve the tools above over MCP (stdio)
  lsp                               language server (stdio)
  spec [--llm]                      print the language card for AI agents
  spec std [<module|type>]          print the standard library reference (or one part)
  doctor                            show available toolchains
  version";

#[derive(Default)]
struct Args {
    cmd: String,
    positional: Vec<String>,
    target: Option<String>,
    json: bool,
    release: bool,
    check: bool,
    llm: bool,
    filter: Option<String>,
    template: Option<String>,
    rest: Vec<String>,
    dir: Option<String>,
    budget: Option<usize>,
    replace_with: Option<String>,
    limit: Option<usize>,
}

fn parse_args() -> Args {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut a = Args::default();
    let mut i = 0;
    let need = |i: usize, flag: &str| -> String {
        raw.get(i + 1).cloned().unwrap_or_else(|| {
            eprintln!("error: {flag} needs a value");
            exit(2)
        })
    };
    while i < raw.len() {
        let s = &raw[i];
        match s.as_str() {
            "--" => {
                a.rest = raw[i + 1..].to_vec();
                break;
            }
            "--target" | "-t" => {
                a.target = Some(need(i, s));
                i += 1;
            }
            "--filter" => {
                a.filter = Some(need(i, s));
                i += 1;
            }
            "--template" => {
                a.template = Some(need(i, s));
                i += 1;
            }
            "-C" | "--path" => {
                a.dir = Some(need(i, s));
                i += 1;
            }
            "--replace-with" => {
                a.replace_with = Some(need(i, s));
                i += 1;
            }
            "--budget" | "--limit" => {
                let v = need(i, s).parse::<usize>().unwrap_or_else(|_| {
                    eprintln!("error: {s} needs a number");
                    exit(2)
                });
                if s == "--budget" {
                    a.budget = Some(v);
                } else {
                    a.limit = Some(v);
                }
                i += 1;
            }
            "--json" => a.json = true,
            "--release" => a.release = true,
            "--check" => a.check = true,
            "--llm" => a.llm = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                exit(0);
            }
            "-V" | "--version" if a.cmd != "run" => {
                println!("aiol {VERSION}");
                exit(0);
            }
            _ if s.starts_with("--target=") => a.target = Some(s["--target=".len()..].to_string()),
            _ if s.starts_with("--filter=") => a.filter = Some(s["--filter=".len()..].to_string()),
            _ if s.starts_with('-') && a.cmd != "run" && a.cmd != "ui" => {
                eprintln!("error: unknown option `{s}`\n\n{USAGE}");
                exit(2);
            }
            _ if a.cmd.is_empty() => a.cmd = s.clone(),
            _ => a.positional.push(s.clone()),
        }
        i += 1;
    }
    a
}

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("error: {msg}");
    exit(1)
}

fn main() {
    let a = parse_args();
    match a.cmd.as_str() {
        "" | "help" => println!("{USAGE}"),
        "version" | "--version" => println!("aiol {VERSION}"),
        "new" => cmd_new(&a),
        "check" => cmd_check(&a),
        "build" => cmd_build(&a),
        "run" => cmd_run(&a),
        "test" => cmd_test(&a),
        "fmt" => cmd_fmt(&a),
        "fix" => cmd_fix(&a),
        "explain" => cmd_explain(&a),
        "ui" => cmd_ui(&a),
        "spec" if a.positional.first().map(String::as_str) == Some("std") => cmd_spec_std(a.positional.get(1).map(String::as_str)),
        "spec" if a.positional.first().map(String::as_str) == Some("ui") => cmd_spec_ui(),
        "spec" => println!("{}", llm_card()),
        "doctor" => cmd_doctor(),
        "query" | "refs" | "callers" | "context" | "edit" => cmd_query(&a),
        "std" => cmd_std(&a),
        "mcp" => mcp::serve(mcp::root_for(a.dir.as_deref())),
        "lsp" => lsp::serve(),
        other => fail(format!("unknown command `{other}`\n\n{USAGE}")),
    }
}

/// `aiol spec ui`: the card's UI section (only GUI apps need it, so the card leaves it
/// out) and the std.ui reference.
fn cmd_spec_ui() {
    print!("{}", ui_guide());
}

/// The UI section of the card and the std.ui reference (`aiol spec ui`, a UI package's AGENTS.md).
fn ui_guide() -> String {
    let section = LLM_CARD.split("<!-- ui:begin").nth(1).and_then(|r| r.split_once("-->")).map(|(_, r)| r).and_then(|r| r.split("<!-- ui:end").next()).unwrap_or("");
    let comp = aiol_query::ops::load(&std_only_package()).unwrap_or_else(|e| fail(e));
    let idx = aiol_query::Index::build(&comp);
    format!("{}\n\n{}", section.trim(), aiol_query::std_reference(&idx, aiol_query::StdView::Only("ui")))
}

/// The card an agent gets: without its Korean preamble, generator markers and the
/// `planned` section (features this compiler does not implement).
fn llm_card() -> String {
    let body = match LLM_CARD.find("\n---\n") {
        Some(i) => LLM_CARD[i + 5..].trim_start(),
        None => LLM_CARD,
    };
    let mut planned = false;
    let mut out = Vec::new();
    for l in body.lines() {
        if l.starts_with("<!-- planned:begin") || l.starts_with("<!-- ui:begin") {
            planned = true;
        } else if l.starts_with("<!-- planned:end") || l.starts_with("<!-- ui:end") {
            planned = false;
        } else if !planned && !l.starts_with("<!--") {
            out.push(l);
        }
    }
    out.join("\n").trim_end().to_string()
}

/// `aiol spec std`: the generated standard library reference.
fn cmd_spec_std(name: Option<&str>) {
    let comp = aiol_query::ops::load(&std_only_package()).unwrap_or_else(|e| fail(e));
    let idx = aiol_query::Index::build(&comp);
    match name {
        None => print!("{}", aiol_query::std_reference(&idx, aiol_query::StdView::Full)),
        Some(n) => {
            let out = aiol_query::std_reference(&idx, aiol_query::StdView::Only(n));
            if out.is_empty() {
                fail(format!("std has no module or type `{n}` (try `http`, `time`, `rand`, `storage`, `ui`, `Url`, `FakeNet`)"));
            }
            print!("{out}");
        }
    }
}

// ------------------------------------------------------------------ helpers

fn package_root(a: &Args) -> PathBuf {
    let start = a.dir.clone().or_else(|| a.positional.first().cloned()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    aiol_driver::find_root(&start).unwrap_or_else(|| fail(format!("no aiol.toml found at or above {}", start.display())))
}

/// `all` means the package's own `[targets] build` (every target when it lists none);
/// the front end resolves it against the manifest.
fn expand_targets(t: &str) -> Vec<String> {
    if t == "all" {
        vec!["all".to_string()]
    } else {
        t.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    }
}

/// Run the front end; print diagnostics; exit on errors.
fn front(a: &Args, targets: Vec<String>, quiet_warnings: bool) -> Compilation {
    front_in(&package_root(a), targets, quiet_warnings)
}

fn front_in(root: &Path, targets: Vec<String>, quiet_warnings: bool) -> Compilation {
    let root = root.to_path_buf();
    let comp = aiol_driver::frontend(&root, &FrontOptions { targets, ..Default::default() }).unwrap_or_else(|e| fail(e));
    if !quiet_warnings || comp.has_errors() {
        print_diags(&comp);
    }
    if comp.has_errors() {
        eprintln!("{} error(s), {} warning(s)", comp.diags.error_count(), comp.diags.warning_count());
        exit(1);
    }
    comp
}

fn print_diags(comp: &Compilation) {
    for d in &comp.diags.items {
        eprintln!("{}", aiol_diag::render_text(d, &comp.sources));
    }
}

fn sema_target(t: &str) -> Vec<String> {
    match t {
        "native" => vec![build::host_target().to_string()],
        "macos" => vec![],
        // node is a development runner with files, env and processes: no target limits.
        "node" => vec![],
        other => vec![other.to_string()],
    }
}

fn run_status(mut cmd: Command) -> i32 {
    match cmd.status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => fail(format!("cannot run {:?}: {e}", cmd.get_program())),
    }
}

fn node_available() -> bool {
    Command::new("node").arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
}

// ------------------------------------------------------------------ commands

fn cmd_check(a: &Args) {
    let targets = a.target.as_deref().map(expand_targets).unwrap_or_default();
    let root = package_root(a);
    let comp = aiol_driver::frontend(&root, &FrontOptions { targets, ..Default::default() }).unwrap_or_else(|e| fail(e));
    if a.json {
        println!("{}", aiol_diag::render_json(&comp.diags.items, &comp.sources));
    } else {
        print_diags(&comp);
        let (e, w) = (comp.diags.error_count(), comp.diags.warning_count());
        if e == 0 && w == 0 {
            eprintln!("ok: {} checked", comp.manifest.name);
        } else {
            eprintln!("{e} error(s), {w} warning(s)");
        }
    }
    exit(if comp.has_errors() { 1 } else { 0 });
}

fn build_targets(a: &Args, comp_targets: &[String]) -> Vec<String> {
    match &a.target {
        Some(t) if t == "all" && !comp_targets.is_empty() => comp_targets.to_vec(),
        Some(t) if t == "all" => aiol_sema::TARGETS.iter().map(|s| s.to_string()).collect(),
        Some(t) => expand_targets(t),
        None if !comp_targets.is_empty() => comp_targets.to_vec(),
        None => vec![build::host_target().to_string()],
    }
}

fn build_one(comp: &Compilation, target: &str, release: bool) -> Vec<PathBuf> {
    let dist = comp.root.join("dist").join(target);
    let r = match target {
        "web" => build::build_web(comp, &dist),
        "linux" | "windows" | "macos" => build::build_native(comp, target, &dist, release).map(|p| vec![p]),
        "android" | "ios" => Err(format!("the {target} target is not available yet (planned for Phase 4: WebView shell + native packaging); build `web` or a desktop target for now")),
        other => Err(format!("unknown target `{other}` (expected linux, windows, macos, web, android or ios)")),
    };
    r.unwrap_or_else(|e| fail(e))
}

fn cmd_build(a: &Args) {
    let root = package_root(a);
    let manifest = aiol_driver::Manifest::load(&root).unwrap_or_else(|e| fail(e));
    let targets = build_targets(a, &manifest.targets);
    let sema: Vec<String> = targets.iter().flat_map(|t| sema_target(t)).collect();
    let comp = front(a, sema, false);
    for t in &targets {
        for p in build_one(&comp, t, a.release) {
            let shown = p.strip_prefix(&comp.root).unwrap_or(&p);
            eprintln!("built {t}: {}", shown.display());
        }
    }
}

fn cmd_run(a: &Args) {
    let target = a.target.clone().unwrap_or_else(|| build::host_target().to_string());
    let comp = front(a, sema_target(&target), true);
    match target.as_str() {
        "web" => {
            let dist = comp.root.join("dist").join("web");
            build::build_web(&comp, &dist).unwrap_or_else(|e| fail(e));
            dev::serve(comp.root.clone(), dist, sema_target("web"));
        }
        "node" => {
            let script = comp.root.join(".aiol").join("run").join(format!("{}.cjs", comp.manifest.name));
            build::build_node(&comp, &build::Entry::Main { prog_name: comp.manifest.name.clone() }, &script).unwrap_or_else(|e| fail(e));
            let mut cmd = Command::new("node");
            cmd.arg(&script).args(&a.rest);
            exit(run_status(cmd));
        }
        t if t == build::host_target() => {
            let dir = comp.root.join(".aiol").join("run");
            let exe = build::build_native(&comp, t, &dir, false).unwrap_or_else(|e| fail(e));
            let mut cmd = Command::new(&exe);
            cmd.args(&a.rest);
            exit(run_status(cmd));
        }
        t => fail(format!("cannot run a {t} build on this machine; use `aiol build --target {t}`")),
    }
}

fn cmd_test(a: &Args) {
    let want = a.target.clone().unwrap_or_else(|| "native".into());
    let target = if want == "native" && build::c_compiler(build::host_target()).is_err() && node_available() {
        eprintln!("note: no C compiler found, running tests with node instead");
        "web".to_string()
    } else {
        want
    };
    // Tests run on this machine (natively or under node), so no target checks.
    let comp = front(a, Vec::new(), true);
    let mut cmd = build::test_command(&comp, &target).unwrap_or_else(|e| fail(e));
    if a.json {
        cmd.env("AIOL_TEST_JSON", "1");
    }
    if let Some(f) = &a.filter {
        cmd.env("AIOL_TEST_FILTER", f);
    }
    let code = run_status(cmd);
    // Screens in tests/ui/ (JSON output stays the unit tests' alone).
    if a.json || ui::ui_test_files(&comp.root).is_empty() {
        exit(code);
    }
    if let Err(e) = ui::find_browser() {
        eprintln!("ui tests skipped: {e}");
        exit(code);
    }
    let ui_code = report_ui_tests(&comp, false, a.filter.as_deref());
    exit(if code != 0 { code } else { ui_code });
}

fn report_ui_tests(comp: &Compilation, bless: bool, filter: Option<&str>) -> i32 {
    let results = ui::run_ui_tests(comp, bless, filter).unwrap_or_else(|e| fail(e));
    let failed = results.iter().filter(|r| !r.ok).count();
    for r in &results {
        println!("ui {} ... {}", r.name, if r.ok { "ok" } else { "FAILED" });
        if !r.message.is_empty() {
            for l in r.message.lines() {
                println!("    {l}");
            }
        }
    }
    println!("ui tests: {} passed, {} failed", results.len() - failed, failed);
    i32::from(failed > 0)
}

/// `aiol ui tree|test`: what a `view Main` app shows, as text (src/ui.rs).
fn cmd_ui(a: &Args) {
    let usage = "usage: aiol ui tree [--size WxH] [--dark] [--route R] [--do STEPS] [--page DIR] [--json]\n       aiol ui test [--bless] [--filter F]";
    let sub = a.positional.first().map(String::as_str).unwrap_or("");
    let (opts, rest) = ui::TreeOpts::parse(a.positional.get(1..).unwrap_or(&[])).unwrap_or_else(|e| fail(e));
    let start = a.dir.clone().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let root = || aiol_driver::find_root(&start).unwrap_or_else(|| fail(format!("no aiol.toml found at or above {}", start.display())));
    match sub {
        "tree" => {
            // `--page DIR`: any built page (index.html), not this package.
            let page = rest.iter().position(|x| x == "--page").map(|i| rest.get(i + 1).cloned().unwrap_or_else(|| fail("--page needs a folder")));
            if let Some(x) = rest.iter().filter(|x| *x != "--page" && Some(*x) != page.as_ref()).next() {
                fail(format!("unknown option `{x}`\n{usage}"));
            }
            let v = match page {
                Some(dir) => ui::render_page(Path::new(&dir), &opts),
                None => ui::render(&front_in(&root(), Vec::new(), true), &opts),
            }
            .unwrap_or_else(|e| fail(e));
            if a.json {
                println!("{v}");
            } else {
                print!("{}", ui::format(&v, true));
            }
            exit(i32::from(ui::broken(&v).is_some()));
        }
        "test" => {
            let bless = rest.iter().any(|x| x == "--bless");
            if let Some(x) = rest.iter().find(|x| *x != "--bless") {
                fail(format!("unknown option `{x}`\n{usage}"));
            }
            let comp = front_in(&root(), Vec::new(), true);
            if ui::ui_test_files(&comp.root).is_empty() {
                fail("no screens to test: add tests/ui/<name>.ui (steps, one a line; `aiol spec ui` shows them)");
            }
            exit(report_ui_tests(&comp, bless, a.filter.as_deref()));
        }
        _ => fail(usage),
    }
}

fn source_files(root: &Path) -> Vec<PathBuf> {
    fn walk(d: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        let mut es: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        es.sort();
        for p in es {
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().map_or(false, |e| e == "aiol") {
                out.push(p);
            }
        }
    }
    let mut v = Vec::new();
    walk(&root.join("src"), &mut v);
    v
}

fn cmd_fmt(a: &Args) {
    let root = package_root(a);
    let mut changed = Vec::new();
    let mut failed = false;
    for path in source_files(&root) {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| fail(format!("{}: {e}", path.display())));
        let pr = aiol_syntax::parse_file(&text, aiol_diag::FileId(0), 0);
        if pr.diags.has_errors() {
            eprintln!("skipped {} (syntax errors; run `aiol check`)", path.display());
            failed = true;
            continue;
        }
        let out = aiol_syntax::format_file(&text, &pr.file);
        if out != text {
            changed.push(path.clone());
            if !a.check {
                std::fs::write(&path, out).unwrap_or_else(|e| fail(format!("{}: {e}", path.display())));
            }
        }
    }
    for p in &changed {
        let shown = p.strip_prefix(&root).unwrap_or(p);
        eprintln!("{} {}", if a.check { "would format" } else { "formatted" }, shown.display());
    }
    if failed || (a.check && !changed.is_empty()) {
        exit(1);
    }
}

fn cmd_fix(a: &Args) {
    let root = package_root(a);
    let mut total = 0;
    for _round in 0..10 {
        let comp = aiol_driver::frontend(&root, &FrontOptions::default()).unwrap_or_else(|e| fail(e));
        let mut per_file: std::collections::HashMap<aiol_diag::FileId, Vec<aiol_diag::Edit>> = Default::default();
        let mut file_edits: Vec<aiol_diag::FileEdit> = Vec::new();
        let mut n = 0;
        for d in &comp.diags.items {
            let Some(fix) = d.fixes.iter().find(|f| f.auto_applicable) else { continue };
            if !fix.edits.iter().all(|e| comp.app_files.iter().any(|(_, _, fid)| *fid == e.span.file)) {
                continue;
            }
            for e in &fix.edits {
                per_file.entry(e.span.file).or_default().push(e.clone());
            }
            file_edits.extend(fix.file_edits.iter().cloned());
            n += 1;
        }
        if n == 0 {
            break;
        }
        for (fid, edits) in per_file {
            let f = comp.sources.get(fid);
            let out = aiol_diag::apply_edits(&f.text, &edits);
            std::fs::write(&f.path, out).unwrap_or_else(|e| fail(format!("{}: {e}", f.path.display())));
        }
        for fe in file_edits {
            let path = PathBuf::from(&fe.path);
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let out = if fe.find.is_empty() { format!("{text}{}", fe.replace) } else { text.replacen(&fe.find, &fe.replace, 1) };
            std::fs::write(&path, out).unwrap_or_else(|e| fail(format!("{}: {e}", path.display())));
        }
        total += n;
    }
    let comp = aiol_driver::frontend(&root, &FrontOptions::default()).unwrap_or_else(|e| fail(e));
    print_diags(&comp);
    eprintln!("applied {total} fix(es); {} error(s), {} warning(s) remain", comp.diags.error_count(), comp.diags.warning_count());
    exit(if comp.has_errors() { 1 } else { 0 });
}

fn cmd_explain(a: &Args) {
    let code = a.positional.first().unwrap_or_else(|| fail("usage: aiol explain <code>"));
    let code = code.to_ascii_uppercase();
    match aiol_diag::codes::explain(&code) {
        Some(c) => {
            println!("{}: {}\n\n{}\n\nwrong:\n    {}\n\nright:\n    {}", c.code, c.summary, c.rule, c.bad.replace('\n', "\n    "), c.good.replace('\n', "\n    "));
        }
        None if !code.starts_with(['E', 'W']) || !code[1..].chars().all(|c| c.is_ascii_digit()) => fail(format!(
            "`aiol explain` takes a diagnostic code such as E2027, not `{}`. {}",
            a.positional[0],
            aiol_query::guide_for(&a.positional[0])
        )),
        None => fail(format!("unknown code `{code}`")),
    }
}

fn cmd_doctor() {
    let show = |name: &str, ok: bool, note: &str| println!("{} {name:<10} {note}", if ok { "✓" } else { "✗" });
    let host = build::host_target();
    println!("aiol {VERSION} on {host}\n");
    let native = build::c_compiler(host);
    show(host, native.is_ok(), &native.as_ref().map(|c| c.join(" ")).unwrap_or_else(|e| e.clone()));
    for t in ["linux", "windows", "macos"] {
        if t == host {
            continue;
        }
        let c = build::c_compiler(t);
        show(t, c.is_ok(), &c.as_ref().map(|c| c.join(" ")).unwrap_or_else(|e| e.clone()));
    }
    show("web", true, "built in (JavaScript)");
    let node = node_available();
    show("node", node, if node { "runs `aiol test --target web` and `aiol run --target node`" } else { "optional: install Node.js to run web builds from the terminal" });
    show("android", false, "planned (Phase 4)");
    show("ios", false, "planned (Phase 4, needs macOS + Xcode)");
}

// ------------------------------------------------------------------ queries

/// Package root for commands whose positional argument is not a path.
fn query_root(a: &Args) -> PathBuf {
    let start = PathBuf::from(a.dir.as_deref().unwrap_or("."));
    aiol_driver::find_root(&start).unwrap_or_else(|| fail(format!("no aiol.toml found at or above {}", start.display())))
}

fn emit(a: &Args, out: aiol_query::ops::Out) -> ! {
    if a.json {
        println!("{}", serde_json::to_string(&out.json).unwrap_or_default());
    } else if out.is_error {
        eprintln!("{}", out.text);
    } else {
        println!("{}", out.text);
    }
    exit(if out.is_error { 1 } else { 0 })
}

fn cmd_query(a: &Args) {
    use aiol_query::ops;
    let q = a.positional.first().unwrap_or_else(|| fail(format!("usage: aiol {} <symbol>", a.cmd)));
    let root = query_root(a);
    let comp = ops::load(&root).unwrap_or_else(|e| fail(e));
    let idx = aiol_query::Index::build(&comp);
    let out = match a.cmd.as_str() {
        "query" => ops::query(&comp, &idx, q),
        "refs" => ops::refs(&comp, &idx, q),
        "callers" => ops::callers_of(&comp, &idx, q),
        "context" => ops::context(&comp, &idx, q, a.budget.unwrap_or(4000)),
        _ => {
            let from = a.replace_with.as_deref().unwrap_or_else(|| fail("usage: aiol edit <symbol> --replace-with <file|->"));
            let new_src = if from == "-" {
                let mut s = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).unwrap_or_else(|e| fail(e));
                s
            } else {
                std::fs::read_to_string(from).unwrap_or_else(|e| fail(format!("{from}: {e}")))
            };
            ops::edit_symbol(&comp, &idx, q, &new_src)
        }
    };
    emit(a, out)
}

fn cmd_std(a: &Args) {
    if a.positional.first().map(String::as_str) != Some("search") || a.positional.len() < 2 {
        fail("usage: aiol std search \"<words>\" [--limit N]");
    }
    let q = a.positional[1..].join(" ");
    // The standard library is embedded; any package (or none) will do.
    let comp = match a.dir.as_deref().map(PathBuf::from).or_else(|| aiol_driver::find_root(Path::new("."))) {
        Some(root) => aiol_query::ops::load(&root).ok(),
        None => None,
    }
    .or_else(|| aiol_query::ops::load(&std_only_package()).ok())
    .unwrap_or_else(|| fail("cannot load the standard library"));
    let idx = aiol_query::Index::build(&comp);
    emit(a, aiol_query::ops::std_search_out(&idx, &q, a.limit.unwrap_or(aiol_query::ops::STD_SEARCH_LIMIT)))
}

/// A throwaway package so the standard library can be indexed outside a package.
fn std_only_package() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aiol-std-{VERSION}"));
    let src = dir.join("src");
    if !src.join("main.aiol").is_file() {
        let _ = std::fs::create_dir_all(&src);
        let _ = std::fs::write(dir.join("aiol.toml"), "[package]\nname = \"std_index\"\n");
        let _ = std::fs::write(src.join("main.aiol"), "pub fn main() {}\n");
    }
    dir
}

// ------------------------------------------------------------------ new

fn cmd_new(a: &Args) {
    let name = a.positional.first().unwrap_or_else(|| fail("usage: aiol new <name> [--template cli|web|ui]"));
    let dir = PathBuf::from(name);
    let pkg = dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| name.clone());
    if !pkg.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') {
        fail("package names use lowercase letters, digits, `_` and `-`");
    }
    if dir.exists() {
        fail(format!("{} already exists", dir.display()));
    }
    let template = a.template.as_deref().unwrap_or("cli");
    let (caps, targets, main) = match template {
        "cli" => (
            "[\"io\", \"env\"]",
            "[\"linux\", \"windows\"]",
            "use std.io\nuse std.env\n\n/// Entry point.\npub fn main() uses io, env {\n  let name = env.args().get(1) ?? \"world\"\n  io.print(greet(name))\n}\n\n/// A greeting for `name`.\npub fn greet(name: Str) -> Str {\n  \"Hello, ${name}!\"\n}\n",
        ),
        "web" => (
            "[\"io\", \"net\", \"storage\"]",
            "[\"web\"]",
            "use std.io\n\n/// Entry point. On the web target, `io.print` writes to the page.\npub fn main() uses io {\n  io.print(greet(\"web\"))\n}\n\n/// A greeting for `name`.\npub fn greet(name: Str) -> Str {\n  \"Hello, ${name}!\"\n}\n",
        ),
        "ui" => (
            "[\"ui\", \"storage\"]",
            "[\"web\", \"linux\", \"windows\"]",
            "use std.ui.{Button, Column, Text}\n\n/// The app's screen: `aiol run --target web` serves it, `aiol ui tree` prints it as text.\npub view Main() {\n  state clicks = 0\n\n  Column(gap: 8, padding: 16) {\n    Text(\"Hello!\", style: .Title)\n    Text(\"Clicked ${clicks} times\")\n    Button(\"Click me\", on_click: || clicks += 1)\n  }\n}\n",
        ),
        other => fail(format!("unknown template `{other}` (expected cli, web or ui)")),
    };
    let manifest = format!("[package]\nname = \"{pkg}\"\nversion = \"0.1.0\"\nedition = \"2026\"\n\n# Effects this package may use. Code using anything else does not compile.\n[capabilities]\nallow = {caps}\n\n# Targets built by a plain `aiol build`.\n[targets]\nbuild = {targets}\n");
    let mut agents = format!(
        "# AGENTS.md\n\nThis package is written in **AIOL**. The card below is the language, its standard library and the `aiol` CLI as this compiler implements them (`aiol spec` prints it again).\n\n{}\n",
        llm_card()
    );
    if template == "ui" {
        // The UI guide follows, so the card's pointers to it would only print it twice.
        agents = agents.replace("(read it before writing a view)", "(it is the UI section at the end of this file)");
        agents.push_str(&format!(
            "\n# UI\n\nThis section is all of `aiol spec ui` (std.ui included, as `aiol spec std ui` lists it): no need to print them again.\n\n{}",
            ui_guide()
        ));
    }
    let w = |p: PathBuf, s: &str| {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).unwrap_or_else(|e| fail(format!("{}: {e}", d.display())));
        }
        std::fs::write(&p, s).unwrap_or_else(|e| fail(format!("{}: {e}", p.display())));
    };
    w(dir.join("aiol.toml"), &manifest);
    w(dir.join("src").join("main.aiol"), main);
    w(dir.join("AGENTS.md"), &agents);
    w(dir.join(".gitignore"), "dist/\n.aiol/\n.aiol-storage/\n");
    let next = if template == "ui" { "aiol run --target web" } else { "aiol run" };
    eprintln!("created {} ({template}). Next: cd {} && {next}", dir.display(), dir.display());
}

