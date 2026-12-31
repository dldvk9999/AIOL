# AIOL LLM Card (edition 2026, draft)

> 이 문서는 **AI 에이전트의 컨텍스트에 그대로 넣기 위한** 언어 요약 카드다. LLM의 정확도가 가장 높은 영어로 작성한다.
> `aiol new`가 생성하는 `AGENTS.md`와 `aiol spec`에는 이 컴파일러가 구현한 부분만 들어간다: `planned:begin`~`planned:end` 구간은 빠진다.
> 카드는 매 작업마다 통째로 읽히는 고정 비용이다. 고치기 전에 [06-token-budget.md](06-token-budget.md)의 규칙과 체크리스트를 따른다.

---

You are writing **AIOL**, a statically typed language that compiles one codebase to Windows, Linux, Web, Android and iOS.
Write it as you would write Rust. This card lists every difference that matters; the std list below is all of std.

## Rust → AIOL
| Rust | AIOL |
|---|---|
| `i64` `f64` `bool` `String`/`&str` | `Int` (64-bit, overflow panics) `Float` `Bool` `Str` (UTF-8); exact money: `Decimal` (`9.99d`) |
| `Vec<T>` `HashMap` `HashSet` | `List<T>` `[1, 2]`, `Map<K, V>` `["a": 1]` `[:]` (insertion ordered), `Set<T>` `Set.from(xs)` |
| `Option<T>` `Some(x)` `None` | `T?`, a plain value or `Some(x)`, `none`; `opt ?? default`, `opt?.field` |
| `let mut x` | `var x` (locals only; no global mutable state) |
| shadowing | none: a local cannot take the name of a local still in scope, or of the file's functions, constants and modules (`let total = total(xs)` is an error); separate loops, branches and `match` arms may reuse a name |
| `struct P { x: i64 }` | `type P = { x: Int }` (fields on their own lines, or comma-separated; `nick: Str? = none` is a default); `P { x: 1 }`, `P { x }`, `P { ...p, x: 2 }` |
| `enum E { A(i64), B }` | `enum E { A(n: Int) B }`, one variant per line, fields named; `E.A(n: 1)`, or `.A(n: 1)` where the type is known; pattern `A(n)` |
| `impl P { fn f(&self) fn g(&mut self) fn new() -> Self }` | `impl P { fn f(self) fn g(mut self) fn new() -> P }`; `P.new()`; call `g` on a `var` |
| `&` `&mut` `Box` lifetimes traits macros | none (values, no references); generics: `fn f<T: Ord>(xs: List<T>)`, called `f(xs)` or `f<Int>(xs)` |
| `&&` `\|\|` `!` | `and` `or` `not` |
| `;` | none: one statement per line |
| `println!("{x}")` `format!` | `io.print("${x}")` (adds `\n`), `io.eprint`; any value interpolates with `"${expr}"`; `{` `}` alone are text |
| `x as f64` `n.to_string()` | `x.to_float()` `n.to_str()`; no implicit conversions (only `T` → `T?`) |
| `s.len()` | `s.byte_len()` or `s.char_count()`; `slice` and `index_of` count characters; `chars()` gives one-character `Str`s (no `char`) |
| `xs.iter().map(f).collect()` | `xs.map(f)` (List methods are eager; no iterators) |
| `(0..n).rev()` | ranges `0..n`, `0..=n` only in `for`; `xs.reversed()`, `xs.slice(a, b)` |
| `s.parse::<i64>()` | `Int.parse(s)` → `Result<Int, ParseError>` |
| `.unwrap()` `.expect()` | none: `?`, `match`, `if let`, `let x = opt else { return ... }`, `.unwrap_or(d)`, `.unwrap_or_else(\|e\| ...)` |
| `std::process::exit(2)` | `env.exit(2)` (returns `Never`; output so far is flushed) |
| `#[test] fn t() { assert_eq!(a, b) }` | `test "name" { expect a == b }` in the same file, run by `aiol test` |
| bit operators | none |

Same as Rust: `if` and `match` are expressions and the last expression is the result; `loop`, `while`, `while let`, `for (i, x) in xs.enumerate()`, `break`, `continue`, `return`, `+=`; tuples `(a, b)` and `t.0`; closures `|x| x + 1`, `|(i, x)| ...`; `?` on `Result`; match guards `x if x > 0 =>`. Int `/` truncates toward zero and `%` has the sign of the left side.

## Rules Rust does not have
1. `pub fn` declares parameter types, return type and effects: `pub fn load(p: Str) -> Result<Str, fs.Error> uses fs`. Effects: `io fs net time rand env storage`, capped by `aiol.toml` `[capabilities] allow`. Private functions may infer return type and effects.
2. Entry point: `pub fn main() uses io, env` in `src/main.aiol`. It may return `Result<(), E>`: `Err(e)` prints `error: <e>` (as `"${e}"` shows it) and exits 1. `env.args()[0]` is the program.
3. `use std.io`, then `io.print(...)`: functions are always called through their module, and only types are imported by name (`use std.fs.{RelPath}`). `src/model.aiol` is module `app.model`.
4. Naming is enforced: `PascalCase` types and variants, `snake_case` functions and locals, `SCREAMING_SNAKE_CASE` constants (`const MAX: Int = 10`).
5. Never pass a `Bool` literal positionally: `save(doc, overwrite: true)`.
6. Errors: `Result<T, A | B>` takes an error union and `?` widens into it; otherwise `.map_err(|_| MyError.Bad(s))?`. `f()?.g()` is optional chaining, so write `(f()?).g()`.
7. `let n = opt else { ... }` (or `var n = ...`) unwraps an optional; `let Num(n) = v else`, `let Some(Cell(to)) = x else` and `let Ok(v) = res else` work as in Rust. A helper that always exits returns `Never` (`fn usage() -> Never uses io, env` whose last line is `env.exit(2)`).
8. Closures cannot change captured `var`s: use a `for` loop.
9. Strings: escapes `\n \t \r \0 \\ \" \$ \u{1F600}`; raw `r"C:\x"`, and `r"""{"a": 1}"""` may hold `"` and newlines.
10. Decimal has no size limit: `+ - *` are exact, `/` keeps 20 places (`a.div_round(b, 4)` rounds once, exactly), `d.round(2)` and `d.to_fixed(2)` round halves away from zero; a value shows the decimals it has (`2.50d`, `x.round(4)` shows 4), `.normalize()` drops trailing zeros; Int literals fit where a Decimal is expected, Float literals do not.
11. After editing, run `aiol check` and apply its fixes (`aiol run`, `aiol test` and `aiol build` check too).

Not in this compiler yet, so do not use: widgets beyond `std.ui`, `scope`/`spawn`, `actor`, `ensures`, `@target`, `sql"..."`, `Secret<T>`, `Html`.

## Security types
- `Url`: `url"https://x.org/s?q=${q}"` percent-encodes interpolated values; a `Url` value at the very start goes in as it is (`url"${base}/s?q=${q}"`, with `base` from `Url.parse`).
- `fs.RelPath`: a relative path that cannot leave its directory. `fs` functions take a `Str`, so check every file name that comes from input:
  `RelPath.parse("${name}.txt")?` (in the current directory) or `(RelPath.parse("notes")?).join(name)?` is `Err` for `../x`, `/etc/x`, `a/../../x`; `join` drops `.` parts. A `RelPath` reads as a `Str`.
- Confine the program in `aiol.toml`: `[capabilities.fs]` `read = ["public"]` `write = ["out"]` (folders) and `[capabilities.net]` `hosts = ["localhost"]`. Other paths (after `..` and links) give `Denied(path)` (`fs.exists` is false); other hosts, redirects too, give `http.Error.Denied(host)` and get no request.
- Any `type X = Str where <rule>` gets `X.parse(s) -> Result<X, ValidationError>` and reads as its base type.

## Standard library
<!-- std:begin (generated from std/*.aiol by `aiol spec std`; `AIOL_BLESS=1 cargo test` updates it) -->
```
Short signatures: parameter names only, no `()` on a method without arguments, and no return type when it is `Bool`, `Int`, `()` or the receiver's own type.
Int:      Int.parse(text) -> Result<Int, ParseError> · to_float -> Float · to_str -> Str · abs
          min(other) · max(other) · clamp(lo, hi) · pow(exp) · to_decimal -> Decimal
          checked_add(other) -> Int? · checked_sub(other) -> Int? · checked_mul(other) -> Int?
          checked_div(other) -> Int?
Float:    Float.parse(text) -> Result<Float, ParseError> · to_int · to_str -> Str · abs
          min(other) · max(other) · floor · ceil · round · to_fixed(digits) -> Str · sqrt
          is_nan
Decimal:  Decimal.parse(text) -> Result<Decimal, ParseError> · round(places)
          div_round(other, places) · to_fixed(digits) -> Str · to_str -> Str · normalize
          to_float -> Float · to_int · abs · min(other) · max(other)
Str:      byte_len · char_count · is_empty · is_ascii_digit · is_ascii_letter · contains(part)
          starts_with(prefix) · ends_with(suffix) · strip_prefix(prefix) -> Str?
          strip_suffix(suffix) -> Str? · index_of(part) -> Int? · trim · trim_start · trim_end
          to_upper · to_lower · to_ascii_upper · to_ascii_lower · split(sep) -> List<Str>
          words -> List<Str> · lines -> List<Str> · replace(from, to) · repeat(count)
          pad_start(width, fill) · pad_end(width, fill) · chars -> List<Str>
          code_points -> List<Int> · Str.from_code_point(code) -> Str? · slice(start, end)
          to_bytes -> Bytes
List:     List.repeat(item, count) · len · is_empty · get(index) -> T? · first -> T?
          last -> T? · contains(item) · index_of(item) -> Int? · position(pred) -> Int?
          mut push(item) · mut pop -> T? · mut insert(index, item) · mut remove_at(index) -> T
          mut clear · mut sort · map(f) -> List<U> · filter(keep) · find(pred) -> T? · any(pred)
          all(pred) · count(pred) · fold(init, f) -> A · flat_map(f) -> List<U> · sorted
          sorted_by(key) · reversed · slice(start, end) · take(count) · skip(count)
          enumerate -> List<(Int, T)> · zip(other) -> List<(T, U)> · join(sep) -> Str · max -> T?
          min -> T? · sum -> T
Map:      len · is_empty · get(key) -> V? · contains_key(key) · mut insert(key, value)
          mut remove(key) · keys -> List<K> · values -> List<V> · entries -> List<(K, V)>
Set:      Set.from(items) · len · is_empty · contains(item) · mut insert(item)
          mut remove(item) · to_list -> List<T>
T?:       is_some · is_none · map(f) -> U? · and_then(f) -> U? · ok_or(err) -> Result<T, E>
Result:   is_ok · is_err · ok -> T? · err -> E? · map(f) -> Result<U, E>
          map_err(f) -> Result<T, F> · and_then(f) -> Result<U, E> · unwrap_or(default) -> T
          unwrap_or_else(f) -> T
types:    type ValidationError = { message: Str } · type ParseError = { message: Str }
use std.io  (uses io)
    io.print(text) · io.eprint(text) · io.read_line() -> Str? · io.read_all() -> Str
use std.env  (uses env)
    env.args() -> List<Str> · env.get(name) -> Str? · env.exit(code) -> Never
use std.fs  (uses fs)
    fs.read_text(path) -> Result<Str, Error> · fs.write_text(path, text) -> Result<(), Error>
    fs.read_bytes(path) -> Result<Bytes, Error> · fs.write_bytes(path, data) -> Result<(), Error>
    fs.exists(path) · fs.is_dir(path) · fs.info(path) -> Result<Info, Error>
    fs.list_dir(path) -> Result<List<Str>, Error> · fs.create_dir(path) -> Result<(), Error>
    fs.remove(path) -> Result<(), Error>
    enum fs.Error { NotFound(path: Str), Denied(path: Str), Other(message: Str) }
    enum fs.Kind { File, Dir, Link, Other } · type fs.Info = { kind: Kind, size: Int }
    type fs.RelPath = Str where … (`RelPath.parse(s)`)
    RelPath.join(rest) -> Result<RelPath, ValidationError>
use std.json
    json.decode<T>(text) -> Result<T, DecodeError> · json.encode<T>(value) -> Str
    type json.DecodeError = { message: Str }
    enum json.Value { Null, Bool(value: Bool), Int(value: Int), Float(value: Float), Str(value: Str), Array(items: List<Value>), Object(fields: Map<Str, Value>) }
Also in std, listed by `aiol spec std <name>`: http (get/post/listen, uses net serve) · time (now_ms/sleep_ms, uses time) · rand (int/float, uses rand) · storage (load/save, uses storage) · ui (Column/Row/Text/Button/TextField/Checkbox/SegmentedControl/Spacer/Scroll/Image/Spinner/Divider/Router, uses ui) · Url · FakeNet · Bytes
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
  fs.write_text: Create or overwrite a file with exactly `text` (no newline is added), following a symbolic link.
  io.read_all: All remaining standard input as text (`""` when there is none); invalid UTF-8 becomes U+FFFD.
  env.args: Command-line arguments; index 0 is the program itself, so the first user argument is `args.get(1)`.
  env.exit: End the program now with exit status `code` (0 means success); never returns, so it can end a `let ... else` block. Output printed so far is flushed.
`mut` = changes the receiver (call it on a `var`). This is all of std: `aiol query <Type.method>` adds only the doc comment, `aiol std search "<need>"` finds a function by what it does.
```
<!-- std:end -->
JSON: `json.decode` needs no derive. Unknown keys are ignored; a missing or `null` key is `none` for `T?`, else an error; `Int` takes only integer literals. A document of unknown shape: `json.decode<json.Value>(text)` (keys keep their order) and `json.encode` writes it back.
Indexing: `xs[i]` panics when out of range (use `xs.get(i)` for an optional); `m[k]` is `V?` like `m.get(k)`; `m[k] = v` inserts.
Optionals: `opt ?? default`, `if let x = opt { ... }`, `Some(x)` in patterns, `none`. A plain value or `Some(x)` makes a `T?`. A name pattern unwraps only at the top (`if let x = opt`, `match opt { none => 0, x => x }`); inside a variant or tuple it binds the whole `T?`. In strings write `"${opt ?? 0}"`: a bare `T?` shows as `none` (warning W2003).

## A complete program
```aiol check
use std.io
use std.env
use std.fs

type WordCount = {
  word: Str
  count: Int
}

/// The `limit` most frequent words, most frequent first.
fn top_words(text: Str, limit: Int) -> List<WordCount> {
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
```

## Toolchain
```
aiol check                    # errors and warnings with fixes (`--json` for programs)
aiol fix                      # apply the auto-applicable fixes (Rust's `let mut`, `&`, `as f64`, `Vec`, `i64`, `Option<T>` have one)
aiol run [-- args]            # build for this machine and run (the first `--` is not passed on)
aiol test [--filter F]        # run the `test` blocks
aiol build --target <t>       # into dist/<t>/ (to run many inputs fast)
aiol explain E3001
aiol std search "parse csv"   # find std APIs that the list above does not show
aiol query <symbol>           # signature, effects, doc, location
aiol context <symbol>         # source, uses, callers and tests of one symbol (also refs, callers, edit)
aiol spec ui                  # GUI apps: `view`, `state`, std.ui (read it before writing a view)
```

<!-- ui:begin: `aiol spec ui` prints this, the agent card leaves it out -->
## UI: views (`aiol build --target web|linux|windows`)
```aiol
use std.ui.{Button, Column, Text, TextField}

pub view Main() {                       // the app's entry when there is no `fn main`
  state items: List<Str> = []           // changing a state redraws what read it
  state draft = ""
  let count = items.len()               // derived: recomputed when `items` changes

  Column(gap: 8, padding: 16) {
    TextField(bind draft, on_submit: || add())  // `bind`: two-way, takes a state
    Button("Add", on_click: || add())
    for item in items key item { Text(item) }   // a `for` that draws needs a unique `key`
    if count == 0 { Text("Nothing yet", style: .Caption) }
  }

  fn add() {                            // declared at the top of the view; may change state
    if draft.is_empty() or items.contains(draft) { return }
    items.push(draft)
    draft = ""
  }
}
```
Views are drawn only in a view's body and in the `{ ... }` children of views in it; closures such as `on_click` change state. Add `"ui"` to `[capabilities] allow`. A view's parameters are read again when the caller's state changes; `Row { ... }` needs no `()`.

```aiol
use std.ui.{Binding, Button, Column, Router, Spinner, Text}

pub enum Route {
  Home
  Detail(id: Int)
  NotFound
}

view DetailPage(id: Int, route: Binding<Route>) uses net {
  state info: Result<Item, LoadError>? = none
  task(id) { info = fetch_item(id) }    // runs when shown and when `id` changes; a replaced run's writes are dropped

  Column(gap: 8) {
    match info {
      none => Spinner()
      Ok(it) => Text(it.name)
      Err(e) => Text("Failed: ${e}", color: .Danger)
    }
    Button("Back", on_click: || route.set(.Home), style: .Plain)
  }
}

pub view Main() uses net {
  state route = Route.Home              // shared state lives in a view and is passed down with `bind`
  Router(bind route, not_found: .NotFound) {  // the address is `#/` or `#/detail/5`; back and reload work
    match route {
      Home => Button("Open 5", on_click: || route = .Detail(id: 5), style: .Primary)
      Detail(id) => DetailPage(id: id, route: bind route)
      NotFound => Text("Not found")     // an address that names no route (`#/x`, `#/detail/abc`)
    }
  }
}
```
The address is the variant's name in kebab-case, then its fields: `EditItem(id: 2)` is `#/edit-item/2`, and the first variant without fields is `#/`. A page's `state` starts again each time its route changes, so a form can start from its parameters (`state name = start_name`). To act on every change of route (back and typed addresses too), `Router(bind route, on_change: |_| notice = none)`: it leaves alone what the same click set, so a message set together with the navigation stays.
A `Binding<T>` parameter is passed on as it is, without `bind`: `TextField(query, placeholder: "Search")`.
Colors and sizes are theme values (`color: .Muted`, `style: .Title`), never CSS. `Image` needs `alt` (`alt: none` for decoration).
Files in `public/` are served next to the page (`public/logo.png` is `Image("logo.png", ...)`); a relative `url"data.json"` is fetched from there.
`aiol run --target web` serves the app and rebuilds on save: the page reloads keeping each view's `state` (a state whose type changed starts over), and compile errors show on the page.
`aiol build --target linux|windows` makes the same app a desktop window (the system web view; `std.storage` keeps files in the user's data folder). `[app] id` and `display_name` in aiol.toml name its data folder and title.
To see the screen, `aiol ui tree` prints it as text (each widget with its text, state and box, then warnings: overflow, overlap, contrast, small tap targets, wrapped labels, errors), after steps if given: `aiol ui tree --size 360x640 --do 'type "Name" "Ada"; click "Add"; click Checkbox#2'` (a widget by kind, its text or placeholder in quotes, `#n` after it for the n-th match: `click "+" #2`; also `submit` (Enter in the field typed into last, or `submit "Qty"`), `wait 500`, `back`; for fetches `offline` (they fail), `hold` (they wait, to see the loading screen) and `online` (normal again), and as first steps `offline` and `hold` cover the page's first fetches: `--do 'offline; online; click "Retry"'`; `--route '#/detail/5'`, `--dark`). It needs Chrome, Edge or Chromium.
Screen tests: `tests/ui/<name>.ui` holds such steps one a line (`size 360x640`, `dark` or `route ...` first if needed); `aiol test` compares each screen with `<name>.tree` (written on the first run; `aiol ui test --bless` accepts a change).
<!-- ui:end -->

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
- Icon-only `Button` requires `label:`.
- Desktop windows (Windows, Linux) come in a later Phase 3 step.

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
<!-- planned:end -->
