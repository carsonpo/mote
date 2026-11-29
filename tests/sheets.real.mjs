// Tables read and written (tests/sheets/app.mote): the page works its cases
// and writes a line for each, some through its back end. Then a CSV of a
// million orders, written here, is picked and read a piece at a time; and
// the workbook the page wrote is kept (tests/out/sheets/written.xlsx) for
// readers outside to open.
import { writeFileSync, mkdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const out = join(dirname(fileURLToPath(import.meta.url)), "out", "sheets-files");

export default async (page) => {
  for (let i = 0; i < 600 && !(await page.eval(`[...document.querySelectorAll('.line')].some(e => e.textContent == 'done')`)); i++) await page.sleep(100);
  const lines = await page.eval(`[...document.querySelectorAll('.line')].map(e => e.textContent).filter(t => t != 'done')`);
  mkdirSync(out, { recursive: true });
  writeFileSync(join(out, "written.xlsx"), Buffer.from(await page.eval(`document.querySelector('#written').textContent`), "base64"));
  // A million orders, about 40 MB: never in the page whole.
  const big = join(out, "orders.csv");
  const parts = ["﻿item,price,when,paid\r\n"];
  for (let i = 0; i < (process.env.SHEETS_ROWS ? +process.env.SHEETS_ROWS : 1_000_000); i++) parts.push(`"Order ${i}, oak",${(i % 1000) / 4},2026-11-${String(1 + (i % 28)).padStart(2, "0")},${i % 3 == 0 ? "yes" : "no"}\r\n`);
  writeFileSync(big, parts.join(""));
  lines.push(`a file of ${Math.round(statSync(big).size / 1e6)} MB written for the page to pick`);
  const started = Date.now();
  await page.setFiles("#stream", [big]);
  for (let i = 0; i < 1200 && !(await page.eval(`document.querySelector('#streamed').textContent`)); i++) await page.sleep(100);
  lines.push(await page.eval(`document.querySelector('#streamed').textContent`));
  const took = Date.now() - started;
  lines.push(`streamed in ${took < 60000 ? "under a minute" : took + " ms"}`);
  return lines;
};
