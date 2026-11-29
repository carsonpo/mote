// The page of tests/failure_kinds/app.mote, in a browser: what kind each failure is, what
// `on failure` hears and what it does not, what the back end's `server on failure` heard;
// then the back end is stopped (MOTE_SERVER_PID) and a call finds nobody there.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.querySelector('#${id}')?.textContent ?? 'no #${id}'`);
  const list = (cls) => q(`[...document.querySelectorAll('.${cls}')].map(e => e.textContent)`);
  const until = async (cls, n) => {
    for (let i = 0; i < 100 && (await list(cls)).length < n; i++) await page.sleep(50);
    return list(cls);
  };
  const rpc = (fn, args = []) => q(`fetch('/rpc/${fn}',{method:'POST',body:${JSON.stringify(JSON.stringify(args))}}).then(r=>r.json())`);

  out.push("-- each kind, read where the failure is caught (`else err => err.kind`)");
  out.push("the page as it opens: on failure has heard " + (await list("top")).length + "; the live value " + (await text("count")) + "; the resource " + (await text("left")));
  await page.click("#each");
  for (const line of await until("seen", 5)) out.push("  " + line);
  for (let i = 0; i < 40 && (await text("plain")) == ""; i++) await page.sleep(50);
  out.push("a call that worked, with an `else err =>` that only puts it in text: " + (await text("plain")));
  out.push("none of those reached `on failure`: " + (await list("top")).length);

  out.push("-- an action's failure");
  await page.click("#watchedb");
  for (let i = 0; i < 40 && (await text("watched")).startsWith("no failure"); i++) await page.sleep(50);
  out.push("one the page reads with failure(watched), its words / its kind / its data: " + (await text("watched")));
  out.push("`on failure` was not told: " + (await list("top")).length);
  await page.click("#unwatched");
  out.push("one nothing reads: " + JSON.stringify(await until("top", 2)));
  await page.click("#faulty");
  out.push("a fault of the back end's, in an action nothing reads: " + (await until("top", 3))[2]);

  out.push("-- a resource with no else, a live value, an error nobody caught, a promise nobody waited for");
  await page.click("#other");
  out.push("the resource's call says no: " + JSON.stringify((await until("top", 5)).slice(3)));
  await page.click("#next");
  out.push("the live value breaks on the back end: " + (await until("top", 6))[5]);
  out.push("  (the real message is not in it: " + !(await list("top"))[5].includes("null") + ")");
  await q(`setTimeout(()=>{throw new Error("loose")},0)`);
  out.push("thrown from a timer: " + (await until("top", 7))[6]);
  await q(`(()=>{Promise.reject(new Error("dropped"))})()`);
  out.push("a promise refused, nobody waiting: " + (await until("top", 8))[7]);

  await page.click("#task");
  out.push("a task that fails as it waits: " + JSON.stringify((await until("top", 10)).slice(8)));

  out.push("one `on failure` fails every time it is told, and was told of none of that: " + ((await list("top")).length == 10));

  out.push("-- what `server on failure` heard: a call, a route, a live value, a block on a timer");
  await q(`fetch('/boom').then(r=>r.text())`);
  out.push("a route that says no on purpose is not a fault: " + (await q(`fetch('/said').then(async r=>r.status+' '+await r.text())`)));
  await rpc("arm");
  await page.sleep(700);
  const heard = (await rpc("heard")).v;
  for (const h of heard) out.push(`  ${h.where}: ${h.call} | ${h.kind} | ${h.words} | id of ${h.id.length} | has a stack: ${h.stack}`);
  out.push("each once, though the second `server on failure` fails every time: " + heard.length);

  // The words of every kind, exactly: programs written before failures had kinds tell them
  // apart by their words, so the words the back end and the page give do not change.
  out.push("-- the words of each kind");
  out.push("what the back end itself says (status and body):");
  const raw = (fn, body, headers = {}) => q(`fetch('/rpc/${fn}',{method:'POST',headers:${JSON.stringify(headers)},body:${body}}).then(async r=>r.status+' '+(await r.text()).replace(/[0-9a-f]{24}/,'ID'))`);
  out.push("  nobody signed in: " + (await raw("secret", "'[]'")));
  out.push("  no such call: " + (await raw("nosuch", "'[]'")));
  out.push("  an argument of the wrong type: " + (await raw("takes", `'["x"]'`)));
  out.push("  more arguments than it takes: " + (await raw("takes", "'[1, 2]'")));
  out.push("  more than a call may be sent (MOTE_MAX_BODY=20000 here): " + (await raw("takes", "'[' + '1'.padEnd(30000, '0') + ']'")));
  out.push("  said with fail: " + (await raw("stock", `'["plain"]'`)));
  out.push("  said with fail and a kind: " + (await raw("stock", `'["gone"]'`)));
  out.push("  a fault: " + (await raw("breaks", "'[]'")));
  // What the page makes of each answer: the call `fine`, answered by what stands in for the
  // back end here (the page's own fetch, for this call only), read with `else err =>`.
  out.push("what the page's program is given (kind|words|the call|the id's length):");
  await q(`(()=>{const real=self.fetch;self.__as=null;self.__motecall={pauses:[20,40]};self.fetch=(u,o)=>{const a=self.__as;if(!a||!String(u).endsWith('/rpc/fine'))return real(u,o);self.__asked=(self.__asked??0)+1;if(a.never)return new Promise((ok,no)=>o.signal?.addEventListener('abort',()=>no(new DOMException('aborted','AbortError'))));if(a.reject)return Promise.reject(new TypeError(a.reject));return Promise.resolve(new Response(a.body,{status:a.status,statusText:a.statusText??'',headers:a.headers??{}}))}})()`);
  const as = async (what, how) => {
    const before = (await list("seen")).length;
    await q(`(()=>{self.__as=${JSON.stringify(how)};self.__asked=0;${how.never ? "self.__motecall.timeout=60" : "delete self.__motecall.timeout"}})()`);
    await page.click("#offline");
    const line = (await until("seen", before + 1)).at(-1);
    out.push(`  ${what}: ${line}; asked ${await q("self.__asked")} time(s)`);
  };
  const e = (words) => JSON.stringify({ e: words });
  await as("401", { status: 401, body: e("sign in first") });
  await as("403", { status: 403, body: e("you may not do that") });
  await as("400", { status: 400, body: e("fine: n is to be a number") });
  await as("404", { status: 404, body: e("no such call") });
  await as("413", { status: 413, body: e("fine: what was sent is more than 20000 bytes") });
  await as("429, with a long wait named", { status: 429, body: e("too many tries: wait 30 seconds and try again"), headers: { "retry-after": "30" } });
  await as("422", { status: 422, body: e("out of stock") });
  await as("422 with a kind", { status: 422, body: JSON.stringify({ e: "out of stock", k: "stock" }) });
  await as("500", { status: 500, body: e("fine could not be done (id 0123456789abcdef01234567)") });
  await as("500 from something else, no body of ours", { status: 500, statusText: "Internal Server Error", body: "<html>" });
  await as("502 from a proxy", { status: 502, statusText: "Bad Gateway", body: "<html>" });
  await as("503 from a proxy", { status: 503, statusText: "Service Unavailable", body: "" });
  await as("504 from a proxy", { status: 504, statusText: "Gateway Timeout", body: "" });
  await as("the request fails, as Chrome says it", { reject: "Failed to fetch" });
  await as("the request fails, as Safari says it", { reject: "Load failed" });
  await as("the request fails, as Firefox says it", { reject: "NetworkError when attempting to fetch resource." });
  await as("no answer within the program's time", { never: 1 });
  await q(`(()=>{self.__as=null;delete self.__motecall.timeout})()`);
  // The browser itself says there is no network: nothing is tried.
  await page.send("Network.enable");
  await page.send("Network.emulateNetworkConditions", { offline: true, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  for (let i = 0; i < 40 && (await q("navigator.onLine")); i++) await page.sleep(50);
  {
    const before = (await list("seen")).length;
    await page.click("#offline");
    out.push("  the browser says there is no network: " + (await until("seen", before + 1)).at(-1));
  }
  await page.send("Network.emulateNetworkConditions", { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  for (let i = 0; i < 40 && !(await q("navigator.onLine")); i++) await page.sleep(50);
  const kinds = ["offline", "timeout", "signin", "refused", "invalid", "toobig", "limited", "fault", "said"];
  const worded = (await list("seen")).map((l) => l.split("|")[1]);
  out.push("no failure's words are a kind's name: " + !worded.some((w) => kinds.includes(w)));

  out.push("-- the back end is stopped");
  process.kill(+process.env.MOTE_SERVER_PID);
  await page.sleep(400);
  const before = (await list("seen")).length;
  await page.click("#offline");
  out.push("a call now: " + (await until("seen", before + 1)).at(-1));
  const errors = page.events.filter((e) => e.method == "Runtime.consoleAPICalled" && e.params.type == "error").map((e) => String(e.params.args[0]?.value ?? e.params.args[0]?.description ?? "").split("\n")[0].replace(/\(id [0-9a-f]{24}\)/, "(id ID)"));
  out.push("what the page logged as errors: " + JSON.stringify(errors));
  return out;
};
