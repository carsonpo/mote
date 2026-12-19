//! `server listen smtp(c) port=2525 …` + a block: connections the back end accepts, below
//! HTTP, the block run for each (`crate::listen`).
//!
//! It is an `Item::Func` with `thread: LISTEN`, named `listen$<name>$line_col`, its one
//! parameter the connection (a `socket`), its `every` the record of what was said after it
//! (`port`, `tls`, `cert`, `key`, `host`, `timeout`, `max`, `maxIp`, `refuse`), and its
//! `limit` in its guard.

use super::*;
use crate::listen::{ATTRS, FIX, LISTEN};

impl Parser {
    /// One of this file's items, if the line begins one: true when it was read.
    pub(super) fn listen_item(&mut self, b: &mut Body, kw: &str, pos: Pos) -> bool {
        if kw != "server" || !matches!(&self.at(1).t, T::Id(k) if k == "listen") {
            return false;
        }
        self.bump();
        self.bump();
        let name = match self.peek().clone() {
            T::Id(n) => {
                self.bump();
                n
            }
            _ => {
                let d = Diag::new(pos, "H390", "`server listen` names what it listens for, then its connection");
                self.errs.push(d.fix(FIX));
                self.sync();
                return true;
            }
        };
        let (params, _) = self.typed_params();
        let mut said: Vec<(String, Expr)> = Vec::new();
        let mut guard: Option<Box<Guard>> = None;
        while !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
            let at = self.pos();
            if self.is_kw("limit") && matches!(self.at(1).t, T::Num(_)) {
                let (_, g) = self.guard();
                if guard.is_some() {
                    self.errs.push(Diag::new(at, "H390", "a `server listen` has one `limit`").fix(FIX));
                }
                guard = g;
                continue;
            }
            // `tls`, alone: TLS from the first byte.
            if self.is_kw("tls") && !matches!(self.at(1).t, T::P("=")) {
                self.bump();
                said.push(("tls".into(), Expr::Bool(true)));
                continue;
            }
            let word = match self.peek().clone() {
                T::Id(w) if matches!(self.at(1).t, T::P("=")) => w,
                _ => {
                    let d = Diag::new(at, "H390", "this is not something a `server listen` says");
                    self.errs.push(d.fix(FIX));
                    while !matches!(self.peek(), T::Nl | T::Eof | T::Dedent) {
                        self.bump();
                    }
                    break;
                }
            };
            self.bump();
            self.bump();
            let value = self.bin(1);
            if !ATTRS.contains(&word.as_str()) {
                let msg = format!("a `server listen` has no `{word}=`");
                self.errs.push(Diag::new(at, "H390", &msg).fix(FIX));
            } else if said.iter().any(|(k, _)| *k == word) {
                let msg = format!("`{word}=` is said twice");
                self.errs.push(Diag::new(at, "H390", &msg).fix(FIX));
            } else {
                said.push((word, value));
            }
        }
        let body = self.block();
        let types = params.iter().map(|_| Some(Ty::Name("socket".into(), pos))).collect();
        b.items.push(Item::Func {
            name: format!("listen${name}${}_{}", pos.0, pos.1),
            params,
            types,
            muts: Vec::new(),
            ret: None,
            body,
            pure: true,
            thread: LISTEN,
            requires: None,
            guard,
            every: Some(Expr::Object(said)),
            newest: false,
            pos,
        });
        true
    }
}
