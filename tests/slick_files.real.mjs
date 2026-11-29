// Slick (examples/slick): files, against its own Bun back end. The page is
// Ada, who owns the workspace. Four more are this script, each with a session
// of their own: Grace (a member), Mel (a member, let into a private channel
// and then removed from it), Hedy (a guest, limited to one channel) and Zed
// (who has an account and is never let in). A file is 400 KB at most here
// (SLICK_MAX_FILE), so the cap is met with small files.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
const fixture = (name) => readFileSync(join(dirname(fileURLToPath(import.meta.url)), "fixtures", "mp4", name));

export default async (page) => {
  const out = [];
  try { await run(page, out); } catch (e) { out.push("THREW: " + String(e.message).split("\n")[0]); }
  // What is refused on purpose here (a file over the cap, a full store) is also written to the console by the
  // page; and store.mote's heartbeat now and then says "I am here" twice at once. Neither is a fault.
  const meant = ["workspace and user is taken", "storage is full", "at most", "is empty"];
  for (let i = page.events.length - 1; i >= 0; i--) if (page.events[i].method === "Runtime.consoleAPICalled" && meant.some((m) => JSON.stringify(page.events[i].params.args).includes(m))) page.events.splice(i, 1);
  return out;
};

const run = async (page, out) => {
  const q = (js) => page.eval(js);
  const wait = async (js, n = 200) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(50); const ok = await q(js); if (!ok) out.push("   (waited in vain for: " + js.slice(0, 140) + ")"); return ok; };
  const has = (sel) => q(`!!document.querySelector(${JSON.stringify(sel)})`);
  const click = async (sel) => { if (!(await has(sel))) { out.push("   (nothing to press at " + sel + ")"); return; } const free = await q(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});e.scrollIntoView({block:'center'});const r=e.getBoundingClientRect();const at=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);return !!at&&(e.contains(at)||at.contains(e))})()`); if (free) await page.click(sel); else await q(`document.querySelector(${JSON.stringify(sel)}).click()`); await page.sleep(90); };
  const press = async (js) => { await q(`(${js}).click()`); await page.sleep(140); };
  const fill = async (sel, v) => { await q(`(()=>{const e=document.querySelector(${JSON.stringify(sel)});e.focus();e.value=${JSON.stringify(v)};e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}))})()`); await page.sleep(70); };
  const txt = (sel) => q(`(document.querySelector(${JSON.stringify(sel)})?.innerText ?? '(none)').replace(/\\s+/g,' ').trim()`);
  const count = (sel) => q(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
  const list = (sel, how = "e=>e.innerText.replace(/\\s+/g,' ').trim()") => q(`[...document.querySelectorAll(${JSON.stringify(sel)})].map(${how}).join(', ')`);
  const at = async (hash) => { await q(`location.hash = ${JSON.stringify(hash)}`); await page.sleep(350); };
  const shot = async (name) => { if (process.env.SHOT) await page.shot(process.env.SHOT + name + ".png"); };
  const menu = async (label) => { await press(`[...document.querySelectorAll('[role=menuitem], [popover] button')].filter(b=>b.closest(':popover-open')).find(b=>b.innerText.trim().startsWith(${JSON.stringify(label)}))`); };
  const base = await q(`location.origin`);
  // A person who is not the page: a cookie of their own, the back end's calls, and files by their address.
  const person = () => {
    let cookie = "";
    const call = async (name, args) => { const r = await fetch(base + "/rpc/" + name, { method: "POST", headers: { "content-type": "application/json", cookie }, body: JSON.stringify(args) }); const c = r.headers.get("set-cookie"); if (c) cookie = c.split(";")[0]; const j = await r.json(); return j.e !== undefined ? { e: j.e } : j.v; };
    call.get = (path, headers = {}) => fetch(base + path, { headers: { cookie, ...headers }, redirect: "manual" });
    call.send = async (name, bytes) => { const r = await fetch(base + "/file?name=" + encodeURIComponent(name), { method: "POST", headers: { cookie }, body: bytes }); const j = await r.json().catch(() => ({})); return j.v ?? { e: j.e ?? r.status }; };
    // Sends a file and puts it in a conversation, as a page does; with `say`, in a message.
    call.file = async (ws, channel, name, bytes, say) => { const f = await call.send(name, bytes); if (f.e) return f; const u = await call("Upload.add", [{ workspace: ws, channel, name, file: f }]); if (u.e || say === undefined) return u; const m = await call("Message.add", [{ workspace: ws, channel, kind: "file", text: say, files: [u.id] }]); return m.e ? m : { ...u, message: m.id }; };
    return call;
  };
  const grace = person(), mel = person(), hedy = person(), zed = person(), ada2 = person();
  const names = (rows) => (rows.e ? "refused: " + rows.e : rows.map((r) => r.name).join(", ") || "(nothing)");
  const status = async (who, path, headers) => (await who.get(path, headers)).status;
  // Files made in the page and let go over an element, as a person's would be.
  const picture = (name, colour, w, h) => `(async()=>{const c=document.createElement('canvas');c.width=${w};c.height=${h};const g=c.getContext('2d');g.fillStyle=${JSON.stringify(colour)};g.fillRect(0,0,${w},${h});g.fillStyle='#fff';g.beginPath();g.arc(${w}/2,${h}/2,${Math.min(w, h)}/3,0,7);g.fill();const b=await new Promise(r=>c.toBlob(r,'image/png'));return new File([b],${JSON.stringify(name)},{type:'image/png'})})()`;
  const bytesFile = (name, type, bytes) => `Promise.resolve(new File([new Uint8Array(${JSON.stringify([...bytes])})],${JSON.stringify(name)},{type:${JSON.stringify(type)}}))`;
  const textFile = (name, text, type = "text/plain") => `Promise.resolve(new File([${JSON.stringify(text)}],${JSON.stringify(name)},{type:${JSON.stringify(type)}}))`;
  const drop = async (sel, ...files) => { await q(`(async()=>{const dt=new DataTransfer();for(const f of [${files.join(",")}])dt.items.add(await f);document.querySelector(${JSON.stringify(sel)}).dispatchEvent(new DragEvent('drop',{dataTransfer:dt,bubbles:true,cancelable:true}))})()`); await page.sleep(250); };
  const tray = () => q(`(()=>{const t=document.querySelector('#files-zone .tray');return t?[...t.querySelectorAll('.pend')].map(p=>p.dataset.name+' '+p.dataset.state).join(', ')+' | '+t.querySelector('.tray-say').innerText:'(no tray)'})()`);
  const settled = () => wait(`(()=>{const t=document.querySelector('#files-zone .tray');return !!t&&t.dataset.busy=='no'})()`, 400);
  const lastMsg = () => q(`[...document.querySelectorAll('#stream .msg')].at(-1)`);
  const gif = [0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 1, 0, 1, 0, 0x80, 0, 0, 0xff, 0, 0, 0, 0, 0xff, 0x21, 0xff, 0x0b, 0x4e, 0x45, 0x54, 0x53, 0x43, 0x41, 0x50, 0x45, 0x32, 0x2e, 0x30, 3, 1, 0, 0, 0, 0x21, 0xf9, 4, 0, 10, 0, 0, 0, 0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0, 0x21, 0xf9, 4, 0, 10, 0, 0, 0, 0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x4c, 1, 0, 0x3b];
  const pdf = "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";
  const rust = "// The hull's length at the waterline.\nfn waterline(length: f64, rake: f64) -> f64 {\n    length - 2.0 * rake\n}\n\nfn main() {\n    println!(\"{}\", waterline(4.9, 0.31));\n}\n" + Array.from({ length: 30 }, (_, i) => `// line ${i + 10}`).join("\n") + "\n";

  await page.size(1280, 800);
  await wait(`!!document.querySelector('#door')`);
  // ---- 1. A workspace, its people, a private channel.
  await click('#tab-up');
  await fill('#fullname', 'Ada Lovelace'); await fill('#email', 'ada@work.example'); await fill('#password', 'correct horse battery'); await click('#signup');
  await wait(`!!document.querySelector('#lobby')`);
  await fill('#space-name', 'Shop Floor Co'); await click('#space-create');
  await wait(`document.querySelector('#room')?.innerText.trim()=='general' && document.querySelector('#stream')?.dataset.for != ''`);
  await ada2("auth.signIn", ["ada@work.example", "correct horse battery"]);
  const ws = (await ada2("Workspace.find", [{}]))[0].id;
  const adaId = (await ada2("auth.me", [])).id;
  const general = (await ada2("Channel.one", [{ workspace: ws, name: "general" }])).id;
  const random = (await ada2("Channel.one", [{ workspace: ws, name: "random" }])).id;
  const join = async (who, mailTo, pw, name, role = "member", chans = []) => {
    const id = (await who("auth.signUp", [mailTo, pw])).id;
    await who("Account.add", [{ email: mailTo, name }]);
    const c = role == "guest" ? await ada2("inviteAs", [ws, "guest", "", chans, 7]) : await ada2("createInvite", [ws, "member", ""]);
    await who("joinInvite", [c, name]);
    return id;
  };
  const graceId = await join(grace, "grace@work.example", "battery staple", "Grace Hopper");
  const melId = await join(mel, "mel@work.example", "tin whistle 9", "Mel Blanc");
  const hedyId = await join(hedy, "hedy@partner.example", "frequency hop", "Hedy Lamarr", "guest", [random]);
  await zed("auth.signUp", ["zed@elsewhere.example", "tr0ub4dor&3"]);
  await zed("Account.add", [{ email: "zed@elsewhere.example", name: "Zed" }]);
  await zed("createWorkspace", ["Elsewhere", "Zed"]);
  const plans = (await ada2("Channel.add", [{ workspace: ws, name: "plans", private: true }])).id;
  await ada2("ChannelMember.add", [{ workspace: ws, channel: plans, user: graceId }]);
  const melSeat = (await ada2("ChannelMember.add", [{ workspace: ws, channel: plans, user: melId }])).id;
  await grace("ChannelMember.add", [{ workspace: ws, channel: random, user: graceId }]);
  out.push("1. a workspace of four (" + (await ada2("Member.find", [{ workspace: ws }])).map((m) => m.role).sort().join(", ") + "), and an outsider; #plans is private (Ada, Grace, Mel); the guest sees: " + names(await hedy("Channel.find", [{ workspace: ws }])));
  await wait(`!!document.querySelector('#attach') && !!document.querySelector('#voice-open')`);
  out.push("   the composer has a paperclip and a microphone of its own: " + await has('#attach') + ", " + await has('#voice-open') + "; a file may be " + (await ada2("storageOf", [ws])).cap + " bytes at most here");

  // ---- 2. Two pictures let go over the conversation; sent with words, in one message.
  await q(`document.dispatchEvent(new DragEvent('dragover',{bubbles:true,cancelable:true,dataTransfer:(()=>{const d=new DataTransfer();d.items.add(new File(['x'],'x.txt'));return d})()}))`);
  await wait(`!!document.querySelector('#drop-overlay')`, 40);
  out.push("2. a file held over the window: the overlay says \"" + await txt('#drop-overlay') + "\"");
  await drop('#files-zone', picture("hull-31.png", "#0e8a78", 640, 400), picture("stern.png", "#d9562b", 300, 500));
  await wait(`document.querySelectorAll('#files-zone .pend').length == 2`);
  await settled();
  out.push("   two pictures dropped: " + await tray() + "; small pictures of them in the tray: " + await count('#files-zone .pend-thumb') + "; the overlay is gone: " + !(await has('#drop-overlay')));
  await shot("files-tray");
  const before = await count('#stream .msg');
  await click('#composer .draft'); await page.type("Hull 31, before and after"); await page.key("Enter");
  await wait(`document.querySelectorAll('#stream .msg').length == ${before + 1} && document.querySelectorAll('#stream .msg-files .file-image').length == 2`);
  out.push("   Enter in the composer sends them with the words: \"" + await txt('#stream .msg:last-child .msg-text') + "\" with " + await count('#stream .msg:last-child .file-grid .file-image') + " pictures in a grid; the tray is gone: " + !(await has('#files-zone .tray')) + "; the draft is empty: " + (await q(`document.querySelector('#composer .draft').value`) == ""));
  const two = await ada2("Upload.find", [{ channel: general }, { order: "at" }]);
  out.push("   their rows: " + two.map((u) => `${u.name} ${u.type} ${u.width}×${u.height} thumb ${u.thumb.slice(0, 22)}… (${u.thumb.length < 12000 ? "under 12 KB" : u.thumb.length}) in a message: ${!!u.message}`).join("; ") + "; the message is kind " + (await ada2("Message.get", [two[0].message])).kind);

  // ---- 3. A picture pasted into the composer's own field; sent with no words.
  await click('#composer .draft');
  await q(`(async()=>{const f=await ${picture("image.png", "#3867d6", 800, 300)};const dt=new DataTransfer();dt.items.add(f);document.querySelector('#composer .draft').dispatchEvent(new ClipboardEvent('paste',{clipboardData:dt,bubbles:true,cancelable:true}))})()`);
  await wait(`document.querySelectorAll('#files-zone .pend').length == 1`);
  await settled();
  out.push("3. a picture pasted into the composer: " + (await tray()).replace(/pasted-[\d.T-]+/, "pasted-STAMP"));
  await click('#files-zone .tray-send');
  await wait(`document.querySelectorAll('#stream .msg-files').length == 2`);
  const box = await q(`(()=>{const b=[...document.querySelectorAll('#stream .msg-files')].at(-1).querySelector('.file-image');const r=b.getBoundingClientRect();return Math.round(r.width)+'×'+Math.round(r.height)+' for '+b.dataset.w+'×'+b.dataset.h})()`);
  await wait(`[...document.querySelectorAll('#stream .msg-files')].at(-1).querySelector('img')?.naturalWidth > 0`);
  out.push("   sent with no words by the tray's button; its box is its own shape before it loads: " + box + " (the same once loaded: " + (await q(`(()=>{const b=[...document.querySelectorAll('#stream .msg-files')].at(-1).querySelector('.file-image');const r=b.getBoundingClientRect();return Math.round(r.width)+'×'+Math.round(r.height)})()`) == box.split(" for ")[0]) + ")");
  await shot("files-message");

  // ---- 4. Every other kind at once: a moving GIF, code, a PDF, an archive, and three that are not what they seem.
  const zip = [0x50, 0x4b, 5, 6, ...Array(18).fill(0)];
  await drop('#files-zone', bytesFile("wave.gif", "image/gif", gif), textFile("waterline.rs", rust), textFile("price-list.pdf", pdf, "application/pdf"), bytesFile("patterns.zip", "application/zip", zip),
    textFile("notes.html", "<script>parent.document.title='pwned'</script><h1>hello</h1>", "image/png"), textFile("mark.svg", '<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><circle r="9"/></svg>', "image/svg+xml"), textFile("../../etc/pass:wd?.txt", "root:x:0:0\n"));
  await wait(`document.querySelectorAll('#files-zone .pend').length == 7`);
  await settled();
  out.push("4. seven more dropped at once: " + await tray());
  await click('#composer .draft'); await page.type("the lot"); await click('#composer .send');
  await wait(`document.querySelectorAll('#stream .msg-files').length == 3 && [...document.querySelectorAll('#stream .msg-files')].at(-1).dataset.n == '7'`);
  await page.sleep(500);
  const lot = `[...document.querySelectorAll('#stream .msg-files')].at(-1)`;
  out.push("   the composer's own send button sends them with its words; in the message: " + await q(`[...${lot}.children].map(e=>e.className.split(' ').find(c=>c.startsWith('file-'))+' '+(e.dataset.name??'')+(e.querySelector('.gif-mark')?' (marked GIF)':'')).join(', ')`));
  const rows = await ada2("Upload.find", [{ channel: general }, { order: "at" }]);
  const row = (n) => rows.find((u) => u.name == n);
  out.push("   what the back end made of them: " + rows.slice(3).map((u) => `${u.name} is ${u.type}`).join("; "));
  await wait(`!!${lot}.querySelector('.file-text[data-name="waterline.rs"] pre')`);
  out.push("   the code's first lines are shown, coloured: \"" + await q(`${lot}.querySelector('.file-text[data-name="waterline.rs"] .file-head').innerText.split('\\n').slice(0,2).join(' / ')`) + "\" (" + await q(`${lot}.querySelector('.file-text[data-name="waterline.rs"] .file-head').innerText.trim().split('\\n').length`) + " lines of " + rust.split("\n").length + ", " + (await q(`${lot}.querySelectorAll('.file-text[data-name="waterline.rs"] pre span[style], .file-text[data-name="waterline.rs"] pre span[class]').length`) > 3 ? "in colours" : "plain") + ")");
  const heads = async (who, u) => { const r = await who.get(u.file.url); return `${r.status} ${r.headers.get("content-type")} · ${(r.headers.get("content-disposition") ?? "").split(";")[0]} · ${r.headers.get("content-security-policy") ?? "no policy"} · ${r.headers.get("x-content-type-options")}`; };
  out.push("   the page said notes.html was a PNG; it is served as: " + await heads(ada2, row("notes.html")));
  out.push("   mark.svg: " + await heads(ada2, row("mark.svg")));
  out.push("   hull-31.png: " + await heads(ada2, row("hull-31.png")));
  out.push("   a name with a path in it is kept as \"" + rows.at(-1).name + "\", at " + rows.at(-1).file.url.replace(/Upload\/[^/]+/, "Upload/ID"));
  const piece = await ada2.get(row("waterline.rs").file.url, { Range: "bytes=3-19" });
  out.push("   a piece of a file may be asked for: " + piece.status + " " + piece.headers.get("content-range").replace(/\/\d+/, "/SIZE") + " \"" + await piece.text() + "\"; past its end: " + (await ada2.get(row("waterline.rs").file.url, { Range: "bytes=99999-" })).status);
  await shot("files-kinds");

  // A film and a sound (tests/fixtures/mp4): measured in the page, played from the file's address.
  await drop('#files-zone', bytesFile("launch-day.mp4", "video/mp4", fixture("plain.mp4")), bytesFile("bell.wav", "audio/wav", fixture("tone.wav")));
  await wait(`document.querySelectorAll('#files-zone .pend').length == 2`);
  await settled();
  const tiles = await q(`[...document.querySelectorAll('#files-zone .pend')].map(p=>p.dataset.name+(p.querySelector('.pend-thumb')?' (a frame of it)':'')+': '+p.querySelector('.pend-size').innerText.replace(/[\d.]+ KB/,'N KB')).join(', ')`);
  await click('#files-zone .tray-send');
  await wait(`!!document.querySelector('#stream .file-video video') && !!document.querySelector('#stream .file-audio audio')`);
  const film = (await ada2("Upload.find", [{ channel: general, name: "launch-day.mp4" }]))[0], bell = (await ada2("Upload.find", [{ channel: general, name: "bell.wav" }]))[0];
  out.push("   a film and a sound, in the tray: " + tiles + "; kept as " + film.type + " " + film.width + "×" + film.height + ", " + (film.length > 0 ? "its length known" : "no length") + ", a poster: " + film.thumb.startsWith("data:image/jpeg") + "; " + bell.type + ", " + (bell.length > 0 ? "its length known" : "no length"));
  out.push("   in the message: a player with its poster (" + await q(`document.querySelector('#stream .file-video video').poster.startsWith('data:image/jpeg')`) + ") in a box of the film's shape (" + await q(`(()=>{const r=document.querySelector('#stream .file-video video').parentElement.getBoundingClientRect();return Math.abs(r.width/r.height-${film.width}/${film.height})<0.02})()`) + "), and one for the sound; the film is fetched in pieces: " + (await ada2.get(film.file.url, { Range: "bytes=0-99" })).status + " " + (await ada2.get(film.file.url, { Range: "bytes=0-99" })).headers.get("content-range").replace(/\/\d+/, "/SIZE"));

  // ---- 5. Too large, empty, and a workspace that is full.
  await drop('#files-zone', bytesFile("film.mov", "video/quicktime", new Uint8Array(500000)), bytesFile("nothing.txt", "text/plain", []));
  await wait(`document.querySelectorAll('#files-zone .pend[data-state=failed]').length == 2`);
  out.push("5. a file over the cap and an empty one: " + await list('#files-zone .tray-why-line') + "; the send button is off: " + await q(`document.querySelector('#files-zone .tray-send').disabled`));
  await click('#files-zone .tray-clear');
  const big = await grace.send("big.bin", new Uint8Array(500000));
  out.push("   the same sent to the back end directly, by Grace: the file store takes it (" + big.size + " bytes), the row is refused: " + (await grace("Upload.add", [{ workspace: ws, channel: general, name: "big.bin", file: big }])).e + "; an empty one: " + (await grace("Upload.add", [{ workspace: ws, channel: general, name: "e.txt", file: await grace.send("e.txt", new Uint8Array(0)) }])).e);
  out.push("   the limit: Grace (a member) changing it: " + (await grace("setStorageLimit", [ws, 1048576])).e + "; Ada (the owner) to 1 MB: " + await ada2("setStorageLimit", [ws, 1048576]));
  for (const n of [1, 2, 3]) await grace.file(ws, general, `scan-${n}.tif`, new Uint8Array(300000).fill(n), n == 1 ? "three scans" : undefined);
  await drop('#files-zone', bytesFile("drawing.tif", "image/tiff", new Uint8Array(200000).fill(7)));
  await wait(`document.querySelectorAll('#files-zone .pend[data-state=failed]').length == 1`);
  out.push("   with 900 KB of scans kept, one more of 195 KB: " + (await txt('#files-zone .tray-why-line')).replace(/\d+ KB of/, "N KB of") + " [" + await list('#files-zone .pend-retry') + "]");
  await at('#/shop-floor-co/files');
  await wait(`!!document.querySelector('#storage')`);
  out.push("   Files, for an admin: \"" + (await txt('#storage-say')).replace(/\d+ KB/, "N KB") + "\"; " + await txt('#storage-warn'));
  await shot("files-storage");
  await click('#storage-limit'); await press(`[...document.querySelectorAll('.storage-pick')].find(b=>b.dataset.bytes=='104857600')`);
  await wait(`document.querySelector('#storage').dataset.limit == '104857600'`);
  out.push("   the limit raised to " + (await txt('#storage-say')).split(" of ")[1] + " from its menu; the warning is gone: " + !(await has('#storage-warn')));
  await at('#/shop-floor-co/c/general');
  await wait(`!!document.querySelector('#files-zone .pend-retry')`);
  await click('#files-zone .pend-retry');
  await settled();
  out.push("   back in the conversation the file is still waiting; Retry: " + await tray());
  await click('#files-zone .tray-send');
  await wait(`!document.querySelector('#files-zone .tray')`);

  // ---- 6. The lightbox.
  await press(`document.querySelector('#stream .file-image[data-name="hull-31.png"]')`);
  await wait(`document.querySelector('#lightbox')?.open && !!document.querySelector('#lb-count')`);
  out.push("6. a picture pressed: " + await txt('#lb-name') + ", " + await txt('#lb-count') + " (" + (await txt('#lb-meta')).replace(/· .*? · 640/, "· WHEN · 640") + ")");
  await page.key("ArrowRight");
  const second = await txt('#lb-name');
  await page.key("ArrowLeft"); await page.key("ArrowLeft");
  out.push("   → " + second + "; ← ← wraps to " + await txt('#lb-name') + " (" + await txt('#lb-count') + ")");
  await click('#lb-next');
  await page.key("+");
  const zoomed = await txt('#lb-zoom');
  const stage = await q(`(()=>{const r=document.querySelector('#lb-stage').getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()`);
  await page.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: stage.x + 100, y: stage.y, deltaX: 0, deltaY: -120 });
  await page.sleep(150);
  const wheeled = await txt('#lb-zoom');
  const where = () => q(`getComputedStyle(document.querySelector('#lb-image')).translate`);
  const was = await where();
  await page.send("Input.dispatchMouseEvent", { type: "mousePressed", x: stage.x, y: stage.y, button: "left", clickCount: 1 });
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: stage.x + 60, y: stage.y + 30, button: "left" });
  await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: stage.x + 60, y: stage.y + 30, button: "left", clickCount: 1 });
  await page.sleep(150);
  const moved = await where();
  await page.key("0");
  await page.sleep(300);
  out.push("   on " + await txt('#lb-name') + ": + zooms to " + zoomed + ", the wheel to " + wheeled + "; a drag moves it (" + (was != moved) + "); 0 puts it back: " + await txt('#lb-zoom') + " at " + await where());
  out.push("   download: " + (await q(`document.querySelector('#lb-download').getAttribute('href')`)).replace(/Upload\/[^/]+/, "Upload/ID") + "; the original opens in a new tab: " + await q(`document.querySelector('#lb-original').target`));
  await shot("files-lightbox");
  await page.key("Escape");
  await wait(`!document.querySelector('#lightbox')?.open`);
  out.push("   Escape closes it: " + !(await q(`document.querySelector('#lightbox').open`)));

  // ---- 7. A voice clip. (No microphone here: the browser is given a tone to hand over as one.)
  await q(`(()=>{const ctx=new AudioContext();const o=ctx.createOscillator();const g=ctx.createGain();g.gain.value=0.5;o.connect(g);o.start();navigator.mediaDevices.getUserMedia=async()=>{await ctx.resume();const d=ctx.createMediaStreamDestination();g.connect(d);return d.stream}})()`);
  await click('#voice-open');
  await wait(`document.querySelector('#files-zone .voice-bar')?.dataset.state == 'recording'`);
  await page.sleep(900);
  const loud = await q(`+document.querySelector('.voice-meter').dataset.level`);
  const bars = await count('.voice-meter > *');
  await click('.voice-pause');
  const heldAt = await txt('.voice-time');
  await page.sleep(400);
  out.push("7. recording: the meter moves (" + (loud > 5) + ", " + (bars > 5 ? "bars of the last seconds" : bars + " bars") + "); paused it says \"" + await txt('.voice-say') + "\" and the clock stands still: " + (heldAt == await txt('.voice-time')));
  await click('.voice-pause');
  await page.sleep(500);
  await click('.voice-send');
  await wait(`!!document.querySelector('#stream .voice-clip')`, 300);
  const clip = (await ada2("Upload.find", [{ channel: general }, { order: "at" }])).at(-1);
  out.push("   sent: " + clip.name.replace(/[\d.-]+(?=\.weba)/, "-STAMP") + ", " + clip.type + ", " + (clip.length > 1 && clip.length < 2.5 ? "a second or two" : clip.length + " s") + " long, its loudness kept as " + clip.peaks.length + " digits (" + (/[5-9]/.test(clip.peaks) ? "not silence" : "silence") + "); in the message a waveform of " + await q(`document.querySelector('#stream .voice-clip').dataset.bars`) + " bars, " + (await txt('#stream .voice-clip .voice-length')).replace(/0:0\d/, "0:0N"));
  await click('#stream .voice-clip .voice-play');
  await wait(`document.querySelector('#stream .voice-clip').dataset.playing == 'yes' && document.querySelector('#stream .voice-clip .voice-length').innerText.includes('/')`, 100);
  await page.sleep(500);
  const playing = await txt('#stream .voice-clip .voice-length');
  await click('#stream .voice-clip .voice-play');
  out.push("   pressed, it plays: \"" + playing.replace(/0:0\d/g, "0:0N") + "\"; pressed again it stops: " + (await q(`document.querySelector('#stream .voice-clip').dataset.playing`) == "no") + "; the sound is fetched in pieces: " + (await ada2.get(clip.file.url, { Range: "bytes=0-99" })).status);
  await click('#voice-open');
  await wait(`document.querySelector('#files-zone .voice-bar')?.dataset.state == 'recording'`);
  const clips = await count('#stream .voice-clip');
  await click('.voice-cancel');
  await page.sleep(500);
  out.push("   a second one, cancelled: the bar is gone (" + !(await has('.voice-bar')) + "), nothing is sent (" + (await count('#stream .voice-clip') == clips) + ")");
  await shot("files-voice");

  // ---- 8. A preview of each kind.
  const openCard = async (name) => { await press(`[...document.querySelectorAll('#stream [data-name=${JSON.stringify(name)}] .file-name')].at(-1)`); await wait(`!!document.querySelector('#preview')`); await page.sleep(250); };
  const shut = async () => { await page.key("Escape"); await wait(`!document.querySelector('#preview')`); };
  await openCard("waterline.rs");
  await wait(`!!document.querySelector('#preview-text pre')`);
  out.push("8. the code opened: the whole of it, to its last line (" + await q(`document.querySelector('#preview-text').innerText.includes('// line 39')`) + "), numbered (" + (await txt('#preview .file-facts')).replace(/Ada Lovelace .*? in/, "Ada Lovelace WHEN in") + ")");
  await shot("files-preview-text");
  await shut();
  await openCard("price-list.pdf");
  out.push("   the PDF: in the browser's own reader, from " + (await q(`document.querySelector('#preview-pdf').getAttribute('src')`)).replace(/Upload\/[^/]+/, "Upload/ID"));
  await shut();
  await openCard("patterns.zip");
  out.push("   the archive: \"" + await q(`document.querySelector('#preview [data-kind], #preview').innerText.split('\\n').filter(l=>l.includes('preview')||l.includes('download')).join(' ')`) + "\" [" + await list('#preview button') + "]");
  await shut();

  // ---- 9. The conversation's Files tab.
  await click('#details-open'); await press(`document.querySelector('.details-tab[data-tab=files]')`);
  await wait(`!!document.querySelector('#chan-files-count')`);
  out.push("9. #general's Files tab: " + await txt('#chan-files-count') + "; the newest first: " + (await list('#chan-files .file-line-name')).split(", ").slice(0, 3).join(", ").replace(/voice-clip[\d.-]+/, "voice-clip-STAMP") + " …; " + await txt('#chan-files-more'));
  await fill('#chan-files-q', 'HULL');
  await wait(`document.querySelectorAll('#chan-files .file-line').length == 1`);
  out.push("   \"HULL\": " + await list('#chan-files .file-line-name') + " (" + await txt('#chan-files-count') + ")");
  await fill('#chan-files-q', '');
  // A choice in one of the kit's selects: its button, then the line that says `label`.
  const choose = async (sel, label) => {
    await q(`document.querySelector(${JSON.stringify(sel)}).scrollIntoView({block:'center'})`);
    await page.click(sel + " button"); await page.sleep(150);
    const found = await q(`(()=>{document.querySelectorAll('[data-pick]').forEach(e=>e.removeAttribute('data-pick'));const l=[...document.querySelectorAll(':popover-open label')].find(o=>o.innerText.trim()==${JSON.stringify(label)});if(l){l.setAttribute('data-pick','');l.scrollIntoView({block:'nearest'})}return !!l})()`);
    if (!found) { out.push("   (no choice \"" + label + "\" in " + sel + ")"); return; }
    await page.click('[data-pick]'); await page.sleep(350);
  };
  await choose('#chan-files-kind', 'Text and code');
  await wait(`document.querySelectorAll('#chan-files .file-line').length == 4`);
  out.push("   text and code only: " + await list('#chan-files .file-line-name'));
  await click('#panel-close');

  // ---- 10. Every file of the workspace: found, filtered, sorted, paged.
  const p1 = await grace.file(ws, plans, "hiring-plan.md", "# Second builder\n\nFrom June, if spring orders land.\n", "the plan, for the three of us");
  await grace.file(ws, random, "noodles.txt", "Thursday: the noodle place.\n", "lunch");
  for (let i = 1; i <= 14; i++) await grace.file(ws, random, `receipt-${String(i).padStart(2, "0")}.csv`, "item,price\nrope," + i + "\n", i == 1 ? "receipts" : undefined);
  await at('#/shop-floor-co/files');
  await wait(`document.querySelectorAll('#files-tiles .file-tile').length == 24`);
  out.push("10. Files: " + await txt('#files-count') + ", " + await count('#files-tiles .file-tile') + " on page " + await txt('#files-pages') + "; a private channel's file is among them for Ada: " + (await list('#files-tiles .file-tile-name')).includes("hiring-plan.md"));
  await shot("files-view");
  await fill('#files-q', 'receipt-1');
  await wait(`document.querySelectorAll('#files-tiles .file-tile').length == 5`);
  out.push("   \"receipt-1\": " + await list('#files-tiles .file-tile-name') + " (" + await txt('#files-count') + ")");
  await click('#files-clear');
  await choose('#files-who', 'Ada Lovelace (you)'); await choose('#files-kind', 'Pictures');
  await wait(`document.querySelectorAll('#files-tiles .file-tile').length == 4`);
  out.push("   Ada's pictures: " + (await list('#files-tiles .file-tile-name')).replace(/pasted-[\d.T-]+/, "pasted-STAMP"));
  await choose('#files-kind', 'Voice clips');
  await wait(`document.querySelectorAll('#files-tiles .file-tile').length == 1`);
  out.push("   her voice clips: " + await count('#files-tiles .file-tile') + "; then everything else of hers: " + await (async () => { await choose('#files-kind', 'Everything else'); await wait(`document.querySelectorAll('#files-tiles .file-tile').length == 2`); return list('#files-tiles .file-tile-name'); })());
  await click('#files-clear');
  await choose('#files-chan', '#random'); await choose('#files-sort', 'Name, A to Z'); await click('#files-list');
  await wait(`document.querySelectorAll('#files-lines .file-line').length == 15`);
  out.push("   in #random, by name, as a list: " + (await list('#files-lines .file-line-name')).split(", ").slice(0, 3).join(", ") + " … (" + await count('#files-lines .file-line') + ")");
  await choose('#files-chan', 'Every conversation'); await choose('#files-sort', 'Largest first');
  await wait(`document.querySelector('#files-lines .file-line-name')?.innerText.startsWith('scan-')`);
  out.push("   every conversation, largest first: " + (await list('#files-lines .file-line-name')).split(", ").slice(0, 4).join(", "));
  await choose('#files-when', 'Between two days…');
  await fill('#files-from', '2001-01-01'); await fill('#files-to', '2001-12-31');
  await wait(`document.querySelector('#files-count').innerText.toLowerCase().startsWith('0 files')`);
  out.push("   between two days of 2001: " + await txt('#files-count') + " (\"" + await q(`document.querySelector('#files [data-slot=empty-title], #files h3, #files .empty-title')?.innerText ?? ''`) + "\"); today: " + await (async () => { await choose('#files-when', 'Today'); await wait(`!document.querySelector('#files-count').innerText.startsWith('0')`); return txt('#files-count'); })());
  await click('#files-clear'); await click('#files-grid');
  await wait(`document.querySelectorAll('#files-tiles .file-tile').length == 24`);
  await press(`document.querySelector('#files-pages button[title=Next]')`);
  await wait(`document.querySelectorAll('#files-tiles .file-tile').length > 0 && document.querySelectorAll('#files-tiles .file-tile').length < 24`);
  out.push("   page 2 holds the rest: " + await count('#files-tiles .file-tile'));

  // ---- 11. Rename: one's own, an admin anyone's; nobody else's.
  // What a file's menu offers, and one of its entries pressed. `scope` is the tile, line or card.
  const fileMenu = async (scope, entry) => { await q(`document.querySelector(${JSON.stringify(scope)}).scrollIntoView({block:'center'})`); await press(`document.querySelector(${JSON.stringify(scope + " .file-more")})`); await page.sleep(150); if (entry) { await press(`document.querySelector(':popover-open .${entry}')`); await page.sleep(200); } };
  await fill('#files-q', 'hull');
  await wait(`document.querySelectorAll('#files-tiles .file-tile').length == 1`);
  await fileMenu('#files-tiles .file-tile[data-name="hull-31.png"]');
  out.push("11. a file's menu, for the one who sent it: " + await list(':popover-open [role=menuitem]'));
  await press(`document.querySelector(':popover-open .fm-rename')`);
  await wait(`!!document.querySelector('#rename-name')`);
  await fill('#rename-name', '../Hull 31, before.jpg'); await click('#rename-go');
  await wait(`!!document.querySelector('#files-tiles .file-tile[data-name^="Hull"]')`);
  const hull = (await ada2("Upload.find", [{ channel: general }, { order: "at" }]))[0];
  out.push("   renamed to \"../Hull 31, before.jpg\": it is \"" + hull.name + "\" (its end is kept, and no path), still " + hull.type + ", still served as " + (await ada2.get(hull.file.url)).headers.get("content-type"));
  const scan = (await ada2("Upload.find", [{ channel: general, name: "scan-1.tif" }]))[0];
  out.push("   Grace renaming Ada's: " + (await grace("Upload.set", [hull.id, { name: "mine.png" }])).e + "; saying what kind it is: " + (await grace("Upload.set", [scan.id, { type: "text/html" }])).e + "; Ada (an admin) renaming Grace's: " + (await ada2("Upload.set", [scan.id, { name: "first scan" }])).name);
  await fill('#files-q', 'first scan');
  await wait(`document.querySelectorAll('#files-tiles .file-tile').length == 1`);
  await fileMenu('#files-tiles .file-tile');
  const adminMenu = await list(':popover-open [role=menuitem]');
  await page.key("Escape");
  await grace("Message.add", [{ workspace: ws, channel: general, text: "ping" }]);
  out.push("   and her menu on Grace's file has: " + adminMenu.split(", ").slice(-2).join(", "));

  // ---- 12. Delete: gone for everyone; the message says so.
  await fill('#files-q', 'stern');
  await wait(`document.querySelector('#files-tiles .file-tile')?.dataset.name == 'stern.png'`);
  const stern = (await ada2("Upload.find", [{ channel: general, name: "stern.png" }]))[0];
  const usedBefore = (await ada2("storageOf", [ws])).count;
  out.push("12. Grace deleting Ada's stern.png: " + (await grace("Upload.del", [stern.id])).e + "; it is still served: " + await status(grace, stern.file.url) + "; Ada (an admin) deleting one of Grace's scans: " + await ada2("Upload.del", [(await ada2("Upload.find", [{ channel: general, name: "scan-3.tif" }]))[0].id]) + " row");
  await fileMenu('#files-tiles .file-tile[data-name="stern.png"]', 'fm-delete');
  await wait(`!!document.querySelector('#file-delete-yes')`);
  await click('#file-delete-yes button, button#file-delete-yes');
  await wait(`document.querySelector('#files-count').innerText.startsWith('0')`);
  out.push("   Ada deleting it (asked first): " + await txt('#files-count') + "; its address: " + await status(ada2, stern.file.url) + "; the workspace holds two files fewer: " + ((await ada2("storageOf", [ws])).count == usedBefore - 2));
  await click('#files-clear');
  await at('#/shop-floor-co/c/general/m/' + stern.message);
  await wait(`!!document.querySelector('#stream .msg[data-lit=yes] .file-gone')`);
  out.push("   its message: " + await q(`(()=>{const m=document.querySelector('#stream .msg[data-lit=yes]');return m.querySelectorAll('.file-image').length+' picture and \"'+m.querySelector('.file-gone').innerText.trim()+'\"'})()`));
  await shot("files-gone");

  // ---- 13. Shared to another conversation: a card there, filled in by each reader's own rights.
  await at('#/shop-floor-co/files');
  await fill('#files-q', 'hiring');
  await wait(`document.querySelector('#files-tiles .file-tile')?.dataset.name == 'hiring-plan.md'`);
  await fileMenu('#files-tiles .file-tile', 'fm-share');
  await wait(`!!document.querySelector('#file-share')`);
  out.push("13. sharing #plans' hiring-plan.md: offered " + await list('.file-share-to', "e=>e.dataset.name") + " (not where it is)");
  await press(`[...document.querySelectorAll('.file-share-to')].find(b=>b.dataset.name=='random')`);
  await fill('#file-share-note', 'for whoever is hiring'); await click('#file-share-go');
  await wait(`!document.querySelector('#file-share').closest('dialog').open`);
  await at('#/shop-floor-co/c/random');
  await wait(`!!document.querySelector('#stream .file-link .file-text')`);
  const sharedMsg = (await ada2("Message.find", [{ channel: random, kind: "file" }, { order: "at" }])).at(-1);
  out.push("   in #random, for Ada (who is in #plans): \"" + await txt('#stream .msg:last-child .msg-text') + "\" · " + await txt('#stream .file-link-from') + " · " + await q(`document.querySelector('#stream .file-link .file-text').dataset.name`) + "; the message holds no file of its own: files " + JSON.stringify(sharedMsg.files) + ", data " + JSON.stringify(sharedMsg.data).replace(p1.id, "ID"));
  await shot("files-shared");
  out.push("   for Hedy (a guest in #random only): she reads the message (" + ((await hedy("Message.get", [sharedMsg.id]))?.text ?? "no") + "), the file's row: " + JSON.stringify(await hedy("Upload.find", [{ id: p1.id }])) + ", its address: " + await status(hedy, p1.file.url) + "; passing it on herself: " + (await hedy("Message.add", [{ workspace: ws, channel: random, kind: "file", text: "", data: { fileLink: p1.id } }])).e);

  // ---- 14. Who can reach a file. hiring-plan.md is in #plans (private: Ada, Grace, Mel); hull-31 in #general.
  const reach = async (who, u) => `address ${await status(who, u.file.url)}, as a download ${await status(who, u.file.url + "?download")}, a piece ${await status(who, u.file.url, { Range: "bytes=0-9" })}, row ${(await who("Upload.get", [u.id])) ? "read" : "none"}, count ${JSON.stringify(await who("Upload.count", [{ id: u.id }]))}`;
  out.push("14. #plans' file, asked for by Zed (never let in): " + await reach(zed, p1));
  out.push("   by Hedy (a guest, not in #plans): " + await reach(hedy, p1));
  out.push("   by nobody (no cookie): " + (await fetch(base + p1.file.url)).status + "; with the row's key guessed wrong: " + await status(grace, p1.file.url.replace(p1.id, "00000000-0000-4000-8000-000000000000")));
  out.push("   #general's picture, by Hedy (a guest sees only #random): " + await reach(hedy, hull) + "; by Zed: " + await status(zed, hull.file.url));
  const sees = async (who) => { const f = await who("filesFind", [{ ws, channel: "", who: "", kind: "", q: "", from: 0, to: 0, sort: "new", page: 1, size: 60, rev: 0 }]); return f.e ? "refused: " + f.e : f.total + " files in " + [...new Set(f.rows.map((u) => u.channel))].map((c) => ({ [general]: "#general", [random]: "#random", [plans]: "#plans" })[c]).sort().join(", "); };
  out.push("   the browser's search, for each: Ada " + await sees(ada2) + " · Grace " + await sees(grace) + " · Hedy " + await sees(hedy) + " · Zed " + await sees(zed) + "; Zed asking for #plans by name: " + (await zed("filesFind", [{ ws, channel: plans, who: "", kind: "", q: "hiring", from: 0, to: 0, sort: "new", page: 1, size: 60, rev: 0 }])).total + "; Hedy listing rows: " + names(await hedy("Upload.find", [{ workspace: ws }, { limit: 3 }])) + " …; storage as Hedy is told it: " + JSON.stringify(await hedy("storageOf", [ws])));
  out.push("   Mel, who is in #plans: " + await reach(mel, p1));
  await ada2("ChannelMember.del", [melSeat]);
  out.push("   Mel, removed from #plans, on his next request: " + await reach(mel, p1) + "; his search: " + await sees(mel));
  // What someone hostile sends.
  const mine = await grace.send("mine.png", new Uint8Array(100).fill(1));
  const taken = await grace("Upload.add", [{ workspace: ws, channel: random, name: "mine.png", file: mine, width: 99999999, thumb: "data:image/png;base64,AAAA);background:url(https://elsewhere.example/seen", peaks: "<b>", type: "text/html", size: 1 }]);
  out.push("   Grace's own row with made-up facts is kept as: " + [taken.name, taken.type, taken.size + " bytes", "width " + taken.width, "thumb \"" + taken.thumb + "\"", "peaks \"" + taken.peaks + "\""].join(", "));
  out.push("   the same file put in a second row: " + (await grace("Upload.add", [{ workspace: ws, channel: random, name: "again.png", file: mine }])).e + "; Ada's file put in a row of Grace's: " + (await grace("Upload.add", [{ workspace: ws, channel: random, name: "theirs.png", file: hull.file }])).e + "; a row with no file: " + (await grace("Upload.add", [{ workspace: ws, channel: random, name: "none.png" }])).e);
  out.push("   as the workspace's own: " + (await grace("Upload.add", [{ workspace: ws, scope: "workspace", name: "workspace-icon", file: await grace.send("i.png", new Uint8Array(9).fill(1)) }])).e + "; Hedy into #general: " + (await hedy("Upload.add", [{ workspace: ws, channel: general, name: "h.png", file: await hedy.send("h.png", new Uint8Array(9).fill(1)) }])).e + "; Zed into #general: " + (await zed("Upload.add", [{ workspace: ws, channel: general, name: "z.png", file: await zed.send("z.png", new Uint8Array(9).fill(1)) }])).e + "; nobody sending a file at all: " + (await (await fetch(base + "/file?name=x.png", { method: "POST", body: new Uint8Array(9) })).json()).e);
  out.push("   a message that claims Ada's file: " + (await grace("Message.add", [{ workspace: ws, channel: general, kind: "file", text: "mine now", files: [hull.id] }])).e + "; one that claims her own file from another channel: " + (await grace("Message.add", [{ workspace: ws, channel: general, kind: "file", text: "", files: [taken.id] }])).e + "; one of no kind that carries files: files " + JSON.stringify((await grace("Message.add", [{ workspace: ws, channel: random, text: "words only", files: [taken.id] }])).files));

  // ---- 15. A file's comments are its message's thread; and seeing it where it was said.
  await at('#/shop-floor-co/c/general');
  await wait(`!!document.querySelector('#stream .file-card[data-name="price-list.pdf"]')`);
  await fileMenu('#stream .file-card[data-name="price-list.pdf"]', 'fm-comments');
  await wait(`!!document.querySelector('#thread')`);
  const pdfRow = (await ada2("Upload.find", [{ channel: general, name: "price-list.pdf" }]))[0];
  out.push("15. \"Comments\" on the PDF opens its message's thread: " + (await q(`location.hash`)).endsWith("/t/" + pdfRow.message) + " (" + await txt('#thread-count') + ")");
  // ---- 16. Files for a reply: pasted into the thread's own composer, which has a tray of its own.
  await click('#thread-composer .draft');
  await q(`(async()=>{const f=await ${picture("image.png", "#8854d0", 320, 240)};const dt=new DataTransfer();dt.items.add(f);document.querySelector('#thread-composer .draft').dispatchEvent(new ClipboardEvent('paste',{clipboardData:dt,bubbles:true,cancelable:true}))})()`);
  await wait(`!!document.querySelector('#thread-composer .tray') && document.querySelector('#thread-composer .tray').dataset.busy == 'no'`);
  out.push("16. a picture pasted into the thread's composer: the tray above it holds it (" + (await q(`document.querySelector('#thread-composer .tray-say').innerText`)) + "); nothing waits above the conversation's composer: " + !(await has('#files-zone .tray')) + "; the thread's send button is on with no words yet: " + !(await q(`document.querySelector('#thread-composer .send').disabled`)) + ", the conversation's is off: " + await q(`document.querySelector('#composer .send').disabled`));
  await click('#thread-composer .plus-open'); await wait(`!!document.querySelector('.attach-open')`);
  const plus = await q(`[...document.querySelector('.attach-open').parentElement.children].map(e=>e.innerText.trim()).filter(t=>/file|voice/i.test(t)).join(', ')`);
  // (A press outside it puts the menu away.)
  await click('#thread-count'); await page.sleep(150);
  await click('#thread-composer .draft'); await page.type("the cover, in purple"); await page.key("Enter");
  await wait(`!!document.querySelector('#thread-stream .msg-files .file-image')`);
  out.push("   Enter in the thread's composer: the thread has " + await txt('#thread-count') + ", \"" + await txt('#thread-stream .msg:last-child .msg-text') + "\" with " + await count('#thread-stream .msg:last-child .file-image') + " picture; its tray is gone: " + !(await has('#thread-composer .tray')) + "; its draft is empty: " + ((await q(`document.querySelector('#thread-composer .draft').value`)) == "") + "; its \"+\" menu had: " + plus);
  await click('#thread-close');
  await at('#/shop-floor-co/files');
  await fill('#files-q', 'waterline');
  await wait(`document.querySelector('#files-tiles .file-tile')?.dataset.name == 'waterline.rs'`);
  await fileMenu('#files-tiles .file-tile', 'fm-context');
  const lotRow = (await ada2("Upload.find", [{ channel: general, name: "waterline.rs" }]))[0];
  await wait(`!!document.querySelector('#stream .msg[data-lit=yes]')`);
  out.push("   \"See it in its conversation\" from Files: at its message (" + (await q(`location.hash`)).endsWith("/m/" + lotRow.message) + "), lit: \"" + await txt('#stream .msg[data-lit=yes] .msg-text') + "\"");

  // ---- 17. No line. A file is not words: it is not kept to be sent later, and the tray says so.
  await page.send("Network.enable");
  const line = (there) => page.send("Network.emulateNetworkConditions", { offline: !there, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  await at('#/shop-floor-co/c/general');
  await wait(`!!document.querySelector('#attach')`);
  const hadMsgs = await count('#stream .msg');
  await line(false);
  await drop('#files-zone', picture("tide.png", "#0e8a78", 300, 200));
  await wait(`document.querySelector('#files-zone .tray')?.dataset.line == 'none'`, 400);
  out.push("17. the line goes, and a picture is dropped: " + await tray() + " [the tray's button is off: " + await q(`document.querySelector('#files-zone .tray-send').disabled`) + ", the composer's: " + await q(`document.querySelector('#composer .send').disabled`) + "]");
  await click('#composer .draft'); await page.type("high water at six"); await page.key("Enter");
  const said = `[...document.querySelectorAll('[role=status]')].filter(e=>/need the line/.test(e.innerText)).at(-1)`;
  await wait(`!!${said}`);
  out.push("   Enter with words: the page says \"" + await q(`(${said})?.innerText.replace(/\\s+/g,' ').replace(/^.*(Files need the line)/,'$1:').trim()`) + "\"; nothing was sent (" + ((await count('#stream .msg')) - hadMsgs) + " more messages) and nothing waits to be sent later (" + await count('#stream .unsent') + " rows); the words are still in the box: \"" + await q(`document.querySelector('#composer .draft').value`) + "\"");
  await line(true);
  await wait(`(()=>{const t=document.querySelector('#files-zone .tray');return !!t&&t.dataset.line=='there'&&t.dataset.busy=='no'})()`, 600);
  out.push("   the line is back: " + await tray());
  await click('#composer .draft'); await page.key("Enter");
  await wait(`!document.querySelector('#files-zone .tray')`);
  out.push("   Enter again: \"" + await txt('#stream .msg:last-child .msg-text') + "\" with " + await count('#stream .msg:last-child .file-image') + " picture; the draft is empty: " + ((await q(`document.querySelector('#composer .draft').value`)) == ""));

  // ---- 18. A phone, and the dark look.
  await page.size(400, 780);
  await at('#/shop-floor-co/c/general');
  await wait(`!!document.querySelector('#attach')`);
  await drop('#files-zone', picture("phone.png", "#b7791f", 200, 200));
  await settled();
  const fits = () => q(`document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('#files-zone .tray, #files-zone .pend, #attach, #voice-open')].every(e=>{const r=e.getBoundingClientRect();return r.x>=0&&r.right<=innerWidth+1})`);
  out.push("18. at a phone's width: the tray, the paperclip and the microphone are inside the window: " + await fits());
  await shot("files-phone");
  await click('#files-zone .tray-clear');
  await at('#/shop-floor-co/files');
  await click('#files-clear');
  await wait(`document.querySelectorAll('#files-tiles .file-tile').length > 3`);
  out.push("   Files: two tiles a row (" + await q(`(()=>{const t=[...document.querySelectorAll('#files-tiles .file-tile')];return t[0].getBoundingClientRect().y==t[1].getBoundingClientRect().y&&t[2].getBoundingClientRect().y>t[0].getBoundingClientRect().y})()`) + "), nothing wider than the window: " + await q(`document.documentElement.scrollWidth <= innerWidth`));
  await shot("files-phone-view");
  await page.size(1280, 800);
  await q(`document.documentElement.style.colorScheme='dark'`);
  await page.sleep(200);
  await shot("files-dark");
  return out;
};
