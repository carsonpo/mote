//! `extern js "./glue.js"` and the fns under it, and `extern script "https://…"` (`crate::js`).
//!
//! Each fn under `extern js` is an `Item::Func` of thread 0, placed as a plain fn is (the page,
//! a worker, the back end: whatever reaches it), whose body is only marks (`crate::js::of`):
//! the file as written, whether it may run in a worker, and where it is (filled in by `load`).

use super::*;

impl Parser {
    /// The line begins with `extern js` or `extern script`.
    pub(super) fn extern_js(&mut self, b: &mut Body, pos: Pos) {
        self.bump();
        let script = self.ident("js or script") == "script";
        let file = match self.peek().clone() {
            T::Str(s) => {
                self.bump();
                Some(s)
            }
            _ => None,
        };
        if script {
            // `extern script "https://js.stripe.com/v3/" integrity="sha384-…"`.
            let mut integrity = None;
            while let T::Id(k) = self.peek().clone() {
                if k == "integrity" && matches!(self.at(1).t, T::P("=")) && matches!(self.at(2).t, T::Str(_)) {
                    self.bump();
                    self.bump();
                    if let T::Str(s) = self.bump().t {
                        integrity = Some(s);
                    }
                } else {
                    break;
                }
            }
            if !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
                let d = Diag::new(
                    self.pos(),
                    "H245",
                    "after `extern script \"https://…\"` comes only `integrity=\"sha384-…\"`",
                );
                self.errs.push(d.fix("extern script \"https://js.stripe.com/v3/\" integrity=\"sha384-…\""));
                self.sync();
            } else {
                self.end_line();
            }
            match file {
                Some(url) => b.scripts.push((url, integrity, pos)),
                None => {
                    let d = Diag::new(pos, "H245", "`extern script` names the script's whole address");
                    self.errs.push(d.fix("extern script \"https://js.stripe.com/v3/\""));
                }
            }
            return;
        }
        // `off`: the file may also be run in a worker (it touches no page).
        let off = self.eat_kw("off");
        let Some(file) = file else {
            let d = Diag::new(pos, "H240", "`extern js` names a JavaScript file of the program's own");
            self.errs.push(
                d.fix("extern js \"./glue.js\", and under it the fns it exports: `fn confetti(count: number): none`"),
            );
            self.sync();
            return;
        };
        let fix = "under `extern js \"./glue.js\"`, one line for each fn the file exports: `fn confetti(count: number): none`";
        if !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
            self.errs.push(Diag::new(self.pos(), "H240", "after `extern js \"file\"` comes only `off`").fix(fix));
            self.sync();
            return;
        }
        self.end_line();
        if !matches!(self.peek(), T::Indent) {
            self.errs.push(Diag::new(pos, "H240", &format!("`extern js \"{file}\"` declares no fn")).fix(fix));
            return;
        }
        self.bump();
        while !matches!(self.peek(), T::Dedent | T::Eof) {
            let at = self.pos();
            if matches!(self.peek(), T::Nl) {
                self.bump();
                continue;
            }
            if !self.is_kw("fn") || !matches!(self.at(1).t, T::Id(_)) {
                self.errs.push(Diag::new(at, "H240", "a line under `extern js` is a fn the file exports").fix(fix));
                self.sync();
                continue;
            }
            self.bump();
            let name = self.ident("a name");
            let (params, types) = self.typed_params();
            let ret = if self.eat_p(":") { Some(self.ty()) } else { None };
            if !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
                let d = Diag::new(
                    self.pos(),
                    "H240",
                    "a fn under `extern js` has no body: the file's export is what it does",
                );
                self.errs.push(d.fix("end the line after its type: `fn confetti(count: number): none`"));
                self.sync();
            } else {
                self.end_line();
            }
            if matches!(self.peek(), T::Indent) {
                let d = Diag::new(
                    self.pos(),
                    "H240",
                    "a fn under `extern js` has no body: the file's export is what it does",
                );
                self.errs.push(d.fix("take the lines under it away"));
                self.sync();
            }
            b.items.push(Item::Func {
                name,
                params,
                types,
                muts: Vec::new(),
                ret,
                body: crate::js::marks(&file, off, at),
                pure: true,
                thread: 0,
                requires: None,
                guard: None,
                every: None,
                newest: false,
                pos: at,
            });
        }
        if matches!(self.peek(), T::Dedent) {
            self.bump();
        }
    }
}
