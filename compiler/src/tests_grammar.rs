//! A language of one's own (`batteries/syntax/grammar.rs`): grammars read, texts parsed.
use crate::grammar::{compile, parse, tree_json, Grammar, N};

const CALC: &str = r#"
expr   = left:expr op:("+" | "-") right:term | term
term   = left:term op:("*" | "/") right:factor | factor
factor = number | "(" expr ")" | "-" factor
token number @number = [0-9]+ ("." [0-9]+)?
skip   = [ \t\n]+ | "//" [^\n]*
"#;

/// The tree on one line: `expr(term(number:1) + term(…))`.
fn shown(g: &Grammar, text: &str, ns: &[N]) -> String {
    ns.iter()
        .map(|n| {
            let label = if n.label.is_empty() { String::new() } else { format!("{}=", n.label) };
            if n.lit {
                format!("{label}{}", &text[n.from..n.to])
            } else if n.kids.is_empty() {
                format!("{label}{}:{}", g.rules[n.rule].name, &text[n.from..n.to])
            } else {
                format!("{label}{}({})", g.rules[n.rule].name, shown(g, text, &n.kids))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn tree(grammar: &str, text: &str) -> String {
    let g = compile(grammar).unwrap();
    let (nodes, misses) = parse(&g, text, false);
    match misses.first() {
        Some(m) => format!("stopped at {}: wanted {}", m.at, m.wanted.join(" | ")),
        None => shown(&g, text, &nodes),
    }
}

#[test]
fn operators_written_the_plain_way_lean_left_and_bind_as_they_should() {
    assert_eq!(tree(CALC, "1 - 2 - 3"), "expr(left=expr(left=expr(term(factor(number:1))) op=- right=term(factor(number:2))) op=- right=term(factor(number:3)))");
    assert_eq!(tree(CALC, "1+2*3"), "expr(left=expr(term(factor(number:1))) op=+ right=term(left=term(factor(number:2)) op=* right=factor(number:3)))");
    assert_eq!(tree(CALC, " ( 1.5 ) // done\n"), "expr(term(factor(( expr(term(factor(number:1.5))) ))))");
}

#[test]
fn a_text_that_is_wrong_says_where_and_what_was_wanted() {
    assert_eq!(tree(CALC, "1 + * 2"), "stopped at 4: wanted number | `(` | `-`");
    assert_eq!(tree(CALC, "1 2"), "stopped at 2: wanted `*` | `/` | `+` | `-`");
    assert_eq!(tree(CALC, ""), "stopped at 0: wanted number | `(` | `-`");
    let g = compile(CALC).unwrap();
    let (nodes, misses) = parse(&g, "1 +\n", false);
    let json = tree_json(&g, "1 +\n", &nodes, &misses);
    assert!(
        json.contains("line 2, column 1: number, `(` or `-` was wanted here, and there is the end of the text"),
        "{json}"
    );
}

#[test]
fn tokens_words_and_what_leaves_no_node() {
    let g = "program = _stmt*\n_stmt = let | print\nlet = \"let\" name \"=\" value\nprint = \"print\" value\nvalue = name | text\ntoken name = [a-z]+\ntoken text @string = '\"' [^\"]* '\"'\nskip = [ \\n]+\n";
    assert_eq!(
        tree(g, "let x = \"a b\"\nprint x"),
        "program(let(let name:x = value(text:\"a b\")) print(print value(name:x)))"
    );
    // (A word of the grammar is never taken for a name: what is wrong is said where it is.)
    assert_eq!(tree(g, "let print = x"), "stopped at 4: wanted name");
    // (A word of the grammar is not the start of a longer word: `letter` is a name.)
    assert_eq!(tree(g, "print letter"), "program(print(print value(name:letter)))");
    // (Places are counted as a page counts: an emoji is two.)
    let c = compile(g).unwrap();
    let text = "print \"😀\" print x";
    let (nodes, misses) = parse(&c, text, false);
    let json = tree_json(&c, text, &nodes, &misses);
    assert!(json.contains("\"kind\":\"text\",\"from\":6,\"to\":10,\"colour\":\"string\""), "{json}");
    assert!(json.contains("\"kind\":\"name\",\"from\":17,\"to\":18"), "{json}");
}

#[test]
fn a_text_gone_wrong_is_read_on_from_the_next_line() {
    let g = "program = _stmt*\n_stmt = let\nlet = \"let\" name \"=\" name\ntoken name = [a-z]+\nskip = [ \\n]+\n";
    let c = compile(g).unwrap();
    let text = "let a = b\nlet = oops\nlet c = d\n";
    let (nodes, misses) = parse(&c, text, true);
    assert_eq!(shown(&c, text, &nodes), "program(let(let name:a = name:b)) program(let(let name:c = name:d))");
    assert_eq!(misses.len(), 1);
    assert_eq!(misses[0].wanted, ["name"]);
}

#[test]
fn a_grammar_that_is_wrong_says_where_and_how_to_put_it_right() {
    let said =
        |g: &str| compile(g).map(|_| String::new()).unwrap_or_else(|w| format!("{}:{} {}", w.line, w.col, w.message));
    assert!(said("a = b\n").starts_with("1:5 there is no rule `b`"), "{}", said("a = b\n"));
    assert!(said("expr = term\nterm = Expr\n").contains("did you mean `expr`?"));
    assert!(said("a = \"x\"\na = \"y\"\n").starts_with("2:1 `a` is declared twice"));
    assert!(said("a = b \"x\" | \"y\"\nb = a \"z\" | \"w\"\n").contains("begins with `b`, which begins with `a` again"));
    assert!(said("a = \"x\"\nskip = [ ]*\n").contains("`skip` can match nothing at all"));
    assert!(said("a = (\"x\"\n").contains("a `(` is not closed"));
    assert!(said("a = [z-a]\n").contains("runs backwards"));
    assert!(said("").contains("this has none"));
    assert!(said("a = $\n").contains("means nothing in a grammar"));
}

#[test]
fn a_pattern_between_slashes_is_tried_where_it_stands() {
    let g = "program = _stmt*\n_stmt = let | print\nlet = \"let\" name \"=\" value\nprint = \"print\" value\nvalue = date | number | text | name\ntoken date @constant = /\\d{4}-\\d\\d-\\d\\d/\ntoken number @number = /[0-9]+(\\.[0-9]+)?([eE][+-]?[0-9]+)?/\ntoken name = /[a-z_]\\w*/i\ntoken text @string = /\"([^\"\\\\]|\\\\.)*\"/\nskip = /\\s+|\\/\\/[^\\n]*/\n";
    assert_eq!(
        tree(g, "let Total = 1.5e3 // much\nprint \"a \\\" b\"\nprint 2026-11-27"),
        "program(let(let name:Total = value(number:1.5e3)) print(print value(text:\"a \\\" b\")) print(print value(date:2026-11-27)))"
    );
    // (A word of the grammar is still never a token, and what is wanted is said by the token's name.)
    assert_eq!(tree(g, "let print = 1"), "stopped at 4: wanted name");
    // A pattern in a rule that is not a token: what is skipped goes first, it leaves no node of
    // its own, and the rule begins where the pattern did.
    let g = "list = item (\",\" item)*\nitem = /[a-z]+/ \"=\" /[0-9]+/\nskip = [ ]+\n";
    assert_eq!(tree(g, " ab = 12 , c=3"), "list(item(=) , item(=))");
    let c = compile(g).unwrap();
    let (nodes, _) = parse(&c, " ab = 12 , c=3", false);
    assert_eq!((nodes[0].kids[0].from, nodes[0].kids[0].to), (1, 8));
    assert_eq!(tree(g, "ab = x"), "stopped at 5: wanted text like `/[0-9]+/`");
    // (A `/` in a set needs no `\`; `^` and `\b` see the whole text, not the rest of it.)
    assert_eq!(
        tree("path = part+\ntoken part = /[/.][a-z]+\\b/\n", "/usr/lib.so"),
        "path(part:/usr part:/lib part:.so)"
    );
    assert_eq!(tree("a = \"(\" b\ntoken b = /^y/\n", "(y"), "stopped at 1: wanted b");
}

#[test]
fn a_pattern_that_is_wrong_is_said_at_the_place_in_it() {
    let said =
        |g: &str| compile(g).map(|_| String::new()).unwrap_or_else(|w| format!("{}:{} {}", w.line, w.col, w.message));
    assert!(said("a = /[0-9+/\n").starts_with("1:5 this pattern is not closed"), "{}", said("a = /[0-9+/\n"));
    assert!(said("a = /ab(c/\n").starts_with("1:"), "{}", said("a = /ab(c/\n"));
    assert!(said("a = /ab(c/\n").contains("in the pattern: "));
    // (What the engine refuses, a backreference, is refused here with its own words.)
    let back = said("a = \"x\"\nb = /(a)\\1/\n");
    assert!(back.starts_with("2:9 in the pattern: "), "{back}");
    assert!(said("a = /x/g\n").starts_with("1:8 the flag `g` means nothing in a grammar"), "{}", said("a = /x/g\n"));
    assert!(said("a = /x/b\nb = \"y\"\n").contains("is set off with a space"));
    assert!(said("a = \"x\"\nskip = /\\s*/\n").contains("`skip` can match nothing at all"));
}
