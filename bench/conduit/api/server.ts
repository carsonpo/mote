// The one API every Conduit here reads: fixed data shaped like the RealWorld API's read side.
//
//   bun bench/conduit/api/server.ts [--port 6100]
//
//   GET /api/articles?limit=&offset=&tag=     {articles: [...without body], articlesCount}
//   GET /api/articles/:slug                   {article}
//   GET /api/articles/:slug/comments          {comments}
//   GET /api/tags                             {tags}
//   GET /api/dump                             everything, for the harness (never asked by an app)
//   GET /health
//
// 200 articles by 12 authors under 20 tags, each with a Markdown body and 2 to 7 comments, made by a
// seeded generator: every start gives the same bytes. CORS is open. Nothing is ever written.

const arg = (name: string, unsaid: string) => {
  const i = process.argv.indexOf(name);
  return i > 0 ? process.argv[i + 1] : unsaid;
};
const port = +arg("--port", process.env.PORT || "6100");

// mulberry32
let seed = 20261129;
const rnd = () => {
  seed |= 0; seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const int = (lo: number, hi: number) => lo + Math.floor(rnd() * (hi - lo + 1));
const pick = <T>(xs: T[]): T => xs[Math.floor(rnd() * xs.length)];

const TAGS = ["javascript", "typescript", "rust", "css", "html", "performance", "testing", "databases", "sqlite", "postgres",
  "devops", "security", "accessibility", "design", "react", "svelte", "wasm", "tooling", "career", "architecture"];
const AUTHORS = ["ada.lovelace", "grace.hopper", "alan.kay", "barbara.liskov", "edsger.d", "margaret.h", "ken.thompson",
  "radia.perlman", "donald.k", "frances.allen", "niklaus.w", "lynn.conway"].map((username, i) => ({
  username, bio: `Writes about ${TAGS[(i * 3) % 20]} and ${TAGS[(i * 7 + 2) % 20]}.`, image: "", following: false,
}));
const OPENERS = ["On", "Why we started", "Notes on", "A field guide to", "What nobody says about", "Lessons from", "The case for", "Rethinking",
  "A practical look at", "Ten months of", "Things I wish I knew about", "The quiet cost of", "In praise of", "Getting better at", "Two views of"];
const THINGS = ["shipping small pages", "incremental rendering", "boring technology", "type-driven design", "caching at the edge",
  "writing migrations", "keeping tests fast", "tracing a slow request", "state that lives in the URL", "forms that forgive",
  "one-file deployments", "streaming responses", "reading a flame graph", "offline-first sync", "saying no to a dependency",
  "queues and retries", "naming things", "the main thread", "long lists", "error messages people read"];
const NOUNS = ["page", "request", "cache", "index", "query", "bundle", "frame", "worker", "schema", "release", "deploy", "review",
  "budget", "handler", "layout", "socket", "token", "branch", "trace", "queue"];
const VERBS = ["measure", "ship", "delete", "defer", "inline", "split", "batch", "retry", "cache", "profile", "simplify", "name",
  "document", "revert", "trim", "prove", "watch", "sample", "review", "test"];
const ADJS = ["small", "slow", "boring", "honest", "cheap", "sharp", "plain", "quiet", "stable", "early", "late", "cold", "warm",
  "narrow", "whole", "local", "single", "lazy", "eager", "exact"];
const LINKS = ["Because the", "When a", "Once the", "Every", "No", "Our", "That", "Each"];

const sentence = () => {
  const n = int(0, 5);
  const a = pick(ADJS), b = pick(NOUNS), v = pick(VERBS), c = pick(NOUNS), d = pick(ADJS), e = pick(NOUNS);
  return [
    `${pick(LINKS)} ${a} ${b} is the one you can ${v} without asking anyone.`,
    `We learned to ${v} the ${b} before the ${c}, and the ${d} ${e} stopped paging us at night.`,
    `It is tempting to ${v} every ${b} at once; a ${a} ${c} at a time is how it actually gets done.`,
    `The ${b} was never the problem: the ${d} ${c} behind it was, and nobody had thought to ${v} it.`,
    `If you cannot ${v} a ${b} in an afternoon, it is too ${d} to trust in a ${e}.`,
    `A ${a} ${b} beats a ${d} ${c} whenever people have to ${v} it under pressure.`,
  ][n];
};
const para = (lo = 3, hi = 6) => Array.from({ length: int(lo, hi) }, sentence).join(" ");
const cap = (s: string) => s[0].toUpperCase() + s.slice(1);
const emphasised = () => {
  const s = para(2, 4);
  return s.replace(/ (\w+) (\w+) is /, " **$1 $2** is ").replace(/ to (\w+) /, " to *$1* ");
};
const body = () => {
  const out: string[] = [para(), emphasised()];
  for (let s = 0, sections = int(2, 3); s < sections; s++) {
    out.push(`## ${cap(pick(VERBS))} the ${pick(ADJS)} ${pick(NOUNS)}`, para(), emphasised());
    if (s == 0) out.push(Array.from({ length: int(3, 5) }, () => `- ${cap(pick(VERBS))} the ${pick(NOUNS)} before the ${pick(NOUNS)}, with \`${pick(VERBS)}_${pick(NOUNS)}\` switched on`).join("\n"));
    if (s == 1) out.push(`> ${sentence()}`, para(2, 4));
  }
  out.push(para(2, 3));
  return out.join("\n\n");
};

type Article = { slug: string; title: string; description: string; body: string; tagList: string[]; createdAt: string; updatedAt: string;
  favorited: boolean; favoritesCount: number; author: (typeof AUTHORS)[number] };
const articles: Article[] = [];
const comments = new Map<string, unknown[]>();
const newest = Date.UTC(2026, 10, 20, 9, 0, 0);
let commentId = 1;
for (let i = 0; i < 200; i++) {
  const title = `${OPENERS[i % OPENERS.length]} ${THINGS[(i * 7 + Math.floor(i / 20)) % THINGS.length]}, part ${i + 1}`;
  const slug = title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
  const tags = new Set<string>([TAGS[i % 20]]);
  for (let n = int(1, 3); n > 0; n--) tags.add(pick(TAGS));
  const at = new Date(newest - i * 7.3 * 3600 * 1000).toISOString();
  articles.push({ slug, title, description: sentence(), body: body(), tagList: [...tags], createdAt: at, updatedAt: at,
    favorited: false, favoritesCount: int(0, 480), author: AUTHORS[(i * 5 + 3) % AUTHORS.length] });
  comments.set(slug, Array.from({ length: int(2, 7) }, (_, k) => {
    const when = new Date(Date.parse(at) + (k + 1) * 47 * 60000).toISOString();
    return { id: commentId++, createdAt: when, updatedAt: when, body: para(1, 3), author: pick(AUTHORS) };
  }));
}
const bySlug = new Map(articles.map((a) => [a.slug, a]));
const preview = ({ body: _, ...rest }: Article) => rest;

const headers = { "content-type": "application/json; charset=utf-8", "access-control-allow-origin": "*", "access-control-allow-headers": "*",
  "access-control-allow-methods": "GET, OPTIONS", "cache-control": "no-store" };
const json = (value: unknown, status = 200) => new Response(JSON.stringify(value), { status, headers });

Bun.serve({
  port, hostname: "127.0.0.1",
  fetch(req) {
    const url = new URL(req.url);
    if (req.method == "OPTIONS") return new Response(null, { status: 204, headers });
    if (url.pathname == "/health") return json({ ok: true });
    if (url.pathname == "/api/tags") return json({ tags: TAGS });
    if (url.pathname == "/api/dump") return json({ tags: TAGS, articles, comments: Object.fromEntries(comments) });
    if (url.pathname == "/api/articles") {
      const tag = url.searchParams.get("tag"), limit = Math.min(100, +(url.searchParams.get("limit") || 20)), offset = +(url.searchParams.get("offset") || 0);
      const all = tag ? articles.filter((a) => a.tagList.includes(tag)) : articles;
      return json({ articles: all.slice(offset, offset + limit).map(preview), articlesCount: all.length });
    }
    const m = url.pathname.match(/^\/api\/articles\/([^/]+)(\/comments)?$/);
    if (m) {
      const a = bySlug.get(decodeURIComponent(m[1]));
      if (!a) return json({ errors: { article: ["not found"] } }, 404);
      return m[2] ? json({ comments: comments.get(a.slug) }) : json({ article: a });
    }
    return json({ errors: { path: ["not found"] } }, 404);
  },
});
console.log(`conduit api on http://127.0.0.1:${port}`);
