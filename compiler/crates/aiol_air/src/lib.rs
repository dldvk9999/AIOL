//! AIR — the AIOL intermediate representation shared by the C and JS backends.
//!
//! AIR is statement-structured (no SSA): every function has a flat list of
//! variables and a tree of statements. Expressions are flattened into
//! `Set(var, Rv)` statements whose operands are variables or constants, so a
//! backend only needs a straightforward printer.

mod lower;
pub mod td;

pub use lower::lower;
pub use td::{Td, TdId};

use aiol_sema::{AdtId, Ty};

pub type VarId = u32;
pub type FnIdx = u32;

#[derive(Clone, Debug)]
pub struct Air {
    pub fns: Vec<AFn>,
    pub tests: Vec<ATest>,
    /// Lazily evaluated module constants: (display name, initializer fn).
    pub consts: Vec<(String, FnIdx)>,
    pub tds: Vec<Td>,
    pub main: Option<FnIdx>,
    /// The entry is `view Main`: the page mounts it (`--target web`).
    pub main_view: bool,
    /// `main` returns `Result<(), E>`; the runtime exits with code 1 on `Err`.
    pub main_returns_result: bool,
    /// Type descriptor of `main`'s error type, when it returns a Result.
    pub main_err_td: Option<TdId>,
    /// ADT names (for messages) indexed by AdtId.
    pub adt_names: Vec<String>,
    /// Record field names / variant info per ADT (JS objects use field names).
    pub adts: Vec<AdtInfo>,
    /// Where `fs` and `net` may reach, from `aiol.toml` (`None` = anywhere).
    pub policy: Policy,
}

/// `[capabilities.fs] read`/`write` and `[capabilities.net] hosts`: the runtime refuses the rest.
#[derive(Clone, Debug, Default)]
pub struct Policy {
    /// Folders (relative to the start directory, or absolute) that may be read.
    pub fs_read: Option<Vec<String>>,
    /// Folders that may be written (and read).
    pub fs_write: Option<Vec<String>>,
    /// Host names (`*.example.org` covers subdomains) that `std.http` may connect to.
    pub net_hosts: Option<Vec<String>>,
}

#[derive(Clone, Debug)]
pub struct AdtInfo {
    pub name: String,
    pub qual: String,
    /// Record fields, or empty.
    pub fields: Vec<String>,
    /// Enum variants: name and field names (`_0` for positional fields).
    pub variants: Vec<(String, Vec<String>)>,
    pub is_enum: bool,
}

#[derive(Clone, Debug)]
pub struct VarDef {
    pub name: String,
    pub ty: Ty,
}

#[derive(Clone, Debug)]
pub struct AFn {
    /// Unique mangled name.
    pub name: String,
    /// Human readable name (`app.weather.fetch`).
    pub display: String,
    pub params: Vec<VarId>,
    /// The first `n_caps` params are closure captures.
    pub n_caps: usize,
    pub vars: Vec<VarDef>,
    pub body: Vec<Stmt>,
    /// May suspend: async on the web target.
    pub is_async: bool,
    /// Drawing code (a region or list item, content, a view argument, a list or its keys): runs
    /// to the end without waiting. A view itself may wait (`state x = storage.load(..)`), and
    /// what it draws after that is dropped if its part of the page went away meanwhile.
    pub sync: bool,
    /// Has `mut` parameters: returns `(result, out1, ...)` as a tuple.
    pub has_outs: bool,
    /// Parameters the caller hands over (`mut self`, `mut` parameters): the call moves its
    /// reference in, so the value is not shared while the function changes it (a `mut self`
    /// method that pushes to a list field does not copy the list on the native backend).
    pub owned: Vec<VarId>,
}

#[derive(Clone, Debug)]
pub struct ATest {
    pub name: String,
    pub module: String,
    pub func: FnIdx,
    /// Property test parameters: their type descriptors.
    pub params: Vec<TdId>,
    pub is_async: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Operand {
    Var(VarId),
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Unit,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinK {
    IntAdd,
    IntSub,
    IntMul,
    IntDiv,
    IntRem,
    FltAdd,
    FltSub,
    FltMul,
    FltDiv,
    FltRem,
    StrAdd,
    BytesAdd,
    ListAdd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug)]
pub enum Rv {
    Use(Operand),
    /// Value-semantics copy of a mutable variable's container (JS: shallow
    /// copy; C: plain retain, mutation is copy-on-write).
    Copy(Operand),
    /// A uniquely owned shallow copy, about to be mutated in place.
    Unique(Operand),
    Not(Operand),
    Neg(Operand, bool /* float */),
    Bin(BinK, Operand, Operand),
    Cmp(CmpOp, Operand, Operand, TdId),
    Call(FnIdx, Vec<Operand>),
    CallExt { name: String, args: Vec<Operand>, tds: Vec<TdId>, awaits: bool, async_variant: bool },
    CallClosure(Operand, Vec<Operand>),
    /// Closure over a lifted function with captured values.
    Closure(FnIdx, Vec<Operand>),
    /// Closure wrapping a runtime function.
    ExtClosure { name: String, arity: usize, awaits: bool },
    Record(AdtId, Vec<Operand>),
    Variant(AdtId, u32, Vec<Operand>),
    Tuple(Vec<Operand>),
    List(Vec<Operand>),
    Map(Vec<(Operand, Operand)>),
    Ok(Operand),
    Err(Operand),
    Field(Operand, AdtId, u32),
    TupleGet(Operand, u32),
    VariantField(Operand, AdtId, u32, u32),
    /// Payload of `Ok`/`Err`.
    ResultVal(Operand),
    IsVariant(Operand, AdtId, u32),
    IsOk(Operand),
    IsNone(Operand),
    /// List element (panics when out of range).
    Index(Operand, Operand),
    /// Map lookup → `V?`.
    MapGet(Operand, Operand),
    Show(Operand, TdId),
    Concat(Vec<Operand>),
    /// URL literal: (part, percent-encode?)
    Url(Vec<(Operand, bool)>),
    Const(u32),
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Set(VarId, Rv),
    Eval(Rv),
    SetField(VarId, AdtId, u32, Operand),
    SetTuple(VarId, u32, Operand),
    SetIndex { var: VarId, index: Operand, value: Operand, is_map: bool },
    /// Mutating runtime method on a variable: `List_push(&var, ...)`.
    MutCall { name: String, recv: VarId, args: Vec<Operand>, dst: Option<VarId> },
    If(Operand, Vec<Stmt>, Vec<Stmt>),
    Loop(Vec<Stmt>),
    ForRange { var: VarId, lo: Operand, hi: Operand, inclusive: bool, body: Vec<Stmt> },
    ForEach { var: VarId, list: Operand, body: Vec<Stmt> },
    Break,
    Continue,
    Return(Operand),
    Panic(Operand),
    /// Test assertion failure: message and (source text, value, type) of sub-expressions.
    ExpectFail { msg: String, parts: Vec<(String, Operand, TdId)> },
    WithNet(Operand, Vec<Stmt>),
}

/// Mangle a qualified name into an identifier usable by every backend.
pub fn mangle(qual: &str) -> String {
    qual.replace('.', "_")
}
