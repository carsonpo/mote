// The kit's Markdown (`Markdown text=… streaming=…`: kit/code.mote, drawn
// in Mote from the tree the `syntax` battery makes), against its gallery:
//   mote dev examples/kit/markdown.mote --port 5300
//   node tests/real.mjs http://localhost:5300/ tests/kit_markdown.real.mjs
// One line per check. In the tables below each row is a name, the Markdown,
// and the HTML it must become, with two things left out to keep the rows
// readable: ↗ stands for ` target="_blank" rel="noopener noreferrer"`, and
// the copy button in a code block's header is removed.
//
// The rows were written for the element this component replaced, which
// could be asked for a string of HTML. This one is asked the only way a page
// can ask it: the text is typed into the gallery's `#case` (with `#case-live`
// ticked for streaming), the battery answers from its worker (the element
// carries `data-busy` until it has), and what stands in `#case-out` is read
// back from the DOM. `PAGE` below is that, and it writes the DOM as the rows
// are written. Exactly what it leaves out or rewrites, and nothing else:
//   1. Mote's `text` is a `span`: a span left with no attribute is taken
//      away and what it holds stands in its place. Empty text nodes (the
//      marks Mote keeps for `if` and `for`) are nothing.
//   2. Mote's styles: class names that start with `_` (and a `class` left
//      empty), and every `style` attribute, except that a `th` or `td` keeps
//      its `text-align` (written `style="text-align:left"`).
//   3. A code block's code is drawn by `Highlight`: `<pre class="hk"
//      data-lang="js"><code>`, a `div.hk-l` for each line, a `span` for each
//      token. It is written as the rows have it: `<pre><code
//      class="language-js">` (the class from `data-lang`, none when that is
//      empty) and the lines' text joined by line ends. `pre` and `code` keep
//      no other attribute.
//   4. The copy button (`button.hk-md-copy`) is removed, as before.
//   5. Line ends between blocks, which the old HTML had and a DOM has not:
//      one between two neighbours when either is a block (p, h1…h6, ul, ol,
//      blockquote, hr, section, a code block's or a table's frame), one
//      after `<ul>`/`<ol>` and before each `<li>` and the closing tag. None
//      before a footnote's way back, none after a task's box.
//   6. Attributes are written in one order (href src type id class alt title
//      aria-label start value disabled checked loading style target rel,
//      then any other by name: one the rows do not expect shows, and fails
//      the row); `disabled` bare; `checked` from the box itself.
// Where a check below had to change with it, it says so beside it.
const CASES = [
  ["atx headings, closing hashes",
    "# One\n## Two ##\n###### Six\n####### seven\n#hash",
    "<h1 id=\"one\">One</h1>\n<h2 id=\"two\">Two</h2>\n<h6 id=\"six\">Six</h6>\n<p>####### seven\n#hash</p>"],
  ["setext headings",
    "Title\n=====\n\nSub *title*\n---",
    "<h1 id=\"title\">Title</h1>\n<h2 id=\"sub-title\">Sub <em>title</em></h2>"],
  ["heading slugs, repeated",
    "# Hello, World!\n## Hello World\n### Été 2 `x`",
    "<h1 id=\"hello-world\">Hello, World!</h1>\n<h2 id=\"hello-world-1\">Hello World</h2>\n<h3 id=\"été-2-x\">Été 2 <code>x</code></h3>"],
  ["paragraphs",
    "one\ntwo\n\nthree",
    "<p>one\ntwo</p>\n<p>three</p>"],
  ["hard breaks: two spaces, backslash",
    "a  \nb\\\nc\nd",
    "<p>a<br>\nb<br>\nc\nd</p>"],
  ["emphasis and strong",
    "*a* _b_ **c** __d__",
    "<p><em>a</em> <em>b</em> <strong>c</strong> <strong>d</strong></p>"],
  ["nested: ***a** b*",
    "***a** b*",
    "<p><em><strong>a</strong> b</em></p>"],
  ["nested: ***a* b**",
    "***a* b**",
    "<p><strong><em>a</em> b</strong></p>"],
  ["strong in em in strong",
    "**a *b **c** d* e**",
    "<p><strong>a <em>b <strong>c</strong> d</em> e</strong></p>"],
  ["underscores inside words",
    "snake_case_words and __init__.py and a_b_",
    "<p>snake_case_words and <strong>init</strong>.py and a_b_</p>"],
  ["stars inside words",
    "2*3*4 and 2 * 3 * 4",
    "<p>2<em>3</em>4 and 2 * 3 * 4</p>"],
  ["unmatched delimiters stay",
    "*a **b _c",
    "<p>*a **b _c</p>"],
  ["rule of three",
    "*foo**bar**baz* and **foo*bar*baz**",
    "<p><em>foo<strong>bar</strong>baz</em> and <strong>foo<em>bar</em>baz</strong></p>"],
  ["emphasis next to punctuation",
    "*(a)* and _\"b\"_ but a * b * c",
    "<p><em>(a)</em> and <em>&quot;b&quot;</em> but a * b * c</p>"],
  ["strikethrough",
    "~~gone~~ ~one~ ~~~three~~~ ~~a~",
    "<p><del>gone</del> <del>one</del> ~~~three~~~ ~~a~</p>"],
  ["code spans, any run length",
    "`a` ``b ` c`` ```d `` e``` ` `` `",
    "<p><code>a</code> <code>b ` c</code> <code>d `` e</code> <code>``</code></p>"],
  ["code span keeps markup literal",
    "`**x** <b> &amp;` and `unclosed",
    "<p><code>**x** &lt;b&gt; &amp;amp;</code> and `unclosed</p>"],
  ["inline link with title",
    "[a](http://x.com \"T\") [b](/p 'u') [c](q (v))",
    "<p><a href=\"http://x.com\" title=\"T\"↗>a</a> <a href=\"/p\" title=\"u\">b</a> <a href=\"q\" title=\"v\"↗>c</a></p>"],
  ["link with parentheses in the URL",
    "[w](https://en.wikipedia.org/wiki/A_(b)) [e](a\\(b)",
    "<p><a href=\"https://en.wikipedia.org/wiki/A_(b)\"↗>w</a> <a href=\"a(b\"↗>e</a></p>"],
  ["angle-bracket destination",
    "[a](<a b.png>) [b](<x(y>)",
    "<p><a href=\"a%20b.png\"↗>a</a> <a href=\"x(y\"↗>b</a></p>"],
  ["nested brackets in link text",
    "[a [b] c](u) [![i](p.png)](u)",
    "<p><a href=\"u\"↗>a [b] c</a> <a href=\"u\"↗><img src=\"p.png\" alt=\"i\" loading=\"lazy\"></a></p>"],
  ["emphasis inside and around links",
    "*[a **b**](u)* [*c*](v)",
    "<p><em><a href=\"u\"↗>a <strong>b</strong></a></em> <a href=\"v\"↗><em>c</em></a></p>"],
  ["no link inside a link",
    "[a [b](x) c](y)",
    "<p>[a <a href=\"x\"↗>b</a> c](y)</p>"],
  ["reference links",
    "[a][R] [r] [r][] [none][x]\n\n[r]: /u \"Title\"",
    "<p><a href=\"/u\" title=\"Title\">a</a> <a href=\"/u\" title=\"Title\">r</a> <a href=\"/u\" title=\"Title\">r</a> [none][x]</p>"],
  ["reference definitions: forms",
    "[a] [b] [c]\n\n[a]: <u v>\n[b]: /b\n  'two lines'\n[c]:\n/c",
    "<p><a href=\"u%20v\"↗>a</a> <a href=\"/b\" title=\"two lines\">b</a> <a href=\"/c\">c</a></p>"],
  ["not a link",
    "[a] (b) [c]( d e ) []",
    "<p>[a] (b) [c]( d e ) []</p>"],
  ["autolinks",
    "<https://a.com/x?y=z> <mailto:a@b.c> <a@b.co> <not a link>",
    "<p><a href=\"https://a.com/x?y=z\"↗>https://a.com/x?y=z</a> <a href=\"mailto:a@b.c\"↗>mailto:a@b.c</a> <a href=\"mailto:a@b.co\"↗>a@b.co</a> &lt;not a link&gt;</p>"],
  ["bare URLs",
    "see https://a.com/x_y, www.b.org/p. (http://c.d/e) and https://e.f/g(h).",
    "<p>see <a href=\"https://a.com/x_y\"↗>https://a.com/x_y</a>, <a href=\"http://www.b.org/p\"↗>www.b.org/p</a>. (<a href=\"http://c.d/e\"↗>http://c.d/e</a>) and <a href=\"https://e.f/g(h)\"↗>https://e.f/g(h)</a>.</p>"],
  ["bare mail",
    "write to a.b+c@d-e.org. not@ or @x or a@b",
    "<p>write to <a href=\"mailto:a.b+c@d-e.org\"↗>a.b+c@d-e.org</a>. not@ or @x or a@b</p>"],
  ["images",
    "![alt](a.png) ![*alt* `c`](b.png \"T\") ![ref]\n\n[ref]: c.png",
    "<p><img src=\"a.png\" alt=\"alt\" loading=\"lazy\"> <img src=\"b.png\" alt=\"alt c\" title=\"T\" loading=\"lazy\"> <img src=\"c.png\" alt=\"ref\" loading=\"lazy\"></p>"],
  ["block quote",
    "> a\n> b\n\n> c",
    "<blockquote><p>a\nb</p></blockquote>\n<blockquote><p>c</p></blockquote>"],
  ["lazy continuation",
    "> a\nb\nc\n\nd",
    "<blockquote><p>a\nb\nc</p></blockquote>\n<p>d</p>"],
  ["nested quotes, lazy",
    "> a\n> > b\nc\n> d",
    "<blockquote><p>a</p>\n<blockquote><p>b\nc\nd</p></blockquote></blockquote>"],
  ["quote with blocks",
    "> # h\n> - x\n> - y\n>\n> ```\n> code\n> ```",
    "<blockquote><h1 id=\"h\">h</h1>\n<ul>\n<li>x</li>\n<li>y</li>\n</ul>\n<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>code</code></pre></div></blockquote>"],
  ["quote ends at a rule or list",
    "> a\n---\n> b\n- c",
    "<blockquote><p>a</p></blockquote>\n<hr>\n<blockquote><p>b</p></blockquote>\n<ul>\n<li>c</li>\n</ul>"],
  ["tight bullets",
    "- a\n- b\n- c",
    "<ul>\n<li>a</li>\n<li>b</li>\n<li>c</li>\n</ul>"],
  ["loose bullets",
    "- a\n\n- b\n- c",
    "<ul>\n<li><p>a</p></li>\n<li><p>b</p></li>\n<li><p>c</p></li>\n</ul>"],
  ["a different marker starts a new list",
    "- a\n- b\n+ c\n* d",
    "<ul>\n<li>a</li>\n<li>b</li>\n</ul>\n<ul>\n<li>c</li>\n</ul>\n<ul>\n<li>d</li>\n</ul>"],
  ["ordered, start number",
    "3. a\n4. b\n1. c",
    "<ol start=\"3\">\n<li>a</li>\n<li>b</li>\n<li>c</li>\n</ol>"],
  ["ordered with ) is another list",
    "1. a\n1) b\n2) c",
    "<ol>\n<li>a</li>\n</ol>\n<ol>\n<li>b</li>\n<li>c</li>\n</ol>"],
  ["nested by indentation",
    "- a\n  - b\n    - c\n  - d\n- e",
    "<ul>\n<li>a\n<ul>\n<li>b\n<ul>\n<li>c</li>\n</ul></li>\n<li>d</li>\n</ul></li>\n<li>e</li>\n</ul>"],
  ["ordered in bullet in ordered",
    "1. a\n   - b\n     1. c\n2. d",
    "<ol>\n<li>a\n<ul>\n<li>b\n<ol>\n<li>c</li>\n</ol></li>\n</ul></li>\n<li>d</li>\n</ol>"],
  ["item with paragraphs and code",
    "- a\n\n  b\n\n  ```\n  c\n  ```\n\n      d\n- e",
    "<ul>\n<li><p>a</p>\n<p>b</p>\n<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>c</code></pre></div>\n<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>d</code></pre></div></li>\n<li><p>e</p></li>\n</ul>"],
  ["nested list stays tight",
    "- a\n  - b\n\n    c\n- d",
    "<ul>\n<li>a\n<ul>\n<li><p>b</p>\n<p>c</p></li>\n</ul></li>\n<li>d</li>\n</ul>"],
  ["lazy line in an item",
    "- a\nb\n\n1. c\nd",
    "<ul>\n<li>a\nb</li>\n</ul>\n<ol>\n<li>c\nd</li>\n</ol>"],
  ["only 1. interrupts a paragraph",
    "a\n2. b\n\nc\n1. d\n\ne\n- f",
    "<p>a\n2. b</p>\n<p>c</p>\n<ol>\n<li>d</li>\n</ol>\n<p>e</p>\n<ul>\n<li>f</li>\n</ul>"],
  ["empty item, and item starting on the next line",
    "- a\n-\n- c\n-\n  d",
    "<ul>\n<li>a</li>\n<li></li>\n<li>c</li>\n<li>d</li>\n</ul>"],
  ["list then indented code",
    "- a\n\n      code in item\n\ntext\n\n    code",
    "<ul>\n<li><p>a</p>\n<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>code in item</code></pre></div></li>\n</ul>\n<p>text</p>\n<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>code</code></pre></div>"],
  ["task list",
    "- [ ] a\n- [x] b *c*\n- [X] d\n- [y] e\n- [ ]",
    "<ul class=\"hk-md-tasks\">\n<li class=\"hk-md-task\"><input type=\"checkbox\" disabled> a</li>\n<li class=\"hk-md-task\"><input type=\"checkbox\" disabled checked> b <em>c</em></li>\n<li class=\"hk-md-task\"><input type=\"checkbox\" disabled checked> d</li>\n<li>[y] e</li>\n<li class=\"hk-md-task\"><input type=\"checkbox\" disabled> </li>\n</ul>"],
  ["loose task list",
    "- [x] a\n\n- [ ] b",
    "<ul class=\"hk-md-tasks\">\n<li class=\"hk-md-task\"><p><input type=\"checkbox\" disabled checked> a</p></li>\n<li class=\"hk-md-task\"><p><input type=\"checkbox\" disabled> b</p></li>\n</ul>"],
  ["indented code",
    "    a\n      b\n\n    c\nd",
    "<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>a\n  b\n\nc</code></pre></div>\n<p>d</p>"],
  ["fenced code",
    "```\na\n  b\n```\n~~~\n```\n~~~",
    "<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>a\n  b</code></pre></div>\n<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>```</code></pre></div>"],
  ["fence with info string",
    "```zzz a=1\n<b> & c\n```",
    "<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">zzz</span></div><pre><code class=\"language-zzz\">&lt;b&gt; &amp; c</code></pre></div>"],
  ["longer fence holds shorter",
    "````\n```\nx\n```\n````",
    "<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>```\nx\n```</code></pre></div>"],
  ["unclosed fence runs to the end",
    "```\na\n\nb",
    "<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>a\n\nb</code></pre></div>"],
  ["indented fence",
    "  ```\n  a\n b\n    c\n  ```",
    "<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>a\nb\n  c</code></pre></div>"],
  ["code is not parsed",
    "```\n*a* [b](c) <d>\n# e\n```",
    "<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>*a* [b](c) &lt;d&gt;\n# e</code></pre></div>"],
  ["thematic breaks",
    "***\n---\n_ _ _\n - - -\n\n**\n\n--\n\n    ---",
    "<hr>\n<hr>\n<hr>\n<hr>\n<p>**</p>\n<p>--</p>\n<div class=\"hk-md-code\"><div class=\"hk-md-bar\"><span class=\"hk-md-lang\">text</span></div><pre><code>---</code></pre></div>"],
  ["backslash escapes",
    "\\*a\\* \\_b\\_ \\# \\[c\\] \\`d\\` \\\\ \\a",
    "<p>*a* _b_ # [c] `d` \\ \\a</p>"],
  ["entities",
    "&amp; &lt; &copy; &mdash; &#65; &#x42; &#0; &nope; &amp",
    "<p>&amp; &lt; © — A B � &amp;nope; &amp;amp</p>"],
  ["raw HTML is text",
    "<b>x</b> <img src=x onerror=alert(1)> <!-- c -->\n\n<div onclick=\"x\">\n<script>alert(1)</script>",
    "<p>&lt;b&gt;x&lt;/b&gt; &lt;img src=x onerror=alert(1)&gt; &lt;!-- c --&gt;</p>\n<p>&lt;div onclick=&quot;x&quot;&gt;\n&lt;script&gt;alert(1)&lt;/script&gt;</p>"],
  ["text is escaped",
    "a < b & c > d \"e\"",
    "<p>a &lt; b &amp; c &gt; d &quot;e&quot;</p>"],
  ["table with alignment",
    "| a | b | c |\n|:--|:-:|--:|\n| 1 | 2 | 3 |",
    "<div class=\"hk-md-table\"><table><thead><tr><th style=\"text-align:left\">a</th><th style=\"text-align:center\">b</th><th style=\"text-align:right\">c</th></tr></thead><tbody><tr><td style=\"text-align:left\">1</td><td style=\"text-align:center\">2</td><td style=\"text-align:right\">3</td></tr></tbody></table></div>"],
  ["table without outer pipes, inline cells",
    "a | b\n--|--\n*x* | `y`\n[l](u) | ~~z~~",
    "<div class=\"hk-md-table\"><table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td><em>x</em></td><td><code>y</code></td></tr><tr><td><a href=\"u\"↗>l</a></td><td><del>z</del></td></tr></tbody></table></div>"],
  ["pipes escaped in cells",
    "| a | b |\n|---|---|\n| x \\| y | `p\\|q` |",
    "<div class=\"hk-md-table\"><table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>x | y</td><td><code>p|q</code></td></tr></tbody></table></div>"],
  ["short and long rows",
    "| a | b |\n|---|---|\n| 1 |\n| 1 | 2 | 3 |",
    "<div class=\"hk-md-table\"><table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>1</td><td></td></tr><tr><td>1</td><td>2</td></tr></tbody></table></div>"],
  ["table ends at a blank line or block",
    "| a |\n|---|\n| 1 |\n> q\n\n| b |\n|---|\n\nend",
    "<div class=\"hk-md-table\"><table><thead><tr><th>a</th></tr></thead><tbody><tr><td>1</td></tr></tbody></table></div>\n<blockquote><p>q</p></blockquote>\n<div class=\"hk-md-table\"><table><thead><tr><th>b</th></tr></thead></table></div>\n<p>end</p>"],
  ["not a table: delimiter does not match",
    "| a | b |\n|---|\n| 1 | 2 |",
    "<p>| a | b |\n|---|\n| 1 | 2 |</p>"],
  ["table after a paragraph",
    "text\n| a |\n|---|\n| 1 |",
    "<p>text</p>\n<div class=\"hk-md-table\"><table><thead><tr><th>a</th></tr></thead><tbody><tr><td>1</td></tr></tbody></table></div>"],
  ["footnote",
    "A[^1] b[^note].\n\n[^note]: Second.\n[^1]: First *one*.",
    "<p>A<sup class=\"hk-md-ref\"><a href=\"#fn-1\" id=\"fnref-1\">1</a></sup> b<sup class=\"hk-md-ref\"><a href=\"#fn-2\" id=\"fnref-2\">2</a></sup>.</p>\n<section class=\"hk-md-fn\"><ol>\n<li id=\"fn-1\"><p>First <em>one</em>. <a href=\"#fnref-1\" class=\"hk-md-back\" aria-label=\"Back to the text\">↩</a></p></li>\n<li id=\"fn-2\"><p>Second. <a href=\"#fnref-2\" class=\"hk-md-back\" aria-label=\"Back to the text\">↩</a></p></li>\n</ol></section>"],
  ["footnote used twice, and unused",
    "a[^x] b[^x]\n\n[^x]: X\n[^y]: Y",
    "<p>a<sup class=\"hk-md-ref\"><a href=\"#fn-1\" id=\"fnref-1\">1</a></sup> b<sup class=\"hk-md-ref\"><a href=\"#fn-1\" id=\"fnref-1-2\">1</a></sup></p>\n<section class=\"hk-md-fn\"><ol>\n<li id=\"fn-1\"><p>X <a href=\"#fnref-1\" class=\"hk-md-back\" aria-label=\"Back to the text\">↩</a> <a href=\"#fnref-1-2\" class=\"hk-md-back\" aria-label=\"Back to the text\">↩<sup>2</sup></a></p></li>\n</ol></section>"],
  ["footnote with more blocks",
    "a[^1]\n\n[^1]: One\n\n    two\n\n    - three",
    "<p>a<sup class=\"hk-md-ref\"><a href=\"#fn-1\" id=\"fnref-1\">1</a></sup></p>\n<section class=\"hk-md-fn\"><ol>\n<li id=\"fn-1\"><p>One</p>\n<p>two</p>\n<ul>\n<li>three</li>\n</ul> <a href=\"#fnref-1\" class=\"hk-md-back\" aria-label=\"Back to the text\">↩</a></li>\n</ol></section>"],
  ["undefined footnote is text",
    "a[^nope] b",
    "<p>a[^nope] b</p>"],
];
// Addresses that must not reach the page, and the ones that may.
const UNSAFE = [
  ["javascript: link",
    "[x](javascript:alert(1))",
    "<p>x</p>"],
  ["mixed case",
    "[x](JaVaScRiPt:alert(1))",
    "<p>x</p>"],
  ["leading space and tab inside",
    "[x](<  java\tscript:alert(1)>)",
    "<p>x</p>"],
  ["entity-coded",
    "[x](&#106;avascript:alert(1)) [y](javascript&colon;alert(1)) [z](&#x6A;avascript&#58;alert(1))",
    "<p>x y z</p>"],
  ["control characters",
    "[x](\u0001javascript:alert(1)) [y](java­script:alert(1))",
    "<p>[x](\u0001javascript:alert(1)) y</p>"],
  ["vbscript, data:text/html, file, blob",
    "[a](vbscript:x) [b](data:text/html,<script>alert(1)</script>) [c](file:///etc/passwd) [d](blob:x)",
    "<p>a b c d</p>"],
  ["javascript: picture",
    "![x](javascript:alert(1)) ![y](data:text/html;base64,AAAA)",
    "<p>x y</p>"],
  ["javascript: autolink",
    "<javascript:alert(1)> <data:text/html,x>",
    "<p>&lt;javascript:alert(1)&gt; &lt;data:text/html,x&gt;</p>"],
  ["javascript: by reference",
    "[x][j] ![y][j]\n\n[j]: javascript:alert(1)",
    "<p>x y</p>"],
  ["quotes cannot leave an attribute",
    "[x](http://a.b/\"onmouseover=\"alert(1)) ![a\"onerror=\"alert(1)](x.png \"t\\\" onload=\\\"alert(1)\")",
    "<p><a href=\"http://a.b/%22onmouseover=%22alert(1)\"↗>x</a> <img src=\"x.png\" alt=\"a&quot;onerror=&quot;alert(1)\" title=\"t&quot; onload=&quot;alert(1)\" loading=\"lazy\"></p>"],
  ["title and alt are escaped",
    "[x](/u \"<img src=x onerror=alert(1)>\") ![<script>](p.png)",
    "<p><a href=\"/u\" title=\"&lt;img src=x onerror=alert(1)&gt;\">x</a> <img src=\"p.png\" alt=\"&lt;script&gt;\" loading=\"lazy\"></p>"],
  ["allowed: http https mailto tel relative data:image",
    "[a](http://a.b) [b](https://a.b) [c](mailto:a@b.c) [d](tel:+123) [e](/p/q?r=1#s) [f](../g.md) [g](#top) ![h](data:image/png;base64,iVBORw0KGgo=) [i](data:image/png;base64,AA)",
    "<p><a href=\"http://a.b\"↗>a</a> <a href=\"https://a.b\"↗>b</a> <a href=\"mailto:a@b.c\"↗>c</a> <a href=\"tel:+123\"↗>d</a> <a href=\"/p/q?r=1#s\">e</a> <a href=\"../g.md\"↗>f</a> <a href=\"#top\">g</a> <img src=\"data:image/png;base64,iVBORw0KGgo=\" alt=\"h\" loading=\"lazy\"> i</p>"],
];

// 20,000 characters of an answer, for the timing line.
const UNIT = "## Section N\n\nSome **bold** text with `code`, a [link](https://example.com/x) and _emphasis_ that runs on for a while so the paragraph has a realistic length to it, like an answer.\n\n- one item with *stars*\n- another item\n  - nested deeper\n\n```js\nfunction f(a, b) {\n  return a + b; // sum\n}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n> A quote here.\n\n";
const BUDGET = 1000; // ms for all 200 chunks: parse (in the worker), DOM and layout

// What runs in the page: `__md.html(el)` writes a Markdown element's DOM as
// the rows are written (the header says how), `__md.settle(el)` waits for the
// battery's answer to the text the element now has, `__md.md(text,
// streaming)` gives a text to `#case` and reads `#case-out` back.
const PAGE = `window.__md=(()=>{
  const esc=s=>s.replace(/[&<>"]/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;"}[c]));
  const ORDER=["href","src","type","id","class","alt","title","aria-label","start","value","disabled","checked","loading","style","target","rel"];
  const BLOCK=/^(P|H[1-6]|UL|OL|BLOCKQUOTE|HR|SECTION)$/;
  const VOID=/^(BR|HR|IMG|INPUT)$/;
  // An element's attributes as the rows write them.
  const attrs=e=>{
    const m=new Map;
    for(const a of e.attributes){
      let v=a.value;
      if(a.name=="class"){v=v.split(/\\s+/).filter(c=>c&&c[0]!="_").join(" ");if(!v)continue}
      if(a.name=="style"){const t=/^T[HD]$/.test(e.tagName)&&e.style.textAlign;if(!t)continue;v="text-align:"+t}
      m.set(a.name,v);
    }
    if(e.tagName=="INPUT"){m.delete("checked");e.checked&&m.set("checked","")}
    const names=[...m.keys()].sort((a,b)=>{const x=ORDER.indexOf(a),y=ORDER.indexOf(b);return x<0&&y<0?(a<b?-1:1):x<0?1:y<0?-1:x-y});
    return names.map(n=>" "+n+((n=="disabled"||n=="checked")&&m.get(n)==""?"":'="'+esc(m.get(n))+'"')).join("");
  };
  // What an element holds, spans without attributes opened up: text and elements.
  const items=e=>{
    const out=[];
    for(const c of e.childNodes){
      if(c.nodeType==3){c.data&&out.push(c.data)}
      else if(c.nodeType==1){
        if(c.tagName=="SPAN"&&!attrs(c))out.push(...items(c));
        else if(!(c.tagName=="BUTTON"&&c.classList.contains("hk-md-copy")))out.push(c);
      }
    }
    return out;
  };
  const inside=e=>{
    const k=items(e);
    let s="";
    k.forEach((c,i)=>{
      const p=k[i-1];
      const block=x=>typeof x!="string"&&(BLOCK.test(x.tagName)||x.classList.contains("hk-md-code")||x.classList.contains("hk-md-table"));
      const back=x=>typeof x!="string"&&x.classList.contains("hk-md-back");
      if(i&&(block(c)||block(p))&&!(c==" "&&back(k[i+1]))&&!(p==" "&&k[i-2]&&k[i-2].tagName=="INPUT"))s+="\\n";
      s+=typeof c=="string"?esc(c):one(c);
    });
    return s;
  };
  const one=e=>{
    const t=e.tagName.toLowerCase();
    if(t=="pre"){
      const code=e.querySelector("code"),lines=[...e.querySelectorAll(".hk-l")],lang=e.getAttribute("data-lang");
      return "<pre><code"+(lang?' class="language-'+esc(lang)+'"':"")+">"+esc(lines.length?lines.map(l=>l.textContent).join("\\n"):code?code.textContent:e.textContent)+"</code></pre>";
    }
    if(VOID.test(e.tagName))return "<"+t+attrs(e)+">";
    if(t=="ul"||t=="ol")return "<"+t+attrs(e)+">\\n"+items(e).map(c=>typeof c=="string"?esc(c):one(c)).join("\\n")+"\\n</"+t+">";
    return "<"+t+attrs(e)+">"+inside(e)+"</"+t+">";
  };
  const html=el=>inside(el);
  const settle=async el=>{
    await null;await null;await null;
    for(let n=0;el.hasAttribute("data-busy");n++){
      if(n>40)throw new Error("the battery never answered");
      await new Promise(r=>{const o=new MutationObserver(()=>{o.disconnect();r()});o.observe(el,{attributes:true,attributeFilter:["data-busy"]});setTimeout(()=>{o.disconnect();r()},500)});
    }
    await null;
  };
  const put=(el,v)=>{el.value=v;el.dispatchEvent(new Event("input",{bubbles:true}))};
  const out=()=>document.querySelector("#case-out");
  // Gives a text to the element and waits for it to be drawn.
  const give=async(text,streaming)=>{
    const c=document.querySelector("#case-live");
    if(c.checked!=!!streaming)c.click();
    put(document.querySelector("#case"),text);
    await settle(out());
  };
  const md=async(text,streaming)=>{await give(text,streaming);return html(out())};
  // The same, for a row: code is coloured a moment after the block is drawn
  // (the highlighter is another call to the worker), so a row that holds
  // code is read again for a moment before it is called wrong.
  const row=async(text,streaming,want,clean)=>{
    await give(text,streaming);
    let got=clean(html(out()));
    for(let i=0;i<30&&got!==want&&out().querySelector("pre");i++){await new Promise(r=>setTimeout(r,20));got=clean(html(out()))}
    return got;
  };
  const sleep=ms=>new Promise(r=>setTimeout(r,ms));
  return {html,settle,put,give,md,row,out,sleep};
})()`;

export default async (page) => {
  const out = [];
  await page.size(1100, 900);
  const wait = async (js, tries = 80) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  await page.eval(PAGE);
  // (Was: until the element had its `md` function. Now: until every Markdown
  // on the page has its answer, and the long document's code its colours.)
  await wait(`document.querySelectorAll('.hk-md').length==4&&!document.querySelector('.hk-md[data-busy]')&&!!document.querySelector('#doc .hk-md-code [class^=hk-]')`, 200);

  // ---- what each construct becomes ----
  const CLEAN = `h=>h.split(' target="_blank" rel="noopener noreferrer"').join("↗")`;
  const render = (rows, streaming = () => false) => page.eval(`(async()=>{const got=[],rows=${JSON.stringify(rows.map((r, i) => [r[1], r[2], streaming(i)]))};for(const r of rows)got.push(await __md.row(r[0],r[2],r[1],${CLEAN}));return got})()`);
  for (const [title, rows] of [["constructs", CASES], ["addresses", UNSAFE]]) {
    const got = await render(rows);
    let bad = 0;
    rows.forEach((r, i) => {
      const ok = got[i] === r[2];
      ok || bad++;
      out.push((ok ? "ok    " : "FAIL  ") + r[0] + (ok ? "" : "\n        got  " + JSON.stringify(got[i]) + "\n        want " + JSON.stringify(r[2])));
    });
    out.push(`${title}: ${rows.length - bad} of ${rows.length} as expected`);
  }

  // ---- safety, asked of the browser itself ----
  // Everything hostile at once, in the page: no element may carry an event
  // handler, no link or picture an address outside the allowed schemes, and
  // every link that leaves the page opens apart from it. (Was: the HTML
  // string put into a div. Now: the elements the component made.)
  out.push("in the DOM: " + (await page.eval(`(async()=>{
    await __md.give(${JSON.stringify(UNSAFE.map((r) => r[1]).concat(CASES.map((r) => r[1])).join("\n\n"))},false);
    const d=__md.out();
    let on=0,bad=0,open=0,links=0,script=d.querySelectorAll('script,iframe,object,embed,style,form').length;
    for(const e of d.querySelectorAll('*')){
      for(const a of e.attributes)if(/^on/i.test(a.name))on++;
      const u=e.getAttribute('href')??e.getAttribute('src');
      if(u==null)continue;
      const p=new URL(u,'http://base.test/').protocol;
      if(!(p=="http:"||p=="https:"||p=="mailto:"||p=="tel:"||(e.tagName=="IMG"&&/^data:image\\//.test(u))))bad++;
      if(e.tagName=="A"&&u[0]!="#"&&!(u[0]=="/"&&u[1]!="/")){links++;if(e.target!="_blank"||e.rel!="noopener noreferrer")open++}
    }
    return "event handlers "+on+", script-like elements "+script+", bad addresses "+bad+", links not opened apart "+open+" of "+links;
  })()`)));
  out.push("streaming keeps it safe too: " + (await page.eval(`(async()=>{
    const src=${JSON.stringify(UNSAFE.map((r) => r[1]).join("\n\n"))},d=__md.out();
    let bad=0;
    for(let i=1;i<=src.length;i++){
      await __md.give(src.slice(0,i),true);
      for(const e of d.querySelectorAll('*')){
        for(const a of e.attributes)if(/^on/i.test(a.name))bad++;
        const u=e.getAttribute('href')??e.getAttribute('src');
        if(u!=null&&!/^(https?|mailto|tel):$/.test(new URL(u,'http://base.test/').protocol)&&!(e.tagName=="IMG"&&/^data:image\\//.test(u)))bad++;
      }
      if(d.querySelector('script'))bad++;
    }
    return bad+" bad at "+src.length+" cuts";
  })()`)));

  // ---- the element on the page ----
  out.push("the long document: " + (await page.eval(`(()=>{const d=document.querySelector('#doc');const q=s=>d.querySelectorAll(s).length;return "h "+q('h1,h2,h3,h4,h5,h6')+", code blocks "+q('.hk-md-code')+", highlighted "+(q('.hk-md-code [class^=hk-]')>0)+", table rows "+q('tr')+", checkboxes "+q('input[type=checkbox][disabled]')+", pictures "+q('img')+", footnotes "+q('.hk-md-fn li')+", raw elements from the text "+q('b,script')})()`)));
  out.push("first and last block sit flush: " + (await page.eval(`(()=>{const d=document.querySelector('#doc');return getComputedStyle(d.firstElementChild).marginTop+" "+getComputedStyle(d.lastElementChild).marginBottom})()`)));
  out.push("it takes the font-size written on it: " + (await page.eval(`getComputedStyle(document.querySelector('#doc')).fontSize+" "+getComputedStyle(document.querySelector('#preview')).fontSize`)));
  out.push("a picture stays inside the column: " + (await page.eval(`(()=>{const d=document.querySelector('#doc'),i=d.querySelector('img');return i.getBoundingClientRect().width<=d.getBoundingClientRect().width+1})()`)));
  out.push("a wide code block scrolls sideways, the page does not: " + (await page.eval(`(()=>{const p=[...document.querySelectorAll('#doc pre')].find(p=>p.scrollWidth>p.clientWidth);return !!p+" "+(document.documentElement.scrollWidth<=innerWidth)})()`)));

  // A footnote's number goes to the note without changing the address (the
  // page's routes live after #), and the note's arrow goes back.
  await page.eval(`document.querySelector('#doc .hk-md-ref a').scrollIntoView({block:"center"})`);
  const hash0 = await page.eval(`location.hash`);
  await page.click("#doc .hk-md-ref a");
  await page.sleep(700);
  out.push("a footnote link: address unchanged " + ((await page.eval(`location.hash`)) === hash0) + ", the note is in view " + (await page.eval(`(()=>{const r=document.querySelector('#doc #fn-1').getBoundingClientRect();return r.top>=0&&r.bottom<=innerHeight})()`)));

  // The copy button: the code goes to the clipboard, a check shows for 2 s.
  await page.send("Browser.grantPermissions", { permissions: ["clipboardReadWrite", "clipboardSanitizedWrite"] });
  await page.eval(`document.querySelector('#preview .hk-md-copy').scrollIntoView({block:"center"})`);
  await page.sleep(100);
  await page.click("#preview .hk-md-copy");
  await page.sleep(100);
  const clip = await page.eval(`navigator.clipboard.readText().catch(e=>"(clipboard not readable here)")`);
  out.push("copy: pressed " + (await page.eval(`(()=>{const b=document.querySelector('#preview .hk-md-copy');return b.hasAttribute('data-ok')+", check shown "+(getComputedStyle(b.querySelector('.hk-md-ok')).display!="none")+", label "+b.getAttribute('aria-label')})()`)) + ", clipboard " + JSON.stringify(clip));

  // Edit and preview: typing changes only the block typed in. (The old
  // element replaced that block's node, so one fewer was kept; this one
  // changes it where it stands, so all are.)
  await page.eval(`(()=>{const p=document.querySelector('#preview');window.__k=[...p.children]})()`);
  await page.eval(`(()=>{const t=document.querySelector('#draft');t.focus();const i=t.value.indexOf("Type on");t.setSelectionRange(i,i)})()`);
  await page.type("So: ");
  await page.sleep(100);
  await page.eval(`__md.settle(document.querySelector('#preview'))`);
  out.push("typing in the second block: " + (await page.eval(`(()=>{const p=document.querySelector('#preview'),k=[...p.children];return "blocks "+k.length+", kept "+k.filter((e,i)=>e===window.__k[i]).length+", new text "+JSON.stringify(k[1].textContent.slice(0,12))+", copy button still pressed "+p.querySelector('.hk-md-copy').hasAttribute('data-ok')})()`)));
  await page.sleep(2100);
  out.push("the check goes after 2 s: " + !(await page.eval(`document.querySelector('#preview .hk-md-copy').hasAttribute('data-ok')`)));

  // ---- streaming ----
  // The answer is cut at every position (the scrub slider says how much has
  // arrived). At each: nothing of an unfinished construct may show, and
  // every block but the last must still be there as the very node it was
  // (the footnotes, which stay at the foot, are not the last block of the
  // text: the block above them is). (Changed with the harness: each cut
  // waits for the battery's answer; a block is known by its class among
  // Mote's own, not by its whole class attribute.)
  const stream = await page.eval(`(async()=>{
    const s=document.querySelector('#scrub'),o=document.querySelector('#stream-out'),n=+s.max;
    const set=async v=>{__md.put(s,v);await __md.settle(o)};
    const is=(e,c)=>!!e&&e.classList.contains(c);
    const prose=()=>{const c=o.cloneNode(true);c.querySelectorAll('pre').forEach(p=>p.remove());return c.innerText??c.textContent};
    let raw=[],moved=[],prev=[],max=0,pend=0,codeKept=0,codeSteps=0;
    await set(0);
    for(let i=1;i<=n;i++){
      await set(i);
      const kids=[...o.children];
      const t=prose();
      if(/[*\`~\\[\\]|#>_]|\\]\\(|(^|\\n)\\s*(-|\\+|=+|-{2,}|\\d+[.)])\\s*($|\\n)/.test(t))raw.push(i+":"+JSON.stringify(t.slice(-24)));
      const was=prev.filter(e=>!is(e,"hk-md-fn"));
      for(let k=0;k<was.length-1;k++)if(was[k].parentNode!==o){moved.push(i);break}
      const pl=prev[prev.length-1],kl=kids[prev.length-1];
      if(is(pl,"hk-md-code")&&is(kl,"hk-md-code")){codeSteps++;pl===kl&&codeKept++}
      pend=Math.max(pend,o.querySelectorAll('a.hk-md-pending').length);
      max=Math.max(max,kids.length);prev=kids;
    }
    await set(n);
    return "cuts "+n+", raw markers showing at "+raw.length+(raw.length?" ("+raw.slice(0,4).join(" ")+")":"")+", an earlier block replaced at "+moved.length+(moved.length?" ("+moved.slice(0,6).join(" ")+")":"")+", blocks at the end "+o.children.length+", a growing code block kept its frame "+codeKept+" of "+codeSteps+" steps, links pending at once at most "+pend+", none left pending "+!o.querySelector('a.hk-md-pending');
  })()`);
  out.push("the answer, cut everywhere: " + stream);
  // (Was: the two HTML strings compared. Now: the streamed element and the
  // same text given whole to `#case-out`, both read back from the DOM.)
  out.push("when it has all arrived it is what it would be without streaming: " + (await page.eval(`(async()=>{const o=document.querySelector('#stream-out');await __md.give(document.querySelector('#source').value,false);let a,b;for(let i=0;i<50;i++){a=__md.html(o);b=__md.html(__md.out());if(a===b)break;await __md.sleep(20)}return a===b&&a.length>1000})()`)));

  // What unfinished constructs become, one by one.
  const TAILS = [
    ["an open **", "some **bold te", "<p>some <strong>bold te</strong></p>"],
    ["half of the closing **", "some **bold*", "<p>some <strong>bold</strong></p>"],
    ["an open * and _", "an *em and _under", "<p>an <em>em and <em>under</em></em></p>"],
    ["an open `", "call `foo(", "<p>call <code>foo(</code></p>"],
    ["an open ~~", "was ~~wrong", "<p>was <del>wrong</del></p>"],
    ["only the marker so far", "then **", "<p>then</p>"],
    ["a link's text", "see [the do", '<p>see <a class="hk-md-pending">the do</a></p>'],
    ["a link's address on its way", "see [the docs](https://exa", '<p>see <a class="hk-md-pending">the docs</a></p>'],
    ["a picture on its way", "look ![a cat](https://exa", "<p>look</p>"],
    ["a reference not defined yet", "see [the docs][d] now", '<p>see <a class="hk-md-pending">the docs</a> now</p>'],
    ["a footnote not defined yet", "so[^1] it is", '<p>so<sup class="hk-md-ref"><a href="#fn-1" id="fnref-1">1</a></sup> it is</p>'],
    ["an open fence", "```zzz\nlet a", '<div class="hk-md-code"><div class="hk-md-bar"><span class="hk-md-lang">zzz</span></div><pre><code class="language-zzz">let a</code></pre></div>'],
    ["a fence closing", "```zzz\nlet a\n``", '<div class="hk-md-code"><div class="hk-md-bar"><span class="hk-md-lang">zzz</span></div><pre><code class="language-zzz">let a</code></pre></div>'],
    ["a list marker alone", "- one\n-", "<ul>\n<li>one</li>\n</ul>"],
    ["a number alone", "1. one\n2.", "<ol>\n<li>one</li>\n</ol>"],
    ["a dash under a paragraph is not yet a heading", "Total\n-", "<p>Total</p>"],
    ["a table's first row", "Here:\n\n| a | b |", "<p>Here:</p>"],
    ["a table's second row on its way", "| a | b |\n|--", ""],
    ["a table's row on its way", "| a | b |\n|---|---|\n| 1 | *2", '<div class="hk-md-table"><table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>1</td><td><em>2</em></td></tr></tbody></table></div>'],
    ["a task box on its way", "- [x] a\n- [", '<ul class="hk-md-tasks">\n<li class="hk-md-task"><input type="checkbox" disabled checked> a</li>\n<li class="hk-md-task"><input type="checkbox" disabled> </li>\n</ul>'],
    ["only the END is finished for it", "an **open one\n\nand `this", "<p>an **open one</p>\n<p>and <code>this</code></p>"],
    ["not streaming, nothing is", "some **bold te and `co", "<p>some **bold te and `co</p>"],
  ];
  const tails = await render(TAILS, (i) => i < TAILS.length - 1);
  let tbad = 0;
  TAILS.forEach((r, i) => {
    const ok = tails[i] === r[2];
    ok || tbad++;
    out.push((ok ? "ok    " : "FAIL  ") + "streaming, " + r[0] + (ok ? "" : "\n        got  " + JSON.stringify(tails[i]) + "\n        want " + JSON.stringify(r[2])));
  });
  out.push(`unfinished ends: ${TAILS.length - tbad} of ${TAILS.length} as expected`);

  // A pressed copy button and a scrolled code block outlive later chunks.
  out.push("while more arrives: " + (await page.eval(`(async()=>{
    const s=document.querySelector('#scrub'),o=document.querySelector('#stream-out'),src=document.querySelector('#source').value;
    const set=async v=>{__md.put(s,v);await __md.settle(o)};
    const mid=src.indexOf("get(key)");
    await set(mid);
    const code=o.querySelector('.hk-md-code'),pre=code.querySelector('pre');
    code.querySelector('.hk-md-copy').click();
    o.style.width="260px";pre.scrollLeft=40;
    const sel=getSelection();sel.selectAllChildren(o.firstElementChild);
    for(let i=mid;i<=src.length;i+=7)await set(i);
    await set(src.length);
    const r="the code block is the same node "+(o.querySelector('.hk-md-code')===code)+", its button still pressed "+code.querySelector('.hk-md-copy').hasAttribute('data-ok')+", still scrolled "+(pre.scrollLeft==40)+", the selection is still "+JSON.stringify(sel.toString().slice(0,12));
    o.style.width="";sel.removeAllRanges();
    return r;
  })()`)));

  // ---- timing ----
  // 20,000 characters arriving in 200 chunks, through the element itself
  // with streaming on; each chunk is parsed (in the worker: the time counted
  // is until its answer is drawn), put in the page and laid out.
  let big = "";
  for (let k = 1; big.length < 20000; k++) big += UNIT.replace("N", k);
  big = big.slice(0, 20000);
  const ms = await page.eval(`(async()=>{
    const t=document.querySelector('#source'),s=document.querySelector('#scrub'),o=document.querySelector('#stream-out');
    const old=t.value;
    const put=async(el,v)=>{__md.put(el,v);await __md.settle(o)};
    await put(s,0);await put(t,${JSON.stringify(big)});
    let total=0,kept=0,prev=[];
    for(let i=1;i<=200;i++){
      const a=performance.now();
      await put(s,i*100);
      o.offsetHeight;
      total+=performance.now()-a;
      const kids=[...o.children];
      kept+=prev.filter((e,k)=>e===kids[k]).length;prev=kids;
    }
    const r=[total,o.textContent.length,o.children.length,kept];
    await put(s,0);await put(t,old);await put(s,old.length);
    return r;
  })()`);
  out.push(`200 chunks of 100 characters: under ${BUDGET} ms in all ${ms[0] < BUDGET}, ${ms[2]} blocks at the end, blocks carried over between chunks ${ms[3]}`);
  if (process.env.MD_TIMES) out.push(`  (it took ${ms[0].toFixed(0)} ms: ${(ms[0] / 200).toFixed(2)} ms a chunk)`);

  // ---- light, dark, phone ----
  const colours = () => page.eval(`(()=>{const d=document.querySelector('#doc'),c=s=>getComputedStyle(d.querySelector(s));return [getComputedStyle(d).color,c('.hk-md-code').backgroundColor,c('a').color,c('.hk-md-code').borderRadius].join(" | ")})()`);
  const light = await colours();
  await page.eval(`document.querySelector('#scheme').click()`);
  await page.sleep(150);
  const dark = await colours();
  out.push("light and dark differ in text and card, share the accent and the 8px radius: " + (light.split(" | ")[0] !== dark.split(" | ")[0] && light.split(" | ")[1] !== dark.split(" | ")[1]) + " " + (light.split(" | ")[3] === "8px"));
  await page.size(390, 800);
  await page.sleep(150);
  out.push("at phone width nothing is wider than the window: " + (await page.eval(`document.documentElement.scrollWidth<=innerWidth`)) + ", a wide table scrolls inside its frame: " + (await page.eval(`(()=>{const t=document.querySelector('#doc .hk-md-table');return t.scrollWidth>t.clientWidth})()`)));
  await page.eval(`document.querySelector('#scheme').click()`);
  return out;
};
