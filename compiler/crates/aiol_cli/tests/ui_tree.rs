//! `aiol ui tree` and `aiol ui test` against a real headless browser (skipped when there is
//! none: set AIOL_BROWSER to Chrome, Edge or Chromium to run them).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const APP: &str = r#"use std.ui.{Button, Column, Row, Text, TextField}

pub view Main() {
  state items: List<Str> = []
  state draft = ""

  Column(gap: 8, padding: 16) {
    Row(gap: 8) {
      TextField(bind draft, placeholder: "Name", on_submit: || add())
      Button("Add", on_click: || add())
    }
    for item in items key item {
      Text(item)
    }
    Text("${items.len()} names", style: .Caption)
  }

  fn add() {
    if draft.is_empty() { return }
    items.push(draft)
    draft = ""
  }
}

pub fn shout(s: Str) -> Str {
  s.to_upper()
}

test "a package with views still runs its tests natively" {
  expect shout("hi") == "HI"
}
"#;

fn package(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aiol-uitree-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("aiol.toml"), format!("[package]\nname = \"{name}\"\n\n[capabilities]\nallow = [\"ui\"]\n")).unwrap();
    std::fs::write(dir.join("src/main.aiol"), APP).unwrap();
    dir
}

fn aiol(dir: &Path, args: &[&str]) -> (Output, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_aiol")).args(args).current_dir(dir).output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out, text)
}

/// False (and the test returns early) when this machine has no browser for the tree.
fn browser_here(text: &str) -> bool {
    if text.contains("found none") {
        eprintln!("skipped: no headless browser (set AIOL_BROWSER)");
        return false;
    }
    true
}

#[test]
fn the_tree_shows_widgets_after_steps_and_explains_a_bad_step() {
    let dir = package("treesteps");
    let (out, text) = aiol(&dir, &["ui", "tree", "--size", "360x600", "--do", r#"type "Name" "Ada"; click "Add"; type TextField "Linus"; submit"#]);
    if !browser_here(&text) {
        return;
    }
    assert!(out.status.success(), "{text}");
    assert!(text.starts_with("360x600 light\nColumn @0,0 360x"), "{text}");
    for line in ["    TextField \"\" placeholder \"Name\" @", "    Button \"Add\" @", "  Text \"Ada\" @", "  Text \"Linus\" @", "  Text \"2 names\" caption @", "  ok    submit"] {
        assert!(text.contains(line), "no `{line}` in\n{text}");
    }
    // A step that finds nothing says what is there, and the command fails.
    let (out, text) = aiol(&dir, &["ui", "tree", "--do", r#"click "Save""#]);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains(r#"FAIL  click "Save": no "Save" on the screen; here: "#) && text.contains(r#"Button "Add""#), "{text}");
    // A word too long for a narrow window breaks inside the window instead of running off it.
    let (_, text) = aiol(&dir, &["ui", "tree", "--size", "200x400", "--do", r#"type "Name" "Supercalifragilisticexpialidocious-and-more"; click "Add""#]);
    assert!(text.contains("  Text \"Supercalifragilisticexpialidocious-and-more\" @16,57 168x") && !text.contains("overflow"), "{text}");
    // `submit` alone presses Enter in the field typed into last; `"+#2"` means `"+" #2`.
    let (out, text) = aiol(&dir, &["ui", "tree", "--do", r#"type "Name" "Ada"; submit; type "Name" "Bo"; submit"#]);
    assert!(out.status.success() && text.contains("  Text \"Bo\" @") && text.contains("2 names"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn screen_tests_record_compare_and_bless() {
    let dir = package("treesnap");
    std::fs::create_dir_all(dir.join("tests/ui")).unwrap();
    std::fs::write(dir.join("tests/ui/add.ui"), "# one name\ntype \"Name\" \"Ada\"\nclick \"Add\"\n").unwrap();
    let (out, text) = aiol(&dir, &["ui", "test"]);
    if !browser_here(&text) {
        return;
    }
    assert!(out.status.success() && text.contains("new snapshot tests/ui/add.tree"), "{text}");
    let snap = std::fs::read_to_string(dir.join("tests/ui/add.tree")).unwrap();
    assert!(snap.contains("  Text \"Ada\"\n") && !snap.contains('@'), "{snap}");
    // `aiol test` runs the package's tests natively (views and all), then the screens.
    let (out, text) = aiol(&dir, &["test"]);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("1 passed") && text.contains("ui add ... ok"), "{text}");
    // A changed screen fails with a diff until it is blessed.
    std::fs::write(dir.join("src/main.aiol"), APP.replace("\"${items.len()} names\"", "\"${items.len()} people\"")).unwrap();
    let (out, text) = aiol(&dir, &["ui", "test"]);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("-   Text \"1 names\" caption") && text.contains("+   Text \"1 people\" caption"), "{text}");
    let (out, text) = aiol(&dir, &["ui", "test", "--bless"]);
    assert!(out.status.success() && text.contains("updated tests/ui/add.tree"), "{text}");
    let (out, _) = aiol(&dir, &["ui", "test"]);
    assert!(out.status.success());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn any_page_can_be_read_with_page() {
    let dir = std::env::temp_dir().join(format!("aiol-uitree-page-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!DOCTYPE html><html><head><title>t</title></head><body><p>Total: <b id=n>0</b></p><input placeholder=Item><button id=b>Add</button>\
         <script>let n = 0; b.onclick = () => { n++; document.getElementById('n').textContent = n; };</script></body></html>",
    )
    .unwrap();
    let (out, text) = aiol(&dir, &["ui", "tree", "--page", ".", "--do", r#"click "Add"; click "Add""#]);
    if !browser_here(&text) {
        return;
    }
    assert!(out.status.success(), "{text}");
    assert!(text.contains("Text \"Total:\"") && text.contains("Text \"2\"") && text.contains("TextField \"\" placeholder \"Item\""), "{text}");
    // Unstyled browser controls are smaller than a finger.
    assert!(text.contains("small-target: Button \"Add\""), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

const ROUTES: &str = r#"use std.ui.{Button, Column, Router, Text}

pub enum Page {
  Home
  Item(id: Int)
  Missing
}

view Show(name: Str, done: fn()) {
  state first = name
  Column {
    Text(name)
    Text("first ${first}")
    Button("Done", on_click: || close())
  }

  fn close() { done() }
}

pub view Main() {
  state page = Page.Home
  state names = ["a", "b"]

  Router(bind page, not_found: .Missing) {
    match page {
      Home => Button("Open", on_click: || page = .Item(id: 1))
      Item(id) => match names.get(id) {
        none => Text("gone")
        // `Show` may wait (it calls a closure) and reads `name` before drawing, so it draws
        // after its list item is already on the page.
        Some(n) => for k in [id] key k { Show(name: n, done: || finish()) }
      }
      Missing => Text("Not found")
    }
  }

  fn finish() {
    names = ["x", "y"]
    page = .Home
  }
}
"#;

#[test]
fn routes_unknown_addresses_and_public_files() {
    let dir = package("routes");
    std::fs::write(dir.join("src/main.aiol"), ROUTES).unwrap();
    std::fs::create_dir_all(dir.join("public/data")).unwrap();
    std::fs::write(dir.join("public/data/names.json"), "[\"a\"]").unwrap();
    // `public/` goes into the web build as it is.
    let (out, text) = aiol(&dir, &["build", "--target", "web"]);
    assert!(out.status.success(), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("dist/web/data/names.json")).unwrap(), "[\"a\"]");
    // Changing the list a region reads and the route in one click redraws once, without errors.
    let (out, text) = aiol(&dir, &["ui", "tree", "--do", r#"click "Open"; click "Done""#]);
    if !browser_here(&text) {
        return;
    }
    assert!(out.status.success() && text.contains("Button \"Open\" @") && !text.contains("errors:"), "{text}");
    // An address that names no route shows `not_found` and stays as typed; the first route is
    // `#/` only, so `#/home` names no route either.
    for addr in ["#/nope", "#/home", "#/item/01"] {
        let (out, text) = aiol(&dir, &["ui", "tree", "--route", addr]);
        assert!(out.status.success() && text.starts_with(&format!("480x720 light {addr}\n")) && text.contains("Text \"Not found\""), "{text}");
    }
    // Going back from the first page is a failed step, not a wait.
    let (out, text) = aiol(&dir, &["ui", "tree", "--do", "back"]);
    assert!(out.status.code() == Some(1) && text.contains("FAIL  back: there is no page before this one"), "{text}");
    // `not_found` may be a real route: after navigating, the address follows the route again.
    std::fs::write(dir.join("src/main.aiol"), ROUTES.replace("not_found: .Missing", "not_found: .Home").replace("Text(name)", "Text(\"${name}  two\")")).unwrap();
    let (out, text) = aiol(&dir, &["ui", "tree", "--route", "#/nope", "--do", r#"click "Open""#]);
    assert!(out.status.success() && text.starts_with("480x720 light #/item/1\n") && text.contains("Text \"b  two\"") && text.contains("Text \"first b\""), "{text}");
    let (out, text) = aiol(&dir, &["ui", "tree", "--route", "#/nope", "--do", r#"click "Open"; click "Done"; back"#]);
    assert!(out.status.success() && text.starts_with("480x720 light #/item/1\n") && text.contains("Text \"y  two\""), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

const NEWS: &str = r#"use std.http
use std.ui.{Button, Column, Router, Text}

pub enum Page {
  Home
  Story(id: Int)
}

fn load() -> Result<Str, Str> uses net {
  let r = http.get(url"news.txt").map_err(|_| "Could not load")?
  if r.status != 200 { return Err("HTTP ${r.status}") }
  Ok(r.body.trim())
}

pub view Main() uses net {
  state page = Page.Home
  state notice = ""
  state news: Result<Str, Str>? = none
  state attempt = 0
  task(attempt) {
    news = none
    news = load()
  }

  Router(bind page, on_change: |_| notice = "") {
    Column {
      Text("[${notice}]")
      match news {
        none => Text("Loading")
        Err(why) => Button("Retry: ${why}", on_click: || attempt += 1)
        Ok(text) => Text(text)
      }
      match page {
        Home => Button("Open", on_click: || page = .Story(id: 1))
        Story(id) => Button("Close", on_click: || {
          notice = "Closed ${id}"
          page = .Home
        })
      }
    }
  }
}
"#;

#[test]
fn route_changes_and_network_steps() {
    let dir = package("news");
    std::fs::write(dir.join("aiol.toml"), "[package]\nname = \"news\"\n\n[capabilities]\nallow = [\"ui\", \"net\"]\n").unwrap();
    std::fs::write(dir.join("src/main.aiol"), NEWS).unwrap();
    std::fs::create_dir_all(dir.join("public")).unwrap();
    std::fs::write(dir.join("public/news.txt"), "Rain today\n").unwrap();
    // `on_change` runs after each change of route but leaves what the same click set.
    let (out, text) = aiol(&dir, &["ui", "tree", "--do", r#"click "Open"; click "Close""#]);
    if !browser_here(&text) {
        return;
    }
    assert!(out.status.success() && text.contains("Text \"[Closed 1]\"") && text.contains("Text \"Rain today\""), "{text}");
    for more in [r#"click "Open""#, "back"] {
        let (out, text) = aiol(&dir, &["ui", "tree", "--do", &format!(r#"click "Open"; click "Close"; {more}"#)]);
        assert!(out.status.success() && text.contains("Text \"[]\""), "{text}");
    }
    // `hold` first: the page while its first fetch waits; `offline` first: the fetch fails, and
    // `online` lets a retry through.
    let (out, text) = aiol(&dir, &["ui", "tree", "--do", "hold"]);
    assert!(out.status.success() && text.contains("Text \"Loading\"") && text.contains("network: 1 request on hold"), "{text}");
    let (out, text) = aiol(&dir, &["ui", "tree", "--do", "offline"]);
    assert!(out.status.success() && text.contains("Button \"Retry: Could not load\""), "{text}");
    let (out, text) = aiol(&dir, &["ui", "tree", "--do", r#"offline; online; click "Retry: Could not load""#]);
    assert!(out.status.success() && text.contains("Text \"Rain today\""), "{text}");
    let (out, text) = aiol(&dir, &["ui", "tree", "--do", r#"hold; online"#]);
    assert!(out.status.success() && text.contains("Text \"Rain today\"") && !text.contains("network:"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
