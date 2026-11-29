//! `words "de"` and its lines, `words "de" from "./de.words"`, and a `.words` file's lines
//! (`crate::words`).

use super::*;

impl Parser {
    /// The line begins with `words "…"`.
    pub(super) fn words(&mut self, b: &mut Body, pos: Pos) {
        let start = self.i;
        self.bump();
        let lang = match self.bump().t {
            T::Str(s) => s,
            _ => String::new(),
        };
        let mut from = None;
        if self.eat_kw("from") {
            match self.peek().clone() {
                T::Str(f) => {
                    self.bump();
                    from = Some(f);
                }
                _ => {
                    let d = Diag::new(self.pos(), "H254", "`words \"de\" from` names a file of the program's own");
                    self.errs
                        .push(d.fix("words \"de\" from \"./de.words\": lines of `key = \"text\"`, beside this file"));
                }
            }
        }
        if !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
            let d = Diag::new(self.pos(), "H254", "after `words \"de\"` comes only `from \"./de.words\"`");
            self.errs.push(d.fix("words \"de\", and under it `hello = \"Hallo, {name}!\"`"));
            self.sync();
            b.words.push(Words { lang, from, lines: Vec::new(), pos });
            return;
        }
        self.end_line();
        let mut lines = Vec::new();
        if matches!(self.peek(), T::Indent) {
            self.bump();
            self.word_lines(&mut lines, true);
            if matches!(self.peek(), T::Dedent) {
                self.bump();
            }
        }
        if from.is_some() && !lines.is_empty() {
            let d = Diag::new(pos, "H254", "`words \"…\" from \"file\"` has its lines in the file, not under it");
            self.errs.push(d.fix("one or the other: the lines under `words \"de\"`, or in the file it names"));
        }
        self.note("words", &lang, start);
        b.words.push(Words { lang, from, lines, pos });
    }

    /// A `.words` file, read whole: its lines, as under `words "…"`.
    pub fn words_file(&mut self) -> Vec<WordLine> {
        let mut lines = Vec::new();
        self.word_lines(&mut lines, false);
        lines
    }

    /// `key = "text"` and `key = {one: "…", other: "…"}` lines, to the end of the block (or the file).
    fn word_lines(&mut self, lines: &mut Vec<WordLine>, block: bool) {
        let fix = "a line `key = \"text {name}\"`, or for a count `key = {one: \"{n} item\", other: \"{n} items\"}`";
        loop {
            match self.peek() {
                T::Eof => return,
                T::Dedent if block => return,
                T::Nl | T::Dedent | T::Indent => {
                    self.bump();
                    continue;
                }
                _ => {}
            }
            let at = self.pos();
            // The key: names with `.` between them (`cart.items`).
            let mut key = String::new();
            while let T::Id(k) = self.peek().clone() {
                self.bump();
                key.push_str(&k);
                if self.is_p(".") && matches!(self.at(1).t, T::Id(_)) {
                    self.bump();
                    key.push('.');
                } else {
                    break;
                }
            }
            if key.is_empty() || !self.eat_p("=") {
                self.errs.push(Diag::new(at, "H254", "a line of words is a key, `=`, and its text").fix(fix));
                self.sync();
                continue;
            }
            let forms = match self.expr() {
                Expr::Str(s) => Some(vec![(String::new(), s)]),
                Expr::Object(fs) => {
                    let mut forms = Vec::new();
                    for (k, v) in fs {
                        match v {
                            Expr::Str(s) => forms.push((k, s)),
                            _ => forms.push((k, "\u{0}".into())),
                        }
                    }
                    Some(forms)
                }
                _ => None,
            };
            match forms {
                Some(forms) => lines.push(WordLine { key, forms, pos: at }),
                None => self.errs.push(
                    Diag::new(at, "H254", &format!("`{key}` is a text written out, or its forms for a count")).fix(fix),
                ),
            }
            self.end_line();
        }
    }
}
