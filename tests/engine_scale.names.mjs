// The back end of tests/engine_scale/names/app.mote: models called Command, Dialog,
// Table and Select, beside the kit's components of those names.
const base = "http://localhost:5842";
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const call = async (fn, args = []) => {
  const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args) });
  const answer = await r.json();
  return r.status == 200 ? answer.v : `refused (${r.status}): ${answer.e}`;
};
const names = (rows) => rows.map((r) => r.name ?? r.title ?? r.what);

console.log("-- models named as the kit's components are, on the back end");
say("server start made a Command", names(await call("Command.find", [{}])));
const made = await call("save", ["  deploy ", "Ship it"]);
say("a server fn adds one (the hook trims its name)", `${made.name}: ${made.hint}`);
say("and changes it, through a fn only the back end has", await call("save", ["deploy", "Ship it now"]).then((c) => `${c.name}: ${c.hint}`));
say("the page adds one the hook refuses", await call("Command.add", [{ name: "deploy" }]));
say("a server fn that takes Command[] and gives Command?", (await call("top"))?.name);
const dialog = await call("open", [made.id, "Run"]);
say("in an atomic block: a Dialog, a Table, a Select", dialog.title);
say("Table (one from the block, one from Dialog's after hook)", names(await call("Table.find", [{}])));
say("Select", names(await call("Select.find", [{}])));
say("Dialog, with its Command followed", (await call("Dialog.find", [{}, { with: ["command"] }])).map((d) => `${d.title} of ${d.command?.name}`));
