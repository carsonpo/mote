//! Changing a PDF. What changes a few objects (a form filled, pages turned,
//! a stamp) is written as an incremental update (7.5.6): the file as it was,
//! then the changed and new objects, a cross-reference section for them
//! (a stream if the file's last one was a stream, else a table) and a
//! trailer that leads back to the file's own. A file that had to be repaired
//! to be read is written whole instead, its objects numbered as they were.
//! What makes a new file of pages from others (merging, picking and
//! ordering pages) copies the objects those pages reach, numbered anew.

use super::file::{Doc, Entry, Page};
use super::json::J;
use super::layout;
use super::obj::{Data, Dict, Obj, W};
use super::write::Pdf;
use super::{fail, Error, Result};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

/// Objects changed or added, to be written over a file.
pub struct Changes {
    next: u32,
    pub objs: BTreeMap<u32, (Obj, Option<Vec<u8>>)>,
}

impl Changes {
    pub fn new(doc: &Doc) -> Changes {
        Changes { next: doc.size().max(1), objs: BTreeMap::new() }
    }
    pub fn alloc(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }
    /// An object (a stream given as its dictionary and its data, which is deflated).
    pub fn set(&mut self, n: u32, o: Obj, data: Option<Vec<u8>>) {
        self.objs.insert(n, (o, data));
    }
    /// The newest form of an object: as changed here, else as in the file.
    pub fn get(&self, doc: &Doc, n: u32) -> Option<Obj> {
        match self.objs.get(&n) {
            Some((o, _)) => Some(o.clone()),
            None => doc.get(n).map(|o| (*o).clone()),
        }
    }
    pub fn dict(&self, doc: &Doc, o: &Obj) -> Option<Dict> {
        match o {
            Obj::Ref(n, _) => self.get(doc, *n).and_then(|o| o.as_dict().cloned()),
            o => doc.dict(o),
        }
    }
}

fn gen_of(doc: &Doc, n: u32) -> u16 {
    match doc.xref.get(n as usize) {
        Some(Entry::At(_, g)) => *g,
        _ => 0,
    }
}

/// A stream's data, made ready to write: deflated when it has no filter and that is smaller.
fn packed(mut d: Dict, data: Vec<u8>) -> (Dict, Vec<u8>) {
    if !d.has(b"Filter") && data.len() > 40 {
        let z = super::flate::zlib(&data, 6);
        if z.len() < data.len() {
            d.set(b"Filter", Obj::name("FlateDecode"));
            d.set(b"Length", Obj::Int(z.len() as i64));
            return (d, z);
        }
    }
    d.set(b"Length", Obj::Int(data.len() as i64));
    (d, data)
}

fn write_obj(w: &mut W, doc: &Doc, n: u32, g: u16, o: &Obj, data: Option<Vec<u8>>) {
    w.i(n as i64).i(g as i64).s("obj\n");
    match (o, data) {
        (Obj::Dict(d), Some(data)) => {
            let (d, data) = packed(d.clone(), data);
            w.dict_with(&d, &[], &mut |r| r).s("\nstream\n");
            w.b(&data);
            w.s("\nendstream");
        }
        (o, _) => {
            w.obj_with(o, doc.d, &mut |r| r);
        }
    }
    w.s("\nendobj\n");
}

/// The file with the changes: an incremental update, or (for a file that
/// was repaired) the whole file again.
pub fn save(doc: &Doc, ch: Changes) -> Vec<u8> {
    // (An encrypted file is written whole, and not encrypted: its objects are read decrypted.)
    if doc.repaired || doc.crypt.is_some() {
        return rewrite(doc, ch);
    }
    let mut w = W(Vec::with_capacity(doc.d.len() + ch.objs.len() * 256 + 1024));
    w.b(doc.d);
    if !matches!(doc.d.last(), Some(b'\n') | Some(b'\r')) {
        w.s("\n");
    }
    let mut offsets: Vec<(u32, u16, usize)> = Vec::new();
    let mut size = ch.next;
    for (n, (o, data)) in ch.objs {
        let g = gen_of(doc, n);
        offsets.push((n, g, w.0.len()));
        write_obj(&mut w, doc, n, g, &o, data);
    }
    let mut trailer = Dict::default();
    for k in [&b"Root"[..], b"Info", b"ID"] {
        if doc.trailer.has(k) {
            trailer.set(k, doc.trailer.get(k).clone());
        }
    }
    trailer.set(b"Prev", Obj::Int(doc.last_xref as i64));
    if doc.xref_stream {
        // The section as a stream (7.5.8), itself among the objects it lists.
        let me = size;
        size += 1;
        let at = w.0.len();
        offsets.push((me, 0, at));
        offsets.sort_unstable();
        let mut rows = Vec::new();
        let mut index = Vec::new();
        let mut i = 0;
        while i < offsets.len() {
            let start = offsets[i].0;
            let mut j = i;
            while j + 1 < offsets.len() && offsets[j + 1].0 == offsets[j].0 + 1 {
                j += 1;
            }
            index.push(Obj::Int(start as i64));
            index.push(Obj::Int((j - i + 1) as i64));
            for (_, g, o) in &offsets[i..=j] {
                rows.push(1u8);
                rows.extend_from_slice(&(*o as u32).to_be_bytes());
                rows.extend_from_slice(&g.to_be_bytes());
            }
            i = j + 1;
        }
        let mut d = trailer;
        d.set(b"Type", Obj::name("XRef"));
        d.set(b"Size", Obj::Int(size as i64));
        d.set(b"W", Obj::Arr(alloc::vec![Obj::Int(1), Obj::Int(4), Obj::Int(2)]));
        d.set(b"Index", Obj::Arr(index));
        d.set(b"Length", Obj::Int(rows.len() as i64));
        w.i(me as i64).s("0 obj\n").dict_with(&d, &[], &mut |r| r).s("\nstream\n");
        w.b(&rows);
        w.s("\nendstream\nendobj\nstartxref\n").i(at as i64).s("\n%%EOF\n");
        return w.0;
    }
    let at = w.0.len();
    offsets.sort_unstable();
    w.s("xref\n");
    let mut i = 0;
    while i < offsets.len() {
        let mut j = i;
        while j + 1 < offsets.len() && offsets[j + 1].0 == offsets[j].0 + 1 {
            j += 1;
        }
        w.i(offsets[i].0 as i64).i((j - i + 1) as i64);
        w.0.pop();
        w.s("\n");
        for (_, g, o) in &offsets[i..=j] {
            w.s(&alloc::format!("{o:010} {g:05} n\r\n"));
        }
        i = j + 1;
    }
    trailer.set(b"Size", Obj::Int(size as i64));
    w.s("trailer\n").obj(&Obj::Dict(trailer)).s("\nstartxref\n").i(at as i64).s("\n%%EOF\n");
    w.0
}

/// The whole file again, each live object under its own number (objects
/// that were in object streams written plainly), with the changes.
pub fn rewrite(doc: &Doc, mut ch: Changes) -> Vec<u8> {
    let mut w = W(Vec::with_capacity(doc.d.len() + 4096));
    w.b(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n");
    let size = ch.next.max(doc.size());
    let mut offsets = alloc::vec![0usize; size as usize];
    for n in 1..size {
        let (o, data) = match ch.objs.remove(&n) {
            Some(c) => c,
            None => match doc.get(n) {
                Some(o) => ((*o).clone(), None),
                None => continue,
            },
        };
        // (The old sections, object streams and encryption are not carried over.)
        if let Some(d) = o.as_dict() {
            if d.get(b"Type").is(b"XRef") || d.get(b"Type").is(b"ObjStm") {
                continue;
            }
        }
        if doc.trailer.get(b"Encrypt") == &Obj::Ref(n, 0) {
            continue;
        }
        offsets[n as usize] = w.0.len();
        write_obj(&mut w, doc, n, 0, &o, data);
    }
    let at = w.0.len();
    w.s("xref\n0 ").i(size as i64).s("\n0000000000 65535 f\r\n");
    for o in offsets.iter().skip(1) {
        if *o == 0 {
            w.s("0000000000 00001 f\r\n");
        } else {
            w.s(&alloc::format!("{o:010} 00000 n\r\n"));
        }
    }
    let mut trailer = Dict::default();
    for k in [&b"Root"[..], b"Info", b"ID"] {
        if doc.trailer.has(k) {
            trailer.set(k, doc.trailer.get(k).clone());
        }
    }
    trailer.set(b"Size", Obj::Int(size as i64));
    w.s("trailer\n").obj(&Obj::Dict(trailer)).s("\nstartxref\n").i(at as i64).s("\n%%EOF\n");
    w.0
}

/// Which pages: `pages` (numbers from 0) when given, else all. A number
/// beyond the last page is refused.
fn which(j: &J, count: usize, call: &str) -> Result<Vec<usize>> {
    match j.get("pages") {
        J::Null => Ok((0..count).collect()),
        v => {
            let mut out = Vec::new();
            let list: Vec<J> = if v.is_arr() { v.arr().to_vec() } else { alloc::vec![v.clone()] };
            for x in list {
                let Some(n) = x.num() else { return fail("pages are numbers, from 0") };
                if n < 0.0 || n as usize >= count || n != (n as usize) as f64 {
                    let _ = call;
                    return Err(Error(alloc::format!(
                        "there is no page {} (the file has {count}, numbered from 0)",
                        super::obj::fmt_num(n, 2)
                    )));
                }
                out.push(n as usize);
            }
            Ok(out)
        }
    }
}

/// Turns pages by a multiple of 90 degrees, clockwise.
pub fn rotate(doc: &Doc, j: &J) -> Result<Vec<u8>> {
    let angle = j.n("angle", 90.0);
    if angle % 90.0 != 0.0 {
        return fail("a page turns by a multiple of 90 degrees");
    }
    let pages = doc.pages();
    let mut ch = Changes::new(doc);
    for i in which(j, pages.len(), "pdf.rotate")? {
        let p = &pages[i];
        let now = doc.rotate(p);
        let Some(mut d) = ch.dict(doc, &Obj::Ref(p.r.0, p.r.1)) else { continue };
        let turned = (((now + angle as i64) % 360) + 360) % 360;
        d.set(b"Rotate", Obj::Int(turned));
        ch.set(p.r.0, Obj::Dict(d), None);
    }
    Ok(save(doc, ch))
}

/// The matrix from a page as it is shown (y up, from its bottom left) to the page's own space.
fn shown_to_page(doc: &Doc, p: &Page) -> ([f64; 6], f64, f64) {
    let b = doc.page_box(p);
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    match doc.rotate(p) {
        90 => ([0.0, 1.0, -1.0, 0.0, w + b[0], b[1]], h, w),
        180 => ([-1.0, 0.0, 0.0, -1.0, w + b[0], h + b[1]], w, h),
        270 => ([0.0, -1.0, 1.0, 0.0, b[0], h + b[1]], h, w),
        _ => ([1.0, 0.0, 0.0, 1.0, b[0], b[1]], w, h),
    }
}

/// A page's resources as a dictionary of its own, each kind (Font, XObject …) a dictionary too.
fn own_resources(doc: &Doc, ch: &Changes, page: &Dict) -> Dict {
    let mut res = ch.dict(doc, page.get(b"Resources")).unwrap_or_default();
    for k in [&b"Font"[..], b"XObject", b"ExtGState", b"Shading", b"ColorSpace", b"Pattern", b"Properties"] {
        if res.has(k) {
            let d = ch.dict(doc, res.get(k)).unwrap_or_default();
            res.set(k, Obj::Dict(d));
        }
    }
    res
}

/// A page's contents as a list, with what goes under and over them.
fn wrap_contents(page: &Dict, under: Option<u32>, over: Option<u32>, ch: &mut Changes) -> Obj {
    let mut list: Vec<Obj> = Vec::new();
    if let Some(u) = under {
        list.push(Obj::Ref(u, 0));
    }
    // (The page's own contents may leave the state changed: they are put between q and Q.)
    let q = ch.alloc();
    ch.set(q, Obj::Dict(Dict::default()), Some(b"q\n".to_vec()));
    list.push(Obj::Ref(q, 0));
    match page.get(b"Contents") {
        Obj::Arr(xs) => list.extend(xs.iter().cloned()),
        Obj::Null => {}
        o => list.push(o.clone()),
    }
    let close = ch.alloc();
    ch.set(close, Obj::Dict(Dict::default()), Some(b"\nQ\n".to_vec()));
    list.push(Obj::Ref(close, 0));
    if let Some(o) = over {
        list.push(Obj::Ref(o, 0));
    }
    Obj::Arr(list)
}

/// Draws parts on pages that are there: a watermark, a signature, page numbers.
pub fn stamp(doc: &Doc, j: &J, blobs: &[&[u8]]) -> Result<Vec<u8>> {
    let pages = doc.pages();
    let chosen = which(j, pages.len(), "pdf.stamp")?;
    let under = j.b("under", false);
    let parts = j.get("parts").arr();
    let mut ch = Changes::new(doc);
    let count = pages.len();
    // (The first byte string is the file itself.)
    for i in chosen {
        let p = &pages[i];
        let (m, w, h) = shown_to_page(doc, p);
        let (content, res, links, objs) = {
            let mut next = || ch.alloc();
            layout::stamp_content(parts, blobs, (w, h), (i + 1, count), j.get("fonts"), &mut next, "Mo")?
        };
        for (n, o, data) in objs {
            ch.set(n, o, data);
        }
        let mut body = W::default();
        body.s("q\n");
        for v in m {
            body.n(v);
        }
        body.s("cm\n").b(&content).s("Q\n");
        let sn = ch.alloc();
        ch.set(sn, Obj::Dict(Dict::default()), Some(body.0));
        let Some(mut d) = ch.dict(doc, &Obj::Ref(p.r.0, p.r.1)) else { continue };
        // Inherited resources are made the page's own, and the stamp's added.
        let base = Dict(d.0.clone()).with(b"Resources", p.dict.get(b"Resources").clone());
        let mut own = own_resources(doc, &ch, &base);
        for (k, v) in res.0 {
            let mut sub = own.get(&k).as_dict().cloned().unwrap_or_default();
            if let Obj::Dict(add) = v {
                for (name, r) in add.0 {
                    sub.set(&name, r);
                }
            }
            own.set(&k, Obj::Dict(sub));
        }
        d.set(b"Resources", Obj::Dict(own));
        let contents =
            if under { wrap_contents(&d, Some(sn), None, &mut ch) } else { wrap_contents(&d, None, Some(sn), &mut ch) };
        d.set(b"Contents", contents);
        if !links.is_empty() {
            let mut annots: Vec<Obj> = doc.res(d.get(b"Annots")).as_arr().map(|a| a.to_vec()).unwrap_or_default();
            for (action, r) in links {
                let (x0, y0) = (m[0] * r[0] + m[2] * r[1] + m[4], m[1] * r[0] + m[3] * r[1] + m[5]);
                let (x1, y1) = (m[0] * r[2] + m[2] * r[3] + m[4], m[1] * r[2] + m[3] * r[3] + m[5]);
                let rect = [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
                let n = ch.alloc();
                let a = Dict::default()
                    .with(b"Type", Obj::name("Annot"))
                    .with(b"Subtype", Obj::name("Link"))
                    .with(b"Rect", Obj::Arr(rect.iter().map(|v| Obj::num(*v)).collect()))
                    .with(b"Border", Obj::Arr(alloc::vec![Obj::Int(0), Obj::Int(0), Obj::Int(0)]))
                    .with(b"A", Obj::Dict(action));
                ch.set(n, Obj::Dict(a), None);
                annots.push(Obj::Ref(n, 0));
            }
            d.set(b"Annots", Obj::Arr(annots));
        }
        ch.set(p.r.0, Obj::Dict(d), None);
    }
    Ok(save(doc, ch))
}

/// Copies objects from one file into a new one, numbering them anew.
struct Copier<'d, 'a> {
    doc: &'d Doc<'a>,
    map: BTreeMap<u32, u32>,
    todo: Vec<u32>,
    /// The file's pages: one that is not copied is not reached through a link to it.
    pages: Vec<u32>,
}

impl<'d, 'a> Copier<'d, 'a> {
    fn new(doc: &'d Doc<'a>) -> Copier<'d, 'a> {
        Copier { doc, map: BTreeMap::new(), todo: Vec::new(), pages: doc.pages().iter().map(|p| p.r.0).collect() }
    }
    fn num(&mut self, n: u32, pdf: &mut Pdf) -> u32 {
        if let Some(m) = self.map.get(&n) {
            return *m;
        }
        let m = pdf.alloc();
        self.map.insert(n, m);
        self.todo.push(n);
        m
    }
    /// An object with its references renumbered (and what they lead to put on the list).
    fn obj(&mut self, o: &Obj, pdf: &mut Pdf) -> Obj {
        match o {
            Obj::Ref(n, _) => {
                if self.doc.get(*n).is_none() || (self.pages.contains(n) && !self.map.contains_key(n)) {
                    return Obj::Null;
                }
                Obj::Ref(self.num(*n, pdf), 0)
            }
            Obj::Arr(xs) => Obj::Arr(xs.iter().map(|x| self.obj(x, pdf)).collect()),
            Obj::Dict(d) => Obj::Dict(self.dict(d, pdf)),
            Obj::Stream(s) => {
                let data = self.doc.raw(s).to_vec();
                Obj::Stream(super::obj::Stream { dict: self.dict(&s.dict, pdf), data: Data::Own(data) })
            }
            o => o.clone(),
        }
    }
    fn dict(&mut self, d: &Dict, pdf: &mut Pdf) -> Dict {
        let mut out = Dict::default();
        for (k, v) in &d.0 {
            // (A page's parent, and an annotation's page, are given by whoever copies the page.)
            if k == b"Parent" && d.get(b"Type").is(b"Page") {
                continue;
            }
            out.0.push((k.clone(), self.obj(v, pdf)));
        }
        out
    }
    /// Writes every object on the list, and what those reach.
    fn drain(&mut self, pdf: &mut Pdf) {
        while let Some(n) = self.todo.pop() {
            let m = self.map[&n];
            let Some(o) = self.doc.get(n) else {
                pdf.put(m, &Obj::Null);
                continue;
            };
            let copied = self.obj(&o, pdf);
            pdf.put(m, &copied);
        }
    }
}

/// A new file of pages: (file, page) in order. The outlines of the files
/// follow their pages; the first file's metadata is kept; the forms'
/// fields are put together.
fn assemble(docs: &[Doc], picks: &[(usize, usize)], keep_outline: bool) -> Result<Vec<u8>> {
    let mut pdf = Pdf::new();
    let catalog = pdf.alloc();
    let tree = pdf.alloc();
    let mut copiers: Vec<Copier> = docs.iter().map(Copier::new).collect();
    let all_pages: Vec<Vec<Page>> = docs.iter().map(|d| d.pages()).collect();
    let mut kids = Vec::new();
    // Where each (file, page) went: the new page's number.
    let mut placed: Vec<(usize, usize, u32)> = Vec::new();
    // Each page's number first, so that what links to a page that comes along finds it.
    let nums: Vec<u32> = picks.iter().map(|_| pdf.alloc()).collect();
    for (k, &(f, i)) in picks.iter().enumerate() {
        copiers[f].map.entry(all_pages[f][i].r.0).or_insert(nums[k]);
    }
    for (k, &(f, i)) in picks.iter().enumerate() {
        let p = &all_pages[f][i];
        let n = nums[k];
        // A page is copied whole, with what it inherits, under the new tree.
        let mut d = Dict::default();
        for (key, v) in &p.dict.0 {
            if key == b"Parent" {
                continue;
            }
            let v = copiers[f].obj(v, &mut pdf);
            d.0.push((key.clone(), v));
        }
        d.set(b"Parent", Obj::Ref(tree, 0));
        pdf.put(n, &Obj::Dict(d));
        kids.push(Obj::Ref(n, 0));
        placed.push((f, i, n));
    }
    for c in copiers.iter_mut() {
        c.drain(&mut pdf);
    }
    pdf.put(
        tree,
        &Obj::Dict(
            Dict::default()
                .with(b"Type", Obj::name("Pages"))
                .with(b"Kids", Obj::Arr(kids.clone()))
                .with(b"Count", Obj::Int(kids.len() as i64)),
        ),
    );
    let mut cat = Dict::default().with(b"Type", Obj::name("Catalog")).with(b"Pages", Obj::Ref(tree, 0));
    if keep_outline {
        let mut entries: Vec<(String, usize, Obj)> = Vec::new();
        for (f, doc) in docs.iter().enumerate() {
            for (title, page, level) in super::read::outline(doc, &all_pages[f]) {
                let Some(page) = page else { continue };
                if let Some(&(_, _, n)) = placed.iter().find(|e| e.0 == f && e.1 == page) {
                    let dest = Obj::Arr(alloc::vec![Obj::Ref(n, 0), Obj::name("Fit")]);
                    entries.push((title, level, dest));
                }
            }
        }
        if !entries.is_empty() {
            let root = layout::write_outline(&mut pdf, &entries);
            cat.set(b"Outlines", Obj::Ref(root, 0));
        }
    }
    // The forms: every field whose widgets came along.
    let mut fields: Vec<Obj> = Vec::new();
    let mut form = Dict::default();
    for (f, doc) in docs.iter().enumerate() {
        let Some(c) = doc.catalog() else { continue };
        let Some(af) = doc.dict(c.get(b"AcroForm")) else { continue };
        for field in doc.res(af.get(b"Fields")).as_arr().unwrap_or(&[]) {
            if let Obj::Ref(n, _) = field {
                if let Some(m) = copiers[f].map.get(n) {
                    fields.push(Obj::Ref(*m, 0));
                }
            }
        }
        for k in [&b"DA"[..], b"NeedAppearances"] {
            if !form.has(k) && af.has(k) {
                form.set(k, doc.res(af.get(k)));
            }
        }
        if !form.has(b"DR") && af.has(b"DR") {
            let dr = doc.res(af.get(b"DR"));
            let dr = copiers[f].obj(&dr, &mut pdf);
            copiers[f].drain(&mut pdf);
            form.set(b"DR", dr);
        }
    }
    if !fields.is_empty() {
        form.set(b"Fields", Obj::Arr(fields));
        cat.set(b"AcroForm", Obj::Dict(form));
    }
    let mut trailer = Dict::default().with(b"Root", Obj::Ref(catalog, 0));
    if let Some(first) = docs.first() {
        if let Some(info) = first.dict(first.trailer.get(b"Info")) {
            let n = pdf.alloc();
            let mut c = Copier::new(first);
            let info = c.dict(&info, &mut pdf);
            c.drain(&mut pdf);
            pdf.put(n, &Obj::Dict(info.with(b"Producer", Obj::str(b"Mote"))));
            trailer.set(b"Info", Obj::Ref(n, 0));
        }
        if let Some(c) = first.catalog() {
            if let Some(l) = c.get(b"Lang").as_str() {
                cat.set(b"Lang", Obj::str(l));
            }
        }
    }
    pdf.put(catalog, &Obj::Dict(cat));
    let seed = pdf.out.0.len().min(4096);
    let id = super::write::file_id(&pdf.out.0[pdf.out.0.len() - seed..]);
    Ok(pdf.finish(trailer.with(b"ID", id)))
}

/// Files one after another.
pub fn merge(docs: &[Doc], _j: &J) -> Result<Vec<u8>> {
    if docs.is_empty() {
        return fail("pdf.merge takes a list of PDF files");
    }
    let mut picks = Vec::new();
    for (f, d) in docs.iter().enumerate() {
        for i in 0..d.pages().len() {
            picks.push((f, i));
        }
    }
    assemble(docs, &picks, true)
}

/// Some of a file's pages, in the order given (a page may come more than once).
pub fn pages(doc: &Doc, j: &J) -> Result<Vec<u8>> {
    let count = doc.pages().len();
    if !j.has("pages") {
        return fail("pdf.pages takes the file and the pages to keep, in order: pdf.pages(b, [2, 0, 1])");
    }
    let list = which(j, count, "pdf.pages")?;
    if list.is_empty() {
        return fail("pdf.pages: a file must keep one page at least");
    }
    let picks: Vec<(usize, usize)> = list.into_iter().map(|i| (0, i)).collect();
    assemble(core::slice::from_ref(doc), &picks, true)
}
