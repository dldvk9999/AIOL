use crate::{explain, Diagnostic, SourceMap, Span};
use serde_json::{json, Value};

fn pos(map: &SourceMap, span: Span) -> (String, u32, u32, u32, u32) {
    let f = map.get(span.file);
    let (l1, c1) = f.line_col(span.start);
    let (l2, c2) = f.line_col(span.end);
    (f.display.clone(), l1, c1, l2, c2)
}

fn range_json(map: &SourceMap, span: Span) -> Value {
    let (_, l1, c1, l2, c2) = pos(map, span);
    json!({ "start": { "line": l1, "col": c1 }, "end": { "line": l2, "col": c2 } })
}

/// Machine-readable form of one diagnostic.
pub fn to_json(d: &Diagnostic, map: &SourceMap) -> Value {
    let (file, ..) = pos(map, d.span);
    let mut obj = json!({
        "id": diag_id(d, map),
        "code": d.code,
        "severity": d.severity.as_str(),
        "message": d.message,
        "file": file,
        "range": range_json(map, d.span),
    });
    let o = obj.as_object_mut().unwrap();
    if let Some(s) = &d.symbol {
        o.insert("symbol".into(), json!(s));
    }
    if let Some(info) = explain(d.code) {
        o.insert("explain".into(), json!(info.summary));
    }
    if !d.labels.is_empty() {
        let related: Vec<Value> = d
            .labels
            .iter()
            .map(|l| {
                let (f, line, col, ..) = pos(map, l.span);
                json!({ "file": f, "line": line, "col": col, "message": l.message })
            })
            .collect();
        o.insert("related".into(), Value::Array(related));
    }
    if !d.notes.is_empty() {
        o.insert("notes".into(), json!(d.notes));
    }
    if let Some(h) = &d.help {
        o.insert("help".into(), json!(h));
    }
    if !d.path.is_empty() {
        o.insert("path".into(), json!(d.path));
    }
    if !d.fixes.is_empty() {
        let fixes: Vec<Value> = d
            .fixes
            .iter()
            .map(|fx| {
                let edits: Vec<Value> = fx
                    .edits
                    .iter()
                    .map(|e| {
                        let (f, ..) = pos(map, e.span);
                        if e.span.is_empty() {
                            json!({ "file": f, "range": range_json(map, e.span), "insert": e.replacement })
                        } else {
                            json!({ "file": f, "range": range_json(map, e.span), "replace": e.replacement })
                        }
                    })
                    .collect();
                let mut v = json!({ "title": fx.title, "auto_applicable": fx.auto_applicable, "edits": edits });
                if !fx.file_edits.is_empty() {
                    let fe: Vec<Value> = fx
                        .file_edits
                        .iter()
                        .map(|e| json!({ "path": e.path, "find": e.find, "replace": e.replace }))
                        .collect();
                    v.as_object_mut().unwrap().insert("file_edits".into(), Value::Array(fe));
                }
                v
            })
            .collect();
        o.insert("fixes".into(), Value::Array(fixes));
    }
    obj
}

/// Stable identifier of a diagnostic: `CODE@file:line:col`.
pub fn diag_id(d: &Diagnostic, map: &SourceMap) -> String {
    let f = map.get(d.span.file);
    let (line, col) = f.line_col(d.span.start);
    format!("{}@{}:{line}:{col}", d.code, f.display)
}

/// JSON report for a whole run.
pub fn render_json(diags: &[Diagnostic], map: &SourceMap) -> String {
    let items: Vec<Value> = diags.iter().map(|d| to_json(d, map)).collect();
    let errors = diags.iter().filter(|d| d.is_error()).count();
    let warnings = diags.iter().filter(|d| d.severity == crate::Severity::Warning).count();
    // Compact, one diagnostic per line: agents read this output, and indentation would
    // cost them more tokens than the content (docs/06-token-budget.md).
    let head = format!("{{\"ok\":{},\"errors\":{errors},\"warnings\":{warnings},\"diagnostics\":[", errors == 0);
    if items.is_empty() {
        return format!("{head}]}}");
    }
    let lines: Vec<String> = items.iter().map(|v| serde_json::to_string(v).unwrap()).collect();
    format!("{head}\n{}\n]}}", lines.join(",\n"))
}

/// Human-readable form with a code frame.
pub fn render_text(d: &Diagnostic, map: &SourceMap) -> String {
    let mut out = String::new();
    let f = map.get(d.span.file);
    let (line, col) = f.line_col(d.span.start);
    out.push_str(&format!("{}[{}]: {}\n", d.severity.as_str(), d.code, d.message));

    // Lines to show: primary + labels (same file only), sorted.
    let mut marks: Vec<(u32, u32, u32, String, bool)> = Vec::new(); // line, col_start, col_len, msg, primary
    let mut push_mark = |span: Span, msg: &str, primary: bool| {
        if span.file != d.span.file {
            return;
        }
        let (l1, c1) = f.line_col(span.start);
        let (l2, c2) = f.line_col(span.end);
        let len = if l1 == l2 { (c2.saturating_sub(c1)).max(1) } else { (f.line_text(l1).chars().count() as u32 + 1).saturating_sub(c1).max(1) };
        marks.push((l1, c1, len, msg.to_string(), primary));
    };
    push_mark(d.span, "", true);
    for l in &d.labels {
        push_mark(l.span, &l.message, false);
    }
    marks.sort_by_key(|m| (m.0, m.1));
    let width = marks.iter().map(|m| m.0).max().unwrap_or(line).to_string().len();
    let pad = " ".repeat(width);
    out.push_str(&format!("{pad}--> {}:{}:{}\n", f.display, line, col));
    out.push_str(&format!("{pad} |\n"));
    let mut last_line = 0;
    for (l, c, len, msg, primary) in &marks {
        if *l != last_line {
            if last_line != 0 && *l > last_line + 1 {
                out.push_str("...\n");
            }
            out.push_str(&format!("{:>width$} | {}\n", l, f.line_text(*l), width = width));
            last_line = *l;
        }
        let text = f.line_text(*l);
        let prefix: String = text
            .chars()
            .take((*c - 1) as usize)
            .map(|ch| if ch == '\t' { '\t' } else if is_wide(ch) { ' ' } else { ' ' })
            .collect();
        let extra: usize = text.chars().take((*c - 1) as usize).filter(|ch| is_wide(*ch)).count();
        let marker_char = if *primary { '^' } else { '-' };
        let seg: String = text.chars().skip((*c - 1) as usize).take(*len as usize).collect();
        let wide_in_seg = seg.chars().filter(|ch| is_wide(*ch)).count();
        let marker: String = std::iter::repeat(marker_char).take(*len as usize + wide_in_seg).collect();
        let msg = if msg.is_empty() { String::new() } else { format!(" {msg}") };
        out.push_str(&format!("{pad} | {}{}{}{}\n", prefix, " ".repeat(extra), marker, msg));
    }
    for n in &d.notes {
        out.push_str(&format!("{pad} = note: {n}\n"));
    }
    if !d.path.is_empty() {
        out.push_str(&format!("{pad} = path: {}\n", d.path.join(" → ")));
    }
    if let Some(h) = &d.help {
        out.push_str(&format!("{pad} = help: {h}\n"));
    }
    for fx in &d.fixes {
        let tag = if fx.auto_applicable { "  [auto-applicable]" } else { "" };
        out.push_str(&format!("{pad} = fix: {}{}\n", fx.title, tag));
    }
    out
}

fn is_wide(ch: char) -> bool {
    let c = ch as u32;
    (0x1100..=0x115F).contains(&c)
        || (0x2E80..=0xA4CF).contains(&c)
        || (0xAC00..=0xD7A3).contains(&c)
        || (0xF900..=0xFAFF).contains(&c)
        || (0xFE30..=0xFE4F).contains(&c)
        || (0xFF00..=0xFF60).contains(&c)
        || (0xFFE0..=0xFFE6).contains(&c)
        || (0x1F300..=0x1FAFF).contains(&c)
}
