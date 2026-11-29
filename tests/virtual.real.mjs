// tests/virtual: long lists drawn in part (`for … virtual`), with real scrolls, keys, fingers and resizes.
//   mote build tests/virtual/app.mote --out tests/out/virtual --single
//   node tests/real.mjs tests/out/virtual/index.html tests/virtual.real.mjs
// What each line says is worked out from what is on the screen: which rows show, whether anything in
// the view is left blank, where the row the reader was at now stands.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const go = async (h) => {
    await q(`location.hash=${JSON.stringify(h)}`);
    await page.sleep(300);
  };
  const shots = process.env.SHOTS;
  // The places in view of a list, how many rows are drawn, and the largest stretch of the view no row
  // covers (the list's own gap between rows is not a hole).
  const look = (id, sel = "[data-n]", attr = "n", across = false) =>
    q(`(()=>{const l=document.getElementById(${JSON.stringify(id)});const scrolls=${across}?l.scrollWidth>l.clientWidth+1:l.scrollHeight>l.clientHeight+1;
    const s=scrolls?l:document.scrollingElement;const box=scrolls?l.getBoundingClientRect():{top:0,bottom:innerHeight,left:0,right:innerWidth};const A=${across}?"left":"top",B=${across}?"right":"bottom";
    const rows=[...l.querySelectorAll(${JSON.stringify(sel)})].map(c=>[+c.dataset.${attr},c.getBoundingClientRect()]).filter(([n,b])=>b[B]>box[A]+1&&b[A]<box[B]-1).sort((a,b)=>a[1][A]-b[1][A]);
    let hole=0,at=rows[0]?.[1][A]??0;for(const [n,b] of rows){hole=Math.max(hole,b[A]-at);at=Math.max(at,b[B])}
    const more=${across}?s.scrollLeft+s.clientWidth<s.scrollWidth-1:s.scrollTop+s.clientHeight<s.scrollHeight-1;
    if(more&&at<box[B])hole=Math.max(hole,box[B]-at);
    const seq=rows.every((r,i)=>i==0||Math.abs(r[0]-rows[i-1][0])<=1);
    return rows.length?\`\${rows[0][0]}..\${rows.at(-1)[0]}, \${hole<=10?"no hole":"a hole of "+Math.round(hole)+"px"}\${seq?"":", out of order"}\`:"nothing in view"})()`);
  const drawn = (id, sel = "[data-n]") => q(`document.getElementById(${JSON.stringify(id)}).querySelectorAll(${JSON.stringify(sel)}).length`);
  // The row whose line is at the top of the view, and how far its top is from the view's.
  const topRow = (id, sel = "[data-n]", attr = "n") =>
    q(`(()=>{const l=document.getElementById(${JSON.stringify(id)});const b=l.scrollHeight>l.clientHeight+1?l.getBoundingClientRect():{top:0};const r=[...l.querySelectorAll(${JSON.stringify(sel)})].filter(c=>c.getBoundingClientRect().bottom>b.top+1).sort((x,y)=>x.getBoundingClientRect().top-y.getBoundingClientRect().top)[0];return r?[r.dataset.${attr},Math.round(r.getBoundingClientRect().top-b.top)]:["none",0]})()`);
  const same = (a, b, slack = 1) => (a[0] === b[0] && Math.abs(a[1] - b[1]) <= slack ? "stays where it was" : `moved: ${a.join(" at ")} became ${b.join(" at ")}`);
  const scrollTo = async (id, y, x) => {
    await q(`(()=>{const l=document.getElementById(${JSON.stringify(id)});${x === undefined ? "" : `l.scrollLeft=${x};`}l.scrollTop=${y}})()`);
    await page.sleep(150);
  };
  const shot = async (name) => shots && (await page.shot(`${shots}/${name}.png`));

  await page.size(1000, 800);
  out.push("-- 100,000 rows of uneven height, measured as they come");
  await go("/");
  out.push(`at the start: ${await look("feed")}; ${await drawn("feed")} rows drawn`);
  for (const y of [300, 5000, 40000, 2000000]) {
    await scrollTo("feed", y);
    out.push(`scrolled to ${y}: rows ${await look("feed")}; ${(await drawn("feed")) < 40 ? "fewer than 40 drawn" : "too many drawn"}`);
  }
  let worst = 0;
  for (let i = 0; i < 30; i++) {
    const a = await topRow("feed");
    await q(`document.getElementById("feed").scrollTop-=37`);
    await page.sleep(30);
    const b = await q(`(()=>{const e=document.querySelector('#feed [data-n="${a[0]}"]');return e?e.getBoundingClientRect().top-document.getElementById("feed").getBoundingClientRect().top:null})()`);
    if (b !== null) worst = Math.max(worst, Math.abs(b - a[1] - 37));
  }
  out.push(`up 37px at a time, thirty times, over rows not measured yet: the rows move with the scroll and no more (${worst <= 1 ? "within 1px" : `${Math.round(worst)}px off`}); ${await look("feed")}`);
  await shot("feed");

  out.push("-- keys");
  await scrollTo("feed", 0);
  await q(`document.querySelector('#feed [data-n="0"]').focus()`);
  for (const k of ["ArrowDown", "ArrowDown", "PageDown", "End", "ArrowUp", "Home"]) {
    await page.key(k);
    await page.sleep(100);
    out.push(`${k}: the keyboard is on row ${await q(`document.activeElement.dataset.n`)} (${await q(`document.activeElement.getAttribute("aria-posinset")+" of "+document.activeElement.getAttribute("aria-setsize")`)}); ${await look("feed")}`);
  }
  await q(`document.querySelector('#feed [data-note="p2"]').focus()`);
  await page.type("hello");
  await page.key("ArrowDown");
  await scrollTo("feed", 300000);
  out.push(`typing in row 2's field, then scrolled far away: the field is still there, holding "${await q(`document.querySelector('[data-note="p2"]')?.value`)}", with the keyboard (${await q(`document.activeElement.dataset.note`)}); ${await look("feed")}`);
  await page.key("Tab");
  await page.sleep(100);
  out.push(`Tab from it goes on in row ${await q(`document.activeElement.closest("[data-n]")?.dataset.n`)}`);
  await q(`document.activeElement.blur()`);
  await scrollTo("feed", 300000);
  out.push(`once it has let go of the keyboard, row 2 is taken out: ${(await q(`!!document.querySelector('[data-note="p2"]')`)) ? "no" : "yes"}`);

  out.push("-- to a row, and is it in view");
  await page.click("#to5000");
  await page.sleep(150);
  out.push(`by place, 5000 at the start: ${await look("feed")}; its top ${(await q(`Math.round(document.querySelector('#feed [data-n="5000"]').getBoundingClientRect().top-document.getElementById("feed").getBoundingClientRect().top)`)) <= 1 ? "at the view's top" : "elsewhere"}`);
  await page.click("#tokey");
  await page.sleep(150);
  out.push(`by key, p77777 in the middle: ${await look("feed")}`);
  await page.click("#inview");
  await page.click("#shownbtn");
  await page.sleep(50);
  out.push(`in view, p77777 and p3: ${await q(`document.getElementById("found").textContent`)}; shown: ${await q(`document.getElementById("shown").textContent`)}`);

  out.push("-- a sort and a filter keep the reader's row");
  let was = await topRow("feed");
  await page.click("#sort");
  await page.sleep(200);
  out.push(`sorted the other way: row ${was[0]} ${same(was, await topRow("feed"))}; ${await look("feed")}`);
  await page.click("#sort");
  await page.sleep(200);
  was = await topRow("feed");
  await q(`document.getElementById("q").focus()`);
  await page.type("a");
  await page.sleep(300);
  const after = await topRow("feed");
  out.push(`filtered: the row at the top ${after[0] === was[0] ? same(was, after) : +after[0] > +was[0] && +after[0] < +was[0] + 20 ? "is filtered out, and one of the rows that were after it is at the top" : `is filtered out, and ${after[0]} is at the top`}`);
  await q(`(()=>{const f=document.getElementById("q");f.value="";f.dispatchEvent(new Event("input",{bubbles:true}))})()`);
  await page.sleep(200);

  out.push("-- a row grows, the window narrows");
  await scrollTo("feed", 3000);
  was = await topRow("feed");
  const above = await q(`(()=>{const l=document.getElementById("feed");const b=l.getBoundingClientRect();return [...l.querySelectorAll("[data-n]")].find(c=>c.getBoundingClientRect().bottom<b.top)?.querySelector("[data-grow]")?.dataset.grow})()`);
  await q(`document.querySelector('[data-grow="${above}"]').click()`);
  await page.sleep(200);
  out.push(`a row above the view grows by 200px: row ${was[0]} ${same(was, await topRow("feed"))}`);
  await q(`document.querySelector('#feed [data-grow]:not([data-grow="${above}"])').click()`);
  await page.sleep(200);
  out.push(`a row in view grows: ${await look("feed")}`);
  was = await topRow("feed");
  await page.size(600, 800);
  await page.sleep(400);
  out.push(`the window narrows, the words wrap: row ${was[0]} ${same(was, await topRow("feed"))}; ${await look("feed")}`);
  await page.size(1000, 800);
  await page.sleep(400);
  out.push(`and widens again: row ${was[0]} ${same(was, await topRow("feed"))}`);

  out.push("-- coming back");
  await scrollTo("feed", 123456);
  was = await topRow("feed");
  await page.click('a[href="#/million"]');
  await page.sleep(300);
  await q(`history.back()`);
  await page.sleep(400);
  out.push(`to another route and back: the row at the top ${same(was, await topRow("feed"))}`);

  out.push("-- a million rows of one height");
  await go("/million");
  const rows = () => q(`[...document.querySelectorAll("#million > div")].filter(e=>!e.hasAttribute("aria-hidden")).map(e=>e.textContent).filter((t,i,a)=>i==0||i==a.length-1).join("..")`);
  for (const y of [0, 1e6, 2e7, 1e9]) {
    await scrollTo("million", y);
    out.push(`at ${y}: ${await rows()}, ${await q(`document.querySelectorAll("#million > div").length`)} elements`);
  }
  out.push(`taller than the browser lays out (32,000,000px), held to ${(await q(`document.getElementById("million").scrollHeight`)) < 33000000 ? "less" : "more"}`);

  out.push("-- the window's own scroll");
  await go("/window");
  out.push(`at the start: ${await look("win")}`);
  for (const y of [5000, 3000000]) {
    await q(`scrollTo(0,${y})`);
    await page.sleep(150);
    out.push(`window at ${y}: ${await look("win")}`);
  }
  out.push(`seen= on what follows the list: ${await q(`document.getElementById("seenat").textContent`)}`);
  await q(`scrollTo(0,1e9)`);
  await page.sleep(300);
  await q(`scrollTo(0,1e9)`);
  await page.sleep(300);
  out.push(`at the end: ${await look("win")}; seen=: ${await q(`document.getElementById("seenat").textContent`)}`);
  await q(`scrollTo(0,400000)`);
  await page.sleep(200);
  was = await topRow("win");
  await go("/across");
  await q(`history.back()`);
  await page.sleep(500);
  out.push(`to another route and back: the row at the top ${same(was, await topRow("win"))}`);
  await q(`scrollTo(0,0)`);

  out.push("-- across");
  await go("/across");
  const cards = () => q(`[...document.querySelectorAll("#across > div")].filter(e=>!e.hasAttribute("aria-hidden")).map(e=>e.textContent).filter((t,i,a)=>i==0||i==a.length-1).join("..")`);
  for (const x of [0, 5000, 3e7]) {
    await q(`document.getElementById("across").scrollLeft=${x}`);
    await page.sleep(150);
    out.push(`scrolled across to ${x}: ${await cards()}`);
  }

  out.push("-- a grid of cards");
  await go("/cards");
  for (const y of [0, 300000]) {
    await scrollTo("cards", y);
    out.push(`at ${y}: ${await look("cards")}`);
  }
  const lanes = () => q(`(()=>{const c=[...document.querySelectorAll("#cards [data-n]")];const t=c[c.length>>1].getBoundingClientRect().top;return c.filter(e=>e.getBoundingClientRect().top==t).length})()`);
  out.push(`${await lanes()} on a line`);
  await shot("cards");
  await page.size(500, 800);
  await page.sleep(400);
  out.push(`narrower: ${await lanes()} on a line; ${await look("cards")}`);
  await page.size(1000, 800);
  await page.sleep(300);

  out.push("-- a thread: older messages come in front, the view stays");
  await go("/chat");
  out.push(`it opens at its end: ${await look("thread", "[data-id]", "id")}; ${await q(`document.getElementById("stuck").textContent`)}`);
  await page.click("#newer");
  await page.sleep(300);
  out.push(`a new message, at the end: ${await look("thread", "[data-id]", "id")}`);
  for (let i = 0; i < 3; i++) {
    const first = await q(`(()=>{const m=document.getElementById("thread").querySelectorAll("[data-id]");return +[...m].map(e=>e.dataset.id).sort((a,b)=>a-b)[0]})()`);
    const oldest = 1000 - 50 * i;
    await scrollTo("thread", 0);
    await page.sleep(250);
    const where = await q(`(()=>{const e=document.querySelector('#thread [data-id="${oldest}"]');return e?Math.round(e.getBoundingClientRect().top-document.getElementById("thread").getBoundingClientRect().top):"not drawn"})()`);
    out.push(`scrolled to the top, 50 older come in front: message ${oldest}, at the top before, is ${typeof where === "number" && where >= 0 && where <= 20 ? "still there" : `at ${where}`}; ${await look("thread", "[data-id]", "id")}`);
  }
  was = await topRow("thread", "[data-id]", "id");
  await page.click("#newer");
  await page.sleep(300);
  out.push(`scrolled up, a new message: the view ${same(was, await topRow("thread", "[data-id]", "id"))}; ${await q(`document.getElementById("stuck").textContent`)}`);
  await shot("chat");

  out.push("-- groups with their heads");
  await go("/contacts");
  for (const y of [0, 2000, 9000]) {
    await scrollTo("contacts", y);
    out.push(`at ${y}: heads drawn ${await q(`[...document.querySelectorAll("#contacts [data-head]")].map(e=>e.dataset.head).join("")`)}; at the top of the view ${await q(`(()=>{const b=document.getElementById("contacts").getBoundingClientRect();return document.elementFromPoint(b.left+20,b.top+8).closest("[data-head],[data-contact]")?.textContent})()`)}`);
  }
  await shot("contacts");

  out.push("-- a wide table: 5,000 rows by 300 columns");
  await go("/grid");
  const at = () => q(`(()=>{const g=document.getElementById("grid");const b=g.getBoundingClientRect();const p=(x,y,s)=>document.elementFromPoint(b.left+x,b.top+y).closest(s);
    return \`first cell \${p(70,40,"td")?.dataset.cell}, column head \${p(120,10,"th")?.textContent}, row name \${p(10,60,"td")?.textContent}, \${g.querySelectorAll("td[data-cell]").length} cells\`})()`);
  for (const [x, y] of [[0, 0], [3000, 0], [3000, 5000], [29000, 150000]]) {
    await scrollTo("grid", y, x);
    out.push(`at ${x}, ${y}: ${await at()}`);
  }
  await shot("grid");
  await scrollTo("grid", 0, 0);
  await q(`document.querySelector('#grid td[data-cell="2-c3"] input').focus()`);
  await page.key("End");
  await page.type("!");
  for (const [x, y] of [[20000, 0], [20000, 90000], [0, 0]]) {
    await scrollTo("grid", y, x);
    out.push(`the cell being edited, scrolled to ${x}, ${y}: ${await q(`document.activeElement.closest("td")?.dataset.cell`)} holds ${await q(`document.activeElement.value`)}`);
  }
  await q(`document.activeElement.blur()`);
  out.push(`the table says ${await q(`document.querySelector("#grid table").getAttribute("aria-rowcount")`)} rows and ${await q(`document.querySelector("#grid table").getAttribute("aria-colcount")`)} columns; a cell says column ${await q(`document.querySelector('#grid td[data-cell="0-c5"]').getAttribute("aria-colindex")`)}, its row ${await q(`document.querySelector('#grid td[data-cell="0-c5"]').parentNode.getAttribute("aria-rowindex")`)}`);

  out.push("-- a box that scrolls, with no height: it grows, and the window moves through it");
  await go("/grows");
  out.push(`at the start: ${await look("grows")}; ${(await drawn("grows")) < 60 ? "a few rows drawn" : `${await drawn("grows")} drawn`}`);
  await q(`scrollTo(0, 2000000)`);
  await page.sleep(200);
  out.push(`the window scrolled far: ${(await look("grows")).split(", ").slice(1).join(", ")}; ${(await drawn("grows")) < 60 ? "a few rows drawn" : `${await drawn("grows")} drawn`}`);
  await q(`scrollTo(0, 0)`);

  out.push("-- on a phone, by finger");
  await page.size(390, 844);
  await page.sleep(300);
  await go("/");
  await scrollTo("feed", 0);
  for (let i = 0; i < 5; i++) {
    await page.touch([{ at: "#feed", from: [0, 150], by: [0, -380], ms: 60, steps: 5 }]);
    await page.sleep(500);
  }
  const flung = await q(`document.getElementById("feed").scrollTop`);
  out.push(`five flings up: ${flung > 3000 ? "far down" : `only ${flung}px`}; ${(await look("feed")).split(", ").slice(1).join(", ")}`);
  await shot("phone");
  await page.size(1000, 800);
  return out;
};
