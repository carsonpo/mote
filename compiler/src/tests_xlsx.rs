//! The xlsx battery's core (`batteries/xlsx`), run natively: dates in both
//! systems, number formats, the XML reader, and workbooks read and written.
//! The workbooks read here are made in these tests: XML written by hand and
//! zipped by Mote's own zip, covering each kind of cell; then what the
//! writer makes is read back.

use crate::xlsx::json::{self, Json};
use crate::xlsx::numfmt::{self, format, when};
use crate::xlsx::pkg::Error;
use crate::xlsx::{dec, read, write};

fn zipped(files: &[(&str, &str)]) -> Vec<u8> {
    let mut f = (files.len() as u32).to_le_bytes().to_vec();
    for (n, d) in files {
        f.extend((n.len() as u32).to_le_bytes());
        f.extend(n.as_bytes());
        f.extend((d.len() as u32).to_le_bytes());
        f.extend(d.as_bytes());
    }
    crate::zip::pack(&f, 0x5b6c_0000, 6).unwrap()
}

const NS: &str = "xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A workbook of two sheets (one hidden) and every kind of cell, written by hand.
fn book(date1904: bool) -> Vec<u8> {
    let rels = format!(
        "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
    );
    let wb = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><workbook {NS}><workbookPr{}/><sheets><sheet name=\"Data &amp; more\" sheetId=\"1\" r:id=\"rId1\"/><sheet name=\"Secret\" sheetId=\"2\" state=\"hidden\" r:id=\"rId2\"/></sheets></workbook>",
        if date1904 { " date1904=\"1\"" } else { "" }
    );
    let wbrels = format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{R}/worksheet\" Target=\"/xl/worksheets/sheet2.xml\"/><Relationship Id=\"rId3\" Type=\"{R}/sharedStrings\" Target=\"sharedStrings.xml\"/><Relationship Id=\"rId4\" Type=\"{R}/styles\" Target=\"styles.xml\"/></Relationships>"
    );
    let sst = format!(
        "<sst {NS} count=\"3\" uniqueCount=\"3\"><si><t>Name</t></si><si><r><rPr><b/></rPr><t>Ri</t></r><r><t xml:space=\"preserve\">ch </t></r><rPh><t>ignored</t></rPh></si><si><t>line_x000D_two &lt;3</t></si></sst>"
    );
    // Styles: 0 General, 1 a date (14), 2 a custom date-time, 3 0.00, 4 a time (built-in 20), 5 percent.
    let styles = format!(
        "<styleSheet {NS}><numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"yyyy\\-mm\\-dd\\ hh:mm\"/></numFmts><cellXfs count=\"6\"><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/><xf numFmtId=\"164\"/><xf numFmtId=\"2\"/><xf numFmtId=\"20\"/><xf numFmtId=\"10\"/></cellXfs></styleSheet>"
    );
    let sheet1 = format!(
        "<worksheet {NS}><dimension ref=\"A1:F6\"/><cols><col min=\"6\" max=\"6\" hidden=\"1\"/></cols><sheetData>\
<row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\" t=\"s\"><v>1</v></c><c r=\"C1\" t=\"inlineStr\"><is><t>Inline</t></is></c></row>\
<row r=\"2\"><c r=\"A2\"><v>42.5</v></c><c r=\"B2\" t=\"b\"><v>1</v></c><c r=\"C2\" t=\"e\"><v>#DIV/0!</v></c><c r=\"D2\" s=\"1\"><v>45000</v></c><c r=\"E2\" s=\"2\"><v>45000.75</v></c></row>\
<row r=\"4\" hidden=\"1\"><c r=\"A4\" s=\"3\"><f>A2*2</f><v>85</v></c><c r=\"B4\" t=\"str\"><f>\"a\"&amp;\"b\"</f><v>ab</v></c><c r=\"C4\" t=\"s\"><v>2</v></c><c r=\"D4\" s=\"4\"><v>0.5</v></c><c r=\"E4\" s=\"5\"><v>0.125</v></c></row>\
<row r=\"5\"><c r=\"A5\"><f t=\"shared\" ref=\"A5:A6\" si=\"0\">A2+$B$1+C2</f><v>1</v></c><c r=\"B5\" s=\"3\"/></row>\
<row r=\"6\"><c r=\"A6\"><f t=\"shared\" si=\"0\"/><v>2</v></c></row>\
</sheetData><mergeCells count=\"1\"><mergeCell ref=\"A1:B1\"/></mergeCells></worksheet>"
    );
    let sheet2 = format!("<x:worksheet xmlns:x=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><x:sheetData><x:row><x:c><x:v>7</x:v></x:c><x:c t=\"inlineStr\"><x:is><x:t>seven</x:t></x:is></x:c></x:row></x:sheetData></x:worksheet>");
    zipped(&[
        ("[Content_Types].xml", "<Types/>"),
        ("_rels/.rels", &rels),
        ("xl/workbook.xml", &wb),
        ("xl/_rels/workbook.xml.rels", &wbrels),
        ("xl/sharedStrings.xml", &sst),
        ("xl/styles.xml", &styles),
        ("xl/worksheets/sheet1.xml", &sheet1),
        ("xl/worksheets/sheet2.xml", &sheet2),
        ("xl/vbaProject.bin", "macro"),
        ("xl/media/image1.png", "png"),
    ])
}

fn read_json(file: &[u8], opts: &str) -> Json {
    let opts = json::parse(opts.as_bytes()).unwrap();
    let out = read::read(file, &opts).unwrap();
    json::parse(out.as_bytes()).unwrap_or_else(|| panic!("not JSON: {out}"))
}

fn show(j: &Json) -> String {
    match j {
        Json::Null => "none".into(),
        Json::Bool(b) => b.to_string(),
        Json::Num(_, t) => t.clone(),
        Json::Str(s) => format!("{s:?}"),
        Json::Arr(a) => format!("[{}]", a.iter().map(show).collect::<Vec<_>>().join(", ")),
        Json::Obj(fs) => {
            format!("{{{}}}", fs.iter().map(|(k, v)| format!("{k}: {}", show(v))).collect::<Vec<_>>().join(", "))
        }
    }
}

#[test]
fn dates_in_the_1900_system_have_the_day_that_never_was() {
    let d = |s: f64| {
        let w = when(s, false).unwrap();
        (w.year, w.month, w.day)
    };
    assert_eq!(d(1.0), (1900, 1, 1));
    assert_eq!(d(59.0), (1900, 2, 28));
    assert_eq!(d(60.0), (1900, 2, 29));
    assert_eq!(d(61.0), (1900, 3, 1));
    assert_eq!(d(25569.0), (1970, 1, 1));
    assert_eq!(d(45000.0), (2023, 3, 15));
    assert_eq!(d(2958465.0), (9999, 12, 31));
    assert!(when(2958466.0, false).is_none() && when(-1.0, false).is_none());
    // The weekday Excel gives: 1900-01-01 a Sunday, the 29th a Wednesday, 1970-01-01 a Thursday.
    assert_eq!(when(1.0, false).unwrap().weekday, 0);
    assert_eq!(when(60.0, false).unwrap().weekday, 3);
    assert_eq!(when(25569.0, false).unwrap().weekday, 4);
    assert_eq!(format(60.0, "dddd d mmmm yyyy", false), "Wednesday 29 February 1900");
    // A time of day, rounded to the millisecond; noon is half a day.
    assert_eq!(when(45000.5, false).unwrap().ms, 43_200_000);
    assert_eq!(when(0.999_999_999_9, false).map(|w| (w.day, w.ms)), Some((1, 0)));
    // The other way, for writing: 1970 is 25569, and before March 1900 the missing day is counted.
    assert_eq!(numfmt::serial_of(0.0), 25569.0);
    assert_eq!(numfmt::serial_of(-25509.0 * 86_400_000.0), 59.0);
}

#[test]
fn dates_in_the_1904_system_start_four_years_on() {
    let w = when(0.0, true).unwrap();
    assert_eq!((w.year, w.month, w.day), (1904, 1, 1));
    let w = when(43538.0, true).unwrap();
    assert_eq!((w.year, w.month, w.day), (2023, 3, 15));
    assert_eq!(format(1.25, "yyyy-mm-dd hh:mm", true), "1904-01-02 06:00");
}

#[test]
fn number_formats_show_what_excel_shows() {
    let f = |v: f64, c: &str| format(v, c, false);
    assert_eq!(f(1234.5678, "General"), "1234.5678");
    assert_eq!(f(0.1 + 0.2, "General"), "0.3");
    assert_eq!(f(123456789012.0, "General"), "1.23457E+11");
    assert_eq!(f(0.000000000123, "General"), "1.23E-10");
    assert_eq!(f(-5.0, "General"), "-5");
    assert_eq!(f(1234.5678, "0"), "1235");
    assert_eq!(f(1234.5678, "0.00"), "1234.57");
    assert_eq!(f(2.345, "0.00"), "2.35");
    assert_eq!(f(1.005, "0.00"), "1.01");
    assert_eq!(f(1234567.891, "#,##0.00"), "1,234,567.89");
    assert_eq!(f(-1234.5, "#,##0"), "-1,235");
    assert_eq!(f(0.0, "#,##0.00"), "0.00");
    assert_eq!(f(0.256, "0%"), "26%");
    assert_eq!(f(0.256, "0.0%"), "25.6%");
    assert_eq!(f(12345.0, "0.00E+00"), "1.23E+04");
    assert_eq!(f(0.00012, "0.00E+00"), "1.20E-04");
    assert_eq!(f(1234.5, "\"$\"#,##0.00_);(\"$\"#,##0.00)"), "$1,234.50 ");
    assert_eq!(f(-1234.5, "\"$\"#,##0.00_);[Red](\"$\"#,##0.00)"), "($1,234.50)");
    assert_eq!(f(0.0, "0;-0;\"zero\""), "zero");
    assert_eq!(f(1500.0, "[>=1000]#,##0,\"K\";0"), "2K");
    assert_eq!(f(15.0, "[>=1000]#,##0,\"K\";0"), "15");
    assert_eq!(f(1234567.0, "#,##0.0,,\"M\""), "1.2M");
    assert_eq!(f(5.0, "00000"), "00005");
    assert_eq!(f(0.5, "#.##"), ".5");
    assert_eq!(f(3.1, "0.0??"), "3.1  ");
    assert_eq!(f(1.5, "# ?/?"), "1 1/2");
    assert_eq!(f(0.75, "?/4"), "3/4");
    assert_eq!(f(12.0, "[$€-407] #,##0.00"), "€ 12.00");
    assert_eq!(f(5551234567.0, "(000) 000-0000"), "(555) 123-4567");
    // Dates and times.
    assert_eq!(f(45000.0, "m/d/yyyy"), "3/15/2023");
    assert_eq!(f(45000.0, "d-mmm-yy"), "15-Mar-23");
    assert_eq!(f(45000.0, "dddd, mmmm d"), "Wednesday, March 15");
    assert_eq!(f(45000.75, "yyyy-mm-dd hh:mm:ss"), "2023-03-15 18:00:00");
    assert_eq!(f(45000.75, "h:mm AM/PM"), "6:00 PM");
    assert_eq!(f(0.25, "h:mm a/p"), "6:00 a");
    assert_eq!(f(1.5, "[h]:mm:ss"), "36:00:00");
    assert_eq!(f(0.000_011_574, "mm:ss.0"), "00:01.0");
    assert_eq!(f(45000.0, "mmmmm"), "M");
    // Text in a format with `@`.
    assert_eq!(numfmt::format_text("abc", "0;-0;0;\"<\"@\">\""), "<abc>");
    assert!(numfmt::is_date("dd/mm/yy") && numfmt::is_date("[$-409]h:mm AM/PM") && numfmt::is_date("yyyy\\-mm"));
    assert!(
        !numfmt::is_date("0.00")
            && !numfmt::is_date("General")
            && !numfmt::is_date("\"day\" 0")
            && !numfmt::is_date("[h]:mm")
    );
    assert!(!numfmt::is_date("[Red]0.00"));
}

#[test]
fn decimal_text_is_read_and_written_without_cores_float_code() {
    assert_eq!(dec::parse("42.5"), Some(42.5));
    assert_eq!(dec::parse("-1.5E-3"), Some(-0.0015));
    assert_eq!(dec::parse(".5"), Some(0.5));
    assert_eq!(dec::parse("1e400").map(|v| v.is_infinite()), Some(true));
    assert_eq!(dec::parse("abc"), None);
    assert_eq!(dec::parse("1.2.3"), None);
    for t in ["0.1", "3.141592653589793", "1e-300", "123456789012345680000", "0.30000000000000004"] {
        let a: f64 = t.parse().unwrap();
        let b = dec::parse(t).unwrap();
        assert!((a - b).abs() <= a.abs() * 4e-16, "{t}: {a} {b}");
    }
    let j = |t: &str| {
        let mut s = String::new();
        dec::json_text(t, &mut s).then_some(s)
    };
    assert_eq!(j("+1.50"), Some("1.50".into()));
    assert_eq!(j("-.5E+3"), Some("-0.5e3".into()));
    assert_eq!(j("007"), Some("7".into()));
    assert_eq!(j("NaN"), None);
    assert_eq!(dec::fixed(2.5, 0), "3");
    assert_eq!(dec::fixed(0.0049, 2), "0.00");
    assert_eq!(dec::fixed(9.999, 2), "10.00");
    assert_eq!(dec::fixed(123456.0, 1), "123456.0");
    let t = |v: f64| {
        let mut s = String::new();
        dec::text(v, &mut s);
        s
    };
    assert_eq!(t(45000.75), "45000.75");
    assert_eq!(t(-0.125), "-0.125");
    assert_eq!(t(1e20), "1e20");
}

#[test]
fn the_xml_reader_reads_entities_names_and_the_spreadsheets_escapes() {
    use crate::xlsx::xml::{attr, attr_text, escape, unescape, Ev, Reader};
    let mut s = String::new();
    unescape(b"a &lt;b&gt; &amp; &#233; &#x1F600; _x000D_ &bogus;", &mut s, true);
    assert_eq!(s, "a <b> & é 😀 \r &bogus;");
    let mut o = String::new();
    escape("<a & \"b\">\r_x0041_\u{1}", &mut o, true);
    assert_eq!(o, "&lt;a &amp; &quot;b&quot;&gt;_x000D__x005F_x0041__x0001_");
    let mut back = String::new();
    unescape(o.as_bytes(), &mut back, true);
    assert_eq!(back, "<a & \"b\">\r_x0041_\u{1}");
    let mut r = Reader::new(b"\xef\xbb\xbf<?xml version=\"1.0\"?><!DOCTYPE x [<!ENTITY e \"no\">]><!-- c --><x:a k='1' x:id=\"r&amp;\"><b/>t<![CDATA[<raw>]]></x:a>");
    match r.next() {
        Some(Ev::Open { name, attrs, empty }) => {
            assert_eq!((name, empty), (&b"a"[..], false));
            assert_eq!(attr(attrs, b"k"), Some(&b"1"[..]));
            assert_eq!(attr_text(attrs, b"id").as_deref(), Some("r&"));
            assert_eq!(attr_text(attrs, b"x:id").as_deref(), Some("r&"));
            assert_eq!(attr(attrs, b"r:id"), None);
        }
        _ => panic!("no start"),
    }
    assert!(matches!(r.next(), Some(Ev::Open { name: b"b", empty: true, .. })));
    assert!(matches!(r.next(), Some(Ev::Text(b"t"))));
    assert!(matches!(r.next(), Some(Ev::Raw(b"<raw>"))));
    assert!(matches!(r.next(), Some(Ev::Close(b"a"))));
    assert!(r.next().is_none());
}

#[test]
fn shared_formulas_move_their_relative_references() {
    assert_eq!(read::shift("A2+$B$1+C2", 1, 0), "A3+$B$1+C3");
    assert_eq!(read::shift("SUM(A1:B2)*LOG10(C$3)", 2, 1), "SUM(B3:C4)*LOG10(D$3)");
    assert_eq!(read::shift("\"A1\"&'My Sheet'!A1", 1, 1), "\"A1\"&'My Sheet'!B2");
    assert_eq!(read::shift("A1", -1, 0), "#REF!");
    assert_eq!(read::shift("Sheet2!A1+MyName", 1, 0), "Sheet2!A2+MyName");
}

#[test]
fn a_workbook_made_by_hand_reads_with_each_kind_of_cell() {
    let file = book(false);
    let j = read_json(&file, "{\"mode\":\"values\"}");
    assert_eq!(show(j.get("ignored")), "[\"macros\", \"images\"]");
    let s = &j.get("sheets").arr()[0];
    assert_eq!(s.get("name").str(), Some("Data & more"));
    assert_eq!(
        show(s.get("rows")),
        "[[\"Name\", \"Rich \", \"Inline\"], [42.5, true, \"#DIV/0!\", \"2023-03-15\", \"2023-03-15T18:00:00\"], [], \
[85, \"ab\", \"line\\rtwo <3\", \"12:00:00\", 0.125], [1], [2]]"
    );
    assert_eq!(s.get("range").str(), Some("A1:E6"));
    assert_eq!(show(s.get("merged")), "[\"A1:B1\"]");
    assert_eq!(show(s.get("hiddenRows")), "[4]");
    // Column F is hidden, though nothing is in it: it is said up to the last column used.
    assert_eq!(show(s.get("hiddenCols")), "[]");
    let shown = read_json(&file, "{\"mode\":\"shown\"}");
    assert_eq!(
        show(shown.get("sheets").arr()[0].get("rows")),
        "[[\"Name\", \"Rich \", \"Inline\"], [\"42.5\", \"TRUE\", \"#DIV/0!\", \"3/15/2023\", \"2023-03-15 18:00\"], [], \
[\"85.00\", \"ab\", \"line\\rtwo <3\", \"12:00\", \"12.50%\"], [\"1\"], [\"2\"]]"
    );
    let cells = read_json(&file, "{\"mode\":\"cells\"}");
    let sheets = cells.get("sheets").arr();
    assert_eq!(sheets.len(), 2);
    assert_eq!(sheets[1].get("hidden"), &Json::Bool(true));
    let rows = sheets[0].get("rows").arr();
    assert_eq!(
        show(&rows[3].arr()[0]),
        "{kind: \"number\", value: 85, text: \"85.00\", format: \"0.00\", formula: \"A2*2\"}"
    );
    assert_eq!(
        show(&rows[1].arr()[3]),
        "{kind: \"date\", value: \"2023-03-15\", text: \"3/15/2023\", format: \"m/d/yyyy\", serial: 45000}"
    );
    assert_eq!(show(&rows[5].arr()[0]).contains("formula: \"A3+$B$1+C3\""), true);
    assert_eq!(show(&rows[4].arr()[0]).contains("formula: \"A2+$B$1+C2\""), true);
    // The hidden sheet, with its prefixes, by name.
    let two = read_json(&file, "{\"sheet\":\"Secret\"}");
    assert_eq!(show(two.get("sheets").arr()[0].get("rows")), "[[7, \"seven\"]]");
    let two = read_json(&file, "{\"sheet\":1}");
    assert_eq!(two.get("sheets").arr()[0].get("name").str(), Some("Secret"));
    assert_eq!(read::read(&file, &json::parse(b"{\"sheet\":\"Nope\"}").unwrap()), Err(Error::NoSheet));
    let list = read_json(&file, "{\"mode\":\"list\"}");
    assert_eq!(
        show(list.get("sheets")),
        "[{name: \"Data & more\", hidden: false, range: \"A1:F6\"}, {name: \"Secret\", hidden: true, range: \"\"}]"
    );
}

#[test]
fn a_1904_workbook_reads_its_dates_four_years_on() {
    let j = read_json(&book(true), "{}");
    assert_eq!(j.get("date1904"), &Json::Bool(true));
    let row = &j.get("sheets").arr()[0].get("rows").arr()[1];
    assert_eq!(show(&row.arr()[3]), "\"2027-03-16\"");
}

#[test]
fn what_is_not_a_workbook_is_refused_for_what_it_is() {
    let none = json::parse(b"{}").unwrap();
    let mut xls = vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
    xls.extend([0; 600]);
    assert_eq!(read::read(&xls, &none), Err(Error::OldBinary));
    let mut enc = xls.clone();
    enc.extend("EncryptedPackage".bytes().flat_map(|b| [b, 0]));
    assert_eq!(read::read(&enc, &none), Err(Error::Encrypted));
    assert_eq!(read::read(b"name,age\n", &none), Err(Error::Damaged));
    let odt = zipped(&[("mimetype", "application/vnd.oasis.opendocument.text"), ("content.xml", "<x/>")]);
    assert_eq!(read::read(&odt, &none), Err(Error::Ods));
    let xlsb = zipped(&[("xl/workbook.bin", "")]);
    assert_eq!(read::read(&xlsb, &none), Err(Error::Binary));
    assert_eq!(read::read(&zipped(&[("a.txt", "hi")]), &none), Err(Error::NotWorkbook));
}

/// What the writer is handed, as the page's driver makes it.
fn written(doc: &str) -> Vec<u8> {
    write::write(doc.as_bytes(), 0x5b6c_0000).unwrap()
}

fn parts(file: &[u8]) -> Vec<(String, String)> {
    let frame = crate::zip::unpack(file).unwrap();
    let mut out = Vec::new();
    let n = u32::from_le_bytes(frame[..4].try_into().unwrap()) as usize;
    let mut at = 4;
    for _ in 0..n {
        let l = u32::from_le_bytes(frame[at..at + 4].try_into().unwrap()) as usize;
        let name = String::from_utf8(frame[at + 4..at + 4 + l].to_vec()).unwrap();
        at += 4 + l;
        let l = u32::from_le_bytes(frame[at..at + 4].try_into().unwrap()) as usize;
        out.push((name, String::from_utf8(frame[at + 4..at + 4 + l].to_vec()).unwrap()));
        at += 4 + l;
    }
    out
}

/// Every element closed in order, every attribute quoted: well-formed, by the battery's own reader
/// and by a count of what it saw.
fn well_formed(x: &str) -> bool {
    use crate::xlsx::xml::{Ev, Reader};
    let mut r = Reader::new(x.as_bytes());
    let mut stack: Vec<Vec<u8>> = Vec::new();
    let mut roots = 0;
    while let Some(e) = r.next() {
        match e {
            Ev::Open { name, empty, .. } => {
                if stack.is_empty() {
                    roots += 1;
                }
                if !empty {
                    stack.push(name.to_vec());
                }
            }
            Ev::Close(n) => {
                if stack.pop().as_deref() != Some(n) {
                    return false;
                }
            }
            _ => {}
        }
    }
    stack.is_empty() && roots == 1 && x.starts_with("<?xml")
}

#[test]
fn a_workbook_written_reads_back_the_same() {
    let doc = r##"{"sheets":[
      {"name":"Orders: 2026/11","rows":[
        [{"v":"Item","s":{"bold":true}},{"v":"Price","s":{"bold":true}},{"v":"When","s":{"bold":true}},{"v":"Paid","s":{"bold":true}},{"v":"Note","s":{"bold":true}}],
        ["Oak door",1234.5,{"v":1700000000000,"t":"d"},true,"=HYPERLINK(\"http://x\")"],
        ["Ash  ",0.30000000000000004,{"v":1699920000000,"t":"d"},false,{"v":"site","link":"https://example.com/?a=1&b=2"}],
        [null,{"f":"SUM(B2:B3)","s":{"format":"currency","fill":"#ffeeaa","border":true,"align":"right"}},null,null,"-1+2"],
        ["line\none",{"v":"#N/A","t":"e"},{"v":0.5,"s":{"format":"percent"}},{"v":"Sheet two","link":"#'Orders: 2026-11 (2)'!A1"},"   "]
      ],"cols":[{"width":20},{"s":{"format":"decimal"}}],"freeze":[1,0],"filter":true,"merge":["A6:C6"]},
      {"name":"Orders: 2026/11","rows":[[1,2,3]]},
      {"name":"History","rows":[]}
    ]}"##;
    let file = written(doc);
    let ps = parts(&file);
    let names: Vec<&str> = ps.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "[Content_Types].xml",
            "_rels/.rels",
            "docProps/app.xml",
            "xl/workbook.xml",
            "xl/_rels/workbook.xml.rels",
            "xl/styles.xml",
            "xl/sharedStrings.xml",
            "xl/worksheets/sheet1.xml",
            "xl/worksheets/_rels/sheet1.xml.rels",
            "xl/worksheets/sheet2.xml",
            "xl/worksheets/sheet3.xml"
        ]
    );
    for (n, x) in &ps {
        assert!(well_formed(x), "{n} is not well-formed:\n{x}");
    }
    // Every part but the content types and the package's relationships is named in the content types.
    let types = &ps[0].1;
    for (n, _) in &ps {
        if !n.ends_with(".rels") && n != "[Content_Types].xml" {
            assert!(types.contains(&format!("PartName=\"/{n}\"")), "{n} has no content type");
        }
    }
    let wb = &ps[3].1;
    assert!(wb.contains("<sheet name=\"Orders- 2026-11\" sheetId=\"1\""), "{wb}");
    assert!(wb.contains("<sheet name=\"Orders- 2026-11 (2)\""), "{wb}");
    assert!(wb.contains("<sheet name=\"History 1\""), "{wb}");
    assert!(wb.contains("<definedName name=\"_xlnm._FilterDatabase\" localSheetId=\"0\" hidden=\"1\">'Orders- 2026-11'!$A$1:$E$5</definedName>"), "{wb}");
    assert!(wb.contains("fullCalcOnLoad=\"1\""));
    let s1 = &ps[7].1;
    assert!(s1.contains("<pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/>"), "{s1}");
    assert!(s1.contains("<autoFilter ref=\"A1:E5\"/>") && s1.contains("<mergeCell ref=\"A6:C6\"/>"), "{s1}");
    assert!(s1.contains("<col min=\"1\" max=\"1\" width=\"20\" customWidth=\"1\"/>"), "{s1}");
    assert!(s1.contains("<f>SUM(B2:B3)</f>"));
    assert!(ps[8].1.contains("Target=\"https://example.com/?a=1&amp;b=2\" TargetMode=\"External\""));
    let styles = &ps[5].1;
    assert!(styles.contains("quotePrefix=\"1\"") && styles.contains("<fgColor rgb=\"FFFFEEAA\"/>"), "{styles}");
    // Read back: the values as they went in.
    let j = read_json(&file, "{\"mode\":\"cells\"}");
    let sheets = j.get("sheets").arr();
    assert_eq!(sheets.len(), 3);
    let rows = sheets[0].get("rows").arr();
    let v = |r: usize, c: usize| show(rows[r].arr()[c].get("value"));
    let k = |r: usize, c: usize| rows[r].arr()[c].get("kind").str().unwrap().to_string();
    assert_eq!(v(0, 0), "\"Item\"");
    assert_eq!(v(1, 1), "1234.5");
    assert_eq!((k(1, 2), v(1, 2)), ("date".into(), "\"2023-11-14T22:13:20\"".into()));
    assert_eq!(v(2, 2), "\"2023-11-14\"");
    assert_eq!(v(1, 3), "true");
    // A text that would be a formula stays text.
    assert_eq!((k(1, 4), v(1, 4)), ("text".into(), "\"=HYPERLINK(\\\"http://x\\\")\"".into()));
    assert_eq!(v(2, 1), "0.30000000000000004");
    assert_eq!(v(2, 0), "\"Ash  \"");
    assert_eq!(show(rows[3].arr()[1].get("formula")), "\"SUM(B2:B3)\"");
    assert_eq!(rows[3].arr()[1].get("format").str(), Some("\"$\"#,##0.00"));
    assert_eq!((k(4, 1), v(4, 1)), ("error".into(), "\"#N/A\"".into()));
    assert_eq!(rows[4].arr()[2].get("text").str(), Some("50%"));
    assert_eq!(v(4, 0), "\"line\\none\"");
    assert_eq!(v(4, 4), "\"   \"");
    assert_eq!(
        show(sheets[0].get("links")),
        "[{cell: \"E3\", url: \"https://example.com/?a=1&b=2\"}, {cell: \"D5\", url: \"#'Orders: 2026-11 (2)'!A1\"}]"
    );
    assert_eq!(show(sheets[1].get("rows")).contains("value: 3"), true);
    // Formulas allowed: a text that begins with `=` is one.
    let f = written(r#"{"formulas":true,"sheets":[{"rows":[[1,2,"=A1+B1"]]}]}"#);
    let x = &parts(&f)[7].1;
    assert!(x.contains("<c r=\"C1\"><f>A1+B1</f></c>"), "{x}");
}

#[test]
fn the_writer_refuses_what_excel_would_repair() {
    let w = |d: &str| write::write(d.as_bytes(), 0);
    assert_eq!(w(r#"{"sheets":[{"rows":[[1]],"merge":["A1:B2","B2:C3"]}]}"#), Err(Error::BadMerge));
    assert_eq!(w(r#"{"sheets":[{"rows":[[1]],"merge":["nope"]}]}"#), Err(Error::BadMerge));
    assert_eq!(w(r#"{"sheets":[]}"#), Err(Error::BadInput));
    let long = format!(r#"{{"sheets":[{{"rows":[["{}"]]}}]}}"#, "x".repeat(32_768));
    assert_eq!(w(&long), Err(Error::LongText));
    assert_eq!(write::sheet_name("'a[b]'", 1, &[]), "a-b-");
    assert_eq!(write::sheet_name("", 3, &[]), "Sheet3");
    assert_eq!(write::sheet_name(&"x".repeat(40), 1, &["x".repeat(31)]), format!("{} (2)", "x".repeat(27)));
}

#[test]
fn column_widths_fit_what_is_in_them() {
    let f = written(
        r##"{"sheets":[{"rows":[["a","a much longer piece of text"],[1234567.891,{"v":0.5,"s":{"format":"percent"}}]],"cols":[{"s":{"format":"#,##0.00"}}]}]}"##,
    );
    let x = &parts(&f)[7].1;
    // "1,234,567.89" is 12 characters, and 2 more.
    assert!(x.contains("<col min=\"1\" max=\"1\" width=\"14\""), "{x}");
    assert!(x.contains("<col min=\"2\" max=\"2\" width=\"29\""), "{x}");
}

fn compiled(src: &str) -> String {
    match crate::build::compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn refused(src: &str) -> Vec<&'static str> {
    crate::build::compile_str(src).err().unwrap_or_default().iter().map(|d| d.id).collect()
}

#[test]
fn a_typed_read_names_a_shape_and_is_written_as_its_fields() {
    let src = "shape Order\n  item: string\n  price: number\n  when: time?\n  paid: bool\nstate n = 0\naction a\n  let rows = csv.records(\"x\", Order, {delimiter: \";\"})?\n  let text = csv.write(rows)\n  let b = xlsx.write([{name: \"O\", rows}])?\n  let back = xlsx.records(b, Order)?\n  n = back[0].price + rows.length + text.length\nbutton \"go\" press=a\ntext `${n}`\n";
    let h = compiled(src);
    assert!(h.contains("W(\"SH\",[1,\"x\",[[\"item\",\"s\",0],[\"price\",\"n\",0],[\"when\",\"t\",1],[\"paid\",\"b\",0]],{\"delimiter\":\";\"}])"), "{h}");
    assert!(h.contains("SH(2,$rows)"));
    // The workbook battery's wasm goes to the workers only with a workbook call.
    assert!(h.contains("SH,XLW:\""));
    let only_csv =
        compiled("state n = 0\naction a\n  n = csv.read(\"a,b\")?.length\nbutton \"go\" press=a\ntext `${n}`\n");
    assert!(only_csv.contains("W(\"SH\",[0,\"a,b\"])") && !only_csv.contains("XLW:\""));
    let bad = |body: &str| {
        refused(&format!("shape Row\n  a: string\n  tags: string[]\nstate n = 0\naction a\n{body}\nbutton \"go\" press=a\ntext `${{n}}`\n"))
    };
    assert_eq!(bad("  let r = csv.records(\"x\", Rwo)?"), ["H280"]);
    assert_eq!(bad("  let r = csv.records(\"x\", Row)?"), ["H281"]);
    assert_eq!(bad("  let r = csv.parse(\"x\")"), ["H063"]);
    assert_eq!(bad("  let r = xlsx.rows(\"x\")?"), ["H064"]);
    assert_eq!(bad("  let r = csv.read(\"x\", {delimter: \";\"})?"), ["H063"]);
    assert_eq!(bad("  let r = csv.read(\"x\")"), ["H081"]);
    assert_eq!(bad("  let r = xlsx.wirte([])?"), ["H063"]);
}

#[test]
fn an_opendocument_spreadsheet_reads_as_a_workbook_does() {
    let content = r#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet>
<table:table table:name="Stock"><table:table-column table:number-columns-repeated="1024"/>
<table:table-row><table:table-cell office:value-type="string"><text:p>item</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>price</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>when</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>paid</text:p></table:table-cell><table:table-cell table:number-columns-repeated="1020"/></table:table-row>
<table:table-row><table:table-cell office:value-type="string"><text:p>Oak<text:s text:c="2"/>door</text:p></table:table-cell><table:table-cell office:value-type="currency" office:currency="EUR" office:value="1234.5"><text:p>1.234,50 €</text:p></table:table-cell><table:table-cell office:value-type="date" office:date-value="2026-11-12T00:00:00"><text:p>12.11.26</text:p></table:table-cell><table:table-cell office:value-type="boolean" office:boolean-value="true"><text:p>TRUE</text:p></table:table-cell></table:table-row>
<table:table-row table:number-rows-repeated="2"><table:table-cell table:number-columns-repeated="1024"/></table:table-row>
<table:table-row table:number-rows-repeated="2"><table:table-cell table:formula="of:=[.B2]*2" office:value-type="float" office:value="2469"><text:p>2469</text:p></table:table-cell><table:table-cell office:value-type="time" office:time-value="PT14H30M00S"><text:p>14:30</text:p></table:table-cell><table:table-cell table:number-columns-spanned="2" table:formula="of:=1/0"><text:p>#DIV/0!</text:p></table:table-cell><table:covered-table-cell/></table:table-row>
<table:table-row table:number-rows-repeated="1048570"><table:table-cell table:number-columns-repeated="1024"/></table:table-row>
</table:table><table:table table:name="Two"><table:table-row><table:table-cell office:value-type="float" office:value="7"><text:p>7</text:p></table:table-cell></table:table-row></table:table>
</office:spreadsheet></office:body></office:document-content>"#;
    let ods = zipped(&[
        ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
        ("content.xml", content),
        ("Pictures/a.png", "x"),
    ]);
    let j = read_json(&ods, "{}");
    assert_eq!(show(j.get("ignored")), "[\"images\"]");
    let s = &j.get("sheets").arr()[0];
    assert_eq!(
        show(s.get("rows")),
        "[[\"item\", \"price\", \"when\", \"paid\"], [\"Oak  door\", 1234.5, \"2026-11-12\", true], [], [], [2469, \"14:30:00\", \"#DIV/0!\"], [2469, \"14:30:00\", \"#DIV/0!\"]]"
    );
    assert_eq!(show(s.get("merged")), "[\"C5:D5\", \"C6:D6\"]");
    let shown = read_json(&ods, "{\"mode\":\"shown\"}");
    assert_eq!(
        show(&shown.get("sheets").arr()[0].get("rows").arr()[1]),
        "[\"Oak  door\", \"1.234,50 €\", \"12.11.26\", \"TRUE\"]"
    );
    let cells = read_json(&ods, "{\"mode\":\"cells\"}");
    let sheets = cells.get("sheets").arr();
    assert_eq!(sheets.len(), 2);
    let c = &sheets[0].get("rows").arr()[4].arr();
    assert_eq!(show(&c[0]), "{kind: \"number\", value: 2469, text: \"2469\", format: \"\", formula: \"B2*2\"}");
    assert_eq!(c[2].get("kind").str(), Some("error"));
    let two = read_json(&ods, "{\"sheet\":\"Two\"}");
    assert_eq!(show(two.get("sheets").arr()[0].get("rows")), "[[7]]");
    let list = read_json(&ods, "{\"mode\":\"list\"}");
    assert_eq!(list.get("sheets").arr().len(), 2);
    assert_eq!(read::read(&ods, &json::parse(b"{\"sheet\":\"Nope\"}").unwrap()), Err(Error::NoSheet));
}
