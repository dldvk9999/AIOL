//! `aiol lsp`: a basic language server over stdio. Diagnostics as you type
//! (unsaved buffers included), hover, go to definition, references, document
//! symbols, formatting and quick fixes from the compiler's fixes.

use aiol_driver::{Compilation, FrontOptions};
use aiol_query::{AtPos, Index};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

// ------------------------------------------------------------------ positions (UTF-16)

fn offset_to_pos(text: &str, offset: usize) -> Value {
    let offset = offset.min(text.len());
    let line_start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let line = text[..line_start].matches('\n').count();
    let col: usize = text[line_start..offset].chars().map(char::len_utf16).sum();
    json!({ "line": line, "character": col })
}

fn pos_to_offset(text: &str, pos: &Value) -> usize {
    let line = pos["line"].as_u64().unwrap_or(0) as usize;
    let ch = pos["character"].as_u64().unwrap_or(0) as usize;
    let mut start = 0;
    for _ in 0..line {
        match text[start..].find('\n') {
            Some(i) => start += i + 1,
            None => return text.len(),
        }
    }
    let mut units = 0;
    for (i, c) in text[start..].char_indices() {
        if units >= ch || c == '\n' {
            return start + i;
        }
        units += c.len_utf16();
    }
    text.len()
}

fn range(text: &str, start: u32, end: u32) -> Value {
    json!({ "start": offset_to_pos(text, start as usize), "end": offset_to_pos(text, end as usize) })
}

// ------------------------------------------------------------------ URIs

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&rest[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    let mut s = String::from_utf8(out).ok()?;
    // file:///C:/x on Windows
    if s.len() > 2 && s.as_bytes()[0] == b'/' && s.as_bytes()[2] == b':' {
        s.remove(0);
    }
    let p = PathBuf::from(s);
    Some(std::fs::canonicalize(&p).unwrap_or(p))
}

fn path_to_uri(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !s.starts_with('/') {
        out.push('/');
    }
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

// ------------------------------------------------------------------ server state

struct Analysis {
    comp: Compilation,
    idx: Index,
}

struct Server {
    docs: HashMap<PathBuf, String>,
    cache: HashMap<PathBuf, Analysis>,
    published: HashMap<PathBuf, HashSet<String>>,
    shutdown: bool,
}

fn send(msg: &Value) {
    let body = msg.to_string();
    let mut out = std::io::stdout().lock();
    let _ = write!(out, "Content-Length: {}\r\n\r\n{body}", body.len());
    let _ = out.flush();
}

fn notify(method: &str, params: Value) {
    send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
}

impl Server {
    fn analysis(&mut self, root: &Path) -> Option<&Analysis> {
        if !self.cache.contains_key(root) {
            let overlays: HashMap<PathBuf, String> = self.docs.iter().filter(|(p, _)| p.starts_with(root)).map(|(p, t)| (p.clone(), t.clone())).collect();
            let comp = aiol_driver::frontend(root, &FrontOptions { overlays, ..Default::default() }).ok()?;
            let idx = Index::build(&comp);
            self.cache.insert(root.to_path_buf(), Analysis { comp, idx });
        }
        self.cache.get(root)
    }

    fn publish(&mut self, root: &Path) {
        let Some(a) = self.analysis(root) else { return };
        let comp = &a.comp;
        let mut by_file: HashMap<PathBuf, Vec<Value>> = HashMap::new();
        for (path, _, _) in &comp.app_files {
            by_file.entry(path.clone()).or_default();
        }
        for d in &comp.diags.items {
            let f = comp.sources.get(d.span.file);
            if f.display.starts_with("<std>") {
                continue;
            }
            let mut message = d.message.clone();
            if let Some(h) = &d.help {
                message.push_str(&format!("\nhelp: {h}"));
            }
            for n in &d.notes {
                message.push_str(&format!("\nnote: {n}"));
            }
            let related: Vec<Value> = d
                .labels
                .iter()
                .filter(|l| l.span.file == d.span.file)
                .map(|l| json!({ "location": { "uri": path_to_uri(&f.path), "range": range(&f.text, l.span.start, l.span.end) }, "message": l.message }))
                .collect();
            let sev = match d.severity {
                aiol_diag::Severity::Error => 1,
                aiol_diag::Severity::Warning => 2,
                aiol_diag::Severity::Note => 3,
            };
            by_file.entry(f.path.clone()).or_default().push(json!({
                "range": range(&f.text, d.span.start, d.span.end),
                "severity": sev,
                "code": d.code,
                "source": "aiol",
                "message": message,
                "relatedInformation": related,
                "data": { "id": aiol_diag::diag_id(d, &comp.sources) },
            }));
        }
        let mut now = HashSet::new();
        for (path, diags) in by_file {
            now.insert(path.to_string_lossy().to_string());
            notify("textDocument/publishDiagnostics", json!({ "uri": path_to_uri(&path), "diagnostics": diags }));
        }
        // Clear files that disappeared from the package.
        if let Some(prev) = self.published.get(root) {
            for p in prev.difference(&now) {
                notify("textDocument/publishDiagnostics", json!({ "uri": path_to_uri(Path::new(p)), "diagnostics": [] }));
            }
        }
        self.published.insert(root.to_path_buf(), now);
    }

    fn changed(&mut self, path: &Path) {
        if let Some(root) = aiol_driver::find_root(path.parent().unwrap_or(path)) {
            self.cache.remove(&root);
            self.publish(&root);
        }
    }

    fn text_of(&self, path: &Path) -> Option<String> {
        self.docs.get(path).cloned().or_else(|| std::fs::read_to_string(path).ok())
    }

    /// (analysis root, file id, byte offset) for a textDocument/position request.
    fn locate(&mut self, params: &Value) -> Option<(PathBuf, aiol_diag::FileId, u32)> {
        let path = uri_to_path(params["textDocument"]["uri"].as_str()?)?;
        let root = aiol_driver::find_root(path.parent()?)?;
        let text = self.text_of(&path)?;
        let offset = pos_to_offset(&text, &params["position"]) as u32;
        let a = self.analysis(&root)?;
        let fid = a.comp.sources.find(&path)?;
        Some((root, fid, offset))
    }

    fn loc_json(comp: &Compilation, span: aiol_diag::Span) -> Value {
        let f = comp.sources.get(span.file);
        json!({ "uri": path_to_uri(&f.path), "range": range(&f.text, span.start, span.end) })
    }

    fn hover(&mut self, params: &Value) -> Value {
        let Some((root, fid, off)) = self.locate(params) else { return Value::Null };
        let a = self.cache.get(&root).unwrap();
        let Some(at) = aiol_query::at_position(&a.comp, &a.idx, fid, off) else { return Value::Null };
        let span = match &at {
            AtPos::Sym(_, s) | AtPos::Local(_, s) => *s,
        };
        match aiol_query::hover(&a.comp, &a.idx, &at) {
            Some(md) => {
                let f = a.comp.sources.get(span.file);
                json!({ "contents": { "kind": "markdown", "value": md }, "range": range(&f.text, span.start, span.end) })
            }
            None => Value::Null,
        }
    }

    fn definition(&mut self, params: &Value) -> Value {
        let Some((root, fid, off)) = self.locate(params) else { return Value::Null };
        let a = self.cache.get(&root).unwrap();
        let Some(at) = aiol_query::at_position(&a.comp, &a.idx, fid, off) else { return Value::Null };
        match aiol_query::definition(&a.comp, &a.idx, &at) {
            Some(sp) => Self::loc_json(&a.comp, sp),
            None => Value::Null,
        }
    }

    fn references(&mut self, params: &Value) -> Value {
        let Some((root, fid, off)) = self.locate(params) else { return Value::Null };
        let a = self.cache.get(&root).unwrap();
        let include_decl = params["context"]["includeDeclaration"].as_bool().unwrap_or(true);
        match aiol_query::at_position(&a.comp, &a.idx, fid, off) {
            Some(AtPos::Sym(r, _)) => {
                let Some(s) = a.idx.get(r) else { return json!([]) };
                let mut v: Vec<Value> = aiol_query::references(&a.comp, s).into_iter().filter(|(rf, _)| rf.target == r).map(|(rf, _)| Self::loc_json(&a.comp, rf.span)).collect();
                if include_decl && !s.is_std {
                    v.insert(0, Self::loc_json(&a.comp, s.name_span));
                }
                Value::Array(v)
            }
            Some(AtPos::Local(l, _)) => {
                let p = a.comp.program.as_ref().unwrap();
                let mut v = Vec::new();
                if include_decl {
                    if let Some(d) = p.tables.locals.get(l as usize) {
                        v.push(Self::loc_json(&a.comp, d.span));
                    }
                }
                // Uses of a local: every name expression resolved to it.
                v.extend(aiol_query::local_uses(&a.comp, l).into_iter().map(|s| Self::loc_json(&a.comp, s)));
                Value::Array(v)
            }
            None => json!([]),
        }
    }

    fn document_symbols(&mut self, params: &Value) -> Value {
        let Some(path) = params["textDocument"]["uri"].as_str().and_then(uri_to_path) else { return json!([]) };
        let Some(root) = path.parent().and_then(aiol_driver::find_root) else { return json!([]) };
        let Some(a) = self.analysis(&root) else { return json!([]) };
        let Some(fid) = a.comp.sources.find(&path) else { return json!([]) };
        let text = &a.comp.sources.get(fid).text;
        let mut syms: Vec<&aiol_query::Symbol> = a.idx.syms.iter().filter(|s| s.name_span.file == fid).collect();
        syms.sort_by_key(|s| s.name_span.start);
        let v: Vec<Value> = syms
            .into_iter()
            .map(|s| {
                let kind = match s.kind {
                    "fn" => 12,
                    "method" => 6,
                    "type" => 23,
                    "enum" => 10,
                    "variant" => 22,
                    "const" => 14,
                    "interface" => 11,
                    _ => 13,
                };
                let full = s.item_span.unwrap_or(s.name_span);
                json!({
                    "name": s.name,
                    "detail": s.signature,
                    "kind": kind,
                    "range": range(text, full.start, full.end),
                    "selectionRange": range(text, s.name_span.start, s.name_span.end),
                })
            })
            .collect();
        Value::Array(v)
    }

    fn formatting(&mut self, params: &Value) -> Value {
        let Some(path) = params["textDocument"]["uri"].as_str().and_then(uri_to_path) else { return Value::Null };
        let Some(text) = self.text_of(&path) else { return Value::Null };
        let pr = aiol_syntax::parse_file(&text, aiol_diag::FileId(0), 0);
        if pr.diags.has_errors() {
            return Value::Null;
        }
        let out = aiol_syntax::format_file(&text, &pr.file);
        if out == text {
            return json!([]);
        }
        json!([{ "range": range(&text, 0, text.len() as u32), "newText": out }])
    }

    fn code_actions(&mut self, params: &Value) -> Value {
        let Some(path) = params["textDocument"]["uri"].as_str().and_then(uri_to_path) else { return json!([]) };
        let Some(root) = path.parent().and_then(aiol_driver::find_root) else { return json!([]) };
        let Some(text) = self.text_of(&path) else { return json!([]) };
        let lo = pos_to_offset(&text, &params["range"]["start"]) as u32;
        let hi = pos_to_offset(&text, &params["range"]["end"]) as u32;
        let docs = self.docs.clone();
        let Some(a) = self.analysis(&root) else { return json!([]) };
        let comp = &a.comp;
        let Some(fid) = comp.sources.find(&path) else { return json!([]) };
        let mut actions = Vec::new();
        for d in comp.diags.items.iter().filter(|d| d.span.file == fid && d.span.start <= hi && lo <= d.span.end) {
            for (i, fix) in d.fixes.iter().enumerate() {
                let mut changes: HashMap<String, Vec<Value>> = HashMap::new();
                let mut ok = true;
                for e in &fix.edits {
                    if !comp.app_files.iter().any(|(_, _, f)| *f == e.span.file) {
                        ok = false;
                        break;
                    }
                    let f = comp.sources.get(e.span.file);
                    changes.entry(path_to_uri(&f.path)).or_default().push(json!({ "range": range(&f.text, e.span.start, e.span.end), "newText": e.replacement }));
                }
                for fe in &fix.file_edits {
                    let p = PathBuf::from(&fe.path);
                    let p = std::fs::canonicalize(&p).unwrap_or(p);
                    let t = docs.get(&p).cloned().or_else(|| std::fs::read_to_string(&p).ok()).unwrap_or_default();
                    let (s, e) = if fe.find.is_empty() {
                        (t.len(), t.len())
                    } else {
                        match t.find(&fe.find) {
                            Some(s) => (s, s + fe.find.len()),
                            None => {
                                ok = false;
                                break;
                            }
                        }
                    };
                    changes.entry(path_to_uri(&p)).or_default().push(json!({ "range": range(&t, s as u32, e as u32), "newText": fe.replace }));
                }
                if !ok || changes.is_empty() {
                    continue;
                }
                actions.push(json!({
                    "title": fix.title,
                    "kind": "quickfix",
                    "isPreferred": i == 0 && fix.auto_applicable,
                    "diagnostics": [{ "range": range(&text, d.span.start, d.span.end), "code": d.code, "message": d.message }],
                    "edit": { "changes": changes },
                }));
            }
        }
        Value::Array(actions)
    }

    fn request(&mut self, method: &str, params: &Value) -> Result<Value, (i64, String)> {
        Ok(match method {
            "initialize" => json!({
                "capabilities": {
                    "positionEncoding": "utf-16",
                    "textDocumentSync": { "openClose": true, "change": 1, "save": { "includeText": false } },
                    "hoverProvider": true,
                    "definitionProvider": true,
                    "referencesProvider": true,
                    "documentSymbolProvider": true,
                    "documentFormattingProvider": true,
                    "codeActionProvider": { "codeActionKinds": ["quickfix"] },
                },
                "serverInfo": { "name": "aiol", "version": env!("CARGO_PKG_VERSION") },
            }),
            "shutdown" => {
                self.shutdown = true;
                Value::Null
            }
            "textDocument/hover" => self.hover(params),
            "textDocument/definition" => self.definition(params),
            "textDocument/references" => self.references(params),
            "textDocument/documentSymbol" => self.document_symbols(params),
            "textDocument/formatting" => self.formatting(params),
            "textDocument/codeAction" => self.code_actions(params),
            other => return Err((-32601, format!("method not found: {other}"))),
        })
    }

    fn notification(&mut self, method: &str, params: &Value) {
        let path = params["textDocument"]["uri"].as_str().and_then(uri_to_path);
        match (method, path) {
            ("textDocument/didOpen", Some(p)) => {
                self.docs.insert(p.clone(), params["textDocument"]["text"].as_str().unwrap_or("").to_string());
                self.changed(&p);
            }
            ("textDocument/didChange", Some(p)) => {
                if let Some(t) = params["contentChanges"].as_array().and_then(|c| c.last()).and_then(|c| c["text"].as_str()) {
                    self.docs.insert(p.clone(), t.to_string());
                }
                self.changed(&p);
            }
            ("textDocument/didClose", Some(p)) => {
                self.docs.remove(&p);
                self.changed(&p);
            }
            ("textDocument/didSave", Some(p)) => self.changed(&p),
            ("exit", _) => std::process::exit(if self.shutdown { 0 } else { 1 }),
            _ => {}
        }
    }
}

fn read_message(r: &mut impl BufRead) -> Option<Value> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            len = v.trim().parse::<usize>().ok();
        }
    }
    let mut buf = vec![0; len?];
    r.read_exact(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

pub fn serve() -> ! {
    let mut s = Server { docs: HashMap::new(), cache: HashMap::new(), published: HashMap::new(), shutdown: false };
    let stdin = std::io::stdin();
    let mut r = stdin.lock();
    while let Some(msg) = read_message(&mut r) {
        let method = msg["method"].as_str().unwrap_or("").to_string();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        match msg.get("id") {
            Some(id) if !method.is_empty() => {
                let reply = match s.request(&method, &params) {
                    Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
                    Err((code, m)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": m } }),
                };
                send(&reply);
            }
            _ => s.notification(&method, &params),
        }
    }
    std::process::exit(if s.shutdown { 0 } else { 1 })
}
