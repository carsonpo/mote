// After tests/models_server.after.mjs: v3.mote only adds to v2's models, and has been
// started on the data. Then v2's build, older than the data, is started on it again
// (`node models_server.v3.mjs older`), and then v3's once more (`newer`).
const base = "http://localhost:5710";
let cookie = "";
const call = async (fn, args) => {
  const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: cookie ? { cookie } : {} });
  const set = r.headers.get("set-cookie");
  if (set) cookie = set.split(";")[0];
  const answer = await r.json().catch(() => ({ e: "no answer" }));
  return r.status == 200 ? answer.v : `${r.status} ${answer.e}`;
};
const step = process.argv[2];
await call("auth.signIn", ["bo@rooms.test", "password of bo"]);
const rooms = await call("Room.find", [{}]);
if (step == "older") {
  console.log("v2's build, older than the data, started on it: Bo's rooms: " + (Array.isArray(rooms) ? rooms.map((r) => `${r.name} (${r.colour}, badge ${"badge" in r ? "shown" : "not known here"})`).join("; ") : rooms));
  const pin = await call("Pin.add", [{ room: rooms[0]?.id, note: "by the older build" }]);
  console.log("it adds a pin, not knowing of a weight: " + (pin.note ?? pin));
} else if (step == "newer") {
  const pins = await call("Pin.find", [{ note: "by the older build" }]);
  console.log("v3's build again: the older build's pin has the weight's default: " + (Array.isArray(pins) ? pins.map((p) => `${p.note}: weight ${p.weight}`).join("; ") : pins));
  console.log("and its own models work as before: " + (await call("Tag.add", [{ room: rooms[0]?.id, word: "cosy" }])).word);
} else {
  const room = await call("Room.set", [rooms[0]?.id, { badge: "new" }]);
  console.log("v3 on v2's data: a room takes a badge: " + (room.badge ?? room));
}
