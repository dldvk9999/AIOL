//! The LLM card (docs/llm-card.md) is checked against the compiler:
//! - its standard library section is generated from std/*.aiol,
//! - every ```aiol block parses (fragments are split into items and statements),
//! - every ```aiol check block type-checks as a whole program,
//! - every `aiol <command>` it lists exists (or is marked planned).
//!
//! `AIOL_BLESS=1 cargo test` rewrites the generated section.

use std::path::{Path, PathBuf};
use std::process::Command;

fn card_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/llm-card.md")
}

fn blocks(card: &str) -> Vec<(String, String, usize)> {
    // (info string, code, line number)
    let mut out = Vec::new();
    let mut cur: Option<(String, String, usize)> = None;
    for (i, line) in card.lines().enumerate() {
        match (&mut cur, line.strip_prefix("```")) {
            (None, Some(info)) => cur = Some((info.trim().to_string(), String::new(), i + 1)),
            (Some(_), Some(_)) => out.push(cur.take().unwrap()),
            (Some((_, code, _)), None) => {
                code.push_str(line);
                code.push('\n');
            }
            (None, None) => {}
        }
    }
    out
}

const ITEM_STARTS: &[&str] = &["pub ", "fn ", "type ", "enum ", "impl", "use ", "const ", "test ", "@", "view ", "actor ", "interface ", "extern "];

fn strip_comment(l: &str) -> &str {
    match l.find(" //").or_else(|| if l.trim_start().starts_with("//") { Some(0) } else { None }) {
        Some(i) => &l[..i],
        None => l,
    }
}

fn depth_delta(l: &str) -> i32 {
    let l = strip_comment(l);
    l.matches('{').count() as i32 - l.matches('}').count() as i32
}

/// Split a card snippet into top-level items and loose statements; the
/// statements are wrapped in a function so the whole thing is one file.
fn as_file(code: &str) -> String {
    let code = code.replace("{ ... }", "{}");
    let lines: Vec<&str> = code.lines().collect();
    let mut items = String::new();
    let mut stmts = String::new();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        let is_item = ITEM_STARTS.iter().any(|k| l.starts_with(k));
        let mut seg = String::new();
        let mut depth = 0;
        let mut braced = false;
        let mut only_attrs = true;
        loop {
            let cur = lines[i];
            seg.push_str(cur);
            seg.push('\n');
            depth += depth_delta(cur);
            braced |= strip_comment(cur).contains('{');
            only_attrs &= cur.starts_with('@');
            i += 1;
            let Some(next) = lines.get(i) else { break };
            let continues = depth > 0
                || (is_item && only_attrs)
                || next.starts_with(' ') && !next.trim().is_empty() && (is_item && !braced || next.trim_start().starts_with('.'))
                || next.starts_with('{')
                || next.starts_with('}');
            if !continues {
                break;
            }
        }
        if is_item {
            items.push_str(&seg);
        } else {
            stmts.push_str(&seg);
        }
    }
    if !stmts.trim().is_empty() {
        items.push_str(&format!("fn card_snippet() {{\n{stmts}}}\n"));
    }
    items
}

#[test]
fn every_aiol_block_parses() {
    let card = std::fs::read_to_string(card_path()).unwrap();
    let mut failures = Vec::new();
    let mut n = 0;
    for (info, code, line) in blocks(&card) {
        if !info.starts_with("aiol") {
            continue;
        }
        n += 1;
        let src = as_file(&code);
        let pr = aiol_syntax::parse_file(&src, aiol_diag::FileId(0), 0);
        for d in pr.diags.items.iter().filter(|d| d.is_error()) {
            let at = src[..d.span.start as usize].lines().count();
            let text = src.lines().nth(at.saturating_sub(1)).unwrap_or("");
            failures.push(format!("block at llm-card.md:{line}: {} {} (snippet line {at}: `{}`)", d.code, d.message, text.trim()));
        }
    }
    // The Rust → AIOL table carries most examples inline now, so few fenced blocks remain.
    assert!(n >= 4, "expected the card's code blocks, found {n}");
    assert!(failures.is_empty(), "card code does not parse:\n{}", failures.join("\n"));
}

#[test]
fn check_blocks_type_check() {
    let card = std::fs::read_to_string(card_path()).unwrap();
    let checks: Vec<_> = blocks(&card).into_iter().filter(|(info, _, _)| info == "aiol check").collect();
    assert!(!checks.is_empty(), "the card should have at least one complete program");
    for (k, (_, code, line)) in checks.iter().enumerate() {
        let dir = std::env::temp_dir().join(format!("aiol-card-{}-{k}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("aiol.toml"), "[package]\nname = \"card\"\n").unwrap();
        std::fs::write(dir.join("src/main.aiol"), code).unwrap();
        let comp = aiol_driver::frontend(&dir.canonicalize().unwrap(), &Default::default()).unwrap();
        let msgs: Vec<String> = comp.diags.items.iter().map(|d| aiol_diag::render_text(d, &comp.sources)).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(msgs.is_empty(), "complete program at llm-card.md:{line} has diagnostics:\n{}", msgs.join("\n"));
    }
}

#[test]
fn std_section_is_generated() {
    let path = card_path();
    let card = std::fs::read_to_string(&path).unwrap();
    let begin = card.find("<!-- std:begin").expect("std:begin marker");
    let fence = begin + card[begin..].find("```\n").expect("fence after std:begin") + 4;
    let end = fence + card[fence..].find("```\n<!-- std:end -->").expect("fence before std:end");
    let dir = std::env::temp_dir().join(format!("aiol-card-std-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("aiol.toml"), "[package]\nname = \"card\"\n").unwrap();
    std::fs::write(dir.join("src/main.aiol"), "pub fn main() {}\n").unwrap();
    let comp = aiol_driver::frontend(&dir.canonicalize().unwrap(), &Default::default()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let generated = aiol_query::std_reference(&aiol_query::Index::build(&comp), aiol_query::StdView::Card);
    if card[fence..end] != generated {
        if std::env::var("AIOL_BLESS").is_ok() {
            std::fs::write(&path, format!("{}{}{}", &card[..fence], generated, &card[end..])).unwrap();
        } else {
            panic!("docs/llm-card.md std section is stale: run `AIOL_BLESS=1 cargo test -p aiol_cli --test card`\n\nexpected:\n{generated}");
        }
    }
}

#[test]
fn listed_commands_exist() {
    let card = std::fs::read_to_string(card_path()).unwrap();
    let usage = String::from_utf8(Command::new(env!("CARGO_BIN_EXE_aiol")).arg("help").output().unwrap().stdout).unwrap();
    let known: Vec<&str> = usage.lines().filter_map(|l| l.strip_prefix("  ")).filter_map(|l| l.split_whitespace().next()).collect();
    let tool = card.split("## Toolchain").nth(1).expect("Toolchain section");
    for line in tool.lines().filter(|l| l.starts_with("aiol ")) {
        let cmd = line.split_whitespace().nth(1).unwrap();
        assert!(known.contains(&cmd) || line.contains("(planned)"), "card lists `aiol {cmd}`, which the CLI does not have:\n{line}\nknown: {known:?}");
    }
}

/// The card an agent reads: what `aiol spec` prints and `aiol new` puts in AGENTS.md.
fn agent_card() -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_aiol")).arg("spec").output().unwrap();
    String::from_utf8(out.stdout).unwrap()
}

/// Every agent reads the whole card on every task, so it is a fixed cost per task
/// (docs/06-token-budget.md). Raise the budget only for a line that a measured friction
/// earned, and say so in DOGFOOD.md.
const CARD_BUDGET_TOKENS: usize = 5000;

#[test]
fn card_fits_the_token_budget() {
    let card = agent_card();
    // Claude's tokenizer reads this card at ~3.1 characters per token (code and symbols
    // are denser than prose), so characters / 3 slightly overestimates.
    let tokens = card.chars().count() / 3;
    assert!(
        tokens <= CARD_BUDGET_TOKENS,
        "the agent card is ~{tokens} tokens, over its budget of {CARD_BUDGET_TOKENS}: see docs/06-token-budget.md before raising it"
    );
}

#[test]
fn agent_card_shows_only_what_the_compiler_implements() {
    let card = agent_card();
    for planned in ["pub view ", "spawn ", "pub actor ", "ensures ", "@target(", "aiol ui tree"] {
        assert!(!card.contains(planned), "the agent card shows `{planned}`, which this compiler does not implement: put it between planned:begin and planned:end");
    }
    assert!(!card.contains("<!--"), "generator markers leaked into the agent card");
}
