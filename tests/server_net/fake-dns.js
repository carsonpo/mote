// Loaded before the back end in tests/all.sh `real_server_net` (`bun --preload`):
// a resolver that answers a few `.test` names as the test needs them, and counts
// how often each was asked (FAKE_DNS_LOG, a line a lookup).
//
//   open.test, first.test, secure.test, other.test   this machine
//   flip.test    a public address the first time, this machine ever after: the
//                shape of DNS rebinding (what is checked is not what is fetched)
const dns = require("node:dns");
const fs = require("node:fs");
const real = dns.promises.lookup;
const asked = {};
dns.promises.lookup = async (name, options) => {
  asked[name] = (asked[name] ?? 0) + 1;
  if (process.env.FAKE_DNS_LOG && name.endsWith(".test")) fs.appendFileSync(process.env.FAKE_DNS_LOG, name + "\n");
  const here = [{ address: "127.0.0.1", family: 4 }];
  if (["open.test", "first.test", "secure.test", "other.test"].includes(name)) return here;
  // (192.0.2.0/24 is kept for documents: public by the rules, and nothing is there.)
  if (name == "flip.test") return asked[name] == 1 ? [{ address: "192.0.2.7", family: 4 }] : here;
  if (name == "both.test") return [{ address: "192.0.2.7", family: 4 }, { address: "10.0.0.8", family: 4 }];
  return real(name, options);
};
