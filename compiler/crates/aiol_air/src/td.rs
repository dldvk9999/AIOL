//! Runtime type descriptors. Show, equality, JSON and property-test
//! generators walk these. They are interned per program, and recursive types
//! refer back to themselves by id.

use aiol_sema::{AdtKind, Program, Ty};
use std::collections::HashMap;

pub type TdId = u32;

#[derive(Clone, Debug, PartialEq)]
pub enum Td {
    Int,
    Float,
    Bool,
    Str,
    Bytes,
    Decimal,
    Unit,
    /// Unknown statically (generic parameter): inspect the value.
    Dyn,
    Opt(TdId),
    List(TdId),
    Set(TdId),
    Map(TdId, TdId),
    Tuple(Vec<TdId>),
    Result(TdId, TdId),
    Fn,
    Record { adt: u32, name: String, fields: Vec<(String, TdId)> },
    Enum { adt: u32, name: String, variants: Vec<(String, Vec<(String, TdId)>)> },
    Opaque { name: String },
    Union(Vec<TdId>),
}

#[derive(Default)]
pub struct TdTable {
    pub tds: Vec<Td>,
    map: HashMap<Ty, TdId>,
}

impl TdTable {
    pub fn of(&mut self, prog: &Program, ty: &Ty) -> TdId {
        if let Some(id) = self.map.get(ty) {
            return *id;
        }
        let id = self.tds.len() as TdId;
        self.tds.push(Td::Dyn);
        self.map.insert(ty.clone(), id);
        let td = match ty {
            Ty::Int => Td::Int,
            Ty::Float => Td::Float,
            Ty::Bool => Td::Bool,
            Ty::Str => Td::Str,
            Ty::Bytes => Td::Bytes,
            Ty::Decimal => Td::Decimal,
            Ty::Unit => Td::Unit,
            Ty::Never | Ty::Param(_) | Ty::Var(_) | Ty::Error => Td::Dyn,
            Ty::Opt(t) => Td::Opt(self.of(prog, t)),
            Ty::List(t) => Td::List(self.of(prog, t)),
            Ty::Set(t) => Td::Set(self.of(prog, t)),
            Ty::Map(k, v) => {
                let k = self.of(prog, k);
                Td::Map(k, self.of(prog, v))
            }
            Ty::Tuple(ts) => Td::Tuple(ts.iter().map(|t| self.of(prog, t)).collect()),
            Ty::Result(a, b) => {
                let a = self.of(prog, a);
                Td::Result(a, self.of(prog, b))
            }
            Ty::Fn(..) => Td::Fn,
            Ty::Union(ts) => Td::Union(ts.iter().map(|t| self.of(prog, t)).collect()),
            Ty::Adt(a, args) => {
                let adt = &prog.adts[*a as usize];
                match &adt.kind {
                    AdtKind::Record(fields) => {
                        let fs = fields.iter().map(|f| (f.name.clone(), self.of(prog, &f.ty.subst(args)))).collect();
                        Td::Record { adt: *a, name: adt.name.clone(), fields: fs }
                    }
                    AdtKind::Enum(vs) => {
                        let variants = vs
                            .iter()
                            .map(|v| {
                                let fs = v.fields.iter().enumerate().map(|(i, (n, t))| (n.clone().unwrap_or_else(|| format!("_{i}")), self.of(prog, &t.subst(args)))).collect();
                                (v.name.clone(), fs)
                            })
                            .collect();
                        Td::Enum { adt: *a, name: adt.name.clone(), variants }
                    }
                    AdtKind::Opaque => Td::Opaque { name: adt.name.clone() },
                    AdtKind::Refined { base, .. } => {
                        let b = self.of(prog, base);
                        self.tds[id as usize] = self.tds[b as usize].clone();
                        return id;
                    }
                }
            }
        };
        self.tds[id as usize] = td;
        id
    }
}
