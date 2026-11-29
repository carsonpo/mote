//! The syntax tree as written: every part of a file with its kind, its name where it has one,
//! and where it starts and ends, each inside the part that holds it; comments too. The parser
//! notes the parts as it reads (`ast::Span`); here they are put inside one another and shown
//! (`mote tree`), and a place is given its end (a diagnostic underlines the whole of what it
//! is about).

use crate::ast::{Pos, Span};
use crate::diag::json_strict as q;

pub struct Node {
    pub span: Span,
    pub children: Vec<Node>,
}

/// The parts, each inside the smallest part that holds it. (`spans` in any order.)
pub fn nest(mut spans: Vec<Span>) -> Vec<Node> {
    // The one that starts first; of two that start together, the longer (it holds the other).
    spans.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    spans.dedup();
    let mut roots: Vec<Node> = Vec::new();
    let mut open: Vec<Node> = Vec::new();
    fn close(open: &mut Vec<Node>, roots: &mut Vec<Node>) {
        let done = open.pop().unwrap();
        match open.last_mut() {
            Some(parent) => parent.children.push(done),
            None => roots.push(done),
        }
    }
    for span in spans {
        while open.last().is_some_and(|o| span.start >= o.span.end) {
            close(&mut open, &mut roots);
        }
        open.push(Node { span, children: Vec::new() });
    }
    while !open.is_empty() {
        close(&mut open, &mut roots);
    }
    roots
}

/// Where the part that starts at `at` ends: the smallest such part's end.
pub fn end_of(spans: &[Span], at: Pos) -> Option<Pos> {
    spans.iter().filter(|s| s.start == at).map(|s| s.end).min()
}

/// A file's tree: what the parser noted, and its comments.
pub fn of(src: &str) -> Vec<Node> {
    let mut p = crate::parse::Parser::new(src);
    p.body();
    let mut spans = std::mem::take(&mut p.tree);
    for t in crate::toks::scan(src).into_iter().filter(|t| t.k == crate::toks::K::Comment) {
        let text = t.text.trim_start_matches('/').trim().to_string();
        spans.push(Span { kind: "comment", name: text, start: (t.line, t.col), end: (t.line, t.col + t.len) });
    }
    nest(spans)
}

pub fn text(nodes: &[Node], depth: usize, out: &mut String) {
    for n in nodes {
        let s = &n.span;
        let name = if s.name.is_empty() { String::new() } else { format!(" {}", s.name) };
        out.push_str(&format!(
            "{}{}{}  {}:{}-{}:{}\n",
            "  ".repeat(depth),
            s.kind,
            name,
            s.start.0,
            s.start.1,
            s.end.0,
            s.end.1
        ));
        text(&n.children, depth + 1, out);
    }
}

pub fn json(nodes: &[Node]) -> String {
    let each: Vec<String> = nodes
        .iter()
        .map(|n| {
            let s = &n.span;
            format!(
                "{{\"kind\":{},\"name\":{},\"start\":[{},{}],\"end\":[{},{}],\"children\":{}}}",
                q(s.kind),
                q(&s.name),
                s.start.0,
                s.start.1,
                s.end.0,
                s.end.1,
                json(&n.children)
            )
        })
        .collect();
    format!("[{}]", each.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(src: &str) -> String {
        let mut out = String::new();
        text(&of(src), 0, &mut out);
        out
    }

    #[test]
    fn every_part_is_inside_the_part_that_holds_it() {
        let got = shown("// How many.\nstate n = 0\nfn twice(a: number): number\n  return a * 2 + n\ntext `${twice(n)}` color=red\n");
        let want = "comment How many.  1:1-1:13
state n  2:1-2:12
  number 0  2:11-2:12
fn twice  3:1-4:19
  parameter a  3:10-3:19
    type  3:13-3:19
  type  3:22-3:28
  return  4:3-4:19
    binary +  4:10-4:19
      binary *  4:10-4:15
        name a  4:10-4:11
        number 2  4:14-4:15
      name n  4:18-4:19
element text  5:1-5:29
  template  5:6-5:19
    call twice  5:9-5:17
      name twice  5:9-5:14
      name n  5:15-5:16
  name red  5:26-5:29
";
        assert_eq!(got, want, "\n{got}");
    }

    #[test]
    fn a_place_is_given_the_end_of_the_part_that_starts_there() {
        let mut p = crate::parse::Parser::new("state total = price.net * count\n");
        p.body();
        // (`price` alone, not `price.net` or the whole product, which start there too.)
        assert_eq!(end_of(&p.tree, (1, 15)), Some((1, 20)));
        assert_eq!(end_of(&p.tree, (1, 27)), Some((1, 32)));
        assert_eq!(end_of(&p.tree, (1, 2)), None);
    }
}
