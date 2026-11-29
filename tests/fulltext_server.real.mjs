// The back end of tests/fulltext_server/app.mote, asked directly as any program could:
// full-text search on a model, by two people and by nobody, and what none of them
// can find out through it.
//
//   MOTE=<the compiler> node fulltext_server.real.mjs
import { execFileSync } from "node:child_process";

const base = "http://localhost:5815";
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
// Every answer's status, for the end: none may be a fault, none may quote SQLite.
const seen = { statuses: new Set(), texts: [] };
const person = () => {
  let cookie = "";
  const raw = async (fn, args = []) => {
    const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: cookie ? { cookie } : {} });
    const set = r.headers.get("set-cookie");
    if (set) cookie = set.split(";")[0];
    const text = await r.text();
    seen.statuses.add(r.status);
    seen.texts.push(text);
    let answer = {};
    try {
      answer = JSON.parse(text);
    } catch {}
    return { status: r.status, v: answer.v, e: answer.e ?? text };
  };
  const call = async (fn, args) => {
    const r = await raw(fn, args);
    return r.status == 200 ? r.v : `${r.status} ${r.e}`;
  };
  return { call, raw };
};
const ada = person();
const bo = person();
const nobody = person();
// A found row in a line: its number, its rank, its snippet.
const row = (r) => `${r.n} ${r.rank.toFixed(4)} ${JSON.stringify(r.snippet)}`;
const rows = (got) => (Array.isArray(got) ? (got.length ? got.map(row).join(" | ") : "nothing") : got);
const ns = (got) => (Array.isArray(got) ? `[${got.map((r) => r.n).join(" ")}]` : got);
const same = (a, b) => JSON.stringify(a) == JSON.stringify(b);

await ada.call("auth.signUp", ["ada@search.test", "password of ada"]);
await bo.call("auth.signUp", ["bo@search.test", "password of bo"]);
const adaId = (await ada.call("Member.add", [{ name: "Ada" }])).id;
const boId = (await bo.call("Member.add", [{ name: "Bo" }])).id;
const general = (await ada.call("Channel.add", [{ name: "general" }])).id;
const said = [
  [ada, { n: 1, text: "The quick brown fox jumps over the lazy dog." }],
  [ada, { n: 2, text: "A fox and a hound; the fox again, and a third fox.", title: "Foxes" }],
  [ada, { n: 3, text: "Lazy dogs sleep all day." }],
  [ada, { n: 4, text: "Füchse: ein Fox im Café, mit Résumé." }],
  [ada, { n: 5, text: "Foxglove grows where the fox goes, said the gardener, at some length, on a long walk through the wood that took the whole of the afternoon and most of the evening." }],
  [bo, { n: 6, text: "Bo saw a fox today." }],
  [bo, { n: 7, text: "狐狸 と きつね 🦊 fox" }],
];
const ids = {};
for (const [who, m] of said) ids[m.n] = (await who.call("Message.add", [{ channel: general, ...m }])).id;

console.log("-- a search: words, a phrase, a prefix, an exclusion; the rank and the snippet");
const marked = { snippet: { mark: "*", around: 6 } };
say("bo: fox", rows(await bo.call("Message.search", ["fox", {}, marked])));
say("bo: fox, by n", rows(await bo.call("Message.search", ["fox", {}, { ...marked, order: "n" }])));
say("bo: fox, by n downwards, two", rows(await bo.call("Message.search", ["fox", {}, { ...marked, order: "n desc", limit: 2 }])));
say('bo: "quick brown"', rows(await bo.call("Message.search", ['"quick brown"', {}, marked])));
say('bo: "brown quick"', rows(await bo.call("Message.search", ['"brown quick"', {}, marked])));
say("bo: fox -hound -dog", rows(await bo.call("Message.search", ["fox -hound -dog", {}, marked])));
say('bo: fox -"lazy dog"', ns(await bo.call("Message.search", ['fox -"lazy dog"', {}, { order: "n" }])));
say("bo: fox*", ns(await bo.call("Message.search", ["fox*", {}, { order: "n" }])));
say("bo: lazy dog* (both words)", ns(await bo.call("Message.search", ["lazy dog*", {}, { order: "n" }])));
say("bo: FUCHSE cafe resume (case and accents do not count)", rows(await bo.call("Message.search", ["FUCHSE cafe resume", {}, marked])));
say("bo: 狐狸", ns(await bo.call("Message.search", ["狐狸", {}, { order: "n" }])));
say("bo: the title is searched too, and may be what is quoted", rows(await bo.call("Message.search", ["foxes", {}, { snippet: { field: "title", mark: "*" } }])));
say("bo: with a filter", ns(await bo.call("Message.search", ["fox", { from: boId }, { order: "n" }])));
say("bo: with any:", ns(await bo.call("Message.search", ["fox", { any: [{ n: 1 }, { n: 6 }] }, { order: "n" }])));
say("bo: with no mark, the snippet is plain", rows(await bo.call("Message.search", ["hound"])));
say("bo: counted", await bo.call("Message.searchCount", ["fox"]));
say("bo: counted with a filter", await bo.call("Message.searchCount", ["fox", { from: boId }]));
say("bo: nothing to find gives nothing, and is no failure", [await bo.call("Message.search", [""]), await bo.call("Message.searchCount", ["  "]), await bo.call("Message.search", ["-fox"]), await bo.call("Message.searchCount", ['-"a fox"'])]);

console.log("-- what Bo has before there is anything he may not read");
const ask = async (who) => ({
  ranked: await who.call("Message.search", ["fox", {}, marked]),
  byN: await who.call("Message.search", ["fox", {}, { ...marked, order: "n" }]),
  two: await who.call("Message.search", ["fox quick"]),
  count: await who.call("Message.searchCount", ["fox"]),
});
// A list in pages of two, each after the last row of the one before.
const paged = async (who, options) => {
  const all = [];
  for (let i = 0; i < 20; i++) {
    const page = await who.call("Message.search", ["fox", {}, { ...options, limit: 2, after: all.at(-1) }]);
    if (!Array.isArray(page)) return page;
    if (!page.length) break;
    all.push(...page);
  }
  return all;
};
const before = await ask(bo);
const pagesBefore = { ranked: await paged(bo, marked), byN: await paged(bo, { ...marked, order: "n" }), byKey: await paged(bo, { ...marked, order: "n desc" }) };
say("bo: fox, ranked", ns(before.ranked));
say("pages of two, each after the last, give the same rows in the same order", [same(pagesBefore.ranked, before.ranked), same(pagesBefore.byN, before.byN), same(pagesBefore.byKey, [...before.byN].reverse())]);
say("after: a key (not a row) pages the same", same(await bo.call("Message.search", ["fox", {}, { ...marked, limit: 2, after: before.ranked[1].id }]), before.ranked.slice(2, 4)));

console.log("-- a private channel Bo is not in: its rows hold the same words");
const den = (await ada.call("Channel.add", [{ name: "den", private: true }])).id;
await ada.call("Seat.add", [{ channel: den, who: adaId }]);
ids[10] = (await ada.call("Message.add", [{ channel: den, n: 10, text: "The secret fox plan: the codeword is marzipan.", title: "fox fox fox" }])).id;
ids[11] = (await ada.call("Message.add", [{ channel: den, n: 11, text: "Another fox, quick, in the den." }])).id;
say("ada: fox", ns(await ada.call("Message.search", ["fox", {}, { order: "n" }])));
say("ada: counted", await ada.call("Message.searchCount", ["fox"]));
say("ada: marzipan", rows(await ada.call("Message.search", ["marzipan", {}, marked])));
say("bo: fox, by n", ns(await bo.call("Message.search", ["fox", {}, { order: "n" }])));
say("bo: counted", await bo.call("Message.searchCount", ["fox"]));
say("bo: marzipan, codeword, den", [await bo.call("Message.search", ["marzipan"]), await bo.call("Message.searchCount", ["codeword"]), await bo.call("Message.search", ["den"]), await bo.call("Message.search", ["marz*"])]);
say("bo: narrowed to the den by a filter", [await bo.call("Message.search", ["fox", { channel: den }]), await bo.call("Message.searchCount", ["fox", { channel: den }]), await bo.call("Message.search", ["fox", { id: ids[10] }])]);
say("nobody (signed out): fox, by n", ns(await nobody.call("Message.search", ["fox", {}, { order: "n" }])));
say("nobody: counted, and marzipan", [await nobody.call("Message.searchCount", ["fox"]), await nobody.call("Message.search", ["marzipan"])]);
const after1 = await ask(bo);
say("bo: every rank, snippet, order and count is what it was", same(after1, before));

console.log("-- six hundred more rows he may not read, each with those words");
say("ada floods the den", await ada.call("flood", [den, 600, "fox fox quick brown fox"]));
say("ada: counted", await ada.call("Message.searchCount", ["fox"]));
const after2 = await ask(bo);
say("bo: every rank, snippet, order and count is what it was", same(after2, before));
say("bo: fox, ranked", rows(after2.ranked));
const pagesAfter = { ranked: await paged(bo, marked), byN: await paged(bo, { ...marked, order: "n" }), byKey: await paged(bo, { ...marked, order: "n desc" }) };
say("bo: his pages are what they were", same(pagesAfter, pagesBefore));
say("bo: a limit is filled from his own rows", ns(await bo.call("Message.search", ["fox", {}, { order: "n desc", limit: 3 }])));
const texts = JSON.stringify([after2, pagesAfter, await bo.call("Message.search", ["fox quick brown", {}, { limit: 200, snippet: { around: 64 } }]), await bo.call("Message.search", ["the", {}, { limit: 200, snippet: { around: 64 } }])]);
say("nothing Bo was given holds a word of the den", !/marzipan|codeword|secret|den\b/i.test(texts));

console.log("-- paging after a row he may not read is paging after a row that is not there");
const never = "00000000-0000-4000-8000-000000000000";
for (const order of ["rank", "n", "n desc"]) {
  const hidden = await bo.call("Message.search", ["fox", {}, { order, after: ids[10] }]);
  const none = await bo.call("Message.search", ["fox", {}, { order, after: never }]);
  say(`order ${order}: after the den's row, and after a key that never was`, `${ns(hidden)} and ${ns(none)}; the same: ${same(hidden, none)}`);
}
say("ada may page after it", ns(await ada.call("Message.search", ["fox", { n: { before: 100 } }, { order: "n", after: ids[10] }])));
say("after a row the words do not find (ranked)", ns(await bo.call("Message.search", ["fox", {}, { after: ids[3] }])));
say("after something that is no key", [await bo.call("Message.search", ["fox", {}, { after: 7 }]), await bo.call("Message.search", ["fox", {}, { after: {} }]), await bo.call("Message.search", ["fox", {}, { order: "n", after: [] }])]);

console.log("-- a rule that follows a reference (Note: its channel is open, or one's own)");
await ada.call("Note.add", [{ channel: general, body: "Notes on the fox, for everyone." }]);
await ada.call("Note.add", [{ channel: den, about: ids[10], body: "Notes on the fox, for the den: marzipan." }]);
const notes = (got) => (Array.isArray(got) ? got.map((r) => r.snippet) : got);
say("ada", notes(await ada.call("Note.search", ["fox", {}, { order: "body" }])));
say("bo", notes(await bo.call("Note.search", ["fox", {}, { order: "body" }])));
say("bo: counted, and marzipan", [await bo.call("Note.searchCount", ["fox"]), await bo.call("Note.searchCount", ["marzipan"]), await bo.call("Note.search", ["marzipan"])]);
say("nobody", notes(await nobody.call("Note.search", ["fox"])));

console.log("-- an index and no read rule: there is no such call");
for (const fn of ["Ledger.search", "Ledger.searchCount", "Ledger.find"]) {
  const r = await bo.raw(fn, ["fox"]);
  say(fn, `${r.status} ${r.e}`);
}
say("the back end's own code searches it", await bo.call("ledger", ["fox paid"]));
say("a model with no index has no search", `${(await bo.raw("Doc.search", ["fox"])).status}, ${(await bo.raw("Member.searchCount", ["ada"])).status}`);

console.log("-- what is hidden or private is not in the index, and cannot be quoted, filtered or ordered by");
for (const field of ["secret", "mine", "channel", "id", "rowid", "nothing"]) say(`snippet of ${field}`, await bo.call("Message.search", ["fox", {}, { snippet: { field } }]));
say("snippet.field that is no text", await bo.call("Message.search", ["fox", {}, { snippet: { field: 0 } }]));
say("a filter on the hidden field", await bo.call("Message.search", ["fox", { secret: "" }]));
say("…as find says it", await bo.call("Message.find", [{ secret: "" }]));
say("counted with it", await bo.call("Message.searchCount", ["fox", { secret: "" }]));
say("ordered by it, or by the private one", [await bo.call("Message.search", ["fox", {}, { order: "secret" }]), await bo.call("Message.search", ["fox", {}, { order: "mine" }])]);
const mineOf = async (who, id) => [ns(await who.call("Message.search", ["fox", { mine: id }, { order: "n" }])), await who.call("Message.searchCount", ["fox", { mine: id }])];
const foundOf = async (who, id) => (await who.call("Message.find", [{ mine: id, n: [1, 2, 4, 5, 6, 7] }, { order: "n" }])).map((r) => r.n);
say("bo filters on the private field with Ada's id (as find: only his own rows could pass)", [await mineOf(bo, adaId), await foundOf(bo, adaId)]);
say("…with his own", [await mineOf(bo, boId), await foundOf(bo, boId)]);
say("…with none, and signed out with Ada's", [await mineOf(bo, null), await mineOf(nobody, adaId)]);
const got = await bo.call("Message.search", ["fox", {}, { order: "n" }]);
say("the rows Bo is given: the hidden field is not there; the private one only on his own", got.map((r) => `${r.n}:${"secret" in r ? "secret!" : ""}${r.mine == null ? "" : r.mine == boId ? "mine" : "someone's!"}`).join(" "));

console.log("-- the caps, and options that are not there");
const tries = [
  ["limit 200", ["fox", {}, { limit: 200 }]],
  ["limit 201", ["fox", {}, { limit: 201 }]],
  ["limit -1", ["fox", {}, { limit: -1 }]],
  ["limit 1.5", ["fox", {}, { limit: 1.5 }]],
  ["limit 0", ["fox", {}, { limit: 0 }]],
  ["around 64", ["fox", {}, { snippet: { around: 64 } }]],
  ["around 65", ["fox", {}, { snippet: { around: 65 } }]],
  ["around 0", ["fox", {}, { snippet: { around: 0 } }]],
  ["around 2.5", ["fox", {}, { snippet: { around: 2.5 } }]],
  ["a mark of 33 letters", ["fox", {}, { snippet: { mark: "<".repeat(33) } }]],
  ["a mark that is markup (it is text, and the page's to show as text)", ["hound", {}, { snippet: { mark: "<b>", around: 3 } }]],
  ["16 words", [Array.from({ length: 16 }, (_, i) => `w${i}`).join(" ")]],
  ["17 words", [Array.from({ length: 17 }, (_, i) => `w${i}`).join(" ")]],
  ["500 letters", ["fox " + "x".repeat(496)]],
  ["501 letters", ["fox " + "x".repeat(497)]],
  ["10,000 letters", ["fox ".repeat(2500)]],
  ["f* (a prefix of one letter)", ["f*"]],
  ["fo*", ["fo*", {}, { order: "n" }]],
  ["order: bm25", ["fox", {}, { order: "bm25" }]],
  ["order: rank desc", ["fox", {}, { order: "rank desc" }]],
  ["option last", ["fox", {}, { last: 2 }]],
  ["option with", ["fox", {}, { with: ["from"] }]],
  ["option offset", ["fox", {}, { offset: 2 }]],
  ["snippet.column", ["fox", {}, { snippet: { column: "secret" } }]],
  ["words that are a number", [7]],
  ["words that are a list", [["fox"]]],
  ["no words at all", []],
  ["options that are a list", ["fox", {}, []]],
  ["a filter that is text", ["fox", "secret"]],
  ["a fourth argument", ["fox", {}, {}, { door: 0 }]],
];
for (const [what, args] of tries) {
  const r = await bo.raw("Message.search", args);
  say(what, r.status == 200 ? `${r.v.length} found${what.includes("markup") ? `: ${r.v.map((x) => x.snippet).join(" | ")}` : ""}` : `${r.status} ${r.e}`);
}
say("counted: 17 words, 501 letters, f*", [await bo.call("Message.searchCount", [Array.from({ length: 17 }, (_, i) => `w${i}`).join(" ")]), await bo.call("Message.searchCount", ["x".repeat(501)]), await bo.call("Message.searchCount", ["f*"])]);

console.log("-- the index's own syntax, typed by the page: words like any others");
const hostile = [
  "text: marzipan",
  "text:fox",
  "title : fox",
  "{text title}: fox",
  "- text: fox",
  "NEAR(fox quick, 2)",
  "NEAR(fox marzipan)",
  "fox OR marzipan",
  "fox AND quick",
  "fox NOT quick",
  "fox NOT",
  "AND",
  "OR NOT NEAR",
  '"unbalanced fox',
  'fox "',
  '"',
  '""',
  '"""',
  "*",
  "**",
  "-",
  "--",
  "-*",
  "- fox",
  "^fox",
  "^",
  "fox + quick",
  "(fox",
  "fox)",
  "((((((((",
  "fox^2",
  "fox:",
  ":fox",
  "'; DROP TABLE Message; --",
  '"; DROP TABLE "Message_fts"; --',
  "fox\u0000marzipan",
  "\u0000",
  "fox\u0001\u0002quick",
  '"fox\u0000quick"',
  "fox\\",
  "fox%",
  "f_x",
  "rank",
  "rowid:1",
  "Message_fts",
  "fox*quick",
  "fox**",
  '"fox"*',
  "🦊",
  "🦊 fox",
  "\ud83e",
  "fox​quick",
  "ｆｏｘ",
];
const shown = (s) => JSON.stringify(s);
let faults = 0;
for (const q of hostile) {
  const r = await bo.raw("Message.search", [q, {}, { order: "n" }]);
  const c = await bo.raw("Message.searchCount", [q]);
  if (r.status != 200 && r.status != 422) faults += 1;
  if (c.status != 200 && c.status != 422) faults += 1;
  say(shown(q), r.status == 200 ? `${ns(r.v)}, counted ${c.v}` : `${r.status} ${r.e}`);
}
say("answers that were neither rows nor a said failure", faults);
say("the table is still there, with Ada's rows", await ada.call("Message.count", [{ channel: general }]));

console.log("-- the index follows every write");
const z = await ada.call("Message.add", [{ channel: general, n: 20, text: "A zebra crossing." }]);
say("added: zebra", ns(await bo.call("Message.search", ["zebra"])));
await ada.call("Message.set", [z.id, { text: "An okapi crossing." }]);
say("changed: zebra, okapi", [ns(await bo.call("Message.search", ["zebra"])), ns(await bo.call("Message.search", ["okapi"]))]);
await ada.call("Message.set", [z.id, { title: "Stripes" }]);
say("another field of the index changed: stripes, okapi", [ns(await bo.call("Message.search", ["stripes"])), await bo.call("Message.searchCount", ["okapi"])]);
say("changed by SQL, around the model", await ada.call("rawEdit", [z.id, "A wombat walks."]));
say("okapi, wombat", [ns(await bo.call("Message.search", ["okapi"])), ns(await bo.call("Message.search", ["wombat"]))]);
await ada.call("Message.del", [z.id]);
say("removed: wombat, stripes", [ns(await bo.call("Message.search", ["wombat"])), await bo.call("everyCount", ["stripes"])]);
say("a block that fails after it wrote", await ada.call("undone", [general, "A numbat, briefly."]));
say("numbat, for the page and for the back end's own code", [ns(await ada.call("Message.search", ["numbat"])), await ada.call("everyCount", ["numbat"])]);
const temp = (await ada.call("Channel.add", [{ name: "temp" }])).id;
const q1 = await ada.call("Message.add", [{ channel: temp, n: 30, text: "A quagga, once." }]);
await ada.call("Note.add", [{ channel: general, about: q1.id, body: "A note about the quagga message." }]);
await ada.call("Note.add", [{ channel: temp, body: "A quagga note that goes with its channel." }]);
say("before the channel goes: quagga in messages, in notes", [await ada.call("everyCount", ["quagga"]), await ada.call("Note.searchCount", ["quagga"])]);
say("the channel is removed", await ada.call("Channel.del", [temp]));
say("its messages went with it (cascade): quagga", await ada.call("everyCount", ["quagga"]));
const left = await ada.call("Note.search", ["quagga"]);
say("the note in another channel that pointed at one stays, pointing at none (clear), and is still found", left.map((n) => `${n.snippet} about: ${n.about}`));
say("SQLite's own check", await ada.call("sound", []));

console.log("-- let in, and let go");
const seat = await ada.call("Seat.add", [{ channel: den, who: boId }]);
say("ada seats Bo in the den; bo: marzipan", rows(await bo.call("Message.search", ["marzipan", {}, marked])));
say("bo: counted fox", await bo.call("Message.searchCount", ["fox"]));
say("ada takes the seat away", await ada.call("Seat.del", [seat.id]));
say("bo's very next search: marzipan", [await bo.call("Message.search", ["marzipan"]), await bo.call("Message.searchCount", ["marzipan"])]);
say("bo: everything is what it was", same(await ask(bo), before));

console.log("-- in a server fn: .as(me) is the page's answer, the plain call sees all");
const viaFn = await bo.call("asMe", ["fox", "*"]);
const viaPage = (await bo.call("Message.search", ["fox", {}, { snippet: { mark: "*" } }])).map((r) => ({ id: r.id, text: r.text, rank: r.rank, snippet: r.snippet }));
say("Message.as(me).search for Bo is what his page is given", same(viaFn, viaPage));
say("counted: as Bo, as Ada, as nobody; and by the back end's own code", [await bo.call("asMeCount", ["fox"]), await ada.call("asMeCount", ["fox"]), await nobody.call("asMeCount", ["fox"]), await bo.call("everyCount", ["fox"])]);
say("the plain call is given every row that holds the word, whoever calls", (await bo.call("everything", ["fox"])).length);
const every = await bo.call("everything", ["marzipan"]);
say("the plain call finds the den's row; what it returns to the page is without the hidden field, and with the private one only where it is the caller's", every.map((r) => `${r.n} ${"secret" in r ? "secret!" : "no secret"} mine:${r.mine} ${JSON.stringify(r.snippet)}`));

console.log("-- rows kept for the next build (tests/fulltext_server/v2.mote)");
for (const body of ["An old document about the heron.", "Another, about the heron and the bittern.", "One about neither."]) await bo.call("Doc.add", [{ body }]);
for (const body of ["A memo on the curlew.", "A memo on nothing much."]) await bo.call("Memo.add", [{ body }]);
say("Doc has no index yet", `${(await bo.raw("Doc.search", ["heron"])).status}; Memo has: ${await bo.call("Memo.searchCount", ["curlew"])}`);

console.log("-- every answer above");
say("statuses seen", [...seen.statuses].sort());
say("answers that quote SQLite (fts5, syntax error, no such column, SQLITE)", seen.texts.filter((t) => /fts5|syntax error|no such (column|table)|SQLITE|unterminated|malformed/i.test(t)).length);

console.log("-- what is typed, and what the index is asked (the runtime's part MDQ, by itself)");
const source = execFileSync(process.env.MOTE, ["runtime", "MDQ"], { encoding: "utf8" });
const MDQ = new Function(`${source};return MDQ`)();
const asked = (text, most = [500, 16]) => {
  try {
    return MDQ(text, most) || "(nothing to find)";
  } catch (e) {
    return `refused${e.said ? "" : " (a fault!)"}: ${e.message}`;
  }
};
const typed = [
  "fox",
  "quick  brown\tfox\n",
  '"quick brown" fox',
  "fox -hound",
  'fox -"lazy dog" -cat',
  "fox*",
  '-fox* quick',
  "well-known",
  "don't",
  "a.b.c@example.test",
  '"unbalanced fox',
  'fox"quick',
  '"a" "b"',
  '""',
  '"',
  '" "',
  '"-"',
  '-""',
  "*",
  "**",
  "a*",
  "ab*",
  "a-b*",
  '"ab"*',
  "ab**",
  "*ab",
  "a*b",
  "-",
  "--",
  "---fox",
  "- fox",
  "-fox",
  "fox -",
  "fox-",
  "AND OR NOT NEAR",
  "fox AND quick",
  "fox OR quick",
  "NOT fox",
  "NEAR(fox quick, 5)",
  "text:fox",
  "text : fox",
  "{text title}:fox",
  "^fox",
  "fox + quick",
  "(fox OR quick) AND brown",
  "'; DROP TABLE Message; --",
  'fox" OR "1"="1',
  "fox\u0000quick",
  '"fox\u0000quick"',
  "\u0000",
  "fox\u001fquick\u007f",
  "fox quick brown　dog",
  "Füchse café RÉSUMÉ",
  "été",
  "狐狸 きつね",
  "🦊",
  "🦊fox",
  "٣ ３ ½",
  "ｆｏｘ",
  "fox\\quick",
  "\ud83e",
  "…",
  "!!! ??? ...",
];
for (const t of typed) say(shown(t), asked(t));
say("500 letters", asked("ab ".repeat(8) + "x".repeat(476)).replace(/x+/, "x…"));
say("501 letters", asked("x".repeat(501)));
say("a megabyte", asked("fox ".repeat(250000)));
say("16 terms", asked(Array.from({ length: 16 }, (_, i) => `t${i}`).join(" ")).split(" AND ").length);
say("17 terms", asked(Array.from({ length: 17 }, (_, i) => `t${i}`).join(" ")));
say("17 terms, 9 of them exclusions", asked(Array.from({ length: 17 }, (_, i) => `${i % 2 ? "-" : ""}t${i}`).join(" ")));
say("16 terms and any number that hold no letter", asked(Array.from({ length: 16 }, (_, i) => `t${i} ! -`).join(" ")).split(" AND ").length);
say("not text: a number, none, a list, a record", [asked(7), asked(null), asked(["fox"]), asked({ length: 3 })]);
// Whatever is typed, what is asked is only quoted terms and the operators written by the parser.
const shape = /^(?:"[^"\u0000]*"\*?(?: AND "[^"\u0000]*"\*?)*|\("[^"\u0000]*"\*?(?: AND "[^"\u0000]*"\*?)*\) NOT \("[^"\u0000]*"\*?(?: OR "[^"\u0000]*"\*?)*\))$/;
let seed = 12345;
const rnd = (n) => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) % n;
const alphabet = ['"', '"', "*", "-", " ", " ", "a", "b", "fox", "AND", "OR", "NOT", "NEAR", "(", ")", ":", "^", "{", "}", "+", "\u0000", "\n", "é", "狐", "🦊", "'", ";", "\\", "%", ","];
let odd = 0;
for (let i = 0; i < 20000; i++) {
  let t = "";
  for (let j = rnd(12); j >= 0; j--) t += alphabet[rnd(alphabet.length)];
  const a = asked(t, [500, 64]);
  if (a != "(nothing to find)" && !a.startsWith("refused: a word that ends in *") && !shape.test(a)) odd += 1;
}
say("of 20000 searches made of quotes, stars, minuses, operators and brackets at random, how many asked the index anything but quoted terms", odd);
