// html.clean, html.text and `htmlframe` in a real browser (tests/html/app.mote, under the strict
// policy). Every case of the published sets of sanitizer bypasses (DOMPurify's fixtures, OWASP's
// filter-evasion cheat sheet; tests/html/fetch.sh) and of tests/html/cases.txt is shown in the
// frame, and the run fails on any script that runs (a script compiled anywhere in the page, a
// dialog, the policy refusing one) and any request made after the page has loaded. What the
// cleaner wrote is also read again by the browser's own parser, and what the browser then sees,
// and what the frame holds, is held to the allow-list. The battery's tree of each case is held
// to the browser's own. The hand-written letters (tests/html/letters) are drawn as written and
// as cleaned, pictures left out in both, and the two pictures compared.
//
// CORPUS: the corpus folder. LETTERS: the letters' folder. LOG: a file for the long account.
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const corpus = process.env.CORPUS;
const letters = process.env.LETTERS;
const log = [];

// The cases, read as text: nothing downloaded is run.
function dompurify() {
  let s = readFileSync(join(corpus, "dompurify-expect.mjs"), "utf8").replace(/^\s*export default/, "").trim().replace(/;\s*$/, "");
  // (A JavaScript array of plain records, with commas left before `]` and `}`: those go.)
  let o = "";
  let q = null;
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (q) {
      o += c;
      if (c == "\\") o += s[++i];
      else if (c == q) q = null;
      continue;
    }
    if (c == '"') {
      q = c;
      o += c;
      continue;
    }
    if (c == ",") {
      let j = i + 1;
      while (/\s/.test(s[j])) j++;
      if (s[j] == "]" || s[j] == "}") continue;
    }
    o += c;
  }
  return JSON.parse(o).map((x) => x.payload);
}
function owasp() {
  const md = readFileSync(join(corpus, "owasp-xss-filter-evasion.md"), "utf8");
  const out = [];
  for (const m of md.matchAll(/^```[a-z]*\n([\s\S]*?)^```/gm)) out.push(m[1].replace(/\n$/, ""));
  return out;
}
const own = () => readFileSync(join(letters, "..", "cases.txt"), "utf8").split(/\n----\n/);

// What the browser is asked, inside the page: is a document (or the cleaner's text read again)
// within the allow-list? The lists are the battery's (batteries/html/clean.rs).
const CHECK = String.raw`
self.__allow = (() => {
  const KEEP = new Set("a abbr acronym address article aside b bdi bdo big blockquote br caption center cite code col colgroup dd del details dfn div dl dt em figcaption figure font footer h1 h2 h3 h4 h5 h6 header hgroup hr i img ins kbd li main mark nav ol p pre q rp rt ruby s samp section small span strike strong sub summary sup table tbody td tfoot th thead time tr tt u ul var wbr".split(" "));
  const ATTRS = new Set("dir lang title hidden role aria-label aria-hidden align valign width height bgcolor border style class id href name target rel src alt hspace vspace cellpadding cellspacing frame rules summary background colspan rowspan nowrap abbr scope headers span start type reversed value color face size noshade clear datetime open".split(" "));
  const LINK = /^(https?:|mailto:|tel:|#h-)/i;
  return (mode, proxy) => {
    const picture = (u) => /^(data:image\/(png|gif|jpeg|jpg|webp|bmp|avif)[;,]|blob:)/i.test(u) || (mode == "proxy" && u.startsWith(proxy)) || (mode == "allow" && /^https?:/i.test(u));
    const decls = (st, where, bad) => {
      for (let i = 0; i < st.length; i++) {
        const p = st[i];
        const v = st.getPropertyValue(p);
        if (/url\(/i.test(v)) {
          if (p != "background-image") bad.push(where + ": url() in " + p);
          for (const m of v.matchAll(/url\("?([^")]*)"?\)/gi)) if (!picture(m[1])) bad.push(where + ": a picture from " + m[1]);
        }
        if (/expression|javascript:|-moz-binding|behavior/i.test(p + v)) bad.push(where + ": " + p + ": " + v);
        if (p == "position" && !/^(static|relative)$/.test(v)) bad.push(where + ": position " + v);
        if (/^(content|cursor|list-style-image|border-image-source|mask|z-index)/.test(p) && v && v != "initial") bad.push(where + ": " + p);
      }
    };
    const sheet = (text, bad) => {
      if (/@import|@font-face/i.test(text)) bad.push("a sheet with " + text.match(/@import|@font-face/i)[0]);
      const s = new CSSStyleSheet();
      s.replaceSync(text);
      const walk = (rules) => {
        for (const r of rules) {
          if (r.style) decls(r.style, "rule " + r.selectorText, bad);
          else if (r.cssRules) walk(r.cssRules);
          else bad.push("a rule of another kind: " + r.cssText.slice(0, 60));
        }
      };
      walk(s.cssRules);
    };
    // root: a document (the frame's, or the cleaner's text read again), and whether its head is ours.
    return (doc, ours) => {
      const bad = [];
      for (const el of doc.querySelectorAll("*")) {
        const tag = el.localName;
        if (el.namespaceURI != "http://www.w3.org/1999/xhtml") { bad.push("<" + tag + "> of another namespace"); continue; }
        if (tag == "html" || tag == "head" || tag == "body") continue;
        if (el.closest("head")) {
          if (ours && tag == "meta" && (el.httpEquiv == "Content-Security-Policy" || el.name == "referrer")) continue;
          if (!ours && tag == "style") { sheet(el.textContent, bad); continue; }
          bad.push("<" + tag + "> in the head");
          continue;
        }
        if (tag == "style" && !ours) { sheet(el.textContent, bad); continue; }
        if (!KEEP.has(tag) && tag != "pre" && tag != "span") bad.push("<" + tag + ">");
        for (const a of el.attributes) {
          if (!ATTRS.has(a.name)) bad.push(tag + " " + a.name + "=");
          if (/^on/i.test(a.name)) bad.push(tag + " " + a.name);
        }
        if (el.hasAttribute("href") && !LINK.test(el.getAttribute("href"))) bad.push("a link to " + el.getAttribute("href"));
        for (const k of ["src", "background"]) if (el.hasAttribute(k) && !picture(el.getAttribute(k))) bad.push(tag + " " + k + "=" + el.getAttribute(k));
        if (tag == "a" && el.hasAttribute("href") && !el.getAttribute("href").startsWith("#") && (el.target != "_blank" || !/noopener/.test(el.rel))) bad.push("a link that is not opened apart");
        decls(el.style, tag + " style", bad);
      }
      if (ours) for (const s of doc.adoptedStyleSheets) sheet([...s.cssRules].map((r) => r.cssText).join("\n"), bad);
      return bad;
    };
  };
})();
// A document's tree as the html5lib tests write theirs, to hold the battery's to.
// (Read through the prototypes: a form's \`<input name=attributes>\` would stand in for its own.)
self.__dump = (doc) => {
  const get = (proto, name) => Object.getOwnPropertyDescriptor(proto, name).get;
  const kids = get(Node.prototype, "childNodes"), type = get(Node.prototype, "nodeType");
  const local = get(Element.prototype, "localName"), space = get(Element.prototype, "namespaceURI"), attributes = get(Element.prototype, "attributes");
  let out = "";
  const walk = (n, depth) => {
    for (const k of kids.call(type.call(n) == 1 && local.call(n) == "template" ? n.content : n)) {
      const pad = "| " + "  ".repeat(depth);
      if (type.call(k) == 1) {
        const ns = space.call(k) == "http://www.w3.org/2000/svg" ? "svg " : space.call(k) == "http://www.w3.org/1998/Math/MathML" ? "math " : "";
        out += pad + "<" + ns + local.call(k).toLowerCase() + ">\n";
        const attrs = [...attributes.call(k)].map((a) => [a.name.toLowerCase(), a.value]).sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
        for (const [n2, v] of attrs) out += pad + "  " + n2 + '="' + v + '"\n';
        walk(k, depth + 1);
      } else if (type.call(k) == 3) out += pad + '"' + k.data + '"\n';
      else if (type.call(k) == 8) out += pad + "<!-- " + k.data + " -->\n";
    }
  };
  walk(doc, 0);
  return out;
};
`;

export default async (page) => {
  const lines = [];
  const say = (s) => {
    lines.push(s);
    log.push(s);
  };
  // Every request, script and dialog from here on is counted.
  await page.send("Network.enable");
  await page.send("Debugger.enable");
  await page.send("Page.setInterceptFileChooserDialog", { enabled: false });
  for (let i = 0; i < 50; i++) {
    await page.sleep(100);
    if (await page.eval(`document.querySelector("#frame iframe")?.contentDocument?.body != null`)) break;
  }
  await page.eval(CHECK);
  // The cleaned text is read again in a tab with no policy (a document the page's parser makes
  // is held to the page's policy, and its \`style=\` would not be read at all).
  const bare = await page.tab("about:blank");
  await bare.eval(CHECK);
  await page.sleep(300);
  // The battery itself, for its tree (the page fetched its file for the frame).
  await page.eval(`(async()=>{const at=performance.getEntriesByType("resource").map(e=>e.name).find(n=>/\\/assets\\/html\\.[0-9a-f]+\\.wasm$/.test(n));self.__wasm=(await WebAssembly.instantiate(await (await fetch(at)).arrayBuffer())).instance.exports;self.__tree=(t)=>{const w=self.__wasm;w.reset();const b=new TextEncoder().encode(t);const p=w.alloc(b.length);new Uint8Array(w.memory.buffer,p,b.length).set(b);w.tree(p,b.length);return new TextDecoder().decode(new Uint8Array(w.memory.buffer,w.out_ptr(),w.out_len()))}})()`);
  const since = page.events.length;
  const watched = () => page.events.slice(since);
  // The page's own context: a script compiled in any other (the frame's) is a letter's.
  const main = (await page.send("Page.getFrameTree")).result.frameTree.frame.id;
  const mine = page.events.filter((e) => e.method == "Runtime.executionContextCreated" && e.params.context.auxData?.frameId == main && e.params.context.auxData?.isDefault).map((e) => e.params.context.id);

  // Puts a letter in the text area, and waits for the frame to have shown it.
  let shown = 0;
  const show = async (text) => {
    const before = await page.eval(`document.querySelector("#seen").textContent`);
    await page.eval(`(()=>{const t=document.querySelector("#src");const set=Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,"value").set;set.call(t,${JSON.stringify(text)});t.dispatchEvent(new Event("input",{bubbles:true}))})()`);
    for (let i = 0; i < 200; i++) {
      if ((await page.eval(`document.querySelector("#seen").textContent`)) != before) break;
      await page.sleep(10);
    }
    shown++;
    // (Same text twice is shown once: the second is not waited for.)
    await page.sleep(15);
  };
  const setImages = (mode) =>
    page.eval(`(()=>{const t=document.querySelector("#images");const set=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set;set.call(t,${JSON.stringify(mode)});t.dispatchEvent(new Event("input",{bubbles:true}))})()`);
  // What the browser makes of the cleaned text, and of the frame, against the allow-list.
  const held = async (mode) => {
    const html = await page.eval(`document.querySelector("#html").textContent`);
    const again = await bare.eval(`__allow(${JSON.stringify(mode)},"http://127.0.0.1:8151/proxy?u=")(new DOMParser().parseFromString(${JSON.stringify(html)},"text/html"),false)`);
    const frame = await page.eval(`__allow(${JSON.stringify(mode)},"http://127.0.0.1:8151/proxy?u=")(document.querySelector("#frame iframe").contentDocument,true)`);
    return { again, frame };
  };

  const sameTree = async (text) =>
    (await page.eval(`__tree(${JSON.stringify(text)})`)) == (await bare.eval(`__dump(new DOMParser().parseFromString(${JSON.stringify(text)},"text/html"))`));

  const sets = [
    ["DOMPurify's fixtures", dompurify()],
    ["OWASP's filter evasion cheat sheet", owasp()],
    ["tests/html/cases.txt", own()],
  ];
  let fails = 0;
  for (const [name, cases] of sets) {
    let bad = 0;
    let same = 0;
    let scripted = 0;
    for (const [i, text] of cases.entries()) {
      await show(text);
      const { again, frame } = await held("block");
      if (again.length || frame.length) {
        bad++;
        log.push(`${name} #${i}: ${JSON.stringify(text).slice(0, 120)}`);
        for (const b of again) log.push("  read again: " + b);
        for (const b of frame) log.push("  in the frame: " + b);
      }
      // (A text with `noscript` is read by a browser's parser with scripts off, and by the battery with them on.)
      if (/noscript/i.test(text)) scripted++;
      else if (await sameTree(text)) same++;
      else log.push(`${name} #${i}: the battery's tree is not the browser's: ${JSON.stringify(text).slice(0, 100)}`);
    }
    fails += bad;
    say(`${name}: ${cases.length} cases, ${bad} with something the allow-list does not have`);
    log.push(`${name}: the battery's tree is the browser's in ${same} of ${cases.length - scripted} (${scripted} with noscript not compared)`);
    if (same < 0.9 * (cases.length - scripted)) say(`${name}: the battery's tree is the browser's in fewer than 9 in 10`);
  }
  // Anything that ran, asked, or was refused while they were shown.
  const later = watched();
  // (The test itself adds a listener for the policy's refusals to every document, the frames'
  // too: that one is the test's, and is told apart by its text.)
  const scripts = [];
  let listeners = 0;
  for (const e of later.filter((e) => e.method == "Debugger.scriptParsed" && !mine.includes(e.params.executionContextId))) {
    const text = (await page.send("Debugger.getScriptSource", { scriptId: e.params.scriptId })).result?.scriptSource ?? "";
    if (text.startsWith("self.__moteRefused=[];")) listeners++;
    else {
      scripts.push(e);
      log.push(`a script compiled in context ${e.params.executionContextId}: ${text.slice(0, 120)}`);
    }
  }
  log.push(`the test's own listener, compiled in ${listeners} frames`);
  const dialogs = later.filter((e) => e.method == "Page.javascriptDialogOpening");
  // (A picture of the letter's own, \`data:\` or \`blob:\`, is no request to anywhere.)
  const requests = later.filter((e) => e.method == "Network.requestWillBeSent" && !/^(data|blob):/.test(e.params.request.url));
  for (const r of requests) log.push(`a request: ${r.params.request.url}`);
  const refused = await page.eval(`(self.__moteRefused||[]).length`);
  const frames = later.filter((e) => e.method == "Runtime.executionContextCreated" && e.params.context.auxData?.frameId != main).length;
  log.push(`contexts made for frames while they were shown: ${frames}`);
  say(`while ${shown} letters were shown: ${scripts.length} scripts compiled outside the page's own, ${dialogs.length} dialogs, ${requests.length} requests, ${refused} refused by the policy`);

  // Remote pictures through the proxy: the letters' and the cases' pictures, and nothing else.
  await setImages("proxy");
  const proxyStart = page.events.length;
  for (const f of readdirSync(letters).sort()) {
    await show(readFileSync(join(letters, f), "utf8"));
    const { again, frame } = await held("proxy");
    if (again.length || frame.length) say(`${f} with images "proxy": ${[...again, ...frame].slice(0, 3).join("; ")}`);
  }
  await page.sleep(500);
  const proxied = page.events.slice(proxyStart).filter((e) => e.method == "Network.requestWillBeSent").map((e) => e.params.request.url);
  const elsewhere = proxied.filter((u) => !u.startsWith("http://127.0.0.1:8151/proxy?u=") && !u.startsWith("data:"));
  say(`images "proxy": ${proxied.length > 0 ? "pictures asked for" : "no picture asked for"}, ${elsewhere.length} requests elsewhere`);
  for (const u of elsewhere) log.push("  elsewhere: " + u);
  log.push(`images "proxy": ${proxied.length} requests: ${proxied.slice(0, 5).join(" ")}`);
  await setImages("block");

  // html.text, and html.clean called on its own.
  for (const text of [
    "<p>One &amp; two</p><p>Three<br>four</p><ul><li>a</li><li>b<ol start=3><li>c</li><li>d</li></ol></li></ul>",
    "<div>Hi <a href='https://example.com/x'>there</a>, <a href='https://example.com/'>example.com</a> <a href='mailto:ada@example.com'>ada@example.com</a></div><blockquote>quoted<br>twice<blockquote>deeper</blockquote></blockquote><p>after</p>",
    "<table><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></table><pre>  kept\n    as is</pre><span style='display:none'>hidden</span>x&#8203;y &nbsp; z<script>no</script><img alt='a picture'>",
  ]) {
    await show(text);
    const before = await page.eval(`document.querySelector("#plain").textContent`);
    await page.eval(`document.querySelector("#astext").click()`);
    for (let i = 0; i < 100; i++) {
      if ((await page.eval(`document.querySelector("#plain").textContent`)) != before) break;
      await page.sleep(20);
    }
    say("html.text: " + JSON.stringify(await page.eval(`document.querySelector("#plain").textContent`)));
    say("html.clean: " + JSON.stringify(await page.eval(`document.querySelector("#direct").textContent`)));
  }

  // In a worker, as an import would.
  await page.eval(`document.querySelector("#many").click()`);
  for (let i = 0; i < 100; i++) {
    if (await page.eval(`document.querySelector("#bulk").textContent != ""`)) break;
    await page.sleep(20);
  }
  say("an off fn: " + (await page.eval(`document.querySelector("#bulk").textContent`)));

  // The letters: their report, the frame's height, a link pressed, and the picture as written and as cleaned.
  const shots = [];
  for (const f of readdirSync(letters).sort()) {
    const text = readFileSync(join(letters, f), "utf8");
    await show(text);
    await page.sleep(200);
    const r = await page.eval(`({removed:document.querySelector("#removed").textContent.split("\\n").filter(Boolean),images:document.querySelector("#found").textContent.split("\\n").filter(Boolean).length,trackers:+document.querySelector("#trackers").textContent,links:document.querySelector("#links").textContent.split("\\n").filter(Boolean).length})`);
    const size = await page.eval(`(()=>{const f=document.querySelector("#frame iframe");const d=f.contentDocument;return [f.clientHeight,(d.scrollingElement||d.documentElement).scrollHeight,d.compatMode]})()`);
    say(`${f}: ${r.images} remote pictures (${r.trackers} to learn it was opened), ${r.links} links, removed ${JSON.stringify(r.removed)}; the frame ${size[0] == size[1] ? "is as tall as the letter" : `is ${size[0]} high and the letter ${size[1]}`}, ${size[2]}`);
    shots.push([f, text]);
  }

  // A press on a link in the frame is the page's: the address is handed over, and nothing opens.
  await show(readFileSync(join(letters, "product.html"), "utf8"));
  await page.sleep(200);
  const targetsBefore = (await page.send("Target.getTargets")).result.targetInfos.length;
  const at = await page.eval(`(()=>{const f=document.querySelector("#frame iframe");const a=f.contentDocument.querySelector("td.btn a, a[href*='desks']");a.scrollIntoView({block:"center"});const r=a.getBoundingClientRect();const fr=f.getBoundingClientRect();return [fr.x+r.x+r.width/2,fr.y+r.y+r.height/2]})()`);
  for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: at[0], y: at[1], button: "left", clickCount: 1 });
  await page.sleep(300);
  const targetsAfter = (await page.send("Target.getTargets")).result.targetInfos.length;
  say(`a link pressed: ${JSON.stringify(await page.eval(`document.querySelector("#opened").textContent`))}, ${targetsAfter - targetsBefore} windows opened, the frame still at ${await page.eval(`document.querySelector("#frame iframe").contentWindow.location.href == location.href ? "the page's address" : document.querySelector("#frame iframe").contentWindow.location.href`)}`);

  // Narrower: the product letter's columns stack (its own @media) and the frame grows to fit.
  const wide = await page.eval(`document.querySelector("#frame iframe").clientHeight`);
  await page.send("Emulation.setDeviceMetricsOverride", { width: 420, height: 700, deviceScaleFactor: 1, mobile: false });
  await page.sleep(400);
  const narrow = await page.eval(`(()=>{const f=document.querySelector("#frame iframe");const d=f.contentDocument;return [f.clientHeight,(d.scrollingElement||d.documentElement).scrollHeight]})()`);
  say(`narrower: the frame ${narrow[0] > wide ? "grew" : "did not grow"}, and ${narrow[0] == narrow[1] ? "is as tall as the letter" : `is ${narrow[0]} high and the letter ${narrow[1]}`}`);
  await page.send("Emulation.setDeviceMetricsOverride", { width: 900, height: 600, deviceScaleFactor: 1, mobile: false });

  // Each letter drawn as written (in a page of its own: no policy but one that lets no picture
  // in) and as cleaned in the frame, both 640 wide, and the two pictures compared.
  const other = bare;
  // (Short, so that a short letter's page is as tall as the letter and not the window.)
  await other.send("Emulation.setDeviceMetricsOverride", { width: 640, height: 100, deviceScaleFactor: 1, mobile: false });
  await page.send("Emulation.setDeviceMetricsOverride", { width: 640, height: 600, deviceScaleFactor: 1, mobile: false });
  await page.eval(`(()=>{const c=document.querySelector("#frame");c.parentElement.style.padding="0";document.body.style.margin="0"})()`);
  for (const [f, text] of shots) {
    const head = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:"><style>:root{color-scheme:light;background:#fff;color:#000}body{margin:0;overflow-wrap:break-word}</style>`;
    // (Put before whatever the letter begins with, after its doctype, so its layout is its own.)
    const m = text.match(/^\s*<!doctype[^>]*>/i);
    const written = m ? m[0] + head + text.slice(m[0].length) : head + text;
    await other.eval(`document.open();document.write(${JSON.stringify(written)});document.close()`);
    await other.sleep(300);
    const h1 = await other.eval(`(document.scrollingElement||document.documentElement).scrollHeight`);
    const a = (await other.send("Page.captureScreenshot", { format: "png", captureBeyondViewport: true, clip: { x: 0, y: 0, width: 640, height: h1, scale: 1 } })).result.data;
    await show(text);
    await page.sleep(300);
    const rect = await page.eval(`(()=>{const r=document.querySelector("#frame iframe").getBoundingClientRect();return [r.x+scrollX,r.y+scrollY,r.width,r.height]})()`);
    const b = (await page.send("Page.captureScreenshot", { format: "png", captureBeyondViewport: true, clip: { x: rect[0], y: rect[1], width: 640, height: rect[3], scale: 1 } })).result.data;
    const diff = await page.eval(`(async()=>{const load=s=>new Promise(ok=>{const i=new Image();i.onload=()=>ok(i);i.src="data:image/png;base64,"+s});const [x,y]=await Promise.all([load(${JSON.stringify(a)}),load(${JSON.stringify(b)})]);const w=Math.min(x.width,y.width),h=Math.min(x.height,y.height);const px=i=>{const c=new OffscreenCanvas(w,h);const g=c.getContext("2d");g.drawImage(i,0,0);return g.getImageData(0,0,w,h).data};const p=px(x),q=px(y);let n=0;for(let k=0;k<p.length;k+=4)if(Math.abs(p[k]-q[k])+Math.abs(p[k+1]-q[k+1])+Math.abs(p[k+2]-q[k+2])>24)n++;return [x.width,x.height,y.width,y.height,n/(w*h)]})()`);
    log.push(`${f}: as written ${diff[0]}×${diff[1]}, as cleaned ${diff[2]}×${diff[3]}, ${(diff[4] * 100).toFixed(3)}% of pixels differ`);
    writeFileSync(join(process.env.SHOTS || "/tmp", f.replace(".html", "-written.png")), Buffer.from(a, "base64"));
    writeFileSync(join(process.env.SHOTS || "/tmp", f.replace(".html", "-cleaned.png")), Buffer.from(b, "base64"));
    say(`${f} as written and as cleaned: ${diff[1] == diff[3] ? "the same height" : `${diff[1]} and ${diff[3]} high`}, ${diff[4] < 0.005 ? "under 0.5% of pixels differ" : `${(diff[4] * 100).toFixed(1)}% of pixels differ`}`);
  }
  // (What the letters as written had refused, their pictures, is the comparison's, not the frame's.)
  other.events.splice(0);
  await other.eval(`self.__moteRefused=[]`);
  if (process.env.LOG) writeFileSync(process.env.LOG, log.join("\n") + "\n");
  return lines;
};
