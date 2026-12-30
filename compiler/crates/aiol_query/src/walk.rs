//! A small AST visitor: calls back for every expression, type expression and
//! pattern inside an item, outermost first.

use aiol_syntax::ast::*;

pub trait Visitor {
    fn expr(&mut self, _e: &Expr) {}
    fn ty(&mut self, _t: &TypeExpr) {}
    fn pat(&mut self, _p: &Pattern) {}
    /// A binding introduced by `let`, `var`, `for`, parameters or lambdas.
    fn binding(&mut self, _id: &Ident) {}
}

pub fn item(v: &mut dyn Visitor, it: &Item) {
    match &it.kind {
        ItemKind::Fn(f) => fn_decl(v, f),
        ItemKind::Extern(e) => sig(v, &e.sig),
        ItemKind::Type(t) => {
            match &t.body {
                TypeBody::Record(fields, _) => {
                    for f in fields {
                        ty(v, &f.ty);
                        if let Some(d) = &f.default {
                            expr(v, d);
                        }
                    }
                }
                TypeBody::Alias(t) => ty(v, t),
            }
            if let Some(w) = &t.where_clause {
                expr(v, w);
            }
        }
        ItemKind::Enum(e) => {
            for var in &e.variants {
                for f in var.fields.iter().flatten() {
                    ty(v, &f.ty);
                }
            }
        }
        ItemKind::Interface(i) => {
            for (s, b) in &i.methods {
                sig(v, s);
                if let Some(b) = b {
                    block(v, b);
                }
            }
        }
        ItemKind::Impl(im) => {
            ty(v, &im.target);
            for x in &im.items {
                item(v, x);
            }
        }
        ItemKind::Const(c) => {
            ty(v, &c.ty);
            expr(v, &c.value);
        }
        ItemKind::View(vd) => {
            params(v, &vd.sig.params);
            block(v, &vd.body);
        }
        ItemKind::Actor(a) => {
            for (_, t, e) in &a.fields {
                ty(v, t);
                expr(v, e);
            }
            for m in &a.methods {
                item(v, m);
            }
        }
        ItemKind::Test(t) => {
            params(v, &t.params);
            block(v, &t.body);
        }
        ItemKind::Use(_) => {}
    }
}

pub fn fn_decl(v: &mut dyn Visitor, f: &FnDecl) {
    sig(v, &f.sig);
    block(v, &f.body);
}

pub fn sig(v: &mut dyn Visitor, s: &FnSig) {
    params(v, &s.params);
    if let Some(r) = &s.ret {
        ty(v, r);
    }
    for e in s.requires.iter().chain(&s.ensures) {
        expr(v, e);
    }
}

fn params(v: &mut dyn Visitor, ps: &[Param]) {
    for p in ps {
        if !p.is_self {
            v.binding(&p.name);
        }
        if let Some(t) = &p.ty {
            ty(v, t);
        }
        if let Some(d) = &p.default {
            expr(v, d);
        }
    }
}

pub fn ty(v: &mut dyn Visitor, t: &TypeExpr) {
    v.ty(t);
    match &t.kind {
        TypeExprKind::Path { args, .. } => args.iter().for_each(|a| ty(v, a)),
        TypeExprKind::Optional(i) => ty(v, i),
        TypeExprKind::Tuple(ts) | TypeExprKind::Union(ts) => ts.iter().for_each(|a| ty(v, a)),
        TypeExprKind::Fn { params, ret } => {
            params.iter().for_each(|a| ty(v, a));
            if let Some(r) = ret {
                ty(v, r);
            }
        }
        TypeExprKind::Any(_) | TypeExprKind::Error => {}
    }
}

pub fn block(v: &mut dyn Visitor, b: &Block) {
    for s in &b.stmts {
        stmt(v, s);
    }
}

fn let_pat(v: &mut dyn Visitor, p: &LetPat) {
    for n in p.names() {
        v.binding(n);
    }
}

fn stmt(v: &mut dyn Visitor, s: &Stmt) {
    match &s.kind {
        StmtKind::Let { pat, ty: t, value, else_block, .. } => {
            let_pat(v, pat);
            if let Some(t) = t {
                ty(v, t);
            }
            expr(v, value);
            if let Some(b) = else_block {
                block(v, b);
            }
        }
        StmtKind::Var { name, ty: t, value, else_block } => {
            v.binding(name);
            if let Some(t) = t {
                ty(v, t);
            }
            expr(v, value);
            if let Some(b) = else_block {
                block(v, b);
            }
        }
        StmtKind::State { name, ty: t, value } => {
            v.binding(name);
            if let Some(t) = t {
                ty(v, t);
            }
            expr(v, value);
        }
        StmtKind::Expr(e) | StmtKind::Expect(e) => expr(v, e),
        StmtKind::Return(e) => {
            if let Some(e) = e {
                expr(v, e);
            }
        }
        StmtKind::For { pat, iter, key, body } => {
            let_pat(v, pat);
            expr(v, iter);
            if let Some(k) = key {
                expr(v, k);
            }
            block(v, body);
        }
        StmtKind::While { cond, body } => {
            match cond {
                IfCond::Expr(c) => expr(v, c),
                IfCond::Let { pat: p, value } => {
                    pat(v, p);
                    expr(v, value);
                }
            }
            block(v, body);
        }
        StmtKind::Loop(b) => block(v, b),
        StmtKind::With { provider, body, .. } => {
            expr(v, provider);
            block(v, body);
        }
        StmtKind::Fn(f) => fn_decl(v, f),
        StmtKind::Task { deps, body } => {
            deps.iter().for_each(|d| expr(v, d));
            block(v, body);
        }
        StmtKind::Break | StmtKind::Continue | StmtKind::Error => {}
    }
}

fn segs(v: &mut dyn Visitor, ss: &[StrSeg]) {
    for s in ss {
        if let StrSeg::Expr(e) = s {
            expr(v, e);
        }
    }
}

pub fn pat(v: &mut dyn Visitor, p: &Pattern) {
    v.pat(p);
    match &p.kind {
        PatKind::Bind(id) => v.binding(id),
        PatKind::Variant { args: Some(args), .. } => args.iter().for_each(|a| pat(v, &a.pat)),
        PatKind::Tuple(ps) | PatKind::Or(ps) => ps.iter().for_each(|x| pat(v, x)),
        _ => {}
    }
}

pub fn expr(v: &mut dyn Visitor, e: &Expr) {
    v.expr(e);
    match &e.kind {
        ExprKind::Str(ss) => segs(v, ss),
        ExprKind::Tagged { parts, .. } => segs(v, parts),
        ExprKind::Field { base, .. } => expr(v, base),
        ExprKind::Call { callee, args, trailing, .. } => {
            expr(v, callee);
            args.iter().for_each(|a| expr(v, &a.value));
            if let Some(t) = trailing {
                expr(v, t);
            }
        }
        ExprKind::Index { base, index } => {
            expr(v, base);
            expr(v, index);
        }
        ExprKind::Try(x) | ExprKind::Paren(x) | ExprKind::Spawn(x) => expr(v, x),
        ExprKind::Unary { expr: x, .. } => expr(v, x),
        ExprKind::Binary { lhs, rhs, .. } => {
            expr(v, lhs);
            expr(v, rhs);
        }
        ExprKind::Is { expr: x, pat: p } => {
            expr(v, x);
            pat(v, p);
        }
        ExprKind::Range { lo, hi, .. } => {
            expr(v, lo);
            expr(v, hi);
        }
        ExprKind::Tuple(xs) | ExprKind::List(xs, _) => xs.iter().for_each(|x| expr(v, x)),
        ExprKind::Map(kvs, _) => kvs.iter().for_each(|(k, x)| {
            expr(v, k);
            expr(v, x);
        }),
        ExprKind::Record { fields, .. } => {
            for f in fields {
                match f {
                    FieldInit::Field { value, .. } => expr(v, value),
                    FieldInit::Spread(x) => expr(v, x),
                    FieldInit::Punned(_) => {}
                }
            }
        }
        ExprKind::If { cond, then_block, else_expr } => {
            match cond {
                IfCond::Expr(c) => expr(v, c),
                IfCond::Let { pat: p, value } => {
                    pat(v, p);
                    expr(v, value);
                }
            }
            block(v, then_block);
            if let Some(x) = else_expr {
                expr(v, x);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            expr(v, scrutinee);
            for a in arms {
                pat(v, &a.pat);
                if let Some(g) = &a.guard {
                    expr(v, g);
                }
                expr(v, &a.body);
            }
        }
        ExprKind::Lambda { params, ret, body, .. } => {
            for p in params {
                if let Some(n) = &p.name {
                    v.binding(n);
                }
                if let Some(pat) = &p.pat {
                    let_pat(v, pat);
                }
                if let Some(t) = &p.ty {
                    ty(v, t);
                }
            }
            if let Some(r) = ret {
                ty(v, r);
            }
            expr(v, body);
        }
        ExprKind::Block(b) | ExprKind::Scope(b) => block(v, b),
        ExprKind::Assign { target, value, .. } => {
            expr(v, target);
            expr(v, value);
        }
        _ => {}
    }
}
