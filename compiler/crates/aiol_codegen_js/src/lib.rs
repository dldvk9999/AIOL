//! JavaScript backend: AIR → one self-contained script (runtime + program)
//! that runs in browsers and under Node.js.

use aiol_air::*;
use std::fmt::Write;

/// The runtime, embedded into every output.
pub const RUNTIME: &str = include_str!("../../../runtime/js/aiol.js");

#[derive(Clone, Debug)]
pub enum Entry {
    /// Run `main`.
    Main { prog_name: String },
    /// Run the tests (`json` = machine readable output).
    Tests,
}

/// Generate the complete script.
pub fn generate(air: &Air, entry: &Entry) -> String {
    let mut g = Gen { air, out: String::new(), asyncs: async_fns(air), cur_async: false, depth: 0 };
    g.out.push_str("\"use strict\";\n");
    g.out.push_str(RUNTIME);
    g.out.push_str("\n(() => {\n");
    g.tds();
    g.adts();
    g.out.push_str("$rt.init($T, $A);\n");
    {
        // `[capabilities.fs]`/`[capabilities.net]`: as in the C runtime (`aiol_policy`).
        let p = &air.policy;
        if p.fs_read.is_some() || p.fs_write.is_some() || p.net_hosts.is_some() {
            let list = |v: &[String]| format!("[{}]", v.iter().map(|s| js_str(s)).collect::<Vec<_>>().join(", "));
            let fs = p.fs_read.is_some() || p.fs_write.is_some();
            let write = p.fs_write.clone().unwrap_or_default();
            let mut read = p.fs_read.clone().unwrap_or_default();
            read.extend(write.clone());
            let (r, w) = if fs { (list(&read), list(&write)) } else { ("null".into(), "null".into()) };
            let h = p.net_hosts.as_deref().map_or("null".to_string(), list);
            let _ = writeln!(g.out, "$rt.policy({r}, {w}, {h});");
        }
    }
    for (i, f) in air.fns.iter().enumerate() {
        g.func(i, f);
    }
    // Module constants: evaluated on first use.
    let inits: Vec<String> = air.consts.iter().map(|(_, f)| air.fns[*f as usize].name.clone()).collect();
    let _ = writeln!(g.out, "const $cinit = [{}];\nconst $cache = [];", inits.join(", "));
    g.out.push_str("function $c(i) { if (!(i in $cache)) $cache[i] = $cinit[i](); return $cache[i]; }\n");
    match entry {
        Entry::Main { prog_name } => match air.main {
            Some(m) if air.main_view => {
                let _ = writeln!(g.out, "$rt.ui_mount({});", air.fns[m as usize].name);
                let _ = prog_name;
            }
            Some(m) => {
                let td = air.main_err_td.map_or("-1".to_string(), |t| t.to_string());
                let _ = writeln!(g.out, "$rt.runMain({}, {}, {}, {});", air.fns[m as usize].name, air.main_returns_result, td, js_str(prog_name));
            }
            None => g.out.push_str("$rt.panic(\"this package has no `main` function\");\n"),
        },
        Entry::Tests => {
            g.out.push_str("$rt.runTests([\n");
            for t in &air.tests {
                let params: Vec<String> = t.params.iter().map(|p| p.to_string()).collect();
                let _ = writeln!(g.out, "  {{ module: {}, name: {}, fn: {}, params: [{}] }},", js_str(&t.module), js_str(&t.name), air.fns[t.func as usize].name, params.join(", "));
            }
            g.out.push_str("], typeof process !== \"undefined\" && !!process.env.AIOL_TEST_JSON);\n");
        }
    }
    g.out.push_str("})();\n");
    g.out
}

/// One HTML file with the program inside (desktop windows load it from memory).
pub fn html_page_inline(title: &str, program: &str) -> String {
    // `</script` inside the program would end the tag; `<\/` means the same in JavaScript.
    let safe = program.replace("</script", "<\\/script");
    html_page(title, "app.js").replace("<script src=\"app.js\"></script>", &format!("<script>\n{safe}\n</script>"))
}

/// An HTML page that runs a web build.
pub fn html_page(title: &str, script: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
  body {{ margin: 0; font-family: system-ui, sans-serif; background: #fafafa; color: #1d1d1f; }}
  #aiol-out {{ margin: 0; padding: 16px; font: 14px/1.5 ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; white-space: pre-wrap; }}
  #aiol-out .err {{ color: #c62828; }}
  #aiol-out:empty {{ display: none; }}
  #aiol-root {{ max-width: 640px; margin: 0 auto; }}
  #aiol-root:empty {{ display: none; }}
  .aiol-col, .aiol-row {{ display: flex; box-sizing: border-box; }}
  .aiol-col {{ flex-direction: column; }}
  .aiol-row {{ flex-direction: row; align-items: center; }}
  .aiol-row > .aiol-field {{ flex: 1; }}
  .aiol-col > :is(.aiol-button, .aiol-seg, .aiol-check, .aiol-spinner, .aiol-image) {{ align-self: flex-start; }}
  :root {{ --aiol-fg: #1d1d1f; --aiol-muted: #6e6e73; --aiol-primary: #0a66d9; --aiol-danger: #c62828; --aiol-success: #1e7d34; --aiol-line: #c7c7cc; --aiol-surface: #fff; --aiol-hover: #f2f2f7; }}
  @media (prefers-color-scheme: dark) {{ :root {{ --aiol-fg: #f2f2f7; --aiol-muted: #98989d; --aiol-primary: #4c9bff; --aiol-danger: #ff6b6b; --aiol-success: #4cd964; --aiol-line: #48484a; --aiol-surface: #2c2c2e; --aiol-hover: #3a3a3c; }} }}
  .aiol-text {{ font-size: 15px; line-height: 1.4; overflow-wrap: anywhere; white-space: pre-wrap; min-width: 0; }}
  .aiol-text[data-color="muted"] {{ color: var(--aiol-muted); }}
  .aiol-text[data-color="primary"] {{ color: var(--aiol-primary); }}
  .aiol-text[data-color="danger"] {{ color: var(--aiol-danger); }}
  .aiol-text[data-color="success"] {{ color: var(--aiol-success); }}
  .aiol-button[data-style="primary"] {{ background: var(--aiol-primary); border-color: var(--aiol-primary); color: #fff; }}
  .aiol-button[data-style="danger"] {{ background: var(--aiol-danger); border-color: var(--aiol-danger); color: #fff; }}
  .aiol-button[data-style="plain"] {{ background: transparent; border-color: transparent; color: var(--aiol-primary); }}
  .aiol-button[data-style="primary"]:hover, .aiol-button[data-style="danger"]:hover {{ filter: brightness(1.08); }}
  .aiol-button:disabled {{ opacity: .45; cursor: default; filter: none; }}
  .aiol-divider {{ border: 0; border-top: 1px solid var(--aiol-line); margin: 4px 0; width: 100%; }}
  .aiol-scroll {{ overflow-y: auto; display: flex; flex-direction: column; }}
  .aiol-image {{ max-width: 100%; display: block; }}
  .aiol-spinner {{ width: 20px; height: 20px; border-radius: 50%; border: 2px solid var(--aiol-line); border-top-color: var(--aiol-primary); animation: aiol-spin .8s linear infinite; }}
  @keyframes aiol-spin {{ to {{ transform: rotate(360deg); }} }}
  @media (prefers-reduced-motion: reduce) {{ .aiol-spinner {{ animation-duration: 2.4s; }} }}
  .aiol-text[data-style="title"] {{ font-size: 24px; font-weight: 650; }}
  .aiol-text[data-style="caption"] {{ font-size: 13px; color: #6e6e73; }}
  .aiol-strike {{ text-decoration: line-through; color: var(--aiol-muted); }}
  .aiol-button, .aiol-seg-item {{ font: inherit; font-size: 15px; padding: 6px 14px; border-radius: 8px; border: 1px solid #c7c7cc; background: #fff; color: inherit; cursor: pointer; }}
  .aiol-button {{ overflow-wrap: anywhere; min-width: 0; }}
  .aiol-button:hover, .aiol-seg-item:hover {{ background: #f2f2f7; }}
  .aiol-button:focus-visible, .aiol-seg-item:focus-visible, .aiol-field:focus-visible {{ outline: 2px solid #0a84ff; outline-offset: 1px; }}
  .aiol-field {{ font: inherit; font-size: 15px; padding: 6px 10px; border-radius: 8px; border: 1px solid #c7c7cc; background: #fff; color: inherit; min-width: 0; }}
  .aiol-check {{ display: inline-flex; align-items: center; justify-content: center; gap: 6px; min-width: 24px; min-height: 24px; cursor: pointer; }}
  .aiol-check input {{ width: 18px; height: 18px; margin: 0; }}
  .aiol-seg {{ display: inline-flex; align-self: flex-start; }}
  .aiol-seg-item {{ border-radius: 0; margin-left: -1px; }}
  .aiol-seg-item:first-child {{ border-radius: 8px 0 0 8px; margin-left: 0; }}
  .aiol-seg-item:last-child {{ border-radius: 0 8px 8px 0; }}
  .aiol-seg-item.aiol-on {{ background: #1d1d1f; border-color: #1d1d1f; color: #fff; position: relative; }}
  .aiol-spacer {{ flex: 1; min-height: 8px; }}
  @media (prefers-color-scheme: dark) {{
    body {{ background: #1c1c1e; color: #f2f2f7; }}
    .aiol-button, .aiol-seg-item, .aiol-field {{ background: #2c2c2e; border-color: #48484a; }}
    .aiol-button:hover, .aiol-seg-item:hover {{ background: #3a3a3c; }}
    .aiol-seg-item.aiol-on {{ background: #f2f2f7; border-color: #f2f2f7; color: #1c1c1e; }}
    .aiol-text[data-style="caption"] {{ color: #98989d; }}
  }}
</style>
</head>
<body>
<div id="aiol-root"></div>
<pre id="aiol-out"></pre>
<script src="{script}"></script>
</body>
</html>
"#,
        title = html_escape(title),
        script = html_escape(script)
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn js_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A function is async when AIR says so or when it awaits something.
fn async_fns(air: &Air) -> Vec<bool> {
    let mut a: Vec<bool> = air.fns.iter().map(|f| f.is_async).collect();
    loop {
        let mut changed = false;
        for (i, f) in air.fns.iter().enumerate() {
            // Drawing code never waits (see `AFn::sync`).
            if !a[i] && !f.sync && awaits_any(&f.body, &a) {
                a[i] = true;
                changed = true;
            }
        }
        if !changed {
            return a;
        }
    }
}

fn awaits_any(stmts: &[Stmt], a: &[bool]) -> bool {
    stmts.iter().any(|s| match s {
        Stmt::Set(_, rv) | Stmt::Eval(rv) => match rv {
            Rv::Call(f, _) => a[*f as usize],
            Rv::CallExt { awaits, .. } => *awaits,
            _ => false,
        },
        Stmt::If(_, x, y) => awaits_any(x, a) || awaits_any(y, a),
        Stmt::Loop(b) | Stmt::ForRange { body: b, .. } | Stmt::ForEach { body: b, .. } | Stmt::WithNet(_, b) => awaits_any(b, a),
        _ => false,
    })
}

struct Gen<'a> {
    air: &'a Air,
    out: String,
    asyncs: Vec<bool>,
    cur_async: bool,
    depth: usize,
}

impl<'a> Gen<'a> {
    fn tds(&mut self) {
        let mut s = String::from("const $T = [\n");
        for td in &self.air.tds {
            let j = match td {
                Td::Int => r#"{k:"int"}"#.to_string(),
                Td::Float => r#"{k:"float"}"#.to_string(),
                Td::Bool => r#"{k:"bool"}"#.to_string(),
                Td::Str => r#"{k:"str"}"#.to_string(),
                Td::Bytes => r#"{k:"bytes"}"#.to_string(),
                Td::Decimal => r#"{k:"decimal"}"#.to_string(),
                Td::Unit => r#"{k:"unit"}"#.to_string(),
                Td::Dyn => r#"{k:"dyn"}"#.to_string(),
                Td::Fn => r#"{k:"fn"}"#.to_string(),
                Td::Opt(t) => format!(r#"{{k:"opt",t:{t}}}"#),
                Td::List(t) => format!(r#"{{k:"list",t:{t}}}"#),
                Td::Set(t) => format!(r#"{{k:"set",t:{t}}}"#),
                Td::Map(k, v) => format!(r#"{{k:"map",k2:{k},v:{v}}}"#),
                Td::Tuple(ts) => format!(r#"{{k:"tuple",ts:[{}]}}"#, join(ts)),
                Td::Union(ts) => format!(r#"{{k:"union",ts:[{}]}}"#, join(ts)),
                Td::Result(a, b) => format!(r#"{{k:"result",a:{a},b:{b}}}"#),
                Td::Record { adt, name, fields } => {
                    let fs: Vec<String> = fields.iter().map(|(n, t)| format!("[{},{t}]", js_str(n))).collect();
                    format!(r#"{{k:"record",adt:{adt},name:{},fields:[{}]}}"#, js_str(name), fs.join(","))
                }
                Td::Enum { adt, name, variants } => {
                    let vs: Vec<String> = variants
                        .iter()
                        .map(|(n, fs)| {
                            let fs: Vec<String> = fs.iter().map(|(f, t)| format!("[{},{t}]", js_str(f))).collect();
                            format!("[{},[{}]]", js_str(n), fs.join(","))
                        })
                        .collect();
                    format!(r#"{{k:"enum",adt:{adt},name:{},variants:[{}]}}"#, js_str(name), vs.join(","))
                }
                Td::Opaque { name } => format!(r#"{{k:"opaque",name:{}}}"#, js_str(name)),
            };
            s.push_str("  ");
            s.push_str(&j);
            s.push_str(",\n");
        }
        s.push_str("];\n");
        self.out.push_str(&s);
    }

    fn adts(&mut self) {
        let mut s = String::from("const $A = [\n");
        for a in &self.air.adts {
            let fields: Vec<String> = a.fields.iter().map(|f| js_str(f)).collect();
            let vs: Vec<String> = a
                .variants
                .iter()
                .map(|(n, fs)| {
                    let fs: Vec<String> = fs.iter().map(|f| js_str(f)).collect();
                    format!("[{},[{}]]", js_str(n), fs.join(","))
                })
                .collect();
            let _ = writeln!(s, "  {{name:{},qual:{},fields:[{}],variants:[{}],is_enum:{}}},", js_str(&a.name), js_str(&a.qual), fields.join(","), vs.join(","), a.is_enum);
        }
        s.push_str("];\n");
        self.out.push_str(&s);
    }

    fn func(&mut self, idx: usize, f: &AFn) {
        self.cur_async = self.asyncs[idx];
        let params: Vec<String> = f.params.iter().map(|p| self.var_name(f, *p)).collect();
        let _ = writeln!(self.out, "// {}", f.display.replace('\n', " "));
        let _ = writeln!(self.out, "{}function {}({}) {{", if self.cur_async { "async " } else { "" }, f.name, params.join(", "));
        let locals: Vec<String> = (0..f.vars.len() as VarId).filter(|v| !f.params.contains(v)).map(|v| self.var_name(f, v)).collect();
        if !locals.is_empty() {
            let _ = writeln!(self.out, "  let {};", locals.join(", "));
        }
        self.depth = 0;
        self.block(f, &f.body, 1);
        self.out.push_str("}\n");
    }

    fn var_name(&self, f: &AFn, v: VarId) -> String {
        let n = &f.vars[v as usize].name;
        let clean: String = n.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        format!("v{v}_{clean}")
    }

    fn line(&mut self, ind: usize, s: &str) {
        for _ in 0..ind {
            self.out.push_str("  ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn block(&mut self, f: &AFn, stmts: &[Stmt], ind: usize) {
        for s in stmts {
            self.stmt(f, s, ind);
        }
    }

    fn stmt(&mut self, f: &AFn, s: &Stmt, ind: usize) {
        match s {
            Stmt::Set(v, rv) => {
                let r = self.rv(f, rv);
                let l = format!("{} = {r};", self.var_name(f, *v));
                self.line(ind, &l);
            }
            Stmt::Eval(rv) => {
                let r = self.rv(f, rv);
                self.line(ind, &format!("{r};"));
            }
            Stmt::SetField(v, adt, i, o) => {
                let fname = &self.air.adts[*adt as usize].fields[*i as usize];
                let l = format!("{}[{}] = {};", self.var_name(f, *v), js_str(fname), self.op(f, o));
                self.line(ind, &l);
            }
            Stmt::SetTuple(v, i, o) => {
                let l = format!("{}[{i}] = {};", self.var_name(f, *v), self.op(f, o));
                self.line(ind, &l);
            }
            Stmt::SetIndex { var, index, value, is_map } => {
                let (v, i, x) = (self.var_name(f, *var), self.op(f, index), self.op(f, value));
                let l = if *is_map { format!("{v}.set({i}, {x});") } else { format!("$rt.setIndex({v}, {i}, {x});") };
                self.line(ind, &l);
            }
            Stmt::MutCall { name, recv, args, dst } => {
                let mut a = vec![self.var_name(f, *recv)];
                a.extend(args.iter().map(|o| self.op(f, o)));
                let call = format!("$rt.{name}({})", a.join(", "));
                let l = match dst {
                    Some(d) => format!("{} = {call};", self.var_name(f, *d)),
                    None => format!("{call};"),
                };
                self.line(ind, &l);
            }
            Stmt::If(c, a, b) => {
                let c = self.op(f, c);
                self.line(ind, &format!("if ({c}) {{"));
                self.block(f, a, ind + 1);
                if b.is_empty() {
                    self.line(ind, "}");
                } else {
                    self.line(ind, "} else {");
                    self.block(f, b, ind + 1);
                    self.line(ind, "}");
                }
            }
            Stmt::Loop(b) => {
                self.line(ind, "for (;;) {");
                self.block(f, b, ind + 1);
                self.line(ind, "}");
            }
            Stmt::ForRange { var, lo, hi, inclusive, body } => {
                let d = self.depth;
                self.depth += 1;
                let v = self.var_name(f, *var);
                let (lo, hi) = (self.op(f, lo), self.op(f, hi));
                let cmp = if *inclusive { "<=" } else { "<" };
                self.line(ind, &format!("for (let $i{d} = {lo}, $h{d} = {hi}; $i{d} {cmp} $h{d}; $i{d}++) {{"));
                self.line(ind + 1, &format!("{v} = $i{d};"));
                self.block(f, body, ind + 1);
                self.line(ind, "}");
                self.depth -= 1;
            }
            Stmt::ForEach { var, list, body } => {
                let v = self.var_name(f, *var);
                let l = self.op(f, list);
                self.line(ind, &format!("for ({v} of {l}) {{"));
                self.block(f, body, ind + 1);
                self.line(ind, "}");
            }
            Stmt::Break => self.line(ind, "break;"),
            Stmt::Continue => self.line(ind, "continue;"),
            Stmt::Return(o) => {
                let o = self.op(f, o);
                self.line(ind, &format!("return {o};"));
            }
            Stmt::Panic(o) => {
                let o = self.op(f, o);
                self.line(ind, &format!("$rt.panic({o});"));
            }
            Stmt::ExpectFail { msg, parts } => {
                let ps: Vec<String> = parts.iter().map(|(src, o, td)| format!("[{}, {}, {td}]", js_str(src), self.op(f, o))).collect();
                let l = format!("throw new $rt.ExpectFail({}, [{}]);", js_str(msg), ps.join(", "));
                self.line(ind, &l);
            }
            Stmt::WithNet(p, body) => {
                let p = self.op(f, p);
                self.line(ind, &format!("$rt.pushNet({p});"));
                self.line(ind, "try {");
                self.block(f, body, ind + 1);
                self.line(ind, "} finally { $rt.popNet(); }");
            }
        }
    }

    fn op(&self, f: &AFn, o: &Operand) -> String {
        match o {
            Operand::Var(v) => self.var_name(f, *v),
            Operand::Int(i) => {
                if *i < 0 {
                    format!("({i})")
                } else {
                    i.to_string()
                }
            }
            Operand::Float(x) => {
                if x.is_nan() {
                    "NaN".into()
                } else if x.is_infinite() {
                    if *x > 0.0 { "Infinity".into() } else { "(-Infinity)".into() }
                } else if *x < 0.0 || (*x == 0.0 && x.is_sign_negative()) {
                    format!("({x:?})")
                } else {
                    format!("{x:?}")
                }
            }
            Operand::Bool(b) => b.to_string(),
            Operand::Str(s) => js_str(s),
            Operand::Unit => "undefined".into(),
            Operand::None => "null".into(),
        }
    }

    fn ops(&self, f: &AFn, os: &[Operand]) -> String {
        os.iter().map(|o| self.op(f, o)).collect::<Vec<_>>().join(", ")
    }

    fn is_prim(&self, td: TdId) -> bool {
        match &self.air.tds[td as usize] {
            Td::Int | Td::Float | Td::Bool | Td::Str | Td::Unit => true,
            Td::Opt(t) => matches!(self.air.tds[*t as usize], Td::Int | Td::Float | Td::Bool | Td::Str),
            _ => false,
        }
    }

    fn aw(&self, awaits: bool) -> &'static str {
        if awaits && self.cur_async {
            "await "
        } else {
            ""
        }
    }

    fn rv(&self, f: &AFn, rv: &Rv) -> String {
        match rv {
            Rv::Use(o) => self.op(f, o),
            Rv::Copy(o) | Rv::Unique(o) => format!("$rt.copy({})", self.op(f, o)),
            Rv::Not(o) => format!("!{}", self.op(f, o)),
            Rv::Neg(o, _) => format!("(-{})", self.op(f, o)),
            Rv::Bin(k, a, b) => {
                let (a, b) = (self.op(f, a), self.op(f, b));
                match k {
                    BinK::IntAdd => format!("$rt.iadd({a}, {b})"),
                    BinK::IntSub => format!("$rt.isub({a}, {b})"),
                    BinK::IntMul => format!("$rt.imul({a}, {b})"),
                    BinK::IntDiv => format!("$rt.idiv({a}, {b})"),
                    BinK::IntRem => format!("$rt.irem({a}, {b})"),
                    BinK::FltAdd | BinK::StrAdd => format!("({a} + {b})"),
                    BinK::FltSub => format!("({a} - {b})"),
                    BinK::FltMul => format!("({a} * {b})"),
                    BinK::FltDiv => format!("({a} / {b})"),
                    BinK::FltRem => format!("({a} % {b})"),
                    BinK::ListAdd => format!("{a}.concat({b})"),
                    BinK::BytesAdd => format!("$rt.Bytes_concat({a}, {b})"),
                }
            }
            Rv::Cmp(op, a, b, td) => {
                let (a, b) = (self.op(f, a), self.op(f, b));
                if self.is_prim(*td) {
                    let o = match op {
                        CmpOp::Eq => "===",
                        CmpOp::Ne => "!==",
                        CmpOp::Lt => "<",
                        CmpOp::Le => "<=",
                        CmpOp::Gt => ">",
                        CmpOp::Ge => ">=",
                    };
                    format!("({a} {o} {b})")
                } else {
                    match op {
                        CmpOp::Eq => format!("$rt.eq({a}, {b})"),
                        CmpOp::Ne => format!("!$rt.eq({a}, {b})"),
                        CmpOp::Lt => format!("($rt.cmp({a}, {b}) < 0)"),
                        CmpOp::Le => format!("($rt.cmp({a}, {b}) <= 0)"),
                        CmpOp::Gt => format!("($rt.cmp({a}, {b}) > 0)"),
                        CmpOp::Ge => format!("($rt.cmp({a}, {b}) >= 0)"),
                    }
                }
            }
            Rv::Call(idx, args) => {
                let callee = &self.air.fns[*idx as usize];
                format!("{}{}({})", self.aw(self.asyncs[*idx as usize]), callee.name, self.ops(f, args))
            }
            Rv::CallExt { name, args, tds, awaits, async_variant } => {
                let mut a: Vec<String> = tds.iter().map(|t| t.to_string()).collect();
                a.extend(args.iter().map(|o| self.op(f, o)));
                let suffix = if *async_variant { "$a" } else { "" };
                format!("{}$rt.{name}{suffix}({})", self.aw(*awaits), a.join(", "))
            }
            Rv::CallClosure(c, args) => format!("{}{}({})", self.aw(true), self.op(f, c), self.ops(f, args)),
            Rv::Closure(idx, caps) => {
                let name = &self.air.fns[*idx as usize].name;
                if caps.is_empty() {
                    name.clone()
                } else {
                    format!("{name}.bind(null, {})", self.ops(f, caps))
                }
            }
            Rv::ExtClosure { name, .. } => format!("$rt.{name}"),
            Rv::Record(adt, os) => {
                let info = &self.air.adts[*adt as usize];
                let mut parts = vec![format!("$a: {adt}")];
                for (n, o) in info.fields.iter().zip(os) {
                    parts.push(format!("{}: {}", js_str(n), self.op(f, o)));
                }
                format!("{{ {} }}", parts.join(", "))
            }
            Rv::Variant(adt, vi, os) => {
                let info = &self.air.adts[*adt as usize];
                let mut parts = vec![format!("$a: {adt}"), format!("$v: {vi}")];
                for (n, o) in info.variants[*vi as usize].1.iter().zip(os) {
                    parts.push(format!("{}: {}", js_str(n), self.op(f, o)));
                }
                format!("{{ {} }}", parts.join(", "))
            }
            Rv::Tuple(os) | Rv::List(os) => format!("[{}]", self.ops(f, os)),
            Rv::Map(pairs) => {
                let ps: Vec<String> = pairs.iter().map(|(k, v)| format!("[{}, {}]", self.op(f, k), self.op(f, v))).collect();
                format!("new Map([{}])", ps.join(", "))
            }
            Rv::Ok(o) => format!("{{ ok: true, v: {} }}", self.op(f, o)),
            Rv::Err(o) => format!("{{ ok: false, v: {} }}", self.op(f, o)),
            Rv::Field(o, adt, i) => format!("{}[{}]", self.op(f, o), js_str(&self.air.adts[*adt as usize].fields[*i as usize])),
            Rv::TupleGet(o, i) => format!("{}[{i}]", self.op(f, o)),
            Rv::VariantField(o, adt, vi, fi) => format!("{}[{}]", self.op(f, o), js_str(&self.air.adts[*adt as usize].variants[*vi as usize].1[*fi as usize])),
            Rv::ResultVal(o) => format!("{}.v", self.op(f, o)),
            Rv::IsVariant(o, adt, vi) => {
                let o = self.op(f, o);
                format!("({o}.$a === {adt} && {o}.$v === {vi})")
            }
            Rv::IsOk(o) => format!("{}.ok", self.op(f, o)),
            Rv::IsNone(o) => format!("({} === null)", self.op(f, o)),
            Rv::Index(c, i) => format!("$rt.index({}, {})", self.op(f, c), self.op(f, i)),
            Rv::MapGet(m, k) => format!("$rt.mapGet({}, {})", self.op(f, m), self.op(f, k)),
            Rv::Show(o, td) => {
                let o = self.op(f, o);
                match self.air.tds[*td as usize] {
                    Td::Str => o,
                    Td::Int => format!("String({o})"),
                    _ => format!("$rt.show({o}, {td})"),
                }
            }
            Rv::Concat(os) => {
                if os.is_empty() {
                    "\"\"".into()
                } else {
                    format!("(\"\" + {})", os.iter().map(|o| self.op(f, o)).collect::<Vec<_>>().join(" + "))
                }
            }
            Rv::Url(parts) => {
                let ps: Vec<String> = parts.iter().map(|(o, enc)| format!("[{}, {enc}]", self.op(f, o))).collect();
                format!("$rt.url([{}])", ps.join(", "))
            }
            Rv::Const(i) => format!("$c({i})"),
        }
    }
}

fn join(ts: &[TdId]) -> String {
    ts.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(",")
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_inline_page_keeps_script_text_inside_its_tag() {
        let page = super::html_page_inline("T", "const s = \"</script><b>\";");
        assert!(page.contains("const s = \"<\\/script><b>\";"));
        assert!(!page.contains("src=\"app.js\""));
        assert_eq!(page.matches("</script>").count(), page.matches("<script").count());
    }
}
