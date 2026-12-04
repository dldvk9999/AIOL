//! Diagnostics for the AIOL compiler.
//!
//! Every diagnostic has a stable code (`E2001`), a primary span, optional labels,
//! notes and machine-applicable fixes. Two renderers are provided: a human
//! readable text form with a code frame and a JSON form for AI agents.

pub mod codes;
mod render;

pub use codes::{explain, CodeInfo, ALL_CODES};
pub use render::{diag_id, render_json, render_text, to_json};

use std::path::PathBuf;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct FileId(pub u32);

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(file: FileId, start: u32, end: u32) -> Span {
        Span { file, start, end }
    }
    pub fn to(self, other: Span) -> Span {
        Span { file: self.file, start: self.start.min(other.start), end: self.end.max(other.end) }
    }
    pub fn empty_at_end(self) -> Span {
        Span { file: self.file, start: self.end, end: self.end }
    }
    pub fn empty_at_start(self) -> Span {
        Span { file: self.file, start: self.start, end: self.start }
    }
    pub fn len(&self) -> u32 {
        self.end - self.start
    }
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }
}

pub struct SourceFile {
    pub path: PathBuf,
    /// Path shown to users (relative to the project root when possible).
    pub display: String,
    pub text: String,
    line_starts: Vec<u32>,
}

impl SourceFile {
    pub fn new(path: PathBuf, display: String, text: String) -> SourceFile {
        let mut line_starts = vec![0u32];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i as u32 + 1);
            }
        }
        SourceFile { path, display, text, line_starts }
    }

    /// 1-based line and 1-based column (in characters).
    pub fn line_col(&self, offset: u32) -> (u32, u32) {
        let offset = offset.min(self.text.len() as u32);
        let line = match self.line_starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i - 1,
        };
        let start = self.line_starts[line] as usize;
        let col = self.text[start..offset as usize].chars().count() as u32 + 1;
        (line as u32 + 1, col)
    }

    pub fn line_text(&self, line: u32) -> &str {
        let idx = (line - 1) as usize;
        if idx >= self.line_starts.len() {
            return "";
        }
        let start = self.line_starts[idx] as usize;
        let end = if idx + 1 < self.line_starts.len() {
            self.line_starts[idx + 1] as usize - 1
        } else {
            self.text.len()
        };
        self.text[start..end].trim_end_matches('\r')
    }

    pub fn line_count(&self) -> u32 {
        self.line_starts.len() as u32
    }

    pub fn slice(&self, span: Span) -> &str {
        &self.text[span.start as usize..span.end as usize]
    }
}

#[derive(Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    pub fn new() -> SourceMap {
        SourceMap { files: Vec::new() }
    }
    pub fn add(&mut self, path: PathBuf, display: String, text: String) -> FileId {
        self.files.push(SourceFile::new(path, display, text));
        FileId(self.files.len() as u32 - 1)
    }
    pub fn get(&self, id: FileId) -> &SourceFile {
        &self.files[id.0 as usize]
    }
    pub fn files(&self) -> impl Iterator<Item = (FileId, &SourceFile)> {
        self.files.iter().enumerate().map(|(i, f)| (FileId(i as u32), f))
    }
    pub fn find(&self, path: &std::path::Path) -> Option<FileId> {
        self.files.iter().position(|f| f.path == path).map(|i| FileId(i as u32))
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Label {
    pub span: Span,
    pub message: String,
}

/// A text edit. An empty span is an insertion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub span: Span,
    pub replacement: String,
}

/// Edit to a non-source file such as `aiol.toml` (by path).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEdit {
    pub path: String,
    /// Text appended or replaced. `find` empty means append.
    pub find: String,
    pub replace: String,
}

#[derive(Clone, Debug)]
pub struct Fix {
    pub title: String,
    pub auto_applicable: bool,
    pub edits: Vec<Edit>,
    pub file_edits: Vec<FileEdit>,
}

impl Fix {
    pub fn new(title: impl Into<String>, edits: Vec<Edit>) -> Fix {
        Fix { title: title.into(), auto_applicable: true, edits, file_edits: Vec::new() }
    }
    pub fn manual(title: impl Into<String>, edits: Vec<Edit>) -> Fix {
        Fix { title: title.into(), auto_applicable: false, edits, file_edits: Vec::new() }
    }
    pub fn replace(title: impl Into<String>, span: Span, text: impl Into<String>) -> Fix {
        Fix::new(title, vec![Edit { span, replacement: text.into() }])
    }
    pub fn insert(title: impl Into<String>, at: Span, text: impl Into<String>) -> Fix {
        Fix::new(title, vec![Edit { span: at, replacement: text.into() }])
    }
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub span: Span,
    pub labels: Vec<Label>,
    pub notes: Vec<String>,
    pub help: Option<String>,
    pub fixes: Vec<Fix>,
    pub symbol: Option<String>,
    /// For target errors: the call path that reaches the offending effect.
    pub path: Vec<String>,
}

impl Diagnostic {
    pub fn error(code: &'static str, span: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            code,
            severity: Severity::Error,
            message: message.into(),
            span,
            labels: Vec::new(),
            notes: Vec::new(),
            help: None,
            fixes: Vec::new(),
            symbol: None,
            path: Vec::new(),
        }
    }
    pub fn warning(code: &'static str, span: Span, message: impl Into<String>) -> Diagnostic {
        let mut d = Diagnostic::error(code, span, message);
        d.severity = Severity::Warning;
        d
    }
    pub fn label(mut self, span: Span, message: impl Into<String>) -> Diagnostic {
        self.labels.push(Label { span, message: message.into() });
        self
    }
    pub fn note(mut self, note: impl Into<String>) -> Diagnostic {
        self.notes.push(note.into());
        self
    }
    pub fn help(mut self, help: impl Into<String>) -> Diagnostic {
        self.help = Some(help.into());
        self
    }
    pub fn fix(mut self, fix: Fix) -> Diagnostic {
        self.fixes.push(fix);
        self
    }
    pub fn symbol(mut self, symbol: impl Into<String>) -> Diagnostic {
        self.symbol = Some(symbol.into());
        self
    }
    pub fn with_path(mut self, path: Vec<String>) -> Diagnostic {
        self.path = path;
        self
    }
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

/// Collects diagnostics during a compiler pass.
#[derive(Default)]
pub struct Diagnostics {
    pub items: Vec<Diagnostic>,
}

impl Diagnostics {
    pub fn new() -> Diagnostics {
        Diagnostics { items: Vec::new() }
    }
    pub fn push(&mut self, d: Diagnostic) {
        self.items.push(d);
    }
    pub fn extend(&mut self, other: Diagnostics) {
        self.items.extend(other.items);
    }
    pub fn has_errors(&self) -> bool {
        self.items.iter().any(|d| d.is_error())
    }
    pub fn error_count(&self) -> usize {
        self.items.iter().filter(|d| d.is_error()).count()
    }
    pub fn warning_count(&self) -> usize {
        self.items.iter().filter(|d| d.severity == Severity::Warning).count()
    }
    /// Sort by file and position, drop exact duplicates.
    pub fn sort(&mut self) {
        self.items.sort_by(|a, b| {
            (a.span.file, a.span.start, a.code).cmp(&(b.span.file, b.span.start, b.code))
        });
        self.items.dedup_by(|a, b| a.code == b.code && a.span == b.span && a.message == b.message);
    }
}

/// Apply non-overlapping edits to a text. Edits are applied from the end so
/// offsets stay valid. Overlapping edits after the first are skipped.
pub fn apply_edits(text: &str, edits: &[Edit]) -> String {
    let mut sorted: Vec<&Edit> = edits.iter().collect();
    sorted.sort_by_key(|e| (e.span.start, e.span.end));
    let mut kept: Vec<&Edit> = Vec::new();
    let mut last_end = 0u32;
    for e in sorted {
        if !kept.is_empty() && e.span.start < last_end {
            continue;
        }
        last_end = e.span.end;
        kept.push(e);
    }
    let mut out = text.to_string();
    for e in kept.iter().rev() {
        out.replace_range(e.span.start as usize..e.span.end as usize, &e.replacement);
    }
    out
}

/// Levenshtein distance used for did-you-mean suggestions.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Pick the closest candidate within a reasonable distance.
pub fn did_you_mean<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<String> {
    // Short names only tolerate one typo: `io` must not turn into `w`.
    let n = name.chars().count();
    let max = if n <= 3 { 1 } else { n / 3 + 1 };
    let lname = name.to_lowercase();
    let mut best: Option<(usize, &str)> = None;
    for c in candidates {
        if c == name {
            continue;
        }
        let d = edit_distance(&lname, &c.to_lowercase());
        let d = if c.to_lowercase() == lname { 0 } else { d };
        if d <= max && best.map_or(true, |(bd, _)| d < bd) {
            best = Some((d, c));
        }
    }
    best.map(|(_, c)| c.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_col_counts_chars() {
        let f = SourceFile::new("a".into(), "a".into(), "ab\n한글x\n".into());
        assert_eq!(f.line_col(0), (1, 1));
        assert_eq!(f.line_col(3), (2, 1));
        assert_eq!(f.line_col(9), (2, 3));
    }

    #[test]
    fn apply_edits_from_end() {
        let s = "let x = 1";
        let edits = vec![
            Edit { span: Span::new(FileId(0), 0, 3), replacement: "var".into() },
            Edit { span: Span::new(FileId(0), 9, 9), replacement: "0".into() },
        ];
        assert_eq!(apply_edits(s, &edits), "var x = 10");
    }

    #[test]
    fn suggestion() {
        assert_eq!(did_you_mean("lenght", ["length", "width"]), Some("length".into()));
        assert_eq!(did_you_mean("zzz", ["length"]), None);
    }
}
