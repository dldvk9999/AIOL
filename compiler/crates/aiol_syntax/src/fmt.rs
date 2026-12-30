//! The official formatter. No options: one canonical layout.
//!
//! Like gofmt, it works on the AST plus the comment list and preserves the
//! author's choice of single-line vs multi-line for literals, calls and
//! short blocks, plus (at most one) blank line between statements and items.

use crate::ast::*;
use crate::token::Comment;

pub fn format_file(src: &str, file: &File) -> String {
    let mut f = Fmt { src, out: String::new(), indent: 0, comments: &file.comments, next_comment: 0 };
    let mut prev_end: Option<u32> = None;
    for item in &file.items {
        let first = f.first_comment_start(item.span.start).unwrap_or(item.span.start);
        if let Some(pe) = prev_end {
            if f.blank_between(pe, first) || needs_blank(item) {
                f.out.push('\n');
            }
        }
        f.leading_comments(item.span.start);
        f.item(item);
        f.trailing_comment(item.span.end);
        f.out.push('\n');
        prev_end = Some(item.span.end);
    }
    f.leading_comments(u32::MAX);
    let mut out = f.out;
    while out.ends_with("\n\n") {
        out.pop();
    }
    if out.is_empty() {
        return out;
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn needs_blank(item: &Item) -> bool {
    // Keep a blank line before items that have bodies only when the author wrote one;
    // nothing is forced.
    let _ = item;
    false
}

struct Fmt<'a> {
    src: &'a str,
    out: String,
    indent: usize,
    comments: &'a [Comment],
    next_comment: usize,
}

impl<'a> Fmt<'a> {
    fn w(&mut self, s: &str) {
        self.out.push_str(s);
    }
    fn nl(&mut self) {
        self.out.push('\n');
    }
    fn pad(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("  ");
        }
    }
    fn slice(&self, span: aiol_diag::Span) -> &'a str {
        &self.src[span.start as usize..span.end as usize]
    }
    fn has_newline(&self, a: u32, b: u32) -> bool {
        if a >= b {
            return false;
        }
        self.src[a as usize..(b as usize).min(self.src.len())].contains('\n')
    }
    fn blank_between(&self, a: u32, b: u32) -> bool {
        if a >= b {
            return false;
        }
        let text = &self.src[a as usize..(b as usize).min(self.src.len())];
        let segs: Vec<&str> = text.split('\n').collect();
        segs.len() > 2 && segs[1..segs.len() - 1].iter().any(|l| l.trim().is_empty())
    }
    fn first_comment_start(&self, before: u32) -> Option<u32> {
        self.comments.get(self.next_comment).filter(|c| c.span.start < before).map(|c| c.span.start)
    }

    /// True if a comment not yet emitted lies inside `span`.
    fn has_comments(&self, span: aiol_diag::Span) -> bool {
        self.comments[self.next_comment..].iter().any(|c| c.span.start >= span.start && c.span.start < span.end)
    }

    /// Emit comments that start before `pos`, each on its own line.
    fn leading_comments(&mut self, pos: u32) {
        while let Some(c) = self.comments.get(self.next_comment) {
            if c.span.start >= pos {
                break;
            }
            // Blank line before a comment block if the author had one.
            if self.out.ends_with('\n') && !self.out.ends_with("{\n") && !self.out.is_empty() {
                let prev_text_end = self.prev_nonspace_end(c.span.start);
                if self.blank_between(prev_text_end, c.span.start) && !self.out.ends_with("\n\n") {
                    self.out.push('\n');
                }
            }
            if !self.out.ends_with('\n') && !self.out.is_empty() {
                self.nl();
            }
            self.pad();
            let text = c.text.clone();
            self.w(&text);
            self.nl();
            self.next_comment += 1;
            // Preserve a blank line between a comment and the next code.
            if pos != u32::MAX {
                let next_start = self.comments.get(self.next_comment).map(|n| n.span.start).filter(|s| *s < pos).unwrap_or(pos);
                if self.blank_between(c.span.end, next_start) {
                    self.nl();
                }
            }
        }
    }

    fn prev_nonspace_end(&self, pos: u32) -> u32 {
        let bytes = self.src.as_bytes();
        let mut i = pos as usize;
        while i > 0 && (bytes[i - 1] as char).is_whitespace() {
            i -= 1;
        }
        i as u32
    }

    /// Emit a comment that sits on the same line right after `end`.
    fn trailing_comment(&mut self, end: u32) {
        if let Some(c) = self.comments.get(self.next_comment) {
            if c.span.start >= end && !self.has_newline(end, c.span.start) {
                let text = c.text.clone();
                self.w(" ");
                self.w(&text);
                self.next_comment += 1;
            }
        }
    }

    // ------------------------------------------------------------ items

    fn item(&mut self, item: &Item) {
        for a in &item.attrs {
            self.w("@");
            self.w(&a.name.name);
            if !a.args.is_empty() {
                self.w("(");
                let args: Vec<String> = a.args.iter().map(|x| x.name.clone()).collect();
                self.w(&args.join(", "));
                self.w(")");
            }
            self.nl();
            self.pad();
        }
        if item.is_pub {
            self.w("pub ");
        }
        match &item.kind {
            ItemKind::Use(u) => {
                self.w("use ");
                let p: Vec<&str> = u.path.iter().map(|i| i.name.as_str()).collect();
                self.w(&p.join("."));
                if let Some(items) = &u.items {
                    let mut names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
                    names.sort();
                    self.w(".{");
                    self.w(&names.join(", "));
                    self.w("}");
                }
            }
            ItemKind::Fn(f) => self.fn_decl(f),
            ItemKind::Type(t) => {
                self.w("type ");
                self.w(&t.name.name);
                self.generics(&t.generics);
                self.w(" = ");
                match &t.body {
                    TypeBody::Record(fields, multiline) => {
                        if *multiline {
                            self.w("{");
                            self.nl();
                            self.indent += 1;
                            for fd in fields {
                                self.leading_comments(fd.span.start);
                                self.pad();
                                self.field_decl(fd);
                                self.trailing_comment(fd.span.end);
                                self.nl();
                            }
                            self.leading_comments(item.span.end);
                            self.indent -= 1;
                            self.pad();
                            self.w("}");
                        } else {
                            self.w("{ ");
                            for (i, fd) in fields.iter().enumerate() {
                                if i > 0 {
                                    self.w(", ");
                                }
                                self.field_decl(fd);
                            }
                            self.w(if fields.is_empty() { "}" } else { " }" });
                        }
                    }
                    TypeBody::Alias(ty) => self.ty(ty),
                }
                if let Some(w) = &t.where_clause {
                    self.w(" where ");
                    self.expr(w);
                }
            }
            ItemKind::Enum(e) => {
                self.w("enum ");
                self.w(&e.name.name);
                self.generics(&e.generics);
                if e.multiline {
                    self.w(" {");
                    self.nl();
                    self.indent += 1;
                    for v in &e.variants {
                        self.leading_comments(v.span.start);
                        self.pad();
                        self.variant(v);
                        self.trailing_comment(v.span.end);
                        self.nl();
                    }
                    self.leading_comments(item.span.end);
                    self.indent -= 1;
                    self.pad();
                    self.w("}");
                } else {
                    self.w(" { ");
                    for (i, v) in e.variants.iter().enumerate() {
                        if i > 0 {
                            self.w(", ");
                        }
                        self.variant(v);
                    }
                    self.w(" }");
                }
            }
            ItemKind::Interface(i) => {
                self.w("interface ");
                self.w(&i.name.name);
                self.generics(&i.generics);
                self.w(" {");
                self.nl();
                self.indent += 1;
                for (sig, body) in &i.methods {
                    self.leading_comments(sig.span.start);
                    self.pad();
                    self.fn_sig(sig);
                    if let Some(b) = body {
                        self.w(" ");
                        self.block(b);
                    }
                    self.nl();
                }
                self.leading_comments(item.span.end);
                self.indent -= 1;
                self.pad();
                self.w("}");
            }
            ItemKind::Impl(im) => {
                self.w("impl");
                self.generics(&im.generics);
                self.w(" ");
                if let Some(iface) = &im.interface {
                    let p: Vec<&str> = iface.iter().map(|i| i.name.as_str()).collect();
                    self.w(&p.join("."));
                    self.w(" for ");
                }
                self.ty(&im.target);
                self.w(" {");
                self.nl();
                self.indent += 1;
                let mut prev: Option<u32> = None;
                for it in &im.items {
                    if let Some(pe) = prev {
                        let first = self.first_comment_start(it.span.start).unwrap_or(it.span.start);
                        if self.blank_between(pe, first) {
                            self.nl();
                        }
                    }
                    self.leading_comments(it.span.start);
                    self.pad();
                    self.item(it);
                    self.trailing_comment(it.span.end);
                    self.nl();
                    prev = Some(it.span.end);
                }
                self.leading_comments(item.span.end);
                self.indent -= 1;
                self.pad();
                self.w("}");
            }
            ItemKind::Const(c) => {
                self.w("const ");
                self.w(&c.name.name);
                self.w(": ");
                self.ty(&c.ty);
                self.w(" = ");
                self.expr(&c.value);
            }
            ItemKind::View(v) => {
                self.w("view ");
                self.w(&v.sig.name.name);
                self.params(&v.sig.params);
                self.effects(&v.sig.effects);
                self.w(" ");
                self.block_force(&v.body, true);
            }
            ItemKind::Actor(a) => {
                self.w("actor ");
                self.w(&a.name.name);
                self.w(" {");
                self.nl();
                self.indent += 1;
                for (n, t, v) in &a.fields {
                    self.pad();
                    self.w("var ");
                    self.w(&n.name);
                    self.w(": ");
                    self.ty(t);
                    self.w(" = ");
                    self.expr(v);
                    self.nl();
                }
                for m in &a.methods {
                    self.leading_comments(m.span.start);
                    self.pad();
                    self.item(m);
                    self.nl();
                }
                self.leading_comments(item.span.end);
                self.indent -= 1;
                self.pad();
                self.w("}");
            }
            ItemKind::Extern(e) => {
                self.w("extern \"");
                self.w(&e.abi);
                self.w("\" ");
                if e.view {
                    self.w("view ");
                    self.w(&e.sig.name.name);
                    self.generics(&e.sig.generics);
                    self.params(&e.sig.params);
                    self.effects(&e.sig.effects);
                } else {
                    self.fn_sig(&e.sig);
                }
            }
            ItemKind::Test(t) => {
                self.w("test ");
                let name = self.slice(t.name_span).to_string();
                self.w(&name);
                if !t.params.is_empty() {
                    self.w(" for ");
                    self.params(&t.params);
                }
                self.w(" ");
                self.block_force(&t.body, true);
            }
        }
    }

    fn field_decl(&mut self, fd: &FieldDecl) {
        self.w(&fd.name.name);
        self.w(": ");
        self.ty(&fd.ty);
        if let Some(d) = &fd.default {
            self.w(" = ");
            self.expr(d);
        }
    }

    fn variant(&mut self, v: &VariantDecl) {
        self.w(&v.name.name);
        if let Some(fs) = &v.fields {
            self.w("(");
            for (i, f) in fs.iter().enumerate() {
                if i > 0 {
                    self.w(", ");
                }
                if let Some(n) = &f.name {
                    self.w(&n.name);
                    self.w(": ");
                }
                self.ty(&f.ty);
            }
            self.w(")");
        }
    }

    fn generics(&mut self, gs: &[GenericParam]) {
        if gs.is_empty() {
            return;
        }
        self.w("<");
        for (i, g) in gs.iter().enumerate() {
            if i > 0 {
                self.w(", ");
            }
            self.w(&g.name.name);
            if !g.bounds.is_empty() {
                self.w(": ");
                let bs: Vec<String> = g
                    .bounds
                    .iter()
                    .map(|b| b.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join("."))
                    .collect();
                self.w(&bs.join(" + "));
            }
        }
        self.w(">");
    }

    fn params(&mut self, ps: &[Param]) {
        self.w("(");
        for (i, p) in ps.iter().enumerate() {
            if i > 0 {
                self.w(", ");
            }
            if p.is_mut {
                self.w("mut ");
            }
            self.w(&p.name.name);
            if let Some(t) = &p.ty {
                self.w(": ");
                self.ty(t);
            }
            if let Some(d) = &p.default {
                self.w(" = ");
                self.expr(d);
            }
        }
        self.w(")");
    }

    fn effects(&mut self, effs: &Option<Vec<EffectRef>>) {
        if let Some(es) = effs {
            self.w(" uses ");
            let names: Vec<&str> = es.iter().map(|e| e.name.as_str()).collect();
            self.w(&names.join(", "));
        }
    }

    fn fn_sig(&mut self, sig: &FnSig) {
        self.w("fn ");
        self.w(&sig.name.name);
        self.generics(&sig.generics);
        self.params(&sig.params);
        if let Some(r) = &sig.ret {
            self.w(" -> ");
            self.ty(r);
        }
        self.effects(&sig.effects);
        let contracts = !sig.requires.is_empty() || !sig.ensures.is_empty();
        if contracts {
            self.indent += 1;
            for r in &sig.requires {
                self.nl();
                self.pad();
                self.w("requires ");
                self.expr(r);
            }
            for e in &sig.ensures {
                self.nl();
                self.pad();
                self.w("ensures ");
                self.expr(e);
            }
            self.indent -= 1;
        }
    }

    fn fn_decl(&mut self, f: &FnDecl) {
        self.fn_sig(&f.sig);
        if !f.sig.requires.is_empty() || !f.sig.ensures.is_empty() {
            self.nl();
            self.pad();
        } else {
            self.w(" ");
        }
        self.block(&f.body);
    }

    // ------------------------------------------------------------ types

    fn ty(&mut self, t: &TypeExpr) {
        match &t.kind {
            TypeExprKind::Path { path, args } => {
                let p: Vec<&str> = path.iter().map(|i| i.name.as_str()).collect();
                self.w(&p.join("."));
                if !args.is_empty() {
                    self.w("<");
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            self.w(", ");
                        }
                        self.ty(a);
                    }
                    self.w(">");
                }
            }
            TypeExprKind::Optional(inner) => {
                self.ty(inner);
                self.w("?");
            }
            TypeExprKind::Tuple(ts) => {
                self.w("(");
                for (i, a) in ts.iter().enumerate() {
                    if i > 0 {
                        self.w(", ");
                    }
                    self.ty(a);
                }
                self.w(")");
            }
            TypeExprKind::Fn { params, ret } => {
                self.w("fn(");
                for (i, a) in params.iter().enumerate() {
                    if i > 0 {
                        self.w(", ");
                    }
                    self.ty(a);
                }
                self.w(")");
                if let Some(r) = ret {
                    self.w(" -> ");
                    self.ty(r);
                }
            }
            TypeExprKind::Union(ts) => {
                for (i, a) in ts.iter().enumerate() {
                    if i > 0 {
                        self.w(" | ");
                    }
                    self.ty(a);
                }
            }
            TypeExprKind::Any(p) => {
                self.w("any ");
                let p: Vec<&str> = p.iter().map(|i| i.name.as_str()).collect();
                self.w(&p.join("."));
            }
            TypeExprKind::Error => self.w("<error>"),
        }
    }

    // ------------------------------------------------------------ blocks & statements

    fn block_is_inline(&self, b: &Block) -> bool {
        b.stmts.len() <= 1
            && !self.has_newline(b.span.start, b.span.end)
            && !b.stmts.iter().any(|s| matches!(s.kind, StmtKind::Fn(_)))
    }

    fn block(&mut self, b: &Block) {
        let inline = self.block_is_inline(b);
        self.block_force(b, !inline);
    }

    fn block_force(&mut self, b: &Block, multiline: bool) {
        if !multiline {
            if b.stmts.is_empty() {
                self.w("{}");
                return;
            }
            self.w("{ ");
            self.stmt(&b.stmts[0]);
            self.w(" }");
            return;
        }
        self.w("{");
        self.nl();
        self.indent += 1;
        let mut prev: Option<u32> = None;
        for s in &b.stmts {
            if matches!(s.kind, StmtKind::Error) {
                continue;
            }
            if let Some(pe) = prev {
                let first = self.first_comment_start(s.span.start).unwrap_or(s.span.start);
                if self.blank_between(pe, first) {
                    self.nl();
                }
            }
            self.leading_comments(s.span.start);
            self.pad();
            self.stmt(s);
            self.trailing_comment(s.span.end);
            self.nl();
            prev = Some(s.span.end);
        }
        self.leading_comments(b.span.end);
        self.indent -= 1;
        self.pad();
        self.w("}");
    }

    fn let_pat(&mut self, p: &LetPat) {
        match p {
            LetPat::Name(i) => self.w(&i.name),
            LetPat::Wild(_) => self.w("_"),
            LetPat::Tuple(ps, _) => {
                self.w("(");
                for (i, x) in ps.iter().enumerate() {
                    if i > 0 {
                        self.w(", ");
                    }
                    self.let_pat(x);
                }
                self.w(")");
            }
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let { sugar: Some(p), value, else_block, .. } => {
                // Print `let Num(n) = v else { ... }` as written (see `StmtKind::Let`).
                self.w("let ");
                self.pattern(p);
                self.w(" = ");
                match &value.kind {
                    ExprKind::Match { scrutinee, .. } => self.expr(scrutinee),
                    _ => self.expr(value),
                }
                if let Some(b) = else_block {
                    self.w(" else ");
                    self.block(b);
                }
            }
            StmtKind::Let { pat, ty, value, else_block, .. } => {
                self.w("let ");
                self.let_pat(pat);
                if let Some(t) = ty {
                    self.w(": ");
                    self.ty(t);
                }
                self.w(" = ");
                self.expr(value);
                if let Some(b) = else_block {
                    self.w(" else ");
                    self.block(b);
                }
            }
            StmtKind::Var { name, ty, value, else_block } => {
                self.w("var ");
                self.w(&name.name);
                if let Some(t) = ty {
                    self.w(": ");
                    self.ty(t);
                }
                self.w(" = ");
                self.expr(value);
                if let Some(b) = else_block {
                    self.w(" else ");
                    self.block(b);
                }
            }
            StmtKind::Expr(e) => self.expr(e),
            StmtKind::Return(v) => {
                self.w("return");
                if let Some(e) = v {
                    self.w(" ");
                    self.expr(e);
                }
            }
            StmtKind::Break => self.w("break"),
            StmtKind::Continue => self.w("continue"),
            StmtKind::For { pat, iter, key, body } => {
                self.w("for ");
                self.let_pat(pat);
                self.w(" in ");
                self.expr(iter);
                if let Some(k) = key {
                    self.w(" key ");
                    self.expr(k);
                }
                self.w(" ");
                self.block(body);
            }
            StmtKind::While { cond, body } => {
                self.w("while ");
                match cond {
                    IfCond::Expr(c) => self.expr(c),
                    IfCond::Let { pat, value } => {
                        self.w("let ");
                        self.pattern(pat);
                        self.w(" = ");
                        self.expr(value);
                    }
                }
                self.w(" ");
                self.block(body);
            }
            StmtKind::Loop(b) => {
                self.w("loop ");
                self.block(b);
            }
            StmtKind::With { effect, provider, body } => {
                self.w("with ");
                self.w(&effect.name);
                self.w(" = ");
                self.expr(provider);
                self.w(" ");
                self.block(body);
            }
            StmtKind::Expect(e) => {
                self.w("expect ");
                self.expr(e);
            }
            StmtKind::Fn(f) => self.fn_decl(f),
            StmtKind::State { name, ty, value } => {
                self.w("state ");
                self.w(&name.name);
                if let Some(t) = ty {
                    self.w(": ");
                    self.ty(t);
                }
                self.w(" = ");
                self.expr(value);
            }
            StmtKind::Task { deps, body } => {
                self.w("task");
                if !deps.is_empty() {
                    self.w("(");
                    for (i, d) in deps.iter().enumerate() {
                        if i > 0 {
                            self.w(", ");
                        }
                        self.expr(d);
                    }
                    self.w(")");
                }
                self.w(" ");
                self.block(body);
            }
            StmtKind::Error => {}
        }
    }

    // ------------------------------------------------------------ expressions

    fn str_segs(&mut self, e: &Expr) {
        // Literals are copied verbatim so escapes and layout are preserved.
        let s = self.slice(e.span).to_string();
        self.w(&s);
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Int(_) | ExprKind::Float(..) | ExprKind::Decimal(_) => {
                let s = self.slice(e.span).to_string();
                self.w(&s);
            }
            ExprKind::Bool(b) => self.w(if *b { "true" } else { "false" }),
            ExprKind::NoneLit => self.w("none"),
            ExprKind::SelfVal => self.w("self"),
            ExprKind::Str(_) | ExprKind::Tagged { .. } => self.str_segs(e),
            ExprKind::Name(i) => self.w(&i.name),
            ExprKind::ImplicitMember(i) => {
                self.w(".");
                self.w(&i.name);
            }
            ExprKind::Field { base, name, optional } => {
                self.expr(base);
                let chain_break = self.has_newline(base.span.end, name.span.start);
                if chain_break {
                    self.nl();
                    self.indent += 1;
                    self.pad();
                    self.indent -= 1;
                }
                self.w(if *optional { "?." } else { "." });
                self.w(&name.name);
            }
            ExprKind::Call { callee, type_args, args, trailing, .. } => {
                self.expr(callee);
                if !type_args.is_empty() {
                    self.w("<");
                    for (i, t) in type_args.iter().enumerate() {
                        if i > 0 {
                            self.w(", ");
                        }
                        self.ty(t);
                    }
                    self.w(">");
                }
                // `Row { Text("a") }`: no `()` before a content block that cannot read as a record.
                if let (true, Some(ExprKind::Block(b))) = (args.is_empty() && type_args.is_empty(), trailing.as_ref().map(|t| &t.kind)) {
                    let record_like = match b.stmts.first().map(|s| &s.kind) {
                        None => true,
                        Some(StmtKind::Expr(x)) => matches!(x.kind, ExprKind::Name(_)),
                        _ => false,
                    };
                    if !record_like {
                        self.w(" ");
                        self.block_force(b, true);
                        return;
                    }
                }
                let close = trailing.as_ref().map(|t| t.span.start).unwrap_or(e.span.end);
                let multiline = !args.is_empty() && self.has_newline(callee.span.end, args[0].span.start)
                    || args.len() > 1 && self.has_newline(args[0].span.end, args.last().unwrap().span.start) && self.has_newline(args.last().unwrap().span.end, close);
                self.w("(");
                if multiline {
                    self.nl();
                    self.indent += 1;
                    for a in args {
                        self.leading_comments(a.span.start);
                        self.pad();
                        self.arg(a);
                        self.w(",");
                        self.trailing_comment(a.span.end);
                        self.nl();
                    }
                    self.indent -= 1;
                    self.pad();
                } else {
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            self.w(", ");
                        }
                        self.arg(a);
                    }
                }
                self.w(")");
                if let Some(t) = trailing {
                    self.w(" ");
                    match &t.kind {
                        ExprKind::Block(b) => self.block_force(b, true),
                        _ => self.expr(t),
                    }
                }
            }
            ExprKind::Index { base, index } => {
                self.expr(base);
                self.w("[");
                self.expr(index);
                self.w("]");
            }
            ExprKind::Try(inner) => {
                self.expr(inner);
                self.w("?");
            }
            ExprKind::Unary { op, expr } => {
                match op {
                    UnOp::Neg => self.w("-"),
                    UnOp::Not => self.w("not "),
                }
                self.expr(expr);
            }
            ExprKind::Binary { op, lhs, rhs } => {
                self.expr(lhs);
                self.w(" ");
                self.w(op.as_str());
                if self.has_newline(lhs.span.end, rhs.span.start) {
                    self.nl();
                    self.indent += 1;
                    self.pad();
                    self.indent -= 1;
                } else {
                    self.w(" ");
                }
                self.expr(rhs);
            }
            ExprKind::Is { expr, pat } => {
                self.expr(expr);
                self.w(" is ");
                self.pattern(pat);
            }
            ExprKind::Range { lo, hi, inclusive } => {
                self.expr(lo);
                self.w(if *inclusive { "..=" } else { ".." });
                self.expr(hi);
            }
            ExprKind::Paren(inner) => {
                self.w("(");
                self.expr(inner);
                self.w(")");
            }
            ExprKind::Tuple(items) => {
                self.w("(");
                for (i, x) in items.iter().enumerate() {
                    if i > 0 {
                        self.w(", ");
                    }
                    self.expr(x);
                }
                self.w(")");
            }
            ExprKind::List(items, _) => {
                let multiline = !items.is_empty() && self.has_newline(e.span.start, items[0].span.start);
                self.w("[");
                if multiline {
                    self.nl();
                    self.indent += 1;
                    for x in items {
                        self.leading_comments(x.span.start);
                        self.pad();
                        self.expr(x);
                        self.w(",");
                        self.trailing_comment(x.span.end);
                        self.nl();
                    }
                    self.leading_comments(e.span.end);
                    self.indent -= 1;
                    self.pad();
                } else {
                    for (i, x) in items.iter().enumerate() {
                        if i > 0 {
                            self.w(", ");
                        }
                        self.expr(x);
                    }
                }
                self.w("]");
            }
            ExprKind::Map(entries, _) => {
                if entries.is_empty() {
                    self.w("[:]");
                    return;
                }
                let multiline = self.has_newline(e.span.start, entries[0].0.span.start);
                self.w("[");
                if multiline {
                    self.nl();
                    self.indent += 1;
                    for (k, v) in entries {
                        self.leading_comments(k.span.start);
                        self.pad();
                        self.expr(k);
                        self.w(": ");
                        self.expr(v);
                        self.w(",");
                        self.trailing_comment(v.span.end);
                        self.nl();
                    }
                    self.indent -= 1;
                    self.pad();
                } else {
                    for (i, (k, v)) in entries.iter().enumerate() {
                        if i > 0 {
                            self.w(", ");
                        }
                        self.expr(k);
                        self.w(": ");
                        self.expr(v);
                    }
                }
                self.w("]");
            }
            ExprKind::Record { path, fields, multiline } => {
                let p: Vec<&str> = path.iter().map(|i| i.name.as_str()).collect();
                self.w(&p.join("."));
                if fields.is_empty() {
                    self.w(" {}");
                    return;
                }
                if *multiline {
                    self.w(" {");
                    self.nl();
                    self.indent += 1;
                    for f in fields {
                        let start = field_init_start(f);
                        self.leading_comments(start);
                        self.pad();
                        self.field_init(f);
                        self.nl();
                    }
                    self.leading_comments(e.span.end);
                    self.indent -= 1;
                    self.pad();
                    self.w("}");
                } else {
                    self.w(" { ");
                    for (i, f) in fields.iter().enumerate() {
                        if i > 0 {
                            self.w(", ");
                        }
                        self.field_init(f);
                    }
                    self.w(" }");
                }
            }
            ExprKind::If { cond, then_block, else_expr } => {
                self.w("if ");
                match cond {
                    IfCond::Expr(c) => self.expr(c),
                    IfCond::Let { pat, value } => {
                        self.w("let ");
                        self.pattern(pat);
                        self.w(" = ");
                        self.expr(value);
                    }
                }
                self.w(" ");
                let inline = !self.has_newline(e.span.start, e.span.end);
                self.block_force(then_block, !inline || then_block.stmts.len() > 1);
                if let Some(el) = else_expr {
                    self.w(" else ");
                    match &el.kind {
                        ExprKind::Block(b) => self.block_force(b, !inline || b.stmts.len() > 1),
                        _ => self.expr(el),
                    }
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.w("match ");
                self.expr(scrutinee);
                self.w(" {");
                self.nl();
                self.indent += 1;
                for a in arms {
                    self.leading_comments(a.span.start);
                    self.pad();
                    self.pattern(&a.pat);
                    if let Some(g) = &a.guard {
                        self.w(" if ");
                        self.expr(g);
                    }
                    self.w(" => ");
                    match &a.body.kind {
                        // `_ => return x`: a lone jump needs no braces.
                        ExprKind::Block(b)
                            if b.stmts.len() == 1
                                && matches!(b.stmts[0].kind, StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue)
                                && !self.has_comments(b.span) =>
                        {
                            self.stmt(&b.stmts[0])
                        }
                        ExprKind::Block(b) => self.block(b),
                        _ => self.expr(&a.body),
                    }
                    self.trailing_comment(a.span.end);
                    self.nl();
                }
                self.leading_comments(e.span.end);
                self.indent -= 1;
                self.pad();
                self.w("}");
            }
            ExprKind::Lambda { params, ret, body, empty_pipes } => {
                if params.is_empty() && *empty_pipes {
                    self.w("||");
                } else {
                    self.w("|");
                    for (i, p) in params.iter().enumerate() {
                        if i > 0 {
                            self.w(", ");
                        }
                        match (&p.name, &p.pat) {
                            (Some(n), _) => self.w(&n.name),
                            (None, Some(pat)) => self.let_pat(pat),
                            (None, None) => self.w("_"),
                        }
                        if let Some(t) = &p.ty {
                            self.w(": ");
                            self.ty(t);
                        }
                    }
                    self.w("|");
                }
                if let Some(r) = ret {
                    self.w(" -> ");
                    self.ty(r);
                }
                self.w(" ");
                match &body.kind {
                    ExprKind::Block(b) => self.block(b),
                    _ => self.expr(body),
                }
            }
            ExprKind::Block(b) => self.block(b),
            ExprKind::Scope(b) => {
                self.w("scope ");
                self.block_force(b, true);
            }
            ExprKind::Spawn(inner) => {
                self.w("spawn ");
                self.expr(inner);
            }
            ExprKind::Assign { target, op, value } => {
                self.expr(target);
                self.w(" ");
                self.w(op.as_str());
                self.w(" ");
                self.expr(value);
            }
            ExprKind::Error => {
                let s = self.slice(e.span).to_string();
                self.w(&s);
            }
        }
    }

    fn arg(&mut self, a: &Arg) {
        if let Some(n) = &a.name {
            self.w(&n.name);
            self.w(": ");
        }
        match a.mode {
            ArgMode::Mut => self.w("mut "),
            ArgMode::Bind => self.w("bind "),
            ArgMode::Normal => {}
        }
        self.expr(&a.value);
    }

    fn field_init(&mut self, f: &FieldInit) {
        match f {
            FieldInit::Field { name, value } => {
                // `name: name` collapses to the punned form.
                if let ExprKind::Name(v) = &value.kind {
                    if v.name == name.name {
                        self.w(&name.name);
                        return;
                    }
                }
                self.w(&name.name);
                self.w(": ");
                self.expr(value);
            }
            FieldInit::Punned(n) => self.w(&n.name),
            FieldInit::Spread(e) => {
                self.w("...");
                self.expr(e);
            }
        }
    }

    fn pattern(&mut self, p: &Pattern) {
        match &p.kind {
            PatKind::Wild => self.w("_"),
            PatKind::Bind(i) => self.w(&i.name),
            PatKind::NoneLit => self.w("none"),
            PatKind::Int(_) | PatKind::Float(..) | PatKind::Str(_) => {
                let s = self.slice(p.span).to_string();
                self.w(&s);
            }
            PatKind::Bool(b) => self.w(if *b { "true" } else { "false" }),
            PatKind::Variant { path, implicit, args } => {
                if *implicit {
                    self.w(".");
                }
                let ps: Vec<&str> = path.iter().map(|i| i.name.as_str()).collect();
                self.w(&ps.join("."));
                if let Some(args) = args {
                    self.w("(");
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            self.w(", ");
                        }
                        if let Some(n) = &a.name {
                            self.w(&n.name);
                            self.w(": ");
                        }
                        self.pattern(&a.pat);
                    }
                    self.w(")");
                }
            }
            PatKind::Tuple(ps) => {
                self.w("(");
                for (i, x) in ps.iter().enumerate() {
                    if i > 0 {
                        self.w(", ");
                    }
                    self.pattern(x);
                }
                self.w(")");
            }
            PatKind::Or(ps) => {
                for (i, x) in ps.iter().enumerate() {
                    if i > 0 {
                        self.w(" | ");
                    }
                    self.pattern(x);
                }
            }
        }
    }
}

fn field_init_start(f: &FieldInit) -> u32 {
    match f {
        FieldInit::Field { name, .. } => name.span.start,
        FieldInit::Punned(n) => n.span.start,
        FieldInit::Spread(e) => e.span.start.saturating_sub(3),
    }
}
