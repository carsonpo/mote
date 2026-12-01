// `crypto.hkdf` into a key the host keeps (tests/derived/app.mote): RFC 5869's cases, as bytes and
// as handles, on the page, in a worker and on the back end; a derived handle kept in `db`.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const text = (id) => q(`document.getElementById(${JSON.stringify(id)}).textContent`);
  const until = async (js, n) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(100); return q(js); };
  const press = (words) => q(`[...document.querySelectorAll("button")].find(b => b.textContent == ${JSON.stringify(words)}).click()`);
  const ran = {};
  for (const [words, place] of [["Page", "page"], ["Worker", "worker"], ["Back end", "back"]]) {
    await press(words);
    const done = await until(`document.getElementById("done").textContent == "done: ${place}"`, 300);
    ran[place] = await q(`[...document.querySelectorAll(".line")].map(e => e.textContent)`);
    if (!done) out.push(`${place}: not done; ${await text("failure")}`);
    if (place == "page") {
      out.push("on the page:");
      for (const line of ran.page) out.push("  " + line);
    } else {
      const same = JSON.stringify(ran[place]) == JSON.stringify(ran.page);
      out.push(`${place == "worker" ? "in a worker (an `off fn`)" : "on the back end (a `server fn`)"}: the same lines: ${same}`);
      if (!same) for (const line of ran[place]) out.push("  " + line);
    }
  }
  await press("Keep");
  await until(`document.getElementById("held").textContent != "" || document.getElementById("failure").textContent != ""`, 100);
  out.push(`a derived handle: ${await text("held")}${await text("failure")}`);
  return out;
};
