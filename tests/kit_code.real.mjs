// The kit's code blocks (kit/code.mote) over `Highlight`, which draws the
// `syntax` battery's tokens: examples/kit/code.mote.
//
//   mote dev examples/kit/code.mote --port 5001 &
//   node tests/real.mjs http://localhost:5001/ tests/kit_code.real.mjs
//
// What the battery makes of each language is tests/syntax's business
// (real_syntax); here it is the element: lines, numbers, marks, wrapping,
// copying, the parts of a block.
export default async (page) => {
  const out = [];
  await page.size(1280, 900);
  const wait = async (js, tries = 80) => {
    for (let i = 0; i < tries && !(await page.eval(js)); i++) await page.sleep(50);
    return page.eval(js);
  };
  await wait(`document.querySelectorAll('#wall pre.hk').length > 20 && document.querySelectorAll('#wall pre.hk span[class^="hk-"]:not(.hk-plain):not(.hk-n)').length > 200`);
  // A block's code as its lines hold it: the numbers and the +/- signs are not part of it.
  await page.eval(`window.__code = p => [...p.querySelectorAll('.hk-l')].map(l => [...l.children].filter(c => !c.matches('.hk-n,.hk-sign')).map(c => c.textContent).join("")).join("\\n"); window.__tint = p => p.querySelectorAll('span[class^="hk-"]:not(.hk-plain):not(.hk-n):not(.hk-sign)').length; 1`);

  // The wall: every language the gallery shows.
  const wall = await page.eval(`[...document.querySelectorAll('#wall [data-lang]')].filter(b => b.querySelector('pre.hk')).map(b => [b.dataset.lang, __tint(b.querySelector('pre.hk')), [...b.querySelectorAll('.hk-l')].some(l => l.textContent.includes("\\n"))])`);
  out.push(`languages on the wall: ${wall.length}; coloured: ${wall.filter((w) => w[1] > 0).length}` + (wall.some((w) => !w[1]) ? ` (plain: ${wall.filter((w) => !w[1]).map((w) => w[0]).join(" ")})` : ""));
  out.push("no line holds a line end: " + !wall.some((w) => w[2]));
  out.push("an unknown language is the text, plain: " + (await page.eval(`(()=>{const p=document.querySelector('#v-plain pre.hk');return __tint(p)+" coloured, "+p.querySelectorAll('.hk-l').length+" lines"})()`)));

  // The element, in the gallery.
  const code = await page.eval(`__code(document.querySelector('#main pre.hk'))`);
  out.push("numbered: " + (await page.eval(`(()=>{const p=document.querySelector('#main pre.hk'),l=p.querySelectorAll('.hk-l'),n=[...p.querySelectorAll('.hk-n')].map(x=>x.textContent);return l.length+" lines, numbers "+n[0]+" to "+n[n.length-1]+", kept out of a selection: "+(getComputedStyle(p.querySelector('.hk-n')).userSelect=="none")})()`)));
  await page.eval(`window.__copied=[];Object.defineProperty(navigator,"clipboard",{configurable:true,value:{writeText:t=>{__copied.push(t);return Promise.resolve()}}});1`);
  await page.click("#main button[aria-label=Copy]");
  await page.sleep(100);
  out.push("the copy button copies the code, without the numbers: " + ((await page.eval(`__copied[0]`)).trimEnd() === code.trimEnd()) + "; it says " + (await page.eval(`document.querySelector('#main button').getAttribute('aria-label')+", icons "+document.querySelectorAll('#main button svg').length`)));
  await page.sleep(2200);
  out.push("  two seconds later: " + (await page.eval(`document.querySelector('#main button').getAttribute('aria-label')`)));

  // Attributes change it.
  const h0 = await page.eval(`document.querySelector('#main pre.hk').offsetHeight`);
  await page.eval(`document.querySelector('#numbers input').click()`);
  await page.sleep(150);
  out.push("line numbers off: " + (await page.eval(`(()=>{const p=document.querySelector('#main pre.hk');return p.querySelectorAll('.hk-l').length+" lines, "+p.querySelectorAll('.hk-n').length+" numbers"})()`)) + ", the same height: " + ((await page.eval(`document.querySelector('#main pre.hk').offsetHeight`)) === h0));
  await page.eval(`(()=>{const s=(document.querySelector('#lang select') ?? document.querySelector('select#lang'));s.value="python";s.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await wait(`document.querySelector('#main pre.hk').dataset.lang=="python" && __tint(document.querySelector('#main pre.hk')) > 3`);
  out.push("another language: " + (await page.eval(`(()=>{const p=document.querySelector('#main pre.hk');return __code(p).slice(0,16)+"… keywords "+(p.querySelectorAll('.hk-keyword').length>2)+", title "+document.querySelector('#main').textContent.slice(0,13)})()`)));
  await page.eval(`document.querySelector('#wrapped input').click()`);
  await page.sleep(150);
  out.push("wrap: " + (await page.eval(`(()=>{const c=getComputedStyle(document.querySelector('#main pre.hk'));return c.whiteSpaceCollapse+"/"+c.textWrapMode})()`)));
  out.push("long lines: one block scrolls sideways (" + (await page.eval(`(()=>{const p=document.querySelector('#scrolls pre.hk');return p.scrollWidth>p.clientWidth+50})()`)) + "), the other wraps (" + (await page.eval(`(()=>{const p=document.querySelector('#wraps pre.hk'),q=document.querySelector('#scrolls pre.hk');return p.scrollWidth<=p.clientWidth+1&&p.offsetHeight>q.offsetHeight})()`)) + ")");
  out.push("monospace: " + (await page.eval(`/mono|Menlo|Consolas/i.test(getComputedStyle(document.querySelector('#main pre.hk')).fontFamily)`)));
  out.push("plain and coloured are the same size: " + (await page.eval(`(()=>{const a=document.querySelector('#v-plain pre.hk'),b=document.querySelector('#v-coloured pre.hk');return a.getBoundingClientRect().height==b.getBoundingClientRect().height&&a.scrollWidth==b.scrollWidth})()`)) + "; coloured has colours: " + (await page.eval(`__tint(document.querySelector('#v-coloured pre.hk')) > 5`)));

  // Marks and the first line's number.
  out.push("marks: " + (await page.eval(`(()=>{const l=[...document.querySelectorAll('#marked .hk-l')];const n=k=>l.filter(x=>x.dataset.mark==k).map(x=>x.querySelector('.hk-n').textContent).join(",");const s=k=>[...new Set(l.filter(x=>x.dataset.mark==k).map(x=>x.querySelector('.hk-sign')?.textContent??"none"))].join("");return "counting from "+l[0].querySelector('.hk-n').textContent+", removed "+n("removed")+" "+s("removed")+", added "+n("added")+" "+s("added")+", highlighted "+n("highlighted")+" "+s("highlighted")+", tinted "+(getComputedStyle(l.find(x=>x.dataset.mark=="added")).backgroundColor!="rgba(0, 0, 0, 0)")})()`)));
  out.push("marks without numbers: " + (await page.eval(`(()=>{const p=document.querySelector('#signs pre.hk'),l=[...p.querySelectorAll('.hk-l')];return l.filter(x=>x.dataset.mark=="removed").length+" removed, "+l.filter(x=>x.dataset.mark=="added").length+" added, numbers "+p.querySelectorAll('.hk-n').length+", signs in the code: "+/^[+-]/m.test(__code(p))})()`)));
  out.push("a diff: " + (await page.eval(`(()=>{const p=document.querySelector('#diff pre.hk');return p.querySelectorAll('.hk-inserted').length+" inserted, "+p.querySelectorAll('.hk-deleted').length+" deleted"})()`)));

  // The kit's parts.
  out.push("variants: " + (await page.eval(`["v-default","v-destructive","v-sm"].map(i=>{const b=document.getElementById(i),c=getComputedStyle(b);return b.dataset.variant+"/"+b.dataset.size+" "+getComputedStyle(b.querySelector('pre')).fontSize+(c.borderTopColor==getComputedStyle(document.getElementById("v-default")).borderTopColor?"":" red border")}).join(", ")`)));
  out.push("one line, no title: the language is the header (" + (await page.eval(`document.querySelector('#v-language').firstElementChild.textContent.trim()`)) + "); neither: no header, a copy button over the code (" + (await page.eval(`(()=>{const b=document.querySelector('#v-bare');return b.querySelectorAll('button').length+" button, "+getComputedStyle(b.querySelector('button')).position})()`)) + ")");
  out.push("the language selector lists the languages: " + (await page.eval(`(()=>{const s=document.querySelector('#picker select');return s.options.length+", chosen "+s.value})()`)) + "; with options: " + (await page.eval(`[...document.querySelector('#lines-by-hand select').options].map(o=>o.value).join(" ")`)));
  await page.eval(`(()=>{const s=document.querySelector('#picker select');s.value="rust";s.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await wait(`document.querySelector('#parts pre.hk[tabindex]').dataset.lang=="rust" && __tint(document.querySelector('#parts pre.hk[tabindex]')) > 3`);
  out.push("  choosing rust: " + (await page.eval(`(()=>{const b=document.querySelector('#parts'),p=b.querySelector('pre.hk[tabindex]');return __code(p).slice(0,8)+"… keywords "+(p.querySelectorAll('.hk-keyword').length>1)+", "+document.querySelector('#lines').textContent})()`)));
  await page.eval(`__copied.length=0;document.querySelector('#copy').scrollIntoView({block:"center"})`);
  await page.sleep(100);
  await page.click("#copy");
  await page.sleep(100);
  out.push("  its copy button copies that: " + (await page.eval(`__copied[0].trimEnd()===__code(document.querySelector('#parts pre.hk[tabindex]')).trimEnd()`)));
  out.push("lines by hand: " + (await page.eval(`[...document.querySelectorAll('#lines-by-hand [data-variant]')].slice(1).map(l=>l.dataset.variant+(l.querySelector('.hk-keyword,.hk-string,.hk-number,.hk-function')?"*":"")).join(" ")`)) + " (* coloured)");
  out.push("a copy button with a label and text: " + (await page.eval(`(()=>{const b=document.querySelector('#failed button');return b.getAttribute('aria-label')+" / "+b.textContent.trim()})()`)));
  await page.eval(`document.querySelector('#parts pre.hk[tabindex]').focus()`);
  out.push("the code can be scrolled by keyboard (it takes focus): " + (await page.eval(`document.activeElement==document.querySelector('#parts pre.hk[tabindex]')`)));

  // Dark.
  const light = await page.eval(`getComputedStyle(document.querySelector('#v-coloured .hk-keyword')).color`);
  await page.eval(`document.querySelector('#scheme').click()`);
  await page.sleep(150);
  const dark = await page.eval(`getComputedStyle(document.querySelector('#v-coloured .hk-keyword')).color`);
  out.push(`keywords: ${light} in light, ${dark} in dark`);
  await page.eval(`document.querySelector('#scheme').click()`);
  await page.size(390, 800);
  await page.sleep(150);
  out.push("at phone width nothing is wider than the window: " + (await page.eval(`document.documentElement.scrollWidth <= innerWidth`)));
  return out;
};
