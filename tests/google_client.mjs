// A browser as far as cookies and redirects go, for the runs of extensions/google: a jar
// of its own, redirects followed one step at a time (so each hop can be looked at), and
// calls of a back end's `server fn`s. `from`: the address it is taken to come from (sent
// as X-Forwarded-For to back ends run with MOTE_PROXY=1, so each has limits of its own).
export const browser = (from) => {
  const jar = [];
  const cookiesFor = (url) => jar.filter((c) => c.host == url.hostname && url.pathname.startsWith(c.path)).map((c) => `${c.name}=${c.value}`).join("; ");
  const keep = (url, lines) => {
    for (const line of lines) {
      const [pair, ...rest] = line.split(";").map((part) => part.trim());
      const name = pair.slice(0, pair.indexOf("="));
      const value = pair.slice(pair.indexOf("=") + 1);
      const path = (rest.find((part) => /^path=/i.test(part)) ?? "Path=/").slice(5);
      const gone = value == "" || rest.some((part) => /^max-age=0$/i.test(part));
      const at = jar.findIndex((c) => c.name == name && c.host == url.hostname && c.path == path);
      if (at >= 0) jar.splice(at, 1);
      if (!gone) jar.push({ name, value, host: url.hostname, path });
    }
  };
  const headers = (url, more = {}) => {
    const cookie = cookiesFor(url);
    return { ...more, ...(cookie ? { cookie } : {}), ...(from ? { "x-forwarded-for": from } : {}) };
  };
  const me = {
    jar,
    cookie: (name) => jar.find((c) => c.name == name)?.value,
    drop: (name) => { for (let i = jar.length - 1; i >= 0; i--) if (jar[i].name == name) jar.splice(i, 1); },
    // GET, following redirects until `until(hop)` says stop (or there is none to follow).
    // Gives {status, text, why, hops, url}: `why` is the words of a refusal's page.
    async get(address, until = () => false) {
      const hops = [];
      let at = address;
      for (let i = 0; i < 10; i++) {
        const url = new URL(at);
        const r = await fetch(at, { redirect: "manual", headers: headers(url) });
        const set = r.headers.getSetCookie();
        keep(url, set);
        const location = r.headers.get("location");
        const hop = { url: at, status: r.status, location, set, retry: r.headers.get("retry-after") };
        hops.push(hop);
        if (r.status >= 300 && r.status < 400 && location && !until(hop)) {
          await r.arrayBuffer();
          at = new URL(location, at).href;
          continue;
        }
        const text = await r.text();
        const why = /<p id="why">([^<]*)<\/p>/.exec(text)?.[1]?.replaceAll("&quot;", '"').replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&amp;", "&");
        return { status: r.status, text, why, hops, url: at, location };
      }
      throw new Error("too many redirects from " + address);
    },
    // A call of a `server fn` (or one of the runtime's own): its value, or "<status> <why>".
    async rpc(base, name, args = []) {
      const url = new URL(`${base}/rpc/${name}`);
      const r = await fetch(url, { method: "POST", body: JSON.stringify(args), headers: headers(url, { "content-type": "application/json" }) });
      keep(url, r.headers.getSetCookie());
      const answer = await r.json();
      return r.status == 200 ? answer.v : `${r.status} ${answer.e}`;
    },
  };
  return me;
};

// The pretend provider, told what to do; answers what it has seen.
export const provider = (base) => (said = {}) => fetch(base + "/__idp", { method: "POST", body: JSON.stringify(said) }).then((r) => r.json());

export const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

export const up = async (bases) => {
  for (const base of bases) {
    for (let i = 0; i < 200; i++) {
      if (await fetch(base + "/healthz").then((r) => r.status < 500, () => false)) break;
      await sleep(50);
    }
  }
};
