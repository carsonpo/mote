//! The html battery (batteries/html): its reading of HTML against the standard's trees, what
//! cleaning keeps and leaves out, what is written out, and the text; and `html.*` and
//! `htmlframe` in the compiler. What a browser makes of it all is tests/html.real.mjs.

use crate::build::compile_str;
use crate::html::clean::{answer, clean, html, text, Opts};
use crate::html::{dump, parse};

fn tree(s: &str) -> String {
    dump(&parse(s))
}
fn opts(images: u8) -> Opts {
    Opts {
        images,
        proxy: "https://img.example/p?u={url}".into(),
        cid: vec![("logo@x".into(), "data:image/png;base64,AA==".into())],
        styles: true,
    }
}
fn cleaned(s: &str) -> String {
    html(&clean(s, &opts(0)))
}

#[test]
fn html_reads_as_the_standard_does() {
    // Implied elements, a paragraph closed by a block, the adoption agency, foster parenting.
    assert_eq!(
        tree("<p>a<div>b</div>"),
        "| <html>\n|   <head>\n|   <body>\n|     <p>\n|       \"a\"\n|     <div>\n|       \"b\"\n"
    );
    assert_eq!(
        tree("<b>1<p>2</b>3</p>"),
        "| <html>\n|   <head>\n|   <body>\n|     <b>\n|       \"1\"\n|     <p>\n|       <b>\n|         \"2\"\n|       \"3\"\n"
    );
    assert_eq!(
        tree("<table>x<tr><td>y</table>"),
        "| <html>\n|   <head>\n|   <body>\n|     \"x\"\n|     <table>\n|       <tbody>\n|         <tr>\n|           <td>\n|             \"y\"\n"
    );
    // Character references: named with and without `;`, numeric, the C1 table, in attributes.
    assert_eq!(
        tree("&amp;&lt &notin; &noti; &#x80;&#0;"),
        "| <html>\n|   <head>\n|   <body>\n|     \"&< ∉ ¬i; €\u{FFFD}\"\n"
    );
    assert_eq!(
        tree("<a href='?a=1&copy=2&amp;'>"),
        "| <html>\n|   <head>\n|   <body>\n|     <a>\n|       href=\"?a=1&copy=2&\"\n"
    );
    // Raw text ends only at its own end tag; a script's escaped states.
    assert!(tree("<title><b></title>").contains("\"<b>\""));
    assert!(tree("<script><!--<script></script>x</script>y").contains("\"<!--<script></script>x\""));
    // Foreign content, and what breaks out of it.
    assert!(tree("<svg><p>x").contains("|     <svg svg>\n|     <p>"));
    assert!(tree("<math><mtext><b>x").contains("<math mtext>\n|         <b>"));
}

#[test]
fn html_clean_keeps_a_letter() {
    let c = cleaned("<table width=600 bgcolor='#fff' style='border:1px solid #ccc'><tr><td class=x id=y style='padding:8px;color:rgb(1,2,3)'>Hi <a href='https://example.com/'>there</a></td></tr></table>");
    assert_eq!(c, "<table width=\"600\" bgcolor=\"#fff\" style=\"border:1px solid #ccc\"><tbody><tr><td class=\"x\" id=\"h-y\" style=\"padding:8px;color:rgb(1,2,3)\">Hi <a href=\"https://example.com/\" target=\"_blank\" rel=\"noopener noreferrer\">there</a></td></tr></tbody></table>");
    // The sheet, held to the list, first; the body's look as a div around the rest.
    let c = cleaned("<style>a.b > #c{color:red;behavior:url(x)} @media (max-width:600px){.d{width:100% !important}} @import 'x';</style><body bgcolor=#eee><p>x");
    assert_eq!(c, "<style>a.b > #h-c{color:red}@media (max-width:600px){.d{width:100% !important}}</style><div style=\"background-color:#eee\"><p>x</p></div>");
}

#[test]
fn html_clean_leaves_out_what_runs_fetches_or_posts() {
    let o = opts(0);
    let c = clean(
        "<script>x</script><img src=x onerror=y><a href='javascript:z'>a</a><a href=' JaVa\tscript:z'>b</a><form action=/p><input><button formaction=/q>c</button></form><iframe src=//e.com></iframe><svg><a href=x>s</a></svg><img src=https://e.com/t.gif width=1 height=1><p style='background:url(https://e.com/b.png);position:fixed;width:expression(1)'>d</p><meta http-equiv=refresh content=0;url=x><base href=//e.com/>",
        &o,
    );
    assert_eq!(html(&c), "<img><a>a</a><a>b</a>c<img width=\"1\" height=\"1\"><p style=\"background:none\">d</p>");
    let removed: Vec<&str> = c.report.removed.iter().map(|s| s.as_str()).collect();
    for r in [
        "<script>",
        "onerror",
        "javascript: link",
        "<form>",
        "<input>",
        "<button>",
        "<iframe>",
        "<svg>",
        "css position",
        "css expression()",
        "<meta http-equiv>",
        "<base>",
    ] {
        assert!(removed.contains(&r), "{r} not in {removed:?}");
    }
    assert_eq!(c.report.images, ["https://e.com/t.gif", "https://e.com/b.png"]);
    assert_eq!(c.report.trackers, 1);
}

#[test]
fn html_clean_pictures_as_asked() {
    let src = "<img src='https://e.com/a b.png'><img src='cid:<logo@x>'><img src=cid:other><img src='data:image/svg+xml,<svg/>'><td background=//e.com/t.png>";
    assert_eq!(html(&clean(src, &opts(0))), "<img><img src=\"data:image/png;base64,AA==\"><img><img>");
    let proxied = html(&clean(src, &opts(1)));
    assert!(proxied.starts_with("<img src=\"https://img.example/p?u=https%3A%2F%2Fe.com%2Fa%20b.png\">"), "{proxied}");
    assert!(html(&clean(src, &opts(2))).starts_with("<img src=\"https://e.com/a b.png\">"));
}

#[test]
fn html_clean_without_styles_is_for_a_paste() {
    let o = Opts { styles: false, ..opts(0) };
    let c = clean("<style>p{color:red}</style><p class=x id=y style='color:red' align=center><font color=red face=Arial>a</font> <a name=n href='#n'>b</a></p><table width=3 border=1><tr><td colspan=2>c</table>", &o);
    assert_eq!(html(&c), "<p>a <a>b</a></p><table><tbody><tr><td colspan=\"2\">c</td></tr></tbody></table>");
}

#[test]
fn html_clean_writes_what_reads_back_the_same() {
    // Text and values are escaped; `</style>` cannot be written by a sheet; a `pre`'s first line break is kept.
    let c = cleaned(
        "<p title='a\"b<c'>&lt;/p&gt;&amp;</p><style>p{font-family:\"</style><img src=x>\"}</style><pre>\n\nx</pre>",
    );
    assert!(c.contains("<p title=\"a&quot;b&lt;c\">&lt;/p&gt;&amp;</p>"), "{c}");
    assert!(!c.contains("</style><img"), "{c}");
    assert!(c.ends_with("<pre>\n\nx</pre>"), "{c}");
    // The frame's tree: [tag, attrs, styles, …children].
    let a = answer(&clean("<b style='color:red'>x</b>", &opts(0)), true);
    assert!(a.contains("\"tree\":[[\"b\",[],[\"color\",\"red\",0],\"x\"]]"), "{a}");
    assert!(a.contains("\"mode\":\"quirks\""), "{a}");
}

#[test]
fn html_text_reads_as_a_person_would() {
    assert_eq!(
        text("<p>One &amp; two</p><p>Three<br>four</p><ul><li>a<li>b<ol start=3><li>c<li>d</ol></ul>", true),
        "One & two\n\nThree\nfour\n\n- a\n- b\n  3. c\n  4. d"
    );
    assert_eq!(
        text("<div>Hi <a href='https://example.com/x'>there</a>, <a href='https://example.com/'>example.com</a></div><blockquote>quoted<br>twice<blockquote>deeper</blockquote></blockquote><p>after</p>", true),
        "Hi there <https://example.com/x>, example.com\n\n> quoted\n> twice\n>\n>> deeper\n\nafter"
    );
    assert_eq!(text("<a href='https://example.com/x'>there</a>", false), "there");
    assert_eq!(text("<head><title>t</title><style>p{}</style></head><table><tr><td>a<td>b<tr><td>c</table><pre>  kept\n    as is</pre><span hidden>no</span><span style='display: none'>no</span>x&#8203;y &nbsp; z", true), "a b\nc\n\n  kept\n    as is\n\nxy z");
}

#[test]
fn html_calls_are_checked_and_compiled() {
    let page = compile_str("state s = \"\"\naction go\n  let c = html.clean(s, {images: \"proxy\", proxy: \"/p?u={url}\", styles: false})?\n  s = html.text(c.html, {links: false})?\nbutton \"go\" press=go\n").unwrap().html;
    assert!(page.contains("W(\"HT\",[0,"), "the page hands it to a worker");
    let said =
        |src: &str| compile_str(src).err().unwrap_or_default().iter().map(|d| d.id.to_string()).collect::<Vec<_>>();
    assert_eq!(said("action go\n  let c = html.clean(\"x\", {images: \"none\"})?\nbutton \"go\" press=go\n"), ["H395"]);
    assert_eq!(
        said("action go\n  let c = html.clean(\"x\", {images: \"proxy\"})?\nbutton \"go\" press=go\n"),
        ["H395"]
    );
    assert_eq!(said("action go\n  let c = html.clean(\"x\", {colour: 1})?\nbutton \"go\" press=go\n"), ["H395"]);
    assert_eq!(said("action go\n  let c = html.tidy(\"x\")?\nbutton \"go\" press=go\n"), ["H063"]);
    // `htmlframe`: the battery comes with it; a page without one carries none of it.
    let frame = compile_str("state m = \"<b>x</b>\"\nstate a = \"\"\nhtmlframe html=m link={a = it}\n").unwrap().html;
    assert!(frame.contains("HF(") && frame.contains("linked:()=>1"), "the frame, told that links are the page's");
    let plain = compile_str("state m = \"x\"\ntext m\n").unwrap().html;
    assert!(!plain.contains("HTW") && !plain.contains("HF("));
}
