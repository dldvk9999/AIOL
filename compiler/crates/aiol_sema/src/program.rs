//! The checked program: definitions plus side tables keyed by expression id
//! and binding span. Lowering reads the AST together with these tables.

use crate::ty::*;
use aiol_diag::Span;
use aiol_syntax::ast::{self, ExprId};
use std::collections::{BTreeSet, HashMap};

pub struct Module {
    pub name: String,
    pub file: ast::File,
    pub is_std: bool,
}

#[derive(Clone, Debug)]
pub struct FieldDef {
    pub name: String,
    pub ty: Ty,
    /// (module, item index, field index) — default value expression.
    pub default: Option<ExprId>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct VariantDef {
    pub name: String,
    pub fields: Vec<(Option<String>, Ty)>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum AdtKind {
    Record(Vec<FieldDef>),
    Enum(Vec<VariantDef>),
    Opaque,
    /// `type Email = Str where pred`: base type and the predicate's expression id.
    Refined { base: Ty, pred: Option<ExprId> },
}

#[derive(Clone, Debug)]
pub struct AdtDef {
    pub id: AdtId,
    pub name: String,
    pub qual: String,
    pub module: ModId,
    pub generics: Vec<GenericDef>,
    pub kind: AdtKind,
    pub derives: Vec<String>,
    pub is_pub: bool,
    pub span: Span,
}

impl AdtDef {
    pub fn fields(&self) -> &[FieldDef] {
        match &self.kind {
            AdtKind::Record(f) => f,
            _ => &[],
        }
    }
    pub fn variants(&self) -> &[VariantDef] {
        match &self.kind {
            AdtKind::Enum(v) => v,
            _ => &[],
        }
    }
    pub fn is_enum(&self) -> bool {
        matches!(self.kind, AdtKind::Enum(_))
    }
}

/// Where a function's AST lives.
#[derive(Clone, Copy, Debug)]
pub enum DeclRef {
    /// module, item index
    Item(ModId, usize),
    /// module, impl item index, method index within the impl
    ImplItem(ModId, usize, usize),
    /// module, interface item index, method index (default method), impl item index of the implementing impl
    InterfaceDefault(ModId, usize, usize),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
    Int,
    Float,
    Decimal,
    Bool,
    Str,
    Bytes,
    List,
    Map,
    Set,
    Opt,
    Result,
    Adt(AdtId),
}

#[derive(Clone, Debug)]
pub struct FnDef {
    pub id: FnId,
    pub name: String,
    /// `app.weather.fetch`, `Str.trim`, `app.model.User.display`
    pub qual: String,
    pub module: ModId,
    pub owner: Option<Owner>,
    pub abi: Option<String>,
    pub is_pub: bool,
    pub sig: FnSig,
    pub decl: DeclRef,
    pub span: Span,
    pub name_span: Span,
    pub declared_effects: Option<Vec<(String, Span)>>,
    pub insert_effects_at: u32,
    pub has_ret_annotation: bool,
    /// `@reflect`: the runtime receives type descriptors for every generic parameter.
    pub reflect: bool,
    /// For methods: the receiver type as written in the `impl` (in terms of the generics).
    pub self_ty: Option<Ty>,
    pub default_exprs: Vec<Option<ExprId>>,
    /// Generics the function declares itself (`sig.generics` starts with those of its `impl`).
    pub own_generics: usize,
    /// A `view` (or an `extern "aiol" view` widget): draws UI, returns nothing, has the implicit
    /// `ui` effect, and its arguments are re-read when the state they use changes.
    pub is_view: bool,
    // ---- computed by checking ----
    pub direct_effects: Vec<(String, Span)>,
    pub calls: Vec<(FnId, Span)>,
    pub indirect_calls: bool,
    /// The body had errors, so its effects may be under-reported.
    pub body_has_errors: bool,
    pub effects: BTreeSet<String>,
    pub may_suspend: bool,
    pub checked: bool,
}

#[derive(Clone, Debug)]
pub struct ConstDef {
    pub id: ConstId,
    pub name: String,
    pub qual: String,
    pub module: ModId,
    pub ty: Ty,
    pub value: ExprId,
    pub item: usize,
    pub is_pub: bool,
}

#[derive(Clone, Debug)]
pub struct TestDef {
    pub name: String,
    pub module: ModId,
    pub item: usize,
    pub span: Span,
    pub direct_effects: Vec<(String, Span)>,
    pub calls: Vec<(FnId, Span)>,
    pub may_suspend: bool,
    pub params: Vec<(LocalId, Ty)>,
    pub effects: BTreeSet<String>,
}

#[derive(Clone, Debug)]
pub struct LocalDef {
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub span: Span,
    /// Lambda nesting depth where it was declared.
    pub depth: u32,
}

/// What a name expression refers to.
#[derive(Clone, Debug)]
pub enum Res {
    Local(LocalId),
    Fn(FnId, Vec<Ty>),
    Const(ConstId),
    Module(ModId),
    Type(Ty),
    /// A unit enum variant used as a value: `Filter.All`, `.All`.
    Variant(AdtId, u32, Vec<Ty>),
    /// The receiver `self`.
    SelfVal,
}

#[derive(Clone, Debug)]
pub enum Callee {
    Fn(FnId, Vec<Ty>),
    /// Method call: function, type args, receiver expression is the callee's base.
    Method(FnId, Vec<Ty>),
    Variant(AdtId, u32, Vec<Ty>),
    Ok,
    Err,
    /// `Email.parse(s)` for refined types.
    RefinedParse(AdtId),
    /// Calling a closure value (the callee expression).
    Closure,
    Panic,
    Assert,
    /// `Some(x)`: `x` lifted to `T?` (the same value at run time).
    Some,
    /// `panics(|| ...)` in tests.
    Panics,
}

#[derive(Clone, Debug)]
pub enum ArgSlot {
    /// Index into the call's argument list.
    Given(usize),
    /// Use the parameter's default value.
    Default(usize),
}

#[derive(Clone, Debug)]
pub struct CallInfo {
    pub callee: Callee,
    pub args: Vec<ArgSlot>,
    /// Parameter types after substitution (excluding self).
    pub param_tys: Vec<Ty>,
    pub mut_params: Vec<bool>,
    /// True when the receiver is passed as `mut self`.
    pub mut_self: bool,
}

#[derive(Clone, Debug)]
pub enum PatRes {
    /// Enum variant (adt, variant index).
    Variant(AdtId, u32),
    Ok,
    Err,
    /// The pattern applies to the inner value of an optional (implicitly "some").
    SomeInner,
}

#[derive(Default)]
pub struct Tables {
    pub expr_ty: HashMap<ExprId, Ty>,
    pub res: HashMap<ExprId, Res>,
    pub calls: HashMap<ExprId, CallInfo>,
    /// Binding site span → local.
    pub bindings: HashMap<Span, LocalId>,
    /// Pattern span → resolution (variants), and the type the pattern was checked against.
    pub pats: HashMap<Span, PatRes>,
    pub pat_ty: HashMap<Span, Ty>,
    /// Lambda expression → captured locals.
    pub captures: HashMap<ExprId, Vec<LocalId>>,
    /// Lambda expression → may suspend (async on web).
    pub lambda_suspends: HashMap<ExprId, bool>,
    /// Field access → field index in the record.
    pub field_index: HashMap<ExprId, (AdtId, u32)>,
    /// Tuple field access → element index.
    pub tuple_index: HashMap<ExprId, u32>,
    /// Record literal → adt.
    pub record_adt: HashMap<ExprId, (AdtId, Vec<Ty>)>,
    pub locals: Vec<LocalDef>,
    /// Patterns (by span) that implicitly unwrap an optional scrutinee ("some").
    pub pat_unwrap: std::collections::HashSet<Span>,
    /// Punned record field `{ name }` (ident span) → local.
    pub punned: HashMap<Span, LocalId>,
    /// Locals that are read at least once.
    pub local_used: std::collections::HashSet<LocalId>,
    // ---- views ----
    /// `state` variables: reactive cells; closures may change them.
    pub state_locals: std::collections::HashSet<LocalId>,
    /// Trailing `{ ... }` blocks passed as a view's `content` (closures that draw).
    pub content_blocks: std::collections::HashSet<ExprId>,
    /// Argument values written `bind x`: passed as a `Binding` of state `x`.
    pub bind_args: std::collections::HashSet<ExprId>,
    /// `if`/`match` statements in a view that draw views: redrawn when their condition changes.
    pub ui_regions: std::collections::HashSet<ExprId>,
    /// Functions declared in a view's body (known in the whole body).
    pub view_fn_locals: std::collections::HashSet<LocalId>,
}

pub struct Program {
    pub modules: Vec<Module>,
    pub adts: Vec<AdtDef>,
    pub fns: Vec<FnDef>,
    pub consts: Vec<ConstDef>,
    pub tests: Vec<TestDef>,
    pub tables: Tables,
    pub methods: HashMap<(Owner, String), FnId>,
    /// Entry point of the package, if any.
    pub main: Option<FnId>,
    /// `main` is `view Main` (an app with a UI and no `fn main`).
    pub main_view: bool,
    /// Well-known std ADTs.
    pub known: Known,
}

#[derive(Default, Clone, Debug)]
pub struct Known {
    pub url: Option<AdtId>,
    pub net_provider: Option<AdtId>,
    pub validation_error: Option<AdtId>,
    pub parse_error: Option<AdtId>,
    /// `std.ui.Binding<T>`: what `bind x` passes.
    pub binding: Option<AdtId>,
}

impl Program {
    pub fn adt_name(&self, id: AdtId) -> String {
        self.adts[id as usize].name.clone()
    }

    pub fn show_ty(&self, t: &Ty) -> String {
        let an = |id: AdtId| self.adts[id as usize].name.clone();
        let pn = |i: u32| format!("T{i}");
        TyDisplay { ty: t, adt_name: &an, param_name: &pn }.to_string()
    }

    pub fn ty_of(&self, id: ExprId) -> Ty {
        self.tables.expr_ty.get(&id).cloned().unwrap_or(Ty::Error)
    }

    pub fn module_of_fn(&self, f: FnId) -> &Module {
        &self.modules[self.fns[f as usize].module as usize]
    }

    /// The AST of a function declaration with a body.
    pub fn fn_decl(&self, f: FnId) -> Option<(&ast::FnSig, Option<&ast::Block>)> {
        let def = &self.fns[f as usize];
        match def.decl {
            DeclRef::Item(m, i) => match &self.modules[m as usize].file.items[i].kind {
                ast::ItemKind::Fn(fd) => Some((&fd.sig, Some(&fd.body))),
                ast::ItemKind::Extern(e) => Some((&e.sig, None)),
                ast::ItemKind::View(vd) => Some((&vd.sig, Some(&vd.body))),
                _ => None,
            },
            DeclRef::ImplItem(m, i, j) => match &self.modules[m as usize].file.items[i].kind {
                ast::ItemKind::Impl(im) => match &im.items[j].kind {
                    ast::ItemKind::Fn(fd) => Some((&fd.sig, Some(&fd.body))),
                    ast::ItemKind::Extern(e) => Some((&e.sig, None)),
                    _ => None,
                },
                _ => None,
            },
            DeclRef::InterfaceDefault(m, i, j) => match &self.modules[m as usize].file.items[i].kind {
                ast::ItemKind::Interface(iface) => {
                    let (sig, body) = &iface.methods[j];
                    Some((sig, body.as_ref()))
                }
                _ => None,
            },
        }
    }

    pub fn test_decl(&self, t: &TestDef) -> &ast::TestDecl {
        match &self.modules[t.module as usize].file.items[t.item].kind {
            ast::ItemKind::Test(td) => td,
            _ => unreachable!(),
        }
    }

    pub fn const_decl(&self, c: &ConstDef) -> &ast::ConstDecl {
        match &self.modules[c.module as usize].file.items[c.item].kind {
            ast::ItemKind::Const(cd) => cd,
            _ => unreachable!(),
        }
    }

    /// Find any expression by id (slow; used for default values and refinement predicates).
    pub fn find_expr(&self, id: ExprId) -> Option<&ast::Expr> {
        for m in &self.modules {
            for item in &m.file.items {
                if let Some(e) = find_in_item(item, id) {
                    return Some(e);
                }
            }
        }
        None
    }
}

fn find_in_item(item: &ast::Item, id: ExprId) -> Option<&ast::Expr> {
    use ast::ItemKind::*;
    match &item.kind {
        Type(t) => {
            if let ast::TypeBody::Record(fields, _) = &t.body {
                for f in fields {
                    if let Some(d) = &f.default {
                        if d.id == id {
                            return Some(d);
                        }
                    }
                }
            }
            t.where_clause.as_ref().filter(|w| w.id == id)
        }
        Fn(f) => f.sig.params.iter().filter_map(|p| p.default.as_ref()).find(|d| d.id == id),
        Extern(e) => e.sig.params.iter().filter_map(|p| p.default.as_ref()).find(|d| d.id == id),
        Impl(im) => im.items.iter().find_map(|i| find_in_item(i, id)),
        Const(c) => Some(&c.value).filter(|v| v.id == id),
        _ => None,
    }
}
