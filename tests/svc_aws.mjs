// The aws extension against a stand-in of AWS (tests/all.sh real_svc_aws) that lends the
// program a role's keys by IMDSv2 and works every SigV4 signature out again for itself: the
// program of tests/svc_aws/app.mote, and SNS's part played by the stand-in (a signed bounce).
//
//   node tests/svc_aws.mjs <program's port> <stand-in's port>
const [port, aws] = process.argv.slice(2);
const say = (...xs) => console.log(...xs);
const post = async (path, body) => (await fetch(`http://localhost:${port}${path}`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body ?? {}) })).json();
let seen = 0;
const lately = async () => {
  const all = await (await fetch(`http://localhost:${aws}/_sent`)).json();
  const out = all.slice(seen);
  seen = all.length;
  return out;
};
const scope = (x) => (x.headers.authorization ?? "").replace(/^.*Credential=([^/]+)\/\d{8}\/([^/]+)\/([^/]+)\/.*$/, "$1 $2 $3");
const strip = (o) => JSON.stringify(o).replace(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g, "<uuid>").replace(/(ses|sns|event)-\d+/g, "$1-<n>");

say("-- SQS: the role's keys from IMDSv2, sent, long-polled, handled, the failed one left");
say(`  ${strip(await post("/t/sqs"))}`);
let r = await lately();
say(`  ${r.slice(0, 3).map((x) => `${x.method} ${x.path}`).join(" | ")}`);
say(`  signed: ${[...new Set(r.filter((x) => x.headers.authorization).map(scope))].join(" | ")}`);
say(`  ${r.filter((x) => x.headers["x-amz-target"]).map((x) => x.headers["x-amz-target"].replace("AmazonSQS.", "")).join(" ")}`);
say(`  the session token sent each time: ${r.filter((x) => x.headers.authorization).every((x) => x.headers["x-amz-security-token"] === "lent-session-token-abc")}`);

say("-- DynamoDB: put, a condition refused, updated, queried page by page, a transaction twice");
say(`  ${strip(await post("/t/dynamo"))}`);
r = await lately();
say(`  ${r.map((x) => x.headers["x-amz-target"].replace("DynamoDB_20120810.", "")).join(" ")}`);
say(`  keys asked again for: ${r.some((x) => x.path.startsWith("/latest/"))}`);

say("-- Lambda, Secrets Manager, SSM, EventBridge, SNS");
say(`  ${strip(await post("/t/more"))}`);
r = await lately();
say(`  ${r.map((x) => `${scope(x).split(" ")[2]}:${x.headers["x-amz-target"] ?? `${x.method} ${decodeURIComponent(x.path)}`}`).join(" | ")}`);

say("-- SES behind mailSend; a sender SES has not verified");
say(`  ${strip(await post("/t/mail", { to: "ada@shop.test" }))}`);
say(`  ${strip(await post("/t/mail", { to: "ada@shop.test", from: "x@elsewhere.test" }))}`);
r = await lately();
say(`  ${r.map((x) => `${x.method} ${x.path} (${scope(x).split(" ")[2]})`).join(" | ")}`);

say("-- SNS posts SES's events: a confirmation, a bounce, the same again, one forged");
const b = await (await fetch(`http://localhost:${aws}/_bounce`, { method: "POST" })).json();
for (const k of ["confirm", "first", "again", "forged"]) say(`  ${k}: ${b[k]}`);
r = await lately();
say(`  the program asked: ${r.map((x) => `${x.method} ${x.path}${x.query.startsWith("Action=") ? `?${x.query.split("&")[0]}` : ""}`).join(" | ")}`);
say(`  suppressed: ${JSON.stringify(await post("/t/suppressed"))}`);
say(`  a message to the address that bounced: ${strip(await post("/t/mail", { to: "gone@shop.test" }))}`);

say("-- Bedrock behind the ai extension: a tool called and answered; a turn streamed");
say(`  ${JSON.stringify(await post("/t/ai", { text: "What is the weather in Oslo?" }))}`);
say(`  ${JSON.stringify(await post("/t/ai", { text: "hello there", stream: true }))}`);
r = await lately();
say(`  ${r.map((x) => `${x.method} ${decodeURIComponent(x.path)} (${scope(x).split(" ")[2]})`).join(" | ")}`);
