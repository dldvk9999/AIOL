//! Semantic types.

use std::collections::BTreeSet;
use std::fmt;

pub type AdtId = u32;
pub type FnId = u32;
pub type ModId = u32;
pub type LocalId = u32;
pub type ConstId = u32;

#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Ty {
    Int,
    Float,
    Bool,
    Str,
    Bytes,
    Decimal,
    Unit,
    Never,
    Opt(Box<Ty>),
    Result(Box<Ty>, Box<Ty>),
    List(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Set(Box<Ty>),
    Tuple(Vec<Ty>),
    Fn(Vec<Ty>, Box<Ty>),
    Adt(AdtId, Vec<Ty>),
    Union(Vec<Ty>),
    /// Generic parameter (index into the item's generic list).
    Param(u32),
    /// Inference variable.
    Var(u32),
    Error,
}

impl Ty {
    pub fn opt(t: Ty) -> Ty {
        Ty::Opt(Box::new(t))
    }
    pub fn list(t: Ty) -> Ty {
        Ty::List(Box::new(t))
    }
    pub fn result(t: Ty, e: Ty) -> Ty {
        Ty::Result(Box::new(t), Box::new(e))
    }
    pub fn is_error(&self) -> bool {
        matches!(self, Ty::Error)
    }
    pub fn is_numeric(&self) -> bool {
        matches!(self, Ty::Int | Ty::Float)
    }

    /// Replace `Param(i)` with `args[i]`.
    pub fn subst(&self, args: &[Ty]) -> Ty {
        if args.is_empty() {
            return self.clone();
        }
        self.map(&|t| match t {
            Ty::Param(i) => args.get(*i as usize).cloned(),
            _ => None,
        })
    }

    pub fn map(&self, f: &dyn Fn(&Ty) -> Option<Ty>) -> Ty {
        if let Some(t) = f(self) {
            return t;
        }
        match self {
            Ty::Opt(t) => Ty::Opt(Box::new(t.map(f))),
            Ty::Result(a, b) => Ty::Result(Box::new(a.map(f)), Box::new(b.map(f))),
            Ty::List(t) => Ty::List(Box::new(t.map(f))),
            Ty::Map(a, b) => Ty::Map(Box::new(a.map(f)), Box::new(b.map(f))),
            Ty::Set(t) => Ty::Set(Box::new(t.map(f))),
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| t.map(f)).collect()),
            Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(|t| t.map(f)).collect(), Box::new(r.map(f))),
            Ty::Adt(id, args) => Ty::Adt(*id, args.iter().map(|t| t.map(f)).collect()),
            Ty::Union(ts) => Ty::union(ts.iter().map(|t| t.map(f)).collect()),
            other => other.clone(),
        }
    }

    pub fn any(&self, f: &dyn Fn(&Ty) -> bool) -> bool {
        if f(self) {
            return true;
        }
        match self {
            Ty::Opt(t) | Ty::List(t) | Ty::Set(t) => t.any(f),
            Ty::Result(a, b) | Ty::Map(a, b) => a.any(f) || b.any(f),
            Ty::Tuple(ts) | Ty::Union(ts) | Ty::Adt(_, ts) => ts.iter().any(|t| t.any(f)),
            Ty::Fn(ps, r) => ps.iter().any(|t| t.any(f)) || r.any(f),
            _ => false,
        }
    }

    pub fn has_vars(&self) -> bool {
        self.any(&|t| matches!(t, Ty::Var(_)))
    }

    /// Canonical union: flattened, sorted, deduplicated. A single member collapses.
    pub fn union(members: Vec<Ty>) -> Ty {
        let mut set = BTreeSet::new();
        for m in members {
            match m {
                Ty::Union(inner) => set.extend(inner),
                other => {
                    set.insert(other);
                }
            }
        }
        let v: Vec<Ty> = set.into_iter().collect();
        if v.len() == 1 {
            v.into_iter().next().unwrap()
        } else {
            Ty::Union(v)
        }
    }

    pub fn union_members(&self) -> Vec<Ty> {
        match self {
            Ty::Union(ts) => ts.clone(),
            t => vec![t.clone()],
        }
    }
}

/// Names for display; ADT names are resolved by the program.
pub struct TyDisplay<'a> {
    pub ty: &'a Ty,
    pub adt_name: &'a dyn Fn(AdtId) -> String,
    pub param_name: &'a dyn Fn(u32) -> String,
}

impl fmt::Display for TyDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sub = |t: &Ty| TyDisplay { ty: t, adt_name: self.adt_name, param_name: self.param_name }.to_string();
        let list = |ts: &[Ty]| ts.iter().map(|t| sub(t)).collect::<Vec<_>>().join(", ");
        match self.ty {
            Ty::Int => write!(f, "Int"),
            Ty::Float => write!(f, "Float"),
            Ty::Bool => write!(f, "Bool"),
            Ty::Str => write!(f, "Str"),
            Ty::Bytes => write!(f, "Bytes"),
            Ty::Decimal => write!(f, "Decimal"),
            Ty::Unit => write!(f, "()"),
            Ty::Never => write!(f, "Never"),
            Ty::Opt(t) => write!(f, "{}?", sub(t)),
            Ty::Result(a, b) => write!(f, "Result<{}, {}>", sub(a), sub(b)),
            Ty::List(t) => write!(f, "List<{}>", sub(t)),
            Ty::Map(a, b) => write!(f, "Map<{}, {}>", sub(a), sub(b)),
            Ty::Set(t) => write!(f, "Set<{}>", sub(t)),
            Ty::Tuple(ts) => write!(f, "({})", list(ts)),
            Ty::Fn(ps, r) => write!(f, "fn({}) -> {}", list(ps), sub(r)),
            Ty::Adt(id, args) => {
                if args.is_empty() {
                    write!(f, "{}", (self.adt_name)(*id))
                } else {
                    write!(f, "{}<{}>", (self.adt_name)(*id), list(args))
                }
            }
            Ty::Union(ts) => write!(f, "{}", ts.iter().map(|t| sub(t)).collect::<Vec<_>>().join(" | ")),
            Ty::Param(i) => write!(f, "{}", (self.param_name)(*i)),
            Ty::Var(_) => write!(f, "_"),
            Ty::Error => write!(f, "{{error}}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct GenericDef {
    pub name: String,
    pub bounds: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ParamDef {
    pub name: String,
    pub ty: Ty,
    pub is_mut: bool,
    pub has_default: bool,
}

#[derive(Clone, Debug)]
pub struct FnSig {
    /// Impl generics first, then the function's own.
    pub generics: Vec<GenericDef>,
    pub self_param: Option<bool /* mut */>,
    pub params: Vec<ParamDef>,
    pub ret: Ty,
}

pub const BUILTIN_EFFECTS: &[&str] = &[
    "io",
    "fs",
    "net",
    "serve",
    "time",
    "rand",
    "env",
    "proc",
    "storage",
    "ui",
    "device.camera",
    "device.location",
    "device.notify",
    "device.mic",
    "ffi",
];

/// Effects that may suspend (become async on the web target).
pub const SUSPENDING_EFFECTS: &[&str] = &["fs", "net", "serve", "time", "storage", "proc", "device.camera", "device.location", "device.notify", "device.mic"];
