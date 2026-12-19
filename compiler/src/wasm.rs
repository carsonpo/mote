//! `wasm fn`: a fn, and every plain fn it reaches, compiled to one WebAssembly module.
//!
//! Calls inside the group are wasm calls: nothing is copied between them. Values are copied
//! once on the way in and once on the way out, at the fn that says `wasm` (the edge, written as
//! JavaScript by `loader`). The JavaScript of every fn is still emitted: it runs until the module
//! is ready, and wherever there is none.
//!
//! What can go: numbers, bools, shapes whose fields can go, and lists of those; `let`, writes,
//! `if`, `while`, `for … in`, `return`, `break`, `continue`; arithmetic, comparisons, `Math.*`,
//! `.length`, `xs[i]`, `xs.push(v)`, a shape or a list written out, and calls of fns of the group.
//! Anything else is refused, with the word that cannot go (`H220`).
//!
//! In memory: a number is 8 bytes (f64); a bool or a pointer is 4, in a slot of 8. A shape is a
//! pointer to its fields' slots, in the order declared. A list is a pointer to {data, length,
//! room}; its elements are slots. Memory is handed out from a pointer that only goes up, and the
//! edge puts it back when the outermost call returns: nothing is freed one by one.

use crate::ast::{Body, Expr, Item, Pos, Stmt, Ty, TypedKind};
use crate::diag::Diag;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct FastSig {
    pub index: usize,
    pub params: Vec<FastParam>,
    pub ret: FastRet,
    pub scratch: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum FastParam {
    Num,
    I32,
    U32,
    Bool,
    Typed(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub enum FastRet {
    Num,
    U32,
    Bool,
}

thread_local! {
    /// The fns that say `wasm`, each with its number in the module's table, while a program is
    /// emitted (`emit.rs` writes the way in at the top of each).
    pub static ROOTS: std::cell::RefCell<HashMap<String, usize>> = Default::default();
    /// Direct zero-overhead JS->WASM fast-path signatures for scalar & `shared` typed-array roots.
    pub static FAST: std::cell::RefCell<HashMap<String, FastSig>> = Default::default();
}

pub fn set_roots(m: Option<&Module>) {
    ROOTS.with(|r| {
        *r.borrow_mut() = m.iter().flat_map(|m| m.roots.iter().cloned().enumerate().map(|(i, n)| (n, i))).collect();
    });
    FAST.with(|f| {
        *f.borrow_mut() = m.map(|m| m.fast.clone()).unwrap_or_default();
    });
}

/// Emits the JS prologue at the top of a `wasm fn`: takes a direct monomorphic JS->WASM call
/// when every typed-array arg is an attached `shared` view (zero allocation, zero copies, zero
/// `DataView`), falling back to `g.__motewe` for regular arrays and to JS on a WASM trap.
pub fn entry_js(name: &str, params: &[String]) -> String {
    let Some(i) = ROOTS.with(|r| r.borrow().get(name).copied()) else {
        return String::new();
    };
    let ps: Vec<String> = params.iter().map(|p| format!("${p}")).collect();
    let ps_list = ps.join(",");
    let slow = format!("const r=g.__motewe({i},[{ps_list}]);if(r!==g.__motewe)return r");
    let fast = FAST.with(|f| f.borrow().get(name).cloned());
    if let Some(fs) = fast {
        if fs.params.len() == params.len() {
            let mut decls = Vec::new();
            let mut checks = Vec::new();
            let mut args = Vec::new();
            for (idx, (p, kind)) in ps.iter().zip(&fs.params).enumerate() {
                match *kind {
                    FastParam::Num => args.push(format!("+{p}")),
                    FastParam::I32 => args.push(format!("{p}|0")),
                    FastParam::U32 => args.push(format!("{p}>>>0")),
                    FastParam::Bool => args.push(format!("{p}?1:0")),
                    FastParam::Typed(k) => {
                        let e = format!("_e{idx}");
                        decls.push(e.clone());
                        checks.push(format!("({e}=_wm.get({p}))&&{e}[1]===\"{k}\"&&{p}.buffer===_b"));
                        args.push(format!("{e}[0]"));
                    }
                }
            }
            let call_expr = format!("_m.f{}({})", fs.index, args.join(","));
            let ret_expr = match fs.ret {
                FastRet::Num => call_expr,
                FastRet::U32 => format!("({call_expr}>>>0)"),
                FastRet::Bool => format!("!!{call_expr}"),
            };
            let body = if fs.scratch {
                format!("const _t=_m.k();try{{return {ret_expr}}}catch(e){{if(!(e instanceof WebAssembly.RuntimeError))throw e}}finally{{_m.r(_t)}}")
            } else {
                format!("try{{return {ret_expr}}}catch(e){{if(!(e instanceof WebAssembly.RuntimeError))throw e}}")
            };
            if checks.is_empty() {
                return format!(
                    "{{const g=globalThis;if(g.__motew===undefined&&typeof WSL!=\"undefined\")WSL();const _m=g.__motew;if(_m){{{body}}}}}"
                );
            }
            return format!(
                "{{const g=globalThis;if(g.__motew===undefined&&typeof WSL!=\"undefined\")WSL();const _m=g.__motew,_wm=g.__motewm;if(_m){{const _b=_m.memory.buffer;let {};if({}){{{body}}}else{{{slow}}}}}}}",
                decls.join(","),
                checks.join("&&")
            );
        }
    }
    format!("{{const g=globalThis;if(g.__motew===undefined&&typeof WSL!=\"undefined\")WSL();if(g.__motew){{{slow}}}}}")
}

#[derive(Clone, Debug, PartialEq)]
enum W {
    Num,
    F32,
    /// A whole number, kept as one (64 bits; never beyond what a JavaScript number holds exactly).
    Int,
    /// A 32-bit signed integer (`i32`): native wasm i32 ops, no 2^53 overflow traps.
    I32,
    /// A 32-bit unsigned integer (`u32`): native wasm i32 unsigned ops.
    U32,
    Bool,
    Shape(String),
    List(Box<W>),
    /// A fixed-type numeric list (`f64[]`, `i32[]`, `f32[]`, `u32[]`) with tightly packed elements.
    Typed(TypedKind),
    Void,
}

impl W {
    /// As the wasm value type.
    fn val(&self) -> u8 {
        match self {
            W::Num => F64,
            W::F32 => F32,
            W::Int => I64,
            _ => I32,
        }
    }
    fn held(&self) -> bool {
        !matches!(self, W::Num | W::F32 | W::Int | W::I32 | W::U32 | W::Bool)
    }
    fn typed_elem(kind: TypedKind) -> W {
        match kind {
            TypedKind::F64 => W::Num,
            TypedKind::I32 => W::I32,
            TypedKind::F32 => W::F32,
            TypedKind::U32 => W::U32,
        }
    }
}

const I32: u8 = 0x7f;
const I64: u8 = 0x7e;
const F32: u8 = 0x7d;
const F64: u8 = 0x7c;
/// The largest whole number a JavaScript number holds exactly: no whole number kept here is beyond it.
const EXACT: i64 = 1 << 53;

/// What the host lends: the parts of `Math` wasm has no instruction for, and `%` on what is not whole.
const IMPORTS: &[(&str, usize)] = &[
    ("fmod", 2),
    ("pow", 2),
    ("atan2", 2),
    ("hypot", 2),
    ("sin", 1),
    ("cos", 1),
    ("tan", 1),
    ("asin", 1),
    ("acos", 1),
    ("atan", 1),
    ("exp", 1),
    ("log", 1),
    ("log2", 1),
    ("log10", 1),
    ("cbrt", 1),
    ("round", 1),
    ("sign", 1),
    ("random", 0),
];
/// The module's own helpers, after the imports: their numbers.
const ALLOC: u32 = IMPORTS.len() as u32;
const LIST_NEW: u32 = ALLOC + 1;
const LIST_ROOM: u32 = ALLOC + 2;
const REM: u32 = ALLOC + 3;
const MARK: u32 = ALLOC + 4;
const RESET: u32 = ALLOC + 5;
const TO_INT: u32 = ALLOC + 6;
const PALLOC: u32 = ALLOC + 7;
const TYPED_NEW: u32 = ALLOC + 8;
const FIRST: u32 = ALLOC + 9;

fn leb(out: &mut Vec<u8>, mut n: u64) {
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn sleb(out: &mut Vec<u8>, mut n: i64) {
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        if (n == 0 && b & 0x40 == 0) || (n == -1 && b & 0x40 != 0) {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

/// One fn's instructions as they are written.
#[derive(Default)]
struct Code {
    b: Vec<u8>,
}

impl Code {
    fn op(&mut self, o: u8) -> &mut Self {
        self.b.push(o);
        self
    }
    fn idx(&mut self, o: u8, n: u32) -> &mut Self {
        self.b.push(o);
        leb(&mut self.b, n as u64);
        self
    }
    fn get(&mut self, l: u32) -> &mut Self {
        self.idx(0x20, l)
    }
    fn set(&mut self, l: u32) -> &mut Self {
        self.idx(0x21, l)
    }
    fn tee(&mut self, l: u32) -> &mut Self {
        self.idx(0x22, l)
    }
    fn call(&mut self, f: u32) -> &mut Self {
        self.idx(0x10, f)
    }
    fn i(&mut self, n: i32) -> &mut Self {
        self.b.push(0x41);
        sleb(&mut self.b, n as i64);
        self
    }
    /// A whole number (64 bits).
    fn l(&mut self, n: i64) -> &mut Self {
        self.b.push(0x42);
        sleb(&mut self.b, n);
        self
    }
    fn f(&mut self, n: f64) -> &mut Self {
        self.b.push(0x44);
        self.b.extend(n.to_le_bytes());
        self
    }
    fn f32_const(&mut self, n: f32) -> &mut Self {
        self.b.push(0x43);
        self.b.extend(n.to_le_bytes());
        self
    }
    /// A load or a store (`o`) at an offset.
    fn mem(&mut self, o: u8, at: u32) -> &mut Self {
        self.b.push(o);
        self.b.push(if matches!(o, 0x2b | 0x39 | 0x29 | 0x37) { 3 } else { 2 });
        leb(&mut self.b, at as u64);
        self
    }
    fn load_i(&mut self, at: u32) -> &mut Self {
        self.mem(0x28, at)
    }
    fn store_i(&mut self, at: u32) -> &mut Self {
        self.mem(0x36, at)
    }
    /// A slot's value, as its type keeps it.
    fn load(&mut self, t: &W, at: u32) -> &mut Self {
        self.mem(
            match t {
                W::Num => 0x2b,
                W::F32 => 0x2a,
                W::Int => 0x29,
                _ => 0x28,
            },
            at,
        )
    }
    fn store(&mut self, t: &W, at: u32) -> &mut Self {
        self.mem(
            match t {
                W::Num => 0x39,
                W::F32 => 0x38,
                W::Int => 0x37,
                _ => 0x36,
            },
            at,
        )
    }
    fn trap_if(&mut self) -> &mut Self {
        self.op(0x04).op(0x40).op(0x00).op(0x0b)
    }
}

struct Sig {
    params: Vec<W>,
    muts: Vec<bool>,
    ret: W,
    index: u32,
}

struct Group {
    shapes: HashMap<String, Vec<(String, W)>>,
    sigs: HashMap<String, Sig>,
    errs: Vec<Diag>,
    /// The `let`s that were taken for whole numbers and were then given one that is not: by
    /// where each is declared. A fn is compiled again when one is found.
    demoted: HashSet<Pos>,
    /// The `number` parameters that are used as whole numbers are (counted against a list's
    /// length, used in an index): (fn, which). The group is compiled again when one is found.
    whole: HashSet<(String, usize)>,
    again: bool,
}

#[derive(Clone)]
struct Var {
    l: u32,
    t: W,
    /// It may be something the fn was handed (the caller's, and here a copy).
    handed: bool,
    decl: Option<Pos>,
    /// Explicitly annotated with a type (`let x: int = ...`): never demoted.
    pinned: bool,
    /// Which parameter it is, if it is one that says `number`.
    param: Option<usize>,
    /// Cached `(data_ptr_local, len_local)` for fixed-length `TypedArray` params (eliminates header loads in loops).
    ta_cache: Option<(u32, u32)>,
}

/// One fn being compiled.
struct Fn<'a> {
    g: &'a mut Group,
    code: Code,
    /// Every local after the parameters: its wasm type.
    locals: Vec<u8>,
    params: u32,
    scopes: Vec<HashMap<String, Var>>,
    ret: W,
    /// The blocks open around what is being written: 1 a loop's top, 2 the block a `break`
    /// leaves, 3 the block a `continue` leaves, 0 any other.
    open: Vec<u8>,
    pos: Pos,
    name: String,
    /// Three whole numbers and a float to work in.
    scratch: [u32; 4],
}

fn ty(t: &Ty, shapes: &HashMap<String, Vec<(String, W)>>) -> Option<W> {
    match t {
        Ty::Name(n, _) if n == "number" || n == "f64" => Some(W::Num),
        Ty::Name(n, _) if n == "f32" => Some(W::F32),
        Ty::Name(n, _) if n == "int" => Some(W::Int),
        Ty::Name(n, _) if n == "i32" => Some(W::I32),
        Ty::Name(n, _) if n == "u32" => Some(W::U32),
        Ty::Name(n, _) if n == "bool" => Some(W::Bool),
        Ty::Name(n, _) if shapes.contains_key(n) => Some(W::Shape(n.clone())),
        Ty::Array(inner) => match &**inner {
            Ty::Name(n, _) => match TypedKind::from_name(n) {
                Some(k) => Some(W::Typed(k)),
                None => Some(W::List(Box::new(ty(inner, shapes)?))),
            },
            _ => Some(W::List(Box::new(ty(inner, shapes)?))),
        },
        _ => None,
    }
}

fn written(t: &Ty) -> String {
    match t {
        Ty::Name(n, _) => n.clone(),
        Ty::Array(t) => format!("{}[]", written(t)),
        Ty::Opt(t) => format!("{}?", written(t)),
        Ty::Record(_) => "{…}".into(),
        Ty::Unknown => "this type".into(),
    }
}

impl Fn<'_> {
    fn refuse(&mut self, what: &str, fix: &str) {
        let msg = format!(
            "`{}` is compiled to WebAssembly (it says `wasm`, or a `wasm fn` calls it), and {what} cannot go there",
            self.name
        );
        self.g.errs.push(Diag::new(self.pos, "H220", &msg).fix(fix));
    }
    fn local(&mut self, t: u8) -> u32 {
        self.locals.push(t);
        self.params + self.locals.len() as u32 - 1
    }
    fn bind(&mut self, name: &str, t: W, handed: bool, decl: Option<Pos>, pinned: bool) -> u32 {
        let l = self.local(t.val());
        self.scopes
            .last_mut()
            .unwrap()
            .insert(name.to_string(), Var { l, t, handed, decl, pinned, param: None, ta_cache: None });
        l
    }
    fn lookup(&self, name: &str) -> Option<Var> {
        self.scopes.iter().rev().find_map(|s| s.get(name)).cloned()
    }

    /// Whether what `e` gives may be something the fn was handed (a parameter, or part of one):
    /// that is the caller's, and a copy here, so a write to it would be lost.
    fn handed(&self, e: &Expr) -> bool {
        match e {
            Expr::Id(n, _) => self.lookup(n).is_some_and(|l| l.handed),
            Expr::Member(o, _, _) | Expr::Index(o, _) | Expr::Typed(o, _) => self.handed(o),
            Expr::Cond(_, a, b) => self.handed(a) || self.handed(b),
            // (What a fn of the group gives back may be what it was given.)
            Expr::Call(_, args) => args.iter().any(|a| self.handed(a)),
            _ => false,
        }
    }

    /// A `number` parameter read where a whole number is: from now on it is taken to be one
    /// (a call that hands it another is done as JavaScript).
    fn wish(&mut self, e: &Expr) {
        if let Expr::Id(n, _) = e {
            if let Some(Var { param: Some(i), t: W::Num, .. }) = self.lookup(n) {
                if self.g.whole.insert((self.name.clone(), i)) {
                    self.g.again = true;
                }
            }
        }
    }

    /// What is on the stack, of type `got`, as `want`. A number that is to be whole is checked.
    fn fit(&mut self, got: W, want: &W, what: &str) -> W {
        match (&got, want) {
            (a, b) if a == b => {}
            (W::Int, W::Num) => {
                self.code.op(0xb9);
            }
            (W::Num, W::Int) => {
                self.code.call(TO_INT);
            }
            (W::I32, W::Num) => {
                self.code.op(0xb7);
            }
            (W::U32, W::Num) => {
                self.code.op(0xb8);
            }
            (W::F32, W::Num) => {
                self.code.op(0xbb);
            }
            (W::Num, W::F32) => {
                self.code.op(0xb6);
            }
            (W::Int, W::F32) => {
                self.code.op(0xb4);
            }
            (W::I32, W::F32) => {
                self.code.op(0xb2);
            }
            (W::U32, W::F32) => {
                self.code.op(0xb3);
            }
            (W::F32, W::Int) => {
                self.code.op(0xbb).call(TO_INT);
            }
            (W::I32, W::Int) => {
                self.code.op(0xac);
            }
            (W::U32, W::Int) => {
                self.code.op(0xad);
            }
            (W::Int, W::I32 | W::U32) => {
                self.code.op(0xa7);
            }
            (W::Num, W::I32) => {
                self.code.idx(0xfc, 2);
            }
            (W::Num, W::U32) => {
                self.code.idx(0xfc, 3);
            }
            (W::F32, W::I32) => {
                self.code.idx(0xfc, 0);
            }
            (W::F32, W::U32) => {
                self.code.idx(0xfc, 1);
            }
            (W::I32, W::U32) | (W::U32, W::I32) => {}
            (W::Void, _) => {}
            _ => self.refuse(&format!("{what} of another type than is wanted there"), "give it that type"),
        }
        want.clone()
    }

    /// A whole number on the stack is kept within what JavaScript holds exactly; beyond, the
    /// call stops here and is done as JavaScript.
    fn within(&mut self) {
        let s = self.scratch[2];
        self.code.tee(s).l(EXACT).op(0x7c).l(EXACT * 2).op(0x56).trap_if().get(s);
    }

    fn num(&mut self, e: &Expr) {
        let t = self.expr(e, Some(&W::Num));
        self.fit(t, &W::Num, "a value");
    }

    fn cond(&mut self, e: &Expr) {
        let t = self.expr(e, Some(&W::Bool));
        match t {
            W::Bool => {}
            // (A number is true when it is neither 0 nor NaN.)
            W::Num => {
                let l = self.scratch[3];
                self.code.tee(l).f(0.0).op(0x62).get(l).get(l).op(0x61).op(0x71);
            }
            W::Int => {
                self.code.l(0).op(0x52);
            }
            W::I32 | W::U32 => {
                self.code.i(0).op(0x47);
            }
            W::F32 => {
                self.code.op(0xbb);
                let l = self.scratch[3];
                self.code.tee(l).f(0.0).op(0x62).get(l).get(l).op(0x61).op(0x71);
            }
            _ => self.refuse("a test of a list or a shape", "test its length, or a field of it"),
        }
    }

    /// The address of a list's or typed array's element: (ptr, index_i64) on the stack, element shift `sh`.
    /// Outside bounds the call traps and falls back to JavaScript.
    fn slot_shift(&mut self, sh: i32) {
        let (l, i) = (self.local(I32), self.scratch[2]);
        self.code.set(i).set(l);
        self.code.get(i).get(l).load_i(4).op(0xad).op(0x5a).trap_if();
        self.code.get(l).load_i(0).get(i).op(0xa7).i(sh).op(0x74).op(0x6a);
    }

    /// Fast i32-indexed element address: (ptr, index_i32) on the stack, element shift `sh`.
    fn slot_i32(&mut self, sh: i32) {
        let (l, i) = (self.local(I32), self.local(I32));
        self.code.set(i).set(l);
        self.code.get(i).get(l).load_i(4).op(0x4f).trap_if();
        self.code.get(l).load_i(0).get(i).i(sh).op(0x74).op(0x6a);
    }

    fn index_shift(&mut self, i: &Expr, sh: i32) {
        let t = self.expr(i, Some(&W::I32));
        if matches!(t, W::I32 | W::U32) {
            self.slot_i32(sh);
            return;
        }
        if t == W::Num {
            self.wish(i);
        }
        self.fit(t, &W::Int, "an index");
        self.slot_shift(sh);
    }

    /// Element address for a `TypedArray` whose `(data_ptr, len)` are cached in WASM locals.
    fn index_cached(&mut self, i: &Expr, data_l: u32, len_l: u32, sh: i32) {
        let t = self.expr(i, Some(&W::I32));
        if matches!(t, W::I32 | W::U32) {
            let idx = self.local(I32);
            self.code.tee(idx).get(len_l).op(0x4f).trap_if();
            self.code.get(data_l).get(idx).i(sh).op(0x74).op(0x6a);
            return;
        }
        if t == W::Num {
            self.wish(i);
        }
        self.fit(t, &W::Int, "an index");
        let idx = self.scratch[2];
        self.code.tee(idx).get(len_l).op(0xad).op(0x5a).trap_if();
        self.code.get(data_l).get(idx).op(0xa7).i(sh).op(0x74).op(0x6a);
    }

    fn field(&mut self, of: &W, name: &str) -> Option<(u32, W)> {
        let W::Shape(s) = of else { return None };
        let fs = self.g.shapes.get(s)?;
        let i = fs.iter().position(|f| f.0 == name)?;
        Some((i as u32 * 8, fs[i].1.clone()))
    }

    fn expr(&mut self, e: &Expr, want: Option<&W>) -> W {
        match e {
            Expr::Num(n) => {
                let v: f64 = n.parse().unwrap_or(0.0);
                if want == Some(&W::I32) && v.fract() == 0.0 && v >= i32::MIN as f64 && v <= i32::MAX as f64 {
                    self.code.i(v as i32);
                    return W::I32;
                }
                if want == Some(&W::U32) && v.fract() == 0.0 && v >= 0.0 && v <= u32::MAX as f64 {
                    self.code.i(v as u32 as i32);
                    return W::U32;
                }
                if want == Some(&W::F32) {
                    self.code.f32_const(v as f32);
                    return W::F32;
                }
                // (A whole number written out is one, unless a float is wanted in its place.)
                if want != Some(&W::Num) && v.fract() == 0.0 && v.abs() < 2147483648.0 {
                    self.code.l(v as i64);
                    return W::Int;
                }
                self.code.f(v);
                W::Num
            }
            Expr::Bool(b) => {
                self.code.i(*b as i32);
                W::Bool
            }
            Expr::Typed(inner, t) => match ty(t, &self.g.shapes) {
                Some(t) => {
                    let got = self.expr(inner, Some(&t));
                    self.fit(got, &t, "a value")
                }
                None => {
                    self.refuse(
                        &format!("a `{}`", written(t)),
                        "a wasm fn keeps numbers, bools, shapes of those and lists of those",
                    );
                    W::Void
                }
            },
            Expr::Id(n, p) => {
                self.pos = *p;
                match self.lookup(n) {
                    Some(v) => {
                        self.code.get(v.l);
                        v.t
                    }
                    None => {
                        self.refuse(
                            &format!("`{n}`, which is declared outside it,"),
                            "hand it in as a parameter: a wasm fn reads only what it is given",
                        );
                        self.code.f(0.0);
                        W::Num
                    }
                }
            }
            Expr::Unary(op, a) => match *op {
                "-" => match self.expr(a, None) {
                    // (Less nothing is -0 in JavaScript, which no whole number here is: done as JavaScript.)
                    W::Int => {
                        let s = self.scratch[0];
                        self.code.tee(s).op(0x50).trap_if().l(0).get(s).op(0x7d);
                        W::Int
                    }
                    W::I32 => {
                        let s = self.local(I32);
                        self.code.set(s).i(0).get(s).op(0x6b);
                        W::I32
                    }
                    W::F32 => {
                        self.code.op(0x8c);
                        W::F32
                    }
                    t => {
                        self.fit(t, &W::Num, "what `-` is put before");
                        self.code.op(0x9a);
                        W::Num
                    }
                },
                "~" => {
                    let t = self.expr(a, Some(&W::I32));
                    self.fit(t, &W::I32, "what `~` is put before");
                    self.code.i(-1).op(0x73);
                    W::I32
                }
                "+" => {
                    self.num(a);
                    W::Num
                }
                "!" => {
                    self.cond(a);
                    self.code.op(0x45);
                    W::Bool
                }
                _ => {
                    self.refuse(&format!("`{op}`"), "write it with arithmetic");
                    W::Void
                }
            },
            Expr::Bin(op, a, b) => {
                if *op == "&&" || *op == "||" {
                    self.cond(a);
                    if *op == "||" {
                        self.code.op(0x45);
                    }
                    self.code.op(0x04).op(I32);
                    self.open.push(0);
                    self.cond(b);
                    self.code.op(0x05).i((*op == "||") as i32);
                    self.open.pop();
                    self.code.op(0x0b);
                    return W::Bool;
                }
                let t = self.expr(a, None);
                let hint = match &t {
                    W::Num => Some(&W::Num),
                    W::I32 => Some(&W::I32),
                    W::U32 => Some(&W::U32),
                    W::F32 => Some(&W::F32),
                    _ => None,
                };
                let u = self.expr(b, hint);
                match (&t, &u) {
                    (W::Int | W::I32 | W::U32, W::Num) => self.wish(b),
                    (W::Num, W::Int | W::I32 | W::U32) => self.wish(a),
                    _ => {}
                }
                self.arith(op, t, u)
            }
            Expr::Cond(c, a, b) => {
                self.cond(c);
                let at = self.code.b.len();
                self.code.op(0x04).op(0x40);
                self.open.push(0);
                // (With nothing said of what is wanted, a number is a float: the two sides agree.)
                let t = self.expr(a, want.or(Some(&W::Num)));
                self.code.op(0x05);
                let u = self.expr(b, Some(&t));
                self.fit(u, &t, "the other side of a choice");
                self.open.pop();
                self.code.op(0x0b);
                self.code.b[at + 1] = t.val();
                t
            }
            Expr::Member(o, name, _) => {
                if name == "length" {
                    if let Expr::Id(id, _) = &**o {
                        if let Some(Var { ta_cache: Some((_, len_l)), .. }) = self.lookup(id) {
                            if want == Some(&W::I32) {
                                self.code.get(len_l);
                                return W::I32;
                            }
                            self.code.get(len_l).op(0xad);
                            return W::Int;
                        }
                    }
                }
                let t = self.expr(o, None);
                match (&t, name.as_str()) {
                    (W::List(_) | W::Typed(_), "length") => {
                        if want == Some(&W::I32) {
                            self.code.load_i(4);
                            W::I32
                        } else {
                            self.code.load_i(4).op(0xad);
                            W::Int
                        }
                    }
                    _ => match self.field(&t, name) {
                        Some((at, ft)) => {
                            self.code.load(&ft, at);
                            ft
                        }
                        None => {
                            self.refuse(
                                &format!("`.{name}` of this"),
                                "a wasm fn reads a shape's fields and a list's `.length`",
                            );
                            self.code.op(0x1a).f(0.0);
                            W::Num
                        }
                    },
                }
            }
            Expr::Index(o, i) => {
                if let Expr::Id(id, _) = &**o {
                    if let Some(Var { t: W::Typed(k), ta_cache: Some((data_l, len_l)), .. }) = self.lookup(id) {
                        self.index_cached(i, data_l, len_l, k.elem_shift());
                        let el = W::typed_elem(k);
                        self.code.load(&el, 0);
                        return el;
                    }
                }
                let t = self.expr(o, None);
                match t {
                    W::List(el) => {
                        self.index_shift(i, 3);
                        self.code.load(&el, 0);
                        *el
                    }
                    W::Typed(k) => {
                        self.index_shift(i, k.elem_shift());
                        let el = W::typed_elem(k);
                        self.code.load(&el, 0);
                        el
                    }
                    _ => {
                        self.refuse("an index into what is not a list", "index a list");
                        self.code.op(0x1a).f(0.0);
                        W::Num
                    }
                }
            }
            Expr::Array(xs) => {
                // (A list of numbers is of floats unless it is said to be of `int`.)
                let el = match want {
                    Some(W::List(el)) => Some((**el).clone()),
                    _ => None,
                };
                let l = self.local(I32);
                self.code.i(xs.len().max(4) as i32).call(LIST_NEW).set(l);
                let mut of = el;
                for (n, x) in xs.iter().enumerate() {
                    self.code.get(l).load_i(0);
                    let t = self.expr(x, of.as_ref().or(Some(&W::Num)));
                    let t = match &of {
                        Some(o) => self.fit(t, &o.clone(), "an element"),
                        None => t,
                    };
                    self.code.store(&t, n as u32 * 8);
                    of = Some(t);
                }
                self.code.get(l).i(xs.len() as i32).store_i(4);
                self.code.get(l);
                match of {
                    Some(t) => W::List(Box::new(t)),
                    None => {
                        self.refuse("an empty list of no known type", "say its type: `let xs: number[] = []`");
                        W::List(Box::new(W::Num))
                    }
                }
            }
            Expr::Object(fs) => {
                let Some(W::Shape(s)) = want.cloned() else {
                    self.refuse(
                        "a record of no named shape",
                        "say its shape: `let p: Point = {x: 1, y: 2}` (and declare `shape Point`)",
                    );
                    self.code.i(0);
                    return W::Void;
                };
                let decl = self.g.shapes.get(&s).cloned().unwrap_or_default();
                let l = self.local(I32);
                self.code.i(decl.len().max(1) as i32 * 8).call(ALLOC).set(l);
                // (In the order written, as JavaScript works them out.)
                for (name, x) in fs {
                    let Some(i) = decl.iter().position(|f| f.0 == *name) else {
                        self.refuse(
                            &format!("`{name}`, which `{s}` has no field called,"),
                            "write only the shape's fields",
                        );
                        continue;
                    };
                    self.code.get(l);
                    let t = self.expr(x, Some(&decl[i].1));
                    self.fit(t, &decl[i].1, &format!("`{name}`"));
                    self.code.store(&decl[i].1, i as u32 * 8);
                }
                if let Some(missing) = decl.iter().find(|f| !fs.iter().any(|x| x.0 == f.0)) {
                    self.refuse(&format!("a `{s}` without its `{}`", missing.0), "give every field");
                }
                self.code.get(l);
                W::Shape(s)
            }
            Expr::Call(callee, args) => self.call(callee, args),
            _ => {
                self.refuse(
                    "this (text, `json`, a fn handed in, `else`, `?`)",
                    "keep to numbers, bools, shapes and lists in a wasm fn; do the rest in the fn that calls it",
                );
                self.code.f(0.0);
                W::Num
            }
        }
    }

    /// `a op b`, both on the stack, of types `t` and `u`.
    fn arith(&mut self, op: &str, t: W, u: W) -> W {
        let [sa, sb, sr, sf] = self.scratch;
        // Bitwise ops: 32-bit as in JavaScript (`& | ^ << >> >>>`).
        if matches!(op, "&" | "|" | "^" | "<<" | ">>" | ">>>") {
            let lb = self.local(I32);
            let la = self.local(I32);
            self.fit(u, &W::I32, "a bitwise operand");
            self.code.set(lb);
            self.fit(t, &W::I32, "a bitwise operand");
            self.code.set(la);
            self.code.get(la).get(lb);
            match op {
                "&" => {
                    self.code.op(0x71);
                    return W::I32;
                }
                "|" => {
                    self.code.op(0x72);
                    return W::I32;
                }
                "^" => {
                    self.code.op(0x73);
                    return W::I32;
                }
                "<<" => {
                    self.code.op(0x74);
                    return W::I32;
                }
                ">>" => {
                    self.code.op(0x75);
                    return W::I32;
                }
                ">>>" => {
                    self.code.op(0x76);
                    return W::U32;
                }
                _ => unreachable!(),
            }
        }
        // Native 32-bit signed integers (`i32`): direct machine instructions, no 2^53 overflow traps.
        if t == W::I32 && u == W::I32 && op != "/" {
            let compare = match op {
                "==" => Some(0x46),
                "!=" => Some(0x47),
                "<" => Some(0x48),
                ">" => Some(0x4a),
                "<=" => Some(0x4c),
                ">=" => Some(0x4e),
                _ => None,
            };
            if let Some(c) = compare {
                self.code.op(c);
                return W::Bool;
            }
            match op {
                "+" => {
                    self.code.op(0x6a);
                }
                "-" => {
                    self.code.op(0x6b);
                }
                "*" => {
                    self.code.op(0x6c);
                }
                "%" => {
                    let (la, lb) = (self.local(I32), self.local(I32));
                    self.code.set(lb).set(la).get(lb).op(0x45).trap_if().get(la).get(lb).op(0x6f);
                }
                _ => {
                    self.refuse(&format!("`{op}` here"), "write it with `+ - * / %`, bitwise ops and comparisons");
                }
            }
            return W::I32;
        }
        // Native 32-bit unsigned integers (`u32`).
        if t == W::U32 && u == W::U32 && op != "/" {
            let compare = match op {
                "==" => Some(0x46),
                "!=" => Some(0x47),
                "<" => Some(0x49),
                ">" => Some(0x4b),
                "<=" => Some(0x4d),
                ">=" => Some(0x4f),
                _ => None,
            };
            if let Some(c) = compare {
                self.code.op(c);
                return W::Bool;
            }
            match op {
                "+" => {
                    self.code.op(0x6a);
                }
                "-" => {
                    self.code.op(0x6b);
                }
                "*" => {
                    self.code.op(0x6c);
                }
                "%" => {
                    let (la, lb) = (self.local(I32), self.local(I32));
                    self.code.set(lb).set(la).get(lb).op(0x45).trap_if().get(la).get(lb).op(0x70);
                }
                _ => {
                    self.refuse(&format!("`{op}` here"), "write it with `+ - * / %`, bitwise ops and comparisons");
                }
            }
            return W::U32;
        }
        // Mixed integer ops (e.g. `i32` with `int` literal): widen both to `i64` (W::Int).
        if matches!(&t, W::Int | W::I32 | W::U32)
            && matches!(&u, W::Int | W::I32 | W::U32)
            && op != "/"
            && (t != W::Int || u != W::Int)
        {
            if u != W::Int {
                self.fit(u, &W::Int, "an integer");
            }
            self.code.set(sb);
            if t != W::Int {
                self.fit(t, &W::Int, "an integer");
            }
            self.code.get(sb);
            return self.arith(op, W::Int, W::Int);
        }
        // Two whole numbers: the machine's own, checked to stay what JavaScript would have.
        if t == W::Int && u == W::Int && op != "/" {
            let compare = match op {
                "==" => Some(0x51),
                "!=" => Some(0x52),
                "<" => Some(0x53),
                ">" => Some(0x55),
                "<=" => Some(0x57),
                ">=" => Some(0x59),
                _ => None,
            };
            if let Some(c) = compare {
                self.code.op(c);
                return W::Bool;
            }
            match op {
                "+" => {
                    self.code.op(0x7c);
                    self.within();
                }
                "-" => {
                    self.code.op(0x7d);
                    self.within();
                }
                "*" => {
                    // Both from 0 to 2^26 (the usual case: counters and sizes): their product is
                    // exact, and is not -0. Else each within 2^26 either way, and nothing times
                    // less than nothing, which is -0 in JavaScript, is done there.
                    self.code.set(sb).set(sa);
                    self.code.get(sa).get(sb).op(0x84).l(1 << 26).op(0x54).op(0x04).op(I64);
                    self.code.get(sa).get(sb).op(0x7e).op(0x05);
                    for s in [sa, sb] {
                        self.code.get(s).l(1 << 26).op(0x7c).l(1 << 27).op(0x56).trap_if();
                    }
                    self.code.get(sa).get(sb).op(0x7e).tee(sr).op(0x50);
                    self.code.get(sa).get(sb).op(0x84).l(0).op(0x53).op(0x71).trap_if().get(sr);
                    self.code.op(0x0b);
                }
                "%" => {
                    // (By nothing it is NaN, and of less than nothing it may be -0: done as JavaScript.)
                    self.code.set(sb).set(sa).get(sb).op(0x50).trap_if();
                    self.code
                        .get(sa)
                        .get(sb)
                        .op(0x81)
                        .tee(sr)
                        .op(0x50)
                        .get(sa)
                        .l(0)
                        .op(0x53)
                        .op(0x71)
                        .trap_if()
                        .get(sr);
                }
                _ => {
                    self.refuse(&format!("`{op}` here"), "write it with `+ - * / %` and comparisons");
                }
            }
            return W::Int;
        }
        // Else as floats: any integer or f32 among them is promoted to f64.
        if matches!(&t, W::Bool) && matches!(&u, W::Bool) && (op == "==" || op == "!=") {
            self.code.op(if op == "==" { 0x46 } else { 0x47 });
            return W::Bool;
        }
        if matches!(&t, W::Num | W::F32 | W::Int | W::I32 | W::U32)
            && matches!(&u, W::Num | W::F32 | W::Int | W::I32 | W::U32)
        {
            if u != W::Num {
                self.fit(u, &W::Num, "a number");
            }
            if t != W::Num {
                self.code.set(sf);
                self.fit(t, &W::Num, "a number");
                self.code.get(sf);
            }
        } else {
            self.refuse(&format!("`{op}` between these two types"), "make both sides numbers (or both bools)");
            return W::Num;
        }
        let code = match op {
            "+" => 0xa0,
            "-" => 0xa1,
            "*" => 0xa2,
            "/" => 0xa3,
            "%" => {
                self.code.call(REM);
                return W::Num;
            }
            "==" => 0x61,
            "!=" => 0x62,
            "<" => 0x63,
            ">" => 0x64,
            "<=" => 0x65,
            ">=" => 0x66,
            _ => {
                self.refuse(&format!("`{op}` here"), "write it with `+ - * / %` and comparisons of numbers");
                return W::Num;
            }
        };
        self.code.op(code);
        if (0x61..=0x66).contains(&code) {
            W::Bool
        } else {
            W::Num
        }
    }

    fn call(&mut self, callee: &Expr, args: &[Expr]) -> W {
        match callee {
            Expr::Id(name, p) => {
                self.pos = *p;
                // Scalar integer/float casts: `int(x)`, `i32(x)`, `u32(x)`, `f64(x)`, `f32(x)`.
                if args.len() == 1 && self.lookup(name).is_none() {
                    match name.as_str() {
                        "int" => {
                            let t = self.expr(&args[0], Some(&W::Int));
                            if t == W::Num {
                                self.code.op(0x9d).call(TO_INT);
                                return W::Int;
                            }
                            return self.fit(t, &W::Int, "what `int` takes");
                        }
                        "i32" => {
                            let t = self.expr(&args[0], Some(&W::I32));
                            return self.fit(t, &W::I32, "what `i32` takes");
                        }
                        "u32" => {
                            let t = self.expr(&args[0], Some(&W::U32));
                            return self.fit(t, &W::U32, "what `u32` takes");
                        }
                        "f64" => {
                            let t = self.expr(&args[0], Some(&W::Num));
                            return self.fit(t, &W::Num, "what `f64` takes");
                        }
                        "f32" => {
                            let t = self.expr(&args[0], Some(&W::F32));
                            return self.fit(t, &W::F32, "what `f32` takes");
                        }
                        _ => {}
                    }
                }
                let Some(sig) = self.g.sigs.get(name) else {
                    self.refuse(
                        &format!("a call of `{name}`, which is not a plain fn of the program,"),
                        "call only fns that can go too",
                    );
                    self.code.f(0.0);
                    return W::Num;
                };
                let (params, muts, ret, index) = (sig.params.clone(), sig.muts.clone(), sig.ret.clone(), sig.index);
                if params.len() != args.len() {
                    self.refuse(&format!("a call of `{name}` that leaves an argument out"), "give every argument");
                }
                for (i, (a, t)) in args.iter().zip(&params).enumerate() {
                    if muts.get(i).copied().unwrap_or(false) && self.handed(a) {
                        self.refuse(
                            "passing what was handed in to a `mut` parameter",
                            "mark this fn's parameter `mut` too, or pass a local copy",
                        );
                    }
                    let got = self.expr(a, Some(t));
                    self.fit(got, t, &format!("an argument of `{name}`"));
                }
                self.code.call(index);
                ret
            }
            Expr::Member(o, m, _)
                if matches!(&**o, Expr::Id(n, _) if TypedKind::from_name(n).is_some() && self.lookup(n).is_none())
                    && m == "new"
                    && args.len() == 1 =>
            {
                let Expr::Id(n, _) = &**o else { unreachable!() };
                let kind = TypedKind::from_name(n).unwrap();
                let t = self.expr(&args[0], Some(&W::I32));
                self.fit(t, &W::I32, "the length");
                self.code.i(kind.elem_shift()).call(TYPED_NEW);
                W::Typed(kind)
            }
            Expr::Member(o, m, _) if matches!(&**o, Expr::Id(n, _) if n == "Math" && self.lookup(n).is_none()) => {
                let native = match (m.as_str(), args.len()) {
                    ("sqrt", 1) => Some(0x9f),
                    ("abs", 1) => Some(0x99),
                    ("floor", 1) => Some(0x9c),
                    ("ceil", 1) => Some(0x9b),
                    ("trunc", 1) => Some(0x9d),
                    _ => None,
                };
                for a in args {
                    self.num(a);
                }
                if let Some(op) = native {
                    self.code.op(op);
                } else if let ("min" | "max", 2) = (m.as_str(), args.len()) {
                    // (As JavaScript's: NaN if either is, and -0 below 0.)
                    self.code.op(if m == "min" { 0xa4 } else { 0xa5 });
                } else if let Some(i) = IMPORTS.iter().position(|f| f.0 == m && f.1 == args.len()) {
                    self.code.call(i as u32);
                } else {
                    self.refuse(&format!("`Math.{m}` with {} argument(s)", args.len()), "use sqrt, abs, floor, ceil, trunc, round, min or max of two, pow, sin, cos, tan, atan2, hypot of two, exp, log");
                    self.code.f(0.0);
                }
                // (What is made whole is a whole number from here on.)
                if matches!(m.as_str(), "floor" | "ceil" | "trunc" | "round") && args.len() == 1 {
                    self.code.call(TO_INT);
                    return W::Int;
                }
                W::Num
            }
            _ => {
                self.refuse(
                    "this call (a method, or a fn held in a name)",
                    "a wasm fn calls plain fns by their names, `Math.*`, and `push` as a line of its own",
                );
                self.code.f(0.0);
                W::Num
            }
        }
    }

    /// The address a write goes to, on the stack; its type.
    fn place(&mut self, target: &Expr) -> Option<W> {
        match target {
            Expr::Member(o, name, _) => {
                if self.handed(o) {
                    self.refuse(
                        "a write to what it was handed",
                        "what a wasm fn is handed is a copy: build what changes here, and return it",
                    );
                }
                let t = self.expr(o, None);
                let (at, ft) = self.field(&t, name)?;
                self.code.i(at as i32).op(0x6a);
                Some(ft)
            }
            Expr::Index(o, i) => {
                if self.handed(o) {
                    self.refuse(
                        "a write to what it was handed",
                        "mark the parameter `mut` to update it in place, or build a copy and return it",
                    );
                }
                if let Expr::Id(id, _) = &**o {
                    if let Some(Var { t: W::Typed(k), ta_cache: Some((data_l, len_l)), .. }) = self.lookup(id) {
                        self.index_cached(i, data_l, len_l, k.elem_shift());
                        return Some(W::typed_elem(k));
                    }
                }
                match self.expr(o, None) {
                    W::List(el) => {
                        self.index_shift(i, 3);
                        Some(*el)
                    }
                    W::Typed(k) => {
                        self.index_shift(i, k.elem_shift());
                        Some(W::typed_elem(k))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn block(&mut self, ss: &[Stmt]) {
        self.scopes.push(HashMap::new());
        for s in ss {
            self.stmt(s);
        }
        self.scopes.pop();
    }

    /// How many blocks out the nearest of `kind` is.
    fn out(&self, kind: u8) -> Option<u32> {
        self.open.iter().rev().position(|k| *k == kind).map(|n| n as u32)
    }

    /// `=`, or the arithmetic of `+=` and its kin.
    fn op_of(&mut self, op: &str) -> Option<Option<&'static str>> {
        Some(match op {
            "=" => None,
            "+=" => Some("+"),
            "-=" => Some("-"),
            "*=" => Some("*"),
            "/=" => Some("/"),
            _ => {
                self.refuse(&format!("`{op}`"), "write `=`, `+=`, `-=`, `*=` or `/=`");
                return None;
            }
        })
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Let(name, e, p) => {
                self.pos = *p;
                let handed = self.handed(e);
                let pinned = matches!(e, Expr::Typed(_, _));
                let mut t = self.expr(e, None);
                if t == W::Void {
                    return;
                }
                // (One that is later given a number that is not whole is a float from the start,
                // unless explicitly typed as `int` / `i32` / `u32`.)
                if t == W::Int && !pinned && self.g.demoted.contains(p) {
                    t = self.fit(t, &W::Num, "a value");
                }
                let l = self.bind(name, t.clone(), handed && t.held(), Some(*p), pinned);
                self.code.set(l);
            }
            Stmt::Assign(target, op, val, p) => {
                self.pos = *p;
                let Some(arith) = self.op_of(op) else { return };
                if let Expr::Id(name, _) = target {
                    let Some(v) = self.lookup(name) else {
                        self.refuse(
                            &format!("a write to `{name}`, which is declared outside it,"),
                            "return the new value, and let the caller keep it",
                        );
                        return;
                    };
                    if arith.is_some() {
                        self.code.get(v.l);
                    }
                    let mut got = self.expr(val, Some(&v.t));
                    if let Some(a) = arith {
                        if v.t == W::Int && got == W::Num {
                            self.wish(val);
                        }
                        got = self.arith(a, v.t.clone(), got);
                    }
                    // A whole number given one that is not: it was never one. Compiled again.
                    if v.t == W::Int && got == W::Num && !v.pinned {
                        if let Some(d) = v.decl {
                            self.g.demoted.insert(d);
                            self.g.again = true;
                        }
                    }
                    self.fit(got, &v.t, &format!("what `{name}` is given"));
                    self.code.set(v.l);
                    if let Some((data_l, len_l)) = v.ta_cache {
                        self.code.get(v.l).load_i(0).set(data_l).get(v.l).load_i(4).set(len_l);
                    }
                    return;
                }
                let Some(t) = self.place(target) else {
                    self.refuse("a write to this", "write to a name, a shape's field or a list's element");
                    return;
                };
                let at = self.local(I32);
                self.code.set(at).get(at);
                if arith.is_some() {
                    self.code.get(at).load(&t, 0);
                }
                let mut got = self.expr(val, Some(&t));
                if let Some(a) = arith {
                    got = self.arith(a, t.clone(), got);
                }
                self.fit(got, &t, "what is written there");
                self.code.store(&t, 0);
            }
            Stmt::Expr(e, p) => {
                self.pos = *p;
                // `xs.push(v)`, as a line of its own.
                if let Expr::Call(callee, args) = e {
                    if let (Expr::Member(o, m, _), [v]) = (&**callee, args.as_slice()) {
                        if m == "fill" {
                            if self.handed(o) {
                                self.refuse(
                                    "a `fill` on what it was handed",
                                    "mark the parameter `mut` to update it in place, or build a copy and return it",
                                );
                            }
                            let W::Typed(k) = self.expr(o, None) else {
                                self.refuse("a `fill` on what is not a typed array", "fill a typed array");
                                return;
                            };
                            let el = W::typed_elem(k);
                            let (l, val_l, i_l, n_l) =
                                (self.local(I32), self.local(el.val()), self.local(I32), self.local(I32));
                            self.code.set(l);
                            let got = self.expr(v, Some(&el));
                            self.fit(got, &el, "what `fill` writes");
                            self.code.set(val_l).i(0).set(i_l).get(l).load_i(4).set(n_l);
                            self.code.op(0x02).op(0x40).op(0x03).op(0x40);
                            self.code.get(i_l).get(n_l).op(0x4f).idx(0x0d, 1);
                            self.code
                                .get(l)
                                .load_i(0)
                                .get(i_l)
                                .i(k.elem_shift())
                                .op(0x74)
                                .op(0x6a)
                                .get(val_l)
                                .store(&el, 0);
                            self.code.get(i_l).i(1).op(0x6a).set(i_l).idx(0x0c, 0).op(0x0b).op(0x0b);
                            return;
                        }
                        if m == "push" {
                            if self.handed(o) {
                                self.refuse(
                                    "a `push` onto what it was handed",
                                    "what a wasm fn is handed is a copy: push onto a list made here, and return it",
                                );
                            }
                            let W::List(el) = self.expr(o, None) else {
                                self.refuse("a `push` onto what is not a list", "push onto a list");
                                return;
                            };
                            let (l, v_at) = (self.local(I32), self.local(el.val()));
                            self.code.set(l);
                            let got = self.expr(v, Some(&el));
                            self.fit(got, &el, "what is pushed");
                            self.code.set(v_at).get(l).call(LIST_ROOM);
                            self.code.get(l).load_i(0).get(l).load_i(4).i(3).op(0x74).op(0x6a).get(v_at).store(&el, 0);
                            self.code.get(l).get(l).load_i(4).i(1).op(0x6a).store_i(4);
                            return;
                        }
                    }
                }
                if self.expr(e, None) != W::Void {
                    self.code.op(0x1a);
                }
            }
            Stmt::If(c, then, other) => {
                self.cond(c);
                self.code.op(0x04).op(0x40);
                self.open.push(0);
                self.block(then);
                if let Some(o) = other {
                    self.code.op(0x05);
                    self.block(o);
                }
                self.open.pop();
                self.code.op(0x0b);
            }
            Stmt::While(c, body) => {
                self.code.op(0x02).op(0x40).op(0x03).op(0x40);
                self.open.extend([2, 1]);
                self.cond(c);
                self.code.op(0x45).idx(0x0d, 1);
                self.code.op(0x02).op(0x40);
                self.open.push(3);
                self.block(body);
                self.open.pop();
                self.code.op(0x0b).idx(0x0c, 0).op(0x0b).op(0x0b);
                self.open.truncate(self.open.len() - 2);
            }
            Stmt::For(var, iter, body, _) => {
                let handed = self.handed(iter);
                let (el, shift) = match self.expr(iter, None) {
                    W::List(el) => (*el, 3),
                    W::Typed(k) => (W::typed_elem(k), k.elem_shift()),
                    _ => {
                        self.refuse("a `for` over what is not a list", "go through a list");
                        return;
                    }
                };
                let (l, i) = (self.local(I32), self.local(I32));
                self.code.set(l).i(0).set(i);
                self.code.op(0x02).op(0x40).op(0x03).op(0x40);
                self.open.extend([2, 1]);
                // (Its length is read each time round, as JavaScript reads it.)
                self.code.get(i).get(l).load_i(4).op(0x4f).idx(0x0d, 1);
                self.scopes.push(HashMap::new());
                let v = self.bind(var, el.clone(), handed && el.held(), None, false);
                self.code.get(l).load_i(0).get(i).i(shift).op(0x74).op(0x6a).load(&el, 0).set(v);
                self.code.op(0x02).op(0x40);
                self.open.push(3);
                self.block(body);
                self.open.pop();
                self.scopes.pop();
                self.code.op(0x0b).get(i).i(1).op(0x6a).set(i).idx(0x0c, 0).op(0x0b).op(0x0b);
                self.open.truncate(self.open.len() - 2);
            }
            Stmt::Return(e) => {
                match (e, self.ret.clone()) {
                    (Some(e), want) => {
                        let got = self.expr(e, Some(&want));
                        self.fit(got, &want, "what is returned");
                    }
                    (None, W::Void) => {}
                    (None, _) => self.refuse("a `return` with no value", "return a value of the declared type"),
                }
                self.code.op(0x0f);
            }
            Stmt::Break => match self.out(2) {
                Some(n) => {
                    self.code.idx(0x0c, n);
                }
                None => self.refuse("a `break` outside a loop", "drop it"),
            },
            Stmt::Continue => match self.out(3) {
                Some(n) => {
                    self.code.idx(0x0c, n);
                }
                None => self.refuse("a `continue` outside a loop", "drop it"),
            },
            Stmt::Atomic(_, p) => {
                self.pos = *p;
                self.refuse("`atomic`", "do the data's work in the fn that calls it");
            }
        }
    }
}

/// A fn as the module holds it: parameters, results, locals, instructions.
type Made = (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>);

/// The module's own helpers, written out by hand.
fn helpers() -> Vec<Made> {
    let mut out = Vec::new();
    // alloc(n) -> p: the next `n` bytes (8-byte aligned); memory grows when they are past its end.
    let mut c = Code::default();
    c.get(0).i(7).op(0x6a).i(-8).op(0x71).set(0);
    c.idx(0x23, 0).set(1).idx(0x23, 0).get(0).op(0x6a).idx(0x24, 0);
    c.idx(0x23, 0).op(0x3f).op(0x00).i(16).op(0x74).op(0x4b).op(0x04).op(0x40);
    // (By as many pages as are short, and no fewer than it already has: its size doubles.)
    c.idx(0x23, 0).op(0x3f).op(0x00).i(16).op(0x74).op(0x6b).i(16).op(0x76).i(1).op(0x6a).set(2);
    c.get(2).op(0x3f).op(0x00).get(2).op(0x3f).op(0x00).op(0x4b).op(0x1b);
    c.op(0x40).op(0x00).i(-1).op(0x46).trap_if();
    c.op(0x0b).get(1);
    out.push((vec![I32], vec![I32], vec![I32, I32], c.b));
    // list_new(room) -> list
    let mut c = Code::default();
    c.i(16).call(ALLOC).set(1);
    c.get(1).get(0).i(3).op(0x74).call(ALLOC).store_i(0);
    c.get(1).i(0).store_i(4).get(1).get(0).store_i(8).get(1);
    out.push((vec![I32], vec![I32], vec![I32], c.b));
    // list_room(list): room for one more; twice the room when it is full.
    let mut c = Code::default();
    c.get(0).load_i(4).get(0).load_i(8).op(0x46).op(0x04).op(0x40);
    c.get(0).load_i(8).i(1).op(0x74).tee(1).op(0x45).op(0x04).op(0x40).i(4).set(1).op(0x0b);
    c.get(1).i(3).op(0x74).call(ALLOC).set(2);
    c.get(2).get(0).load_i(0).get(0).load_i(4).i(3).op(0x74).idx(0xfc, 10).op(0).op(0);
    c.get(0).get(2).store_i(0).get(0).get(1).store_i(8);
    c.op(0x0b);
    out.push((vec![I32], vec![], vec![I32, I32], c.b));
    // rem(a, b): JavaScript's `%`. Whole numbers below 2^53 by the machine's own; the rest by the host.
    let mut c = Code::default();
    let whole = |c: &mut Code, l: u32| {
        c.get(l).get(l).op(0x9d).op(0x61).get(l).op(0x99).f(EXACT as f64).op(0x63).op(0x71);
    };
    whole(&mut c, 0);
    whole(&mut c, 1);
    c.op(0x71).get(1).f(0.0).op(0x62).op(0x71);
    c.op(0x04).op(F64);
    c.get(0).op(0xb0).get(1).op(0xb0).op(0x81).op(0xb9).get(0).op(0xa6);
    c.op(0x05).get(0).get(1).call(0).op(0x0b);
    out.push((vec![F64, F64], vec![F64], vec![], c.b));
    // mark() -> p, reset(p): where memory is handed out from, for the edge to put back.
    let mut c = Code::default();
    c.idx(0x23, 0);
    out.push((vec![], vec![I32], vec![], c.b));
    let mut c = Code::default();
    c.get(0).idx(0x24, 0);
    out.push((vec![I32], vec![], vec![], c.b));
    // to_int(x) -> a whole number: x, if it is one that JavaScript holds exactly (and not -0);
    // else the call stops here, and is done as JavaScript.
    let mut c = Code::default();
    c.get(0).get(0).op(0x9d).op(0x62).get(0).op(0x99).f(EXACT as f64).op(0x66).op(0x72);
    c.get(0).f(0.0).op(0x61).get(0).op(0xbd).l(0).op(0x52).op(0x71).op(0x72).trap_if();
    c.get(0).op(0xb0);
    out.push((vec![F64], vec![I64], vec![], c.b));
    // palloc(n) -> p: persistent 8-byte aligned zeroed allocation (kept across call resets).
    let mut c = Code::default();
    c.get(0).i(7).op(0x6a).i(-8).op(0x71).set(0);
    c.idx(0x23, 1).set(1).idx(0x23, 1).get(0).op(0x6a).idx(0x24, 1);
    c.idx(0x23, 0).idx(0x23, 1).op(0x49).op(0x04).op(0x40).idx(0x23, 1).idx(0x24, 0).op(0x0b);
    c.idx(0x23, 1).op(0x3f).op(0x00).i(16).op(0x74).op(0x4b).op(0x04).op(0x40);
    c.idx(0x23, 1).op(0x3f).op(0x00).i(16).op(0x74).op(0x6b).i(16).op(0x76).i(1).op(0x6a).set(2);
    // Grow with generous virtual headroom (2048 pages = 128MB, falling back to 512 then exact)
    // so subsequent `shared` allocations never detach earlier views; untouched pages use 0 physical RAM.
    c.get(2).i(2048).get(2).i(2048).op(0x4b).op(0x1b);
    c.op(0x40).op(0x00).i(-1).op(0x46).op(0x04).op(0x40);
    c.get(2).i(512).get(2).i(512).op(0x4b).op(0x1b);
    c.op(0x40).op(0x00).i(-1).op(0x46).op(0x04).op(0x40);
    c.get(2).op(0x40).op(0x00).i(-1).op(0x46).trap_if();
    c.op(0x0b).op(0x0b);
    c.op(0x0b);
    c.get(1).i(0).get(0).idx(0xfc, 11).op(0).get(1);
    out.push((vec![I32], vec![I32], vec![I32, I32], c.b));
    // typed_new(len, shift) -> ptr: allocate header + zeroed packed data.
    let mut c = Code::default();
    c.get(0).i(0).op(0x48).trap_if();
    c.i(16).call(ALLOC).set(2);
    c.get(0).get(1).op(0x74).set(4);
    c.get(4).i(8).get(4).i(0).op(0x4b).op(0x1b).call(ALLOC).set(3);
    c.get(3).i(0).get(4).idx(0xfc, 11).op(0);
    c.get(2).get(3).store_i(0).get(2).get(0).store_i(4).get(2).get(0).store_i(8).get(2);
    out.push((vec![I32, I32], vec![I32], vec![I32, I32, I32], c.b));
    out
}

fn section(out: &mut Vec<u8>, id: u8, body: Vec<u8>) {
    out.push(id);
    leb(out, body.len() as u64);
    out.extend(body);
}

fn name(out: &mut Vec<u8>, s: &str) {
    leb(out, s.len() as u64);
    out.extend(s.as_bytes());
}

/// A type as the edge reads it: "n" a number, "f" f32, "b", "i" i64 in a slot, "i32", "u32",
/// "f64"/"i32a"/"f32a"/"u32a" typed arrays, ["l", T], ["s", [[field, T], …]].
fn described(t: &W, shapes: &HashMap<String, Vec<(String, W)>>, top: bool) -> String {
    match t {
        W::Num => "\"n\"".into(),
        W::F32 => "\"f\"".into(),
        W::Int if top => "\"n\"".into(),
        W::Int => "\"i\"".into(),
        W::I32 => "\"i32\"".into(),
        W::U32 => "\"u32\"".into(),
        W::Bool => "\"b\"".into(),
        W::Void => "\"v\"".into(),
        W::Typed(TypedKind::F64) => "\"f64\"".into(),
        W::Typed(TypedKind::I32) => "\"i32a\"".into(),
        W::Typed(TypedKind::F32) => "\"f32a\"".into(),
        W::Typed(TypedKind::U32) => "\"u32a\"".into(),
        W::List(el) => format!("[\"l\",{}]", described(el, shapes, false)),
        W::Shape(s) => {
            let fs: Vec<String> = shapes[s]
                .iter()
                .map(|(k, t)| format!("[{},{}]", crate::diag::json_str(k), described(t, shapes, false)))
                .collect();
            format!("[\"s\",[{}]]", fs.join(","))
        }
    }
}

pub struct Module {
    pub bytes: Vec<u8>,
    /// The fns that say `wasm`, in the order of their numbers; and every fn in the module.
    pub roots: Vec<String>,
    #[allow(dead_code)]
    pub fns: Vec<String>,
    /// For each root, its parameters' types and what it gives, as the edge reads them.
    types: Vec<String>,
    /// Direct zero-overhead call metadata for scalar / `shared` typed-array roots.
    pub fast: HashMap<String, FastSig>,
}

/// The fns of `body` that say `wasm`, and all they reach, as one module; none if no fn says it.
pub fn compile(body: &Body, errs: &mut Vec<Diag>) -> Option<Module> {
    if body.wasm.is_empty() {
        return None;
    }
    let mut shapes: HashMap<String, Vec<(String, W)>> = HashMap::new();
    // (A shape may hold a shape declared after it: until nothing new can be laid out.)
    loop {
        let before = shapes.len();
        for it in &body.items {
            if let Item::Shape { name, fields, .. } = it {
                let mut known = shapes.clone();
                known.entry(name.clone()).or_default();
                let fs: Option<Vec<(String, W)>> =
                    fields.iter().map(|(k, t)| Some((k.clone(), ty(t, &known)?))).collect();
                if let (Some(fs), false) = (fs, shapes.contains_key(name)) {
                    shapes.insert(name.clone(), fs);
                }
            }
        }
        if shapes.len() == before {
            break;
        }
    }
    type Plain<'a> = (&'a [String], &'a [Option<Ty>], &'a [bool], &'a Option<Ty>, &'a [Stmt], Pos);
    let mut plain: HashMap<&str, Plain> = HashMap::new();
    for it in &body.items {
        if let Item::Func { name, params, types, muts, ret, body, pure: true, thread: 0..=2, pos, .. } = it {
            plain.insert(name, (params, types, muts, ret, body, *pos));
        }
    }
    // The group: each root, then what it calls, in the order met.
    let mut order: Vec<String> = Vec::new();
    let mut todo: Vec<String> = body.wasm.iter().rev().cloned().collect();
    while let Some(n) = todo.pop() {
        if order.contains(&n) {
            continue;
        }
        let Some(f) = plain.get(n.as_str()) else { continue };
        order.push(n.clone());
        let mut called = Vec::new();
        crate::ast::walk_stmts(f.4, &mut |e| {
            if let Expr::Call(c, _) = e {
                if let Expr::Id(name, _) = &**c {
                    if plain.contains_key(name.as_str()) {
                        called.push(name.clone());
                    }
                }
            }
        });
        todo.extend(called.into_iter().rev());
    }
    let roots: Vec<String> = body.wasm.iter().filter(|n| order.contains(n)).cloned().collect();
    let mut g = Group {
        shapes,
        sigs: HashMap::new(),
        errs: Vec::new(),
        demoted: HashSet::new(),
        whole: HashSet::new(),
        again: false,
    };
    // Compiled until nothing more is learned: which `let`s are whole numbers after all, and
    // which `number` parameters are used as whole numbers are. (Both only ever grow.)
    let mut bodies: Vec<Made>;
    loop {
        g.errs.clear();
        g.again = false;
        g.sigs.clear();
        for (i, n) in order.iter().enumerate() {
            let (params, types, muts, ret, _, pos) = plain[n.as_str()];
            let mut said: Vec<W> = Vec::new();
            for (k, (p, t)) in params.iter().zip(types).enumerate() {
                match t.as_ref().and_then(|t| ty(t, &g.shapes)) {
                    Some(W::Num) if g.whole.contains(&(n.clone(), k)) => said.push(W::Int),
                    Some(t) => said.push(t),
                    None => {
                        let what = t.as_ref().map(written).unwrap_or("no type".into());
                        let msg = format!("`{n}` is compiled to WebAssembly (it says `wasm`, or a `wasm fn` calls it), and its parameter `{p}` ({what}) cannot go there");
                        g.errs.push(
                            Diag::new(pos, "H220", &msg)
                                .fix("a wasm fn takes numbers, ints, bools, typed arrays (f64[], i32[], f32[], u32[]), shapes of those and lists of those"),
                        );
                        said.push(W::Num);
                    }
                }
            }
            let gives = ret.as_ref().and_then(|t| ty(t, &g.shapes));
            if gives.is_none() {
                let msg = format!("`{n}` is compiled to WebAssembly (it says `wasm`, or a `wasm fn` calls it), and must say what it gives");
                g.errs.push(
                    Diag::new(pos, "H221", &msg)
                        .fix("after its parameters: `: number`, `: int`, `: i32`, `: bool`, `: f64[]`, a shape, or a list of those"),
                );
            }
            g.sigs.insert(
                n.clone(),
                Sig { params: said, muts: muts.to_vec(), ret: gives.unwrap_or(W::Num), index: FIRST + i as u32 },
            );
        }
        bodies = helpers();
        for n in &order {
            let (params, types, muts, _, stmts, pos) = plain[n.as_str()];
            let sig = &g.sigs[n];
            let (ptypes, ret) = (sig.params.clone(), sig.ret.clone());
            let mut scope = HashMap::new();
            for (i, (p, t)) in params.iter().zip(&ptypes).enumerate() {
                let number = matches!(types[i], Some(Ty::Name(ref n, _)) if n == "number");
                let is_mut = muts.get(i).copied().unwrap_or(false);
                scope.insert(
                    p.clone(),
                    Var {
                        l: i as u32,
                        t: t.clone(),
                        handed: t.held() && !is_mut,
                        decl: None,
                        pinned: !number,
                        param: number.then_some(i),
                        ta_cache: None,
                    },
                );
            }
            let count = params.len() as u32;
            let mut f = Fn {
                g: &mut g,
                code: Code::default(),
                locals: vec![I64, I64, I64, F64],
                params: count,
                scopes: vec![scope],
                ret: ret.clone(),
                open: Vec::new(),
                pos,
                name: n.clone(),
                scratch: [count, count + 1, count + 2, count + 3],
            };
            // Hoist fixed-length TypedArray (data_ptr, len) into WASM locals once at entry.
            for (i, (p, t)) in params.iter().zip(&ptypes).enumerate() {
                if matches!(t, W::Typed(_)) {
                    let data_l = f.local(I32);
                    let len_l = f.local(I32);
                    f.code.get(i as u32).load_i(0).set(data_l).get(i as u32).load_i(4).set(len_l);
                    if let Some(v) = f.scopes[0].get_mut(p) {
                        v.ta_cache = Some((data_l, len_l));
                    }
                }
            }
            f.block(stmts);
            // (A fn that comes to its end without a `return` gives nothing: here, a trap.)
            f.code.op(0x00);
            let (code, locals) = (f.code.b, f.locals);
            bodies.push((ptypes.iter().map(W::val).collect(), vec![ret.val()], locals, code));
        }
        if !g.again || !g.errs.is_empty() {
            break;
        }
    }
    if !g.errs.is_empty() {
        errs.append(&mut g.errs);
        return None;
    }
    // The way in to each root: a whole number comes and goes as a float, and is checked.
    let mut ways = Vec::new();
    for r in &roots {
        let sig = &g.sigs[r];
        let mut c = Code::default();
        for (i, t) in sig.params.iter().enumerate() {
            c.get(i as u32);
            if *t == W::Int {
                c.call(TO_INT);
            }
        }
        c.call(sig.index);
        if sig.ret == W::Int {
            c.op(0xb9);
        }
        let outer = |t: &W| if *t == W::Int { F64 } else { t.val() };
        ways.push(FIRST + order.len() as u32 + ways.len() as u32);
        bodies.push((sig.params.iter().map(outer).collect(), vec![outer(&sig.ret)], vec![], c.b));
    }
    // The module: types, imports, fns, memory, the pointer, exports, code.
    let mut out = b"\0asm\x01\0\0\0".to_vec();
    let sig = |params: &[u8], results: &[u8]| {
        let mut t = vec![0x60];
        leb(&mut t, params.len() as u64);
        t.extend(params);
        leb(&mut t, results.len() as u64);
        t.extend(results);
        t
    };
    let mut types: Vec<Vec<u8>> = Vec::new();
    let mut type_of = |t: Vec<u8>| match types.iter().position(|x| *x == t) {
        Some(i) => i as u32,
        None => {
            types.push(t);
            types.len() as u32 - 1
        }
    };
    let import_types: Vec<u32> = IMPORTS.iter().map(|(_, n)| type_of(sig(&vec![F64; *n], &[F64]))).collect();
    let fn_types: Vec<u32> = bodies.iter().map(|(p, r, _, _)| type_of(sig(p, r))).collect();
    let mut s = Vec::new();
    leb(&mut s, types.len() as u64);
    for t in &types {
        s.extend(t);
    }
    section(&mut out, 1, s);
    let mut s = Vec::new();
    leb(&mut s, IMPORTS.len() as u64);
    for ((n, _), t) in IMPORTS.iter().zip(&import_types) {
        name(&mut s, "m");
        name(&mut s, n);
        s.push(0);
        leb(&mut s, *t as u64);
    }
    section(&mut out, 2, s);
    let mut s = Vec::new();
    leb(&mut s, fn_types.len() as u64);
    for t in &fn_types {
        leb(&mut s, *t as u64);
    }
    section(&mut out, 3, s);
    // (One page to begin with; it grows as it is asked.)
    section(&mut out, 5, vec![1, 0, 1]);
    // (Two pointers: global 0 is the per-call scratch bump pointer; global 1 is the persistent heap top.
    // Both start at 16, so no pointer is 0 and every 8-byte aligned view is valid.)
    section(&mut out, 6, vec![2, I32, 1, 0x41, 16, 0x0b, I32, 1, 0x41, 16, 0x0b]);
    let mut s = Vec::new();
    leb(&mut s, 5 + roots.len() as u64);
    name(&mut s, "memory");
    s.extend([2, 0]);
    for (n, f) in [("a", ALLOC), ("k", MARK), ("r", RESET), ("p", PALLOC)] {
        name(&mut s, n);
        s.push(0);
        leb(&mut s, f as u64);
    }
    for (i, way) in ways.iter().enumerate() {
        name(&mut s, &format!("f{i}"));
        s.push(0);
        leb(&mut s, *way as u64);
    }
    section(&mut out, 7, s);
    let mut s = Vec::new();
    leb(&mut s, bodies.len() as u64);
    for (_, _, locals, code) in &bodies {
        let mut b = Vec::new();
        leb(&mut b, locals.len() as u64);
        for l in locals {
            b.extend([1, *l]);
        }
        b.extend(code);
        b.push(0x0b);
        leb(&mut s, b.len() as u64);
        s.extend(b);
    }
    section(&mut out, 10, s);
    let types = roots
        .iter()
        .map(|r| {
            let sig = &g.sigs[r];
            let ps: Vec<String> = sig.params.iter().map(|t| described(t, &g.shapes, true)).collect();
            let ms: Vec<String> = sig.muts.iter().enumerate().filter_map(|(i, &m)| m.then(|| i.to_string())).collect();
            format!("[[{}],{},[{}]]", ps.join(","), described(&sig.ret, &g.shapes, true), ms.join(","))
        })
        .collect();
    let mut fast = HashMap::new();
    for (idx, r) in roots.iter().enumerate() {
        let sig = &g.sigs[r];
        let ret = match sig.ret {
            W::Num | W::F32 | W::Int | W::I32 => Some(FastRet::Num),
            W::U32 => Some(FastRet::U32),
            W::Bool => Some(FastRet::Bool),
            _ => None,
        };
        let params: Option<Vec<FastParam>> = sig
            .params
            .iter()
            .map(|t| match t {
                W::Num | W::F32 | W::Int => Some(FastParam::Num),
                W::I32 => Some(FastParam::I32),
                W::U32 => Some(FastParam::U32),
                W::Bool => Some(FastParam::Bool),
                W::Typed(k) => Some(FastParam::Typed(k.name())),
                _ => None,
            })
            .collect();
        if let (Some(params), Some(ret)) = (params, ret) {
            // Conservatively reset scratch if any body in the module allocates (rare for pure loops).
            let scratch = order.iter().any(|fn_name| {
                let (_, _, _, _, stmts, _) = plain[fn_name.as_str()];
                let mut allocs = false;
                crate::ast::walk_stmts(stmts, &mut |e| {
                    if matches!(e, Expr::Array(_) | Expr::Object(_)) {
                        allocs = true;
                    }
                    if let Expr::Call(callee, _) = e {
                        if let Expr::Member(o, m, _) = &**callee {
                            if let Expr::Id(ns, _) = &**o {
                                if TypedKind::from_name(ns).is_some() && matches!(m.as_str(), "new" | "of") {
                                    allocs = true;
                                }
                            }
                            if matches!(m.as_str(), "push" | "slice") {
                                allocs = true;
                            }
                        }
                    }
                });
                allocs
            });
            fast.insert(r.clone(), FastSig { index: idx, params, ret, scratch });
        }
    }
    Some(Module { bytes: out, roots, fns: order, types, fast })
}

impl Module {
    /// The JavaScript that brings the module in and stands at its edge: `__motew` (the module,
    /// once it is ready), `__motews(kind, n)` (zero-copy persistent typed arrays in wasm memory),
    /// and `__motewe(i, args)`, which calls root `i` with in-place write-back for `mut` params
    /// and zero-duplication returns when an input typed array is returned unchanged in identity.
    pub fn loader(&self) -> String {
        let imports: Vec<String> = IMPORTS
            .iter()
            .map(|(n, _)| if *n == "fmod" { "fmod:(a,b)=>a%b".to_string() } else { format!("{n}:Math.{n}") })
            .collect();
        format!(
            concat!(
                "function WSL(){{const G=globalThis;G.__motew=0;if(typeof process!=\"undefined\"&&process.env&&process.env.MOTE_WASM==\"off\")return;const WT=[{types}];",
                "const TA={{f64:[Float64Array,8,\"f64\"],i32a:[Int32Array,4,\"i32\"],f32a:[Float32Array,4,\"f32\"],u32a:[Uint32Array,4,\"u32\"]}};",
                "const TK={{f64:\"f64\",i32:\"i32a\",f32:\"f32a\",u32:\"u32a\"}};",
                "const WM=new WeakMap();G.__motewm=WM;",
                "let _db=0,_dv=0,_fs=0;const DV=m=>_db===m.memory.buffer?_dv:(_db=m.memory.buffer,_dv=new DataView(_db));",
                "const PUT=(m,t,at,x)=>{{const w=DV(m);t==\"n\"?w.setFloat64(at,x,1):t==\"f\"?w.setFloat32(at,x,1):t==\"i\"?w.setBigInt64(at,x,1):t==\"u32\"?w.setUint32(at,x,1):w.setInt32(at,x,1)}};",
                "const GET=(m,t,at)=>{{const w=DV(m);return t==\"n\"?w.getFloat64(at,1):t==\"f\"?w.getFloat32(at,1):t==\"i\"?Number(w.getBigInt64(at,1)):t==\"i32\"?w.getInt32(at,1):t==\"u32\"?w.getUint32(at,1):WR(m,t,w.getInt32(at,1))}};",
                "const WW=(m,t,v)=>{{if(t==\"n\"||t==\"f\")return+v;if(t==\"i32\")return v|0;if(t==\"u32\")return v>>>0;if(t==\"b\")return v?1:0;if(t==\"i\")return BigInt(v);",
                "const ta=TA[t];if(ta){{const e=WM.get(v);if(e&&e[1]==ta[2]&&v.buffer===m.memory.buffer)return e[0];const n=v.length,h=m.a(16),d=m.a((n||1)*ta[1]);const w=DV(m);w.setInt32(h,d,1);w.setInt32(h+4,n,1);w.setInt32(h+8,n||1,1);if(n)new ta[0](m.memory.buffer,d,n).set(v);return h}}",
                "if(t[0]==\"l\"){{const n=v.length,h=m.a(16),d=m.a((n||1)*8),e=t[1];let w=DV(m);w.setInt32(h,d,1);w.setInt32(h+4,n,1);w.setInt32(h+8,n||1,1);",
                "if(e==\"n\")new Float64Array(m.memory.buffer,d,n).set(v);else for(let i=0;i<n;i++)PUT(m,e,d+i*8,WW(m,e,v[i]));return h}}",
                "const f=t[1],p=m.a((f.length||1)*8);for(let i=0;i<f.length;i++)PUT(m,f[i][1],p+i*8,WW(m,f[i][1],v[f[i][0]]));return p}};",
                "const WB=(m,t,x,v)=>{{const ta=TA[t];if(ta){{const e=WM.get(v);if(e&&v.buffer===m.memory.buffer)return;const w=DV(m),d=w.getInt32(x,1),n=w.getInt32(x+4,1);if(n)v.set(new ta[0](m.memory.buffer,d,n));return}}",
                "if(t[0]==\"l\"){{const w=DV(m),d=w.getInt32(x,1),n=w.getInt32(x+4,1),e=t[1];v.length=n;if(e==\"n\"){{const s=new Float64Array(m.memory.buffer,d,n);for(let i=0;i<n;i++)v[i]=s[i]}}else for(let i=0;i<n;i++)v[i]=GET(m,e,d+i*8);return}}",
                "if(t[0]==\"s\"){{const f=t[1];for(let i=0;i<f.length;i++){{const k=f[i][0],ft=f[i][1];if(TA[ft]||Array.isArray(ft))WB(m,ft,DV(m).getInt32(x+i*8,1),v[k]);else v[k]=GET(m,ft,x+i*8)}}}}}};",
                "const WR=(m,t,x)=>{{if(t==\"n\"||t==\"f\"||t==\"i32\")return x;if(t==\"u32\")return x>>>0;if(t==\"b\")return!!x;const w=DV(m);",
                "const ta=TA[t];if(ta){{const d=w.getInt32(x,1),n=w.getInt32(x+4,1);return new ta[0](new ta[0](m.memory.buffer,d,n))}}",
                "if(t[0]==\"l\"){{const d=w.getInt32(x,1),n=w.getInt32(x+4,1),e=t[1];if(e==\"n\")return Array.from(new Float64Array(m.memory.buffer,d,n));const o=new Array(n);for(let i=0;i<n;i++)o[i]=GET(m,e,d+i*8);return o}}",
                "const o={{}},f=t[1];for(let i=0;i<f.length;i++)o[f[i][0]]=GET(m,f[i][1],x+i*8);return o}};",
                "G.__motews=(k,n)=>{{const ta=TA[TK[k]];const m=G.__motew;if(!m)return new ta[0](n);const h=m.p(16),d=m.p((n||1)*ta[1]);const w=DV(m);w.setInt32(h,d,1);w.setInt32(h+4,n,1);w.setInt32(h+8,n||1,1);const v=new ta[0](m.memory.buffer,d,n);WM.set(v,[h,k]);return v}};",
                "G.__motewe=(i,a)=>{{const m=G.__motew,t=WT[i],pt=t[0],mt=t[2],top=m.k();if(!_fs)_fs=WT.map((_,k)=>m[\"f\"+k]);try{{const n=a.length,ps=new Array(n);for(let j=0;j<n;j++)ps[j]=WW(m,pt[j],a[j]);const r=_fs[i](...ps);for(let k=0;k<mt.length;k++){{const j=mt[k];WB(m,pt[j],ps[j],a[j])}}",
                "const rt=t[1],rta=TA[rt];if(rta){{for(let j=0;j<n;j++){{if(pt[j]===rt&&ps[j]===r){{const v=a[j];const e=WM.get(v);if(e&&v.buffer!==m.memory.buffer){{const w=DV(m),d=w.getInt32(r,1),n2=w.getInt32(r+4,1),nv=new rta[0](m.memory.buffer,d,n2);WM.set(nv,[r,rta[2]]);return nv}}return v}}}}}}",
                "return WR(m,rt,r)}}",
                "catch(e){{if(e instanceof WebAssembly.RuntimeError||e instanceof RangeError||e instanceof SyntaxError||e instanceof TypeError)return G.__motewe;throw e}}finally{{m.r(top)}}}};",
                "const _wb=Uint8Array.from(atob(\"{b64}\"),c=>c.charCodeAt(0)),_wi={{m:{{{imports}}}}};",
                "if(typeof window==\"undefined\"||_wb.length<=4096){{try{{G.__motew=new WebAssembly.Instance(new WebAssembly.Module(_wb),_wi).exports}}catch{{}}}}",
                "if(!G.__motew)WebAssembly.instantiate(_wb,_wi).then(r=>{{G.__motew=r.instance.exports}},()=>0)}}"
            ),
            types = self.types.join(","),
            b64 = crate::pwa::base64(&self.bytes),
            imports = imports.join(",")
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::build::compile_str;

    fn ids(src: &str) -> Vec<String> {
        match compile_str(src) {
            Ok(_) => Vec::new(),
            Err(errs) => errs.iter().map(|d| format!("{} {}", d.id, d.msg)).collect(),
        }
    }

    const PAGE: &str = "state n = 0\ntext `${n}`\n";

    #[test]
    fn a_fn_that_says_wasm_is_in_the_module_and_keeps_its_javascript() {
        let src = format!("fn sq(a: number): number = a * a\nwasm fn sum(xs: number[]): number\n  let t = 0\n  for x in xs\n    t += sq(x)\n  return t\naction go\n  n = sum([1, 2, 3])\nbutton \"go\" press=go\n{PAGE}");
        let o = compile_str(&src).unwrap();
        assert!(o.html.contains("function WSL()"), "the loader");
        assert!(o.html.contains("g.__motewe(0,[$xs])"), "the way in");
        assert!(
            o.html.contains("for(let _1=$xs,_2=0;_2<_1.length;_2++){const $x=_1[_2];"),
            "its JavaScript is still there (indexed loop)"
        );
        // (A program with no `wasm fn` carries none of it.)
        assert!(!compile_str(&src.replace("wasm fn", "fn")).unwrap().html.contains("WSL"));
    }

    #[test]
    fn what_cannot_go_is_said_with_its_fix() {
        let said = ids(&format!("wasm fn name(a: number): number\n  let s = `${{a}}`\n  return a\n{PAGE}"));
        assert!(said.iter().any(|d| d.starts_with("H220") && d.contains("cannot go there")), "{said:?}");
        let said = ids(&format!("wasm fn f(a: string): number = 1\n{PAGE}"));
        assert!(said.iter().any(|d| d.starts_with("H220") && d.contains("parameter `a` (string)")), "{said:?}");
        let said = ids(&format!("wasm fn f(a: number)\n  return a\n{PAGE}"));
        assert!(said.iter().any(|d| d.starts_with("H221")), "{said:?}");
        let said = ids(&format!("wasm fn f(xs: number[]): number\n  xs.push(1)\n  return 1\n{PAGE}"));
        assert!(said.iter().any(|d| d.starts_with("H220") && d.contains("what it was handed")), "{said:?}");
        let said = ids(&format!("wasm fn f(a: number): number\n  n = a\n  return a\n{PAGE}"));
        assert!(said.iter().any(|d| d.contains("declared outside it")), "{said:?}");
    }

    #[test]
    fn typed_arrays_ints_and_mut_inplace_compile_to_wasm() {
        let src = format!(
            concat!(
                "wasm fn scale(mut xs: f64[], idx: i32[], k: number): f64[]\n",
                "  let n: i32 = i32(idx.length)\n",
                "  let i: i32 = 0\n",
                "  while i < n\n",
                "    let r: i32 = idx[i]\n",
                "    xs[r] += k\n",
                "    i += 1\n",
                "  return xs\n",
                "action go\n",
                "  let a = f64.shared(4)\n",
                "  let idx = i32.of([0, 2])\n",
                "  let b = scale(a, idx, 3.5)\n",
                "  n = b[0]\n",
                "button \"go\" press=go\n",
                "{}"
            ),
            PAGE
        );
        let o = compile_str(&src).unwrap();
        assert!(o.html.contains("function WSL()"), "wasm loader");
        assert!(o.html.contains("[\"f64\",\"i32a\",\"n\"],\"f64\",[0]"), "typed array + mut metadata: {}", o.html);
        assert!(o.html.contains("__motews(\"f64\",4)"), "shared zero-copy alloc");
        assert!(o.html.contains("Int32Array.from([0,2])"), "i32.of");
        // Calling a `mut` param with state from an action notifies state; from a fn refuses H030.
        let bad = ids("state xs: f64[] = f64.new(4)\nfn touch(mut a: f64[]): number\n  a[0] = 1\n  return a[0]\nfn bad(): number = touch(xs)\ntext `${bad()}`\n");
        assert!(bad.iter().any(|d| d.starts_with("H030")), "{bad:?}");
        let ok_action = compile_str("state xs: f64[] = f64.new(4)\nfn touch(mut a: f64[]): number\n  a[0] = 1\n  return a[0]\naction go\n  touch(xs)\nbutton \"go\" press=go\ntext `${xs[0]}`\n").unwrap();
        assert!(ok_action.html.contains("$touch($xs.v);$xs.n();"), "{}", ok_action.html);
    }
}
