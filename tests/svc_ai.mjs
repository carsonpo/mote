// The ai extension against stand-ins (tests/all.sh real_svc_ai): one build of
// tests/svc_ai/app.mote at a stand-in Anthropic and at a stand-in OpenAI-style service
// (tests/svc_standin.mjs), the same questions through both.
//
//   node tests/svc_ai.mjs <anthropic app> <anthropic stand-in> <openai app> <openai stand-in>
const [aApp, aIn, oApp, oIn] = process.argv.slice(2);
const say = (...xs) => console.log(...xs);
const post = async (port, path, body) => (await fetch(`http://localhost:${port}${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) })).json();
const seen = {};
const lately = async (port) => {
  const all = await (await fetch(`http://localhost:${port}/_sent`)).json();
  const out = all.slice(seen[port] ?? 0);
  seen[port] = all.length;
  return out;
};
const show = (r) => (r.failed ? `failed: ${r.failed} (${r.kind})` : `${r.stop}: ${JSON.stringify(r.text)}${r.calls.length ? " calls " + r.calls.join(", ") : ""} [${r.model}, ${r.usage.input} in, ${r.usage.output} out]`);

for (const [name, app, standin] of [["Anthropic", aApp, aIn], ["OpenAI-style", oApp, oIn]]) {
  say(`-- ${name}`);
  say(`  one turn: ${show(await post(app, "/t/chat", { text: "hello there" }))}`);
  let [r] = await lately(standin);
  const b = JSON.parse(r.body);
  say(`  sent: ${r.path}; ${Object.keys(r.headers).filter((h) => /^(x-api-key|anthropic-|authorization)/.test(h)).sort().join(" ")}; ${Object.keys(b).sort().join(" ")}`);
  say(`  a tool call: ${show(await post(app, "/t/chat", { text: "What is the weather in Paris?", tools: true }))}`);
  await lately(standin);
  say(`  run to the end: ${show(await post(app, "/t/run", { text: "What is the weather in Paris?" }))}`);
  const turns = await lately(standin);
  const second = JSON.parse(turns[1].body).messages;
  say(`  turns ${turns.length}; the second sends back ${second.map((m) => m.role + (Array.isArray(m.content) ? `[${m.content.map((c) => c.type).join(",")}]` : m.tool_calls ? "[tool_calls]" : "")).join(" ")}`);
  say(`  a tool that fails: ${show(await post(app, "/t/run", { text: "What is the weather in Atlantis?" }))}`);
  await lately(standin);
  say(`  streamed, tools and all: ${show(await post(app, "/t/stream", { text: "What is the weather in Oslo?" }))}`);
  r = await lately(standin);
  say(`  streamed requests: ${r.length}, stream ${r.every((x) => JSON.parse(x.body).stream === true)}`);
}
say("-- Anthropic: a refusal");
say(`  ${show(await post(aApp, "/t/chat", { text: "please refuse" }))}`);
