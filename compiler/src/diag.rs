//! Diagnostics: a stable id, a position, one line of what is wrong, and where
//! possible the text to write instead.

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Diag {
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub id: &'static str,
    pub msg: String,
    pub fix: Option<String>,
    /// Where what it is about ends (the line, and the column just past it); (0, 0): not known.
    pub end: (u32, u32),
}

impl Diag {
    pub fn new(pos: (u32, u32), id: &'static str, msg: &str) -> Diag {
        Diag { file: String::new(), line: pos.0, col: pos.1, id, msg: msg.to_string(), fix: None, end: (0, 0) }
    }
    pub fn fix(mut self, fix: &str) -> Diag {
        self.fix = Some(fix.to_string());
        self
    }
    pub fn human(&self) -> String {
        let fix = self.fix.as_ref().map(|f| format!(" ({f})")).unwrap_or_default();
        format!("{}:{}:{}: error[{}]: {}{}", self.file, self.line, self.col, self.id, self.msg, fix)
    }
    /// As `human`, with the line it is about under it and what is wrong underlined, where a
    /// person is reading (a terminal, or `MOTE_PRETTY=1`); to a file or a pipe, `human` alone,
    /// one line a diagnostic, as tools and scripts read it.
    pub fn shown(&self, warning: bool) -> String {
        use std::io::IsTerminal;
        let line = if warning { self.human_warning() } else { self.human() };
        let pretty = match std::env::var("MOTE_PRETTY").as_deref() {
            Ok("1") => true,
            Ok("0") => false,
            _ => std::io::stderr().is_terminal(),
        };
        if !pretty {
            return line;
        }
        let Ok(src) = std::fs::read_to_string(&self.file) else { return line };
        let Some(text) = src.lines().nth(self.line.saturating_sub(1) as usize) else { return line };
        let width = if self.end.0 == self.line && self.end.1 > self.col { self.end.1 - self.col } else { 1 };
        let n = self.line.to_string();
        let pad = " ".repeat(n.len());
        // (Columns count characters; a tab before the place is kept, so the mark stands under it.)
        let lead: String = text
            .chars()
            .take(self.col.saturating_sub(1) as usize)
            .map(|c| if c == '\t' { '\t' } else { ' ' })
            .collect();
        format!("{line}\n {n} | {text}\n {pad} | {lead}{}", "^".repeat(width as usize))
    }
    /// As `human`, for what is not an error yet.
    pub fn human_warning(&self) -> String {
        self.human().replacen(": error[", ": warning[", 1)
    }
    /// As `json`, with `"severity":"warning"`.
    pub fn json_warning(&self) -> String {
        format!("{},\"severity\":\"warning\"}}", self.json().trim_end_matches('}'))
    }
    pub fn json(&self) -> String {
        format!(
            "{{\"file\":{},\"line\":{},\"col\":{},{}\"id\":\"{}\",\"message\":{},\"fix\":{}}}",
            json_strict(&self.file),
            self.line,
            self.col,
            // (Where what it is about ends, when the tree says.)
            if self.end.0 > 0 {
                format!("\"end_line\":{},\"end_col\":{},", self.end.0, self.end.1)
            } else {
                String::new()
            },
            self.id,
            json_strict(&self.msg),
            self.fix.as_ref().map(|f| json_strict(f)).unwrap_or("null".into())
        )
    }
}

/// A JavaScript string literal, for the programs the compiler writes. `<` is escaped so the
/// result is safe inside an inline `<script>`: as `\x3c`, the shortest way, which JavaScript
/// reads and JSON does not. What is to be read as JSON is written with `json_strict`.
pub fn json_str(s: &str) -> String {
    json_text(s, "\\x3c")
}

/// A JSON string literal, as any JSON parser reads it (`mote check --json` and the like).
/// `<` is `\u003c`: still safe inside an inline `<script>`.
pub fn json_strict(s: &str) -> String {
    json_text(s, "\\u003c")
}

/// A JSON string literal with `<` left as it is: for a file that is only ever read as JSON.
pub fn json_plain(s: &str) -> String {
    json_text(s, "<")
}

fn json_text(s: &str, lt: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '<' => o.push_str(lt),
            '\u{2028}' => o.push_str("\\u2028"),
            '\u{2029}' => o.push_str("\\u2029"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}
