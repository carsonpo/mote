//! The pdf battery's own tests, run natively (`cargo test` in compiler/,
//! which compiles this module): files made by the writer and read back by
//! the reader, and small files written here byte by byte for what a writer
//! of our own would never make (damaged sections, streams of sections,
//! object streams, updates, the odd filters).
//!
//! With MOTE_PDF_OUT set to a folder, the files made are left there, for a
//! real reader to be asked about them (tests/fixtures/pdf/check.swift).

use super::file::Doc;
use super::json::{self, J};
use alloc::string::String;
use alloc::vec::Vec;

/// A call's input from JSON text and byte strings.
fn input(j: &str, blobs: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(j.len() as u32).to_le_bytes());
    out.extend_from_slice(j.as_bytes());
    out.extend_from_slice(&(blobs.len() as u32).to_le_bytes());
    for b in blobs {
        out.extend_from_slice(&(b.len() as u32).to_le_bytes());
        out.extend_from_slice(b);
    }
    out
}

/// A call's answer: its JSON and its byte strings.
fn answer(d: &[u8]) -> (J, Vec<Vec<u8>>) {
    let word = |at: usize| u32::from_le_bytes(d[at..at + 4].try_into().unwrap()) as usize;
    let count = word(d.len() - 4);
    let jlen = word(d.len() - 8);
    let lens: Vec<usize> = (0..count).map(|i| word(d.len() - 8 - 4 * (count - i))).collect();
    let jat = d.len() - 8 - 4 * count - jlen;
    let j = json::parse(&d[jat..jat + jlen]).expect("the answer's JSON");
    let mut at = 0;
    let mut blobs = Vec::new();
    for l in lens {
        blobs.push(d[at..at + l].to_vec());
        at += l;
    }
    (j, blobs)
}

fn call(op: u32, j: &str, blobs: &[&[u8]]) -> Result<(J, Vec<Vec<u8>>), String> {
    super::call(op, &input(j, blobs)).map(|d| answer(&d)).map_err(|e| e.0)
}

fn keep(name: &str, data: &[u8]) {
    if let Ok(dir) = std::env::var("MOTE_PDF_OUT") {
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(std::path::Path::new(&dir).join(name), data).unwrap();
    }
}

fn make(parts: &str, options: &str) -> Vec<u8> {
    let j = alloc::format!("{{\"parts\":{parts},\"options\":{options},\"now\":1795000000000}}");
    let (_, mut b) = call(0, &j, &[]).unwrap_or_else(|e| panic!("make: {e}"));
    b.remove(0)
}

fn texts(pdf: &[u8]) -> Vec<String> {
    let (j, _) = call(3, "{}", &[pdf]).unwrap();
    j.arr().iter().map(|t| String::from(t.str().unwrap())).collect()
}

#[test]
fn numbers_are_written_plainly() {
    use super::obj::fmt_num;
    assert_eq!(fmt_num(1.0, 3), "1");
    assert_eq!(fmt_num(-0.0001, 3), "0");
    assert_eq!(fmt_num(12.3456, 3), "12.346");
    assert_eq!(fmt_num(-7.5, 3), "-7.5");
    assert_eq!(fmt_num(0.05, 2), "0.05");
    assert_eq!(fmt_num(595.2756, 3), "595.276");
}

#[test]
fn objects_read_and_write() {
    use super::obj::{parse, Obj, W};
    let o = parse(b"<< /Type /Page /Kids [1 0 R 2 0 R] /N 3.5 /S (a\\(b\\)\\101) /H <48 49> /E#20x true >>").unwrap();
    let d = o.as_dict().unwrap();
    assert!(d.get(b"Type").is(b"Page"));
    assert_eq!(d.get(b"Kids").as_arr().unwrap()[1], Obj::Ref(2, 0));
    assert_eq!(d.get(b"N").as_num(), Some(3.5));
    assert_eq!(d.get(b"S").as_str(), Some(&b"a(b)A"[..]));
    assert_eq!(d.get(b"H").as_str(), Some(&b"HI"[..]));
    assert_eq!(d.get(b"E x"), &Obj::Bool(true));
    let mut w = W::default();
    w.obj(&o);
    let again = parse(&w.0).unwrap();
    assert_eq!(again, o);
}

#[test]
fn filters_decode() {
    use super::filter;
    assert_eq!(filter::ascii_hex(b"48 65 6c6C6f>"), b"Hello");
    assert_eq!(filter::ascii85(b"87cURD]i,\"Ebo80~>"), b"Hello World!");
    assert_eq!(filter::ascii85(b"z~>"), [0, 0, 0, 0]);
    assert_eq!(filter::run_length(&[2, b'a', b'b', b'c', 254, b'x', 128]), b"abcxxx");
    // LZW, as the specification's example (7.4.4.2) has it: 45 45 45 45 45 65 45 45 45 66.
    let lzw = [0x80, 0x0b, 0x60, 0x50, 0x22, 0x0c, 0x0c, 0x85, 0x01];
    assert_eq!(filter::lzw(&lzw, true), [45, 45, 45, 45, 45, 65, 45, 45, 45, 66]);
}

#[test]
fn a_document_is_made_and_read_back() {
    let pdf = make(
        r##"[{"pdf":"heading","text":"Invoice 42"},
            {"pdf":"text","text":"Billed to Ada Lovelace, 12 Analytical Row. Thank you for your custom."},
            {"pdf":"table","rows":[["Item","Qty","Price"],["Brass gears",3,"€12.00"],["Punched cards","100","€4.50"]],"align":["left","right","right"]},
            {"pdf":"text","text":"Total: €40.50","align":"right","bold":true}]"##,
        r#"{"title":"Invoice 42","author":"Mote","size":"A4","footer":[{"pdf":"text","text":"Page {page} of {pages}","align":"center","size":9}]}"#,
    );
    keep("invoice.pdf", &pdf);
    assert!(pdf.starts_with(b"%PDF-1.7"));
    let doc = Doc::open(&pdf).unwrap();
    assert!(!doc.repaired, "the writer's own file needed repair");
    assert_eq!(doc.pages().len(), 1);
    let (info, _) = call(2, "{}", &[&pdf]).unwrap();
    assert_eq!(info.get("title").str(), Some("Invoice 42"));
    assert_eq!(info.get("author").str(), Some("Mote"));
    assert_eq!(info.get("outline").arr().len(), 1);
    let p = &info.get("pages").arr()[0];
    assert_eq!(p.n("width", 0.0).round(), 595.0);
    let t = texts(&pdf);
    assert!(t[0].contains("Invoice 42"), "{:?}", t[0]);
    assert!(t[0].contains("Billed to Ada Lovelace"), "{:?}", t[0]);
    assert!(t[0].contains("Brass gears 3 €12.00"), "{:?}", t[0]);
    assert!(t[0].contains("Total: €40.50"), "{:?}", t[0]);
    assert!(t[0].contains("Page 1 of 1"), "{:?}", t[0]);
}

#[test]
fn long_text_flows_onto_new_pages() {
    let para = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. ";
    let mut parts = String::from("[");
    for i in 0..60 {
        if i > 0 {
            parts.push(',');
        }
        parts.push_str(&alloc::format!(
            "{{\"pdf\":\"text\",\"text\":\"{i}: {}\",\"align\":\"justify\"}}",
            para.repeat(2)
        ));
    }
    parts.push(']');
    let pdf = make(&parts, r#"{"size":"letter","header":[{"pdf":"text","text":"Report","align":"right"}]}"#);
    keep("long.pdf", &pdf);
    let doc = Doc::open(&pdf).unwrap();
    let n = doc.pages().len();
    assert!(n >= 4, "{n} pages");
    let t = texts(&pdf);
    assert!(t[n - 1].contains("59:"));
    assert!(t.iter().all(|p| p.starts_with("Report")), "{:?}", &t[1][..40]);
}

#[test]
fn words_have_places() {
    let pdf = make(r#"[{"pdf":"text","text":"Hello there","at":[100,200],"size":20}]"#, r#"{"size":[400,400]}"#);
    let (j, _) = call(4, "{}", &[&pdf]).unwrap();
    let ws = j.arr();
    assert_eq!(ws.len(), 2);
    assert_eq!(ws[0].s("text", ""), "Hello");
    let (x, y) = (ws[0].n("x", 0.0), ws[0].n("y", 0.0));
    assert!((x - 100.0).abs() < 0.5, "x {x}");
    // The top of the box: a little below 200, where the line's top is.
    assert!(y > 195.0 && y < 210.0, "y {y}");
    let w = ws[0].n("width", 0.0);
    // Helvetica "Hello" at 20: 722 + 556 + 222 + 222 + 556 = 2278 → 45.56.
    assert!((w - 45.56).abs() < 0.2, "width {w}");
}

#[test]
fn drawing_and_pictures() {
    // A PNG of 2×2, made here, and a JPEG's header (the reader passes a JPEG through).
    let px = [255u8, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 255, 255, 255, 0];
    let png = super::image::png(2, 2, 4, &px);
    let opaque = super::image::png(2, 2, 3, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    let j = alloc::format!(
        r##"{{"parts":[
            {{"pdf":"rect","x":50,"y":50,"width":100,"height":60,"fill":"#ffcc00","stroke":"#333","lineWidth":2,"radius":8}},
            {{"pdf":"line","x1":50,"y1":150,"x2":250,"y2":150,"dash":[4,2]}},
            {{"pdf":"circle","x":300,"y":100,"r":30,"gradient":{{"colors":["#f00","#00f"],"angle":90}}}},
            {{"pdf":"path","d":"M 20 300 C 60 250 120 350 160 300 A 40 20 0 0 1 240 300 Z","fill":"#0a0","opacity":0.5}},
            {{"pdf":"group","translate":[300,300],"rotate":30,"clip":[0,0,80,40],"parts":[{{"pdf":"rect","x":0,"y":0,"width":100,"height":100,"fill":"#09f"}}]}},
            {{"pdf":"image","src":{{"width":2,"height":2,"data":{{"$":0}}}},"at":[50,400],"width":40}},
            {{"pdf":"image","src":{{"$":1}},"at":[100,400],"width":40}},
            {{"pdf":"text","text":"a link","at":[50,500],"link":"https://example.com/"}}
        ],"options":{{"size":[400,600]}}}}"##
    );
    let (_, b) = call(0, &j, &[&px, &opaque]).unwrap();
    keep("drawing.pdf", &b[0]);
    let doc = Doc::open(&b[0]).unwrap();
    let pages = doc.pages();
    assert_eq!(pages.len(), 1);
    let annots = doc.res(pages[0].dict.get(b"Annots"));
    assert_eq!(annots.as_arr().map(|a| a.len()), Some(1));
    let (imgs, files) = call(5, "{}", &[&b[0]]).unwrap();
    assert_eq!(imgs.arr().len(), 2);
    assert_eq!(imgs.arr()[0].s("format", ""), "png");
    // The first came out with its alpha: a PNG of RGBA.
    assert_eq!(files[0][25], 6);
    let place = imgs.arr()[0].get("place");
    assert!((place.n("x", 0.0) - 50.0).abs() < 0.01 && (place.n("y", 0.0) - 400.0).abs() < 0.01);
    let _ = png;
}

#[test]
fn a_damaged_file_is_repaired() {
    // A file whose cross-reference offsets are all wrong, and whose startxref points nowhere.
    let body = b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >> endobj\n4 0 obj << /Length 999 >> stream\nBT /F1 12 Tf 10 50 Td (Found again) Tj ET\nendstream endobj\nxref\n0 5\n0000000000 65535 f \n0000000100 00000 n \n0000000200 00000 n \n0000000300 00000 n \n0000000400 00000 n \ntrailer << /Size 5 /Root 1 0 R >>\nstartxref\n99999\n%%EOF\n";
    let doc = Doc::open(body).unwrap();
    assert!(doc.repaired);
    assert_eq!(doc.pages().len(), 1);
    assert_eq!(texts(body)[0], "Found again");
}

#[test]
fn sections_as_streams_and_objects_in_streams() {
    // Objects 2 and 3 are in an object stream (object 5); the section is a stream (object 6).
    let (a, b) = (
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >> ",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R >>",
    );
    let head = alloc::format!("2 0 3 {} ", a.len());
    let objs = alloc::format!("{head}{a}{b}");
    let objs = objs.as_bytes();
    let first = head.len();
    let mut f = Vec::new();
    f.extend_from_slice(b"%PDF-1.5\n");
    let o1 = f.len();
    f.extend_from_slice(b"1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n");
    let o4 = f.len();
    let content = b"BT /F1 10 Tf 20 20 Td (x) Tj ET";
    f.extend_from_slice(alloc::format!("4 0 obj << /Length {} >> stream\n", content.len()).as_bytes());
    f.extend_from_slice(content);
    f.extend_from_slice(b"\nendstream endobj\n");
    let packed = super::flate::zlib(objs, 6);
    let o5 = f.len();
    f.extend_from_slice(
        alloc::format!(
            "5 0 obj << /Type /ObjStm /N 2 /First {first} /Filter /FlateDecode /Length {} >> stream\n",
            packed.len()
        )
        .as_bytes(),
    );
    f.extend_from_slice(&packed);
    f.extend_from_slice(b"\nendstream endobj\n");
    let o6 = f.len();
    // Rows: type, offset (4 bytes), generation or index (2 bytes); predicted as PNG's Up rows.
    let rows: Vec<[u8; 7]> = [
        (0u8, 0u32, 65535u16),
        (1, o1 as u32, 0),
        (2, 5, 0),
        (2, 5, 1),
        (1, o4 as u32, 0),
        (1, o5 as u32, 0),
        (1, o6 as u32, 0),
    ]
    .iter()
    .map(|(t, o, g)| {
        let mut r = [0u8; 7];
        r[0] = *t;
        r[1..5].copy_from_slice(&o.to_be_bytes());
        r[5..7].copy_from_slice(&g.to_be_bytes());
        r
    })
    .collect();
    let mut raw = Vec::new();
    let mut prev = [0u8; 7];
    for r in &rows {
        raw.push(2);
        for k in 0..7 {
            raw.push(r[k].wrapping_sub(prev[k]));
        }
        prev = *r;
    }
    let z = super::flate::zlib(&raw, 6);
    f.extend_from_slice(alloc::format!("6 0 obj << /Type /XRef /Size 7 /W [1 4 2] /Root 1 0 R /Filter /FlateDecode /DecodeParms << /Predictor 12 /Columns 7 >> /Length {} >> stream\n", z.len()).as_bytes());
    f.extend_from_slice(&z);
    f.extend_from_slice(alloc::format!("\nendstream endobj\nstartxref\n{o6}\n%%EOF\n").as_bytes());
    let doc = Doc::open(&f).unwrap();
    assert!(!doc.repaired);
    assert!(doc.xref_stream);
    let pages = doc.pages();
    assert_eq!(pages.len(), 1);
    assert_eq!(doc.page_box(&pages[0]), [0.0, 0.0, 300.0, 300.0]);
    // Turning its page is an update with a stream of its own, which reads back.
    let turned = super::edit::rotate(&doc, &json::parse(br#"{"angle":90}"#).unwrap()).unwrap();
    let again = Doc::open(&turned).unwrap();
    assert!(!again.repaired);
    assert_eq!(again.rotate(&again.pages()[0]), 90);
}

#[test]
fn an_update_is_read_through() {
    let pdf = make(r#"[{"pdf":"text","text":"First"}]"#, "{}");
    let doc = Doc::open(&pdf).unwrap();
    let turned = super::edit::rotate(&doc, &json::parse(br#"{"angle":-90}"#).unwrap()).unwrap();
    assert!(turned.starts_with(&pdf), "an update keeps the file as it was");
    let again = Doc::open(&turned).unwrap();
    assert!(!again.repaired);
    assert_eq!(again.rotate(&again.pages()[0]), 270);
    let (info, _) = call(2, "{}", &[&turned]).unwrap();
    let p = &info.get("pages").arr()[0];
    assert!(p.n("width", 0.0) > p.n("height", 0.0));
}

#[test]
fn merge_pick_and_stamp() {
    let a = make(r#"[{"pdf":"heading","text":"A one"},{"pdf":"page"},{"pdf":"heading","text":"A two"}]"#, "{}");
    let b = make(r#"[{"pdf":"heading","text":"B one"}]"#, r#"{"size":"letter"}"#);
    let (_, m) = call(9, "{}", &[&a, &b]).unwrap();
    keep("merged.pdf", &m[0]);
    let t = texts(&m[0]);
    assert_eq!(t, ["A one", "A two", "B one"]);
    let (info, _) = call(2, "{}", &[&m[0]]).unwrap();
    let titles: Vec<&str> = info.get("outline").arr().iter().map(|o| o.s("title", "")).collect();
    assert_eq!(titles, ["A one", "A two", "B one"]);
    assert_eq!(info.get("outline").arr()[2].n("page", -1.0), 2.0);
    let (_, picked) = call(10, r#"{"pages":[2,0]}"#, &[&m[0]]).unwrap();
    assert_eq!(texts(&picked[0]), ["B one", "A one"]);
    let bad = call(10, r#"{"pages":[7]}"#, &[&m[0]]).unwrap_err();
    assert!(bad.contains("no page 7"), "{bad}");
    let (_, stamped) = call(12, r##"{"parts":[{"pdf":"text","text":"DRAFT {page}/{pages}","at":[100,300],"size":40,"color":"#c00","opacity":0.3,"rotate":-30}]}"##, &[&m[0]]).unwrap();
    keep("stamped.pdf", &stamped[0]);
    let t = texts(&stamped[0]);
    assert!(t[1].contains("DRAFT 2/3"), "{:?}", t);
    assert!(stamped[0].starts_with(&m[0]));
}

/// A form made by hand: a text field, a check box, radio buttons and a combo box.
fn form_pdf() -> Vec<u8> {
    let mut f = Vec::new();
    let mut offs = Vec::new();
    let mut obj = |f: &mut Vec<u8>, n: usize, body: &str| {
        while offs.len() < n {
            offs.push(0);
        }
        offs[n - 1] = f.len();
        f.extend_from_slice(alloc::format!("{n} 0 obj\n{body}\nendobj\n").as_bytes());
    };
    f.extend_from_slice(b"%PDF-1.7\n");
    obj(&mut f, 1, "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 6 0 R 9 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 10 0 R >> >> >> >>");
    obj(&mut f, 2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    obj(&mut f, 3, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Annots [4 0 R 5 0 R 7 0 R 8 0 R 9 0 R] /Contents 13 0 R /Resources << >> >>");
    obj(&mut f, 4, "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Name) /Rect [50 300 250 324] /P 3 0 R /DA (/Helv 12 Tf 0 0 1 rg) /MK << /BC [0] >> >>");
    obj(&mut f, 5, "<< /Type /Annot /Subtype /Widget /FT /Btn /T (Agree) /Rect [50 250 70 270] /V /Off /AS /Off /AP << /N << /Yes 11 0 R /Off 12 0 R >> >> >>");
    obj(&mut f, 6, "<< /FT /Btn /Ff 49152 /T (Size) /V /Off /Kids [7 0 R 8 0 R] >>");
    obj(&mut f, 7, "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [50 200 70 220] /AS /Off /AP << /N << /S 11 0 R /Off 12 0 R >> >> >>");
    obj(&mut f, 8, "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [80 200 100 220] /AS /Off /AP << /N << /M 11 0 R /Off 12 0 R >> >> >>");
    obj(&mut f, 9, "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 131072 /T (Colour) /Opt [(Red) (Green) [(b) (Blue)]] /Rect [50 150 200 170] /DA (/Helv 10 Tf 0 g) >>");
    obj(&mut f, 10, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
    obj(
        &mut f,
        11,
        "<< /Type /XObject /Subtype /Form /BBox [0 0 20 20] /Length 22 >>\nstream\n0 g 4 4 12 12 re f\n\nendstream",
    );
    obj(&mut f, 12, "<< /Type /XObject /Subtype /Form /BBox [0 0 20 20] /Length 0 >>\nstream\n\nendstream");
    obj(&mut f, 13, "<< /Length 44 >>\nstream\nBT /F1 1 Tf ET 0 0 1 RG 40 140 300 200 re S\nendstream");
    let at = f.len();
    f.extend_from_slice(alloc::format!("xref\n0 {}\n0000000000 65535 f\r\n", offs.len() + 1).as_bytes());
    for o in &offs {
        f.extend_from_slice(alloc::format!("{o:010} 00000 n\r\n").as_bytes());
    }
    f.extend_from_slice(
        alloc::format!("trailer << /Size {} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n", offs.len() + 1).as_bytes(),
    );
    f
}

#[test]
fn a_form_is_read_filled_and_flattened() {
    let form = form_pdf();
    keep("form.pdf", &form);
    let (fields, _) = call(6, "{}", &[&form]).unwrap();
    let names: Vec<&str> = fields.arr().iter().map(|f| f.s("name", "")).collect();
    assert_eq!(names, ["Name", "Agree", "Size", "Colour"]);
    let kinds: Vec<&str> = fields.arr().iter().map(|f| f.s("kind", "")).collect();
    assert_eq!(kinds, ["text", "check", "radio", "choice"]);
    let size = &fields.arr()[2];
    let opts: Vec<&str> = size.get("options").arr().iter().map(|o| o.str().unwrap()).collect();
    assert_eq!(opts, ["S", "M"]);
    assert_eq!(fields.arr()[0].n("page", -1.0), 0.0);
    let (_, filled) =
        call(7, r#"{"values":{"Name":"Ada Lovelace","Agree":true,"Size":"M","Colour":"Blue"}}"#, &[&form]).unwrap();
    keep("filled.pdf", &filled[0]);
    assert!(filled[0].starts_with(&form));
    let (after, _) = call(6, "{}", &[&filled[0]]).unwrap();
    let values: Vec<&str> = after.arr().iter().map(|f| f.s("value", "")).collect();
    assert_eq!(values, ["Ada Lovelace", "Yes", "M", "b"]);
    assert_eq!(after.arr()[1].get("checked"), &J::Bool(true));
    // The look made for the text field holds the text.
    assert!(texts(&filled[0])[0].is_empty(), "a widget's look is not the page's text until flattened");
    let wrong = call(7, r#"{"values":{"Nmae":"x"}}"#, &[&form]).unwrap_err();
    assert!(wrong.contains("no field `Nmae`") && wrong.contains("Name"), "{wrong}");
    let wrong = call(7, r#"{"values":{"Size":"XL"}}"#, &[&form]).unwrap_err();
    assert!(wrong.contains("S, M"), "{wrong}");
    let (_, flat) = call(7, r#"{"values":{"Name":"Ada Lovelace","Agree":true},"flatten":true}"#, &[&form]).unwrap();
    keep("flat.pdf", &flat[0]);
    let (gone, _) = call(6, "{}", &[&flat[0]]).unwrap();
    assert!(gone.arr().is_empty());
    assert!(texts(&flat[0])[0].contains("Ada Lovelace"), "{:?}", texts(&flat[0]));
}

#[test]
fn an_encrypted_file_is_refused_with_a_sentence() {
    let pdf = b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [] /Count 0 >> endobj\n3 0 obj << /Filter /Standard /V 1 /R 2 /O (x) /U (y) /P -4 >> endobj\nxref\n0 4\n0000000000 65535 f \n0000000009 00000 n \n0000000058 00000 n \n0000000111 00000 n \ntrailer << /Size 4 /Root 1 0 R /Encrypt 3 0 R >>\nstartxref\n178\n%%EOF\n";
    let e = call(2, "{}", &[pdf]).unwrap_err();
    assert!(e.contains("encrypted"), "{e}");
    let e = call(2, "{}", &[b"hello"]).unwrap_err();
    assert!(e.contains("not a PDF"), "{e}");
}

#[test]
fn measuring_and_wrapping() {
    let (j, _) = call(1, r#"{"text":"Hello world, again","size":10,"width":60}"#, &[]).unwrap();
    let w = j.n("width", 0.0);
    assert!(w > 70.0 && w < 90.0, "{w}");
    let lines: Vec<&str> = j.get("lines").arr().iter().map(|l| l.s("text", "")).collect();
    assert_eq!(lines, ["Hello world,", "again"]);
    let e = call(1, r#"{"text":"x","font":"Comic"}"#, &[]).unwrap_err();
    assert!(e.contains("no font `Comic`"), "{e}");
}

#[test]
fn simple_fonts_read_through_their_encodings() {
    // Differences that name glyphs, and a ToUnicode map over a font's codes.
    let content = b"BT /F1 12 Tf 10 80 Td <0102> Tj ET BT /F2 12 Tf 10 50 Td <41> Tj ET";
    let cmap = b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap 1 begincodespacerange <00> <FF> endcodespacerange 1 beginbfchar <41> <00DF> endbfchar endcmap end end";
    let mut f = Vec::new();
    f.extend_from_slice(b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n");
    f.extend_from_slice(b"3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >> endobj\n");
    f.extend_from_slice(alloc::format!("4 0 obj << /Length {} >> stream\n", content.len()).as_bytes());
    f.extend_from_slice(content);
    f.extend_from_slice(b"\nendstream endobj\n5 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding << /Differences [1 /Scaron /uni20AC] >> >> endobj\n");
    f.extend_from_slice(alloc::format!("6 0 obj << /Type /Font /Subtype /Type1 /BaseFont /X /ToUnicode 7 0 R >> endobj\n7 0 obj << /Length {} >> stream\n", cmap.len()).as_bytes());
    f.extend_from_slice(cmap);
    f.extend_from_slice(b"\nendstream endobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    assert_eq!(texts(&f)[0], "Š€\nß");
}

#[test]
fn the_ciphers_meet_their_test_vectors() {
    use super::crypt::*;
    let hex = |b: &[u8]| b.iter().map(|c| alloc::format!("{c:02x}")).collect::<String>();
    assert_eq!(hex(&md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(hex(&md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
    assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(hex(&sha512(b"abc", false)), "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f");
    assert_eq!(
        hex(&sha512(b"abc", true)),
        "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7"
    );
    assert_eq!(hex(&rc4(b"Key", b"Plaintext")), "bbf316e8d940af0ad3");
    // FIPS 197, appendix C: AES-128 and AES-256.
    let plain: [u8; 16] = core::array::from_fn(|i| (i * 0x11) as u8);
    for (key_len, want) in [(16, "69c4e0d86a7b0430d8cdb78070b4c55a"), (32, "8ea2b7ca516745bfeafc49904b496089")] {
        let key: Vec<u8> = (0..key_len as u8).collect();
        let aes = Aes::new(&key);
        let mut b = plain;
        aes.encrypt(&mut b);
        assert_eq!(hex(&b), want);
        aes.decrypt(&mut b);
        assert_eq!(b, plain);
    }
}

/// A file encrypted as Acrobat does when only its owner has a password: RC4
/// (revision 3) or AES-128 (revision 4), the user password empty.
fn encrypted(aes: bool) -> Vec<u8> {
    use super::crypt::*;
    let pad: [u8; 32] = [
        0x28, 0xbf, 0x4e, 0x5e, 0x4e, 0x75, 0x8a, 0x41, 0x64, 0x00, 0x4e, 0x56, 0xff, 0xfa, 0x01, 0x08, 0x2e, 0x2e,
        0x00, 0xb6, 0xd0, 0x68, 0x3e, 0x80, 0x2f, 0x0c, 0xa9, 0xfe, 0x64, 0x53, 0x69, 0x7a,
    ];
    let id = b"0123456789abcdef".to_vec();
    let p: i32 = -3904;
    // O (algorithm 3), with an owner password of "owner".
    let mut owner = b"owner".to_vec();
    owner.extend_from_slice(&pad[..27]);
    let mut ok = md5(&owner).to_vec();
    for _ in 0..50 {
        ok = md5(&ok).to_vec();
    }
    let mut o = rc4(&ok, &pad);
    for i in 1..=19u8 {
        let k: Vec<u8> = ok.iter().map(|b| b ^ i).collect();
        o = rc4(&k, &o);
    }
    // The file's key (algorithm 2), and U (algorithm 5).
    let mut input = pad.to_vec();
    input.extend_from_slice(&o);
    input.extend_from_slice(&p.to_le_bytes());
    input.extend_from_slice(&id);
    let mut key = md5(&input).to_vec();
    for _ in 0..50 {
        key = md5(&key).to_vec();
    }
    let mut h = pad.to_vec();
    h.extend_from_slice(&id);
    let mut u = rc4(&key, &md5(&h));
    for i in 1..=19u8 {
        let k: Vec<u8> = key.iter().map(|b| b ^ i).collect();
        u = rc4(&k, &u);
    }
    u.extend_from_slice(&[0; 16]);
    let seal = |data: &[u8], n: u32| -> Vec<u8> {
        let mut k = key.clone();
        k.extend_from_slice(&n.to_le_bytes()[..3]);
        k.extend_from_slice(&[0, 0]);
        if aes {
            k.extend_from_slice(b"sAlT");
            let ok = md5(&k);
            let mut padded = data.to_vec();
            let n = 16 - padded.len() % 16;
            padded.extend(core::iter::repeat_n(n as u8, n));
            let iv = [7u8; 16];
            let mut out = iv.to_vec();
            out.extend(Aes::new(&ok).cbc_encrypt(&iv, &padded));
            out
        } else {
            rc4(&md5(&k), data)
        }
    };
    let hexs = |b: &[u8]| b.iter().map(|c| alloc::format!("{c:02X}")).collect::<String>();
    let content = seal(b"BT /F1 12 Tf 10 50 Td (Opened without a password) Tj ET", 4);
    let title = seal(b"Sealed", 6);
    let mut f = Vec::new();
    let mut at = Vec::new();
    let mut put = |f: &mut Vec<u8>, body: Vec<u8>| {
        at.push(f.len());
        f.extend_from_slice(&body);
    };
    f.extend_from_slice(b"%PDF-1.6\n");
    put(&mut f, b"1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n".to_vec());
    put(&mut f, b"2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n".to_vec());
    put(&mut f, b"3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 100] /Contents 4 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >> endobj\n".to_vec());
    let mut s4 = alloc::format!("4 0 obj << /Length {} >> stream\n", content.len()).into_bytes();
    s4.extend_from_slice(&content);
    s4.extend_from_slice(b"\nendstream endobj\n");
    put(&mut f, s4);
    let filters = if aes {
        "/V 4 /R 4 /Length 128 /CF << /StdCF << /CFM /AESV2 /Length 16 >> >> /StmF /StdCF /StrF /StdCF"
    } else {
        "/V 2 /R 3 /Length 128"
    };
    put(
        &mut f,
        alloc::format!("5 0 obj << /Filter /Standard {filters} /O <{}> /U <{}> /P {p} >> endobj\n", hexs(&o), hexs(&u))
            .into_bytes(),
    );
    put(&mut f, alloc::format!("6 0 obj << /Title <{}> >> endobj\n", hexs(&title)).into_bytes());
    let x = f.len();
    f.extend_from_slice(b"xref\n0 7\n0000000000 65535 f\r\n");
    for o in &at {
        f.extend_from_slice(alloc::format!("{o:010} 00000 n\r\n").as_bytes());
    }
    f.extend_from_slice(
        alloc::format!(
            "trailer << /Size 7 /Root 1 0 R /Info 6 0 R /Encrypt 5 0 R /ID [<{0}> <{0}>] >>\nstartxref\n{x}\n%%EOF\n",
            hexs(&id)
        )
        .as_bytes(),
    );
    f
}

#[test]
fn a_file_that_opens_without_a_password_is_read() {
    for aes in [false, true] {
        let f = encrypted(aes);
        keep(if aes { "aes.pdf" } else { "rc4.pdf" }, &f);
        let (info, _) = call(2, "{}", &[&f]).unwrap();
        assert_eq!(info.get("title").str(), Some("Sealed"), "aes {aes}");
        assert_eq!(info.get("encrypted"), &J::Bool(true));
        assert_eq!(texts(&f)[0], "Opened without a password", "aes {aes}");
        // What is written from it is not encrypted, and reads the same.
        let (_, turned) = call(11, r#"{"angle":90}"#, &[&f]).unwrap();
        let (info, _) = call(2, "{}", &[&turned[0]]).unwrap();
        assert_eq!(info.get("encrypted"), &J::Bool(false));
        assert_eq!(info.get("title").str(), Some("Sealed"));
        assert_eq!(texts(&turned[0])[0], "Opened without a password");
    }
}
