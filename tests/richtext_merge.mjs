// The merge of `richtext` edits made at once (runtime/shared/richmerge.mote, part RXO, over the
// document's own part RXM), loaded alone as `mote runtime` prints them and driven here:
//
// - the transformation, pair by pair: for a document and two edits made on it at once, the one
//   done after the other each way gives the same document (TP1), counted over random pairs;
// - copies: 3 to 5 of them edit at once, some go offline and come back, units are lost and sent
//   twice, the server numbers what reaches it; at the end every copy holds the same document,
//   the server's list replayed from nothing gives it too, and each copy's own screen did not
//   jump when someone else's edit came (the transformation and the list agree);
// - undo of one's own edits after others' have landed;
// - the cases the literature names, each printed with what it gives.
//
// Seeded: the same seed gives the same runs (every random choice, ids too, comes from it).
//   node tests/richtext_merge.mjs <RXM and RXO's JavaScript> [runs] [seed]
import { readFileSync } from "node:fs";

const src = readFileSync(process.argv[2], "utf8");
const RUNS = +(process.argv[3] ?? 3000);
const SEED = +(process.argv[4] ?? 1);

let state = SEED >>> 0;
const R = () => {
  // mulberry32
  state = (state + 0x6d2b79f5) >>> 0;
  let t = state;
  t = Math.imul(t ^ (t >>> 15), t | 1);
  t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
Math.random = R;
const { RXM, RXO } = new Function(src + "\nreturn {RXM, RXO};")();

const out = [];
const say = (...xs) => out.push(xs.join(" "));
const int = (n) => Math.floor(R() * n);
const pick = (a) => a[int(a.length)];
const J = (x) => JSON.stringify(x);
const apply = (d, ops) => RXM(5, d, ops);
const words = ["a", "b", "c", "xy", "hello ", " ", "é", "ok."];
const kinds = ["bold", "italic", "code", "link"];

function randomDoc() {
  const blocks = [];
  const n = 1 + int(5);
  for (let i = 0; i < n; i++) {
    const r = R();
    if (r < 0.12) {
      blocks.push({ kind: "picture", ref: "p" + i, alt: "pic" });
      continue;
    }
    let text = "";
    for (let k = int(4); k > 0; k--) text += pick(words);
    const marks = text.length > 1 && R() < 0.4 ? [{ kind: pick(kinds), from: 0, to: 1 + int(text.length - 1), href: "https://example.com/" + i }] : [];
    const b = { kind: r < 0.5 ? "paragraph" : r < 0.65 ? "heading" : "item", text, marks, level: int(3), list: R() < 0.5 ? "bullet" : "number" };
    if (R() < 0.2) b.quote = 1 + int(2);
    blocks.push(b);
  }
  return RXM(6, { blocks });
}

const isText = (b) => b && b.kind !== "picture";

// What the editor's removing(p, q) makes: the text between two places taken out.
function removing(doc, i, p, j, q) {
  const bs = doc.blocks;
  const a = bs[i];
  const z = bs[j];
  if (i === j) return isText(a) ? [{ op: "delete", block: a.id, at: Math.min(p, q), text: a.text.slice(Math.min(p, q), Math.max(p, q)) }] : [{ op: "remove", block: a.id }];
  const ops = [];
  if (isText(a) && p < a.text.length) ops.push({ op: "delete", block: a.id, at: p, text: a.text.slice(p) });
  for (let k = i + 1; k < j; k++) ops.push({ op: "remove", block: bs[k].id });
  if (isText(z) && q > 0) ops.push({ op: "delete", block: z.id, at: 0, text: z.text.slice(0, q) });
  if (isText(a) && isText(z)) ops.push({ op: "join", block: z.id, into: a.id });
  else if (isText(a)) ops.push({ op: "remove", block: z.id });
  else if (isText(z)) ops.push({ op: "remove", block: a.id });
  else {
    ops.unshift({ op: "add", after: a.id, value: { id: RXM(7), kind: "paragraph" } });
    ops.push({ op: "remove", block: a.id }, { op: "remove", block: z.id });
  }
  return ops;
}

// One edit as the editor would make it, on this document.
function randomEdit(doc) {
  const bs = doc.blocks;
  const texts = bs.filter(isText);
  const r = R();
  if (r < 0.3 && texts.length) {
    const b = pick(texts);
    const t = pick(words);
    const marks = R() < 0.25 ? [{ kind: pick(kinds), from: 0, to: t.length, href: "https://example.com/t" }] : [];
    return [{ op: "insert", block: b.id, at: int(b.text.length + 1), text: t, marks }];
  }
  if (r < 0.42 && texts.length) {
    const b = pick(texts);
    if (!b.text.length) return [];
    const s = int(b.text.length);
    const e = s + 1 + int(Math.min(4, b.text.length - s));
    return [{ op: "delete", block: b.id, at: s, text: b.text.slice(s, e) }];
  }
  if (r < 0.52 && texts.length) {
    const b = pick(texts);
    if (b.text.length < 1) return [];
    const s = int(b.text.length);
    const e = s + 1 + int(b.text.length - s);
    return [{ op: "mark", block: b.id, from: s, to: e, kind: pick(kinds), href: "https://example.com/m", on: R() < 0.7 }];
  }
  if (r < 0.62 && texts.length) {
    // Enter
    const b = pick(texts);
    const id = RXM(7);
    const ops = [{ op: "split", block: b.id, at: int(b.text.length + 1), id }];
    if (b.kind === "heading") ops.push({ op: "set", block: id, kind: "paragraph" });
    return ops;
  }
  if (r < 0.7) {
    // Backspace at a block's start (or Delete at one's end): joined to the one before.
    const i = 1 + int(Math.max(1, bs.length - 1));
    if (i >= bs.length || !isText(bs[i]) || !isText(bs[i - 1])) return [];
    return [{ op: "join", block: bs[i].id, into: bs[i - 1].id }];
  }
  if (r < 0.78 && bs.length > 1) {
    // A selection over blocks, taken out (and sometimes typed over).
    let i = int(bs.length);
    let j = int(bs.length);
    if (i > j) [i, j] = [j, i];
    if (i === j) j = Math.min(bs.length - 1, i + 1);
    if (i === j) return [];
    const p = isText(bs[i]) ? int(bs[i].text.length + 1) : 0;
    const q = isText(bs[j]) ? int(bs[j].text.length + 1) : 0;
    const ops = removing(doc, i, p, j, q);
    if (R() < 0.4 && isText(bs[i]) && ops.some((o) => o.op === "join")) ops.push({ op: "insert", block: bs[i].id, at: p, text: pick(words), marks: [] });
    return ops;
  }
  if (r < 0.86 && bs.length) {
    const b = pick(bs);
    if (!isText(b)) return [{ op: "set", block: b.id, alt: pick(["a", "b", "c"]) }];
    const s = R();
    if (s < 0.25) return [{ op: "set", block: b.id, kind: "heading", level: 1 + int(3) }];
    if (s < 0.5) return [{ op: "set", block: b.id, kind: "item", list: pick(["bullet", "number"]), level: b.kind === "item" ? b.level : 0 }];
    if (s < 0.65) return [{ op: "set", block: b.id, kind: "paragraph" }];
    if (s < 0.8) return [{ op: "set", block: b.id, level: int(6) }];
    return [{ op: "set", block: b.id, quote: int(3) }];
  }
  if (r < 0.92) {
    const after = R() < 0.15 || !bs.length ? null : pick(bs).id;
    const value = R() < 0.5 ? { id: RXM(7), kind: "picture", ref: "r" + int(99), alt: "p" } : { id: RXM(7), kind: "paragraph", text: pick(words), marks: [] };
    return [{ op: "add", after, value }];
  }
  if (bs.length > 1) {
    const b = pick(bs);
    if (!isText(b) && R() < 0.5) {
      // A picture dragged elsewhere.
      const to = pick(bs.filter((x) => x.id !== b.id));
      return [{ op: "remove", block: b.id }, { op: "add", after: to.id, value: b }];
    }
    return [{ op: "remove", block: b.id }];
  }
  return [];
}

const opsOf = (ops) => [...new Set(ops.map((o) => o.op))].sort().join("+");

// --- 1. pairs: TP1 --------------------------------------------------------------------------
{
  const N = RUNS * 10;
  let bad = 0;
  const where = new Map();
  let first = null;
  for (let k = 0; k < N; k++) {
    const d = randomDoc();
    const a = apply(d, randomEdit(d))[2];
    const b = apply(d, randomEdit(d))[2];
    const [a2, b2] = RXO(0, a, b);
    const left = apply(apply(d, b)[0], a2)[0];
    const right = apply(apply(d, a)[0], b2)[0];
    if (J(left) !== J(right)) {
      bad++;
      const key = opsOf(a) + " | " + opsOf(b);
      where.set(key, (where.get(key) ?? 0) + 1);
      if (!first) first = { d, a, b, left, right };
    }
  }
  say(`pairs of edits made at once, each done after the other both ways: ${N}, not the same document: ${bad}`);
  for (const [k, n] of [...where].sort((x, y) => y[1] - x[1])) say(`  ${n} of ${k}`);
  if (first && process.env.SHOW) console.error(J(first));
}

const jumpKinds = new Map();
const jumpAll = [];
// --- 2. copies at once ----------------------------------------------------------------------
function simulate(run) {
  const start = randomDoc();
  const n = 3 + int(3);
  const server = [];
  const reps = [];
  for (let i = 0; i < n; i++) reps.push({ copy: RXO(1, { seq: 0, doc: start }), online: true, outbox: [], at: 0, undos: [], redos: [] });
  let jumps = 0;
  let landed = 0;
  let undone = 0;
  let lost = 0;
  let twice = 0;
  const take = (r, entries) => {
    const before = r.copy.doc;
    r.prevFlying = r.copy.flying?.ops;
    r.prevWaiting = r.copy.waiting;
    r.prevBase = r.copy.base;
    r.copy = RXO(3, r.copy, entries);
    const came = r.copy.came;
    if (came && came.length) {
      landed++;
      if (J(apply(before, came)[0]) !== J(r.copy.doc)) {
        jumps++;
        if (process.env.JUMPS) {
          const mine = (r.prevFlying ?? []).concat(r.prevWaiting ?? []);
          const key = opsOf(mine) + " | " + opsOf(entries.flatMap((e) => e.ops ?? []));
          jumpKinds.set(key, (jumpKinds.get(key) ?? 0) + 1);
          jumpAll.push({ size: J(mine).length + J(entries).length, before, mine, entries: entries.map((e) => ({ by: e.by === r.copy.by ? "ME" : e.by, ops: e.ops, seq: e.seq, parent: e.parent })), came, after: r.copy.doc, base: r.prevBase });
        }
      }
      [r.undos, r.redos] = RXO(6, r.undos, r.redos, came);
    }
    if (r.copy.out) r.outbox.push(r.copy.out);
  };
  const edit = (r, ops, undo) => {
    const res = apply(r.copy.doc, ops);
    if (!res[2].length) return;
    r.copy = RXO(2, r.copy, res[2]);
    if (!undo) r.undos.push({ ops: res[2], back: res[1] });
    if (r.copy.out) r.outbox.push(r.copy.out);
  };
  const steps = 20 + int(40);
  for (let s = 0; s < steps; s++) {
    const r = pick(reps);
    const x = R();
    if (x < 0.4) edit(r, randomEdit(r.copy.doc));
    else if (x < 0.47 && r.undos.length) {
      const e = r.undos.pop();
      edit(r, e.back, true);
      undone++;
    } else if (x < 0.7) {
      if (r.online && r.outbox.length) {
        const u = r.outbox[0];
        const y = R();
        if (y < 0.05) {
          lost++; // sent, never stored: it is sent again when it is back
        } else {
          server.push({ ...u, seq: server.length + 1 });
          if (y < 0.12) twice++;
          else r.outbox.shift();
        }
      }
    } else if (x < 0.92) {
      if (r.online && r.at < server.length) {
        const k = 1 + int(server.length - r.at);
        take(r, server.slice(r.at, r.at + k));
        r.at += k;
      }
    } else r.online = !r.online;
  }
  // Everyone back; what was not stored is sent again (as the page would, after a failed call).
  for (const r of reps) {
    r.online = true;
    if (r.copy.flying && !r.outbox.length) r.outbox.push({ by: r.copy.by, n: r.copy.flying.n, parent: r.copy.flying.parent, ops: r.copy.flying.ops });
  }
  for (let round = 0; round < 50; round++) {
    let moved = false;
    for (const r of reps) {
      while (r.outbox.length) {
        server.push({ ...r.outbox.shift(), seq: server.length + 1 });
        moved = true;
      }
    }
    for (const r of reps) {
      if (r.at < server.length) {
        take(r, server.slice(r.at));
        r.at = server.length;
        moved = true;
      }
    }
    if (!moved) break;
  }
  const docs = reps.map((r) => J(r.copy.doc));
  const fresh = RXO(3, RXO(1), [{ seq: 0, doc: start }, ...server]);
  const settled = reps.every((r) => !r.copy.flying && !r.copy.waiting.length);
  const same = docs.every((d) => d === docs[0]) && J(fresh.doc) === docs[0];
  const whole = J(RXM(6, reps[0].copy.doc)) === docs[0];
  return { same, settled, whole, jumps, landed, undone, lost, twice, entries: server.length, copies: n, run, docs };
}
{
  let same = 0;
  let settled = 0;
  let whole = 0;
  let jumps = 0;
  let landed = 0;
  let undone = 0;
  let lost = 0;
  let twice = 0;
  let entries = 0;
  let firstBad = null;
  const t0 = Date.now();
  for (let k = 0; k < RUNS; k++) {
    const r = simulate(k);
    if (r.same) same++;
    else if (!firstBad) firstBad = r;
    if (r.settled) settled++;
    if (r.whole) whole++;
    jumps += r.jumps;
    landed += r.landed;
    undone += r.undone;
    lost += r.lost;
    twice += r.twice;
    entries += r.entries;
  }
  say(`runs of 3 to 5 copies editing at once, going offline and back: ${RUNS}`);
  say(`  every copy the same document, and the server's list replayed from nothing gives it: ${same} of ${RUNS}`);
  say(`  nothing left unsent: ${settled} of ${RUNS}; a document as RXM makes one whole: ${whole} of ${RUNS}`);
  say(`  units lost on the way and sent again: ${lost}; stored twice: ${twice}; undone: ${undone}`);
  say(`  others' edits landing on a copy with edits of its own not yet in the list: ${landed} times; its screen then not what the list gives: ${jumps}`);
  if (firstBad) say(`  first run not the same: ${firstBad.run}`);
  if (process.env.JUMPS) {
    for (const [k, n] of [...jumpKinds].sort((x, y) => y[1] - x[1]).slice(0, 30)) console.error(n, k);
    const short = (d) => d.blocks.map((b) => b.id.slice(0, 3) + ":" + (b.kind === "picture" ? "[pic]" : b.text)).join(" / ");
    const op = (o) => o.op + " " + (o.block ?? "").slice(0, 3) + (o.into ? ">" + o.into.slice(0, 3) : "") + (o.id ? ">" + o.id.slice(0, 3) : "") + (o.after !== undefined ? " after " + String(o.after).slice(0, 3) : "") + (o.value?.id ? " v" + o.value.id.slice(0, 3) : "") + (o.at !== undefined ? " @" + o.at : "") + (o.text ? ' "' + o.text + '"' : "") + (o.from !== undefined ? ` ${o.from}-${o.to}` : "");
    for (const j of jumpAll.sort((a, b) => a.size - b.size).slice(0, +process.env.JUMPS)) {
      console.error("---\nbase   " + short(j.base) + "\nbefore " + short(j.before) + "\nmine   " + j.mine.map(op).join("; "));
      for (const e of j.entries) console.error("entry " + e.seq + " p" + e.parent + " " + e.by.slice(0, 3) + ": " + (e.ops ?? []).map(op).join("; "));
      console.error("came   " + j.came.map(op).join("; ") + "\nwould  " + short(apply(j.before, j.came)[0]) + "\nafter  " + short(j.after));
    }
  }
  if (process.env.TIMES) console.error(`${entries} entries, ${Date.now() - t0} ms`);
}

// --- 3. a copy away for longer than the window ----------------------------------------------
{
  const start = RXM(6, { blocks: [{ id: "p", kind: "paragraph", text: "start" }] });
  const a = { copy: RXO(1, start) };
  const b = { copy: RXO(1, start) };
  const server = [];
  // a types, its unit is lost; a goes away.
  a.copy = RXO(2, a.copy, [{ op: "insert", block: "p", at: 5, text: " and a" }]);
  const lostUnit = a.copy.out;
  // b types 1200 units, each stored.
  for (let i = 0; i < 1200; i++) {
    b.copy = RXO(2, b.copy, [{ op: "insert", block: "p", at: 0, text: "b" }]);
    server.push({ ...b.copy.out, seq: server.length + 1 });
    b.copy = RXO(3, b.copy, server.slice(-1));
  }
  // a comes back: it takes the list, and sends its unit again, moved on.
  a.copy = RXO(3, a.copy, server);
  const again = a.copy.out;
  say(`a copy away while 1200 entries were stored: its unit sent again from entry ${again?.parent} (it was from ${lostUnit.parent})`);
  // The lost one turns up after all, too late, and the new one after it: one of them is applied.
  server.push({ ...lostUnit, seq: server.length + 1 });
  server.push({ ...again, seq: server.length + 1 });
  server.push({ ...again, seq: server.length + 1 });
  a.copy = RXO(3, a.copy, server.slice(1200));
  b.copy = RXO(3, b.copy, server.slice(1200));
  const fresh = RXO(3, RXO(1, start), server);
  const t = a.copy.doc.blocks[0].text;
  say(`  the same everywhere: ${J(a.copy.doc) === J(b.copy.doc) && J(fresh.doc) === J(a.copy.doc)}; " and a" in it once: ${t.split(" and a").length === 2}; ends "${t.slice(-12)}"`);
  // A copy started from b's snapshot takes what follows as one that saw everything does.
  const snap = RXO(4, b.copy);
  b.copy = RXO(2, b.copy, [{ op: "insert", block: "p", at: 0, text: "!" }]);
  server.push({ ...b.copy.out, seq: server.length + 1 });
  const late = RXO(3, RXO(1, snap), server.slice(snap.seq));
  const all = RXO(3, RXO(1, start), server);
  say(`  a copy started from a snapshot at entry ${snap.seq}, with ${snap.log.length} entries kept: the same as one that took the list from the start: ${J(late.doc) === J(all.doc)}`);
}

// --- 4. the cases the literature names ------------------------------------------------------
// Two (or three) copies; each edits on the same document, then the server orders what they sent
// (as given) and every copy takes the list. Prints each copy's document's text, and whether all agree.
function together(start, edits, order) {
  const copies = edits.map(() => ({ copy: RXO(1, { seq: 0, doc: start }), units: [] }));
  edits.forEach((ops, i) => {
    const c = copies[i];
    const res = apply(c.copy.doc, ops);
    c.copy = RXO(2, c.copy, res[2]);
    c.units.push(c.copy.out);
  });
  const server = order.map((i, k) => ({ ...copies[i].units[0], seq: k + 1 }));
  const shown = copies.map((c) => c.copy.doc);
  for (const c of copies) c.copy = RXO(3, c.copy, server);
  const docs = copies.map((c) => J(c.copy.doc));
  return { doc: copies[0].copy.doc, same: docs.every((d) => d === docs[0]), shown, copies };
}
const textOf = (d) => d.blocks.map((b) => (b.kind === "picture" ? "[pic]" : (b.kind === "item" ? "- " : b.kind === "heading" ? "# " : "") + b.text + (b.marks.length ? " {" + b.marks.map((m) => `${m.kind} ${m.from}-${m.to}`).join(", ") + "}" : ""))).join(" / ");
const doc = (...blocks) => RXM(6, { blocks: blocks.map((b, i) => (typeof b === "string" ? { id: "b" + (i + 1), kind: "paragraph", text: b } : { id: "b" + (i + 1), ...b })) });
const kase = (name, start, edits, orders = [[0, 1], [1, 0]]) => {
  for (const order of orders) {
    const r = together(start, edits, order);
    say(`${name} (stored ${order.map((i) => "ABC"[i]).join(" then ")}): ${textOf(r.doc)}${r.same ? "" : "   NOT THE SAME"}`);
  }
};

kase("inserts at one place", doc("hello"), [[{ op: "insert", block: "b1", at: 3, text: "XX" }], [{ op: "insert", block: "b1", at: 3, text: "YY" }]]);
kase("three inserts at one place", doc("ab"), [[{ op: "insert", block: "b1", at: 1, text: "1" }], [{ op: "insert", block: "b1", at: 1, text: "2" }], [{ op: "insert", block: "b1", at: 1, text: "3" }]], [[0, 1, 2], [2, 0, 1]]);
kase("typing into a range deleted at once", doc("hello world"), [[{ op: "delete", block: "b1", at: 3, text: "lo wo" }], [{ op: "insert", block: "b1", at: 5, text: "Z" }]]);
kase("two deletes that overlap", doc("abcdefgh"), [[{ op: "delete", block: "b1", at: 1, text: "bcde" }], [{ op: "delete", block: "b1", at: 3, text: "defg" }]]);
kase("a split and a join of one block", doc("abc", "def"), [[{ op: "split", block: "b2", at: 1, id: "n1" }], [{ op: "join", block: "b2", into: "b1" }]]);
kase("a split of the block another joins into", doc("abc", "def"), [[{ op: "split", block: "b1", at: 1, id: "n1" }], [{ op: "join", block: "b2", into: "b1" }]]);
kase("two splits at one place", doc("abcd"), [[{ op: "split", block: "b1", at: 2, id: "n1" }], [{ op: "split", block: "b1", at: 2, id: "n2" }]]);
kase("bold over text typed inside it at once", doc("hello world"), [[{ op: "mark", block: "b1", from: 0, to: 11, kind: "bold", on: true }], [{ op: "insert", block: "b1", at: 6, text: "big " }]]);
kase("bold taken off where text is typed at once", doc({ text: "hello world", marks: [{ kind: "bold", from: 0, to: 11 }] }), [[{ op: "mark", block: "b1", from: 0, to: 11, kind: "bold", on: false }], [{ op: "insert", block: "b1", at: 6, text: "big ", marks: [{ kind: "bold", from: 0, to: 4 }] }]]);
kase("two links over one another", doc("one two three"), [[{ op: "mark", block: "b1", from: 0, to: 7, kind: "link", href: "https://example.com/a", on: true }], [{ op: "mark", block: "b1", from: 4, to: 13, kind: "link", href: "https://example.com/b", on: true }]]);
kase("a block taken out while another types in it", doc("one", "two", "three"), [[{ op: "remove", block: "b2" }], [{ op: "insert", block: "b2", at: 3, text: "!" }]]);
kase("a selection over blocks deleted while another types in its middle", doc("one", "two", "three"), [removing(doc("one", "two", "three"), 0, 1, 2, 2), [{ op: "insert", block: "b2", at: 1, text: "X" }]]);
kase("a block taken out while another splits it", doc("one", "two"), [[{ op: "remove", block: "b2" }], [{ op: "split", block: "b2", at: 1, id: "n1" }]]);
kase("a heading and a list item made of one block", doc("plans"), [[{ op: "set", block: "b1", kind: "heading", level: 2 }], [{ op: "set", block: "b1", kind: "item", list: "bullet", level: 0 }]]);
kase("a list item made, and indented, at once", doc("plans"), [[{ op: "set", block: "b1", kind: "item", list: "bullet", level: 0 }], [{ op: "set", block: "b1", level: 2 }]]);
kase("two blocks put after one", doc("a"), [[{ op: "add", after: "b1", value: { id: "x", kind: "paragraph", text: "x" } }], [{ op: "add", after: "b1", value: { id: "y", kind: "paragraph", text: "y" } }]]);

// Two going on typing at one place, each before seeing the other's last: each one's words stay
// together (the other's are not put between them).
{
  const start = doc("x");
  const a = RXO(1, { seq: 0, doc: start });
  const b = RXO(1, { seq: 0, doc: start });
  const server = [];
  let ca = RXO(2, a, [{ op: "insert", block: "b1", at: 1, text: "A1" }]);
  let cb = RXO(2, b, [{ op: "insert", block: "b1", at: 1, text: "B1" }]);
  server.push({ ...ca.out, seq: 1 }, { ...cb.out, seq: 2 });
  ca = RXO(3, ca, server.slice(0, 1));
  cb = RXO(3, cb, server.slice(0, 1));
  // Each goes on after its own words (where its caret is), the one not yet having seen the other's.
  const caret = (c, own) => c.doc.blocks[0].text.indexOf(own) + own.length;
  ca = RXO(2, ca, [{ op: "insert", block: "b1", at: caret(ca, "A1"), text: "A2" }]);
  cb = RXO(2, cb, [{ op: "insert", block: "b1", at: caret(cb, "B1"), text: "B2" }]);
  if (ca.out) server.push({ ...ca.out, seq: 3 });
  ca = RXO(3, ca, server.slice(1));
  cb = RXO(3, cb, server.slice(1));
  if (cb.out) server.push({ ...cb.out, seq: server.length + 1 });
  ca = RXO(3, ca, server.slice(3));
  cb = RXO(3, cb, server.slice(3));
  const t = ca.doc.blocks[0].text;
  say(`two going on typing at one place: "${t}", the same on both: ${t === cb.doc.blocks[0].text}, each one's words together: ${t.includes("A1A2") && t.includes("B1B2")}`);
}

// Undo of one's own edit after someone else's, in one block and over a split.
{
  const start = doc("hello");
  const a = { copy: RXO(1, { seq: 0, doc: start }), undos: [], redos: [] };
  const b = { copy: RXO(1, { seq: 0, doc: start }), undos: [], redos: [] };
  const server = [];
  const edit = (r, ops) => {
    const res = apply(r.copy.doc, ops);
    r.copy = RXO(2, r.copy, res[2]);
    r.undos.push({ ops: res[2], back: res[1] });
    if (r.copy.out) server.push({ ...r.copy.out, seq: server.length + 1 });
  };
  const sync = (r) => {
    r.copy = RXO(3, r.copy, server);
    if (r.copy.came?.length) [r.undos, r.redos] = RXO(6, r.undos, r.redos, r.copy.came);
    if (r.copy.out) server.push({ ...r.copy.out, seq: server.length + 1 });
  };
  edit(a, [{ op: "insert", block: "b1", at: 5, text: " abc" }]);
  edit(b, [{ op: "insert", block: "b1", at: 0, text: "XYZ " }]);
  sync(a), sync(b), sync(a);
  edit(b, [{ op: "insert", block: "b1", at: 9, text: "-" }]);
  edit(b, [{ op: "split", block: "b1", at: 4, id: "n1" }]);
  sync(a), sync(b), sync(a);
  const before = textOf(a.copy.doc);
  const e = a.undos.pop();
  const res = apply(a.copy.doc, e.back);
  a.copy = RXO(2, a.copy, res[2]);
  if (a.copy.out) server.push({ ...a.copy.out, seq: server.length + 1 });
  sync(b), sync(a);
  say(`undo of one's own edit after another's: "${before}" becomes "${textOf(a.copy.doc)}", the other copy "${textOf(b.copy.doc)}"`);
  // And the bold one made, taken back after another typed inside it.
  const c = { copy: RXO(1, { seq: 0, doc: doc("one two") }), undos: [], redos: [] };
  const d = { copy: RXO(1, { seq: 0, doc: doc("one two") }), undos: [], redos: [] };
  server.length = 0;
  edit(c, [{ op: "mark", block: "b1", from: 0, to: 7, kind: "bold", on: true }]);
  edit(d, [{ op: "insert", block: "b1", at: 3, text: " and" }]);
  sync(c), sync(d), sync(c);
  const was = textOf(c.copy.doc);
  const u = c.undos.pop();
  c.copy = RXO(2, c.copy, apply(c.copy.doc, u.back)[2]);
  if (c.copy.out) server.push({ ...c.copy.out, seq: server.length + 1 });
  sync(d), sync(c);
  say(`undo of a bold after another typed inside it: "${was}" becomes "${textOf(c.copy.doc)}", the other "${textOf(d.copy.doc)}"`);
}

// Places moved past what others did: a caret after the text, one in a block split before it.
{
  const p = RXO(5, { a: { b: "b1", o: 3 }, f: { b: "b1", o: 5 } }, [{ op: "insert", block: "b1", at: 3, text: "ab" }, { op: "split", block: "b1", at: 4, id: "n" }]);
  say(`a selection past an insert at its start and a split inside it: ${J(p)}`);
}

console.log(out.join("\n"));
