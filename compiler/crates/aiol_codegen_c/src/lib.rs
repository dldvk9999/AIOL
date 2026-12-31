//! C backend: AIR → one C11 translation unit (runtime + program), compiled
//! by the system C compiler (or `zig cc` for cross builds).
//!
//! Memory model: every variable owns one reference to its value. Operands are
//! borrowed, every `Rv` produces an owned value, functions retain their
//! parameters on entry and release all variables at their single exit.
//! Mutation goes through copy-on-write, so `Copy` is just a retain.

use aiol_air::*;
use std::collections::HashMap;
use std::fmt::Write;

pub const RUNTIME_CORE: &str = include_str!("../../../runtime/c/aiol_core.c");
pub const RUNTIME_STD: &str = include_str!("../../../runtime/c/aiol_std.c");
pub const RUNTIME_PAL: &str = include_str!("../../../runtime/c/aiol_pal.c");

#[derive(Clone, Debug)]
pub enum Entry {
    Main,
    Tests,
}

/// Generate the complete C source.
pub fn generate(air: &Air, entry: &Entry) -> String {
    let mut g = Gen { air, strs: Vec::new(), str_map: HashMap::new(), tramps: Vec::new(), tramp_set: HashMap::new(), ext_tramps: Vec::new(), ext_set: HashMap::new(), ctx: Vec::new(), loop_n: 0, fe_n: 0 };
    let mut bodies = String::new();
    for f in &air.fns {
        g.func(f, &mut bodies);
    }
    let mut out = String::new();
    out.push_str(RUNTIME_CORE);
    out.push('\n');
    out.push_str(RUNTIME_STD);
    out.push('\n');
    out.push_str(RUNTIME_PAL);
    out.push_str("\n/* ======================================================== program */\n");
    g.tables(&mut out);
    // string literals
    let _ = writeln!(out, "static AV S[{}];", g.strs.len().max(1));
    out.push_str("static void init_strs(void) {\n");
    for (i, s) in g.strs.iter().enumerate() {
        let _ = writeln!(out, "  S[{i}] = aiol_str_lit({}, {});", c_str(s), s.len());
    }
    out.push_str("}\n");
    // prototypes
    for f in &air.fns {
        let _ = writeln!(out, "static AV {}({});", f.name, params_decl(f));
    }
    // module constants
    for (i, (_, fidx)) in air.consts.iter().enumerate() {
        let _ = writeln!(out, "static AV cv_{i}; static int ci_{i};");
        let _ = writeln!(out, "static AV const_{i}(void) {{ if (!ci_{i}) {{ cv_{i} = {}(); ci_{i} = 1; }} return aiol_rt(cv_{i}); }}", air.fns[*fidx as usize].name);
    }
    // closure trampolines
    for idx in g.tramps.clone() {
        let f = &air.fns[idx as usize];
        let mut args = Vec::new();
        for i in 0..f.params.len() {
            let a = if i < f.n_caps { format!("c[{i}]") } else { format!("a[{}]", i - f.n_caps) };
            // An owned parameter gets a reference of its own.
            args.push(if f.owned.contains(&f.params[i]) { format!("aiol_rt({a})") } else { a });
        }
        let _ = writeln!(out, "static AV tr_{}(AV* c, AV* a) {{ (void)c; (void)a; return {}({}); }}", f.name, f.name, args.join(", "));
    }
    for (name, arity) in g.ext_tramps.clone() {
        let args: Vec<String> = (0..arity).map(|i| format!("a[{i}]")).collect();
        let _ = writeln!(out, "static AV trx_{name}(AV* c, AV* a) {{ (void)c; (void)a; return rt_{name}({}); }}", args.join(", "));
    }
    out.push_str(&bodies);
    // entry
    match entry {
        Entry::Main => {
            match air.main {
                Some(m) => {
                    // The body runs on a thread with a large stack (`aiol_run_main`).
                    let _ = writeln!(out, "static int aiol_body(void) {{\n  AV r = {}();\n  return aiol_finish_main(r, {});\n}}", air.fns[m as usize].name, air.main_returns_result as i32);
                    let _ = write!(out, "int main(int argc, char** argv) {{\n  aiol_init(argc, argv, TDS, ADTS, NADTS);\n  init_strs();\n{}  return aiol_run_main(aiol_body);\n}}\n", policy_call(&air.policy));
                }
                None => out.push_str("int main(int argc, char** argv) {\n  (void)argc;\n  (void)argv;\n  fputs(\"error: this package has no `main` function\\n\", stderr);\n  return 1;\n}\n"),
            }
        }
        Entry::Tests => {
            for (i, t) in air.tests.iter().enumerate() {
                let f = &air.fns[t.func as usize];
                let args: Vec<String> = (0..f.params.len()).map(|j| format!("a[{j}]")).collect();
                let _ = writeln!(out, "static AV ttr_{i}(AV* a) {{ (void)a; return {}({}); }}", f.name, args.join(", "));
                let ps: Vec<String> = t.params.iter().map(|p| p.to_string()).collect();
                let _ = writeln!(out, "static const int tp_{i}[] = {{{}}};", if ps.is_empty() { "0".to_string() } else { ps.join(", ") });
            }
            let _ = writeln!(out, "static const ATest TESTS[{}] = {{", air.tests.len().max(1));
            for (i, t) in air.tests.iter().enumerate() {
                let _ = writeln!(out, "  {{{}, {}, ttr_{i}, {}, tp_{i}}},", c_str(&t.module), c_str(&t.name), t.params.len());
            }
            if air.tests.is_empty() {
                out.push_str("  {0}\n");
            }
            out.push_str("};\n");
            let _ = writeln!(out, "static int aiol_body(void) {{ return aiol_run_tests(TESTS, {}); }}", air.tests.len());
            let _ = write!(out, "int main(int argc, char** argv) {{\n  aiol_init(argc, argv, TDS, ADTS, NADTS);\n  init_strs();\n{}  return aiol_run_main(aiol_body);\n}}\n", policy_call(&air.policy));
        }
    }
    out
}

fn params_decl(f: &AFn) -> String {
    if f.params.is_empty() {
        return "void".into();
    }
    f.params.iter().map(|p| format!("AV {}", var_name(f, *p))).collect::<Vec<_>>().join(", ")
}

fn var_name(f: &AFn, v: VarId) -> String {
    let n = &f.vars[v as usize].name;
    let clean: String = n.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    format!("v{v}_{clean}")
}

/// A C string literal (octal escapes for anything unusual, UTF-8 bytes kept exact).
/// `aiol_policy(...)` for `[capabilities.fs]`/`[capabilities.net]`, or nothing without limits.
/// Once `[capabilities.fs]` lists any folder, `fs` reaches only those: `read` ones and `write`
/// ones (which may also be read).
fn policy_call(p: &aiol_air::Policy) -> String {
    if p.fs_read.is_none() && p.fs_write.is_none() && p.net_hosts.is_none() {
        return String::new();
    }
    let fs = p.fs_read.is_some() || p.fs_write.is_some();
    let write: Option<Vec<String>> = fs.then(|| p.fs_write.clone().unwrap_or_default());
    let read: Option<Vec<String>> = fs.then(|| {
        let mut r = p.fs_read.clone().unwrap_or_default();
        r.extend(write.clone().unwrap_or_default());
        r
    });
    let arr = |o: &Option<Vec<String>>| match o {
        None => "NULL, -1".to_string(),
        Some(v) if v.is_empty() => "NULL, 0".to_string(),
        Some(v) => format!("(const char*[]){{{}}}, {}", v.iter().map(|s| c_str(s)).collect::<Vec<_>>().join(", "), v.len()),
    };
    format!("  aiol_policy({}, {}, {});\n", arr(&read), arr(&write), arr(&p.net_hosts))
}

pub fn c_str(s: &str) -> String {
    let mut out = String::from("\"");
    for b in s.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'?' => out.push_str("\\?"),
            0x20..=0x7e => out.push(b as char),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out.push('"');
    out
}

enum Ctx {
    Loop,
    Net,
}

struct Gen<'a> {
    air: &'a Air,
    strs: Vec<String>,
    str_map: HashMap<String, usize>,
    tramps: Vec<FnIdx>,
    tramp_set: HashMap<FnIdx, ()>,
    ext_tramps: Vec<(String, usize)>,
    ext_set: HashMap<String, ()>,
    ctx: Vec<Ctx>,
    loop_n: usize,
    fe_n: usize,
}

impl<'a> Gen<'a> {
    fn tables(&self, out: &mut String) {
        // type descriptors
        for (i, td) in self.air.tds.iter().enumerate() {
            let ts: Vec<TdId> = match td {
                Td::Tuple(ts) | Td::Union(ts) => ts.clone(),
                Td::Record { fields, .. } => fields.iter().map(|(_, t)| *t).collect(),
                Td::Enum { variants, .. } => variants.iter().flat_map(|(_, fs)| fs.iter().map(|(_, t)| *t)).collect(),
                _ => continue,
            };
            if !ts.is_empty() {
                let _ = writeln!(out, "static const int tdts_{i}[] = {{{}}};", ts.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(", "));
            }
        }
        out.push_str("static const ATd TDS[] = {\n");
        for (i, td) in self.air.tds.iter().enumerate() {
            let ts_ref = |n: usize| if n == 0 { "NULL".to_string() } else { format!("tdts_{i}") };
            let (k, a, b, n, ts, adt) = match td {
                Td::Int => ("TD_INT", 0, 0, 0, "NULL".into(), 0),
                Td::Float => ("TD_FLOAT", 0, 0, 0, "NULL".into(), 0),
                Td::Bool => ("TD_BOOL", 0, 0, 0, "NULL".into(), 0),
                Td::Str => ("TD_STR", 0, 0, 0, "NULL".into(), 0),
                Td::Bytes => ("TD_BYTES", 0, 0, 0, "NULL".into(), 0),
                Td::Decimal => ("TD_DECIMAL", 0, 0, 0, "NULL".into(), 0),
                Td::Unit => ("TD_UNIT", 0, 0, 0, "NULL".into(), 0),
                Td::Dyn => ("TD_DYN", 0, 0, 0, "NULL".into(), 0),
                Td::Fn => ("TD_FN", 0, 0, 0, "NULL".into(), 0),
                Td::Opaque { .. } => ("TD_OPAQUE", 0, 0, 0, "NULL".into(), 0),
                Td::Opt(t) => ("TD_OPT", *t, 0, 0, "NULL".into(), 0),
                Td::List(t) => ("TD_LIST", *t, 0, 0, "NULL".into(), 0),
                Td::Set(t) => ("TD_SET", *t, 0, 0, "NULL".into(), 0),
                Td::Map(k, v) => ("TD_MAP", *k, *v, 0, "NULL".into(), 0),
                Td::Result(x, y) => ("TD_RESULT", *x, *y, 0, "NULL".into(), 0),
                Td::Tuple(ts) => ("TD_TUPLE", 0, 0, ts.len(), ts_ref(ts.len()), 0),
                Td::Union(ts) => ("TD_UNION", 0, 0, ts.len(), ts_ref(ts.len()), 0),
                Td::Record { adt, fields, .. } => ("TD_RECORD", 0, 0, fields.len(), ts_ref(fields.len()), *adt),
                Td::Enum { adt, variants, .. } => {
                    let total: usize = variants.iter().map(|(_, fs)| fs.len()).sum();
                    ("TD_ENUM", 0, 0, variants.len(), ts_ref(total), *adt)
                }
            };
            let _ = writeln!(out, "  {{{k}, {a}, {b}, {n}, {ts}, {adt}}},");
        }
        out.push_str("  {TD_DYN, 0, 0, 0, NULL, 0}\n};\n");
        // ADT tables
        for (i, a) in self.air.adts.iter().enumerate() {
            if !a.fields.is_empty() {
                let _ = writeln!(out, "static const char* const adtf_{i}[] = {{{}}};", a.fields.iter().map(|f| c_str(f)).collect::<Vec<_>>().join(", "));
            }
            for (j, (_, fs)) in a.variants.iter().enumerate() {
                if !fs.is_empty() {
                    let _ = writeln!(out, "static const char* const adtvf_{i}_{j}[] = {{{}}};", fs.iter().map(|f| c_str(f)).collect::<Vec<_>>().join(", "));
                }
            }
            if !a.variants.is_empty() {
                let vs: Vec<String> = a
                    .variants
                    .iter()
                    .enumerate()
                    .map(|(j, (n, fs))| format!("{{{}, {}, {}}}", c_str(n), fs.len(), if fs.is_empty() { "NULL".to_string() } else { format!("adtvf_{i}_{j}") }))
                    .collect();
                let _ = writeln!(out, "static const AAdtVar adtv_{i}[] = {{{}}};", vs.join(", "));
            }
        }
        out.push_str("static const AAdt ADTS[] = {\n");
        for (i, a) in self.air.adts.iter().enumerate() {
            let fields = if a.fields.is_empty() { "NULL".to_string() } else { format!("adtf_{i}") };
            let vars = if a.variants.is_empty() { "NULL".to_string() } else { format!("adtv_{i}") };
            let _ = writeln!(out, "  {{{}, {}, {}, {}, {fields}, {}, {vars}}},", c_str(&a.name), c_str(&a.qual), a.is_enum as i32, a.fields.len(), a.variants.len());
        }
        out.push_str("  {\"\", \"\", 0, 0, NULL, 0, NULL}\n};\n");
        let _ = writeln!(out, "#define NADTS {}", self.air.adts.len());
    }

    fn str_lit(&mut self, s: &str) -> String {
        if let Some(i) = self.str_map.get(s) {
            return format!("S[{i}]");
        }
        let i = self.strs.len();
        self.strs.push(s.to_string());
        self.str_map.insert(s.to_string(), i);
        format!("S[{i}]")
    }

    fn func(&mut self, f: &AFn, out: &mut String) {
        let mut body = String::new();
        self.ctx.clear();
        self.loop_n = 0;
        self.fe_n = 0;
        self.block(f, &f.body, 1, &mut body);
        let _ = writeln!(out, "/* {} */", f.display.replace("*/", "* /"));
        let _ = writeln!(out, "static AV {}({}) {{", f.name, params_decl(f));
        // Drawing code (a view and the closures it makes) runs in a web view, never in a
        // native program: a native test build keeps the rest of the package and a stub here.
        if body.contains("rt_ui_") || body.contains("rt_std_ui_") {
            let _ = writeln!(out, "  aiol_panic(\"views run in a web view (--target web, or a window app)\");\n  return AV_UNIT;\n}}\n");
            return;
        }
        for p in f.params.iter().filter(|p| !f.owned.contains(p)) {
            let _ = writeln!(out, "  aiol_rt({});", var_name(f, *p));
        }
        let locals: Vec<String> = (0..f.vars.len() as VarId).filter(|v| !f.params.contains(v)).map(|v| format!("{} = AV_UNIT", var_name(f, v))).collect();
        for chunk in locals.chunks(8) {
            let _ = writeln!(out, "  AV {};", chunk.join(", "));
        }
        for i in 0..self.fe_n {
            let _ = writeln!(out, "  AV _fe{i} = AV_UNIT;");
        }
        out.push_str("  AV _ret = AV_UNIT;\n");
        out.push_str(&body);
        out.push_str("L_ret:\n");
        for v in 0..f.vars.len() as VarId {
            let _ = writeln!(out, "  aiol_release({});", var_name(f, v));
        }
        for i in 0..self.fe_n {
            let _ = writeln!(out, "  aiol_release(_fe{i});");
        }
        out.push_str("  return _ret;\n}\n");
    }

    fn block(&mut self, f: &AFn, stmts: &[Stmt], ind: usize, out: &mut String) {
        for s in stmts {
            self.stmt(f, s, ind, out);
        }
    }

    fn line(out: &mut String, ind: usize, s: &str) {
        for _ in 0..ind {
            out.push_str("  ");
        }
        out.push_str(s);
        out.push('\n');
    }

    fn assign(&mut self, f: &AFn, v: VarId, expr: String, ind: usize, out: &mut String) {
        let n = var_name(f, v);
        Self::line(out, ind, &format!("{{ AV _t = {expr}; aiol_release({n}); {n} = _t; }}"));
    }

    fn net_pops(&self, to_loop: bool) -> usize {
        let mut n = 0;
        for c in self.ctx.iter().rev() {
            match c {
                Ctx::Net => n += 1,
                Ctx::Loop if to_loop => break,
                Ctx::Loop => {}
            }
        }
        n
    }

    fn stmt(&mut self, f: &AFn, s: &Stmt, ind: usize, out: &mut String) {
        match s {
            Stmt::Set(v, rv) => {
                let e = self.rv(f, rv);
                self.assign(f, *v, e, ind, out);
            }
            Stmt::Eval(rv) => {
                let e = self.rv(f, rv);
                Self::line(out, ind, &format!("aiol_release({e});"));
            }
            Stmt::SetField(v, _, i, o) | Stmt::SetTuple(v, i, o) => {
                let o = self.op(f, o);
                Self::line(out, ind, &format!("aiol_set_field(&{}, {i}, {o});", var_name(f, *v)));
            }
            Stmt::SetIndex { var, index, value, is_map } => {
                let (i, x) = (self.op(f, index), self.op(f, value));
                let func = if *is_map { "aiol_map_set" } else { "aiol_set_index" };
                Self::line(out, ind, &format!("{func}(&{}, {i}, {x});", var_name(f, *var)));
            }
            Stmt::MutCall { name, recv, args, dst } => {
                let mut a = vec![format!("&{}", var_name(f, *recv))];
                for o in args {
                    a.push(self.op(f, o));
                }
                let call = format!("rt_{name}({})", a.join(", "));
                match dst {
                    Some(d) => self.assign(f, *d, call, ind, out),
                    None => Self::line(out, ind, &format!("aiol_release({call});")),
                }
            }
            Stmt::If(c, a, b) => {
                let c = self.op(f, c);
                Self::line(out, ind, &format!("if (({c}).u.i) {{"));
                self.block(f, a, ind + 1, out);
                if b.is_empty() {
                    Self::line(out, ind, "}");
                } else {
                    Self::line(out, ind, "} else {");
                    self.block(f, b, ind + 1, out);
                    Self::line(out, ind, "}");
                }
            }
            Stmt::Loop(b) => {
                Self::line(out, ind, "for (;;) {");
                self.ctx.push(Ctx::Loop);
                self.block(f, b, ind + 1, out);
                self.ctx.pop();
                Self::line(out, ind, "}");
            }
            Stmt::ForRange { var, lo, hi, inclusive, body } => {
                let n = self.loop_n;
                self.loop_n += 1;
                let (lo, hi) = (self.op(f, lo), self.op(f, hi));
                let cmp = if *inclusive { "<=" } else { "<" };
                Self::line(out, ind, &format!("for (int64_t _i{n} = ({lo}).u.i, _h{n} = ({hi}).u.i; _i{n} {cmp} _h{n}; _i{n}++) {{"));
                Self::line(out, ind + 1, &format!("{} = AV_INT(_i{n});", var_name(f, *var)));
                self.ctx.push(Ctx::Loop);
                self.block(f, body, ind + 1, out);
                self.ctx.pop();
                Self::line(out, ind, "}");
            }
            Stmt::ForEach { var, list, body } => {
                let n = self.loop_n;
                self.loop_n += 1;
                let fe = self.fe_n;
                self.fe_n += 1;
                let l = self.op(f, list);
                let v = var_name(f, *var);
                Self::line(out, ind, &format!("aiol_release(_fe{fe}); _fe{fe} = aiol_rt({l});"));
                Self::line(out, ind, &format!("for (int64_t _i{n} = 0; _i{n} < LIST(_fe{fe})->len; _i{n}++) {{"));
                Self::line(out, ind + 1, &format!("{{ AV _t = aiol_rt(LIST(_fe{fe})->items[_i{n}]); aiol_release({v}); {v} = _t; }}"));
                self.ctx.push(Ctx::Loop);
                self.block(f, body, ind + 1, out);
                self.ctx.pop();
                Self::line(out, ind, "}");
            }
            Stmt::Break | Stmt::Continue => {
                for _ in 0..self.net_pops(true) {
                    Self::line(out, ind, "aiol_pop_net();");
                }
                Self::line(out, ind, if matches!(s, Stmt::Break) { "break;" } else { "continue;" });
            }
            Stmt::Return(o) => {
                for _ in 0..self.net_pops(false) {
                    Self::line(out, ind, "aiol_pop_net();");
                }
                let o = self.op(f, o);
                Self::line(out, ind, &format!("_ret = aiol_rt({o}); goto L_ret;"));
            }
            Stmt::Panic(o) => {
                let o = self.op(f, o);
                Self::line(out, ind, &format!("aiol_panic_v({o});"));
            }
            Stmt::ExpectFail { msg, parts } => {
                let line = if parts.is_empty() {
                    format!("aiol_expect_fail({}, 0, NULL, NULL);", c_str(msg))
                } else {
                    let srcs: Vec<String> = parts.iter().map(|(s, _, _)| c_str(s)).collect();
                    let vals: Vec<String> = parts.iter().map(|(_, o, _)| self.op(f, o)).collect();
                    format!("aiol_expect_fail({}, {}, (const char* const[]){{{}}}, (AV[]){{{}}});", c_str(msg), parts.len(), srcs.join(", "), vals.join(", "))
                };
                Self::line(out, ind, &line);
            }
            Stmt::WithNet(p, body) => {
                let p = self.op(f, p);
                Self::line(out, ind, &format!("aiol_push_net({p});"));
                self.ctx.push(Ctx::Net);
                self.block(f, body, ind, out);
                self.ctx.pop();
                Self::line(out, ind, "aiol_pop_net();");
            }
        }
    }

    fn op(&mut self, f: &AFn, o: &Operand) -> String {
        match o {
            Operand::Var(v) => var_name(f, *v),
            Operand::Int(i) => {
                if *i == i64::MIN {
                    "AV_INT(INT64_MIN)".into()
                } else {
                    format!("AV_INT(INT64_C({i}))")
                }
            }
            Operand::Float(x) => {
                if x.is_nan() {
                    "AV_FLOAT(NAN)".into()
                } else if x.is_infinite() {
                    if *x > 0.0 { "AV_FLOAT(INFINITY)".into() } else { "AV_FLOAT(-INFINITY)".into() }
                } else {
                    format!("AV_FLOAT({x:?})")
                }
            }
            Operand::Bool(b) => format!("AV_BOOL({})", *b as i32),
            Operand::Str(s) => self.str_lit(s),
            Operand::Unit => "AV_UNIT".into(),
            Operand::None => "AV_NONE".into(),
        }
    }

    fn arr(&mut self, f: &AFn, os: &[Operand]) -> String {
        if os.is_empty() {
            return "NULL".into();
        }
        let xs: Vec<String> = os.iter().map(|o| self.op(f, o)).collect();
        format!("(AV[]){{{}}}", xs.join(", "))
    }

    fn td_kind(&self, td: TdId) -> &Td {
        &self.air.tds[td as usize]
    }

    fn rv(&mut self, f: &AFn, rv: &Rv) -> String {
        match rv {
            // `Unique` reads a temporary that holds a value taken out of a place (lower.rs
            // `take`): move it, so the change that follows does not copy it.
            Rv::Unique(Operand::Var(v)) => format!("aiol_take(&{})", var_name(f, *v)),
            Rv::Use(o) | Rv::Copy(o) | Rv::Unique(o) => format!("aiol_rt({})", self.op(f, o)),
            Rv::Not(o) => format!("AV_BOOL(!({}).u.i)", self.op(f, o)),
            Rv::Neg(o, float) => {
                let o = self.op(f, o);
                if *float {
                    format!("AV_FLOAT(-({o}).u.f)")
                } else {
                    format!("aiol_ineg({o})")
                }
            }
            Rv::Bin(k, a, b) => {
                let (a, b) = (self.op(f, a), self.op(f, b));
                match k {
                    BinK::IntAdd => format!("aiol_iadd({a}, {b})"),
                    BinK::IntSub => format!("aiol_isub({a}, {b})"),
                    BinK::IntMul => format!("aiol_imul({a}, {b})"),
                    BinK::IntDiv => format!("aiol_idiv({a}, {b})"),
                    BinK::IntRem => format!("aiol_irem({a}, {b})"),
                    BinK::FltAdd => format!("AV_FLOAT(({a}).u.f + ({b}).u.f)"),
                    BinK::FltSub => format!("AV_FLOAT(({a}).u.f - ({b}).u.f)"),
                    BinK::FltMul => format!("AV_FLOAT(({a}).u.f * ({b}).u.f)"),
                    BinK::FltDiv => format!("AV_FLOAT(({a}).u.f / ({b}).u.f)"),
                    BinK::FltRem => format!("AV_FLOAT(fmod(({a}).u.f, ({b}).u.f))"),
                    BinK::StrAdd => format!("aiol_str_add({a}, {b})"),
                    BinK::BytesAdd => format!("aiol_bytes_add({a}, {b})"),
                    BinK::ListAdd => format!("aiol_list_add({a}, {b})"),
                }
            }
            Rv::Cmp(op, a, b, td) => {
                let (a, b) = (self.op(f, a), self.op(f, b));
                let sym = match op {
                    CmpOp::Eq => "==",
                    CmpOp::Ne => "!=",
                    CmpOp::Lt => "<",
                    CmpOp::Le => "<=",
                    CmpOp::Gt => ">",
                    CmpOp::Ge => ">=",
                };
                match self.td_kind(*td) {
                    Td::Int | Td::Bool => format!("AV_BOOL(({a}).u.i {sym} ({b}).u.i)"),
                    Td::Float => format!("AV_BOOL(({a}).u.f {sym} ({b}).u.f)"),
                    _ => match op {
                        CmpOp::Eq => format!("AV_BOOL(aiol_eq({a}, {b}))"),
                        CmpOp::Ne => format!("AV_BOOL(!aiol_eq({a}, {b}))"),
                        _ => format!("AV_BOOL(aiol_cmp({a}, {b}) {sym} 0)"),
                    },
                }
            }
            Rv::Call(idx, args) => {
                let callee = &self.air.fns[*idx as usize];
                let name = callee.name.clone();
                let owned: Vec<bool> = callee.params.iter().map(|p| callee.owned.contains(p)).collect();
                let xs: Vec<String> = args
                    .iter()
                    .enumerate()
                    .map(|(i, o)| match o {
                        // The callee owns this reference: move it out of the caller's variable.
                        Operand::Var(v) if owned.get(i) == Some(&true) => format!("aiol_take(&{})", var_name(f, *v)),
                        _ if owned.get(i) == Some(&true) => format!("aiol_rt({})", self.op(f, o)),
                        _ => self.op(f, o),
                    })
                    .collect();
                format!("{name}({})", xs.join(", "))
            }
            Rv::CallExt { name, args, tds, .. } => {
                let mut xs: Vec<String> = tds.iter().map(|t| t.to_string()).collect();
                xs.extend(args.iter().map(|o| self.op(f, o)));
                format!("rt_{name}({})", xs.join(", "))
            }
            Rv::CallClosure(c, args) => {
                let c = self.op(f, c);
                format!("aiol_call({c}, {})", self.arr(f, args))
            }
            Rv::Closure(idx, caps) => {
                if self.tramp_set.insert(*idx, ()).is_none() {
                    self.tramps.push(*idx);
                }
                let name = self.air.fns[*idx as usize].name.clone();
                format!("aiol_closure(tr_{name}, {}, {})", caps.len(), self.arr(f, caps))
            }
            Rv::ExtClosure { name, arity, .. } => {
                if self.ext_set.insert(name.clone(), ()).is_none() {
                    self.ext_tramps.push((name.clone(), *arity));
                }
                format!("aiol_closure(trx_{name}, 0, NULL)")
            }
            Rv::Record(adt, os) => format!("aiol_rec({adt}, 0, {}, {})", os.len(), self.arr(f, os)),
            Rv::Variant(adt, vi, os) => format!("aiol_rec({adt}, {vi}, {}, {})", os.len(), self.arr(f, os)),
            Rv::Tuple(os) => format!("aiol_rec(ADT_TUPLE, 0, {}, {})", os.len(), self.arr(f, os)),
            Rv::List(os) => format!("aiol_list_of({}, {})", os.len(), self.arr(f, os)),
            Rv::Map(pairs) => {
                let flat: Vec<Operand> = pairs.iter().flat_map(|(k, v)| [k.clone(), v.clone()]).collect();
                format!("aiol_map_of({}, {})", pairs.len(), self.arr(f, &flat))
            }
            Rv::Ok(o) => format!("aiol_ok({})", self.op(f, o)),
            Rv::Err(o) => format!("aiol_err({})", self.op(f, o)),
            Rv::Field(o, _, i) | Rv::TupleGet(o, i) | Rv::VariantField(o, _, _, i) => format!("aiol_field({}, {i})", self.op(f, o)),
            Rv::ResultVal(o) => format!("aiol_field({}, 0)", self.op(f, o)),
            Rv::IsVariant(o, adt, vi) => format!("AV_BOOL(aiol_is_variant({}, {adt}, {vi}))", self.op(f, o)),
            Rv::IsOk(o) => format!("AV_BOOL(aiol_is_ok({}))", self.op(f, o)),
            Rv::IsNone(o) => format!("AV_BOOL(({}).k == K_NONE)", self.op(f, o)),
            Rv::Index(c, i) => format!("aiol_index({}, {})", self.op(f, c), self.op(f, i)),
            Rv::MapGet(m, k) => format!("aiol_map_get({}, {})", self.op(f, m), self.op(f, k)),
            Rv::Show(o, td) => format!("aiol_show({}, {td})", self.op(f, o)),
            Rv::Concat(os) => format!("aiol_concat({}, {})", os.len(), self.arr(f, os)),
            Rv::Url(parts) => {
                let ops: Vec<Operand> = parts.iter().map(|(o, _)| o.clone()).collect();
                let enc: Vec<String> = parts.iter().map(|(_, e)| (*e as i32).to_string()).collect();
                if parts.is_empty() {
                    "aiol_url(0, NULL, NULL)".into()
                } else {
                    format!("aiol_url({}, {}, (int[]){{{}}})", parts.len(), self.arr(f, &ops), enc.join(", "))
                }
            }
            Rv::Const(i) => format!("const_{i}()"),
        }
    }
}
