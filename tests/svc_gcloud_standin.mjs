// A stand-in for Google's APIs (tests/all.sh real_svc_gcloud), at one address: it checks what
// Google would check (the service account's assertion, signed by its key, for its token
// address; the access token on every call; a V4 signed address, worked out again from the
// request as it arrived; APNs' provider token, ES256) and answers in each API's shape. It
// keeps every request for the run to look at. Nothing here is Google's, and nothing reaches
// the network.
//
//   node tests/svc_gcloud_standin.mjs <port> <folder>
//
// It writes into <folder> the settings the program is started with: sa.json (a service
// account's key file, the key RFC 7515's own RSA key) and apns.p8 (an APNs key made now).
// It listens at <port> for Google's APIs, and at <port>+2 for APNs (HTTP/2, cleartext).
//
//   GET  /_sent                  every request so far
//   POST /_calendar/ping         Google's post to the calendar's watch channel (its token)
//   POST /_pubsub/push {forged}  a push to the program, with an OIDC token (signed by
//                                another key when `forged`)
//
// Node's own modules and nothing else.
import http from "node:http";
import http2 from "node:http2";
import crypto from "node:crypto";
import fs from "node:fs";

const [port, folder] = process.argv.slice(2);
const base = `http://localhost:${port}`;
const sent = [];
let count = 0;
const next = (p) => `${p}-${++count}`;

// RFC 7515 appendix A.2's RSA key: the service account's.
const rfc = { kty: "RSA", n: "ofgWCuLjybRlzo0tZWJjNiuSfb4p4fAkd_wWJcyQoTbji9k0l8W26mPddxHmfHQp-Vaw-4qPCJrcS2mJPMEzP1Pt0Bm4d4QlL-yRT-SFd2lZS-pCgNMsD1W_YpRPEwOWvG6b32690r2jZ47soMZo9wGzjb_7OMg0LOL-bSf63kpaSHSXndS5z5rexMdbBYUsLA9e-KXBdQOS-UTo7WTBEMa2R2CapHg665xsmtdVMTBQY4uDZlxvb3qCo5ZwKh9kG4LT6_I5IhlJH7aGhyxXFvUK-DWNmoudF8NAco9_h9iaGNj8q2ethFkMLs91kzk2PAcDTW9gb54h4FRWyuXpoQ", e: "AQAB", d: "Eq5xpGnNCivDflJsRQBXHx1hdR1k6Ulwe2JZD50LpXyWPEAeP88vLNO97IjlA7_GQ5sLKMgvfTeXZx9SE-7YwVol2NXOoAJe46sui395IW_GO-pWJ1O0BkTGoVEn2bKVRUCgu-GjBVaYLU6f3l9kJfFNS3E0QbVdxzubSu3Mkqzjkn439X0M_V51gfpRLI9JYanrC4D4qAdGcopV_0ZHHzQlBjudU2QvXt4ehNYTCBr6XCLQUShb1juUO1ZdiYoFaFQT5Tw8bGUl_x_jTj3ccPDVZFD9pIuhLhBOneufuBiB4cS98l2SR_RQyGWSeWjnczT0QU91p1DhOVRuOopznQ", p: "4BzEEOtIpmVdVEZNCqS7baC4crd0pqnRH_5IB3jw3bcxGn6QLvnEtfdUdiYrqBdss1l58BQ3KhooKeQTa9AB0Hw_Py5PJdTJNPY8cQn7ouZ2KKDcmnPGBY5t7yLc1QlQ5xHdwW1VhvKn-nXqhJTBgIPgtldC-KDV5z-y2XDwGUc", q: "uQPEfgmVtjL0Uyyx88GZFF1fOunH3-7cepKmtH4pxhtCoHqpWmT8YAmZxaewHgHAjLYsp1ZSe7zFYHj7C6ul7TjeLQeZD_YwD66t62wDmpe_HlB-TnBA-njbglfIsRLtXlnDzQkv5dTltRJ11BKBBypeeF6689rjcJIDEz9RWdc", dp: "BwKfV3Akq5_MFZDFZCnW-wzl-CCo83WoZvnLQwCTeDv8uzluRSnm71I3QCLdhrqE2e9YkxvuxdBfpT_PI7Yz-FOKnu1R6HsJeDCjn12Sk3vmAktV2zb34MCdy7cpdTh_YVr7tss2u6vneTwrA86rZtu5Mbr1C1XsmvkxHQAdYo0", dq: "h_96-mK1R_7glhsum81dZxjTnYynPbZpHziZjeeHcXYsXaaMwkOlODsWa7I9xXDoRwbKgB719rrmI2oKr6N3Do9U0ajaHF-NKJnwgjMd2w9cjz3_-kyNlxAr2v4IKhGNpmM5iIgOS1VZnOZ68m6_pbLBSp3nssTdlqvd0tIiTHU", qi: "IYd7DHOhrWvxkwPQsRM2tOgrjbcrfvtQJipd-DlcxyVuuM9sQLdgjVk2oy26F0EmpScGLq2MowX7fhd_QJQ3ydy5cY7YIBi87w93IKLEdfnbJtoOPLUW0ITrJReOgo1cq9SbsxYawBgfp_gh6A5603k2-ZQwVK0JKSHuLFkuQ3U" };
const saKey = crypto.createPrivateKey({ key: rfc, format: "jwk" });
const saPublic = crypto.createPublicKey(saKey);
const sa = { type: "service_account", project_id: "proj", private_key_id: "kid-standin", private_key: saKey.export({ type: "pkcs8", format: "pem" }), client_email: "mote-run@proj.iam.gserviceaccount.com", client_id: "1", token_uri: `${base}/token` };
// Google's own signing key, for push tokens; and another, for a forged one.
const google = crypto.generateKeyPairSync("rsa", { modulusLength: 2048 });
const stranger = crypto.generateKeyPairSync("rsa", { modulusLength: 2048 });
const apns = crypto.generateKeyPairSync("ec", { namedCurve: "P-256" });
fs.writeFileSync(`${folder}/sa.json`, JSON.stringify(sa));
fs.writeFileSync(`${folder}/apns.p8`, apns.privateKey.export({ type: "pkcs8", format: "pem" }));

const b64u = (b) => Buffer.from(b).toString("base64url");
const jwtSign = (header, claims, key, alg = "RS256") => {
  const signing = `${b64u(JSON.stringify(header))}.${b64u(JSON.stringify(claims))}`;
  const sig = alg === "ES256" ? crypto.sign("sha256", Buffer.from(signing), { key, dsaEncoding: "ieee-p1363" }) : crypto.sign("sha256", Buffer.from(signing), key);
  return `${signing}.${b64u(sig)}`;
};
// A JWT read and its signature checked; its parts, or why not.
const jwtCheck = (token, key, alg = "RS256") => {
  const [h, p, s] = String(token).split(".");
  if (!s) return { why: "not a JWT" };
  const header = JSON.parse(Buffer.from(h, "base64url"));
  const claims = JSON.parse(Buffer.from(p, "base64url"));
  if (header.alg !== alg) return { why: `alg ${header.alg}` };
  const ok = alg === "ES256" ? crypto.verify("sha256", Buffer.from(`${h}.${p}`), { key, dsaEncoding: "ieee-p1363" }, Buffer.from(s, "base64url")) : crypto.verify("sha256", Buffer.from(`${h}.${p}`), key, Buffer.from(s, "base64url"));
  return ok ? { header, claims } : { why: "the signature is not the key's" };
};

const reply = (res, status, json, headers = {}) => {
  res.writeHead(status, { "content-type": "application/json", ...headers });
  res.end(json === undefined ? "" : JSON.stringify(json));
};
const gerror = (res, status, message, reason, details) => reply(res, status, { error: { code: status, message, status: { 400: "INVALID_ARGUMENT", 401: "UNAUTHENTICATED", 403: "PERMISSION_DENIED", 404: "NOT_FOUND", 409: "ALREADY_EXISTS" }[status] ?? "UNKNOWN", errors: reason ? [{ reason, message }] : undefined, details } });

// Access tokens given, each with its scopes and whom it acts as.
const tokens = new Map();

// ---- The stores
const objects = new Map();
const sessions = new Map();
const sheet = [["name", "email", "score"], ["Ada", "ada@shop.test", 9]];
const files = new Map();
const events = [];
let channel = null;
const mails = [];
const topics = [];
let acked = [];

// GOOG4-RSA-SHA256, worked out again from the request as it arrived.
const enc = (t, slash) => { const o = encodeURIComponent(t).replace(/[!'()*]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase()); return slash ? o.replace(/%2F/g, "/") : o; };
const signedCheck = (req, path, params) => {
  const names = params.get("X-Goog-SignedHeaders").split(";");
  const query = [...params].filter(([k]) => k !== "X-Goog-Signature").map(([k, v]) => [enc(k), enc(v)]).sort((a, b) => (a[0] < b[0] ? -1 : 1)).map(([k, v]) => `${k}=${v}`).join("&");
  const headers = names.map((n) => `${n}:${String(req.headers[n] ?? "").trim()}\n`).join("");
  const canonical = [req.method, enc(decodeURIComponent(path), true).replace(/^%2F/, "/"), query, headers, names.join(";"), "UNSIGNED-PAYLOAD"].join("\n");
  const stamp = params.get("X-Goog-Date");
  const scope = params.get("X-Goog-Credential").split("/").slice(1).join("/");
  const toSign = ["GOOG4-RSA-SHA256", stamp, scope, crypto.createHash("sha256").update(canonical).digest("hex")].join("\n");
  const age = (Date.now() - Date.parse(stamp.replace(/(\d{4})(\d\d)(\d\d)T(\d\d)(\d\d)(\d\d)Z/, "$1-$2-$3T$4:$5:$6Z"))) / 1000;
  if (age > Number(params.get("X-Goog-Expires"))) return "ExpiredToken";
  if (!params.get("X-Goog-Credential").startsWith(sa.client_email + "/")) return "the credential is not the service account's";
  return crypto.verify("sha256", Buffer.from(toSign), saPublic, Buffer.from(params.get("X-Goog-Signature"), "hex")) ? "" : "SignatureDoesNotMatch";
};

const handle = async (req, res, path, query) => {
  const params = new URLSearchParams(query);
  // The token address: a service account's assertion, checked as Google does.
  if (path === "/token" && req.method === "POST") {
    const f = Object.fromEntries(new URLSearchParams(req.body));
    if (f.grant_type !== "urn:ietf:params:oauth:grant-type:jwt-bearer") return reply(res, 400, { error: "unsupported_grant_type" });
    const got = jwtCheck(f.assertion, saPublic);
    if (got.why) return reply(res, 400, { error: "invalid_grant", error_description: `Invalid JWT Signature: ${got.why}` });
    const c = got.claims;
    const now = Date.now() / 1000;
    if (c.iss !== sa.client_email || c.aud !== sa.token_uri || got.header.kid !== sa.private_key_id) return reply(res, 400, { error: "invalid_grant", error_description: "Invalid JWT: iss, aud or kid" });
    if (c.exp - c.iat > 3600 || c.exp < now || c.iat > now + 60) return reply(res, 400, { error: "invalid_grant", error_description: "Invalid JWT: Token must be a short-lived token (60 minutes) and in a reasonable timeframe" });
    const access = next("ya29.standin");
    tokens.set(access, { scopes: String(c.scope).split(" "), sub: c.sub ?? null });
    return reply(res, 200, { access_token: access, expires_in: 3599, token_type: "Bearer" });
  }
  if (path === "/oauth2/v3/certs") return reply(res, 200, { keys: [{ ...google.publicKey.export({ format: "jwk" }), kid: "google-1", alg: "RS256", use: "sig" }] }, { "cache-control": "public, max-age=3600" });
  // The run's own: Google posting to the program.
  if (path === "/_calendar/ping") {
    const r = await fetch(channel.address, { method: "POST", headers: { "x-goog-channel-id": channel.id, "x-goog-channel-token": channel.token, "x-goog-resource-state": "exists", "x-goog-resource-id": channel.resourceId } });
    const forged = await fetch(channel.address, { method: "POST", headers: { "x-goog-channel-id": channel.id, "x-goog-channel-token": "guessed", "x-goog-resource-state": "exists" } });
    return reply(res, 200, { ours: r.status, guessed: forged.status });
  }
  if (path === "/_pubsub/push") {
    const b = JSON.parse(req.body || "{}");
    const now = Math.floor(Date.now() / 1000);
    const claims = { iss: "https://accounts.google.com", aud: b.audience, email: "push@proj.iam.gserviceaccount.com", email_verified: true, iat: now, exp: now + 3600, sub: "1" };
    const token = jwtSign({ alg: "RS256", kid: "google-1", typ: "JWT" }, claims, b.forged ? stranger.privateKey : google.privateKey);
    const message = { data: Buffer.from(JSON.stringify({ order: 19 })).toString("base64"), attributes: { kind: "pushed" }, messageId: next("push"), publishTime: new Date().toISOString() };
    const r = await fetch(b.audience, { method: "POST", headers: { authorization: `Bearer ${token}`, "content-type": "application/json" }, body: JSON.stringify({ message, subscription: "projects/proj/subscriptions/orders-push" }) });
    return reply(res, 200, { status: r.status });
  }
  // Every API call: a token this stand-in gave, or (the Gemini API, Maps) a key.
  const bearer = String(req.headers.authorization ?? "").replace(/^Bearer /, "");
  const signedUrl = params.has("X-Goog-Signature");
  if (!signedUrl && !tokens.has(bearer) && !path.startsWith("/upload/session/")) return gerror(res, 401, "Request had invalid authentication credentials. Expected OAuth 2 access token.");
  const who = tokens.get(bearer);
  const needs = (scope) => who && (who.scopes.includes(`https://www.googleapis.com/auth/${scope}`) || who.scopes.includes("https://www.googleapis.com/auth/cloud-platform"));

  // ---- Cloud Storage
  if (signedUrl) {
    const why = signedCheck(req, path, params);
    if (why) { res.writeHead(403, { "content-type": "application/xml" }); return res.end(`<?xml version='1.0' encoding='UTF-8'?><Error><Code>${why.includes(" ") ? "AccessDenied" : why}</Code><Message>${why}</Message></Error>`); }
    const key = decodeURIComponent(path.split("/").slice(2).join("/"));
    if (req.method === "PUT") { objects.set(key, { data: req.raw, type: req.headers["content-type"] }); res.writeHead(200); return res.end(); }
    const o = objects.get(key);
    if (!o) { res.writeHead(404); return res.end("<Error><Code>NoSuchKey</Code></Error>"); }
    res.writeHead(200, { "content-type": o.type, ...(params.get("response-content-disposition") ? { "content-disposition": params.get("response-content-disposition") } : {}) });
    return res.end(o.data);
  }
  const shown = (name) => { const o = objects.get(name); return { kind: "storage#object", name, bucket: "shop", size: String(o.data.length), contentType: o.type, etag: o.etag, generation: String(o.generation), updated: new Date().toISOString(), md5Hash: crypto.createHash("md5").update(o.data).digest("base64") }; };
  const keep = (name, data, type) => objects.set(name, { data, type: type ?? "application/octet-stream", etag: crypto.createHash("md5").update(data).digest("base64"), generation: ++count });
  if (path.startsWith("/upload/storage/v1/b/shop/o") && req.method === "POST") {
    if (!needs("devstorage.read_write")) return gerror(res, 403, "Provided scope(s) are not authorized", "insufficientPermissions");
    if (params.get("uploadType") === "media") { keep(params.get("name"), req.raw, req.headers["content-type"]); return reply(res, 200, shown(params.get("name"))); }
    if (params.get("uploadType") === "resumable") {
      const id = next("session");
      sessions.set(id, { name: params.get("name"), type: req.headers["x-upload-content-type"], size: Number(req.headers["x-upload-content-length"]), parts: [] });
      return reply(res, 200, undefined, { location: `${base}/upload/session/${id}` });
    }
  }
  if (path.startsWith("/upload/session/")) {
    const id = path.split("/").pop();
    const s = sessions.get(id);
    if (!s) return gerror(res, 404, "No such upload");
    if (req.method === "DELETE") { sessions.delete(id); res.writeHead(499); return res.end(); }
    const m = String(req.headers["content-range"]).match(/^bytes (\d+)-(\d+)\/(\d+)$/);
    const had = s.parts.reduce((n, p) => n + p.length, 0);
    if (!m || Number(m[1]) !== had || Number(m[3]) !== s.size) return gerror(res, 400, `Content-Range ${req.headers["content-range"]} does not follow ${had}`);
    if (Number(m[2]) + 1 < s.size && req.raw.length % 262144 !== 0) return gerror(res, 400, "a piece but the last is a multiple of 256 KiB");
    s.parts.push(req.raw);
    if (Number(m[2]) + 1 < s.size) { res.writeHead(308, { range: `bytes=0-${m[2]}` }); return res.end(); }
    keep(s.name, Buffer.concat(s.parts), s.type);
    sessions.delete(id);
    return reply(res, 200, shown(s.name));
  }
  if (path.startsWith("/storage/v1/b/shop/o")) {
    const name = decodeURIComponent(path.slice("/storage/v1/b/shop/o/".length));
    if (path === "/storage/v1/b/shop/o") {
      // (Two a page, so that three are read in two.)
      const all = [...objects.keys()].filter((k) => k.startsWith(params.get("prefix") ?? "")).sort();
      const from = params.get("pageToken") ? all.indexOf(params.get("pageToken")) : 0;
      const most = Math.min(2, Number(params.get("maxResults") ?? 1000));
      const page = all.slice(from, from + most);
      return reply(res, 200, { kind: "storage#objects", items: page.map(shown), nextPageToken: all[from + most] });
    }
    if (!objects.has(name)) return gerror(res, 404, `No such object: shop/${name}`, "notFound");
    if (req.method === "DELETE") { objects.delete(name); res.writeHead(204); return res.end(); }
    if (params.get("alt") === "media") { res.writeHead(200, { "content-type": objects.get(name).type }); return res.end(objects.get(name).data); }
    return reply(res, 200, shown(name));
  }
  // ---- Sheets
  if (path.startsWith("/v4/spreadsheets/sheet-1/values/")) {
    if (!needs("spreadsheets")) return gerror(res, 403, "Request had insufficient authentication scopes.");
    const range = decodeURIComponent(path.slice("/v4/spreadsheets/sheet-1/values/".length));
    if (range.endsWith(":append") && req.method === "POST") {
      if (params.get("valueInputOption") !== "USER_ENTERED") return gerror(res, 400, "valueInputOption is required");
      const rows = JSON.parse(req.body).values;
      sheet.push(...rows);
      return reply(res, 200, { spreadsheetId: "sheet-1", updates: { updatedRange: `Leads!A${sheet.length - rows.length + 1}:C${sheet.length}`, updatedRows: rows.length } });
    }
    return reply(res, 200, { range: `Leads!A1:C${sheet.length}`, majorDimension: "ROWS", values: sheet });
  }
  // ---- Drive
  if (path === "/upload/drive/v3/files" && req.method === "POST") {
    const mark = String(req.headers["content-type"]).match(/boundary=(.+)$/)?.[1];
    const parts = req.raw.toString("latin1").split(`--${mark}`).slice(1, -1);
    if (!mark || parts.length !== 2) return gerror(res, 400, "a multipart upload is metadata and media");
    const meta = JSON.parse(parts[0].split("\r\n\r\n")[1]);
    const media = parts[1].split("\r\n\r\n").slice(1).join("\r\n\r\n").replace(/\r\n$/, "");
    const id = next("file");
    files.set(id, { id, name: meta.name, mimeType: parts[1].match(/Content-Type: ([^\r]+)/)[1], data: Buffer.from(media, "latin1"), permissions: [] });
    const f = files.get(id);
    return reply(res, 200, { id, name: f.name, mimeType: f.mimeType, size: String(f.data.length) });
  }
  if (path.startsWith("/drive/v3/files")) {
    const [, , , , id, more, pid] = path.split("/");
    if (!id) return reply(res, 200, { files: [...files.values()].map((f) => ({ id: f.id, name: f.name, mimeType: f.mimeType, size: String(f.data.length) })) });
    const f = files.get(id);
    if (!f) return gerror(res, 404, `File not found: ${id}.`, "notFound");
    if (more === "permissions") {
      if (req.method === "POST") { const p = { id: next("perm"), ...JSON.parse(req.body) }; f.permissions.push(p); return reply(res, 200, p); }
      if (req.method === "DELETE") { f.permissions = f.permissions.filter((p) => p.id !== pid); res.writeHead(204); return res.end(); }
      return reply(res, 200, { permissions: f.permissions });
    }
    if (params.get("alt") === "media") { res.writeHead(200, { "content-type": f.mimeType }); return res.end(f.data); }
    return reply(res, 200, { id: f.id, name: f.name });
  }
  // ---- Calendar
  if (path.startsWith("/calendar/v3/")) {
    if (path === "/calendar/v3/freeBusy") { const b = JSON.parse(req.body); return reply(res, 200, { calendars: Object.fromEntries(b.items.map((i) => [i.id, { busy: events.map((e) => ({ start: e.start.dateTime, end: e.end.dateTime })) }])) }); }
    if (path === "/calendar/v3/calendars/primary/events/watch") {
      const b = JSON.parse(req.body);
      if (b.type !== "web_hook" || !b.address || !b.token) return gerror(res, 400, "a channel is a web_hook with an address and a token");
      channel = { ...b, resourceId: next("res") };
      return reply(res, 200, { kind: "api#channel", id: b.id, resourceId: channel.resourceId, expiration: String(Date.now() + 7 * 86400000) });
    }
    if (path === "/calendar/v3/calendars/primary/events" && req.method === "POST") {
      const e = { id: next("ev"), status: "confirmed", ...JSON.parse(req.body) };
      events.push(e);
      return reply(res, 200, e);
    }
    if (path === "/calendar/v3/calendars/primary/events") {
      if (params.get("singleEvents") !== "true" || !params.get("timeMin")) return gerror(res, 400, "the stand-in asks for timeMin and singleEvents");
      return reply(res, 200, { items: events, nextSyncToken: "sync-1" });
    }
  }
  // ---- Gmail
  if (path === "/gmail/v1/users/me/messages/send") {
    if (!who?.sub || !who.scopes.includes("https://www.googleapis.com/auth/gmail.send")) return gerror(res, 403, "Delegation denied: the token acts as nobody, or may not send");
    const raw = Buffer.from(JSON.parse(req.body).raw, "base64url").toString("utf8");
    const from = raw.match(/^From: (.+)$/m)?.[1] ?? "";
    if (!from.includes(who.sub)) return gerror(res, 400, `Mail service not enabled: ${from} is not ${who.sub}`);
    const id = next("msg");
    mails.push({ id, raw });
    return reply(res, 200, { id, threadId: next("thread"), labelIds: ["SENT"] });
  }
  if (path === "/gmail/v1/users/me/history") return reply(res, 200, { history: mails.map((m) => ({ messagesAdded: [{ message: { id: m.id } }] })), historyId: String(100 + mails.length) });
  if (path.startsWith("/gmail/v1/users/me/messages/")) {
    const m = mails.find((x) => x.id === path.split("/").pop());
    if (!m) return gerror(res, 404, "Requested entity was not found.");
    // (The text part: its head, a blank line, then base64 lines up to the next boundary or the end.)
    const plain = m.raw.match(/Content-Type: text\/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n([A-Za-z0-9+\/=\r\n]*)/i);
    const text = Buffer.from(plain ? plain[1].replace(/\r\n/g, "") : "", "base64");
    return reply(res, 200, { id: m.id, threadId: "t", labelIds: ["SENT"], internalDate: "0", payload: { mimeType: "multipart/mixed", headers: [{ name: "Subject", value: m.raw.match(/^Subject: (.+)$/m)[1].replace(/\r$/, "") }, { name: "From", value: "ada@shop.test" }], parts: [{ mimeType: "text/plain", body: { data: text.toString("base64url") } }] } });
  }
  // ---- FCM
  if (path === "/v1/projects/proj/messages:send") {
    if (!needs("firebase.messaging")) return gerror(res, 403, "Request had insufficient authentication scopes.");
    const m = JSON.parse(req.body).message;
    if (!m?.token) return gerror(res, 400, "Recipient of the message is not set.");
    if (m.token.startsWith("gone-")) return gerror(res, 404, "Requested entity was not found.", null, [{ "@type": "type.googleapis.com/google.firebase.fcm.v1.FcmError", errorCode: "UNREGISTERED" }]);
    for (const v of Object.values(m.data ?? {})) if (typeof v !== "string") return gerror(res, 400, "Invalid value at 'message.data': data values are strings");
    return reply(res, 200, { name: `projects/proj/messages/${next("0:fcm")}` });
  }
  // ---- Pub/Sub
  if (path === "/v1/projects/proj/topics/orders:publish") {
    const b = JSON.parse(req.body);
    const ids = b.messages.map((m) => { const id = next("m"); topics.push({ ackId: next("ack"), message: { ...m, messageId: id, publishTime: new Date().toISOString() } }); return id; });
    return reply(res, 200, { messageIds: ids });
  }
  if (path === "/v1/projects/proj/subscriptions/orders-sub:pull") return reply(res, 200, { receivedMessages: topics.filter((t) => !acked.includes(t.ackId)) });
  if (path === "/v1/projects/proj/subscriptions/orders-sub:acknowledge") { acked = [...acked, ...JSON.parse(req.body).ackIds]; return reply(res, 200, {}); }
  // ---- BigQuery: a job that is not done the first time it is asked
  if (path === "/bigquery/v2/projects/proj/queries" && req.method === "POST") {
    const b = JSON.parse(req.body);
    if (b.useLegacySql !== false || b.parameterMode !== "NAMED" || b.queryParameters[0].parameterType.type !== "STRING") return gerror(res, 400, "the stand-in asks for standard SQL with named parameters");
    return reply(res, 200, { kind: "bigquery#queryResponse", jobComplete: false, jobReference: { projectId: "proj", jobId: "job-1", location: "US" } });
  }
  if (path === "/bigquery/v2/projects/proj/queries/job-1") {
    const schema = { fields: [{ name: "day", type: "DATE" }, { name: "total", type: "INTEGER" }, { name: "paid", type: "BOOLEAN" }] };
    if (!params.get("pageToken")) return reply(res, 200, { jobComplete: true, schema, rows: [{ f: [{ v: "2026-03-01" }, { v: "4500" }, { v: "true" }] }], pageToken: "p2", totalRows: "2" });
    return reply(res, 200, { jobComplete: true, schema, rows: [{ f: [{ v: "2026-03-02" }, { v: "120" }, { v: "false" }] }], totalRows: "2" });
  }
  if (path === "/bigquery/v2/projects/proj/datasets/shop/tables/events/insertAll") {
    const rows = JSON.parse(req.body).rows;
    return reply(res, 200, { insertErrors: rows.map((r, index) => ({ index, r })).filter((x) => !x.r.insertId || "colour" in x.r.json).map(({ index }) => ({ index, errors: [{ reason: "invalid", message: "no such field: colour." }] })) });
  }
  // ---- Vertex AI: a model that calls `weather` for a city it is asked about
  const vertex = path.match(/^\/v1\/projects\/proj\/locations\/us-central1\/publishers\/google\/models\/([^:]+):(generateContent|streamGenerateContent)$/);
  if (vertex) {
    const b = JSON.parse(req.body);
    const said = b.contents.at(-1).parts[0].text ?? "";
    const city = said.match(/in (\w+)/)?.[1];
    const parts = city ? [{ text: "Looking." }, { functionCall: { name: "weather", args: { city } } }] : [{ text: `You said: ${said}` }];
    const usageMetadata = { promptTokenCount: 10, candidatesTokenCount: 4 };
    if (vertex[2] === "generateContent") return reply(res, 200, { candidates: [{ content: { role: "model", parts }, finishReason: "STOP" }], usageMetadata, modelVersion: vertex[1] });
    if (params.get("alt") !== "sse") return gerror(res, 400, "the stand-in streams as SSE");
    res.writeHead(200, { "content-type": "text/event-stream" });
    const words = parts[0].text.split(" ");
    for (const [i, w] of words.entries()) res.write(`data: ${JSON.stringify({ candidates: [{ content: { role: "model", parts: [{ text: (i ? " " : "") + w }] } }] })}\r\n\r\n`);
    if (city) res.write(`data: ${JSON.stringify({ candidates: [{ content: { role: "model", parts: [parts[1]] } }] })}\r\n\r\n`);
    res.write(`data: ${JSON.stringify({ candidates: [{ content: { role: "model", parts: [] }, finishReason: "STOP" }], usageMetadata, modelVersion: vertex[1] })}\r\n\r\n`);
    return res.end();
  }
  return gerror(res, 404, `no such address at the stand-in: ${req.method} ${path}`);
};

http
  .createServer((req, res) => {
    const chunks = [];
    req.on("data", (c) => chunks.push(c));
    req.on("end", () => {
      req.raw = Buffer.concat(chunks);
      req.body = req.raw.toString("utf8");
      const u = new URL(req.url, base);
      if (u.pathname === "/_sent") return reply(res, 200, sent);
      sent.push({ method: req.method, path: u.pathname, query: u.search.slice(1), headers: req.headers, body: req.body.slice(0, 2000) });
      handle(req, res, u.pathname, u.search.slice(1)).catch((e) => gerror(res, 500, String(e)));
    });
  })
  .listen(Number(port));

// APNs: HTTP/2 only (here cleartext, as `MOTE_HTTP2_PLAIN=1` lets the program speak it), its
// provider token checked (ES256, by the key it was made with, its team and key id), and a
// token that is gone answered 410.
const apnsServer = http2.createServer();
apnsServer.on("stream", (stream, headers) => {
  let body = "";
  stream.on("data", (d) => (body += d));
  stream.on("end", () => {
    sent.push({ method: headers[":method"], path: headers[":path"], query: "", headers: { ...headers, http2: "yes" }, body });
    const answer = (status, json, more = {}) => { stream.respond({ ":status": status, "content-type": "application/json", ...more }); stream.end(json ? JSON.stringify(json) : undefined); };
    const got = jwtCheck(String(headers.authorization ?? "").replace(/^bearer /, ""), apns.publicKey, "ES256");
    if (got.why || got.header.kid !== "APNSKEY001" || got.claims.iss !== "TEAM000001") return answer(403, { reason: "InvalidProviderToken" });
    if (headers["apns-topic"] !== "test.shop.app") return answer(400, { reason: "TopicDisallowed" });
    const token = headers[":path"].split("/").pop();
    if (token.startsWith("dead")) return answer(410, { reason: "Unregistered", timestamp: Date.now() });
    const aps = JSON.parse(body).aps;
    if (!aps?.alert?.title) return answer(400, { reason: "PayloadEmpty" });
    answer(200, null, { "apns-id": next("apns") });
  });
});
apnsServer.listen(Number(port) + 2);
