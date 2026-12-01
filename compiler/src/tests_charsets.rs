//! The legacy multi-byte character sets: the charsets battery's decoders (batteries/charsets/
//! core.rs, compiled here natively) on the standard's own cases, and where a build carries the
//! battery (build.rs, lazy.rs). tests/all.sh real_charsets holds it to every pointer of every
//! index and to the browser.
use crate::build::{batteries, compile, Mode, Output};
use crate::charsets_core::*;

/// The indexes, written out once for every test.
fn decoded(encoding: u32, input: &[u8]) -> Vec<u32> {
    static TABLES: std::sync::OnceLock<[Vec<u32>; 5]> = std::sync::OnceLock::new();
    let t = TABLES.get_or_init(|| {
        let one = |runs: &[u8], size: usize| {
            let mut v = vec![0u32; size];
            expand(runs, &mut v);
            v
        };
        [
            one(&JIS0208, JIS0208_SIZE),
            one(&JIS0212, JIS0212_SIZE),
            one(&GB18030, GB18030_SIZE),
            one(&BIG5, BIG5_SIZE),
            one(&EUC_KR, EUC_KR_SIZE),
        ]
    });
    let ix = Indexes { jis0208: &t[0], jis0212: &t[1], gb18030: &t[2], big5: &t[3], euc_kr: &t[4] };
    let mut out = Vec::new();
    decode(encoding, input, &ix, &mut |c| out.push(c));
    out
}

const R: u32 = 0xFFFD;

#[test]
fn the_indexes_are_written_out_whole() {
    // Pointers, first and last, as the index files have them.
    let d = |enc, b: &[u8]| decoded(enc, b);
    assert_eq!(d(EUC_JP, &[0xA1, 0xA1]), [0x3000], "jis0208 pointer 0");
    assert_eq!(d(SHIFT_JIS, &[0xFC, 0x4B]), [0x9ED1], "jis0208's last pointer, 11103");
    assert_eq!(d(EUC_JP, &[0x8F, 0xA2, 0xAF]), [0x02D8], "jis0212's first, 108");
    assert_eq!(d(GBK, &[0x81, 0x40]), [0x4E02], "gb18030 pointer 0");
    assert_eq!(d(GB18030_ENC, &[0xFE, 0xFE]), [0xE4C5], "gb18030's last, 23939");
    assert_eq!(d(BIG5_ENC, &[0x87, 0x40]), [0x43F0], "Big5's first, 942");
    assert_eq!(d(BIG5_ENC, &[0xFE, 0xFE]), [0x79D4], "Big5's last, 19781");
    assert_eq!(d(EUC_KR_ENC, &[0x81, 0x41]), [0xAC02], "EUC-KR pointer 0");
    assert_eq!(d(EUC_KR_ENC, &[0xFD, 0xFE]), [0x8A70], "EUC-KR's last, 23749");
    // Hong Kong's extensions beyond the BMP.
    assert_eq!(d(BIG5_ENC, &[0x87, 0x45]), [0x27267]);
}

#[test]
fn each_decoder_as_the_standard_writes_it() {
    let d = |enc, b: &[u8]| decoded(enc, b);
    // Shift_JIS: single bytes, EUDC, a lead and what may not follow it.
    assert_eq!(d(SHIFT_JIS, &[0x82, 0xA0, 0x80, 0xA1, 0x5C]), [0x3042, 0x80, 0xFF61, 0x5C]);
    assert_eq!(d(SHIFT_JIS, &[0xF0, 0x40]), [0xE000], "EUDC");
    assert_eq!(d(SHIFT_JIS, &[0x81, 0x7F, 0x81, 0x41]), [R, 0x7F, 0x3001], "an ASCII byte is read again");
    assert_eq!(d(SHIFT_JIS, &[0x81, 0xFD]), [R], "a byte not ASCII is not");
    assert_eq!(d(SHIFT_JIS, &[0xA0, 0xFD, 0xFE, 0xFF]), [R, R, R, R]);
    assert_eq!(d(SHIFT_JIS, &[0x41, 0x81]), [0x41, R], "cut short");
    // EUC-JP: katakana by 0x8E, JIS X 0212 by 0x8F.
    assert_eq!(d(EUC_JP, &[0x8E, 0xB1, 0xA4, 0xA2]), [0xFF71, 0x3042]);
    assert_eq!(d(EUC_JP, &[0x8E, 0xE0]), [R], "0x8E, then no katakana");
    assert_eq!(d(EUC_JP, &[0x8F, 0xA1, 0xA1]), [R], "a pointer jis0212 has none for");
    assert_eq!(d(EUC_JP, &[0x8F, 0x41]), [R, 0x41]);
    // ISO-2022-JP: the states, and an escape that changes nothing.
    assert_eq!(d(ISO_2022_JP, b"\x1b$B\x30\x21\x1b(B!"), [0x4E9C, 0x21]);
    assert_eq!(d(ISO_2022_JP, b"\x1b(J\\~\x1b(I\x31"), [0xA5, 0x203E, 0xFF71]);
    assert_eq!(d(ISO_2022_JP, b"\x1b(B\x1b(B"), [R], "two escapes together: the second is an error");
    assert_eq!(d(ISO_2022_JP, b"\x1b$\x0eA"), [R, 0x24, R, 0x41], "an escape that is none is read again");
    assert_eq!(d(ISO_2022_JP, b"\x1b$B\x30"), [R], "cut short in a pair");
    assert_eq!(d(ISO_2022_JP, b"\x1b"), [R]);
    assert_eq!(d(ISO_2022_JP, b"\x1b("), [R, 0x28]);
    assert_eq!(d(ISO_2022_JP, b"\x0e\x80"), [R, R]);
    // gb18030: one, two and four bytes; the ranges' edges.
    assert_eq!(d(GB18030_ENC, &[0x80, 0xA3, 0xA0]), [0x20AC, 0x3000]);
    assert_eq!(d(GB18030_ENC, &[0x81, 0x30, 0x81, 0x30]), [0x80]);
    assert_eq!(d(GB18030_ENC, &[0x84, 0x31, 0xA4, 0x39]), [0xFFFF], "pointer 39419");
    assert_eq!(d(GB18030_ENC, &[0x84, 0x31, 0xA5, 0x30]), [R], "pointer 39420: none");
    assert_eq!(d(GB18030_ENC, &[0x90, 0x30, 0x81, 0x30]), [0x10000]);
    assert_eq!(d(GB18030_ENC, &[0xE3, 0x32, 0x9A, 0x35]), [0x10FFFF], "pointer 1237575");
    assert_eq!(d(GB18030_ENC, &[0xE3, 0x32, 0x9A, 0x36]), [R]);
    assert_eq!(d(GB18030_ENC, &[0x81, 0x35, 0xF4, 0x37]), [0xE7C7], "pointer 7457");
    assert_eq!(d(GB18030_ENC, &[0x84, 0x31, 0x95, 0x33]), [0xFEFF], "kept at the start");
    assert_eq!(d(GB18030_ENC, &[0x81, 0x30, 0x81, 0x7F]), [R, 0x30, R, 0x7F], "three put back");
    assert_eq!(d(GB18030_ENC, &[0x81, 0x30, 0x41]), [R, 0x30, 0x41], "two put back");
    assert_eq!(d(GB18030_ENC, &[0x81, 0x30, 0x81]), [R], "cut short");
    assert_eq!(d(GB18030_ENC, &[0xFF]), [R]);
    assert_eq!(d(GBK, &[0x81, 0x30, 0x81, 0x30]), [0x80], "GBK's decoder is gb18030's");
    // Big5: the four pointers that are two code points, and what is read again.
    assert_eq!(
        d(BIG5_ENC, &[0x88, 0x62, 0x88, 0x64, 0x88, 0xA3, 0x88, 0xA5]),
        [0xCA, 0x304, 0xCA, 0x30C, 0xEA, 0x304, 0xEA, 0x30C]
    );
    assert_eq!(d(BIG5_ENC, &[0xA4, 0x40]), [0x4E00]);
    assert_eq!(d(BIG5_ENC, &[0x81, 0x41]), [R, 0x41], "a pointer the index has none for, then ASCII");
    assert_eq!(d(BIG5_ENC, &[0x81, 0x80]), [R], "a byte not ASCII is not read again");
    assert_eq!(d(BIG5_ENC, &[0x80, 0xFF]), [R, R]);
    // EUC-KR.
    assert_eq!(d(EUC_KR_ENC, &[0xB0, 0xA1, 0x41]), [0xAC00, 0x41]);
    assert_eq!(d(EUC_KR_ENC, &[0x81, 0x40]), [R, 0x40]);
    assert_eq!(d(EUC_KR_ENC, &[0xC9, 0xA1]), [R], "user-defined: none");
    assert_eq!(d(EUC_KR_ENC, &[0xB0]), [R]);
}

fn built(name: &str, src: &str, mode: Mode) -> Output {
    let dir = std::env::temp_dir().join(format!("mote-charsets-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.mote"), src).unwrap();
    let o = compile(&dir.join("app.mote"), mode);
    let _ = std::fs::remove_dir_all(&dir);
    match o {
        Ok(o) => o,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn path() -> &'static str {
    &batteries().iter().find(|b| b.name == "charsets").unwrap().path
}

#[test]
fn a_program_that_names_only_other_sets_carries_nothing_of_the_battery() {
    let src = "app \"X\"\nstate b = bytes.of([233])\nserver fn t(x: bytes): string requires anyone\n  return x.text(\"ISO-8859-2\") else \"\"\ntext (b.text(\"latin1\") else \"?\")\ntext (b.text(\" UTF-8 \") else \"?\")\n";
    let o = built("none", src, Mode::Pwa);
    assert!(
        !o.html.contains("CSW")
            && !o.html.contains("TXB")
            && o.files.iter().all(|f| !f.0.starts_with("assets/charsets."))
    );
    assert!(!o.server.unwrap().0.contains("CSW"));
}

#[test]
fn a_page_that_can_read_one_waits_for_the_battery_and_the_back_end_carries_its_own() {
    let src = "app \"X\"\nstate cs = \"big5\"\nstate b = bytes.of([164, 64])\nserver fn t(x: bytes, c: string): string requires anyone\n  return x.text(c) else \"\"\ntext (b.text(cs) else \"?\")\n";
    let o = built("start", src, Mode::Pwa);
    assert!(o.html.contains(&format!("const CSW=\"{}\"", path())));
    assert!(o.html.contains("await CSP();"));
    assert!(o.html.contains(&format!("<link rel=preload as=fetch crossorigin href=\"{}\">", path())));
    assert!(o.files.iter().any(|f| f.0 == path()));
    let server = o.server.unwrap().0;
    assert!(server.contains("const CSW=\"") && !server.contains("assets/charsets."), "inside the back end");
    // A label written out as one of the seven is the same.
    let o = built(
        "named",
        "app \"X\"\nstate b = bytes.of([164, 64])\ntext (b.text(\"Shift_JIS\") else \"?\")\n",
        Mode::Pwa,
    );
    assert!(o.html.contains("await CSP();"));
}

#[test]
fn only_the_back_end_reading_one_leaves_the_page_without_it() {
    let src = "app \"X\"\nstate s = \"\"\nserver fn t(x: bytes, c: string): string requires anyone\n  return x.text(c) else \"\"\naction go\n  s = t(bytes.of([164, 64]), \"big5\")?\nbutton \"go\" press=go\ntext s\n";
    let o = built("back", src, Mode::Pwa);
    assert!(!o.html.contains("CSW") && o.files.iter().all(|f| !f.0.starts_with("assets/charsets.")));
    assert!(o.server.unwrap().0.contains("const CSW=\""));
}

#[test]
fn a_component_that_reads_one_is_drawn_when_the_battery_is_here() {
    let src = "app \"X\"\ncomponent Shown(b: bytes, cs: string)\n  text (b.text(cs) else \"?\")\ncolumn\n  route \"/x\"\n    Shown b=bytes.of([164, 64]) cs=\"big5\"\n";
    let o = built("gate", src, Mode::Pwa);
    assert!(o.html.contains(",CSQ,") && !o.html.contains("await CSP()") && !o.html.contains("rel=preload"), "gated");
}

#[test]
fn a_worker_asks_for_it_and_a_page_of_one_file_holds_it() {
    let src = "app \"X\"\nstate s = \"\"\noff fn t(x: bytes, c: string): string = x.text(c)?\naction go\n  s = t(bytes.of([164, 64]), \"big5\")?\nbutton \"go\" press=go\ntext s\n";
    let o = built("worker", src, Mode::Pwa);
    assert!(o.html.contains(&format!("TXB,CSW:\"{}\",WX", path())), "the workers are handed it");
    let o = built("single", src, Mode::Single);
    assert!(o.html.contains("const CSW=\"") && !o.html.contains("assets/charsets.") && o.html.contains("INF("));
    assert!(!o.html.contains("await CSP()"));
}
