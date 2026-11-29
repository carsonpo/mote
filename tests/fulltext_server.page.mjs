// The page of tests/fulltext_server/app.mote, in a browser, after the direct asking
// (tests/fulltext_server.real.mjs) left its rows: a `live` search follows the writes it
// may see, and a `local model` is searched in the page's own SQLite.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const list = (cls) => q(`[...document.querySelectorAll('.${cls}')].map(e => e.textContent)`);
  const settle = async (id, has) => {
    for (let i = 0; i < 80 && !(await text(id)).includes(has); i++) await page.sleep(50);
    return text(id);
  };
  const write = async (id, value) => {
    await q(`(()=>{const f=document.querySelector('#${id}');f.value=${JSON.stringify(value)};f.dispatchEvent(new Event('input',{bubbles:true}))})()`);
    await page.sleep(60);
  };
  const logged = () => page.events.filter((e) => e.method == "Runtime.exceptionThrown" || (e.method == "Runtime.consoleAPICalled" && e.params.type == "error")).length;

  out.push("-- a live search, on a page nobody is signed in to");
  out.push("fox: " + (await settle("total", "6 found")));
  out.push("the hits, best first, each with its rank and what matched in brackets: " + (await list("hit")).join(" | "));
  // Ada writes beside the page (its open line is still nobody's): once where anyone may read, once in her den.
  await q(`(async()=>{const call=(f,a)=>fetch('/rpc/'+f,{method:'POST',body:JSON.stringify(a)}).then(r=>r.json());await call('auth.signIn',['ada@search.test','password of ada']);const cs=(await call('Channel.find',[{}])).v;window.den=cs.find(c=>c.name=='den').id;window.general=cs.find(c=>c.name=='general').id;await call('Message.add',[{channel:window.den,n:40,text:'A fox for the den only: nougat.'}]);window.fresh=(await call('Message.add',[{channel:window.general,n:41,text:'A fresh fox, for all.'}])).v.id})()`);
  out.push("Ada adds one in the den and one in the open: " + (await settle("total", "7 found")));
  out.push("the first hit now: " + (await list("hit"))[0]);
  out.push("nothing on the page holds the den's word: " + !(await q(`document.body.textContent`)).includes("nougat"));
  await q(`fetch('/rpc/Message.set',{method:'POST',body:JSON.stringify([window.fresh,{text:'A fresh hare, for all.'}])})`);
  out.push("she rewords the open one, and it is found no more: " + (await settle("total", "6 found")));
  await write("q", "hare OR fox");
  out.push("the words change (`hare OR fox`: three words, all wanted): " + (await settle("total", "0 found")));
  await write("q", "hare");
  out.push("hare: " + (await settle("total", "1 found")) + ": " + (await list("hit")).join(" | "));

  out.push("-- a local model, searched in the page's own SQLite; its resource follows the page's writes");
  out.push("nothing kept yet: " + (await settle("draft-count", "0 drafts")));
  for (const words of ["A plan for the garden.", "No such thing here.", "The second PLAN, with a plan inside the plan."]) {
    await write("draft", words);
    await page.click("#keep");
    await page.sleep(120);
  }
  out.push("three kept, two hold the word: " + (await settle("draft-count", "2 drafts")));
  out.push("in the order asked (by their words), each marked: " + (await list("draft")).join(" | "));
  await write("dq", "plan* -garden");
  out.push("another search: " + (await settle("draft-count", "1 drafts")) + ": " + (await list("draft")).join(" | "));
  await write("dq", "plan");
  await settle("draft-count", "2 drafts");
  await page.click("#shelve");
  for (let i = 0; i < 60 && (await list("draft")).length; i++) await page.sleep(50);
  out.push("all are shelved: the search that filters on it gives " + (await list("draft")).length + ", the count of all still " + (await text("draft-count")));
  await page.reload();
  await page.sleep(400);
  out.push("after a reload the index is still there: " + (await settle("draft-count", "2 drafts")));
  out.push("what the page said went wrong: " + JSON.stringify(await text("said")) + "; errors logged: " + logged());
  return out;
};
