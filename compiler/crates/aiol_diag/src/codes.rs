//! Registry of diagnostic codes. Codes are never reused.
//! `aiol explain <code>` prints these entries.

pub struct CodeInfo {
    pub code: &'static str,
    pub summary: &'static str,
    pub rule: &'static str,
    pub bad: &'static str,
    pub good: &'static str,
}

macro_rules! codes {
    ($( $code:literal => $summary:literal, $rule:literal, $bad:literal, $good:literal; )*) => {
        pub static ALL_CODES: &[CodeInfo] = &[
            $( CodeInfo { code: $code, summary: $summary, rule: $rule, bad: $bad, good: $good }, )*
        ];
    };
}

codes! {
    // ---- E0xxx syntax ----
    "E0001" => "Unexpected character.",
        "Only characters that belong to the AIOL lexical grammar may appear outside strings and comments.",
        "let x = 1 $ 2", "let x = 1 + 2";
    "E0002" => "Unterminated string literal.",
        "Every string must be closed on the same logical literal. Use \"\"\" for multi-line strings.",
        "let s = \"hello", "let s = \"hello\"";
    "E0003" => "Invalid number literal.",
        "Number literals are decimal, 0x hex or 0b binary, optionally with `_` separators and a `d` suffix for Decimal.",
        "let n = 0x", "let n = 0xFF";
    "E0004" => "Invalid escape sequence.",
        "Valid escapes: \\n \\t \\r \\0 \\\\ \\\" \\$ \\u{XXXX}. `\\$` writes a literal `$`, so `\\${` is the text `${`.",
        "\"a\\q\"", "\"a\\n\"";
    "E0010" => "Unexpected token.",
        "The parser expected a different token here. See spec/grammar.ebnf.",
        "fn f( { }", "fn f() { }";
    "E0011" => "Unclosed delimiter.",
        "Every `(`, `[` and `{` must be closed.",
        "fn f() { let x = (1 + 2 }", "fn f() { let x = (1 + 2) }";
    "E0012" => "Invalid assignment target.",
        "Only variables, fields and index expressions can be assigned.",
        "f() = 1", "x = 1";
    "E0013" => "C-style logical operator.",
        "AIOL uses the words `and`, `or`, `not` instead of `&&`, `||`, `!`.",
        "if a && !b { }", "if a and not b { }";
    "E0014" => "`pub` is not allowed here.",
        "`use`, `impl` and `test` items cannot be marked `pub`.",
        "pub use std.io", "use std.io";
    "E0015" => "Keyword used as a name.",
        "Hard keywords cannot be used as variable or function names. Field and argument names may be keywords.",
        "let match = 1", "let matched = 1";
    "E0016" => "Rust-style raw string.",
        "AIOL raw strings are `r\"...\"` (no escapes, no interpolation), or `r\"\"\"...\"\"\"` when the text contains quotes or spans lines.",
        "r#\"say \"hi\"\"#", "r\"\"\"say \"hi\"\"\"\"";
    // ---- E1xxx names and modules ----
    "E1001" => "Unresolved name.",
        "Every name must be defined in the current scope, the current module, or imported with `use`.",
        "io.prnt(\"hi\")", "io.print(\"hi\")";
    "E1002" => "Unresolved module.",
        "`use` paths start with `std.`, `app.` (this package) or a dependency name. `src/a/b.aiol` is module `app.a.b`.",
        "use std.htp", "use std.http";
    "E1003" => "Unresolved import item.",
        "The imported name must exist in the module and be `pub`.",
        "use std.ui.{Colum}", "use std.ui.{Column}";
    "E1004" => "Circular import.",
        "Modules must form a DAG. Move shared declarations into a third module.",
        "// a.aiol: use app.b   // b.aiol: use app.a", "// move shared types to app.common";
    "E1005" => "Naming convention violation.",
        "Types, enums, variants, interfaces and views are PascalCase; functions, variables, fields and modules are snake_case; constants are SCREAMING_SNAKE_CASE.",
        "fn fetchUser() { }", "fn fetch_user() { }";
    "E1006" => "Name already declared (no shadowing).",
        "Shadowing is not allowed, so edits and searches are unambiguous: a local name (`let`, parameter, pattern or closure binding) is unique in its function and must not reuse the name of a function, constant or imported module of the same file.",
        "fn total(xs: List<Int>) -> Int { xs.sum() }\nlet total = total(xs)", "let sum = total(xs)";
    "E1007" => "Duplicate definition.",
        "A module cannot define the same name twice. There is no function overloading; use default parameter values.",
        "fn f(a: Int) {}\nfn f(a: Str) {}", "fn f_int(a: Int) {}\nfn f_str(a: Str) {}";
    "E1008" => "Function imported by name.",
        "Functions and constants are always called through their module (`http.get`), so the origin of every call is visible. Only types and views may be imported by name.",
        "use std.http.{get}\nget(u)", "use std.http\nhttp.get(u)";
    "E1009" => "Unknown field.",
        "The record type has no field with this name.",
        "user.nmae", "user.name";
    "E1010" => "Unknown method.",
        "The type has no method with this name. Use `aiol std search` to find real APIs.",
        "list.length()", "list.len()";
    "E1011" => "Unknown enum variant.",
        "The enum has no variant with this name.",
        "Filter.Al", "Filter.All";
    "E1012" => "Private item.",
        "Only `pub` items can be used from other modules.",
        "fn helper() {} // used from another module", "pub fn helper() {}";
    "E1013" => "Unknown type.",
        "The type is not defined or imported.",
        "let x: Strng = \"\"", "let x: Str = \"\"";
    // ---- E2xxx types ----
    "E2001" => "Type mismatch.",
        "The expression has a different type than expected. There are no implicit conversions except `T` to `T?`.",
        "let n: Int = \"1\"", "let n: Int = Int.parse(\"1\")?";
    "E2002" => "Unused Result.",
        "A `Result` must be handled: propagate with `?`, match on it, or discard explicitly with `let _ =`.",
        "fs.write(p, s)", "fs.write(p, s)?";
    "E2003" => "Non-exhaustive match.",
        "`match` must handle every case. Add the missing arms or a `_` arm.",
        "match f { All => 1 }", "match f { All => 1, Active => 2, Done => 3 }";
    "E2004" => "Bool literal passed positionally.",
        "Pass Bool literals by name so the call reads unambiguously.",
        "greet(\"kim\", true)", "greet(\"kim\", loud: true)";
    "E2005" => "Missing argument.",
        "Every parameter without a default value must be given.",
        "greet()", "greet(\"kim\")";
    "E2006" => "Too many or unknown arguments.",
        "The call passes more positional arguments than parameters, or a name that is not a parameter.",
        "greet(\"kim\", lod: true)", "greet(\"kim\", loud: true)";
    "E2007" => "Missing type annotation on a public item.",
        "Public functions must spell out parameter types and their return type (`-> ()` may be omitted).",
        "pub fn add(a, b) { a + b }", "pub fn add(a: Int, b: Int) -> Int { a + b }";
    "E2008" => "Cannot infer type.",
        "Add a type annotation to the variable. Type arguments cannot be written in expressions.",
        "let xs = []", "let xs: List<Int> = []";
    "E2009" => "Invalid use of `?`.",
        "`?` works on `Result` inside a function returning `Result`, and on `T?` inside a function returning an optional.",
        "fn f() -> Int { g()? }", "fn f() -> Result<Int, E> { Ok(g()?) }";
    "E2010" => "Error type does not fit.",
        "`?` widens an error only into a union that contains it. Otherwise convert with `map_err`.",
        "fn f() -> Result<T, MyError> { io_call()? }", "fn f() -> Result<T, MyError> { io_call().map_err(|e| MyError.Io(e))? }";
    "E2011" => "Assignment to an immutable binding.",
        "`let` bindings are immutable. Declare with `var` to mutate.",
        "let n = 0\nn += 1", "var n = 0\nn += 1";
    "E2012" => "Missing `mut` at the call site.",
        "Arguments to `mut` parameters must be marked `mut` at the call site so the mutation is visible.",
        "shuffle(deck)", "shuffle(mut deck)";
    "E2013" => "Implicit numeric conversion.",
        "Int and Float do not mix. Convert explicitly with `.to_float()` or `.to_int()`.",
        "let x = 1 + 2.5", "let x = 1.to_float() + 2.5";
    "E2014" => "`Str` has no `len()`.",
        "String length is ambiguous. Use `char_count()` (Unicode scalar values) or `byte_len()` (UTF-8 bytes).",
        "name.len()", "name.char_count()";
    "E2015" => "Missing record field.",
        "Every field without a default value must be initialised.",
        "User { id: 1 }", "User { id: 1, name: \"kim\" }";
    "E2016" => "Explicit type arguments in an expression.",
        "Type arguments are inferred. Annotate the variable instead.",
        "let m = Map<Str, Int>.new()", "let m: Map<Str, Int> = [:]";
    "E2017" => "Not callable.",
        "Only functions and closures can be called.",
        "let x = 1\nx()", "let f = || 1\nf()";
    "E2018" => "Operator not supported for this type.",
        "Arithmetic works on Int and Float, `+` also concatenates Str and List, comparisons need Ord.",
        "true + 1", "1 + 1";
    "E2019" => "`break`/`continue` outside a loop.",
        "`break` and `continue` are only valid inside `for`, `while` and `loop`.",
        "fn f() { break }", "loop { break }";
    "E2020" => "Mutating method on an immutable receiver.",
        "Methods taking `mut self` need a `var` receiver.",
        "let u = User.guest()\nu.add_tag(\"x\")", "var u = User.guest()\nu.add_tag(\"x\")";
    "E2021" => "Missing return value.",
        "The function declares a return type but a path ends without a value.",
        "fn f() -> Int { if c { return 1 } }", "fn f() -> Int { if c { 1 } else { 0 } }";
    "E2022" => "Invalid pattern.",
        "The pattern does not match the type of the value.",
        "match opt { Ok(x) => x }", "match opt { none => 0, x => x }";
    "E2023" => "Function value has the wrong number of parameters.",
        "The closure must take as many parameters as the expected function type.",
        "list.map(|a, b| a)", "list.map(|a| a)";
    "E2024" => "Test-only builtin used outside a test.",
        "`panics(|| ...)` checks that a closure panics; it is only available inside `test` blocks.",
        "fn f() -> Bool { panics(|| g()) }", "test \"g panics\" { expect panics(|| g()) }";
    "E2025" => "A `for` that draws views needs `key`.",
        "`key` tells the items apart, so the page keeps an item's widgets when the list changes; it is only for a `for` in a view's body.",
        "for t in todos { Text(t.title) }", "for t in todos key t.id { Text(t.title) }";
    "E2026" => "View syntax in the wrong place.",
        "Views are drawn, and `state` and functions are declared, in a view's body; closures such as `on_click: || ...` change `state` instead of drawing.",
        "fn f() { Text(\"x\") }", "view F() { Text(\"x\") }";
    "E2027" => "`bind` misused.",
        "`bind x` passes `state` variable `x` of this view to a `Binding<T>` parameter, which can read and change it.",
        "TextField(draft)", "TextField(bind draft)";
    // ---- E3xxx effects and targets ----
    "E3001" => "Undeclared effect in a public function.",
        "Public functions and views must declare every effect they use in a `uses` clause.",
        "pub fn f() { io.print(\"x\") }", "pub fn f() uses io { io.print(\"x\") }";
    "E3002" => "Effect not allowed by the package capabilities.",
        "`[capabilities] allow` in aiol.toml caps which effects the package may use. A human must approve new effects.",
        "allow = [\"io\"]   // code uses net", "allow = [\"io\", \"net\"]";
    "E3003" => "Unknown effect.",
        "Built-in effects: io fs net serve time rand env proc storage ui device.camera device.location device.notify device.mic ffi.",
        "uses network", "uses net";
    "E3104" => "Effect not available on the build target.",
        "Some effects do not exist on some platforms (e.g. `proc` on web). Use a portable API or a `@target` branch.",
        "proc.run(\"zip\", args)  // target web", "archive.zip(files)";
    // ---- E5xxx security ----
    "E5001" => "Unknown string tag.",
        "Tagged literals: url\"...\" (percent-encodes interpolations), sql\"...\" (bind parameters).",
        "foo\"x\"", "url\"https://x.com/?q=${q}\"";
    // ---- E9xxx implementation limits ----
    "E9001" => "Not supported yet.",
        "This language feature is designed but not implemented in this compiler version. See docs/05-roadmap.md.",
        "view Main() { }   // Phase 3", "// use a CLI entry point for now";
    // ---- Wxxxx warnings ----
    "W0001" => "Unnecessary semicolon.",
        "Statements end at a newline. `aiol fmt` removes semicolons.",
        "let x = 1;", "let x = 1";
    "W2001" => "Unused variable.",
        "Prefix the name with `_` or remove it.",
        "let tmp = f()", "let _ = f()";
    "W2002" => "Float used for money.",
        "Prices and amounts should be `Decimal` to avoid rounding errors.",
        "price: Float", "price: Decimal";
    "W2003" => "Optional value shown as text.",
        "A `T?` inside a string interpolation prints `none` when it is missing. Give a default with `??` or unwrap it first.",
        "\"total: ${totals[name]}\"", "\"total: ${totals[name] ?? 0}\"";
    "W2004" => "Braces around a local name are literal text.",
        "Strings interpolate `${expr}`. A plain `{name}` is printed as written, even when `name` is a variable. Write `${name}` to insert its value; to keep the braces as text, escape the first one: `\\{name}`.",
        "\"hello {name}\"", "\"hello ${name}\"";
    "W3001" => "Declared effect is not used.",
        "Remove effects from `uses` that the function does not need.",
        "pub fn f() uses io { 1 }", "pub fn f() { 1 }";
    "W3105" => "Effect is limited on the build target.",
        "The effect compiles but behaves in a reduced way on this platform (e.g. `io` on web has no stdin).",
        "io.read_line()  // target web", "// use a TextField in a view";
}

pub fn explain(code: &str) -> Option<&'static CodeInfo> {
    ALL_CODES.iter().find(|c| c.code == code)
}
