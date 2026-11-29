// tests/agents/app.mote: the driver plays an agent that knows nothing but what the page says of
// itself (the `mote-agent` block and `data-mote`), and what the build wrote beside it.
//   mote build tests/agents/app.mote --out tests/out/agents
//   mote serve tests/out/agents --port 4921 &   node tests/real.mjs http://localhost:4921/ tests/agents.real.mjs
import { readFileSync } from "node:fs";
export default async (page) => {
  const out = [];
  await page.sleep(300);
  const ev = (js) => page.eval(js);
  const block = JSON.parse(await ev(`document.getElementById("mote-agent").textContent`));
  out.push(`the block: app ${JSON.stringify(block.app)}, about ${block.about ? "said" : "not said"}, ${block.actions.length} actions, ${block.state.length} state, ${block.routes.length} route`);
  out.push("actions: " + block.actions.map((a) => `${a.name}(${a.params.map((p) => p.name + ": " + p.type).join(", ")})${a.control ? " [on the page]" : ""}${a.note ? " *" : ""}`).join(" · "));
  out.push("state: " + block.state.map((s) => `${s.name}: ${s.type}${s.field ? " [a field]" : ""}`).join(" · "));
  out.push("controls: " + block.controls.map((c) => `${c.name}/${c.is}`).join(" "));
  out.push("flow: " + block.flows.map((f) => `${f.name}: ${f.steps.join(" → ")}`).join(" | "));
  // Every control the block names is on the page under that name (a row's controls once there is a row).
  const count = (name) => ev(`document.querySelectorAll('[data-mote=${JSON.stringify(name)}]').length`);
  // The flow, done with nothing but the names: type into the field `draft`, press `add`.
  const type = (name, text) => ev(`(()=>{const f=document.querySelector('input[data-mote=${JSON.stringify(name)}]');f.value=${JSON.stringify(text)};f.dispatchEvent(new Event("input",{bubbles:true}))})()`);
  const press = (name, nth = 0) => ev(`document.querySelectorAll('button[data-mote=${JSON.stringify(name)}]')[${nth}].click()`);
  for (const t of ["Oak shelf", "Maple shelf", "Brackets"]) { await type("draft", t); await press("add"); await page.sleep(40); }
  out.push("after the flow three times: " + (await ev(`document.getElementById("count").textContent`)));
  const names = [];
  for (const c of block.controls) names.push(`${c.name}×${await count(c.name)}`);
  out.push("on the page: " + names.join(" "));
  // A row's field and its action.
  await ev(`document.querySelectorAll('input[data-mote="n.done"]')[1].click()`);
  await page.sleep(40);
  out.push("ticking the second: " + (await ev(`document.getElementById("count").textContent`)));
  await press("set-filter", 1);
  await page.sleep(40);
  out.push("set-filter (Open): rows shown " + (await count("remove")));
  await press("clear");
  await press("set-filter", 0);
  await page.sleep(40);
  out.push("clear: " + (await ev(`document.getElementById("count").textContent`)));
  await press("remove", 0);
  await page.sleep(40);
  out.push("remove on the first row: " + (await ev(`document.getElementById("count").textContent`)));
  // What the build wrote beside the page.
  const dir = new URL("./out/agents/", import.meta.url);
  const llms = readFileSync(new URL("llms.txt", dir), "utf8");
  out.push("llms.txt: " + llms.split("\n").filter((l) => l.startsWith("#")).join(" / "));
  out.push("  it tells the flow: " + llms.includes("1. type the title into draft") + "; agent.json is the block: " + (JSON.stringify(JSON.parse(readFileSync(new URL("agent.json", dir), "utf8"))) === JSON.stringify(block)));
  return out;
};
