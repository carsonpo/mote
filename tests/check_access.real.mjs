// Who may do what: `mote check --access` as the command itself, on the small
// program beside this (tests/check_access/app.mote: every construct, and each thing worth a
// look) and on Slick (examples/slick), where a review by hand found three rules too open.
// Slick's table is long and not pinned whole: what is checked is that each of the three
// is there, under "WORTH A LOOK", in the words a reader would search for.
//
//   bun check_access.real.mjs <mote> <the tests folder>
import { spawnSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";

const [mote, here] = process.argv.slice(2);
const say = (what, got) => console.log(`${what}: ${typeof got == "string" ? got : JSON.stringify(got)}`);
const run = (args, cwd = here) => {
  const r = spawnSync(mote, args, { cwd, encoding: "utf8", maxBuffer: 1 << 26 });
  return { code: r.status, out: r.stdout, err: r.stderr };
};
// (Lines are wrapped: what is looked for is found whatever the breaks.)
const flat = (text) => text.split(/\s+/).join(" ");

console.log("-- the small program: one model, one call");
let r = run(["check", "check_access/app.mote", "--access", "Note"]);
console.log(r.out.trimEnd());
r = run(["check", "check_access/app.mote", "--access", "join"]);
console.log(r.out.trimEnd());
r = run(["check", "check_access/app.mote", "--access", "Nope"]);
say("a name that is not there", [r.code, r.err.trim(), r.out]);

console.log("-- the small program, as data");
r = run(["check", "check_access/app.mote", "--access", "--json"]);
const j = JSON.parse(r.out);
say("exit", r.code);
say("its keys", Object.keys(j));
say("models", j.models.map((m) => `${m.name}${m.readonly ? " (readonly)" : ""}: ${m.rules.map((x) => x.op).join(" ") || "closed"}`));
say("a rule", j.models.find((m) => m.name == "Seat").rules[0]);
say("calls", j.calls.map((c) => `${c.name}: ${c.requires ?? (c.open ? "OPEN" : "none")}`));
say("what join does", { writes: j.calls.find((c) => c.name == "join").writes, reads: j.calls.find((c) => c.name == "join").reads });
say("routes", j.routes.map((x) => x.name));
say("worth a look, by kind", j.worth_a_look.map((l) => l.kind));
say("the runtime's doors", j.runtime.map((d) => d.door));

console.log("-- it is a report: the exit code");
const tmp = `${here}/out/check_access-src`;
mkdirSync(tmp, { recursive: true });
writeFileSync(`${tmp}/page.mote`, 'state n = 0\nbutton "go" press={n += 1}\ntext `${n}`\n');
r = run(["check", `${tmp}/page.mote`, "--access"]);
say("a page with no back end", [r.code, r.out.trim().replace(tmp + "/", "")]);
writeFileSync(`${tmp}/wrong.mote`, "model Note\n  text: string\n  read if nobody == me\ntext \"a\"\n");
r = run(["check", `${tmp}/wrong.mote`, "--access"]);
say("a program that does not compile", [r.code, r.out, r.err.trim().replace(tmp + "/", "").slice(0, 96)]);
r = run(["check", "check_access/app.mote", "--access"]);
say(`a program with ${JSON.parse(run(["check", "check_access/app.mote", "--access", "--json"]).out).worth_a_look.length} things worth a look`, r.code);

console.log("-- Slick (examples/slick): the three rules a review by hand found too open");
r = run(["check", "examples/slick/app.mote", "--access"], `${here}/..`);
say("exit", r.code);
const all = r.out;
const cut = all.indexOf("\nWORTH A LOOK");
const table = flat(all.slice(0, cut));
const look = flat(all.slice(cut));
say("the first lines", all.split("\n").slice(0, 2).map((l) => l.replace(/\d+ worth a look/, "<n> worth a look")));
const found = (what, wants, where = look) => say(what, wants.every((w) => where.includes(flat(w))) ? "there" : `MISSING ${wants.filter((w) => !where.includes(flat(w)))}`);
// 1. A read wider than the screen that uses it: every member who is not a guest reads every
//    invitation's code, and the code is what `joinInvite` takes as proof.
found("the table: Invite.read, in words", ["= whoever has a `Member` row (user: me) with workspace: this row's, active: true, guest: false [not tested here: role]"], table);
found("worth a look: an invitation's code is read by all of them, and joins", [
  "`Invite.code` is sent to everyone who may read the row",
  "`peekInvite`, `joinInvite` find the `Invite` row by `code` alone, from a value the caller sends",
]);
// 2. A write open to a role that should not have it: any member of a channel, a guest too,
//    removes pins and changes and removes bookmarks.
found("worth a look: a channel member alone removes pins and bookmarks", [
  "`exists(ChannelMember, {user: me, …, active: true})` alone decides some writes, and not others",
  "Pin.remove · Bookmark.change (title, url, emoji, rank, folder) · Bookmark.remove",
  "and exists(Member, {user: me, …, active: true, guest: false}): Channel.change (name, topic, about)",
  "so the first group never asks about `Member.guest`",
  "`Pin.by`, `Bookmark.by`",
]);
// 3. A page write that goes past the `server fn` meant to guard it.
found("worth a look: user groups and webhooks, written past their fns", [
  "`UserGroup`: a page may write it directly, past the `server fn` that writes it",
  "`saveGroup` (requires signedIn, people.mote:481) does it for the page",
  "no page code of this program asks for `UserGroup.add`, `UserGroup.change`, `UserGroup.remove` itself",
  "`Webhook`: a page may write it directly, past the `server fn` that writes it",
  "`hookRemove` (requires signedIn, automation.mote:250) does it for the page",
]);
found("and the calls anyone may make", ["`server fn`s with no `requires`, in a program where people sign in", "`forgotPassword(email)`", "`peekInvite`"]);
say("one model of it", run(["check", "examples/slick/app.mote", "--access", "Pin"], `${here}/..`).out.split("\n").filter((l) => /^  (read|add|remove)|closed/.test(l)).map((l) => l.trim().slice(0, 60)));
