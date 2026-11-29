// After tests/models_server.real.mjs: the back end was built from a changed
// schema (tests/models_server/v2.mote) and started again on the same data.
// Bo signs in and reads what the first build kept, as the second one has it.
const base = "http://localhost:5710";
let cookie = "";
const call = async (fn, args) => {
  const r = await fetch(`${base}/rpc/${fn}`, { method: "POST", body: JSON.stringify(args), headers: cookie ? { cookie } : {} });
  const set = r.headers.get("set-cookie");
  if (set) cookie = set.split(";")[0];
  const answer = await r.json();
  return r.status == 200 ? answer.v : `${r.status} ${answer.e}`;
};
await call("auth.signIn", ["bo@rooms.test", "password of bo"]);
const rooms = await call("Room.find", [{}]);
console.log("started again on the old data, Bo's room has the new field's default and its renamed one: " + (Array.isArray(rooms) ? rooms.map((r) => `${r.name}: colour ${r.colour}, about ${r.about}, topic ${"topic" in r ? "still there" : "gone"}`).join("; ") : rooms));
const pin = await call("Pin.add", [{ room: rooms[0]?.id, note: "kept" }]);
console.log("the new model takes a row: " + (pin.note ?? pin));
console.log("and the old rows are all there: " + (await call("Message.count", [{}])) + " message(s) Bo may read");
