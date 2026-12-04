//! Match exhaustiveness (Maranget's usefulness algorithm) with witness
//! generation for the "add missing arms" fix-it.

use crate::program::*;
use crate::ty::*;
use crate::Sema;
use aiol_diag::{Diagnostic, Edit, Fix, Span};
use aiol_syntax::ast::{self, Expr, PatKind, Pattern};

#[derive(Clone, Debug, PartialEq)]
enum Ctor {
    Variant(AdtId, u32),
    Ok,
    Err,
    None,
    Some,
    True,
    False,
    Tuple(usize),
    Lit(String),
}

#[derive(Clone, Debug)]
enum P {
    Wild,
    Ctor(Ctor, Vec<P>),
    Or(Vec<P>),
}

#[derive(Clone, Debug)]
enum W {
    Wild,
    Ctor(Ctor, Vec<W>),
}

impl Sema {
    fn lower_pat(&self, p: &Pattern) -> P {
        if self.prog.tables.pat_unwrap.contains(&p.span) {
            return P::Ctor(Ctor::Some, vec![self.lower_pat_inner(p)]);
        }
        self.lower_pat_inner(p)
    }

    fn lower_pat_inner(&self, p: &Pattern) -> P {
        match &p.kind {
            PatKind::Wild | PatKind::Bind(_) => P::Wild,
            PatKind::NoneLit => P::Ctor(Ctor::None, vec![]),
            PatKind::Bool(true) => P::Ctor(Ctor::True, vec![]),
            PatKind::Bool(false) => P::Ctor(Ctor::False, vec![]),
            PatKind::Int(n) => P::Ctor(Ctor::Lit(format!("i{n}")), vec![]),
            PatKind::Float(_, s) => P::Ctor(Ctor::Lit(format!("f{s}")), vec![]),
            PatKind::Str(s) => P::Ctor(Ctor::Lit(format!("s{s}")), vec![]),
            PatKind::Tuple(ps) => P::Ctor(Ctor::Tuple(ps.len()), ps.iter().map(|x| self.lower_pat(x)).collect()),
            PatKind::Or(ps) => P::Or(ps.iter().map(|x| self.lower_pat(x)).collect()),
            PatKind::Variant { args, .. } => match self.prog.tables.pats.get(&p.span) {
                Some(PatRes::SomeInner) => args.as_ref().and_then(|a| a.first()).map(|a| self.lower_pat(&a.pat)).unwrap_or(P::Wild),
                Some(PatRes::Ok) | Some(PatRes::Err) => {
                    let c = if matches!(self.prog.tables.pats.get(&p.span), Some(PatRes::Ok)) { Ctor::Ok } else { Ctor::Err };
                    let sub = args.as_ref().and_then(|a| a.first()).map(|a| self.lower_pat(&a.pat)).unwrap_or(P::Wild);
                    P::Ctor(c, vec![sub])
                }
                Some(PatRes::Variant(adt, vi)) => {
                    let fields = &self.prog.adts[*adt as usize].variants()[*vi as usize].fields;
                    let mut subs = vec![P::Wild; fields.len()];
                    if let Some(args) = args {
                        for (i, a) in args.iter().enumerate() {
                            let idx = match &a.name {
                                Some(n) => fields.iter().position(|(f, _)| f.as_deref() == Some(n.name.as_str())),
                                None => Some(i),
                            };
                            if let Some(j) = idx {
                                if j < subs.len() {
                                    subs[j] = self.lower_pat(&a.pat);
                                }
                            }
                        }
                    }
                    P::Ctor(Ctor::Variant(*adt, *vi), subs)
                }
                // Unresolved (already reported): treat as matching anything.
                _ => P::Wild,
            },
        }
    }

    /// All constructors of a type with their field types, or None if infinite.
    fn all_ctors(&self, t: &Ty) -> Option<Vec<(Ctor, Vec<Ty>)>> {
        match t {
            Ty::Bool => Some(vec![(Ctor::True, vec![]), (Ctor::False, vec![])]),
            Ty::Opt(inner) => Some(vec![(Ctor::None, vec![]), (Ctor::Some, vec![(**inner).clone()])]),
            Ty::Result(a, b) => Some(vec![(Ctor::Ok, vec![(**a).clone()]), (Ctor::Err, vec![(**b).clone()])]),
            Ty::Tuple(ts) => Some(vec![(Ctor::Tuple(ts.len()), ts.clone())]),
            Ty::Unit => Some(vec![(Ctor::Tuple(0), vec![])]),
            Ty::Adt(id, args) if self.prog.adts[*id as usize].is_enum() => Some(
                self.prog.adts[*id as usize]
                    .variants()
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (Ctor::Variant(*id, i as u32), v.fields.iter().map(|(_, t)| t.subst(args)).collect()))
                    .collect(),
            ),
            Ty::Union(ms) => {
                let mut out = Vec::new();
                for m in ms {
                    match self.all_ctors(m) {
                        Some(cs) if matches!(m, Ty::Adt(..)) => out.extend(cs),
                        _ => return None,
                    }
                }
                Some(out)
            }
            _ => None,
        }
    }

    pub(crate) fn check_exhaustive(&mut self, e: &Expr, st: &Ty, arms: &[ast::Arm]) {
        let st = self.zonk(st);
        if st.any(&|t| t.is_error()) {
            return;
        }
        let rows: Vec<Vec<P>> = arms.iter().filter(|a| a.guard.is_none()).map(|a| vec![self.lower_pat(&a.pat)]).collect();
        let tys = vec![st.clone()];
        if witness(self, &rows, &tys).is_none() {
            return;
        }
        // Collect missing top-level arms.
        let mut missing: Vec<W> = Vec::new();
        match self.all_ctors(&st) {
            Some(all) => {
                for (c, ftys) in all {
                    let spec = specialize(&rows, &c, ftys.len());
                    if let Some(w) = witness(self, &spec, &ftys) {
                        missing.push(W::Ctor(c, w));
                    }
                }
            }
            None => missing.push(W::Wild),
        }
        let texts: Vec<String> = missing.iter().map(|w| self.show_w(w, &st, true)).collect();
        let shown = if texts.len() > 6 { format!("{}, ...", texts[..6].join(", ")) } else { texts.join(", ") };
        let ins: String = texts.iter().map(|t| format!("{t} => panic(\"TODO\")\n")).collect();
        let at = Span::new(e.span.file, e.span.end - 1, e.span.end - 1);
        self.diags.push(
            Diagnostic::error("E2003", e.span, format!("`match` does not cover every case: missing {shown}"))
                .help("add the missing arms, or a `_ =>` arm if the remaining cases share one result")
                .fix(Fix::manual("Add the missing arms", vec![Edit { span: at, replacement: format!("\n{ins}") }])),
        );
    }

    fn show_w(&self, w: &W, t: &Ty, top: bool) -> String {
        match w {
            W::Wild => "_".into(),
            W::Ctor(c, args) => {
                let ftys: Vec<Ty> = self.all_ctors(t).and_then(|cs| cs.into_iter().find(|(x, _)| x == c).map(|(_, f)| f)).unwrap_or_default();
                let sub = |i: usize| self.show_w(&args[i], ftys.get(i).unwrap_or(&Ty::Error), false);
                match c {
                    Ctor::None => "none".into(),
                    Ctor::Some => sub(0),
                    Ctor::True => "true".into(),
                    Ctor::False => "false".into(),
                    Ctor::Ok => format!("Ok({})", sub(0)),
                    Ctor::Err => format!("Err({})", sub(0)),
                    Ctor::Tuple(n) => format!("({})", (0..*n).map(sub).collect::<Vec<_>>().join(", ")),
                    Ctor::Lit(_) => "_".into(),
                    Ctor::Variant(adt, vi) => {
                        let a = &self.prog.adts[*adt as usize];
                        let v = &a.variants()[*vi as usize];
                        let qualify = !top || matches!(t, Ty::Union(_));
                        let name = if qualify { format!("{}.{}", a.name, v.name) } else { v.name.clone() };
                        if v.fields.is_empty() {
                            name
                        } else {
                            let parts: Vec<String> = v
                                .fields
                                .iter()
                                .enumerate()
                                .map(|(i, (fname, _))| match fname {
                                    Some(n) => format!("{n}: {}", sub(i)),
                                    None => sub(i),
                                })
                                .collect();
                            format!("{name}({})", parts.join(", "))
                        }
                    }
                }
            }
        }
    }
}

fn expand_or(rows: &[Vec<P>]) -> Vec<Vec<P>> {
    let mut out = Vec::new();
    for r in rows {
        match r.first() {
            Some(P::Or(alts)) => {
                let mut sub = Vec::new();
                for a in alts {
                    let mut nr = vec![a.clone()];
                    nr.extend_from_slice(&r[1..]);
                    sub.push(nr);
                }
                out.extend(expand_or(&sub));
            }
            _ => out.push(r.clone()),
        }
    }
    out
}

fn specialize(rows: &[Vec<P>], c: &Ctor, arity: usize) -> Vec<Vec<P>> {
    let mut out = Vec::new();
    for r in expand_or(rows) {
        match &r[0] {
            P::Wild => {
                let mut nr = vec![P::Wild; arity];
                nr.extend_from_slice(&r[1..]);
                out.push(nr);
            }
            P::Ctor(c2, args) if c2 == c => {
                let mut nr = args.clone();
                nr.resize(arity, P::Wild);
                nr.extend_from_slice(&r[1..]);
                out.push(nr);
            }
            _ => {}
        }
    }
    out
}

fn default_rows(rows: &[Vec<P>]) -> Vec<Vec<P>> {
    expand_or(rows).into_iter().filter(|r| matches!(r[0], P::Wild)).map(|r| r[1..].to_vec()).collect()
}

/// A value vector (as patterns) not matched by any row, if one exists.
fn witness(s: &Sema, rows: &[Vec<P>], tys: &[Ty]) -> Option<Vec<W>> {
    if tys.is_empty() {
        return if rows.is_empty() { Some(Vec::new()) } else { None };
    }
    let rows = expand_or(rows);
    let used: Vec<Ctor> = rows
        .iter()
        .filter_map(|r| match &r[0] {
            P::Ctor(c, _) => Some(c.clone()),
            _ => None,
        })
        .collect();
    let all = s.all_ctors(&tys[0]);
    let complete = match &all {
        Some(cs) => !cs.is_empty() && cs.iter().all(|(c, _)| used.contains(c)),
        None => false,
    };
    if complete {
        for (c, ftys) in all.unwrap() {
            let spec = specialize(&rows, &c, ftys.len());
            let mut ntys = ftys.clone();
            ntys.extend_from_slice(&tys[1..]);
            if let Some(w) = witness(s, &spec, &ntys) {
                let (args, rest) = w.split_at(ftys.len());
                let mut out = vec![W::Ctor(c, args.to_vec())];
                out.extend_from_slice(rest);
                return Some(out);
            }
        }
        None
    } else {
        let w = witness(s, &default_rows(&rows), &tys[1..])?;
        let head = match &all {
            Some(cs) if !used.is_empty() => match cs.iter().find(|(c, _)| !used.contains(c)) {
                Some((c, ftys)) => W::Ctor(c.clone(), vec![W::Wild; ftys.len()]),
                None => W::Wild,
            },
            _ => W::Wild,
        };
        let mut out = vec![head];
        out.extend(w);
        Some(out)
    }
}
