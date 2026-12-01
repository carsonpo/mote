// A stand-in DNS server on UDP (tests/all.sh real_dns): it answers from the table below, says a
// name it has not does not exist (NXDOMAIN), a kind it has none of is empty (NODATA), and never
// answers for slow.test (for a time-out).
//
//   node tests/dns_standin.mjs <port> [table.json]
//
// A table of another run's (tests/mail_deliver/dns.json) is read from the file named, in the
// same form as the one below.
import dgram from "node:dgram";
import { readFileSync } from "node:fs";

const [port, tableFile] = process.argv.slice(2);
const TYPES = { A: 1, NS: 2, CNAME: 5, PTR: 12, MX: 15, TXT: 16, AAAA: 28, SRV: 33, CAA: 257 };
const table = tableFile ? JSON.parse(readFileSync(tableFile, "utf8")) : {
  "shop.example.com": { CNAME: ["custom.myapp.test"] },
  "_myapp.shop.example.com": { TXT: [["myapp-verify=4f1c2a9e"], ["v=other", " joined"]] },
  "example.test": {
    MX: [[10, "mx1.example.test"], [20, "mx2.example.test"]],
    TXT: [["v=spf1 include:_spf.example.test -all"]],
    NS: ["ns1.example.test", "ns2.example.test"],
    CAA: [[0, "issue", "letsencrypt.org"], [128, "iodef", "mailto:security@example.test"]],
    A: ["192.0.2.10"],
    AAAA: ["2001:db8::10"],
  },
  "_sip._tcp.example.test": { SRV: [[10, 60, 5060, "sip.example.test"]] },
  "wrong.example.com": { CNAME: ["elsewhere.test"] },
  "_myapp.wrong.example.com": { TXT: [["myapp-verify=00000000"]] },
};

const name = (n) => Buffer.concat([...n.split(".").filter(Boolean).map((p) => Buffer.concat([Buffer.from([p.length]), Buffer.from(p)])), Buffer.from([0])]);
const u16 = (n) => Buffer.from([n >> 8, n & 255]);
const rdata = (type, r) => {
  switch (type) {
    case "A": return Buffer.from(r.split(".").map(Number));
    case "AAAA": {
      const [a, b] = r.split("::");
      const left = a ? a.split(":") : [], right = b ? b.split(":") : [];
      const all = [...left, ...Array(8 - left.length - right.length).fill("0"), ...right];
      return Buffer.concat(all.map((h) => u16(parseInt(h, 16))));
    }
    case "CNAME": case "NS": case "PTR": return name(r);
    case "TXT": return Buffer.concat(r.map((s) => Buffer.concat([Buffer.from([Buffer.byteLength(s)]), Buffer.from(s)])));
    case "MX": return Buffer.concat([u16(r[0]), name(r[1])]);
    case "SRV": return Buffer.concat([u16(r[0]), u16(r[1]), u16(r[2]), name(r[3])]);
    case "CAA": return Buffer.concat([Buffer.from([r[0], r[1].length]), Buffer.from(r[1]), Buffer.from(r[2])]);
  }
};

const server = dgram.createSocket("udp4");
server.on("message", (msg, from) => {
  // The question: its name, read label by label, then its type.
  let at = 12;
  const labels = [];
  while (msg[at] !== 0) { labels.push(msg.subarray(at + 1, at + 1 + msg[at]).toString()); at += msg[at] + 1; }
  const qname = labels.join(".").toLowerCase();
  const qtype = msg.readUInt16BE(at + 1);
  const question = msg.subarray(12, at + 5);
  if (qname === "slow.test") return;
  const kind = Object.keys(TYPES).find((k) => TYPES[k] === qtype);
  const entry = table[qname];
  const records = entry && kind ? entry[kind] ?? [] : [];
  const answers = records.map((r) => {
    const data = rdata(kind, r);
    return Buffer.concat([u16(0xc00c), u16(qtype), u16(1), Buffer.from([0, 0, 0, 60]), u16(data.length), data]);
  });
  const header = Buffer.concat([msg.subarray(0, 2), Buffer.from([0x81, entry ? 0x80 : 0x83]), u16(1), u16(answers.length), u16(0), u16(0)]);
  server.send(Buffer.concat([header, question, ...answers]), from.port, from.address);
});
server.bind(+port, "127.0.0.1");
