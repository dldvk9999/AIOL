//! `aiol mcp`: the compiler's queries and edits as Model Context Protocol
//! tools, over stdio (newline-delimited JSON-RPC 2.0).
//!
//! Every call re-reads the package from disk, so the answers always match
//! the files an agent just wrote.

use aiol_query::ops::{self, Out};
use aiol_query::Index;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Tools for an AIOL package. Typical loop: aiol_context (what to read) → edit files or aiol_edit (one declaration) → aiol_check (diagnostics with ids) → aiol_apply_fix → aiol_test. Use aiol_std_search before writing a helper that may already exist, and aiol_spec for the language rules.";

fn tools() -> Value {
    let sym = json!({ "type": "string", "description": "Symbol path or unique suffix, e.g. `fetch`, `weather.fetch`, `app.model.Stack.push`, `Str.trim`" });
    let path = json!({ "type": "string", "description": "Package directory (default: the server's package)" });
    let t = |name: &str, desc: &str, props: Value, req: &[&str]| {
        let mut props = props;
        props["path"] = path.clone();
        json!({ "name": name, "description": desc, "inputSchema": { "type": "object", "properties": props, "required": req } })
    };
    json!([
        t("aiol_check", "Type, effect and target check of the whole package. Returns diagnostics; each has an id (CODE@file:line:col) and numbered fixes usable with aiol_apply_fix.", json!({}), &[]),
        t("aiol_apply_fix", "Apply one fix of a diagnostic (by the id from aiol_check), write the files and re-check.", json!({ "id": { "type": "string" }, "fix": { "type": "integer", "description": "Fix index, default 0" } }), &["id"]),
        t("aiol_query", "Signature, effects, doc comment and location of a symbol.", json!({ "symbol": sym }), &["symbol"]),
        t("aiol_refs", "Every reference to a symbol in the package (calls, values, types, constructions, patterns).", json!({ "symbol": sym }), &["symbol"]),
        t("aiol_callers", "Call sites of a function, with the calling function or test.", json!({ "symbol": sym }), &["symbol"]),
        t("aiol_context", "The minimal context for editing a symbol within a token budget: its source, signatures of what it uses, its callers and related tests. Read this instead of whole files.", json!({ "symbol": sym, "budget": { "type": "integer", "description": "Approximate tokens, default 4000" } }), &["symbol"]),
        t("aiol_edit", "Replace one declaration (function, method, type, enum, const) with new source, formatted, then re-check the package. The new source must declare the same name; omit the doc comment to keep the old one.", json!({ "symbol": sym, "source": { "type": "string", "description": "The complete new declaration" } }), &["symbol", "source"]),
        t("aiol_test", "Run the package's tests. Shows failures with the values of each sub-expression of the failed `expect`.", json!({ "target": { "type": "string", "enum": ["native", "web"], "description": "default native" }, "filter": { "type": "string" } }), &[]),
        t("aiol_build", "Build for a target (linux, windows, macos, web).", json!({ "target": { "type": "string" }, "release": { "type": "boolean" } }), &["target"]),
        t("aiol_ui_tree", "What a `view Main` app shows, as text: each widget with its text, state and box (@x,y wxh), then layout warnings (overflow, overlap, contrast, small tap targets, wrapped labels) and errors. Optional steps act first, one per entry: `click \"Add\"`, `type TextField \"milk\"`, `submit` (Enter in the field typed into last), `click \"+\" #2` (the second match), `wait 500`, `back`, and for fetches `offline` (they fail), `hold` (they wait: the loading screen) and `online` (normal again; as first steps, `offline` and `hold` cover the page's first fetches). Needs Chrome, Edge or Chromium on the machine.", json!({ "steps": { "type": "array", "items": { "type": "string" } }, "size": { "type": "string", "description": "WIDTHxHEIGHT, default 480x720" }, "dark": { "type": "boolean" }, "route": { "type": "string", "description": "Router address, e.g. #/detail/3" } }), &[]),
        t("aiol_std_search", "Search the standard library by what you need, in words (e.g. \"read a file\", \"sort by key\", \"http get json\").", json!({ "query": { "type": "string" }, "limit": { "type": "integer" } }), &["query"]),
        t("aiol_explain", "Explain a diagnostic code with a wrong/right example.", json!({ "code": { "type": "string" } }), &["code"]),
        t("aiol_spec", "The AIOL language card: syntax, rules and the standard library, written for AI agents.", json!({}), &[]),
    ])
}

fn arg_str<'a>(args: &'a Value, k: &str) -> Option<&'a str> {
    args.get(k).and_then(|v| v.as_str())
}

fn call(default_root: &Option<PathBuf>, name: &str, args: &Value) -> Out {
    match name {
        "aiol_spec" => return Out { text: crate::llm_card(), json: Value::Null, is_error: false },
        "aiol_explain" => return ops::explain(arg_str(args, "code").unwrap_or("")),
        _ => {}
    }
    let root = match arg_str(args, "path").map(PathBuf::from).and_then(|p| aiol_driver::find_root(&p)).or_else(|| default_root.clone()) {
        Some(r) => r,
        None => return Out::err("no AIOL package: pass `path` (a directory containing aiol.toml) or start the server inside a package"),
    };
    let comp = match ops::load(&root) {
        Ok(c) => c,
        Err(e) => return Out::err(e),
    };
    let need = |k: &str| arg_str(args, k).map(String::from).ok_or_else(|| Out::err(format!("missing argument `{k}`")));
    let idx = || Index::build(&comp);
    let r: Result<Out, Out> = (|| {
        Ok(match name {
            "aiol_check" => Out { is_error: comp.has_errors(), ..ops::check(&comp) },
            "aiol_apply_fix" => ops::apply_fix(&comp, &need("id")?, args.get("fix").and_then(|v| v.as_u64()).unwrap_or(0) as usize),
            "aiol_query" => ops::query(&comp, &idx(), &need("symbol")?),
            "aiol_refs" => ops::refs(&comp, &idx(), &need("symbol")?),
            "aiol_callers" => ops::callers_of(&comp, &idx(), &need("symbol")?),
            "aiol_context" => ops::context(&comp, &idx(), &need("symbol")?, args.get("budget").and_then(|v| v.as_u64()).unwrap_or(4000) as usize),
            "aiol_edit" => ops::edit_symbol(&comp, &idx(), &need("symbol")?, &need("source")?),
            "aiol_test" | "aiol_build" | "aiol_ui_tree" if comp.has_errors() => {
                let mut o = ops::check(&comp);
                o.is_error = true;
                o.text = format!("the package has errors; fix them first\n{}", o.text);
                o
            }
            "aiol_test" => ops::run_tests(&comp, arg_str(args, "target").unwrap_or("native"), arg_str(args, "filter")),
            "aiol_build" => ops::build(&comp, &need("target")?, args.get("release").and_then(|v| v.as_bool()).unwrap_or(false)),
            "aiol_ui_tree" => ui_tree(&comp, args)?,
            "aiol_std_search" => ops::std_search_out(&idx(), &need("query")?, args.get("limit").and_then(|v| v.as_u64()).map_or(ops::STD_SEARCH_LIMIT, |v| v as usize)),
            other => Out::err(format!("unknown tool `{other}`")),
        })
    })();
    r.unwrap_or_else(|e| e)
}

fn ui_tree(comp: &aiol_driver::Compilation, args: &Value) -> Result<Out, Out> {
    let mut o = crate::ui::TreeOpts::default();
    let mut flags: Vec<String> = Vec::new();
    if let Some(sz) = arg_str(args, "size") {
        flags.extend(["--size".to_string(), sz.to_string()]);
    }
    if let Ok((parsed, _)) = crate::ui::TreeOpts::parse(&flags) {
        o = parsed;
    } else if let Err(e) = crate::ui::TreeOpts::parse(&flags) {
        return Err(Out::err(e));
    }
    o.dark = args.get("dark").and_then(|v| v.as_bool()).unwrap_or(false);
    o.route = arg_str(args, "route").map(String::from);
    o.steps = args.get("steps").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|s| s.as_str()).flat_map(crate::ui::split_steps).collect()).unwrap_or_default();
    let v = crate::ui::render(comp, &o).map_err(Out::err)?;
    Ok(Out { text: crate::ui::format(&v, true), is_error: crate::ui::broken(&v).is_some(), json: v })
}

fn reply(out: &mut impl Write, id: &Value, result: Result<Value, (i64, String)>) {
    let msg = match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, m)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": m } }),
    };
    let _ = writeln!(out, "{msg}");
    let _ = out.flush();
}

/// Handle one request; `None` for notifications.
pub fn handle(root: &Option<PathBuf>, method: &str, params: &Value) -> Result<Value, (i64, String)> {
    match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or(PROTOCOL_VERSIONS[0]);
            let version = if PROTOCOL_VERSIONS.contains(&asked) { asked } else { PROTOCOL_VERSIONS[0] };
            Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "aiol", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).ok_or((-32602, "missing tool name".to_string()))?;
            let empty = json!({});
            let args = params.get("arguments").unwrap_or(&empty);
            // Tools that give feedback on the code; `aiol_edit` writes and then checks.
            let feedback = matches!(name, "aiol_check" | "aiol_apply_fix" | "aiol_test" | "aiol_build");
            if feedback {
                bench_snapshot();
            }
            let t = std::time::Instant::now();
            let out = call(root, name, args);
            bench_log(name, out.is_error, t.elapsed().as_secs_f64());
            if name == "aiol_edit" {
                bench_snapshot();
            }
            Ok(json!({ "content": [{ "type": "text", "text": out.text }], "isError": out.is_error }))
        }
        "resources/list" => Ok(json!({ "resources": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        other => Err((-32601, format!("method not found: {other}"))),
    }
}

/// Under AI-bench (`bench/ai-bench/run.py` sets these variables), log each
/// tool call the way its toolchain shims log commands, and snapshot the
/// workspace sources as the "first attempt": at the first call that gives
/// feedback on the code after it changed from the starting workspace
/// (`.bench/initial`), so lookups before writing any code do not count.
fn bench_snapshot() {
    let (Ok(log), Ok(ws)) = (std::env::var("AIOL_BENCH_LOG"), std::env::var("AIOL_BENCH_WS")) else { return };
    let meta = Path::new(&log).parent().unwrap_or(Path::new("."));
    let snap = meta.join("first");
    if snap.exists() {
        return;
    }
    let now = bench_sources(Path::new(&ws));
    let initial = meta.join("initial");
    if initial.is_dir() {
        let before = bench_sources(&initial);
        let same = now.len() == before.len()
            && now.iter().all(|(rel, p)| before.get(rel).is_some_and(|q| std::fs::read(p).ok() == std::fs::read(q).ok()));
        if same {
            return;
        }
    }
    for (rel, p) in &now {
        let dst = snap.join(rel);
        let _ = std::fs::create_dir_all(dst.parent().unwrap_or(&snap));
        let _ = std::fs::copy(p, &dst);
    }
    let _ = std::fs::create_dir_all(&snap);
}

/// Source files under `top` by relative path (generated and tool directories skipped).
fn bench_sources(top: &Path) -> std::collections::BTreeMap<PathBuf, PathBuf> {
    fn walk(dir: &Path, top: &Path, out: &mut std::collections::BTreeMap<PathBuf, PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
            if p.is_dir() {
                if !matches!(name.as_str(), "dist" | ".aiol" | "node_modules" | "__pycache__" | ".bench" | "target") {
                    walk(&p, top, out);
                }
            } else if [".aiol", ".py", ".ts", ".rs", ".toml"].iter().any(|x| name.ends_with(x)) {
                if let Ok(rel) = p.strip_prefix(top) {
                    out.insert(rel.to_path_buf(), p.clone());
                }
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(top, top, &mut out);
    out
}

fn bench_log(tool: &str, failed: bool, secs: f64) {
    let Ok(log) = std::env::var("AIOL_BENCH_LOG") else { return };
    let line = json!({ "tool": "aiol-mcp", "args": [tool], "exit": if failed { 1 } else { 0 }, "secs": (secs * 100.0).round() / 100.0 });
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(f, "{line}");
    }
}

pub fn serve(root: Option<PathBuf>) -> ! {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                reply(&mut stdout, &Value::Null, Err((-32700, format!("parse error: {e}"))));
                continue;
            }
        };
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        match msg.get("id") {
            Some(id) if !method.is_empty() => {
                let r = handle(&root, method, &params);
                reply(&mut stdout, id, r);
            }
            _ => {} // notifications (initialized, cancelled) and stray responses
        }
    }
    std::process::exit(0)
}

/// The package root for `aiol mcp`: `-C dir` or the current directory, if it is in a package.
pub fn root_for(dir: Option<&str>) -> Option<PathBuf> {
    aiol_driver::find_root(Path::new(dir.unwrap_or(".")))
}
