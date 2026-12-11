# AIOL LLM Card (edition 2026, draft)

> 이 문서는 **AI 에이전트의 컨텍스트에 그대로 넣기 위한** 언어 요약 카드다. LLM의 정확도가 가장 높은 영어로 작성한다.
> `aiol new`가 생성하는 `AGENTS.md`와 `aiol spec`에는 이 컴파일러가 구현한 부분만 들어간다: `planned:begin`~`planned:end` 구간은 빠진다.
> 카드는 매 작업마다 통째로 읽히는 고정 비용이다. 고치기 전에 [06-token-budget.md](06-token-budget.md)의 규칙과 체크리스트를 따른다.

---

You are writing **AIOL**, a statically typed language that compiles one codebase to Windows, Linux, Web, Android and iOS.
Syntax is a blend of Rust / Swift / Kotlin / TypeScript. When unsure, the Rust- or Swift-like form is usually right.

## Golden rules
1. Public (`pub`) functions MUST declare parameter types, return type, and effects (`uses ...`). Private ones may infer return type and effects.
2. No null: use `T?`, `none`, `??`, `?.`, `if let`, `let ... else`.
3. No exceptions: fallible functions return `Result<T, E>`; propagate with `?`. Ignoring a `Result` is an error.
4. No inheritance, macros, reflection, implicit conversions, function overloading, global mutable variables, wildcard imports.
5. No shadowing: a local name is unique in its function and must not reuse a function, constant or module name of the file (`let total = total(xs)` is an error).
6. Logical operators are words: `and`, `or`, `not`. No `&&`, `||`, `!`.
7. No semicolons. Blocks use braces. Indentation is not significant.
   Strings interpolate `"${x}"` (as in Kotlin or JS), never `"{x}"`: braces alone are text.
8. Naming is enforced: `PascalCase` types/enums/variants, `snake_case` functions/variables/fields, `SCREAMING_SNAKE_CASE` constants.
9. Call functions through their module: `http.get(...)`, `weather.fetch(...)`. Only types may be imported by name.
10. Never pass a `Bool` literal positionally: `save(doc, overwrite: true)`.
11. Build URLs with `url"...${q}"` (it percent-encodes), never by concatenation. Check file names from input with `RelPath` (see Security types).
12. After editing, run `aiol check` and apply its fixes (`aiol run`, `aiol test` and `aiol build` check too).

Not in this compiler yet, so do not use: `view`/UI, `scope`/`spawn`, `actor`, `Bytes`, `ensures`, `@target`, `sql"..."`, `Secret<T>`, `Html`.

## Files and modules
- File path = module path: `src/model.aiol` is module `app.model` (`app` = current package root, like Rust's `crate`). Std is `std.*`, dependencies use their package name. No `module` declaration.
- Entry point: `src/main.aiol` with `pub fn main()`.
- `main` may return `Result<(), E>`: an `Err(e)` prints `error: <e>` to stderr (`<e>` as `"${e}"` shows it: `BadCount(text: "x")` for an enum) and exits with status 1. For your own message, `io.eprint` it and `env.exit(1)`. `env.exit(code)` ends the program anywhere (it never returns). A helper that always exits can say so: `fn usage() -> Never uses io, env { io.eprint(USAGE); env.exit(2) }`, and then ends a `let ... else` block. `env.args()[0]` is the program; `io.print` always adds a newline.
```aiol
use std.http                  // then http.get(...), http.Error
use std.fs.{RelPath}          // types by name
use app.model.{Filter, Todo}
```

## Basics
```aiol
let a = 1                    // immutable
var b = 2                    // mutable (locals only)
const MAX: Int = 10          // module-level constant
// Int (64-bit, overflow panics), Float, Decimal (money: 9.99d), Bool, Str (UTF-8), ()
// Int `/` truncates toward zero, `%` has the sign of the left side: -7 / 2 == -3, -7 % 2 == -1
// Str has no len(): use byte_len() or char_count(); slice and find count characters
"Hello ${name}"               // interpolation is ${expr}; { and } are plain text: "{a: 1}"
// escapes \n \t \r \0 \\ \" \$ \u{1F600}; "\${x}" is the text ${x}
r"C:\raw\${x}"              // raw: no escapes, no interpolation
r"""{"a": 1}"""             // triple quotes may contain `"` and newlines (common indent removed)
[1, 2, 3]                    // List<Int>
["a": 1]                     // Map<Str, Int> (insertion ordered); `[:]` is an empty map
0..10                        // range without 10; `0..=10` includes it
x.to_float()                 // explicit conversion; T -> T? is the only implicit lift
price * 2 + 0.5d             // Decimal: exact, any size (+ - * never round or overflow); Int literals fit, Float does not
                             // `/` keeps 20 places; d.round(2), d.to_fixed(2); halves round away from zero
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

@derive(Ord)                  // Eq, Hash, Show and JSON are automatic when possible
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
  pub fn label(self) -> Str { "${self.name}#${self.id}" }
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
let len = (fs.read_text(path)?).char_count()   // `x?.f()` would be optional chaining
let n = maybe_num else { return Err(.Missing) }   // `let Some(n) = maybe_num else` works too; `let Ok(v) = res else` = `let v = res.ok() else`
let people: List<Person> = json.decode(text)?        // no `f<T>(...)`: annotate the variable
let v = match parse(s) {
  Ok(v) => v
  Err(e) => return Err(.Bad(e))       // return / break / continue work as match arms
}
panic("bug")                          // programmer bugs only; also assert(cond)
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

## Tests and contracts
```aiol
test "area of empty is zero" {
  expect area(.Empty) == 0.0           // failures print every sub-expression value
}
test "index out of range panics" {
  expect panics(|| [1, 2][5])          // panics(f): did f panic? (tests only)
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
{ ... }
```

## Security types
- `Url`: `url"https://x.org/s?q=${q}"` percent-encodes interpolated values.
- `fs.RelPath`: a relative path that cannot leave its directory. `fs` functions take a `Str`, so check every file name that comes from input:
  `(RelPath.parse("notes")?).join(name)?` is `Err` for `../x`, `/etc/x`, `a/../../x`. A `RelPath` reads as a `Str`.
- Any `type X = Str where <rule>` gets `X.parse(s) -> Result<X, ValidationError>` and reads as its base type.

## Standard library
<!-- std:begin (generated from std/*.aiol by `aiol spec std`; `AIOL_BLESS=1 cargo test` updates it) -->
```
Int:      Int.parse(text: Str) -> Result<Int, ParseError> · to_float() -> Float · to_str() -> Str
          abs() -> Int · min(other: Int) -> Int · max(other: Int) -> Int
          clamp(lo: Int, hi: Int) -> Int · pow(exp: Int) -> Int · to_decimal() -> Decimal
Float:    Float.parse(text: Str) -> Result<Float, ParseError> · to_int() -> Int · to_str() -> Str
          abs() -> Float · min(other: Float) -> Float · max(other: Float) -> Float
          floor() -> Float · ceil() -> Float · round() -> Float · to_fixed(digits: Int) -> Str
          sqrt() -> Float · is_nan() -> Bool
Decimal:  Decimal.parse(text: Str) -> Result<Decimal, ParseError> · round(places: Int) -> Decimal
          to_fixed(digits: Int) -> Str · to_str() -> Str · to_float() -> Float · to_int() -> Int
          abs() -> Decimal · min(other: Decimal) -> Decimal · max(other: Decimal) -> Decimal
Str:      byte_len() -> Int · char_count() -> Int · is_empty() -> Bool · is_ascii_digit() -> Bool
          is_ascii_letter() -> Bool · contains(part: Str) -> Bool
          starts_with(prefix: Str) -> Bool · ends_with(suffix: Str) -> Bool
          strip_prefix(prefix: Str) -> Str? · strip_suffix(suffix: Str) -> Str?
          index_of(part: Str) -> Int? · trim() -> Str · trim_start() -> Str · trim_end() -> Str
          to_upper() -> Str · to_lower() -> Str · split(sep: Str) -> List<Str>
          words() -> List<Str> · lines() -> List<Str> · replace(from: Str, to: Str) -> Str
          repeat(count: Int) -> Str · pad_start(width: Int, fill: Str) -> Str
          pad_end(width: Int, fill: Str) -> Str · chars() -> List<Str> · code_points() -> List<Int>
          Str.from_code_point(code: Int) -> Str? · slice(start: Int, end: Int) -> Str
List:     len() -> Int · is_empty() -> Bool · get(index: Int) -> T? · first() -> T?
          last() -> T? · contains(item: T) -> Bool · index_of(item: T) -> Int? · mut push(item: T)
          mut pop() -> T? · mut insert(index: Int, item: T) · mut remove_at(index: Int) -> T
          mut clear() · mut sort() · map<U>(f: fn(T) -> U) -> List<U>
          filter(keep: fn(T) -> Bool) -> List<T> · find(pred: fn(T) -> Bool) -> T?
          any(pred: fn(T) -> Bool) -> Bool · all(pred: fn(T) -> Bool) -> Bool
          count(pred: fn(T) -> Bool) -> Int · fold<A>(init: A, f: fn(A, T) -> A) -> A
          flat_map<U>(f: fn(T) -> List<U>) -> List<U> · sorted() -> List<T>
          sorted_by<K>(key: fn(T) -> K) -> List<T> · reversed() -> List<T>
          slice(start: Int, end: Int) -> List<T> · take(count: Int) -> List<T>
          skip(count: Int) -> List<T> · enumerate() -> List<(Int, T)>
          zip<U>(other: List<U>) -> List<(T, U)> · join(sep: Str) -> Str · max() -> T?
          min() -> T? · sum() -> T
Map:      len() -> Int · is_empty() -> Bool · get(key: K) -> V? · contains_key(key: K) -> Bool
          mut insert(key: K, value: V) · mut remove(key: K) · keys() -> List<K>
          values() -> List<V> · entries() -> List<(K, V)>
Set:      Set.from(items: List<T>) -> Set<T> · len() -> Int · is_empty() -> Bool
          contains(item: T) -> Bool · mut insert(item: T) · mut remove(item: T)
          to_list() -> List<T>
T?:       is_some() -> Bool · is_none() -> Bool · map<U>(f: fn(T) -> U) -> U?
          and_then<U>(f: fn(T) -> U?) -> U? · ok_or<E>(err: E) -> Result<T, E>
Result:   is_ok() -> Bool · is_err() -> Bool · ok() -> T? · err() -> E?
          map<U>(f: fn(T) -> U) -> Result<U, E> · map_err<F>(f: fn(E) -> F) -> Result<T, F>
          and_then<U>(f: fn(T) -> Result<U, E>) -> Result<U, E> · unwrap_or(default: T) -> T
FakeNet:  FakeNet.respond(status: Int, body: Str) -> NetProvider
Url:      Url.parse(text: Str) -> Result<Url, ParseError> · to_str() -> Str
types:    type ValidationError = { message: Str } · type ParseError = { message: Str }
use std.io  (uses io)
    io.print(text: Str) · io.eprint(text: Str) · io.read_line() -> Str? · io.read_all() -> Str
use std.env  (uses env)
    env.args() -> List<Str> · env.get(name: Str) -> Str? · env.exit(code: Int) -> Never
use std.fs  (uses fs)
    fs.read_text(path: Str) -> Result<Str, Error>
    fs.write_text(path: Str, text: Str) -> Result<(), Error> · fs.exists(path: Str) -> Bool
    fs.is_dir(path: Str) -> Bool · fs.list_dir(path: Str) -> Result<List<Str>, Error>
    fs.create_dir(path: Str) -> Result<(), Error> · fs.remove(path: Str) -> Result<(), Error>
    enum fs.Error { NotFound(path: Str), Denied(path: Str), Other(message: Str) }
    type fs.RelPath = Str where … (`RelPath.parse(s)`)
    RelPath.join(rest: Str) -> Result<RelPath, ValidationError>
use std.json
    json.decode<T>(text: Str) -> Result<T, DecodeError> · json.encode<T>(value: T) -> Str
    type json.DecodeError = { message: Str }
use std.http  (uses net)
    http.get(url: Url) -> Result<Response, Error>
    http.post(url: Url, body: Str) -> Result<Response, Error>
    type http.Response = { status: Int, body: Str }
    enum http.Error { Network(message: Str), Timeout }
use std.time  (uses time)
    time.now_ms() -> Int · time.sleep_ms(ms: Int)
use std.rand  (uses rand)
    rand.int(lo: Int, hi: Int) -> Int · rand.float() -> Float
use std.storage  (uses storage)
    storage.load<T>(key: Str) -> T? · storage.save<T>(key: Str, value: T)
Behavior (from the doc comments):
  Int.parse: Parse a decimal integer: optional `+`/`-`, then ASCII digits (`"42"`, `"-7"`, `"007"`); no spaces or `_`; `Err` when out of range.
  Decimal.parse: Parse a number such as `"19.99"`, `"-2"` or `"1.5e3"` exactly; a `.` needs digits on both sides (`".5"` is an error).
  Decimal.round: Rounded to `places` decimals (0 to 30), halves away from zero: `2.345d.round(2)` is `2.35`.
  Decimal.to_fixed: Text with exactly `digits` decimals, rounding halves away from zero: `2.5d.to_fixed(2)` is `"2.50"`.
  Str.is_ascii_digit: True if the string is non-empty and every character is `0`-`9`.
  Str.split: Pieces between occurrences of `sep`, empty ones kept: `"a,,b"` → `["a", "", "b"]`, `""` → `[""]` (an empty `sep` splits into characters).
  Str.lines: The lines, without line endings (`\n` or `\r\n`); no empty last line for a trailing newline; `""` → `[]`.
  Str.words: Split on runs of ASCII whitespace: the words, never empty (`" a b "` → `["a", "b"]`).
  Str.trim: Without leading and trailing ASCII whitespace (space, `\t`, `\n`, `\r`, `\v`, `\f`).
  Str.chars: The characters (code points) as one-character strings.
  List.sorted_by: A copy sorted by `key(element)`, ascending (stable). Tuple keys sort by each part in turn: `ps.sorted_by(|p| (-p.score, p.name))` is highest score first, then by name.
  io.read_line: Read one line from standard input (without `\n` or `\r\n`); `none` at end of input.
  fs.write_text: Create or overwrite a file with exactly `text` (no newline is added).
  io.read_all: All remaining standard input as text (`""` when there is none); invalid UTF-8 becomes U+FFFD.
  env.args: Command-line arguments; index 0 is the program itself, so the first user argument is `args.get(1)`.
  env.exit: End the program now with exit status `code` (0 means success); never returns, so it can end a `let ... else` block. Output printed so far is flushed.
`mut` = changes the receiver (call it on a `var`). This is all of std: `aiol query <Type.method>` adds only the doc comment, `aiol std search "<need>"` finds a function by what it does.
```
<!-- std:end -->
JSON: `json.decode` needs no derive. Unknown keys are ignored; a missing or `null` key is `none` for `T?`, else an error; `Int` takes only integer literals.
Indexing: `xs[i]` panics when out of range (use `xs.get(i)` for an optional); `m[k]` is `V?` like `m.get(k)`; `m[k] = v` inserts.
Optionals: `opt ?? default`, `if let x = opt { ... }`, `Some(x)` in patterns, `none`. A plain value or `Some(x)` makes a `T?`. A name pattern unwraps only at the top (`if let x = opt`, `match opt { none => 0, x => x }`); inside a variant or tuple it binds the whole `T?`. In strings write `"${opt ?? 0}"`: a bare `T?` shows as `none` (warning W2003).

## A complete program
```aiol check
use std.io
use std.env
use std.fs

pub type WordCount = {
  word: Str
  count: Int
}

/// The `limit` most frequent words, most frequent first.
pub fn top_words(text: Str, limit: Int) -> List<WordCount> {
  var counts: Map<Str, Int> = [:]
  for line in text.lines() {
    for raw in line.split(" ") {
      let word = raw.trim().to_lower()
      if word.is_empty() {
        continue
      }
      counts[word] = (counts.get(word) ?? 0) + 1
    }
  }
  counts.entries()
    .map(|e| WordCount { word: e.0, count: e.1 })
    .sorted_by(|w| -w.count)
    .take(limit)
}

/// Usage: wordcount <file> [limit]
pub fn main() -> Result<(), fs.Error> uses io, env, fs {
  let args = env.args()
  let path = args.get(1) ?? "notes.txt"
  let limit = Int.parse(args.get(2) ?? "3").unwrap_or(3)
  let text = fs.read_text(path)?
  for wc in top_words(text, limit) {
    io.print("${wc.word}: ${wc.count}")
  }
  Ok(())
}

test "most frequent first" {
  let top = top_words("b a b\nc B a", 2)
  expect top == [WordCount { word: "b", count: 3 }, WordCount { word: "a", count: 2 }]
}

test "never more than limit" for (text: Str, limit: Int) {
  expect top_words(text, limit.clamp(0, 5)).len() <= 5
}
```

## Toolchain
```
aiol check                    # errors and warnings with fixes (`--json` for programs)
aiol fix                      # apply the auto-applicable fixes
aiol run [-- args]            # build for this machine and run (the first `--` is not passed on)
aiol test [--filter F]        # run the `test` blocks
aiol build --target <t>       # into dist/<t>/ (to run many inputs fast)
aiol explain E3001
aiol std search "parse csv"   # find std APIs that the list above does not show
aiol query <symbol>           # signature, effects, doc, location
aiol context <symbol>         # source, uses, callers and tests of one symbol (also refs, callers, edit)
```

<!-- planned:begin -->
## Planned (not in the compiler yet)

### Concurrency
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

### UI
```aiol
pub view Counter(start: Int = 0) {
  state count = start
  state draft = ""
  state items: List<Item> = []
  let doubled = count * 2               // derived, recomputed automatically

  Column(gap: 8, padding: 16) {
    Text("${count} / ${doubled}", style: .title)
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
    Err(e) => Text("Failed: ${e}", color: .danger)
  }
}
```
- Styling is typed props + theme tokens (`.primary`, `.danger`, `.title`). No CSS.
- Icon-only `Button` requires `label:`; `Image` requires `alt:`.
- A GUI app's entry point is `pub view Main()`.
- Routing: `Router(start: Route.Home) |route| { match route { ... } }` with `pub enum Route`.

### Platform code (rarely needed)
```aiol
@target(web)
fn open_link(url: Url) uses ui { browser.open(url) }
@target(windows, linux, android, ios)
fn open_link(url: Url) uses proc { system.open(url) }
```

### Other
```aiol
pub fn clamp(x: Int, lo: Int, hi: Int) -> Int
  requires lo <= hi
  ensures |r| r >= lo and r <= hi
{ ... }
```
- Security types: `sql"...${id}"`, `Secret<T>`, `Html`; `aiol audit`.
- `aiol ui tree <view>`: a text dump of the laid-out UI.
<!-- planned:end -->
