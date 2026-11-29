// The ai extension against stand-ins of OpenAI's Responses API and of Gemini (tests/all.sh
// real_svc_ai2): one build of tests/svc_ai2/app.mote at each, the same questions through both;
// then the model's answer read as server-sent events out of a route, as a client that is not
// Mote's would read it.
//
//   node tests/svc_ai2.mjs <responses app> <responses stand-in> <gemini app> <gemini stand-in>
const [rApp, rIn, gApp, gIn] = process.argv.slice(2);
const say = (...xs) => console.log(...xs);
const post = async (port, path, body) => (await fetch(`http://localhost:${port}${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })).json();
const seen = {};
const lately = async (port) => {
  const all = await (await fetch(`http://localhost:${port}/_sent`)).json();
  const out = all.slice(seen[port] ?? 0);
  seen[port] = all.length;
  return out;
};
const show = (r) => (r.failed ? `failed: ${r.failed}` : `${r.stop}: ${JSON.stringify(r.text)}${r.calls.length ? " calls " + r.calls.join(", ") : ""} [${r.provider}, ${r.model}, ${r.usage.input} in, ${r.usage.output} out]`);

for (const [name, app, standin] of [["Responses", rApp, rIn], ["Gemini", gApp, gIn]]) {
  say(`-- ${name}`);
  say(`  one turn: ${show(await post(app, "/t/chat", { text: "hello there" }))}`);
  let [r] = await lately(standin);
  say(`  sent: ${r.path}${r.query ? "?" + r.query : ""}; ${Object.keys(r.headers).filter((h) => /^(authorization|x-goog-api-key)$/.test(h)).join(" ")}; ${Object.keys(JSON.parse(r.body)).sort().join(" ")}`);
  say(`  a tool call: ${show(await post(app, "/t/chat", { text: "What is the weather in Paris?", tools: true }))}`);
  [r] = await lately(standin);
  const b = JSON.parse(r.body);
  const decl = name === "Gemini" ? b.tools[0].functionDeclarations[0] : b.tools[0];
  say(`  the tool, from a typed fn: ${decl.name}: ${JSON.stringify(decl.description)} ${JSON.stringify(decl.parameters ?? decl.parametersJsonSchema)}`);
  say(`  run to the end: ${show(await post(app, "/t/run", { text: "What is the weather in Paris?" }))}`);
  const turns = await lately(standin);
  const second = JSON.parse(turns[1].body);
  say(`  turns ${turns.length}; the second sends back ${name === "Gemini" ? second.contents.map((c) => c.role + "[" + c.parts.map((p) => Object.keys(p).filter((k) => k !== "thoughtSignature").join("+")).join(",") + "]").join(" ") : second.input.map((i) => i.type ?? i.role).join(" ")}`);
  say(`  a tool that fails: ${show(await post(app, "/t/run", { text: "What is the weather in Atlantis?" }))}`);
  await lately(standin);
  say(`  streamed, tools and all: ${show(await post(app, "/t/stream", { text: "What is the weather in Oslo?" }))}`);
  r = await lately(standin);
  say(`  streamed requests: ${r.length}, to ${[...new Set(r.map((x) => x.path + (x.query ? "?" + x.query : "")))].join(" ")}`);
  say(`  an answer in a shape: ${JSON.stringify(await post(app, "/t/recipe", { text: "A soup, please" }))}`);
  [r] = await lately(standin);
  const rb = JSON.parse(r.body);
  say(`  asked as: ${name === "Gemini" ? `${rb.generationConfig.responseMimeType}, required ${rb.generationConfig.responseJsonSchema.required}` : `${rb.text.format.type}, strict ${rb.text.format.strict}, required ${rb.text.format.schema.required}`}`);
  if (name === "Responses") {
    await fetch(`http://localhost:${standin}/_next`, { method: "POST", body: JSON.stringify({ status: 429, headers: { "retry-after-ms": "150" }, json: { error: { message: "Rate limit reached", type: "requests" } } }) });
    const began = Date.now();
    say(`  too many requests, then: ${show(await post(app, "/t/chat", { text: "busy or not" }))}`);
    say(`  asked ${(await lately(standin)).length} times, waited ${Date.now() - began >= 150 ? "at least" : "less than"} what it said`);
  }
  say(`  kept: ${JSON.stringify(await post(app, "/t/index", [{ id: "tea", text: "How to steep green tea leaves", meta: {} }, { id: "bike", text: "Fixing a flat bicycle tyre", meta: {} }, { id: "soup", text: "A soup of leeks and potatoes", meta: {} }]))}`);
  const embedded = await lately(standin);
  say(`  embedded at: ${embedded.map((x) => x.path).join(" ")}`);
  say(`  nearest "green tea": ${JSON.stringify(await (await fetch(`http://localhost:${app}/t/search?q=green%20tea`)).json())}`);
  await lately(standin);
}

say("-- server-sent events out of a route, read as any client reads them");
const res = await fetch(`http://localhost:${rApp}/api/ask`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ text: "What is the weather in Rome?" }) });
say(`  ${res.status} ${res.headers.get("content-type")}`);
const text = await res.text();
const events = text.split("\n\n").filter((e) => e.trim()).map((e) => ({ event: (e.match(/^event: (.*)$/m) ?? [, "message"])[1], data: e.split("\n").filter((l) => l.startsWith("data: ")).map((l) => l.slice(6)).join("\n") }));
say(`  events: ${events.map((e) => e.event).join(" ")}`);
say(`  the deltas: ${JSON.stringify(events.filter((e) => e.event === "delta").map((e) => e.data).join(""))}`);
const done = JSON.parse(events.find((e) => e.event === "done").data);
say(`  done: ${done.stop} ${JSON.stringify(done.text)} ${done.usage.input} in`);
await lately(rIn);
