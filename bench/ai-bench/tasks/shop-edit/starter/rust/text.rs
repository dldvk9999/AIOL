//! Splitting input text into lines and fields.

/// (line number, fields) for each line that is not blank or a `#` comment.
/// Lines are counted from 1, a trailing `\r` is dropped, and fields are separated by spaces or tabs.
pub fn content_lines(text: &str) -> Vec<(usize, Vec<String>)> {
    let mut out = Vec::new();
    for (i, raw) in text.split('\n').enumerate() {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let fields: Vec<String> = raw.split([' ', '\t']).filter(|f| !f.is_empty()).map(String::from).collect();
        if fields.is_empty() || fields[0].starts_with('#') {
            continue;
        }
        out.push((i + 1, fields));
    }
    out
}

/// The number for 1 to `max_digits` ASCII digits.
pub fn whole(text: &str, max_digits: usize) -> Option<i64> {
    if text.is_empty() || text.len() > max_digits || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}
