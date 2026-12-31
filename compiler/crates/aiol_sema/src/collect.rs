//! Item collection: module scopes, imports, ADTs, function signatures.

use crate::program::*;
use crate::ty::*;
use crate::Sema;
use aiol_diag::{did_you_mean, Diagnostic, Edit, Fix, Span};
use aiol_syntax::ast::{self, is_pascal, ItemKind, TypeExprKind};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub enum ValueItem {
    Fn(FnId),
    Const(ConstId),
}

#[derive(Clone, Debug)]
pub enum TypeItem {
    Adt(AdtId),
    Alias(Ty),
    Interface(usize, usize), // module, item
}

#[derive(Default, Clone, Debug)]
pub struct ModScope {
    pub values: HashMap<String, ValueItem>,
    pub types: HashMap<String, TypeItem>,
    pub value_pub: HashMap<String, bool>,
    pub type_pub: HashMap<String, bool>,
    pub mod_aliases: HashMap<String, (ModId, Span)>,
    pub imported_types: HashMap<String, TypeItem>,
}

pub fn is_snake(s: &str) -> bool {
    !s.is_ascii() || s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}
pub fn is_pascal_case(s: &str) -> bool {
    !s.is_ascii() || (s.chars().next().map_or(false, |c| c.is_ascii_uppercase()) && !s.contains('_'))
}
pub fn is_screaming(s: &str) -> bool {
    !s.is_ascii() || s.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}
pub fn to_snake(s: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if c.is_uppercase() {
            if i > 0 && chars[i - 1] != '_' && (chars[i - 1].is_lowercase() || chars.get(i + 1).map_or(false, |n| n.is_lowercase())) {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(*c);
        }
    }
    out
}
pub fn to_pascal(s: &str) -> String {
    s.split('_')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut cs = p.chars();
            match cs.next() {
                Some(f) => f.to_uppercase().collect::<String>() + cs.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

pub(crate) enum NameKind {
    Type,
    Value,
    Const,
}

impl Sema {
    pub(crate) fn check_name(&mut self, ident: &ast::Ident, kind: NameKind, what: &str) {
        if ident.name == "_" || ident.name.starts_with('_') && matches!(kind, NameKind::Value) {
            return;
        }
        let (ok, fixed, rule) = match kind {
            NameKind::Type => (is_pascal_case(&ident.name), to_pascal(&to_snake(&ident.name)), "PascalCase"),
            NameKind::Value => (is_snake(&ident.name), to_snake(&ident.name), "snake_case"),
            NameKind::Const => (is_screaming(&ident.name), to_snake(&ident.name).to_uppercase(), "SCREAMING_SNAKE_CASE"),
        };
        if !ok {
            self.diags.push(
                Diagnostic::error("E1005", ident.span, format!("{what} `{}` must be {rule}", ident.name))
                    .fix(Fix::manual(format!("Rename to `{fixed}` (update all uses)"), vec![Edit { span: ident.span, replacement: fixed }])),
            );
        }
    }

    pub(crate) fn collect(&mut self) {
        let nmods = self.prog.modules.len();
        self.scopes = vec![ModScope::default(); nmods];
        // Pass 1: declare names.
        for m in 0..nmods {
            let items_len = self.prog.modules[m].file.items.len();
            for i in 0..items_len {
                self.declare_item(m as ModId, i);
            }
        }
        // Pass 2: imports.
        for m in 0..nmods {
            self.resolve_imports(m as ModId);
        }
        self.check_cycles();
        // Pass 3: ADT bodies and aliases.
        for m in 0..nmods {
            let items_len = self.prog.modules[m].file.items.len();
            for i in 0..items_len {
                self.define_adt(m as ModId, i);
            }
        }
        // Pass 4: function signatures, consts, impls, tests.
        for m in 0..nmods {
            let items_len = self.prog.modules[m].file.items.len();
            for i in 0..items_len {
                self.define_item_sig(m as ModId, i);
            }
        }
        for m in 0..nmods {
            let items_len = self.prog.modules[m].file.items.len();
            for i in 0..items_len {
                self.define_impl(m as ModId, i);
            }
        }
        // Entry point.
        for (mi, m) in self.prog.modules.iter().enumerate() {
            if m.name == "app.main" {
                if let Some(ValueItem::Fn(f)) = self.scopes[mi].values.get("main") {
                    self.prog.main = Some(*f);
                } else if let Some(ValueItem::Fn(f)) = self.scopes[mi].values.get("Main") {
                    if self.prog.fns[*f as usize].is_view {
                        self.prog.main = Some(*f);
                        self.prog.main_view = true;
                    }
                }
            }
        }
        // Well-known std types.
        let find = |s: &Sema, module: &str, name: &str| -> Option<AdtId> {
            let mi = s.prog.modules.iter().position(|m| m.name == module)?;
            match s.scopes[mi].types.get(name)? {
                TypeItem::Adt(a) => Some(*a),
                _ => None,
            }
        };
        self.prog.known.url = find(self, "std.core", "Url");
        self.prog.known.net_provider = find(self, "std.core", "NetProvider");
        self.prog.known.validation_error = find(self, "std.core", "ValidationError");
        self.prog.known.binding = find(self, "std.ui", "Binding");
        self.prog.known.parse_error = find(self, "std.core", "ParseError");
    }

    fn declare_item(&mut self, m: ModId, i: usize) {
        let module = &self.prog.modules[m as usize];
        let is_std = module.is_std;
        let item = module.file.items[i].clone();
        let mname = module.name.clone();
        let declare_value = |s: &mut Sema, name: &ast::Ident, v: ValueItem, is_pub: bool| {
            let scope = &mut s.scopes[m as usize];
            if scope.values.contains_key(&name.name) || scope.types.contains_key(&name.name) {
                s.diags.push(
                    Diagnostic::error("E1007", name.span, format!("`{}` is defined more than once in this module", name.name))
                        .help("AIOL has no function overloading; use default parameter values or a different name"),
                );
                return;
            }
            scope.values.insert(name.name.clone(), v);
            scope.value_pub.insert(name.name.clone(), is_pub);
        };
        match &item.kind {
            ItemKind::Type(t) => {
                self.check_name(&t.name, NameKind::Type, "type");
                let id = self.prog.adts.len() as AdtId;
                let generics = t.generics.iter().map(|g| GenericDef { name: g.name.name.clone(), bounds: Vec::new() }).collect();
                let derives = item.attrs.iter().filter(|a| a.name.name == "derive").flat_map(|a| a.args.iter().map(|x| x.name.clone())).collect();
                let kind = match &t.body {
                    ast::TypeBody::Alias(te) if is_std && matches!(&te.kind, TypeExprKind::Path { path, .. } if path.len() == 1 && path[0].name == "Opaque") => AdtKind::Opaque,
                    ast::TypeBody::Alias(_) if t.where_clause.is_none() => {
                        // Plain alias: resolved in pass 3.
                        if self.scopes[m as usize].types.contains_key(&t.name.name) {
                            self.diags.push(Diagnostic::error("E1007", t.name.span, format!("`{}` is defined more than once", t.name.name)));
                            return;
                        }
                        self.scopes[m as usize].types.insert(t.name.name.clone(), TypeItem::Alias(Ty::Error));
                        self.scopes[m as usize].type_pub.insert(t.name.name.clone(), item.is_pub);
                        return;
                    }
                    ast::TypeBody::Alias(_) => AdtKind::Refined { base: Ty::Error, pred: t.where_clause.as_ref().map(|w| w.id) },
                    ast::TypeBody::Record(..) => AdtKind::Record(Vec::new()),
                };
                if self.scopes[m as usize].types.contains_key(&t.name.name) {
                    self.diags.push(Diagnostic::error("E1007", t.name.span, format!("`{}` is defined more than once", t.name.name)));
                    return;
                }
                self.prog.adts.push(AdtDef {
                    id,
                    name: t.name.name.clone(),
                    qual: format!("{mname}.{}", t.name.name),
                    module: m,
                    generics,
                    kind,
                    derives,
                    is_pub: item.is_pub,
                    span: t.name.span,
                });
                self.scopes[m as usize].types.insert(t.name.name.clone(), TypeItem::Adt(id));
                self.scopes[m as usize].type_pub.insert(t.name.name.clone(), item.is_pub);
            }
            ItemKind::Enum(e) => {
                self.check_name(&e.name, NameKind::Type, "enum");
                for v in &e.variants {
                    self.check_name(&v.name, NameKind::Type, "variant");
                }
                if self.scopes[m as usize].types.contains_key(&e.name.name) {
                    self.diags.push(Diagnostic::error("E1007", e.name.span, format!("`{}` is defined more than once", e.name.name)));
                    return;
                }
                let id = self.prog.adts.len() as AdtId;
                let derives = item.attrs.iter().filter(|a| a.name.name == "derive").flat_map(|a| a.args.iter().map(|x| x.name.clone())).collect();
                self.prog.adts.push(AdtDef {
                    id,
                    name: e.name.name.clone(),
                    qual: format!("{mname}.{}", e.name.name),
                    module: m,
                    generics: e.generics.iter().map(|g| GenericDef { name: g.name.name.clone(), bounds: Vec::new() }).collect(),
                    kind: AdtKind::Enum(Vec::new()),
                    derives,
                    is_pub: item.is_pub,
                    span: e.name.span,
                });
                self.scopes[m as usize].types.insert(e.name.name.clone(), TypeItem::Adt(id));
                self.scopes[m as usize].type_pub.insert(e.name.name.clone(), item.is_pub);
            }
            ItemKind::Interface(iface) => {
                self.check_name(&iface.name, NameKind::Type, "interface");
                self.scopes[m as usize].types.insert(iface.name.name.clone(), TypeItem::Interface(m as usize, i));
                self.scopes[m as usize].type_pub.insert(iface.name.name.clone(), item.is_pub);
            }
            ItemKind::Fn(f) => {
                self.check_name(&f.sig.name, NameKind::Value, "function");
                let id = self.new_fn(m, &f.sig, item.is_pub, None, None, DeclRef::Item(m, i), &mname);
                declare_value(self, &f.sig.name, ValueItem::Fn(id), item.is_pub);
            }
            ItemKind::Extern(e) => {
                self.check_name(&e.sig.name, if e.view { NameKind::Type } else { NameKind::Value }, if e.view { "view" } else { "function" });
                let id = self.new_fn(m, &e.sig, item.is_pub, None, Some(e.abi.clone()), DeclRef::Item(m, i), &mname);
                self.prog.fns[id as usize].reflect = item.has_attr("reflect");
                self.prog.fns[id as usize].is_view = e.view;
                declare_value(self, &e.sig.name, ValueItem::Fn(id), item.is_pub);
            }
            ItemKind::Const(c) => {
                self.check_name(&c.name, NameKind::Const, "constant");
                let id = self.prog.consts.len() as ConstId;
                self.prog.consts.push(ConstDef {
                    id,
                    name: c.name.name.clone(),
                    qual: format!("{mname}.{}", c.name.name),
                    module: m,
                    ty: Ty::Error,
                    value: c.value.id,
                    item: i,
                    is_pub: item.is_pub,
                });
                declare_value(self, &c.name, ValueItem::Const(id), item.is_pub);
            }
            ItemKind::Test(t) => {
                self.prog.tests.push(TestDef {
                    name: t.name.clone(),
                    module: m,
                    item: i,
                    span: t.name_span,
                    direct_effects: Vec::new(),
                    calls: Vec::new(),
                    may_suspend: false,
                    params: Vec::new(),
                    effects: Default::default(),
                });
            }
            ItemKind::View(v) => {
                self.check_name(&v.sig.name, NameKind::Type, "view");
                let id = self.new_fn(m, &v.sig, item.is_pub, None, None, DeclRef::Item(m, i), &mname);
                let fd = &mut self.prog.fns[id as usize];
                fd.is_view = true;
                // A view returns nothing: never inferred.
                fd.has_ret_annotation = true;
                declare_value(self, &v.sig.name, ValueItem::Fn(id), item.is_pub);
            }
            ItemKind::Actor(a) => {
                self.diags.push(Diagnostic::error("E9001", a.name.span, "actors are not implemented yet"));
            }
            ItemKind::Use(_) | ItemKind::Impl(_) => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn new_fn(&mut self, m: ModId, sig: &ast::FnSig, is_pub: bool, owner: Option<(Owner, String)>, abi: Option<String>, decl: DeclRef, mname: &str) -> FnId {
        let id = self.prog.fns.len() as FnId;
        let qual = match &owner {
            Some((_, oname)) => format!("{oname}.{}", sig.name.name),
            None => format!("{mname}.{}", sig.name.name),
        };
        self.prog.fns.push(FnDef {
            id,
            name: sig.name.name.clone(),
            qual,
            module: m,
            owner: owner.map(|o| o.0),
            abi,
            is_pub,
            sig: FnSig { generics: Vec::new(), self_param: None, params: Vec::new(), ret: Ty::Unit },
            decl,
            span: sig.span,
            name_span: sig.name.span,
            declared_effects: sig.effects.as_ref().map(|es| es.iter().map(|e| (e.name.clone(), e.span)).collect()),
            insert_effects_at: sig.insert_effects_at,
            has_ret_annotation: sig.ret.is_some(),
            reflect: false,
            self_ty: None,
            default_exprs: sig.params.iter().filter(|p| !p.is_self).map(|p| p.default.as_ref().map(|d| d.id)).collect(),
            own_generics: sig.generics.len(),
            is_view: false,
            direct_effects: Vec::new(),
            calls: Vec::new(),
            indirect_calls: false,
            body_has_errors: false,
            effects: Default::default(),
            may_suspend: false,
            checked: false,
        });
        id
    }

    fn resolve_imports(&mut self, m: ModId) {
        let items: Vec<ast::Item> = self.prog.modules[m as usize].file.items.clone();
        for item in &items {
            let ItemKind::Use(u) = &item.kind else { continue };
            let path: Vec<String> = u.path.iter().map(|i| i.name.clone()).collect();
            let full = path.join(".");
            let span = u.path[0].span.to(u.path.last().unwrap().span);
            let Some(target) = self.prog.modules.iter().position(|md| md.name == full) else {
                let names: Vec<&str> = self.prog.modules.iter().map(|md| md.name.as_str()).collect();
                let mut d = Diagnostic::error("E1002", span, format!("module `{full}` not found"));
                if let Some(s) = did_you_mean(&full, names.iter().copied()) {
                    d = d.help(format!("did you mean `{s}`?")).fix(Fix::manual(format!("Use `{s}`"), vec![Edit { span, replacement: s }]));
                } else if !full.starts_with("std.") && !full.starts_with("app.") {
                    d = d.note("module paths start with `std.` (standard library) or `app.` (this package; `src/x/y.aiol` is `app.x.y`)");
                }
                self.diags.push(d);
                continue;
            };
            if self.prog.modules[m as usize].is_std == false && self.prog.modules[target].is_std == false {
                self.deps.entry(m).or_default().push((target as ModId, span));
            }
            match &u.items {
                None => {
                    let alias = path.last().unwrap().clone();
                    self.scopes[m as usize].mod_aliases.insert(alias, (target as ModId, span));
                }
                Some(names) => {
                    for n in names {
                        let tscope = &self.scopes[target];
                        if let Some(t) = tscope.types.get(&n.name) {
                            if !tscope.type_pub.get(&n.name).copied().unwrap_or(false) {
                                self.diags.push(Diagnostic::error("E1012", n.span, format!("`{}` is private to `{full}`", n.name)));
                            }
                            let t = t.clone();
                            self.scopes[m as usize].imported_types.insert(n.name.clone(), t);
                        } else if let Some(ValueItem::Fn(f)) = tscope.values.get(&n.name).cloned().filter(|v| matches!(v, ValueItem::Fn(f) if self.prog.fns[*f as usize].is_view)) {
                            // Views are imported by name, as types are: `use std.ui.{Column, Text}`.
                            if !self.prog.fns[f as usize].is_pub {
                                self.diags.push(Diagnostic::error("E1012", n.span, format!("`{}` is private to `{full}`", n.name)));
                            }
                            self.scopes[m as usize].values.insert(n.name.clone(), ValueItem::Fn(f));
                        } else if tscope.values.contains_key(&n.name) {
                            let alias = path.last().unwrap().clone();
                            let use_span = item.span;
                            let new_text = format!("use {full}");
                            self.diags.push(
                                Diagnostic::error("E1008", n.span, format!("functions are called through their module: write `{alias}.{}(...)` instead of importing `{}`", n.name, n.name))
                                    .fix(Fix::manual(format!("Import the module: `{new_text}` (then call `{alias}.{}`)", n.name), vec![Edit { span: use_span, replacement: new_text.clone() }])),
                            );
                            self.scopes[m as usize].mod_aliases.insert(alias, (target as ModId, span));
                        } else {
                            let cands: Vec<String> = tscope.types.keys().cloned().collect();
                            let mut d = Diagnostic::error("E1003", n.span, format!("`{full}` has no type named `{}`", n.name));
                            if let Some(s) = did_you_mean(&n.name, cands.iter().map(|s| s.as_str())) {
                                d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: n.span, replacement: s }]));
                            }
                            self.diags.push(d);
                        }
                    }
                }
            }
        }
    }

    fn check_cycles(&mut self) {
        // DFS over app modules.
        let n = self.prog.modules.len();
        let mut state = vec![0u8; n];
        let mut stack: Vec<ModId> = Vec::new();
        fn dfs(s: &mut Sema, m: ModId, state: &mut [u8], stack: &mut Vec<ModId>) {
            state[m as usize] = 1;
            stack.push(m);
            let deps = s.deps.get(&m).cloned().unwrap_or_default();
            for (d, span) in deps {
                if state[d as usize] == 1 {
                    let pos = stack.iter().position(|x| *x == d).unwrap_or(0);
                    let mut cycle: Vec<String> = stack[pos..].iter().map(|x| s.prog.modules[*x as usize].name.clone()).collect();
                    cycle.push(s.prog.modules[d as usize].name.clone());
                    s.diags.push(
                        Diagnostic::error("E1004", span, "circular import")
                            .with_path(cycle)
                            .help("move the shared declarations into a separate module that both can import"),
                    );
                } else if state[d as usize] == 0 {
                    dfs(s, d, state, stack);
                }
            }
            stack.pop();
            state[m as usize] = 2;
        }
        for m in 0..n {
            if state[m] == 0 {
                dfs(self, m as ModId, &mut state, &mut stack);
            }
        }
    }

    // ------------------------------------------------------------ type resolution

    pub(crate) fn lookup_type_name(&self, m: ModId, name: &str) -> Option<TypeItem> {
        let scope = &self.scopes[m as usize];
        if let Some(t) = scope.types.get(name) {
            return Some(t.clone());
        }
        if let Some(t) = scope.imported_types.get(name) {
            return Some(t.clone());
        }
        // Prelude: std.core public types.
        if let Some(core) = self.core_module {
            if let Some(t) = self.scopes[core as usize].types.get(name) {
                if self.scopes[core as usize].type_pub.get(name).copied().unwrap_or(false) {
                    return Some(t.clone());
                }
            }
        }
        None
    }

    /// The module (other than `m`) whose public type is `name`, std first.
    pub(crate) fn pub_type_elsewhere(&self, name: &str, m: ModId) -> Option<String> {
        let mut found: Vec<&str> = (0..self.scopes.len())
            .filter(|&i| i as ModId != m && self.scopes[i].types.contains_key(name) && self.scopes[i].type_pub.get(name).copied().unwrap_or(false))
            .map(|i| self.prog.modules[i].name.as_str())
            .filter(|n| *n != "std.core")
            .collect();
        found.sort_by_key(|n| (!n.starts_with("std."), *n));
        found.first().map(|n| n.to_string())
    }

    /// Adds `name` to the file's `use <module>.{...}` when there is one, else a new `use` line.
    pub(crate) fn import_type_fix(&self, m: ModId, module: &str, name: &str) -> Fix {
        let file = &self.prog.modules[m as usize].file;
        for item in &file.items {
            let ast::ItemKind::Use(u) = &item.kind else { continue };
            let path: Vec<&str> = u.path.iter().map(|i| i.name.as_str()).collect();
            if path.join(".") == module {
                if let Some(last) = u.items.as_ref().and_then(|v| v.last()) {
                    let at = Span::new(last.span.file, last.span.end, last.span.end);
                    return Fix::new(format!("Add `{name}` to `use {module}.{{...}}`"), vec![Edit { span: at, replacement: format!(", {name}") }]);
                }
            }
        }
        let last_use = file.items.iter().filter(|i| matches!(i.kind, ast::ItemKind::Use(_))).map(|i| i.span).last();
        let (at, text) = match last_use {
            Some(sp) => (Span::new(sp.file, sp.end, sp.end), format!("\nuse {module}.{{{name}}}")),
            None => (Span::new(file.file, 0, 0), format!("use {module}.{{{name}}}\n\n")),
        };
        Fix::new(format!("Add `use {module}.{{{name}}}`"), vec![Edit { span: at, replacement: text }])
    }

    pub(crate) fn all_type_names(&self, m: ModId) -> Vec<String> {
        let mut v: Vec<String> = self.scopes[m as usize].types.keys().cloned().collect();
        v.extend(self.scopes[m as usize].imported_types.keys().cloned());
        if let Some(core) = self.core_module {
            v.extend(self.scopes[core as usize].types.keys().cloned());
        }
        v.extend(["Int", "Float", "Bool", "Str", "Bytes", "Decimal", "List", "Map", "Set", "Result"].iter().map(|s| s.to_string()));
        v
    }

    pub(crate) fn resolve_type(&mut self, te: &ast::TypeExpr, m: ModId, generics: &[GenericDef], self_ty: Option<&Ty>) -> Ty {
        match &te.kind {
            TypeExprKind::Path { path, args } => {
                let arg_tys: Vec<Ty> = args.iter().map(|a| self.resolve_type(a, m, generics, self_ty)).collect();
                let expect_args = |s: &mut Sema, n: usize| -> bool {
                    if arg_tys.len() != n {
                        s.diags.push(Diagnostic::error(
                            "E2001",
                            te.span,
                            format!("`{}` takes {n} type argument(s) but {} were given", path.last().unwrap().name, arg_tys.len()),
                        ));
                        return false;
                    }
                    true
                };
                if path.len() == 1 {
                    let name = path[0].name.as_str();
                    if let Some(i) = generics.iter().position(|g| g.name == name) {
                        return Ty::Param(i as u32);
                    }
                    let simple = match name {
                        "Int" => Some(Ty::Int),
                        "Float" => Some(Ty::Float),
                        "Bool" => Some(Ty::Bool),
                        "Str" => Some(Ty::Str),
                        "Bytes" => Some(Ty::Bytes),
                        "Decimal" => Some(Ty::Decimal),
                        "Never" => Some(Ty::Never),
                        _ => None,
                    };
                    if let Some(t) = simple {
                        expect_args(self, 0);
                        return t;
                    }
                    match name {
                        "List" => return if expect_args(self, 1) { Ty::List(Box::new(arg_tys[0].clone())) } else { Ty::Error },
                        "Set" => return if expect_args(self, 1) { Ty::Set(Box::new(arg_tys[0].clone())) } else { Ty::Error },
                        "Map" => return if expect_args(self, 2) { Ty::Map(Box::new(arg_tys[0].clone()), Box::new(arg_tys[1].clone())) } else { Ty::Error },
                        "Result" => return if expect_args(self, 2) { Ty::result(arg_tys[0].clone(), arg_tys[1].clone()) } else { Ty::Error },
                        "Self" => {
                            return match self_ty {
                                Some(t) => t.clone(),
                                None => {
                                    self.diags.push(Diagnostic::error("E1013", te.span, "`Self` is only valid inside `impl` blocks"));
                                    Ty::Error
                                }
                            }
                        }
                        _ => {}
                    }
                    match self.lookup_type_name(m, name) {
                        Some(TypeItem::Adt(id)) => {
                            let n = self.prog.adts[id as usize].generics.len();
                            if expect_args(self, n) {
                                Ty::Adt(id, arg_tys)
                            } else {
                                Ty::Error
                            }
                        }
                        Some(TypeItem::Alias(t)) => t,
                        Some(TypeItem::Interface(..)) => {
                            self.diags.push(
                                Diagnostic::error("E9001", te.span, format!("interface `{name}` used as a type; `any {name}` (dynamic dispatch) is not implemented yet")),
                            );
                            Ty::Error
                        }
                        None if rust_type(name).is_some() => {
                            // A Rust type: say the AIOL one, and go on with it so one habit is one error.
                            let (aiol, arity) = rust_type(name).unwrap();
                            let (fix, ty) = match aiol {
                                "?" | "" if arg_tys.len() == 1 => {
                                    let inner = &args[0].span;
                                    let edits = vec![
                                        Edit { span: Span::new(te.span.file, te.span.start, inner.start), replacement: String::new() },
                                        Edit { span: Span::new(te.span.file, inner.end, te.span.end), replacement: aiol.into() },
                                    ];
                                    let t = if aiol == "?" { Ty::opt(arg_tys[0].clone()) } else { arg_tys[0].clone() };
                                    let what = if aiol == "?" { "Write `T?`".to_string() } else { "Use the inner type".to_string() };
                                    (Fix::new(what, edits), t)
                                }
                                _ => {
                                    let t = match aiol {
                                        "Int" => Ty::Int,
                                        "Float" => Ty::Float,
                                        "Bool" => Ty::Bool,
                                        "Str" => Ty::Str,
                                        "List" if arg_tys.len() == 1 => Ty::List(Box::new(arg_tys[0].clone())),
                                        "Set" if arg_tys.len() == 1 => Ty::Set(Box::new(arg_tys[0].clone())),
                                        "Map" if arg_tys.len() == 2 => Ty::Map(Box::new(arg_tys[0].clone()), Box::new(arg_tys[1].clone())),
                                        _ => Ty::Error,
                                    };
                                    let _ = arity;
                                    (Fix::new(format!("Use `{aiol}`"), vec![Edit { span: path[0].span, replacement: aiol.into() }]), t)
                                }
                            };
                            let shown = match aiol {
                                "?" => "an optional is `T?`".to_string(),
                                "" => format!("AIOL has no `{name}`: use the type inside"),
                                _ => format!("AIOL's type is `{aiol}`"),
                            };
                            self.diags.push(Diagnostic::error("E1013", path[0].span, format!("unknown type `{name}`: {shown}")).fix(fix));
                            ty
                        }
                        None => {
                            let cands = self.all_type_names(m);
                            let mut d = Diagnostic::error("E1013", path[0].span, format!("unknown type `{name}`"));
                            if let Some(module) = self.pub_type_elsewhere(name, m) {
                                d = d.note(format!("`{name}` is in `{module}`")).fix(self.import_type_fix(m, &module, name));
                            } else if let Some(s) = did_you_mean(name, cands.iter().map(|s| s.as_str())) {
                                d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: path[0].span, replacement: s }]));
                            }
                            self.diags.push(d);
                            Ty::Error
                        }
                    }
                } else {
                    // module.Type
                    let alias = &path[0].name;
                    let Some((target, _)) = self.scopes[m as usize].mod_aliases.get(alias).cloned() else {
                        self.diags.push(Diagnostic::error("E1002", path[0].span, format!("unknown module `{alias}` (add `use std.{alias}` or `use app.{alias}`)")));
                        return Ty::Error;
                    };
                    let tname = &path[1].name;
                    match self.scopes[target as usize].types.get(tname).cloned() {
                        Some(TypeItem::Adt(id)) => {
                            if !self.prog.adts[id as usize].is_pub && target != m {
                                self.diags.push(Diagnostic::error("E1012", path[1].span, format!("`{tname}` is private")));
                            }
                            let n = self.prog.adts[id as usize].generics.len();
                            if expect_args(self, n) {
                                Ty::Adt(id, arg_tys)
                            } else {
                                Ty::Error
                            }
                        }
                        Some(TypeItem::Alias(t)) => t,
                        _ => {
                            let cands: Vec<String> = self.scopes[target as usize].types.keys().cloned().collect();
                            let mut d = Diagnostic::error("E1013", path[1].span, format!("module `{alias}` has no type `{tname}`"));
                            if let Some(s) = did_you_mean(tname, cands.iter().map(|s| s.as_str())) {
                                d = d.help(format!("did you mean `{alias}.{s}`?"));
                            }
                            self.diags.push(d);
                            Ty::Error
                        }
                    }
                }
            }
            TypeExprKind::Optional(inner) => {
                let t = self.resolve_type(inner, m, generics, self_ty);
                if matches!(t, Ty::Opt(_)) {
                    self.diags.push(Diagnostic::error("E2001", te.span, "nested optionals (`T??`) are not allowed"));
                    return t;
                }
                Ty::opt(t)
            }
            TypeExprKind::Tuple(ts) => {
                if ts.is_empty() {
                    Ty::Unit
                } else {
                    Ty::Tuple(ts.iter().map(|t| self.resolve_type(t, m, generics, self_ty)).collect())
                }
            }
            TypeExprKind::Fn { params, ret } => {
                let ps = params.iter().map(|t| self.resolve_type(t, m, generics, self_ty)).collect();
                let r = ret.as_ref().map(|r| self.resolve_type(r, m, generics, self_ty)).unwrap_or(Ty::Unit);
                Ty::Fn(ps, Box::new(r))
            }
            TypeExprKind::Union(ts) => Ty::union(ts.iter().map(|t| self.resolve_type(t, m, generics, self_ty)).collect()),
            TypeExprKind::Any(_) => {
                self.diags.push(Diagnostic::error("E9001", te.span, "`any Interface` (dynamic dispatch) is not implemented yet"));
                Ty::Error
            }
            TypeExprKind::Error => Ty::Error,
        }
    }

    fn generics_of(&mut self, gs: &[ast::GenericParam]) -> Vec<GenericDef> {
        gs.iter()
            .map(|g| {
                self.check_name(&g.name, NameKind::Type, "type parameter");
                GenericDef {
                    name: g.name.name.clone(),
                    bounds: g.bounds.iter().map(|b| b.iter().map(|i| i.name.clone()).collect::<Vec<_>>().join(".")).collect(),
                }
            })
            .collect()
    }

    fn define_adt(&mut self, m: ModId, i: usize) {
        let item = self.prog.modules[m as usize].file.items[i].clone();
        match &item.kind {
            ItemKind::Type(t) => {
                let generics = self.generics_of(&t.generics);
                match self.scopes[m as usize].types.get(&t.name.name).cloned() {
                    Some(TypeItem::Alias(_)) => {
                        if let ast::TypeBody::Alias(te) = &t.body {
                            let ty = self.resolve_type(te, m, &generics, None);
                            self.scopes[m as usize].types.insert(t.name.name.clone(), TypeItem::Alias(ty));
                        }
                    }
                    Some(TypeItem::Adt(id)) => {
                        let kind = match &t.body {
                            ast::TypeBody::Record(fields, _) => {
                                let mut seen = HashMap::new();
                                let mut fs = Vec::new();
                                for f in fields {
                                    self.check_name(&f.name, NameKind::Value, "field");
                                    if seen.insert(f.name.name.clone(), ()).is_some() {
                                        self.diags.push(Diagnostic::error("E1007", f.name.span, format!("duplicate field `{}`", f.name.name)));
                                    }
                                    let ty = self.resolve_type(&f.ty, m, &generics, None);
                                    // Off until `Decimal` arithmetic exists: the advice would lead to E9001.
                                    if matches!(ty, Ty::Float) && ["price", "amount", "cost", "total", "balance", "fee"].iter().any(|k| f.name.name.contains(k)) {
                                        self.diags.push(
                                            Diagnostic::warning("W2002", f.ty.span, format!("money-like field `{}` uses Float", f.name.name))
                                                .fix(Fix::manual("Use `Decimal`", vec![Edit { span: f.ty.span, replacement: "Decimal".into() }])),
                                        );
                                    }
                                    fs.push(FieldDef { name: f.name.name.clone(), ty, default: f.default.as_ref().map(|d| d.id), span: f.name.span });
                                }
                                AdtKind::Record(fs)
                            }
                            ast::TypeBody::Alias(te) => {
                                if matches!(self.prog.adts[id as usize].kind, AdtKind::Opaque) {
                                    AdtKind::Opaque
                                } else {
                                    let base = self.resolve_type(te, m, &generics, None);
                                    AdtKind::Refined { base, pred: t.where_clause.as_ref().map(|w| w.id) }
                                }
                            }
                        };
                        let adt = &mut self.prog.adts[id as usize];
                        adt.kind = kind;
                        adt.generics = generics;
                    }
                    _ => {}
                }
            }
            ItemKind::Enum(e) => {
                let generics = self.generics_of(&e.generics);
                let Some(TypeItem::Adt(id)) = self.scopes[m as usize].types.get(&e.name.name).cloned() else { return };
                let mut vs = Vec::new();
                let mut seen = HashMap::new();
                for v in &e.variants {
                    if seen.insert(v.name.name.clone(), ()).is_some() {
                        self.diags.push(Diagnostic::error("E1007", v.name.span, format!("duplicate variant `{}`", v.name.name)));
                    }
                    let fields = v
                        .fields
                        .as_ref()
                        .map(|fs| {
                            fs.iter()
                                .map(|f| {
                                    if let Some(n) = &f.name {
                                        self.check_name(n, NameKind::Value, "field");
                                    }
                                    (f.name.as_ref().map(|n| n.name.clone()), self.resolve_type(&f.ty, m, &generics, None))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    vs.push(VariantDef { name: v.name.name.clone(), fields, span: v.name.span });
                }
                let adt = &mut self.prog.adts[id as usize];
                adt.kind = AdtKind::Enum(vs);
                adt.generics = generics;
            }
            _ => {}
        }
    }

    fn fill_sig(&mut self, f: FnId, sig: &ast::FnSig, m: ModId, impl_generics: Vec<GenericDef>, self_ty: Option<&Ty>, is_pub: bool, is_extern: bool) {
        let mut generics = impl_generics;
        generics.extend(self.generics_of(&sig.generics));
        let mut params = Vec::new();
        let mut self_param = None;
        let mut seen: HashMap<String, ()> = HashMap::new();
        for (pi, p) in sig.params.iter().enumerate() {
            if p.is_self {
                if pi != 0 || self_ty.is_none() {
                    self.diags.push(Diagnostic::error("E0010", p.span, "`self` must be the first parameter of a method inside `impl`"));
                }
                self_param = Some(p.is_mut);
                continue;
            }
            self.check_name(&p.name, NameKind::Value, "parameter");
            if seen.insert(p.name.name.clone(), ()).is_some() {
                self.diags.push(Diagnostic::error("E1006", p.name.span, format!("duplicate parameter `{}`", p.name.name)));
            }
            let ty = match &p.ty {
                Some(t) => self.resolve_type(t, m, &generics, self_ty),
                None => {
                    self.diags.push(
                        Diagnostic::error("E2007", p.name.span, format!("parameter `{}` needs a type", p.name.name))
                            .fix(Fix::manual("Add a type annotation", vec![Edit { span: p.name.span.empty_at_end(), replacement: ": Int".into() }])),
                    );
                    Ty::Error
                }
            };
            params.push(ParamDef { name: p.name.name.clone(), ty, is_mut: p.is_mut, has_default: p.default.is_some() });
        }
        let ret = match &sig.ret {
            Some(t) => self.resolve_type(t, m, &generics, self_ty),
            None => {
                if is_extern {
                    Ty::Unit
                } else {
                    // Private functions may infer; public functions default to unit.
                    let _ = is_pub;
                    Ty::Unit
                }
            }
        };
        if let Some(effs) = &sig.effects {
            for e in effs {
                if !BUILTIN_EFFECTS.contains(&e.name.as_str()) {
                    let mut d = Diagnostic::error("E3003", e.span, format!("unknown effect `{}`", e.name));
                    if let Some(s) = did_you_mean(&e.name, BUILTIN_EFFECTS.iter().copied()) {
                        d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: e.span, replacement: s }]));
                    }
                    self.diags.push(d.note(format!("built-in effects: {}", BUILTIN_EFFECTS.join(" "))));
                }
            }
        }
        let def = &mut self.prog.fns[f as usize];
        def.sig = FnSig { generics, self_param, params, ret };
    }

    fn define_item_sig(&mut self, m: ModId, i: usize) {
        let item = self.prog.modules[m as usize].file.items[i].clone();
        match &item.kind {
            ItemKind::Fn(fd) => {
                if let Some(ValueItem::Fn(id)) = self.scopes[m as usize].values.get(&fd.sig.name.name).cloned() {
                    if matches!(self.prog.fns[id as usize].decl, DeclRef::Item(_, ii) if ii == i) {
                        self.fill_sig(id, &fd.sig, m, Vec::new(), None, item.is_pub, false);
                    }
                }
            }
            ItemKind::View(v) => {
                if let Some(ValueItem::Fn(id)) = self.scopes[m as usize].values.get(&v.sig.name.name).cloned() {
                    if matches!(self.prog.fns[id as usize].decl, DeclRef::Item(_, ii) if ii == i) {
                        self.fill_sig(id, &v.sig, m, Vec::new(), None, item.is_pub, false);
                    }
                }
            }
            ItemKind::Extern(e) => {
                if let Some(ValueItem::Fn(id)) = self.scopes[m as usize].values.get(&e.sig.name.name).cloned() {
                    self.fill_sig(id, &e.sig, m, Vec::new(), None, item.is_pub, true);
                    if !self.prog.modules[m as usize].is_std && e.abi == "aiol" {
                        self.diags.push(Diagnostic::error("E0010", item.span, "`extern \"aiol\"` is reserved for the standard library"));
                    }
                    if !self.prog.modules[m as usize].is_std {
                        self.diags.push(Diagnostic::error("E9001", item.span, format!("`extern \"{}\"` (FFI) is not implemented yet", e.abi)));
                    }
                }
            }
            ItemKind::Const(c) => {
                let ty = self.resolve_type(&c.ty, m, &[], None);
                if let Some(ValueItem::Const(id)) = self.scopes[m as usize].values.get(&c.name.name).cloned() {
                    self.prog.consts[id as usize].ty = ty;
                }
            }
            _ => {}
        }
    }

    fn owner_of(&mut self, target: &ast::TypeExpr, m: ModId, generics: &[GenericDef]) -> Option<(Owner, String, Ty)> {
        let t = self.resolve_type(target, m, generics, None);
        let o = match &t {
            Ty::Int => (Owner::Int, "Int".to_string()),
            Ty::Float => (Owner::Float, "Float".into()),
            Ty::Decimal => (Owner::Decimal, "Decimal".into()),
            Ty::Bool => (Owner::Bool, "Bool".into()),
            Ty::Str => (Owner::Str, "Str".into()),
            Ty::Bytes => (Owner::Bytes, "Bytes".into()),
            Ty::List(_) => (Owner::List, "List".into()),
            Ty::Map(..) => (Owner::Map, "Map".into()),
            Ty::Set(_) => (Owner::Set, "Set".into()),
            Ty::Opt(_) => (Owner::Opt, "Opt".into()),
            Ty::Result(..) => (Owner::Result, "Result".into()),
            Ty::Adt(id, _) => (Owner::Adt(*id), self.prog.adts[*id as usize].qual.clone()),
            Ty::Error => return None,
            _ => {
                self.diags.push(Diagnostic::error("E2001", target.span, "methods can only be defined on named types"));
                return None;
            }
        };
        if let Owner::Adt(id) = &o.0 {
            if self.prog.adts[*id as usize].module != m && !self.prog.modules[m as usize].is_std {
                self.diags.push(Diagnostic::error("E2001", target.span, "methods must be defined in the module that defines the type"));
            }
        } else if !self.prog.modules[m as usize].is_std {
            self.diags.push(Diagnostic::error("E2001", target.span, "methods on built-in types can only be defined by the standard library"));
            return None;
        }
        Some((o.0, o.1, t))
    }

    fn define_impl(&mut self, m: ModId, i: usize) {
        let item = self.prog.modules[m as usize].file.items[i].clone();
        let ItemKind::Impl(im) = &item.kind else { return };
        let impl_generics = self.generics_of(&im.generics);
        let Some((owner, oname, self_ty)) = self.owner_of(&im.target, m, &impl_generics) else { return };
        let mname = self.prog.modules[m as usize].name.clone();
        let mut defined: Vec<String> = Vec::new();
        for (j, it) in im.items.iter().enumerate() {
            let (sig, abi) = match &it.kind {
                ItemKind::Fn(fd) => (&fd.sig, None),
                ItemKind::Extern(e) => (&e.sig, Some(e.abi.clone())),
                _ => continue,
            };
            self.check_name(&sig.name, NameKind::Value, "method");
            let key = (owner.clone(), sig.name.name.clone());
            if self.prog.methods.contains_key(&key) {
                self.diags.push(Diagnostic::error("E1007", sig.name.span, format!("method `{}` is already defined for this type", sig.name.name)));
                continue;
            }
            let is_pub = it.is_pub || im.interface.is_some();
            let id = self.new_fn(m, sig, is_pub, Some((owner.clone(), oname.clone())), abi.clone(), DeclRef::ImplItem(m, i, j), &mname);
            self.fill_sig(id, sig, m, impl_generics.clone(), Some(&self_ty), is_pub, abi.is_some());
            self.prog.methods.insert(key, id);
            self.prog.fns[id as usize].self_ty = Some(self_ty.clone());
            self.prog.fns[id as usize].reflect = it.has_attr("reflect");
            defined.push(sig.name.name.clone());
        }
        // Interface conformance.
        if let Some(path) = &im.interface {
            let iname = path.last().unwrap().name.clone();
            match self.lookup_type_name(m, &iname) {
                Some(TypeItem::Interface(im_mod, im_item)) => {
                    let iface = match &self.prog.modules[im_mod].file.items[im_item].kind {
                        ItemKind::Interface(x) => x.clone(),
                        _ => return,
                    };
                    for (k, (sig, body)) in iface.methods.iter().enumerate() {
                        if defined.contains(&sig.name.name) {
                            continue;
                        }
                        match body {
                            Some(_) => {
                                let key = (owner.clone(), sig.name.name.clone());
                                let id = self.new_fn(im_mod as ModId, sig, true, Some((owner.clone(), oname.clone())), None, DeclRef::InterfaceDefault(im_mod as ModId, im_item, k), &mname);
                                self.fill_sig(id, sig, im_mod as ModId, impl_generics.clone(), Some(&self_ty), true, false);
                                self.prog.methods.insert(key, id);
                                self.prog.fns[id as usize].self_ty = Some(self_ty.clone());
                            }
                            None => {
                                self.diags.push(
                                    Diagnostic::error("E2001", im.target.span, format!("missing method `{}` required by interface `{iname}`", sig.name.name)),
                                );
                            }
                        }
                    }
                }
                _ => {
                    self.diags.push(Diagnostic::error("E1013", path[0].span, format!("unknown interface `{iname}`")));
                }
            }
        }
        let _ = is_pascal;
    }
}

/// The AIOL type for a Rust one (`Vec` is `List`); `"?"` means `T?` (`Option<T>`) and `""`
/// the type inside (`Box<T>`). The number is the type arguments it takes.
fn rust_type(name: &str) -> Option<(&'static str, usize)> {
    Some(match name {
        "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64" | "u128" | "usize" => ("Int", 0),
        "f32" | "f64" => ("Float", 0),
        "bool" => ("Bool", 0),
        "String" | "str" | "char" => ("Str", 0),
        "Vec" | "VecDeque" => ("List", 1),
        "HashMap" | "BTreeMap" => ("Map", 2),
        "HashSet" | "BTreeSet" => ("Set", 1),
        "Option" => ("?", 1),
        "Box" | "Rc" | "Arc" => ("", 1),
        _ => return None,
    })
}
