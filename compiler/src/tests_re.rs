//! The `re` engine (batteries/re/core.rs) against the table of what
//! JavaScript's RegExp gives (tests_re_table.rs, written by
//! tests/re_table.mjs), its refusals, random patterns for panics, and time
//! linear in the text on the patterns that make a backtracking engine take
//! forever. (The same engine against RegExp on thousands of random patterns
//! is tests/re_diff.mjs; in a page and on the back end, tests/re2.)

use crate::regex::{check, escape, Regex};

#[path = "tests_re_table.rs"]
mod table;

/// Every match, as the table writes them.
fn answer(re: &Regex, text: &str) -> String {
    let mut out = Vec::new();
    let mut at = 0;
    while at <= text.len() && out.len() < 1000 {
        let Some(c) = re.captures_at(text, at) else { break };
        let parts: Vec<String> =
            c.groups.iter().map(|g| g.map_or("_".to_string(), |(a, b)| format!("{a}-{b}"))).collect();
        out.push(parts.join(" "));
        let (s, e) = c.groups[0].unwrap();
        // The bounds alone must agree with the groups' search.
        assert_eq!(re.find_at(text, at), Some((s, e)), "find_at and captures_at differ");
        assert_eq!(re.match_at(text, s), Some(e), "match_at at a match's start");
        at = if e == s { e + text[e..].chars().next().map_or(1, |c| c.len_utf8()) } else { e };
    }
    if out.is_empty() {
        "none".into()
    } else {
        out.join(", ")
    }
}

#[test]
fn re_the_table() {
    let mut bad = Vec::new();
    for &(p, f, t, want) in table::CASES {
        let got = match Regex::compile(p, f) {
            Err(_) if want == "error" || want == "refused" => continue,
            Err(e) => format!("error: {}", e.message(p)),
            Ok(_) if want == "error" || want == "refused" => format!("compiled ({want} expected)"),
            Ok(re) => {
                assert_eq!(re.is_match(t), want != "none", "is_match {p:?} {f:?} on {t:?}");
                answer(&re, t)
            }
        };
        if got != want {
            bad.push(format!("/{p}/{f} on {t:?}\n  want {want}\n  got  {got}"));
        }
    }
    assert!(bad.is_empty(), "{} of {} cases differ:\n{}", bad.len(), table::CASES.len(), bad.join("\n"));
}

#[test]
fn re_refusals_say_where_and_what_to_write() {
    let e = check(r"ab(?=c)", "").unwrap();
    assert_eq!((e.at, e.end), (2, 5));
    assert!(
        e.message(r"ab(?=c)").starts_with("at character 3 of the pattern: a lookahead"),
        "{}",
        e.message("ab(?=c)")
    );
    let e = check(r"^(.)\1+$", "").unwrap();
    assert_eq!((e.at, e.end), (4, 6));
    assert!(e.what.contains("backreference"), "{}", e.what);
    let e = check(r"(?<!x)y", "").unwrap();
    assert!(e.what.contains("lookbehind") && e.what.contains("(?:^|[^…])"), "{}", e.what);
    let e = check("é(", "").unwrap();
    assert_eq!(
        e.message("é("),
        "at character 2 of the pattern: a `(` that is never closed: add `)`, or write `\\(` for the character"
    );
    let e = check("a", "iq").unwrap();
    assert!(e.in_flags && e.at == 1 && e.message("a").starts_with("in the flags: `q` is not a flag"));
    let e = check(r"\p{Greek}", "").unwrap();
    assert!(e.what.contains("sc=Greek"), "{}", e.what);
    let e = check(r"[z-a]", "").unwrap();
    assert!(e.what.contains("`z-a` goes backwards"), "{}", e.what);
    let e = check(r"(ab){99999}", "").unwrap();
    assert!(e.what.contains("too large") && e.at == 4, "{e:?}");
    assert_eq!(
        Regex::new("a(", "").err().unwrap(),
        "at character 2 of the pattern: a `(` that is never closed: add `)`, or write `\\(` for the character"
    );
}

#[test]
fn re_named_groups_and_flags() {
    let re = Regex::new(r"(?<year>\d{4})-(?<month>\d\d)|(x)", "").unwrap();
    assert_eq!(re.group_count(), 3);
    assert_eq!(re.group_index("month"), Some(2));
    assert_eq!(re.group_names().iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), ["year", "month"]);
    let c = re.captures_at("on 2026-11", 0).unwrap();
    assert_eq!(c.groups, vec![Some((3, 10)), Some((3, 7)), Some((8, 10)), None]);
    // `\p{…}` implies "u".
    assert!(Regex::new(r"\p{L}", "").unwrap().flags().u);
    // "y": only where the search starts.
    let y = Regex::new(r"\d", "y").unwrap();
    assert_eq!(y.find_at("a1", 0), None);
    assert_eq!(y.find_at("a1", 1), Some((1, 2)));
    assert!(!y.is_match("a1"));
    // A start inside a character is the next character's start.
    let any = Regex::new(".", "").unwrap();
    assert_eq!(any.find_at("é", 1), None);
    assert_eq!(any.find_at("éa", 1), Some((2, 3)));
    assert_eq!(any.match_at("éa", 1), None);
    assert_eq!(escape("1.5 (approx) [a]{b}|c\\"), r"1\.5 \(approx\) \[a\]\{b\}\|c\\");
    assert!(Regex::new(&escape("a.b*c"), "").unwrap().is_match("xa.b*cx"));
}

#[test]
fn re_match_at_is_a_tokenisers_step() {
    let rules: Vec<Regex> = [r"\s+", r"\d+(\.\d+)?", r"[A-Za-z_]\w*", r"'[^']*'", r"."]
        .iter()
        .map(|p| Regex::new(p, "").unwrap())
        .collect();
    let s = "total = price * 1.0825 + 'tax'";
    let mut at = 0;
    let mut toks = Vec::new();
    while at < s.len() {
        let (k, end) = rules.iter().enumerate().find_map(|(k, r)| r.match_at(s, at).map(|e| (k, e))).unwrap();
        if k != 0 {
            toks.push(&s[at..end]);
        }
        at = end;
    }
    assert_eq!(toks, ["total", "=", "price", "*", "1.0825", "+", "'tax'"]);
}

/// A small random number source, the same every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[(self.next() % xs.len() as u64) as usize]
    }
}

#[test]
fn re_random_patterns_never_panic_and_the_dfa_agrees() {
    let bits = [
        "a", "b", "é", "😀", ".", "\\", "\\d", "\\w", "\\s", "\\b", "\\B", "\\p{L}", "\\u{41}", "\\x4", "\\c", "\\1",
        "\\k<a>", "[", "]", "[^", "-", "(", ")", "(?:", "(?<a>", "(?=", "(?<!", "|", "*", "+", "?", "*?", "{", "}",
        "{2}", "{1,3}", "{2,}", "{,2}", "^", "$", "\\0", "\\u00e9", "\\uD83D", "\\uDE00", "z-a", "a-z", "&", "",
    ];
    let texts = ["", "a", "ab", "aaa", "é😀b", "a\nb", "abcabc", " a1_ "];
    let flags = ["", "i", "u", "m", "s", "iu", "imsuy", "x", "gg"];
    let mut rng = Rng(0x9E3779B97F4A7C15);
    let mut compiled = 0;
    for _ in 0..20000 {
        let n = (rng.next() % 8) as usize;
        let p: String = (0..n).map(|_| rng.pick(&bits)).collect();
        let f = rng.pick(&flags);
        if let Ok(re) = Regex::compile(&p, f) {
            compiled += 1;
            for t in texts {
                let _ = answer(&re, t);
                // The lazy DFA (match_at, is_match) and the VM (with groups) agree.
                assert_eq!(re.is_match(t), re.captures_at(t, 0).is_some(), "is_match /{p}/{f} on {t:?}");
                for at in 0..=t.len() + 1 {
                    let end = re.captures_exactly_at(t, at).map(|c| c.end());
                    assert_eq!(re.match_at(t, at), end, "match_at /{p}/{f} on {t:?} at {at}");
                }
            }
        }
    }
    assert!(compiled > 3000, "only {compiled} compiled");
}

#[test]
fn re_time_is_linear_in_the_text() {
    // Each of these takes a backtracking engine time exponential in n (or n²); here, n × the
    // pattern's size. A text 16 times longer must take at most about 16 times as long.
    let cases: [(&str, fn(usize) -> String); 5] = [
        (r"(a+)+$", |n| "a".repeat(n) + "b"),
        (r"(a|a)*b", |n| "a".repeat(n)),
        (r"(x+x+)+y", |n| "x".repeat(n)),
        (r"^(\w+\s?)*$", |n| "ab ".repeat(n / 3) + "!"),
        (r"(.*a){12}", |n| "a".repeat(n)),
    ];
    for (p, text) in cases {
        let re = Regex::new(p, "").unwrap();
        let time = |n: usize| {
            let t = text(n);
            let start = std::time::Instant::now();
            let found = re.find_at(&t, 0);
            (start.elapsed().as_secs_f64(), found)
        };
        time(2000);
        let (small, _) = time(4000);
        let (big, _) = time(64000);
        assert!(big < (small * 16.0) * 4.0 + 0.05, "/{p}/: {small:.4}s for 4000, {big:.4}s for 64000: not linear");
    }
}

fn said(src: &str) -> String {
    crate::build::compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

fn compiles(src: &str) -> String {
    match crate::build::compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

#[test]
fn re_a_written_out_pattern_is_read_where_it_is_written() {
    let src = "state s = \"x\"\nderive a = re.test(s, r\"(\\d+\")\nderive b = re.find(s, r\"^(.)\\1$\")\nderive c = re.test(s, \"x\", \"iq\")\nderive d = re.test(s, \"a(?=b)\")\ntext \"{a}\"\n";
    let out = said(src);
    // The caret is at the place in the pattern: a raw string's `(` is two past its `r`.
    assert!(
        out.contains(":2:25: error[H300]: this pattern is wrong at its character 1: a `(` that is never closed"),
        "{out}"
    );
    assert!(
        out.contains(":3:29: error[H301]: this pattern asks for what `re` does not run: `\\1` is a backreference"),
        "{out}"
    );
    assert!(out.contains(":4:30: error[H302]: the flags of this pattern are wrong: `q` is not a flag"), "{out}");
    assert!(out.contains(":5:25: error[H301]") && out.contains("a lookahead"), "{out}");
    // Where it ends, for the editor's underline.
    let e = crate::build::compile_str(src).err().unwrap();
    let h300 = e.iter().find(|d| d.id == "H300").unwrap();
    assert_eq!((h300.line, h300.col, h300.end), (2, 25, (2, 26)));
    // A pattern made at run time is not read here, and a wrong one is said when it is used.
    compiles("state s = \"(\"\nderive a = re.check(s) ?? \"fine\"\ntext a\n");
}

#[test]
fn re_a_match_is_typed_with_its_patterns_names() {
    let ok = compiles("state s = \"2026-11\"\nderive y = re.find(s, r\"(?<year>\\d{4})-(?<month>\\d\\d)\")?.named?.year ?? \"\"\ntext y\n");
    assert!(ok.contains("RE.find("), "{ok}");
    let out = said("state s = \"2026\"\nderive y = re.find(s, r\"(?<year>\\d{4})\")?.named?.day ?? \"\"\ntext y\n");
    assert!(out.contains("{year: string} has no field `day`"), "{out}");
    // `re.replace` with a fn of the match, which gives a text.
    compiles("state s = \"a1b2\"\nderive t = re.replace(s, r\"\\d\", m => `<${m.text}@${m.at}>`)\ntext t\n");
    let out = said("state s = \"a1\"\nderive t = re.replace(s, r\"\\d\", m => m.at)\ntext t\n");
    assert!(out.contains("error[H303]: the fn `re.replace` takes gives number"), "{out}");
    // A template that names no group of the pattern.
    let out = said("state s = \"a1\"\nderive t = re.replace(s, r\"(\\d)\", \"$2\")\ntext t\n");
    assert!(out.contains("error[H303]: `$2` in the replacement names no group: the pattern has 1"), "{out}");
    let out = said("state s = \"a1\"\nderive t = re.replace(s, r\"(?<d>\\d)\", \"$<e>\")\ntext t\n");
    assert!(out.contains("names no group of the pattern"), "{out}");
    compiles("state s = \"a1\"\nderive t = re.replace(s, r\"(?<d>\\d)(x)?\", \"$<d>$2$$ $& $10\")\ntext t\n");
    // The arguments.
    let out = said("state s = \"a1\"\nderive t = re.find(s)\ntext \"x\"\n");
    assert!(out.contains("error[H064]: `re.find` takes (text, pattern, flags?)"), "{out}");
    let out = said("state n = 1\nderive t = re.test(n, r\"\\d\")\ntext \"x\"\n");
    assert!(out.contains("the text"), "{out}");
    let out = said("state s = \"\"\nderive t = re.nope(s)\ntext \"x\"\n");
    assert!(out.contains("re has no `nope`") && out.contains("check"), "{out}");
}
