//! `aiol mcp` and `aiol lsp` speak their protocols over stdio.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn weather() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/weather-cli").canonicalize().unwrap()
}

#[test]
fn mcp_lists_and_calls_tools() {
    let mut p = Command::new(env!("CARGO_BIN_EXE_aiol")).arg("mcp").arg("-C").arg(weather()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut input = p.stdin.take().unwrap();
    let msgs = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "aiol_query", "arguments": {"symbol": "fetch"}}}),
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "aiol_std_search", "arguments": {"query": "read a file"}}}),
        json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "aiol_query", "arguments": {"symbol": "nope_nothing"}}}),
    ];
    for m in &msgs {
        writeln!(input, "{m}").unwrap();
    }
    drop(input);
    let out: Vec<Value> = BufReader::new(p.stdout.take().unwrap()).lines().map(|l| serde_json::from_str(&l.unwrap()).unwrap()).collect();
    p.wait().unwrap();
    assert_eq!(out.len(), 5, "one reply per request: {out:?}");
    assert_eq!(out[0]["result"]["protocolVersion"], "2025-06-18");
    let names: Vec<&str> = out[1]["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    for n in ["aiol_check", "aiol_context", "aiol_edit", "aiol_apply_fix", "aiol_test", "aiol_std_search"] {
        assert!(names.contains(&n), "{n} missing from {names:?}");
    }
    assert!(out[2]["result"]["content"][0]["text"].as_str().unwrap().contains("uses net"));
    assert_eq!(out[2]["result"]["isError"], false);
    assert!(out[3]["result"]["content"][0]["text"].as_str().unwrap().starts_with("fs.read_text"));
    assert_eq!(out[4]["result"]["isError"], true);
}

fn send(w: &mut impl Write, m: &Value) {
    let b = m.to_string();
    write!(w, "Content-Length: {}\r\n\r\n{b}", b.len()).unwrap();
    w.flush().unwrap();
}

fn recv(r: &mut impl BufRead) -> Value {
    let mut len = 0;
    loop {
        let mut line = String::new();
        r.read_line(&mut line).unwrap();
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            len = v.trim().parse().unwrap();
        }
    }
    let mut buf = vec![0; len];
    r.read_exact(&mut buf).unwrap();
    serde_json::from_slice(&buf).unwrap()
}

#[test]
fn lsp_reports_diagnostics_for_unsaved_text() {
    let root = weather();
    let uri = format!("file://{}", root.join("src/weather.aiol").display());
    let mut p = Command::new(env!("CARGO_BIN_EXE_aiol")).arg("lsp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut w = p.stdin.take().unwrap();
    let mut r = BufReader::new(p.stdout.take().unwrap());
    send(&mut w, &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}));
    assert_eq!(recv(&mut r)["result"]["capabilities"]["hoverProvider"], true);
    let text = std::fs::read_to_string(root.join("src/weather.aiol")).unwrap().replace("if res.status != 200", "if res.status != \"200\"");
    send(&mut w, &json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": uri, "languageId": "aiol", "version": 1, "text": text}}}));
    let mut found = None;
    for _ in 0..4 {
        let m = recv(&mut r);
        if m["params"]["uri"] == uri.as_str() {
            found = Some(m);
            break;
        }
    }
    let m = found.expect("diagnostics for the open file");
    let d = &m["params"]["diagnostics"][0];
    assert_eq!(d["severity"], 1);
    assert!(d["code"].as_str().unwrap().starts_with('E'));
    send(&mut w, &json!({"jsonrpc": "2.0", "id": 2, "method": "shutdown"}));
    loop {
        if recv(&mut r)["id"] == 2 {
            break;
        }
    }
    send(&mut w, &json!({"jsonrpc": "2.0", "method": "exit"}));
    assert!(p.wait().unwrap().success());
}

#[test]
fn version_flag_and_command_agree() {
    let run = |arg: &str| {
        let o = Command::new(env!("CARGO_BIN_EXE_aiol")).arg(arg).output().unwrap();
        assert!(o.status.success(), "`aiol {arg}` failed");
        String::from_utf8(o.stdout).unwrap()
    };
    let v = run("version");
    assert!(v.starts_with("aiol "), "{v}");
    assert_eq!(run("--version"), v);
    assert_eq!(run("-V"), v);
}
