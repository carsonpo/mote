//! The syntax battery: text in, a tree out, behind a wasm interface. Built
//! with `rustc` alone: `core` and `alloc`, no crate and no `std`. `../rt.rs`
//! is the allocator and how data crosses.
//!
//! One shape of tree for everything, so a page can walk any of them the same
//! way: a node has a kind, a small value, where it starts and ends in the
//! text, and children.
//!
//!   Code (any language in `lang`): the tokens, with what stands inside
//!   brackets nested under a `group` (its value is the opening bracket), and
//!   over them the language's structure: a `declaration` (of a function,
//!   class, struct, enum, interface, trait, impl, type, variable, import or
//!   module: its value says which) holding its word, the `definition` (the
//!   name it declares), its parameters and its `block`; and a `call` holding
//!   the name called and its arguments. Enough to colour code, outline a
//!   file, find what is declared where and what calls what, match and fold
//!   brackets. It is not a full grammar: an expression is its tokens.
//!
//!   Markdown (CommonMark's shape, with GitHub's tables, struck text, task
//!   lists, footnotes and bare addresses): the document, ready to draw.
//!   Blocks: `heading` (value: its level; from `#` or from a line of `=` or
//!   `-` under it), `paragraph`, `list` (value: 1 numbered, 2 loose, 3 both)
//!   of `item`s (value: its box, 1 empty, 2 ticked), `code` (value: its
//!   fence's length, 0 when set in by four spaces; holds its `info` and a
//!   `text`), `quote`, `rule`, `table` of `row`s (value 1: the head) of
//!   `cell`s (value: its side, 1 left, 2 middle, 3 right; every row has the
//!   head's number of cells). A block in a quote or an item is under it. In a
//!   list that is not loose an item's paragraph is its words alone, with no
//!   `paragraph` over them.
//!   Inside them: `emphasis`, `strong`, `strike`, `codespan`, `link` (value
//!   1: one without an address yet, while the text arrives), `image`,
//!   `noteref` (a footnote's number in the text), `break` (a line broken by
//!   two spaces or a backslash), `text`. Emphasis follows CommonMark's rules
//!   (what a run of marks may open and close, the rule of three).
//!   After the blocks, if the text points at footnotes that it defines:
//!   `notes`, holding a `note` for each in the order the text first points
//!   at them (value: how many places point at it), with its blocks.
//!   What is not CommonMark's, on purpose: raw HTML is text, never markup. A
//!   link or image whose address is not http, https, mailto, tel or relative
//!   (a picture may be data:image/…) is not one: a link's words stay as they
//!   are, an image is its `alt` as text.
//!
//!   What a node carries that is not a piece of the source stands under it
//!   (before its children) as nodes of four kinds, which are not part of the
//!   text: `said`, `url`, `title`, `id`. Their start and end are places in
//!   the strings (below), not in the source.
//!     said   a `text`'s words where they are not the source's own (an
//!            entity read, a backslash dropped, a quote's `>` between two
//!            lines left out); a `codespan`'s code; an `image`'s alt; a
//!            `noteref`'s and a `note`'s number; the number a `list` starts
//!            at when that is not 1
//!     url    a `link`'s or `image`'s address: entities and backslashes
//!            read, a definition followed (`[a][ref]`), percent-coded
//!     title  its title, if it has one
//!     id     a `heading`'s (its words in lower case, spaces made `-`, a
//!            repeat given -1, -2) and a `noteref`'s (`fnref-1`, and
//!            `fnref-1-2` the second time the same footnote is pointed at)
//!
//!   With `streaming` (the text is still arriving) what is unfinished at its
//!   end is finished for it or held back: emphasis and code left open are
//!   closed, a link on its way is a `link` of value 1, a footnote not yet
//!   defined still gets its number, a last line that is only the start of
//!   something (a list marker, a fence, a table's first row) waits.
//!
//! Out, little-endian: a count (u32), then the nodes in the order a reader
//! meets them (a parent before its children), 11 bytes each: kind (u8),
//! depth (u8), value (u8), start (u32), end (u32). Starts and ends count
//! UTF-16 units, which is how a page counts. After the nodes, to the end of
//! the answer: the strings, as UTF-8, one after another (only Markdown has
//! any); a `said`, `url`, `title` or `id` node's start and end are bytes there.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;

include!("../rt.rs");

// Kinds. The page's glue has the same list, in this order.
const ROOT: u8 = 0;
const GROUP: u8 = 1;
const KEYWORD: u8 = 2;
const STRING: u8 = 3;
const NUMBER: u8 = 4;
const COMMENT: u8 = 5;
const NAME: u8 = 6;
const FUNCTION: u8 = 7;
const TYPE: u8 = 8;
const CONSTANT: u8 = 9;
const OPERATOR: u8 = 10;
const PUNCT: u8 = 11;
const PROPERTY: u8 = 12;
const TAG: u8 = 13;
const ATTRIBUTE: u8 = 14;
const TEXT: u8 = 15;
const HEADING: u8 = 16;
const PARAGRAPH: u8 = 17;
const LIST: u8 = 18;
const ITEM: u8 = 19;
const CODE: u8 = 20;
const QUOTE: u8 = 21;
const RULE: u8 = 22;
const EMPHASIS: u8 = 23;
const STRONG: u8 = 24;
const LINK: u8 = 25;
const CODESPAN: u8 = 26;
const URL: u8 = 27;
const INFO: u8 = 28;
const INSERTED: u8 = 29;
const DELETED: u8 = 30;
const META: u8 = 31;
const TABLE: u8 = 32;
const ROW: u8 = 33;
const CELL: u8 = 34;
const IMAGE: u8 = 35;
const STRIKE: u8 = 36;
// What code is built of, over its tokens: a declaration (its value says of
// what: see `DECLS`), the name it declares, a call, a body in braces.
const DECL: u8 = 37;
const CALL: u8 = 38;
const BLOCK: u8 = 39;
const DEFINITION: u8 = 40;
// Markdown's: a line break, the footnotes, one of them, its number in the text.
const BREAK: u8 = 41;
const NOTES: u8 = 42;
const NOTE: u8 = 43;
const NOTEREF: u8 = 44;
// What a node carries that is not in the text (with `URL`): see the top.
const TITLE: u8 = 45;
const ID: u8 = 46;
const SAID: u8 = 47;

struct Node {
    kind: u8,
    depth: u8,
    value: u8,
    from: usize,
    to: usize,
}

/// What a language's text is made of, as far as its tokens go.
struct Lang {
    /// What starts a comment that runs to the end of its line.
    line: &'static [&'static str],
    /// Comments with a start and an end; `nest`: one may hold another.
    block: &'static [(&'static str, &'static str)],
    nest: bool,
    /// The characters that open and close a string.
    quotes: &'static [u8],
    /// Strings in three quotes (and backticks) run over lines.
    triple: bool,
    keywords: &'static str,
    types: &'static str,
    constants: &'static str,
    /// Keywords are matched whatever their case (SQL).
    any_case: bool,
    /// A name may hold a `-` (CSS, Mote's attributes).
    dashes: bool,
    /// A name that starts with a capital is a type.
    capitals: bool,
    /// The words that declare something, each with what: `fn:f class:c …`
    /// (f function, c class, s struct, e enum, i interface, r trait, p impl,
    /// t type, v variable, m import, o module).
    decls: &'static str,
    /// A declaration's body is the lines set further in (Python, Mote), not braces.
    indent: bool,
}

const C_LIKE: Lang = Lang {
    line: &["//"],
    block: &[("/*", "*/")],
    nest: false,
    quotes: b"\"'",
    triple: false,
    keywords: "",
    types: "",
    constants: "true false null",
    any_case: false,
    dashes: false,
    capitals: true,
    decls: "",
    indent: false,
};

fn lang(name: &str) -> Option<Lang> {
    Some(match name {
        "js" | "javascript" | "jsx" | "mjs" | "cjs" => Lang { decls: "function:f class:c const:v let:v var:v import:m", quotes: b"\"'`", triple: true, keywords: "async await break case catch class const continue debugger default delete do else export extends finally for from function if import in instanceof let new of return static switch throw try typeof var void while with yield", constants: "true false null undefined NaN Infinity this super", ..C_LIKE },
        "ts" | "typescript" | "tsx" => Lang { decls: "function:f class:c interface:i type:t enum:e namespace:o const:v let:v var:v import:m", quotes: b"\"'`", triple: true, keywords: "abstract as async await break case catch class const continue debugger declare default delete do else enum export extends finally for from function if implements import in instanceof interface keyof let namespace new of private protected public readonly return satisfies static switch throw try type typeof var void while with yield", types: "string number boolean any unknown never object symbol bigint void", constants: "true false null undefined NaN Infinity this super", ..C_LIKE },
        "json" | "jsonc" | "json5" => Lang { capitals: false, ..C_LIKE },
        "c" | "h" => Lang { decls: "struct:s enum:e union:s typedef:t", keywords: "auto break case const continue default do else enum extern for goto if inline register restrict return sizeof static struct switch typedef union volatile while", types: "void char short int long float double signed unsigned bool size_t", constants: "true false NULL", ..C_LIKE },
        "cpp" | "c++" | "cc" | "hpp" => Lang { decls: "struct:s enum:e union:s class:c namespace:o typedef:t using:m", keywords: "alignas alignof auto break case catch class const constexpr continue default delete do else enum explicit export extern final for friend goto if inline mutable namespace new noexcept operator override private protected public return sizeof static struct switch template this throw try typedef typename union using virtual volatile while", types: "void char short int long float double signed unsigned bool size_t string", constants: "true false nullptr NULL", ..C_LIKE },
        "java" => Lang { decls: "class:c interface:i enum:e record:s import:m package:o", keywords: "abstract assert break case catch class const continue default do else enum extends final finally for goto if implements import instanceof interface native new package private protected public record return static strictfp super switch synchronized this throw throws transient try var volatile while", types: "void boolean byte char short int long float double", ..C_LIKE },
        "csharp" | "cs" | "c#" => Lang { decls: "class:c interface:i enum:e struct:s record:s using:m namespace:o", keywords: "abstract as async await base break case catch checked class const continue default delegate do else enum event explicit extern finally fixed for foreach get goto if implicit in interface internal is lock namespace new operator out override params private protected public readonly record ref return sealed set sizeof static struct switch this throw try typeof unchecked unsafe using var virtual volatile while yield", types: "void bool byte char decimal double float int long object sbyte short string uint ulong ushort", ..C_LIKE },
        "go" | "golang" => Lang { decls: "func:f type:t var:v const:v import:m package:o", quotes: b"\"'`", triple: true, keywords: "break case chan const continue default defer else fallthrough for func go goto if import interface map package range return select struct switch type var", types: "bool byte complex64 complex128 error float32 float64 int int8 int16 int32 int64 rune string uint uint8 uint16 uint32 uint64 uintptr any", constants: "true false nil iota", ..C_LIKE },
        "rust" | "rs" => Lang { decls: "fn:f struct:s enum:e trait:r impl:p type:t const:v static:v let:v use:m mod:o", nest: true, quotes: b"\"", keywords: "as async await break const continue crate dyn else enum extern fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait type unsafe use where while", types: "bool char f32 f64 i8 i16 i32 i64 i128 isize str u8 u16 u32 u64 u128 usize String Vec Option Result Box", constants: "true false None Some Ok Err", ..C_LIKE },
        "swift" => Lang { decls: "func:f class:c struct:s enum:e protocol:i extension:p let:v var:v import:m typealias:t", nest: true, triple: true, keywords: "actor as associatedtype async await break case catch class continue default defer deinit do else enum extension fallthrough fileprivate for func guard if import in init inout internal is let mutating nonisolated open operator private protocol public repeat rethrows return self static struct subscript super switch throw throws try typealias var where while", constants: "true false nil", ..C_LIKE },
        "kotlin" | "kt" => Lang { decls: "fun:f class:c interface:i object:c val:v var:v import:m package:o typealias:t", triple: true, keywords: "abstract as break by catch class companion const constructor continue data do else enum final finally for fun if import in infix init inline interface internal is lateinit object open operator out override package private protected public return sealed super suspend this throw try typealias val var when where while", constants: "true false null", ..C_LIKE },
        "php" => Lang { decls: "function:f class:c interface:i trait:r enum:e namespace:o use:m", line: &["//", "#"], keywords: "abstract and array as break callable case catch class clone const continue declare default do echo else elseif empty enum extends final finally fn for foreach function global if implements include instanceof interface isset list match namespace new or print private protected public readonly require return static switch throw trait try unset use var while xor yield", constants: "true false null", ..C_LIKE },
        "python" | "py" => Lang { decls: "def:f class:c import:m from:m", indent: true, line: &["#"], block: &[], triple: true, keywords: "and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield match case", types: "int float str bool bytes list dict set tuple object", constants: "True False None self", ..C_LIKE },
        "ruby" | "rb" => Lang { line: &["#"], block: &[], quotes: b"\"'`", keywords: "alias and begin break case class def defined do else elsif end ensure for if in module next not or redo rescue retry return self super then undef unless until when while yield", constants: "true false nil", ..C_LIKE },
        "sh" | "bash" | "shell" | "zsh" => Lang { line: &["#"], block: &[], quotes: b"\"'`", keywords: "if then else elif fi for while until do done case esac in function select return exit break continue local export readonly declare unset source alias set shift trap eval exec", constants: "true false", capitals: false, dashes: true, ..C_LIKE },
        "sql" => Lang { line: &["--"], keywords: "add all alter and as asc begin between by case check column commit constraint create cross default delete desc distinct drop else end exists foreign from full group having if in index inner insert into is join key left like limit not offset on or order outer primary references right rollback select set table then union unique update values view when where with", types: "bigint blob boolean char date datetime decimal double float int integer numeric real text time timestamp varchar", constants: "true false null", any_case: true, capitals: false, ..C_LIKE },
        "css" | "scss" | "less" => Lang { line: &[], keywords: "important", constants: "", capitals: false, dashes: true, ..C_LIKE },
        "yaml" | "yml" | "toml" | "ini" => Lang { line: &["#", ";"], block: &[], constants: "true false null yes no on off", capitals: false, dashes: true, ..C_LIKE },
        "mote" => Lang { decls: "fn:f action:f component:c shape:s state:v derive:v resource:v live:v task:f use:m", indent: true, quotes: b"\"'`", triple: true, keywords: "state derive action fn shape component resource live task every after use app route if else for in match let return while break continue persist main off server on slot requires newest", types: "string number bool none bytes image video sound sheet json element pen database", constants: "true false none", dashes: true, ..C_LIKE },
        "lua" => Lang { decls: "function:f local:v", line: &["--"], block: &[("--[[", "]]")], keywords: "and break do else elseif end for function goto if in local not or repeat return then until while", constants: "true false nil", capitals: false, ..C_LIKE },
        "r" => Lang { line: &["#"], block: &[], quotes: b"\"'`", keywords: "if else for while repeat function return next break in library require", constants: "TRUE FALSE NULL NA Inf NaN", capitals: false, ..C_LIKE },
        "dart" => Lang { decls: "class:c enum:e mixin:c extension:p typedef:t import:m", nest: true, triple: true, keywords: "abstract as assert async await break case catch class const continue covariant default deferred do dynamic else enum export extends extension external factory final finally for get hide if implements import in interface is late library mixin new on operator part required rethrow return sealed set show static super switch sync this throw try typedef var void when while with yield", types: "int double num bool String List Map Set Future Stream Object dynamic void", ..C_LIKE },
        "scala" => Lang { decls: "def:f class:c object:c trait:r val:v var:v type:t import:m package:o", nest: true, triple: true, keywords: "abstract case catch class def do else enum export extends extension final finally for given if implicit import lazy match new object override package private protected return sealed super then this throw trait try type using val var while with yield", ..C_LIKE },
        "zig" => Lang { decls: "fn:f const:v var:v", block: &[], keywords: "addrspace align allowzero and anyframe anytype asm async await break callconv catch comptime const continue defer else enum errdefer error export extern fn for if inline noalias nosuspend opaque or orelse packed pub resume return linksection struct suspend switch test threadlocal try union unreachable usingnamespace var volatile while", types: "bool void noreturn type anyerror anyopaque usize isize u8 u16 u32 u64 u128 i8 i16 i32 i64 i128 f16 f32 f64 f128 comptime_int comptime_float", constants: "true false null undefined", ..C_LIKE },
        "graphql" | "gql" => Lang { decls: "type:t interface:i enum:e input:s union:t scalar:t query:f mutation:f subscription:f fragment:f", line: &["#"], block: &[], triple: true, keywords: "query mutation subscription fragment on type interface union enum input scalar schema extend directive implements repeatable", ..C_LIKE },
        "powershell" | "ps1" | "pwsh" => Lang { decls: "function:f filter:f class:c enum:e", line: &["#"], block: &[("<#", "#>")], keywords: "begin break catch class continue data define do dynamicparam else elseif end enum exit filter finally for foreach from function hidden if in param process return static switch throw trap try until using var while", constants: "$true $false $null", any_case: true, capitals: false, dashes: true, ..C_LIKE },
        "dockerfile" | "docker" => Lang { line: &["#"], block: &[], keywords: "FROM RUN CMD LABEL MAINTAINER EXPOSE ENV ADD COPY ENTRYPOINT VOLUME USER WORKDIR ARG ONBUILD STOPSIGNAL HEALTHCHECK SHELL AS", any_case: true, capitals: false, dashes: true, ..C_LIKE },
        "makefile" | "make" | "mk" => Lang { line: &["#"], block: &[], keywords: "ifeq ifneq ifdef ifndef else endif include define endef export unexport override vpath", capitals: false, dashes: true, ..C_LIKE },
        _ => return None,
    })
}

fn word_in(list: &str, w: &[u8], any_case: bool) -> bool {
    list.split(' ').any(|k| if any_case { k.as_bytes().eq_ignore_ascii_case(w) } else { k.as_bytes() == w })
}

fn is_name_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 0x80
}

fn is_name(c: u8, dashes: bool) -> bool {
    is_name_start(c) || c.is_ascii_digit() || (dashes && c == b'-')
}

/// The tokens of code, brackets nesting.
fn code(t: &[u8], l: &Lang, out: &mut Vec<Node>) {
    let n = t.len();
    let mut i = 0;
    // The groups that are open: where each one's node is.
    let mut open: Vec<usize> = Vec::new();
    while i < n {
        let c = t[i];
        let depth = (open.len() + 1).min(255) as u8;
        if c == b' ' || c == b'\t' || c == b'\n' || c == b'\r' {
            i += 1;
            continue;
        }
        if let Some(m) = l.line.iter().find(|m| t[i..].starts_with(m.as_bytes())) {
            let from = i;
            i += m.len();
            while i < n && t[i] != b'\n' {
                i += 1;
            }
            out.push(Node { kind: COMMENT, depth, value: 0, from, to: i });
            continue;
        }
        if let Some((a, b)) = l.block.iter().find(|(a, _)| t[i..].starts_with(a.as_bytes())) {
            let from = i;
            i += a.len();
            let mut deep = 1;
            while i < n && deep > 0 {
                if t[i..].starts_with(b.as_bytes()) {
                    deep -= 1;
                    i += b.len();
                } else if l.nest && t[i..].starts_with(a.as_bytes()) {
                    deep += 1;
                    i += a.len();
                } else {
                    i += 1;
                }
            }
            out.push(Node { kind: COMMENT, depth, value: 0, from, to: i });
            continue;
        }
        if l.quotes.contains(&c) {
            let from = i;
            let three = l.triple && c != b'`' && i + 2 < n && t[i + 1] == c && t[i + 2] == c;
            let long = three || (l.triple && c == b'`');
            i += if three { 3 } else { 1 };
            while i < n {
                if t[i] == b'\\' {
                    i += 2;
                } else if three && t[i..].starts_with(&[c, c, c]) {
                    i += 3;
                    break;
                } else if !three && t[i] == c {
                    i += 1;
                    break;
                } else if t[i] == b'\n' && !long {
                    break;
                } else {
                    i += 1;
                }
            }
            i = i.min(n);
            // (A JSON key, or any string that names what follows it.)
            let mut k = i;
            while k < n && (t[k] == b' ' || t[k] == b'\t') {
                k += 1;
            }
            let key = k < n && t[k] == b':' && !l.capitals && l.keywords.is_empty();
            out.push(Node { kind: if key { PROPERTY } else { STRING }, depth, value: c, from, to: i });
            continue;
        }
        if c.is_ascii_digit() || (c == b'.' && i + 1 < n && t[i + 1].is_ascii_digit()) {
            let from = i;
            while i < n
                && (t[i].is_ascii_alphanumeric()
                    || t[i] == b'.'
                    || t[i] == b'_'
                    || ((t[i] == b'+' || t[i] == b'-')
                        && (t[i - 1] == b'e' || t[i - 1] == b'E')
                        && !t[from..].starts_with(b"0x")))
            {
                i += 1;
            }
            out.push(Node { kind: NUMBER, depth, value: 0, from, to: i });
            continue;
        }
        if is_name_start(c) || (c == b'@' && i + 1 < n && is_name_start(t[i + 1])) {
            let from = i;
            i += 1;
            while i < n && is_name(t[i], l.dashes) {
                i += 1;
            }
            let w = &t[from..i];
            let mut k = i;
            while k < n && (t[k] == b' ' || t[k] == b'\t') {
                k += 1;
            }
            let kind = if c == b'@' {
                META
            } else if word_in(l.keywords, w, l.any_case) {
                KEYWORD
            } else if word_in(l.types, w, l.any_case) {
                TYPE
            } else if word_in(l.constants, w, l.any_case) {
                CONSTANT
            } else if k < n && t[k] == b'(' {
                FUNCTION
            } else if l.capitals && c.is_ascii_uppercase() {
                TYPE
            } else {
                NAME
            };
            out.push(Node { kind, depth, value: 0, from, to: i });
            continue;
        }
        if c == b'(' || c == b'[' || c == b'{' {
            open.push(out.len());
            out.push(Node { kind: GROUP, depth, value: c, from: i, to: n });
            i += 1;
            continue;
        }
        if c == b')' || c == b']' || c == b'}' {
            let want = if c == b')' {
                b'('
            } else if c == b']' {
                b'['
            } else {
                b'{'
            };
            // It closes the nearest group it matches (and any left open inside that one).
            if let Some(at) = open.iter().rposition(|&g| out[g].value == want) {
                for &g in &open[at..] {
                    out[g].to = i + 1;
                }
                open.truncate(at);
            } else {
                out.push(Node { kind: PUNCT, depth, value: c, from: i, to: i + 1 });
            }
            i += 1;
            continue;
        }
        let op = |c: u8| b"+-*/%=!<>&|^~?:".contains(&c);
        let from = i;
        if op(c) {
            while i < n && op(t[i]) {
                i += 1;
            }
            out.push(Node { kind: OPERATOR, depth, value: 0, from, to: i });
        } else {
            i += 1;
            while i < n && t[i] & 0xc0 == 0x80 {
                i += 1;
            }
            out.push(Node { kind: PUNCT, depth, value: c, from, to: i });
        }
    }
}

/// A node with its children, while code's structure is worked out.
struct Tree {
    kind: u8,
    value: u8,
    from: usize,
    to: usize,
    kids: Vec<Tree>,
}

/// The flat list (a parent before its children, each with its depth) as a tree.
fn grow(nodes: &[Node], at: &mut usize, depth: u8) -> Vec<Tree> {
    let mut out = Vec::new();
    while *at < nodes.len() && nodes[*at].depth >= depth {
        let n = &nodes[*at];
        *at += 1;
        let kids = if *at < nodes.len() && nodes[*at].depth > depth { grow(nodes, at, depth + 1) } else { Vec::new() };
        out.push(Tree { kind: n.kind, value: n.value, from: n.from, to: n.to, kids });
    }
    out
}

/// And back.
fn flat(kids: &[Tree], depth: u8, out: &mut Vec<Node>) {
    for k in kids {
        out.push(Node { kind: k.kind, depth, value: k.value, from: k.from, to: k.to });
        flat(&k.kids, depth.saturating_add(1), out);
    }
}

/// How far the line that holds `at` is set in, and where that line starts.
fn line_of(t: &[u8], at: usize) -> (usize, usize) {
    let start = t[..at.min(t.len())].iter().rposition(|&c| c == b'\n').map(|p| p + 1).unwrap_or(0);
    let mut i = start;
    while i < t.len() && (t[i] == b' ' || t[i] == b'\t') {
        i += 1;
    }
    (i - start, start)
}

/// The structure over a run of tokens: declarations (from the language's own
/// words, and a name with parameters and a body in braces where the language
/// needs no word for a function), calls, and bodies. It does not know a
/// language's whole grammar: what stands between is left as its tokens.
fn shape(t: &[u8], l: &Lang, kids: Vec<Tree>) -> Vec<Tree> {
    let what = |k: &Tree| -> u8 {
        if k.kind != KEYWORD {
            return 0;
        }
        let w = &t[k.from..k.to];
        l.decls
            .split(' ')
            .find_map(|d| d.split_once(':').filter(|(word, _)| word.as_bytes() == w).map(|(_, c)| c.as_bytes()[0]))
            .unwrap_or(0)
    };
    let new_line = |a: &Tree, b: &Tree| t[a.to.min(t.len())..b.from.min(t.len())].contains(&b'\n');
    let mut out: Vec<Tree> = Vec::new();
    let mut kids: Vec<Option<Tree>> = kids.into_iter().map(Some).collect();
    let n = kids.len();
    let mut i = 0;
    while i < n {
        let k = kids[i].as_ref().unwrap();
        let w = what(k);
        // A name, its parameters, and a body in braces with little between: a function with no word for it.
        let mut bare = None;
        if w == 0
            && !l.indent
            && k.kind == FUNCTION
            && i + 1 < n
            && kids[i + 1].as_ref().is_some_and(|g| g.kind == GROUP && g.value == b'(')
        {
            let mut j = i + 2;
            while j < n && j < i + 9 {
                let x = kids[j].as_ref().unwrap();
                if x.kind == GROUP && x.value == b'{' {
                    bare = Some(j);
                    break;
                }
                if (x.kind == PUNCT && x.value != b'.')
                    || (x.kind == OPERATOR && &t[x.from..x.to] == b"=")
                    || (x.kind == GROUP && x.value != b'<')
                {
                    break;
                }
                j += 1;
            }
        }
        if w != 0 || bare.is_some() {
            // Where it ends.
            let mut j = i;
            if let Some(b) = bare {
                j = b;
            } else if l.indent && (w == b'f' || w == b'c' || w == b's') {
                let (own, _) = line_of(t, k.from);
                j = n - 1;
                let mut x = i + 1;
                while x < n {
                    let a = kids[x - 1].as_ref().unwrap();
                    let b = kids[x].as_ref().unwrap();
                    if new_line(a, b) && line_of(t, b.from).0 <= own {
                        j = x - 1;
                        break;
                    }
                    x += 1;
                }
            } else {
                j = n - 1;
                let mut x = i + 1;
                while x < n {
                    let a = kids[x - 1].as_ref().unwrap();
                    let b = kids[x].as_ref().unwrap();
                    // (A body in braces ends everything but a variable or an import, which may hold one.)
                    if w != b'v' && w != b'm' && b.kind == GROUP && b.value == b'{' {
                        j = x;
                        break;
                    }
                    if b.kind == PUNCT && b.value == b';' {
                        j = x;
                        break;
                    }
                    let carries = a.kind == OPERATOR
                        || (a.kind == PUNCT && (a.value == b',' || a.value == b'.'))
                        || b.kind == OPERATOR
                        || (b.kind == PUNCT && b.value == b'.');
                    if x > i + 1 && new_line(a, b) && !carries {
                        j = x - 1;
                        break;
                    }
                    x += 1;
                }
            }
            let head = kids[i].take().unwrap();
            let (from, to) = (head.from, kids[j].as_ref().unwrap().to);
            let mut inner: Vec<Tree> = Vec::new();
            let mut named = false;
            for x in i + 1..=j {
                let mut c = kids[x].take().unwrap();
                // The first name after the word is what is declared.
                if !named && (c.kind == NAME || c.kind == FUNCTION || c.kind == TYPE) {
                    c.kind = DEFINITION;
                    named = true;
                } else if c.kind == GROUP || c.kind == OPERATOR && &t[c.from..c.to] == b"=" {
                    // (Go writes who a method belongs to in brackets before its name: the name is still to come.)
                    let receiver = w == b'f'
                        && c.kind == GROUP
                        && c.value == b'('
                        && x < j
                        && kids[x + 1].as_ref().is_some_and(|n| n.kind == FUNCTION || n.kind == NAME);
                    if !receiver {
                        named = true;
                    }
                }
                inner.push(c);
            }
            let mut body = shape(t, l, inner);
            if w != b'v' && w != b'm' {
                if let Some(last) = body.last_mut() {
                    if last.kind == GROUP && last.value == b'{' {
                        last.kind = BLOCK;
                    }
                }
            }
            let mut all = Vec::with_capacity(body.len() + 1);
            let mut head = head;
            if bare.is_some() {
                head.kind = DEFINITION;
            }
            all.push(head);
            all.append(&mut body);
            out.push(Tree { kind: DECL, value: if bare.is_some() { b'f' } else { w }, from, to, kids: all });
            i = j + 1;
            continue;
        }
        let mut k = kids[i].take().unwrap();
        if k.kind == GROUP {
            k.kids = shape(t, l, core::mem::take(&mut k.kids));
            out.push(k);
        } else if k.kind == FUNCTION
            && i + 1 < n
            && kids[i + 1].as_ref().is_some_and(|g| g.kind == GROUP && g.value == b'(')
        {
            let mut g = kids[i + 1].take().unwrap();
            g.kids = shape(t, l, core::mem::take(&mut g.kids));
            out.push(Tree { kind: CALL, value: 0, from: k.from, to: g.to, kids: alloc::vec![k, g] });
            i += 1;
        } else {
            out.push(k);
        }
        i += 1;
    }
    out
}

/// Tags, their attributes and the text between (HTML, XML).
fn markup(t: &[u8], out: &mut Vec<Node>) {
    let n = t.len();
    let mut i = 0;
    while i < n {
        if t[i..].starts_with(b"<!--") {
            let from = i;
            while i < n && !t[i..].starts_with(b"-->") {
                i += 1;
            }
            i = (i + 3).min(n);
            out.push(Node { kind: COMMENT, depth: 1, value: 0, from, to: i });
        } else if t[i] == b'<'
            && i + 1 < n
            && (t[i + 1].is_ascii_alphabetic() || t[i + 1] == b'/' || t[i + 1] == b'!' || t[i + 1] == b'?')
        {
            let at = out.len();
            out.push(Node { kind: GROUP, depth: 1, value: b'<', from: i, to: n });
            i += 1;
            if i < n && (t[i] == b'/' || t[i] == b'!' || t[i] == b'?') {
                i += 1;
            }
            let from = i;
            while i < n && (is_name(t[i], true) || t[i] == b':') {
                i += 1;
            }
            out.push(Node { kind: TAG, depth: 2, value: 0, from, to: i });
            while i < n && t[i] != b'>' {
                let c = t[i];
                if c == b'"' || c == b'\'' {
                    let from = i;
                    i += 1;
                    while i < n && t[i] != c {
                        i += 1;
                    }
                    i = (i + 1).min(n);
                    out.push(Node { kind: STRING, depth: 2, value: c, from, to: i });
                } else if is_name_start(c) {
                    let from = i;
                    while i < n && (is_name(t[i], true) || t[i] == b':') {
                        i += 1;
                    }
                    out.push(Node { kind: ATTRIBUTE, depth: 2, value: 0, from, to: i });
                } else {
                    i += 1;
                }
            }
            i = (i + 1).min(n);
            out[at].to = i;
        } else {
            let from = i;
            while i < n
                && !(t[i] == b'<'
                    && i + 1 < n
                    && (t[i + 1].is_ascii_alphabetic() || t[i + 1] == b'/' || t[i + 1] == b'!' || t[i + 1] == b'?'))
            {
                i += 1;
            }
            if t[from..i].iter().any(|c| !c.is_ascii_whitespace()) {
                out.push(Node { kind: TEXT, depth: 1, value: 0, from, to: i });
            }
        }
    }
}

/// A diff: each line by its first character.
fn diff(t: &[u8], out: &mut Vec<Node>) {
    let mut i = 0;
    while i < t.len() {
        let end = t[i..].iter().position(|&c| c == b'\n').map(|p| i + p).unwrap_or(t.len());
        let line = &t[i..end];
        let kind = if line.starts_with(b"+++")
            || line.starts_with(b"---")
            || line.starts_with(b"@@")
            || line.starts_with(b"diff ")
            || line.starts_with(b"index ")
        {
            META
        } else if line.starts_with(b"+") {
            INSERTED
        } else if line.starts_with(b"-") {
            DELETED
        } else {
            TEXT
        };
        if end > i {
            out.push(Node { kind, depth: 1, value: 0, from: i, to: end });
        }
        i = end + 1;
    }
}

// ---- Markdown ----
//
// Two passes, as a reader makes them: the lines to blocks (`blocks`), then
// each block's text to what is inside it (`inline`), drawn into a tree of `M`
// in the order of the text, so that what depends on what came before (a
// heading's id, a footnote's number) comes out right. `markdown` at the end
// writes the tree as nodes and strings.

/// A node while the document is worked out. `from` and `to` are places in the
/// text as it is read here (see `markdown`: line ends made one kind, tabs that
/// set a line in made spaces).
struct M {
    kind: u8,
    value: u8,
    /// How many nodes deep it goes below itself.
    deep: u8,
    from: usize,
    to: usize,
    said: Option<Vec<u8>>,
    url: Option<Vec<u8>>,
    title: Option<Vec<u8>>,
    id: Option<Vec<u8>>,
    kids: Vec<M>,
}

/// Nothing is drawn deeper than this inside a block's text, or blocks inside
/// blocks: what is deeper is shown flat. (A text of ten thousand `>` must not
/// take the stack.)
const DEEP_INLINE: u8 = 60;
const DEEP_BLOCKS: u8 = 40;

fn node(kind: u8, value: u8, from: usize, to: usize, kids: Vec<M>) -> M {
    let deep = kids.iter().map(|k| k.deep + 1).max().unwrap_or(0);
    M { kind, value, deep, from, to, said: None, url: None, title: None, id: None, kids }
}

fn words(lit: Vec<u8>, from: usize, to: usize) -> M {
    let mut m = node(TEXT, 0, from, to, Vec::new());
    m.said = Some(lit);
    m
}

/// A line of what is being read: `a` to `b` in the text. `lazy`: it carries a
/// paragraph on from inside a quote or an item and looks like an underline,
/// which it is not.
#[derive(Clone, Copy)]
struct Line {
    a: usize,
    b: usize,
    lazy: bool,
}

/// Text for the inline pass: its bytes and, for each of them and for its end,
/// where that stands in the text (the lines of a paragraph in a quote are not
/// side by side there).
struct Txt {
    s: Vec<u8>,
    at: Vec<u32>,
}

impl Txt {
    fn new() -> Txt {
        Txt { s: Vec::new(), at: Vec::new() }
    }
    fn push(&mut self, t: &[u8], a: usize, b: usize) {
        self.s.extend_from_slice(&t[a..b]);
        self.at.extend((a..b).map(|p| p as u32));
    }
    fn one(&mut self, c: u8, at: usize) {
        self.s.push(c);
        self.at.push(at as u32);
    }
    fn seal(mut self, end: usize) -> Txt {
        self.at.push(end as u32);
        self
    }
    fn of(t: &[u8], a: usize, b: usize) -> Txt {
        let mut x = Txt::new();
        x.push(t, a, b);
        x.seal(b)
    }
    fn sub(&self, i: usize, j: usize) -> Txt {
        Txt { s: self.s[i..j].to_vec(), at: self.at[i..=j].to_vec() }
    }
    fn trimmed(&self) -> Txt {
        let (i, j) = trim(&self.s);
        self.sub(i, j)
    }
}

struct Ref {
    key: Vec<u8>,
    href: Vec<u8>,
    title: Option<Vec<u8>>,
}

/// What the whole document shares: the text, the link definitions and the
/// footnotes found, the ids given so far.
struct Cx<'a> {
    t: &'a [u8],
    /// The text does not end in a line end: its last line may be half written.
    open: bool,
    /// The text is still arriving.
    live: bool,
    refs: Vec<Ref>,
    /// Footnotes: each one's name and lines.
    notes: Vec<(Vec<u8>, Vec<Line>)>,
    /// The footnote that runs to the end of a text still arriving.
    last_note: Option<usize>,
    slugs: Vec<(Vec<u8>, u32)>,
    /// The footnotes the text points at, in the order it first does, and how often.
    order: Vec<Vec<u8>>,
    counts: Vec<u32>,
}

fn sp(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

fn white(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

fn blank(s: &[u8]) -> bool {
    s.iter().all(|&c| white(c))
}

fn trim(s: &[u8]) -> (usize, usize) {
    let mut i = 0;
    let mut j = s.len();
    while i < j && white(s[i]) {
        i += 1;
    }
    while j > i && white(s[j - 1]) {
        j -= 1;
    }
    (i, j)
}

fn lead(s: &[u8]) -> usize {
    s.iter().take_while(|&&c| c == b' ').count()
}

/// The character that starts at `i` (a space past the end), and the one before `i`.
fn char_at(s: &[u8], i: usize) -> char {
    if i >= s.len() {
        return ' ';
    }
    let mut j = i + 1;
    while j < s.len() && s[j] & 0xc0 == 0x80 {
        j += 1;
    }
    core::str::from_utf8(&s[i..j]).ok().and_then(|x| x.chars().next()).unwrap_or(' ')
}

fn char_before(s: &[u8], i: usize) -> char {
    if i == 0 {
        return ' ';
    }
    let mut j = i - 1;
    while j > 0 && s[j] & 0xc0 == 0x80 {
        j -= 1;
    }
    char_at(&s[..i], j)
}

/// Punctuation or a symbol, as the rules for emphasis count them.
fn punct(c: char) -> bool {
    let u = c as u32;
    if u < 0x80 {
        return (c as u8).is_ascii_punctuation();
    }
    matches!(u,
        0xa1..=0xa9 | 0xab | 0xac | 0xae..=0xb1 | 0xb4 | 0xb6..=0xb8 | 0xbb | 0xbf | 0xd7 | 0xf7
        | 0x2010..=0x2027 | 0x2030..=0x205e | 0x20a0..=0x20cf | 0x2190..=0x2bff
        | 0x3001..=0x3003 | 0x3008..=0x3020 | 0x3030 | 0x303d
        | 0xfe10..=0xfe19 | 0xfe30..=0xfe6b
        | 0xff01..=0xff0f | 0xff1a..=0xff20 | 0xff3b..=0xff40 | 0xff5b..=0xff65)
}

fn space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

/// The named characters people write; any other `&name;` stays as it is.
const NAMED: &[(&str, &str)] = &[
    ("colon", ":"),
    ("Tab", "\t"),
    ("NewLine", "\n"),
    ("sol", "/"),
    ("lpar", "("),
    ("rpar", ")"),
    ("amp", "&"),
    ("lt", "<"),
    ("gt", ">"),
    ("quot", "\""),
    ("apos", "'"),
    ("nbsp", "\u{a0}"),
    ("copy", "\u{a9}"),
    ("reg", "\u{ae}"),
    ("trade", "\u{2122}"),
    ("hellip", "\u{2026}"),
    ("mdash", "\u{2014}"),
    ("ndash", "\u{2013}"),
    ("lsquo", "\u{2018}"),
    ("rsquo", "\u{2019}"),
    ("ldquo", "\u{201c}"),
    ("rdquo", "\u{201d}"),
    ("sbquo", "\u{201a}"),
    ("bdquo", "\u{201e}"),
    ("laquo", "\u{ab}"),
    ("raquo", "\u{bb}"),
    ("bull", "\u{2022}"),
    ("middot", "\u{b7}"),
    ("deg", "\u{b0}"),
    ("plusmn", "\u{b1}"),
    ("times", "\u{d7}"),
    ("divide", "\u{f7}"),
    ("minus", "\u{2212}"),
    ("euro", "\u{20ac}"),
    ("pound", "\u{a3}"),
    ("yen", "\u{a5}"),
    ("cent", "\u{a2}"),
    ("sect", "\u{a7}"),
    ("para", "\u{b6}"),
    ("dagger", "\u{2020}"),
    ("Dagger", "\u{2021}"),
    ("larr", "\u{2190}"),
    ("rarr", "\u{2192}"),
    ("uarr", "\u{2191}"),
    ("darr", "\u{2193}"),
    ("harr", "\u{2194}"),
    ("lArr", "\u{21d0}"),
    ("rArr", "\u{21d2}"),
    ("hArr", "\u{21d4}"),
    ("le", "\u{2264}"),
    ("ge", "\u{2265}"),
    ("ne", "\u{2260}"),
    ("asymp", "\u{2248}"),
    ("equiv", "\u{2261}"),
    ("infin", "\u{221e}"),
    ("micro", "\u{b5}"),
    ("frac12", "\u{bd}"),
    ("frac14", "\u{bc}"),
    ("frac34", "\u{be}"),
    ("sup1", "\u{b9}"),
    ("sup2", "\u{b2}"),
    ("sup3", "\u{b3}"),
    ("not", "\u{ac}"),
    ("sum", "\u{2211}"),
    ("prod", "\u{220f}"),
    ("radic", "\u{221a}"),
    ("part", "\u{2202}"),
    ("nabla", "\u{2207}"),
    ("isin", "\u{2208}"),
    ("cap", "\u{2229}"),
    ("cup", "\u{222a}"),
    ("sub", "\u{2282}"),
    ("sup", "\u{2283}"),
    ("and", "\u{2227}"),
    ("or", "\u{2228}"),
    ("forall", "\u{2200}"),
    ("exist", "\u{2203}"),
    ("empty", "\u{2205}"),
    ("alpha", "\u{3b1}"),
    ("beta", "\u{3b2}"),
    ("gamma", "\u{3b3}"),
    ("delta", "\u{3b4}"),
    ("epsilon", "\u{3b5}"),
    ("theta", "\u{3b8}"),
    ("lambda", "\u{3bb}"),
    ("mu", "\u{3bc}"),
    ("pi", "\u{3c0}"),
    ("rho", "\u{3c1}"),
    ("sigma", "\u{3c3}"),
    ("tau", "\u{3c4}"),
    ("phi", "\u{3c6}"),
    ("chi", "\u{3c7}"),
    ("psi", "\u{3c8}"),
    ("omega", "\u{3c9}"),
    ("Gamma", "\u{393}"),
    ("Delta", "\u{394}"),
    ("Theta", "\u{398}"),
    ("Lambda", "\u{39b}"),
    ("Pi", "\u{3a0}"),
    ("Sigma", "\u{3a3}"),
    ("Phi", "\u{3a6}"),
    ("Psi", "\u{3a8}"),
    ("Omega", "\u{3a9}"),
    ("check", "\u{2713}"),
    ("cross", "\u{2717}"),
    ("star", "\u{2606}"),
    ("hearts", "\u{2665}"),
    ("spades", "\u{2660}"),
    ("clubs", "\u{2663}"),
    ("diams", "\u{2666}"),
    ("ensp", "\u{2002}"),
    ("emsp", "\u{2003}"),
    ("thinsp", "\u{2009}"),
    ("zwj", "\u{200d}"),
    ("zwnj", "\u{200c}"),
    ("shy", "\u{ad}"),
    ("iexcl", "\u{a1}"),
    ("iquest", "\u{bf}"),
    ("szlig", "\u{df}"),
    ("aacute", "\u{e1}"),
    ("eacute", "\u{e9}"),
    ("iacute", "\u{ed}"),
    ("oacute", "\u{f3}"),
    ("uacute", "\u{fa}"),
    ("agrave", "\u{e0}"),
    ("egrave", "\u{e8}"),
    ("auml", "\u{e4}"),
    ("ouml", "\u{f6}"),
    ("uuml", "\u{fc}"),
    ("Auml", "\u{c4}"),
    ("Ouml", "\u{d6}"),
    ("Uuml", "\u{dc}"),
    ("ntilde", "\u{f1}"),
    ("ccedil", "\u{e7}"),
    ("aring", "\u{e5}"),
    ("oslash", "\u{f8}"),
    ("aelig", "\u{e6}"),
];

/// An entity at `i` (`&name;`, `&#65;`, `&#x41;`): how long it is and what it
/// stands for, or nothing when it is not one this knows.
fn entity(s: &[u8], i: usize, out: &mut Vec<u8>) -> usize {
    let n = s.len();
    if i + 2 >= n || s[i] != b'&' {
        return 0;
    }
    let mut j = i + 1;
    if s[j] == b'#' {
        j += 1;
        let hex = j < n && (s[j] == b'x' || s[j] == b'X');
        if hex {
            j += 1;
        }
        let d = j;
        let mut v: u32 = 0;
        while j < n
            && j - d < if hex { 6 } else { 7 }
            && if hex { s[j].is_ascii_hexdigit() } else { s[j].is_ascii_digit() }
        {
            v = v * if hex { 16 } else { 10 } + (s[j] as char).to_digit(16).unwrap_or(0);
            j += 1;
        }
        if j == d || j >= n || s[j] != b';' {
            return 0;
        }
        let c = if v == 0 { '\u{fffd}' } else { char::from_u32(v).unwrap_or('\u{fffd}') };
        let mut buf = [0u8; 4];
        out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        return j + 1 - i;
    }
    if !s[j].is_ascii_alphabetic() {
        return 0;
    }
    let d = j;
    while j < n && j - d < 32 && s[j].is_ascii_alphanumeric() {
        j += 1;
    }
    if j - d < 2 || j >= n || s[j] != b';' {
        return 0;
    }
    match NAMED.iter().find(|(name, _)| name.as_bytes() == &s[d..j]) {
        Some((_, v)) => {
            out.extend_from_slice(v.as_bytes());
            j + 1 - i
        }
        None => 0,
    }
}

/// An address or a title as it is meant: backslashes before marks dropped, entities read.
fn unescape(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'\\' && i + 1 < s.len() && s[i + 1].is_ascii_punctuation() {
            out.push(s[i + 1]);
            i += 2;
            continue;
        }
        if s[i] == b'&' {
            let k = entity(s, i, &mut out);
            if k > 0 {
                i += k;
                continue;
            }
        }
        out.push(s[i]);
        i += 1;
    }
    out
}

/// May this address be linked to (or, with `picture`, shown)? http, https,
/// mailto, tel, or no scheme at all (a place in the app); a picture may also
/// be `data:image/…`. The characters a browser drops before it reads the
/// scheme are dropped here first.
fn allowed(u: &[u8], picture: bool) -> bool {
    let mut t: Vec<u8> = Vec::with_capacity(u.len());
    for c in st(u).chars() {
        let x = c as u32;
        if x <= 0x20
            || (0x7f..=0x9f).contains(&x)
            || x == 0xad
            || (0x200b..=0x200f).contains(&x)
            || (0x2028..=0x202f).contains(&x)
            || x == 0x2060
            || x == 0xfeff
        {
            continue;
        }
        for l in c.to_lowercase() {
            let mut buf = [0u8; 4];
            t.extend_from_slice(l.encode_utf8(&mut buf).as_bytes());
        }
    }
    let mut i = 0;
    if t.first().is_some_and(|c| c.is_ascii_lowercase()) {
        i = 1;
        while i < t.len() && (t[i].is_ascii_lowercase() || t[i].is_ascii_digit() || matches!(t[i], b'+' | b'.' | b'-'))
        {
            i += 1;
        }
    }
    if i == 0 || i >= t.len() || t[i] != b':' {
        return true;
    }
    let scheme = &t[..i];
    if scheme == b"http" || scheme == b"https" || scheme == b"mailto" || scheme == b"tel" {
        return true;
    }
    if !picture || !t.starts_with(b"data:image/") {
        return false;
    }
    let rest = &t[11..];
    ["png", "gif", "jpg", "jpeg", "webp", "avif", "bmp", "x-icon", "svg+xml"]
        .iter()
        .any(|k| rest.starts_with(k.as_bytes()) && rest.get(k.len()).is_some_and(|&c| c == b';' || c == b','))
}

/// An address as an attribute carries it: what an address may not hold is percent-coded.
fn address(u: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(u.len());
    let mut i = 0;
    while i < u.len() {
        let c = u[i];
        if c == b'%'
            && u.get(i + 1).is_some_and(|x| x.is_ascii_hexdigit())
            && u.get(i + 2).is_some_and(|x| x.is_ascii_hexdigit())
        {
            out.extend_from_slice(&u[i..i + 3]);
            i += 3;
            continue;
        }
        if c.is_ascii_alphanumeric() || b"-._~:/?#[]@!$&'()*+,;=%".contains(&c) {
            out.push(c);
        } else {
            out.push(b'%');
            out.push(b"0123456789ABCDEF"[(c >> 4) as usize]);
            out.push(b"0123456789ABCDEF"[(c & 15) as usize]);
        }
        i += 1;
    }
    out
}

fn st(s: &[u8]) -> &str {
    core::str::from_utf8(s).unwrap_or("")
}

/// A label as two of them are compared: trimmed, its spaces made one, in lower case.
fn label(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut gap = false;
    for c in st(s).trim().chars() {
        if c.is_whitespace() {
            gap = true;
            continue;
        }
        if gap {
            out.push(b' ');
            gap = false;
        }
        for l in c.to_lowercase() {
            let mut buf = [0u8; 4];
            out.extend_from_slice(l.encode_utf8(&mut buf).as_bytes());
        }
    }
    out
}

// ---- what is inside a block ----

/// A piece of a block's text while it is read: something finished, a run of
/// `*`, `_` or `~` that may yet open or close emphasis, or the place of a `[`.
enum Piece {
    Done(M),
    Run { ch: u8, n: usize, first: usize, at: usize, opens: bool, closes: bool },
    Bracket,
}

/// The words of nodes, as a picture's `alt` or a heading's id want them.
fn said_by(kids: &[M], out: &mut Vec<u8>) {
    for k in kids {
        match k.kind {
            TEXT | CODESPAN | NOTEREF => out.extend_from_slice(k.said.as_deref().unwrap_or(b"")),
            IMAGE | BREAK => {}
            _ => said_by(&k.kids, out),
        }
    }
}

/// Is there anything to see in these pieces?
fn some(a: &[Piece]) -> bool {
    a.iter().any(|x| match x {
        Piece::Done(m) => match m.kind {
            TEXT | CODESPAN => !blank(m.said.as_deref().unwrap_or(b"")),
            BREAK => false,
            _ => true,
        },
        Piece::Run { n, .. } => *n > 0,
        Piece::Bracket => true,
    })
}

/// Pieces as nodes: a run left over is its marks, and texts side by side are one.
fn finish(a: Vec<Piece>, x: &Txt) -> Vec<M> {
    let mut out: Vec<M> = Vec::with_capacity(a.len());
    for p in a {
        let m = match p {
            Piece::Done(m) => m,
            Piece::Run { ch, n, at, .. } => {
                if n == 0 {
                    continue;
                }
                words(alloc::vec![ch; n], x.at[at] as usize, x.at[at + n] as usize)
            }
            Piece::Bracket => continue,
        };
        if m.kind == TEXT {
            if let Some(last) = out.last_mut().filter(|l| l.kind == TEXT) {
                last.said.as_mut().unwrap().extend_from_slice(m.said.as_deref().unwrap_or(b""));
                last.from = last.from.min(m.from);
                last.to = last.to.max(m.to);
                continue;
            }
        }
        out.push(m);
    }
    out
}

/// A node around others. Past the depth that is drawn, what is inside is its words alone.
fn around(kind: u8, value: u8, from: usize, to: usize, mut kids: Vec<M>) -> M {
    if kids.iter().any(|k| k.deep + 1 >= DEEP_INLINE) {
        let mut said = Vec::new();
        said_by(&kids, &mut said);
        kids = alloc::vec![words(said, from, to)];
    }
    node(kind, value, from, to, kids)
}

/// No link stands inside a link: the inner ones give up their words.
fn unlink(kids: Vec<M>) -> Vec<M> {
    let mut out = Vec::with_capacity(kids.len());
    for mut k in kids {
        if k.kind == LINK {
            out.append(&mut unlink(k.kids));
        } else if k.kids.is_empty() {
            out.push(k);
        } else {
            k.kids = unlink(core::mem::take(&mut k.kids));
            out.push(k);
        }
    }
    out
}

/// Emphasis, by CommonMark's rule: a run that can close looks back for the
/// nearest run of its kind that can open. (The pieces already passed are
/// kept as a stack, so what a pair encloses is always at its top.)
fn emphasis(a: &mut Vec<Piece>, x: &Txt) {
    let input = core::mem::take(a);
    let mut done: Vec<Piece> = Vec::with_capacity(input.len());
    for mut piece in input {
        loop {
            let (cch, cn, cfirst, copens, cat) = match &piece {
                Piece::Run { ch, n, first, at, opens, closes: true } if *n > 0 => (*ch, *n, *first, *opens, *at),
                _ => break,
            };
            let mut found = None;
            let mut oi = done.len();
            // (No further back than this: a text of nothing but marks must not take for ever.)
            let low = oi.saturating_sub(4000);
            while oi > low {
                oi -= 1;
                if let Piece::Run { ch, n, first, opens: true, closes, .. } = &done[oi] {
                    if *ch != cch || *n == 0 {
                        continue;
                    }
                    if cch == b'~' {
                        if *first != cfirst {
                            continue;
                        }
                    } else if (*closes || copens) && (*first + cfirst) % 3 == 0 && !(*first % 3 == 0 && cfirst % 3 == 0)
                    {
                        continue;
                    }
                    found = Some(oi);
                    break;
                }
            }
            let Some(f) = found else { break };
            let (on, oat) = match &done[f] {
                Piece::Run { n, at, .. } => (*n, *at),
                _ => (0, 0),
            };
            let used = if cch == b'~' {
                cn.min(on)
            } else if on >= 2 && cn >= 2 {
                2
            } else {
                1
            };
            let kind = if cch == b'~' {
                STRIKE
            } else if used == 2 {
                STRONG
            } else {
                EMPHASIS
            };
            let inner = done.split_off(f + 1);
            // (The opening run gives its last marks, the closing one its first.)
            let from = x.at[oat + on - used] as usize;
            let to = x.at[cat + used] as usize;
            if on == used {
                done.pop();
            } else if let Piece::Run { n, .. } = &mut done[f] {
                *n -= used;
            }
            done.push(Piece::Done(around(kind, 0, from, to, finish(inner, x))));
            if let Piece::Run { n, at, .. } = &mut piece {
                *n -= used;
                *at += used;
            }
        }
        if !matches!(piece, Piece::Run { n: 0, .. }) {
            done.push(piece);
        }
    }
    *a = done;
}

/// While the text is arriving: a run that opened emphasis and has not met its
/// end is closed at the end of what has come.
fn close(a: &mut Vec<Piece>, x: &Txt) {
    let end = *x.at.last().unwrap_or(&0) as usize;
    let mut i = a.len();
    let mut closed = 0;
    while i > 0 && closed < 12 {
        i -= 1;
        let (ch, n, at) = match &a[i] {
            Piece::Run { ch, n, first, at, opens: true, closes: false } if *n > 0 && !(*ch == b'~' && *first != 2) => {
                (*ch, *n, *at)
            }
            _ => continue,
        };
        let rest: Vec<Piece> = a.drain(i + 1..).collect();
        if !some(&rest) {
            a.pop();
            a.extend(rest);
            continue;
        }
        closed += 1;
        a.pop();
        let from = x.at[at] as usize;
        let mut kids = finish(rest, x);
        if ch == b'~' {
            kids = alloc::vec![around(STRIKE, 0, from, end, kids)];
        } else {
            if n & 1 == 1 {
                kids = alloc::vec![around(EMPHASIS, 0, from, end, kids)];
            }
            if n >= 2 {
                kids = alloc::vec![around(STRONG, 0, from, end, kids)];
            }
        }
        a.extend(kids.into_iter().map(Piece::Done));
    }
}

/// The bare addresses a text holds (GitHub links them): http(s)://…, www.…,
/// and mail addresses. Each is where it starts, where it ends, and its address.
fn bare(s: &[u8]) -> Vec<(usize, usize, Vec<u8>)> {
    let n = s.len();
    let mut out: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    let host_char = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'-';
    let lower = |i: usize, w: &[u8]| i + w.len() <= n && s[i..i + w.len()].eq_ignore_ascii_case(w);
    let mut i = 0;
    while i < n {
        let c = s[i] | 0x20;
        let lead = if c == b'h' && lower(i, b"http://") {
            7
        } else if c == b'h' && lower(i, b"https://") {
            8
        } else if c == b'w' && lower(i, b"www.") {
            0
        } else {
            i += 1;
            continue;
        };
        let mut e = i;
        while e < n && !white(s[e]) && s[e] != b'<' {
            e += 1;
        }
        let before = char_before(s, i);
        if !(space(before) || matches!(before, '*' | '_' | '~' | '(')) {
            i = e;
            continue;
        }
        // What ends a sentence, or closes a bracket opened before it, is not the address's.
        loop {
            let was = e;
            while e > i && b"?!.,:*_~'\"".contains(&s[e - 1]) {
                e -= 1;
            }
            if e > i && s[e - 1] == b')' {
                let opened = s[i..e].iter().filter(|&&c| c == b'(').count();
                let closed = s[i..e].iter().filter(|&&c| c == b')').count();
                if closed > opened {
                    e -= 1;
                }
            }
            if e > i && s[e - 1] == b';' {
                let mut k = e - 1;
                while k > i && s[k - 1].is_ascii_alphanumeric() {
                    k -= 1;
                }
                if k > i && k < e - 1 && s[k - 1] == b'&' {
                    e = k - 1;
                }
            }
            if e == was {
                break;
            }
        }
        let www = lead == 0;
        let h = i + lead;
        let mut k = h;
        let mut dots = 0;
        loop {
            let from = k;
            while k < e && host_char(s[k]) {
                k += 1;
            }
            if k == from {
                // (A dot with no name after it is not the host's.)
                if dots > 0 {
                    dots -= 1;
                    k -= 1;
                }
                break;
            }
            if k < e && s[k] == b'.' {
                dots += 1;
                k += 1;
            } else {
                break;
            }
        }
        // A host there must be; one written `www.` has a name and an ending after it.
        if k == h || e <= h || (www && dots < 2) {
            i += 1;
            continue;
        }
        let mut href = Vec::with_capacity(e - i + 7);
        if www {
            href.extend_from_slice(b"http://");
        }
        href.extend_from_slice(&s[i..e]);
        out.push((i, e, href));
        i = e;
    }
    if s.contains(&b'@') {
        let local = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'+' | b'-');
        let mut done = 0;
        let mut mails = Vec::new();
        for at in 0..n {
            if s[at] != b'@' || at < done {
                continue;
            }
            let mut a = at;
            while a > done && local(s[a - 1]) {
                a -= 1;
            }
            if a == at {
                continue;
            }
            let mut e = at + 1;
            let mut dots = 0;
            loop {
                let from = e;
                while e < n && host_char(s[e]) {
                    e += 1;
                }
                if e == from {
                    if dots > 0 {
                        dots -= 1;
                        e -= 1;
                    }
                    break;
                }
                if e + 1 < n && s[e] == b'.' && host_char(s[e + 1]) {
                    dots += 1;
                    e += 1;
                } else {
                    break;
                }
            }
            if dots == 0 || e == at + 1 {
                continue;
            }
            done = e;
            let last = s[e - 1];
            let after = if e < n { s[e] } else { 0 };
            let before = if a > 0 { s[a - 1] } else { 0 };
            if last == b'-' || last == b'_' || after == b'@' || before == b'/' || before == b':' {
                continue;
            }
            if out.iter().any(|x| a < x.1 && e > x.0) {
                continue;
            }
            let mut href = b"mailto:".to_vec();
            href.extend_from_slice(&s[a..e]);
            mails.push((a, e, href));
        }
        if !mails.is_empty() {
            out.append(&mut mails);
            out.sort_by_key(|x| x.0);
        }
    }
    out
}

/// What follows a `]`.
enum Target {
    /// A link: where it ends, its address, its title.
    To(usize, Vec<u8>, Option<Vec<u8>>),
    /// Still being written (the text is arriving): the rest of the text is its.
    Pending,
    /// Its definition has not arrived yet: a link without an address, to here.
    Waiting(usize),
    None,
}

fn target(s: &[u8], i: usize, words_of: &[u8], picture: bool, cx: &Cx, tail: bool) -> Target {
    let n = s.len();
    let skip = |mut i: usize| {
        while i < n && (s[i] == b' ' || s[i] == b'\t' || s[i] == b'\n') {
            i += 1;
        }
        i
    };
    let mut hit = false;
    if i < n && s[i] == b'(' {
        let mut q = skip(i + 1);
        let mut href: &[u8] = b"";
        let mut title: Option<&[u8]> = None;
        let mut ok = true;
        if q < n && s[q] == b'<' {
            let mut e = q + 1;
            while e < n && s[e] != b'>' && s[e] != b'<' && s[e] != b'\n' {
                if s[e] == b'\\' {
                    e += 1;
                }
                e += 1;
            }
            if e >= n {
                hit = true;
            }
            if e < n && s[e] == b'>' {
                href = &s[q + 1..e];
                q = e + 1;
            } else {
                ok = false;
            }
        } else {
            let mut e = q;
            let mut depth = 0;
            while e < n {
                let ch = s[e];
                if ch == b'\\' && e + 1 < n && s[e + 1].is_ascii_punctuation() {
                    e += 2;
                    continue;
                }
                if ch == b'(' {
                    depth += 1;
                } else if ch == b')' {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                } else if ch <= b' ' {
                    break;
                }
                e += 1;
            }
            if e >= n {
                hit = true;
            }
            if depth > 0 {
                ok = false;
            } else {
                href = &s[q..e.min(n)];
                q = e.min(n);
            }
        }
        if ok {
            let q0 = q;
            q = skip(q);
            if q > q0 && q < n && (s[q] == b'"' || s[q] == b'\'' || s[q] == b'(') {
                let closer = if s[q] == b'(' { b')' } else { s[q] };
                let mut e = q + 1;
                while e < n && s[e] != closer {
                    if s[e] == b'\\' {
                        e += 1;
                    }
                    e += 1;
                }
                if e < n {
                    title = Some(&s[q + 1..e]);
                    q = skip(e + 1);
                } else {
                    hit = true;
                    ok = false;
                }
            }
            if ok {
                if q >= n {
                    hit = true;
                } else if s[q] == b')' {
                    return Target::To(q + 1, unescape(href), title.map(unescape));
                }
            }
        }
        if tail && hit {
            return Target::Pending;
        }
    }
    // (A name is no longer than 999 characters: longer words are no reference.)
    let find = |key: &[u8]| cx.refs.iter().find(|r| r.key == key);
    let short = words_of.len() <= 999;
    if i < n && s[i] == b'[' {
        let mut e = i + 1;
        while e < n && s[e] != b']' && s[e] != b'[' && e - i < 1001 {
            if s[e] == b'\\' {
                e += 1;
            }
            e += 1;
        }
        if e < n && s[e] == b']' {
            let raw = &s[i + 1..e];
            let named = !blank(raw);
            if let Some(r) =
                Some(if named { raw } else { words_of }).filter(|w| w.len() <= 999).and_then(|w| find(&label(w)))
            {
                return Target::To(e + 1, r.href.clone(), r.title.clone());
            }
            if cx.live && !picture && !blank(words_of) {
                return Target::Waiting(e + 1);
            }
            if named {
                return Target::None;
            }
        } else if tail && e >= n {
            return Target::Pending;
        }
    }
    if let Some(r) = Some(words_of).filter(|_| short && !cx.refs.is_empty()).and_then(|w| find(&label(w))) {
        return Target::To(i, r.href.clone(), r.title.clone());
    }
    let boxed = words_of.len() == 1 && matches!(words_of[0], b' ' | b'x' | b'X');
    if tail && i >= n && !blank(words_of) && !boxed && words_of[0] != b'^' {
        Target::Pending
    } else {
        Target::None
    }
}

/// A footnote's number in the text: which footnote (counted in the order the
/// text first points at them) and its id.
fn point(cx: &mut Cx, key: Vec<u8>) -> (usize, Vec<u8>) {
    let n = match cx.order.iter().position(|k| *k == key) {
        Some(p) => p,
        None => {
            cx.order.push(key);
            cx.counts.push(0);
            cx.order.len() - 1
        }
    };
    cx.counts[n] += 1;
    let mut id = b"fnref-".to_vec();
    number(n as u32 + 1, &mut id);
    if cx.counts[n] > 1 {
        id.push(b'-');
        number(cx.counts[n], &mut id);
    }
    (n + 1, id)
}

fn number(mut n: u32, out: &mut Vec<u8>) {
    let at = out.len();
    loop {
        out.insert(at, b'0' + (n % 10) as u8);
        n /= 10;
        if n == 0 {
            break;
        }
    }
}

/// `[^name]` at `i`: where the name ends, or 0.
fn note_name(s: &[u8], i: usize) -> usize {
    if !s[i..].starts_with(b"[^") {
        return 0;
    }
    let mut e = i + 2;
    while e < s.len() && s[e] != b']' && !white(s[e]) {
        e += 1;
    }
    if e > i + 2 && e < s.len() && s[e] == b']' {
        e
    } else {
        0
    }
}

/// An open bracket: where its piece is, whether it is a picture's, whether it
/// may still be a link (not once a link has closed after it), where its words start.
struct Open {
    piece: usize,
    picture: bool,
    active: bool,
    start: usize,
}

/// What is inside a block: emphasis, strong, struck text, code, links,
/// pictures, footnote numbers, line breaks, text. `tail`: this is the end of
/// a text still arriving, and what is unfinished is finished for it.
fn inline(x: &Txt, cx: &mut Cx, tail: bool) -> Vec<M> {
    let mut n = x.s.len();
    if tail {
        if n > 0 && matches!(x.s[n - 1], b'*' | b'_' | b'~') {
            while n > 0 && matches!(x.s[n - 1], b'*' | b'_' | b'~') {
                n -= 1;
            }
        } else if n > 0 && matches!(x.s[n - 1], b'!' | b'<' | b'\\') {
            n -= 1;
        }
        while n > 0 && sp(x.s[n - 1]) {
            n -= 1;
        }
    }
    let s = &x.s[..n];
    let at = |i: usize| x.at[i.min(x.s.len())] as usize;
    let mut out: Vec<Piece> = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    let urls = bare(s);
    let mut ui = 0;
    let mut p = 0;
    // For each length of a run of backticks: no run of that length is left to close one.
    let mut no_close = [false; 16];
    let text = |out: &mut Vec<Piece>, a: usize, b: usize| {
        if b > a {
            out.push(Piece::Done(words(s[a..b].to_vec(), at(a), at(b))));
        }
    };
    let said = |out: &mut Vec<Piece>, lit: &[u8], a: usize, b: usize| {
        out.push(Piece::Done(words(lit.to_vec(), at(a), at(b))));
    };
    while p < n {
        let c = s[p];
        while ui < urls.len() && urls[ui].0 < p {
            ui += 1;
        }
        if ui < urls.len() && urls[ui].0 == p {
            let (_, e, href) = &urls[ui];
            let mut m = node(LINK, 0, at(p), at(*e), alloc::vec![words(s[p..*e].to_vec(), at(p), at(*e))]);
            m.url = Some(address(href));
            out.push(Piece::Done(m));
            p = *e;
            continue;
        }
        if c == b'\\' {
            if p + 1 < n && s[p + 1] == b'\n' {
                out.push(Piece::Done(node(BREAK, 0, at(p), at(p + 1), Vec::new())));
                text(&mut out, p + 1, p + 2);
                p += 2;
                while p < n && s[p] == b' ' {
                    p += 1;
                }
                continue;
            }
            if p + 1 < n && s[p + 1].is_ascii_punctuation() {
                text(&mut out, p + 1, p + 2);
                p += 2;
                continue;
            }
            text(&mut out, p, p + 1);
            p += 1;
            continue;
        }
        if c == b'`' {
            let mut e = p;
            while e < n && s[e] == b'`' {
                e += 1;
            }
            let k = e - p;
            let mut found = None;
            if k >= 16 || !no_close[k] {
                let mut q = e;
                while q < n {
                    if s[q] != b'`' {
                        q += 1;
                        continue;
                    }
                    let mut r = q;
                    while r < n && s[r] == b'`' {
                        r += 1;
                    }
                    if r - q == k {
                        found = Some(q);
                        break;
                    }
                    q = r;
                }
                if found.is_none() && k < 16 {
                    no_close[k] = true;
                }
            }
            let span = |body: &[u8]| {
                let mut b: Vec<u8> = body.iter().map(|&c| if c == b'\n' { b' ' } else { c }).collect();
                if b.len() > 1 && b[0] == b' ' && b[b.len() - 1] == b' ' && !blank(&b) {
                    b.pop();
                    b.remove(0);
                }
                b
            };
            match found {
                Some(f) => {
                    let mut m = node(CODESPAN, 0, at(p), at(f + k), Vec::new());
                    m.said = Some(span(&s[e..f]));
                    out.push(Piece::Done(m));
                    p = f + k;
                }
                None if tail => {
                    let mut end = n;
                    while end > e && s[end - 1] == b'`' {
                        end -= 1;
                    }
                    if !blank(&s[e..end]) {
                        let mut m = node(CODESPAN, 0, at(p), at(n), Vec::new());
                        m.said = Some(span(&s[e..end]));
                        out.push(Piece::Done(m));
                    }
                    p = n;
                }
                None => {
                    text(&mut out, p, e);
                    p = e;
                }
            }
            continue;
        }
        if c == b'<' {
            // <scheme:address> and <mail@address>.
            let mut e = p + 1;
            let mut scheme = false;
            if e < n && s[e].is_ascii_alphabetic() {
                e += 1;
                while e < n && e - p - 1 < 32 && (s[e].is_ascii_alphanumeric() || matches!(s[e], b'+' | b'.' | b'-')) {
                    e += 1;
                }
                if e - p - 1 >= 2 && e < n && s[e] == b':' {
                    scheme = true;
                    e += 1;
                    while e < n && !white(s[e]) && s[e] != b'<' && s[e] != b'>' {
                        e += 1;
                    }
                }
            }
            if scheme && e < n && s[e] == b'>' {
                if allowed(&s[p + 1..e], false) {
                    let mut m =
                        node(LINK, 0, at(p), at(e + 1), alloc::vec![words(s[p + 1..e].to_vec(), at(p + 1), at(e))]);
                    m.url = Some(address(&s[p + 1..e]));
                    out.push(Piece::Done(m));
                    p = e + 1;
                    continue;
                }
            } else {
                let whole = scheme && e >= n;
                let mut e = p + 1;
                while e < n && (s[e].is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&s[e])) {
                    e += 1;
                }
                if e > p + 1 && e < n && s[e] == b'@' {
                    let host = e + 1;
                    let mut k = host;
                    let mut good;
                    loop {
                        let from = k;
                        while k < n && (s[k].is_ascii_alphanumeric() || s[k] == b'-') {
                            k += 1;
                        }
                        good = k > from && s[from] != b'-' && s[k - 1] != b'-';
                        if good && k < n && s[k] == b'.' {
                            k += 1;
                        } else {
                            break;
                        }
                    }
                    if good && k < n && s[k] == b'>' {
                        let mut href = b"mailto:".to_vec();
                        href.extend_from_slice(&s[p + 1..k]);
                        let mut m =
                            node(LINK, 0, at(p), at(k + 1), alloc::vec![words(s[p + 1..k].to_vec(), at(p + 1), at(k))]);
                        m.url = Some(address(&href));
                        out.push(Piece::Done(m));
                        p = k + 1;
                        continue;
                    }
                }
                // One on its way: <scheme:… to the end, or the start of http or mailto.
                let rest = &s[p + 1..];
                let coming = whole || (!rest.is_empty() && (b"https".starts_with(rest) || b"mailto".starts_with(rest)));
                if tail && coming {
                    out.push(Piece::Done(node(
                        LINK,
                        1,
                        at(p),
                        at(n),
                        alloc::vec![words(rest.to_vec(), at(p + 1), at(n))],
                    )));
                    p = n;
                    continue;
                }
            }
            text(&mut out, p, p + 1);
            p += 1;
            continue;
        }
        if c == b'&' {
            let mut lit = Vec::new();
            let k = entity(s, p, &mut lit);
            if k > 0 {
                said(&mut out, &lit, p, p + k);
                p += k;
            } else {
                text(&mut out, p, p + 1);
                p += 1;
            }
            continue;
        }
        if c == b'\n' {
            text(&mut out, p, p + 1);
            p += 1;
            while p < n && s[p] == b' ' {
                p += 1;
            }
            continue;
        }
        if c == b'*' || c == b'_' || c == b'~' {
            let mut e = p;
            while e < n && s[e] == c {
                e += 1;
            }
            let k = e - p;
            if c == b'~' && k > 2 {
                text(&mut out, p, e);
                p = e;
                continue;
            }
            // (A character past the ones a page counts in one unit is, to these rules, a letter.)
            let seen = |c: char| if c as u32 > 0xffff { 'a' } else { c };
            let before = seen(char_before(s, p));
            let after = seen(char_at(s, e));
            let (wb, wa, pb, pa) = (space(before), space(after), punct(before), punct(after));
            let left = !wa && (!pa || wb || pb);
            let right = !wb && (!pb || wa || pa);
            out.push(Piece::Run {
                ch: c,
                n: k,
                first: k,
                at: p,
                opens: if c == b'_' { left && (!right || pb) } else { left },
                closes: if c == b'_' { right && (!left || pa) } else { right },
            });
            p = e;
            continue;
        }
        if c == b'!' && p + 1 < n && s[p + 1] == b'[' {
            open.push(Open { piece: out.len(), picture: true, active: true, start: p + 2 });
            out.push(Piece::Bracket);
            p += 2;
            continue;
        }
        if c == b'[' {
            let e = note_name(s, p);
            if e > 0 {
                let key = label(&s[p + 2..e]);
                if cx.live || cx.notes.iter().any(|f| f.0 == key) {
                    let (n, id) = point(cx, key);
                    let mut m = node(NOTEREF, 0, at(p), at(e + 1), Vec::new());
                    let mut lit = Vec::new();
                    number(n as u32, &mut lit);
                    m.said = Some(lit);
                    m.id = Some(id);
                    out.push(Piece::Done(m));
                    p = e + 1;
                    continue;
                }
            }
            // (A footnote's number half written: it waits.)
            if tail && s[p..].starts_with(b"[^") && !s[p + 2..].iter().any(|&c| c == b']' || white(c)) {
                p = n;
                continue;
            }
            open.push(Open { piece: out.len(), picture: false, active: true, start: p + 1 });
            out.push(Piece::Bracket);
            p += 1;
            continue;
        }
        if c == b']' {
            let Some(o) = open.pop() else {
                text(&mut out, p, p + 1);
                p += 1;
                continue;
            };
            let from = if o.picture { o.start - 2 } else { o.start - 1 };
            let found = if o.active { target(s, p + 1, &s[o.start..p], o.picture, cx, tail) } else { Target::None };
            if let Target::None = found {
                out[o.piece] = Piece::Done(words(s[from..o.start].to_vec(), at(from), at(o.start)));
                text(&mut out, p, p + 1);
                p += 1;
                continue;
            }
            let mut inner: Vec<Piece> = out.drain(o.piece + 1..).collect();
            out.pop();
            emphasis(&mut inner, x);
            match found {
                Target::Pending | Target::Waiting(_) => {
                    let (end, pending) = if let Target::Waiting(e) = found { (e, false) } else { (n, true) };
                    if !o.picture {
                        if pending {
                            close(&mut inner, x);
                        }
                        let kids = unlink(finish(inner, x));
                        out.push(Piece::Done(around(LINK, 1, at(from), at(end), kids)));
                    }
                    p = end;
                }
                Target::To(end, href, title) => {
                    let kids = finish(inner, x);
                    if o.picture {
                        let mut alt = Vec::new();
                        said_by(&kids, &mut alt);
                        if allowed(&href, true) {
                            let mut m = node(IMAGE, 0, at(from), at(end), Vec::new());
                            m.said = Some(alt);
                            m.url = Some(address(&href));
                            m.title = title.filter(|t| !t.is_empty());
                            out.push(Piece::Done(m));
                        } else {
                            out.push(Piece::Done(words(alt, at(from), at(end))));
                        }
                    } else {
                        if allowed(&href, false) {
                            let mut m = around(LINK, 0, at(from), at(end), unlink(kids));
                            m.url = Some(address(&href));
                            m.title = title.filter(|t| !t.is_empty());
                            out.push(Piece::Done(m));
                        } else {
                            out.extend(kids.into_iter().map(Piece::Done));
                        }
                        for b in open.iter_mut().filter(|b| !b.picture) {
                            b.active = false;
                        }
                    }
                    p = end;
                }
                Target::None => {}
            }
            continue;
        }
        // Plain text, up to the next character that means something.
        let stop = if ui < urls.len() { urls[ui].0 } else { n };
        let mut e = p + 1;
        while e < stop && !b"\\`*_~[]!<&\n".contains(&s[e]) {
            e += 1;
        }
        if e < n && s[e] == b'\n' {
            let mut k = e;
            while k > p && s[k - 1] == b' ' {
                k -= 1;
            }
            text(&mut out, p, k);
            if e - k >= 2 {
                out.push(Piece::Done(node(BREAK, 0, at(k), at(e), Vec::new())));
            }
            text(&mut out, e, e + 1);
            p = e + 1;
            while p < n && s[p] == b' ' {
                p += 1;
            }
            continue;
        }
        text(&mut out, p, e);
        p = e;
    }
    if tail {
        // A bracket still open at the end: a link on its way.
        if let Some(o) = open.pop() {
            let mut rest: Vec<Piece> = out.drain(o.piece + 1..).collect();
            out.pop();
            if !o.picture && some(&rest) {
                let from = o.start - 1;
                emphasis(&mut rest, x);
                close(&mut rest, x);
                let kids = unlink(finish(rest, x));
                out.push(Piece::Done(around(LINK, 1, at(from), at(n), kids)));
            }
        }
    }
    for o in open {
        let from = if o.picture { o.start - 2 } else { o.start - 1 };
        out[o.piece] = Piece::Done(words(s[from..o.start].to_vec(), at(from), at(o.start)));
    }
    emphasis(&mut out, x);
    if tail {
        close(&mut out, x);
    }
    let mut kids = finish(out, x);
    if tail {
        // Nothing but space is left at the end.
        while let Some(last) = kids.last_mut().filter(|l| l.kind == TEXT) {
            let lit = last.said.as_mut().unwrap();
            while lit.last().is_some_and(|&c| white(c)) {
                lit.pop();
            }
            if lit.is_empty() {
                kids.pop();
            } else {
                break;
            }
        }
    }
    kids
}

// ---- blocks ----

/// A fence's opening line: its mark, how many of it, and where what follows starts.
fn fence_of(s: &[u8]) -> Option<(u8, usize, usize)> {
    let i = lead(s);
    if i > 3 || i >= s.len() || !(s[i] == b'`' || s[i] == b'~') {
        return None;
    }
    let mut e = i;
    while e < s.len() && s[e] == s[i] {
        e += 1;
    }
    if e - i < 3 {
        return None;
    }
    let mut r = e;
    while r < s.len() && sp(s[r]) {
        r += 1;
    }
    Some((s[i], e - i, r))
}

/// The same, as a fence that may open: backticks take no backtick after them.
fn fence(s: &[u8]) -> Option<(u8, usize, usize)> {
    fence_of(s).filter(|&(mark, _, rest)| !(mark == b'`' && s[rest..].contains(&b'`')))
}

/// Inside the fence `f`, or in none: how that is after the line `s`.
fn fence_step(f: Option<(u8, usize)>, s: &[u8]) -> Option<(u8, usize)> {
    match f {
        None => fence(s).map(|(mark, len, _)| (mark, len)),
        Some((mark, len)) => match fence_of(s) {
            Some((m, l, rest)) if m == mark && l >= len && blank(&s[rest..]) => None,
            _ => f,
        },
    }
}

/// `# A heading`: its level and where its words start and end.
fn atx(s: &[u8]) -> Option<(u8, usize, usize)> {
    let i = lead(s);
    if i > 3 {
        return None;
    }
    let mut h = i;
    while h < s.len() && s[h] == b'#' {
        h += 1;
    }
    if h == i || h - i > 6 || (h < s.len() && !sp(s[h])) {
        return None;
    }
    let mut a = h;
    while a < s.len() && sp(s[a]) {
        a += 1;
    }
    // Closing hashes go, if a space stands before them (or they are all there is).
    let mut b = s.len();
    while b > a && sp(s[b - 1]) {
        b -= 1;
    }
    let mut k = b;
    while k > a && s[k - 1] == b'#' {
        k -= 1;
    }
    if k < b && (k == a || sp(s[k - 1])) {
        b = k;
    }
    let (x, y) = trim(&s[a..b]);
    Some(((h - i) as u8, a + x, a + y))
}

/// A line of three or more `*`, `-` or `_` and nothing else.
fn rule(s: &[u8]) -> bool {
    let i = lead(s);
    if i > 3 || i >= s.len() || !matches!(s[i], b'*' | b'-' | b'_') {
        return false;
    }
    s[i..].iter().all(|&c| c == s[i] || sp(c)) && s[i..].iter().filter(|&&c| c == s[i]).count() >= 3
}

fn quoted(s: &[u8]) -> bool {
    let i = lead(s);
    i <= 3 && i < s.len() && s[i] == b'>'
}

/// A line of `=` or of `-` under a paragraph: 1 or 2, the heading it makes.
fn underline(s: &[u8]) -> u8 {
    let i = lead(s);
    if i > 3 || i >= s.len() || !(s[i] == b'=' || s[i] == b'-') {
        return 0;
    }
    let mut e = i;
    while e < s.len() && s[e] == s[i] {
        e += 1;
    }
    if !s[e..].iter().all(|&c| sp(c)) {
        return 0;
    }
    if s[i] == b'=' {
        1
    } else {
        2
    }
}

/// A list item's marker: a bullet or a number, how far its text is set in.
struct Marker {
    numbered: bool,
    /// The bullet, or what follows the number: another one starts another list.
    key: u8,
    number: u32,
    /// The number is written `1`.
    one: bool,
    /// Where the marker ends, how many spaces follow it, and where they end.
    end: usize,
    gap: usize,
    all: usize,
}

fn marker(s: &[u8]) -> Option<Marker> {
    let mut i = lead(s);
    if i > 3 || i >= s.len() {
        return None;
    }
    let (numbered, key, number, one);
    if matches!(s[i], b'-' | b'+' | b'*') {
        (numbered, key, number, one) = (false, s[i], 0, false);
        i += 1;
    } else {
        let d = i;
        let mut v: u32 = 0;
        while i < s.len() && s[i].is_ascii_digit() && i - d < 9 {
            v = v * 10 + (s[i] - b'0') as u32;
            i += 1;
        }
        if i == d || i >= s.len() || !(s[i] == b'.' || s[i] == b')') {
            return None;
        }
        (numbered, key, number, one) = (true, s[i], v, &s[d..i] == b"1");
        i += 1;
    }
    let gap = s[i..].iter().take_while(|&&c| sp(c)).count();
    if gap == 0 && i < s.len() {
        return None;
    }
    Some(Marker { numbered, key, number, one, end: i, gap, all: i + gap })
}

/// `[^name]: words`: where the name ends and the words start.
fn note_start(s: &[u8]) -> Option<(usize, usize, usize)> {
    let i = lead(s);
    if i > 3 {
        return None;
    }
    let e = note_name(s, i);
    if e == 0 || s.get(e + 1) != Some(&b':') {
        return None;
    }
    let mut r = e + 2;
    while r < s.len() && sp(s[r]) {
        r += 1;
    }
    Some((i + 2, e, r))
}

/// While the text is arriving: a last line that is only the start of
/// something (a list marker, a rule, an underline, a heading's #, a fence).
fn waits(s: &[u8]) -> bool {
    let (a, b) = trim(s);
    let core = &s[a..b];
    if core.is_empty() {
        return s.windows(2).any(|w| w == b"  ");
    }
    let all = |set: &[u8]| core.iter().all(|c| set.contains(c));
    // (Two or more of `-_*=` and spaces: a space beside a lone mark counts.)
    let beside = (a > 0 && s[a - 1] == b' ') || (b < s.len() && s[b] == b' ');
    (core.len() == 1 && all(b"-+*="))
        || ((core.len() >= 2 || beside) && all(b"-_*= "))
        || (core.len() <= 6 && all(b"#"))
        || all(b"`")
        || all(b"~")
        || {
            let d = core.iter().take_while(|c| c.is_ascii_digit()).count();
            (1..=9).contains(&d) && (d == core.len() || (d + 1 == core.len() && matches!(core[d], b'.' | b')')))
        }
}

/// Would this line end a paragraph that is open?
fn starts(s: &[u8]) -> bool {
    if lead(s) >= 4 {
        return false;
    }
    atx(s).is_some()
        || fence(s).is_some()
        || rule(s)
        || quoted(s)
        || marker(s).is_some_and(|m| (!m.numbered || m.one) && !blank(&s[m.all..]))
}

/// Could a line after this one carry it on?
fn carries(s: &[u8], lazy: bool) -> bool {
    lazy || (!blank(s) && !rule(s) && atx(s).is_none() && fence_of(s).is_none())
}

/// The cells of a table's line, each trimmed; `\|` is a bar inside a cell.
fn cells(t: &[u8], l: Line) -> Vec<Txt> {
    let (x, y) = trim(&t[l.a..l.b]);
    let (mut a, b) = (l.a + x, l.a + y);
    if a < b && t[a] == b'|' {
        a += 1;
    }
    let mut out = Vec::new();
    let mut cur = Txt::new();
    let mut i = a;
    while i < b {
        let c = t[i];
        if c == b'\\' && i + 1 < b && t[i + 1] == b'|' {
            cur.one(b'|', i + 1);
            i += 2;
        } else if c == b'\\' && i + 1 < b {
            cur.push(t, i, i + 2);
            i += 2;
        } else if c == b'|' {
            out.push(cur.seal(i).trimmed());
            cur = Txt::new();
            i += 1;
        } else {
            cur.one(c, i);
            i += 1;
        }
    }
    if !blank(&cur.s) || out.is_empty() {
        out.push(cur.seal(b).trimmed());
    }
    out
}

/// The line under a table's head: how each column is set (1 left, 2 middle,
/// 3 right, 0 not said), or nothing if it is not such a line.
fn sides(t: &[u8], l: Line) -> Option<Vec<u8>> {
    let s = &t[l.a..l.b];
    if !s.contains(&b'|') {
        return None;
    }
    let n = s.len();
    let skip = |mut i: usize| {
        while i < n && sp(s[i]) {
            i += 1;
        }
        i
    };
    let cell = |mut i: usize| -> Option<usize> {
        if i < n && s[i] == b':' {
            i += 1;
        }
        let d = i;
        while i < n && s[i] == b'-' {
            i += 1;
        }
        if i == d {
            return None;
        }
        if i < n && s[i] == b':' {
            i += 1;
        }
        Some(skip(i))
    };
    let mut i = skip(0);
    if i < n && s[i] == b'|' {
        i = skip(i + 1);
    }
    i = cell(i)?;
    while i < n && s[i] == b'|' {
        let k = skip(i + 1);
        match cell(k) {
            Some(e) => i = e,
            None => {
                i = k;
                break;
            }
        }
    }
    if i < n {
        return None;
    }
    Some(
        cells(t, l)
            .iter()
            .map(|c| match (c.s.first() == Some(&b':'), c.s.last() == Some(&b':')) {
                (true, true) => 2,
                (true, false) => 1,
                (false, true) => 3,
                _ => 0,
            })
            .collect(),
    )
}

/// Does a table start at line `k`? Its columns' sides if so.
fn table_at(t: &[u8], l: &[Line], k: usize) -> Option<Vec<u8>> {
    if k + 1 >= l.len() || l[k].lazy || !t[l[k].a..l[k].b].contains(&b'|') {
        return None;
    }
    let d = sides(t, l[k + 1])?;
    if cells(t, l[k]).len() == d.len() {
        Some(d)
    } else {
        None
    }
}

/// A link's definition at `p` in `x` (`[name]: address "title"`): how much of
/// the text it takes, or 0. `wait`: one that runs to the end of the text is
/// still being written, and is taken but not kept.
fn definition(x: &Txt, p: usize, cx: &mut Cx, wait: bool) -> usize {
    let s = &x.s[p..];
    let n = s.len();
    let mut i = lead(s);
    if i > 3 || i >= n || s[i] != b'[' {
        return 0;
    }
    i += 1;
    let name = i;
    let mut count = 0;
    while i < n && s[i] != b']' && s[i] != b'[' && count < 999 {
        if s[i] == b'\\' {
            if i + 1 >= n || s[i + 1] == b'\n' {
                return 0;
            }
            i += 1;
        }
        i += 1;
        count += 1;
    }
    if i >= n || s[i] != b']' || blank(&s[name..i]) || i + 1 >= n || s[i + 1] != b':' {
        return 0;
    }
    let key = label(&s[name..i]);
    i += 2;
    while i < n && sp(s[i]) {
        i += 1;
    }
    if i < n && s[i] == b'\n' {
        i += 1;
    }
    while i < n && sp(s[i]) {
        i += 1;
    }
    let href: &[u8];
    if i < n && s[i] == b'<' {
        let mut e = i + 1;
        while e < n && !matches!(s[e], b'<' | b'>' | b'\n') {
            if s[e] == b'\\' {
                if e + 1 >= n || s[e + 1] == b'\n' {
                    return 0;
                }
                e += 1;
            }
            e += 1;
        }
        if e >= n || s[e] != b'>' {
            return 0;
        }
        href = &s[i + 1..e];
        i = e + 1;
    } else {
        let mut e = i;
        while e < n && !white(s[e]) {
            e += 1;
        }
        if e == i {
            return 0;
        }
        href = &s[i..e];
        i = e;
    }
    // A title, on this line or the next, and then the line must end.
    let mut title: Option<&[u8]> = None;
    let mut end = 0;
    let mut q = i;
    while q < n && sp(s[q]) {
        q += 1;
    }
    let spaced = q > i;
    let mut newline = false;
    if q < n && s[q] == b'\n' {
        newline = true;
        q += 1;
        while q < n && sp(s[q]) {
            q += 1;
        }
    }
    if (spaced || newline) && q < n && matches!(s[q], b'"' | b'\'' | b'(') {
        let closer = if s[q] == b'(' { b')' } else { s[q] };
        let mut e = q + 1;
        let mut good = true;
        while e < n && s[e] != closer {
            if s[q] == b'(' && s[e] == b'(' {
                good = false;
                break;
            }
            if s[e] == b'\\' {
                if e + 1 >= n || s[e + 1] == b'\n' {
                    good = false;
                    break;
                }
                e += 1;
            }
            e += 1;
        }
        if good && e < n {
            let mut r = e + 1;
            while r < n && sp(s[r]) {
                r += 1;
            }
            if r >= n || s[r] == b'\n' {
                title = Some(&s[q + 1..e]);
                end = (r + 1).min(n);
            }
        }
    }
    if title.is_none() {
        let mut r = i;
        while r < n && sp(s[r]) {
            r += 1;
        }
        if r < n && s[r] != b'\n' {
            return 0;
        }
        end = (r + 1).min(n);
    }
    if wait && end >= n {
        return end;
    }
    if !cx.refs.iter().any(|r| r.key == key) {
        cx.refs.push(Ref { key, href: unescape(href), title: title.map(unescape) });
    }
    end
}

struct Block {
    /// The lines it takes, of those it was found among, and the text they span.
    s: usize,
    e: usize,
    from: usize,
    to: usize,
    is: Is,
}

enum Is {
    Paragraph {
        text: Txt,
        tail: bool,
    },
    Heading {
        level: u8,
        text: Txt,
        tail: bool,
    },
    Rule,
    /// Its code, the fence's length (0: set in, no fence), and where its info and its lines are.
    Code {
        code: Vec<u8>,
        fence: u8,
        info: (usize, usize),
        body: (usize, usize),
    },
    Quote(Vec<Block>),
    List {
        numbered: bool,
        start: u32,
        loose: bool,
        items: Vec<(usize, usize, Vec<Block>)>,
    },
    /// Each row is where its line is and its cells; the first is the head.
    Table {
        sides: Vec<u8>,
        rows: Vec<(Line, Vec<Txt>)>,
        tail: bool,
    },
}

/// Lines to blocks. `tail`: the last of these lines is the last of the text,
/// and the text is still arriving.
fn blocks(l: &[Line], cx: &mut Cx, tail: bool, depth: u8) -> Vec<Block> {
    let t = cx.t;
    let n = l.len();
    let mut out: Vec<Block> = Vec::new();
    let line = |k: usize| &t[l[k].a..l[k].b];
    let open = cx.open;
    let live = tail && open;
    let hold = |k: usize| live && k == n - 1 && !l[k].lazy && waits(line(k));
    // A table's first row with its second not here yet: it waits, rather than
    // show a paragraph of bars that turns into a table.
    let table_holds = |k: usize| {
        tail && {
            let s = line(k);
            let i = lead(s);
            i <= 3 && i < s.len() && s[i] == b'|'
        } && (k == n - 1
            || (k + 2 == n && open && !line(n - 1).is_empty() && line(n - 1).iter().all(|c| b" \t|:-".contains(c))))
            && table_at(t, l, k).is_none()
    };
    let ends = |j: usize| tail && (j >= n || (j == n - 1 && hold(j)) || (j < n && table_holds(j)));
    let span = |s: usize, e: usize| (l[s].a, l[e.max(s + 1) - 1].b);
    let mut i = 0;
    if depth > DEEP_BLOCKS {
        // Too deep to draw: the lines as they are written.
        let mut text = Txt::new();
        for (k, x) in l.iter().enumerate() {
            if k > 0 {
                text.one(b'\n', l[k - 1].b);
            }
            text.push(t, x.a, x.b);
        }
        if n > 0 && !blank(&text.s) {
            let (from, to) = span(0, n);
            out.push(Block { s: 0, e: n, from, to, is: Is::Paragraph { text: text.seal(l[n - 1].b), tail: false } });
        }
        return out;
    }
    while i < n {
        let s = line(i);
        if blank(s) || hold(i) {
            i += 1;
            continue;
        }
        let ind = lead(s);
        let lazy = l[i].lazy;
        // Code set in by four spaces.
        if ind >= 4 && !lazy {
            let mut j = i;
            let mut last = i;
            while j < n && (lead(line(j)) >= 4 || blank(line(j))) {
                if !blank(line(j)) {
                    last = j;
                }
                j += 1;
            }
            let mut code = Vec::new();
            for k in i..=last {
                if k > i {
                    code.push(b'\n');
                }
                code.extend_from_slice(&t[(l[k].a + 4).min(l[k].b)..l[k].b]);
            }
            let (from, to) = span(i, last + 1);
            out.push(Block {
                s: i,
                e: last + 1,
                from,
                to,
                is: Is::Code { code, fence: 0, info: (from, from), body: (from, to) },
            });
            i = last + 1;
            continue;
        }
        // A fence: everything to the line that closes it, or to the end.
        if let Some((mark, len, rest)) = fence(s).filter(|_| !lazy) {
            if live && i == n - 1 {
                i += 1;
                continue;
            }
            let mut code = Vec::new();
            let mut closed = false;
            let mut j = i + 1;
            let mut last = (0, 0);
            let mut lines = 0;
            while j < n {
                let x = line(j);
                if lead(x) < 4 && fence_step(Some((mark, len)), x).is_none() {
                    closed = true;
                    break;
                }
                let k = lead(x).min(ind);
                if lines > 0 {
                    code.push(b'\n');
                }
                last = (code.len(), l[j].a + k);
                code.extend_from_slice(&x[k..]);
                lines += 1;
                j += 1;
            }
            // (A closing fence half written is not shown as code.)
            if !closed && live && lines > 0 {
                let x = &code[last.0..];
                if !blank(x) && x.iter().all(|&c| c == mark || sp(c)) {
                    code.truncate(last.0.saturating_sub(1));
                }
            }
            let e = if closed { j + 1 } else { n };
            let (from, to) = span(i, e);
            let (x, y) = trim(&s[rest..]);
            let last_line = if closed { j - 1 } else { n - 1 };
            let body = if last_line > i { (l[i + 1].a, l[last_line].b) } else { (l[i].b, l[i].b) };
            out.push(Block {
                s: i,
                e,
                from,
                to,
                is: Is::Code { code, fence: len.min(255) as u8, info: (l[i].a + rest + x, l[i].a + rest + y), body },
            });
            i = e;
            continue;
        }
        if let Some((level, a, b)) = atx(s).filter(|_| !lazy) {
            let (from, to) = span(i, i + 1);
            let text = Txt::of(t, l[i].a + a, l[i].a + b);
            out.push(Block { s: i, e: i + 1, from, to, is: Is::Heading { level, text, tail: tail && i == n - 1 } });
            i += 1;
            continue;
        }
        if rule(s) && !lazy {
            let (from, to) = span(i, i + 1);
            out.push(Block { s: i, e: i + 1, from, to, is: Is::Rule });
            i += 1;
            continue;
        }
        // A quote: the lines that start with `>`, and those that carry its last paragraph on.
        if quoted(s) && !lazy {
            let mut inner: Vec<Line> = Vec::new();
            let mut j = i;
            let mut fen = None;
            while j < n {
                let x = line(j);
                if quoted(x) && !l[j].lazy {
                    let mut a = lead(x) + 1;
                    if a < x.len() && x[a] == b' ' {
                        a += 1;
                    }
                    inner.push(Line { a: l[j].a + a, b: l[j].b, lazy: false });
                    fen = fence_step(fen, &x[a..]);
                    j += 1;
                    continue;
                }
                let before = inner[inner.len() - 1];
                if blank(x)
                    || fen.is_some()
                    || !carries(&t[before.a..before.b], before.lazy)
                    || (!l[j].lazy && (starts(x) || hold(j)))
                {
                    break;
                }
                inner.push(carried(t, l[j]));
                j += 1;
            }
            let (from, to) = span(i, j);
            out.push(Block { s: i, e: j, from, to, is: Is::Quote(blocks(&inner, cx, tail && j == n, depth + 1)) });
            i = j;
            continue;
        }
        // A list: the lines that start with a bullet or a number, and what is set in under each.
        if let Some(first) = marker(s).filter(|_| !lazy) {
            let same = |x: &[u8]| {
                if lead(x) >= 4 || rule(x) {
                    return None;
                }
                marker(x).filter(|m| m.numbered == first.numbered && m.key == first.key)
            };
            let mut items = Vec::new();
            let mut j = i;
            let mut loose = false;
            let mut end = i;
            let mut cur = marker(s);
            while let Some(m) = cur.take() {
                let x = line(j);
                let empty = blank(&x[m.all..]);
                let width = if empty || m.gap > 4 { m.end + 1 } else { m.end + m.gap };
                let mut inner: Vec<Line> = Vec::new();
                inner.push(if empty {
                    Line { a: l[j].b, b: l[j].b, lazy: false }
                } else {
                    Line { a: l[j].a + width, b: l[j].b, lazy: false }
                });
                let mut k = j + 1;
                let mut fen = fence_step(None, &t[inner[0].a..inner[0].b]);
                while k < n {
                    let x = line(k);
                    if blank(x) {
                        if k == j + 1 && empty {
                            break;
                        }
                        inner.push(Line { a: l[k].b, b: l[k].b, lazy: false });
                        k += 1;
                        continue;
                    }
                    if lead(x) >= width && !l[k].lazy {
                        inner.push(Line { a: l[k].a + width, b: l[k].b, lazy: false });
                        fen = fence_step(fen, &x[width..]);
                        k += 1;
                        continue;
                    }
                    let before = inner[inner.len() - 1];
                    if fen.is_some()
                        || !carries(&t[before.a..before.b], before.lazy)
                        || (!l[k].lazy && (starts(x) || same(x).is_some() || hold(k)))
                    {
                        break;
                    }
                    inner.push(carried(t, l[k]));
                    k += 1;
                }
                let mut dropped = 0;
                while inner.len() > 1 && blank(&t[inner[inner.len() - 1].a..inner[inner.len() - 1].b]) {
                    inner.pop();
                    dropped += 1;
                }
                end = k - dropped;
                let kids = blocks(&inner, cx, tail && end == n, depth + 1);
                if kids.windows(2).any(|w| w[0].e < w[1].s) {
                    loose = true;
                }
                items.push((l[j].a, l[end - 1].b, kids));
                if k < n && !l[k].lazy && !hold(k) {
                    cur = same(line(k));
                }
                if cur.is_some() {
                    if dropped > 0 {
                        loose = true;
                    }
                    j = k;
                }
            }
            let (from, to) = span(i, end);
            out.push(Block {
                s: i,
                e: end,
                from,
                to,
                is: Is::List { numbered: first.numbered, start: first.number, loose, items },
            });
            i = end;
            continue;
        }
        if let Some(d) = table_at(t, l, i) {
            let mut rows = alloc::vec![(l[i], cells(t, l[i]))];
            let mut j = i + 2;
            while j < n {
                let x = line(j);
                if blank(x) || (starts(x) && !l[j].lazy) {
                    break;
                }
                rows.push((l[j], cells(t, l[j])));
                j += 1;
            }
            let (from, to) = span(i, j);
            out.push(Block { s: i, e: j, from, to, is: Is::Table { sides: d, rows, tail: tail && j == n } });
            i = j;
            continue;
        }
        if !lazy && table_holds(i) {
            break;
        }
        // A footnote: its first line, and the lines set in by four under it.
        if let Some((a, b, rest)) = note_start(s).filter(|_| !lazy) {
            let mut inner = alloc::vec![Line { a: l[i].a + rest, b: l[i].b, lazy: false }];
            let mut j = i + 1;
            while j < n {
                let x = line(j);
                if blank(x) {
                    let mut q = j;
                    while q < n && blank(line(q)) {
                        q += 1;
                    }
                    if q < n && lead(line(q)) >= 4 {
                        while j < q {
                            inner.push(Line { a: l[j].b, b: l[j].b, lazy: false });
                            j += 1;
                        }
                        continue;
                    }
                    break;
                }
                if lead(x) >= 4 {
                    inner.push(Line { a: l[j].a + 4, b: l[j].b, lazy: false });
                    j += 1;
                    continue;
                }
                if !l[j].lazy && (note_start(x).is_some() || starts(x)) {
                    break;
                }
                inner.push(l[j]);
                j += 1;
            }
            let key = label(&s[a..b]);
            if !cx.notes.iter().any(|f| f.0 == key) {
                cx.notes.push((key, inner));
                if tail && j >= n {
                    cx.last_note = Some(cx.notes.len() - 1);
                }
            }
            i = j;
            continue;
        }
        // A paragraph, which a line of = or - under it makes a heading.
        let mut text = Txt::new();
        text.push(t, l[i].a + ind, l[i].b);
        let mut j = i + 1;
        let mut heading = 0;
        while j < n {
            let x = line(j);
            if blank(x) || hold(j) {
                break;
            }
            if !l[j].lazy {
                heading = underline(x);
                if heading > 0 {
                    j += 1;
                    break;
                }
                if starts(x) || table_at(t, l, j).is_some() || table_holds(j) {
                    break;
                }
            }
            text.one(b'\n', l[j - 1].b);
            let (a, _) = trim(x);
            text.push(t, l[j].a + a, l[j].b);
            j += 1;
        }
        let last = if heading > 0 { j - 2 } else { j - 1 };
        let mut text = text.seal(l[last].b);
        let mut p = 0;
        while p < text.s.len() && text.s[p] == b'[' {
            let k = definition(&text, p, cx, live && j >= n);
            if k == 0 {
                break;
            }
            p += k;
        }
        let mut e = text.s.len();
        while e > p && sp(text.s[e - 1]) {
            e -= 1;
        }
        if p > 0 || e < text.s.len() {
            text = text.sub(p.min(e), e);
        }
        // (A lone `[name]` or `[name]: …` at the end may be a definition on its way.)
        if ends(j) && half_defined(&text.s) {
            text = text.sub(0, 0);
        }
        let (from, to) = span(i, j);
        if !text.s.is_empty() {
            if heading > 0 {
                let text = text.trimmed();
                out.push(Block { s: i, e: j, from, to, is: Is::Heading { level: heading, text, tail: false } });
            } else {
                out.push(Block { s: i, e: j, from, to, is: Is::Paragraph { text, tail: ends(j) } });
            }
        } else if heading == 1 {
            let (a, b) = trim(line(j - 1));
            let text = Txt::of(t, l[j - 1].a + a, l[j - 1].a + b);
            out.push(Block { s: i, e: j, from, to, is: Is::Paragraph { text, tail: false } });
        }
        i = j;
    }
    out
}

/// A line that carries a paragraph on from outside its quote or item: one
/// that looks like an underline is marked as not being one.
fn carried(t: &[u8], l: Line) -> Line {
    if underline(&t[l.a..l.b]) > 0 {
        let (a, _) = trim(&t[l.a..l.b]);
        Line { a: l.a + a, b: l.b, lazy: true }
    } else {
        l
    }
}

/// `[name]` or `[name]: …` on one line and nothing more (and not a task's box).
fn half_defined(s: &[u8]) -> bool {
    if s.first() != Some(&b'[') || s.contains(&b'\n') {
        return false;
    }
    let Some(e) = s.iter().position(|&c| c == b']') else { return false };
    if e == 1 || (e == 2 && matches!(s[1], b' ' | b'x' | b'X')) {
        return false;
    }
    e + 1 == s.len() || s[e + 1] == b':'
}

// ---- blocks to the tree ----

fn seen(kids: &[M]) -> bool {
    kids.iter().any(|k| k.kind != TEXT || !blank(k.said.as_deref().unwrap_or(b"")))
}

/// A heading's id: its words in lower case, without marks, spaces made `-`;
/// one that came before gets -1, -2 after it.
fn slug(cx: &mut Cx, kids: &[M]) -> Vec<u8> {
    let mut said = Vec::new();
    said_by(kids, &mut said);
    let mut base: Vec<u8> = Vec::new();
    let mut gap = false;
    for c in st(&said).trim().chars() {
        if c.is_whitespace() {
            gap = true;
            continue;
        }
        let mark = matches!(c as u32, 0x300..=0x36f | 0x483..=0x489 | 0x591..=0x5bd | 0x610..=0x61a | 0x64b..=0x65f
            | 0x900..=0x903 | 0x93a..=0x94f | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x20d0..=0x20ff | 0x3099 | 0x309a | 0xfe20..=0xfe2f);
        if !(c.is_alphanumeric() || mark || c == '_' || c == '-') {
            continue;
        }
        if gap {
            base.push(b'-');
            gap = false;
        }
        for l in c.to_lowercase() {
            let mut buf = [0u8; 4];
            base.extend_from_slice(l.encode_utf8(&mut buf).as_bytes());
        }
    }
    if gap {
        base.push(b'-');
    }
    if base.is_empty() {
        base.extend_from_slice(b"section");
    }
    let k = match cx.slugs.iter_mut().find(|x| x.0 == base) {
        Some(x) => {
            x.1 += 1;
            x.1 - 1
        }
        None => {
            cx.slugs.push((base.clone(), 1));
            0
        }
    };
    if k > 0 {
        base.push(b'-');
        number(k, &mut base);
    }
    base
}

/// Blocks as nodes. `tight`: a paragraph is its words alone (an item of a
/// list with no blank line between its items).
fn draw(bs: Vec<Block>, cx: &mut Cx, tight: bool, out: &mut Vec<M>) {
    for b in bs {
        let (from, to) = (b.from, b.to);
        match b.is {
            Is::Paragraph { text, tail } => {
                let mut kids = inline(&text, cx, tail);
                if !seen(&kids) {
                    continue;
                }
                if tight {
                    out.append(&mut kids);
                } else {
                    out.push(node(PARAGRAPH, 0, from, to, kids));
                }
            }
            Is::Heading { level, text, tail } => {
                let kids = inline(&text, cx, tail);
                let id = slug(cx, &kids);
                let mut m = node(HEADING, level, from, to, kids);
                m.id = Some(id);
                out.push(m);
            }
            Is::Rule => out.push(node(RULE, 0, from, to, Vec::new())),
            Is::Code { code, fence, info, body } => {
                let mut kids = Vec::new();
                if info.1 > info.0 {
                    // (Its words as they are meant, where an entity or a backslash is among them.)
                    let mut m = node(INFO, 0, info.0, info.1, Vec::new());
                    let meant = unescape(&cx.t[info.0..info.1]);
                    if meant.as_slice() != &cx.t[info.0..info.1] {
                        m.said = Some(meant);
                    }
                    kids.push(m);
                }
                kids.push(words(code, body.0, body.1));
                out.push(node(CODE, fence, from, to, kids));
            }
            Is::Quote(inner) => {
                let mut kids = Vec::new();
                draw(inner, cx, false, &mut kids);
                if !kids.is_empty() {
                    out.push(node(QUOTE, 0, from, to, kids));
                }
            }
            Is::List { numbered, start, loose, items } => {
                let mut kids = Vec::new();
                for (a, z, mut inner) in items {
                    // A task's box: `[ ]` or `[x]` at the start of its first paragraph.
                    let mut task = 0;
                    if let Some(Block { is: Is::Paragraph { text, tail }, .. }) = inner.first_mut() {
                        let s = text.s.as_slice();
                        let boxed = s.len() >= 3 && s[0] == b'[' && matches!(s[1], b' ' | b'x' | b'X') && s[2] == b']';
                        let mut cut = None;
                        if boxed && (s.len() == 3 || matches!(s[3], b' ' | b'\t' | b'\n')) {
                            task = if s[1] == b' ' { 1 } else { 2 };
                            let mut k = 3;
                            while k < s.len() && matches!(s[k], b' ' | b'\t' | b'\n') {
                                k += 1;
                            }
                            cut = Some(k);
                        } else if *tail && (s == b"[" || s == b"[ " || s == b"[x" || s == b"[X") {
                            task = if s.len() == 2 && s[1] != b' ' { 2 } else { 1 };
                            cut = Some(s.len());
                        }
                        if let Some(k) = cut {
                            *text = text.sub(k, text.s.len());
                        }
                    }
                    let mut drawn = Vec::new();
                    draw(inner, cx, !loose, &mut drawn);
                    kids.push(node(ITEM, task, a, z, drawn));
                }
                let mut m = node(LIST, numbered as u8 | (loose as u8) << 1, from, to, kids);
                if numbered && start != 1 {
                    let mut lit = Vec::new();
                    number(start, &mut lit);
                    m.said = Some(lit);
                }
                out.push(m);
            }
            Is::Table { sides, rows, tail } => {
                let width = rows[0].1.len();
                let count = rows.len();
                let mut kids = Vec::new();
                for (r, (line, cells)) in rows.into_iter().enumerate() {
                    let have = cells.len();
                    let mut row = Vec::new();
                    for (c, cell) in cells.into_iter().enumerate().take(width) {
                        let ends = tail && r > 0 && r == count - 1 && c == have - 1;
                        let (a, z) = (cell.at[0] as usize, *cell.at.last().unwrap() as usize);
                        row.push(node(CELL, sides.get(c).copied().unwrap_or(0), a, z, inline(&cell, cx, ends)));
                    }
                    // A short row is filled out.
                    for c in have..width {
                        row.push(node(CELL, sides.get(c).copied().unwrap_or(0), line.b, line.b, Vec::new()));
                    }
                    kids.push(node(ROW, (r == 0) as u8, line.a, line.b, row));
                }
                out.push(node(TABLE, 0, from, to, kids));
            }
        }
    }
}

/// A Markdown document: its blocks, what is inside each, and after them the
/// footnotes the text points at. The answer's nodes and the strings some of
/// them carry.
fn markdown(source: &[u8], live: bool, nodes: &mut Vec<Node>, strings: &mut Vec<u8>) {
    // The text as it is read: line ends made `\n`, a NUL made the replacement
    // character, tabs that set a line in made spaces (to stops of four).
    // `place` says where each byte of it stands in the source, as a page counts.
    let mut t: Vec<u8> = Vec::with_capacity(source.len());
    let mut place: Vec<u32> = Vec::with_capacity(source.len() + 1);
    let mut changed = false;
    let mut seen16 = 0u32;
    let mut col = 0;
    let mut leading = true;
    let mut i = 0;
    while i < source.len() {
        let b = source[i];
        let here = seen16;
        if b & 0xc0 != 0x80 {
            seen16 += if b >= 0xf0 { 2 } else { 1 };
        }
        i += 1;
        match b {
            b'\r' => {
                // (`\r\n` is one line end, where the `\r` stands.)
                changed = true;
                if source.get(i) == Some(&b'\n') {
                    i += 1;
                    seen16 += 1;
                }
                t.push(b'\n');
                place.push(here);
                leading = true;
                col = 0;
            }
            b'\n' => {
                t.push(b'\n');
                place.push(here);
                leading = true;
                col = 0;
            }
            0 => {
                changed = true;
                t.extend_from_slice("\u{fffd}".as_bytes());
                place.extend_from_slice(&[here; 3]);
                leading = false;
            }
            b'\t' if leading => {
                changed = true;
                let w = 4 - col % 4;
                for _ in 0..w {
                    t.push(b' ');
                    place.push(here);
                }
                col += w;
            }
            b' ' if leading => {
                t.push(b' ');
                place.push(here);
                col += 1;
            }
            _ => {
                t.push(b);
                place.push(here);
                leading = false;
            }
        }
    }
    place.push(seen16);
    let mut lines: Vec<Line> = Vec::new();
    let mut p = 0;
    loop {
        let e = t[p..].iter().position(|&c| c == b'\n').map(|q| p + q).unwrap_or(t.len());
        if e == t.len() && p == t.len() && !lines.is_empty() {
            break;
        }
        lines.push(Line { a: p, b: e, lazy: false });
        if e == t.len() {
            break;
        }
        p = e + 1;
    }
    let mut cx = Cx {
        t: &t,
        open: t.last() != Some(&b'\n'),
        live,
        refs: Vec::new(),
        notes: Vec::new(),
        last_note: None,
        slugs: Vec::new(),
        order: Vec::new(),
        counts: Vec::new(),
    };
    let found = blocks(&lines, &mut cx, live, 0);
    let mut top: Vec<M> = Vec::new();
    draw(found, &mut cx, false, &mut top);
    // The footnotes, in the order the text first points at them. (One may point at another.)
    let mut notes: Vec<M> = Vec::new();
    let mut k = 0;
    while k < cx.order.len() && k < 500 {
        if let Some(at) = cx.notes.iter().position(|f| f.0 == cx.order[k]) {
            let lines = cx.notes[at].1.clone();
            let ends = cx.last_note == Some(at);
            let inner = blocks(&lines, &mut cx, ends, 1);
            let mut kids = Vec::new();
            draw(inner, &mut cx, false, &mut kids);
            let (from, to) = (lines[0].a, lines[lines.len() - 1].b);
            let mut m = node(NOTE, 0, from, to, kids);
            let mut lit = Vec::new();
            number(k as u32 + 1, &mut lit);
            m.said = Some(lit);
            notes.push(m);
        }
        k += 1;
    }
    for m in notes.iter_mut() {
        let n: usize = st(m.said.as_deref().unwrap_or(b"1")).parse().unwrap_or(1);
        m.value = cx.counts[n - 1].min(255) as u8;
    }
    if !notes.is_empty() {
        top.push(node(NOTES, 0, t.len(), t.len(), notes));
    }
    // The tree as nodes, a parent before its children; what a node carries
    // that is not in the text goes to the strings, under it.
    fn write(m: &M, depth: u8, t: &[u8], place: &[u32], changed: bool, nodes: &mut Vec<Node>, strings: &mut Vec<u8>) {
        let (from, to) = (m.from.min(t.len()), m.to.min(t.len()).max(m.from.min(t.len())));
        nodes.push(Node { kind: m.kind, depth, value: m.value, from: place[from] as usize, to: place[to] as usize });
        let below = depth.saturating_add(1);
        let mut carry = |kind: u8, s: &[u8]| {
            nodes.push(Node { kind, depth: below, value: 0, from: strings.len(), to: strings.len() + s.len() });
            strings.extend_from_slice(s);
        };
        if let Some(s) = &m.said {
            // (A text that says what the source says there needs no string.)
            if m.kind != TEXT || changed || s.as_slice() != &t[from..to] {
                carry(SAID, s);
            }
        }
        if let Some(s) = &m.url {
            carry(URL, s);
        }
        if let Some(s) = &m.title {
            carry(TITLE, s);
        }
        if let Some(s) = &m.id {
            carry(ID, s);
        }
        for k in &m.kids {
            write(k, below, t, place, changed, nodes, strings);
        }
    }
    for m in &top {
        write(m, 1, &t, &place, changed, nodes, strings);
    }
    // (The tree is let go all at once with everything else: see `reset`.)
    core::mem::forget(top);
}

/// Parses `text` as `lang`. 0, or 1 when the language is not one of these,
/// 2 when the text is not UTF-8. `flags`: 1, the text is still arriving (Markdown).
#[no_mangle]
pub unsafe extern "C" fn parse(text: *const u8, len: usize, name: *const u8, name_len: usize, flags: u32) -> u32 {
    let t = core::slice::from_raw_parts(text, len);
    if core::str::from_utf8(t).is_err() {
        return 2;
    }
    let Ok(name) = core::str::from_utf8(core::slice::from_raw_parts(name, name_len)) else { return 1 };
    let mut nodes = alloc::vec![Node { kind: ROOT, depth: 0, value: 0, from: 0, to: len }];
    let mut strings: Vec<u8> = Vec::new();
    // Markdown says where its nodes are as a page counts already.
    let mut placed = false;
    match name {
        "markdown" | "md" => {
            markdown(t, flags & 1 == 1, &mut nodes, &mut strings);
            placed = true;
        }
        "html" | "xml" | "svg" | "htm" => markup(t, &mut nodes),
        "diff" | "patch" => diff(t, &mut nodes),
        "text" | "" => {}
        other => match lang(other) {
            Some(l) => {
                code(t, &l, &mut nodes);
                if !l.decls.is_empty() {
                    let mut at = 1;
                    let kids = grow(&nodes, &mut at, 1);
                    let kids = shape(t, &l, kids);
                    nodes.truncate(1);
                    flat(&kids, 1, &mut nodes);
                }
            }
            None => return 1,
        },
    }
    // Where each byte is, counted the way a page counts (UTF-16 units): the units of
    // the characters before it.
    let mut starts: Vec<u32> = Vec::new();
    if placed {
        let units = t.iter().filter(|&&b| b & 0xc0 != 0x80).count() + t.iter().filter(|&&b| b >= 0xf0).count();
        nodes[0].to = units;
    } else {
        starts.reserve(len + 1);
        let mut seen = 0u32;
        for &b in t {
            starts.push(seen);
            if b & 0xc0 != 0x80 {
                seen += if b >= 0xf0 { 2 } else { 1 };
            }
        }
        starts.push(seen);
    }
    let mut o = Vec::with_capacity(4 + nodes.len() * 11 + strings.len());
    o.extend_from_slice(&(nodes.len() as u32).to_le_bytes());
    for nd in &nodes {
        o.push(nd.kind);
        o.push(nd.depth);
        o.push(nd.value);
        let (from, to) =
            if placed { (nd.from as u32, nd.to as u32) } else { (starts[nd.from.min(len)], starts[nd.to.min(len)]) };
        o.extend_from_slice(&from.to_le_bytes());
        o.extend_from_slice(&to.to_le_bytes());
    }
    o.extend_from_slice(&strings);
    give(o);
    0
}
