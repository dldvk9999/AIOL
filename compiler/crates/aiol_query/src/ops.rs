//! Operations shared by the CLI (`--json`), the MCP server and the language
//! server. Each returns compact text for people and agents plus JSON.

use crate::{call_form, callers, context_pack, location, references, replace_symbol, std_search, Index, Symbol};
use aiol_driver::{Compilation, FrontOptions};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub struct Out {
    pub text: String,
    pub json: Value,
    pub is_error: bool,
}

impl Out {
    fn ok(text: String, json: Value) -> Out {
        Out { text, json, is_error: false }
    }
    pub fn err(msg: impl Into<String>) -> Out {
        let m = msg.into();
        Out { json: json!({ "error": m }), text: m, is_error: true }
    }
}

pub fn load(root: &Path) -> Result<Compilation, String> {
    aiol_driver::frontend(root, &FrontOptions::default())
}

fn find<'a>(idx: &'a Index, q: &str) -> Result<&'a Symbol, Out> {
    idx.lookup(q).map_err(|cands| {
        if let Some(kw) = crate::keyword_guide(q) {
            Out::err(format!("`{q}` is a keyword, not a symbol. {kw}"))
        } else if cands.is_empty() {
            Out::err(format!("no symbol `{q}`"))
        } else if cands.len() > 1 && cands.iter().all(|c| c.ends_with(&format!(".{q}")) || c == q) {
            Out { text: format!("`{q}` is ambiguous; use one of:\n  {}", cands.join("\n  ")), json: json!({ "error": "ambiguous", "candidates": cands }), is_error: true }
        } else {
            Out { text: format!("no symbol `{q}`; did you mean:\n  {}", cands.join("\n  ")), json: json!({ "error": "not found", "suggestions": cands }), is_error: true }
        }
    })
}

/// Diagnostics, as text and as JSON (with ids usable by `apply_fix`).
pub fn check(comp: &Compilation) -> Out {
    let json: Value = serde_json::from_str(&aiol_diag::render_json(&comp.diags.items, &comp.sources)).unwrap_or(Value::Null);
    let mut text = String::new();
    for d in &comp.diags.items {
        text.push_str(&format!("[{}]\n{}\n", aiol_diag::diag_id(d, &comp.sources), aiol_diag::render_text(d, &comp.sources)));
    }
    let (e, w) = (comp.diags.error_count(), comp.diags.warning_count());
    if e == 0 && w == 0 {
        text.push_str(&format!("ok: {} checked, no diagnostics", comp.manifest.name));
    } else {
        text.push_str(&format!("{e} error(s), {w} warning(s)"));
    }
    Out { text, json, is_error: false }
}

/// Methods whose owner type is `owner` (`Str`, `std.fs.RelPath`, `app.model.Stack`).
fn methods_of<'a>(idx: &'a Index, owner: &str) -> Vec<&'a Symbol> {
    idx.syms.iter().filter(|s| s.kind == "method" && s.path.rsplit_once('.').map(|(o, _)| o) == Some(owner)).collect()
}

fn method_lines(ms: &[&Symbol]) -> String {
    let mut text = String::new();
    for m in ms {
        text.push_str(&format!("\n  {}", m.signature));
        if let Some(first) = m.doc.as_deref().and_then(|d| d.lines().next()) {
            text.push_str(&format!("\n      {first}"));
        }
    }
    text
}

fn methods_json(ms: &[&Symbol]) -> Value {
    json!(ms.iter().map(|m| json!({ "path": m.path, "signature": m.signature, "doc": m.doc })).collect::<Vec<_>>())
}

pub fn query(comp: &Compilation, idx: &Index, q: &str) -> Out {
    let s = match find(idx, q) {
        Ok(s) => s,
        Err(o) => {
            // A built-in type (`Decimal`, `Str`, `List`) has no declaration, only methods.
            let q = q.trim();
            let q = if q.ends_with('?') || q == "Option" { "Opt" } else { q };
            let mut owners: Vec<&str> = idx
                .syms
                .iter()
                .filter(|s| s.kind == "method")
                .filter_map(|s| s.path.rsplit_once('.').map(|(o, _)| o))
                .filter(|o| *o == q || o.ends_with(&format!(".{q}")))
                .collect();
            owners.dedup();
            owners.sort();
            owners.dedup();
            if owners.len() != 1 {
                return o;
            }
            let ms = methods_of(idx, owners[0]);
            let text = format!("{}  (built-in type)\n\nmethods ({}):{}", owners[0], ms.len(), method_lines(&ms));
            return Out::ok(text, json!({ "path": owners[0], "kind": "builtin type", "methods": methods_json(&ms) }));
        }
    };
    let mut text = format!("{}  ({})\n{}", s.path, s.kind, s.signature);
    if !s.effects.is_empty() {
        text.push_str(&format!("\neffects: {}", s.effects.join(", ")));
    }
    if let Some(d) = &s.doc {
        text.push_str(&format!("\n\n{d}"));
    }
    if !s.is_std {
        text.push_str(&format!("\n\ndefined at {}", location(comp, s.name_span).short()));
    }
    let mut json = idx.symbol_json(comp, s);
    if matches!(s.kind, "type" | "enum") {
        let ms = methods_of(idx, &s.path);
        if !ms.is_empty() {
            text.push_str(&format!("\n\nmethods ({}):{}", ms.len(), method_lines(&ms)));
            json["methods"] = methods_json(&ms);
        }
    }
    Out::ok(text, json)
}

pub fn refs(comp: &Compilation, idx: &Index, q: &str) -> Out {
    let s = match find(idx, q) {
        Ok(s) => s,
        Err(o) => return o,
    };
    let rs = references(comp, s);
    let mut text = format!("{} reference(s) to {}", rs.len(), s.path);
    for (r, l) in &rs {
        text.push_str(&format!("\n{}  [{}]  {}", l.short(), r.kind, l.text));
    }
    let list: Vec<Value> = rs
        .iter()
        .map(|(r, l)| {
            let mut v = l.json();
            v["kind"] = json!(r.kind);
            v
        })
        .collect();
    Out::ok(text, json!({ "symbol": s.path, "references": list }))
}

pub fn callers_of(comp: &Compilation, idx: &Index, q: &str) -> Out {
    let s = match find(idx, q) {
        Ok(s) => s,
        Err(o) => return o,
    };
    let crate::SymRef::Fn(f) = s.sym else {
        return Out::err(format!("`{}` is a {}, not a function; use refs", s.path, s.kind));
    };
    let cs = callers(comp, f);
    let mut text = format!("{} call site(s) of {}", cs.len(), s.path);
    for (who, l) in &cs {
        text.push_str(&format!("\n{}  in {who}  {}", l.short(), l.text));
    }
    let list: Vec<Value> = cs
        .iter()
        .map(|(who, l)| {
            let mut v = l.json();
            v["caller"] = json!(who);
            v
        })
        .collect();
    Out::ok(text, json!({ "symbol": s.path, "callers": list }))
}

pub fn context(comp: &Compilation, idx: &Index, q: &str, budget: usize) -> Out {
    let s = match find(idx, q) {
        Ok(s) => s,
        Err(o) => return o,
    };
    let pack = context_pack(comp, idx, s, budget);
    Out::ok(pack.clone(), json!({ "symbol": s.path, "budget": budget, "context": pack }))
}

/// Hits `aiol std search` shows by default: each costs the agent ~40 tokens, and the
/// answer is almost always in the first few (see docs/06-token-budget.md).
pub const STD_SEARCH_LIMIT: usize = 5;

pub fn std_search_out(idx: &Index, q: &str, limit: usize) -> Out {
    let hits = std_search(idx, q, limit);
    if hits.is_empty() {
        return Out::ok(format!("no standard library match for \"{q}\""), json!({ "query": q, "results": [] }));
    }
    let mut text = String::new();
    let mut list = Vec::new();
    for s in hits {
        let doc = s.doc.as_deref().and_then(|d| d.lines().next()).unwrap_or("");
        let eff = if s.effects.is_empty() { String::new() } else { format!("  [uses {}]", s.effects.join(", ")) };
        text.push_str(&format!("{}{eff}\n    {}\n", call_form(s), crate::one_line(&s.signature)));
        if !doc.is_empty() {
            text.push_str(&format!("    {doc}\n"));
        }
        list.push(json!({ "name": call_form(s), "path": s.path, "kind": s.kind, "signature": s.signature, "doc": s.doc, "effects": s.effects }));
    }
    Out::ok(text.trim_end().to_string(), json!({ "query": q, "results": list }))
}

pub fn explain(code: &str) -> Out {
    let code = code.trim().to_ascii_uppercase();
    match aiol_diag::codes::explain(&code) {
        Some(c) => Out::ok(
            format!("{}: {}\n\n{}\n\nwrong:\n    {}\n\nright:\n    {}", c.code, c.summary, c.rule, c.bad.replace('\n', "\n    "), c.good.replace('\n', "\n    ")),
            json!({ "code": c.code, "summary": c.summary, "rule": c.rule, "wrong": c.bad, "right": c.good }),
        ),
        None => Out::err(format!("unknown code `{code}`")),
    }
}

/// Diagnostics of a fresh check, limited to one file, as a short report.
fn recheck(root: &Path, file: Option<&Path>) -> (String, Value, bool) {
    let comp = match load(root) {
        Ok(c) => c,
        Err(e) => return (e.clone(), json!({ "error": e }), true),
    };
    let fid = file.and_then(|p| comp.sources.find(p));
    let diags: Vec<&aiol_diag::Diagnostic> = comp.diags.items.iter().collect();
    let mut text = String::new();
    for d in &diags {
        text.push_str(&format!("[{}]\n{}\n", aiol_diag::diag_id(d, &comp.sources), aiol_diag::render_text(d, &comp.sources)));
    }
    let (e, w) = (comp.diags.error_count(), comp.diags.warning_count());
    text.push_str(&format!("check: {e} error(s), {w} warning(s)"));
    let _ = fid;
    let json: Value = serde_json::from_str(&aiol_diag::render_json(&comp.diags.items, &comp.sources)).unwrap_or(Value::Null);
    (text, json, e > 0)
}

/// Replace a declaration, write the file and re-check the package.
pub fn edit_symbol(comp: &Compilation, idx: &Index, q: &str, new_src: &str) -> Out {
    let s = match find(idx, q) {
        Ok(s) => s,
        Err(o) => return o,
    };
    let edit = match replace_symbol(comp, s, new_src) {
        Ok(e) => e,
        Err(m) => return Out::err(m),
    };
    if let Err(e) = std::fs::write(&edit.path, &edit.new_text) {
        return Out::err(format!("cannot write {}: {e}", edit.path.display()));
    }
    let shown = comp.sources.get(edit.file).display.clone();
    let (report, diags, has_err) = recheck(&comp.root, Some(&edit.path));
    Out { text: format!("replaced {} in {shown}\n{report}", s.path), json: json!({ "replaced": s.path, "file": shown, "diagnostics": diags }), is_error: has_err }
}

/// Apply fix number `fix` (0-based) of the diagnostic with id `id`.
pub fn apply_fix(comp: &Compilation, id: &str, fix: usize) -> Out {
    let Some(d) = comp.diags.items.iter().find(|d| aiol_diag::diag_id(d, &comp.sources) == id) else {
        let ids: Vec<String> = comp.diags.items.iter().map(|d| aiol_diag::diag_id(d, &comp.sources)).collect();
        return Out { text: format!("no diagnostic `{id}` (it may be fixed already). Current ids:\n  {}", ids.join("\n  ")), json: json!({ "error": "not found", "ids": ids }), is_error: true };
    };
    let Some(f) = d.fixes.get(fix) else {
        return Out::err(format!("`{id}` has {} fix(es)", d.fixes.len()));
    };
    if !f.edits.iter().all(|e| comp.app_files.iter().any(|(_, _, fid)| *fid == e.span.file)) {
        return Out::err("the fix edits the standard library; apply it by hand");
    }
    let mut per_file: std::collections::BTreeMap<u32, Vec<aiol_diag::Edit>> = Default::default();
    for e in &f.edits {
        per_file.entry(e.span.file.0).or_default().push(e.clone());
    }
    let mut touched: Vec<PathBuf> = Vec::new();
    for (fid, edits) in per_file {
        let sf = comp.sources.get(aiol_diag::FileId(fid));
        let out = aiol_diag::apply_edits(&sf.text, &edits);
        if let Err(e) = std::fs::write(&sf.path, out) {
            return Out::err(format!("cannot write {}: {e}", sf.path.display()));
        }
        touched.push(sf.path.clone());
    }
    for fe in &f.file_edits {
        let path = PathBuf::from(&fe.path);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let out = if fe.find.is_empty() { format!("{text}{}", fe.replace) } else { text.replacen(&fe.find, &fe.replace, 1) };
        if let Err(e) = std::fs::write(&path, out) {
            return Out::err(format!("cannot write {}: {e}", path.display()));
        }
        touched.push(path);
    }
    let (report, diags, has_err) = recheck(&comp.root, touched.first().map(|p| p.as_path()));
    Out { text: format!("applied: {}\n{report}", f.title), json: json!({ "applied": f.title, "diagnostics": diags }), is_error: has_err }
}

/// Run the tests (`native` or `web`) and return their report.
pub fn run_tests(comp: &Compilation, target: &str, filter: Option<&str>) -> Out {
    let mut cmd = match aiol_driver::build::test_command(comp, target) {
        Ok(c) => c,
        Err(e) => return Out::err(e),
    };
    if let Some(f) = filter {
        cmd.env("AIOL_TEST_FILTER", f);
    }
    cmd.env("AIOL_TEST_JSON", "1");
    let out = match cmd.output() {
        Ok(o) => o,
        Err(e) => return Out::err(format!("cannot run tests: {e}")),
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    // The JSON report is the last line; anything printed by tests comes before it.
    let last = stdout.lines().rev().find(|l| l.starts_with('{')).unwrap_or("");
    let Ok(v) = serde_json::from_str::<Value>(last) else {
        return Out::err(format!("the test run failed:\n{stdout}{stderr}"));
    };
    let mut text = String::new();
    for t in v["tests"].as_array().into_iter().flatten() {
        let ok = t["ok"].as_bool().unwrap_or(false);
        if ok {
            continue;
        }
        text.push_str(&format!("FAIL {}: {}\n     {}\n", t["module"].as_str().unwrap_or(""), t["name"].as_str().unwrap_or(""), t["error"]["message"].as_str().unwrap_or("")));
        for pair in t["error"]["values"].as_array().into_iter().flatten() {
            text.push_str(&format!("       {} = {}\n", pair[0].as_str().unwrap_or(""), pair[1].as_str().unwrap_or("")));
        }
        if let Some(ins) = t["error"]["inputs"].as_array() {
            let ins: Vec<&str> = ins.iter().filter_map(|x| x.as_str()).collect();
            text.push_str(&format!("       inputs: {}\n", ins.join(", ")));
        }
    }
    let (p, f) = (v["passed"].as_u64().unwrap_or(0), v["failed"].as_u64().unwrap_or(0));
    text.push_str(&format!("{p} passed, {f} failed"));
    Out { text, json: v, is_error: f > 0 }
}

/// Build for one target; returns the produced files.
pub fn build(comp: &Compilation, target: &str, release: bool) -> Out {
    let dist = comp.root.join("dist").join(target);
    let r = match target {
        "web" => aiol_driver::build::build_web(comp, &dist),
        "linux" | "windows" | "macos" => aiol_driver::build::build_native(comp, target, &dist, release).map(|p| vec![p]),
        "android" | "ios" => Err(format!("the {target} target is not available yet")),
        other => Err(format!("unknown target `{other}`")),
    };
    match r {
        Ok(files) => {
            let shown: Vec<String> = files.iter().map(|p| p.strip_prefix(&comp.root).unwrap_or(p).display().to_string()).collect();
            Out::ok(format!("built {target}: {}", shown.join(", ")), json!({ "target": target, "files": shown }))
        }
        Err(e) => Out::err(e),
    }
}
