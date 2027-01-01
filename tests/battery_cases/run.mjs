// The batteries against written answers: some 130,000 calls, each of them the same as when the
// answers were written down (answers.json.gz holds sixteen bits of each).
//
//   bun tests/battery_cases/run.mjs                     every battery in build/wasm
//   bun tests/battery_cases/run.mjs pdf html.clean      some of them, or some of their sections
//   bun tests/battery_cases/run.mjs --accept pdf        writes down what build/wasm answers now
//   bun tests/battery_cases/run.mjs --jobs 4
//
// The answers were first written down from the batteries as they were in Rust, which the ones in
// Flint had to match. A case the old battery stopped at (a trap) has no answer to match, and one
// that this machine makes in another way (another zlib, another `Math.sin`) is not compared: both
// are counted. BATTERIES_DIR names another folder than build/wasm.
import fs from 'node:fs';
import zlib from 'node:zlib';
import os from 'node:os';
import { spawn } from 'node:child_process';
import { T, HERE, ROOT, texts } from './lib.mjs';

const args = process.argv.slice(2);
const flag = n => { const i = args.indexOf(n); if (i < 0) return false; args.splice(i, 1); return true; };
const value = (n, d) => { const i = args.indexOf(n); return i < 0 ? d : args.splice(i, 2)[1]; };
const accept = flag('--accept'), jobs = +value('--jobs', Math.min(8, os.cpus().length)), part = flag('--part');
const file = `${HERE}/answers.json.gz`, record = process.env.BATTERIES_RECORD, scale = 0.1;
const S = {};
for (const f of ['small', 'text', 'pages']) Object.assign(S, (await import(`./${f}.mjs`)).S);
const answers = fs.existsSync(file) ? JSON.parse(zlib.gunzipSync(fs.readFileSync(file))) : {};
const marks = s => { const b = Buffer.from(s, 'base64'); return new Uint16Array(b.buffer.slice(b.byteOffset, b.byteOffset + b.length)); };

if (part) { // one section, in a process of its own: a battery that never answers is stopped
  const [name, section] = args, was = record || process.env.BATTERIES_ANEW ? null : answers[`${name}.${section}`];
  if (!was && !record && !process.env.BATTERIES_ANEW) { console.error('no answers are written down for it (--accept writes them)'); process.exit(1); }
  const t = new T(name, section, scale, was ? marks(was) : null);
  await S[name][section](t);
  const said = { cases: t.n, other: t.other, free: t.free, bad: t.bad.length, first: t.bad.slice(0, 3).map(({ label, no, got }) => ({ label, no, got })) };
  if (!was) said.marks = Buffer.from(new Uint16Array(t.marks).buffer).toString('base64');
  if (was && t.n * 2 != marks(was).length) said.count = marks(was).length / 2;
  if (record) said.texts = texts;
  process.stdout.write(JSON.stringify(said), () => process.exit(0));
} else {
  const todo = (args.length ? args : Object.keys(S)).flatMap(w => { const [b, s] = w.split('.'); if (!S[b] || (s && !S[b][s])) { console.error(`no battery or section called ${w}`); process.exit(2); } return (s ? [s] : Object.keys(S[b])).map(k => [b, k]); });
  const writing = accept || !!record, env = { ...process.env, ...(accept && !record ? { BATTERIES_ANEW: '1' } : {}) };
  const started = Date.now(), done = {}, kept = { files: {}, words: {} };
  const one = ([b, s]) => new Promise(ok => {
    const p = spawn(process.execPath, [import.meta.filename, '--part', b, s], { env, stdio: ['ignore', 'pipe', 'pipe'] });
    let o = '', e = ''; const late = setTimeout(() => { e = 'it gave no answer in four minutes'; p.kill('SIGKILL'); }, 240000);
    p.stdout.on('data', x => o += x); p.stderr.on('data', x => e += x);
    p.on('close', () => { clearTimeout(late); try { done[`${b}.${s}`] = JSON.parse(o); } catch { done[`${b}.${s}`] = { cases: 0, other: 0, free: 0, bad: 1, first: [], died: e.trim().slice(-600) || 'it stopped' }; } ok(); });
  });
  const queue = [...todo]; await Promise.all(Array.from({ length: jobs }, async () => { for (let j; (j = queue.shift());) await one(j); }));
  let bad = 0, cases = 0, other = 0, free = 0;
  for (const k of Object.keys(done).sort()) {
    const d = done[k]; cases += d.cases; other += d.other; free += d.free;
    if (writing && !d.died) { answers[k] = d.marks; if (d.texts) for (const q of ['files', 'words']) Object.assign(kept[q], d.texts[q]); continue; }
    if (d.died) { bad++; console.log(`FAILED ${k}: ${d.died}`); continue; }
    if (d.count != null) { bad++; console.log(`FAILED ${k}: ${d.cases} cases where ${d.count} were written down (--accept ${k} writes them down)`); }
    if (d.bad) { bad += d.bad; console.log(`FAILED ${k}: ${d.bad} of ${d.cases} not as written down`); for (const f of d.first) console.log(`  ${f.label} #${f.no}: ${f.got}`); }
  }
  if (writing && !bad) {
    const sorted = o => Object.fromEntries(Object.entries(o).sort(([a], [b]) => (a < b ? -1 : 1)));
    fs.writeFileSync(file, zlib.gzipSync(JSON.stringify(sorted(answers)), { level: 9 }));
    if (record) fs.writeFileSync(`${HERE}/texts.json.gz`, zlib.gzipSync(JSON.stringify({ files: sorted(kept.files), words: sorted(kept.words) }), { level: 9 }));
  }
  console.log(`${writing ? 'written down: ' : ''}${Object.keys(done).length} sections, ${cases} cases, ${bad} failed (${free} with no answer to match, ${other} made differently here), ${((Date.now() - started) / 1000).toFixed(1)} s`);
  process.exit(bad ? 1 : 0);
}
