// After tests/fulltext_server.real.mjs: the back end was built from a changed schema
// (tests/fulltext_server/v2.mote) and started again on the same data. Bo signs in and
// searches what the first build kept.
const base = "http://localhost:5815";
let cookie = "";
const call = async (fn, args = []) => {
  const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: cookie ? { cookie } : {} });
  const set = r.headers.get("set-cookie");
  if (set) cookie = set.split(";")[0];
  const answer = await r.json().catch(() => ({}));
  return r.status == 200 ? answer.v : `${r.status} ${answer.e}`;
};
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const snippets = (got) => (Array.isArray(got) ? got.map((r) => r.snippet) : got);
await call("auth.signIn", ["bo@search.test", "password of bo"]);
const mark = { order: "body", snippet: { mark: "*" } };
say("Doc was given an index: the rows kept before it are found", snippets(await call("Doc.search", ["heron", {}, mark])));
say("…and counted", [await call("Doc.searchCount", ["heron"]), await call("Doc.searchCount", ["bittern"]), await call("Doc.searchCount", ["neither"])]);
await call("Doc.add", [{ body: "A new one, about the heron too." }]);
say("…and a row added since", snippets(await call("Doc.search", ["heron", {}, mark])));
say("Memo is Jotting now: its rows are found under the new name", snippets(await call("Jotting.search", ["curlew", {}, { snippet: { mark: "*" } }])));
say("…and not under the old", await call("Memo.search", ["curlew"]));
say("Note's field has a new name: found, and quoted from it", snippets(await call("Note.search", ["fox", {}, { order: "words", snippet: { field: "words", mark: "*" } }])));
say("…the old name is no field of the index", await call("Note.search", ["fox", {}, { snippet: { field: "body" } }]));
say("…and what Bo may not read is still not found", [await call("Note.searchCount", ["marzipan"]), await call("Message.searchCount", ["marzipan"])]);
say("Message's index lost its title: a word only titles held is not found", [await call("Message.searchCount", ["foxes"]), await call("Message.search", ["fox", {}, { snippet: { field: "title" } }])]);
say("…its text is", await call("Message.searchCount", ["fox"]));
say("Ledger's index was taken away", await call("Ledger.search", ["fox"]));
say("the index tables and their triggers, each checked by SQLite against its table", (await call("kept", [])).join(" "));
