//! Semantic queries over a checked package: the symbol index behind
//! `aiol query/refs/callers/context/edit`, `aiol std search`, the MCP server
//! and the language server.

pub mod ops;
pub mod walk;

use aiol_diag::{FileId, Span};
use aiol_driver::Compilation;
use aiol_sema::{AdtId, Callee, ConstId, FnId, Owner, PatRes, Program, Res, Ty};
use aiol_syntax::ast::{self, Expr, ExprKind, ItemKind, Pattern, PatKind, TypeExpr, TypeExprKind};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet};

/// What a symbol is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SymRef {
    Fn(FnId),
    Adt(AdtId),
    Variant(AdtId, u32),
    Const(ConstId),
    Interface(u32, usize),
}

#[derive(Clone, Debug)]
pub struct Symbol {
    /// `app.weather.fetch`, `app.model.Stack.push`, `app.weather.FetchError.Status`, `Str.trim`.
    pub path: String,
    pub name: String,
    pub kind: &'static str,
    pub module: String,
    pub is_std: bool,
    pub is_pub: bool,
    pub sym: SymRef,
    /// One-line signature (records and enums: their whole declaration).
    pub signature: String,
    pub doc: Option<String>,
    pub effects: Vec<String>,
    pub name_span: Span,
    /// The item's full extent (attributes included, doc comment excluded).
    pub item_span: Option<Span>,
}

#[derive(Clone, Debug)]
pub struct Location {
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub span: Span,
    /// The source line, trimmed.
    pub text: String,
}

impl Location {
    pub fn json(&self) -> Value {
        json!({ "file": self.file, "line": self.line, "col": self.col, "text": self.text })
    }
    pub fn short(&self) -> String {
        format!("{}:{}:{}", self.file, self.line, self.col)
    }
}

pub struct Index {
    pub syms: Vec<Symbol>,
    by_path: HashMap<String, usize>,
    by_ref: HashMap<SymRef, usize>,
}

pub fn location(comp: &Compilation, span: Span) -> Location {
    let f = comp.sources.get(span.file);
    let (line, col) = f.line_col(span.start);
    Location { file: f.display.clone(), line, col, span, text: f.line_text(line).trim().to_string() }
}

fn src(comp: &Compilation, span: Span) -> String {
    comp.sources.get(span.file).slice(span).to_string()
}

pub fn one_line(s: &str) -> String {
    let mut out = String::new();
    let mut prev_space = false;
    for c in s.chars() {
        if c.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
            }
            prev_space = true;
        } else {
            // `( a` → `(a`
            if prev_space && (c == ')' || c == ',') && out.ends_with(' ') {
                out.pop();
            }
            if prev_space && out.ends_with('(') {
                // no space after an opening paren
            } else if prev_space && !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            out.push(c);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn prog(comp: &Compilation) -> &Program {
    comp.program.as_ref().expect("checked program")
}

/// Signature text of a function: `pub fn name(params) -> T uses e`, without `extern "aiol"`.
fn fn_signature(comp: &Compilation, f: FnId) -> String {
    let p = prog(comp);
    let def = &p.fns[f as usize];
    let Some((sig, _)) = p.fn_decl(f) else { return def.qual.clone() };
    let mut s = one_line(&src(comp, sig.span));
    if def.is_pub {
        s = format!("pub {s}");
    }
    s
}

fn item_of(p: &Program, m: u32, i: usize) -> &ast::Item {
    &p.modules[m as usize].file.items[i]
}

fn fn_item(p: &Program, f: FnId) -> Option<&ast::Item> {
    match p.fns[f as usize].decl {
        aiol_sema::DeclRef::Item(m, i) => Some(item_of(p, m, i)),
        aiol_sema::DeclRef::ImplItem(m, i, j) => match &item_of(p, m, i).kind {
            ItemKind::Impl(im) => im.items.get(j),
            _ => None,
        },
        aiol_sema::DeclRef::InterfaceDefault(..) => None,
    }
}

impl Index {
    pub fn build(comp: &Compilation) -> Index {
        let p = prog(comp);
        let mut syms = Vec::new();
        // functions and methods
        for def in &p.fns {
            let m = &p.modules[def.module as usize];
            let item = fn_item(p, def.id);
            let kind = if def.owner.is_some() { "method" } else { "fn" };
            syms.push(Symbol {
                path: def.qual.clone(),
                name: def.name.clone(),
                kind,
                module: m.name.clone(),
                is_std: m.is_std,
                is_pub: def.is_pub,
                sym: SymRef::Fn(def.id),
                signature: fn_signature(comp, def.id),
                doc: item.and_then(|i| i.doc.clone()),
                effects: def.effects.iter().cloned().collect(),
                name_span: def.name_span,
                item_span: item.map(|i| i.span),
            });
        }
        // types, enums, variants, constants, interfaces (from the AST)
        let adt_by_qual: HashMap<&str, AdtId> = p.adts.iter().map(|a| (a.qual.as_str(), a.id)).collect();
        for (mi, m) in p.modules.iter().enumerate() {
            for (ii, it) in m.file.items.iter().enumerate() {
                let Some(name) = it.name() else { continue };
                let path = format!("{}.{}", m.name, name.name);
                let text = src(comp, it.span);
                let base = |kind: &'static str, sym: SymRef, signature: String| Symbol {
                    path: path.clone(),
                    name: name.name.clone(),
                    kind,
                    module: m.name.clone(),
                    is_std: m.is_std,
                    is_pub: it.is_pub,
                    sym,
                    signature,
                    doc: it.doc.clone(),
                    effects: Vec::new(),
                    name_span: name.span,
                    item_span: Some(it.span),
                };
                match &it.kind {
                    ItemKind::Type(_) | ItemKind::Enum(_) => {
                        let Some(&a) = adt_by_qual.get(path.as_str()) else { continue };
                        let is_enum = matches!(it.kind, ItemKind::Enum(_));
                        let sig = if it.is_pub && !text.starts_with("pub") && !text.starts_with('@') { format!("pub {text}") } else { text.clone() };
                        syms.push(base(if is_enum { "enum" } else { "type" }, SymRef::Adt(a), sig));
                        if let ItemKind::Enum(e) = &it.kind {
                            for (vi, v) in e.variants.iter().enumerate() {
                                syms.push(Symbol {
                                    path: format!("{path}.{}", v.name.name),
                                    name: v.name.name.clone(),
                                    kind: "variant",
                                    module: m.name.clone(),
                                    is_std: m.is_std,
                                    is_pub: it.is_pub,
                                    sym: SymRef::Variant(a, vi as u32),
                                    signature: format!("{}.{}", name.name, one_line(&src(comp, v.span))),
                                    doc: None,
                                    effects: Vec::new(),
                                    name_span: v.name.span,
                                    item_span: None,
                                });
                            }
                        }
                    }
                    ItemKind::Const(_) => {
                        if let Some(c) = p.consts.iter().find(|c| c.module as usize == mi && c.item == ii) {
                            syms.push(base("const", SymRef::Const(c.id), one_line(&text)));
                        }
                    }
                    ItemKind::Interface(_) => {
                        let head = text.lines().next().unwrap_or("").to_string();
                        syms.push(base("interface", SymRef::Interface(mi as u32, ii), head.trim_end_matches('{').trim().to_string()));
                    }
                    _ => {}
                }
            }
        }
        let by_path = syms.iter().enumerate().map(|(i, s)| (s.path.clone(), i)).collect();
        let by_ref = syms.iter().enumerate().map(|(i, s)| (s.sym, i)).collect();
        Index { syms, by_path, by_ref }
    }

    pub fn get(&self, r: SymRef) -> Option<&Symbol> {
        self.by_ref.get(&r).map(|i| &self.syms[*i])
    }

    /// Find a symbol by full path, or by a unique dotted suffix (`fetch`,
    /// `weather.fetch`). App symbols win over std ones on a suffix match.
    pub fn lookup(&self, q: &str) -> Result<&Symbol, Vec<String>> {
        let q = q.trim();
        if let Some(i) = self.by_path.get(q) {
            return Ok(&self.syms[*i]);
        }
        let suffix = format!(".{q}");
        let matches: Vec<&Symbol> = self.syms.iter().filter(|s| s.path.ends_with(&suffix) || s.path == q).collect();
        let app: Vec<&Symbol> = matches.iter().copied().filter(|s| !s.is_std).collect();
        let pick = if app.is_empty() { matches } else { app };
        match pick.len() {
            1 => Ok(pick[0]),
            0 => {
                let last = q.rsplit('.').next().unwrap_or(q);
                let names: Vec<&str> = self.syms.iter().map(|s| s.name.as_str()).collect();
                let mut sugg: Vec<String> = Vec::new();
                if let Some(n) = aiol_diag::did_you_mean(last, names) {
                    sugg.extend(self.syms.iter().filter(|s| s.name == n).map(|s| s.path.clone()));
                }
                Err(sugg)
            }
            _ => Err(pick.iter().map(|s| s.path.clone()).collect()),
        }
    }

    pub fn symbol_json(&self, comp: &Compilation, s: &Symbol) -> Value {
        let loc = location(comp, s.name_span);
        json!({
            "path": s.path,
            "kind": s.kind,
            "signature": s.signature,
            "doc": s.doc,
            "effects": s.effects,
            "pub": s.is_pub,
            "std": s.is_std,
            "location": if s.is_std { Value::Null } else { loc.json() },
        })
    }
}

// ------------------------------------------------------------------ resolution of type paths

/// Per-module view of `use` declarations, for resolving type names written in annotations.
struct ModUses {
    aliases: HashMap<String, String>,
    imported: HashMap<String, String>,
}

fn mod_uses(m: &aiol_sema::Module) -> ModUses {
    let mut u = ModUses { aliases: HashMap::new(), imported: HashMap::new() };
    for it in &m.file.items {
        if let ItemKind::Use(ud) = &it.kind {
            let path: Vec<&str> = ud.path.iter().map(|i| i.name.as_str()).collect();
            let full = path.join(".");
            match &ud.items {
                Some(names) => {
                    for n in names {
                        u.imported.insert(n.name.clone(), full.clone());
                    }
                }
                None => {
                    if let Some(last) = path.last() {
                        u.aliases.insert(last.to_string(), full.clone());
                    }
                }
            }
        }
    }
    u
}

fn resolve_type_path(p: &Program, module: &str, uses: &ModUses, path: &[ast::Ident], quals: &HashMap<String, AdtId>) -> Option<AdtId> {
    match path {
        [n] => {
            let n = &n.name;
            quals
                .get(&format!("{module}.{n}"))
                .or_else(|| uses.imported.get(n).and_then(|m| quals.get(&format!("{m}.{n}"))))
                .or_else(|| quals.get(&format!("std.core.{n}")))
                .copied()
        }
        [alias, n] => uses.aliases.get(&alias.name).and_then(|m| quals.get(&format!("{m}.{}", n.name))).copied(),
        _ => {
            let _ = p;
            None
        }
    }
}

// ------------------------------------------------------------------ references

#[derive(Clone, Debug)]
pub struct Ref {
    pub target: SymRef,
    pub span: Span,
    /// call, value, type, construct, pattern
    pub kind: &'static str,
}

struct RefCollector<'a> {
    p: &'a Program,
    module: String,
    uses: ModUses,
    quals: &'a HashMap<String, AdtId>,
    out: Vec<Ref>,
}

fn callee_name_span(callee: &Expr) -> Span {
    match &callee.kind {
        ExprKind::Name(id) | ExprKind::ImplicitMember(id) => id.span,
        ExprKind::Field { name, .. } => name.span,
        _ => callee.span,
    }
}

impl<'a> walk::Visitor for RefCollector<'a> {
    fn expr(&mut self, e: &Expr) {
        let t = &self.p.tables;
        if let ExprKind::Call { callee, .. } = &e.kind {
            if let Some(ci) = t.calls.get(&e.id) {
                let sp = callee_name_span(callee);
                match &ci.callee {
                    Callee::Fn(f, _) | Callee::Method(f, _) => self.out.push(Ref { target: SymRef::Fn(*f), span: sp, kind: "call" }),
                    Callee::Variant(a, v, _) => {
                        self.out.push(Ref { target: SymRef::Variant(*a, *v), span: sp, kind: "construct" });
                    }
                    Callee::RefinedParse(a) => self.out.push(Ref { target: SymRef::Adt(*a), span: sp, kind: "call" }),
                    _ => {}
                }
            }
        }
        match t.res.get(&e.id) {
            Some(Res::Fn(f, _)) => self.out.push(Ref { target: SymRef::Fn(*f), span: callee_name_span(e), kind: "value" }),
            Some(Res::Const(c)) => self.out.push(Ref { target: SymRef::Const(*c), span: callee_name_span(e), kind: "value" }),
            Some(Res::Variant(a, v, _)) => self.out.push(Ref { target: SymRef::Variant(*a, *v), span: callee_name_span(e), kind: "value" }),
            Some(Res::Type(Ty::Adt(a, _))) => self.out.push(Ref { target: SymRef::Adt(*a), span: callee_name_span(e), kind: "type" }),
            _ => {}
        }
        if let (Some((a, _)), ExprKind::Record { path, .. }) = (t.record_adt.get(&e.id), &e.kind) {
            let sp = path.last().map(|i| i.span).unwrap_or(e.span);
            self.out.push(Ref { target: SymRef::Adt(*a), span: sp, kind: "construct" });
        }
    }
    fn pat(&mut self, p: &Pattern) {
        if let (Some(PatRes::Variant(a, v)), PatKind::Variant { path, .. }) = (self.p.tables.pats.get(&p.span), &p.kind) {
            let sp = path.last().map(|i| i.span).unwrap_or(p.span);
            self.out.push(Ref { target: SymRef::Variant(*a, *v), span: sp, kind: "pattern" });
        }
    }
    fn ty(&mut self, te: &TypeExpr) {
        if let TypeExprKind::Path { path, .. } = &te.kind {
            if let Some(a) = resolve_type_path(self.p, &self.module, &self.uses, path, self.quals) {
                let sp = path.last().map(|i| i.span).unwrap_or(te.span);
                self.out.push(Ref { target: SymRef::Adt(a), span: sp, kind: "type" });
            }
        }
    }
}

/// Every reference in one item.
pub fn item_refs(comp: &Compilation, module: usize, item: &ast::Item) -> Vec<Ref> {
    let p = prog(comp);
    let quals: HashMap<String, AdtId> = p.adts.iter().map(|a| (a.qual.clone(), a.id)).collect();
    let m = &p.modules[module];
    let mut c = RefCollector { p, module: m.name.clone(), uses: mod_uses(m), quals: &quals, out: Vec::new() };
    walk::item(&mut c, item);
    dedup(c.out)
}

fn dedup(mut v: Vec<Ref>) -> Vec<Ref> {
    let mut seen = HashSet::new();
    v.retain(|r| seen.insert((r.target, r.span.file, r.span.start)));
    v
}

/// Every reference in the package (std excluded).
pub fn all_refs(comp: &Compilation) -> Vec<Ref> {
    let p = prog(comp);
    let quals: HashMap<String, AdtId> = p.adts.iter().map(|a| (a.qual.clone(), a.id)).collect();
    let mut out = Vec::new();
    for m in p.modules.iter().filter(|m| !m.is_std) {
        let mut c = RefCollector { p, module: m.name.clone(), uses: mod_uses(m), quals: &quals, out: Vec::new() };
        for it in &m.file.items {
            walk::item(&mut c, it);
        }
        out.extend(c.out);
    }
    dedup(out)
}

/// References to `s`. For a type, references to its variants count too
/// (unless the type is already named, as in `Shape.Circle`).
pub fn references(comp: &Compilation, s: &Symbol) -> Vec<(Ref, Location)> {
    let all = all_refs(comp);
    let qualified: HashSet<(FileId, u32)> = all.iter().filter(|r| r.target == s.sym && r.kind == "type").map(|r| (r.span.file, r.span.end + 1)).collect();
    let mut v: Vec<(Ref, Location)> = all
        .into_iter()
        .filter(|r| !(matches!(r.target, SymRef::Variant(..)) && r.target != s.sym && qualified.contains(&(r.span.file, r.span.start))))
        .filter(|r| r.target == s.sym || matches!((r.target, s.sym), (SymRef::Variant(a, _), SymRef::Adt(b)) if a == b && r.kind != "pattern"))
        .map(|r| {
            let l = location(comp, r.span);
            (r, l)
        })
        .collect();
    v.sort_by(|a, b| (a.1.file.clone(), a.1.line, a.1.col).cmp(&(b.1.file.clone(), b.1.line, b.1.col)));
    v
}

/// Functions and tests that call `f`: (caller name, call location).
pub fn callers(comp: &Compilation, f: FnId) -> Vec<(String, Location)> {
    let p = prog(comp);
    let mut out = Vec::new();
    for g in &p.fns {
        if p.modules[g.module as usize].is_std {
            continue;
        }
        for (c, sp) in &g.calls {
            if *c == f {
                out.push((g.qual.clone(), location(comp, *sp)));
            }
        }
    }
    for t in &p.tests {
        if p.modules[t.module as usize].is_std {
            continue;
        }
        for (c, sp) in &t.calls {
            if *c == f {
                out.push((format!("test \"{}\"", t.name), location(comp, *sp)));
            }
        }
    }
    out.sort_by(|a, b| (a.1.file.clone(), a.1.line).cmp(&(b.1.file.clone(), b.1.line)));
    out.dedup_by(|a, b| a.0 == b.0 && a.1.line == b.1.line && a.1.file == b.1.file);
    out
}

// ------------------------------------------------------------------ context packs

fn item_source_with_doc(comp: &Compilation, span: Span) -> String {
    let f = comp.sources.get(span.file);
    let start = doc_start(&f.text, span.start as usize);
    let line_start = f.text[..start].rfind('\n').map_or(0, |i| i + 1);
    let indent = &f.text[line_start..start];
    let body = &f.text[start..span.end as usize];
    // Undo the indentation of methods inside `impl` blocks.
    if !indent.is_empty() && indent.chars().all(|c| c == ' ') {
        body.lines().map(|l| l.strip_prefix(indent).unwrap_or(l)).collect::<Vec<_>>().join("\n")
    } else {
        body.to_string()
    }
}

/// Start of the `///` doc comment block directly above `offset` (or `offset`).
pub fn doc_start(text: &str, offset: usize) -> usize {
    let mut start = offset;
    let mut line_start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    loop {
        if line_start == 0 {
            break;
        }
        let prev_end = line_start - 1;
        let prev_start = text[..prev_end].rfind('\n').map_or(0, |i| i + 1);
        let line = text[prev_start..prev_end].trim_start();
        if line.starts_with("///") {
            start = prev_start + (text[prev_start..prev_end].len() - line.len());
            line_start = prev_start;
        } else {
            break;
        }
    }
    start
}

fn ty_adts(t: &Ty, out: &mut Vec<AdtId>) {
    match t {
        Ty::Adt(a, args) => {
            out.push(*a);
            args.iter().for_each(|x| ty_adts(x, out));
        }
        Ty::Opt(x) | Ty::List(x) | Ty::Set(x) => ty_adts(x, out),
        Ty::Result(a, b) | Ty::Map(a, b) => {
            ty_adts(a, out);
            ty_adts(b, out);
        }
        Ty::Tuple(xs) | Ty::Union(xs) => xs.iter().for_each(|x| ty_adts(x, out)),
        Ty::Fn(ps, r) => {
            ps.iter().for_each(|x| ty_adts(x, out));
            ty_adts(r, out);
        }
        _ => {}
    }
}

struct Pack {
    out: String,
    used: usize,
    budget: usize,
    omitted: usize,
}

impl Pack {
    fn add(&mut self, s: &str) -> bool {
        let cost = s.len() / 4 + 1;
        if self.used + cost > self.budget && self.used > 0 {
            self.omitted += 1;
            return false;
        }
        self.used += cost;
        self.out.push_str(s);
        if !s.ends_with('\n') {
            self.out.push('\n');
        }
        true
    }

    /// A titled list: the title only when at least one entry fits.
    fn section(&mut self, title: &str, entries: Vec<String>) {
        let Some(first) = entries.first() else { return };
        let cost = (title.len() + first.len()) / 4 + 2;
        if self.used + cost > self.budget {
            self.omitted += entries.len();
            return;
        }
        self.add(title);
        for e in &entries {
            self.add(e);
        }
    }
}

/// The minimal context needed to edit `s`, within roughly `budget` tokens:
/// its source, what it uses (signatures only), who uses it and related tests.
pub fn context_pack(comp: &Compilation, idx: &Index, s: &Symbol, budget: usize) -> String {
    let p = prog(comp);
    let mut pk = Pack { out: String::new(), used: 0, budget, omitted: 0 };
    let module_idx = p.modules.iter().position(|m| m.name == s.module).unwrap_or(0);
    pk.add(&format!("# {} ({}, {})", s.path, s.kind, s.module));
    if let Some(sp) = s.item_span {
        pk.add(&item_source_with_doc(comp, sp));
    } else {
        pk.add(&s.signature);
    }
    // What the symbol uses.
    let mut used_fns: Vec<FnId> = Vec::new();
    let mut used_adts: Vec<AdtId> = Vec::new();
    let item = match s.sym {
        SymRef::Fn(f) => fn_item(p, f),
        _ => s.item_span.and_then(|sp| p.modules[module_idx].file.items.iter().find(|i| i.span == sp)),
    };
    if let SymRef::Fn(f) = s.sym {
        for (c, _) in &p.fns[f as usize].calls {
            if !used_fns.contains(c) && *c != f {
                used_fns.push(*c);
            }
        }
        let def = &p.fns[f as usize];
        for t in def.sig.params.iter().map(|p| &p.ty).chain(std::iter::once(&def.sig.ret)) {
            ty_adts(t, &mut used_adts);
        }
    }
    if let Some(it) = item {
        for r in item_refs(comp, module_idx, it) {
            match r.target {
                SymRef::Adt(a) | SymRef::Variant(a, _) => used_adts.push(a),
                SymRef::Fn(g) if !used_fns.contains(&g) && SymRef::Fn(g) != s.sym => used_fns.push(g),
                _ => {}
            }
        }
    }
    let mut seen = HashSet::new();
    used_adts.retain(|a| seen.insert(*a) && SymRef::Adt(*a) != s.sym);
    let mut lines = Vec::new();
    for a in &used_adts {
        if let Some(sym) = idx.get(SymRef::Adt(*a)) {
            lines.push(format!("// {}\n{}", if sym.is_std { call_form(sym) } else { sym.path.clone() }, sym.signature));
        }
    }
    for f in &used_fns {
        if let Some(sym) = idx.get(SymRef::Fn(*f)) {
            let name = if sym.is_std { call_form(sym) } else { sym.path.clone() };
            lines.push(format!("{}    // {name}", sym.signature));
        }
    }
    pk.section("\n# uses (signatures only)", lines);
    // Methods of a type.
    if let SymRef::Adt(a) = s.sym {
        let mut ms: Vec<&Symbol> = p.methods.iter().filter(|((o, _), _)| *o == Owner::Adt(a)).filter_map(|(_, f)| idx.get(SymRef::Fn(*f))).collect();
        ms.sort_by(|x, y| x.path.cmp(&y.path));
        pk.section("\n# methods", ms.iter().map(|m| format!("{}    // {}", m.signature, m.path)).collect());
    }
    // Who uses it.
    let users: Vec<String> = match s.sym {
        SymRef::Fn(f) => callers(comp, f).into_iter().map(|(who, l)| format!("{}  {}  // in {who}", l.short(), l.text)).collect(),
        _ => references(comp, s).into_iter().map(|(_, l)| format!("{}  {}", l.short(), l.text)).collect(),
    };
    pk.section(&format!("\n# used by ({} places)", users.len()), users);
    // Related tests.
    let mut tests = Vec::new();
    for t in &p.tests {
        if p.modules[t.module as usize].is_std {
            continue;
        }
        let item = &p.modules[t.module as usize].file.items[t.item];
        let direct = matches!(s.sym, SymRef::Fn(f) if t.calls.iter().any(|(c, _)| *c == f));
        let mentions = direct || item_refs(comp, t.module as usize, item).iter().any(|r| r.target == s.sym || matches!((r.target, s.sym), (SymRef::Variant(a, _), SymRef::Adt(b)) if a == b));
        if mentions {
            tests.push((t.name.clone(), location(comp, t.span), item.span));
        }
    }
    if let Some((name, loc, _)) = tests.first() {
        let title = format!("\n# tests ({})", tests.len());
        let short = format!("test \"{name}\"  // {}", loc.short());
        if pk.used + (title.len() + short.len()) / 4 + 2 > pk.budget {
            pk.omitted += tests.len();
        } else {
            pk.add(&title);
            for (name, loc, sp) in &tests {
                if !pk.add(&format!("// {}\n{}", loc.short(), item_source_with_doc(comp, *sp))) {
                    pk.omitted -= 1;
                    pk.add(&format!("test \"{name}\"  // {}", loc.short()));
                }
            }
        }
    }
    if pk.omitted > 0 {
        pk.out.push_str(&format!("\n# ({} more entries omitted for the token budget)\n", pk.omitted));
    }
    pk.out
}

// ------------------------------------------------------------------ symbol edits

pub struct Edit {
    pub file: FileId,
    pub path: std::path::PathBuf,
    pub new_text: String,
}

/// Replace the declaration of `s` with `new_src` (one item, same name and kind).
/// The new source is formatted; a missing doc comment keeps the old one.
pub fn replace_symbol(comp: &Compilation, s: &Symbol, new_src: &str) -> Result<Edit, String> {
    if s.is_std {
        return Err(format!("`{}` is part of the standard library and cannot be edited", s.path));
    }
    let Some(old_span) = s.item_span else {
        return Err(format!("`{}` is a {}; edit its enclosing declaration instead", s.path, s.kind));
    };
    let pr = aiol_syntax::parse_file(new_src, FileId(u32::MAX - 1), 0);
    if pr.diags.has_errors() {
        let msgs: Vec<String> = pr.diags.items.iter().filter(|d| d.is_error()).map(|d| format!("{}: {}", d.code, d.message)).collect();
        return Err(format!("the new source does not parse: {}", msgs.join("; ")));
    }
    let items: Vec<&ast::Item> = pr.file.items.iter().filter(|i| !matches!(i.kind, ItemKind::Use(_))).collect();
    if items.len() != 1 {
        return Err(format!("the new source must contain exactly one declaration, found {}", items.len()));
    }
    let new_item = items[0];
    let kind_ok = match (s.kind, &new_item.kind) {
        ("fn" | "method", ItemKind::Fn(_)) => true,
        ("type", ItemKind::Type(_)) | ("enum", ItemKind::Enum(_)) | ("const", ItemKind::Const(_)) | ("interface", ItemKind::Interface(_)) => true,
        ("type", ItemKind::Enum(_)) | ("enum", ItemKind::Type(_)) => true,
        _ => false,
    };
    if !kind_ok {
        return Err(format!("`{}` is a {}; the new source declares something else", s.path, s.kind));
    }
    let new_name = new_item.name().map(|n| n.name.clone()).unwrap_or_default();
    if new_name != s.name {
        return Err(format!("the new declaration is named `{new_name}`, expected `{}` (renaming is not done by edit: change the declaration and its references)", s.name));
    }
    let formatted = aiol_syntax::format_file(new_src, &pr.file);
    // Drop `use` lines the snippet may carry; keep the declaration (and its doc).
    let snippet: String = {
        let f = &formatted;
        let mut lines: Vec<&str> = f.lines().collect();
        while lines.first().map_or(false, |l| l.starts_with("use ") || l.trim().is_empty()) {
            lines.remove(0);
        }
        lines.join("\n")
    };
    let f = comp.sources.get(old_span.file);
    let text = &f.text;
    let has_new_doc = new_item.doc.is_some();
    let start = if has_new_doc { doc_start(text, old_span.start as usize) } else { old_span.start as usize };
    let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let indent: String = text[line_start..start].chars().take_while(|c| *c == ' ').collect();
    let indented = snippet
        .lines()
        .enumerate()
        .map(|(i, l)| if i == 0 || l.is_empty() { l.to_string() } else { format!("{indent}{l}") })
        .collect::<Vec<_>>()
        .join("\n");
    let mut out = String::with_capacity(text.len() + indented.len());
    out.push_str(&text[..start]);
    out.push_str(&indented);
    out.push_str(&text[old_span.end as usize..]);
    Ok(Edit { file: old_span.file, path: f.path.clone(), new_text: out })
}

// ------------------------------------------------------------------ std search

/// Words people use → what the standard library calls it. Entries with a
/// dot are call forms (`env.get`); others match names, owners and docs.
const SYNONYMS: &[(&str, &[&str])] = &[
    ("length", &["Str.char_count", "List.len", "Map.len", "Str.byte_len"]),
    ("size", &["List.len", "Map.len", "Set.len"]),
    ("count", &["List.count", "List.len", "Str.char_count"]),
    ("digit", &["Str.is_ascii_digit"]),
    ("digits", &["Str.is_ascii_digit"]),
    ("numeric", &["Str.is_ascii_digit"]),
    ("letter", &["Str.is_ascii_letter"]),
    ("alpha", &["Str.is_ascii_letter"]),
    ("alphabetic", &["Str.is_ascii_letter"]),
    ("alphanumeric", &["Str.is_ascii_letter", "Str.is_ascii_digit"]),
    ("character", &["Str.chars", "Str.char_count"]),
    ("char", &["Str.chars", "Str.char_count", "Str.code_points"]),
    ("number", &["Int", "Float", "Decimal"]),
    ("integer", &["Int"]),
    ("string", &["Str"]),
    ("text", &["Str"]),
    ("list", &["List"]),
    ("array", &["List"]),
    ("vector", &["List"]),
    ("dictionary", &["Map"]),
    ("dict", &["Map"]),
    ("hashmap", &["Map"]),
    ("optional", &["Opt"]),
    ("convert", &["Int.to_str", "Float.to_str", "Float.to_int", "Int.to_float", "Int.parse", "Float.parse"]),
    ("uppercase", &["Str.to_upper"]),
    ("upper", &["Str.to_upper"]),
    ("lowercase", &["Str.to_lower"]),
    ("lower", &["Str.to_lower"]),
    ("substring", &["Str.slice", "Str.contains", "Str.index_of"]),
    ("search", &["Str.index_of", "Str.contains", "List.find"]),
    ("concat", &["List.join"]),
    ("concatenate", &["List.join"]),
    ("file", &["fs.read_text", "fs.write_text", "fs.exists"]),
    ("disk", &["fs.read_text", "fs.write_text"]),
    ("read", &["fs.read_text", "io.read_all", "io.read_line", "storage.load"]),
    ("write", &["fs.write_text", "io.print", "io.eprint", "storage.save"]),
    ("persist", &["storage.save", "storage.load"]),
    ("localstorage", &["storage.save", "storage.load"]),
    ("http", &["http.get", "http.post"]),
    ("web", &["http.get", "http.post"]),
    ("request", &["http.get", "http.post"]),
    ("fetch", &["http.get"]),
    ("download", &["http.get"]),
    ("api", &["http.get", "http.post", "json.decode"]),
    ("url", &["Url", "Url.parse"]),
    ("json", &["json.decode", "json.encode"]),
    ("serialize", &["json.encode"]),
    ("deserialize", &["json.decode"]),
    ("random", &["rand.int", "rand.float"]),
    ("sleep", &["time.sleep_ms"]),
    ("wait", &["time.sleep_ms"]),
    ("delay", &["time.sleep_ms"]),
    ("pause", &["time.sleep_ms"]),
    ("time", &["time.now_ms"]),
    ("timestamp", &["time.now_ms"]),
    ("clock", &["time.now_ms"]),
    ("now", &["time.now_ms"]),
    ("sort", &["List.sorted", "List.sort", "List.sorted_by"]),
    ("order", &["List.sorted", "List.sorted_by"]),
    ("reverse", &["List.reversed"]),
    ("ord", &["Str.code_points"]),
    ("chr", &["Str.from_code_point"]),
    ("codepoint", &["Str.code_points", "Str.from_code_point"]),
    ("unicode", &["Str.code_points", "Str.from_code_point"]),
    ("ascii", &["Str.code_points", "Str.from_code_point", "Str.is_ascii_digit"]),
    ("rune", &["Str.code_points", "Str.chars"]),
    ("environment", &["env.get"]),
    ("variable", &["env.get"]),
    ("args", &["env.args"]),
    ("arguments", &["env.args"]),
    ("argument", &["env.args"]),
    ("argv", &["env.args"]),
    ("command", &["env.args"]),
    ("print", &["io.print", "io.eprint"]),
    ("output", &["io.print"]),
    ("log", &["io.print", "io.eprint"]),
    ("console", &["io.print", "io.read_line"]),
    ("stdout", &["io.print"]),
    ("stderr", &["io.eprint"]),
    ("error", &["io.eprint", "Result.map_err"]),
    ("input", &["io.read_all", "io.read_line"]),
    ("stdin", &["io.read_all", "io.read_line"]),
    ("all", &["io.read_all", "List.all"]),
    ("line", &["io.read_line", "Str.lines"]),
    ("unique", &["Set.from"]),
    ("duplicate", &["Set.from"]),
    ("dedupe", &["Set.from"]),
    ("distinct", &["Set.from"]),
    ("default", &["Result.unwrap_or", "Opt.ok_or"]),
    ("fallback", &["Result.unwrap_or"]),
    ("first", &["List.first", "List.find"]),
    ("last", &["List.last"]),
    ("append", &["List.push"]),
    ("add", &["List.push", "Map.insert", "Set.insert"]),
    ("put", &["Map.insert"]),
    ("delete", &["List.remove_at", "Map.remove", "Set.remove", "fs.remove"]),
    ("index", &["List.get", "List.index_of", "List.enumerate"]),
    ("sum", &["List.sum", "List.fold"]),
    ("total", &["List.sum", "List.fold"]),
    ("reduce", &["List.fold"]),
    ("accumulate", &["List.fold"]),
    ("maximum", &["List.max", "Int.max", "Float.max"]),
    ("minimum", &["List.min", "Int.min", "Float.min"]),
    ("biggest", &["List.max"]),
    ("largest", &["List.max"]),
    ("smallest", &["List.min"]),
    ("csv", &["Str.split", "Str.lines"]),
    ("tokenize", &["Str.words", "Str.split"]),
    ("whitespace", &["Str.words", "Str.trim"]),
    ("spaces", &["Str.words", "Str.trim"]),
    ("word", &["Str.words"]),
    ("traversal", &["fs.RelPath"]),
    ("sanitize", &["fs.RelPath"]),
    ("untrusted", &["fs.RelPath"]),
    ("safe", &["fs.RelPath"]),
    ("filename", &["fs.RelPath", "fs.read_text"]),
    ("directory", &["fs.list_dir", "fs.create_dir", "fs.is_dir", "fs.RelPath"]),
    ("folder", &["fs.list_dir", "fs.create_dir", "fs.is_dir", "fs.RelPath"]),
    ("mkdir", &["fs.create_dir"]),
    ("readdir", &["fs.list_dir"]),
    ("ls", &["fs.list_dir"]),
    ("rm", &["fs.remove"]),
    ("unlink", &["fs.remove"]),
    ("prefix", &["Str.strip_prefix", "Str.starts_with"]),
    ("suffix", &["Str.strip_suffix", "Str.ends_with"]),
    ("strip", &["Str.strip_prefix", "Str.strip_suffix", "Str.trim"]),
    ("pad", &["Str.pad_start", "Str.pad_end"]),
    ("padding", &["Str.pad_start", "Str.pad_end"]),
    ("align", &["Str.pad_start", "Str.pad_end"]),
    ("justify", &["Str.pad_start", "Str.pad_end"]),
    ("column", &["Str.pad_start", "Str.pad_end"]),
    ("width", &["Str.pad_start", "Str.pad_end", "Str.char_count"]),
    ("leading", &["Str.pad_start", "Str.trim_start"]),
    ("zeros", &["Str.pad_start"]),
    ("zero", &["Str.pad_start"]),
    ("round", &["Float.round", "Float.to_fixed", "Decimal.round", "Float.floor", "Float.ceil"]),
    ("decimals", &["Float.to_fixed", "Decimal.to_fixed"]),
    ("decimal", &["Decimal.parse", "Decimal.to_fixed", "Int.to_decimal"]),
    ("money", &["Decimal.parse", "Decimal.to_fixed", "Decimal.round"]),
    ("price", &["Decimal.parse", "Decimal.to_fixed"]),
    ("currency", &["Decimal.parse", "Decimal.to_fixed"]),
    ("cents", &["Decimal.round", "Decimal.to_fixed"]),
    ("exact", &["Decimal.parse"]),
    ("fixed", &["Float.to_fixed"]),
    ("format", &["Float.to_fixed", "Str.pad_start"]),
    ("precision", &["Float.to_fixed"]),
    ("exit", &["env.exit"]),
    ("quit", &["env.exit"]),
    ("status", &["env.exit"]),
    ("code", &["env.exit"]),
    ("absolute", &["Int.abs", "Float.abs"]),
    ("power", &["Int.pow"]),
    ("exponent", &["Int.pow"]),
    ("square", &["Float.sqrt"]),
    ("root", &["Float.sqrt"]),
    ("exists", &["fs.exists", "List.contains", "Map.contains_key"]),
    ("keys", &["Map.keys"]),
    ("key", &["Map.contains_key", "Map.get", "Map.keys"]),
    ("has", &["Map.contains_key", "List.contains", "Set.contains", "Str.contains"]),
    ("pairs", &["Map.entries", "List.zip", "List.enumerate"]),
    ("transform", &["List.map"]),
    ("each", &["List.map"]),
    ("select", &["List.filter"]),
    ("where", &["List.filter"]),
    ("flatten", &["List.flat_map"]),
    ("limit", &["List.take", "Int.clamp"]),
    ("head", &["List.take", "List.first"]),
    ("tail", &["List.skip", "List.last"]),
];

fn words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_alphanumeric() || c == '_' {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Rank standard library functions and types for a natural-language query.
/// Each query word scores through its best term (itself or a synonym); symbols
/// matching more of the words rank higher.
pub fn std_search<'a>(idx: &'a Index, query: &str, limit: usize) -> Vec<&'a Symbol> {
    const STOP: &[&str] = &["a", "an", "the", "of", "to", "in", "into", "from", "for", "by", "with", "and", "or", "on", "as", "is", "it", "how", "do", "i", "get_a"];
    let q: Vec<String> = words(&query.to_lowercase()).into_iter().filter(|w| !STOP.contains(&w.as_str())).collect();
    let groups: Vec<Vec<(String, u32, u32)>> = q
        .iter()
        .map(|w| {
            let mut g = vec![(w.clone(), 3, 0)];
            let mut forms: Vec<&str> = vec![w.as_str()];
            forms.extend(w.strip_suffix('s').filter(|s| s.len() > 2));
            forms.extend(w.strip_suffix("es").filter(|s| s.len() > 2));
            for f in &forms[1..] {
                g.push((f.to_string(), 3, 0));
            }
            for (k, vs) in SYNONYMS {
                if forms.contains(k) {
                    // Earlier synonyms are the likelier answer.
                    g.extend(vs.iter().enumerate().map(|(i, v)| (v.to_lowercase(), 2, 3u32.saturating_sub(i as u32))));
                }
            }
            g
        })
        .collect();
    let mut scored: Vec<(u32, &Symbol)> = Vec::new();
    for s in idx.syms.iter().filter(|s| s.is_std && s.is_pub && s.kind != "variant") {
        let name = s.name.to_lowercase();
        let path: Vec<String> = words(&call_form(s).to_lowercase());
        let owner: Vec<&String> = path.iter().take(path.len().saturating_sub(1)).collect();
        let doc: Vec<String> = words(&s.doc.clone().unwrap_or_default().to_lowercase());
        let term_score = |t: &str, w: u32| -> u32 {
            let mut sc = 0;
            if name == t {
                sc += 4 * w;
            } else if t.len() >= 4 && name.split('_').any(|p| p == t) {
                sc += 3 * w;
            } else if t.len() >= 4 && name.contains(t) {
                sc += 2 * w;
            }
            if owner.iter().any(|o| *o == t) {
                sc += 3 * w;
            }
            if t.len() >= 3 && doc.iter().any(|d| d == t || d.trim_end_matches('s') == t) {
                sc += w;
            }
            sc
        };
        let form = call_form(s).to_lowercase();
        let term_score = |t: &str, w: u32, bonus: u32| -> u32 {
            if t.contains('.') {
                return if form == t { 7 * w + bonus } else { 0 };
            }
            term_score(t, w)
        };
        let mut total = 0;
        let mut matched = 0;
        for g in &groups {
            let best = g.iter().map(|(t, w, b)| term_score(t, *w, *b)).max().unwrap_or(0);
            if best > 0 {
                matched += 1;
                total += best;
            }
        }
        if total > 0 {
            scored.push((total * matched, s));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.path.len().cmp(&b.1.path.len())).then(a.1.path.cmp(&b.1.path)));
    scored.into_iter().take(limit).map(|(_, s)| s).collect()
}

/// How a std symbol is called, for search results: `Str.trim`, `http.get`.
pub fn call_form(s: &Symbol) -> String {
    match s.path.strip_prefix("std.") {
        Some(rest) if !rest.starts_with("core.") => rest.to_string(),
        Some(rest) => rest.trim_start_matches("core.").to_string(),
        None => s.path.clone(),
    }
}

// ------------------------------------------------------------------ position queries (LSP)

/// What is at a source offset.
#[derive(Clone, Debug)]
pub enum AtPos {
    Sym(SymRef, Span),
    Local(aiol_sema::LocalId, Span),
}

struct PosFinder<'a> {
    p: &'a Program,
    offset: u32,
    file: FileId,
    best: Option<(u32, AtPos)>,
}

impl<'a> PosFinder<'a> {
    fn consider(&mut self, sp: Span, at: AtPos) {
        if sp.file == self.file && sp.start <= self.offset && self.offset <= sp.end {
            let len = sp.end - sp.start;
            if self.best.as_ref().map_or(true, |(l, _)| len <= *l) {
                self.best = Some((len, at));
            }
        }
    }
}

impl<'a> walk::Visitor for PosFinder<'a> {
    fn expr(&mut self, e: &Expr) {
        if e.span.file != self.file || e.span.start > self.offset || self.offset > e.span.end {
            return;
        }
        let t = &self.p.tables;
        if let Some(Res::Local(l)) = t.res.get(&e.id) {
            self.consider(e.span, AtPos::Local(*l, e.span));
        }
        if let ExprKind::Call { callee, .. } = &e.kind {
            if let Some(ci) = t.calls.get(&e.id) {
                let sp = callee_name_span(callee);
                match &ci.callee {
                    Callee::Fn(f, _) | Callee::Method(f, _) => self.consider(sp, AtPos::Sym(SymRef::Fn(*f), sp)),
                    Callee::Variant(a, v, _) => self.consider(sp, AtPos::Sym(SymRef::Variant(*a, *v), sp)),
                    _ => {}
                }
            }
        }
        match t.res.get(&e.id) {
            Some(Res::Fn(f, _)) => self.consider(callee_name_span(e), AtPos::Sym(SymRef::Fn(*f), e.span)),
            Some(Res::Const(c)) => self.consider(callee_name_span(e), AtPos::Sym(SymRef::Const(*c), e.span)),
            Some(Res::Variant(a, v, _)) => self.consider(callee_name_span(e), AtPos::Sym(SymRef::Variant(*a, *v), e.span)),
            Some(Res::Type(Ty::Adt(a, _))) => self.consider(e.span, AtPos::Sym(SymRef::Adt(*a), e.span)),
            _ => {}
        }
        if let (Some((a, _)), ExprKind::Record { path, .. }) = (t.record_adt.get(&e.id), &e.kind) {
            if let Some(last) = path.last() {
                self.consider(last.span, AtPos::Sym(SymRef::Adt(*a), last.span));
            }
        }
    }
    fn pat(&mut self, pt: &Pattern) {
        if let (Some(PatRes::Variant(a, v)), PatKind::Variant { path, .. }) = (self.p.tables.pats.get(&pt.span), &pt.kind) {
            if let Some(last) = path.last() {
                self.consider(last.span, AtPos::Sym(SymRef::Variant(*a, *v), last.span));
            }
        }
    }
    fn binding(&mut self, id: &ast::Ident) {
        if let Some(l) = self.p.tables.bindings.get(&id.span) {
            self.consider(id.span, AtPos::Local(*l, id.span));
        }
    }
}

/// The symbol or local at `offset` in `file`, including declaration names.
pub fn at_position(comp: &Compilation, idx: &Index, file: FileId, offset: u32) -> Option<AtPos> {
    let p = prog(comp);
    let mut f = PosFinder { p, offset, file, best: None };
    for s in idx.syms.iter().filter(|s| s.name_span.file == file) {
        f.consider(s.name_span, AtPos::Sym(s.sym, s.name_span));
    }
    let quals: HashMap<String, AdtId> = p.adts.iter().map(|a| (a.qual.clone(), a.id)).collect();
    for (mi, m) in p.modules.iter().enumerate() {
        if m.file.file != file {
            continue;
        }
        for it in &m.file.items {
            if it.span.start <= offset && offset <= it.span.end {
                walk::item(&mut f, it);
                for r in item_refs(comp, mi, it) {
                    if r.kind == "type" {
                        f.consider(r.span, AtPos::Sym(r.target, r.span));
                    }
                }
            }
        }
    }
    let _ = quals;
    f.best.map(|(_, a)| a)
}

/// Hover text for what is at a position.
pub fn hover(comp: &Compilation, idx: &Index, at: &AtPos) -> Option<String> {
    let p = prog(comp);
    match at {
        AtPos::Sym(r, _) => {
            let s = idx.get(*r)?;
            let mut out = format!("```aiol\n{}\n```", s.signature);
            if !s.effects.is_empty() {
                out.push_str(&format!("\n\neffects: `{}`", s.effects.join(", ")));
            }
            if let Some(d) = &s.doc {
                out.push_str(&format!("\n\n{d}"));
            }
            out.push_str(&format!("\n\n`{}`", s.path));
            Some(out)
        }
        AtPos::Local(l, _) => {
            let d = p.tables.locals.get(*l as usize)?;
            let kw = if d.mutable { "var" } else { "let" };
            Some(format!("```aiol\n{kw} {}: {}\n```", d.name, p.show_ty(&d.ty)))
        }
    }
}

/// Definition site of what is at a position.
pub fn definition(comp: &Compilation, idx: &Index, at: &AtPos) -> Option<Span> {
    let p = prog(comp);
    match at {
        AtPos::Sym(r, _) => idx.get(*r).filter(|s| !s.is_std).map(|s| s.name_span),
        AtPos::Local(l, _) => p.tables.locals.get(*l as usize).map(|d| d.span),
    }
}

struct LocalUses<'a> {
    p: &'a Program,
    l: aiol_sema::LocalId,
    out: Vec<Span>,
}

impl<'a> walk::Visitor for LocalUses<'a> {
    fn expr(&mut self, e: &Expr) {
        if matches!(self.p.tables.res.get(&e.id), Some(Res::Local(l)) if *l == self.l) {
            self.out.push(e.span);
        }
    }
}

/// Every use of a local variable (its declaration excluded).
pub fn local_uses(comp: &Compilation, l: aiol_sema::LocalId) -> Vec<Span> {
    let p = prog(comp);
    let Some(d) = p.tables.locals.get(l as usize) else { return Vec::new() };
    let mut v = LocalUses { p, l, out: Vec::new() };
    for m in p.modules.iter().filter(|m| m.file.file == d.span.file) {
        for it in m.file.items.iter().filter(|it| it.span.start <= d.span.start && d.span.end <= it.span.end) {
            walk::item(&mut v, it);
        }
    }
    v.out.sort_by_key(|s| s.start);
    v.out
}

// ------------------------------------------------------------------ std reference (LLM card)

/// A declaration on one line: record fields and variants joined with `, `.
fn compact_decl(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('@') && !l.starts_with("//")).collect();
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            let prev = lines[i - 1];
            if !(prev.ends_with('{') || l.starts_with('}') || prev.ends_with(',')) {
                out.push(',');
            }
            out.push(' ');
        }
        out.push_str(l);
    }
    out.trim_start_matches("pub ").to_string()
}

/// `fn split(self, sep: Str) -> List<Str>` → `split(sep: Str) -> List<Str>`;
/// `*` marks methods that change the receiver.
fn short_sig(sig: &str, owner: Option<&str>) -> String {
    let s = one_line(sig);
    let s = s.trim_start_matches("pub ").trim_start_matches("fn ");
    let mutates = s.contains("(mut self");
    let is_method = s.contains("(self") || mutates;
    let s = s.replacen("(mut self, ", "(", 1).replacen("(mut self)", "()", 1).replacen("(self, ", "(", 1).replacen("(self)", "()", 1);
    match (owner, is_method) {
        (Some(o), false) => format!("{o}.{s}"),
        _ if mutates => format!("mut {s}"),
        _ => s,
    }
}

/// The card's form of a signature (docs/06-token-budget.md, T10): parameter names only, no
/// `()` on a method without arguments, no type parameters on methods, and no return type when
/// it is `Bool`, `Int`, `()` or the receiver's own type. `T?`, `Result` and other types stay.
/// `split(sep) -> List<Str>`, `mut pop -> T?`, `Int.parse(text) -> Result<Int, ParseError>`.
fn card_sig(sig: &str, owner: Option<&str>) -> String {
    let s = one_line(sig);
    let s = s.split(" uses ").next().unwrap_or("").split(" requires ").next().unwrap_or("");
    let s = s.trim_start_matches("pub ").trim_start_matches("fn ");
    let Some(open) = s.find('(') else { return s.to_string() };
    let mut depth = 0;
    let mut close = s.len();
    let mut params = Vec::new();
    let mut start = open + 1;
    for (i, c) in s.char_indices().skip(open) {
        match c {
            '(' | '<' | '[' | '{' => depth += 1,
            ')' | '>' | ']' | '}' if !(c == '>' && s[..i].ends_with('-')) => {
                depth -= 1;
                if depth == 0 {
                    params.push(&s[start..i]);
                    close = i;
                    break;
                }
            }
            ',' if depth == 1 => {
                params.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    let (name, generics) = match s[..open].find('<') {
        Some(g) => (&s[..g], &s[g..open]),
        None => (&s[..open], ""),
    };
    let ret = s[close + 1..].trim().strip_prefix("->").map(str::trim).unwrap_or("()");
    let mutates = params.first().is_some_and(|p| p.trim() == "mut self");
    let is_method = params.first().is_some_and(|p| matches!(p.trim(), "self" | "mut self"));
    let names: Vec<&str> = params
        .iter()
        .skip(is_method as usize)
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(|p| p.split(':').next().unwrap_or(p).trim())
        .collect();
    let own = match owner {
        Some("List") => "List<T>",
        Some("Map") => "Map<K, V>",
        Some("Set") => "Set<T>",
        Some("T?") => "T?",
        Some("Result") => "Result<T, E>",
        Some(o) => o,
        None => "",
    };
    let mut out = String::new();
    if mutates {
        out.push_str("mut ");
    }
    match (owner, is_method) {
        (Some(o), false) => out.push_str(&format!("{o}.{name}{generics}({})", names.join(", "))),
        (None, _) => out.push_str(&format!("{name}{generics}({})", names.join(", "))),
        _ if names.is_empty() => out.push_str(name),
        _ => out.push_str(&format!("{name}({})", names.join(", "))),
    }
    if !matches!(ret, "Bool" | "Int" | "()") && ret != own {
        out.push_str(&format!(" -> {ret}"));
    }
    out
}

/// Which part of the standard library [`std_reference`] shows.
#[derive(Clone, Copy, PartialEq)]
pub enum StdView<'a> {
    /// Everything: `aiol spec std`.
    Full,
    /// The LLM card: everything but [`ON_DEMAND`], which one line names.
    Card,
    /// One module (`http`) or type (`Url`): `aiol spec std <name>`.
    Only(&'a str),
}

/// Modules and types the card only names (docs/06-token-budget.md, T3): no benchmark
/// program used them (0 of 36), and an agent that needs one runs `aiol spec std <name>`.
pub const ON_DEMAND: &[&str] = &["std.http", "std.time", "std.rand", "std.storage", "std.ui", "Url", "FakeNet", "Bytes"];

/// Functions of a shown module that the card leaves out, for the same reason: binary standard
/// input and output. `aiol spec std io` lists them.
const ON_DEMAND_FNS: &[&str] = &["std.io.read_all_bytes", "std.io.write_bytes"];

/// The standard library as a compact reference, generated from `std/*.aiol`.
/// `StdView::Card` is the "Standard library" section of the LLM card.
pub fn std_reference(idx: &Index, view: StdView) -> String {
    let shows = |name: &str| match view {
        StdView::Full => true,
        StdView::Card => !ON_DEMAND.contains(&name),
        StdView::Only(n) => name == n || name.strip_prefix("std.") == Some(n),
    };
    let mut out = String::new();
    if view == StdView::Card {
        out.push_str("Short signatures: parameter names only, no `()` on a method without arguments, and no return type when it is `Bool`, `Int`, `()` or the receiver's own type.\n");
    }
    fn emit(out: &mut String, head: &str, items: Vec<String>) {
        let width = 100;
        let pad = " ".repeat(head.len() + 1);
        let mut line = format!("{head} ");
        let mut first = true;
        for it in items {
            if !first && line.len() + it.len() + 3 > width {
                out.push_str(line.trim_end());
                out.push('\n');
                line = pad.clone();
                first = true;
            }
            if !first {
                line.push_str(" · ");
            }
            line.push_str(&it);
            first = false;
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    // Methods of core types, in std.core order.
    let core: Vec<&Symbol> = idx.syms.iter().filter(|s| s.is_std && s.is_pub && s.module == "std.core").collect();
    let mut owners: Vec<String> = Vec::new();
    let owner_of = |s: &Symbol| s.path.rsplit_once('.').map(|(o, _)| o.trim_start_matches("std.core.").to_string()).unwrap_or_default();
    for s in core.iter().filter(|s| s.kind == "method") {
        let o = owner_of(s);
        if !owners.contains(&o) {
            owners.push(o);
        }
    }
    // Built-in types first (Int, Float, Str, collections), then library types.
    let builtin = ["Int", "Float", "Decimal", "Str", "List", "Map", "Set", "Opt", "Result"];
    owners.sort_by_key(|o| builtin.iter().position(|b| b == o).unwrap_or(builtin.len()));
    let head_w = owners.iter().map(|o| o.len()).max().unwrap_or(4).max(8) + 1;
    for o in owners.iter().filter(|o| shows(o)) {
        let shown = if o == "Opt" { "T?" } else { o.as_str() };
        let items: Vec<String> = core
            .iter()
            .filter(|s| s.kind == "method" && owner_of(s) == *o)
            .map(|s| if view == StdView::Card { card_sig(&s.signature, Some(shown)) } else { short_sig(&s.signature, Some(shown)) })
            .collect();
        emit(&mut out, &format!("{:<head_w$}", format!("{shown}:")), items);
    }
    let types: Vec<String> = core.iter().filter(|s| matches!(s.kind, "type" | "enum") && !s.signature.contains("Opaque")).map(|s| compact_decl(&s.signature)).collect();
    if !types.is_empty() && !matches!(view, StdView::Only(_)) {
        emit(&mut out, &format!("{:<head_w$}", "types:"), types);
    }
    // Modules.
    let mut mods: Vec<&str> = idx.syms.iter().filter(|s| s.is_std && s.module != "std.core").map(|s| s.module.as_str()).collect();
    mods.dedup();
    let mut seen = HashSet::new();
    mods.retain(|m| seen.insert(*m));
    let mut on_demand = Vec::new();
    for m in mods {
        let syms: Vec<&Symbol> = idx.syms.iter().filter(|s| s.module == m && s.is_pub && s.kind != "variant").collect();
        if !shows(m) {
            if view == StdView::Card {
                let fns: Vec<&str> = syms.iter().filter(|s| s.kind == "fn").map(|s| s.name.as_str()).collect();
                let effects: BTreeSet<&str> = syms.iter().flat_map(|s| s.effects.iter().map(String::as_str)).collect();
                let uses = if effects.is_empty() { String::new() } else { format!(", uses {}", effects.into_iter().collect::<Vec<_>>().join(" ")) };
                on_demand.push(format!("{} ({}{uses})", m.trim_start_matches("std."), fns.join("/")));
            }
            continue;
        }
        let effects: BTreeSet<&str> = syms.iter().flat_map(|s| s.effects.iter().map(String::as_str)).collect();
        let short = m.trim_start_matches("std.");
        let sig = |s: &Symbol, owner: Option<&str>| if view == StdView::Card { card_sig(&s.signature, owner) } else { short_sig(&s.signature, owner) };
        // Views are imported by name (`use std.ui.{Column}`), so they show without the module.
        let mut items: Vec<String> = syms
            .iter()
            .filter(|s| s.kind == "fn" && !(view == StdView::Card && ON_DEMAND_FNS.contains(&s.path.as_str())))
            .map(|s| {
                let one = sig(s, None);
                let one = one.split(" uses ").next().unwrap_or("");
                match one.strip_prefix("view ") {
                    Some(v) => v.to_string(),
                    None => format!("{short}.{one}"),
                }
            })
            .collect();
        let has_views = syms.iter().any(|s| s.kind == "fn" && sig(s, None).starts_with("view "));
        items.extend(syms.iter().filter(|s| matches!(s.kind, "type" | "enum")).map(|s| {
            let d = compact_decl(&s.signature);
            // A long validation rule costs tokens; its doc comment and `aiol query` explain it.
            let d = match d.split_once(" where ") {
                Some((head, rule)) if rule.len() > 40 => format!("{head} where … (`{}.parse(s)`)", s.name),
                _ => d,
            };
            d.replacen("type ", &format!("type {short}."), 1).replacen("enum ", &format!("enum {short}."), 1)
        }));
        items.extend(syms.iter().filter(|s| s.kind == "method").map(|s| {
            let owner = s.path.rsplit('.').nth(1).unwrap_or("");
            format!("{owner}.{}", sig(s, Some(owner)))
        }));
        let head = if has_views {
            format!("use {m}.{{Column, Text}}  (views, imported by name)")
        } else if effects.is_empty() {
            format!("use {m}")
        } else {
            format!("use {m}  (uses {})", effects.into_iter().collect::<Vec<_>>().join(", "))
        };
        out.push_str(&head);
        out.push('\n');
        emit(&mut out, "   ", items);
    }
    if let StdView::Only(n) = view {
        // An on-demand module or core type is read when it is needed: its doc comments come with it.
        let module = if n.starts_with("std.") { n.to_string() } else { format!("std.{n}") };
        let methods = format!("std.core.{n}.");
        let docs: Vec<String> = idx
            .syms
            .iter()
            .filter(|s| s.is_std && s.is_pub && (s.module == module || s.kind == "method" && s.module == "std.core" && (s.path.starts_with(&methods) || s.path.starts_with(&methods["std.core.".len()..]))) && !s.kind.contains("variant") && !s.kind.contains("field"))
            .filter_map(|s| s.doc.as_deref().map(|d| format!("  {}: {}\n", s.path.strip_prefix("std.core.").or(s.path.strip_prefix("std.")).unwrap_or(&s.path), one_line(d))))
            .collect();
        if !docs.is_empty() {
            out.push_str("Behavior (from the doc comments):\n");
            out.extend(docs);
        }
        return out;
    }
    if view == StdView::Card {
        on_demand.extend(ON_DEMAND.iter().filter(|n| !n.starts_with("std.")).map(|n| n.to_string()));
        out.push_str(&format!("Also in std, listed by `aiol spec std <name>`: {}\n", on_demand.join(" · ")));
    }
    // What agents looked up most in benchmark runs: their doc comments, so they need no lookup.
    out.push_str("Behavior (from the doc comments):\n");
    for name in CARD_NOTES {
        let paths = [name.to_string(), format!("std.{name}"), format!("std.core.{name}")];
        let sym = idx.syms.iter().find(|s| s.is_std && paths.contains(&s.path)).unwrap_or_else(|| panic!("CARD_NOTES names `{name}`, which std does not have"));
        let doc = sym.doc.as_deref().unwrap_or_else(|| panic!("`{name}` has no doc comment"));
        out.push_str(&format!("  {name}: {}\n", one_line(doc)));
    }
    out.push_str("`mut` = changes the receiver (call it on a `var`). This is all of std: `aiol query <Type.method>` adds only the doc comment, `aiol std search \"<need>\"` finds a function by what it does.\n");
    out
}

/// Functions whose doc comment the card shows in full: the ones agents queried most.
const CARD_NOTES: &[&str] = &[
    "Int.parse",
    "Decimal.parse",
    "Decimal.round",
    "Decimal.to_fixed",
    "Str.is_ascii_digit",
    "Str.split",
    "Str.lines",
    "Str.words",
    "Str.trim",
    "Str.chars",
    "List.sorted_by",
    "io.read_line",
    "fs.write_text",
    "io.read_all",
    "env.args",
    "env.exit",
];

/// Where a language keyword is explained (`aiol query task` finds no symbol).
pub fn keyword_guide(word: &str) -> Option<&'static str> {
    match word {
        "view" | "state" | "task" | "bind" | "Binding" => Some("Views, `state`, `task` and `bind` are in the UI guide: `aiol spec ui`."),
        "fn" | "let" | "var" | "match" | "if" | "for" | "while" | "loop" | "type" | "enum" | "impl" | "interface" | "uses" | "test" | "expect" | "use" | "pub" | "const" => {
            Some("The language card explains it: `aiol spec`.")
        }
        _ => None,
    }
}

/// What to read instead, for a word that is not a diagnostic code.
pub fn guide_for(word: &str) -> String {
    match keyword_guide(word) {
        Some(g) => g.to_string(),
        None => format!("For a std name: `aiol query {word}`; to search std: `aiol std search {word}`; the language: `aiol spec`; views: `aiol spec ui`."),
    }
}
