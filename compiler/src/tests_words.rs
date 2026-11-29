//! The app's own words (`words "en"`, words.rs), `t(…)`, `words.*`, `fmt.*` and `screen.lang`:
//! what the page is given, and what is refused.
use crate::build::{compile, compile_str};

fn ok(src: &str) -> crate::build::Output {
    match compile_str(src) {
        Ok(o) => o,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn says(src: &str) -> String {
    compile_str(src)
        .err()
        .unwrap_or_default()
        .iter()
        .map(|d| format!("{} {} {}", d.id, d.msg, d.fix.clone().unwrap_or_default()))
        .collect::<Vec<_>>()
        .join("\n")
}

const WORDS: &str = "words \"en\"\n  hello = \"Hello, {name}!\"\n  cart.items = {one: \"{n} item\", other: \"{n} items\"}\nwords \"de\"\n  hello = \"Hallo, {name}!\"\n  cart.items = {one: \"{n} Artikel\", other: \"{n} Artikel\"}\n";

#[test]
fn the_page_is_given_its_words_and_says_them() {
    let o = ok(&format!("{WORDS}state n = 1\ntext t(\"hello\", {{name: \"Ada\"}})\ntext t(\"cart.items\", {{n}})\nbutton \"de\" press={{words.choose(\"de\")}}\ntext words.lang\n"));
    let h = &o.html;
    assert!(h.contains("WDI({\"en\":{\"hello\":\"Hello, {name}!\",\"cart.items\":{\"one\":\"{n} item\",\"other\":\"{n} items\"}},\"de\":{"), "{h}");
    assert!(h.contains(",[\"en\",\"de\"]);"), "{h}");
    assert!(h.contains("WDS(\"hello\",{name:\"Ada\"})") || h.contains("WDS(\"hello\",{\"name\":\"Ada\"})"), "{h}");
    assert!(h.contains("WDC(\"de\")") && h.contains("wdn.v"), "{h}");
    assert!(o.warnings.is_empty());
}

#[test]
fn a_program_without_words_is_as_it_was() {
    let h = ok("text time.date(0)\ntext \"hi\"\n").html;
    assert!(!h.contains("WDI") && !h.contains("lng"), "{h}");
    // (With words, `time` without a language is in theirs: not the browser's one line.)
    let h = ok(&format!("{WORDS}text time.date(0)\ntext t(\"hello\", {{name: \"x\"}})\n")).html;
    assert!(h.contains("TID(0)") && !h.contains("toLocaleDateString"), "{h}");
}

#[test]
fn a_call_is_checked_against_the_keys() {
    let w = |s: &str| says(&format!("{WORDS}{s}"));
    let s = w("text t(\"helo\", {name: \"x\"})\n");
    assert!(s.contains("H248") && s.contains("no `helo`") && s.contains("`hello`"), "{s}");
    let s = w("text t(\"hello\")\n");
    assert!(s.contains("H248") && s.contains("says `{name}`, and it is not given"), "{s}");
    let s = w("text t(\"hello\", {name: \"x\", age: 3})\n");
    assert!(s.contains("H248") && s.contains("has no `{age}`"), "{s}");
    let s = w("text t(\"cart.items\", {})\n");
    assert!(s.contains("H248") && s.contains("give it `n`"), "{s}");
    let s = w("text t(\"cart.items\", {n: \"two\"})\n");
    assert!(s.contains("the count, `n`,"), "{s}");
    let s = w("state k = \"hello\"\ntext t(k)\n");
    assert!(s.contains("H248") && s.contains("a key written out"), "{s}");
    let s = says("text t(\"hello\")\n");
    assert!(s.contains("H248") && s.contains("it has none"), "{s}");
    let s = w("server fn f(): string = t(\"hello\", {name: \"x\"})\ntext \"x\"\n");
    assert!(s.contains("H248") && s.contains("the page's"), "{s}");
}

#[test]
fn what_is_wrong_with_the_words_is_said() {
    let s = says("words \"english\"\n  a = \"x\"\ntext \"x\"\n");
    assert!(s.contains("H249") && s.contains("not a language tag"), "{s}");
    let s = says("words \"en\"\n  a = \"x\"\nwords \"en\"\n  b = \"y\"\ntext \"x\"\n");
    assert!(s.contains("H249") && s.contains("said twice"), "{s}");
    let s = says("words \"en\"\n  a = {one: \"x\"}\ntext \"x\"\n");
    assert!(s.contains("H249") && s.contains("none for `other`"), "{s}");
    let s = says("words \"en\"\n  a = {single: \"x\", other: \"y\"}\ntext \"x\"\n");
    assert!(s.contains("H249") && s.contains("`single` is not a form"), "{s}");
    let s = says("words \"en\"\n  a = \"x\"\nwords \"de\"\n  b = \"y\"\ntext \"x\"\n");
    assert!(s.contains("H250") && s.contains("says `b`, which `words \"en\"` does not"), "{s}");
    let s = says("words \"en\"\n  a = \"x\"\nwords \"de\"\n  a = \"y {who}\"\ntext \"x\"\n");
    assert!(s.contains("H250") && s.contains("says `{who}`"), "{s}");
    let s = says("words \"en\"\n  a = 3\ntext \"x\"\n");
    assert!(s.contains("H254"), "{s}");
    // (A key a later language lacks is a warning: the first's words are shown.)
    let o = ok("words \"en\"\n  a = \"x\"\n  b = \"y\"\nwords \"de\"\n  a = \"z\"\ntext t(\"b\")\n");
    assert!(o.warnings.iter().any(|w| w.id == "H251" && w.msg.contains("`b`")));
}

#[test]
fn a_language_from_a_file_is_read_beside_the_entry() {
    let dir = std::env::temp_dir().join(format!("mote-words-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("app.mote"),
        "words \"en\"\n  a = \"Hi\"\nwords \"de\" from \"./de.words\"\ntext t(\"a\")\n",
    )
    .unwrap();
    std::fs::write(dir.join("de.words"), "// German\na = \"Hallo\"\n").unwrap();
    let o = compile(&dir.join("app.mote"), crate::build::Mode::Single).unwrap_or_else(|_| panic!("built"));
    assert!(o.html.contains("\"de\":{\"a\":\"Hallo\"}"), "{}", o.html);
    std::fs::write(dir.join("de.words"), "a = \"Hallo\"\nb = \"zu viel\"\n").unwrap();
    let e = compile(&dir.join("app.mote"), crate::build::Mode::Single).err().unwrap_or_default();
    assert!(
        e.iter().any(|d| d.id == "H250" && d.file.ends_with("de.words") && d.line == 2),
        "{:?}",
        e.iter().map(|d| d.human()).collect::<Vec<_>>()
    );
    std::fs::remove_file(dir.join("de.words")).unwrap();
    let e = compile(&dir.join("app.mote"), crate::build::Mode::Single).err().unwrap_or_default();
    assert!(e.iter().any(|d| d.id == "H254" && d.msg.contains("no file `./de.words`")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn formats_are_checked() {
    let h = ok("text fmt.number(3.14159, {digits: 2})\ntext fmt.currency(9, \"EUR\")\ntext fmt.list([\"a\"], {type: \"or\"})\ntext fmt.plural(2, {one: \"{n} x\", other: \"{n} xs\"})\ntext screen.lang\n").html;
    assert!(
        h.contains("FMN(") && h.contains("FMC(") && h.contains("FML(") && h.contains("FMQ(") && h.contains("SCL.v"),
        "{h}"
    );
    let s = says("text fmt.date(0)\n");
    assert!(s.contains("H252") && s.contains("time.date"), "{s}");
    let s = says("text fmt.currency(9, \"euro\")\n");
    assert!(s.contains("H252") && s.contains("not a currency's code"), "{s}");
    let s = says("text fmt.list([\"a\"], {type: \"both\"})\n");
    assert!(s.contains("H252") && s.contains("not a kind of list"), "{s}");
    let s = says("text fmt.plural(2, {one: \"x\"})\n");
    assert!(s.contains("H252") && s.contains("need `other`"), "{s}");
    let s = says("text fmt.number(\"3\")\n");
    assert!(s.contains("the number `fmt.number` writes"), "{s}");
    let s = says("text fmt.number(3, {lang: \"german\"})\n");
    assert!(s.contains("H252") && s.contains("not a language tag"), "{s}");
}
