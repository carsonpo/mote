// The back end's doors (tests/backend3/app.mote), asked directly as any program
// could, and mostly by someone hostile: a hidden field in every shape a `server fn`
// returns; a page changing a field its rule does not name; routes (path
// traversal, clashes, no session); files (an outsider fetching one by its id).
//
//   node backend3.real.mjs <the data folder>
import { parts } from "./backend3.parts.mjs";

const base = `http://localhost:${process.env.BACKEND3_PORT ?? 5750}`;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const say = (what, got) => {
  for (const line of [].concat(got)) console.log(`${what}: ${typeof line == "string" ? line : JSON.stringify(line)}`);
};

// Someone with a session of their own: `call` a `server fn` or a model's operation, `ask` any address.
const person = () => {
  const p = {
    cookie: "",
    id: "",
    async ask(path, options = {}) {
      const headers = { ...(options.headers ?? {}), ...(p.cookie ? { cookie: p.cookie } : {}) };
      return fetch(base + path, { redirect: "manual", ...options, headers });
    },
    async call(fn, args = []) {
      const r = await p.ask(`/rpc/${fn}`, { method: "POST", body: JSON.stringify(args) });
      const set = r.headers.get("set-cookie");
      if (set) p.cookie = set.split(";")[0];
      const answer = await r.json();
      return r.status == 200 ? answer.v : `${r.status} ${answer.e}`;
    },
    async join(name) {
      p.id = (await p.call("auth.signUp", [`${name}@example.test`, "a long password"])).id;
      await p.call("Member.add", [{ name }]);
      return p;
    },
  };
  return p;
};

const ada = await person().join("ada");
const bob = await person().join("bob");
const nobody = person();
const t = { base, sleep, say, person, ada, bob, nobody, data: process.argv[2] };
for (const [name, part] of Object.entries(parts)) {
  console.log(`-- ${name}`);
  try {
    await part(t);
  } catch (e) {
    console.log(`${name} broke: ${e?.stack ?? e}`);
  }
}
process.exit(0);
