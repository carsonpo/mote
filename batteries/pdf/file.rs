//! A PDF file as read (ISO 32000-1, 7.5): its cross-reference sections
//! (tables, streams, and both in one file), followed back through every
//! incremental update; objects found where those say, or in object streams;
//! and when the sections are damaged or missing, every object found by
//! looking through the whole file, as readers do. The page tree is walked
//! with what pages inherit.

use super::filter;
use super::obj::{Data, Dict, Lex, Obj, Stream, Tok};
use super::{fail, Result};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    Free,
    /// At this offset in the file, of this generation.
    At(usize, u16),
    /// The object of this index in that object stream.
    In(u32, usize),
}

pub struct Doc<'a> {
    pub d: &'a [u8],
    /// Each object's entry, by its number.
    pub xref: Vec<Entry>,
    /// Which entries a section has said (while they are read).
    known: Vec<bool>,
    /// The newest trailer, with what older ones say that it does not.
    pub trailer: Dict,
    /// Where the newest cross-reference section is, and whether it is a stream.
    pub last_xref: usize,
    pub xref_stream: bool,
    /// Whether the sections were found damaged and the objects looked for instead.
    pub repaired: bool,
    /// The version the header says ("1.7").
    pub version: alloc::string::String,
    /// How its strings and streams are decrypted, when it is encrypted; and the number of its Encrypt dictionary.
    pub crypt: Option<super::crypt::Crypt>,
    encrypt_obj: u32,
    cache: RefCell<BTreeMap<u32, Rc<Obj>>>,
    /// Object streams, decoded: their data and where each object is in it.
    streams: RefCell<BTreeMap<u32, Rc<(Vec<u8>, Vec<(u32, usize)>)>>>,
    /// The objects being read, so one that leads back to itself stops.
    busy: RefCell<Vec<u32>>,
}

/// A page, with what it inherits from the tree above it filled in.
#[derive(Clone, Debug)]
pub struct Page {
    pub r: (u32, u16),
    pub dict: Dict,
}

fn find(d: &[u8], what: &[u8], from: usize) -> Option<usize> {
    if what.is_empty() || from >= d.len() {
        return None;
    }
    d[from..].windows(what.len()).position(|w| w == what).map(|i| i + from)
}

fn rfind(d: &[u8], what: &[u8]) -> Option<usize> {
    d.windows(what.len()).rposition(|w| w == what)
}

impl<'a> Doc<'a> {
    pub fn open(d: &'a [u8]) -> Result<Doc<'a>> {
        let head = find(&d[..d.len().min(1024)], b"%PDF-", 0);
        let Some(head) = head else {
            return fail("this is not a PDF file (it does not begin with %PDF-)");
        };
        let version: alloc::string::String = d[head + 5..]
            .iter()
            .take(3)
            .take_while(|c| c.is_ascii_digit() || **c == b'.')
            .map(|c| *c as char)
            .collect();
        let mut doc = Doc {
            d,
            xref: Vec::new(),
            known: Vec::new(),
            trailer: Dict::default(),
            last_xref: 0,
            xref_stream: false,
            repaired: false,
            version,
            crypt: None,
            encrypt_obj: 0,
            cache: RefCell::new(BTreeMap::new()),
            streams: RefCell::new(BTreeMap::new()),
            busy: RefCell::new(Vec::new()),
        };
        let read = doc.read_sections(head);
        if read.is_err() || !doc.trailer.has(b"Root") || doc.catalog().is_none() {
            doc.repair();
        }
        if doc.catalog().is_none() {
            return fail("the file is damaged: it has no catalog (the object that leads to its pages)");
        }
        if doc.trailer.has(b"Encrypt") {
            // (The Encrypt dictionary's own strings are not encrypted: it is read before decrypting begins.)
            if let Obj::Ref(n, _) = doc.trailer.get(b"Encrypt") {
                doc.encrypt_obj = *n;
            }
            let Some(enc) = doc.dict(doc.trailer.get(b"Encrypt")) else {
                return fail("this PDF's encryption is damaged");
            };
            let id = doc
                .res(doc.trailer.get(b"ID"))
                .as_arr()
                .and_then(|a| a.first().and_then(|i| i.as_str().map(|s| s.to_vec())))
                .unwrap_or_default();
            let crypt = super::crypt::Crypt::open(&enc, &id, &|o| doc.res(o))
                .map_err(|e| super::Error(alloc::string::String::from(e)))?;
            doc.cache.borrow_mut().clear();
            doc.streams.borrow_mut().clear();
            doc.crypt = Some(crypt);
        }
        Ok(doc)
    }

    /// Reads the cross-reference sections from the last one back. `head`:
    /// where `%PDF-` is (some files have bytes before it, which every offset leaves out).
    fn read_sections(&mut self, head: usize) -> core::result::Result<(), ()> {
        let tail = &self.d[self.d.len().saturating_sub(2048)..];
        let at = rfind(tail, b"startxref").ok_or(())? + self.d.len() - tail.len();
        let mut lex = Lex::new(self.d, at + 9);
        let Tok::Int(mut off) = lex.tok() else { return Err(()) };
        off += head as i64;
        self.last_xref = off as usize;
        let mut seen: Vec<usize> = Vec::new();
        let mut first = true;
        while off > 0 && (off as usize) < self.d.len() && !seen.contains(&(off as usize)) && seen.len() < 1000 {
            let at = off as usize;
            seen.push(at);
            let trailer = match self.section(at) {
                Some(t) => t,
                // (An offset a little off: look for the section near it.)
                None => {
                    let near = self.d[at.saturating_sub(64)..(at + 64).min(self.d.len())]
                        .windows(4)
                        .position(|w| w == b"xref");
                    match near.map(|p| p + at.saturating_sub(64)).and_then(|p| self.section(p)) {
                        Some(t) => t,
                        None => return Err(()),
                    }
                }
            };
            if first {
                self.xref_stream = !self.d[at..].starts_with(b"xref");
                first = false;
            }
            // A table's trailer may name a stream with more (a hybrid file).
            if let Some(stm) = trailer.get(b"XRefStm").as_int() {
                let _ = self.section(stm as usize + head);
            }
            for (k, v) in &trailer.0 {
                if !self.trailer.has(k) && k != b"Prev" && k != b"XRefStm" {
                    self.trailer.0.push((k.clone(), v.clone()));
                }
            }
            off = trailer.get(b"Prev").as_int().map(|p| p + head as i64).unwrap_or(0);
        }
        Ok(())
    }

    fn put(&mut self, n: usize, e: Entry) {
        if n > 10_000_000 {
            return;
        }
        if self.xref.len() <= n {
            self.xref.resize(n + 1, Entry::Free);
            self.known.resize(n + 1, false);
        }
        // (The newest section's word stands, even when it says free.)
        if !self.known[n] {
            self.known[n] = true;
            self.xref[n] = e;
        }
    }

    /// One section at `at`: a table and its trailer, or a stream. Its
    /// entries go where newer sections have not already said.
    fn section(&mut self, at: usize) -> Option<Dict> {
        let mut lex = Lex::new(self.d, at);
        if self.d.get(at..at + 4) == Some(b"xref") {
            lex.at += 4;
            loop {
                let here = lex.at;
                match lex.tok() {
                    Tok::Int(start) => {
                        let Tok::Int(count) = lex.tok() else { return None };
                        if start < 0 || count < 0 || count > 10_000_000 {
                            return None;
                        }
                        lex.space();
                        for i in 0..count as usize {
                            // Each entry: ten digits, five, and n or f (a line of 20 bytes, often).
                            let Tok::Int(o) = lex.tok() else { return None };
                            let Tok::Int(g) = lex.tok() else { return None };
                            let kind = lex.tok();
                            let n = start as usize + i;
                            match kind {
                                Tok::Word(b"n") if o > 0 => self.put(n, Entry::At(o as usize, g as u16)),
                                _ => self.free(n),
                            }
                        }
                    }
                    Tok::Word(b"trailer") => {
                        return match lex.obj() {
                            Some(Obj::Dict(d)) => Some(d),
                            _ => None,
                        };
                    }
                    _ => {
                        let _ = here;
                        return None;
                    }
                }
            }
        }
        // A stream: `n g obj << /Type /XRef … >> stream`.
        let (_, s) = self.parse_at(at, None)?;
        let Obj::Stream(s) = s else { return None };
        if !s.dict.get(b"Type").is(b"XRef") {
            return None;
        }
        let data = filter::decode(self.raw(&s), &filter::filters_of(&s.dict, &|o| o.clone())).ok()?.data;
        let w: Vec<usize> =
            s.dict.get(b"W").as_arr()?.iter().map(|x| x.as_int().unwrap_or(0).clamp(0, 8) as usize).collect();
        if w.len() < 3 {
            return None;
        }
        let size = s.dict.get(b"Size").as_int().unwrap_or(0) as usize;
        let index: Vec<usize> = match s.dict.get(b"Index").as_arr() {
            Some(xs) => xs.iter().map(|x| x.as_int().unwrap_or(0).max(0) as usize).collect(),
            None => alloc::vec![0, size],
        };
        let row = w[0] + w[1] + w[2];
        if row == 0 {
            return None;
        }
        let field = |r: &[u8], from: usize, width: usize| {
            r[from..from + width].iter().fold(0usize, |v, b| v << 8 | *b as usize)
        };
        let mut rows = data.chunks_exact(row);
        for pair in index.chunks(2) {
            let (start, count) = (pair[0], *pair.get(1).unwrap_or(&0));
            for i in 0..count {
                let Some(r) = rows.next() else { break };
                let kind = if w[0] == 0 { 1 } else { field(r, 0, w[0]) };
                let (a, b) = (field(r, w[0], w[1]), field(r, w[0] + w[1], w[2]));
                match kind {
                    1 if a > 0 => self.put(start + i, Entry::At(a, b as u16)),
                    2 => self.put(start + i, Entry::In(a as u32, b)),
                    _ => self.free(start + i),
                }
            }
        }
        Some(s.dict)
    }

    fn free(&mut self, n: usize) {
        self.put(n, Entry::Free);
    }

    /// The objects found by looking through the whole file: the last of each
    /// number wins; the trailer is the last one that names a catalog, or one
    /// made for the catalog found.
    fn repair(&mut self) {
        self.repaired = true;
        self.xref.clear();
        self.known.clear();
        self.cache.borrow_mut().clear();
        let d = self.d;
        let mut found: BTreeMap<u32, (usize, u16)> = BTreeMap::new();
        let mut i = 0;
        while let Some(p) = find(d, b"obj", i) {
            i = p + 3;
            // Back over `n g ` before it.
            let mut j = p;
            let mut nums = [0usize; 2];
            let mut ok = true;
            for k in (0..2).rev() {
                while j > 0 && super::obj::white(d[j - 1]) {
                    j -= 1;
                }
                let end = j;
                while j > 0 && d[j - 1].is_ascii_digit() {
                    j -= 1;
                }
                if j == end || end - j > 10 {
                    ok = false;
                    break;
                }
                nums[k] = core::str::from_utf8(&d[j..end]).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
            }
            if ok && (j == 0 || !d[j - 1].is_ascii_digit()) && nums[0] < 10_000_000 {
                found.insert(nums[0] as u32, (j, nums[1] as u16));
            }
        }
        for (n, (at, g)) in &found {
            let n = *n as usize;
            if self.xref.len() <= n {
                self.xref.resize(n + 1, Entry::Free);
            }
            self.xref[n] = Entry::At(*at, *g);
        }
        // Objects inside object streams.
        for (n, _) in found.iter() {
            if let Some(o) = self.get(*n) {
                if let Obj::Stream(s) = &*o {
                    if s.dict.get(b"Type").is(b"ObjStm") {
                        if let Some(st) = self.objstm(*n) {
                            for (k, (num, _)) in st.1.iter().enumerate() {
                                let num = *num as usize;
                                if self.xref.len() <= num {
                                    self.xref.resize(num + 1, Entry::Free);
                                }
                                if self.xref[num] == Entry::Free {
                                    self.xref[num] = Entry::In(*n, k);
                                }
                            }
                        }
                    }
                }
            }
        }
        // The trailer.
        let mut trailer = Dict::default();
        let mut at = 0;
        while let Some(p) = find(d, b"trailer", at) {
            at = p + 7;
            if let Some(Obj::Dict(t)) = Lex::new(d, at).obj() {
                if t.has(b"Root") {
                    trailer = t;
                }
            }
        }
        if !trailer.has(b"Root") {
            for n in 0..self.xref.len() as u32 {
                if let Some(o) = self.get(n) {
                    match o.as_dict() {
                        Some(dd) if dd.get(b"Type").is(b"XRef") && dd.has(b"Root") => {
                            trailer = dd.clone();
                        }
                        Some(dd) if dd.get(b"Type").is(b"Catalog") && !trailer.has(b"Root") => {
                            trailer.set(b"Root", Obj::Ref(n, 0));
                        }
                        _ => {}
                    }
                }
            }
        }
        if !trailer.has(b"Info") {
            if let Some(info) = self.trailer.0.iter().find(|e| e.0 == b"Info") {
                trailer.set(b"Info", info.1.clone());
            }
        }
        trailer.remove(b"Prev");
        self.trailer = trailer;
    }

    /// Parses `n g obj …` at `at`. `want`: the number it must have.
    fn parse_at(&self, at: usize, want: Option<u32>) -> Option<(u32, Obj)> {
        let mut lex = Lex::new(self.d, at);
        let Tok::Int(n) = lex.tok() else { return None };
        let Tok::Int(_) = lex.tok() else { return None };
        let Tok::Word(b"obj") = lex.tok() else { return None };
        if want.is_some_and(|w| w as i64 != n) {
            return None;
        }
        let o = lex.obj().unwrap_or(Obj::Null);
        let Obj::Dict(dict) = o else { return Some((n as u32, o)) };
        let here = lex.at;
        if lex.tok() != Tok::Word(b"stream") {
            lex.at = here;
            return Some((n as u32, Obj::Dict(dict)));
        }
        // The data starts after the line end that follows `stream`.
        let mut start = lex.at;
        if self.d.get(start) == Some(&b'\r') {
            start += 1;
        }
        if self.d.get(start) == Some(&b'\n') {
            start += 1;
        }
        let said = match dict.get(b"Length") {
            Obj::Int(l) => Some(*l),
            Obj::Ref(r, _) if Some(*r) != want => self.get(*r).and_then(|o| o.as_int()),
            _ => None,
        };
        let ends_right = |len: usize| {
            let mut e = start + len;
            while e < self.d.len() && super::obj::white(self.d[e]) {
                e += 1;
            }
            self.d.get(e..e + 9) == Some(b"endstream")
        };
        let len = match said {
            Some(l) if l >= 0 && start + l as usize <= self.d.len() && ends_right(l as usize) => l as usize,
            _ => {
                // The length is wrong or missing: the data ends at `endstream`.
                let end = find(self.d, b"endstream", start).unwrap_or(self.d.len());
                let mut e = end;
                if e > start && self.d[e - 1] == b'\n' {
                    e -= 1;
                }
                if e > start && self.d[e - 1] == b'\r' {
                    e -= 1;
                }
                e - start
            }
        };
        Some((n as u32, Obj::Stream(Stream { dict, data: Data::File(start, len) })))
    }

    /// An object stream, decoded: its data from `First` on, and each object's number and offset.
    fn objstm(&self, n: u32) -> Option<Rc<(Vec<u8>, Vec<(u32, usize)>)>> {
        if let Some(s) = self.streams.borrow().get(&n) {
            return Some(s.clone());
        }
        let o = self.get(n)?;
        let Obj::Stream(s) = &*o else { return None };
        let data = self.decode(s).ok()?.data;
        let first = s.dict.get(b"First").as_int()? as usize;
        let count = s.dict.get(b"N").as_int()?.clamp(0, 1_000_000) as usize;
        let mut lex = Lex::new(&data[..first.min(data.len())], 0);
        let mut at = Vec::with_capacity(count);
        for _ in 0..count {
            let (Tok::Int(num), Tok::Int(off)) = (lex.tok(), lex.tok()) else { break };
            at.push((num as u32, off as usize));
        }
        let body = data.get(first..).unwrap_or(&[]).to_vec();
        let st = Rc::new((body, at));
        self.streams.borrow_mut().insert(n, st.clone());
        Some(st)
    }

    /// The object of that number, or `None` when there is none.
    pub fn get(&self, n: u32) -> Option<Rc<Obj>> {
        if let Some(o) = self.cache.borrow().get(&n) {
            return Some(o.clone());
        }
        if self.busy.borrow().contains(&n) || self.busy.borrow().len() > 64 {
            return None;
        }
        let e = *self.xref.get(n as usize)?;
        self.busy.borrow_mut().push(n);
        let o = match e {
            Entry::Free => None,
            Entry::At(at, _) => self.parse_at(at, Some(n)).map(|p| p.1).or_else(|| {
                // (The offset is wrong: look for the object near it.)
                let from = at.saturating_sub(256);
                let near = &self.d[from..(at + 256).min(self.d.len())];
                let mut k = 0;
                while let Some(p) = find(near, b" obj", k) {
                    k = p + 1;
                    let mut j = p;
                    while j > 0 && (near[j - 1].is_ascii_digit() || near[j - 1] == b' ') {
                        j -= 1;
                    }
                    if let Some((_, o)) = self.parse_at(from + j, Some(n)) {
                        return Some(o);
                    }
                }
                None
            }),
            Entry::In(stream, index) => self.objstm(stream).and_then(|st| {
                let &(num, off) = st.1.get(index).or_else(|| st.1.iter().find(|e| e.0 == n))?;
                let (num, off) = if num == n { (num, off) } else { *st.1.iter().find(|e| e.0 == n)? };
                let _ = num;
                Lex::new(&st.0, off).obj()
            }),
        };
        self.busy.borrow_mut().retain(|b| *b != n);
        let mut o = o?;
        // An encrypted file's object: its strings and its stream decrypted, all but its sections'
        // own streams and the Encrypt dictionary (and the metadata, when the file says so).
        if let (Some(c), Entry::At(_, g)) = (&self.crypt, e) {
            let kind = o.as_dict().map(|d| d.get(b"Type").clone()).unwrap_or(Obj::Null);
            if n != self.encrypt_obj && !kind.is(b"XRef") {
                c.strings_in(&mut o, n, g);
                if let Obj::Stream(s) = &mut o {
                    if c.metadata || !kind.is(b"Metadata") {
                        let plain = c.decrypt(self.raw(s), n, g, true);
                        s.data = Data::Own(plain);
                    }
                }
            }
        }
        let o = Rc::new(o);
        self.cache.borrow_mut().insert(n, o.clone());
        Some(o)
    }

    /// The object itself, when this is a reference to one.
    pub fn res(&self, o: &Obj) -> Obj {
        match o {
            Obj::Ref(n, _) => self.get(*n).map(|o| (*o).clone()).unwrap_or(Obj::Null),
            o => o.clone(),
        }
    }

    pub fn dict(&self, o: &Obj) -> Option<Dict> {
        match self.res(o) {
            Obj::Dict(d) => Some(d),
            Obj::Stream(s) => Some(s.dict),
            _ => None,
        }
    }

    pub fn num(&self, o: &Obj) -> Option<f64> {
        self.res(o).as_num()
    }

    pub fn catalog(&self) -> Option<Dict> {
        self.dict(self.trailer.get(b"Root")).filter(|d| d.has(b"Pages") || d.get(b"Type").is(b"Catalog"))
    }

    /// A stream's bytes as they are in the file.
    pub fn raw<'s>(&'s self, s: &'s Stream) -> &'s [u8] {
        match &s.data {
            Data::Own(v) => v,
            Data::File(at, len) => self.d.get(*at..at + len).unwrap_or(&[]),
        }
    }

    /// A stream's data decoded (up to a picture's own codec).
    pub fn decode(&self, s: &Stream) -> Result<filter::Decoded> {
        let fs = filter::filters_of(&s.dict, &|o| self.res(o));
        filter::decode(self.raw(s), &fs).map_err(|e| super::Error(alloc::string::String::from(e)))
    }

    /// The data of a stream, or of each stream of a list one after another
    /// (a page's contents may be either).
    pub fn content(&self, o: &Obj) -> Vec<u8> {
        match self.res(o) {
            Obj::Stream(s) => self.decode(&s).map(|d| d.data).unwrap_or_default(),
            Obj::Arr(xs) => {
                let mut out = Vec::new();
                for x in &xs {
                    if let Obj::Stream(s) = self.res(x) {
                        out.extend(self.decode(&s).map(|d| d.data).unwrap_or_default());
                        out.push(b'\n');
                    }
                }
                out
            }
            _ => Vec::new(),
        }
    }

    /// Every page, in order, each with what it inherits (`Resources`,
    /// `MediaBox`, `CropBox`, `Rotate`) put in its own dictionary.
    pub fn pages(&self) -> Vec<Page> {
        let mut out = Vec::new();
        let Some(cat) = self.catalog() else { return out };
        let mut seen: Vec<u32> = Vec::new();
        self.walk(cat.get(b"Pages"), &Dict::default(), &mut out, &mut seen, 0);
        out
    }

    fn walk(&self, node: &Obj, inherited: &Dict, out: &mut Vec<Page>, seen: &mut Vec<u32>, depth: usize) {
        let Obj::Ref(n, g) = node else { return };
        if seen.contains(n) || depth > 64 {
            return;
        }
        seen.push(*n);
        let Some(d) = self.dict(node) else { return };
        let mut here = inherited.clone();
        for k in [&b"Resources"[..], b"MediaBox", b"CropBox", b"Rotate"] {
            if d.has(k) {
                here.set(k, d.get(k).clone());
            }
        }
        let kids = self.res(d.get(b"Kids"));
        let is_page = d.get(b"Type").is(b"Page") || (!d.get(b"Type").is(b"Pages") && kids.as_arr().is_none());
        if is_page {
            let mut page = d.clone();
            for (k, v) in &here.0 {
                if !page.has(k) {
                    page.set(k, v.clone());
                }
            }
            out.push(Page { r: (*n, *g), dict: page });
            return;
        }
        if let Obj::Arr(kids) = kids {
            for k in &kids {
                self.walk(k, &here, out, seen, depth + 1);
            }
        }
    }

    /// A page's size as it is shown: its crop box (else its media box), turned as it says.
    pub fn page_box(&self, p: &Page) -> [f64; 4] {
        let b = self.rect(p.dict.get(b"CropBox")).or_else(|| self.rect(p.dict.get(b"MediaBox")));
        let mb = self.rect(p.dict.get(b"MediaBox")).unwrap_or([0.0, 0.0, 612.0, 792.0]);
        let mut b = b.unwrap_or(mb);
        // (A crop box reaches no further than the media box.)
        b = [b[0].max(mb[0]), b[1].max(mb[1]), b[2].min(mb[2]), b[3].min(mb[3])];
        if b[2] <= b[0] || b[3] <= b[1] {
            b = mb;
        }
        b
    }

    pub fn rotate(&self, p: &Page) -> i64 {
        let r = self.num(p.dict.get(b"Rotate")).unwrap_or(0.0) as i64;
        ((r % 360) + 360) % 360 / 90 * 90
    }

    /// A rectangle, its corners in order.
    pub fn rect(&self, o: &Obj) -> Option<[f64; 4]> {
        let a = self.res(o);
        let a = a.as_arr()?;
        if a.len() < 4 {
            return None;
        }
        let v: Vec<f64> = a.iter().take(4).map(|x| self.num(x).unwrap_or(0.0)).collect();
        Some([v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])])
    }

    /// The highest object number in use, plus one.
    pub fn size(&self) -> u32 {
        let said = self.trailer.get(b"Size").as_int().unwrap_or(0).max(0) as usize;
        said.max(self.xref.len()) as u32
    }
}
