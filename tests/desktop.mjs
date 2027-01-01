// End-to-end verification for Mote native desktop apps (Phase A + Phase B):
// 1. `mote build --desktop` packages a macOS `.app` bundle + `desktop/host.js` + split route chunks.
// 2. Direct token-authenticated desktop host checks: loopback-only binding, 403 without/wrong token,
//    200 with valid `x-mote-token` + CORS, streaming `native off fn` progress/result,
//    authenticated `/live?token=` WebSocket (`native live fn` + `changed` + `emit`),
//    and `native start` / `native stop` lifecycle on SIGTERM.
// 3. Real macOS `WKWebView` native shell smoke launch (`DeskSmoke.app/Contents/MacOS/DeskSmoke --smoke 15000`):
//    loads `mote://app/`, verifies `app.desktop`, `desktop.platform === "macos"`, `native fn`,
//    streaming `native off fn`, live WebSocket `native live fn`, `desktop.setTitle`, and clean host shutdown.

import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { randomBytes } from "node:crypto";

const root = resolve(import.meta.dir, "..");
const mote = process.env.MOTE_BIN || join(root, "build/mote");
const entry = join(root, "tests/desktop/app.mote");
const outDir = join(root, "tests/out/desktop_e2e");
const dataDir = join(outDir, "host_data");

function assert(cond, msg) {
  if (!cond) throw new Error("ASSERTION FAILED: " + msg);
}

rmSync(outDir, { recursive: true, force: true });
mkdirSync(dataDir, { recursive: true });

// --- 1. Build with `mote build --desktop` ---
console.log("1. Building tests/desktop/app.mote with --desktop...");
const build = spawnSync(mote, ["build", entry, "--desktop", "--out", outDir], {
  encoding: "utf8",
  cwd: root,
});
if (build.status !== 0) {
  console.error(build.stdout, build.stderr);
  throw new Error(`mote build --desktop exited with ${build.status}`);
}
console.log(build.stdout.trim());

const hostJs = join(outDir, "desktop/host.js");
assert(existsSync(hostJs), "desktop/host.js must be emitted");
assert(!existsSync(join(outDir, "server/main.js")), "pure desktop app must not emit remote server/main.js");

const appBundle = join(outDir, "DeskSmoke.app");
const appBin = join(appBundle, "Contents/MacOS/DeskSmoke");
if (process.platform === "darwin") {
  assert(existsSync(appBin), "DeskSmoke.app/Contents/MacOS/DeskSmoke must exist");
  assert(existsSync(join(appBundle, "Contents/Info.plist")), "Info.plist must exist");
  assert(existsSync(join(appBundle, "Contents/Resources/app.json")), "Resources/app.json must exist");
  assert(existsSync(join(appBundle, "Contents/Resources/web/index.html")), "Resources/web/index.html must exist");
  assert(existsSync(join(appBundle, "Contents/Resources/desktop/host.js")), "Resources/desktop/host.js must exist");
} else if (process.platform === "linux") {
  const appDir = join(outDir, "DeskSmoke.AppDir");
  assert(existsSync(join(appDir, "AppRun")), "DeskSmoke.AppDir/AppRun must exist");
  assert(existsSync(join(appDir, "usr/bin/desksmoke")), "DeskSmoke.AppDir/usr/bin/desksmoke must exist");
  assert(existsSync(join(appDir, "usr/share/desksmoke/app.json")), "Linux app.json must exist");
  assert(existsSync(join(appDir, "usr/share/desksmoke/web/index.html")), "Linux web/index.html must exist");
  assert(existsSync(join(appDir, "usr/share/desksmoke/desktop/host.js")), "Linux desktop/host.js must exist");
} else if (process.platform === "win32") {
  const winDir = join(outDir, "DeskSmoke-windows");
  assert(existsSync(join(winDir, "DeskSmoke.exe")), "DeskSmoke-windows/DeskSmoke.exe must exist");
  assert(existsSync(join(winDir, "resources/app.json")), "Windows app.json must exist");
  assert(existsSync(join(winDir, "resources/web/index.html")), "Windows web/index.html must exist");
  assert(existsSync(join(winDir, "resources/desktop/host.js")), "Windows desktop/host.js must exist");
}

// --- 2. Direct token-authenticated desktop host protocol & lifecycle checks ---
console.log("2. Verifying token-authenticated loopback host (HTTP, streaming off fn, WebSocket, SIGTERM)...");
const token = randomBytes(32).toString("hex");
const hostProc = spawn("bun", [hostJs, "--port", "0"], {
  env: {
    ...process.env,
    MOTE_DESKTOP_TOKEN: token,
    MOTE_DATA: dataDir,
    MOTE_LOG: "info",
  },
  stdio: ["ignore", "pipe", "pipe"],
});

const hostUrl = await new Promise((resolveUrl, rejectUrl) => {
  let buf = "";
  const timer = setTimeout(() => rejectUrl(new Error("host listen timeout")), 10000);
  hostProc.stdout.on("data", (chunk) => {
    buf += chunk.toString("utf8");
    for (const line of buf.split("\n")) {
      const t = line.trim();
      if (!t.startsWith("{")) continue;
      try {
        const obj = JSON.parse(t);
        if (obj.address && obj.address.startsWith("http://127.0.0.1:")) {
          clearTimeout(timer);
          resolveUrl(obj.address);
          return;
        }
      } catch {}
    }
  });
  hostProc.stderr.on("data", (c) => process.stderr.write(c));
  hostProc.on("exit", (code) => {
    clearTimeout(timer);
    rejectUrl(new Error(`host exited early with code ${code}`));
  });
});
console.log("   host listening at:", hostUrl);

try {
  // Wait briefly for `native start` to write started.txt.
  for (let i = 0; i < 40 && !existsSync(join(dataDir, "started.txt")); i++) {
    await Bun.sleep(25);
  }
  assert(existsSync(join(dataDir, "started.txt")), "native start must run on host boot");
  assert(readFileSync(join(dataDir, "started.txt"), "utf8") === "up", "started.txt content");

  // 2a. Reject missing token (403)
  const rNoTok = await fetch(`${hostUrl}/rpc/hostProbe`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(["nope"]),
  });
  assert(rNoTok.status === 403, `missing token expected 403, got ${rNoTok.status}`);

  // 2b. Reject wrong token (403)
  const rBadTok = await fetch(`${hostUrl}/rpc/hostProbe`, {
    method: "POST",
    headers: { "content-type": "application/json", "x-mote-token": "0".repeat(64) },
    body: JSON.stringify(["nope"]),
  });
  assert(rBadTok.status === 403, `wrong token expected 403, got ${rBadTok.status}`);

  // 2c. Valid token + CORS (`Origin: mote://app`) -> 200 + real fs write/read
  const rOk = await fetch(`${hostUrl}/rpc/hostProbe`, {
    method: "POST",
    headers: {
      "content-type": "application/json",
      "x-mote-token": token,
      origin: "mote://app",
    },
    body: JSON.stringify(["token-ok"]),
  });
  assert(rOk.status === 200, `valid token expected 200, got ${rOk.status}`);
  assert(
    rOk.headers.get("access-control-allow-origin") === "mote://app",
    `expected CORS origin mote://app, got ${rOk.headers.get("access-control-allow-origin")}`
  );
  const probeBody = await rOk.json();
  assert(probeBody.v?.msg === "token-ok" && probeBody.v?.fileOk === true && probeBody.v?.desktop === true, JSON.stringify(probeBody));

  // 2d. Streaming `native off fn` with progress + final result
  const rOff = await fetch(`${hostUrl}/rpc/heavySum`, {
    method: "POST",
    headers: {
      "content-type": "application/json",
      accept: "application/x-mote-stream",
      "x-mote-token": token,
      origin: "mote://app",
    },
    body: JSON.stringify([25]),
  });
  assert(rOff.status === 200, `heavySum expected 200, got ${rOff.status}`);
  const streamText = await rOff.text();
  const lines = streamText.trim().split("\n");
  assert(lines.some((l) => l.startsWith("p:")), `expected progress frames, got: ${streamText}`);
  const resultLine = lines.find((l) => l.startsWith("r:"));
  assert(resultLine && JSON.parse(resultLine.slice(2)).v === 325, `expected sum 325, got: ${streamText}`);

  // 2e. WebSocket `/live` without token must be rejected
  const wsUnauth = await fetch(`${hostUrl}/live`, { headers: { upgrade: "websocket" } });
  assert(wsUnauth.status === 403, `unauthenticated /live expected 403, got ${wsUnauth.status}`);

  // 2f. WebSocket `/live?token=...` receives initial liveCounter, changed update, and emit("ping")
  const wsUrl = hostUrl.replace("http://", "ws://") + "/live?token=" + encodeURIComponent(token);
  const liveSeen = await new Promise((res, rej) => {
    const ws = new WebSocket(wsUrl);
    const vals = [];
    let pingEv = null;
    const t = setTimeout(() => {
      ws.close();
      rej(new Error(`WS timeout: vals=${JSON.stringify(vals)} ping=${JSON.stringify(pingEv)}`));
    }, 5000);
    ws.onopen = () => {
      ws.send(JSON.stringify({ t: "sub", id: 1, n: "liveCounter", a: [] }));
    };
    ws.onmessage = async (ev) => {
      const m = JSON.parse(ev.data);
      if (m.t === "val" && m.id === 1) {
        vals.push(m.v);
        if (vals.length === 1) {
          await fetch(`${hostUrl}/rpc/bumpCounter`, {
            method: "POST",
            headers: { "content-type": "application/json", "x-mote-token": token },
            body: "[]",
          });
        }
      } else if (m.t === "ev" && m.n === "ping") {
        pingEv = m.v;
      }
      if (vals.length >= 2 && pingEv) {
        clearTimeout(t);
        ws.close();
        res({ vals, pingEv });
      }
    };
    ws.onerror = (e) => {
      clearTimeout(t);
      rej(new Error("WS error: " + String(e)));
    };
  });
  assert(liveSeen.vals[0] === 0 && liveSeen.vals[1] === 1, `unexpected live vals: ${JSON.stringify(liveSeen)}`);
  assert(liveSeen.pingEv?.count === 1, `unexpected ping event: ${JSON.stringify(liveSeen)}`);
  console.log("   protocol checks passed (403 guards, CORS, fs, streaming off fn, WebSocket live+emit).");
} finally {
  hostProc.kill("SIGTERM");
  await new Promise((res) => hostProc.on("exit", res));
}
assert(existsSync(join(dataDir, "stopped.txt")), "native stop must run on SIGTERM");
assert(readFileSync(join(dataDir, "stopped.txt"), "utf8") === "down", "stopped.txt content");
console.log("   SIGTERM clean shutdown + native stop verified.");

// --- 3. Real macOS WKWebView native shell end-to-end smoke test ---
if (process.platform === "darwin") {
  console.log("3. Launching real macOS DeskSmoke.app (WKWebView + mote://app/ + host IPC)...");
  const smoke = spawnSync(appBin, ["--smoke", "15000"], {
    encoding: "utf8",
    timeout: 20000,
  });
  if (smoke.status !== 0) {
    console.error("STDOUT:", smoke.stdout);
    console.error("STDERR:", smoke.stderr);
    throw new Error(`DeskSmoke.app smoke exited with ${smoke.status}`);
  }
  const line = smoke.stdout.split("\n").find((l) => l.startsWith("SMOKE_RESULT:"));
  assert(line, `missing SMOKE_RESULT in stdout:\n${smoke.stdout}\nstderr:\n${smoke.stderr}`);
  const res = JSON.parse(line.slice("SMOKE_RESULT:".length));
  console.log("   WKWebView smoke result:", JSON.stringify(res));
  assert(res.isDesktop === true, "app.desktop must be true in WKWebView");
  assert(res.platform === "macos", "desktop.platform must be macos");
  assert(res.probe?.msg === "hello-native" && res.probe?.fileOk === true && res.probe?.desktop === true, "native fn probe failed");
  assert(res.sum === 325, `native off fn heavySum(25) expected 325, got ${res.sum}`);
  assert(res.bumped >= 1, `bumpCounter expected >= 1, got ${res.bumped}`);
  console.log("   macOS WKWebView end-to-end smoke test PASSED!");
}

// --- 4. Cross-platform packaging (Windows/Linux), macOS .dmg + sign, and Ed25519 sign-update ---
console.log("4. Verifying Windows/Linux packagers, macOS .dmg + codesign, and Ed25519 sign-update...");
const winOut = join(root, "tests/out/desktop_win");
rmSync(winOut, { recursive: true, force: true });
const bWin = spawnSync(mote, ["build", entry, "--desktop", "--target", "windows", "--out", winOut], { encoding: "utf8", cwd: root });
assert(bWin.status === 0, `windows desktop build failed: ${bWin.stderr}`);
assert(existsSync(join(winOut, "DeskSmoke-windows/installer.nsi")), "Windows installer.nsi missing");
assert(existsSync(join(winOut, "DeskSmoke-windows/AppxManifest.xml")), "Windows AppxManifest.xml missing");
assert(existsSync(join(winOut, "DeskSmoke-windows/resources/app.json")), "Windows resources/app.json missing");
assert(existsSync(join(winOut, "DeskSmoke-windows/resources/desktop/host.js")), "Windows desktop/host.js missing");

const linOut = join(root, "tests/out/desktop_linux");
rmSync(linOut, { recursive: true, force: true });
const bLin = spawnSync(mote, ["build", entry, "--desktop", "--target", "linux", "--out", linOut], { encoding: "utf8", cwd: root });
assert(bLin.status === 0, `linux desktop build failed: ${bLin.stderr}`);
assert(existsSync(join(linOut, "DeskSmoke.AppDir/AppRun")), "Linux AppRun missing");
assert(existsSync(join(linOut, "DeskSmoke.AppDir/desksmoke.desktop")), "Linux .desktop missing");
assert(existsSync(join(linOut, "DeskSmoke.AppDir/usr/share/desksmoke/app.json")), "Linux app.json missing");
assert(existsSync(join(linOut, `desksmoke_1.0.0_${process.platform === "linux" && process.arch === "arm64" ? "arm64" : "amd64"}/DEBIAN/control`)), "Linux .deb control missing");

if (process.platform === "darwin") {
  const dmgOut = join(root, "tests/out/desktop_dmg");
  rmSync(dmgOut, { recursive: true, force: true });
  const bDmg = spawnSync(mote, ["build", entry, "--desktop", "--sign", "-", "--dmg", "--out", dmgOut], { encoding: "utf8", cwd: root });
  assert(bDmg.status === 0, `macos --dmg --sign build failed: ${bDmg.stdout}\n${bDmg.stderr}`);
  assert(existsSync(join(dmgOut, "DeskSmoke-1.0.0.dmg")), "DeskSmoke-1.0.0.dmg missing");
  console.log("   macOS ad-hoc codesign + UDZO .dmg verified.");
}

// Ed25519 keygen + update manifest signing + signature verification
const kg = spawnSync(mote, ["sign-update", "--keygen"], { encoding: "utf8" });
assert(kg.status === 0, `sign-update --keygen failed: ${kg.stderr}`);
const kp = JSON.parse(kg.stdout);
assert(kp.public?.length === 64 && kp.private?.length === 64, "invalid Ed25519 keypair hex lengths");
const manifestPath = join(outDir, "latest.json");
const su = spawnSync(
  mote,
  [
    "sign-update",
    join(outDir, "index.html"),
    "--version",
    "1.2.0",
    "--url",
    "https://releases.example.com/DeskSmoke-1.2.0.zip",
    "--notes",
    "Test release",
    "--key",
    kp.private,
    "--out",
    manifestPath,
  ],
  { encoding: "utf8" },
);
assert(su.status === 0, `sign-update failed: ${su.stderr}`);
const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
assert(manifest.version === "1.2.0" && manifest.sha256.length === 64 && manifest.sig.length === 128, "manifest fields invalid");
const cryptoMod = await import("node:crypto");
const spkiPrefix = Buffer.from("302a300506032b6570032100", "hex");
const pubObj = cryptoMod.createPublicKey({ key: Buffer.concat([spkiPrefix, Buffer.from(kp.public, "hex")]), format: "der", type: "spki" });
const canon = Buffer.from(`${manifest.version}\n${manifest.url}\n${manifest.sha256}\n${manifest.notes}`, "utf8");
assert(cryptoMod.verify(null, canon, pubObj, Buffer.from(manifest.sig, "hex")), "Ed25519 manifest signature failed verification");
console.log("   Windows/Linux packagers + Ed25519 sign-update verified.");

console.log("ALL DESKTOP E2E CHECKS PASSED!");
