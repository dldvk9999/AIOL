//! Lowering from the checked AST (plus sema side tables) to AIR.

use crate::td::TdTable;
use crate::*;
use aiol_diag::Span;
use aiol_sema::{AdtKind, ArgSlot, Callee, ConstId, FnId, LocalId, PatRes, Program, Res};
use aiol_syntax::ast::{self, BinOp, Expr, ExprKind, IfCond, LetPat, PatKind, Pattern, StmtKind, UnOp};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
struct Cx {
    vars: Vec<VarDef>,
    locals: HashMap<LocalId, VarId>,
    self_var: Option<VarId>,
    blocks: Vec<Vec<Stmt>>,
    /// Mutable variables (`var`, `mut` params, `mut self`): their containers are
    /// mutated in place, so values read from them are copied when they escape.
    roots: HashSet<VarId>,
    outs: Vec<VarId>,
    has_outs: bool,
    /// Temporaries holding a value read out of a container (`s.cells` in `s.cells[i]`):
    /// cleared after their one use, so a later change of that container does not copy it.
    reads: HashSet<VarId>,
    /// Inside a view's drawing code: the handle the widgets go into (`{ el, before, owner }`).
    ui_parent: Option<VarId>,
    /// The `if`/`match` a region's closure is drawing (not a region again inside itself).
    region_skip: Option<ast::ExprId>,
    /// Inside a `task` body: its run, so a run that a newer one replaced changes no state.
    task_run: Option<VarId>,
}

enum Place {
    Root(VarId),
    /// A view's `state`: a cell, read with `ui_get` and written with `ui_set`.
    State(VarId),
    Field(Box<Place>, AdtId, u32),
    Tuple(Box<Place>, u32),
    Index(Box<Place>, Operand, bool),
}

/// A place moved out of its container to be changed (`Lower::take`): the slot holds unit
/// until `put_back`, so the container does not share the value and changing it copies
/// nothing on the native backend (`s.cells.push(x)` in a loop is not quadratic).
enum Taken {
    Root(VarId),
    Sub(Box<Taken>, Slot, VarId),
    /// A copy of a state cell's value (a fresh value, so setting it back tells the readers).
    State(VarId, VarId),
}

enum Slot {
    Field(AdtId, u32),
    Tuple(u32),
    Index(Operand, bool),
}

impl Taken {
    fn var(&self) -> VarId {
        match self {
            Taken::Root(v) | Taken::Sub(_, _, v) | Taken::State(_, v) => *v,
        }
    }
}

/// A place a call changes: taken (`Taken`), or copied and written back whole.
enum Changed {
    Taken(Taken),
    Copied(Place),
}

/// The receiver of a method call: a value, or (for a `mut self` method) the place it changes.
enum Recv {
    Val(Operand),
    Place(Place),
}

struct L<'a> {
    prog: &'a Program,
    src: &'a dyn Fn(Span) -> String,
    fns: Vec<Option<AFn>>,
    fn_map: HashMap<FnId, FnIdx>,
    pending: Vec<(FnId, FnIdx)>,
    pred_map: HashMap<AdtId, FnIdx>,
    const_map: HashMap<ConstId, u32>,
    consts: Vec<(String, FnIdx)>,
    tdt: TdTable,
    cx: Cx,
    /// Locals of views (ids are program-wide, so they keep their kind inside closures):
    /// `state` and `let` in drawing code are cells, a view's `fn` is a box set once its
    /// closure exists, and a view's parameter that is not a function or a binding is a
    /// thunk the caller passes, so reading it inside an effect follows the caller's state.
    cell_locals: HashSet<LocalId>,
    box_locals: HashSet<LocalId>,
    prop_locals: HashSet<LocalId>,
    /// The next `lift` is a value worked out while drawing (a thunk, a list, a key): sync.
    lift_sync: bool,
}

/// Lower the reachable part of a checked program: `main`, tests and what they use.
pub fn lower(prog: &Program, src: &dyn Fn(Span) -> String) -> Air {
    let mut l = L {
        prog,
        src,
        fns: Vec::new(),
        fn_map: HashMap::new(),
        pending: Vec::new(),
        pred_map: HashMap::new(),
        const_map: HashMap::new(),
        consts: Vec::new(),
        tdt: TdTable::default(),
        cx: Cx::default(),
        cell_locals: HashSet::new(),
        box_locals: HashSet::new(),
        prop_locals: HashSet::new(),
        lift_sync: false,
    };
    let main = prog.main.map(|m| l.fn_index(m));
    let main_returns_result = prog.main.map_or(false, |m| matches!(prog.fns[m as usize].sig.ret, Ty::Result(..)));
    let main_err_td = match prog.main.map(|m| &prog.fns[m as usize].sig.ret) {
        Some(Ty::Result(_, e)) => Some(l.td(e)),
        _ => None,
    };
    let mut tests = Vec::new();
    for t in &prog.tests {
        if prog.modules[t.module as usize].is_std {
            continue;
        }
        let func = l.lower_test(t);
        let params = t.params.iter().map(|(_, ty)| l.td(ty)).collect();
        tests.push(ATest { name: t.name.clone(), module: prog.modules[t.module as usize].name.clone(), func, params, is_async: t.may_suspend });
    }
    l.run();
    let adts = prog
        .adts
        .iter()
        .map(|a| AdtInfo {
            name: a.name.clone(),
            qual: a.qual.clone(),
            fields: a.fields().iter().map(|f| f.name.clone()).collect(),
            variants: a.variants().iter().map(|v| (v.name.clone(), v.fields.iter().enumerate().map(|(i, (n, _))| n.clone().unwrap_or_else(|| format!("_{i}"))).collect())).collect(),
            is_enum: a.is_enum(),
        })
        .collect();
    Air {
        fns: l.fns.into_iter().map(|f| f.expect("function lowered")).collect(),
        tests,
        consts: l.consts,
        tds: l.tdt.tds,
        main,
        main_view: prog.main_view,
        main_returns_result,
        main_err_td,
        adt_names: prog.adts.iter().map(|a| a.name.clone()).collect(),
        adts,
        policy: crate::Policy::default(),
    }
}

fn is_container(t: &Ty) -> bool {
    match t {
        Ty::List(_) | Ty::Map(..) | Ty::Set(_) | Ty::Tuple(_) | Ty::Adt(..) => true,
        Ty::Opt(i) => is_container(i),
        _ => false,
    }
}

impl<'a> L<'a> {
    fn td(&mut self, t: &Ty) -> TdId {
        self.tdt.of(self.prog, t)
    }

    fn ty(&self, e: &Expr) -> Ty {
        self.prog.ty_of(e.id)
    }

    fn fn_index(&mut self, f: FnId) -> FnIdx {
        if let Some(i) = self.fn_map.get(&f) {
            return *i;
        }
        let idx = self.fns.len() as FnIdx;
        self.fns.push(None);
        self.fn_map.insert(f, idx);
        self.pending.push((f, idx));
        idx
    }

    fn run(&mut self) {
        while let Some((f, idx)) = self.pending.pop() {
            let afn = self.lower_fn(f);
            self.fns[idx as usize] = Some(afn);
        }
    }

    // ------------------------------------------------------------ emission helpers

    fn emit(&mut self, s: Stmt) {
        self.cx.blocks.last_mut().expect("block").push(s);
    }

    fn new_var(&mut self, name: &str, ty: Ty) -> VarId {
        self.cx.vars.push(VarDef { name: name.to_string(), ty });
        self.cx.vars.len() as VarId - 1
    }

    fn tmp(&mut self, ty: Ty) -> VarId {
        self.new_var("t", ty)
    }

    fn ext_call(&mut self, ty: Ty, name: &str, args: Vec<Operand>) -> Operand {
        self.set_tmp(ty, Rv::CallExt { name: name.into(), args, tds: vec![], awaits: false, async_variant: false })
    }

    /// Decimal literals are parsed by the runtime (`Decimal_lit`), so both backends share one parser.
    fn decimal_lit(&mut self, text: String) -> Operand {
        self.ext_call(Ty::Decimal, "Decimal_lit", vec![Operand::Str(text)])
    }

    /// `a op b` for numbers, strings and lists; Decimal arithmetic is a runtime call.
    fn arith(&mut self, op: BinOp, t: &Ty, ty: Ty, a: Operand, b: Operand) -> Operand {
        if *t == Ty::Decimal {
            let name = match op {
                BinOp::Add => "Decimal_add",
                BinOp::Sub => "Decimal_sub",
                BinOp::Mul => "Decimal_mul",
                BinOp::Div => "Decimal_div",
                _ => "Decimal_rem",
            };
            return self.ext_call(ty, name, vec![a, b]);
        }
        self.set_tmp(ty, Rv::Bin(bin_kind(op, t), a, b))
    }

    fn set_tmp(&mut self, ty: Ty, rv: Rv) -> Operand {
        let v = self.tmp(ty);
        self.emit(Stmt::Set(v, rv));
        Operand::Var(v)
    }

    fn sub(&mut self, f: impl FnOnce(&mut Self)) -> Vec<Stmt> {
        self.cx.blocks.push(Vec::new());
        f(self);
        self.cx.blocks.pop().unwrap()
    }

    fn not(&mut self, o: Operand) -> Operand {
        self.set_tmp(Ty::Bool, Rv::Not(o))
    }

    /// Copy a mutable variable's container when its value escapes.
    fn esc(&mut self, o: Operand, ty: &Ty) -> Operand {
        if let Operand::Var(v) = &o {
            if self.cx.roots.contains(v) && is_container(ty) {
                return self.set_tmp(ty.clone(), Rv::Copy(o));
            }
        }
        o
    }

    fn emit_return(&mut self, o: Operand) {
        if self.cx.has_outs {
            let mut items = vec![o];
            items.extend(self.cx.outs.iter().map(|v| Operand::Var(*v)));
            let t = self.set_tmp(Ty::Unit, Rv::Tuple(items));
            self.emit(Stmt::Return(t));
        } else {
            self.emit(Stmt::Return(o));
        }
    }

    fn local(&self, l: LocalId) -> VarId {
        *self.cx.locals.get(&l).unwrap_or_else(|| panic!("internal: local {l} has no variable"))
    }

    fn bind_local(&mut self, ident_span: Span, name: &str) -> VarId {
        let l = self.prog.tables.bindings[&ident_span];
        let ty = self.prog.tables.locals[l as usize].ty.clone();
        let v = self.new_var(name, ty);
        self.cx.locals.insert(l, v);
        if self.prog.tables.locals[l as usize].mutable {
            self.cx.roots.insert(v);
        }
        v
    }

    // ------------------------------------------------------------ functions

    fn lower_fn(&mut self, f: FnId) -> AFn {
        let prog = self.prog;
        let def = &prog.fns[f as usize];
        let (sig, body) = prog.fn_decl(f).expect("fn decl");
        let body = body.expect("function body");
        self.cx = Cx { blocks: vec![Vec::new()], ..Default::default() };
        let mut params = Vec::new();
        if def.is_view {
            let h = self.new_var("h", Ty::Unit);
            self.cx.ui_parent = Some(h);
            params.push(h);
        }
        if let Some(is_mut) = def.sig.self_param {
            let v = self.new_var("self", def.self_ty.clone().unwrap_or(Ty::Unit));
            self.cx.self_var = Some(v);
            params.push(v);
            if is_mut {
                self.cx.roots.insert(v);
                self.cx.outs.push(v);
            }
        }
        for p in sig.params.iter().filter(|p| !p.is_self) {
            let v = self.bind_local(p.name.span, &p.name.name);
            if def.is_view {
                let l = self.prog.tables.bindings[&p.name.span];
                if self.is_prop(&self.prog.tables.locals[l as usize].ty) {
                    self.prop_locals.insert(l);
                }
            }
            if p.is_mut {
                self.cx.roots.insert(v);
                self.cx.outs.push(v);
            }
            params.push(v);
        }
        self.cx.has_outs = !self.cx.outs.is_empty();
        for r in &sig.requires {
            let c = self.expr(r);
            let n = self.not(c);
            let msg = format!("requirement failed: {}", (self.src)(r.span));
            self.emit(Stmt::If(n, vec![Stmt::Panic(Operand::Str(msg))], vec![]));
        }
        if def.is_view {
            self.view_body(body, &def.qual);
            self.emit_return(Operand::Unit);
        } else {
            let r = self.block(body);
            self.emit_return(r);
        }
        let cx = std::mem::take(&mut self.cx);
        AFn {
            name: format!("f{}_{}", f, def.name),
            display: def.qual.clone(),
            params,
            n_caps: 0,
            vars: cx.vars,
            body: cx.blocks.into_iter().next().unwrap(),
            is_async: def.may_suspend,
            sync: false,
            has_outs: cx.has_outs,
            owned: cx.outs.clone(),
        }
    }

    fn lower_test(&mut self, t: &'a aiol_sema::TestDef) -> FnIdx {
        let decl = self.prog.test_decl(t);
        let saved = std::mem::replace(&mut self.cx, Cx { blocks: vec![Vec::new()], ..Default::default() });
        let mut params = Vec::new();
        for (l, ty) in &t.params {
            let name = self.prog.tables.locals[*l as usize].name.clone();
            let v = self.new_var(&name, ty.clone());
            self.cx.locals.insert(*l, v);
            params.push(v);
        }
        self.block(&decl.body);
        self.emit(Stmt::Return(Operand::Unit));
        let cx = std::mem::replace(&mut self.cx, saved);
        let idx = self.fns.len() as FnIdx;
        self.fns.push(Some(AFn {
            name: format!("test{idx}"),
            display: format!("test \"{}\"", t.name),
            params,
            n_caps: 0,
            vars: cx.vars,
            body: cx.blocks.into_iter().next().unwrap(),
            is_async: t.may_suspend,
            sync: false,
            has_outs: false,
            owned: Vec::new(),
        }));
        idx
    }

    fn const_index(&mut self, c: ConstId) -> u32 {
        if let Some(i) = self.const_map.get(&c) {
            return *i;
        }
        let def = &self.prog.consts[c as usize];
        let decl = self.prog.const_decl(def);
        let saved = std::mem::replace(&mut self.cx, Cx { blocks: vec![Vec::new()], ..Default::default() });
        let v = self.expr(&decl.value);
        self.emit(Stmt::Return(v));
        let cx = std::mem::replace(&mut self.cx, saved);
        let fidx = self.fns.len() as FnIdx;
        self.fns.push(Some(AFn {
            name: format!("c{c}_{}", def.name),
            display: def.qual.clone(),
            params: Vec::new(),
            n_caps: 0,
            vars: cx.vars,
            body: cx.blocks.into_iter().next().unwrap(),
            is_async: false,
            sync: false,
            has_outs: false,
            owned: Vec::new(),
        }));
        let idx = self.consts.len() as u32;
        self.consts.push((def.qual.clone(), fidx));
        self.const_map.insert(c, idx);
        idx
    }

    fn pred_fn(&mut self, adt: AdtId) -> Option<FnIdx> {
        if let Some(i) = self.pred_map.get(&adt) {
            return Some(*i);
        }
        let a = &self.prog.adts[adt as usize];
        let AdtKind::Refined { base, pred: Some(p) } = &a.kind else { return None };
        let e = self.prog.find_expr(*p)?;
        let saved = std::mem::replace(&mut self.cx, Cx { blocks: vec![Vec::new()], ..Default::default() });
        let sv = self.new_var("self", base.clone());
        self.cx.self_var = Some(sv);
        let v = self.expr(e);
        self.emit(Stmt::Return(v));
        let cx = std::mem::replace(&mut self.cx, saved);
        let fidx = self.fns.len() as FnIdx;
        self.fns.push(Some(AFn {
            name: format!("pred{adt}_{}", a.name),
            display: format!("{}.where", a.qual),
            params: vec![sv],
            n_caps: 0,
            vars: cx.vars,
            body: cx.blocks.into_iter().next().unwrap(),
            is_async: false,
            sync: false,
            has_outs: false,
            owned: Vec::new(),
        }));
        self.pred_map.insert(adt, fidx);
        Some(fidx)
    }

    // ------------------------------------------------------------ statements

    fn block(&mut self, b: &'a ast::Block) -> Operand {
        let n = b.stmts.len();
        for (i, s) in b.stmts.iter().enumerate() {
            if i + 1 == n {
                if let StmtKind::Expr(e) = &s.kind {
                    return self.expr(e);
                }
            }
            self.stmt(s);
        }
        Operand::Unit
    }

    fn bind_letpat(&mut self, pat: &'a LetPat, val: Operand, ty: &Ty) {
        match pat {
            LetPat::Name(id) => {
                let v = self.bind_local(id.span, &id.name);
                self.emit(Stmt::Set(v, Rv::Use(val.clone())));
                self.consume(&val);
            }
            LetPat::Wild(_) => {}
            LetPat::Tuple(ps, span) => {
                let tys = match self.prog.tables.pat_ty.get(span) {
                    Some(Ty::Tuple(ts)) => ts.clone(),
                    _ => match ty {
                        Ty::Tuple(ts) => ts.clone(),
                        _ => vec![Ty::Unit; ps.len()],
                    },
                };
                for (i, p) in ps.iter().enumerate() {
                    let t = tys.get(i).cloned().unwrap_or(Ty::Unit);
                    let x = self.set_tmp(t.clone(), Rv::TupleGet(val.clone(), i as u32));
                    self.bind_letpat(p, x, &t);
                }
            }
        }
    }

    fn stmt(&mut self, s: &'a ast::Stmt) {
        match &s.kind {
            StmtKind::Let { pat: LetPat::Name(id), value, else_block: None, .. } if self.cx.ui_parent.is_some() => self.ui_let(id, value),
            StmtKind::For { pat, iter, key: Some(k), body } if self.cx.ui_parent.is_some() => self.ui_each(pat, iter, k, body),
            StmtKind::Let { pat, value, else_block, .. } => {
                let ty = self.ty(value);
                let v = self.expr(value);
                let v = self.esc(v, &ty);
                if let Some(eb) = else_block {
                    let n = self.set_tmp(Ty::Bool, Rv::IsNone(v.clone()));
                    let body = self.sub(|s| {
                        s.block(eb);
                    });
                    self.emit(Stmt::If(n, body, vec![]));
                }
                self.bind_letpat(pat, v, &ty);
            }
            StmtKind::Var { name, value, else_block, .. } => {
                let ty = self.ty(value);
                let v = self.expr(value);
                if let Some(eb) = else_block {
                    // `var x = opt else { ... }`: a present optional is its value.
                    let n = self.set_tmp(Ty::Bool, Rv::IsNone(v.clone()));
                    let body = self.sub(|s| {
                        s.block(eb);
                    });
                    self.emit(Stmt::If(n, body, vec![]));
                }
                let fresh = matches!(value.kind, ExprKind::List(..) | ExprKind::Map(..) | ExprKind::Record { .. } | ExprKind::Tuple(_));
                let v = if is_container(&ty) && !fresh && matches!(v, Operand::Var(_)) { self.set_tmp(ty.clone(), Rv::Copy(v)) } else { v };
                let var = self.bind_local(name.span, &name.name);
                self.emit(Stmt::Set(var, Rv::Use(v)));
            }
            StmtKind::Expr(e) => {
                self.expr(e);
            }
            StmtKind::Return(v) => {
                let o = match v {
                    Some(x) => self.expr(x),
                    None => Operand::Unit,
                };
                self.emit_return(o);
            }
            StmtKind::Break => self.emit(Stmt::Break),
            StmtKind::Continue => self.emit(Stmt::Continue),
            StmtKind::For { pat, iter, body, .. } => {
                if let ExprKind::Range { lo, hi, inclusive } = &iter.kind {
                    let lo = self.expr(lo);
                    let hi = self.expr(hi);
                    let var = match pat {
                        LetPat::Name(id) => self.bind_local(id.span, &id.name),
                        _ => self.tmp(Ty::Int),
                    };
                    let b = self.sub(|s| {
                        s.block(body);
                    });
                    self.emit(Stmt::ForRange { var, lo, hi, inclusive: *inclusive, body: b });
                    return;
                }
                let it_ty = self.ty(iter);
                let it = self.expr(iter);
                let it = self.esc(it, &it_ty);
                let (list, elem_ty) = match &it_ty {
                    Ty::List(t) => (it, (**t).clone()),
                    Ty::Set(t) => (self.set_tmp(Ty::list((**t).clone()), Rv::CallExt { name: "Set_to_list".into(), args: vec![it], tds: vec![], awaits: false, async_variant: false }), (**t).clone()),
                    Ty::Map(k, v) => {
                        let et = Ty::Tuple(vec![(**k).clone(), (**v).clone()]);
                        (self.set_tmp(Ty::list(et.clone()), Rv::CallExt { name: "Map_entries".into(), args: vec![it], tds: vec![], awaits: false, async_variant: false }), et)
                    }
                    _ => (it, Ty::Unit),
                };
                let ev = self.tmp(elem_ty.clone());
                let b = self.sub(|s| {
                    s.bind_letpat(pat, Operand::Var(ev), &elem_ty);
                    s.block(body);
                });
                self.emit(Stmt::ForEach { var: ev, list, body: b });
            }
            StmtKind::While { cond: IfCond::Expr(cond), body } => {
                let b = self.sub(|s| {
                    let c = s.expr(cond);
                    let n = s.not(c);
                    s.emit(Stmt::If(n, vec![Stmt::Break], vec![]));
                    s.block(body);
                });
                self.emit(Stmt::Loop(b));
            }
            // loop { if let pat = value { body; continue }; break }
            StmtKind::While { cond: IfCond::Let { pat, value }, body } => {
                let b = self.sub(|s| {
                    let v = s.expr(value);
                    s.pat_then(v, pat, &mut |s: &mut Self| {
                        s.block(body);
                        s.emit(Stmt::Continue);
                    });
                    s.emit(Stmt::Break);
                });
                self.emit(Stmt::Loop(b));
            }
            StmtKind::Loop(body) => {
                let b = self.sub(|s| {
                    s.block(body);
                });
                self.emit(Stmt::Loop(b));
            }
            StmtKind::With { provider, body, .. } => {
                let p = self.expr(provider);
                let b = self.sub(|s| {
                    s.block(body);
                });
                self.emit(Stmt::WithNet(p, b));
            }
            StmtKind::Expect(e) => self.expect(e),
            StmtKind::Fn(_) | StmtKind::State { .. } | StmtKind::Task { .. } | StmtKind::Error => {}
        }
    }

    fn expect(&mut self, e: &'a Expr) {
        let src = (self.src)(e.span);
        let msg = format!("expect {src}");
        match &e.kind {
            ExprKind::Binary { op, lhs, rhs } if matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) => {
                let (lt, rt) = (self.ty(lhs), self.ty(rhs));
                let a = self.expr(lhs);
                let b = self.expr(rhs);
                let td = self.td(&lt);
                let c = self.set_tmp(Ty::Bool, Rv::Cmp(cmp_op(*op), a.clone(), b.clone(), td));
                let n = self.not(c);
                let (ls, rs) = ((self.src)(lhs.span), (self.src)(rhs.span));
                let tdr = self.td(&rt);
                self.emit(Stmt::If(n, vec![Stmt::ExpectFail { msg, parts: vec![(ls, a, td), (rs, b, tdr)] }], vec![]));
            }
            ExprKind::Is { expr, pat } => {
                let xt = self.ty(expr);
                let v = self.expr(expr);
                let r = self.is_pattern(v.clone(), pat);
                let n = self.not(r);
                let xs = (self.src)(expr.span);
                let td = self.td(&xt);
                self.emit(Stmt::If(n, vec![Stmt::ExpectFail { msg, parts: vec![(xs, v, td)] }], vec![]));
            }
            _ => {
                let c = self.expr(e);
                let n = self.not(c);
                self.emit(Stmt::If(n, vec![Stmt::ExpectFail { msg, parts: vec![] }], vec![]));
            }
        }
    }

    // ------------------------------------------------------------ expressions

    fn expr(&mut self, e: &'a Expr) -> Operand {
        if let Some(h) = self.cx.ui_parent {
            if self.cx.region_skip != Some(e.id) && self.prog.tables.ui_regions.contains(&e.id) {
                return self.ui_region(h, e);
            }
        }
        let ty = self.ty(e);
        match &e.kind {
            ExprKind::Int(n) => match ty {
                Ty::Float => Operand::Float(*n as f64),
                Ty::Decimal => self.decimal_lit(n.to_string()),
                _ => Operand::Int(*n),
            },
            ExprKind::Float(f, _) => Operand::Float(*f),
            ExprKind::Decimal(s) => self.decimal_lit(s.replace('_', "")),
            ExprKind::Bool(b) => Operand::Bool(*b),
            ExprKind::NoneLit => Operand::None,
            ExprKind::SelfVal => Operand::Var(self.cx.self_var.expect("self")),
            ExprKind::Str(segs) => self.str_segs(segs),
            ExprKind::Tagged { parts, .. } => {
                let mut items = Vec::new();
                for (i, p) in parts.iter().enumerate() {
                    match p {
                        ast::StrSeg::Text(t) => items.push((Operand::Str(t.clone()), false)),
                        ast::StrSeg::Expr(x) => {
                            let xt = self.ty(x);
                            let v = self.expr(x);
                            // A `Url` at the very start is the base (`url"${base}/search?q=${q}"`):
                            // it is already a URL, so it goes in as it is. Anywhere else it is a
                            // value like any other and gets encoded.
                            if i == 0 && matches!(&xt, Ty::Adt(a, _) if Some(*a) == self.prog.known.url) {
                                items.push((v, false));
                                continue;
                            }
                            let s = if xt == Ty::Str {
                                v
                            } else {
                                let td = self.td(&xt);
                                self.set_tmp(Ty::Str, Rv::Show(v, td))
                            };
                            items.push((s, true));
                        }
                    }
                }
                self.set_tmp(ty, Rv::Url(items))
            }
            ExprKind::Name(_) | ExprKind::ImplicitMember(_) => self.res_value(e),
            ExprKind::Field { base, optional, .. } => {
                if self.prog.tables.res.contains_key(&e.id) && !matches!(self.prog.tables.res.get(&e.id), Some(Res::Local(_))) {
                    return self.res_value(e);
                }
                if *optional {
                    let b = self.expr(base);
                    let r = self.tmp(ty.clone());
                    self.emit(Stmt::Set(r, Rv::Use(Operand::None)));
                    let n = self.set_tmp(Ty::Bool, Rv::IsNone(b.clone()));
                    let els = self.sub(|s| {
                        let x = s.field_of(e, b);
                        s.emit(Stmt::Set(r, Rv::Use(x)));
                    });
                    self.emit(Stmt::If(n, vec![], els));
                    return Operand::Var(r);
                }
                let b = self.expr(base);
                self.field_of(e, b)
            }
            ExprKind::Call { callee, args, trailing, .. } => self.call(e, callee, args, trailing.as_deref()),
            ExprKind::Index { base, index } => {
                let bt = self.ty(base);
                let b = self.expr(base);
                let i = self.expr(index);
                let r = match bt {
                    Ty::Map(..) => self.set_tmp(ty, Rv::MapGet(b.clone(), i)),
                    _ => self.set_tmp(ty, Rv::Index(b.clone(), i)),
                };
                self.consume(&b);
                self.mark_read(&r);
                r
            }
            ExprKind::Try(inner) => {
                let it = self.ty(inner);
                let v = self.expr(inner);
                match it {
                    Ty::Result(..) => {
                        let ok = self.set_tmp(Ty::Bool, Rv::IsOk(v.clone()));
                        let n = self.not(ok);
                        let ret = self.sub(|s| s.emit_return(v.clone()));
                        self.emit(Stmt::If(n, ret, vec![]));
                        self.set_tmp(ty, Rv::ResultVal(v))
                    }
                    _ => {
                        let n = self.set_tmp(Ty::Bool, Rv::IsNone(v.clone()));
                        let ret = self.sub(|s| s.emit_return(Operand::None));
                        self.emit(Stmt::If(n, ret, vec![]));
                        v
                    }
                }
            }
            ExprKind::Unary { op, expr } => {
                let v = self.expr(expr);
                match op {
                    UnOp::Not => self.set_tmp(Ty::Bool, Rv::Not(v)),
                    UnOp::Neg if ty == Ty::Decimal => self.ext_call(ty.clone(), "Decimal_neg", vec![v]),
                    UnOp::Neg => self.set_tmp(ty.clone(), Rv::Neg(v, ty == Ty::Float)),
                }
            }
            ExprKind::Binary { op, lhs, rhs } => self.binary(e, *op, lhs, rhs),
            ExprKind::Is { expr, pat } => {
                let v = self.expr(expr);
                self.is_pattern(v, pat)
            }
            ExprKind::Paren(x) => self.expr(x),
            ExprKind::Tuple(xs) => {
                if xs.is_empty() {
                    return Operand::Unit;
                }
                let ops = self.exprs_esc(xs);
                self.set_tmp(ty, Rv::Tuple(ops))
            }
            ExprKind::List(xs, _) => {
                let ops = self.exprs_esc(xs);
                self.set_tmp(ty, Rv::List(ops))
            }
            ExprKind::Map(entries, _) => {
                let mut ops = Vec::new();
                for (k, v) in entries {
                    let k2 = self.expr(k);
                    let vt = self.ty(v);
                    let v2 = self.expr(v);
                    let v2 = self.esc(v2, &vt);
                    ops.push((k2, v2));
                }
                self.set_tmp(ty, Rv::Map(ops))
            }
            ExprKind::Record { fields, .. } => self.record(e, fields),
            ExprKind::If { cond, then_block, else_expr } => {
                let r = self.tmp(ty.clone());
                match cond {
                    IfCond::Expr(c) => {
                        let c = self.expr(c);
                        let t = self.sub(|s| {
                            let v = s.block(then_block);
                            let v = s.esc(v, &ty);
                            s.emit(Stmt::Set(r, Rv::Use(v)));
                        });
                        let el = match else_expr {
                            Some(x) => self.sub(|s| {
                                let v = s.expr(x);
                                let v = s.esc(v, &ty);
                                s.emit(Stmt::Set(r, Rv::Use(v)));
                            }),
                            None => vec![],
                        };
                        self.emit(Stmt::If(c, t, el));
                    }
                    IfCond::Let { pat, value } => {
                        let v = self.expr(value);
                        let m = self.tmp(Ty::Bool);
                        self.emit(Stmt::Set(m, Rv::Use(Operand::Bool(false))));
                        let ty2 = ty.clone();
                        self.pat_then(v, pat, &mut |s: &mut Self| {
                            s.emit(Stmt::Set(m, Rv::Use(Operand::Bool(true))));
                            let x = s.block(then_block);
                            let x = s.esc(x, &ty2);
                            s.emit(Stmt::Set(r, Rv::Use(x)));
                        });
                        if let Some(x) = else_expr {
                            let n = self.not(Operand::Var(m));
                            let el = self.sub(|s| {
                                let v = s.expr(x);
                                let v = s.esc(v, &ty);
                                s.emit(Stmt::Set(r, Rv::Use(v)));
                            });
                            self.emit(Stmt::If(n, el, vec![]));
                        }
                    }
                }
                Operand::Var(r)
            }
            ExprKind::Match { scrutinee, arms } => {
                let s = self.expr(scrutinee);
                let s = match s {
                    Operand::Var(_) => s,
                    other => {
                        let st = self.ty(scrutinee);
                        self.set_tmp(st, Rv::Use(other))
                    }
                };
                let r = self.tmp(ty.clone());
                let m = self.tmp(Ty::Bool);
                self.emit(Stmt::Set(m, Rv::Use(Operand::Bool(false))));
                for (i, arm) in arms.iter().enumerate() {
                    let ty2 = ty.clone();
                    let body = self.sub(|this| {
                        this.pat_then(s.clone(), &arm.pat, &mut |t: &mut Self| {
                            let run = |t: &mut Self| {
                                t.emit(Stmt::Set(m, Rv::Use(Operand::Bool(true))));
                                let v = t.expr(&arm.body);
                                let v = t.esc(v, &ty2);
                                t.emit(Stmt::Set(r, Rv::Use(v)));
                            };
                            match &arm.guard {
                                Some(g) => {
                                    let c = t.expr(g);
                                    let inner = t.sub(run);
                                    t.emit(Stmt::If(c, inner, vec![]));
                                }
                                None => run(t),
                            }
                        });
                    });
                    if i == 0 {
                        for st in body {
                            self.emit(st);
                        }
                    } else {
                        let n = self.not(Operand::Var(m));
                        self.emit(Stmt::If(n, body, vec![]));
                    }
                }
                Operand::Var(r)
            }
            ExprKind::Lambda { params, body, .. } => self.lambda(e, params, body),
            ExprKind::Block(b) => self.block(b),
            ExprKind::Assign { target, op, value } => {
                self.assign(target, *op, value);
                Operand::Unit
            }
            ExprKind::Range { .. } | ExprKind::Scope(_) | ExprKind::Spawn(_) | ExprKind::Error => Operand::Unit,
        }
    }

    fn exprs_esc(&mut self, xs: &'a [Expr]) -> Vec<Operand> {
        let mut out = Vec::new();
        for x in xs {
            let t = self.ty(x);
            let v = self.expr(x);
            out.push(self.esc(v, &t));
        }
        out
    }

    fn str_segs(&mut self, segs: &'a [ast::StrSeg]) -> Operand {
        let mut parts = Vec::new();
        for s in segs {
            match s {
                ast::StrSeg::Text(t) => parts.push(Operand::Str(t.clone())),
                ast::StrSeg::Expr(x) => {
                    let xt = self.ty(x);
                    let v = self.expr(x);
                    if xt == Ty::Str {
                        parts.push(v);
                    } else {
                        let td = self.td(&xt);
                        parts.push(self.set_tmp(Ty::Str, Rv::Show(v, td)));
                    }
                }
            }
        }
        match parts.len() {
            0 => Operand::Str(String::new()),
            1 if matches!(parts[0], Operand::Str(_)) => parts.pop().unwrap(),
            _ => self.set_tmp(Ty::Str, Rv::Concat(parts)),
        }
    }

    fn field_of(&mut self, e: &Expr, b: Operand) -> Operand {
        let ty = self.ty(e);
        let rv = if let Some((adt, idx)) = self.prog.tables.field_index.get(&e.id) {
            Rv::Field(b.clone(), *adt, *idx)
        } else if let Some(i) = self.prog.tables.tuple_index.get(&e.id) {
            Rv::TupleGet(b.clone(), *i)
        } else {
            return Operand::Unit;
        };
        let r = self.set_tmp(ty, rv);
        self.consume(&b);
        self.mark_read(&r);
        r
    }

    fn mark_read(&mut self, o: &Operand) {
        if let Operand::Var(v) = o {
            self.cx.reads.insert(*v);
        }
    }

    /// After the one use of a temporary read out of a container, drop its reference.
    fn consume(&mut self, o: &Operand) {
        if let Operand::Var(v) = o {
            if self.cx.reads.remove(v) {
                self.clear(*v);
            }
        }
    }

    /// A name/path resolved by sema to something other than a field.
    fn res_value(&mut self, e: &Expr) -> Operand {
        let ty = self.ty(e);
        match self.prog.tables.res.get(&e.id).cloned() {
            Some(Res::Local(l)) => self.local_value(l, ty),
            Some(Res::SelfVal) => Operand::Var(self.cx.self_var.expect("self")),
            Some(Res::Const(c)) => {
                let i = self.const_index(c);
                self.set_tmp(ty, Rv::Const(i))
            }
            Some(Res::Variant(adt, vi, _)) => self.set_tmp(ty, Rv::Variant(adt, vi, vec![])),
            Some(Res::Fn(f, _)) => self.fn_value(f, ty),
            _ => Operand::Unit,
        }
    }

    fn fn_value(&mut self, f: FnId, ty: Ty) -> Operand {
        let def = &self.prog.fns[f as usize];
        if def.abi.is_some() {
            let arity = def.sig.params.len() + usize::from(def.sig.self_param.is_some());
            let name = mangle(&def.qual);
            return self.set_tmp(ty, Rv::ExtClosure { name, arity, awaits: def.may_suspend });
        }
        let idx = self.fn_index(f);
        self.set_tmp(ty, Rv::Closure(idx, vec![]))
    }

    fn record(&mut self, e: &'a Expr, fields: &'a [ast::FieldInit]) -> Operand {
        let ty = self.ty(e);
        let Some((adt, targs)) = self.prog.tables.record_adt.get(&e.id).cloned() else { return Operand::Unit };
        let fdefs = self.prog.adts[adt as usize].fields().to_vec();
        let mut given: Vec<Option<Operand>> = vec![None; fdefs.len()];
        let mut spread: Option<Operand> = None;
        for f in fields {
            match f {
                ast::FieldInit::Spread(x) => {
                    let v = self.expr(x);
                    spread = Some(v);
                }
                ast::FieldInit::Field { name, value } => {
                    let vt = self.ty(value);
                    let v = self.expr(value);
                    let v = self.esc(v, &vt);
                    if let Some(i) = fdefs.iter().position(|d| d.name == name.name) {
                        given[i] = Some(v);
                    }
                }
                ast::FieldInit::Punned(name) => {
                    if let Some(l) = self.prog.tables.punned.get(&name.span) {
                        let lt = self.prog.tables.locals[*l as usize].ty.clone();
                        let var = self.local_value(*l, lt.clone());
                        let v = self.esc(var, &lt);
                        if let Some(i) = fdefs.iter().position(|d| d.name == name.name) {
                            given[i] = Some(v);
                        }
                    }
                }
            }
        }
        let mut ops = Vec::new();
        for (i, fd) in fdefs.iter().enumerate() {
            let v = match given[i].take() {
                Some(v) => v,
                None => match &spread {
                    Some(s) => {
                        let ft = fd.ty.subst(&targs);
                        self.set_tmp(ft, Rv::Field(s.clone(), adt, i as u32))
                    }
                    None => match fd.default.and_then(|d| self.prog.find_expr(d)) {
                        Some(d) => self.expr(d),
                        None => Operand::Unit,
                    },
                },
            };
            ops.push(v);
        }
        self.set_tmp(ty, Rv::Record(adt, ops))
    }

    fn binary(&mut self, e: &'a Expr, op: BinOp, lhs: &'a Expr, rhs: &'a Expr) -> Operand {
        let ty = self.ty(e);
        match op {
            BinOp::And | BinOp::Or => {
                let r = self.tmp(Ty::Bool);
                let a = self.expr(lhs);
                self.emit(Stmt::Set(r, Rv::Use(a)));
                let b = self.sub(|s| {
                    let v = s.expr(rhs);
                    s.emit(Stmt::Set(r, Rv::Use(v)));
                });
                if op == BinOp::And {
                    self.emit(Stmt::If(Operand::Var(r), b, vec![]));
                } else {
                    self.emit(Stmt::If(Operand::Var(r), vec![], b));
                }
                Operand::Var(r)
            }
            BinOp::Coalesce => {
                let r = self.tmp(ty.clone());
                let a = self.expr(lhs);
                let n = self.set_tmp(Ty::Bool, Rv::IsNone(a.clone()));
                let b = self.sub(|s| {
                    let v = s.expr(rhs);
                    let v = s.esc(v, &ty);
                    s.emit(Stmt::Set(r, Rv::Use(v)));
                });
                let a2 = self.esc(a, &ty);
                self.emit(Stmt::If(n, b, vec![Stmt::Set(r, Rv::Use(a2))]));
                Operand::Var(r)
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let lt = self.ty(lhs);
                let a = self.expr(lhs);
                let b = self.expr(rhs);
                let td = self.td(&lt);
                self.set_tmp(Ty::Bool, Rv::Cmp(cmp_op(op), a, b, td))
            }
            _ => {
                let lt = self.ty(lhs);
                let a = self.expr(lhs);
                let b = self.expr(rhs);
                self.arith(op, &lt, ty, a, b)
            }
        }
    }

    // ------------------------------------------------------------ places & assignment

    fn place(&mut self, e: &'a Expr) -> Place {
        match &e.kind {
            ExprKind::Name(_) => match self.prog.tables.res.get(&e.id) {
                Some(Res::Local(l)) if self.cell_locals.contains(l) => Place::State(self.local(*l)),
                Some(Res::Local(l)) if self.box_locals.contains(l) || self.prop_locals.contains(l) => {
                    let v = self.expr(e);
                    let t = self.tmp(self.ty(e));
                    self.emit(Stmt::Set(t, Rv::Use(v)));
                    Place::Root(t)
                }
                Some(Res::Local(l)) => Place::Root(self.local(*l)),
                _ => Place::Root(self.cx.self_var.unwrap_or(0)),
            },
            ExprKind::SelfVal => Place::Root(self.cx.self_var.expect("self")),
            ExprKind::Paren(x) => self.place(x),
            ExprKind::Field { base, .. } => {
                let pb = self.place(base);
                if let Some((adt, idx)) = self.prog.tables.field_index.get(&e.id) {
                    Place::Field(Box::new(pb), *adt, *idx)
                } else {
                    let i = self.prog.tables.tuple_index.get(&e.id).copied().unwrap_or(0);
                    Place::Tuple(Box::new(pb), i)
                }
            }
            ExprKind::Index { base, index } => {
                let is_map = matches!(self.ty(base), Ty::Map(..));
                let pb = self.place(base);
                let i = self.expr(index);
                Place::Index(Box::new(pb), i, is_map)
            }
            _ => {
                let v = self.expr(e);
                let t = self.tmp(self.ty(e));
                self.emit(Stmt::Set(t, Rv::Use(v)));
                Place::Root(t)
            }
        }
    }

    fn place_read(&mut self, p: &Place) -> Operand {
        match p {
            Place::Root(v) => Operand::Var(*v),
            Place::State(c) => self.ext_call(Ty::Unit, "ui_get", vec![Operand::Var(*c)]),
            Place::Field(pp, adt, i) => {
                let b = self.place_read(pp);
                self.set_tmp(Ty::Unit, Rv::Field(b, *adt, *i))
            }
            Place::Tuple(pp, i) => {
                let b = self.place_read(pp);
                self.set_tmp(Ty::Unit, Rv::TupleGet(b, *i))
            }
            Place::Index(pp, idx, _) => {
                let b = self.place_read(pp);
                self.set_tmp(Ty::Unit, Rv::Index(b, idx.clone()))
            }
        }
    }

    /// A variable holding a uniquely owned value of the place, ready to mutate.
    fn place_unique(&mut self, p: &Place) -> VarId {
        match p {
            Place::Root(v) => *v,
            Place::State(_) => {
                let cur = self.place_read(p);
                let t = self.tmp(Ty::Unit);
                self.emit(Stmt::Set(t, Rv::Copy(cur)));
                t
            }
            _ => {
                let cur = self.place_read(p);
                let t = self.tmp(Ty::Unit);
                self.emit(Stmt::Set(t, Rv::Unique(cur)));
                t
            }
        }
    }

    /// Move the value at a place out for changing; see `Taken`.
    fn take(&mut self, p: &Place) -> Taken {
        let (pp, slot) = match p {
            Place::Root(v) => return Taken::Root(*v),
            Place::State(c) => return Taken::State(*c, self.place_unique(p)),
            Place::Field(pp, adt, i) => (pp, Slot::Field(*adt, *i)),
            Place::Tuple(pp, i) => (pp, Slot::Tuple(*i)),
            Place::Index(pp, idx, is_map) => (pp, Slot::Index(idx.clone(), *is_map)),
        };
        let par = self.take(pp);
        let pv = par.var();
        let rv = match &slot {
            Slot::Field(adt, i) => Rv::Field(Operand::Var(pv), *adt, *i),
            Slot::Tuple(i) => Rv::TupleGet(Operand::Var(pv), *i),
            Slot::Index(idx, _) => Rv::Index(Operand::Var(pv), idx.clone()),
        };
        let cur = self.set_tmp(Ty::Unit, rv);
        self.set_slot(pv, &slot, Operand::Unit);
        let t = self.tmp(Ty::Unit);
        self.emit(Stmt::Set(t, Rv::Unique(cur)));
        Taken::Sub(Box::new(par), slot, t)
    }

    fn set_slot(&mut self, pv: VarId, slot: &Slot, val: Operand) {
        match slot {
            Slot::Field(adt, i) => self.emit(Stmt::SetField(pv, *adt, *i, val)),
            Slot::Tuple(i) => self.emit(Stmt::SetTuple(pv, *i, val)),
            Slot::Index(idx, is_map) => self.emit(Stmt::SetIndex { var: pv, index: idx.clone(), value: val, is_map: *is_map }),
        }
    }

    /// Store `val` where `t` was taken from, and its parents back into theirs.
    fn put_back(&mut self, t: Taken, val: Operand) {
        match t {
            Taken::Root(v) => {
                if val != Operand::Var(v) {
                    self.emit(Stmt::Set(v, Rv::Use(val)));
                }
            }
            Taken::State(c, _) => self.ui_set(c, val),
            Taken::Sub(par, slot, var) => {
                let pv = par.var();
                self.set_slot(pv, &slot, val);
                // The slot is the value's only owner again.
                self.clear(var);
                self.put_back(*par, Operand::Var(pv));
            }
        }
    }

    /// Drop a temporary's reference.
    fn clear(&mut self, v: VarId) {
        self.emit(Stmt::Set(v, Rv::Use(Operand::Unit)));
    }

    fn place_write(&mut self, p: &Place, val: Operand) {
        let (pp, slot) = match p {
            Place::Root(v) => return self.emit(Stmt::Set(*v, Rv::Use(val))),
            Place::State(c) => return self.ui_set(*c, val),
            Place::Field(pp, adt, i) => (pp, Slot::Field(*adt, *i)),
            Place::Tuple(pp, i) => (pp, Slot::Tuple(*i)),
            Place::Index(pp, idx, is_map) => (pp, Slot::Index(idx.clone(), *is_map)),
        };
        let par = self.take(pp);
        self.set_slot(par.var(), &slot, val);
        let pv = par.var();
        self.put_back(par, Operand::Var(pv));
    }

    /// The copying form of `place_write`, for calls that change more than one place: those
    /// places may overlap (`f(mut s.a.x, mut s.a.y)`), and a taken parent would read as unit.
    fn place_write_copy(&mut self, p: &Place, val: Operand) {
        match p {
            Place::Root(v) => self.emit(Stmt::Set(*v, Rv::Use(val))),
            Place::State(c) => self.ui_set(*c, val),
            Place::Field(pp, adt, i) => {
                let u = self.place_unique(pp);
                self.emit(Stmt::SetField(u, *adt, *i, val));
                if !matches!(**pp, Place::Root(_)) {
                    self.place_write_copy(pp, Operand::Var(u));
                }
            }
            Place::Tuple(pp, i) => {
                let u = self.place_unique(pp);
                self.emit(Stmt::SetTuple(u, *i, val));
                if !matches!(**pp, Place::Root(_)) {
                    self.place_write_copy(pp, Operand::Var(u));
                }
            }
            Place::Index(pp, idx, is_map) => {
                let u = self.place_unique(pp);
                self.emit(Stmt::SetIndex { var: u, index: idx.clone(), value: val, is_map: *is_map });
                if !matches!(**pp, Place::Root(_)) {
                    self.place_write_copy(pp, Operand::Var(u));
                }
            }
        }
    }

    fn assign(&mut self, target: &'a Expr, op: ast::AssignOp, value: &'a Expr) {
        let tt = self.ty(target);
        let p = self.place(target);
        let val = match op.bin_op() {
            None => {
                let vt = self.ty(value);
                let v = self.expr(value);
                self.esc(v, &vt)
            }
            Some(b) => {
                let cur = self.place_read(&p);
                let v = self.expr(value);
                self.arith(b, &tt, tt.clone(), cur, v)
            }
        };
        self.place_write(&p, val);
    }

    // ------------------------------------------------------------ calls

    fn arg_suspends(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Lambda { .. } => self.prog.tables.lambda_suspends.get(&e.id).copied().unwrap_or(true),
            ExprKind::Paren(x) => self.arg_suspends(x),
            _ => match self.prog.tables.res.get(&e.id) {
                Some(Res::Fn(f, _)) => self.prog.fns[*f as usize].may_suspend,
                _ => true,
            },
        }
    }

    fn call(&mut self, e: &'a Expr, callee: &'a Expr, args: &'a [ast::Arg], trailing: Option<&'a Expr>) -> Operand {
        let ty = self.ty(e);
        let Some(ci) = self.prog.tables.calls.get(&e.id).cloned() else { return Operand::Unit };
        let arg_exprs: Vec<&'a Expr> = args.iter().map(|a| &a.value).chain(trailing).collect();
        match &ci.callee {
            Callee::Panic => {
                let m = self.expr(arg_exprs[0]);
                self.emit(Stmt::Panic(m));
                Operand::Unit
            }
            Callee::Assert => {
                let c = self.expr(arg_exprs[0]);
                let n = self.not(c);
                let msg = format!("assertion failed: {}", (self.src)(arg_exprs[0].span));
                self.emit(Stmt::If(n, vec![Stmt::Panic(Operand::Str(msg))], vec![]));
                Operand::Unit
            }
            Callee::Some => self.expr(arg_exprs[0]),
            Callee::Panics => {
                let f = self.expr(arg_exprs[0]);
                let async_variant = self.arg_suspends(arg_exprs[0]);
                self.set_tmp(ty, Rv::CallExt { name: "panics".into(), args: vec![f], tds: vec![], awaits: async_variant, async_variant })
            }
            Callee::Ok | Callee::Err => {
                let at = self.ty(arg_exprs[0]);
                let v = self.expr(arg_exprs[0]);
                let v = self.esc(v, &at);
                let rv = if matches!(ci.callee, Callee::Ok) { Rv::Ok(v) } else { Rv::Err(v) };
                self.set_tmp(ty, rv)
            }
            Callee::Variant(adt, vi, _) => {
                let ops = self.call_args_by_value(&ci, &arg_exprs);
                self.set_tmp(ty, Rv::Variant(*adt, *vi, ops))
            }
            Callee::RefinedParse(adt) => {
                let v = self.expr(arg_exprs[0]);
                let r = self.tmp(ty.clone());
                let ve = self.prog.known.validation_error;
                let name = self.prog.adts[*adt as usize].name.clone();
                let ok_branch = vec![Stmt::Set(r, Rv::Ok(v.clone()))];
                let msg = match &self.prog.adts[*adt as usize].kind {
                    AdtKind::Refined { pred: Some(p), .. } => match self.prog.find_expr(*p) {
                        // A long rule reads worse than none; the type's doc comment explains it.
                        Some(pe) if pe.span.len() <= 100 => format!("invalid {name}: expected {}", (self.src)(pe.span)),
                        _ => format!("invalid {name}"),
                    },
                    _ => format!("invalid {name}"),
                };
                match self.pred_fn(*adt) {
                    Some(pf) => {
                        let c = self.set_tmp(Ty::Bool, Rv::Call(pf, vec![v.clone()]));
                        let err_branch = self.sub(|s| {
                            let rec = match ve {
                                Some(vadt) => s.set_tmp(Ty::Unit, Rv::Record(vadt, vec![Operand::Str(msg)])),
                                None => Operand::Str(msg),
                            };
                            s.emit(Stmt::Set(r, Rv::Err(rec)));
                        });
                        self.emit(Stmt::If(c, ok_branch, err_branch));
                    }
                    None => {
                        for s in ok_branch {
                            self.emit(s);
                        }
                    }
                }
                Operand::Var(r)
            }
            Callee::Closure => {
                let c = self.expr(callee);
                let ops = self.call_args_by_value(&ci, &arg_exprs);
                self.set_tmp(ty, Rv::CallClosure(c, ops))
            }
            Callee::Fn(f, targs) if self.prog.fns[*f as usize].is_view && self.cx.ui_parent.is_some() => {
                let targs = targs.clone();
                self.view_call(*f, &targs, &ci, &arg_exprs)
            }
            Callee::Fn(f, targs) | Callee::Method(f, targs) => {
                let is_method = matches!(ci.callee, Callee::Method(..));
                if is_method {
                    if let ExprKind::Field { base, optional: true, .. } = &callee.kind {
                        // `x?.m()`: call only when present.
                        let b = self.expr(base);
                        let r = self.tmp(ty.clone());
                        self.emit(Stmt::Set(r, Rv::Use(Operand::None)));
                        let n = self.set_tmp(Ty::Bool, Rv::IsNone(b.clone()));
                        let (f, targs) = (*f, targs.clone());
                        let els = self.sub(|s| {
                            let v = s.call_fn(e, f, &targs, &ci, &arg_exprs, Some(Recv::Val(b)));
                            s.emit(Stmt::Set(r, Rv::Use(v)));
                        });
                        self.emit(Stmt::If(n, vec![], els));
                        return Operand::Var(r);
                    }
                    let ExprKind::Field { base, .. } = &callee.kind else { return Operand::Unit };
                    let def = &self.prog.fns[*f as usize];
                    let recv = if ci.mut_self {
                        Recv::Place(self.place(base))
                    } else {
                        let bt = self.ty(base);
                        let v = self.expr(base);
                        let v = if def.abi.is_some() { v } else { self.esc(v, &bt) };
                        Recv::Val(v)
                    };
                    let targs = targs.clone();
                    return self.call_fn(e, *f, &targs, &ci, &arg_exprs, Some(recv));
                }
                let targs = targs.clone();
                self.call_fn(e, *f, &targs, &ci, &arg_exprs, None)
            }
        }
    }

    /// Evaluate arguments in source order; return operands in parameter order and the
    /// places of `mut` arguments with their index there (their operand is left as unit: the
    /// caller takes them after every argument is evaluated, see `Taken`).
    fn call_args(&mut self, ci: &aiol_sema::CallInfo, arg_exprs: &[&'a Expr], defaults: Option<FnId>) -> (Vec<Operand>, Vec<(usize, Place)>) {
        let mut given: Vec<Option<Operand>> = vec![None; arg_exprs.len()];
        let mut places: HashMap<usize, Place> = HashMap::new();
        for (ai, ae) in arg_exprs.iter().enumerate() {
            let pi = ci.args.iter().position(|s| matches!(s, ArgSlot::Given(x) if *x == ai));
            match pi {
                Some(pi) if ci.mut_params.get(pi) == Some(&true) => {
                    places.insert(pi, self.place(ae));
                    given[ai] = Some(Operand::Unit);
                }
                Some(_) => {
                    let at = self.ty(ae);
                    let v = self.expr(ae);
                    given[ai] = Some(self.esc(v, &at));
                }
                None => {
                    self.expr(ae);
                }
            }
        }
        let mut ops = Vec::new();
        let mut mut_places = Vec::new();
        for (pi, s) in ci.args.iter().enumerate() {
            match s {
                ArgSlot::Given(ai) => ops.push(given[*ai].clone().unwrap_or(Operand::Unit)),
                ArgSlot::Default(di) => {
                    let d = defaults.and_then(|f| self.prog.fns[f as usize].default_exprs.get(*di).copied().flatten()).and_then(|id| self.prog.find_expr(id));
                    match d {
                        Some(d) => {
                            let v = self.expr(d);
                            ops.push(v);
                        }
                        None => ops.push(Operand::Unit),
                    }
                }
            }
            if let Some(p) = places.remove(&pi) {
                mut_places.push((ops.len() - 1, p));
            }
        }
        (ops, mut_places)
    }

    /// `call_args` for callees that write nothing back: `mut` arguments are passed as copies.
    fn call_args_by_value(&mut self, ci: &aiol_sema::CallInfo, arg_exprs: &[&'a Expr]) -> Vec<Operand> {
        let (mut ops, places) = self.call_args(ci, arg_exprs, None);
        for (i, p) in places {
            ops[i] = Operand::Var(self.place_unique(&p));
        }
        ops
    }

    /// Get a changed place ready: taken when it is the call's only one, else copied.
    fn mut_place(&mut self, p: Place, single: bool) -> (Operand, Changed) {
        if single {
            let t = self.take(&p);
            (Operand::Var(t.var()), Changed::Taken(t))
        } else {
            let u = self.place_unique(&p);
            (Operand::Var(u), Changed::Copied(p))
        }
    }

    fn write_back(&mut self, c: Changed, val: Operand) {
        match c {
            Changed::Taken(t) => self.put_back(t, val),
            Changed::Copied(p) => {
                if !matches!(p, Place::Root(_)) || val != Operand::Var(match p { Place::Root(v) => v, _ => 0 }) {
                    self.place_write_copy(&p, val)
                }
            }
        }
    }

    fn call_fn(&mut self, e: &'a Expr, f: FnId, targs: &[Ty], ci: &aiol_sema::CallInfo, arg_exprs: &[&'a Expr], recv: Option<Recv>) -> Operand {
        let ty = self.ty(e);
        let prog = self.prog;
        let def = &prog.fns[f as usize];
        let (mut ops, arg_places) = self.call_args(ci, arg_exprs, Some(f));
        // After every argument: `s.cells.push(s.cells.len())` reads the list before it is taken.
        let single = arg_places.len() + matches!(recv, Some(Recv::Place(_))) as usize == 1;
        let (recv_op, recv_changed) = match recv {
            Some(Recv::Val(o)) => (Some(o), None),
            Some(Recv::Place(p)) => {
                let (o, c) = self.mut_place(p, single);
                (Some(o), Some(c))
            }
            None => (None, None),
        };
        let mut arg_changed = Vec::new();
        for (i, p) in arg_places {
            let (o, c) = self.mut_place(p, single);
            ops[i] = o.clone();
            arg_changed.push((o, c));
        }
        let mut all: Vec<Operand> = recv_op.iter().cloned().collect();
        all.extend(ops);
        // Read temporaries among the operands, dropped after the call.
        let reads: Vec<Operand> = all.iter().filter(|o| matches!(o, Operand::Var(v) if self.cx.reads.contains(v))).cloned().collect();
        let r = self.call_fn_inner(e, f, targs, ci, arg_exprs, ty, def, all, recv_op, recv_changed, arg_changed);
        for o in &reads {
            self.consume(o);
        }
        r
    }

    #[allow(clippy::too_many_arguments)]
    fn call_fn_inner(
        &mut self,
        e: &'a Expr,
        f: FnId,
        targs: &[Ty],
        ci: &aiol_sema::CallInfo,
        arg_exprs: &[&'a Expr],
        ty: Ty,
        def: &'a aiol_sema::FnDef,
        all: Vec<Operand>,
        recv_op: Option<Operand>,
        recv_changed: Option<Changed>,
        arg_changed: Vec<(Operand, Changed)>,
    ) -> Operand {
        let _ = e;
        if def.abi.is_some() {
            let name = mangle(&def.qual);
            let tds = if def.reflect { targs.iter().map(|t| self.td(t)).collect() } else { Vec::new() };
            if ci.mut_self {
                let Some(Operand::Var(rv)) = recv_op else { return Operand::Unit };
                let dst = self.tmp(ty);
                self.emit(Stmt::MutCall { name, recv: rv, args: all[1..].to_vec(), dst: Some(dst) });
                if let Some(c) = recv_changed {
                    self.write_back(c, Operand::Var(rv));
                }
                for (o, c) in arg_changed {
                    self.write_back(c, o);
                }
                return Operand::Var(dst);
            }
            let mut async_variant = false;
            for (pi, s) in ci.args.iter().enumerate() {
                if let (Some(Ty::Fn(..)), ArgSlot::Given(ai)) = (ci.param_tys.get(pi), s) {
                    if self.arg_suspends(arg_exprs[*ai]) {
                        async_variant = true;
                    }
                }
            }
            let awaits = def.may_suspend || async_variant;
            let r = self.set_tmp(ty, Rv::CallExt { name, args: all, tds, awaits, async_variant });
            if let Some(c) = recv_changed {
                let o = recv_op.unwrap_or(Operand::Unit);
                self.write_back(c, o);
            }
            for (o, c) in arg_changed {
                self.write_back(c, o);
            }
            return r;
        }
        let fidx = self.fn_index(f);
        let has_outs = def.sig.self_param == Some(true) || def.sig.params.iter().any(|p| p.is_mut);
        if has_outs {
            let mut all = all;
            // The call takes its `mut self` operand: one given by value (`x?.m()`) goes
            // through a temporary, so the variable it came from keeps its value.
            if def.sig.self_param == Some(true) && recv_changed.is_none() {
                if let Some(o) = all.first().cloned() {
                    all[0] = self.set_tmp(Ty::Unit, Rv::Use(o));
                }
            }
            let t = self.set_tmp(Ty::Unit, Rv::Call(fidx, all));
            let r = self.set_tmp(ty, Rv::TupleGet(t.clone(), 0));
            let mut k = 1;
            let mut recv_changed = recv_changed;
            if def.sig.self_param == Some(true) {
                let v = self.set_tmp(Ty::Unit, Rv::TupleGet(t.clone(), k));
                if let Some(c) = recv_changed.take() {
                    self.write_back(c, v.clone());
                }
                if let Operand::Var(x) = v {
                    self.clear(x);
                }
                k += 1;
            }
            if let Some(c) = recv_changed {
                let o = recv_op.unwrap_or(Operand::Unit);
                self.write_back(c, o);
            }
            for (_, c) in arg_changed {
                let v = self.set_tmp(Ty::Unit, Rv::TupleGet(t.clone(), k));
                self.write_back(c, v.clone());
                if let Operand::Var(x) = v {
                    self.clear(x);
                }
                k += 1;
            }
            if let Operand::Var(x) = t {
                self.clear(x);
            }
            return r;
        }
        let r = self.set_tmp(ty, Rv::Call(fidx, all));
        if let Some(c) = recv_changed {
            let o = recv_op.unwrap_or(Operand::Unit);
            self.write_back(c, o);
        }
        for (o, c) in arg_changed {
            self.write_back(c, o);
        }
        r
    }

    // ------------------------------------------------------------ views

    /// A view's parameter that its caller passes as a thunk (see `prop_locals`).
    fn is_prop(&self, t: &Ty) -> bool {
        !matches!(t, Ty::Fn(..)) && !matches!(t, Ty::Adt(a, _) if Some(*a) == self.prog.known.binding)
    }

    /// A local's value: cells and boxes are read through the runtime, thunks are called.
    fn local_value(&mut self, l: LocalId, ty: Ty) -> Operand {
        let v = Operand::Var(self.local(l));
        if self.cell_locals.contains(&l) {
            self.ext_call(ty, "ui_get", vec![v])
        } else if self.box_locals.contains(&l) {
            self.ext_call(ty, "ui_box_get", vec![v])
        } else if self.prop_locals.contains(&l) {
            self.set_tmp(ty, Rv::CallClosure(v, vec![]))
        } else {
            v
        }
    }

    fn ui_set(&mut self, cell: VarId, val: Operand) {
        match self.cx.task_run {
            Some(run) => self.ui_ext("ui_task_set", vec![Operand::Var(run), Operand::Var(cell), val]),
            None => self.ui_ext("ui_set", vec![Operand::Var(cell), val]),
        }
    }

    fn ui_ext(&mut self, name: &str, args: Vec<Operand>) {
        self.emit(Stmt::Eval(Rv::CallExt { name: name.into(), args, tds: vec![], awaits: false, async_variant: false }));
    }

    /// A closure over every local in scope (views do not record captures for the code they
    /// turn into closures): `[locals..., h?, params...]`. With `handle` its body draws.
    fn lift(&mut self, handle: bool, params: impl FnOnce(&mut Self) -> Vec<VarId>, body: impl FnOnce(&mut Self) -> Operand) -> Operand {
        let sync = handle || std::mem::take(&mut self.lift_sync);
        let mut caps: Vec<(LocalId, VarId)> = self.cx.locals.iter().map(|(l, v)| (*l, *v)).collect();
        caps.sort_unstable();
        let saved = std::mem::replace(&mut self.cx, Cx { blocks: vec![Vec::new()], ..Default::default() });
        let mut ps = Vec::new();
        for (l, _) in &caps {
            let ld = &self.prog.tables.locals[*l as usize];
            let v = self.new_var(&ld.name.clone(), ld.ty.clone());
            self.cx.locals.insert(*l, v);
            ps.push(v);
        }
        let n_caps = ps.len();
        if handle {
            let h = self.new_var("h", Ty::Unit);
            self.cx.ui_parent = Some(h);
            ps.push(h);
        }
        let more = params(self);
        ps.extend(more);
        let r = body(self);
        self.emit(Stmt::Return(r));
        let cx = std::mem::replace(&mut self.cx, saved);
        let idx = self.fns.len() as FnIdx;
        self.fns.push(Some(AFn {
            name: format!("ui{idx}"),
            display: "view code".into(),
            params: ps,
            n_caps,
            vars: cx.vars,
            body: cx.blocks.into_iter().next().unwrap(),
            is_async: false,
            sync,
            has_outs: false,
            owned: Vec::new(),
        }));
        let cap_ops = caps.iter().map(|(_, v)| Operand::Var(*v)).collect();
        self.set_tmp(Ty::Unit, Rv::Closure(idx, cap_ops))
    }

    /// `() -> value of e`, for a view argument or a derived `let`.
    fn thunk(&mut self, e: &'a Expr) -> Operand {
        self.lift_sync = true;
        self.lift(
            false,
            |_| vec![],
            |s| {
                let t = s.ty(e);
                let v = s.expr(e);
                s.esc(v, &t)
            },
        )
    }

    /// A view's body: its functions' boxes first (they may be used before they are
    /// declared), then its `state`, `let` and `fn` in order, then what it draws.
    fn view_body(&mut self, b: &'a ast::Block, view: &str) {
        for s in &b.stmts {
            if let StmtKind::Fn(fd) = &s.kind {
                let Some(l) = self.prog.tables.bindings.get(&fd.sig.name.span).copied() else { continue };
                let v = self.new_var(&fd.sig.name.name, Ty::Unit);
                self.emit(Stmt::Set(v, Rv::CallExt { name: "ui_box".into(), args: vec![], tds: vec![], awaits: false, async_variant: false }));
                self.cx.locals.insert(l, v);
                self.box_locals.insert(l);
            }
        }
        let is_decl = |s: &ast::Stmt| matches!(s.kind, StmtKind::State { .. } | StmtKind::Let { .. } | StmtKind::Var { .. } | StmtKind::Fn(_));
        for s in b.stmts.iter().filter(|s| is_decl(s)) {
            match &s.kind {
                StmtKind::State { name, value, .. } => {
                    let Some(l) = self.prog.tables.bindings.get(&name.span).copied() else { continue };
                    let t = self.ty(value);
                    let v = self.expr(value);
                    let v = self.esc(v, &t);
                    // The key and type let the dev server keep the value across a hot reload.
                    let st = self.prog.tables.locals[l as usize].ty.clone();
                    let td = self.td(&st);
                    let h = self.cx.ui_parent.map_or(Operand::Unit, Operand::Var);
                    let key = Operand::Str(format!("{view}.{}", name.name));
                    let c = self.set_tmp(Ty::Unit, Rv::CallExt { name: "ui_state".into(), args: vec![h, v, key], tds: vec![td], awaits: false, async_variant: false });
                    let var = self.new_var(&name.name, Ty::Unit);
                    self.emit(Stmt::Set(var, Rv::Use(c)));
                    self.cx.locals.insert(l, var);
                    self.cell_locals.insert(l);
                }
                StmtKind::Fn(fd) => {
                    let Some(l) = self.prog.tables.bindings.get(&fd.sig.name.span).copied() else { continue };
                    let bx = self.local(l);
                    let f = self.lift(
                        false,
                        |s| fd.sig.params.iter().map(|p| s.bind_local(p.name.span, &p.name.name)).collect(),
                        |s| s.block(&fd.body),
                    );
                    self.ui_ext("ui_box_set", vec![Operand::Var(bx), f]);
                }
                _ => self.stmt(s),
            }
        }
        let is_task = |s: &ast::Stmt| matches!(s.kind, StmtKind::Task { .. });
        for s in b.stmts.iter().filter(|s| !is_decl(s) && !is_task(s)) {
            self.stmt(s);
        }
        // Tasks start once the view is drawn.
        for s in b.stmts.iter() {
            if let StmtKind::Task { deps, body } = &s.kind {
                self.ui_task(deps, body);
            }
        }
    }

    /// `task(deps) { ... }`: `ui_task` runs the body now and again when a dependency changes;
    /// writes from a run that a newer run (or the view going away) replaced are dropped.
    fn ui_task(&mut self, deps: &'a [Expr], body: &'a ast::Block) {
        let Some(h) = self.cx.ui_parent else { return };
        self.lift_sync = true;
        let dep_list = self.lift(
            false,
            |_| vec![],
            |s| {
                let ops = s.exprs_esc(deps);
                s.set_tmp(Ty::Unit, Rv::List(ops))
            },
        );
        let run = self.lift(
            false,
            |s| {
                let r = s.new_var("run", Ty::Unit);
                s.cx.task_run = Some(r);
                vec![r]
            },
            |s| {
                s.block(body);
                Operand::Unit
            },
        );
        self.ui_ext("ui_task", vec![Operand::Var(h), dep_list, run]);
    }

    /// `let x = e` in drawing code: a derived value, worked out again when what it read changes.
    fn ui_let(&mut self, id: &'a ast::Ident, value: &'a Expr) {
        let Some(l) = self.prog.tables.bindings.get(&id.span).copied() else { return };
        let f = self.thunk(value);
        let c = self.ext_call(Ty::Unit, "ui_computed", vec![f]);
        let v = self.new_var(&id.name, Ty::Unit);
        self.emit(Stmt::Set(v, Rv::Use(c)));
        self.cx.locals.insert(l, v);
        self.cell_locals.insert(l);
    }

    /// `for x in xs key k { ... }` in drawing code: a keyed list (`ui_each`).
    fn ui_each(&mut self, pat: &'a LetPat, iter: &'a Expr, key: &'a Expr, body: &'a ast::Block) {
        let Some(h) = self.cx.ui_parent else { return };
        let it_ty = self.ty(iter);
        let elem_ty = match &it_ty {
            Ty::List(t) | Ty::Set(t) => (**t).clone(),
            Ty::Map(k, v) => Ty::Tuple(vec![(**k).clone(), (**v).clone()]),
            _ => Ty::Unit,
        };
        self.lift_sync = true;
        let list = self.lift(
            false,
            |_| vec![],
            |s| {
                let v = s.expr(iter);
                match &it_ty {
                    Ty::Set(_) => s.ext_call(Ty::Unit, "Set_to_list", vec![v]),
                    Ty::Map(..) => s.ext_call(Ty::Unit, "Map_entries", vec![v]),
                    _ => v,
                }
            },
        );
        let et = elem_ty.clone();
        self.lift_sync = true;
        let key_fn = self.lift(
            false,
            |s| {
                let x = s.new_var("item", et.clone());
                s.bind_letpat(pat, Operand::Var(x), &et);
                vec![x]
            },
            |s| s.expr(key),
        );
        let render = self.lift(
            true,
            |s| {
                let x = s.new_var("item", elem_ty.clone());
                s.bind_letpat(pat, Operand::Var(x), &elem_ty);
                vec![x]
            },
            |s| {
                s.block(body);
                Operand::Unit
            },
        );
        self.ui_ext("ui_each", vec![Operand::Var(h), list, key_fn, render]);
    }

    /// An `if`/`match` that draws: redrawn when what it read changes (`ui_region`).
    fn ui_region(&mut self, h: VarId, e: &'a Expr) -> Operand {
        let id = e.id;
        let render = self.lift(
            true,
            |_| vec![],
            |s| {
                s.cx.region_skip = Some(id);
                s.expr(e);
                Operand::Unit
            },
        );
        self.ui_ext("ui_region", vec![Operand::Var(h), render]);
        Operand::Unit
    }

    /// A view drawn by a view: the handle, then per parameter a binding (`bind x`), a
    /// drawing closure (a trailing `{ ... }`), the value (functions and bindings) or a thunk.
    fn view_call(&mut self, f: FnId, targs: &[Ty], ci: &aiol_sema::CallInfo, arg_exprs: &[&'a Expr]) -> Operand {
        let Some(h) = self.cx.ui_parent else { return Operand::Unit };
        let prog = self.prog;
        let def = &prog.fns[f as usize];
        let mut ops = vec![Operand::Var(h)];
        for (pi, slot) in ci.args.iter().enumerate() {
            let pt = def.sig.params.get(pi).map(|p| p.ty.clone()).unwrap_or(Ty::Unit);
            let prop = self.is_prop(&pt);
            let op = match slot {
                ArgSlot::Given(ai) => {
                    let ae = arg_exprs[*ai];
                    if prog.tables.bind_args.contains(&ae.id) {
                        self.binding_of(ae)
                    } else if let (ExprKind::Block(b), true) = (&ae.kind, prog.tables.content_blocks.contains(&ae.id)) {
                        self.lift(
                            true,
                            |_| vec![],
                            |s| {
                                s.block(b);
                                Operand::Unit
                            },
                        )
                    } else if prop {
                        self.thunk(ae)
                    } else {
                        let t = self.ty(ae);
                        let v = self.expr(ae);
                        self.esc(v, &t)
                    }
                }
                ArgSlot::Default(di) => match def.default_exprs.get(*di).copied().flatten().and_then(|id| prog.find_expr(id)) {
                    Some(d) if prop => self.thunk(d),
                    Some(d) => self.expr(d),
                    None => Operand::Unit,
                },
            };
            ops.push(op);
        }
        if def.abi.is_some() {
            let tds = if def.reflect { targs.iter().map(|t| self.td(t)).collect() } else { Vec::new() };
            self.emit(Stmt::Eval(Rv::CallExt { name: mangle(&def.qual), args: ops, tds, awaits: false, async_variant: false }));
        } else {
            let idx = self.fn_index(f);
            self.emit(Stmt::Eval(Rv::Call(idx, ops)));
        }
        Operand::Unit
    }

    /// `bind x`: `Binding { get, set }` over state `x`'s cell.
    fn binding_of(&mut self, e: &'a Expr) -> Operand {
        let (Some(Res::Local(l)), Some(b)) = (self.prog.tables.res.get(&e.id).cloned(), self.prog.known.binding) else { return Operand::Unit };
        let c = Operand::Var(self.local(l));
        let g = self.ext_call(Ty::Unit, "ui_getter", vec![c.clone()]);
        let st = self.ext_call(Ty::Unit, "ui_setter", vec![c]);
        self.set_tmp(Ty::Unit, Rv::Record(b, vec![g, st]))
    }

    // ------------------------------------------------------------ lambdas

    fn lambda(&mut self, e: &'a Expr, params: &'a [ast::LParam], body: &'a Expr) -> Operand {
        let ty = self.ty(e);
        let caps = self.prog.tables.captures.get(&e.id).cloned().unwrap_or_default();
        let mut cap_ops = Vec::new();
        for l in &caps {
            let v = self.local(*l);
            let lt = self.prog.tables.locals[*l as usize].ty.clone();
            cap_ops.push(self.esc(Operand::Var(v), &lt));
        }
        let outer_self = self.cx.self_var;
        if let Some(sv) = outer_self {
            cap_ops.push(Operand::Var(sv));
        }
        let saved = std::mem::replace(&mut self.cx, Cx { blocks: vec![Vec::new()], ..Default::default() });
        let mut ps = Vec::new();
        for l in &caps {
            let ld = &self.prog.tables.locals[*l as usize];
            let v = self.new_var(&ld.name.clone(), ld.ty.clone());
            self.cx.locals.insert(*l, v);
            ps.push(v);
        }
        if outer_self.is_some() {
            let v = self.new_var("self", Ty::Unit);
            self.cx.self_var = Some(v);
            ps.push(v);
        }
        let n_caps = ps.len();
        let ptys = match &ty {
            Ty::Fn(p, _) => p.clone(),
            _ => vec![],
        };
        let mut parts = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let pty = ptys.get(i).cloned().unwrap_or(Ty::Unit);
            let v = match &p.name {
                Some(n) => self.bind_local(n.span, &n.name),
                None => self.new_var("_", pty.clone()),
            };
            if let Some(pat) = &p.pat {
                parts.push((pat, v, pty));
            }
            ps.push(v);
        }
        // `|(k, v)| ...`: take the tuple apart first.
        for (pat, v, pty) in parts {
            self.bind_letpat(pat, Operand::Var(v), &pty);
        }
        let r = self.expr(body);
        self.emit(Stmt::Return(r));
        let cx = std::mem::replace(&mut self.cx, saved);
        let idx = self.fns.len() as FnIdx;
        self.fns.push(Some(AFn {
            name: format!("lam{idx}"),
            display: "closure".into(),
            params: ps,
            n_caps,
            vars: cx.vars,
            body: cx.blocks.into_iter().next().unwrap(),
            is_async: self.prog.tables.lambda_suspends.get(&e.id).copied().unwrap_or(false),
            sync: false,
            has_outs: false,
            owned: Vec::new(),
        }));
        self.set_tmp(ty, Rv::Closure(idx, cap_ops))
    }

    // ------------------------------------------------------------ patterns

    fn is_pattern(&mut self, v: Operand, p: &'a Pattern) -> Operand {
        let r = self.tmp(Ty::Bool);
        self.emit(Stmt::Set(r, Rv::Use(Operand::Bool(false))));
        self.pat_then(v, p, &mut |s: &mut Self| s.emit(Stmt::Set(r, Rv::Use(Operand::Bool(true)))));
        Operand::Var(r)
    }

    /// Emit tests for `p` against `val`; run `k` where the pattern matched
    /// (after its bindings are set).
    fn pat_then(&mut self, val: Operand, p: &'a Pattern, k: &mut dyn FnMut(&mut Self)) {
        if self.prog.tables.pat_unwrap.contains(&p.span) {
            let n = self.set_tmp(Ty::Bool, Rv::IsNone(val.clone()));
            let body = self.sub(|s| s.pat_inner(val, p, k));
            self.emit(Stmt::If(n, vec![], body));
            return;
        }
        self.pat_inner(val, p, k)
    }

    fn lit_test(&mut self, val: Operand, lit: Operand, td_ty: Ty, k: &mut dyn FnMut(&mut Self)) {
        let td = self.td(&td_ty);
        let c = self.set_tmp(Ty::Bool, Rv::Cmp(CmpOp::Eq, val, lit, td));
        let body = self.sub(|s| k(s));
        self.emit(Stmt::If(c, body, vec![]));
    }

    fn pat_inner(&mut self, val: Operand, p: &'a Pattern, k: &mut dyn FnMut(&mut Self)) {
        match &p.kind {
            PatKind::Wild => k(self),
            PatKind::Bind(id) => {
                let v = self.bind_local(id.span, &id.name);
                self.emit(Stmt::Set(v, Rv::Use(val)));
                k(self)
            }
            PatKind::NoneLit => {
                let c = self.set_tmp(Ty::Bool, Rv::IsNone(val));
                let body = self.sub(|s| k(s));
                self.emit(Stmt::If(c, body, vec![]));
            }
            PatKind::Int(n) => {
                let float = matches!(self.prog.tables.pat_ty.get(&p.span), Some(Ty::Float));
                if float {
                    self.lit_test(val, Operand::Float(*n as f64), Ty::Float, k)
                } else {
                    self.lit_test(val, Operand::Int(*n), Ty::Int, k)
                }
            }
            PatKind::Float(f, _) => self.lit_test(val, Operand::Float(*f), Ty::Float, k),
            PatKind::Str(s) => self.lit_test(val, Operand::Str(s.clone()), Ty::Str, k),
            PatKind::Bool(b) => {
                let c = if *b { val } else { self.not(val) };
                let body = self.sub(|s| k(s));
                self.emit(Stmt::If(c, body, vec![]));
            }
            PatKind::Tuple(ps) => {
                let mut items = Vec::new();
                for (i, sp) in ps.iter().enumerate() {
                    let x = self.set_tmp(Ty::Unit, Rv::TupleGet(val.clone(), i as u32));
                    items.push((x, sp));
                }
                self.pat_seq(&items, k);
            }
            PatKind::Or(alts) => {
                let ok = self.tmp(Ty::Bool);
                self.emit(Stmt::Set(ok, Rv::Use(Operand::Bool(false))));
                for (i, alt) in alts.iter().enumerate() {
                    let body = self.sub(|s| {
                        s.pat_then(val.clone(), alt, &mut |t: &mut Self| t.emit(Stmt::Set(ok, Rv::Use(Operand::Bool(true)))));
                    });
                    if i == 0 {
                        for st in body {
                            self.emit(st);
                        }
                    } else {
                        let n = self.not(Operand::Var(ok));
                        self.emit(Stmt::If(n, body, vec![]));
                    }
                }
                let body = self.sub(|s| k(s));
                self.emit(Stmt::If(Operand::Var(ok), body, vec![]));
            }
            PatKind::Variant { args, .. } => match self.prog.tables.pats.get(&p.span).cloned() {
                Some(PatRes::SomeInner) => match args.as_ref().and_then(|a| a.first()) {
                    Some(a) => self.pat_then(val, &a.pat, k),
                    None => k(self),
                },
                Some(PatRes::Ok) | Some(PatRes::Err) => {
                    let is_ok = matches!(self.prog.tables.pats.get(&p.span), Some(PatRes::Ok));
                    let c = self.set_tmp(Ty::Bool, Rv::IsOk(val.clone()));
                    let c = if is_ok { c } else { self.not(c) };
                    let body = self.sub(|s| match args.as_ref().and_then(|a| a.first()) {
                        Some(a) => {
                            let x = s.set_tmp(Ty::Unit, Rv::ResultVal(val));
                            s.pat_then(x, &a.pat, k);
                        }
                        None => k(s),
                    });
                    self.emit(Stmt::If(c, body, vec![]));
                }
                Some(PatRes::Variant(adt, vi)) => {
                    let c = self.set_tmp(Ty::Bool, Rv::IsVariant(val.clone(), adt, vi));
                    let fields = self.prog.adts[adt as usize].variants()[vi as usize].fields.clone();
                    let body = self.sub(|s| {
                        let mut items = Vec::new();
                        if let Some(args) = args {
                            for (i, a) in args.iter().enumerate() {
                                let fi = match &a.name {
                                    Some(n) => fields.iter().position(|(f, _)| f.as_deref() == Some(n.name.as_str())).unwrap_or(i),
                                    None => i,
                                };
                                let x = s.set_tmp(Ty::Unit, Rv::VariantField(val.clone(), adt, vi, fi as u32));
                                items.push((x, &a.pat));
                            }
                        }
                        s.pat_seq(&items, k);
                    });
                    self.emit(Stmt::If(c, body, vec![]));
                }
                _ => k(self),
            },
        }
    }

    fn pat_seq(&mut self, items: &[(Operand, &'a Pattern)], k: &mut dyn FnMut(&mut Self)) {
        match items.split_first() {
            None => k(self),
            Some(((v, p), rest)) => {
                self.pat_then(v.clone(), p, &mut |s: &mut Self| s.pat_seq(rest, k));
            }
        }
    }
}

use aiol_sema::{AdtId, Ty};

fn cmp_op(op: BinOp) -> CmpOp {
    match op {
        BinOp::Eq => CmpOp::Eq,
        BinOp::Ne => CmpOp::Ne,
        BinOp::Lt => CmpOp::Lt,
        BinOp::Le => CmpOp::Le,
        BinOp::Gt => CmpOp::Gt,
        _ => CmpOp::Ge,
    }
}

fn bin_kind(op: BinOp, t: &Ty) -> BinK {
    match (t, op) {
        (Ty::Float, BinOp::Add) => BinK::FltAdd,
        (Ty::Float, BinOp::Sub) => BinK::FltSub,
        (Ty::Float, BinOp::Mul) => BinK::FltMul,
        (Ty::Float, BinOp::Div) => BinK::FltDiv,
        (Ty::Float, _) => BinK::FltRem,
        (Ty::Str, _) => BinK::StrAdd,
        (Ty::Bytes, _) => BinK::BytesAdd,
        (Ty::List(_), _) => BinK::ListAdd,
        (_, BinOp::Add) => BinK::IntAdd,
        (_, BinOp::Sub) => BinK::IntSub,
        (_, BinOp::Mul) => BinK::IntMul,
        (_, BinOp::Div) => BinK::IntDiv,
        _ => BinK::IntRem,
    }
}
