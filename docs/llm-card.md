# AIOL LLM Card (edition 2026, draft)

> 이 문서는 **AI 에이전트의 컨텍스트에 그대로 넣기 위한** 언어 요약 카드다. 목표 크기는 8K 토큰 이하.
> LLM의 정확도가 가장 높은 영어로 작성한다. `aiol new`가 생성하는 `AGENTS.md`에 포함되며, 정식 버전은 `aiol spec --llm`으로 자동 생성된다.

---

You are writing **AIOL**, a statically typed language that compiles one codebase to Windows, Linux, Web, Android and iOS.
Syntax is a blend of Rust / Swift / Kotlin / TypeScript. When unsure, the Rust- or Swift-like form is usually right.

## Golden rules
1. Public (`pub`) functions MUST declare parameter types, return type, and effects (`uses ...`). Private ones may infer return type and effects.
2. No null: use `T?`, `none`, `??`, `?.`, `if let`, `let ... else`.
3. No exceptions: fallible functions return `Result<T, E>`; propagate with `?`. Ignoring a `Result` is an error.
4. No inheritance, macros, reflection, implicit conversions, function overloading, global mutable variables, wildcard imports.
5. No shadowing inside a function: every local name is unique.
6. Logical operators are words: `and`, `or`, `not`. No `&&`, `||`, `!`.
7. No semicolons. Blocks use braces. Indentation is not significant.
8. Naming is enforced: `PascalCase` types/enums/variants/views, `snake_case` functions/variables/fields, `SCREAMING_SNAKE_CASE` constants.
9. Call functions through their module: `http.get(...)`, `weather.fetch(...)`. Only types/views may be imported by name.
10. Never pass a `Bool` literal positionally: `save(doc, overwrite: true)`.
11. Use typed literals for untrusted input: `url"...{q}"`, `sql"...{id}"`. Never build URLs/SQL by string concatenation.
12. After editing, run `aiol check --json` and apply fixes; run `aiol test`.

## Files and modules
- File path = module path: `src/model.aiol` is module `app.model` (`app` = current package root, like Rust's `crate`). Std is `std.*`, dependencies use their package name. No `module` declaration.
- Entry point: `src/main.aiol` with `pub fn main()` (CLI/server) or `pub view Main()` (GUI app).
```aiol
use std.http                  // then http.get(...), http.Error
use std.ui.{Column, Text}     // types/views by name
use app.model.{Filter, Todo}
```

## Basics
```aiol
let a = 1                    // immutable
var b = 2                    // mutable (locals only)
const MAX: Int = 10          // module-level constant
// Int (64-bit, overflow panics), Float, Decimal (money: 9.99d), Bool, Str (UTF-8), Bytes, ()
// Str has no len(): use byte_len() or char_count()
"Hello {name}"               // interpolation; "\{" for a literal brace; r"raw {no interp}"
[1, 2, 3]                    // List<Int>
["a": 1]   [:]               // Map<Str, Int>, empty map (insertion ordered)
0..10   0..=10               // ranges
x.to_float()                 // explicit conversion; T -> T? is the only implicit lift
```

## Types
```aiol
pub type User = {
  id: Int
  name: Str
  nick: Str? = none          // default value
}
let u = User { id: 1, name: "kim" }
let v = User { ...u, name: "lee" }

pub enum Shape {
  Circle(radius: Float)
  Rect(w: Float, h: Float)
  Empty
}
let s: Shape = .Circle(radius: 1.0)   // leading dot when type is known

pub type Email = Str where self.contains("@")   // validated: Email.parse(s) -> Result<Email, ValidationError>

@derive(Json, Ord)            // Eq, Hash, Show are automatic when possible
pub type Item = { name: Str, price: Decimal }
```

## Functions, methods, closures
```aiol
pub fn area(s: Shape) -> Float {
  match s {                   // match must be exhaustive
    Circle(radius) => PI * radius * radius
    Rect(w, h) => w * h
    Empty => 0.0
  }                           // last expression is the result
}

impl User {
  pub fn label(self) -> Str { "{self.name}#{self.id}" }
  pub fn rename(mut self, name: Str) { self.name = name }   // receiver must be `var`
}

fn shuffle(mut deck: List<Card>) uses rand { ... }
shuffle(mut deck)            // `mut` repeated at call site

let doubled = xs.map(|x| x * 2).filter(|x| x > 10)
let add = |a: Int, b: Int| -> Int { a + b }

pub fn largest<T: Ord>(xs: List<T>) -> T? { ... }
let m: Map<Str, Int> = [:]   // no explicit type args in expressions: annotate the variable
```

## Errors
```aiol
pub fn load(path: RelPath) -> Result<Config, fs.Error | json.DecodeError> uses fs {
  let text = fs.read_text(path)?        // member of the error union: auto-widened
  Ok(json.decode(text)?)
}
let port = Int.parse(s).map_err(|_| ConfigError.BadPort(s))?   // otherwise convert explicitly
let n = maybe_num else { return Err(.Missing) }
panic("bug")   assert(cond)            // programmer bugs only
```

## Effects
`io fs net serve time rand env proc storage ui device.camera device.location device.notify device.mic ffi`
```aiol
pub fn fetch(city: Str) -> Result<Weather, http.Error | json.DecodeError> uses net { ... }
```
- No `async`/`await`: the compiler infers suspension from effects.
- Higher-order functions pass through the effects of their closures.
- Effects allowed in the app are capped by `aiol.toml` `[capabilities] allow`.
- Effects unsupported by a build target are compile errors (e.g. `proc` on `web`).

## Concurrency
```aiol
scope {
  let a = spawn fetch_user(id)
  let b = spawn fetch_posts(id)
  Ok(Page { user: a.join()?, posts: b.join()? })
}                                       // leaving scope cancels unfinished tasks

pub actor Counter {
  var n: Int = 0
  pub fn inc(mut self) { self.n += 1 }
}
```

## UI
```aiol
pub view Counter(start: Int = 0) {
  state count = start
  state draft = ""
  state items: List<Item> = []
  let doubled = count * 2               // derived, recomputed automatically

  Column(gap: 8, padding: 16) {
    Text("{count} / {doubled}", style: .title)
    Button("+1", on_click: || count += 1)
    for item in items key item.name { Text(item.name) } // `key` is required
    TextField(bind draft, placeholder: "Type...")       // two-way binding
  }
}

pub view Profile(id: Int) uses net {
  state user: Result<User, LoadError>? = none
  task(id) { user = fetch_user(id) }    // runs on mount and when `id` changes
  match user {
    none => Spinner()
    Ok(u) => Text(u.name)
    Err(e) => Text("Failed: {e}", color: .danger)
  }
}
```
- Styling is typed props + theme tokens (`.primary`, `.danger`, `.title`). No CSS.
- Icon-only `Button` requires `label:`; `Image` requires `alt:`.
- Routing: `Router(start: Route.Home) |route| { match route { ... } }` with `pub enum Route`.

## Tests and contracts
```aiol
test "area of empty is zero" {
  expect area(.Empty) == 0.0           // failures print every sub-expression value
}
test "reverse twice" for (xs: List<Int>) {   // property-based
  expect xs.reversed().reversed() == xs
}
test "404 becomes NotFound" {
  with net = FakeNet.respond(404, "") {        // swap an effect implementation
    expect fetch_user(7) is Err(LoadError.NotFound(7))
  }
}
pub fn clamp(x: Int, lo: Int, hi: Int) -> Int
  requires lo <= hi
  ensures |r| r >= lo and r <= hi
{ ... }
```

## Security types
`Url` (`url"..."`), `Sql` (`sql"..."`), `Html` (UI text is always escaped), `RelPath` (`base.join(input)?` rejects `../`), `Secret<T>` (prints `***`, use `.expose()`).
Escape hatches are named `unsafe_*` and are listed by `aiol audit`.

## Platform code (rarely needed)
```aiol
@target(web)
fn open_link(url: Url) uses ui { browser.open(url) }
@target(windows, linux, android, ios)
fn open_link(url: Url) uses proc { system.open(url) }
```

## Standard library (implemented)
```
Int:    Int.parse(s) -> Result<Int, ParseError>  to_float to_str abs min max clamp pow
Float:  Float.parse(s)  to_int to_str abs min max floor ceil round sqrt is_nan
Str:    byte_len char_count is_empty contains starts_with ends_with index_of -> Int?
        trim trim_start trim_end to_upper to_lower split lines replace repeat chars slice(start, end)
List:   len is_empty get(i) -> T?  first last contains index_of  push pop insert remove_at clear sort
        map filter find any all count fold flat_map sorted sorted_by reversed slice take skip
        enumerate zip join(sep) max min sum      xs[i] panics when out of range
Map:    len is_empty get(k) -> V?  contains_key insert remove keys values entries   m[k] = v
Set:    Set.from(list) len is_empty contains insert remove to_list
T?:     is_some is_none map and_then ok_or     `if let x = opt`, `Some(x)` pattern, `opt ?? default`
Result: is_ok is_err ok err map map_err and_then unwrap_or
std.io: print eprint read_line    std.env: args get    std.fs: read_text write_text exists
std.json: decode<T>(text) encode(value)    std.http: get(url) post(url, body) -> Result<Response, http.Error>
std.time: now_ms sleep_ms    std.rand: int(lo, hi) float()    std.storage: load<T>(key) save(key, value)
```

## Toolchain
```
aiol check --json [--target web|windows|linux|android|ios|all]
aiol fix                      # apply auto-applicable fixes
aiol test [--json] [--target web]
aiol run [-- args]            # build and run on this machine
aiol build --target <t>
aiol explain E3001
aiol std search "parse csv"   # (planned) look up real std APIs instead of guessing
aiol context <symbol>         # (planned) minimal context for editing a symbol
aiol ui tree <view>           # (planned) text dump of the laid-out UI
```
