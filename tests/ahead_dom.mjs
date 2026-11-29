// The back end's stand-in for a page's DOM (runtime/server/dom.mote, part DOM, `DOMK`), compiled
// by `mote runtime DOM --server` and loaded here alone: trees built and moved, attributes, styles,
// classes, data, markup read and written, selectors, copies, kinds. Each check prints what it gave.
//   node tests/ahead_dom.mjs <the part's JavaScript>
import { readFileSync } from "node:fs";

const names = xs => [...xs].map(n => n.nodeName + (n.nodeType == 3 ? ":" + n.data : ""));
const tree = ({ document: d }) => {
  const ul = d.createElement("ul");
  for (const w of ["a", "b", "c"]) {
    const li = d.createElement("li");
    li.textContent = w;
    li.id = w;
    ul.append(li);
  }
  d.body.append(ul);
  return ul;
};
const parsed = (dom, html) => {
  const div = dom.document.createElement("div");
  div.innerHTML = html;
  dom.document.body.append(div);
  return div;
};
const c = (name, f) => ({ name, f });

const checks = [
  c("empty document", ({ document: d }) => [d.documentElement.outerHTML, d.head.nodeName, d.body.tagName, d.nodeType]),
  c("createElement and text", ({ document: d }) => {
    const p = d.createElement("P");
    p.append("one ", d.createTextNode("two"), d.createComment(" c "));
    return [p.outerHTML, p.tagName, p.localName, p.childNodes.length, p.textContent];
  }),
  c("fragment appended", ({ document: d }) => {
    const f = d.createDocumentFragment();
    f.append(d.createElement("i"), "t", d.createElement("b"));
    const p = d.createElement("p");
    p.appendChild(f);
    return [p.innerHTML, f.childNodes.length, p.firstChild.parentNode == p];
  }),
  c("prepend before after", dom => {
    const ul = tree(dom), d = dom.document;
    const x = d.createElement("li"), y = d.createElement("li"), z = d.createElement("em");
    x.textContent = "x"; y.textContent = "y"; z.textContent = "z";
    ul.prepend(x);
    ul.querySelector("#b").before(y);
    ul.querySelector("#c").after(z, "tail");
    return ul.innerHTML;
  }),
  c("moving a node that has a parent", dom => {
    const ul = tree(dom), d = dom.document;
    const a = ul.querySelector("#a");
    const other = d.createElement("ol");
    other.append(a);
    ul.append(ul.firstChild);
    return [ul.innerHTML, other.innerHTML, a.parentNode == other];
  }),
  c("remove replaceWith replaceChildren", dom => {
    const ul = tree(dom), d = dom.document;
    ul.querySelector("#a").remove();
    const n = d.createElement("b");
    n.textContent = "new";
    ul.querySelector("#b").replaceWith(n, "t");
    const before = ul.innerHTML;
    const p = d.createElement("p");
    p.replaceChildren(ul.lastChild, "x");
    return [before, ul.innerHTML, p.innerHTML];
  }),
  c("insertBefore removeChild", dom => {
    const ul = tree(dom), d = dom.document;
    const n = d.createElement("li");
    n.id = "n";
    const got = ul.insertBefore(n, ul.querySelector("#b"));
    ul.insertBefore(d.createElement("hr"), null);
    const r = ul.removeChild(ul.querySelector("#c"));
    return [ul.innerHTML, got == n, r.parentNode];
  }),
  c("siblings and children", dom => {
    const ul = tree(dom);
    ul.insertBefore(dom.document.createTextNode(" "), ul.querySelector("#b"));
    const b = ul.querySelector("#b");
    return [
      ul.firstChild.id, ul.lastChild.id, b.previousSibling.nodeName, b.nextSibling.id, ul.firstChild.previousSibling,
      ul.lastChild.nextSibling, names(ul.childNodes), ul.children.map(x => x.id), ul.childElementCount,
      ul.firstElementChild.id, ul.lastElementChild.id, ul.querySelector("#a").nextElementSibling.id, ul.hasChildNodes(),
      b.parentElement.tagName, dom.document.documentElement.parentElement,
    ];
  }),
  c("textContent", dom => {
    const div = parsed(dom, "a<b>b<!--no-->c</b><i>d</i>");
    const t = div.textContent;
    div.querySelector("b").textContent = "<x>";
    const after = div.innerHTML;
    div.textContent = "";
    const emptied = div.childNodes.length;
    const tx = dom.document.createTextNode("q");
    tx.textContent = "r";
    tx.data += "s";
    return [t, after, emptied, tx.nodeValue, tx.textContent];
  }),
  c("attributes", ({ document: d }) => {
    const e = d.createElement("div");
    e.setAttribute("title", 'a "b" & c');
    e.setAttribute("aria-x", 3);
    const g = [e.getAttribute("title"), e.getAttribute("nope"), e.hasAttribute("aria-x"), e.hasAttribute("z")];
    e.removeAttribute("aria-x");
    const t1 = e.toggleAttribute("hidden");
    const t2 = e.toggleAttribute("hidden");
    const t3 = e.toggleAttribute("open", true);
    const t4 = e.toggleAttribute("open", true);
    e.hidden = true;
    e.disabled = true;
    e.disabled = false;
    e.className = "k j";
    e.href = "/x";
    return [g, t1, t2, t3, t4, e.outerHTML, e.hidden, e.className, e.href, e.src, e.attributes];
  }),
  c("style", ({ document: d }) => {
    const e = d.createElement("div");
    e.style.color = "red";
    e.style.backgroundColor = "blue";
    e.style.setProperty("--gap", "4px");
    e.style.setProperty("margin", "0", "important");
    const one = [e.outerHTML, e.style.cssText, e.style.color, e.style.backgroundColor, e.style.getPropertyValue("--gap"), e.style.margin];
    e.style.removeProperty("color");
    e.style.backgroundColor = "";
    e.style.setProperty("--gap", null);
    const two = [e.outerHTML, e.getAttribute("style")];
    e.style.cssText = "top: 1px; left:2px";
    const three = [e.outerHTML, e.style.top, e.style.left, e.style.cssText];
    e.setAttribute("style", "width:3px");
    return [one, two, three, e.style.width, e.outerHTML];
  }),
  c("style from markup", dom => {
    const div = parsed(dom, '<p style="color: red; font-size:2px">x</p>');
    const p = div.firstChild;
    p.style.fontSize = "3px";
    return [p.outerHTML, p.style.color, p.style.cssText];
  }),
  c("classList", ({ document: d }) => {
    const e = d.createElement("i");
    e.classList.add("a", "b", "a");
    e.classList.remove("a");
    const t1 = e.classList.toggle("c");
    const t2 = e.classList.toggle("b");
    const t3 = e.classList.toggle("d", true);
    const t4 = e.classList.toggle("d", false);
    return [e.className, t1, t2, t3, t4, e.classList.contains("c"), e.classList.contains("b"), e.outerHTML];
  }),
  c("dataset", ({ document: d }) => {
    const e = d.createElement("i");
    e.dataset.userId = 7;
    e.dataset.x = "y";
    const g = [e.dataset.userId, e.dataset.nope, "x" in e.dataset, "q" in e.dataset, e.getAttribute("data-user-id")];
    delete e.dataset.x;
    return [g, e.outerHTML];
  }),
  c("innerHTML set and template", ({ document: d }) => {
    const t = d.createElement("template");
    t.innerHTML = "<li class=a>1</li><li>2</li>";
    const u = d.createElement("ul");
    u.append(t.content.cloneNode(true));
    return [t.innerHTML, t.childNodes.length, t.content.childNodes.length, u.innerHTML, t.outerHTML];
  }),
  c("void elements", dom => parsed(dom, "a<br>b<img src=x.png alt=''><input type=checkbox checked><hr/>c").innerHTML),
  c("attributes quoted, unquoted, bare", dom => {
    const div = parsed(dom, `<a href="/x?a=1&amp;b=2" title='it&#39;s' data-n=5 hidden class = "p q">t</a>`);
    const a = div.firstChild;
    return [div.innerHTML, a.getAttribute("href"), a.getAttribute("title"), a.getAttribute("data-n"), a.hasAttribute("hidden"), a.className];
  }),
  c("entities", dom => {
    const div = parsed(dom, "a &amp; b &lt;c&gt; &#39;d&#x27; e&nbsp;f &quot; &unknown; &#65;");
    return [div.textContent, div.innerHTML];
  }),
  c("comments", dom => {
    const div = parsed(dom, "a<!-- one -->b<!--two--><i><!---->x</i>");
    return [div.innerHTML, names(div.childNodes), div.textContent];
  }),
  c("script and style raw text", dom => {
    const div = parsed(dom, '<script>if (a < b && c > d) x("<b>")</script><style>a > b { color: red }</style><p>after</p>');
    return [div.innerHTML, div.querySelector("script").textContent, div.children.length];
  }),
  c("inline svg", dom => {
    const div = parsed(dom, '<svg viewBox="0 0 24 24" width=16><path d="M1 2L3 4z"/><linearGradient id=g></linearGradient></svg><span>s</span>');
    const svg = div.querySelector("svg"), path = div.querySelector("path");
    return [div.innerHTML, svg.tagName, path.tagName, svg.getAttribute("viewBox"), div.querySelector("linearGradient")?.tagName, div.children.map(x => x.tagName), path instanceof dom.kinds.SVGElement, div instanceof dom.kinds.SVGElement];
  }),
  c("nested lists", dom => {
    const div = parsed(dom, "<ul><li>a<ul><li>a1</li><li>a2</li></ul></li><li>b</li></ul>");
    return [div.innerHTML, div.querySelectorAll("li").length, div.querySelectorAll("ul > li").map(x => x.firstChild.data), div.querySelector("ul ul").children.length];
  }),
  c("unclosed and stray", dom => parsed(dom, "<div><p>a</span>b</div>c</i>d<e").innerHTML),
  c("escaping out", ({ document: d }) => {
    const e = d.createElement("p");
    e.setAttribute("title", `"<&>'`);
    e.textContent = `<a href="x">&</a>`;
    return e.outerHTML;
  }),
  c("input value and checked", ({ document: d }) => {
    const i = d.createElement("input");
    i.value = 'say "hi"';
    i.checked = true;
    const t = d.createElement("textarea");
    t.value = "<x>";
    const b = d.createElement("input");
    b.type = "checkbox";
    return [i.outerHTML, t.outerHTML, b.outerHTML, i.value, i.checked];
  }),
  c("selectors", dom => {
    const div = parsed(dom, `<nav id=top class="bar main"><a href="/a" class=x>1</a><a href="https://e" lang=en-GB>2</a><span><a class="x y">3</a></span></nav><p data-k="v w">p</p>`);
    const d = dom.document;
    const q = s => d.querySelectorAll(s).map(x => x.textContent);
    return {
      tag: q("a"), id: q("#top").length, cls: q(".x"), attr: q("[href]"), eq: q('[href="/a"]'), starts: q("[href^=https]"),
      ends: q("[href$=e]"), has: q("[data-k*=w]"), word: q("[data-k~=w]"), dash: q("[lang|=en]"), desc: q("nav a"), child: q("nav > a"),
      either: q("p, span a"), not: q("a:not(.x)"), many: q("nav.bar.main > span > a.y"), star: q("span > *"), bad: q("a:hover"), none: d.querySelector(".zz"),
      first: d.querySelector("a").textContent, matches: [d.querySelector("a").matches("nav > .x"), d.querySelector("a").matches("span a")],
      closest: [d.querySelector(".y").closest("nav").id, d.querySelector(".y").closest("p"), d.querySelector(".y").closest("a").textContent],
      byId: d.getElementById("top").tagName, byIdNone: d.getElementById("zz"), byTag: div.getElementsByTagName("A").length,
    };
  }),
  c("cloneNode", dom => {
    const div = parsed(dom, '<p class=a id=p>x<b>y</b><!--c--></p>');
    const p = div.firstChild;
    const deep = p.cloneNode(true), shallow = p.cloneNode(false);
    deep.querySelector("b").textContent = "z";
    return [deep.outerHTML, shallow.outerHTML, p.outerHTML, deep.parentNode, deep.isConnected];
  }),
  c("contains and isConnected", dom => {
    const ul = tree(dom), d = dom.document;
    const loose = d.createElement("div");
    const inner = d.createElement("i");
    loose.append(inner);
    return [ul.contains(ul.querySelector("#b")), ul.contains(ul), ul.querySelector("#b").contains(ul), d.contains(ul), ul.isConnected, loose.isConnected, inner.isConnected, d.body.isConnected, inner.getRootNode() == loose, ul.getRootNode() == d];
  }),
  c("instanceof", dom => {
    const { document: d, kinds: k } = dom;
    const xs = [d.createElement("div"), d.createElement("input"), d.createTextNode("t"), d.createComment("c"), d.createDocumentFragment(), d, "s", null, {}, d.createElement("video"), d.createElement("template")];
    return xs.map(x => Object.keys(k).filter(n => x instanceof k[n]));
  }),
  c("parse into head", dom => {
    const { document: d, parse } = dom;
    parse('<meta charset=utf-8><title>T &amp; U</title><link rel=icon href=x.png><base href="./">', d.head);
    return [d.head.innerHTML, d.querySelector("base").getAttribute("href"), d.head.children.length];
  }),
  c("own properties and stubs", ({ document: d }) => {
    const e = d.createElement("canvas");
    e.foo = 3;
    e.addEventListener("click", () => {});
    e.scrollTop = 5;
    return [e.foo, e.offsetWidth, e.clientHeight, e.scrollTop, e.getContext("2d"), e.getBoundingClientRect().width, "foo" in e, "append" in e, "zz" in e, e.ownerDocument == d, d.title, d.readyState, d.activeElement == d.body, e.nope, e.dispatchEvent({}), typeof e.animate().cancel];
  }),
  c("nodeName and nodeType", ({ document: d }) => {
    const xs = [d.createElement("div"), d.createTextNode("t"), d.createComment("c"), d.createDocumentFragment()];
    return xs.map(x => [x.nodeName, x.nodeType, x.nodeValue]);
  }),
  c("createElementNS", ({ document: d }) => {
    const s = d.createElementNS("http://www.w3.org/2000/svg", "svg");
    const r = d.createElementNS("http://www.w3.org/2000/svg", "rect");
    s.append(r);
    r.setAttribute("width", 3);
    return [s.outerHTML, s.tagName, r.tagName];
  }),
  c("innerHTML replaces", dom => {
    const div = parsed(dom, "<b>1</b>");
    const b = div.firstChild;
    div.innerHTML = "<i>2</i>";
    return [div.innerHTML, b.parentNode];
  }),
  c("text in raw parent", ({ document: d }) => {
    const s = d.createElement("script");
    s.textContent = "a<b && c";
    const st = d.createElement("style");
    st.append("x>y");
    return [s.outerHTML, st.outerHTML];
  }),
  c("hidden property", dom => {
    const div = parsed(dom, "<p hidden>x</p>");
    const p = div.firstChild;
    const was = p.hidden;
    p.hidden = false;
    return [was, p.outerHTML];
  }),
];

// Where a browser does what is easy to get wrong.
const fixed = [
  c("template parsed from markup", dom => {
    const div = parsed(dom, "<template><b>x</b></template><i>after</i>");
    const t = div.firstChild;
    return [div.innerHTML, t.childNodes.length, t.content?.childNodes.length];
  }),
  c("an entity named like Object's own", dom => parsed(dom, "a&constructor;b&toString;").innerHTML),
  c("a numeric entity out of range", dom => parsed(dom, "&#99999999;&#0;&#xD800;").textContent),
  c("String(node) and constructor", ({ document: d }) => [String(d.createElement("p")), d.createElement("p").constructor == Object]),
  c("cloneNode keeps a style set by property", ({ document: d }) => {
    const e = d.createElement("p");
    e.style.color = "red";
    return e.cloneNode(true).outerHTML;
  }),
  c("classList.remove adds no class", ({ document: d }) => {
    const e = d.createElement("p");
    e.classList.remove("x");
    e.classList.toggle("y", false);
    return e.outerHTML;
  }),
  c("document nodeName", ({ document: d }) => d.nodeName),
  c("after its own next sibling", dom => {
    const ul = tree(dom);
    ul.querySelector("#a").after(ul.querySelector("#b"));
    return ul.innerHTML;
  }),
  c("before its own previous sibling", dom => {
    const ul = tree(dom);
    ul.querySelector("#b").before(ul.querySelector("#a"), dom.document.createElement("hr"));
    return ul.innerHTML;
  }),
  c("prepend of the first child", dom => {
    const ul = tree(dom);
    ul.prepend(ul.firstChild, ul.lastChild);
    return ul.innerHTML;
  }),
  c("insertBefore of itself", dom => {
    const ul = tree(dom);
    const a = ul.querySelector("#a");
    ul.insertBefore(a, a);
    return ul.innerHTML;
  }),
  c("replaceWith with itself", dom => {
    const ul = tree(dom);
    const a = ul.querySelector("#a");
    a.replaceWith("x", a);
    return ul.innerHTML;
  }),
  c("a node into itself", ({ document: d }) => {
    const a = d.createElement("div"), b = d.createElement("p");
    a.append(b);
    try {
      b.append(a);
    } catch (e) {
      return "refused";
    }
    return "allowed";
  }),
  c("texts beside texts parse as one", dom => names(parsed(dom, "a<b && c &amp; d").childNodes)),
  c("an attribute said twice", dom => parsed(dom, '<i a="1" a="2"></i>').innerHTML),
  c("svg is no HTMLElement", dom => {
    const div = parsed(dom, "<svg><path/></svg>");
    return [div.firstChild instanceof dom.kinds.HTMLElement, div.firstChild.nodeName, div instanceof dom.kinds.HTMLElement];
  }),
  c("previousElementSibling", dom => tree(dom).lastChild.previousElementSibling?.id),
  c("value set over an attribute", dom => {
    const div = parsed(dom, '<input value=old type=text><input type=checkbox checked>');
    div.firstChild.value = "new";
    div.lastChild.checked = false;
    return div.innerHTML;
  }),
  c("el.style = text", ({ document: d }) => {
    const e = d.createElement("p");
    e.style = "color:red";
    return [e.outerHTML, e.style.color];
  }),
  c("raw text after a letter that lowercases longer", dom => parsed(dom, "İ<script>a</script><b>x</b>").innerHTML),
];

const DOMK = new Function(readFileSync(process.argv[2], "utf8") + "\nreturn DOMK;")();
for (const one of [...checks, ...fixed]) {
  let got;
  try {
    const r = one.f(DOMK());
    got = typeof r == "string" ? r : JSON.stringify(r);
  } catch (e) {
    got = "throws: " + e.message;
  }
  console.log(one.name + ": " + got);
}
