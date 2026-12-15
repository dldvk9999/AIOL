use crate::token::{Comment, Kw, StrPart, Tok, Token};
use aiol_diag::{Diagnostic, Diagnostics, Edit, FileId, Fix, Span};

pub struct LexResult {
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
    pub diags: Diagnostics,
    /// `{name}` written as literal text in a string, with its span (sema warns if `name` is a local).
    pub literal_braces: Vec<(Span, String)>,
}

pub fn lex(src: &str, file: FileId) -> LexResult {
    let mut lx = Lexer::new(src, file, 0, src.len(), false);
    lx.run();
    LexResult { tokens: lx.tokens, comments: lx.comments, diags: lx.diags, literal_braces: lx.braces }
}

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    end: usize,
    file: FileId,
    tokens: Vec<Token>,
    comments: Vec<Comment>,
    diags: Diagnostics,
    stack: Vec<u8>,
    braces: Vec<(Span, String)>,
}

fn is_ident_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}
fn is_ident_char(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str, file: FileId, start: usize, end: usize, in_parens: bool) -> Lexer<'a> {
        Lexer {
            src,
            bytes: src.as_bytes(),
            pos: start,
            end,
            file,
            tokens: Vec::new(),
            comments: Vec::new(),
            diags: Diagnostics::new(),
            stack: if in_parens { vec![b'('] } else { Vec::new() },
            braces: Vec::new(),
        }
    }

    fn span(&self, start: usize, end: usize) -> Span {
        Span::new(self.file, start as u32, end as u32)
    }

    fn peek(&self) -> Option<char> {
        if self.pos >= self.end {
            None
        } else {
            self.src[self.pos..self.end].chars().next()
        }
    }
    fn peek_at(&self, n: usize) -> Option<char> {
        if self.pos >= self.end {
            return None;
        }
        self.src[self.pos..self.end].chars().nth(n)
    }
    fn byte_at(&self, i: usize) -> u8 {
        if i < self.end {
            self.bytes[i]
        } else {
            0
        }
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn newline_significant(&self) -> bool {
        matches!(self.stack.last(), None | Some(b'{'))
    }

    fn push(&mut self, tok: Tok, start: usize) {
        let span = self.span(start, self.pos);
        self.tokens.push(Token { tok, span });
    }

    fn run(&mut self) {
        loop {
            self.skip_trivia();
            if self.pos >= self.end {
                let s = self.end;
                self.tokens.push(Token { tok: Tok::Eof, span: self.span(s, s) });
                break;
            }
            self.lex_token();
        }
    }

    /// Skips whitespace and comments, emitting at most one Newline token.
    fn skip_trivia(&mut self) {
        let mut newline_start: Option<usize> = None;
        let mut blank = false;
        let mut line_has_content = true; // the line where the previous token is
        loop {
            match self.peek() {
                Some('\n') => {
                    if newline_start.is_none() {
                        newline_start = Some(self.pos);
                    } else if !line_has_content {
                        blank = true;
                    }
                    line_has_content = false;
                    self.pos += 1;
                }
                Some(c) if c == ' ' || c == '\t' || c == '\r' => {
                    self.pos += 1;
                }
                Some('/') if self.peek_at(1) == Some('/') => {
                    let start = self.pos;
                    while let Some(c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        self.pos += c.len_utf8();
                    }
                    let text = self.src[start..self.pos].trim_end().to_string();
                    let doc = text.starts_with("///") && !text.starts_with("////");
                    self.comments.push(Comment { span: self.span(start, self.pos), text, doc });
                    line_has_content = true;
                }
                _ => break,
            }
        }
        if let Some(ns) = newline_start {
            if self.newline_significant() && !self.tokens.is_empty() {
                let prev_is_nl = matches!(self.tokens.last().map(|t| &t.tok), Some(Tok::Newline { .. }));
                if !prev_is_nl {
                    self.tokens.push(Token { tok: Tok::Newline { blank }, span: self.span(ns, ns + 1) });
                } else if blank {
                    if let Some(Token { tok: Tok::Newline { blank: b }, .. }) = self.tokens.last_mut() {
                        *b = true;
                    }
                }
            }
        }
    }

    fn error(&mut self, code: &'static str, start: usize, end: usize, msg: impl Into<String>) {
        let span = self.span(start, end);
        self.diags.push(Diagnostic::error(code, span, msg));
    }

    fn lex_token(&mut self) {
        let start = self.pos;
        let c = self.peek().unwrap();
        if c.is_ascii_digit() {
            self.lex_number();
            return;
        }
        if is_ident_start(c) {
            while let Some(c) = self.peek() {
                if is_ident_char(c) {
                    self.pos += c.len_utf8();
                } else {
                    break;
                }
            }
            let word = &self.src[start..self.pos];
            if word == "r" && self.peek() == Some('#') {
                if self.lex_hashed_raw(start) {
                    return;
                }
            }
            if self.peek() == Some('"') {
                if word == "r" {
                    self.lex_string(start, true, None);
                } else {
                    let tag = word.to_string();
                    self.lex_string(start, false, Some(tag));
                }
                return;
            }
            let tok = match Kw::from_str(word) {
                Some(k) => Tok::Kw(k),
                None => Tok::Ident(word.to_string()),
            };
            self.push(tok, start);
            return;
        }
        if c == '"' {
            self.lex_string(start, false, None);
            return;
        }
        self.pos += c.len_utf8();
        let next = self.peek();
        let tok = match c {
            '(' => {
                self.stack.push(b'(');
                Tok::LParen
            }
            ')' => {
                self.pop(b'(');
                Tok::RParen
            }
            '[' => {
                self.stack.push(b'[');
                Tok::LBrack
            }
            ']' => {
                self.pop(b'[');
                Tok::RBrack
            }
            '{' => {
                self.stack.push(b'{');
                Tok::LBrace
            }
            '}' => {
                self.pop(b'{');
                Tok::RBrace
            }
            ',' => Tok::Comma,
            ';' => Tok::Semi,
            '@' => Tok::At,
            ':' => Tok::Colon,
            '.' => {
                if next == Some('.') {
                    self.pos += 1;
                    if self.peek() == Some('=') {
                        self.pos += 1;
                        Tok::DotDotEq
                    } else if self.peek() == Some('.') {
                        self.pos += 1;
                        Tok::DotDotDot
                    } else {
                        Tok::DotDot
                    }
                } else {
                    Tok::Dot
                }
            }
            '-' => match next {
                Some('>') => {
                    self.pos += 1;
                    Tok::Arrow
                }
                Some('=') => {
                    self.pos += 1;
                    Tok::MinusEq
                }
                _ => Tok::Minus,
            },
            '=' => match next {
                Some('>') => {
                    self.pos += 1;
                    Tok::FatArrow
                }
                Some('=') => {
                    self.pos += 1;
                    Tok::EqEq
                }
                _ => Tok::Eq,
            },
            '!' => {
                if next == Some('=') {
                    self.pos += 1;
                    Tok::NotEq
                } else {
                    let sp = self.span(start, self.pos);
                    self.diags.push(
                        Diagnostic::error("E0013", sp, "`!` is not an operator in AIOL; use `not`")
                            .fix(Fix::new("Replace `!` with `not `", vec![Edit { span: sp, replacement: "not ".into() }])),
                    );
                    Tok::Kw(Kw::Not)
                }
            }
            '&' if next != Some('&') => {
                // Rust's `&x`, `&mut x`, `&str`, `&self`: AIOL has no references, and without
                // the `&` they read as AIOL (`mut x` is a `mut` argument, `mut self` a method
                // that changes it), so drop it and go on.
                let sp = self.span(start, self.pos);
                self.diags.push(
                    Diagnostic::error("E0013", sp, "`&` is not in AIOL: values are passed as they are (`&mut x` is `mut x`)")
                        .fix(Fix::new("Remove `&`", vec![Edit { span: sp, replacement: String::new() }])),
                );
                return;
            }
            '&' => {
                self.pos += 1;
                let sp = self.span(start, self.pos);
                self.diags.push(
                    Diagnostic::error("E0013", sp, "`&&` is not an operator in AIOL; use `and`")
                        .fix(Fix::new("Replace `&&` with `and`", vec![Edit { span: sp, replacement: "and".into() }])),
                );
                Tok::Kw(Kw::And)
            }
            '<' => {
                if next == Some('=') {
                    self.pos += 1;
                    Tok::Le
                } else {
                    Tok::Lt
                }
            }
            '>' => {
                if next == Some('=') {
                    self.pos += 1;
                    Tok::Ge
                } else {
                    Tok::Gt
                }
            }
            '+' => {
                if next == Some('=') {
                    self.pos += 1;
                    Tok::PlusEq
                } else {
                    Tok::Plus
                }
            }
            '*' => {
                if next == Some('=') {
                    self.pos += 1;
                    Tok::StarEq
                } else {
                    Tok::Star
                }
            }
            '/' => {
                if next == Some('=') {
                    self.pos += 1;
                    Tok::SlashEq
                } else {
                    Tok::Slash
                }
            }
            '%' => {
                if next == Some('=') {
                    self.pos += 1;
                    Tok::PercentEq
                } else {
                    Tok::Percent
                }
            }
            '?' => match next {
                Some('.') => {
                    self.pos += 1;
                    Tok::QuestionDot
                }
                Some('?') => {
                    self.pos += 1;
                    Tok::QuestionQuestion
                }
                _ => Tok::Question,
            },
            '|' => {
                if next == Some('|') {
                    self.pos += 1;
                    Tok::PipePipe
                } else {
                    Tok::Pipe
                }
            }
            other => {
                self.error("E0001", start, self.pos, format!("unexpected character `{other}`"));
                return;
            }
        };
        self.push(tok, start);
    }

    fn pop(&mut self, open: u8) {
        if let Some(pos) = self.stack.iter().rposition(|&c| c == open) {
            self.stack.truncate(pos);
        }
    }

    fn lex_number(&mut self) {
        let start = self.pos;
        let b0 = self.byte_at(self.pos);
        let b1 = self.byte_at(self.pos + 1);
        if b0 == b'0' && (b1 == b'x' || b1 == b'b') {
            self.pos += 2;
            let radix = if b1 == b'x' { 16 } else { 2 };
            let digits_start = self.pos;
            while let Some(c) = self.peek() {
                if c.is_digit(radix) || c == '_' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            let digits: String = self.src[digits_start..self.pos].chars().filter(|c| *c != '_').collect();
            match u64::from_str_radix(&digits, radix) {
                Ok(v) if !digits.is_empty() => self.push(Tok::Int(v as i64), start),
                _ => {
                    self.error("E0003", start, self.pos, "invalid number literal");
                    self.push(Tok::Int(0), start);
                }
            }
            return;
        }
        let mut is_float = false;
        self.eat_digits();
        if self.byte_at(self.pos) == b'.' && self.byte_at(self.pos + 1).is_ascii_digit() {
            is_float = true;
            self.pos += 1;
            self.eat_digits();
        }
        if matches!(self.byte_at(self.pos), b'e' | b'E') {
            let save = self.pos;
            self.pos += 1;
            if matches!(self.byte_at(self.pos), b'+' | b'-') {
                self.pos += 1;
            }
            if self.byte_at(self.pos).is_ascii_digit() {
                is_float = true;
                self.eat_digits();
            } else {
                self.pos = save;
            }
        }
        let text: String = self.src[start..self.pos].chars().filter(|c| *c != '_').collect();
        if self.byte_at(self.pos) == b'd' && !is_ident_char(self.src[self.pos + 1..self.end].chars().next().unwrap_or(' ')) {
            self.pos += 1;
            self.push(Tok::Decimal(text), start);
            return;
        }
        if self.peek().map_or(false, is_ident_start) {
            // e.g. `12abc`
            while self.peek().map_or(false, is_ident_char) {
                self.bump();
            }
            self.error("E0003", start, self.pos, "invalid number literal");
            self.push(Tok::Int(0), start);
            return;
        }
        if is_float {
            let v: f64 = text.parse().unwrap_or(0.0);
            self.push(Tok::Float(v, text), start);
        } else {
            match text.parse::<i64>() {
                Ok(v) => self.push(Tok::Int(v), start),
                // `-9223372036854775808` (the smallest Int): the parser folds the minus.
                Err(_) if text == "9223372036854775808" && matches!(self.tokens.last(), Some(Token { tok: Tok::Minus, .. })) => self.push(Tok::Int(i64::MIN), start),
                Err(_) => {
                    self.error("E0003", start, self.pos, "integer literal does not fit in 64 bits");
                    self.push(Tok::Int(0), start);
                }
            }
        }
    }

    fn eat_digits(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '_' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    /// `start` is the token start (including a tag or `r` prefix); self.pos is at the opening quote.
    fn lex_string(&mut self, start: usize, raw: bool, tag: Option<String>) {
        let triple = self.src[self.pos..self.end].starts_with("\"\"\"");
        let parts = if triple {
            self.pos += 3;
            self.lex_triple(start, raw)
        } else {
            self.pos += 1;
            self.lex_single(start, raw)
        };
        match tag {
            Some(t) => self.push(Tok::Tagged(t, parts), start),
            None => self.push(Tok::Str(parts), start),
        }
    }

    /// Rust's `r#"..."#`: recovered as a raw string, with a fix to AIOL's spelling.
    /// Returns false (consuming nothing) when no `"` follows the hashes.
    fn lex_hashed_raw(&mut self, start: usize) -> bool {
        let hashes = self.src[self.pos..self.end].bytes().take_while(|&b| b == b'#').count();
        let open = self.pos + hashes;
        if self.bytes.get(open) != Some(&b'"') {
            return false;
        }
        let closer = format!("\"{}", "#".repeat(hashes));
        let content_start = open + 1;
        let (content_end, end) = match self.src[content_start..self.end].find(&closer) {
            Some(i) => (content_start + i, content_start + i + closer.len()),
            None => {
                self.error("E0002", start, self.end, "unterminated raw string");
                (self.end, self.end)
            }
        };
        let content = self.src[content_start..content_end].to_string();
        self.pos = end;
        let sp = self.span(start, end);
        let mut d = Diagnostic::error("E0016", sp, "`r#\"...\"#` is Rust syntax; AIOL raw strings are `r\"...\"` or `r\"\"\"...\"\"\"`");
        let one_line = !content.contains('\n') && !content.contains('\r');
        if one_line && !content.contains('"') {
            d = d.fix(Fix::new("Use `r\"...\"`", vec![Edit { span: sp, replacement: format!("r\"{content}\"") }]));
        } else if one_line && !content.contains("\"\"\"") && !content.ends_with('"') && !content.trim().is_empty() {
            d = d.fix(Fix::new("Use `r\"\"\"...\"\"\"`", vec![Edit { span: sp, replacement: format!("r\"\"\"{content}\"\"\"") }]));
        }
        self.diags.push(d);
        self.push(Tok::Str(vec![StrPart::Text(content)]), start);
        true
    }

    fn lex_single(&mut self, start: usize, raw: bool) -> Vec<StrPart> {
        let mut parts = Vec::new();
        let mut text = String::new();
        loop {
            match self.peek() {
                None | Some('\n') => {
                    self.error("E0002", start, self.pos, "unterminated string literal");
                    break;
                }
                Some('"') => {
                    self.pos += 1;
                    break;
                }
                Some('\\') if !raw => self.lex_escape(&mut text),
                Some('$') if !raw && self.byte_at(self.pos + 1) == b'{' => {
                    if !text.is_empty() {
                        parts.push(StrPart::Text(std::mem::take(&mut text)));
                    }
                    if let Some(p) = self.lex_interp() {
                        parts.push(p);
                    }
                }
                Some(c) => {
                    if c == '{' && !raw {
                        self.note_brace();
                    }
                    text.push(c);
                    self.pos += c.len_utf8();
                }
            }
        }
        if !text.is_empty() || parts.is_empty() {
            parts.push(StrPart::Text(text));
        }
        parts
    }

    fn lex_triple(&mut self, start: usize, raw: bool) -> Vec<StrPart> {
        // Pass 1: find the closing quotes.
        let content_start = self.pos;
        let mut i = self.pos;
        let mut close = None;
        let mut depth = 0i32;
        while i < self.end {
            let b = self.bytes[i];
            if b == b'\\' && !raw {
                i += 2;
                continue;
            }
            if b == b'$' && !raw && self.byte_at(i + 1) == b'{' {
                depth += 1;
                i += 2;
                continue;
            } else if b == b'{' && !raw && depth > 0 {
                depth += 1;
            } else if b == b'}' && !raw && depth > 0 {
                depth -= 1;
            } else if depth == 0 && self.bytes[i..self.end].starts_with(b"\"\"\"") {
                close = Some(i);
                break;
            }
            i += 1;
        }
        let close = match close {
            Some(c) => c,
            None => {
                self.error("E0002", start, self.end, "unterminated multi-line string");
                self.end
            }
        };
        let raw_content = &self.src[content_start..close];
        // Determine trimming.
        let mut body_start = content_start;
        if raw_content.starts_with('\n') {
            body_start += 1;
        } else if raw_content.starts_with("\r\n") {
            body_start += 2;
        }
        let mut body_end = close;
        if let Some(last_nl) = self.src[body_start..close].rfind('\n') {
            let tail = &self.src[body_start + last_nl + 1..close];
            if tail.trim().is_empty() {
                body_end = body_start + last_nl;
            }
        } else if self.src[body_start..close].trim().is_empty() {
            body_end = body_start;
        }
        let body = &self.src[body_start..body_end.max(body_start)];
        let indent = body
            .split('\n')
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
            .min()
            .unwrap_or(0);
        // Pass 2: scan with indentation removal.
        let mut parts = Vec::new();
        let mut text = String::new();
        self.pos = body_start;
        let mut at_line_start = true;
        while self.pos < body_end {
            if at_line_start {
                let mut skipped = 0;
                while skipped < indent && self.pos < body_end && matches!(self.byte_at(self.pos), b' ' | b'\t') {
                    self.pos += 1;
                    skipped += 1;
                }
                at_line_start = false;
                if self.pos >= body_end {
                    break;
                }
            }
            let c = self.peek().unwrap();
            if c == '\n' {
                text.push('\n');
                self.pos += 1;
                at_line_start = true;
            } else if c == '\r' {
                self.pos += 1;
            } else if c == '\\' && !raw {
                self.lex_escape(&mut text);
            } else if c == '$' && !raw && self.byte_at(self.pos + 1) == b'{' {
                if !text.is_empty() {
                    parts.push(StrPart::Text(std::mem::take(&mut text)));
                }
                if let Some(p) = self.lex_interp() {
                    parts.push(p);
                }
            } else {
                if c == '{' && !raw {
                    self.note_brace();
                }
                text.push(c);
                self.pos += c.len_utf8();
            }
        }
        if !text.is_empty() || parts.is_empty() {
            parts.push(StrPart::Text(text));
        }
        self.pos = (close + 3).min(self.end);
        parts
    }

    fn lex_escape(&mut self, text: &mut String) {
        let start = self.pos;
        self.pos += 1;
        match self.bump() {
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('r') => text.push('\r'),
            Some('0') => text.push('\0'),
            Some('\\') => text.push('\\'),
            Some('"') => text.push('"'),
            Some('$') => text.push('$'),
            Some('{') => text.push('{'),
            Some('}') => text.push('}'),
            Some('u') if self.peek() == Some('{') => {
                self.pos += 1;
                let hs = self.pos;
                while self.peek().map_or(false, |c| c.is_ascii_hexdigit()) {
                    self.pos += 1;
                }
                let hex = &self.src[hs..self.pos];
                if self.peek() == Some('}') {
                    self.pos += 1;
                }
                match u32::from_str_radix(hex, 16).ok().and_then(char::from_u32) {
                    Some(ch) => text.push(ch),
                    None => self.error("E0004", start, self.pos, "invalid unicode escape"),
                }
            }
            Some(c) => {
                self.error("E0004", start, self.pos, format!("invalid escape `\\{c}`"));
            }
            None => {}
        }
    }

    /// At a literal `{` in a string: remembers `{name}`, which other languages would interpolate.
    fn note_brace(&mut self) {
        let rest = &self.src[self.pos + 1..self.end];
        let n = rest.find(|c: char| !is_ident_char(c)).unwrap_or(rest.len());
        if n > 0 && rest[..n].starts_with(is_ident_start) && rest[n..].starts_with('}') {
            self.braces.push((self.span(self.pos, self.pos + n + 2), rest[..n].to_string()));
        }
    }

    /// At `${` inside a string. Lexes the interpolated expression.
    fn lex_interp(&mut self) -> Option<StrPart> {
        let open = self.pos;
        self.pos += 2;
        let inner_start = self.pos;
        let mut depth = 0;
        let mut i = self.pos;
        let mut in_str = false;
        while i < self.end {
            let b = self.bytes[i];
            if in_str {
                if b == b'\\' {
                    i += 2;
                    continue;
                }
                if b == b'"' {
                    in_str = false;
                } else if b == b'\n' {
                    break;
                }
            } else if b == b'"' {
                in_str = true;
            } else if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            } else if b == b'\n' {
                break;
            }
            i += 1;
        }
        if i >= self.end || self.bytes[i] != b'}' || in_str {
            // Most likely literal text such as "${": report it once, with the fix,
            // and keep lexing the string as if it had been escaped.
            let span = self.span(open, open + 1);
            self.diags.push(
                Diagnostic::error("E0002", span, "`${` starts an interpolation that is never closed; a literal `${` is written `\\${`")
                    .fix(Fix::new("Escape the `$`", vec![Edit { span, replacement: "\\$".into() }])),
            );
            self.pos = open + 1;
            return Some(StrPart::Text("$".into()));
        }
        let mut sub = Lexer::new(self.src, self.file, inner_start, i, true);
        sub.run();
        self.diags.extend(sub.diags);
        self.comments.extend(sub.comments);
        self.braces.extend(sub.braces);
        self.pos = i + 1;
        Some(StrPart::Interp(sub.tokens, self.span(inner_start, i)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(s: &str) -> Vec<Tok> {
        lex(s, FileId(0)).tokens.into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn basic_tokens() {
        let t = toks("let x = 1 + 2.5");
        assert_eq!(t[0], Tok::Kw(Kw::Let));
        assert_eq!(t[3], Tok::Int(1));
        assert!(matches!(t[5], Tok::Float(v, _) if v == 2.5));
    }

    #[test]
    fn smallest_int_after_minus() {
        // The parser folds `-` with it into `i64::MIN`; alone it does not fit.
        assert_eq!(toks("-9223372036854775808")[1], Tok::Int(i64::MIN));
        let r = lex("9223372036854775808", FileId(0));
        assert!(r.diags.items.iter().any(|d| d.code == "E0003"));
    }

    #[test]
    fn newlines_inside_parens_dropped() {
        let t = toks("f(\n1,\n2\n)\nx");
        assert!(!t[..t.len() - 3].iter().any(|t| matches!(t, Tok::Newline { .. })));
        assert!(t.iter().any(|t| matches!(t, Tok::Newline { .. })));
    }

    #[test]
    fn interpolation() {
        let t = toks("\"a${b + 1}c\"");
        match &t[0] {
            Tok::Str(parts) => {
                assert_eq!(parts.len(), 3);
                assert!(matches!(&parts[1], StrPart::Interp(ts, _) if ts.len() == 4));
            }
            _ => panic!(),
        }
        // Braces and a lone `$` are text; `\$` escapes the `$` of `${`.
        let t = toks(r#""{a} $5 \${b} ${c}""#);
        match &t[0] {
            Tok::Str(parts) => {
                assert_eq!(parts[0], StrPart::Text("{a} $5 ${b} ".into()));
                assert!(matches!(&parts[1], StrPart::Interp(ts, _) if ts.len() == 2));
            }
            _ => panic!(),
        }
        let r = lex(r#""{x} ${y} {z}""#, FileId(0));
        assert_eq!(r.literal_braces.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>(), ["x", "z"]);
    }

    #[test]
    fn triple_dedent() {
        let t = toks("let s = \"\"\"\n    a\n      b\n    \"\"\"");
        match &t[3] {
            Tok::Str(parts) => assert_eq!(parts[0], StrPart::Text("a\n  b".into())),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rust_raw_string_gets_a_fix() {
        let r = lex("r#\"a \"b\" c\"# r##\"x\"##", FileId(0));
        let codes: Vec<_> = r.diags.items.iter().map(|d| d.code).collect();
        assert_eq!(codes, ["E0016", "E0016"]);
        assert!(matches!(&r.tokens[0].tok, Tok::Str(p) if p[0] == StrPart::Text("a \"b\" c".into())));
        assert_eq!(r.diags.items[0].fixes[0].edits[0].replacement, "r\"\"\"a \"b\" c\"\"\"");
        assert_eq!(r.diags.items[1].fixes[0].edits[0].replacement, "r\"x\"");
    }

    #[test]
    fn tagged_and_raw() {
        let t = toks("url\"x${a}\" r\"${raw}\"");
        assert!(matches!(&t[0], Tok::Tagged(tag, _) if tag == "url"));
        assert!(matches!(&t[1], Tok::Str(p) if p[0] == StrPart::Text("${raw}".into())));
    }

    #[test]
    fn c_style_ops_report() {
        let r = lex("a && b", FileId(0));
        assert_eq!(r.diags.items[0].code, "E0013");
        assert_eq!(r.tokens[1].tok, Tok::Kw(Kw::And));
    }

    #[test]
    fn decimal_and_method_on_int() {
        let t = toks("19.99d 1.to_float() 0..10");
        assert_eq!(t[0], Tok::Decimal("19.99".into()));
        assert_eq!(t[1], Tok::Int(1));
        assert_eq!(t[2], Tok::Dot);
        assert_eq!(t[7], Tok::DotDot);
    }
}
