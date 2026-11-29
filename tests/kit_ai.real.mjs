// The kit's AI components (kit/ai.mote), driven in examples/kit/ai.mote the
// way a person would: one line per check, "ok …" or "WRONG …".
//
//   mote dev examples/kit/ai.mote --port 5017 &
//   node tests/real.mjs http://localhost:5017/ tests/kit_ai.real.mjs
export default async (page) => {
  const out = [];
  const ok = (cond, what, more = "") => out.push((cond ? "ok " : "WRONG ") + what + (cond || more === "" ? "" : ` (${more})`));
  const ev = (js) => page.eval(js);
  const J = JSON.stringify;
  const wait = async (js, tries = 80) => {
    for (let i = 0; i < tries && !(await ev(js)); i++) await page.sleep(50);
    return ev(js);
  };
  const tap = async (sel) => {
    await ev(`document.querySelector(${J(sel)}).scrollIntoView({block:"center"})`);
    await page.sleep(60);
    await page.click(sel);
    await page.sleep(80);
  };
  const codes = { " ": 32, ArrowRight: 39, ArrowLeft: 37, ArrowUp: 38, ArrowDown: 40, Enter: 13, Escape: 27, m: 77, k: 75, Home: 36, End: 35 };
  const key = async (name) => {
    const p = { key: name, code: name == " " ? "Space" : name, windowsVirtualKeyCode: codes[name] };
    await page.send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...p });
    await page.send("Input.dispatchKeyEvent", { type: "keyUp", ...p });
    await page.sleep(60);
  };
  const text = (sel) => ev(`document.querySelector(${J(sel)})?.textContent ?? "(nothing)"`);
  const attr = (sel, a) => ev(`document.querySelector(${J(sel)})?.getAttribute(${J(a)})`);

  await page.size(1200, 900);
  await wait(`!!document.querySelector('#image-bytes') && !!document.querySelector('#audio [data-audio=ready]')`, 200);
  // What is copied and what is saved are caught here rather than left to the machine.
  await ev(`(()=>{
    self.__clip=[];Object.defineProperty(navigator,"clipboard",{value:{writeText:t=>{__clip.push(t);return Promise.resolve()}},configurable:true});
    self.__saved=[];const u=URL.createObjectURL;URL.createObjectURL=b=>{b.text&&b.text().then(t=>__saved.push(t));return u.call(URL,b)};
    self.__msgs=[];addEventListener("message",e=>__msgs.push(String(e.data)));
  })()`);

  // ------------------------------------------------------------ Conversation
  const feed = `document.querySelector('#feed')`;
  const atEnd = () => ev(`(()=>{const n=${feed};return n.scrollHeight-n.scrollTop-n.clientHeight<4})()`);
  ok((await attr("#conversation > div", "role")) == "log", "Conversation is a log");
  await tap("#say5");
  await tap("#say5");
  await page.sleep(300);
  ok((await atEnd()) && (await text("#stuck")) == "at the end", "Conversation: ten messages arrive and it stays at its end");
  ok(!(await ev(`!!document.querySelector('[aria-label="Scroll to bottom"]')`)), "ConversationScrollButton is not there at the end");
  await ev(`${feed}.scrollTop=0`);
  await wait(`document.querySelector('#stuck').textContent=="scrolled away"`);
  ok((await text("#stuck")) == "scrolled away", "scrolled to the top: `stuck` is written back as false");
  ok(await wait(`!!document.querySelector('[aria-label="Scroll to bottom"]')`), "ConversationScrollButton appears");
  await tap("#say");
  await page.sleep(200);
  ok((await ev(`${feed}.scrollTop`)) < 4, "a message arriving while away does not move the reader");
  await tap('[aria-label="Scroll to bottom"]');
  await wait(`(()=>{const n=${feed};return n.scrollHeight-n.scrollTop-n.clientHeight<4})()`, 60);
  ok((await atEnd()) && !(await ev(`!!document.querySelector('[aria-label="Scroll to bottom"]')`)), "a press on it goes back to the end, and it leaves");
  await tap("#download");
  await wait(`__saved.length>0`);
  const md = (await ev(`__saved[0]`)) || "";
  const blocks = md.split("\n\n");
  ok(blocks.length == 15 && blocks[0] == "**User:** Can you explain how the feed keeps to its end?" && blocks[1].startsWith("**Assistant:** It watches") && blocks[14].startsWith("**User:** Question 6"), "ConversationDownload saves every message as markdown, `**Role:** text`", `${blocks.length} blocks, first: ${blocks[0]}`);
  ok((await text("#empty")).includes("No messages yet") && (await text("#empty")).includes("Ask something to begin.") && (await ev(`!!document.querySelector('#empty svg')`)), "ConversationEmptyState shows its icon, title and description");

  // ---------------------------------------------------------------- Question
  const q = (id, s) => `#${id} ${s}`;
  ok((await attr(q("q-single", "[data-value]"), "role")) == "radio", "Question single: options are radios");
  ok((await ev(`document.querySelector('#q-single [role=radiogroup]').getAttribute('aria-label')`)) == "Database", "QuestionOptions is a radiogroup with the page's label");
  ok(await ev(`document.querySelector('#q-single [type=submit]').disabled`), "QuestionSubmit is disabled with no answer");
  await tap(q("q-single", '[data-value="postgres"]'));
  await tap(q("q-single", '[data-value="sqlite"]'));
  ok((await ev(`[...document.querySelectorAll('#q-single [aria-checked=true]')].map(b=>b.dataset.value).join()`)) == "sqlite", "single: a second pick takes the first one's place");
  ok(!(await ev(`document.querySelector('#q-single [type=submit]').disabled`)), "QuestionSubmit is enabled once there is an answer");
  await tap(q("q-single", "[type=submit]"));
  ok((await text("#answered")) == "Answered: sqlite", "the submit handler is given the answer", await text("#answered"));
  ok((await attr(q("q-multi", "[data-value]"), "role")) == "checkbox" && (await ev(`!!document.querySelector('#q-multi [role=group]')`)), "Question multiple: options are checkboxes in a group");
  await tap(q("q-multi", '[data-value="web"]'));
  await tap(q("q-multi", '[data-value="ios"]'));
  await tap(q("q-multi", '[data-value="android"]'));
  await tap(q("q-multi", '[data-value="web"]'));
  ok((await ev(`[...document.querySelectorAll('#q-multi [aria-checked=true]')].map(b=>b.dataset.value).join()`)) == "ios,android", "multiple: picks add up, and a second press takes one away");
  await tap(q("q-multi", '[data-value="ios"]'));
  await tap(q("q-multi", '[data-value="android"]'));
  ok(await ev(`document.querySelector('#q-multi [type=submit]').disabled`), "with every pick undone the submit is disabled again");
  await tap(q("q-multi", "textarea"));
  await page.type("   ");
  ok(await ev(`document.querySelector('#q-multi [type=submit]').disabled`), "QuestionInput: blank text is not an answer");
  await page.type("a watch app  ");
  ok(!(await ev(`document.querySelector('#q-multi [type=submit]').disabled`)), "QuestionInput: words are");
  await tap(q("q-multi", '[data-value="web"]'));
  await tap(q("q-multi", "[type=submit]"));
  ok((await text("#answered")) == 'Answered: web + "a watch app"', "submit gets the picks and the text, trimmed", await text("#answered"));
  ok(await ev(`document.querySelector('#q-disabled').inert`), "Question disabled: the whole form is inert");

  // ----------------------------------------------------------------- Shimmer
  const sh = await ev(`(()=>{const n=document.querySelector('#shimmer'),w=n.children[1],c=getComputedStyle(w);return {copies:n.textContent.split("Thinking about your question…").length-1,hidden:w.getAttribute("aria-hidden"),name:c.animationName,dur:c.animationDuration,iter:c.animationIterationCount,inner:getComputedStyle(w.firstElementChild).animationName,d2:getComputedStyle(n.nextElementSibling.children[1]).animationDuration}})()`);
  ok(sh.copies == 2 && sh.hidden == "true", "Shimmer: the bright copy of the text is hidden from screen readers");
  ok(sh.name == "rise" && sh.inner == "rise" && sh.iter == "infinite" && sh.dur == "2s" && sh.d2 == "4s", "Shimmer: a CSS animation, 2s as it comes, 4s when `duration=4`", J(sh));
  const sweep = await ev(`(async()=>{const w=document.querySelector('#shimmer').children[1],i=w.firstElementChild,a=[];for(let k=0;k<6;k++){a.push([Math.round(w.getBoundingClientRect().left),Math.round(i.getBoundingClientRect().left)]);await new Promise(r=>setTimeout(r,120))}return a})()`);
  ok(new Set(sweep.map((x) => x[0])).size > 3 && new Set(sweep.map((x) => x[1])).size <= 2, "Shimmer: the light moves across while the text under it stays where it is", J(sweep));

  // ---------------------------------------------------------------- Artifact
  ok((await attr("#act-run", "aria-label")) == "Run" && (await attr("#act-copy", "aria-label")) == "Copy the code", "ArtifactAction is named by its tooltip, or its label when it has one");
  await tap("#act-run");
  ok((await text("#did")) == "Last action: ran", "ArtifactAction: a press acts");
  const hov = await ev(`(()=>{const r=document.querySelector('#act-copy').getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()`);
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: hov[0], y: hov[1] });
  await page.sleep(200);
  ok((await ev(`document.querySelector('#act-copy').nextElementSibling?.matches('[role=tooltip]:popover-open')&&document.querySelector('#act-copy').nextElementSibling.textContent`)) == "Copy", "ArtifactAction: its tooltip shows on hover");
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 5, y: 5 });
  ok(await ev(`document.querySelector('#act-off').disabled`), "ArtifactAction disabled");
  await tap('#artifact [aria-label="Close"]');
  ok(!(await ev(`!!document.querySelector('#artifact')`)), "ArtifactClose: its press is the page's to act on (here it takes the artifact away)");

  // ------------------------------------------------------------------ Commit
  ok(await ev(`document.querySelector('#commit').open`), "Commit open: its files are showing");
  ok((await text("#commit time")) == "3 hours ago", "CommitTimestamp: three hours back reads \"3 hours ago\"", await text("#commit time"));
  const times = await ev(`[...document.querySelectorAll('#times time')].map(t=>t.textContent).join(" | ")`);
  ok(times == "just now | 5 minutes ago | yesterday | 6 days ago | last year", "CommitTimestamp: seconds, minutes, a day, days and a year back", times);
  const st = await ev(`[...document.querySelectorAll('#commit [data-status]')].map(s=>s.dataset.status+":"+s.textContent+":"+getComputedStyle(s).color).join(" ")`);
  ok(/^modified:M:\S.* added:A:.* deleted:D:.* renamed:R:/.test(st) && new Set(st.split(" ").filter((x) => x.includes(":")).map((x) => x.split(":").slice(2).join(":"))).size >= 4, "CommitFileStatus: added, modified, deleted and renamed, each its letter and colour", st);
  const ch = await ev(`[...document.querySelectorAll('#commit [role=listitem]')].map(r=>r.lastElementChild.textContent).join(" ")`);
  ok(ch == "+42-9 +812 -131 +3-3", "CommitFileAdditions and Deletions: counts, and none where there is nothing", ch);
  await tap('#commit [aria-label="Copy commit hash"]');
  ok((await ev(`__clip.at(-1)`)) == "9f3c2ab41d7e55a0c1b2d3e4f5a6b7c8d9e0f1a2" && (await ev(`document.querySelector('#commit').open`)), "CommitCopyButton copies the whole hash, and the press does not close the commit");
  ok(await ev(`!!document.querySelector('#commit [aria-label="Copy commit hash"] svg')`), "  and shows a tick");
  await tap("#commit summary");
  ok(!(await ev(`document.querySelector('#commit').open`)), "CommitHeader: a press closes the commit");
  await ev(`document.querySelector('#commit summary').focus()`);
  await page.key("Enter");
  ok(await ev(`document.querySelector('#commit').open`), "  and Enter on it opens it again");

  // --------------------------------------------------- Environment Variables
  const row = `document.querySelector('#env [data-env]')`;
  const masked = await ev(`${row}.querySelector('[data-masked]').textContent`);
  ok(/^•{20}$/.test(masked) && (await ev(`${row}.querySelector('[data-masked]').dataset.masked`)) == "true", "EnvironmentVariableValue is dots until shown, and no more than twenty", masked);
  ok(/^•{4}$/.test(await ev(`document.querySelectorAll('#env [data-masked]')[3].textContent`)), "  a short value still has four");
  ok(!(await ev(`document.querySelector('#env').textContent.includes("s3cret")`)), "  the secret is not in the page while hidden");
  for (const [label, want] of [["Copy value", "postgres://mote:s3cret@db.internal:5432/app"], ["Copy name", "DATABASE_URL"], ["Copy as export", 'export DATABASE_URL="postgres://mote:s3cret@db.internal:5432/app"']]) {
    await tap(`#env [data-env] [aria-label="${label}"]`);
    ok((await ev(`__clip.at(-1)`)) == want, `EnvironmentVariableCopyButton ${label.replace("Copy ", "").replace("as ", "")}: ${want.slice(0, 28)}…`, await ev(`__clip.at(-1)`));
  }
  ok((await attr("#env [role=switch]", "aria-checked")) == "false", "EnvironmentVariablesToggle is a switch, off");
  await tap("#env [role=switch]");
  ok((await attr("#env [role=switch]", "aria-checked")) == "true" && (await ev(`${row}.querySelector('[data-masked]').textContent`)) == "postgres://mote:s3cret@db.internal:5432/app", "  pressed: `showValues` is written back and the values show");
  ok((await ev(`document.querySelectorAll('#env [data-env]')[0].textContent.includes("Required")&&!document.querySelectorAll('#env [data-env]')[3].textContent.includes("Required")`)), "EnvironmentVariableRequired marks the ones that are");
  ok((await text("#env-short")) == "NODE_ENVproduction" && /^SESSION_SECRET•+$/.test(await text("#env-short2")), "EnvironmentVariable given name and value draws both itself");

  // ------------------------------------------------------------ HTML preview
  const doc = (sel) => ev(`(()=>{const s=document.querySelector(${J(sel)}).src;return new TextDecoder().decode(Uint8Array.from(atob(s.split("base64,")[1]),c=>c.charCodeAt(0)))})()`);
  const balanced = (h) => {
    const voids = ["br", "img", "meta", "hr", "input", "base"];
    const stack = [];
    for (const m of h.matchAll(/<(\/?)([a-z0-9]+)[^>]*>/gi)) {
      const n = m[2].toLowerCase();
      if (voids.includes(n)) continue;
      if (!m[1]) stack.push(n);
      else if (stack.pop() != n) return false;
    }
    return stack.length == 0;
  };
  await tap("#half");
  await page.sleep(150);
  let d = await doc("#html");
  let body = d.split("<body>")[1].split("</body>")[0];
  ok((await attr("#html", "data-streaming")) == "true" && balanced(body) && body.endsWith("</div></div></article>") && body.includes("<b style=\"font-size:28px\">4°</b>"), "HtmlPreview streaming, cut off at 300 characters: every tag still open is closed", body.slice(-60));
  await tap("#stream");
  await wait(`document.querySelector('#html').dataset.streaming=="false"`, 200);
  d = await doc("#html");
  body = d.split("<body>")[1].split("</body>")[0];
  ok(balanced(body) && body.includes("Sunset <b>15:42</b>") && body.endsWith("</article>"), "HtmlPreview, streamed to the end: the whole markup as written");
  ok(d.includes(`http-equiv="Content-Security-Policy"`) && d.includes("default-src 'none'") && !/script-src/.test(d), "HtmlPreview: the frame carries a policy that allows no script");
  const edge = (await doc("#html-edge")).split("<body>")[1].split("</body>")[0];
  ok(edge == `<ul><li>One</li><li>Two <b>bold</b> and 1 &lt; 2 <a href='#x>y'>a link</a><br><img alt="a>b" src="data:image/gif;base64,R0lGODlhAQABAAAAACw="><p>cut </p></li></ul>`, "  cut inside a tag: the half-written tag is left out, a > inside quotes and a stray < are text, <br> and <img> need no closing", edge);
  const done = (await doc("#html-edge-done")).split("<body>")[1].split("</body>")[0];
  ok(done == edge.replace("</p></li></ul>", ""), "  not streaming: nothing is added to what was written");
  const hd = await doc("#jsx iframe");
  ok(!/<script/i.test(hd) && hd.includes("<h3>Report</h3>") && hd.includes("Signed, the model."), "JSXPreview: a <script> is taken out and what is around it kept");
  await ev(`(()=>{__msgs.length=0;const f=document.querySelector('#jsx iframe');f.src=f.src+"";})()`);
  await ev(`(()=>{const f=document.createElement("iframe");f.id="control";f.srcdoc="<script>parent.postMessage('control-ran','*')<\\/script>";document.body.append(f)})()`);
  await wait(`__msgs.includes("control-ran")`, 60);
  await page.sleep(400);
  const msgs = await ev(`__msgs.join()`);
  ok(msgs == "control-ran", "  nothing in the frame runs: neither the script nor the onload handler (a frame without the policy did)", msgs);
  await ev(`document.querySelector('#control').remove()`);
  ok((await ev(`document.querySelector('#jsx [role=alert]')?.textContent`)) == "Scripts in this markup were not run.", "JSXPreviewError says scripts were refused");
  ok((await ev(`document.querySelector('#html').src.startsWith("data:text/html")`)), "  the frame is a data: page, so it has an origin of its own");

  // ------------------------------------------------------------ Package info
  const pk = await ev(`(()=>{const n=document.querySelector('#pkg');return {name:n.dataset.package,change:n.querySelector('[data-change]').dataset.change,text:n.querySelector('[data-change]').textContent,deps:n.querySelectorAll('[role=listitem]').length}})()`);
  ok(pk.name == "react" && pk.change == "major" && pk.text == "major" && pk.deps == 2, "PackageInfo: name, change type and dependencies", J(pk));
  const cols = await ev(`[...document.querySelectorAll('[data-change]')].map(n=>n.dataset.change+"="+getComputedStyle(n).color)`);
  ok(cols.length == 5 && new Set(cols.map((c) => c.split("=")[1])).size >= 4, "PackageInfoChangeType: major, minor, patch, added, removed", cols.join(" "));
  ok((await ev(`getComputedStyle(document.querySelector('#pkg [data-change]').closest('[data-package]').children[1].firstElementChild).textDecorationLine`)) == "line-through", "PackageInfoVersion: the old version is struck through beside the new");

  // ----------------------------------------------------------------- Sandbox
  ok((await ev(`[...document.querySelectorAll('#sandbox [role=tab]')].map(t=>t.textContent+":"+t.getAttribute("aria-selected")).join()`)) == "Code:true,Output:false", "SandboxTabsTrigger: Code is chosen to begin with");
  ok((await ev(`document.querySelector('#sandbox [role=tabpanel]').dataset.value`)) == "code" && (await ev(`document.querySelector('#sandbox [role=tabpanel]').textContent.includes("math.pi")`)), "SandboxTabContent shows the code");
  await tap('#sandbox [role=tab][data-value="output"]');
  ok((await ev(`document.querySelectorAll('#sandbox [role=tabpanel]').length`)) == 1 && (await text("#sandbox-out")).startsWith("r=1: 3.14") && (await attr('#sandbox [role=tab][data-value="output"]', "aria-selected")) == "true", "a press on Output: `tab` is written back and the output takes the code's place");
  const badges = await ev(`[...document.querySelectorAll('#sandbox-states [data-state]')].map(b=>b.textContent).join(" | ")`);
  ok(badges == "Pending | Running | Awaiting Approval | Responded | Completed | Error | Denied", "SandboxHeader state: the seven tool states, each with its badge", badges);
  ok(await ev(`document.querySelector('#sandbox').open`), "Sandbox is open as it comes");
  await tap("#sandbox summary");
  ok(!(await ev(`document.querySelector('#sandbox').open`)), "  and a press on its header closes it");

  // ------------------------------------------------------------------ Schema
  const methods = await ev(`[...document.querySelectorAll('#methods [data-method]')].map(m=>m.dataset.method+"="+getComputedStyle(m).color)`);
  ok(methods.map((m) => m.split("=")[0]).join() == "GET,POST,PUT,PATCH,DELETE" && new Set(["GET", "POST", "PUT", "DELETE"].map((k) => methods.find((m) => m.startsWith(k + "=")).split("=")[1])).size == 4, "SchemaDisplayMethod: GET, POST, PUT/PATCH and DELETE each have a colour", methods.join(" "));
  ok((await ev(`[...document.querySelectorAll('#schema [data-param]')].map(p=>p.dataset.param+p.textContent).join()`)) == "projectId{projectId},ref{ref}" && (await ev(`document.querySelector('#schema [data-param]').parentElement.textContent`)) == "/v1/projects/{projectId}/deployments/{ref}", "SchemaDisplayPath picks out each {parameter}");
  ok((await ev(`[...document.querySelectorAll('#schema [data-parameter]')].map(p=>p.dataset.parameter+(p.querySelector('[data-required]')?"*":"")).join()`)) == "projectId*,dryRun,Authorization*", "SchemaDisplayParameters: each parameter, the required ones marked");
  const depth = await ev(`[...document.querySelectorAll('#schema [data-property]')].map(p=>p.dataset.property+"@"+p.dataset.depth+(p.querySelector(':scope > div:first-child [data-required]')?"*":"")).join(" ")`);
  ok(depth.startsWith("ref@0* target@0* environment@1* regions@1 regions[]@2 code@3* weight@3 env@0 env[]@1 id@0* status@0* urls@0 urls[]@1"), "SchemaDisplayProperty goes down through objects and arrays, three deep here, with required marks", depth);
  ok(await ev(`document.querySelector('#schema [data-property="code"]').closest('[data-property="regions[]"]').closest('[data-property="regions"]').closest('[data-property="target"]')!=null`), "  each nested inside the one it belongs to");
  await tap("#schema details summary");
  ok(!(await ev(`document.querySelector('#schema details').open`)), "a schema section closes on a press");
  ok(await ev(`document.querySelector('#methods').previousElementSibling.querySelector('pre')?.textContent.includes('"dpl_8fK2"')`), "SchemaDisplayExample shows an example body");

  // ----------------------------------------------------------------- Snippet
  ok((await ev(`(()=>{const n=document.querySelector('#snippet'),i=n.querySelector('input');return n.textContent.trim().startsWith("$")&&i.readOnly&&i.value})()`)) == "mote build app.mote --single", "Snippet: a `$` before the code, which cannot be edited");
  ok(!(await ev(`document.querySelector('#snippet-plain').textContent.includes("$")`)), "  and none where no prefix is given");
  await tap('#snippet [aria-label="Copy"]');
  ok((await ev(`__clip.at(-1)`)) == "mote build app.mote --single", "SnippetCopyButton copies the code without the prefix");
  await tap('#snippet-parts [aria-label="Copy"]');
  ok((await ev(`__clip.at(-1)`)) == "git clone https://example.com/mote.git", "Snippet from its parts: addon, text, input, copy button");

  // ------------------------------------------------------------- Web preview
  const web = () => text("#web-state");
  const frame = `document.querySelector('#web iframe')`;
  await wait(`document.querySelector('#web-state').textContent=="1 of 1"`);
  ok((await web()) == "1 of 1" && (await ev(`document.querySelector('#web [data-go=back]').disabled&&document.querySelector('#web [data-go=forward]').disabled`)), "WebPreview: one page, so back and forward are disabled");
  const first = await ev(`${frame}.src`);
  await ev(`(()=>{const i=document.querySelector('#web input');i.scrollIntoView({block:"center"});i.focus();i.select()})()`);
  await page.type("data:text/html,<h1>Two</h1>");
  ok((await ev(`${frame}.src`)) == first, "WebPreviewUrl: typing alone loads nothing");
  await key("Enter");
  await wait(`document.querySelector('#web-state').textContent=="2 of 2"`);
  ok((await web()) == "2 of 2" && (await ev(`${frame}.src`)) == "data:text/html,<h1>Two</h1>", "  Enter loads it and adds it to the history", await web());
  await tap("#web [data-go=back]");
  await wait(`document.querySelector('#web-state').textContent=="1 of 2"`);
  ok((await web()) == "1 of 2" && (await ev(`${frame}.src`)) == first && (await ev(`document.querySelector('#web input').value`)) == first, "back: the first page again, and the address bar says so");
  ok(await ev(`document.querySelector('#web [data-go=back]').disabled&&!document.querySelector('#web [data-go=forward]').disabled`), "  back is now disabled, forward is not");
  await tap("#web [data-go=forward]");
  await wait(`document.querySelector('#web-state').textContent=="2 of 2"`);
  ok((await web()) == "2 of 2" && (await ev(`${frame}.src`)).endsWith("<h1>Two</h1>"), "forward: the second page");
  await tap("#web [data-go=back]");
  await tap("#web-docs");
  await wait(`document.querySelector('#web-state').textContent=="2 of 2"`);
  ok((await web()) == "2 of 2" && (await ev(`${frame}.src`)).includes("Docs"), "a new address after going back drops what was ahead");
  await wait(`document.querySelector('#web [data-loading]').dataset.loading=="false"`);
  await ev(`${frame}.__same=1`);
  await tap("#web [data-go=reload]");
  ok((await ev(`document.querySelector('#web [data-loading]').dataset.loading`)) == "true" || (await ev(`!${frame}.__same`)), "reload: the frame is loading again");
  await wait(`document.querySelector('#web [data-loading]').dataset.loading=="false"`);
  ok((await ev(`!${frame}.__same`)) && (await ev(`${frame}.src`)).includes("Docs") && !(await ev(`!!document.querySelector('#web [role=progressbar]')`)), "  it is a fresh frame on the same address, and the loading bar leaves when it has loaded");
  ok((await ev(`[...document.querySelectorAll('#web [data-go]')].map(b=>b.getAttribute("aria-label")).join()`)) == "Back,Forward,Reload,Full screen", "WebPreviewNavigationButton: each is named by its tooltip");
  await tap('#web [data-device="phone"]');
  await page.sleep(350);
  ok((await ev(`getComputedStyle(${frame}.parentElement).maxWidth`)) == "390px" && (await attr('#web [data-device="phone"]', "aria-pressed")) == "true", "device buttons: phone is 390 wide");
  await tap('#web [data-device="tablet"]');
  await page.sleep(350);
  ok((await ev(`getComputedStyle(${frame}.parentElement).maxWidth`)) == "768px", "  tablet is 768");
  await tap('#web [data-device="desktop"]');
  await page.sleep(350);
  ok((await ev(`getComputedStyle(${frame}.parentElement).maxWidth`)) == "100%", "  desktop is the whole width");
  await tap("#web [data-go=fullscreen]");
  const full = await ev(`(()=>{const r=document.querySelector('#web').getBoundingClientRect();return [getComputedStyle(document.querySelector('#web')).position,Math.round(r.width),Math.round(r.height)]})()`);
  ok(full[0] == "fixed" && full[1] >= 1180 && full[2] >= 900, "full screen: it covers the window", full.join(" "));
  await tap("#web [data-go=fullscreen]");
  ok((await ev(`getComputedStyle(document.querySelector('#web')).position`)) == "relative", "  and comes back");
  ok(!(await ev(`document.querySelector('#web details').open`)), "WebPreviewConsole is closed to begin with");
  await tap("#web details summary");
  const lv = await ev(`[...document.querySelectorAll('#web [data-level]')].map(r=>r.dataset.level+"="+getComputedStyle(r).color)`);
  ok((await ev(`document.querySelector('#web details').open`)) && lv.map((l) => l.split("=")[0]).join() == "log,warn,error" && new Set(lv.map((l) => l.split("=")[1])).size == 3, "  opened: log, warn and error lines, each its colour", lv.join(" "));
  await tap("#web-log");
  ok((await ev(`document.querySelectorAll('#web [data-level]').length`)) == 4 && (await ev(`document.querySelector('#web [data-level]:last-of-type').textContent.includes("x is not a function")`)) && (await text("#web details summary")).includes("4"), "  a line logged by the page arrives, and the count follows");

  // ------------------------------------------------------------ Audio player
  const au = async () => {
    const t = await text("#audio-state");
    return { at: parseFloat(t.split(" ")[1]), playing: t.includes("playing"), vol: +t.match(/volume (\d+)/)[1], muted: t.includes("muted") };
  };
  await ev(`document.querySelector('#audio').scrollIntoView({block:"center"})`);
  ok((await attr("#audio", "role")) == "group" && (await attr("#audio", "aria-label")) == "Audio player", "AudioPlayer is a named group");
  ok((await text("#audio [data-audio=duration]")) == "0:12" && (await text("#audio [data-audio=time]")) == "0:00", "the tune is loaded: AudioPlayerDurationDisplay 0:12, AudioPlayerTimeDisplay 0:00");
  ok((await ev(`document.querySelector('#audio [data-audio=buffered]').style.width`)) == "100%", "AudioPlayerTimeRange shows what is loaded (all of it)");
  await tap("#audio [data-audio=play]");
  const t0 = Date.now();
  await page.sleep(1000);
  let a = await au();
  const took = (Date.now() - t0) / 1000;
  ok(a.playing && a.at > 0.4 && a.at < took + 0.3 && (await attr("#audio [data-audio=play]", "aria-label")) == "Pause", "AudioPlayerPlayButton: it plays, in step with the clock", `${a.at} s after ${took.toFixed(2)} s`);
  await tap("#audio [data-audio=play]");
  await page.sleep(200);
  const p1 = (await au()).at;
  await page.sleep(400);
  a = await au();
  ok(!a.playing && a.at == p1 && (await attr("#audio [data-audio=play]", "aria-pressed")) == "false", "  pressed again it pauses and the time holds", `${p1} then ${a.at}`);
  await tap("#audio [data-audio=forward]");
  await page.sleep(300);
  a = await au();
  ok(Math.abs(a.at - (p1 + 5)) < 0.15, "AudioPlayerSeekForwardButton seekOffset=5: five seconds on", `${p1} to ${a.at}`);
  await tap("#audio [data-audio=back]");
  await page.sleep(300);
  ok(Math.abs((await au()).at - p1) < 0.15, "AudioPlayerSeekBackwardButton: five back");
  const rg = await ev(`(()=>{const r=document.querySelector('#audio [data-audio=range]').getBoundingClientRect();return [r.x,r.y+r.height/2,r.width]})()`);
  for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: rg[0] + rg[2] * 0.5, y: rg[1], button: "left", clickCount: 1 });
  await page.sleep(300);
  a = await au();
  ok(Math.abs(a.at - 6) < 0.2 && (await attr("#audio [data-audio=range]", "aria-valuenow")) == "6" && (await attr("#audio [data-audio=range]", "role")) == "slider", "AudioPlayerTimeRange: a press half way along goes to 6 s, and the slider says so", `${a.at}`);
  await page.send("Input.dispatchMouseEvent", { type: "mousePressed", x: rg[0] + rg[2] * 0.25, y: rg[1], button: "left", clickCount: 1 });
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: rg[0] + rg[2] * 0.75, y: rg[1], button: "left" });
  await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: rg[0] + rg[2] * 0.75, y: rg[1], button: "left", clickCount: 1 });
  await page.sleep(300);
  ok(Math.abs((await au()).at - 9) < 0.2, "  and a drag along it scrubs", `${(await au()).at}`);
  ok(await ev(`document.activeElement==document.querySelector('#audio')`), "a press inside leaves the keyboard on the player");
  await key(" ");
  await page.sleep(500);
  a = await au();
  ok(a.playing && a.at > 9.1, "keyboard: space plays", `${a.at}`);
  await key(" ");
  await page.sleep(200);
  ok(!(await au()).playing, "  and pauses");
  await key("Home");
  await page.sleep(300);
  ok((await au()).at == 0, "  Home goes to the start");
  await key("ArrowRight");
  await page.sleep(300);
  ok(Math.abs((await au()).at - 10) < 0.1, "  the right arrow steps on by seekOffset (10)", `${(await au()).at}`);
  await key("ArrowLeft");
  await page.sleep(300);
  ok((await au()).at == 0, "  the left arrow steps back");
  await key("ArrowDown");
  await key("ArrowDown");
  ok((await au()).vol == 80 && (await attr("#audio [data-audio=volume]", "aria-valuenow")) == "80", "  the down arrow turns the volume down: 80%");
  await key("ArrowUp");
  ok((await au()).vol == 90, "  the up arrow turns it up");
  await key("m");
  ok((await au()).muted && (await attr("#audio [data-audio=mute]", "aria-label")) == "Unmute" && (await attr("#audio [data-audio=volume]", "aria-valuenow")) == "0", "  m mutes");
  await tap("#audio [data-audio=mute]");
  ok(!(await au()).muted, "AudioPlayerMuteButton unmutes");
  const vr = await ev(`(()=>{const r=document.querySelector('#audio [data-audio=volume]').getBoundingClientRect();return [r.x,r.y+r.height/2,r.width]})()`);
  for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: vr[0] + vr[2] * 0.5, y: vr[1], button: "left", clickCount: 1 });
  await page.sleep(100);
  ok(Math.abs((await au()).vol - 50) <= 2, "AudioPlayerVolumeRange: a press half way along is 50%", `${(await au()).vol}`);
  await key("End");
  await page.sleep(300);
  await key("ArrowLeft");
  await page.sleep(300);
  await key("ArrowRight");
  await page.sleep(300);
  for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: rg[0] + rg[2] * 0.96, y: rg[1], button: "left", clickCount: 1 });
  await page.sleep(300);
  await key("k");
  await wait(`!document.querySelector('#audio-state').textContent.includes("playing")&&document.querySelector('#audio-state').textContent.startsWith("at 12.0")`, 60);
  a = await au();
  ok(!a.playing && a.at == 12 && (await attr("#audio [data-audio=play]", "aria-label")) == "Play", "played to the end it stops there: `playing` is written back false", J(a));

  // ----------------------------------------------------------- Transcription
  const segs = () => ev(`[...document.querySelectorAll('#transcription button')].map(b=>b.dataset.time).join()`);
  ok((await ev(`document.querySelectorAll('#transcription button').length`)) == 6, "Transcription: the segment with no words is left out (6 of 7 shown)");
  ok((await segs()) == "past,past,past,past,past,past", "at the end every segment is past", await segs());
  await tap("#transcription button:nth-of-type(4)");
  await page.sleep(300);
  a = await au();
  ok(Math.abs(a.at - 6) < 0.1, "TranscriptionSegment: a press on the fourth calls `seek` with its start, 6 s", `${a.at}`);
  ok((await segs()) == "past,past,past,active,future,future" && (await attr("#transcription button:nth-of-type(4)", "aria-current")) == "true", "  so three are past, it is the active one, two are to come", await segs());
  const sc = await ev(`[...document.querySelectorAll('#transcription button')].map(b=>getComputedStyle(b).color)`);
  ok(new Set([sc[0], sc[3], sc[5]]).size == 3, "  past, active and future each look different", [sc[0], sc[3], sc[5]].join(" "));
  await tap("#audio [data-audio=play]");
  await page.sleep(2300);
  await tap("#audio [data-audio=play]");
  ok((await segs()) == "past,past,past,past,active,future", "played on two seconds, the next segment is the active one", await segs());

  // ----------------------------------------------------------------- Persona
  ok((await attr("#persona", "role")) == "img" && (await attr("#persona", "aria-label")) == "Assistant: idle", "Persona is a picture, named by its state");
  const looks = [];
  for (const s of ["listening", "thinking", "speaking", "asleep", "idle"]) {
    await tap(`[data-mood="${s}"]`);
    looks.push(await ev(`(()=>{const n=document.querySelector('#persona');return n.dataset.state+"/"+n.children.length+"/"+[...n.querySelectorAll('*')].map(e=>getComputedStyle(e).animationName+getComputedStyle(e).animationDuration+getComputedStyle(e).animationPlayState+getComputedStyle(e).filter).join()})()`));
  }
  ok(looks.map((l) => l.split("/")[0]).join() == "listening,thinking,speaking,asleep,idle" && new Set(looks.map((l) => l.split("/").slice(1).join("/"))).size == 5, "Persona state: idle, listening, thinking, speaking and asleep are each drawn and moved differently");
  const vars = [];
  for (const v of ["mana", "opal", "halo", "glint", "command", "obsidian"]) {
    await tap(`[data-look="${v}"]`);
    vars.push(await ev(`(()=>{const n=document.querySelector('#persona');return n.dataset.variant+"|"+[...n.querySelectorAll('*')].map(e=>getComputedStyle(e).backgroundImage).find(b=>b.includes("conic"))})()`));
  }
  ok(vars.map((l) => l.split("|")[0]).join() == "mana,opal,halo,glint,command,obsidian" && new Set(vars.map((l) => l.split("|")[1])).size == 6, "Persona variant: obsidian, mana, opal, halo, glint and command are six colourings");
  ok((await ev(`(()=>{const r=document.querySelector('#persona').getBoundingClientRect();return r.width+"x"+r.height})()`)) == "112x112", "  sized by the page's width and height");

  // ----------------------------------------------------- Mic selector, speech
  ok((await attr("#mic [role=combobox]", "aria-expanded")) == "false" && (await text("#mic [role=combobox]")).includes("Select microphone"), "MicSelectorTrigger: closed, with MicSelectorValue's placeholder");
  await tap("#mic [role=combobox]");
  await wait(`document.querySelector('#mic').nextElementSibling?.matches(':popover-open')`);
  ok((await ev(`document.querySelector('#mic').nextElementSibling.matches(':popover-open')`)) && (await attr("#mic [role=combobox]", "aria-expanded")) == "true", "a press opens MicSelectorContent, and `open` is written back");
  const list = `document.querySelector('#mic').nextElementSibling.querySelector('[role=listbox]')`;
  await wait(`!${list}.textContent.includes("Looking")`, 120);
  const found = await ev(`${list}.querySelectorAll('[role=option]').length`);
  const said = await ev(`${list}.textContent`);
  if (found > 0) {
    ok(true, `MicSelectorList: the browser named ${found} microphone(s)`);
    await ev(`${list}.querySelector('[role=option]').click()`);
    await page.sleep(150);
    ok(!(await ev(`document.querySelector('#mic').nextElementSibling.matches(':popover-open')`)) && !(await text("#mic [role=combobox]")).includes("Select microphone"), "MicSelectorItem: a pick is written to `value`, shown in the trigger, and the list closes");
  } else {
    ok(said == "No microphone found." || (await ev(`!!${list}.querySelector('[role=alert]')`)), "MicSelectorList, on a machine with no microphone: it says so, in words, and nothing is thrown", said);
    await ev(`document.querySelector('#mic').nextElementSibling.querySelector('input').focus()`);
    await page.type("usb");
    ok((await ev(`document.querySelector('#mic').nextElementSibling.querySelector('input').value`)) == "usb" && (await ev(`document.querySelector('#mic').nextElementSibling.matches(':popover-open')`)), "MicSelectorInput takes a search while the list is open");
    await key("Escape");
    await page.sleep(150);
    ok(!(await ev(`document.querySelector('#mic').nextElementSibling.matches(':popover-open')`)) && (await attr("#mic [role=combobox]", "aria-expanded")) == "false", "Escape closes it, and `open` is written back false");
  }
  ok((await attr("#speech", "aria-label")) == "Speak" && (await attr("#speech", "data-state")) == "idle", "SpeechInput: a button named Speak");
  await tap("#speech");
  const during = await attr("#speech", "data-state");
  await wait(`document.querySelector("#speech").dataset.state!="listening"`, 150);
  await page.sleep(100);
  const after = await attr("#speech", "data-state");
  const tipNow = await ev(`document.querySelector('#speech').nextElementSibling?.textContent ?? ""`);
  ok(during == "listening" || during == "error", `SpeechInput pressed: it ${during == "listening" ? "shows that it is listening" : "found at once that it cannot listen"}`, during);
  ok(after == "error" ? /cannot listen|Could not listen/.test(tipNow) : after == "idle", `  with no microphone to hear it ends ${after == "error" ? `quietly, and its tip says why: "${tipNow}"` : "idle"}`, `${after} / ${tipNow}`);
  ok((await text("#heard")) == "Heard: nothing yet", "  and the transcript handler was not called with nothing");
  ok((await attr("#speech-off", "aria-disabled")) == "true", "SpeechInput disabled says so");
  await tap("#speech-off");
  ok((await attr("#speech-off", "data-state")) == "idle", "  and a press on it does nothing");

  // ---------------------------------------------------------- Voice selector
  const dlg = `document.querySelector('dialog[aria-label="Choose a voice"]')`;
  ok((await text("#voice button")).trim() == "Alloy" && (await attr("#voice button", "aria-haspopup")) == "dialog", "VoiceSelectorTrigger shows the chosen voice");
  await tap("#voice button");
  await page.sleep(150);
  ok(await ev(`${dlg}.open&&${dlg}.matches(':modal')`), "a press opens VoiceSelectorContent, a modal window");
  ok((await ev(`${dlg}.querySelectorAll('[role=option]').length`)) == 5 && (await ev(`[...${dlg}.querySelectorAll('[role=group]')].map(g=>g.getAttribute("aria-label")).join()`)) == "Standard,Expressive" && (await ev(`${dlg}.querySelectorAll('[role=separator]').length`)) == 1, "five voices in two headed groups, a separator between");
  ok((await ev(`${dlg}.querySelector('[role=option][aria-selected=true]').dataset.value`)) == "alloy", "VoiceSelectorItem: the chosen one is marked");
  ok(await ev(`document.activeElement==${dlg}.querySelector('input')`), "the search has the keyboard");
  await page.type("em");
  ok((await ev(`[...${dlg}.querySelectorAll('[role=option]')].map(o=>o.dataset.value).join()`)) == "ember", "VoiceSelectorInput: \"em\" leaves Ember");
  await page.type("zz");
  ok((await ev(`${dlg}.querySelectorAll('[role=option]').length`)) == 0 && (await ev(`${dlg}.textContent.includes("No voice by that name.")`)), "VoiceSelectorEmpty shows when nothing matches");
  for (let i = 0; i < 4; i++) await page.key("Backspace");
  ok((await ev(`${dlg}.querySelectorAll('[role=option]').length`)) == 5 && !(await ev(`${dlg}.textContent.includes("No voice by that name.")`)), "  and leaves when the search is cleared");
  const item = await ev(`${dlg}.querySelector('[data-value="ember"]').textContent`);
  ok(item.includes("Ember") && item.includes("EM") && item.includes("female") && item.includes("🇬🇧") && item.includes("british") && item.includes("40s") && item.includes("Warm, unhurried") && item.split("•").length == 4, "a voice's line: name, shortcut, gender, accent with its flag, age, description, bullets between", item);
  await ev(`${dlg}.querySelector('[data-value="ember"] button').click()`);
  await page.sleep(150);
  ok((await ev(`${dlg}.open`)) && (await text("#voice-state")) == "Voice: alloy", "VoiceSelectorPreview: a press on it is not a choice of the voice");
  await ev(`${dlg}.querySelector('[data-value="onyx"]').click()`);
  await page.sleep(150);
  ok(!(await ev(`${dlg}.open`)) && (await text("#voice-state")) == "Voice: onyx" && (await text("#voice button")).trim() == "Onyx", "a press on a voice chooses it: `value` is written back and the window closes");
  await tap("#voice button");
  await page.sleep(150);
  await ev(`${dlg}.querySelector('[data-value="sol"]').focus()`);
  await key("Enter");
  await page.sleep(150);
  ok((await text("#voice-state")) == "Voice: sol" && !(await ev(`${dlg}.open`)), "  and so does Enter on one");
  await tap("#voice button");
  await page.sleep(150);
  await key("Escape");
  await page.sleep(150);
  ok(!(await ev(`${dlg}.open`)) && (await attr("#voice button", "aria-expanded")) == "false", "Escape closes the window, and `open` is written back");
  const pv = await ev(`[...document.querySelectorAll('#previews button')].map(b=>b.getAttribute("aria-label")+"/"+b.getAttribute("aria-pressed")+"/"+b.getAttribute("aria-busy")+"/"+b.disabled).join(" ")`);
  ok(pv == "Play preview/false/false/false Pause preview/true/false/false Play preview/false/true/true", "VoiceSelectorPreview: idle, playing, loading", pv);
  ok((await ev(`new Set([...document.querySelectorAll('#previews [data-gender] svg')].map(s=>s.innerHTML)).size`)) == 6, "VoiceSelectorGender: an icon of its own for each of six words");

  // ------------------------------------------------------------------- Image
  const im = await ev(`["#image-64","#image-bytes"].map(s=>{const i=document.querySelector(s);return i.naturalWidth+"x"+i.naturalHeight+" "+i.src.slice(0,5)+" "+!!i.alt}).join(" | ")`);
  ok(im == "360x220 data: true | 360x220 blob: true", "Image: the same picture from base64 and from bytes, each with its alt", im);

  // ------------------------------------------------------------ Open in chat
  await tap("#openin button");
  await page.sleep(150);
  const menu = `document.querySelector('#openin').nextElementSibling`;
  ok((await ev(`${menu}.matches(':popover-open')&&${menu}.getAttribute("role")`)) == "menu", "OpenInTrigger opens a menu");
  const want = (q) => ({ ChatGPT: "https://chatgpt.com/?hints=search&prompt=", Claude: "https://claude.ai/new?q=", "T3 Chat": "https://t3.chat/new?q=", Scira: "https://scira.ai/?q=", v0: "https://v0.app?q=", Cursor: "https://cursor.com/link/prompt?text=" });
  const links = async () => ev(`[...${menu}.querySelectorAll('[data-app]')].map(a=>[a.dataset.app,a.getAttribute("href"),a.target,a.rel,a.getAttribute("role")])`);
  const check = async (query) => {
    const ls = await links();
    const w = want();
    return ls.length == 6 && ls.every(([app, href, target, rel, role]) => href.startsWith(w[app]) && decodeURIComponent(href.slice(w[app].length)) == query && !/[ ?&#"<>]/.test(href.slice(w[app].length)) && target == "_blank" && rel.includes("noopener") && role == "menuitem");
  };
  ok(await check("How do I keep a scrolling column at its end in Mote?"), "OpenInChatGPT, Claude, T3, Scira, v0, Cursor: each app's own address with the query encoded, in a new tab", J(await links()));
  ok((await ev(`${menu}.querySelector('[data-app="Claude"]').getAttribute("href")`)) == "https://claude.ai/new?q=How%20do%20I%20keep%20a%20scrolling%20column%20at%20its%20end%20in%20Mote%3F", "  Claude's, spelt out");
  ok((await ev(`[...${menu}.querySelectorAll('[data-app]')].map(a=>a.firstElementChild.textContent).join("")`)) == "GCTSvC" && !(await ev(`!!${menu}.querySelector('img')`)), "  each has a lettered roundel, not a logo");
  ok((await ev(`${menu}.querySelectorAll('[role=separator]').length`)) == 1 && (await ev(`${menu}.textContent.startsWith("Open in")`)) && (await ev(`${menu}.querySelector('a:not([data-app])').href`)).includes("elements.ai-sdk.dev"), "OpenInLabel, OpenInSeparator and a plain OpenInItem");
  await key("Escape");
  await ev(`(()=>{const i=document.querySelector('#ask');i.value="naïve café & 100% ☕ = ?";i.dispatchEvent(new Event("input",{bubbles:true}))})()`);
  await page.sleep(100);
  ok(await check("naïve café & 100% ☕ = ?"), "  accents, an emoji, & % = ? all survive the encoding", J((await links())[1]));

  // -------------------------------------------------------- schemes and sizes
  await ev(`scrollTo(0,0)`);
  const colours = `getComputedStyle(document.body).backgroundColor+" / "+getComputedStyle(document.querySelector('#q-single')).borderTopColor`;
  const light = await ev(colours);
  await tap("#scheme");
  await page.sleep(150);
  const dark = await ev(colours);
  ok(light != dark && (await ev(`document.documentElement.dataset.scheme`)) != undefined, "the scheme button changes every colour role", `${light} / ${dark}`);
  if (process.env.SHOT) await page.shot(process.env.SHOT + "-scheme.png");
  await tap("#scheme");
  await page.size(390, 800);
  await page.sleep(300);
  const wide = await ev(`(()=>{const w=document.documentElement.clientWidth;return [...document.querySelectorAll('body *')].filter(e=>!e.closest('dialog')&&!e.matches('[popover]')&&!e.closest('[popover]')&&e.getBoundingClientRect().width>0&&e.getBoundingClientRect().right>w+1&&!e.closest('#feed,[role=log],pre,iframe,#shimmer')&&getComputedStyle(e.parentElement).overflow=="visible"&&getComputedStyle(e.parentElement).overflowX=="visible").slice(0,4).map(e=>e.tagName+"."+(e.id||e.getAttribute("role")||e.textContent.slice(0,24))+":"+Math.round(e.getBoundingClientRect().right))})()`);
  ok((await ev(`document.documentElement.scrollWidth<=document.documentElement.clientWidth`)) && wide.length == 0, "at a phone's width (390) nothing runs off the side", wide.join(" "));
  await page.size(1200, 900);
  return out;
};
