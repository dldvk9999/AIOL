//! Body checking: bidirectional type inference with unification variables.

use crate::collect::{TypeItem, ValueItem};
use crate::program::*;
use crate::ty::*;
use crate::{LambdaInfo, Sema};
use aiol_diag::{did_you_mean, Diagnostic, Edit, Fix, Span};
use aiol_syntax::ast::{self, is_pascal, ArgMode, BinOp, Expr, ExprId, ExprKind, IfCond, LetPat, PatKind, Pattern, StmtKind, UnOp};

pub(crate) struct BodyCx {
    pub module: ModId,
    pub generics: Vec<GenericDef>,
    pub self_ty: Option<Ty>,
    pub self_mut: bool,
    pub ret: Ty,
    pub scopes: Vec<Vec<(String, LocalId)>>,
    pub lambdas: Vec<LambdaFrame>,
    pub loops: Vec<bool>,
    pub calls: Vec<(FnId, Span)>,
    pub indirect: bool,
    pub is_test: bool,
    pub first_local: usize,
    /// Checking a view's body (or a function or closure inside one).
    pub in_view: bool,
    /// UI context: statements here draw (a view's body, its `content` blocks and branches; not
    /// closures or functions inside it).
    pub ui: bool,
    /// Scope depth of the view's body: where `state` and functions are declared.
    pub view_depth: usize,
    /// Enclosing `if`/`match` statements in UI context (marked as regions when they draw).
    pub ui_stack: Vec<ExprId>,
    /// Views drawn so far (a `for` that draws needs `key`).
    pub ui_calls: usize,
}

impl Default for BodyCx {
    fn default() -> Self {
        BodyCx {
            module: 0,
            generics: Vec::new(),
            self_ty: None,
            self_mut: false,
            ret: Ty::Unit,
            scopes: Vec::new(),
            lambdas: Vec::new(),
            loops: Vec::new(),
            calls: Vec::new(),
            indirect: false,
            is_test: false,
            first_local: 0,
            in_view: false,
            ui: false,
            view_depth: 0,
            ui_stack: Vec::new(),
            ui_calls: 0,
        }
    }
}

pub(crate) struct LambdaFrame {
    pub ret: Ty,
    pub captures: Vec<LocalId>,
    pub calls: Vec<FnId>,
    pub indirect: bool,
    pub saved_loops: Vec<bool>,
}

/// How a call's receiver is supplied.
enum Recv<'a> {
    None,
    /// `value.method(...)`
    Value(&'a Expr, Ty),
    /// `Type.static_fn(...)`: bind impl generics against this type.
    Static(Ty),
}

fn placeholder_for(t: &Ty) -> &'static str {
    match t {
        Ty::Int => "0",
        Ty::Float => "0.0",
        Ty::Str => "\"\"",
        Ty::Bool => "false",
        Ty::List(_) => "[]",
        Ty::Map(..) => "[:]",
        Ty::Opt(_) => "none",
        _ => "todo",
    }
}

fn is_simple_expr(e: &Expr) -> bool {
    matches!(
        e.kind,
        ExprKind::Name(_) | ExprKind::Field { .. } | ExprKind::Call { .. } | ExprKind::Index { .. } | ExprKind::Paren(_) | ExprKind::Int(_) | ExprKind::Float(..) | ExprKind::SelfVal
    )
}

/// A Float where a Decimal is needed: a literal gets the `d` suffix as a fix.
fn decimal_literal_error(e: &Expr, msg: &str) -> Diagnostic {
    let d = Diagnostic::error("E2013", e.span, msg).help("a Float is binary and inexact: write a Decimal literal such as `1.5d`, or parse text with `Decimal.parse`");
    if matches!(e.kind, ExprKind::Float(..)) {
        d.fix(Fix::new("Write it as a Decimal literal", vec![Edit { span: e.span.empty_at_end(), replacement: "d".into() }]))
    } else {
        d
    }
}

fn append_call_fix(e: &Expr, title: &str, suffix: &str) -> Fix {
    if is_simple_expr(e) {
        Fix::new(title.to_string(), vec![Edit { span: e.span.empty_at_end(), replacement: suffix.to_string() }])
    } else {
        Fix::new(
            title.to_string(),
            vec![Edit { span: e.span.empty_at_start(), replacement: "(".into() }, Edit { span: e.span.empty_at_end(), replacement: format!("){suffix}") }],
        )
    }
}

impl Sema {
    // ================================================================ inference core

    pub(crate) fn fresh(&mut self) -> Ty {
        self.vars.push(None);
        Ty::Var(self.vars.len() as u32 - 1)
    }

    pub(crate) fn shallow(&self, t: &Ty) -> Ty {
        let mut t = t.clone();
        while let Ty::Var(v) = t {
            match &self.vars[v as usize] {
                Some(x) => t = x.clone(),
                None => return t,
            }
        }
        t
    }

    pub(crate) fn zonk(&self, t: &Ty) -> Ty {
        let r = t.map(&|x| match x {
            Ty::Var(v) => self.vars[*v as usize].as_ref().map(|inner| self.zonk(inner)),
            _ => None,
        });
        flatten_opt(&r)
    }

    fn occurs(&self, v: u32, t: &Ty) -> bool {
        let t = self.zonk(t);
        t.any(&|x| matches!(x, Ty::Var(y) if *y == v))
    }

    pub(crate) fn unify(&mut self, a: &Ty, b: &Ty) -> bool {
        let a = self.shallow(a);
        let b = self.shallow(b);
        match (&a, &b) {
            (Ty::Var(x), Ty::Var(y)) if x == y => true,
            (Ty::Var(x), t) | (t, Ty::Var(x)) => {
                if self.occurs(*x, t) {
                    return false;
                }
                self.vars[*x as usize] = Some(t.clone());
                true
            }
            (Ty::Error, _) | (_, Ty::Error) => true,
            (Ty::Opt(x), Ty::Opt(y)) | (Ty::List(x), Ty::List(y)) | (Ty::Set(x), Ty::Set(y)) => self.unify(x, y),
            (Ty::Result(a1, b1), Ty::Result(a2, b2)) | (Ty::Map(a1, b1), Ty::Map(a2, b2)) => {
                let r1 = self.unify(a1, a2);
                let r2 = self.unify(b1, b2);
                r1 && r2
            }
            (Ty::Tuple(xs), Ty::Tuple(ys)) | (Ty::Union(xs), Ty::Union(ys)) => {
                xs.len() == ys.len() && xs.clone().iter().zip(ys.clone().iter()).all(|(x, y)| self.unify(x, y))
            }
            (Ty::Fn(p1, r1), Ty::Fn(p2, r2)) => {
                p1.len() == p2.len() && p1.clone().iter().zip(p2.clone().iter()).all(|(x, y)| self.unify(x, y)) && self.unify(r1, r2)
            }
            (Ty::Adt(i, xs), Ty::Adt(j, ys)) => i == j && xs.clone().iter().zip(ys.clone().iter()).all(|(x, y)| self.unify(x, y)),
            _ => a == b,
        }
    }

    /// `actual` may be used where `expected` is wanted (T → T?, Never → any,
    /// union member → union, error widening inside Result).
    pub(crate) fn coerce(&mut self, actual: &Ty, expected: &Ty) -> bool {
        let a = self.shallow(actual);
        let e = self.shallow(expected);
        match (&a, &e) {
            (Ty::Never, _) | (Ty::Error, _) | (_, Ty::Error) => true,
            (Ty::Var(_), _) | (_, Ty::Var(_)) => self.unify(&a, &e),
            (Ty::Opt(_), Ty::Opt(_)) => self.unify(&a, &e),
            (_, Ty::Opt(inner)) => self.coerce(&a, inner),
            (Ty::Result(t1, e1), Ty::Result(t2, e2)) => {
                let r1 = self.unify(t1, t2);
                let r2 = self.coerce(e1, e2);
                r1 && r2
            }
            (Ty::Union(xs), Ty::Union(_)) => xs.clone().iter().all(|x| self.coerce(x, &e)),
            (_, Ty::Union(ms)) => {
                let za = self.zonk(&a);
                if ms.iter().any(|m| self.zonk(m) == za) {
                    return true;
                }
                // Same ADT with unresolved arguments.
                if let Ty::Adt(id, _) = &za {
                    if let Some(m) = ms.iter().find(|m| matches!(self.shallow(m), Ty::Adt(j, _) if j == *id)).cloned() {
                        return self.unify(&a, &m);
                    }
                }
                false
            }
            // A refined value reads as its base type (`Email` where a `Str` is wanted).
            (Ty::Adt(id, _), _) if !matches!(&e, Ty::Adt(j, _) if j == id) && self.refined_base(*id).is_some() => {
                let base = self.refined_base(*id).unwrap_or(Ty::Error);
                self.coerce(&base, &e)
            }
            _ => self.unify(&a, &e),
        }
    }

    /// The base type of a refined type (`Str` for `type Email = Str where ...`).
    pub(crate) fn refined_base(&self, id: AdtId) -> Option<Ty> {
        match &self.prog.adts[id as usize].kind {
            AdtKind::Refined { base, .. } => Some(base.clone()),
            _ => None,
        }
    }

    pub(crate) fn ty_str(&self, t: &Ty) -> String {
        let t = self.zonk(t);
        let an = |id: AdtId| self.prog.adts[id as usize].name.clone();
        let gens = self.cx.generics.clone();
        let pn = move |i: u32| gens.get(i as usize).map(|g| g.name.clone()).unwrap_or_else(|| format!("T{i}"));
        TyDisplay { ty: &t, adt_name: &an, param_name: &pn }.to_string()
    }

    fn opt_of(&self, t: Ty) -> Ty {
        match self.shallow(&t) {
            Ty::Opt(_) | Ty::Error => t,
            _ => Ty::opt(t),
        }
    }

    pub(crate) fn mismatch(&mut self, e: &Expr, want: &Ty, got: &Ty) {
        let w = self.zonk(want);
        let g = self.zonk(got);
        if w.is_error() || g.is_error() || w.any(&|t| t.is_error()) || g.any(&|t| t.is_error()) {
            return;
        }
        let (ws, gs) = (self.ty_str(&w), self.ty_str(&g));
        let unwrap_opt = |t: &Ty| match t {
            Ty::Opt(i) => (**i).clone(),
            t => t.clone(),
        };
        let d = match (&unwrap_opt(&w), &g) {
            (Ty::Float, Ty::Int) => Diagnostic::error("E2013", e.span, format!("expected `{ws}`, found `Int`: numbers are never converted implicitly"))
                .fix(append_call_fix(e, "Convert with `.to_float()`", ".to_float()")),
            (Ty::Int, Ty::Float) => Diagnostic::error("E2013", e.span, format!("expected `{ws}`, found `Float`: numbers are never converted implicitly"))
                .fix(append_call_fix(e, "Convert with `.to_int()` (truncates toward zero)", ".to_int()"))
                .note("use `.round()`, `.floor()` or `.ceil()` first to choose the rounding"),
            (Ty::Str, _) if !matches!(g, Ty::Opt(_)) => Diagnostic::error("E2001", e.span, format!("expected `Str`, found `{gs}`"))
                .help("use string interpolation to turn a value into text: \"${value}\"")
                .fix(Fix::manual(
                    "Interpolate the value",
                    vec![Edit { span: e.span.empty_at_start(), replacement: "\"${".into() }, Edit { span: e.span.empty_at_end(), replacement: "}\"".into() }],
                )),
            _ => {
                let mut d = Diagnostic::error("E2001", e.span, format!("expected `{ws}`, found `{gs}`"));
                if let Ty::Opt(inner) = &g {
                    if **inner == w {
                        d = d.help("this value may be `none`: give a default with `??`, propagate with `?`, or handle it with `if let` / `match`");
                    }
                }
                if let Ty::Result(ok, _) = &g {
                    if **ok == w {
                        d = d.fix(Fix::manual("Propagate the error with `?`", vec![Edit { span: e.span.empty_at_end(), replacement: "?".into() }]));
                    }
                }
                if let Ty::Result(ok, _) = &w {
                    if **ok == g {
                        d = d.fix(Fix::manual(
                            "Wrap the value in `Ok(...)`",
                            vec![Edit { span: e.span.empty_at_start(), replacement: "Ok(".into() }, Edit { span: e.span.empty_at_end(), replacement: ")".into() }],
                        ));
                    }
                }
                d
            }
        };
        self.diags.push(d);
    }

    fn err(&mut self, code: &'static str, span: Span, msg: impl Into<String>) {
        self.diags.push(Diagnostic::error(code, span, msg));
    }

    // ================================================================ driver

    fn begin(&mut self, module: ModId, generics: Vec<GenericDef>, self_ty: Option<Ty>, self_mut: bool, ret: Ty, is_test: bool) -> crate::check::BodyCx {
        let first_local = self.prog.tables.locals.len();
        std::mem::replace(
            &mut self.cx,
            BodyCx { module, generics, self_ty, self_mut, ret, scopes: vec![Vec::new()], is_test, first_local, ..Default::default() },
        )
    }

    fn end(&mut self, saved: BodyCx) -> BodyCx {
        // Unused locals.
        let is_std = self.prog.modules[self.cx.module as usize].is_std;
        if !is_std {
            for id in self.cx.first_local..self.prog.tables.locals.len() {
                let l = &self.prog.tables.locals[id];
                if !l.name.starts_with('_') && !self.prog.tables.local_used.contains(&(id as LocalId)) {
                    let (name, span) = (l.name.clone(), l.span);
                    self.diags.push(
                        Diagnostic::warning("W2001", span, format!("`{name}` is never used"))
                            .fix(Fix::new(format!("Rename to `_{name}`"), vec![Edit { span, replacement: format!("_{name}") }])),
                    );
                }
            }
        }
        std::mem::replace(&mut self.cx, saved)
    }

    pub(crate) fn check_all(&mut self) {
        for c in 0..self.prog.consts.len() {
            self.check_const(c);
        }
        for a in 0..self.prog.adts.len() {
            self.check_adt_exprs(a as AdtId);
        }
        for f in 0..self.prog.fns.len() {
            self.ensure_checked(f as FnId);
        }
        for t in 0..self.prog.tests.len() {
            self.check_test(t);
        }
    }

    fn check_const(&mut self, c: usize) {
        let def = self.prog.consts[c].clone();
        let decl = self.prog.const_decl(&def).clone();
        let saved = self.begin(def.module, Vec::new(), None, false, Ty::Unit, false);
        self.check_expr(&decl.value, &def.ty);
        self.end(saved);
    }

    fn check_adt_exprs(&mut self, a: AdtId) {
        let adt = self.prog.adts[a as usize].clone();
        let generics = adt.generics.clone();
        match &adt.kind {
            AdtKind::Record(fields) => {
                for f in fields {
                    if let Some(d) = f.default {
                        if let Some(e) = self.prog.find_expr(d).cloned() {
                            let saved = self.begin(adt.module, generics.clone(), None, false, Ty::Unit, false);
                            self.check_expr(&e, &f.ty);
                            self.end(saved);
                        }
                    }
                }
            }
            AdtKind::Refined { base, pred: Some(p) } => {
                if let Some(e) = self.prog.find_expr(*p).cloned() {
                    let saved = self.begin(adt.module, generics, Some(base.clone()), false, Ty::Unit, false);
                    self.check_expr(&e, &Ty::Bool);
                    self.end(saved);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn ensure_checked(&mut self, f: FnId) {
        if self.prog.fns[f as usize].checked || self.in_progress.contains(&f) {
            return;
        }
        self.check_fn(f);
    }

    fn check_fn(&mut self, f: FnId) {
        let def = self.prog.fns[f as usize].clone();
        let Some((sig, body)) = self.prog.fn_decl(f).map(|(s, b)| (s.clone(), b.cloned())) else {
            self.prog.fns[f as usize].checked = true;
            return;
        };
        // A second definition of a name (E1007 already) never had its signature resolved.
        if sig.params.iter().filter(|p| !p.is_self).count() != def.sig.params.len() {
            self.prog.fns[f as usize].checked = true;
            return;
        }
        let infer = !def.has_ret_annotation && !def.is_pub && def.abi.is_none();
        let ret = if infer { self.fresh() } else { def.sig.ret.clone() };
        if infer {
            self.prog.fns[f as usize].sig.ret = ret.clone();
        }
        self.in_progress.push(f);
        let self_mut = def.sig.self_param == Some(true);
        let saved = self.begin(def.module, def.sig.generics.clone(), def.self_ty.clone(), self_mut, ret.clone(), false);
        // Parameter defaults are checked before the parameters are in scope.
        let mut pi = 0;
        for p in sig.params.iter().filter(|p| !p.is_self) {
            if let Some(d) = &p.default {
                let pt = def.sig.params[pi].ty.clone();
                self.check_expr(d, &pt);
            }
            pi += 1;
        }
        if let Some(body) = &body {
            let mut pi = 0;
            for p in sig.params.iter().filter(|p| !p.is_self) {
                let pt = def.sig.params[pi].ty.clone();
                let id = self.declare_local(&p.name, pt, p.is_mut);
                // Parameters of std functions and `_x` are never reported unused.
                if p.is_mut {
                    self.decl_kw.insert(id, p.name.span);
                }
                pi += 1;
            }
            for r in &sig.requires {
                self.check_expr(r, &Ty::Bool);
            }
            for en in &sig.ensures {
                self.err("E9001", en.span, "`ensures` contracts are not implemented yet");
            }
            if def.is_view {
                self.cx.in_view = true;
                self.cx.ui = true;
                // The view's functions are known in its whole body (they usually come last).
                self.cx.scopes.push(Vec::new());
                for s in &body.stmts {
                    if let StmtKind::Fn(fd) = &s.kind {
                        let t = self.view_fn_ty(fd);
                        let l = self.declare_local(&fd.sig.name, t, false);
                        self.prog.tables.view_fn_locals.insert(l);
                    }
                }
                self.cx.view_depth = self.cx.scopes.len() + 1;
            }
            let bt = self.block(body, Some(&ret), def.is_view);
            if def.is_view {
                self.cx.scopes.pop();
            }
            if !self.coerce(&bt, &ret) {
                let last = body.stmts.last().and_then(|s| match &s.kind {
                    StmtKind::Expr(e) => Some(e.clone()),
                    _ => None,
                });
                let zr = self.zonk(&ret);
                let zb = self.zonk(&bt);
                if !def.has_ret_annotation && zr == Ty::Unit && !zb.is_error() {
                    let at = Span::new(def.span.file, sig.insert_effects_at, sig.insert_effects_at);
                    let ts = self.ty_str(&zb);
                    let span = last.as_ref().map(|e| e.span).unwrap_or(body.span);
                    self.diags.push(
                        Diagnostic::error("E2001", span, format!("`{}` has no return type, but its body produces `{ts}`", def.name))
                            .fix(Fix::new(format!("Declare the return type `-> {ts}`"), vec![Edit { span: at, replacement: format!(" -> {ts}") }])),
                    );
                } else if let Some(e) = last {
                    self.mismatch(&e, &ret, &bt);
                } else if !zb.is_error() {
                    let rs = self.ty_str(&zr);
                    self.err("E2021", body.span.empty_at_end(), format!("`{}` must return `{rs}`, but the body ends without a value", def.name));
                }
            }
        }
        let cx = self.end(saved);
        self.in_progress.pop();
        let body_has_errors = body.as_ref().is_some_and(|b| {
            self.diags.items.iter().any(|d| d.is_error() && d.span.file == b.span.file && d.span.start >= b.span.start && d.span.end <= b.span.end)
        });
        let fd = &mut self.prog.fns[f as usize];
        fd.body_has_errors = body_has_errors;
        fd.calls = cx.calls;
        fd.indirect_calls = cx.indirect;
        fd.checked = true;
        if infer {
            let r = self.zonk(&ret);
            self.prog.fns[f as usize].sig.ret = r;
        }
    }

    fn check_test(&mut self, t: usize) {
        let def = self.prog.tests[t].clone();
        let decl = self.prog.test_decl(&def).clone();
        let saved = self.begin(def.module, Vec::new(), None, false, Ty::Error, true);
        let mut params = Vec::new();
        for p in &decl.params {
            let ty = match &p.ty {
                Some(te) => {
                    let m = self.cx.module;
                    self.resolve_type(te, m, &[], None)
                }
                None => {
                    self.err("E2007", p.name.span, "property test parameters need a type");
                    Ty::Error
                }
            };
            let id = self.declare_local(&p.name, ty.clone(), false);
            params.push((id, ty));
        }
        self.block(&decl.body, None, true);
        let cx = self.end(saved);
        let td = &mut self.prog.tests[t];
        td.calls = cx.calls;
        td.params = params;
        if cx.indirect {
            td.may_suspend = true;
        }
    }

    // ================================================================ locals

    fn lookup_local(&self, name: &str) -> Option<LocalId> {
        for scope in self.cx.scopes.iter().rev() {
            for (n, id) in scope.iter().rev() {
                if n == name {
                    return Some(*id);
                }
            }
        }
        None
    }

    pub(crate) fn declare_local(&mut self, ident: &ast::Ident, ty: Ty, mutable: bool) -> LocalId {
        if ident.name != "_" {
            if self.lookup_local(&ident.name).is_some() {
                self.diags.push(
                    Diagnostic::error("E1006", ident.span, format!("`{}` is already a local in scope here (shadowing is not allowed)", ident.name))
                        .fix(Fix::manual(format!("Rename to `{}_2`", ident.name), vec![Edit { span: ident.span, replacement: format!("{}_2", ident.name) }])),
                );
            } else {
                let scope = &self.scopes[self.cx.module as usize];
                if scope.values.contains_key(&ident.name) || scope.mod_aliases.contains_key(&ident.name) {
                    let what = if scope.mod_aliases.contains_key(&ident.name) { "an imported module" } else { "a function or constant of this module" };
                    self.diags.push(Diagnostic::error("E1006", ident.span, format!("`{}` would shadow {what}", ident.name)).help("choose a different name: a local cannot reuse the name of a function, constant or module of this file"));
                }
            }
        }
        let id = self.prog.tables.locals.len() as LocalId;
        self.prog.tables.locals.push(LocalDef { name: ident.name.clone(), ty, mutable, span: ident.span, depth: self.cx.lambdas.len() as u32 });
        if let Some(s) = self.cx.scopes.last_mut() {
            s.push((ident.name.clone(), id));
        }
        self.prog.tables.bindings.insert(ident.span, id);
        if self.prog.modules[self.cx.module as usize].is_std {
            self.prog.tables.local_used.insert(id);
        }
        id
    }

    fn use_local(&mut self, id: LocalId) -> Ty {
        self.prog.tables.local_used.insert(id);
        let depth = self.prog.tables.locals[id as usize].depth as usize;
        for i in depth..self.cx.lambdas.len() {
            let fr = &mut self.cx.lambdas[i];
            if !fr.captures.contains(&id) {
                fr.captures.push(id);
            }
        }
        self.prog.tables.locals[id as usize].ty.clone()
    }

    fn record_call(&mut self, f: FnId, span: Span) {
        self.cx.calls.push((f, span));
        for fr in &mut self.cx.lambdas {
            fr.calls.push(f);
        }
    }

    fn record_indirect(&mut self) {
        self.cx.indirect = true;
        for fr in &mut self.cx.lambdas {
            fr.indirect = true;
        }
    }

    fn current_ret(&self) -> Ty {
        match self.cx.lambdas.last() {
            Some(fr) => fr.ret.clone(),
            None => self.cx.ret.clone(),
        }
    }

    // ================================================================ blocks & statements

    pub(crate) fn block(&mut self, b: &ast::Block, exp: Option<&Ty>, discard: bool) -> Ty {
        self.cx.scopes.push(Vec::new());
        let n = b.stmts.len();
        let mut ty = Ty::Unit;
        let mut diverges = false;
        let mut last_is_expr = false;
        for (i, s) in b.stmts.iter().enumerate() {
            let last = i + 1 == n;
            match &s.kind {
                StmtKind::Expr(e) if last && !discard => {
                    ty = self.expr(e, exp);
                    last_is_expr = true;
                }
                StmtKind::Expr(e) => {
                    let t = self.expr_discard(e);
                    if matches!(self.shallow(&t), Ty::Never) {
                        diverges = true;
                    }
                }
                _ => {
                    if self.stmt(s) {
                        diverges = true;
                    }
                }
            }
        }
        self.cx.scopes.pop();
        if last_is_expr {
            ty
        } else if diverges {
            Ty::Never
        } else {
            Ty::Unit
        }
    }

    /// An expression whose value is discarded (statement position).
    fn expr_discard(&mut self, e: &Expr) -> Ty {
        if self.cx.ui && matches!(e.kind, ExprKind::If { .. } | ExprKind::Match { .. }) {
            self.cx.ui_stack.push(e.id);
            let t = self.expr_discard_inner(e);
            self.cx.ui_stack.pop();
            return t;
        }
        self.expr_discard_inner(e)
    }

    fn expr_discard_inner(&mut self, e: &Expr) -> Ty {
        match &e.kind {
            ExprKind::If { cond, then_block, else_expr } => {
                self.cx.scopes.push(Vec::new());
                self.if_cond(cond);
                let t1 = self.block(then_block, None, true);
                self.cx.scopes.pop();
                let t2 = match else_expr {
                    Some(x) => self.expr_discard(x),
                    None => Ty::Unit,
                };
                let t = if matches!(t1, Ty::Never) && matches!(t2, Ty::Never) { Ty::Never } else { Ty::Unit };
                self.prog.tables.expr_ty.insert(e.id, t.clone());
                t
            }
            ExprKind::Block(b) => {
                let t = self.block(b, None, true);
                self.prog.tables.expr_ty.insert(e.id, t.clone());
                t
            }
            ExprKind::Match { scrutinee, arms } => {
                let t = self.match_expr(e, scrutinee, arms, None, true);
                self.prog.tables.expr_ty.insert(e.id, t.clone());
                t
            }
            _ => {
                let t = self.expr(e, None);
                let z = self.shallow(&t);
                if let Ty::Result(..) = z {
                    let mut d = Diagnostic::error("E2002", e.span, "this `Result` is ignored: handle the error, propagate it with `?`, or discard it explicitly");
                    let ret = self.shallow(&self.current_ret());
                    if matches!(ret, Ty::Result(..) | Ty::Error) {
                        d = d.fix(Fix::manual("Propagate the error with `?`", vec![Edit { span: e.span.empty_at_end(), replacement: "?".into() }]));
                    }
                    d = d.fix(Fix::manual("Discard explicitly with `let _ =`", vec![Edit { span: e.span.empty_at_start(), replacement: "let _ = ".into() }]));
                    self.diags.push(d);
                }
                t
            }
        }
    }

    fn kw_span(s: &ast::Stmt) -> Span {
        Span::new(s.span.file, s.span.start, s.span.start + 3)
    }

    /// `let x = value else { ... }` and `var x = value else { ... }`: checks that `value` is an
    /// optional and that the `else` block leaves the scope; returns the type `x` gets.
    fn else_value(&mut self, value: &Expr, ann: Option<Ty>, eb: &ast::Block, kw: &str) -> Ty {
        let vt = match &ann {
            Some(a) => self.expr(value, Some(&Ty::opt(a.clone()))),
            None => self.expr(value, None),
        };
        let inner = match self.shallow(&vt) {
            Ty::Opt(i) => *i,
            Ty::Error | Ty::Never => Ty::Error,
            Ty::Var(_) => {
                let i = self.fresh();
                self.unify(&vt, &Ty::opt(i.clone()));
                i
            }
            Ty::Result(ok, _) => {
                let ts = self.ty_str(&vt);
                self.diags.push(
                    Diagnostic::error("E2001", value.span, format!("`{kw} ... else` needs an optional value, found `{ts}`"))
                        .help("`.ok()` turns a `Result` into an optional (the error is dropped); use `match` to keep the error")
                        .fix(append_call_fix(value, "Convert with `.ok()`", ".ok()")),
                );
                (*ok).clone()
            }
            _ => {
                let ts = self.ty_str(&vt);
                self.err("E2001", value.span, format!("`{kw} ... else` needs an optional value, found `{ts}`"));
                Ty::Error
            }
        };
        if let Some(a) = &ann {
            if !self.coerce(&inner, a) {
                self.mismatch(value, a, &inner);
            }
        }
        let et = self.block(eb, None, true);
        if !matches!(self.shallow(&et), Ty::Never | Ty::Error) {
            self.err("E2001", eb.span, format!("the `else` block of `{kw} ... else` must leave the scope (return, break, continue or panic)"));
        }
        ann.unwrap_or(inner)
    }

    /// Returns true if the statement always diverges.
    fn stmt(&mut self, s: &ast::Stmt) -> bool {
        match &s.kind {
            StmtKind::Let { pat, ty, value, else_block, .. } => {
                let m = self.cx.module;
                let gens = self.cx.generics.clone();
                let st = self.cx.self_ty.clone();
                let ann = ty.as_ref().map(|t| self.resolve_type(t, m, &gens, st.as_ref()));
                if let Some(eb) = else_block {
                    let bt = self.else_value(value, ann, eb, "let");
                    self.bind_letpat(pat, bt, false, Self::kw_span(s));
                } else {
                    let vt = match &ann {
                        Some(a) => {
                            self.check_expr(value, a);
                            a.clone()
                        }
                        None => self.expr(value, None),
                    };
                    self.bind_letpat(pat, vt, false, Self::kw_span(s));
                }
                false
            }
            StmtKind::Var { name, ty, value, else_block } => {
                let m = self.cx.module;
                let gens = self.cx.generics.clone();
                let st = self.cx.self_ty.clone();
                let ann = ty.as_ref().map(|t| self.resolve_type(t, m, &gens, st.as_ref()));
                let vt = match (else_block, ann) {
                    (Some(eb), ann) => self.else_value(value, ann, eb, "var"),
                    (None, Some(a)) => {
                        self.check_expr(value, &a);
                        a
                    }
                    (None, None) => self.expr(value, None),
                };
                let id = self.declare_local(name, vt, true);
                self.decl_kw.insert(id, Self::kw_span(s));
                false
            }
            StmtKind::Expr(e) => matches!(self.expr_discard(e), Ty::Never),
            StmtKind::Return(v) => {
                let ret = self.current_ret();
                match v {
                    Some(x) => {
                        self.check_expr(x, &ret);
                    }
                    None => {
                        if !self.coerce(&Ty::Unit, &ret) {
                            let rs = self.ty_str(&ret);
                            self.err("E2021", s.span, format!("`return` needs a value of type `{rs}`"));
                        }
                    }
                }
                true
            }
            StmtKind::Break | StmtKind::Continue => {
                match self.cx.loops.last_mut() {
                    Some(b) => {
                        if matches!(s.kind, StmtKind::Break) {
                            *b = true;
                        }
                    }
                    None => self.err("E2019", s.span, "`break`/`continue` can only be used inside a loop"),
                }
                true
            }
            StmtKind::For { pat, iter, key, body } => {
                if let Some(k) = key {
                    if !self.cx.ui {
                        self.err("E2025", k.span, "`key` belongs to a `for` that draws views, directly in a view's body");
                    }
                }
                self.cx.scopes.push(Vec::new());
                let elem = match &iter.kind {
                    ExprKind::Range { lo, hi, .. } => {
                        self.check_expr(lo, &Ty::Int);
                        self.check_expr(hi, &Ty::Int);
                        self.prog.tables.expr_ty.insert(iter.id, Ty::Int);
                        Ty::Int
                    }
                    _ => {
                        let it = self.expr(iter, None);
                        match self.shallow(&it) {
                            Ty::List(t) | Ty::Set(t) => *t,
                            Ty::Map(k, v) => Ty::Tuple(vec![*k, *v]),
                            Ty::Error => Ty::Error,
                            Ty::Str => {
                                self.diags.push(
                                    Diagnostic::error("E2018", iter.span, "a `Str` is not iterable: choose characters or bytes explicitly")
                                        .fix(append_call_fix(iter, "Iterate characters with `.chars()`", ".chars()")),
                                );
                                Ty::Str
                            }
                            Ty::Var(_) => {
                                self.err("E2008", iter.span, "the type of this value must be known here; add a type annotation");
                                Ty::Error
                            }
                            other => {
                                let ts = self.ty_str(&other);
                                self.err("E2018", iter.span, format!("cannot iterate over `{ts}`"));
                                Ty::Error
                            }
                        }
                    }
                };
                self.bind_letpat(pat, elem, false, Self::kw_span(s));
                if let (Some(k), true) = (key, self.cx.ui) {
                    let kt = self.expr(k, None);
                    self.check_key_type(&kt, k.span);
                }
                self.cx.loops.push(false);
                let drawn = self.cx.ui_calls;
                self.block(body, None, true);
                if self.cx.ui && key.is_none() && self.cx.ui_calls > drawn {
                    let at = iter.span.empty_at_end();
                    self.diags.push(
                        Diagnostic::error("E2025", s.span.empty_at_start().to(iter.span), "a `for` that draws views needs `key`: a value that tells the items apart")
                            .help("`key` lets the page keep an item's widgets when the list changes, instead of redrawing every one")
                            .fix(Fix::manual("Add `key ...`", vec![Edit { span: at, replacement: " key it.id".into() }])),
                    );
                }
                self.cx.loops.pop();
                self.cx.scopes.pop();
                false
            }
            StmtKind::While { cond, body } => {
                self.cx.scopes.push(Vec::new());
                self.if_cond(cond);
                self.cx.loops.push(false);
                self.block(body, None, true);
                self.cx.loops.pop();
                self.cx.scopes.pop();
                false
            }
            StmtKind::Loop(body) => {
                self.cx.loops.push(false);
                self.block(body, None, true);
                let broke = self.cx.loops.pop().unwrap_or(true);
                !broke
            }
            StmtKind::With { effect, provider, body } => {
                if effect.name != "net" {
                    self.err("E9001", effect.span, format!("`with {}` is not implemented yet (only `with net = ...`)", effect.name));
                    self.expr(provider, None);
                } else {
                    let np = self.prog.known.net_provider.map(|a| Ty::Adt(a, Vec::new())).unwrap_or(Ty::Error);
                    self.check_expr(provider, &np);
                }
                self.block(body, None, true);
                false
            }
            StmtKind::Expect(e) => {
                if !self.cx.is_test {
                    self.diags.push(
                        Diagnostic::error("E2001", s.span, "`expect` can only be used in tests")
                            .fix(Fix::manual("Use `assert(...)`", vec![Edit { span: Self::expect_kw(s), replacement: "assert(".into() }, Edit { span: e.span.empty_at_end(), replacement: ")".into() }])),
                    );
                }
                self.check_expr(e, &Ty::Bool);
                false
            }
            StmtKind::Fn(f) => {
                if self.cx.in_view && self.cx.lambdas.is_empty() && self.cx.scopes.len() == self.cx.view_depth {
                    self.view_fn(f);
                } else if self.cx.in_view {
                    self.err("E2026", f.sig.name.span, "a function inside a view is declared at the top of its body");
                } else {
                    self.err("E9001", f.sig.name.span, "nested functions are not implemented yet; use a closure or a module-level function");
                }
                false
            }
            StmtKind::State { name, ty, value } => {
                if !self.cx.in_view {
                    self.err("E2026", name.span, "`state` is only valid inside views");
                    self.expr(value, None);
                    return false;
                }
                if !self.cx.lambdas.is_empty() || self.cx.scopes.len() != self.cx.view_depth {
                    self.err("E2026", name.span, "`state` is declared at the top of a view's body");
                    self.expr(value, None);
                    return false;
                }
                let t = match ty {
                    Some(te) => {
                        let m = self.cx.module;
                        let gens = self.cx.generics.clone();
                        let t = self.resolve_type(te, m, &gens, None);
                        self.check_expr(value, &t);
                        t
                    }
                    None => self.expr(value, None),
                };
                let id = self.declare_local(name, t, true);
                self.prog.tables.state_locals.insert(id);
                false
            }
            StmtKind::Task { deps, body } => {
                let top = self.cx.in_view && self.cx.lambdas.is_empty() && self.cx.scopes.len() == self.cx.view_depth;
                if !top {
                    let msg = if self.cx.in_view { "`task` is declared at the top of a view's body" } else { "`task` is only valid inside views" };
                    self.err("E2026", Span::new(s.span.file, s.span.start, s.span.start + 4), msg);
                }
                for d in deps {
                    self.expr(d, None);
                }
                self.task_body(body);
                false
            }
            StmtKind::Error => false,
        }
    }

    /// `fn add() { ... }` inside a view: a closure over the view's locals that may change its
    /// `state`.
    /// The type of a view's function, from its signature (reported once, here).
    fn view_fn_ty(&mut self, f: &ast::FnDecl) -> Ty {
        let m = self.cx.module;
        let gens = self.cx.generics.clone();
        let mut ptys = Vec::new();
        for p in &f.sig.params {
            if p.is_mut {
                self.err("E2026", p.name.span, "a function inside a view cannot take `mut` parameters");
            }
            let t = match &p.ty {
                Some(te) => self.resolve_type(te, m, &gens, None),
                None => {
                    self.err("E2007", p.name.span, format!("parameter `{}` needs a type", p.name.name));
                    Ty::Error
                }
            };
            ptys.push(t);
        }
        let ret = match &f.sig.ret {
            Some(te) => self.resolve_type(te, m, &gens, None),
            None => Ty::Unit,
        };
        if let Some(es) = &f.sig.effects {
            if let Some(first) = es.first() {
                self.err("E2026", first.span, "a function inside a view has the view's effects: remove `uses ...`");
            }
        }
        Ty::Fn(ptys, Box::new(ret))
    }

    /// The body of a view's function (declared up front by `check_fn`).
    fn view_fn(&mut self, f: &ast::FnDecl) {
        let Some(l) = self.prog.tables.bindings.get(&f.sig.name.span).copied() else { return };
        let Ty::Fn(ptys, ret) = self.prog.tables.locals[l as usize].ty.clone() else { return };
        let ret = *ret;
        let saved_loops = std::mem::take(&mut self.cx.loops);
        let saved_ui = std::mem::replace(&mut self.cx.ui, false);
        self.cx.lambdas.push(LambdaFrame { ret: ret.clone(), captures: Vec::new(), calls: Vec::new(), indirect: false, saved_loops });
        self.cx.scopes.push(Vec::new());
        for (p, t) in f.sig.params.iter().zip(ptys.iter()) {
            self.declare_local(&p.name, t.clone(), false);
        }
        let unit = matches!(self.shallow(&ret), Ty::Unit);
        let bt = self.block(&f.body, Some(&ret), unit);
        if !unit && !self.coerce(&bt, &ret) {
            let (x, y) = (self.ty_str(&ret), self.ty_str(&bt));
            self.err("E2001", f.body.span, format!("`{}` must return `{x}`, but its body produces `{y}`", f.sig.name.name));
        }
        self.cx.scopes.pop();
        let fr = self.cx.lambdas.pop().unwrap();
        self.cx.loops = fr.saved_loops;
        self.cx.ui = saved_ui;
    }

    /// `task(deps) { ... }`: code that runs when the view appears and again when a
    /// dependency changes; like a view's `fn`, it may change `state` and draws nothing.
    fn task_body(&mut self, b: &ast::Block) {
        let saved_loops = std::mem::take(&mut self.cx.loops);
        let saved_ui = std::mem::replace(&mut self.cx.ui, false);
        self.cx.lambdas.push(LambdaFrame { ret: Ty::Unit, captures: Vec::new(), calls: Vec::new(), indirect: false, saved_loops });
        self.block(b, Some(&Ty::Unit), true);
        let fr = self.cx.lambdas.pop().unwrap();
        self.cx.loops = fr.saved_loops;
        self.cx.ui = saved_ui;
    }

    /// A trailing `{ ... }` on a view call: the view's `content`, a closure that draws.
    fn content_block(&mut self, e: &Expr, b: &ast::Block) -> Ty {
        let saved_loops = std::mem::take(&mut self.cx.loops);
        self.cx.lambdas.push(LambdaFrame { ret: Ty::Unit, captures: Vec::new(), calls: Vec::new(), indirect: false, saved_loops });
        let t = self.block(b, None, true);
        self.prog.tables.expr_ty.insert(e.id, t);
        let fr = self.cx.lambdas.pop().unwrap();
        self.cx.loops = fr.saved_loops;
        self.prog.tables.captures.insert(e.id, fr.captures);
        self.lambda_info.insert(e.id, LambdaInfo { calls: fr.calls, indirect: fr.indirect });
        Ty::Fn(Vec::new(), Box::new(Ty::Unit))
    }

    /// `bind x`: `x` must be a `state` of this view, and the parameter a `Binding<T>`.
    fn bind_arg(&mut self, a: &ast::Arg, pt: &Ty, pname: &str) {
        let vt = self.expr(&a.value, None);
        let is_state = match &a.value.kind {
            ExprKind::Name(id) => self.lookup_local(&id.name).is_some_and(|l| self.prog.tables.state_locals.contains(&l)),
            _ => false,
        };
        if !is_state {
            let is_binding = matches!(&vt, Ty::Adt(b, _) if Some(*b) == self.prog.known.binding);
            if let (true, ExprKind::Name(id)) = (is_binding, &a.value.kind) {
                // A `Binding` parameter is passed on as it is.
                self.diags.push(
                    Diagnostic::error("E2027", a.value.span, format!("`{}` is already a binding: pass it on without `bind`", id.name))
                        .fix(unbind_fix(a, &id.name)),
                );
                return;
            }
            self.err("E2027", a.value.span, "`bind` takes a `state` variable of this view");
            return;
        }
        let Some(b) = self.prog.known.binding else { return };
        if !self.unify(&Ty::Adt(b, vec![vt]), pt) {
            let ps = self.ty_str(pt);
            self.diags.push(
                Diagnostic::error("E2027", a.span, format!("parameter `{pname}` takes `{ps}`, not a binding"))
                    .fix(match &a.value.kind {
                        ExprKind::Name(id) => unbind_fix(a, &id.name),
                        _ => Fix::new("Remove `bind`", vec![Edit { span: Span::new(a.span.file, a.span.start, a.value.span.start), replacement: String::new() }]),
                    }),
            );
            return;
        }
        self.prog.tables.bind_args.insert(a.value.id);
    }

    fn expect_kw(s: &ast::Stmt) -> Span {
        Span::new(s.span.file, s.span.start, s.span.start + 7)
    }

    fn bind_letpat(&mut self, pat: &LetPat, ty: Ty, mutable: bool, kw: Span) {
        match pat {
            LetPat::Name(id) => {
                let l = self.declare_local(id, ty, mutable);
                self.decl_kw.insert(l, kw);
            }
            LetPat::Wild(_) => {}
            LetPat::Tuple(ps, span) => {
                let t = self.shallow(&ty);
                let tys = match t {
                    Ty::Tuple(ts) if ts.len() == ps.len() => ts,
                    Ty::Var(_) => {
                        let ts: Vec<Ty> = ps.iter().map(|_| self.fresh()).collect();
                        self.unify(&ty, &Ty::Tuple(ts.clone()));
                        ts
                    }
                    Ty::Error => ps.iter().map(|_| Ty::Error).collect(),
                    other => {
                        let ts = self.ty_str(&other);
                        self.err("E2001", *span, format!("cannot destructure `{ts}` into {} values", ps.len()));
                        ps.iter().map(|_| Ty::Error).collect()
                    }
                };
                self.prog.tables.pat_ty.insert(*span, Ty::Tuple(tys.clone()));
                for (p, t) in ps.iter().zip(tys) {
                    self.bind_letpat(p, t, mutable, kw);
                }
            }
        }
    }

    // ================================================================ expressions

    pub(crate) fn expr(&mut self, e: &Expr, exp: Option<&Ty>) -> Ty {
        let t = self.expr_inner(e, exp);
        self.prog.tables.expr_ty.insert(e.id, t.clone());
        t
    }

    pub(crate) fn check_expr(&mut self, e: &Expr, want: &Ty) -> Ty {
        let t = self.expr(e, Some(want));
        if !self.coerce(&t, want) {
            self.mismatch(e, want, &t);
        }
        t
    }

    fn expr_inner(&mut self, e: &Expr, exp: Option<&Ty>) -> Ty {
        match &e.kind {
            ExprKind::Int(_) => {
                // An Int literal is also a Float or a Decimal where one is expected.
                if let Some(x) = exp {
                    match self.shallow(x) {
                        Ty::Float => return Ty::Float,
                        Ty::Decimal => return Ty::Decimal,
                        Ty::Opt(i) => match self.shallow(&i) {
                            Ty::Float => return Ty::Float,
                            Ty::Decimal => return Ty::Decimal,
                            _ => {}
                        },
                        _ => {}
                    }
                }
                Ty::Int
            }
            ExprKind::Float(..) => {
                let wants_decimal = exp.is_some_and(|x| match self.shallow(x) {
                    Ty::Decimal => true,
                    Ty::Opt(i) => matches!(self.shallow(&i), Ty::Decimal),
                    _ => false,
                });
                if wants_decimal {
                    self.diags.push(decimal_literal_error(e, "a Float literal where a `Decimal` is expected"));
                    return Ty::Decimal;
                }
                Ty::Float
            }
            ExprKind::Decimal(_) => Ty::Decimal,
            ExprKind::Bool(_) => Ty::Bool,
            ExprKind::NoneLit => match exp.map(|x| self.shallow(x)) {
                Some(Ty::Opt(t)) => Ty::Opt(t),
                _ => {
                    let v = self.fresh();
                    Ty::opt(v)
                }
            },
            ExprKind::SelfVal => match self.cx.self_ty.clone() {
                Some(t) => {
                    self.prog.tables.res.insert(e.id, Res::SelfVal);
                    t
                }
                None => {
                    self.err("E1001", e.span, "`self` is only available inside methods");
                    Ty::Error
                }
            },
            ExprKind::Str(segs) => {
                self.interp_segs(segs);
                self.literal_braces(e.span);
                Ty::Str
            }
            ExprKind::Tagged { tag, parts } => {
                self.interp_segs(parts);
                self.literal_braces(e.span);
                match tag.name.as_str() {
                    "url" => self.prog.known.url.map(|a| Ty::Adt(a, Vec::new())).unwrap_or(Ty::Error),
                    "sql" | "html" => {
                        self.err("E9001", tag.span, format!("`{}\"...\"` literals are not implemented yet", tag.name));
                        Ty::Error
                    }
                    _ => {
                        let mut d = Diagnostic::error("E5001", tag.span, format!("unknown string tag `{}`", tag.name)).note("known tags: url, sql, html, r (raw)");
                        if let Some(s) = did_you_mean(&tag.name, ["url", "sql", "html"]) {
                            d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: tag.span, replacement: s }]));
                        }
                        self.diags.push(d);
                        Ty::Error
                    }
                }
            }
            ExprKind::Name(id) => self.name_expr(e, id),
            ExprKind::ImplicitMember(name) => {
                let Some((adt, args)) = self.enum_from_expected(exp, &name.name) else {
                    self.err("E1011", e.span, format!("cannot tell which enum `.{}` belongs to here; write `Type.{}`", name.name, name.name));
                    return Ty::Error;
                };
                self.unit_variant_value(e, adt, args, name)
            }
            ExprKind::Field { base, name, optional } => self.field_expr(e, base, name, *optional),
            ExprKind::Call { callee, type_args, args, trailing, .. } => {
                if !type_args.is_empty() {
                    let m = self.cx.module;
                    let gens = self.cx.generics.clone();
                    let st = self.cx.self_ty.clone();
                    let tys: Vec<Ty> = type_args.iter().map(|t| self.resolve_type(t, m, &gens, st.as_ref())).collect();
                    let sp = type_args[0].span.to(type_args.last().unwrap().span);
                    self.explicit_targs.insert(e.id, (tys, sp));
                }
                let t = self.call_expr(e, callee, args, trailing.as_deref(), exp);
                if let Some((_, sp)) = self.explicit_targs.remove(&e.id) {
                    self.err("E2016", sp, "only a generic function takes type arguments");
                }
                t
            }
            ExprKind::Index { base, index } => {
                let bt = self.expr(base, None);
                match self.shallow(&bt) {
                    Ty::List(t) => {
                        self.check_expr(index, &Ty::Int);
                        *t
                    }
                    Ty::Map(k, v) => {
                        self.check_expr(index, &k);
                        self.opt_of(*v)
                    }
                    Ty::Bytes => {
                        self.check_expr(index, &Ty::Int);
                        Ty::Int
                    }
                    Ty::Str => {
                        self.expr(index, None);
                        self.err("E2018", e.span, "strings cannot be indexed: use `.chars()` or `.slice(start, end)`");
                        Ty::Error
                    }
                    Ty::Error => {
                        self.expr(index, None);
                        Ty::Error
                    }
                    other => {
                        self.expr(index, None);
                        let ts = self.ty_str(&other);
                        self.err("E2018", e.span, format!("cannot index into `{ts}`"));
                        Ty::Error
                    }
                }
            }
            ExprKind::Try(inner) => self.try_expr(e, inner),
            ExprKind::Unary { op, expr } => match op {
                UnOp::Not => {
                    self.check_expr(expr, &Ty::Bool);
                    Ty::Bool
                }
                UnOp::Neg => {
                    let t = self.expr(expr, exp);
                    match self.shallow(&t) {
                        Ty::Int | Ty::Float | Ty::Decimal | Ty::Error => t,
                        other => {
                            let ts = self.ty_str(&other);
                            self.err("E2018", e.span, format!("cannot negate `{ts}`"));
                            Ty::Error
                        }
                    }
                }
            },
            ExprKind::Binary { op, lhs, rhs } => self.binary(e, *op, lhs, rhs, exp),
            ExprKind::Is { expr, pat } => {
                let t = self.expr(expr, None);
                self.pattern(pat, &t, false);
                Ty::Bool
            }
            ExprKind::Range { .. } => {
                self.err("E9001", e.span, "ranges are only supported in `for` loops for now (use `xs.slice(a, b)` for sub-lists)");
                Ty::Error
            }
            ExprKind::Paren(x) => self.expr(x, exp),
            ExprKind::Tuple(xs) => {
                if xs.is_empty() {
                    return Ty::Unit;
                }
                let exps: Option<Vec<Ty>> = match exp.map(|t| self.shallow(t)) {
                    Some(Ty::Tuple(ts)) if ts.len() == xs.len() => Some(ts),
                    _ => None,
                };
                let mut tys = Vec::new();
                for (i, x) in xs.iter().enumerate() {
                    let t = match &exps {
                        Some(ts) => {
                            self.check_expr(x, &ts[i]);
                            ts[i].clone()
                        }
                        None => self.expr(x, None),
                    };
                    tys.push(t);
                }
                Ty::Tuple(tys)
            }
            ExprKind::List(xs, _) => {
                let et = match exp.map(|t| self.shallow(t)) {
                    Some(Ty::List(t)) => *t,
                    Some(Ty::Opt(o)) => match self.shallow(&o) {
                        Ty::List(t) => *t,
                        _ => self.fresh(),
                    },
                    _ => self.fresh(),
                };
                for x in xs {
                    self.check_expr(x, &et);
                }
                Ty::list(et)
            }
            ExprKind::Map(entries, _) => {
                let (kt, vt) = match exp.map(|t| self.shallow(t)) {
                    Some(Ty::Map(k, v)) => (*k, *v),
                    _ => (self.fresh(), self.fresh()),
                };
                for (k, v) in entries {
                    self.check_expr(k, &kt);
                    self.check_expr(v, &vt);
                }
                self.check_key_type(&kt, e.span);
                Ty::Map(Box::new(kt), Box::new(vt))
            }
            ExprKind::Record { path, fields, .. } => self.record_expr(e, path, fields, exp),
            ExprKind::If { cond, then_block, else_expr } => {
                self.cx.scopes.push(Vec::new());
                self.if_cond(cond);
                match else_expr {
                    None => {
                        self.block(then_block, None, true);
                        self.cx.scopes.pop();
                        Ty::Unit
                    }
                    Some(els) => {
                        let t1 = self.block(then_block, exp, false);
                        self.cx.scopes.pop();
                        let hint = match exp {
                            Some(x) => Some(x.clone()),
                            None if !matches!(self.shallow(&t1), Ty::Never) => Some(t1.clone()),
                            None => None,
                        };
                        let t2 = self.expr(els, hint.as_ref());
                        self.join(t1, t2, els)
                    }
                }
            }
            ExprKind::Match { scrutinee, arms } => self.match_expr(e, scrutinee, arms, exp, false),
            ExprKind::Lambda { params, ret, body, .. } => self.lambda(e, params, ret.as_ref(), body, exp),
            ExprKind::Block(b) if self.prog.tables.content_blocks.contains(&e.id) => self.content_block(e, b),
            ExprKind::Block(b) => self.block(b, exp, false),
            ExprKind::Scope(_) | ExprKind::Spawn(_) => {
                self.err("E9001", e.span, "structured concurrency (`scope`/`spawn`) is not implemented yet");
                Ty::Error
            }
            ExprKind::Assign { target, op, value } => {
                self.assign(e, target, *op, value);
                Ty::Unit
            }
            ExprKind::Error => Ty::Error,
        }
    }

    fn check_key_type(&mut self, k: &Ty, span: Span) {
        match self.shallow(k) {
            Ty::Int | Ty::Str | Ty::Bool | Ty::Var(_) | Ty::Error | Ty::Param(_) => {}
            other => {
                let ts = self.ty_str(&other);
                self.err("E9001", span, format!("map keys and set elements of type `{ts}` are not supported yet (use Int, Str or Bool)"));
            }
        }
    }

    /// `"{x}"` with a local `x` is literal text in AIOL, but would interpolate in Rust or Python.
    fn literal_braces(&mut self, span: Span) {
        let m = self.cx.module as usize;
        let found: Vec<(Span, String)> = self.prog.modules[m]
            .file
            .literal_braces
            .iter()
            .filter(|(s, _)| s.file == span.file && s.start >= span.start && s.end <= span.end)
            .cloned()
            .collect();
        for (s, name) in found {
            if self.lookup_local(&name).is_some() {
                self.diags.push(
                    Diagnostic::warning("W2004", s, format!("`{{{name}}}` is literal text; to insert the value of `{name}`, write `${{{name}}}`"))
                        .help(format!("AIOL interpolates `${{...}}`; to keep the braces as text, write `\\{{{name}}}`"))
                        .fix(Fix::manual(format!("Interpolate `{name}`"), vec![Edit { span: s, replacement: format!("${{{name}}}") }])),
                );
            }
        }
    }

    fn interp_segs(&mut self, segs: &[ast::StrSeg]) {
        for s in segs {
            if let ast::StrSeg::Expr(x) = s {
                let t = self.expr(x, None);
                match self.shallow(&t) {
                    Ty::Fn(..) => self.err("E2018", x.span, "functions cannot be shown as text"),
                    Ty::Opt(inner) if !self.prog.modules[self.cx.module as usize].is_std => {
                        // `"{m[k]}"` prints `none` for a missing key: almost never what was meant.
                        let shown = self.ty_str(&t);
                        let default = match self.shallow(&inner) {
                            Ty::Int => "0",
                            Ty::Float => "0.0",
                            Ty::Bool => "false",
                            Ty::Str => "\"\"",
                            _ => "...",
                        };
                        let at = Span::new(x.span.file, x.span.end, x.span.end);
                        let fix = Fix::manual(format!("Show `{default}` when missing"), vec![Edit { span: at, replacement: format!(" ?? {default}") }]);
                        self.diags.push(
                            Diagnostic::warning("W2003", x.span, format!("this value is `{shown}`: it is shown as `none` when missing"))
                                .help("give a default with `??`, or unwrap it first with `if let`")
                                .fix(fix),
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    fn join(&mut self, a: Ty, b: Ty, b_expr: &Expr) -> Ty {
        let sa = self.shallow(&a);
        let sb = self.shallow(&b);
        if matches!(sa, Ty::Never) {
            return b;
        }
        if matches!(sb, Ty::Never) {
            return a;
        }
        if self.coerce(&b, &a) {
            return a;
        }
        if self.coerce(&a, &b) {
            return b;
        }
        let (x, y) = (self.ty_str(&a), self.ty_str(&b));
        self.err("E2001", b_expr.span, format!("branches have different types: `{x}` and `{y}`"));
        a
    }

    fn if_cond(&mut self, cond: &IfCond) {
        match cond {
            IfCond::Expr(c) => {
                self.check_expr(c, &Ty::Bool);
            }
            IfCond::Let { pat, value } => {
                let t = self.expr(value, None);
                self.pattern(pat, &t, true);
            }
        }
    }

    fn name_expr(&mut self, e: &Expr, id: &ast::Ident) -> Ty {
        if let Some(l) = self.lookup_local(&id.name) {
            self.prog.tables.res.insert(e.id, Res::Local(l));
            return self.use_local(l);
        }
        let m = self.cx.module;
        match self.scopes[m as usize].values.get(&id.name).cloned() {
            Some(ValueItem::Fn(f)) => return self.fn_ref(e, f),
            Some(ValueItem::Const(c)) => {
                self.prog.tables.res.insert(e.id, Res::Const(c));
                return self.prog.consts[c as usize].ty.clone();
            }
            None => {}
        }
        if self.scopes[m as usize].mod_aliases.contains_key(&id.name) {
            self.err("E2001", e.span, format!("`{}` is a module, not a value", id.name));
            return Ty::Error;
        }
        if is_pascal(&id.name) && (self.lookup_type_name(m, &id.name).is_some() || ["Int", "Float", "Decimal", "Str", "Bool"].contains(&id.name.as_str())) {
            self.diags.push(Diagnostic::error("E2001", e.span, format!("`{}` is a type, not a value", id.name)).help(format!("to build a record write `{} {{ field: value }}`", id.name)));
            return Ty::Error;
        }
        if id.name == "null" || id.name == "nil" || id.name == "None" || id.name == "undefined" {
            self.diags.push(
                Diagnostic::error("E1001", e.span, format!("`{}` does not exist in AIOL; the empty optional is `none`", id.name))
                    .fix(Fix::new("Use `none`", vec![Edit { span: e.span, replacement: "none".into() }])),
            );
            return Ty::Error;
        }
        // A module that is not imported (`io.print(...)` without `use std.io`).
        if let Some(full) = self.unimported_module(&id.name) {
            let d = Diagnostic::error("E1002", e.span, format!("module `{}` is not imported", id.name)).fix(self.add_use_fix(&full));
            self.diags.push(d);
            return Ty::Error;
        }
        // Unknown name.
        let mut cands: Vec<String> = Vec::new();
        for s in &self.cx.scopes {
            cands.extend(s.iter().map(|(n, _)| n.clone()));
        }
        cands.extend(self.scopes[m as usize].values.keys().cloned());
        let mods: Vec<String> = self.scopes[m as usize].mod_aliases.keys().cloned().collect();
        let mut d = Diagnostic::error("E1001", e.span, format!("cannot find `{}` in this scope", id.name));
        if let Some(s) = did_you_mean(&id.name, cands.iter().map(|s| s.as_str())) {
            d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: e.span, replacement: s }]));
        } else if let Some(s) = did_you_mean(&id.name, mods.iter().map(|s| s.as_str())) {
            // A module is a guess, never applied on its own: an unknown local `to` is not `io`.
            d = d.fix(Fix::manual(format!("Use the module `{s}`"), vec![Edit { span: e.span, replacement: s }]));
        } else if let Some((mname, _)) = self.find_fn_in_other_modules(&id.name) {
            let alias = mname.rsplit('.').next().unwrap_or("").to_string();
            d = d.help(format!("`{}` is defined in `{mname}`: add `use {mname}` and call `{alias}.{}`", id.name, id.name));
        }
        self.diags.push(d);
        Ty::Error
    }

    /// `std.<name>` or `app.<name>` when such a module exists.
    fn unimported_module(&self, name: &str) -> Option<String> {
        let std_name = format!("std.{name}");
        let app_name = format!("app.{name}");
        self.prog.modules.iter().map(|m| &m.name).find(|n| **n == std_name || **n == app_name).filter(|n| n.as_str() != "std.core").cloned()
    }

    /// A fix inserting `use <module>` after the file's last `use` (or at its top).
    fn add_use_fix(&self, module: &str) -> Fix {
        let file = &self.prog.modules[self.cx.module as usize].file;
        let last_use = file.items.iter().filter(|i| matches!(i.kind, aiol_syntax::ast::ItemKind::Use(_))).map(|i| i.span).last();
        let (at, text) = match last_use {
            Some(sp) => (Span::new(sp.file, sp.end, sp.end), format!("\nuse {module}")),
            None => (Span::new(file.file, 0, 0), format!("use {module}\n\n")),
        };
        Fix::new(format!("Add `use {module}`"), vec![Edit { span: at, replacement: text }])
    }

    fn find_fn_in_other_modules(&self, name: &str) -> Option<(String, FnId)> {
        for (mi, m) in self.prog.modules.iter().enumerate() {
            if mi as ModId == self.cx.module {
                continue;
            }
            if let Some(ValueItem::Fn(f)) = self.scopes[mi].values.get(name) {
                if self.prog.fns[*f as usize].is_pub {
                    return Some((m.name.clone(), *f));
                }
            }
        }
        None
    }

    /// A function used as a value.
    fn fn_ref(&mut self, e: &Expr, f: FnId) -> Ty {
        self.ensure_checked_if_inferred(f);
        let sig = self.prog.fns[f as usize].sig.clone();
        let targs: Vec<Ty> = sig.generics.iter().map(|_| self.fresh()).collect();
        self.prog.tables.res.insert(e.id, Res::Fn(f, targs.clone()));
        self.record_call(f, e.span);
        Ty::Fn(sig.params.iter().map(|p| p.ty.subst(&targs)).collect(), Box::new(sig.ret.subst(&targs)))
    }

    fn ensure_checked_if_inferred(&mut self, f: FnId) {
        let d = &self.prog.fns[f as usize];
        if !d.has_ret_annotation && !d.is_pub && d.abi.is_none() && !d.checked {
            self.ensure_checked(f);
        }
    }

    /// `Type.Variant` with no payload used as a value.
    fn unit_variant_value(&mut self, e: &Expr, adt: AdtId, args: Vec<Ty>, name: &ast::Ident) -> Ty {
        let variants = self.prog.adts[adt as usize].variants().to_vec();
        match variants.iter().position(|v| v.name == name.name) {
            Some(vi) => {
                if !variants[vi].fields.is_empty() {
                    self.err("E2005", e.span, format!("variant `{}` needs {} value(s): `{}(...)`", name.name, variants[vi].fields.len(), name.name));
                }
                self.prog.tables.res.insert(e.id, Res::Variant(adt, vi as u32, args.clone()));
                Ty::Adt(adt, args)
            }
            None => {
                self.unknown_variant(name, adt);
                Ty::Error
            }
        }
    }

    fn unknown_variant(&mut self, name: &ast::Ident, adt: AdtId) {
        let a = &self.prog.adts[adt as usize];
        let names: Vec<String> = a.variants().iter().map(|v| v.name.clone()).collect();
        let mut d = Diagnostic::error("E1011", name.span, format!("`{}` has no variant `{}`", a.name, name.name)).note(format!("variants: {}", names.join(", ")));
        if let Some(s) = did_you_mean(&name.name, names.iter().map(|s| s.as_str())) {
            d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: name.span, replacement: s }]));
        }
        self.diags.push(d);
    }

    /// The enum (and its type arguments) that an implicit member `.X` refers to.
    fn enum_from_expected(&mut self, exp: Option<&Ty>, variant: &str) -> Option<(AdtId, Vec<Ty>)> {
        let t = self.shallow(exp?);
        let t = match t {
            Ty::Opt(i) => self.shallow(&i),
            t => t,
        };
        match t {
            Ty::Adt(id, args) if self.prog.adts[id as usize].is_enum() => Some((id, args)),
            Ty::Union(ms) => {
                let mut found = None;
                for m in ms {
                    if let Ty::Adt(id, args) = self.shallow(&m) {
                        if self.prog.adts[id as usize].variants().iter().any(|v| v.name == variant) {
                            if found.is_some() {
                                return None;
                            }
                            found = Some((id, args));
                        }
                    }
                }
                found
            }
            _ => None,
        }
    }

    /// If `e` names a module (and not a local), return it.
    fn expr_as_module(&mut self, e: &Expr) -> Option<ModId> {
        let ExprKind::Name(id) = &e.kind else { return None };
        if self.lookup_local(&id.name).is_some() {
            return None;
        }
        let m = self.cx.module;
        if self.scopes[m as usize].values.contains_key(&id.name) {
            return None;
        }
        let (target, _) = self.scopes[m as usize].mod_aliases.get(&id.name).cloned()?;
        self.prog.tables.res.insert(e.id, Res::Module(target));
        Some(target)
    }

    /// If `e` is a type path (`User`, `Int`, `weather.FetchError`), return the type.
    fn expr_as_type(&mut self, e: &Expr) -> Option<Ty> {
        let t = match &e.kind {
            ExprKind::Name(id) if is_pascal(&id.name) && self.lookup_local(&id.name).is_none() => {
                let simple = match id.name.as_str() {
                    "Int" => Some(Ty::Int),
                    "Float" => Some(Ty::Float),
                    "Str" => Some(Ty::Str),
                    "Bool" => Some(Ty::Bool),
                    "Bytes" => Some(Ty::Bytes),
                    "Decimal" => Some(Ty::Decimal),
                    "List" => Some(Ty::list(self.fresh())),
                    "Set" => Some(Ty::Set(Box::new(self.fresh()))),
                    "Map" => Some(Ty::Map(Box::new(self.fresh()), Box::new(self.fresh()))),
                    _ => None,
                };
                match simple {
                    Some(t) => t,
                    None => match self.lookup_type_name(self.cx.module, &id.name)? {
                        TypeItem::Adt(a) => {
                            let n = self.prog.adts[a as usize].generics.len();
                            Ty::Adt(a, (0..n).map(|_| self.fresh()).collect())
                        }
                        TypeItem::Alias(t) => t,
                        TypeItem::Interface(..) => return None,
                    },
                }
            }
            ExprKind::Field { base, name, optional: false } if is_pascal(&name.name) => {
                let m = self.expr_as_module(base)?;
                match self.scopes[m as usize].types.get(&name.name).cloned()? {
                    TypeItem::Adt(a) => {
                        if !self.prog.adts[a as usize].is_pub && m != self.cx.module {
                            self.err("E1012", name.span, format!("`{}` is private", name.name));
                        }
                        let n = self.prog.adts[a as usize].generics.len();
                        Ty::Adt(a, (0..n).map(|_| self.fresh()).collect())
                    }
                    TypeItem::Alias(t) => t,
                    TypeItem::Interface(..) => return None,
                }
            }
            _ => return None,
        };
        self.prog.tables.res.insert(e.id, Res::Type(t.clone()));
        Some(t)
    }

    fn module_member_value(&mut self, e: &Expr, m: ModId, name: &ast::Ident) -> Ty {
        match self.scopes[m as usize].values.get(&name.name).cloned() {
            Some(ValueItem::Fn(f)) => {
                self.check_pub_fn(f, m, name);
                self.fn_ref(e, f)
            }
            Some(ValueItem::Const(c)) => {
                if !self.prog.consts[c as usize].is_pub && m != self.cx.module {
                    self.err("E1012", name.span, format!("`{}` is private", name.name));
                }
                self.prog.tables.res.insert(e.id, Res::Const(c));
                self.prog.consts[c as usize].ty.clone()
            }
            None => {
                self.unknown_module_member(m, name);
                Ty::Error
            }
        }
    }

    fn check_pub_fn(&mut self, f: FnId, m: ModId, name: &ast::Ident) {
        if !self.prog.fns[f as usize].is_pub && m != self.cx.module {
            let mname = self.prog.modules[m as usize].name.clone();
            self.diags.push(Diagnostic::error("E1012", name.span, format!("`{}` is private to `{mname}`", name.name)).help("mark it `pub` if it is meant to be used from other modules"));
        }
    }

    fn unknown_module_member(&mut self, m: ModId, name: &ast::Ident) {
        let mname = self.prog.modules[m as usize].name.clone();
        let scope = &self.scopes[m as usize];
        if scope.types.contains_key(&name.name) {
            self.err("E2001", name.span, format!("`{}` is a type, not a value", name.name));
            return;
        }
        let cands: Vec<String> = scope.values.keys().filter(|k| scope.value_pub.get(*k).copied().unwrap_or(false)).cloned().collect();
        let mut d = Diagnostic::error("E1001", name.span, format!("module `{mname}` has no `{}`", name.name));
        if let Some(s) = did_you_mean(&name.name, cands.iter().map(|s| s.as_str())) {
            d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: name.span, replacement: s }]));
        } else if !cands.is_empty() {
            let mut c = cands.clone();
            c.sort();
            c.truncate(30);
            d = d.note(format!("available: {}", c.join(", "))).help(format!("run `aiol std search` or `aiol context {mname}` to see the real API"));
        }
        self.diags.push(d);
    }

    fn field_expr(&mut self, e: &Expr, base: &Expr, name: &ast::Ident, optional: bool) -> Ty {
        if !optional {
            if let Some(m) = self.expr_as_module(base) {
                return self.module_member_value(e, m, name);
            }
            if let Some(t) = self.expr_as_type(base) {
                return self.static_member_value(e, &t, name);
            }
        }
        let bt = self.expr(base, None);
        let bt = self.shallow(&bt);
        let (recv, chain) = if optional {
            match bt {
                Ty::Opt(inner) => (self.shallow(&inner), true),
                Ty::Error => return Ty::Error,
                other => {
                    let ts = self.ty_str(&other);
                    self.diags.push(
                        Diagnostic::error("E2001", name.span, format!("`?.` is only for optional values, but this is `{ts}`")).fix(Fix::new(
                            "Use `.`",
                            vec![Edit { span: Span::new(name.span.file, name.span.start.saturating_sub(2), name.span.start), replacement: ".".into() }],
                        )),
                    );
                    (other, false)
                }
            }
        } else {
            (bt, false)
        };
        let ft = self.value_field(e, &recv, name);
        if chain {
            self.opt_of(ft)
        } else {
            ft
        }
    }

    fn value_field(&mut self, e: &Expr, recv: &Ty, name: &ast::Ident) -> Ty {
        match recv {
            Ty::Adt(id, args) => {
                let adt = self.prog.adts[*id as usize].clone();
                if let AdtKind::Record(fields) = &adt.kind {
                    if let Some(i) = fields.iter().position(|f| f.name == name.name) {
                        self.prog.tables.field_index.insert(e.id, (*id, i as u32));
                        return fields[i].ty.subst(args);
                    }
                }
                self.no_field(e, recv, name, adt.fields().iter().map(|f| f.name.clone()).collect())
            }
            Ty::Tuple(ts) => match name.name.parse::<usize>() {
                Ok(i) if i < ts.len() => {
                    self.prog.tables.tuple_index.insert(e.id, i as u32);
                    ts[i].clone()
                }
                _ => {
                    let ts_ = self.ty_str(recv);
                    self.err("E1009", name.span, format!("`{ts_}` has no field `{}`", name.name));
                    Ty::Error
                }
            },
            Ty::Opt(inner) => {
                let is = self.ty_str(inner);
                let dot = Span::new(name.span.file, name.span.start.saturating_sub(1), name.span.start);
                self.diags.push(
                    Diagnostic::error("E2001", name.span, format!("this value is `{is}?` and may be `none`"))
                        .help("use `?.` to access it only when present, or unwrap it first with `??`, `if let` or `let ... else`")
                        .fix(Fix::manual("Use optional chaining `?.`", vec![Edit { span: dot, replacement: "?.".into() }])),
                );
                Ty::Error
            }
            Ty::Var(_) => {
                self.err("E2008", e.span, "the type of this value must be known here; add a type annotation");
                Ty::Error
            }
            Ty::Error => Ty::Error,
            other => {
                let o = other.clone();
                self.no_field(e, &o, name, Vec::new())
            }
        }
    }

    fn no_field(&mut self, _e: &Expr, recv: &Ty, name: &ast::Ident, fields: Vec<String>) -> Ty {
        let ts = self.ty_str(recv);
        if let Some(owner) = self.owner_of_ty(recv) {
            if self.prog.methods.contains_key(&(owner, name.name.clone())) {
                self.diags.push(
                    Diagnostic::error("E1009", name.span, format!("`{}` is a method of `{ts}`: call it with `()`", name.name))
                        .fix(Fix::new("Add `()`", vec![Edit { span: name.span.empty_at_end(), replacement: "()".into() }])),
                );
                return Ty::Error;
            }
        }
        let mut d = Diagnostic::error("E1009", name.span, format!("`{ts}` has no field `{}`", name.name));
        if let Some(s) = did_you_mean(&name.name, fields.iter().map(|s| s.as_str())) {
            d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: name.span, replacement: s }]));
        } else if !fields.is_empty() {
            d = d.note(format!("fields: {}", fields.join(", ")));
        }
        self.diags.push(d);
        Ty::Error
    }

    fn static_member_value(&mut self, e: &Expr, t: &Ty, name: &ast::Ident) -> Ty {
        if let Ty::Adt(id, args) = t {
            if self.prog.adts[*id as usize].is_enum() {
                if let Some(v) = self.prog.adts[*id as usize].variants().iter().find(|v| v.name == name.name) {
                    if !v.fields.is_empty() {
                        self.diags.push(
                            Diagnostic::error("E9001", e.span, format!("using the variant constructor `{}` as a function is not supported yet", name.name))
                                .help(format!("write a closure: `|x| {}.{}(x)`", self.prog.adts[*id as usize].name, name.name)),
                        );
                        return Ty::Error;
                    }
                    return self.unit_variant_value(e, *id, args.clone(), name);
                }
            }
        }
        if let Some(owner) = self.owner_of_ty(t) {
            if let Some(&f) = self.prog.methods.get(&(owner, name.name.clone())) {
                if self.prog.fns[f as usize].sig.self_param.is_none() {
                    return self.fn_ref(e, f);
                }
            }
        }
        self.unknown_static(t, name);
        Ty::Error
    }

    fn unknown_static(&mut self, t: &Ty, name: &ast::Ident) {
        if let Ty::Adt(id, _) = t {
            if self.prog.adts[*id as usize].is_enum() {
                self.unknown_variant(name, *id);
                return;
            }
        }
        let ts = self.ty_str(t);
        let mut cands = Vec::new();
        if let Some(owner) = self.owner_of_ty(t) {
            for ((o, n), f) in &self.prog.methods {
                if *o == owner && self.prog.fns[*f as usize].sig.self_param.is_none() {
                    cands.push(n.clone());
                }
            }
        }
        let mut d = Diagnostic::error("E1010", name.span, format!("`{ts}` has no function `{}`", name.name));
        if let Some(s) = did_you_mean(&name.name, cands.iter().map(|s| s.as_str())) {
            d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: name.span, replacement: s }]));
        }
        self.diags.push(d);
    }

    pub(crate) fn owner_of_ty(&self, t: &Ty) -> Option<Owner> {
        Some(match self.shallow(t) {
            Ty::Int => Owner::Int,
            Ty::Float => Owner::Float,
            Ty::Decimal => Owner::Decimal,
            Ty::Bool => Owner::Bool,
            Ty::Str => Owner::Str,
            Ty::Bytes => Owner::Bytes,
            Ty::List(_) => Owner::List,
            Ty::Map(..) => Owner::Map,
            Ty::Set(_) => Owner::Set,
            Ty::Opt(_) => Owner::Opt,
            Ty::Result(..) => Owner::Result,
            Ty::Adt(id, _) => Owner::Adt(id),
            _ => return None,
        })
    }

    fn methods_of(&self, owner: &Owner) -> Vec<String> {
        let mut v: Vec<String> = self.prog.methods.iter().filter(|((o, _), f)| o == owner && self.prog.fns[**f as usize].sig.self_param.is_some()).map(|((_, n), _)| n.clone()).collect();
        v.sort();
        v
    }

    // ================================================================ calls

    fn call_expr(&mut self, e: &Expr, callee: &Expr, args: &[ast::Arg], trailing: Option<&Expr>, exp: Option<&Ty>) -> Ty {
        let mut args: Vec<ast::Arg> = args.to_vec();
        if let Some(t) = trailing {
            match &t.kind {
                ExprKind::Lambda { .. } => args.push(ast::Arg { name: None, mode: ArgMode::Normal, value: t.clone(), span: t.span }),
                ExprKind::Block(_) if self.cx.ui => {
                    self.prog.tables.content_blocks.insert(t.id);
                    let name = ast::Ident { name: "content".into(), span: t.span.empty_at_start() };
                    args.push(ast::Arg { name: Some(name), mode: ArgMode::Normal, value: t.clone(), span: t.span });
                }
                _ => {
                    self.err("E2026", t.span, "a trailing `{ ... }` passes a view's children: it goes on a view drawn in a view's body");
                }
            }
        }
        let args = &args[..];
        match &callee.kind {
            ExprKind::Name(id) if self.lookup_local(&id.name).is_none() => {
                let m = self.cx.module;
                let own = self.scopes[m as usize].values.get(&id.name).cloned();
                match (id.name.as_str(), &own) {
                    ("Ok", None) | ("Err", None) => return self.call_ok_err(e, id.name == "Ok", args, exp),
                    ("panic", None) => {
                        self.builtin_args(e, args, &[Ty::Str]);
                        self.prog.tables.calls.insert(e.id, CallInfo { callee: Callee::Panic, args: vec![ArgSlot::Given(0)], param_tys: vec![Ty::Str], mut_params: vec![false], mut_self: false });
                        return Ty::Never;
                    }
                    ("assert", None) => {
                        self.builtin_args(e, args, &[Ty::Bool]);
                        self.prog.tables.calls.insert(e.id, CallInfo { callee: Callee::Assert, args: vec![ArgSlot::Given(0)], param_tys: vec![Ty::Bool], mut_params: vec![false], mut_self: false });
                        return Ty::Unit;
                    }
                    // `Some(x)` is `x` lifted to `T?`, as in patterns (a plain `x` also lifts).
                    ("Some", None) if args.len() == 1 && args[0].name.is_none() => {
                        let inner = match exp.map(|t| self.shallow(t)) {
                            Some(Ty::Opt(i)) => Some(*i),
                            _ => None,
                        };
                        let t = self.expr(&args[0].value, inner.as_ref());
                        self.prog.tables.calls.insert(e.id, CallInfo { callee: Callee::Some, args: vec![ArgSlot::Given(0)], param_tys: vec![t.clone()], mut_params: vec![false], mut_self: false });
                        return match self.shallow(&t) {
                            Ty::Opt(_) => t,
                            _ => Ty::opt(t),
                        };
                    }
                    ("panics", None) => {
                        if !self.cx.is_test {
                            self.err("E2024", callee.span, "`panics(...)` is only available in tests");
                        }
                        let r = self.fresh();
                        let ft = Ty::Fn(Vec::new(), Box::new(r));
                        self.builtin_args(e, args, &[ft.clone()]);
                        self.prog.tables.calls.insert(e.id, CallInfo { callee: Callee::Panics, args: vec![ArgSlot::Given(0)], param_tys: vec![ft], mut_params: vec![false], mut_self: false });
                        return Ty::Bool;
                    }
                    _ => {}
                }
                if let Some(ValueItem::Fn(f)) = own {
                    return self.call_fn(e, callee, f, Recv::None, args, exp);
                }
                if is_pascal(&id.name) {
                    if let Some(t) = self.expr_as_type(callee) {
                        let ts = self.ty_str(&t);
                        self.diags.push(Diagnostic::error("E2017", callee.span, format!("`{ts}` is a type and cannot be called")).help(format!("build a record with `{ts} {{ field: value }}`")));
                        for a in args {
                            self.expr(&a.value, None);
                        }
                        return Ty::Error;
                    }
                }
            }
            ExprKind::Field { base, name, optional } => {
                if !optional {
                    if let Some(m) = self.expr_as_module(base) {
                        match self.scopes[m as usize].values.get(&name.name).cloned() {
                            Some(ValueItem::Fn(f)) => {
                                self.check_pub_fn(f, m, name);
                                return self.call_fn(e, callee, f, Recv::None, args, exp);
                            }
                            Some(ValueItem::Const(_)) => {}
                            None => {
                                self.unknown_module_member(m, name);
                                for a in args {
                                    self.expr(&a.value, None);
                                }
                                return Ty::Error;
                            }
                        }
                    } else if let Some(t) = self.expr_as_type(base) {
                        return self.static_call(e, callee, &t, name, args, exp);
                    }
                }
                if self.expr_as_module(base).is_none() {
                    return self.method_call(e, callee, base, name, *optional, args, exp);
                }
            }
            ExprKind::ImplicitMember(name) => {
                let Some((adt, targs)) = self.enum_from_expected(exp, &name.name) else {
                    self.err("E1011", callee.span, format!("cannot tell which enum `.{}` belongs to here; write `Type.{}`", name.name, name.name));
                    for a in args {
                        self.expr(&a.value, None);
                    }
                    return Ty::Error;
                };
                return self.variant_call(e, adt, targs, name, args, exp);
            }
            _ => {}
        }
        // Calling a closure value.
        let ct = self.expr(callee, None);
        match self.shallow(&ct) {
            Ty::Fn(ps, r) => {
                let params: Vec<ParamDef> = ps.iter().enumerate().map(|(i, t)| ParamDef { name: format!("_{i}"), ty: t.clone(), is_mut: false, has_default: false }).collect();
                let slots = self.match_positional(e, &params, args, "this function");
                self.record_indirect();
                self.prog.tables.calls.insert(e.id, CallInfo { callee: Callee::Closure, args: slots, param_tys: ps.clone(), mut_params: vec![false; ps.len()], mut_self: false });
                *r
            }
            Ty::Error => {
                for a in args {
                    self.expr(&a.value, None);
                }
                Ty::Error
            }
            other => {
                let ts = self.ty_str(&other);
                self.err("E2017", callee.span, format!("a value of type `{ts}` cannot be called"));
                for a in args {
                    self.expr(&a.value, None);
                }
                Ty::Error
            }
        }
    }

    fn builtin_args(&mut self, e: &Expr, args: &[ast::Arg], tys: &[Ty]) {
        if args.len() != tys.len() {
            self.err("E2006", e.span, format!("expected {} argument(s), found {}", tys.len(), args.len()));
        }
        for (i, a) in args.iter().enumerate() {
            match tys.get(i) {
                Some(t) => {
                    self.check_expr(&a.value, t);
                }
                None => {
                    self.expr(&a.value, None);
                }
            }
        }
    }

    fn call_ok_err(&mut self, e: &Expr, is_ok: bool, args: &[ast::Arg], exp: Option<&Ty>) -> Ty {
        let (t_ok, t_err) = match exp.map(|t| self.shallow(t)) {
            Some(Ty::Result(a, b)) => (*a, *b),
            _ => (self.fresh(), self.fresh()),
        };
        let want = if is_ok { t_ok.clone() } else { t_err.clone() };
        if args.len() != 1 {
            self.err("E2006", e.span, format!("`{}` takes exactly one value", if is_ok { "Ok" } else { "Err" }));
        }
        let mut got = want.clone();
        for (i, a) in args.iter().enumerate() {
            if i == 0 {
                got = self.check_expr(&a.value, &want);
            } else {
                self.expr(&a.value, None);
            }
        }
        // Keep the narrower type when nothing was expected.
        let (ok, er) = if exp.is_some() {
            (t_ok, t_err)
        } else if is_ok {
            (got, t_err)
        } else {
            (t_ok, got)
        };
        self.prog.tables.calls.insert(
            e.id,
            CallInfo { callee: if is_ok { Callee::Ok } else { Callee::Err }, args: vec![ArgSlot::Given(0)], param_tys: vec![want], mut_params: vec![false], mut_self: false },
        );
        Ty::result(ok, er)
    }

    fn call_fn(&mut self, e: &Expr, callee: &Expr, f: FnId, recv: Recv, args: &[ast::Arg], _exp: Option<&Ty>) -> Ty {
        self.ensure_checked_if_inferred(f);
        let def = self.prog.fns[f as usize].clone();
        let mut misplaced_view = false;
        if def.is_view {
            if self.cx.ui {
                self.cx.ui_calls += 1;
                let regions = self.cx.ui_stack.clone();
                self.prog.tables.ui_regions.extend(regions);
            } else {
                let where_ = if self.cx.in_view { "a function or closure inside a view" } else { "a function" };
                self.diags.push(
                    Diagnostic::error("E2026", callee.span, format!("`{}` is a view: draw it in a view's body, not in {where_}", def.name))
                        .help("a view's body (and the `{ ... }` children of the views in it) is where views are drawn; a closure such as `on_click: || ...` changes `state` instead"),
                );
                misplaced_view = true;
            }
        }
        let sig = def.sig.clone();
        let targs: Vec<Ty> = sig.generics.iter().map(|_| self.fresh()).collect();
        if let Some((given, sp)) = self.explicit_targs.remove(&e.id) {
            // Type arguments bind the function's own generics, which follow those of its impl.
            let own = def.own_generics.min(sig.generics.len());
            if given.len() != own {
                let s = if own == 1 { "" } else { "s" };
                let were = if given.len() == 1 { "was" } else { "were" };
                self.err("E2016", sp, format!("`{}` takes {own} type argument{s}, but {} {were} given", def.name, given.len()));
            } else {
                for (t, g) in targs[sig.generics.len() - own..].iter().zip(&given) {
                    self.unify(t, g);
                }
            }
        }
        let mut mut_self = false;
        let is_method = matches!(recv, Recv::Value(..));
        match recv {
            Recv::Value(base, rt) => {
                if let Some(st) = &def.self_ty {
                    let st = st.subst(&targs);
                    if !self.unify(&st, &rt) {
                        self.mismatch(base, &st, &rt);
                    }
                }
                if sig.self_param == Some(true) {
                    mut_self = true;
                    if !self.check_mut_place(base, true) {
                        // reported
                    }
                }
            }
            Recv::Static(t) => {
                if let Some(st) = &def.self_ty {
                    let st = st.subst(&targs);
                    self.unify(&st, &t);
                }
            }
            Recv::None => {}
        }
        let ptys: Vec<Ty> = sig.params.iter().map(|p| p.ty.subst(&targs)).collect();
        let slots = self.match_args(e, &sig.params, &ptys, args, &def.name);
        let ret = sig.ret.subst(&targs);
        // A view drawn in the wrong place is one error, not also a missing `uses ui`.
        if !misplaced_view {
            self.record_call(f, callee.span);
        }
        if def.abi.is_some() {
            for (i, p) in ptys.iter().enumerate() {
                if let Ty::Fn(..) = self.shallow(p) {
                    if let Some(ArgSlot::Given(ai)) = slots.get(i) {
                        let v = &args[*ai].value;
                        let known = match &v.kind {
                            ExprKind::Lambda { .. } => true,
                            _ => matches!(self.prog.tables.res.get(&v.id), Some(Res::Fn(..))),
                        };
                        if !known {
                            self.record_indirect();
                        }
                    }
                }
            }
        }
        self.prog.tables.res.insert(callee.id, Res::Fn(f, targs.clone()));
        self.prog.tables.calls.insert(
            e.id,
            CallInfo {
                callee: if is_method { Callee::Method(f, targs) } else { Callee::Fn(f, targs) },
                args: slots,
                param_tys: ptys,
                mut_params: sig.params.iter().map(|p| p.is_mut).collect(),
                mut_self,
            },
        );
        ret
    }

    /// Match call arguments to parameters (positional first, then named).
    fn match_args(&mut self, e: &Expr, params: &[ParamDef], ptys: &[Ty], args: &[ast::Arg], fname: &str) -> Vec<ArgSlot> {
        let mut slots: Vec<Option<usize>> = vec![None; params.len()];
        let mut next_pos = 0;
        let mut seen_named = false;
        for (ai, a) in args.iter().enumerate() {
            let pi = if let Some(n) = &a.name {
                seen_named = true;
                match params.iter().position(|p| p.name == n.name) {
                    Some(i) => i,
                    None => {
                        let names: Vec<&str> = params.iter().map(|p| p.name.as_str()).collect();
                        let mut d = Diagnostic::error("E2006", n.span, format!("`{fname}` has no parameter named `{}`", n.name)).note(format!("parameters: {}", names.join(", ")));
                        if let Some(s) = did_you_mean(&n.name, names.iter().copied()) {
                            d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: n.span, replacement: s }]));
                        }
                        self.diags.push(d);
                        self.expr(&a.value, None);
                        continue;
                    }
                }
            } else if let (true, ExprKind::Name(n)) = (seen_named, &a.value.kind) {
                // After a named argument, a bare name that is also a parameter's name is that
                // parameter, as in a record literal: `Size(format: "png", width, height)`.
                match params.iter().position(|p| p.name == n.name) {
                    Some(i) => i,
                    None => {
                        self.err("E2006", a.span, format!("positional arguments must come before named arguments (`{fname}` has no parameter named `{}`)", n.name));
                        self.expr(&a.value, None);
                        continue;
                    }
                }
            } else {
                if seen_named {
                    self.err("E2006", a.span, "positional arguments must come before named arguments");
                    self.expr(&a.value, None);
                    continue;
                }
                if next_pos >= params.len() {
                    self.err("E2006", a.span, format!("`{fname}` takes {} argument(s) but more were given", params.len()));
                    self.expr(&a.value, None);
                    continue;
                }
                next_pos += 1;
                next_pos - 1
            };
            if slots[pi].is_some() {
                self.err("E2006", a.span, format!("argument `{}` is given twice", params[pi].name));
                self.expr(&a.value, None);
                continue;
            }
            slots[pi] = Some(ai);
            if a.name.is_none() && params.len() >= 2 && matches!(a.value.kind, ExprKind::Bool(_)) {
                self.diags.push(
                    Diagnostic::error("E2004", a.value.span, format!("pass the Bool literal by name: `{}: ...`", params[pi].name)).fix(Fix::new(
                        format!("Name the argument `{}`", params[pi].name),
                        vec![Edit { span: a.value.span.empty_at_start(), replacement: format!("{}: ", params[pi].name) }],
                    )),
                );
            }
            if params[pi].is_mut {
                if a.mode != ArgMode::Mut {
                    self.diags.push(
                        Diagnostic::error("E2012", a.value.span, format!("parameter `{}` is `mut`: write `mut` at the call site too", params[pi].name))
                            .fix(Fix::new("Add `mut`", vec![Edit { span: a.value.span.empty_at_start(), replacement: "mut ".into() }])),
                    );
                }
                self.check_mut_place(&a.value, false);
            } else if a.mode == ArgMode::Mut {
                self.diags.push(
                    Diagnostic::error("E2001", a.span, format!("parameter `{}` is not `mut`", params[pi].name))
                        .fix(Fix::new("Remove `mut`", vec![Edit { span: Span::new(a.span.file, a.span.start, a.value.span.start), replacement: String::new() }])),
                );
            }
            if a.mode == ArgMode::Bind {
                let pname = params[pi].name.clone();
                self.bind_arg(a, &ptys[pi], &pname);
                continue;
            }
            if let (Some(b), Ty::Adt(pa, _)) = (self.prog.known.binding, self.shallow(&ptys[pi])) {
                let state = match &a.value.kind {
                    ExprKind::Name(id) if self.lookup_local(&id.name).is_some_and(|l| self.prog.tables.state_locals.contains(&l)) => Some(id.name.clone()),
                    _ => None,
                };
                if let (true, Some(sname)) = (pa == b, state) {
                    self.diags.push(
                        Diagnostic::error("E2027", a.value.span, format!("parameter `{}` takes a binding: write `bind {sname}`", params[pi].name))
                            .fix(Fix::new("Add `bind`", vec![Edit { span: a.value.span.empty_at_start(), replacement: "bind ".into() }])),
                    );
                    self.expr(&a.value, None);
                    continue;
                }
            }
            self.check_expr(&a.value, &ptys[pi]);
        }
        let mut out = Vec::new();
        let mut missing = Vec::new();
        for (pi, s) in slots.iter().enumerate() {
            match s {
                Some(ai) => out.push(ArgSlot::Given(*ai)),
                None => {
                    if !params[pi].has_default {
                        missing.push(pi);
                    }
                    out.push(ArgSlot::Default(pi));
                }
            }
        }
        if !missing.is_empty() {
            let list: Vec<String> = missing.iter().map(|&i| format!("{}: {}", params[i].name, self.ty_str(&ptys[i]))).collect();
            let mut d = Diagnostic::error("E2005", e.span, format!("missing argument(s) for `{fname}`: {}", list.join(", ")));
            // Accessibility arguments have no default on purpose (docs/02 12.5).
            if missing.iter().any(|&i| params[i].name == "alt") {
                d = d.help("`alt` says what the picture shows to people who cannot see it; write `alt: none` when it is only decoration");
            }
            if let ExprKind::Call { trailing: None, .. } = &e.kind {
                let ins: Vec<String> = missing.iter().map(|&i| format!("{}: {}", params[i].name, placeholder_for(&self.zonk(&ptys[i])))).collect();
                let sep = if args.is_empty() { "" } else { ", " };
                d = d.fix(Fix::manual("Add the missing arguments", vec![Edit { span: Span::new(e.span.file, e.span.end - 1, e.span.end - 1), replacement: format!("{sep}{}", ins.join(", ")) }]));
            }
            self.diags.push(d);
        }
        out
    }

    fn match_positional(&mut self, e: &Expr, params: &[ParamDef], args: &[ast::Arg], what: &str) -> Vec<ArgSlot> {
        if args.len() != params.len() {
            self.err("E2023", e.span, format!("{what} takes {} argument(s) but {} were given", params.len(), args.len()));
        }
        let mut out = Vec::new();
        for (i, a) in args.iter().enumerate() {
            if a.name.is_some() {
                self.err("E2006", a.span, "closures take positional arguments only");
            }
            match params.get(i) {
                Some(p) => {
                    self.check_expr(&a.value, &p.ty);
                    out.push(ArgSlot::Given(i));
                }
                None => {
                    self.expr(&a.value, None);
                }
            }
        }
        while out.len() < params.len() {
            out.push(ArgSlot::Default(out.len()));
        }
        out
    }

    /// Check that `e` is a mutable place. Returns false (after reporting) if not.
    fn check_mut_place(&mut self, e: &Expr, receiver: bool) -> bool {
        match &e.kind {
            ExprKind::Name(id) => match self.lookup_local(&id.name) {
                Some(l) => {
                    let ld = self.prog.tables.locals[l as usize].clone();
                    if (ld.depth as usize) < self.cx.lambdas.len() && !self.prog.tables.state_locals.contains(&l) {
                        self.err("E9001", e.span, format!("closures cannot modify captured variables yet (`{}`)", id.name));
                        return false;
                    }
                    if !ld.mutable {
                        let mut d = Diagnostic::error(if receiver { "E2020" } else { "E2011" }, e.span, format!("`{}` is not mutable", id.name));
                        if let Some(kw) = self.decl_kw.get(&l) {
                            if kw.len() == 3 {
                                d = d.fix(Fix::new(format!("Declare `{}` with `var`", id.name), vec![Edit { span: *kw, replacement: "var".into() }]));
                            }
                        } else {
                            d = d.help("parameters are immutable unless declared `mut`");
                        }
                        self.diags.push(d);
                        return false;
                    }
                    true
                }
                None => {
                    self.expr(e, None);
                    self.err("E2011", e.span, "only local variables declared with `var` can be modified");
                    false
                }
            },
            ExprKind::SelfVal => {
                if !self.cx.self_mut {
                    self.err(if receiver { "E2020" } else { "E2011" }, e.span, "`self` is not mutable here: declare the method with `mut self`");
                    return false;
                }
                true
            }
            ExprKind::Field { base, optional: false, .. } | ExprKind::Index { base, .. } => self.check_mut_place(base, receiver),
            ExprKind::Paren(x) => self.check_mut_place(x, receiver),
            _ => {
                self.err("E0012", e.span, "this expression cannot be modified (it is not a variable, field or element)");
                false
            }
        }
    }

    fn static_call(&mut self, e: &Expr, callee: &Expr, t: &Ty, name: &ast::Ident, args: &[ast::Arg], exp: Option<&Ty>) -> Ty {
        if let Ty::Adt(id, targs) = t {
            let adt = self.prog.adts[*id as usize].clone();
            if adt.is_enum() && adt.variants().iter().any(|v| v.name == name.name) {
                return self.variant_call(e, *id, targs.clone(), name, args, exp);
            }
            if let AdtKind::Refined { base, .. } = &adt.kind {
                if name.name == "parse" {
                    self.builtin_args(e, args, &[base.clone()]);
                    let ve = self.prog.known.validation_error.map(|a| Ty::Adt(a, Vec::new())).unwrap_or(Ty::Error);
                    self.prog.tables.calls.insert(e.id, CallInfo { callee: Callee::RefinedParse(*id), args: vec![ArgSlot::Given(0)], param_tys: vec![base.clone()], mut_params: vec![false], mut_self: false });
                    return Ty::result(t.clone(), ve);
                }
            }
        }
        if let Some(owner) = self.owner_of_ty(t) {
            if let Some(&f) = self.prog.methods.get(&(owner, name.name.clone())) {
                if self.prog.fns[f as usize].sig.self_param.is_none() {
                    return self.call_fn(e, callee, f, Recv::Static(t.clone()), args, exp);
                }
                let ts = self.ty_str(t);
                self.err("E1010", name.span, format!("`{}` is a method: call it on a value of type `{ts}`, like `value.{}(...)`", name.name, name.name));
                for a in args {
                    self.expr(&a.value, None);
                }
                return Ty::Error;
            }
        }
        self.unknown_static(t, name);
        for a in args {
            self.expr(&a.value, None);
        }
        Ty::Error
    }

    fn variant_call(&mut self, e: &Expr, adt: AdtId, targs: Vec<Ty>, name: &ast::Ident, args: &[ast::Arg], exp: Option<&Ty>) -> Ty {
        let def = self.prog.adts[adt as usize].clone();
        let Some(vi) = def.variants().iter().position(|v| v.name == name.name) else {
            self.unknown_variant(name, adt);
            for a in args {
                self.expr(&a.value, None);
            }
            return Ty::Error;
        };
        if let Some(Ty::Adt(eid, eargs)) = exp.map(|t| self.shallow(t)) {
            if eid == adt {
                for (a, b) in targs.iter().zip(eargs.iter()) {
                    self.unify(a, b);
                }
            }
        }
        let v = &def.variants()[vi];
        if v.fields.is_empty() {
            self.err("E2006", e.span, format!("variant `{}` has no values: write `{}` without parentheses", name.name, name.name));
        }
        let params: Vec<ParamDef> = v.fields.iter().enumerate().map(|(i, (n, t))| ParamDef { name: n.clone().unwrap_or_else(|| format!("_{i}")), ty: t.subst(&targs), is_mut: false, has_default: false }).collect();
        let ptys: Vec<Ty> = params.iter().map(|p| p.ty.clone()).collect();
        let slots = self.match_args(e, &params, &ptys, args, &name.name);
        self.prog.tables.calls.insert(e.id, CallInfo { callee: Callee::Variant(adt, vi as u32, targs.clone()), args: slots, param_tys: ptys, mut_params: vec![false; params.len()], mut_self: false });
        Ty::Adt(adt, targs)
    }

    #[allow(clippy::too_many_arguments)]
    fn method_call(&mut self, e: &Expr, callee: &Expr, base: &Expr, name: &ast::Ident, optional: bool, args: &[ast::Arg], exp: Option<&Ty>) -> Ty {
        let bt = self.expr(base, None);
        let bt = self.shallow(&bt);
        let (recv, chain) = if optional {
            match &bt {
                Ty::Opt(inner) => (self.shallow(inner), true),
                // Rust's `f()?.g()`: here `?.` is optional chaining, which a `Result` is not.
                Ty::Result(ok, _) => {
                    let ts = self.ty_str(&bt);
                    self.diags.push(
                        Diagnostic::error("E2001", Span::new(base.span.file, base.span.end, name.span.start), format!("`?.` is optional chaining, but this is a `{ts}`"))
                            .help("to return the error and call the method on the value, write `(value?).method()`")
                            .fix(Fix::new(
                                "Return the error first: `(…?).`",
                                vec![Edit { span: base.span.empty_at_start(), replacement: "(".into() }, Edit { span: Span::new(base.span.file, base.span.end, name.span.start), replacement: "?).".into() }],
                            )),
                    );
                    (self.shallow(ok), false)
                }
                _ => (bt.clone(), false),
            }
        } else {
            (bt.clone(), false)
        };
        let fail_args = |s: &mut Sema| {
            for a in args {
                s.expr(&a.value, None);
            }
            Ty::Error
        };
        if recv == Ty::Str && name.name == "len" {
            self.diags.push(
                Diagnostic::error("E2014", name.span, "`Str` has no `len()`: say which length you mean")
                    .fix(Fix::manual("Count bytes (UTF-8) with `byte_len()`", vec![Edit { span: name.span, replacement: "byte_len".into() }]))
                    .fix(Fix::manual("Count characters with `char_count()`", vec![Edit { span: name.span, replacement: "char_count".into() }])),
            );
            fail_args(self);
            return Ty::Int;
        }
        // A refined value has the methods of its base type, unless its own `impl` has one.
        let recv = match &recv {
            Ty::Adt(id, _) if !self.prog.methods.contains_key(&(Owner::Adt(*id), name.name.clone())) => self.refined_base(*id).unwrap_or(recv),
            _ => recv,
        };
        let owner = match self.owner_of_ty(&recv) {
            Some(o) => o,
            None => {
                match &recv {
                    Ty::Error | Ty::Never => {}
                    Ty::Var(_) => self.err("E2008", base.span, "the type of this value must be known here; add a type annotation"),
                    Ty::Param(_) => self.err("E9001", name.span, "calling methods on generic parameters (interface bounds) is not implemented yet"),
                    other => {
                        let ts = self.ty_str(other);
                        self.err("E1010", name.span, format!("`{ts}` has no method `{}`", name.name));
                    }
                }
                return fail_args(self);
            }
        };
        if let Some(&f) = self.prog.methods.get(&(owner.clone(), name.name.clone())) {
            if self.prog.fns[f as usize].sig.self_param.is_none() {
                let ts = self.ty_str(&recv);
                self.err("E1010", name.span, format!("`{}` is a static function: call it as `{ts}.{}(...)`", name.name, name.name));
                return fail_args(self);
            }
            let r = self.call_fn(e, callee, f, Recv::Value(base, recv.clone()), args, exp);
            if chain {
                return self.opt_of(r);
            }
            return r;
        }
        // A record field holding a function.
        if let Ty::Adt(id, targs) = &recv {
            if let AdtKind::Record(fields) = &self.prog.adts[*id as usize].kind.clone() {
                if let Some(i) = fields.iter().position(|f| f.name == name.name) {
                    let ft = fields[i].ty.subst(targs);
                    if let Ty::Fn(ps, r) = self.shallow(&ft) {
                        self.prog.tables.field_index.insert(callee.id, (*id, i as u32));
                        self.prog.tables.expr_ty.insert(callee.id, ft.clone());
                        let params: Vec<ParamDef> = ps.iter().enumerate().map(|(i, t)| ParamDef { name: format!("_{i}"), ty: t.clone(), is_mut: false, has_default: false }).collect();
                        let slots = self.match_positional(e, &params, args, &name.name);
                        self.record_indirect();
                        self.prog.tables.calls.insert(e.id, CallInfo { callee: Callee::Closure, args: slots, param_tys: ps.clone(), mut_params: vec![false; ps.len()], mut_self: false });
                        return if chain { self.opt_of(*r) } else { *r };
                    }
                }
            }
        }
        if let Ty::Opt(inner) = &recv {
            if let Some(io) = self.owner_of_ty(inner) {
                if self.prog.methods.contains_key(&(io, name.name.clone())) {
                    let is = self.ty_str(inner);
                    let dot = Span::new(name.span.file, name.span.start.saturating_sub(1), name.span.start);
                    self.diags.push(
                        Diagnostic::error("E2001", name.span, format!("this value is `{is}?` and may be `none`"))
                            .help("use `?.` to call it only when present, or unwrap first with `??`, `if let` or `let ... else`")
                            .fix(Fix::manual("Use optional chaining `?.`", vec![Edit { span: dot, replacement: "?.".into() }])),
                    );
                    return fail_args(self);
                }
            }
        }
        let ts = self.ty_str(&recv);
        let cands = self.methods_of(&owner);
        let mut d = Diagnostic::error("E1010", name.span, format!("`{ts}` has no method `{}`", name.name));
        if matches!(owner, Owner::List | Owner::Bytes) && matches!(name.name.as_str(), "extend" | "append" | "extend_from_slice" | "concat") {
            d = d.help("join with `+`: `xs += ys` appends every element of `ys`");
        } else if let Some(s) = did_you_mean(&name.name, cands.iter().map(|s| s.as_str())) {
            d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: name.span, replacement: s }]));
        } else if !cands.is_empty() {
            let mut c = cands.clone();
            c.truncate(40);
            d = d.note(format!("methods: {}", c.join(", ")));
        }
        self.diags.push(d);
        fail_args(self)
    }

    // ================================================================ operators

    fn try_expr(&mut self, e: &Expr, inner: &Expr) -> Ty {
        let t = self.expr(inner, None);
        let ret = self.current_ret();
        let rs = self.shallow(&ret);
        match self.shallow(&t) {
            Ty::Result(ok, err) => {
                match &rs {
                    Ty::Result(_, rerr) => {
                        if !self.coerce(&err, rerr) {
                            let (es, fs) = (self.ty_str(&err), self.ty_str(rerr));
                            self.diags.push(
                                Diagnostic::error("E2010", e.span, format!("`?` cannot convert error `{es}` into `{fs}`"))
                                    .help(format!("convert it explicitly: `.map_err(|e| ...)?`, or add `{es}` to the error union in the return type")),
                            );
                        }
                    }
                    Ty::Var(_) => {
                        let o = self.fresh();
                        self.unify(&rs, &Ty::result(o, *err.clone()));
                    }
                    Ty::Error => {}
                    other => {
                        let os = self.ty_str(other);
                        self.diags.push(
                            Diagnostic::error("E2009", e.span, format!("`?` needs the enclosing function to return `Result`, but it returns `{os}`"))
                                .help("handle the error with `match`, or change the return type to `Result<..., ...>`"),
                        );
                    }
                }
                *ok
            }
            Ty::Opt(inner_t) => {
                match &rs {
                    Ty::Opt(_) | Ty::Error => {}
                    Ty::Var(_) => {
                        let o = self.fresh();
                        self.unify(&rs, &Ty::opt(o));
                    }
                    other => {
                        let os = self.ty_str(other);
                        self.diags.push(
                            Diagnostic::error("E2009", e.span, format!("`?` on an optional value needs the function to return an optional, but it returns `{os}`"))
                                .help("give a default with `??`, or unwrap with `let x = value else { ... }`"),
                        );
                    }
                }
                *inner_t
            }
            Ty::Error => Ty::Error,
            other => {
                let os = self.ty_str(&other);
                self.diags.push(
                    Diagnostic::error("E2009", e.span, format!("`?` applies to `Result` or optional values, not `{os}`"))
                        .fix(Fix::new("Remove `?`", vec![Edit { span: Span::new(e.span.file, e.span.end - 1, e.span.end), replacement: String::new() }])),
                );
                other
            }
        }
    }

    fn binary(&mut self, e: &Expr, op: BinOp, lhs: &Expr, rhs: &Expr, exp: Option<&Ty>) -> Ty {
        match op {
            BinOp::And | BinOp::Or => {
                self.check_expr(lhs, &Ty::Bool);
                self.check_expr(rhs, &Ty::Bool);
                Ty::Bool
            }
            BinOp::Coalesce => {
                let lt = self.expr(lhs, None);
                let inner = match self.shallow(&lt) {
                    Ty::Opt(i) => *i,
                    Ty::Error => {
                        self.expr(rhs, None);
                        return Ty::Error;
                    }
                    Ty::Var(_) => {
                        let i = self.fresh();
                        self.unify(&lt, &Ty::opt(i.clone()));
                        i
                    }
                    Ty::Result(ok, _) => {
                        // Rust has no `??`; a `Result` default is `unwrap_or`, as in Rust.
                        let os = self.ty_str(&lt);
                        let file = e.span.file;
                        let mut edits = vec![];
                        let simple = is_simple_expr(lhs);
                        if !simple {
                            edits.push(Edit { span: lhs.span.empty_at_start(), replacement: "(".into() });
                        }
                        edits.push(Edit {
                            span: Span::new(file, lhs.span.end, rhs.span.start),
                            replacement: if simple { ".unwrap_or(".into() } else { ").unwrap_or(".into() },
                        });
                        edits.push(Edit { span: rhs.span.empty_at_end(), replacement: ")".into() });
                        self.diags.push(
                            Diagnostic::error("E2001", lhs.span, format!("`??` takes an optional, and the left side is `{os}`"))
                                .help("a `Result` falls back with `.unwrap_or(x)`, or `.ok() ?? x`")
                                .fix(Fix::new("Use `.unwrap_or(...)`", edits)),
                        );
                        let ok = *ok;
                        let rt = self.expr(rhs, Some(&ok));
                        if !self.coerce(&rt, &ok) {
                            self.mismatch(rhs, &ok, &rt);
                        }
                        return ok;
                    }
                    other => {
                        let os = self.ty_str(&other);
                        self.diags.push(
                            Diagnostic::error("E2001", lhs.span, format!("the left side of `??` is `{os}`, which is never `none`"))
                                .fix(Fix::manual("Remove `?? ...`", vec![Edit { span: Span::new(e.span.file, lhs.span.end, rhs.span.end), replacement: String::new() }])),
                        );
                        self.expr(rhs, Some(&other));
                        return other;
                    }
                };
                let rt = self.expr(rhs, Some(&inner));
                if matches!(self.shallow(&rt), Ty::Opt(_)) {
                    let o = Ty::opt(inner.clone());
                    if self.coerce(&rt, &o) {
                        return o;
                    }
                }
                if !self.coerce(&rt, &inner) {
                    self.mismatch(rhs, &inner, &rt);
                }
                inner
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let (lt, rt) = if matches!(lhs.kind, ExprKind::Int(_) | ExprKind::NoneLit) {
                    let rt = self.expr(rhs, None);
                    let lt = self.expr(lhs, Some(&rt));
                    (lt, rt)
                } else {
                    let lt = self.expr(lhs, None);
                    let rt = self.expr(rhs, Some(&lt));
                    (lt, rt)
                };
                let (zl, zr) = (self.shallow(&lt), self.shallow(&rt));
                if matches!((&zl, &zr), (Ty::Int, Ty::Float) | (Ty::Float, Ty::Int)) {
                    let side = if zl == Ty::Int { lhs } else { rhs };
                    self.diags.push(
                        Diagnostic::error("E2013", side.span, "cannot compare `Int` with `Float`: convert explicitly").fix(append_call_fix(side, "Convert with `.to_float()`", ".to_float()")),
                    );
                    return Ty::Bool;
                }
                if matches!((&zl, &zr), (Ty::Int, Ty::Decimal) | (Ty::Decimal, Ty::Int)) {
                    // An Int literal already fits; an Int variable or constant does not.
                    let side = if zl == Ty::Int { lhs } else { rhs };
                    self.diags.push(
                        Diagnostic::error("E2013", side.span, "cannot compare `Int` with `Decimal`: convert explicitly").fix(append_call_fix(side, "Convert with `.to_decimal()`", ".to_decimal()")),
                    );
                    return Ty::Bool;
                }
                if !self.coerce(&rt, &lt) && !self.coerce(&lt, &rt) {
                    let (a, b) = (self.ty_str(&lt), self.ty_str(&rt));
                    self.err("E2001", e.span, format!("cannot compare `{a}` with `{b}`"));
                    return Ty::Bool;
                }
                let z = self.zonk(&lt);
                if z.any(&|t| matches!(t, Ty::Fn(..))) {
                    self.err("E2018", e.span, "functions cannot be compared");
                } else if !matches!(op, BinOp::Eq | BinOp::Ne) && !self.orderable(&z) {
                    let ts = self.ty_str(&z);
                    self.diags.push(Diagnostic::error("E2018", e.span, format!("`{}` needs an ordered type, but `{ts}` is not ordered", op.as_str())).help("add `@derive(Ord)` to the type, or compare a field"));
                }
                Ty::Bool
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                let (lt, rt) = if matches!(lhs.kind, ExprKind::Int(_)) && !matches!(rhs.kind, ExprKind::Int(_)) {
                    let rt = self.expr(rhs, exp);
                    let lt = self.expr(lhs, Some(&rt));
                    (lt, rt)
                } else {
                    let lt = self.expr(lhs, exp);
                    let rt = self.expr(rhs, Some(&lt));
                    (lt, rt)
                };
                let (zl, zr) = (self.shallow(&lt), self.shallow(&rt));
                match (&zl, &zr) {
                    (Ty::Int, Ty::Int) => Ty::Int,
                    (Ty::Float, Ty::Float) => Ty::Float,
                    (Ty::Int, Ty::Float) | (Ty::Float, Ty::Int) => {
                        let side = if zl == Ty::Int { lhs } else { rhs };
                        self.diags.push(
                            Diagnostic::error("E2013", side.span, format!("cannot mix `Int` and `Float` in `{}`: convert explicitly", op.as_str()))
                                .fix(append_call_fix(side, "Convert with `.to_float()`", ".to_float()")),
                        );
                        Ty::Error
                    }
                    (Ty::Str, Ty::Str) if op == BinOp::Add => Ty::Str,
                    (Ty::Bytes, Ty::Bytes) if op == BinOp::Add => Ty::Bytes,
                    (Ty::List(a), Ty::List(b)) if op == BinOp::Add => {
                        if !self.unify(a, b) {
                            self.mismatch(rhs, &lt, &rt);
                        }
                        zl.clone()
                    }
                    (Ty::Decimal, Ty::Decimal) => Ty::Decimal,
                    (Ty::Int, Ty::Decimal) | (Ty::Decimal, Ty::Int) => {
                        let side = if zl == Ty::Int { lhs } else { rhs };
                        self.diags.push(
                            Diagnostic::error("E2013", side.span, format!("cannot mix `Int` and `Decimal` in `{}`: convert explicitly", op.as_str()))
                                .fix(append_call_fix(side, "Convert with `.to_decimal()`", ".to_decimal()")),
                        );
                        Ty::Error
                    }
                    (Ty::Float, Ty::Decimal) | (Ty::Decimal, Ty::Float) => {
                        let side = if zl == Ty::Float { lhs } else { rhs };
                        self.diags.push(decimal_literal_error(side, &format!("cannot mix `Float` and `Decimal` in `{}`", op.as_str())));
                        Ty::Error
                    }
                    (Ty::Error, _) | (_, Ty::Error) => Ty::Error,
                    (Ty::Var(_), _) | (_, Ty::Var(_)) => {
                        if self.unify(&lt, &rt) {
                            match self.shallow(&lt) {
                                Ty::Var(_) => {
                                    self.unify(&lt, &Ty::Int);
                                    Ty::Int
                                }
                                t => t,
                            }
                        } else {
                            Ty::Error
                        }
                    }
                    (Ty::Str, _) | (_, Ty::Str) if op == BinOp::Add => {
                        self.diags.push(Diagnostic::error("E2018", e.span, "`+` joins two `Str` values only").help("use string interpolation: \"${a}${b}\""));
                        Ty::Str
                    }
                    _ => {
                        let (a, b) = (self.ty_str(&lt), self.ty_str(&rt));
                        self.err("E2018", e.span, format!("operator `{}` is not supported for `{a}` and `{b}`", op.as_str()));
                        Ty::Error
                    }
                }
            }
        }
    }

    fn orderable(&self, t: &Ty) -> bool {
        match t {
            Ty::Int | Ty::Float | Ty::Str | Ty::Bool | Ty::Decimal | Ty::Param(_) | Ty::Var(_) | Ty::Error => true,
            Ty::Tuple(ts) => ts.iter().all(|t| self.orderable(t)),
            Ty::Opt(t) | Ty::List(t) => self.orderable(t),
            Ty::Adt(id, _) => self.prog.adts[*id as usize].derives.iter().any(|d| d == "Ord"),
            _ => false,
        }
    }

    fn assign(&mut self, e: &Expr, target: &Expr, op: ast::AssignOp, value: &Expr) {
        if !matches!(target.kind, ExprKind::Name(_) | ExprKind::Field { .. } | ExprKind::Index { .. } | ExprKind::SelfVal) {
            self.err("E0012", target.span, "invalid assignment target");
            self.expr(value, None);
            return;
        }
        self.check_mut_place(target, false);
        // Map element assignment stores `V`, not `V?`.
        let tt = match &target.kind {
            ExprKind::Index { base, index } => {
                let bt = self.expr(base, None);
                match self.shallow(&bt) {
                    Ty::Map(k, v) => {
                        self.check_expr(index, &k);
                        self.prog.tables.expr_ty.insert(target.id, (*v).clone());
                        *v
                    }
                    _ => {
                        // Re-check as a normal index expression (records types).
                        self.expr(target, None)
                    }
                }
            }
            _ => self.expr(target, None),
        };
        match op.bin_op() {
            None => {
                self.check_expr(value, &tt);
            }
            Some(bop) => {
                let vt = self.expr(value, Some(&tt));
                let (a, b) = (self.shallow(&tt), self.shallow(&vt));
                let ok = match (&a, &b) {
                    (Ty::Int, Ty::Int) | (Ty::Float, Ty::Float) | (Ty::Decimal, Ty::Decimal) | (Ty::Error, _) | (_, Ty::Error) => true,
                    (Ty::Str, Ty::Str) | (Ty::Bytes, Ty::Bytes) | (Ty::List(_), Ty::List(_)) if bop == BinOp::Add => self.unify(&a, &b),
                    _ => false,
                };
                if !ok {
                    if matches!((&a, &b), (Ty::Float, Ty::Int)) {
                        self.diags.push(Diagnostic::error("E2013", value.span, "cannot mix `Int` and `Float`: convert explicitly").fix(append_call_fix(value, "Convert with `.to_float()`", ".to_float()")));
                    } else if matches!((&a, &b), (Ty::Decimal, Ty::Int)) {
                        self.diags.push(Diagnostic::error("E2013", value.span, "cannot mix `Int` and `Decimal`: convert explicitly").fix(append_call_fix(value, "Convert with `.to_decimal()`", ".to_decimal()")));
                    } else if matches!((&a, &b), (Ty::Decimal, Ty::Float)) {
                        self.diags.push(decimal_literal_error(value, "cannot mix `Float` and `Decimal`"));
                    } else {
                        let (x, y) = (self.ty_str(&a), self.ty_str(&b));
                        self.err("E2018", e.span, format!("`{}` is not supported for `{x}` and `{y}`", op.as_str()));
                    }
                }
            }
        }
    }

    // ================================================================ records

    /// `{ ...old, x: 1 }` (JavaScript's spread): an error, with a fix that names the type of `old`;
    /// the rest is checked as if the name were there.
    fn untyped_record_update(&mut self, e: &Expr, fields: &[ast::FieldInit], exp: Option<&Ty>) -> Ty {
        let at = Span::new(e.span.file, e.span.start, e.span.start + 1);
        let spread = fields.iter().find_map(|f| match f {
            ast::FieldInit::Spread(x) => Some(x),
            _ => None,
        });
        let t = match spread {
            Some(x) => self.expr(x, exp),
            None => Ty::Error,
        };
        let msg = "a record update names its type: `Point { ...old, x: 1 }`";
        let named = match self.zonk(&t) {
            Ty::Adt(a, _) if matches!(self.prog.adts[a as usize].kind, AdtKind::Record(_)) => {
                let name = self.prog.adts[a as usize].name.clone();
                let here = matches!(self.lookup_type_name(self.cx.module, &name), Some(TypeItem::Adt(b)) if b == a);
                Some((name, here))
            }
            _ => None,
        };
        let mut d = Diagnostic::error("E2001", at, msg);
        match &named {
            Some((name, _)) => {
                let edit = Edit { span: Span::new(e.span.file, e.span.start, e.span.start), replacement: format!("{name} ") };
                d = d.fix(Fix::new(format!("Name the type: `{name} {{ ...`"), vec![edit]));
            }
            None => d = d.help("write the record's type before the `{`, as in `Lock { ...lock, wrong: 0 }`"),
        }
        self.diags.push(d);
        if let Some((name, true)) = named {
            let path = vec![ast::Ident { name, span: at }];
            return self.record_expr(e, &path, fields, exp);
        }
        for f in fields {
            if let ast::FieldInit::Field { value, .. } = f {
                self.expr(value, None);
            }
        }
        Ty::Error
    }

    fn record_expr(&mut self, e: &Expr, path: &[ast::Ident], fields: &[ast::FieldInit], exp: Option<&Ty>) -> Ty {
        let m = self.cx.module;
        if path.is_empty() {
            return self.untyped_record_update(e, fields, exp);
        }
        let ty = if path.len() == 1 {
            match self.lookup_type_name(m, &path[0].name) {
                Some(TypeItem::Adt(a)) => Some(a),
                _ => None,
            }
        } else if path.len() == 2 {
            match self.scopes[m as usize].mod_aliases.get(&path[0].name).cloned() {
                Some((target, _)) => match self.scopes[target as usize].types.get(&path[1].name).cloned() {
                    Some(TypeItem::Adt(a)) => {
                        if !self.prog.adts[a as usize].is_pub && target != m {
                            self.err("E1012", path[1].span, format!("`{}` is private", path[1].name));
                        }
                        Some(a)
                    }
                    _ => None,
                },
                None => None,
            }
        } else {
            None
        };
        let span = path[0].span.to(path.last().unwrap().span);
        let Some(adt) = ty else {
            let name = path.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(".");
            let cands = self.all_type_names(m);
            let mut d = Diagnostic::error("E1013", span, format!("unknown type `{name}`"));
            if let Some(s) = did_you_mean(&path.last().unwrap().name, cands.iter().map(|s| s.as_str())) {
                d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: path.last().unwrap().span, replacement: s }]));
            }
            self.diags.push(d);
            for f in fields {
                if let ast::FieldInit::Field { value, .. } | ast::FieldInit::Spread(value) = f {
                    self.expr(value, None);
                }
            }
            return Ty::Error;
        };
        let def = self.prog.adts[adt as usize].clone();
        let AdtKind::Record(fdefs) = &def.kind else {
            let kind = if def.is_enum() { "an enum: build a variant like `Type.Variant(...)`" } else { "not a record type" };
            self.err("E2001", span, format!("`{}` is {kind}", def.name));
            return Ty::Error;
        };
        let targs: Vec<Ty> = match exp.map(|t| self.shallow(t)) {
            Some(Ty::Adt(id, a)) if id == adt => a,
            _ => def.generics.iter().map(|_| self.fresh()).collect(),
        };
        let rt = Ty::Adt(adt, targs.clone());
        let mut given = vec![false; fdefs.len()];
        let mut has_spread = false;
        for f in fields {
            match f {
                ast::FieldInit::Spread(x) => {
                    self.check_expr(x, &rt);
                    has_spread = true;
                }
                ast::FieldInit::Field { name, value } => {
                    if let Some(i) = self.record_field_index(fdefs, name, &def.name, &mut given) {
                        let ft = fdefs[i].ty.subst(&targs);
                        self.check_expr(value, &ft);
                    } else {
                        self.expr(value, None);
                    }
                }
                ast::FieldInit::Punned(name) => {
                    let idx = self.record_field_index(fdefs, name, &def.name, &mut given);
                    match self.lookup_local(&name.name) {
                        Some(l) => {
                            self.prog.tables.punned.insert(name.span, l);
                            let lt = self.use_local(l);
                            if let Some(i) = idx {
                                let ft = fdefs[i].ty.subst(&targs);
                                if !self.coerce(&lt, &ft) {
                                    let (a, b) = (self.ty_str(&ft), self.ty_str(&lt));
                                    self.err("E2001", name.span, format!("field `{}` expects `{a}`, but the variable is `{b}`", name.name));
                                }
                            }
                        }
                        None => self.err("E1001", name.span, format!("cannot find variable `{}` (shorthand `{{ {} }}` needs a local of that name)", name.name, name.name)),
                    }
                }
            }
        }
        if !has_spread {
            let missing: Vec<usize> = (0..fdefs.len()).filter(|&i| !given[i] && fdefs[i].default.is_none()).collect();
            if !missing.is_empty() {
                let names: Vec<String> = missing.iter().map(|&i| fdefs[i].name.clone()).collect();
                let ins: Vec<String> = missing.iter().map(|&i| format!("{}: {}", fdefs[i].name, placeholder_for(&fdefs[i].ty))).collect();
                let sep = if fields.is_empty() { " " } else { ", " };
                self.diags.push(
                    Diagnostic::error("E2015", span, format!("missing field(s) in `{}`: {}", def.name, names.join(", ")))
                        .fix(Fix::manual("Add the missing fields", vec![Edit { span: Span::new(e.span.file, e.span.end - 1, e.span.end - 1), replacement: format!("{sep}{} ", ins.join(", ")) }])),
                );
            }
        }
        self.prog.tables.record_adt.insert(e.id, (adt, targs));
        rt
    }

    fn record_field_index(&mut self, fdefs: &[FieldDef], name: &ast::Ident, tname: &str, given: &mut [bool]) -> Option<usize> {
        match fdefs.iter().position(|f| f.name == name.name) {
            Some(i) => {
                if given[i] {
                    self.err("E1007", name.span, format!("field `{}` is given twice", name.name));
                }
                given[i] = true;
                Some(i)
            }
            None => {
                let names: Vec<&str> = fdefs.iter().map(|f| f.name.as_str()).collect();
                let mut d = Diagnostic::error("E1009", name.span, format!("`{tname}` has no field `{}`", name.name)).note(format!("fields: {}", names.join(", ")));
                if let Some(s) = did_you_mean(&name.name, names.iter().copied()) {
                    d = d.fix(Fix::new(format!("Use `{s}`"), vec![Edit { span: name.span, replacement: s }]));
                }
                self.diags.push(d);
                None
            }
        }
    }

    // ================================================================ lambdas

    fn lambda(&mut self, e: &Expr, params: &[ast::LParam], ret: Option<&ast::TypeExpr>, body: &Expr, exp: Option<&Ty>) -> Ty {
        let m = self.cx.module;
        let gens = self.cx.generics.clone();
        let st = self.cx.self_ty.clone();
        let (eps, eret) = match exp.map(|t| self.shallow(t)) {
            Some(Ty::Fn(ps, r)) => {
                if ps.len() != params.len() {
                    self.err("E2023", e.span, format!("this closure takes {} parameter(s), but {} are expected here", params.len(), ps.len()));
                    (None, None)
                } else {
                    (Some(ps), Some(*r))
                }
            }
            _ => (None, None),
        };
        let mut ptys = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let ann = p.ty.as_ref().map(|t| self.resolve_type(t, m, &gens, st.as_ref()));
            let t = match (&ann, &eps) {
                (Some(a), Some(ps)) => {
                    if !self.unify(a, &ps[i]) {
                        let (x, y) = (self.ty_str(a), self.ty_str(&ps[i]));
                        self.err("E2001", p.span, format!("parameter is annotated `{x}`, but `{y}` is expected here"));
                    }
                    a.clone()
                }
                (Some(a), None) => a.clone(),
                (None, Some(ps)) => ps[i].clone(),
                (None, None) => self.fresh(),
            };
            ptys.push(t);
        }
        let rt = match ret {
            Some(r) => {
                let t = self.resolve_type(r, m, &gens, st.as_ref());
                if let Some(er) = &eret {
                    self.unify(&t, er);
                }
                t
            }
            None => eret.clone().unwrap_or_else(|| self.fresh()),
        };
        let saved_loops = std::mem::take(&mut self.cx.loops);
        let saved_ui = std::mem::replace(&mut self.cx.ui, false);
        self.cx.lambdas.push(LambdaFrame { ret: rt.clone(), captures: Vec::new(), calls: Vec::new(), indirect: false, saved_loops });
        self.cx.scopes.push(Vec::new());
        for (p, t) in params.iter().zip(ptys.iter()) {
            if let Some(n) = &p.name {
                let l = self.declare_local(n, t.clone(), false);
                // Closure parameters are often intentionally unused.
                let _ = l;
            }
            if let Some(pat) = &p.pat {
                self.bind_letpat(pat, t.clone(), false, p.span);
            }
        }
        let bt = match &body.kind {
            ExprKind::Block(b) => {
                let discard = matches!(self.shallow(&rt), Ty::Unit);
                let t = self.block(b, Some(&rt), discard);
                self.prog.tables.expr_ty.insert(body.id, t.clone());
                if discard {
                    Ty::Unit
                } else {
                    t
                }
            }
            _ => {
                if matches!(self.shallow(&rt), Ty::Unit) {
                    self.expr_discard(body);
                    Ty::Unit
                } else {
                    self.expr(body, Some(&rt))
                }
            }
        };
        if !self.coerce(&bt, &rt) {
            self.mismatch(body, &rt, &bt);
        }
        self.cx.scopes.pop();
        let fr = self.cx.lambdas.pop().unwrap();
        self.cx.loops = fr.saved_loops;
        self.cx.ui = saved_ui;
        self.prog.tables.captures.insert(e.id, fr.captures);
        self.lambda_info.insert(e.id, LambdaInfo { calls: fr.calls, indirect: fr.indirect });
        Ty::Fn(ptys, Box::new(rt))
    }

    // ================================================================ match & patterns

    fn match_expr(&mut self, e: &Expr, scrutinee: &Expr, arms: &[ast::Arm], exp: Option<&Ty>, discard: bool) -> Ty {
        let st = self.expr(scrutinee, None);
        let mut result: Option<Ty> = None;
        for arm in arms {
            self.cx.scopes.push(Vec::new());
            self.pattern(&arm.pat, &st, true);
            if let Some(g) = &arm.guard {
                self.check_expr(g, &Ty::Bool);
            }
            let t = if discard {
                self.expr_discard(&arm.body)
            } else {
                match exp {
                    Some(x) => {
                        self.check_expr(&arm.body, x);
                        x.clone()
                    }
                    None => {
                        let hint = result.clone().filter(|r| !matches!(self.shallow(r), Ty::Never));
                        let t = self.expr(&arm.body, hint.as_ref());
                        match result.take() {
                            None => t,
                            Some(r) => self.join(r, t, &arm.body),
                        }
                    }
                }
            };
            self.cx.scopes.pop();
            result = Some(match (result, discard) {
                (_, true) | (None, false) => t,
                (Some(r), false) => {
                    if exp.is_some() {
                        r
                    } else {
                        t
                    }
                }
            });
        }
        self.check_exhaustive(e, &st, arms);
        if discard {
            let all_never = !arms.is_empty() && arms.iter().all(|a| matches!(self.prog.tables.expr_ty.get(&a.body.id).map(|t| self.shallow(t)), Some(Ty::Never)));
            return if all_never { Ty::Never } else { Ty::Unit };
        }
        if arms.is_empty() {
            return Ty::Never;
        }
        match exp {
            Some(x) if !matches!(result.as_ref().map(|r| self.shallow(r)), Some(Ty::Never)) => x.clone(),
            _ => result.unwrap_or(Ty::Never),
        }
    }

    pub(crate) fn pattern(&mut self, p: &Pattern, ty: &Ty, allow_bind: bool) {
        self.prog.tables.pat_ty.insert(p.span, ty.clone());
        let t = self.shallow(ty);
        if let PatKind::Variant { path, args, .. } = &p.kind {
            if path.len() == 1 && path[0].name == "Some" {
                // `Some(x)` matches a present optional value (same as a plain binding).
                let inner = match &t {
                    Ty::Opt(inner) => self.shallow(inner),
                    Ty::Error => Ty::Error,
                    _ => {
                        let ts = self.ty_str(&t);
                        self.err("E2022", p.span, format!("`Some(...)` only matches optional values, but this is `{ts}`"));
                        Ty::Error
                    }
                };
                self.prog.tables.pat_unwrap.insert(p.span);
                self.prog.tables.pats.insert(p.span, PatRes::SomeInner);
                match args.as_deref() {
                    Some([a]) => self.sub_pattern(&a.pat, &inner, allow_bind),
                    _ => self.err("E2022", p.span, "`Some` has exactly one value: `Some(x)`"),
                }
                return;
            }
            if path.len() == 1 && path[0].name == "None" && args.is_none() && matches!(t, Ty::Opt(_)) {
                self.diags.push(
                    Diagnostic::error("E2022", p.span, "an absent optional is written `none`")
                        .fix(Fix::replace("Use `none`", p.span, "none")),
                );
                return;
            }
        }
        if let Ty::Opt(inner) = &t {
            match &p.kind {
                PatKind::Wild | PatKind::NoneLit | PatKind::Or(_) => {}
                _ => {
                    self.prog.tables.pat_unwrap.insert(p.span);
                    let inner = self.shallow(inner);
                    return self.pattern_inner(p, &inner, allow_bind);
                }
            }
        }
        self.pattern_inner(p, &t, allow_bind)
    }

    /// A pattern inside another one (a tuple element, a variant or `Ok`/`Err` field). Only a
    /// top-level name unwraps an optional (`if let x = opt`, `match opt { x => ... }`); a nested
    /// name binds the whole value, as in Rust and Swift: `Saved(store)` with `store: Store?`
    /// binds a `Store?` and matches `none` too.
    fn sub_pattern(&mut self, p: &Pattern, ty: &Ty, allow_bind: bool) {
        if matches!(p.kind, PatKind::Bind(_)) {
            self.prog.tables.pat_ty.insert(p.span, ty.clone());
            let t = self.shallow(ty);
            return self.pattern_inner(p, &t, allow_bind);
        }
        self.pattern(p, ty, allow_bind)
    }

    fn pattern_inner(&mut self, p: &Pattern, t: &Ty, allow_bind: bool) {
        let lit = |s: &mut Sema, want: Ty| {
            if !s.coerce(&want, t) {
                let (a, b) = (s.ty_str(&want), s.ty_str(t));
                s.err("E2022", p.span, format!("this pattern is `{a}`, but the value is `{b}`"));
            }
        };
        match &p.kind {
            PatKind::Wild => {}
            PatKind::Bind(id) => {
                if !allow_bind {
                    self.err("E2022", p.span, "bindings are not allowed here: use `if let` or `match` to bind values");
                    return;
                }
                self.declare_local(id, t.clone(), false);
            }
            PatKind::NoneLit => {
                if !matches!(t, Ty::Opt(_) | Ty::Error | Ty::Var(_)) {
                    let ts = self.ty_str(t);
                    self.err("E2022", p.span, format!("`none` can only match optional values, but this is `{ts}`"));
                }
            }
            PatKind::Int(_) => lit(self, Ty::Int),
            PatKind::Float(..) => lit(self, Ty::Float),
            PatKind::Str(_) => lit(self, Ty::Str),
            PatKind::Bool(_) => lit(self, Ty::Bool),
            PatKind::Tuple(ps) => {
                let tys = match t {
                    Ty::Tuple(ts) if ts.len() == ps.len() => ts.clone(),
                    Ty::Error => ps.iter().map(|_| Ty::Error).collect(),
                    Ty::Var(_) => {
                        let ts: Vec<Ty> = ps.iter().map(|_| self.fresh()).collect();
                        self.unify(t, &Ty::Tuple(ts.clone()));
                        ts
                    }
                    _ => {
                        let ts = self.ty_str(t);
                        self.err("E2022", p.span, format!("tuple pattern cannot match `{ts}`"));
                        ps.iter().map(|_| Ty::Error).collect()
                    }
                };
                for (sp, st) in ps.iter().zip(tys.iter()) {
                    self.sub_pattern(sp, st, allow_bind);
                }
            }
            PatKind::Or(ps) => {
                for sp in ps {
                    if pat_has_binding(sp) {
                        self.err("E9001", sp.span, "bindings inside `|` patterns are not implemented yet");
                    }
                    self.pattern(sp, t, false);
                }
            }
            PatKind::Variant { path, args, .. } => self.variant_pattern(p, path, args.as_deref(), t, allow_bind),
        }
    }

    fn variant_pattern(&mut self, p: &Pattern, path: &[ast::Ident], args: Option<&[ast::PatArg]>, t: &Ty, allow_bind: bool) {
        let name = path.last().unwrap();
        // A user enum may have its own `Ok`/`Err` variant: the scrutinee's type decides first.
        let enum_has_it = |s: &Sema, t: &Ty| -> bool {
            let has = |id: AdtId| s.prog.adts[id as usize].is_enum() && s.prog.adts[id as usize].variants().iter().any(|v| v.name == name.name);
            match t {
                Ty::Adt(id, _) => has(*id),
                Ty::Union(ms) => ms.iter().any(|m| matches!(s.shallow(m), Ty::Adt(id, _) if has(id))),
                _ => false,
            }
        };
        if path.len() == 1 && (name.name == "Ok" || name.name == "Err") && !enum_has_it(self, t) {
            let is_ok = name.name == "Ok";
            let inner = match t {
                Ty::Result(a, b) => Some(if is_ok { (**a).clone() } else { (**b).clone() }),
                Ty::Error => None,
                Ty::Var(_) => {
                    let (a, b) = (self.fresh(), self.fresh());
                    self.unify(t, &Ty::result(a.clone(), b.clone()));
                    Some(if is_ok { a } else { b })
                }
                _ => {
                    let ts = self.ty_str(t);
                    self.err("E2022", p.span, format!("`{}` can only match a `Result`, but this is `{ts}`", name.name));
                    None
                }
            };
            self.prog.tables.pats.insert(p.span, if is_ok { PatRes::Ok } else { PatRes::Err });
            if let Some(args) = args {
                if args.len() != 1 {
                    self.err("E2022", p.span, format!("`{}` has exactly one value", name.name));
                }
                for a in args {
                    self.sub_pattern(&a.pat, inner.as_ref().unwrap_or(&Ty::Error), allow_bind);
                }
            }
            return;
        }
        // Resolve the enum.
        let resolved: Option<(AdtId, Vec<Ty>)> = if path.len() == 1 {
            let cands: Vec<(AdtId, Vec<Ty>)> = match t {
                Ty::Adt(id, a) if self.prog.adts[*id as usize].is_enum() => vec![(*id, a.clone())],
                Ty::Union(ms) => ms.iter().filter_map(|m| match self.shallow(m) {
                    Ty::Adt(id, a) if self.prog.adts[id as usize].is_enum() => Some((id, a)),
                    _ => None,
                }).collect(),
                Ty::Error => return,
                _ => Vec::new(),
            };
            let found: Vec<(AdtId, Vec<Ty>)> = cands.iter().filter(|(id, _)| self.prog.adts[*id as usize].variants().iter().any(|v| v.name == name.name)).cloned().collect();
            match found.len() {
                1 => Some(found[0].clone()),
                0 => {
                    if let [(id, _)] = cands.as_slice() {
                        self.unknown_variant(name, *id);
                    } else {
                        let ts = self.ty_str(t);
                        self.err("E2022", p.span, format!("`{}` is not a variant of `{ts}`", name.name));
                    }
                    None
                }
                _ => {
                    self.err("E2022", p.span, format!("`{}` is ambiguous here: qualify it as `Type.{}`", name.name, name.name));
                    None
                }
            }
        } else {
            let tpath = &path[..path.len() - 1];
            let m = self.cx.module;
            let adt = if tpath.len() == 1 {
                match self.lookup_type_name(m, &tpath[0].name) {
                    Some(TypeItem::Adt(a)) => Some(a),
                    _ => None,
                }
            } else if tpath.len() == 2 {
                self.scopes[m as usize].mod_aliases.get(&tpath[0].name).cloned().and_then(|(target, _)| match self.scopes[target as usize].types.get(&tpath[1].name) {
                    Some(TypeItem::Adt(a)) => Some(*a),
                    _ => None,
                })
            } else {
                None
            };
            match adt {
                None => {
                    let tn = tpath.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join(".");
                    self.err("E1013", tpath[0].span.to(tpath.last().unwrap().span), format!("unknown type `{tn}`"));
                    None
                }
                Some(a) => {
                    // The scrutinee must be that enum (or a union containing it).
                    let args = match t {
                        Ty::Adt(id, args) if *id == a => Some(args.clone()),
                        Ty::Union(ms) => ms.iter().find_map(|m| match self.shallow(m) {
                            Ty::Adt(id, args) if id == a => Some(args),
                            _ => None,
                        }),
                        Ty::Error => return,
                        _ => None,
                    };
                    match args {
                        Some(args) => {
                            if self.prog.adts[a as usize].variants().iter().any(|v| v.name == name.name) {
                                Some((a, args))
                            } else {
                                self.unknown_variant(name, a);
                                None
                            }
                        }
                        None => {
                            let (x, y) = (self.prog.adts[a as usize].name.clone(), self.ty_str(t));
                            self.err("E2022", p.span, format!("this pattern matches `{x}`, but the value is `{y}`"));
                            None
                        }
                    }
                }
            }
        };
        let Some((adt, targs)) = resolved else {
            if let Some(args) = args {
                for a in args {
                    self.pattern(&a.pat, &Ty::Error, allow_bind);
                }
            }
            return;
        };
        let vdef = self.prog.adts[adt as usize].variants().iter().position(|v| v.name == name.name).unwrap();
        self.prog.tables.pats.insert(p.span, PatRes::Variant(adt, vdef as u32));
        let fields: Vec<(Option<String>, Ty)> = self.prog.adts[adt as usize].variants()[vdef].fields.iter().map(|(n, t)| (n.clone(), t.subst(&targs))).collect();
        if let Some(args) = args {
            if args.len() != fields.len() {
                self.err("E2022", p.span, format!("`{}` has {} value(s), but the pattern has {}", name.name, fields.len(), args.len()));
            }
            for (i, a) in args.iter().enumerate() {
                let ft = match &a.name {
                    Some(n) => match fields.iter().position(|(fname, _)| fname.as_deref() == Some(n.name.as_str())) {
                        Some(j) => fields[j].1.clone(),
                        None => {
                            self.err("E1009", n.span, format!("`{}` has no field `{}`", name.name, n.name));
                            Ty::Error
                        }
                    },
                    None => fields.get(i).map(|f| f.1.clone()).unwrap_or(Ty::Error),
                };
                self.sub_pattern(&a.pat, &ft, allow_bind);
            }
        }
    }

    // ================================================================ finishing

    pub(crate) fn zonk_all(&mut self) {
        let keys: Vec<ExprId> = self.prog.tables.expr_ty.keys().copied().collect();
        for k in keys {
            let t = self.zonk(&self.prog.tables.expr_ty[&k]);
            self.prog.tables.expr_ty.insert(k, default_vars(&t));
        }
        let keys: Vec<Span> = self.prog.tables.pat_ty.keys().copied().collect();
        for k in keys {
            let t = self.zonk(&self.prog.tables.pat_ty[&k]);
            self.prog.tables.pat_ty.insert(k, default_vars(&t));
        }
        for i in 0..self.prog.tables.locals.len() {
            let t = self.zonk(&self.prog.tables.locals[i].ty);
            self.prog.tables.locals[i].ty = default_vars(&t);
        }
        let z = |s: &Sema, ts: &[Ty]| -> Vec<Ty> { ts.iter().map(|t| default_vars(&s.zonk(t))).collect() };
        let keys: Vec<ExprId> = self.prog.tables.calls.keys().copied().collect();
        for k in keys {
            let mut ci = self.prog.tables.calls[&k].clone();
            ci.param_tys = z(self, &ci.param_tys);
            ci.callee = match ci.callee {
                Callee::Fn(f, a) => Callee::Fn(f, z(self, &a)),
                Callee::Method(f, a) => Callee::Method(f, z(self, &a)),
                Callee::Variant(x, v, a) => Callee::Variant(x, v, z(self, &a)),
                c => c,
            };
            self.prog.tables.calls.insert(k, ci);
        }
        let keys: Vec<ExprId> = self.prog.tables.res.keys().copied().collect();
        for k in keys {
            let r = match self.prog.tables.res[&k].clone() {
                Res::Fn(f, a) => Res::Fn(f, z(self, &a)),
                Res::Variant(x, v, a) => Res::Variant(x, v, z(self, &a)),
                Res::Type(t) => Res::Type(default_vars(&self.zonk(&t))),
                r => r,
            };
            self.prog.tables.res.insert(k, r);
        }
        let keys: Vec<ExprId> = self.prog.tables.record_adt.keys().copied().collect();
        for k in keys {
            let (a, args) = self.prog.tables.record_adt[&k].clone();
            let args = z(self, &args);
            self.prog.tables.record_adt.insert(k, (a, args));
        }
        for t in 0..self.prog.tests.len() {
            let ps: Vec<(LocalId, Ty)> = self.prog.tests[t].params.iter().map(|(l, ty)| (*l, default_vars(&self.zonk(ty)))).collect();
            self.prog.tests[t].params = ps;
        }
        for f in 0..self.prog.fns.len() {
            let r = default_vars(&self.zonk(&self.prog.fns[f].sig.ret));
            self.prog.fns[f].sig.ret = r;
        }
    }
}

fn pat_has_binding(p: &Pattern) -> bool {
    match &p.kind {
        PatKind::Bind(_) => true,
        PatKind::Tuple(ps) | PatKind::Or(ps) => ps.iter().any(pat_has_binding),
        PatKind::Variant { args: Some(a), .. } => a.iter().any(|x| pat_has_binding(&x.pat)),
        _ => false,
    }
}

fn flatten_opt(t: &Ty) -> Ty {
    t.map(&|x| match x {
        Ty::Opt(inner) => match &**inner {
            Ty::Opt(_) => Some(flatten_opt(inner)),
            _ => None,
        },
        _ => None,
    })
}

/// Unresolved inference variables default to `()`.
fn default_vars(t: &Ty) -> Ty {
    t.map(&|x| match x {
        Ty::Var(_) => Some(Ty::Unit),
        _ => None,
    })
}

/// `bind x` (or `name: bind x`) written as `x` (`name: x`).
fn unbind_fix(a: &ast::Arg, value: &str) -> Fix {
    let text = match &a.name {
        Some(n) => format!("{}: {value}", n.name),
        None => value.to_string(),
    };
    Fix::new("Remove `bind`", vec![Edit { span: a.span, replacement: text }])
}
