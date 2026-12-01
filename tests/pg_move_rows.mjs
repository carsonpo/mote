// Many rows of tests/pg_move/app.mote's `Item`, written into a data folder's app.sqlite as the
// back end writes them (a stopped back end's folder): for a move stopped part way and gone on
// with (tests/all.sh real_pg_move), and to measure one of millions of rows.
//
//   bun pg_move_rows.mjs <data folder> <how many>
import { Database } from "bun:sqlite";

const [folder, many] = process.argv.slice(2);
const db = new Database(`${folder}/app.sqlite`);
db.run("PRAGMA journal_mode = WAL");
const add = db.prepare('INSERT INTO "Item" ("id", "label", "n", "whole", "yes", "tags", "place", "when", "note") VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)');
const n = Number(many);
const batch = db.transaction((from, to) => {
  for (let i = from; i < to; i++) {
    add.run(
      crypto.randomUUID(),
      `row ${String(i).padStart(8, "0")}`,
      i / 7,
      i * 3,
      i % 2,
      i % 3 ? "[]" : JSON.stringify(["x", `t${i % 10}`]),
      i % 5 ? null : JSON.stringify({ lat: (i % 180) - 90, lon: (i % 360) - 180 }),
      1700000000000 + i,
      i % 4 ? `a note of row ${i}, é` : null,
    );
  }
});
for (let at = 0; at < n; at += 50000) batch(at, Math.min(n, at + 50000));
db.run("PRAGMA wal_checkpoint(TRUNCATE)");
db.close();
console.log(`${n} rows added`);
