//! Hand-written recursive-descent parser with error recovery.

use crate::ast::*;
use crate::token::{punct_str, Comment, Kw, StrPart, Tok, Token};
use aiol_diag::{Diagnostic, Diagnostics, Edit, FileId, Fix, Span};

pub struct ParseResult {
    pub file: File,
    pub diags: Diagnostics,
    pub next_id: ExprId,
}

/// Parse a whole file. `first_id` is the first expression id to hand out.
pub fn parse_file(src: &str, file: FileId, first_id: ExprId) -> ParseResult {
    let lexed = crate::lexer::lex(src, file);
    let comments = lexed.comments;
    let literal_braces = lexed.literal_braces;
    let (items, pdiags, next_id) = {
        let mut p = Parser::new(lexed.tokens, file, first_id, &comments);
        let items = p.parse_items();
        (items, p.diags, p.next_id)
    };
    let mut diags = lexed.diags;
    diags.extend(pdiags);
    ParseResult { file: File { file, items, comments, literal_braces }, diags, next_id }
}

/// Parse a single expression (used by tests and tools).
pub fn parse_expr_str(src: &str, file: FileId) -> (Expr, Diagnostics) {
    let lexed = crate::lexer::lex(src, file);
    let mut p = Parser::new(lexed.tokens, file, 0, &lexed.comments);
    let e = p.parse_expr();
    let mut d = lexed.diags;
    d.extend(p.diags);
    (e, d)
}

struct Parser<'c> {
    toks: Vec<Token>,
    pos: usize,
    file: FileId,
    diags: Diagnostics,
    next_id: ExprId,
    comments: &'c [Comment],
    no_struct: bool,
    no_union: bool,
    in_view: bool,
    /// Parsing the methods of an `impl`, `interface` or `actor`: a method may be named by a
    /// keyword (`fn expect(self)`), as fields may, because it is only ever called after a `.`.
    in_methods: bool,
    last_item_end: u32,
}

#[derive(Debug)]
struct Bail;
type PResult<T> = Result<T, Bail>;

impl<'c> Parser<'c> {
    fn new(toks: Vec<Token>, file: FileId, first_id: ExprId, comments: &'c [Comment]) -> Parser<'c> {
        Parser {
            toks,
            pos: 0,
            file,
            diags: Diagnostics::new(),
            next_id: first_id,
            comments,
            no_struct: false,
            no_union: false,
            in_view: false,
            in_methods: false,
            last_item_end: 0,
        }
    }

    // ------------------------------------------------------------ token helpers

    fn peek(&self) -> &Tok {
        &self.toks[self.pos.min(self.toks.len() - 1)].tok
    }
    fn peek_tok(&self) -> &Token {
        &self.toks[self.pos.min(self.toks.len() - 1)]
    }
    fn peek_n(&self, n: usize) -> &Tok {
        &self.toks[(self.pos + n).min(self.toks.len() - 1)].tok
    }
    fn span(&self) -> Span {
        self.peek_tok().span
    }
    fn prev_span(&self) -> Span {
        if self.pos == 0 {
            Span::new(self.file, 0, 0)
        } else {
            self.toks[self.pos - 1].span
        }
    }
    fn bump(&mut self) -> Token {
        let t = self.toks[self.pos.min(self.toks.len() - 1)].clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }
    fn at(&self, t: &Tok) -> bool {
        self.peek() == t
    }
    fn at_kw(&self, k: Kw) -> bool {
        matches!(self.peek(), Tok::Kw(x) if *x == k)
    }
    fn at_ident(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Ident(x) if x == s)
    }
    fn eat(&mut self, t: &Tok) -> bool {
        if self.at(t) {
            self.bump();
            true
        } else {
            false
        }
    }
    fn eat_kw(&mut self, k: Kw) -> bool {
        if self.at_kw(k) {
            self.bump();
            true
        } else {
            false
        }
    }
    /// At `{` after a PascalCase name: a record literal (`Todo { id: 1 }`, `P { x, y }`,
    /// `P { ...p }`, `P {}`), or else a view's content block (`Row { Text("a") }`).
    fn brace_opens_record(&self) -> bool {
        let mut i = self.pos + 1;
        while i < self.toks.len() - 1 && matches!(self.toks[i].tok, Tok::Newline { .. }) {
            i += 1;
        }
        let next = &self.toks[(i + 1).min(self.toks.len() - 1)].tok;
        match &self.toks[i].tok {
            Tok::RBrace | Tok::DotDotDot => true,
            Tok::Ident(_) => matches!(next, Tok::Colon | Tok::Comma | Tok::RBrace | Tok::Eq | Tok::Newline { .. }),
            _ => false,
        }
    }

    /// `Row { ... }`: a call with no arguments and a trailing content block.
    fn content_call(&mut self, callee: Expr) -> PResult<Expr> {
        let b = self.parse_block()?;
        let bs = b.span;
        let span = callee.span.to(bs);
        let trailing = Some(Box::new(self.mk(ExprKind::Block(b), bs)));
        Ok(self.mk(ExprKind::Call { callee: Box::new(callee), type_args: Vec::new(), args: Vec::new(), trailing, multiline: false }, span))
    }

    fn is_nl(&self) -> bool {
        matches!(self.peek(), Tok::Newline { .. })
    }
    fn skip_nl(&mut self) {
        while self.is_nl() {
            self.bump();
        }
    }
    /// The first token after any newlines.
    fn peek_past_nl(&self) -> &Tok {
        self.peek_past_nl_at(0)
    }
    /// The `k`-th token after any newlines.
    fn peek_past_nl_at(&self, k: usize) -> &Tok {
        let mut i = self.pos;
        while i < self.toks.len() - 1 && matches!(self.toks[i].tok, Tok::Newline { .. }) {
            i += 1;
        }
        &self.toks[(i + k).min(self.toks.len() - 1)].tok
    }
    fn new_id(&mut self) -> ExprId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
    fn mk(&mut self, kind: ExprKind, span: Span) -> Expr {
        Expr { id: self.new_id(), kind, span }
    }

    fn error_here(&mut self, expected: &str) -> Bail {
        let t = self.peek_tok().clone();
        let found = t.tok.describe();
        let mut d = Diagnostic::error("E0010", t.span, format!("expected {expected}, found {found}"));
        if let Tok::Kw(k) = &t.tok {
            if expected.contains("name") {
                d = Diagnostic::error("E0015", t.span, format!("`{}` is a keyword and cannot be used as a name", k.as_str()));
            }
        }
        self.diags.push(d);
        Bail
    }

    fn expect(&mut self, t: Tok, what: &str) -> PResult<Span> {
        if self.at(&t) {
            Ok(self.bump().span)
        } else {
            Err(self.error_here(what))
        }
    }

    fn expect_ident(&mut self, what: &str) -> PResult<Ident> {
        match self.peek().clone() {
            Tok::Ident(name) => {
                let span = self.bump().span;
                Ok(Ident { name, span })
            }
            _ => Err(self.error_here(what)),
        }
    }

    /// Field/argument names may be keywords.
    fn expect_name(&mut self, what: &str) -> PResult<Ident> {
        match self.peek().clone() {
            Tok::Ident(name) => {
                let span = self.bump().span;
                Ok(Ident { name, span })
            }
            Tok::Kw(k) => {
                let span = self.bump().span;
                Ok(Ident { name: k.as_str().to_string(), span })
            }
            _ => Err(self.error_here(what)),
        }
    }

    fn is_name_tok(&self) -> bool {
        matches!(self.peek(), Tok::Ident(_) | Tok::Kw(_))
    }

    // ------------------------------------------------------------ recovery

    fn is_item_start(&self) -> bool {
        match self.peek() {
            Tok::Kw(Kw::Fn | Kw::Pub | Kw::Use | Kw::Type | Kw::Enum | Kw::Interface | Kw::Impl | Kw::Const | Kw::View | Kw::Actor | Kw::Extern) => true,
            Tok::At => true,
            Tok::Ident(s) if s == "test" => matches!(self.peek_n(1), Tok::Str(_)),
            _ => false,
        }
    }

    fn recover_to_item(&mut self) {
        let mut depth = 0i32;
        loop {
            match self.peek() {
                Tok::Eof => return,
                Tok::LBrace => depth += 1,
                Tok::RBrace => depth -= 1,
                Tok::Newline { .. } if depth <= 0 => {
                    self.bump();
                    self.skip_nl();
                    if self.is_item_start() || self.at(&Tok::Eof) {
                        return;
                    }
                    continue;
                }
                _ => {}
            }
            self.bump();
        }
    }

    /// Skip to the end of the current statement (newline at this depth or `}`).
    fn recover_stmt(&mut self) {
        let mut depth = 0i32;
        loop {
            match self.peek() {
                Tok::Eof => return,
                Tok::LBrace => depth += 1,
                Tok::RBrace => {
                    if depth == 0 {
                        return;
                    }
                    depth -= 1;
                }
                Tok::Newline { .. } if depth == 0 => return,
                _ => {}
            }
            self.bump();
        }
    }

    // ------------------------------------------------------------ items

    fn parse_items(&mut self) -> Vec<Item> {
        let mut items = Vec::new();
        self.skip_nl();
        while !self.at(&Tok::Eof) {
            let start_pos = self.pos;
            match self.parse_item() {
                Ok(item) => {
                    self.last_item_end = item.span.end;
                    items.push(item);
                    if !self.is_nl() && !self.at(&Tok::Eof) {
                        if self.at(&Tok::Semi) {
                            self.semi_warning();
                        } else {
                            let _ = self.error_here("newline after item");
                            self.recover_to_item();
                        }
                    }
                }
                Err(Bail) => {
                    self.recover_to_item();
                    if self.pos == start_pos {
                        self.bump();
                    }
                }
            }
            self.skip_nl();
        }
        items
    }

    fn semi_warning(&mut self) {
        let sp = self.bump().span;
        self.diags.push(
            Diagnostic::warning("W0001", sp, "unnecessary semicolon")
                .fix(Fix::new("Remove the semicolon", vec![Edit { span: sp, replacement: String::new() }])),
        );
    }

    fn collect_doc(&self, item_start: u32) -> Option<String> {
        let docs: Vec<&Comment> = self
            .comments
            .iter()
            .filter(|c| c.doc && c.span.start >= self.last_item_end && c.span.end <= item_start)
            .collect();
        if docs.is_empty() {
            return None;
        }
        Some(
            docs.iter()
                .map(|c| {
                    let t = c.text.trim_start_matches("///");
                    t.strip_prefix(' ').unwrap_or(t).to_string()
                })
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }

    fn parse_attrs(&mut self) -> PResult<Vec<Attr>> {
        let mut attrs = Vec::new();
        while self.at(&Tok::At) {
            let start = self.bump().span;
            let name = self.expect_ident("attribute name")?;
            let mut args = Vec::new();
            if self.eat(&Tok::LParen) {
                while !self.at(&Tok::RParen) {
                    match self.peek().clone() {
                        Tok::Ident(n) => {
                            let sp = self.bump().span;
                            args.push(Ident { name: n, span: sp });
                        }
                        Tok::Str(parts) => {
                            let sp = self.bump().span;
                            let text = parts
                                .iter()
                                .map(|p| if let StrPart::Text(t) = p { t.clone() } else { String::new() })
                                .collect();
                            args.push(Ident { name: text, span: sp });
                        }
                        _ => return Err(self.error_here("attribute argument")),
                    }
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(Tok::RParen, "`)`")?;
            }
            attrs.push(Attr { name, args, span: start.to(self.prev_span()) });
            self.skip_nl();
        }
        Ok(attrs)
    }

    fn parse_item(&mut self) -> PResult<Item> {
        let start = self.span();
        let doc = self.collect_doc(start.start);
        let attrs = self.parse_attrs()?;
        let pub_span = self.span();
        let is_pub = self.eat_kw(Kw::Pub);
        let kind = match self.peek().clone() {
            Tok::Kw(Kw::Use) => {
                if is_pub {
                    self.pub_not_allowed(pub_span);
                }
                ItemKind::Use(self.parse_use()?)
            }
            Tok::Kw(Kw::Fn) => ItemKind::Fn(self.parse_fn()?),
            Tok::Kw(Kw::Type) => ItemKind::Type(self.parse_type_decl()?),
            Tok::Kw(Kw::Enum) => ItemKind::Enum(self.parse_enum()?),
            Tok::Kw(Kw::Interface) => ItemKind::Interface(self.parse_interface()?),
            Tok::Kw(Kw::Impl) => {
                if is_pub {
                    self.pub_not_allowed(pub_span);
                }
                ItemKind::Impl(self.parse_impl()?)
            }
            Tok::Kw(Kw::Const) => ItemKind::Const(self.parse_const()?),
            Tok::Kw(Kw::View) => ItemKind::View(self.parse_view()?),
            Tok::Kw(Kw::Actor) => ItemKind::Actor(self.parse_actor()?),
            Tok::Kw(Kw::Extern) => ItemKind::Extern(self.parse_extern()?),
            Tok::Ident(s) if s == "test" && matches!(self.peek_n(1), Tok::Str(_)) => {
                if is_pub {
                    self.pub_not_allowed(pub_span);
                }
                ItemKind::Test(self.parse_test()?)
            }
            _ => return Err(self.error_here("an item (`fn`, `type`, `enum`, `use`, `impl`, `const`, `view`, `test`)")),
        };
        let span = start.to(self.prev_span());
        Ok(Item { kind, span, is_pub, attrs, doc })
    }

    fn pub_not_allowed(&mut self, sp: Span) {
        let sp = Span::new(sp.file, sp.start, sp.end + 1);
        self.diags.push(
            Diagnostic::error("E0014", sp, "`pub` is not allowed here")
                .fix(Fix::new("Remove `pub`", vec![Edit { span: sp, replacement: String::new() }])),
        );
    }

    fn parse_use(&mut self) -> PResult<UseDecl> {
        self.bump();
        let mut path = vec![self.expect_ident("module path")?];
        let mut items = None;
        while self.eat(&Tok::Dot) {
            if self.eat(&Tok::LBrace) {
                let mut names = Vec::new();
                self.skip_nl();
                while !self.at(&Tok::RBrace) {
                    names.push(self.expect_ident("imported name")?);
                    self.skip_nl();
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                    self.skip_nl();
                }
                self.skip_nl();
                self.expect(Tok::RBrace, "`}`")?;
                items = Some(names);
                break;
            }
            path.push(self.expect_ident("module path")?);
        }
        Ok(UseDecl { path, items })
    }

    fn parse_generics(&mut self) -> PResult<Vec<GenericParam>> {
        let mut gs = Vec::new();
        if !self.eat(&Tok::Lt) {
            return Ok(gs);
        }
        while !self.at(&Tok::Gt) {
            let name = self.expect_ident("type parameter")?;
            let mut bounds = Vec::new();
            if self.eat(&Tok::Colon) {
                loop {
                    bounds.push(self.parse_path()?);
                    if !self.eat(&Tok::Plus) {
                        break;
                    }
                }
            }
            gs.push(GenericParam { name, bounds });
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(Tok::Gt, "`>`")?;
        Ok(gs)
    }

    fn parse_path(&mut self) -> PResult<Vec<Ident>> {
        let mut p = vec![self.expect_ident("name")?];
        while self.at(&Tok::Dot) && matches!(self.peek_n(1), Tok::Ident(_)) {
            self.bump();
            p.push(self.expect_ident("name")?);
        }
        Ok(p)
    }

    fn parse_params(&mut self) -> PResult<Vec<Param>> {
        self.expect(Tok::LParen, "`(`")?;
        let mut params = Vec::new();
        while !self.at(&Tok::RParen) {
            let start = self.span();
            let is_mut = self.eat_kw(Kw::Mut);
            if self.at_kw(Kw::SelfLower) {
                let sp = self.bump().span;
                params.push(Param {
                    is_mut,
                    is_self: true,
                    name: Ident { name: "self".into(), span: sp },
                    ty: None,
                    default: None,
                    span: start.to(sp),
                });
            } else {
                let name = self.expect_ident("parameter name")?;
                let ty = if self.eat(&Tok::Colon) {
                    Some(self.parse_type()?)
                } else {
                    None
                };
                let default = if self.eat(&Tok::Eq) { Some(self.parse_expr()) } else { None };
                params.push(Param { is_mut, is_self: false, name, ty, default, span: start.to(self.prev_span()) });
            }
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(Tok::RParen, "`)` or `,`")?;
        Ok(params)
    }

    fn parse_effects(&mut self) -> PResult<Vec<EffectRef>> {
        let mut effs = Vec::new();
        loop {
            let first = self.expect_ident("effect name")?;
            let mut name = first.name.clone();
            let mut span = first.span;
            while self.at(&Tok::Dot) {
                self.bump();
                let part = self.expect_ident("effect name")?;
                name.push('.');
                name.push_str(&part.name);
                span = span.to(part.span);
            }
            effs.push(EffectRef { name, span });
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        Ok(effs)
    }

    fn skip_nl_if_next(&mut self, pred: impl Fn(&Tok) -> bool) {
        if self.is_nl() && pred(self.peek_past_nl()) {
            self.skip_nl();
        }
    }

    fn parse_fn_sig(&mut self) -> PResult<FnSig> {
        let start = self.expect(Tok::Kw(Kw::Fn), "`fn`")?;
        let name = match self.peek().clone() {
            Tok::Kw(k) => {
                let span = self.bump().span;
                let reserved = matches!(k, Kw::Fn | Kw::SelfLower | Kw::SelfUpper | Kw::True | Kw::False | Kw::None);
                if !self.in_methods || reserved {
                    // Keep parsing under the keyword's name, so one bad name is one error.
                    self.diags.push(
                        Diagnostic::error("E0015", span, format!("`{}` is a keyword and cannot be used as a function name", k.as_str()))
                            .help("a method in an `impl` may be named by a keyword (it is called after a `.`); a function may not: rename it"),
                    );
                }
                Ident { name: k.as_str().to_string(), span }
            }
            _ => self.expect_ident("function name")?,
        };
        if self.at(&Tok::Lt) {
            // generics
        }
        let generics = self.parse_generics()?;
        let params = self.parse_params()?;
        let mut insert_effects_at = self.prev_span().end;
        self.skip_nl_if_next(|t| matches!(t, Tok::Arrow));
        let ret = if self.eat(&Tok::Arrow) {
            let t = self.parse_type()?;
            insert_effects_at = t.span.end;
            Some(t)
        } else {
            None
        };
        self.skip_nl_if_next(|t| matches!(t, Tok::Ident(s) if s == "uses"));
        let effects = if self.at_ident("uses") {
            self.bump();
            Some(self.parse_effects()?)
        } else {
            None
        };
        let mut requires = Vec::new();
        let mut ensures = Vec::new();
        loop {
            self.skip_nl_if_next(|t| matches!(t, Tok::Ident(s) if s == "requires" || s == "ensures"));
            if self.at_ident("requires") {
                self.bump();
                let saved = self.no_struct;
                self.no_struct = true;
                requires.push(self.parse_expr());
                self.no_struct = saved;
            } else if self.at_ident("ensures") {
                self.bump();
                let saved = self.no_struct;
                self.no_struct = true;
                ensures.push(self.parse_expr());
                self.no_struct = saved;
            } else {
                break;
            }
        }
        Ok(FnSig {
            name,
            generics,
            params,
            ret,
            effects,
            requires,
            ensures,
            insert_effects_at,
            span: start.to(self.prev_span()),
        })
    }

    fn parse_fn(&mut self) -> PResult<FnDecl> {
        let sig = self.parse_fn_sig()?;
        self.skip_nl_if_next(|t| matches!(t, Tok::LBrace));
        let saved = self.in_view;
        self.in_view = false;
        let saved_m = std::mem::replace(&mut self.in_methods, false);
        let body = self.parse_block();
        self.in_view = saved;
        self.in_methods = saved_m;
        Ok(FnDecl { sig, body: body? })
    }

    fn parse_type_decl(&mut self) -> PResult<TypeDecl> {
        self.bump();
        let name = self.expect_ident("type name")?;
        let generics = self.parse_generics()?;
        self.expect(Tok::Eq, "`=`")?;
        let body = if self.at(&Tok::LBrace) {
            let open = self.bump().span;
            let mut fields = Vec::new();
            let multiline = self.is_nl();
            self.skip_nl();
            while !self.at(&Tok::RBrace) && !self.at(&Tok::Eof) {
                let fstart = self.span();
                let fname = self.expect_name("field name")?;
                self.expect(Tok::Colon, "`:`")?;
                let ty = self.parse_type()?;
                let default = if self.eat(&Tok::Eq) { Some(self.parse_expr()) } else { None };
                fields.push(FieldDecl { name: fname, ty, default, span: fstart.to(self.prev_span()) });
                if !self.eat(&Tok::Comma) && !self.is_nl() {
                    break;
                }
                self.skip_nl();
            }
            self.skip_nl();
            if !self.at(&Tok::RBrace) {
                self.diags.push(Diagnostic::error("E0011", open, "unclosed `{` in record type"));
                return Err(self.error_here("`}`"));
            }
            self.bump();
            TypeBody::Record(fields, multiline)
        } else {
            TypeBody::Alias(self.parse_type()?)
        };
        let where_clause = if self.at_ident("where") {
            self.bump();
            Some(self.parse_expr())
        } else {
            None
        };
        Ok(TypeDecl { name, generics, body, where_clause })
    }

    fn parse_enum(&mut self) -> PResult<EnumDecl> {
        self.bump();
        let name = self.expect_ident("enum name")?;
        let generics = self.parse_generics()?;
        self.expect(Tok::LBrace, "`{`")?;
        let multiline = self.is_nl();
        self.skip_nl();
        let mut variants = Vec::new();
        while !self.at(&Tok::RBrace) && !self.at(&Tok::Eof) {
            let vname = self.expect_ident("variant name")?;
            let mut fields = None;
            if self.eat(&Tok::LParen) {
                let mut fs = Vec::new();
                while !self.at(&Tok::RParen) {
                    let fname = if self.is_name_tok() && matches!(self.peek_n(1), Tok::Colon) {
                        let n = self.expect_name("field name")?;
                        self.bump();
                        Some(n)
                    } else {
                        None
                    };
                    let ty = self.parse_type()?;
                    fs.push(VariantField { name: fname, ty });
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(Tok::RParen, "`)`")?;
                fields = Some(fs);
            }
            let span = vname.span.to(self.prev_span());
            variants.push(VariantDecl { name: vname, fields, span });
            if !self.eat(&Tok::Comma) && !self.is_nl() {
                break;
            }
            self.skip_nl();
        }
        self.skip_nl();
        self.expect(Tok::RBrace, "`}`")?;
        Ok(EnumDecl { name, generics, variants, multiline })
    }

    fn parse_interface(&mut self) -> PResult<InterfaceDecl> {
        self.bump();
        let name = self.expect_ident("interface name")?;
        let generics = self.parse_generics()?;
        self.expect(Tok::LBrace, "`{`")?;
        self.skip_nl();
        let mut methods = Vec::new();
        while !self.at(&Tok::RBrace) && !self.at(&Tok::Eof) {
            self.in_methods = true;
            let sig = self.parse_fn_sig();
            self.in_methods = false;
            let sig = sig?;
            let body = if self.at(&Tok::LBrace) { Some(self.parse_block()?) } else { None };
            methods.push((sig, body));
            self.skip_nl();
        }
        self.expect(Tok::RBrace, "`}`")?;
        Ok(InterfaceDecl { name, generics, methods })
    }

    fn parse_impl(&mut self) -> PResult<ImplDecl> {
        self.bump();
        let generics = self.parse_generics()?;
        let first = self.parse_type()?;
        let (interface, target) = if self.eat_kw(Kw::For) {
            let path = match &first.kind {
                TypeExprKind::Path { path, .. } => path.clone(),
                _ => {
                    self.diags.push(Diagnostic::error("E0010", first.span, "expected an interface name"));
                    Vec::new()
                }
            };
            (Some(path), self.parse_type()?)
        } else {
            (None, first)
        };
        self.expect(Tok::LBrace, "`{`")?;
        // The impl's own doc comment is not the first method's.
        self.last_item_end = self.prev_span().end;
        self.skip_nl();
        let mut items = Vec::new();
        while !self.at(&Tok::RBrace) && !self.at(&Tok::Eof) {
            let start = self.span();
            let doc = self.collect_doc(start.start);
            let attrs = self.parse_attrs()?;
            let is_pub = self.eat_kw(Kw::Pub);
            let kind = if self.at_kw(Kw::Extern) {
                ItemKind::Extern(self.parse_extern()?)
            } else {
                self.in_methods = true;
                let f = self.parse_fn();
                self.in_methods = false;
                ItemKind::Fn(f?)
            };
            let span = start.to(self.prev_span());
            self.last_item_end = span.end;
            items.push(Item { kind, span, is_pub, attrs, doc });
            if self.at(&Tok::Semi) {
                self.semi_warning();
            }
            self.skip_nl();
        }
        self.expect(Tok::RBrace, "`}`")?;
        Ok(ImplDecl { generics, interface, target, items })
    }

    fn parse_const(&mut self) -> PResult<ConstDecl> {
        self.bump();
        let name = self.expect_ident("constant name")?;
        self.expect(Tok::Colon, "`:` and a type (constants need a type)")?;
        let ty = self.parse_type()?;
        self.expect(Tok::Eq, "`=`")?;
        let value = self.parse_expr();
        Ok(ConstDecl { name, ty, value })
    }

    fn parse_view(&mut self) -> PResult<ViewDecl> {
        let start = self.bump().span;
        let name = self.expect_ident("view name")?;
        let params = self.parse_params()?;
        let insert_effects_at = self.prev_span().end;
        let effects = if self.at_ident("uses") {
            self.bump();
            Some(self.parse_effects()?)
        } else {
            None
        };
        self.skip_nl_if_next(|t| matches!(t, Tok::LBrace));
        let saved = self.in_view;
        self.in_view = true;
        let body = self.parse_block();
        self.in_view = saved;
        let span = start.to(self.prev_span());
        let sig = FnSig { name, generics: Vec::new(), params, ret: None, effects, requires: Vec::new(), ensures: Vec::new(), insert_effects_at, span };
        Ok(ViewDecl { sig, body: body? })
    }

    fn parse_actor(&mut self) -> PResult<ActorDecl> {
        self.bump();
        let name = self.expect_ident("actor name")?;
        self.expect(Tok::LBrace, "`{`")?;
        self.skip_nl();
        let mut fields = Vec::new();
        let mut methods = Vec::new();
        while !self.at(&Tok::RBrace) && !self.at(&Tok::Eof) {
            if self.eat_kw(Kw::Var) {
                let fname = self.expect_ident("field name")?;
                self.expect(Tok::Colon, "`:`")?;
                let ty = self.parse_type()?;
                self.expect(Tok::Eq, "`=`")?;
                let value = self.parse_expr();
                fields.push((fname, ty, value));
            } else {
                let start = self.span();
                let is_pub = self.eat_kw(Kw::Pub);
                self.in_methods = true;
                let f = self.parse_fn();
                self.in_methods = false;
                let f = f?;
                methods.push(Item { kind: ItemKind::Fn(f), span: start.to(self.prev_span()), is_pub, attrs: Vec::new(), doc: None });
            }
            self.skip_nl();
        }
        self.expect(Tok::RBrace, "`}`")?;
        Ok(ActorDecl { name, fields, methods })
    }

    fn parse_extern(&mut self) -> PResult<ExternDecl> {
        self.bump();
        let abi = match self.peek().clone() {
            Tok::Str(parts) => {
                self.bump();
                parts.iter().map(|p| if let StrPart::Text(t) = p { t.clone() } else { String::new() }).collect()
            }
            _ => return Err(self.error_here("ABI string such as \"c\" or \"js\"")),
        };
        if self.at_kw(Kw::View) {
            let start = self.bump().span;
            let name = self.expect_ident("view name")?;
            let generics = self.parse_generics()?;
            let params = self.parse_params()?;
            let insert_effects_at = self.prev_span().end;
            let effects = if self.at_ident("uses") {
                self.bump();
                Some(self.parse_effects()?)
            } else {
                None
            };
            let span = start.to(self.prev_span());
            let sig = FnSig { name, generics, params, ret: None, effects, requires: Vec::new(), ensures: Vec::new(), insert_effects_at, span };
            return Ok(ExternDecl { abi, sig, view: true });
        }
        let saved = std::mem::replace(&mut self.in_methods, false);
        let sig = self.parse_fn_sig();
        self.in_methods = saved;
        Ok(ExternDecl { abi, sig: sig?, view: false })
    }

    fn parse_test(&mut self) -> PResult<TestDecl> {
        self.bump();
        let (name, name_span) = match self.peek().clone() {
            Tok::Str(parts) => {
                let sp = self.bump().span;
                (parts.iter().map(|p| if let StrPart::Text(t) = p { t.clone() } else { "{..}".into() }).collect(), sp)
            }
            _ => return Err(self.error_here("test name string")),
        };
        let params = if self.eat_kw(Kw::For) { self.parse_params()? } else { Vec::new() };
        let saved = self.in_view;
        self.in_view = false;
        let body = self.parse_block();
        self.in_view = saved;
        Ok(TestDecl { name, name_span, params, body: body? })
    }

    // ------------------------------------------------------------ types

    pub fn parse_type(&mut self) -> PResult<TypeExpr> {
        let first = self.parse_opt_type()?;
        if self.no_union || !self.at(&Tok::Pipe) {
            return Ok(first);
        }
        let mut members = vec![first];
        while self.eat(&Tok::Pipe) {
            members.push(self.parse_opt_type()?);
        }
        let span = members[0].span.to(members.last().unwrap().span);
        Ok(TypeExpr { kind: TypeExprKind::Union(members), span })
    }

    fn parse_opt_type(&mut self) -> PResult<TypeExpr> {
        let mut t = self.parse_base_type()?;
        while self.at(&Tok::Question) {
            let q = self.bump().span;
            let span = t.span.to(q);
            t = TypeExpr { kind: TypeExprKind::Optional(Box::new(t)), span };
        }
        Ok(t)
    }

    fn parse_type_list(&mut self, close: Tok) -> PResult<Vec<TypeExpr>> {
        let mut ts = Vec::new();
        let saved = self.no_union;
        self.no_union = false;
        while !self.at(&close) {
            ts.push(self.parse_type()?);
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.no_union = saved;
        Ok(ts)
    }

    fn parse_base_type(&mut self) -> PResult<TypeExpr> {
        let start = self.span();
        match self.peek().clone() {
            Tok::Ident(s) if s == "any" && matches!(self.peek_n(1), Tok::Ident(_)) => {
                self.bump();
                let p = self.parse_path()?;
                Ok(TypeExpr { kind: TypeExprKind::Any(p), span: start.to(self.prev_span()) })
            }
            Tok::Ident(_) | Tok::Kw(Kw::SelfUpper) => {
                let mut path = Vec::new();
                if self.at_kw(Kw::SelfUpper) {
                    let sp = self.bump().span;
                    path.push(Ident { name: "Self".into(), span: sp });
                } else {
                    path = self.parse_path()?;
                }
                let mut args = Vec::new();
                if self.eat(&Tok::Lt) {
                    args = self.parse_type_list(Tok::Gt)?;
                    self.expect(Tok::Gt, "`>`")?;
                }
                Ok(TypeExpr { kind: TypeExprKind::Path { path, args }, span: start.to(self.prev_span()) })
            }
            Tok::LParen => {
                self.bump();
                let ts = self.parse_type_list(Tok::RParen)?;
                self.expect(Tok::RParen, "`)`")?;
                let span = start.to(self.prev_span());
                if ts.len() == 1 && !matches!(self.toks[self.pos - 2].tok, Tok::Comma) {
                    let mut t = ts.into_iter().next().unwrap();
                    t.span = span;
                    return Ok(t);
                }
                Ok(TypeExpr { kind: TypeExprKind::Tuple(ts), span })
            }
            Tok::Kw(Kw::Fn) => {
                self.bump();
                self.expect(Tok::LParen, "`(`")?;
                let params = self.parse_type_list(Tok::RParen)?;
                self.expect(Tok::RParen, "`)`")?;
                let ret = if self.eat(&Tok::Arrow) { Some(Box::new(self.parse_opt_type()?)) } else { None };
                Ok(TypeExpr { kind: TypeExprKind::Fn { params, ret }, span: start.to(self.prev_span()) })
            }
            _ => Err(self.error_here("a type")),
        }
    }

    // ------------------------------------------------------------ blocks & statements

    fn parse_block(&mut self) -> PResult<Block> {
        let open = self.span();
        self.expect(Tok::LBrace, "`{`")?;
        let saved_ns = self.no_struct;
        let saved_nu = self.no_union;
        self.no_struct = false;
        self.no_union = false;
        let mut stmts = Vec::new();
        self.skip_nl();
        while !self.at(&Tok::RBrace) && !self.at(&Tok::Eof) {
            let start_pos = self.pos;
            match self.parse_stmt() {
                Ok(s) => {
                    stmts.push(s);
                    if self.at(&Tok::Semi) {
                        self.semi_warning();
                    }
                    if !self.is_nl() && !self.at(&Tok::RBrace) && !self.at(&Tok::Eof) {
                        let _ = self.error_here("newline or `}` after statement");
                        self.recover_stmt();
                    }
                }
                Err(Bail) => {
                    self.recover_stmt();
                    if self.pos == start_pos {
                        self.bump();
                    }
                    stmts.push(Stmt { kind: StmtKind::Error, span: self.prev_span() });
                }
            }
            self.skip_nl();
        }
        self.no_struct = saved_ns;
        self.no_union = saved_nu;
        if !self.at(&Tok::RBrace) {
            self.diags.push(Diagnostic::error("E0011", open, "unclosed `{`").label(self.span(), "file ends here"));
            return Err(Bail);
        }
        let close = self.bump().span;
        Ok(Block { stmts, span: open.to(close) })
    }

    /// `let PAT = value else { ... }` with a refutable pattern, after `let`. Lowered to
    /// `let (a, b) = match value { PAT => Some((a, b))  _ => none } else { ... }` (one binding
    /// `a` becomes `(a, true)`, so a `T?` field stays a `T?`; none becomes `true`), which the
    /// checker already handles; `sugar` keeps the pattern for the formatter.
    fn refutable_let(&mut self, start: Span) -> PResult<Stmt> {
        let pat = self.parse_pattern()?;
        self.expect(Tok::Eq, "`=`")?;
        let value = self.parse_expr();
        let else_block = if self.at_kw(Kw::Else) {
            self.bump();
            self.parse_block()?
        } else {
            let d = Diagnostic::error("E0010", pat.span, "a pattern after `let` needs `else { ... }` for the values it does not match")
                .help("write `let Variant(x) = value else { return ... }`, or use `match`");
            self.diags.push(d);
            // Go on as if `else { panic("") }` were there, so the bindings exist.
            let at = Span::new(pat.span.file, self.prev_span().end, self.prev_span().end);
            let callee = self.mk(ExprKind::Name(Ident { name: "panic".into(), span: at }), at);
            let msg = self.mk(ExprKind::Str(Vec::new()), at);
            let call = self.mk(ExprKind::Call { callee: Box::new(callee), type_args: Vec::new(), args: vec![Arg { name: None, mode: ArgMode::Normal, value: msg, span: at }], trailing: None, multiline: false }, at);
            Block { stmts: vec![Stmt { kind: StmtKind::Expr(call), span: at }], span: at }
        };
        let mut binds = Vec::new();
        pat_binds(&pat, &mut binds);
        let sp = pat.span;
        let name_expr = |p: &mut Self, id: &Ident| p.mk(ExprKind::Name(id.clone()), id.span);
        let mut parts: Vec<Expr> = binds.iter().map(|b| name_expr(self, b)).collect();
        // The outer names get zero-width spans: locals are keyed by span, and the arm's
        // bindings already own the written ones.
        let outer = |b: &Ident| LetPat::Name(Ident { name: b.name.clone(), span: Span::new(b.span.file, b.span.start, b.span.start) });
        // Patterns are keyed by span too, so the made-up ones get spans of their own: the
        // tuple at the pattern's start (a binding never starts there), the `_` arm at its end.
        let at_start = Span::new(sp.file, sp.start, sp.start);
        let at_end = Span::new(sp.file, sp.end, sp.end);
        let let_pat = match binds.len() {
            0 => LetPat::Wild(at_start),
            1 => LetPat::Tuple(vec![outer(&binds[0]), LetPat::Wild(at_end)], at_start),
            _ => LetPat::Tuple(binds.iter().map(outer).collect(), at_start),
        };
        if parts.len() < 2 {
            parts.push(self.mk(ExprKind::Bool(true), sp));
        }
        let tuple = if parts.len() == 1 { parts.pop().unwrap() } else { self.mk(ExprKind::Tuple(parts), sp) };
        let tuple = if binds.is_empty() { self.mk(ExprKind::Bool(true), sp) } else { tuple };
        let some = self.mk(ExprKind::Name(Ident { name: "Some".into(), span: sp }), sp);
        let call = self.mk(
            ExprKind::Call { callee: Box::new(some), type_args: Vec::new(), args: vec![Arg { name: None, mode: ArgMode::Normal, value: tuple, span: sp }], trailing: None, multiline: false },
            sp,
        );
        let none = self.mk(ExprKind::NoneLit, sp);
        let vspan = value.span;
        let arms = vec![
            Arm { pat: pat.clone(), guard: None, body: call, span: sp },
            Arm { pat: Pattern { kind: PatKind::Wild, span: at_end }, guard: None, body: none, span: at_end },
        ];
        let m = self.mk(ExprKind::Match { scrutinee: Box::new(value), arms }, vspan);
        let kind = StmtKind::Let { pat: let_pat, ty: None, value: m, else_block: Some(else_block), sugar: Some(Box::new(pat)) };
        Ok(Stmt { kind, span: start.to(self.prev_span()) })
    }

    fn parse_let_pat(&mut self) -> PResult<LetPat> {
        match self.peek().clone() {
            Tok::Ident(s) if s == "_" => Ok(LetPat::Wild(self.bump().span)),
            Tok::Ident(_) => Ok(LetPat::Name(self.expect_ident("name")?)),
            Tok::LParen => {
                let start = self.bump().span;
                let mut ps = Vec::new();
                while !self.at(&Tok::RParen) {
                    ps.push(self.parse_let_pat()?);
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(Tok::RParen, "`)`")?;
                Ok(LetPat::Tuple(ps, start.to(self.prev_span())))
            }
            _ => Err(self.error_here("a name")),
        }
    }

    fn parse_expr_ns(&mut self) -> Expr {
        let saved = self.no_struct;
        self.no_struct = true;
        let e = self.parse_expr();
        self.no_struct = saved;
        e
    }

    fn at_stmt_end(&self) -> bool {
        matches!(self.peek(), Tok::Newline { .. } | Tok::RBrace | Tok::Eof | Tok::Semi)
    }

    fn parse_stmt(&mut self) -> PResult<Stmt> {
        let start = self.span();
        let kind = match self.peek().clone() {
            Tok::Kw(Kw::Let) if matches!(self.peek_n(1), Tok::Kw(Kw::Mut)) => {
                // Rust's `let mut x = ...` is `var x = ...`: say so once and go on as `var`.
                let sp = self.bump().span.to(self.bump().span);
                self.diags.push(
                    Diagnostic::error("E0015", sp, "a variable that changes is declared with `var`, not `let mut`")
                        .fix(Fix::new("Use `var`", vec![Edit { span: sp, replacement: "var".into() }])),
                );
                let name = self.expect_ident("variable name")?;
                let ty = if self.eat(&Tok::Colon) { Some(self.parse_type()?) } else { None };
                self.expect(Tok::Eq, "`=`")?;
                let value = self.parse_expr();
                let else_block = if self.at_kw(Kw::Else) {
                    self.bump();
                    Some(self.parse_block()?)
                } else {
                    None
                };
                StmtKind::Var { name, ty, value, else_block }
            }
            Tok::Kw(Kw::Let) => {
                self.bump();
                // `let Some(x) = opt else { ... }` (Rust habit) means the same as
                // `let x = opt else { ... }`, and `let Ok(x) = res else { ... }` means
                // `let x = res.ok() else { ... }`: unwrap the wrapper here.
                // A plain name inside: `let Some(x) =`, `let Ok(_) =`.
                let plain_inner = matches!(self.peek_n(2), Tok::Ident(s) if !is_pascal(s)) && matches!(self.peek_n(3), Tok::RParen);
                let ok_wrapped = self.at_ident("Ok") && matches!(self.peek_n(1), Tok::LParen) && plain_inner;
                let some_wrapped = ok_wrapped || (self.at_ident("Some") && matches!(self.peek_n(1), Tok::LParen) && plain_inner);
                // Any other variant pattern (`let Num(n) = v else`, `let Some(Cell(to)) = x else`).
                let refutable = !some_wrapped && (matches!(self.peek(), Tok::Ident(s) if is_pascal(s)) || self.at(&Tok::Dot));
                if refutable {
                    return self.refutable_let(start);
                }
                let pat = if some_wrapped {
                    self.bump();
                    self.bump();
                    let p = self.parse_let_pat()?;
                    self.expect(Tok::RParen, "`)`")?;
                    p
                } else {
                    self.parse_let_pat()?
                };
                let ty = if self.eat(&Tok::Colon) { Some(self.parse_type()?) } else { None };
                self.expect(Tok::Eq, "`=`")?;
                let mut value = self.parse_expr();
                if ok_wrapped {
                    let sp = value.span;
                    let name = Ident { name: "ok".into(), span: sp };
                    let field = self.mk(ExprKind::Field { base: Box::new(value), name, optional: false }, sp);
                    value = self.mk(ExprKind::Call { callee: Box::new(field), type_args: Vec::new(), args: Vec::new(), trailing: None, multiline: false }, sp);
                }
                let else_block = if self.at_kw(Kw::Else) {
                    self.bump();
                    Some(self.parse_block()?)
                } else {
                    None
                };
                if some_wrapped && else_block.is_none() {
                    let w = if ok_wrapped { "Ok" } else { "Some" };
                    return Err(self.error_here(&format!("`else {{ ... }}` after `let {w}(..) = ...`")));
                }
                StmtKind::Let { pat, ty, value, else_block, sugar: None }
            }
            Tok::Kw(Kw::Var) => {
                self.bump();
                let name = self.expect_ident("variable name")?;
                let ty = if self.eat(&Tok::Colon) { Some(self.parse_type()?) } else { None };
                self.expect(Tok::Eq, "`=`")?;
                let value = self.parse_expr();
                let else_block = if self.at_kw(Kw::Else) {
                    self.bump();
                    Some(self.parse_block()?)
                } else {
                    None
                };
                StmtKind::Var { name, ty, value, else_block }
            }
            Tok::Kw(Kw::Return) => {
                self.bump();
                if self.at_stmt_end() {
                    StmtKind::Return(None)
                } else {
                    StmtKind::Return(Some(self.parse_expr()))
                }
            }
            Tok::Kw(Kw::Break) => {
                self.bump();
                StmtKind::Break
            }
            Tok::Kw(Kw::Continue) => {
                self.bump();
                StmtKind::Continue
            }
            Tok::Kw(Kw::For) => {
                self.bump();
                let pat = self.parse_let_pat()?;
                self.expect(Tok::Kw(Kw::In), "`in`")?;
                let iter = self.parse_expr_ns();
                let key = if self.at_ident("key") {
                    self.bump();
                    Some(self.parse_expr_ns())
                } else {
                    None
                };
                let body = self.parse_block()?;
                StmtKind::For { pat, iter, key, body }
            }
            Tok::Kw(Kw::While) => {
                self.bump();
                let cond = if self.eat_kw(Kw::Let) {
                    let pat = self.parse_pattern()?;
                    self.expect(Tok::Eq, "`=`")?;
                    let value = self.parse_expr_ns();
                    IfCond::Let { pat, value: Box::new(value) }
                } else {
                    IfCond::Expr(Box::new(self.parse_expr_ns()))
                };
                let body = self.parse_block()?;
                StmtKind::While { cond, body }
            }
            Tok::Kw(Kw::Loop) => {
                self.bump();
                StmtKind::Loop(self.parse_block()?)
            }
            Tok::Kw(Kw::With) => {
                self.bump();
                let effect = self.expect_ident("effect name")?;
                self.expect(Tok::Eq, "`=`")?;
                let provider = self.parse_expr_ns();
                let body = self.parse_block()?;
                StmtKind::With { effect, provider, body }
            }
            Tok::Kw(Kw::Expect) => {
                self.bump();
                StmtKind::Expect(self.parse_expr())
            }
            Tok::Kw(Kw::Fn) => StmtKind::Fn(self.parse_fn()?),
            // Outside a view `state x = ...` still parses (two names in a row mean nothing
            // else), so the checker can say where `state` belongs.
            Tok::Ident(s) if s == "state" && matches!(self.peek_n(1), Tok::Ident(_)) && (self.in_view || matches!(self.peek_n(2), Tok::Eq | Tok::Colon)) => {
                self.bump();
                let name = self.expect_ident("state name")?;
                let ty = if self.eat(&Tok::Colon) { Some(self.parse_type()?) } else { None };
                self.expect(Tok::Eq, "`=`")?;
                let value = self.parse_expr();
                StmtKind::State { name, ty, value }
            }
            // `task {` outside a view still parses, so the checker can say where it belongs
            // (`task(x)` there stays a call of a function named `task`).
            Tok::Ident(s) if s == "task" && (self.in_view && matches!(self.peek_n(1), Tok::LParen | Tok::LBrace) || matches!(self.peek_n(1), Tok::LBrace)) => {
                self.bump();
                let mut deps = Vec::new();
                if self.eat(&Tok::LParen) {
                    while !self.at(&Tok::RParen) {
                        deps.push(self.parse_expr());
                        if !self.eat(&Tok::Comma) {
                            break;
                        }
                    }
                    self.expect(Tok::RParen, "`)`")?;
                }
                let body = self.parse_block()?;
                StmtKind::Task { deps, body }
            }
            _ => {
                let e = self.parse_expr_or_assign();
                if matches!(e.kind, ExprKind::Error) {
                    return Err(Bail);
                }
                StmtKind::Expr(e)
            }
        };
        Ok(Stmt { kind, span: start.to(self.prev_span()) })
    }

    // ------------------------------------------------------------ expressions

    fn assign_op(&self) -> Option<AssignOp> {
        Some(match self.peek() {
            Tok::Eq => AssignOp::Set,
            Tok::PlusEq => AssignOp::Add,
            Tok::MinusEq => AssignOp::Sub,
            Tok::StarEq => AssignOp::Mul,
            Tok::SlashEq => AssignOp::Div,
            Tok::PercentEq => AssignOp::Rem,
            _ => return None,
        })
    }

    fn parse_expr_or_assign(&mut self) -> Expr {
        let lhs = self.parse_expr();
        if let Some(op) = self.assign_op() {
            self.bump();
            self.skip_nl();
            if !is_place(&lhs) {
                self.diags.push(Diagnostic::error("E0012", lhs.span, "this expression cannot be assigned to"));
            }
            let value = self.parse_expr();
            let span = lhs.span.to(value.span);
            return self.mk(ExprKind::Assign { target: Box::new(lhs), op, value: Box::new(value) }, span);
        }
        lhs
    }

    pub fn parse_expr(&mut self) -> Expr {
        match self.parse_or() {
            Ok(e) => e,
            Err(Bail) => {
                let sp = self.span();
                self.mk(ExprKind::Error, sp)
            }
        }
    }

    fn bin(&mut self, op: BinOp, lhs: Expr, rhs: Expr) -> Expr {
        let span = lhs.span.to(rhs.span);
        self.mk(ExprKind::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) }, span)
    }

    fn continue_line_with(&mut self, pred: impl Fn(&Tok) -> bool) {
        if self.is_nl() && pred(self.peek_past_nl()) {
            self.skip_nl();
        }
    }

    fn parse_or(&mut self) -> PResult<Expr> {
        let mut lhs = self.parse_and()?;
        loop {
            self.continue_line_with(|t| matches!(t, Tok::Kw(Kw::Or)));
            if self.at_kw(Kw::Or) {
                self.bump();
                self.skip_nl();
                let rhs = self.parse_and()?;
                lhs = self.bin(BinOp::Or, lhs, rhs);
            } else if self.at(&Tok::PipePipe) && !self.no_struct_trailing_lambda_context() {
                let sp = self.bump().span;
                self.diags.push(
                    Diagnostic::error("E0013", sp, "`||` is not an operator in AIOL; use `or`")
                        .fix(Fix::new("Replace `||` with `or`", vec![Edit { span: sp, replacement: "or".into() }])),
                );
                self.skip_nl();
                let rhs = self.parse_and()?;
                lhs = self.bin(BinOp::Or, lhs, rhs);
            } else {
                return Ok(lhs);
            }
        }
    }

    fn no_struct_trailing_lambda_context(&self) -> bool {
        false
    }

    fn parse_and(&mut self) -> PResult<Expr> {
        let mut lhs = self.parse_not()?;
        loop {
            self.continue_line_with(|t| matches!(t, Tok::Kw(Kw::And)));
            if self.at_kw(Kw::And) {
                self.bump();
                self.skip_nl();
                let rhs = self.parse_not()?;
                lhs = self.bin(BinOp::And, lhs, rhs);
            } else {
                return Ok(lhs);
            }
        }
    }

    fn parse_not(&mut self) -> PResult<Expr> {
        if self.at_kw(Kw::Not) {
            let start = self.bump().span;
            let e = self.parse_not()?;
            let span = start.to(e.span);
            return Ok(self.mk(ExprKind::Unary { op: UnOp::Not, expr: Box::new(e) }, span));
        }
        self.parse_cmp()
    }

    fn cmp_op(&self) -> Option<BinOp> {
        Some(match self.peek() {
            Tok::EqEq => BinOp::Eq,
            Tok::NotEq => BinOp::Ne,
            Tok::Lt => BinOp::Lt,
            Tok::Le => BinOp::Le,
            Tok::Gt => BinOp::Gt,
            Tok::Ge => BinOp::Ge,
            _ => return None,
        })
    }

    /// At `<`: if the tokens up to the matching `>` look like type arguments and a `(`
    /// follows, how many tokens `<...>` spans.
    fn type_args_len(&self) -> Option<usize> {
        if !matches!(self.peek(), Tok::Lt) {
            return None;
        }
        let mut depth = 0usize;
        let mut i = 0usize;
        loop {
            match self.peek_n(i) {
                Tok::Lt => depth += 1,
                Tok::Gt => {
                    depth -= 1;
                    if depth == 0 {
                        return if matches!(self.peek_n(i + 1), Tok::LParen) && i > 1 { Some(i + 1) } else { None };
                    }
                }
                Tok::Ident(_) | Tok::Comma | Tok::Dot | Tok::Question => {}
                _ => return None,
            }
            i += 1;
            if i > 32 {
                return None;
            }
        }
    }

    fn parse_cmp(&mut self) -> PResult<Expr> {
        let lhs = self.parse_coalesce()?;
        if let Some(n) = self.type_args_len() {
            // Type arguments on a callee that is not a function path (`(f)<T>(x)`): report
            // it once, then read it as `f(x)` so the rest of the file checks normally.
            let sp = self.span();
            for _ in 0..n {
                self.bump();
            }
            let sp = sp.to(self.prev_span());
            self.diags.push(
                Diagnostic::error("E0010", sp, "type arguments go right after a function name: `f<T>(...)`")
                    .help("or annotate the variable: `let x: T = f(...)`"),
            );
            let (args, _) = self.parse_args()?;
            let span = lhs.span.to(self.prev_span());
            return Ok(self.mk(ExprKind::Call { callee: Box::new(lhs), type_args: Vec::new(), args, trailing: None, multiline: false }, span));
        }
        if let Some(op) = self.cmp_op() {
            self.bump();
            self.skip_nl();
            let rhs = self.parse_coalesce()?;
            let e = self.bin(op, lhs, rhs);
            if self.cmp_op().is_some() {
                let sp = self.span();
                self.diags.push(
                    Diagnostic::error("E0010", sp, "comparison operators cannot be chained").help("use `a < b and b < c`"),
                );
            }
            return Ok(e);
        }
        if self.at_kw(Kw::Is) {
            self.bump();
            let pat = self.parse_pattern()?;
            let span = lhs.span.to(pat.span);
            return Ok(self.mk(ExprKind::Is { expr: Box::new(lhs), pat: Box::new(pat) }, span));
        }
        Ok(lhs)
    }

    fn parse_coalesce(&mut self) -> PResult<Expr> {
        let lhs = self.parse_range()?;
        self.continue_line_with(|t| matches!(t, Tok::QuestionQuestion));
        if self.eat(&Tok::QuestionQuestion) {
            self.skip_nl();
            let rhs = self.parse_coalesce()?;
            return Ok(self.bin(BinOp::Coalesce, lhs, rhs));
        }
        Ok(lhs)
    }

    fn parse_range(&mut self) -> PResult<Expr> {
        let lhs = self.parse_add()?;
        let inclusive = match self.peek() {
            Tok::DotDot => false,
            Tok::DotDotEq => true,
            _ => return Ok(lhs),
        };
        self.bump();
        let rhs = self.parse_add()?;
        let span = lhs.span.to(rhs.span);
        Ok(self.mk(ExprKind::Range { lo: Box::new(lhs), hi: Box::new(rhs), inclusive }, span))
    }

    fn parse_add(&mut self) -> PResult<Expr> {
        let mut lhs = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                _ => return Ok(lhs),
            };
            self.bump();
            self.skip_nl();
            let rhs = self.parse_mul()?;
            lhs = self.bin(op, lhs, rhs);
        }
    }

    fn parse_mul(&mut self) -> PResult<Expr> {
        let mut lhs = self.parse_cast()?;
        loop {
            let op = match self.peek() {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                Tok::Percent => BinOp::Rem,
                _ => return Ok(lhs),
            };
            self.bump();
            self.skip_nl();
            let rhs = self.parse_cast()?;
            lhs = self.bin(op, lhs, rhs);
        }
    }

    /// Rust's `x as f64` (binds tighter than `*`, as in Rust): AIOL converts with methods.
    /// One error with the method, and parsing goes on as if it were written.
    fn parse_cast(&mut self) -> PResult<Expr> {
        let mut e = self.parse_unary()?;
        while self.at_kw(Kw::As) {
            self.bump();
            let t = self.parse_base_type()?;
            let name = match &t.kind {
                TypeExprKind::Path { path, .. } if path.len() == 1 => path[0].name.clone(),
                _ => String::new(),
            };
            let at = Span::new(t.span.file, e.span.end, t.span.end);
            let method = match name.as_str() {
                "f64" | "f32" | "Float" => Some("to_float"),
                "String" | "str" | "Str" => Some("to_str"),
                _ => None,
            };
            let d = match method {
                Some(m) => Diagnostic::error("E0013", at, format!("`as` is not an operator in AIOL: convert with `.{m}()`"))
                    .fix(Fix::new(format!("Use `.{m}()`"), vec![Edit { span: at, replacement: format!(".{m}()") }])),
                // Int is the only integer type: from an Int the cast goes away, a Float or
                // Decimal uses `.to_int()` (truncates toward zero).
                None => Diagnostic::error("E0013", at, "`as` is not an operator in AIOL: `Int` is the only integer type, so an Int needs no cast; a Float or Decimal uses `.to_int()`")
                    .fix(Fix::manual("Remove the cast", vec![Edit { span: at, replacement: String::new() }])),
            };
            self.diags.push(d);
            if let Some(m) = method {
                let span = e.span.to(t.span);
                let name = Ident { name: m.into(), span: t.span };
                let field = self.mk(ExprKind::Field { base: Box::new(e), name, optional: false }, span);
                e = self.mk(ExprKind::Call { callee: Box::new(field), type_args: Vec::new(), args: Vec::new(), trailing: None, multiline: false }, span);
            }
        }
        Ok(e)
    }

    fn parse_unary(&mut self) -> PResult<Expr> {
        if self.at(&Tok::Minus) {
            let start = self.bump().span;
            let e = self.parse_unary()?;
            let span = start.to(e.span);
            // Fold negative literals.
            if let ExprKind::Int(v) = e.kind {
                return Ok(self.mk(ExprKind::Int(v.wrapping_neg()), span));
            }
            if let ExprKind::Float(v, ref t) = e.kind {
                let t = format!("-{t}");
                return Ok(self.mk(ExprKind::Float(-v, t), span));
            }
            return Ok(self.mk(ExprKind::Unary { op: UnOp::Neg, expr: Box::new(e) }, span));
        }
        if self.at_kw(Kw::Not) {
            return self.parse_not();
        }
        self.parse_postfix()
    }

    fn parse_args(&mut self) -> PResult<(Vec<Arg>, bool)> {
        let open = self.expect(Tok::LParen, "`(`")?;
        let saved_ns = self.no_struct;
        let saved_nu = self.no_union;
        self.no_struct = false;
        self.no_union = false;
        let mut args = Vec::new();
        let first_line = self.toks.get(self.pos).map(|t| t.span.start).unwrap_or(0);
        let _ = first_line;
        while !self.at(&Tok::RParen) && !self.at(&Tok::Eof) {
            let start = self.span();
            let name = if self.is_name_tok() && matches!(self.peek_n(1), Tok::Colon) {
                let n = self.expect_name("argument name")?;
                self.bump();
                Some(n)
            } else {
                None
            };
            let mode = if self.at_kw(Kw::Mut) {
                self.bump();
                ArgMode::Mut
            } else if self.at_ident("bind") && matches!(self.peek_n(1), Tok::Ident(_) | Tok::Kw(Kw::SelfLower)) {
                self.bump();
                ArgMode::Bind
            } else {
                ArgMode::Normal
            };
            let value = self.parse_expr();
            if matches!(value.kind, ExprKind::Error) {
                self.no_struct = saved_ns;
                self.no_union = saved_nu;
                return Err(Bail);
            }
            args.push(Arg { name, mode, value, span: start.to(self.prev_span()) });
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.no_struct = saved_ns;
        self.no_union = saved_nu;
        if !self.at(&Tok::RParen) {
            self.diags.push(Diagnostic::error("E0011", open, "unclosed `(`").label(self.span(), "expected `)` or `,` here"));
            return Err(Bail);
        }
        self.bump();
        Ok((args, false))
    }

    fn parse_postfix(&mut self) -> PResult<Expr> {
        let mut e = self.parse_primary()?;
        loop {
            // Method chains may continue on the next line with a leading `.` / `?.`,
            // but not after a block-like expression: a line `.Done` after `if ... { }`
            // is a new statement (an enum variant), not `(if ...).Done`. Nor when the name
            // after the dot is capitalized: methods and fields are snake_case, so a line
            // `.Saved(x)` is always a variant.
            let block_like = matches!(e.kind, ExprKind::If { .. } | ExprKind::Match { .. } | ExprKind::Block(_) | ExprKind::Scope(_));
            let variant_next = matches!(self.peek_past_nl_at(1), Tok::Ident(n) if n.starts_with(|c: char| c.is_uppercase()));
            if !block_like && !variant_next && self.is_nl() && matches!(self.peek_past_nl(), Tok::Dot | Tok::QuestionDot) {
                self.skip_nl();
            }
            match self.peek().clone() {
                Tok::Dot | Tok::QuestionDot => {
                    let optional = matches!(self.peek(), Tok::QuestionDot);
                    self.bump();
                    self.skip_nl();
                    // Tuple field: `pair.0`
                    if let Tok::Int(v) = self.peek().clone() {
                        let sp = self.bump().span;
                        let name = Ident { name: v.to_string(), span: sp };
                        let span = e.span.to(sp);
                        e = self.mk(ExprKind::Field { base: Box::new(e), name, optional }, span);
                        continue;
                    }
                    let name = self.expect_name("field or method name")?;
                    // `module.Type { ... }` record literal
                    if !optional && !self.no_struct && is_pascal(&name.name) && self.at(&Tok::LBrace) {
                        if !self.brace_opens_record() {
                            let span = e.span.to(name.span);
                            let callee = self.mk(ExprKind::Field { base: Box::new(e), name, optional }, span);
                            e = self.content_call(callee)?;
                            continue;
                        }
                        if let Some(mut path) = expr_to_path(&e) {
                            path.push(name);
                            e = self.parse_record(path, e.span.start)?;
                            continue;
                        }
                    }
                    let span = e.span.to(name.span);
                    e = self.mk(ExprKind::Field { base: Box::new(e), name, optional }, span);
                }
                Tok::Lt if matches!(&e.kind, ExprKind::Name(n) if !is_pascal(&n.name)) || matches!(&e.kind, ExprKind::Field { name, .. } if !is_pascal(&name.name)) => {
                    // `f<T>(x)` / `json.decode<Store>(text)`: explicit type arguments of a
                    // generic function. Anything else after `<` is a comparison.
                    if self.type_args_len().is_none() {
                        return Ok(e);
                    }
                    self.bump();
                    let type_args = self.parse_type_list(Tok::Gt)?;
                    self.expect(Tok::Gt, "`>`")?;
                    let (args, _) = self.parse_args()?;
                    let multiline = self.call_is_multiline(&args, e.span.end);
                    let span = e.span.to(self.prev_span());
                    e = self.mk(ExprKind::Call { callee: Box::new(e), type_args, args, trailing: None, multiline }, span);
                }
                Tok::LParen => {
                    let (args, _) = self.parse_args()?;
                    let multiline = self.call_is_multiline(&args, e.span.end);
                    let mut span = e.span.to(self.prev_span());
                    let mut trailing = None;
                    if !self.no_struct {
                        if self.at(&Tok::LBrace) {
                            let b = self.parse_block()?;
                            let bs = b.span;
                            span = span.to(bs);
                            trailing = Some(Box::new(self.mk(ExprKind::Block(b), bs)));
                        } else if self.at(&Tok::Pipe) {
                            let l = self.parse_lambda()?;
                            span = span.to(l.span);
                            trailing = Some(Box::new(l));
                        }
                    }
                    e = self.mk(ExprKind::Call { callee: Box::new(e), type_args: Vec::new(), args, trailing, multiline }, span);
                }
                Tok::LBrack => {
                    self.bump();
                    let saved = self.no_struct;
                    self.no_struct = false;
                    let index = self.parse_expr();
                    self.no_struct = saved;
                    self.expect(Tok::RBrack, "`]`")?;
                    let span = e.span.to(self.prev_span());
                    e = self.mk(ExprKind::Index { base: Box::new(e), index: Box::new(index) }, span);
                }
                Tok::Question => {
                    let q = self.bump().span;
                    let span = e.span.to(q);
                    e = self.mk(ExprKind::Try(Box::new(e)), span);
                }
                Tok::Lt if matches!(&e.kind, ExprKind::Name(n) if is_pascal(&n.name)) => {
                    // Possible explicit type arguments: `Map<Str, Int>.new()`.
                    let save = self.pos;
                    let save_diags = self.diags.items.len();
                    self.bump();
                    let ok = self.parse_type_list(Tok::Gt).is_ok() && self.at(&Tok::Gt);
                    if ok {
                        let gt = self.bump().span;
                        if matches!(self.peek(), Tok::LParen | Tok::Dot | Tok::LBrace) {
                            self.diags.items.truncate(save_diags);
                            let sp = Span::new(self.file, e.span.end, gt.end);
                            self.diags.push(
                                Diagnostic::error("E2016", sp, "type arguments cannot be written in expressions")
                                    .help("annotate the variable instead: `let m: Map<Str, Int> = [:]`")
                                    .fix(Fix::manual("Remove the type arguments", vec![Edit { span: sp, replacement: String::new() }])),
                            );
                            continue;
                        }
                    }
                    self.pos = save;
                    self.diags.items.truncate(save_diags);
                    return Ok(e);
                }
                _ => return Ok(e),
            }
        }
    }

    fn call_is_multiline(&self, args: &[Arg], _callee_end: u32) -> bool {
        // A call is multi-line when its closing paren is on a later line than its first argument.
        if args.is_empty() {
            return false;
        }
        let close = self.prev_span();
        let first = args[0].span;
        // We do not have line info here; compare against token stream for newlines between.
        let _ = (close, first);
        false
    }

    fn parse_record(&mut self, path: Vec<Ident>, start: u32) -> PResult<Expr> {
        let open = self.expect(Tok::LBrace, "`{`")?;
        let multiline = self.is_nl();
        self.skip_nl();
        let saved = self.no_struct;
        self.no_struct = false;
        let mut fields = Vec::new();
        while !self.at(&Tok::RBrace) && !self.at(&Tok::Eof) {
            if self.eat(&Tok::DotDotDot) {
                fields.push(FieldInit::Spread(self.parse_expr()));
            } else {
                let name = self.expect_name("field name")?;
                if self.eat(&Tok::Colon) {
                    self.skip_nl();
                    let value = self.parse_expr();
                    fields.push(FieldInit::Field { name, value });
                } else {
                    fields.push(FieldInit::Punned(name));
                }
            }
            if !self.eat(&Tok::Comma) && !self.is_nl() {
                break;
            }
            self.skip_nl();
        }
        self.no_struct = saved;
        self.skip_nl();
        if !self.at(&Tok::RBrace) {
            self.diags.push(Diagnostic::error("E0011", open, "unclosed `{` in record literal"));
            return Err(self.error_here("`}` or `,`"));
        }
        let close = self.bump().span;
        let span = Span::new(self.file, start, close.end);
        Ok(self.mk(ExprKind::Record { path, fields, multiline }, span))
    }

    fn str_segs(&mut self, parts: Vec<StrPart>) -> Vec<StrSeg> {
        let mut segs = Vec::new();
        for p in parts {
            match p {
                StrPart::Text(t) => segs.push(StrSeg::Text(t)),
                StrPart::Interp(toks, span) => {
                    let mut sub = Parser::new(toks, self.file, self.next_id, self.comments);
                    let e = if matches!(sub.peek(), Tok::Eof) {
                        sub.diags.push(Diagnostic::error("E0010", span, "empty interpolation `${}`").help("write `\\${}` for the literal text `${}`"));
                        sub.mk(ExprKind::Error, span)
                    } else {
                        let e = sub.parse_expr();
                        if !sub.at(&Tok::Eof) {
                            let _ = sub.error_here("`}` closing the interpolation");
                        }
                        e
                    };
                    self.next_id = sub.next_id;
                    self.diags.extend(sub.diags);
                    segs.push(StrSeg::Expr(e));
                }
            }
        }
        segs
    }

    fn parse_primary(&mut self) -> PResult<Expr> {
        let t = self.peek_tok().clone();
        let start = t.span;
        match t.tok {
            Tok::Int(v) => {
                self.bump();
                Ok(self.mk(ExprKind::Int(v), start))
            }
            Tok::Float(v, s) => {
                self.bump();
                Ok(self.mk(ExprKind::Float(v, s), start))
            }
            Tok::Decimal(s) => {
                self.bump();
                Ok(self.mk(ExprKind::Decimal(s), start))
            }
            Tok::Str(parts) => {
                self.bump();
                let segs = self.str_segs(parts);
                Ok(self.mk(ExprKind::Str(segs), start))
            }
            Tok::Tagged(tag, parts) => {
                self.bump();
                let segs = self.str_segs(parts);
                let tag_span = Span::new(self.file, start.start, start.start + tag.len() as u32);
                Ok(self.mk(ExprKind::Tagged { tag: Ident { name: tag, span: tag_span }, parts: segs }, start))
            }
            Tok::Kw(Kw::True) => {
                self.bump();
                Ok(self.mk(ExprKind::Bool(true), start))
            }
            Tok::Kw(Kw::False) => {
                self.bump();
                Ok(self.mk(ExprKind::Bool(false), start))
            }
            Tok::Kw(Kw::None) => {
                self.bump();
                Ok(self.mk(ExprKind::NoneLit, start))
            }
            Tok::Kw(Kw::SelfLower) => {
                self.bump();
                Ok(self.mk(ExprKind::SelfVal, start))
            }
            Tok::Kw(Kw::SelfUpper) => {
                self.bump();
                Ok(self.mk(ExprKind::Name(Ident { name: "Self".into(), span: start }), start))
            }
            Tok::Ident(name) => {
                self.bump();
                let ident = Ident { name, span: start };
                if !self.no_struct && is_pascal(&ident.name) && self.at(&Tok::LBrace) {
                    if !self.brace_opens_record() {
                        let callee = self.mk(ExprKind::Name(ident), start);
                        return self.content_call(callee);
                    }
                    return self.parse_record(vec![ident], start.start);
                }
                Ok(self.mk(ExprKind::Name(ident), start))
            }
            Tok::Dot => {
                self.bump();
                let name = self.expect_ident("enum variant name after `.`")?;
                let span = start.to(name.span);
                Ok(self.mk(ExprKind::ImplicitMember(name), span))
            }
            Tok::LParen => {
                self.bump();
                let saved_ns = self.no_struct;
                self.no_struct = false;
                if self.eat(&Tok::RParen) {
                    self.no_struct = saved_ns;
                    let span = start.to(self.prev_span());
                    return Ok(self.mk(ExprKind::Tuple(Vec::new()), span));
                }
                let first = self.parse_expr();
                if self.eat(&Tok::Comma) {
                    let mut items = vec![first];
                    while !self.at(&Tok::RParen) {
                        items.push(self.parse_expr());
                        if !self.eat(&Tok::Comma) {
                            break;
                        }
                    }
                    self.no_struct = saved_ns;
                    self.expect(Tok::RParen, "`)`")?;
                    let span = start.to(self.prev_span());
                    return Ok(self.mk(ExprKind::Tuple(items), span));
                }
                self.no_struct = saved_ns;
                self.expect(Tok::RParen, "`)`")?;
                let span = start.to(self.prev_span());
                Ok(self.mk(ExprKind::Paren(Box::new(first)), span))
            }
            Tok::LBrack => {
                self.bump();
                let saved_ns = self.no_struct;
                self.no_struct = false;
                if self.at(&Tok::Colon) && matches!(self.peek_n(1), Tok::RBrack) {
                    self.bump();
                    self.bump();
                    self.no_struct = saved_ns;
                    return Ok(self.mk(ExprKind::Map(Vec::new(), false), start.to(self.prev_span())));
                }
                if self.eat(&Tok::RBrack) {
                    self.no_struct = saved_ns;
                    return Ok(self.mk(ExprKind::List(Vec::new(), false), start.to(self.prev_span())));
                }
                let multiline = self.source_has_newline_after(start);
                let first = self.parse_expr();
                if self.eat(&Tok::Colon) {
                    let v = self.parse_expr();
                    let mut entries = vec![(first, v)];
                    while self.eat(&Tok::Comma) {
                        if self.at(&Tok::RBrack) {
                            break;
                        }
                        let k = self.parse_expr();
                        self.expect(Tok::Colon, "`:`")?;
                        let v = self.parse_expr();
                        entries.push((k, v));
                    }
                    self.no_struct = saved_ns;
                    self.expect(Tok::RBrack, "`]`")?;
                    return Ok(self.mk(ExprKind::Map(entries, multiline), start.to(self.prev_span())));
                }
                let mut items = vec![first];
                loop {
                    if self.eat(&Tok::Comma) {
                        if self.at(&Tok::RBrack) {
                            break;
                        }
                    } else if self.starts_element() {
                        // Elements need commas even one per line; type fields don't, so this slips.
                        self.missing_comma("list elements");
                    } else {
                        break;
                    }
                    items.push(self.parse_expr());
                }
                self.no_struct = saved_ns;
                self.expect(Tok::RBrack, "`]` or `,`")?;
                Ok(self.mk(ExprKind::List(items, multiline), start.to(self.prev_span())))
            }
            Tok::Kw(Kw::If) => self.parse_if(),
            Tok::Kw(Kw::Match) => self.parse_match(),
            Tok::Pipe | Tok::PipePipe => self.parse_lambda(),
            Tok::Kw(Kw::Scope) => {
                self.bump();
                let b = self.parse_block()?;
                let span = start.to(b.span);
                Ok(self.mk(ExprKind::Scope(b), span))
            }
            Tok::Kw(Kw::Spawn) => {
                self.bump();
                let e = self.parse_postfix()?;
                let span = start.to(e.span);
                Ok(self.mk(ExprKind::Spawn(Box::new(e)), span))
            }
            // `{ ...old, x: 1 }` (JavaScript's spread) names no type: a record with an empty
            // path, which the checker reports with a fix that names the type of `old`.
            Tok::LBrace if matches!(self.peek_n(1), Tok::DotDotDot) => {
                let start = self.span().start;
                self.parse_record(Vec::new(), start)
            }
            _ => Err(self.error_here("an expression")),
        }
    }

    /// True when the source token right after `open` starts on a new line.
    /// A token that can only begin another element here: the previous element is complete,
    /// so a name, literal or bracket after it means a missing `,`.
    fn starts_element(&self) -> bool {
        matches!(
            self.peek(),
            Tok::Ident(_)
                | Tok::Int(_)
                | Tok::Float(..)
                | Tok::Decimal(_)
                | Tok::Str(_)
                | Tok::Tagged(..)
                | Tok::LBrack
                | Tok::LParen
                | Tok::Kw(Kw::True | Kw::False | Kw::None | Kw::SelfLower | Kw::SelfUpper | Kw::Not)
        )
    }

    /// One error with an auto-applicable fix; parsing goes on as if the `,` were there.
    fn missing_comma(&mut self, between: &str) {
        let prev = self.prev_span();
        let t = self.peek_tok().clone();
        let at = Span::new(self.file, prev.end, prev.end);
        self.diags.push(
            Diagnostic::error("E0010", t.span, format!("expected `,` between {between}, found {}", t.tok.describe()))
                .fix(Fix::new("Insert `,`", vec![Edit { span: at, replacement: ",".into() }])),
        );
    }

    fn source_has_newline_after(&self, _open: Span) -> bool {
        false
    }

    fn parse_if(&mut self) -> PResult<Expr> {
        let start = self.bump().span;
        let cond = if self.eat_kw(Kw::Let) {
            let pat = self.parse_pattern()?;
            self.expect(Tok::Eq, "`=`")?;
            let value = self.parse_expr_ns();
            IfCond::Let { pat, value: Box::new(value) }
        } else {
            IfCond::Expr(Box::new(self.parse_expr_ns()))
        };
        let then_block = self.parse_block()?;
        let mut span = start.to(then_block.span);
        self.continue_line_with(|t| matches!(t, Tok::Kw(Kw::Else)));
        let else_expr = if self.eat_kw(Kw::Else) {
            if self.at_kw(Kw::If) {
                let e = self.parse_if()?;
                span = span.to(e.span);
                Some(Box::new(e))
            } else {
                let b = self.parse_block()?;
                let bs = b.span;
                span = span.to(bs);
                Some(Box::new(self.mk(ExprKind::Block(b), bs)))
            }
        } else {
            None
        };
        Ok(self.mk(ExprKind::If { cond, then_block, else_expr }, span))
    }

    fn parse_match(&mut self) -> PResult<Expr> {
        let start = self.bump().span;
        let scrutinee = self.parse_expr_ns();
        self.expect(Tok::LBrace, "`{`")?;
        let saved = self.no_struct;
        self.no_struct = false;
        self.skip_nl();
        let mut arms = Vec::new();
        while !self.at(&Tok::RBrace) && !self.at(&Tok::Eof) {
            let astart = self.span();
            let pat = match self.parse_pattern() {
                Ok(p) => p,
                Err(Bail) => {
                    self.recover_stmt();
                    self.skip_nl();
                    continue;
                }
            };
            let guard = if self.eat_kw(Kw::If) { Some(self.parse_expr_ns()) } else { None };
            if self.expect(Tok::FatArrow, "`=>`").is_err() {
                self.recover_stmt();
                self.skip_nl();
                continue;
            }
            self.skip_nl();
            let body = if self.at(&Tok::LBrace) {
                let b = self.parse_block()?;
                let bs = b.span;
                self.mk(ExprKind::Block(b), bs)
            } else if matches!(self.peek(), Tok::Kw(Kw::Return | Kw::Break | Kw::Continue | Kw::For | Kw::While | Kw::Loop)) {
                // `_ => return Err(e)` (as in Rust) is the block `{ return Err(e) }`; so is
                // `Item(id) => for k in [id] key k { ... }`.
                let st = self.parse_stmt()?;
                let ss = st.span;
                self.mk(ExprKind::Block(Block { stmts: vec![st], span: ss }), ss)
            } else {
                self.parse_expr_or_assign()
            };
            let span = astart.to(body.span);
            arms.push(Arm { pat, guard, body, span });
            if !self.eat(&Tok::Comma) && !self.is_nl() && !self.at(&Tok::RBrace) {
                let _ = self.error_here("newline, `,` or `}` after match arm");
                self.recover_stmt();
            }
            self.skip_nl();
        }
        self.no_struct = saved;
        self.expect(Tok::RBrace, "`}`")?;
        let span = start.to(self.prev_span());
        Ok(self.mk(ExprKind::Match { scrutinee: Box::new(scrutinee), arms }, span))
    }

    fn parse_lambda(&mut self) -> PResult<Expr> {
        let start = self.span();
        let mut params = Vec::new();
        let empty_pipes = self.eat(&Tok::PipePipe);
        if !empty_pipes {
            self.expect(Tok::Pipe, "`|`")?;
            let saved = self.no_union;
            self.no_union = true;
            while !self.at(&Tok::Pipe) {
                let pstart = self.span();
                let mut pat = None;
                let name = match self.peek().clone() {
                    Tok::Ident(s) if s == "_" => {
                        self.bump();
                        None
                    }
                    // `|(k, v)| ...` takes a tuple apart, as in Rust.
                    Tok::LParen => {
                        pat = Some(self.parse_let_pat()?);
                        None
                    }
                    _ => Some(self.expect_ident("parameter name")?),
                };
                let ty = if self.eat(&Tok::Colon) { Some(self.parse_type()?) } else { None };
                params.push(LParam { name, pat, ty, span: pstart.to(self.prev_span()) });
                if !self.eat(&Tok::Comma) {
                    break;
                }
            }
            self.no_union = saved;
            self.expect(Tok::Pipe, "`|`")?;
        }
        let ret = if self.eat(&Tok::Arrow) { Some(self.parse_opt_type()?) } else { None };
        let body = if self.at(&Tok::LBrace) {
            let b = self.parse_block()?;
            let bs = b.span;
            self.mk(ExprKind::Block(b), bs)
        } else {
            self.parse_expr_or_assign()
        };
        let span = start.to(body.span);
        Ok(self.mk(ExprKind::Lambda { params, ret, body: Box::new(body), empty_pipes }, span))
    }

    // ------------------------------------------------------------ patterns

    fn parse_pattern(&mut self) -> PResult<Pattern> {
        let first = self.parse_single_pattern()?;
        if !self.at(&Tok::Pipe) && !self.at_kw(Kw::Or) {
            return Ok(first);
        }
        let mut alts = vec![first];
        loop {
            if self.at_kw(Kw::Or) {
                // `"a" or "b" =>`: patterns are joined with `|`, as in Rust.
                let sp = self.bump().span;
                self.diags.push(
                    Diagnostic::error("E0010", sp, "patterns are joined with `|`: `\"GET\" | \"HEAD\" =>`")
                        .fix(Fix::new("Replace `or` with `|`", vec![Edit { span: sp, replacement: "|".into() }])),
                );
            } else if !self.eat(&Tok::Pipe) {
                break;
            }
            alts.push(self.parse_single_pattern()?);
        }
        let span = alts[0].span.to(alts.last().unwrap().span);
        Ok(Pattern { kind: PatKind::Or(alts), span })
    }

    fn parse_pat_args(&mut self) -> PResult<Vec<PatArg>> {
        self.expect(Tok::LParen, "`(`")?;
        let mut args = Vec::new();
        while !self.at(&Tok::RParen) {
            let name = if self.is_name_tok() && matches!(self.peek_n(1), Tok::Colon) {
                let n = self.expect_name("field name")?;
                self.bump();
                Some(n)
            } else {
                None
            };
            let pat = self.parse_pattern()?;
            args.push(PatArg { name, pat });
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(Tok::RParen, "`)`")?;
        Ok(args)
    }

    fn parse_single_pattern(&mut self) -> PResult<Pattern> {
        let t = self.peek_tok().clone();
        let start = t.span;
        let kind = match t.tok {
            Tok::Ident(ref s) if s == "_" => {
                self.bump();
                PatKind::Wild
            }
            Tok::Ident(_) => {
                let path = self.parse_path()?;
                let last_pascal = is_pascal(&path.last().unwrap().name);
                if path.len() == 1 && !last_pascal {
                    PatKind::Bind(path.into_iter().next().unwrap())
                } else {
                    let args = if self.at(&Tok::LParen) { Some(self.parse_pat_args()?) } else { None };
                    PatKind::Variant { path, implicit: false, args }
                }
            }
            Tok::Dot => {
                self.bump();
                let name = self.expect_ident("variant name")?;
                let args = if self.at(&Tok::LParen) { Some(self.parse_pat_args()?) } else { None };
                PatKind::Variant { path: vec![name], implicit: true, args }
            }
            Tok::Kw(Kw::None) => {
                self.bump();
                PatKind::NoneLit
            }
            Tok::Kw(Kw::True) => {
                self.bump();
                PatKind::Bool(true)
            }
            Tok::Kw(Kw::False) => {
                self.bump();
                PatKind::Bool(false)
            }
            Tok::Int(v) => {
                self.bump();
                PatKind::Int(v)
            }
            Tok::Float(v, s) => {
                self.bump();
                PatKind::Float(v, s)
            }
            Tok::Minus => {
                self.bump();
                match self.peek().clone() {
                    Tok::Int(v) => {
                        self.bump();
                        PatKind::Int(v.wrapping_neg())
                    }
                    Tok::Float(v, s) => {
                        self.bump();
                        PatKind::Float(-v, format!("-{s}"))
                    }
                    _ => return Err(self.error_here("a number")),
                }
            }
            Tok::Str(parts) => {
                self.bump();
                if parts.iter().any(|p| matches!(p, StrPart::Interp(..))) {
                    self.diags.push(Diagnostic::error("E2022", start, "string patterns cannot contain interpolation"));
                }
                PatKind::Str(parts.iter().map(|p| if let StrPart::Text(t) = p { t.clone() } else { String::new() }).collect())
            }
            Tok::LParen => {
                self.bump();
                let mut ps = Vec::new();
                while !self.at(&Tok::RParen) {
                    ps.push(self.parse_pattern()?);
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(Tok::RParen, "`)`")?;
                if ps.len() == 1 {
                    let mut p = ps.pop().unwrap();
                    p.span = start.to(self.prev_span());
                    return Ok(p);
                }
                PatKind::Tuple(ps)
            }
            _ => return Err(self.error_here("a pattern")),
        };
        Ok(Pattern { kind, span: start.to(self.prev_span()) })
    }
}

fn is_place(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Name(_) | ExprKind::SelfVal => true,
        ExprKind::Field { base, optional: false, .. } => is_place(base),
        ExprKind::Index { base, .. } => is_place(base),
        _ => false,
    }
}

fn expr_to_path(e: &Expr) -> Option<Vec<Ident>> {
    match &e.kind {
        ExprKind::Name(i) => Some(vec![i.clone()]),
        ExprKind::Field { base, name, optional: false } => {
            let mut p = expr_to_path(base)?;
            p.push(name.clone());
            Some(p)
        }
        _ => None,
    }
}

#[allow(dead_code)]
fn describe(t: &Tok) -> &'static str {
    punct_str(t)
}

/// The names a pattern binds, in order.
fn pat_binds(p: &Pattern, out: &mut Vec<Ident>) {
    match &p.kind {
        PatKind::Bind(id) => out.push(id.clone()),
        PatKind::Tuple(ps) | PatKind::Or(ps) => ps.iter().for_each(|x| pat_binds(x, out)),
        PatKind::Variant { args: Some(args), .. } => args.iter().for_each(|a| pat_binds(&a.pat, out)),
        _ => {}
    }
}
