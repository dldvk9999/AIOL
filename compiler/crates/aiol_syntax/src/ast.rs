//! Abstract syntax tree. Every expression carries a unique `ExprId` so later
//! passes can store types and resolutions in side tables.

use crate::token::Comment;
use aiol_diag::{FileId, Span};

pub type ExprId = u32;

#[derive(Clone, Debug, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct File {
    pub file: FileId,
    pub items: Vec<Item>,
    pub comments: Vec<Comment>,
    /// `{name}` written as literal text in strings (see `LexResult::literal_braces`).
    pub literal_braces: Vec<(Span, String)>,
}

#[derive(Clone, Debug)]
pub struct Attr {
    pub name: Ident,
    pub args: Vec<Ident>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub kind: ItemKind,
    pub span: Span,
    pub is_pub: bool,
    pub attrs: Vec<Attr>,
    pub doc: Option<String>,
}

impl Item {
    pub fn name(&self) -> Option<&Ident> {
        match &self.kind {
            ItemKind::Fn(f) => Some(&f.sig.name),
            ItemKind::Type(t) => Some(&t.name),
            ItemKind::Enum(e) => Some(&e.name),
            ItemKind::Interface(i) => Some(&i.name),
            ItemKind::Const(c) => Some(&c.name),
            ItemKind::View(v) => Some(&v.sig.name),
            ItemKind::Actor(a) => Some(&a.name),
            ItemKind::Extern(e) => Some(&e.sig.name),
            ItemKind::Use(_) | ItemKind::Impl(_) | ItemKind::Test(_) => None,
        }
    }
    pub fn has_attr(&self, name: &str) -> bool {
        self.attrs.iter().any(|a| a.name.name == name)
    }
}

#[derive(Clone, Debug)]
pub enum ItemKind {
    Use(UseDecl),
    Fn(FnDecl),
    Type(TypeDecl),
    Enum(EnumDecl),
    Interface(InterfaceDecl),
    Impl(ImplDecl),
    Const(ConstDecl),
    View(ViewDecl),
    Actor(ActorDecl),
    Extern(ExternDecl),
    Test(TestDecl),
}

#[derive(Clone, Debug)]
pub struct UseDecl {
    pub path: Vec<Ident>,
    pub items: Option<Vec<Ident>>,
}

#[derive(Clone, Debug)]
pub struct GenericParam {
    pub name: Ident,
    pub bounds: Vec<Vec<Ident>>,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub is_mut: bool,
    pub is_self: bool,
    pub name: Ident,
    pub ty: Option<TypeExpr>,
    pub default: Option<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct EffectRef {
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct FnSig {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub params: Vec<Param>,
    pub ret: Option<TypeExpr>,
    /// `None` when there is no `uses` clause.
    pub effects: Option<Vec<EffectRef>>,
    pub requires: Vec<Expr>,
    pub ensures: Vec<Expr>,
    /// Offset just after `)` or the return type: where `uses ...` is inserted.
    pub insert_effects_at: u32,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct FnDecl {
    pub sig: FnSig,
    pub body: Block,
}

#[derive(Clone, Debug)]
pub struct TypeDecl {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub body: TypeBody,
    pub where_clause: Option<Expr>,
}

#[derive(Clone, Debug)]
pub enum TypeBody {
    Record(Vec<FieldDecl>, bool /* multiline */),
    Alias(TypeExpr),
}

#[derive(Clone, Debug)]
pub struct FieldDecl {
    pub name: Ident,
    pub ty: TypeExpr,
    pub default: Option<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct EnumDecl {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub variants: Vec<VariantDecl>,
    pub multiline: bool,
}

#[derive(Clone, Debug)]
pub struct VariantDecl {
    pub name: Ident,
    pub fields: Option<Vec<VariantField>>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct VariantField {
    pub name: Option<Ident>,
    pub ty: TypeExpr,
}

#[derive(Clone, Debug)]
pub struct InterfaceDecl {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub methods: Vec<(FnSig, Option<Block>)>,
}

#[derive(Clone, Debug)]
pub struct ImplDecl {
    pub generics: Vec<GenericParam>,
    pub interface: Option<Vec<Ident>>,
    pub target: TypeExpr,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug)]
pub struct ConstDecl {
    pub name: Ident,
    pub ty: TypeExpr,
    pub value: Expr,
}

#[derive(Clone, Debug)]
pub struct ViewDecl {
    /// A view is a function with no return type and the implicit `ui` effect: `sig.ret` is
    /// always `None`, and it has no generics or contracts.
    pub sig: FnSig,
    pub body: Block,
}

#[derive(Clone, Debug)]
pub struct ActorDecl {
    pub name: Ident,
    pub fields: Vec<(Ident, TypeExpr, Expr)>,
    pub methods: Vec<Item>,
}

#[derive(Clone, Debug)]
pub struct ExternDecl {
    pub abi: String,
    pub sig: FnSig,
    /// `extern "aiol" view Text(...)`: a widget the runtime draws.
    pub view: bool,
}

#[derive(Clone, Debug)]
pub struct TestDecl {
    pub name: String,
    pub name_span: Span,
    pub params: Vec<Param>,
    pub body: Block,
}

// ---------------------------------------------------------------- types

#[derive(Clone, Debug)]
pub struct TypeExpr {
    pub kind: TypeExprKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum TypeExprKind {
    Path { path: Vec<Ident>, args: Vec<TypeExpr> },
    Optional(Box<TypeExpr>),
    /// Empty = unit `()`.
    Tuple(Vec<TypeExpr>),
    Fn { params: Vec<TypeExpr>, ret: Option<Box<TypeExpr>> },
    Union(Vec<TypeExpr>),
    Any(Vec<Ident>),
    Error,
}

// ---------------------------------------------------------------- statements

#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum LetPat {
    Name(Ident),
    Wild(Span),
    Tuple(Vec<LetPat>, Span),
}

impl LetPat {
    pub fn span(&self) -> Span {
        match self {
            LetPat::Name(i) => i.span,
            LetPat::Wild(s) | LetPat::Tuple(_, s) => *s,
        }
    }
    pub fn names(&self) -> Vec<&Ident> {
        let mut out = Vec::new();
        fn go<'a>(p: &'a LetPat, out: &mut Vec<&'a Ident>) {
            match p {
                LetPat::Name(i) => out.push(i),
                LetPat::Wild(_) => {}
                LetPat::Tuple(ps, _) => ps.iter().for_each(|p| go(p, out)),
            }
        }
        go(self, &mut out);
        out
    }
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    /// `sugar` is the pattern of `let Num(n) = v else { ... }` as written; the parser lowers it
    /// to `let (n, _) = match v { Num(n) => Some((n, true))  _ => none } else { ... }` (in
    /// `pat`/`value`) and the formatter prints the written form back.
    Let { pat: LetPat, ty: Option<TypeExpr>, value: Expr, else_block: Option<Block>, sugar: Option<Box<Pattern>> },
    /// `var x = value`; `var x = opt else { ... }` unwraps an optional as `let` does.
    Var { name: Ident, ty: Option<TypeExpr>, value: Expr, else_block: Option<Block> },
    Expr(Expr),
    Return(Option<Expr>),
    Break,
    Continue,
    For { pat: LetPat, iter: Expr, key: Option<Expr>, body: Block },
    /// `while cond { }` or `while let pat = value { }`.
    While { cond: IfCond, body: Block },
    Loop(Block),
    With { effect: Ident, provider: Expr, body: Block },
    Expect(Expr),
    Fn(FnDecl),
    State { name: Ident, ty: Option<TypeExpr>, value: Expr },
    Task { deps: Vec<Expr>, body: Block },
    /// Parse error placeholder.
    Error,
}

// ---------------------------------------------------------------- expressions

#[derive(Clone, Debug)]
pub struct Expr {
    pub id: ExprId,
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StrSeg {
    Text(String),
    Expr(Expr),
}

impl PartialEq for Expr {
    fn eq(&self, other: &Expr) -> bool {
        self.id == other.id
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Coalesce,
}

impl BinOp {
    pub fn as_str(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "and",
            BinOp::Or => "or",
            BinOp::Coalesce => "??",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

impl AssignOp {
    pub fn as_str(self) -> &'static str {
        match self {
            AssignOp::Set => "=",
            AssignOp::Add => "+=",
            AssignOp::Sub => "-=",
            AssignOp::Mul => "*=",
            AssignOp::Div => "/=",
            AssignOp::Rem => "%=",
        }
    }
    pub fn bin_op(self) -> Option<BinOp> {
        match self {
            AssignOp::Set => None,
            AssignOp::Add => Some(BinOp::Add),
            AssignOp::Sub => Some(BinOp::Sub),
            AssignOp::Mul => Some(BinOp::Mul),
            AssignOp::Div => Some(BinOp::Div),
            AssignOp::Rem => Some(BinOp::Rem),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgMode {
    Normal,
    Mut,
    Bind,
}

#[derive(Clone, Debug)]
pub struct Arg {
    pub name: Option<Ident>,
    pub mode: ArgMode,
    pub value: Expr,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum FieldInit {
    Field { name: Ident, value: Expr },
    Punned(Ident),
    Spread(Expr),
}

#[derive(Clone, Debug)]
pub struct Arm {
    pub pat: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct LParam {
    pub name: Option<Ident>,
    /// `|(k, v)| ...`: a tuple taken apart (then `name` is `None`).
    pub pat: Option<LetPat>,
    pub ty: Option<TypeExpr>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum IfCond {
    Expr(Box<Expr>),
    Let { pat: Pattern, value: Box<Expr> },
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Int(i64),
    Float(f64, String),
    Decimal(String),
    Bool(bool),
    NoneLit,
    SelfVal,
    Str(Vec<StrSeg>),
    Tagged { tag: Ident, parts: Vec<StrSeg> },
    Name(Ident),
    /// `.Active` — enum member resolved from the expected type.
    ImplicitMember(Ident),
    Field { base: Box<Expr>, name: Ident, optional: bool },
    /// `f(x)`; `type_args` holds explicit type arguments as in `json.decode<Store>(text)`.
    Call { callee: Box<Expr>, type_args: Vec<TypeExpr>, args: Vec<Arg>, trailing: Option<Box<Expr>>, multiline: bool },
    Index { base: Box<Expr>, index: Box<Expr> },
    Try(Box<Expr>),
    Unary { op: UnOp, expr: Box<Expr> },
    Binary { op: BinOp, lhs: Box<Expr>, rhs: Box<Expr> },
    Is { expr: Box<Expr>, pat: Box<Pattern> },
    Range { lo: Box<Expr>, hi: Box<Expr>, inclusive: bool },
    Paren(Box<Expr>),
    /// Empty = unit `()`.
    Tuple(Vec<Expr>),
    List(Vec<Expr>, bool /* multiline */),
    Map(Vec<(Expr, Expr)>, bool),
    Record { path: Vec<Ident>, fields: Vec<FieldInit>, multiline: bool },
    If { cond: IfCond, then_block: Block, else_expr: Option<Box<Expr>> },
    Match { scrutinee: Box<Expr>, arms: Vec<Arm> },
    Lambda { params: Vec<LParam>, ret: Option<TypeExpr>, body: Box<Expr>, empty_pipes: bool },
    Block(Block),
    Scope(Block),
    Spawn(Box<Expr>),
    Assign { target: Box<Expr>, op: AssignOp, value: Box<Expr> },
    Error,
}

// ---------------------------------------------------------------- patterns

#[derive(Clone, Debug)]
pub struct Pattern {
    pub kind: PatKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct PatArg {
    pub name: Option<Ident>,
    pub pat: Pattern,
}

#[derive(Clone, Debug)]
pub enum PatKind {
    Wild,
    Bind(Ident),
    NoneLit,
    Int(i64),
    Float(f64, String),
    Str(String),
    Bool(bool),
    /// `Circle(r)`, `Shape.Circle(r)`, `.Circle(r)`, `Ok(v)`, `All`.
    Variant { path: Vec<Ident>, implicit: bool, args: Option<Vec<PatArg>> },
    Tuple(Vec<Pattern>),
    Or(Vec<Pattern>),
}

pub fn is_pascal(name: &str) -> bool {
    name.chars().next().map_or(false, |c| c.is_uppercase())
}
