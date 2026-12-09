//! Queries against examples/weather-cli and the conformance package.

use aiol_query::{ops, Index};
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().unwrap()
}

fn weather() -> (aiol_driver::Compilation, Index) {
    let comp = ops::load(&repo().join("examples/weather-cli")).unwrap();
    let idx = Index::build(&comp);
    (comp, idx)
}

#[test]
fn lookup_by_suffix_and_path() {
    let (_, idx) = weather();
    assert_eq!(idx.lookup("fetch").unwrap().path, "app.weather.fetch");
    assert_eq!(idx.lookup("weather.fetch").unwrap().path, "app.weather.fetch");
    assert_eq!(idx.lookup("FetchError.Status").unwrap().kind, "variant");
    assert_eq!(idx.lookup("Str.trim").unwrap().kind, "method");
    assert!(idx.lookup("fecth").unwrap_err().contains(&"app.weather.fetch".to_string()));
}

#[test]
fn query_shows_signature_effects_and_doc() {
    let (comp, idx) = weather();
    let out = ops::query(&comp, &idx, "fetch");
    assert!(!out.is_error);
    assert!(out.text.contains("pub fn fetch(city: Str) -> Result<Weather, FetchError> uses net"), "{}", out.text);
    assert_eq!(out.json["effects"][0], "net");
    assert_eq!(out.json["location"]["file"], "src/weather.aiol");
}

#[test]
fn references_cover_types_constructions_and_implicit_variants() {
    let (comp, idx) = weather();
    let s = idx.lookup("FetchError").unwrap();
    let refs = aiol_query::references(&comp, s);
    let kinds: Vec<&str> = refs.iter().map(|(r, _)| r.kind).collect();
    assert!(kinds.contains(&"type"));
    // `.Status(...)` names no type, so the variant counts as a use of FetchError.
    assert!(refs.iter().any(|(r, l)| r.kind == "construct" && l.text.contains(".Status")));
    // `FetchError.Network(e)` is one reference, not two.
    assert_eq!(refs.iter().filter(|(_, l)| l.text.contains("FetchError.Network")).count(), 1);
}

#[test]
fn callers_include_tests() {
    let (comp, idx) = weather();
    let out = ops::callers_of(&comp, &idx, "fetch");
    assert_eq!(out.json["callers"].as_array().unwrap().len(), 3);
    assert!(out.text.contains("in app.main.main"));
    assert!(out.text.contains("in test \""));
}

#[test]
fn context_pack_has_source_uses_callers_and_tests_within_budget() {
    let (comp, idx) = weather();
    let s = idx.lookup("fetch").unwrap();
    let full = aiol_query::context_pack(&comp, &idx, s, 4000);
    for part in ["/// ", "pub fn fetch", "# uses", "pub type Weather", "// http.get", "# used by (3 places)", "# tests (2)"] {
        assert!(full.contains(part), "missing {part:?} in\n{full}");
    }
    let small = aiol_query::context_pack(&comp, &idx, s, 150);
    assert!(small.contains("pub fn fetch"));
    assert!(small.contains("omitted for the token budget"));
    assert!(small.len() < full.len());
}

#[test]
fn std_search_finds_common_needs() {
    let (_, idx) = weather();
    let top = |q: &str| aiol_query::call_form(aiol_query::std_search(&idx, q, 3)[0]);
    assert_eq!(top("read a file"), "fs.read_text");
    assert_eq!(top("environment variable"), "env.get");
    assert_eq!(top("string length"), "Str.char_count");
    assert_eq!(top("remove duplicates"), "Set.from");
    assert_eq!(top("sort by key"), "List.sorted_by");
    assert_eq!(top("command line arguments"), "env.args");
}

#[test]
fn replace_symbol_keeps_doc_and_rejects_renames() {
    let (comp, idx) = weather();
    let s = idx.lookup("describe").unwrap();
    let e = aiol_query::replace_symbol(&comp, s, "pub fn describe(city: Str, w: Weather) -> Str {\n\"${city}: ${w.summary}\"\n}").unwrap();
    assert!(e.new_text.contains("/// 사람이 읽을 한 줄 요약.\npub fn describe(city: Str, w: Weather) -> Str {\n  \"${city}: ${w.summary}\"\n}"), "{}", e.new_text);
    assert!(aiol_query::replace_symbol(&comp, s, "pub fn other() {}").is_err());
    assert!(aiol_query::replace_symbol(&comp, s, "pub type describe = { a: Int }").is_err());
    let std_sym = idx.lookup("Str.trim").unwrap();
    assert!(aiol_query::replace_symbol(&comp, std_sym, "pub fn trim(self) -> Str { self }").is_err());
}

#[test]
fn position_queries_resolve_locals_and_symbols() {
    let (comp, idx) = weather();
    let fid = comp.sources.files().find(|(_, f)| f.display == "src/weather.aiol").unwrap().0;
    let text = &comp.sources.get(fid).text;
    let at = text.find("res.status != 200").unwrap() as u32;
    let h = aiol_query::hover(&comp, &idx, &aiol_query::at_position(&comp, &idx, fid, at).unwrap()).unwrap();
    assert!(h.contains("let res: Response"), "{h}");
    let at = text.find("http.get(").unwrap() as u32 + 6;
    let h = aiol_query::hover(&comp, &idx, &aiol_query::at_position(&comp, &idx, fid, at).unwrap()).unwrap();
    assert!(h.contains("uses net"), "{h}");
}
