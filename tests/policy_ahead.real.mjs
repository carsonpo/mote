// A page drawn ahead under `policy=strict` (tests/policy_ahead): the back end
// sends no `style=`; the styles the drawing had are one sheet at its head, whose hash is in
// the page's policy, header and `<meta>` alike. The drawing is looked at with scripts off (as
// it stands before the page's own script runs), then the page as it draws itself.
export default async (page) => {
  const out = [];
  const say = (line) => out.push(line);
  const url = await page.eval(`location.href`);
  const sent = await page.eval(`fetch(location.href).then(async r=>({csp:r.headers.get("content-security-policy"),text:await r.text()}))`);
  const meta = /<meta http-equiv=Content-Security-Policy content="([^"]*)">/.exec(sent.text)?.[1] ?? "";
  const drawn = /<div id=mote-ahead [^]*<script type=application\/json id=mote-ahead-calls>/.exec(sent.text)?.[0] ?? "";
  say("drawn ahead: " + (drawn.length > 0) + "; style= in the drawing: " + (drawn.match(/<[a-zA-Z][^>]* style=/g) ?? []).length);
  say("the sheet: " + (/<style>([^<]*)<\/style>/.exec(drawn)?.[1] ?? ""));
  say("at the drawing's head: " + /^<div id=mote-ahead data-at="[^"]*"><style>#mote-ahead\{display:contents\}/.test(drawn) + "; " + (drawn.match(/ data-mote-style="/g) ?? []).length + " element(s) styled by number, of " + (drawn.match(/class="[^"]*fill/g) ?? []).length + " (one's colour would have reached past its rule: left out)");
  say("the header is the page's own policy and who may frame it: " + (sent.csp === meta + "; frame-ancestors 'self'"));
  say("style-src names two sheets (the page's, the drawing's): " + (/style-src ([^;]*)/.exec(meta)?.[1].split(" ").length));
  // (Each page's drawing has its own sheet, so its own policy.)
  const other = await page.eval(`fetch("/about").then(r=>r.headers.get("content-security-policy"))`);
  say("another page's policy is its own: " + (other !== sent.csp && other.replace(/style-src [^;]*/, "") === sent.csp.replace(/style-src [^;]*/, "")));
  // ---- as it stands before any script
  const look = `JSON.stringify([...document.querySelectorAll(".fill")].map(e=>getComputedStyle(e).width+" "+getComputedStyle(e).backgroundColor))+" body "+getComputedStyle(document.body).display`;
  await page.send("Emulation.setScriptExecutionDisabled", { value: true });
  await page.send("Page.navigate", { url });
  await page.sleep(500);
  say("with scripts off, the drawing stands with its styles: " + (await page.eval(look)));
  await page.send("Emulation.setScriptExecutionDisabled", { value: false });
  await page.send("Page.navigate", { url });
  // (Waited for as the state it ends in: between two documents, a look finds no drawing at all.)
  const over = `document.readyState == "complete" && !document.getElementById("mote-ahead") && document.querySelectorAll("h1").length == 1`;
  for (let i = 0; i < 100 && !(await page.eval(over).catch(() => false)); i++) await page.sleep(50);
  say("then the page draws itself and takes the drawing away: " + (await page.eval(over)));
  say("as the page draws it: " + (await page.eval(look)));
  return out;
};
