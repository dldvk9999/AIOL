//! Diagnostics and their fixes, for mistakes agents actually make
//! (see bench/ai-bench/DOGFOOD.md).

use aiol_diag::{apply_edits, Diagnostic};
use aiol_driver::{frontend, FrontOptions};

/// Check `src` as `src/main.aiol` of a fresh package.
fn check(src: &str) -> Vec<Diagnostic> {
    let dir = std::env::temp_dir().join(format!("aiol-diag-{}-{}", std::process::id(), rand_suffix()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("aiol.toml"), "[package]\nname = \"diag\"\n\n[capabilities]\nallow = [\"io\", \"env\", \"fs\"]\n").unwrap();
    std::fs::write(dir.join("src/main.aiol"), src).unwrap();
    let comp = frontend(&dir.canonicalize().unwrap(), &FrontOptions::default()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    comp.diags.items
}

fn rand_suffix() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    N.fetch_add(1, Ordering::Relaxed)
}

fn codes(ds: &[Diagnostic]) -> Vec<&'static str> {
    ds.iter().map(|d| d.code).collect()
}

/// Apply the first fix of the first diagnostic with `code`.
fn fixed(src: &str, code: &str) -> String {
    let ds = check(src);
    let d = ds.iter().find(|d| d.code == code).unwrap_or_else(|| panic!("no {code} in {:?}", codes(&ds)));
    apply_edits(src, &d.fixes[0].edits)
}

#[test]
fn unimported_module_gets_a_use_fix() {
    let src = "pub fn main() uses io {\n  io.print(\"hi\")\n}\n";
    let ds = check(src);
    assert_eq!(codes(&ds), ["E1002"], "{:?}", ds);
    assert!(ds[0].message.contains("`io` is not imported"), "{}", ds[0].message);
    let after = fixed(src, "E1002");
    assert!(after.starts_with("use std.io\n"), "{after}");
    assert!(check(&after).is_empty());
}

#[test]
fn unclosed_interpolation_is_one_error_with_an_escape_fix() {
    let src = "pub fn main() -> Str {\n  \"(a[b]${c)\"\n}\n";
    let ds = check(src);
    assert_eq!(codes(&ds), ["E0002"], "{:?}", ds.iter().map(|d| &d.message).collect::<Vec<_>>());
    let after = fixed(src, "E0002");
    assert!(after.contains(r#""(a[b]\${c)""#), "{after}");
    assert!(check(&after).is_empty());
}

#[test]
fn braces_are_text_but_a_local_name_in_them_warns() {
    // Plain braces are text: no interpolation, no diagnostic.
    assert!(check("pub fn main() -> Str {\n  \"(a[b]{c}) {}\"\n}\n").is_empty());
    // `{c}` with a local `c` is probably meant as `${c}`.
    let src = "pub fn show(c: Int) -> Str {\n  \"(a[b]{c})\"\n}\n";
    // (`c` is also unused, since the braces do not read it.)
    assert_eq!(codes(&check(src)), ["W2001", "W2004"]);
    let after = fixed(src, "W2004");
    assert!(after.contains(r#""(a[b]${c})""#), "{after}");
    assert!(check(&after).is_empty());
    // An escaped brace says the text is meant.
    assert!(check("pub fn show(c: Int) -> Str {\n  \"\\{c} = ${c}\"\n}\n").is_empty());
}

#[test]
fn optional_in_a_string_warns_with_a_default_fix() {
    let src = "pub fn show(m: Map<Str, Int>) -> Str {\n  \"n = ${m[\"a\"]}\"\n}\n";
    assert_eq!(codes(&check(src)), ["W2003"]);
    let after = fixed(src, "W2003");
    assert!(after.contains(r#"${m["a"] ?? 0}"#), "{after}");
    assert!(check(&after).is_empty());
    // A plain value or an explicit default is fine.
    assert!(check("pub fn show(n: Int?) -> Str {\n  \"${n ?? 1} ${(n ?? 2) + 1}\"\n}\n").is_empty());
}

#[test]
fn short_names_do_not_get_far_suggestions() {
    let ds = check("pub fn main(w: Int) -> Int {\n  xy + w\n}\n");
    assert_eq!(codes(&ds), ["E1001"]);
    assert!(ds[0].fixes.is_empty(), "suggested {:?}", ds[0].fixes.iter().map(|f| &f.title).collect::<Vec<_>>());
}

#[test]
fn while_let_and_dot_lines_check() {
    let src = "enum Turn {\n  Left\n  Right\n}\n\npub fn f(n: Int) -> Turn {\n  var xs = [n]\n  while let Some(x) = xs.pop() {\n    if x > 0 {\n      return .Right\n    }\n  }\n  .Left\n}\n";
    assert!(check(src).is_empty(), "{:?}", check(src).iter().map(|d| &d.message).collect::<Vec<_>>());
}

#[test]
fn decimal_mixing_gets_fixes() {
    // Int literals are Decimals where a Decimal is expected.
    assert!(check("pub fn total(price: Decimal) -> Decimal {\n  let zero: Decimal = 0\n  price * 2 + zero\n}\n").is_empty());
    let src = "pub fn total(price: Decimal) -> Decimal {\n  price * 1.5\n}\n";
    assert_eq!(codes(&check(src)), ["E2013"]);
    let after = fixed(src, "E2013");
    assert!(after.contains("price * 1.5d"), "{after}");
    assert!(check(&after).is_empty());
    let src = "pub fn total(price: Decimal, n: Int) -> Decimal {\n  price * n\n}\n";
    assert_eq!(codes(&check(src)), ["E2013"]);
    let after = fixed(src, "E2013");
    assert!(after.contains("price * n.to_decimal()"), "{after}");
    assert!(check(&after).is_empty());
}

#[test]
fn comparing_an_int_with_a_decimal_gets_a_to_decimal_fix() {
    let src = "const LIMIT: Int = 1000\n\npub fn big(v: Decimal) -> Bool {\n  v.abs() >= LIMIT\n}\n";
    assert_eq!(codes(&check(src)), ["E2013"]);
    let after = fixed(src, "E2013");
    assert!(after.contains("v.abs() >= LIMIT.to_decimal()"), "{after}");
    assert!(check(&after).is_empty());
}

#[test]
fn var_else_unwraps_like_let_else() {
    let src = "pub fn f(xs: List<Int>) -> Int {\n  var n = xs.first() else {\n    return 0\n  }\n  n += 1\n  n\n}\n";
    assert!(check(src).is_empty());
    let bad = "pub fn f(xs: List<Int>) -> Int {\n  var n = xs.first() else {\n    0\n  }\n  n\n}\n";
    assert_eq!(codes(&check(bad)), ["E2001"]);
}

#[test]
fn a_missing_comma_between_list_elements_is_one_error_with_a_fix() {
    let src = "pub type P = { x: Int }\n\npub fn ps() -> List<P> {\n  [\n    P { x: 1 }\n    P { x: 2 }\n  ]\n}\n";
    assert_eq!(codes(&check(src)), ["E0010"]);
    let after = fixed(src, "E0010");
    assert!(after.contains("P { x: 1 },\n"), "{after}");
    assert!(check(&after).is_empty());
}

#[test]
fn ascii_case_functions_exist() {
    let src = "pub fn f(s: Str) -> Bool {\n  s.to_ascii_lower().contains(\"a\") or s.to_ascii_upper() == \"A\"\n}\n";
    assert!(check(src).is_empty());
}

#[test]
fn float_money_fields_warn() {
    let src = "pub type Item = {\n  name: Str\n  price: Float\n}\n";
    assert_eq!(codes(&check(src)), ["W2002"]);
}

#[test]
fn let_else_on_a_result_gets_an_ok_fix() {
    let src = "pub fn f(s: Str) -> Int {\n  let n = Int.parse(s) else {\n    return 0\n  }\n  n + 1\n}\n";
    let ds = check(src);
    assert_eq!(codes(&ds), ["E2001"], "{:?}", ds.iter().map(|d| &d.message).collect::<Vec<_>>());
    let after = fixed(src, "E2001");
    assert!(after.contains("let n = Int.parse(s).ok() else"), "{after}");
    assert!(check(&after).is_empty());
}

#[test]
fn rust_style_try_then_call_gets_a_fix() {
    let src = "pub fn f(s: Str) -> Result<Int, ParseError> {\n  Ok(Int.parse(s)?.abs())\n}\n";
    let ds = check(src);
    assert_eq!(codes(&ds), ["E2001"], "{:?}", ds.iter().map(|d| &d.message).collect::<Vec<_>>());
    assert!(ds[0].message.contains("optional chaining"), "{}", ds[0].message);
    let after = fixed(src, "E2001");
    assert!(after.contains("Ok((Int.parse(s)?).abs())"), "{after}");
    assert!(check(&after).is_empty());
}

#[test]
fn validated_values_read_as_their_base_type() {
    let src = "use std.fs.{RelPath}\n\ntype Name = Str where self.char_count() > 1\n\nfn len(s: Str) -> Int {\n  s.char_count()\n}\n\npub fn f(n: Name, p: RelPath) -> Int {\n  len(n) + n.byte_len() + len(p)\n}\n";
    assert!(check(src).is_empty(), "{:?}", check(src).iter().map(|d| &d.message).collect::<Vec<_>>());
    // Not the other way round.
    let src = "type Name = Str where self.char_count() > 1\n\npub fn f(s: Str) -> Name {\n  s\n}\n";
    assert_eq!(codes(&check(src)), ["E2001"]);
}

#[test]
fn pilot_frictions_are_accepted() {
    // `Some(x)` builds an optional; `return` is a match arm; `env.exit` ends a `let ... else`.
    let src = "use std.env\n\nfn first(xs: List<Int>) -> Int? {\n  if xs.is_empty() { none } else { Some(xs[0]) }\n}\n\nfn pick(r: Result<Int, Str>) -> Int {\n  match r {\n    Ok(v) => v\n    Err(_) => return 0\n  }\n}\n\npub fn main() uses env {\n  let n = first([pick(Ok(1))]) else { env.exit(2) }\n  assert(n == 1)\n}\n";
    assert!(check(src).is_empty(), "{:?}", check(src).iter().map(|d| &d.message).collect::<Vec<_>>());
}

#[test]
fn panics_is_for_tests_only() {
    let src = "fn boom() {\n  panic(\"x\")\n}\n\npub fn f() -> Bool {\n  panics(|| boom())\n}\n\ntest \"boom panics\" {\n  expect panics(|| boom())\n}\n";
    assert_eq!(codes(&check(src)), ["E2024"]);
}

#[test]
fn shadowing_a_module_function_is_explained() {
    let src = "fn total(xs: List<Int>) -> Int {\n  xs.sum()\n}\n\npub fn f(xs: List<Int>) -> Int {\n  let total = total(xs)\n  total\n}\n";
    let ds = check(src);
    assert_eq!(codes(&ds), ["E1006"]);
    assert!(ds[0].message.contains("would shadow a function or constant"), "{}", ds[0].message);
    assert!(aiol_diag::explain("E1006").unwrap().rule.contains("must not reuse the name of a function"));
}

#[test]
fn rust_raw_string_gets_a_fix() {
    let src = "pub fn f() -> Str {\n  r#\"say \"hi\" now\"#\n}\n";
    let after = fixed(src, "E0016");
    assert!(after.contains("r\"\"\"say \"hi\" now\"\"\""), "{after}");
    assert!(check(&after).is_empty(), "{:?}", check(&after));
}

#[test]
fn explicit_type_arguments_bind_the_generics() {
    // `json.decode<T>(...)` (the Rust/TS habit, DOGFOOD row 48) is a call with type arguments.
    let src = "use std.io\nuse std.json\n\ntype P = { name: Str }\n\npub fn main() -> Result<(), json.DecodeError> uses io {\n  let ps = json.decode<List<P>>(\"[]\")?\n  io.print(\"${ps.len()}\")\n  Ok(())\n}\n";
    assert!(check(src).is_empty(), "{:?}", check(src).iter().map(|d| &d.message).collect::<Vec<_>>());
    // The given types are checked like an annotation.
    let wrong = "use std.json\n\npub fn main() {\n  let _n: Int = json.decode<Str>(\"1\").unwrap_or(\"\")\n}\n";
    assert_eq!(codes(&check(wrong)), ["E2001"]);
    // Arity.
    let ds = check("fn id(x: Int) -> Int {\n  x\n}\n\npub fn main() {\n  let _x = id<Int>(1)\n}\n");
    assert_eq!(codes(&ds), ["E2016"], "{:?}", ds.iter().map(|d| &d.message).collect::<Vec<_>>());
    assert!(ds[0].message.contains("takes 0 type arguments, but 1 was given"), "{}", ds[0].message);
}
