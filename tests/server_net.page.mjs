// The page of tests/server_net/app.mote, in a browser.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const press = async (id) => {
    await q(`document.querySelector('#${id}').scrollIntoView({block:'center'})`);
    await page.click(`#${id}`);
    await page.sleep(60);
  };
  const settle = async (id, has) => {
    for (let i = 0; i < 60 && !(await text(id)).includes(has); i++) await page.sleep(50);
    return text(id);
  };
  await page.sleep(300);
  const logged = () => page.events.filter((e) => e.method == "Runtime.exceptionThrown" || (e.method == "Runtime.consoleAPICalled" && e.params.type == "error")).length;

  out.push("-- a failure the back end made on purpose is the page's to read");
  await press("book");
  out.push("nothing typed, and the server fn says fail(\"say when\"): " + (await settle("say", "say when")) + "; errors logged: " + logged());
  await press("when");
  await page.type("nine");
  await press("book");
  out.push("typed nine: " + (await settle("say", "booked for nine")) + "; errors logged: " + logged());
  await q(`(()=>{const f=document.querySelector('#when');f.value='boom';f.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await press("book");
  out.push("a fault in the server fn (it is told only that it failed): " + (await settle("say", "could not")) + "; and that is logged, below");

  out.push("-- an archive built on the back end crosses as bytes, and a picture made small there is shown");
  await press("export");
  out.push("the page unpacked what the server fn packed: " + (await settle("packed", "index.json")));
  out.push("the link to the served file: " + (await q(`document.querySelector('#export-link').getAttribute('href')+' (download '+document.querySelector('#export-link').getAttribute('download')+')'`)));
  await press("thumb");
  for (let i = 0; i < 60 && !(await q(`!!document.querySelector('#face')?.naturalWidth`)); i++) await page.sleep(50);
  out.push("the thumbnail, shown: " + (await q(`(()=>{const f=document.querySelector('#face');return f ? f.naturalWidth+' by '+f.naturalHeight : 'none'})()`)));

  out.push("-- a private field on the open line");
  out.push("this page, with nobody signed in: " + (await text("votes")));
  // Someone signs up and votes, beside the page (its open line is still nobody's).
  await q(`(async()=>{const call=(f,a)=>fetch('/rpc/'+f,{method:'POST',body:JSON.stringify(a)}).then(r=>r.json());await call('auth.signUp',['cy@example.test','a long password']);await call('Member.add',[{name:'cy'}]);const p=await call('Poll.add',[{question:'Tea?'}]);await call('Vote.add',[{poll:p.v.id,choice:5}])})()`);
  out.push("a vote is added, and the line brings it: " + (await settle("votes", "2 votes")));
  await page.reload();
  await page.sleep(400);
  out.push("the page opened again, now that person's own: " + (await settle("votes", "of 1")));
  return out;
};
