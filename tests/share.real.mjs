// What a site that shows a shared link sees of tests/share/app.mote, as its back
// end serves it: the tags made whole from the request's address, a route's own at
// its path, the tag and gzip of each, and what a request cannot write into the page.
// Three back ends: as it is (5971), MOTE_PROXY=1 (5972), MOTE_URL set (5973).
//
//   node share.real.mjs <the built folder>
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { connect } from "node:net";
import { request } from "node:http";

const dist = process.argv[2];
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
// (node:http, not fetch: it sends the Host it is given, and leaves a gzip as it came.)
const ask = (port, path, headers = {}) =>
  new Promise((ok, no) => {
    const r = request({ host: "127.0.0.1", port, path, headers }, (res) => {
      const parts = [];
      res.on("data", (d) => parts.push(d));
      res.on("end", () => {
        const body = Buffer.concat(parts);
        ok({ status: res.statusCode, headers: res.headers, body, text: body.toString() });
      });
    });
    r.on("error", no);
    r.end();
  });
// The tags a site reads, in the order the page has them.
const tags = (html) =>
  [...html.matchAll(/<title>([^<]*)<\/title>|<meta (?:name|property)="([^"]+)" content="([^"]*)">|<link rel=canonical href="([^"]*)">|<base href="([^"]*)">/g)]
    .map((m) => (m[1] != null ? `title ${m[1]}` : m[2] ? `${m[2]} ${m[3]}` : m[4] ? `canonical ${m[4]}` : `base ${m[5]}`))
    .filter((t) => !t.startsWith("viewport"));

console.log("-- the page as built: what needs no address");
for (const t of tags(readFileSync(dist + "/index.html", "utf8"))) console.log("  " + t);

console.log("-- / at the host it was asked at");
const home = await ask(5971, "/", { host: "shop.test:5971" });
for (const t of tags(home.text)) console.log("  " + t);
say("marked as served by its back end", home.text.includes("<html data-paths"));
say("no <base>, and the path is not moved", !home.text.includes("<base") && !home.text.includes("replaceState"));

console.log("-- /pricing: the route's own");
const pricing = await ask(5971, "/pricing", { host: "shop.test:5971" });
for (const t of tags(pricing.text)) console.log("  " + t);
say("the page is told its path, before anything is drawn", /<base href="\.\/"><script>history\.replaceState\(null,"",document\.baseURI\.replace\([^)]*\)\+location\.search\+"#\/pricing"\)<\/script>/.test(pricing.text));
say("its picture is served", `${(await ask(5971, "/pricing.png")).status} ${(await ask(5971, "/pricing.png")).headers["content-type"]}`);

console.log("-- /planet/mars: a pattern, one folder down");
const mars = await ask(5971, "/planet/mars", { host: "shop.test:5971" });
say("title, url, base", tags(mars.text).filter((t) => /^(title|og:url|base|og:image )/.test(t)));
say("the picture is the app's", tags(mars.text).find((t) => t.startsWith("og:image ")));

console.log("-- an address no route says anything of: the app's, at /");
say("/somewhere", tags((await ask(5971, "/somewhere", { host: "shop.test:5971" })).text).filter((t) => /^(title|og:url)/.test(t)));

console.log("-- its tag, 304, and gzip");
const again = await ask(5971, "/pricing", { host: "shop.test:5971", "if-none-match": pricing.headers.etag });
say("asked again with its tag", `${again.status}, ${again.body.length ? "a body" : "no body"}, vary: ${again.headers.vary}`);
say("each address has a tag of its own", new Set([home.headers.etag, pricing.headers.etag, mars.headers.etag]).size == 3);
const otherHost = await ask(5971, "/", { host: "other.test" });
say("and each host", otherHost.headers.etag != home.headers.etag && otherHost.text.includes("http://other.test/share.png"));
const zipped = await ask(5971, "/pricing", { host: "shop.test:5971", "accept-encoding": "gzip" });
say("gzip", `${zipped.headers["content-encoding"]}, vary: ${zipped.headers.vary}, the same page once unzipped: ${gunzipSync(zipped.body).equals(pricing.body)}, content-type: ${zipped.headers["content-type"]}`);

console.log("-- what a request cannot write into the page");
// (A Host no browser would send: only a raw request carries it.)
const raw = (port, lines) =>
  new Promise((ok) => {
    const s = connect(port, "127.0.0.1", () => s.write(lines.join("\r\n") + "\r\n\r\n"));
    let got = "";
    s.on("data", (d) => (got += d));
    s.on("end", () => ok(got));
    s.on("error", () => ok(got));
    setTimeout(() => (s.destroy(), ok(got)), 1500);
  });
const evil = await raw(5971, ["GET / HTTP/1.1", 'Host: evil.test"><script>alert(1)</script>', "Connection: close"]);
say("a Host with markup in it", `${evil.split("\r\n")[0]}; markup in the page: ${evil.includes("<script>alert")}; a whole address written: ${/og:url|canonical/.test(evil)}`);
const odd = await ask(5971, "/", { host: "under_score.test" });
say("a Host that is an address and no host's name (under_score.test)", `${odd.status}; written: ${odd.text.includes("under_score")}; the page as built: ${odd.text == readFileSync(dist + "/index.html", "utf8")}`);
const told = await ask(5971, "/", { host: "shop.test:5971", "x-forwarded-host": "evil.test", "x-forwarded-proto": "https" });
say("X-Forwarded-Host with no MOTE_PROXY", tags(told.text).find((t) => t.startsWith("og:url")));

console.log("-- MOTE_PROXY=1: what the proxy says");
const proxied = await ask(5972, "/pricing", { host: "127.0.0.1:5972", "x-forwarded-host": "shop.example", "x-forwarded-proto": "https" });
say("og:url, og:image", tags(proxied.text).filter((t) => /^(og:url|og:image )/.test(t)));
say("vary", proxied.headers.vary);
say("Forwarded", tags((await ask(5972, "/", { forwarded: "proto=https;host=shop.example" })).text).find((t) => t.startsWith("og:url")));

console.log("-- MOTE_URL: one address, whatever is asked");
const fixed = await ask(5973, "/pricing", { host: "anything.test", "x-forwarded-host": "evil.test" });
say("og:url, og:image, canonical", tags(fixed.text).filter((t) => /^(og:url|og:image |canonical)/.test(t)));
say("vary", fixed.headers.vary);
