// A WebSocket server for tests/all.sh real_sockets (run with bun: node has no WebSocket server).
//
//   bun tests/ws_standin.mjs <port>
//
// At /echo: "hi <x-key header> <protocol asked>", then each message back (text as "echo:…",
// bytes reversed); "close me" closes with 4001 "asked". At /flaky: "hi", then after "drop" the
// connection is cut (no close frame); the next connection says "hi again".
let flaky = 0;
Bun.serve({
  port: +process.argv[2],
  hostname: "127.0.0.1",
  fetch(req, server) {
    const path = new URL(req.url).pathname;
    const proto = req.headers.get("sec-websocket-protocol") ?? "";
    // (Bun's server answers with the first protocol asked by itself; saying it here as well sends
    // it twice under Bun 1.2, which a client that checks refuses.)
    const ok = server.upgrade(req, { data: { path, key: req.headers.get("x-key") ?? "none", proto } });
    return ok ? undefined : new Response("not a WebSocket", { status: 400 });
  },
  websocket: {
    open(ws) {
      if (ws.data.path === "/flaky") { flaky += 1; ws.send(flaky === 1 ? "hi" : "hi again"); return; }
      ws.send(`hi ${ws.data.key} ${ws.data.proto || "none"}`);
    },
    message(ws, m) {
      if (ws.data.path === "/flaky") { if (m === "drop") ws.terminate(); else ws.send("echo:" + m); return; }
      if (m === "close me") return ws.close(4001, "asked");
      if (typeof m === "string") return ws.send("echo:" + m);
      ws.send(new Uint8Array(m).reverse());
    },
  },
});
