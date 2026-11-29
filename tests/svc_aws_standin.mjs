// A stand-in of AWS for tests/all.sh real_svc_aws: one address answering as the instance's
// metadata service (IMDSv2), SQS, DynamoDB, SNS, SES v2, Lambda, Bedrock (Converse, and
// ConverseStream in AWS's binary event stream), Secrets Manager, SSM and EventBridge. It
// works out every request's SigV4 signature again for itself, from the request as it
// arrived (any service; the path encoded twice but for S3), and refuses one that differs,
// one signed with keys it did not lend, or one whose session token is not theirs.
//
//   node tests/svc_aws_standin.mjs <port> <the program's port>
//
// GET /_sent: every request so far. POST /_bounce: SNS posts a signed SES bounce to the
// program (signed with tests/svc_aws/sns-key.pem, whose certificate it serves).
// Node's own modules and nothing else.
import http from "node:http";
import crypto from "node:crypto";
import zlib from "node:zlib";
import fs from "node:fs";

const [port, program] = process.argv.slice(2);
const here = new URL(".", import.meta.url).pathname;
const certPem = fs.readFileSync(here + "svc_aws/sns-cert.pem", "utf8");
const keyPem = fs.readFileSync(here + "svc_aws/sns-key.pem", "utf8");
const lent = { id: "ASIASTANDIN0001", secret: "lent-secret-0123456789", token: "lent-session-token-abc" };
const sent = [];
let imdsToken = "";
let count = 0;
const nid = (p) => `${p}-${++count}`;

const enc = (t, slash) => {
  const out = encodeURIComponent(t).replace(/[!'()*]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase());
  return slash ? out.replace(/%2F/g, "/") : out;
};
const hmac = (k, d) => crypto.createHmac("sha256", k).update(d).digest();
const sha = (d) => crypto.createHash("sha256").update(d).digest("hex");
const json = (res, status, body, headers = {}) => { res.writeHead(status, { "content-type": "application/x-amz-json-1.0", "x-amzn-requestid": nid("req"), ...headers }); res.end(JSON.stringify(body)); };
const xml = (res, status, body) => { res.writeHead(status, { "content-type": "text/xml" }); res.end(body); };
const jsonError = (res, status, type, message) => json(res, status, { __type: `com.amazonaws.standin#${type}`, message });

// Whether a request is signed with the lent keys, as SigV4 says: {service} or {wrong}.
const check = (req, path, query) => {
  const m = String(req.headers.authorization ?? "").match(/^AWS4-HMAC-SHA256 Credential=([^/]+)\/(\d{8})\/([^/]+)\/([^/]+)\/aws4_request, SignedHeaders=([^,]+), Signature=([0-9a-f]{64})$/);
  if (!m) return { wrong: "no SigV4 signature" };
  const [, id, day, region, service, names, given] = m;
  if (id !== lent.id) return { wrong: "InvalidClientTokenId" };
  if (req.headers["x-amz-security-token"] !== lent.token) return { wrong: "the session token is not the one lent with these keys" };
  const signed = names.split(";");
  for (const need of ["host", "x-amz-date", "x-amz-security-token"]) if (!signed.includes(need)) return { wrong: `${need} is not signed` };
  const stamp = req.headers["x-amz-date"];
  if (stamp.slice(0, 8) !== day) return { wrong: "the day of the scope is not the request's" };
  const q = [...new URLSearchParams(query)].map(([k, v]) => [enc(k), enc(v)]).sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : a[1] < b[1] ? -1 : 1)).map(([k, v]) => `${k}=${v}`).join("&");
  const headers = signed.map((n) => `${n}:${String(req.headers[n] ?? "").trim().replace(/\s+/g, " ")}\n`).join("");
  const once = enc(decodeURIComponent(path), true);
  const canonical = [req.method, service === "s3" ? once : enc(once, true), q, headers, names, sha(req.raw)].join("\n");
  const toSign = ["AWS4-HMAC-SHA256", stamp, `${day}/${region}/${service}/aws4_request`, sha(canonical)].join("\n");
  const key = hmac(hmac(hmac(hmac("AWS4" + lent.secret, day), region), service), "aws4_request");
  if (hmac(key, toSign).toString("hex") !== given) return { wrong: "SignatureDoesNotMatch" };
  return { service };
};

// ---- The services' state

const queue = [];
const items = new Map();
const keyOf = (k) => JSON.stringify(Object.keys(k).sort().map((n) => [n, k[n]]));

const sqs = (res, target, b) => {
  if (target === "GetQueueUrl") return json(res, 200, { QueueUrl: `http://localhost:${port}/123456789012/${b.QueueName}` });
  if (target === "SendMessage") {
    if (b.QueueUrl.endsWith(".fifo") && !b.MessageGroupId) return jsonError(res, 400, "MissingParameter", "The request must contain the parameter MessageGroupId.");
    const m = { MessageId: crypto.randomUUID(), Body: b.MessageBody, attrs: b.MessageAttributes ?? {}, receives: 0, hidden: 0 };
    queue.push(m);
    return json(res, 200, { MessageId: m.MessageId, MD5OfMessageBody: crypto.createHash("md5").update(b.MessageBody).digest("hex") });
  }
  if (target === "ReceiveMessage") {
    const ready = queue.filter((m) => m.hidden <= Date.now()).slice(0, b.MaxNumberOfMessages ?? 1);
    for (const m of ready) { m.receives++; m.hidden = Date.now() + 1000 * (b.VisibilityTimeout ?? 30); m.ReceiptHandle = nid("receipt"); }
    const reply = () => json(res, 200, { Messages: ready.map((m) => ({ MessageId: m.MessageId, ReceiptHandle: m.ReceiptHandle, Body: m.Body, Attributes: { ApproximateReceiveCount: String(m.receives), SentTimestamp: "1772355600000" }, MessageAttributes: m.attrs })) });
    // (Long polling: an empty queue is waited on, a little, before it says so.)
    return ready.length || !b.WaitTimeSeconds ? reply() : setTimeout(reply, 300);
  }
  if (target === "DeleteMessage") {
    const at = queue.findIndex((m) => m.ReceiptHandle === b.ReceiptHandle);
    if (at < 0) return jsonError(res, 400, "ReceiptHandleIsInvalid", "The input receipt handle is invalid.");
    queue.splice(at, 1);
    return json(res, 200, {});
  }
  if (target === "ChangeMessageVisibility") {
    const m = queue.find((x) => x.ReceiptHandle === b.ReceiptHandle);
    if (m) m.hidden = Date.now() + 1000 * b.VisibilityTimeout;
    return json(res, 200, {});
  }
  if (target === "GetQueueAttributes") return json(res, 200, { Attributes: { ApproximateNumberOfMessages: String(queue.filter((m) => m.hidden <= Date.now()).length), ApproximateNumberOfMessagesNotVisible: String(queue.filter((m) => m.hidden > Date.now()).length), ApproximateNumberOfMessagesDelayed: "0" } });
  return jsonError(res, 400, "InvalidAction", `no ${target} here`);
};

const dynamo = (res, target, b) => {
  const values = b.ExpressionAttributeValues ?? {};
  if (target === "PutItem") {
    const k = keyOf({ pk: b.Item.pk, sk: b.Item.sk });
    if (b.ConditionExpression === "attribute_not_exists(pk)" && items.has(k)) return jsonError(res, 400, "ConditionalCheckFailedException", "The conditional request failed");
    items.set(k, b.Item);
    return json(res, 200, {});
  }
  if (target === "GetItem") return json(res, 200, items.has(keyOf(b.Key)) ? { Item: items.get(keyOf(b.Key)) } : {});
  if (target === "UpdateItem") {
    const item = items.get(keyOf(b.Key));
    if (!item) return jsonError(res, 400, "ConditionalCheckFailedException", "The conditional request failed");
    // (Only "SET #n = :v" and "SET a = a + :v", what the run asks.)
    for (const part of b.UpdateExpression.replace(/^SET /, "").split(",")) {
      const [left, right] = part.split("=").map((s) => s.trim());
      const name = left.startsWith("#") ? b.ExpressionAttributeNames[left] : left;
      const plus = right.match(/^(\w+) \+ (:\w+)$/);
      item[name] = plus ? { N: String(Number(item[plus[1]].N) + Number(values[plus[2]].N)) } : values[right];
    }
    return json(res, 200, { Attributes: item });
  }
  if (target === "Query") {
    const pk = values[":pk"].S;
    let rows = [...items.values()].filter((i) => i.pk.S === pk).sort((a, b2) => (a.sk.S < b2.sk.S ? -1 : 1));
    if (b.ExclusiveStartKey) rows = rows.filter((i) => i.sk.S > b.ExclusiveStartKey.sk.S);
    const page = rows.slice(0, b.Limit ?? 100);
    return json(res, 200, { Items: page, Count: page.length, ...(rows.length > page.length ? { LastEvaluatedKey: { pk: page.at(-1).pk, sk: page.at(-1).sk } } : {}) });
  }
  if (target === "TransactWriteItems") {
    const reasons = b.TransactItems.map((t) => {
      const c = t.ConditionCheck ?? t.Update ?? t.Put;
      if (!c?.ConditionExpression) return { Code: "None" };
      const item = items.get(keyOf(c.Key ?? { pk: c.Item.pk, sk: c.Item.sk }));
      const m = c.ConditionExpression.match(/^(\w+) >= (:\w+)$/);
      const holds = m ? item && Number(item[m[1]].N) >= Number(c.ExpressionAttributeValues[m[2]].N) : !item;
      return holds ? { Code: "None" } : { Code: "ConditionalCheckFailed", Message: "The conditional request failed" };
    });
    if (reasons.some((r) => r.Code !== "None")) return json(res, 400, { __type: "com.amazonaws.dynamodb.v20120810#TransactionCanceledException", message: "Transaction cancelled", CancellationReasons: reasons });
    for (const t of b.TransactItems) {
      if (t.Put) items.set(keyOf({ pk: t.Put.Item.pk, sk: t.Put.Item.sk }), t.Put.Item);
      if (t.Update) dynamo({ writeHead() {}, end() {} }, "UpdateItem", t.Update);
    }
    return json(res, 200, {});
  }
  return jsonError(res, 400, "UnknownOperationException", target);
};

// An event-stream message: headers of strings, a payload, both CRCs.
const frame = (headers, payload) => {
  const hs = Buffer.concat(Object.entries(headers).map(([n, v]) => { const name = Buffer.from(n); const value = Buffer.from(v); const len = Buffer.alloc(2); len.writeUInt16BE(value.length); return Buffer.concat([Buffer.from([name.length]), name, Buffer.from([7]), len, value]); }));
  const body = Buffer.from(JSON.stringify(payload));
  const prelude = Buffer.alloc(8);
  prelude.writeUInt32BE(16 + hs.length + body.length, 0);
  prelude.writeUInt32BE(hs.length, 4);
  const pc = Buffer.alloc(4); pc.writeUInt32BE(zlib.crc32(prelude));
  const most = Buffer.concat([prelude, pc, hs, body]);
  const mc = Buffer.alloc(4); mc.writeUInt32BE(zlib.crc32(most));
  return Buffer.concat([most, mc]);
};
const event = (type, payload) => frame({ ":event-type": type, ":content-type": "application/json", ":message-type": "event" }, payload);

const bedrock = (res, path, b) => {
  const last = b.messages.at(-1);
  const said = last.content.map((c) => c.text ?? (c.toolResult ? `the tool said ${c.toolResult.content[0].text}` : "")).join("");
  const wantsTool = b.toolConfig && /weather in (\w+)/i.test(said);
  if (path.endsWith("/converse")) {
    const content = wantsTool ? [{ text: "Looking." }, { toolUse: { toolUseId: "tu-1", name: "weather", input: { city: said.match(/weather in (\w+)/i)[1] } } }] : [{ text: `You said: ${said}` }];
    return json(res, 200, { output: { message: { role: "assistant", content } }, stopReason: wantsTool ? "tool_use" : "end_turn", usage: { inputTokens: 10, outputTokens: 4, totalTokens: 14 } });
  }
  res.writeHead(200, { "content-type": "application/vnd.amazon.eventstream" });
  const words = `You said: ${said}`.split(" ");
  const parts = [event("messageStart", { role: "assistant" }), ...words.map((w, i) => event("contentBlockDelta", { contentBlockIndex: 0, delta: { text: (i ? " " : "") + w } })), event("contentBlockStop", { contentBlockIndex: 0 }), event("messageStop", { stopReason: "end_turn" }), event("metadata", { usage: { inputTokens: 10, outputTokens: words.length } })];
  // (Sent cut across messages, as a network would cut them.)
  const all = Buffer.concat(parts);
  let at = 0;
  const step = () => { if (at >= all.length) return res.end(); res.write(all.subarray(at, at + 37)); at += 37; setTimeout(step, 2); };
  step();
};

// What SNS signs, for a SignatureVersion 2 message.
const snsSigned = (m) => (m.Type === "Notification" ? ["Message", "MessageId", "Subject", "Timestamp", "TopicArn", "Type"] : ["Message", "MessageId", "SubscribeURL", "Timestamp", "Token", "TopicArn", "Type"]).filter((n) => m[n] !== undefined).map((n) => `${n}\n${m[n]}\n`).join("");
const snsPost = async (m) => {
  const signature = crypto.sign("sha256", Buffer.from(snsSigned(m)), keyPem).toString("base64");
  const r = await fetch(`http://localhost:${program}/mail/ses/events`, { method: "POST", headers: { "content-type": "text/plain; charset=UTF-8", "x-amz-sns-message-type": m.Type }, body: JSON.stringify({ ...m, Signature: signature, SignatureVersion: "2", SigningCertURL: "https://sns.us-east-1.amazonaws.com/SimpleNotificationService-standin.pem" }) });
  return `${r.status} ${await r.text()}`;
};

http.createServer((req, res) => {
  const chunks = [];
  req.on("data", (c) => chunks.push(c));
  req.on("end", async () => {
    req.raw = Buffer.concat(chunks);
    const u = new URL(req.url, `http://localhost:${port}`);
    const path = u.pathname;
    const query = u.search.slice(1);
    if (path === "/_sent") return json(res, 200, sent);
    if (path === "/_bounce") {
      const topic = "arn:aws:sns:us-east-1:123456789012:mail-events";
      const at = new Date().toISOString();
      const confirm = await snsPost({ Type: "SubscriptionConfirmation", MessageId: nid("sns"), Token: "confirm-token", TopicArn: topic, Message: "You have chosen to subscribe.", SubscribeURL: `https://sns.us-east-1.amazonaws.com/?Action=ConfirmSubscription&TopicArn=${topic}&Token=confirm-token`, Timestamp: at });
      const bounce = { Type: "Notification", MessageId: nid("sns"), TopicArn: topic, Timestamp: at, Message: JSON.stringify({ eventType: "Bounce", mail: { messageId: "ses-1", destination: ["gone@shop.test"], commonHeaders: { subject: "Your order" } }, bounce: { bounceType: "Permanent", bounceSubType: "NoEmail", bouncedRecipients: [{ emailAddress: "gone@shop.test", diagnosticCode: "smtp; 550 5.1.1 user unknown" }] } }) };
      const first = await snsPost(bounce);
      const again = await snsPost(bounce);
      // (A forged one: signed, then changed.)
      const f = { ...bounce, MessageId: "sns-forged" };
      const signature = crypto.sign("sha256", Buffer.from(snsSigned(f)), keyPem).toString("base64");
      const r = await fetch(`http://localhost:${program}/mail/ses/events`, { method: "POST", body: JSON.stringify({ ...f, Message: f.Message.replace("gone@", "ada@"), Signature: signature, SignatureVersion: "2", SigningCertURL: "https://sns.us-east-1.amazonaws.com/SimpleNotificationService-standin.pem" }) });
      return json(res, 200, { confirm, first, again, forged: `${r.status} ${await r.text()}` });
    }
    sent.push({ method: req.method, path, query, headers: req.headers, body: req.raw.toString("utf8") });
    // The instance's metadata service.
    if (path === "/latest/api/token" && req.method === "PUT") { imdsToken = nid("imds"); res.writeHead(200); return res.end(imdsToken); }
    if (path.startsWith("/latest/meta-data/")) {
      if (req.headers["x-aws-ec2-metadata-token"] !== imdsToken) { res.writeHead(401); return res.end(); }
      if (path === "/latest/meta-data/iam/security-credentials/") { res.writeHead(200); return res.end("shop-role"); }
      return json(res, 200, { Code: "Success", Type: "AWS-HMAC", AccessKeyId: lent.id, SecretAccessKey: lent.secret, Token: lent.token, Expiration: new Date(Date.now() + 6 * 3600000).toISOString() });
    }
    // SNS's certificate, and its confirmation address (as at sns.us-east-1.amazonaws.com).
    if (path === "/SimpleNotificationService-standin.pem") { res.writeHead(200); return res.end(certPem); }
    if (req.method === "GET" && u.searchParams.get("Action") === "ConfirmSubscription") return xml(res, 200, `<ConfirmSubscriptionResponse><ConfirmSubscriptionResult><SubscriptionArn>${u.searchParams.get("TopicArn")}:sub-1</SubscriptionArn></ConfirmSubscriptionResult></ConfirmSubscriptionResponse>`);
    const signed = check(req, path, query);
    if (signed.wrong) return jsonError(res, 403, signed.wrong === "SignatureDoesNotMatch" || signed.wrong === "InvalidClientTokenId" ? signed.wrong : "AccessDeniedException", signed.wrong);
    const target = String(req.headers["x-amz-target"] ?? "");
    const body = () => JSON.parse(req.raw.toString("utf8") || "{}");
    if (signed.service === "sqs") return sqs(res, target.replace("AmazonSQS.", ""), body());
    if (signed.service === "dynamodb") return dynamo(res, target.replace("DynamoDB_20120810.", ""), body());
    if (signed.service === "secretsmanager") return body().SecretId === "shop/db" ? json(res, 200, { Name: "shop/db", SecretString: JSON.stringify({ user: "shop", password: "pw-standin" }) }) : jsonError(res, 400, "ResourceNotFoundException", "Secrets Manager can't find the specified secret.");
    if (signed.service === "ssm") return json(res, 200, body().NextToken ? { Parameters: [{ Name: "/shop/prod/c", Value: "3" }] } : { Parameters: [{ Name: "/shop/prod/a", Value: "1" }, { Name: "/shop/prod/b", Value: "2" }], NextToken: "t2" });
    if (signed.service === "events") return json(res, 200, { FailedEntryCount: 1, Entries: body().Entries.map((e) => (e.Source.startsWith("aws.") ? { ErrorCode: "NotAuthorizedForSourceException", ErrorMessage: "Not authorized for the source." } : { EventId: nid("event") })) });
    if (signed.service === "sns") {
      const f = new URLSearchParams(req.raw.toString("utf8"));
      if (f.get("Action") !== "Publish") return xml(res, 400, "<ErrorResponse><Error><Code>InvalidAction</Code></Error></ErrorResponse>");
      if (!f.get("TopicArn")?.startsWith("arn:aws:sns:")) return xml(res, 400, "<ErrorResponse><Error><Type>Sender</Type><Code>InvalidParameter</Code><Message>Invalid parameter: TopicArn</Message></Error></ErrorResponse>");
      return xml(res, 200, `<PublishResponse xmlns="http://sns.amazonaws.com/doc/2010-03-31/"><PublishResult><MessageId>${nid("sns")}</MessageId></PublishResult></PublishResponse>`);
    }
    if (signed.service === "ses") {
      const b = body();
      if (!/@shop\.test>?$/.test(b.FromEmailAddress)) return json(res, 400, { message: `Email address is not verified. The following identities failed the check in region US-EAST-1: ${b.FromEmailAddress}` }, { "x-amzn-errortype": "MessageRejected" });
      return json(res, 200, { MessageId: nid("ses") });
    }
    if (signed.service === "lambda") {
      const name = decodeURIComponent(path.split("/")[3]);
      const p = body();
      if (name === "broken") return json(res, 200, { errorType: "TypeError", errorMessage: "x is undefined" }, { "x-amz-function-error": "Unhandled" });
      if (req.headers["x-amz-invocation-type"] === "Event") { res.writeHead(202); return res.end(); }
      return json(res, 200, { resized: p.key, width: 640 }, { "x-amz-executed-version": "7", ...(req.headers["x-amz-log-type"] === "Tail" ? { "x-amz-log-result": Buffer.from("START\nresized\nEND\n").toString("base64") } : {}) });
    }
    if (signed.service === "bedrock") return bedrock(res, decodeURIComponent(path), body());
    return jsonError(res, 400, "UnknownService", signed.service);
  });
}).listen(Number(port));
