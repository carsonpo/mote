//! Guarding: `rule` (shared by a model's lines and `requires`), `requires` a test and
//! `requires anyone`, the warning for a `server fn` that says nothing, `limit`, `secret`,
//! and acting as someone (`auth.as`, `auth.asEnd`, `auth.actor`, `auth.acting`).

use crate::build::compile_str;

fn ok(src: &str) -> (String, String) {
    match compile_str(src) {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

const MODELS: &str = "model Member\n  channel: string\n  who: id = me\n  role: string = \"member\"\n  read if who == me\n  add if me != none\nmodel Message\n  channel: string\n  from: id = me\n  text: string\n  read if member(channel)\n  remove if from == me || admin\n";
const RULES: &str = "rule member(channel: id) = exists(Member, {channel: channel, who: me})\nrule admin = exists(Member, {who: me, role: \"admin\"})\n";
const PAGE: &str = "action go\n  auth.signIn(\"a\", \"b\")?\nbutton \"go\" press=go\n";

fn program(fns: &str) -> String {
    format!("{RULES}{MODELS}{fns}\n{PAGE}")
}

#[test]
fn a_rule_in_a_models_line_is_the_test_written_there() {
    let with = program("");
    let without = with
        .replace(RULES, "")
        .replace("read if member(channel)", "read if exists(Member, {channel: channel, who: me})")
        .replace("from == me || admin", "from == me || exists(Member, {who: me, role: \"admin\"})");
    let (_, a) = ok(&with);
    let (_, b) = ok(&without);
    // The engine is given the same trees either way: SQL, `near` and all that follows are as they were.
    let schema = |s: &str| s[s.find("MDS(").unwrap()..s.find(");MDH(").unwrap()].to_string();
    assert_eq!(schema(&a).replace(",\"app\":", ""), schema(&b).replace(",\"app\":", ""));
    assert!(a.contains("[\"exists\",\"Member\",[[\"channel\",[\"f\",\"channel\"]],[\"who\",[\"me\"]]]]"), "{a}");
    // What a build says of the model keeps the rule's name.
    let o = compile_str(&with).ok().unwrap();
    let table = o.models.unwrap().table.join("\n");
    assert!(table.contains("read if member(channel)") && table.contains("remove if from == me || admin"), "{table}");
    // A rule may name another; `signedIn` in one is `me != none` in a model's line.
    let chained = with
        .replace("rule admin =", "rule staff = signedIn && admin\nrule admin =")
        .replace("from == me || admin", "from == me || staff");
    let (_, c) = ok(&chained);
    assert!(c.contains("[\"and\",[\"!=\",[\"me\"],[\"v\",null]],[\"exists\",\"Member\",[[\"who\",[\"me\"]],[\"role\",[\"v\",\"admin\"]]]]]"), "{c}");
    // A model's own field of a rule's name is the field; `admin()` is always the rule.
    let field = "rule admin = exists(Flag, {who: me})\nmodel Flag\n  who: id = me\n  admin: bool = false\n  read if admin\n  add if admin()\ntext \"x\"\n";
    let (_, f) = ok(field);
    assert!(
        f.contains("read:[\"f\",\"admin\"]") && f.contains("add:[\"exists\",\"Flag\",[[\"who\",[\"me\"]]]]"),
        "{f}"
    );
}

#[test]
fn what_is_wrong_in_a_rule_is_said() {
    let no = said(&program("").replace("read if member(channel)", "read if member(channel, 1)"));
    assert!(no.contains("H130]: the rule `member` takes 1 value, and is given 2"), "{no}");
    assert!(
        no.contains("it is declared `rule member(channel: id) = exists(Member, {channel: channel, who: me})`"),
        "{no}"
    );
    let no = said(&program("rule a = b\nrule b = a"));
    assert!(no.contains("H130]: the rule `a` names itself, directly or through another rule"), "{no}");
    assert!(no.contains("H130]: the rule `b` names itself"), "{no}");
    let no = said(&program("rule admin = signedIn"));
    assert!(no.contains("H130]: there are two rules called `admin`"), "{no}");
    let no = said(&program("rule signedIn = me != none"));
    assert!(no.contains("H130]: a rule cannot be called `signedIn`"), "{no}");
    let no = said(&program("rule Member = me != none"));
    assert!(no.contains("H130]: `Member` is a model, and cannot be a rule's name too"), "{no}");
    let no = said(&program("shape Post\n  channel: string\nrule mine(p: Post) = member(p.channel)"));
    assert!(
        no.contains("H130]: the rule `mine` takes `p: Post`: a rule's parameter is an id, a text, a number or a bool"),
        "{no}"
    );
    let no = said(&program("rule odd(n: number) = member(n)"));
    assert!(no.contains("H130]: the rule `member` takes `channel: id`, and `n` is another kind of value"), "{no}");
    let no = said(&program("rule late = Date.now() > 3"));
    assert!(
        no.contains("H132]: the rule `late` cannot say") && no.contains("anything richer is checked in the fn's body"),
        "{no}"
    );
    let no = said(&program("rule far(x: id) = exists(Member, {nope: x})"));
    assert!(
        no.contains("H132]: `Member` has no field `nope` to match on") && no.contains("it has: id, channel, who, role"),
        "{no}"
    );
    let no = said(&program("rule odd(x: id) = y == me"));
    assert!(
        no.contains("H132]: the rule `odd` reads `y`, which is not one of its parameters")
            && no.contains("it may read: `x`, `me`"),
        "{no}"
    );
}

#[test]
fn requires_takes_a_test_over_the_fns_own_parameters() {
    let fns = "shape Post\n  channel: string\n  text: string\nserver fn purge(channel: id, hard: bool): number requires admin && (member(channel) || !hard)\n  return 1\nserver fn status(): string requires anyone\n  return \"up\"\nserver fn post(p: Post): string requires member(p.channel)\n  return p.text\nserver fn plain(): string requires signedIn\n  return \"\"\nserver live fn feed(channel: id): Message[] requires member(channel)\n  return Message.find({channel})?\nserver route GET \"/export/:channel\"(req) requires member(channel) || member(req.params.channel)\n  return {text: \"\"}";
    let (page, s) = ok(&program(fns));
    // The rules, once, for the runtime; each guard after the fn's types, as a tree over its arguments.
    assert!(s.contains("GRDR({\"member\":[1,[\"exists\",\"Member\",[[\"channel\",[\"a\",0]],[\"who\",[\"me\"]]]]],\"admin\":[0,[\"exists\",\"Member\",[[\"who\",[\"me\"]],[\"role\",[\"v\",\"admin\"]]]]]});"), "{s}");
    // (An `id` is checked as a text at the door; a test that asks who is signed in is `signedIn` first.)
    assert!(s.contains("\"purge\":[$purge,[\"s\",\"b\"],[\"channel\",\"hard\"],\"signedIn\",null,{t:[\"and\",[\"call\",\"admin\",[]],[\"or\",[\"call\",\"member\",[[\"a\",0]]],[\"not\",[\"a\",1]]]]}]"), "{s}");
    assert!(s.contains("\"status\":[$status,[],[],\"anyone\"]"), "{s}");
    assert!(s.contains("\"post\":[$post,[[\"$\",\"Post\"]],[\"p\"],\"signedIn\",null,{t:[\"call\",\"member\",[[\"a\",0,\"channel\"]]]}]"), "{s}");
    assert!(s.contains("\"plain\":[$plain,[],[],\"signedIn\"]"), "{s}");
    assert!(
        s.contains("\"feed\":[$feed,[\"s\"],[\"channel\"],\"signedIn\",")
            && s.contains("{t:[\"call\",\"member\",[[\"a\",0]]]}"),
        "{s}"
    );
    assert!(s.contains("\"signedIn\",{t:[\"or\",[\"call\",\"member\",[[\"p\",\"channel\"]]],[\"call\",\"member\",[[\"p\",\"channel\"]]]]}]"), "{s}");
    // The runtime's part is there only when something is guarded beyond a word; none of it is in the page.
    assert!(s.contains("let GRDR=") && !page.contains("GRDR"), "{page}");
    let (_, plain) =
        ok("server fn a(): string requires signedIn\n  return \"\"\naction go\n  a()?\nbutton \"go\" press=go\n");
    assert!(!plain.contains("GRDR") && plain.contains("\"a\":[$a,[],[],\"signedIn\"]"), "{plain}");
    // A rule that does not ask who is signed in does not ask for a session.
    let open = "model Flag\n  name: string\n  on: bool\n  read anyone\nrule beta = exists(Flag, {name: \"beta\", on: true})\nserver fn try(): string requires beta\n  return \"\"\naction go\n  try()?\nbutton \"go\" press=go\n";
    let (_, s) = ok(open);
    assert!(s.contains("\"try\":[$try,[],[],null,null,{t:[\"call\",\"beta\",[]]}]"), "{s}");
}

#[test]
fn what_is_wrong_after_requires_is_said() {
    let no = said(&program("server fn f(): string requires staff\n  return \"\""));
    assert!(
        no.contains("H131]: `requires` of `f`: there is no rule `staff`")
            && no.contains("the rules are: `member`, `admin`; and `signedIn`, `anyone`, `peer`"),
        "{no}"
    );
    let no = said("server fn f(): string requires staff\n  return \"\"\ntext \"x\"\n");
    assert!(no.contains("declare it: `rule staff = exists(Member, {who: me, role: \"admin\"})`"), "{no}");
    let no = said(&program("server fn f(): string requires anyone || admin\n  return \"\""));
    assert!(no.contains("H131]: `anyone` stands alone after `requires`"), "{no}");
    let no = said(&program("server fn f(): string requires peer && admin\n  return \"\""));
    assert!(no.contains("H131]: `peer` stands alone after `requires`"), "{no}");
    let no =
        said(&program("shape Post\n  channel: string\nserver fn f(p: Post): string requires member(p)\n  return \"\""));
    assert!(
        no.contains("H132]: `requires` of `f` reads `p`, which is `Post`")
            && no.contains("pass the id as its own parameter"),
        "{no}"
    );
    let no = said(&program("server fn f(c: string?): string requires member(c)\n  return \"\""));
    assert!(
        no.contains("H132]: `requires` of `f` reads `c`, which is `string?`")
            && no.contains("a value that may be none"),
        "{no}"
    );
    let no = said(&program("server fn f(n: number): string requires member(n)\n  return \"\""));
    assert!(no.contains("H130]: the rule `member` takes `channel: id`, and `n` is another kind of value"), "{no}");
    let no = said(&program("server fn f(c: id): string requires member(d)\n  return \"\""));
    assert!(
        no.contains("H132]: `requires` of `f` reads `d`, which is not one of its parameters")
            && no.contains("it may read: `c`, `me`"),
        "{no}"
    );
    let no =
        said(&program("server route GET \"/x/:id\"(req) requires member(req.params.other)\n  return {text: \"\"}"));
    assert!(no.contains("H132]: `requires` of `GET /x/:id` reads `req.params.other`"), "{no}");
    // `requires` is still a `server fn`'s word, and `peer` a plain one's.
    assert!(said("fn f(): string requires signedIn\n  return \"\"\ntext f()\n").contains("H094]"));
    let no = said(&program("server fn f(): string requires\n  return \"\""));
    assert!(no.contains("expected who may call it: `signedIn`, `anyone`, `peer`, or a rule"), "{no}");
}

#[test]
fn a_server_fn_that_says_nothing_is_warned_of_where_people_sign_in() {
    let src = program("server fn open(): string\n  return \"\"\nserver fn meant(): string requires anyone\n  return \"\"\nserver live fn feed(): string\n  return \"\"\nserver fn mine(): string requires signedIn\n  return \"\"\nserver fn theirs(): string requires peer\n  return \"\"");
    let o = compile_str(&src).ok().unwrap();
    let all: Vec<String> = o.warnings.iter().map(|d| d.human_warning()).collect();
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(
        all[0].contains("warning[H134]: `open` has no `requires`: anyone who reaches the back end may call it"),
        "{all:?}"
    );
    assert!(
        all[0].contains("`requires signedIn`")
            && all[0].contains("`requires anyone`")
            && all[0].contains("`requires peer`"),
        "{all:?}"
    );
    assert!(all[1].contains("`feed` has no `requires`"), "{all:?}");
    assert!(o.warnings[0].json_warning().ends_with(",\"severity\":\"warning\"}"), "{}", o.warnings[0].json_warning());
    // A program nobody signs in to is not told: there is nobody to require.
    let o = compile_str("server fn open(): string\n  return \"\"\naction go\n  open()?\nbutton \"go\" press=go\n")
        .ok()
        .unwrap();
    assert!(o.warnings.is_empty());
}

#[test]
fn a_limit_is_a_count_in_a_time_by_someone() {
    let fns = "server fn a(): string requires anyone limit 5 per minute\n  return \"\"\nserver fn b(email: string): string limit 3 per hour by email\n  return \"\"\nserver fn c(): string requires admin limit 100 per day by me\n  return \"\"\nserver fn d(): number limit 2 per second by ip = 1\nserver route POST \"/hook/:token\"(req) limit 10 per minute by token\n  return {text: \"\"}";
    let (_, s) = ok(&program(fns));
    assert!(s.contains("\"a\":[$a,[],[],\"anyone\",null,{l:[5,60,0]}]"), "{s}");
    assert!(s.contains("\"b\":[$b,[\"s\"],[\"email\"],null,null,{l:[3,3600,[\"a\",0]]}]"), "{s}");
    assert!(s.contains("\"c\":[$c,[],[],\"signedIn\",null,{t:[\"call\",\"admin\",[]],l:[100,86400,\"me\"]}]"), "{s}");
    assert!(s.contains("\"d\":[$d,[],[],null,null,{l:[2,1,\"ip\"]}]"), "{s}");
    assert!(
        s.contains("[\"POST\",\"/hook/:token\",$route$POST$") && s.contains(",null,{l:[10,60,[\"p\",\"token\"]]}]"),
        "{s}"
    );
    let no = said(&program("server fn a(): string limit 5 per week\n  return \"\""));
    assert!(no.contains("H133]: `limit` of `a` is a whole number of calls per second, minute, hour or day"), "{no}");
    let no = said(&program("server fn a(): string limit 0 per minute\n  return \"\""));
    assert!(no.contains("H133]"), "{no}");
    let no = said(&program("server fn a(): string limit 5 per minute by nobody\n  return \"\""));
    assert!(no.contains("H133]: `limit … by nobody` of `a`: `nobody` is not `me`, `ip`, or a parameter"), "{no}");
    // The page knows a call made too often by its kind.
    let (page, _) = ok(&program("server fn a(): string requires anyone limit 5 per minute\n  return \"\"")
        .replace("auth.signIn(\"a\", \"b\")?", "a()?"));
    assert!(page.contains("429:\"limited\""), "{page}");
}

#[test]
fn a_secret_is_read_on_the_back_end_and_does_not_leave_it() {
    let src = "model Kept\n  text: string\n  read anyone\nserver fn pay(n: number): string\n  let key = secret(\"PAY_KEY\")\n  let sig = crypto.hmac(key, `${n}`)?\n  log.info(\"paying\", {key})\n  net.send(\"POST\", env(\"PAY_URL\"), {headers: {authorization: `Bearer ${secret(\"PAY_KEY\")}`}})?\n  return sig.hex()\nserver start\n  log(secret(\"HOOK_KEY\"))\naction go\n  pay(1)?\nbutton \"go\" press=go\n";
    let o = compile_str(src).ok().unwrap();
    let s = o.server.as_ref().unwrap().0.clone();
    // Every key is given to the runtime as the back end starts: it says which are missing, all at once.
    assert!(s.contains("SECS([\"PAY_KEY\",\"HOOK_KEY\"],[]);") && s.contains("SEC(\"PAY_KEY\")"), "{s}");
    assert!(s.contains("does not start without its secrets") && !o.html.contains("PAY_KEY"), "{s}");
    assert_eq!(o.secrets.iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["PAY_KEY", "HOOK_KEY"]);
    assert_eq!(o.env.iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["PAY_URL"]);
    let example = crate::ops::env_example_with(&o.env, &o.secrets, &s);
    assert!(
        example.contains("# REQUIRED. Its secrets") && example.contains("# line:5, line:8 (required)\nPAY_KEY=\n"),
        "{example}"
    );
    assert!(example.contains("# line:8\nPAY_URL=\n"), "{example}");
    let api = crate::api::parse(o.api.as_ref().unwrap()).unwrap();
    assert_eq!(api.get("secrets").compact(), "[\"HOOK_KEY\", \"PAY_KEY\"]");
    assert_eq!(api.get("env").compact(), "[\"PAY_URL\"]");
    // `env` is a plain setting now: what it gives is not kept from the log (only what `secret` gives is).
    let (_, plain) = ok("server fn a(): string\n  return env(\"SITE\")\naction go\n  a()?\nbutton \"go\" press=go\n");
    assert!(plain.contains("ENV=a=>process.env[a]??\"\"") && !plain.contains("SECS("), "{plain}");
    // Where it would leave, within one fn: returned, emitted, kept in a row, said in `fail`.
    let fnd = |body: &str| {
        format!("model Kept\n  text: string\n  read anyone\nserver fn f(n: number): string\n{body}\naction go\n  f(1)?\nbutton \"go\" press=go\n")
    };
    let no = said(&fnd("  return secret(\"K\")"));
    assert!(
        no.contains("H136]: `f` returns what `secret(…)` gave")
            && no.contains("This check follows a value inside one fn"),
        "{no}"
    );
    let no = said(&fnd("  let k = secret(\"K\")\n  let shown = `key ${k.trim()}`\n  return shown"));
    assert!(no.contains("H136]: `f` returns what `secret(…)` gave"), "{no}");
    let no = said(&fnd("  let k = secret(\"K\")\n  emit(\"key\", {k})\n  return \"\""));
    assert!(no.contains("H136]: what `secret(…)` gave would leave the back end: `emit` sends it to pages"), "{no}");
    let no = said(&fnd("  Kept.add({text: secret(\"K\")})?\n  return \"\""));
    assert!(no.contains("H136]: what `secret(…)` gave would leave the back end: `Kept.add` keeps it in a row"), "{no}");
    let no = said(&fnd("  let k = secret(\"K\")\n  if n > 1 fail(`bad key ${k}`)?\n  return \"\""));
    assert!(no.contains("H136]: what `secret(…)` gave would leave the back end: `fail`'s words"), "{no}");
    // What was made with it is not it.
    ok(&fnd("  let k = secret(\"K\")\n  return (crypto.hmac(k, \"x\")?).hex()"));
    ok(&fnd("  return secret(\"K\") == \"\" ? \"unset\" : \"set\""));
    // The key is written out; and the page has no secrets.
    let no = said(&fnd("  let name = \"K\"\n  return crypto.hash(secret(name))?"));
    assert!(no.contains("H135]: `secret` takes one key, written out") && no.contains("is `env(name)`"), "{no}");
    let no = said("state s = \"\"\naction go\n  s = secret(\"K\")\nbutton \"go\" press=go\ntext s\n");
    assert!(no.contains("H092]: `secret` is the back end's: the page has none, and must have none"), "{no}");
}

#[test]
fn acting_as_someone_is_begun_by_a_guarded_server_fn() {
    let src = "model Staff\n  who: id unique\n  read if who == me\nrule support = exists(Staff, {who: me})\nserver fn actAs(u: id): string requires support\n  let real = auth.me()?\n  let them = auth.as(u, {look: false, minutes: 10})?\n  let by = auth.actor()?\n  return `${them.email} by ${by?.email ?? real?.email ?? \"\"}`\nserver fn done(): string requires signedIn\n  auth.asEnd()?\n  return \"\"\nstate note = \"\"\naction act(u: string)\n  note = actAs(u)?\naction end\n  auth.asEnd()?\nbutton \"End\" press=end\ntext `${auth.acting?.as?.email ?? \"\"} ${auth.acting?.by?.id ?? \"\"} ${auth.acting?.look ?? false} ${auth.acting?.until ?? 0}`\n";
    let (page, s) = ok(src);
    assert!(s.contains("(await AUAS($u,{\"look\":false,\"minutes\":10}))") && s.contains("(await AUAC())"), "{s}");
    assert!(
        s.contains("(await AUAE())") && s.contains("\"auth.asEnd\":[AUAE,[],[]]") && s.contains("\"auth.acting\":["),
        "{s}"
    );
    // It is no call a page can make: the back end answers no `auth.as`.
    assert!(!s.contains("\"auth.as\":") && !s.contains("\"auth.actor\":"), "{s}");
    assert!(s.contains("AUAP(\"Page\");"), "{s}");
    // The page ends one, reads `auth.acting`, and carries the banner (the runtime's own).
    assert!(page.contains("RPC(\"auth.asEnd\",[])") && page.contains("ACT()?.as?.email"), "{page}");
    assert!(page.contains("moteActing") && page.contains("Acting as "), "{page}");
    // A program that never acts as anyone has none of it in its pages.
    let (page, s) = ok("server fn a(): string requires signedIn\n  return \"\"\naction go\n  auth.signIn(\"a\", \"b\")?\n  a()?\nbutton \"go\" press=go\n");
    assert!(!page.contains("moteActing") && s.contains("\"auth.asEnd\""), "{page}");
    // The fn that begins it says who may: one that does not is refused.
    let bare = src.replace(" requires support\n", "\n");
    let no = said(&bare);
    assert!(
        no.contains("H137]: `actAs` calls `auth.as` and has no `requires`: anyone could then act as anyone"),
        "{no}"
    );
    assert!(no.contains("rule support = exists(Staff, {who: me, support: true})"), "{no}");
    let no = said(&src.replace("requires support\n", "requires anyone\n"));
    assert!(no.contains("H137]: `actAs` calls `auth.as` and says `requires anyone`"), "{no}");
    let no = said(&src.replace("server fn actAs(u: id): string requires support", "fn actAs(u: string): string"));
    assert!(no.contains("H137]: `auth.as` is called in a `server fn` that says who may, and this is not one"), "{no}");
    // The page cannot begin one, nor ask who is really there; the back end has no `auth.acting`.
    let no = said("action go\n  auth.as(\"x\")?\nbutton \"go\" press=go\n");
    assert!(no.contains("H092]: `auth.as` is the back end's"), "{no}");
    let no = said("state s = \"\"\naction go\n  s = (auth.actor()?)?.id ?? \"\"\nbutton \"go\" press=go\ntext s\n");
    assert!(no.contains("H092]: `auth.actor` is the back end's"), "{no}");
    let no = said("server fn a(): string requires signedIn\n  return auth.acting?.as?.id ?? \"\"\naction go\n  a()?\nbutton \"go\" press=go\n");
    assert!(
        no.contains("H092]: `auth.acting` is the page's") && no.contains("`auth.actor()` is who is really calling"),
        "{no}"
    );
    let no = said(&src.replace("auth.as(u, {look: false, minutes: 10})?", "auth.as(u, {write: true})?"));
    assert!(no.contains("error["), "{no}");
    let no = said(&src.replace("auth.as(u, {look: false, minutes: 10})?", "auth.as()?"));
    assert!(no.contains("H064]: `auth.as` takes someone's id, and perhaps options"), "{no}");
}

#[test]
fn the_back_end_described_has_its_rules_and_limits() {
    let fns = "server fn purge(channel: id): number requires admin && member(channel) limit 5 per minute by me\n  return 1\nserver fn status(): string requires anyone\n  return \"up\"\nserver route GET \"/export/:channel\"(req) requires member(channel) limit 2 per hour\n  return {text: \"\"}";
    let o = compile_str(&program(fns)).ok().unwrap();
    let api = crate::api::parse(o.api.as_ref().unwrap()).unwrap();
    let calls = api.get("calls").arr();
    assert_eq!(calls[0].get("requires").str(), "admin && member(channel)");
    assert_eq!(calls[0].get("limit").compact(), "{\"count\": 5, \"per\": \"minute\", \"by\": \"me\"}");
    assert_eq!(calls[0].get("params").compact(), "[{\"name\": \"channel\", \"type\": \"string\"}]");
    assert_eq!(calls[1].get("requires").str(), "anyone");
    assert!(matches!(calls[1].get("limit"), crate::api::Json::Null));
    let route = &api.get("routes").arr()[0];
    assert_eq!(route.get("requires").str(), "member(channel)");
    assert_eq!(route.get("limit").compact(), "{\"count\": 2, \"per\": \"hour\", \"by\": null}");
    assert_eq!(
        api.get("rules").compact(),
        "[{\"name\": \"member\", \"params\": [{\"name\": \"channel\", \"type\": \"id\"}], \"test\": \"exists(Member, {channel: channel, who: me})\"}, {\"name\": \"admin\", \"params\": [], \"test\": \"exists(Member, {who: me, role: \\\"admin\\\"})\"}]"
    );
    assert_eq!(api.get("models").arr()[1].get("page").get("read").str(), "if member(channel)");
    // What is made from it: a session is asked for, and the refusals are named.
    let open = crate::api::openapi(&api);
    assert!(
        open.contains("\"403\"") && open.contains("\"429\"") && open.contains("the rule it requires says no"),
        "{open}"
    );
    let client = crate::api::client_ts(&api);
    assert!(
        client.contains("Requires `admin && member(channel)`: 401 for nobody, 403 where the rule says no."),
        "{client}"
    );
}

#[test]
fn who_may_do_what_shows_a_rule_by_name_and_written_out() {
    let fns = "server fn purge(channel: id): number requires admin && member(channel) limit 5 per minute\n  return Message.del({channel})?\nserver fn status(): string requires anyone\n  return \"up\"\nserver fn open(): string\n  return \"\"";
    let o = compile_str(&program(fns)).ok().unwrap();
    let schema = o.models.as_ref().unwrap().schema.clone();
    let report = crate::access::survey(o.program.as_ref().unwrap(), &schema, &o.sources, "page.mote");
    let text = report.text(None);
    assert!(text.contains("  read    if member(channel)\n            written out: exists(Member, {channel: channel, who: me})\n            = whoever has a `Member` row (who: me) with channel: this row's"), "{text}");
    assert!(text.contains("\nRULES  (a named test: a model's line and a `requires` may both name it)\n  member(channel: id) = exists(Member, {channel: channel, who: me})"), "{text}");
    assert!(
        text.contains("named by Message (read), purge") && text.contains("named by Message (remove), purge"),
        "{text}"
    );
    assert!(text.contains("requires admin && member(channel) · limit 5 per minute"), "{text}");
    assert!(
        text.contains("requires, written out: exists(Member, {who: me, role: \"admin\"}) && exists(Member, {channel:"),
        "{text}"
    );
    assert!(text.contains("status(): string   requires anyone: open to anyone on the internet, and says so"), "{text}");
    assert!(text.contains("open(): string   no requires: OPEN TO ANYONE ON THE INTERNET"), "{text}");
    // A fn guarded by a rule is guarded. Two are open: the one that says nothing, and the one that says anyone may.
    assert!(text.contains("2 open to anyone on the internet (1 by `requires anyone`) · "), "{text}");
    let json = crate::api::parse(&report.json(None)).unwrap();
    assert_eq!(json.get("open_calls").compact(), "2");
    let open = |name: &str| {
        json.get("calls").arr().iter().find(|c| c.get("name").str() == name).unwrap().get("open").compact()
    };
    assert_eq!([open("status"), open("open"), open("purge")], ["true", "true", "false"]);
    assert_eq!(json.get("rules").arr().len(), 2);
    assert_eq!(
        json.get("calls").arr()[0].get("requires_written_out").str(),
        "exists(Member, {who: me, role: \"admin\"}) && exists(Member, {channel: channel, who: me})"
    );
    assert_eq!(json.get("calls").arr()[0].get("limit").str(), "5 per minute");
    let rules = json.get("models").arr()[1].get("rules").arr();
    assert_eq!(rules[0].get("written_out").str(), "exists(Member, {channel: channel, who: me})");
}

#[test]
fn signatures_with_a_key_pair_are_the_back_ends() {
    let src = "server fn a(key: string, data: string, sig: bytes): string\n  let made = crypto.sign(key, data, {alg: \"ES256\"})?\n  let good = crypto.verify(key, data, sig, {alg: \"RS256\"})?\n  let t = crypto.jwt.read(data)?\n  let claims = crypto.jwt.verify(data, key, {aud: \"me\", iss: \"them\", leeway: 5})?\n  return `${made.hex()} ${good} ${t.signed} ${t.signature.length} ${t.header.alg} ${claims.sub}`\naction go\n  a(\"k\", \"d\", bytes(\"s\"))?\nbutton \"go\" press=go\n";
    let (page, s) = ok(src);
    assert!(
        s.contains("(await SIGN($key,$data,{\"alg\":\"ES256\"}))")
            && s.contains("(await SIGV($key,$data,$sig,{\"alg\":\"RS256\"}))"),
        "{s}"
    );
    assert!(
        s.contains("(await JWTR($data))")
            && s.contains("(await JWTV($data,$key,{\"aud\":\"me\",\"iss\":\"them\",\"leeway\":5}))"),
        "{s}"
    );
    assert!(s.contains("SIGN=async") && !page.contains("RSASSA") && !page.contains("JWTV"), "{page}");
    // A program that signs nothing carries none of it.
    let (_, plain) = ok("server fn a(): string\n  return \"\"\naction go\n  a()?\nbutton \"go\" press=go\n");
    assert!(!plain.contains("JWTV") && !plain.contains("RSASSA"), "{plain}");
    // What is wrong is said: an alg there is not, the wrong number of things, the page.
    let f = |body: &str| {
        format!("server fn a(key: string, data: string): string\n{body}\n  return \"\"\naction go\n  a(\"k\", \"d\")?\nbutton \"go\" press=go\n")
    };
    let no = said(&f("  crypto.sign(key, data, {alg: \"HS256\"})?"));
    assert!(
        no.contains("H064]: `crypto.sign` has no alg \"HS256\"")
            && no.contains("alg: \"RS256\", \"RS384\", \"RS512\", \"PS256\", \"ES256\", \"ES384\", \"EdDSA\", or \"RS1\" to check only"),
        "{no}"
    );
    let no = said(&f("  crypto.sign(key, data)?"));
    assert!(no.contains("H064]: `crypto.sign` takes a private key, what to sign, and {alg}"), "{no}");
    let no = said(&f("  crypto.verify(key, data, {alg: \"ES256\"})?"));
    assert!(
        no.contains("H064]: `crypto.verify` takes a public key, what was signed, the signature, and {alg}"),
        "{no}"
    );
    let no = said(&f("  crypto.jwt.verify(data)?"));
    assert!(no.contains("H064]: `crypto.jwt.verify` takes a token, the keys it may be signed with"), "{no}");
    let no = said(&f("  crypto.jwt.check(data, key)?"));
    assert!(no.contains("H063]: crypto.jwt has no `check`"), "{no}");
    assert!(said(&f("  crypto.jwt.verify(data, key)")).contains("H081]"), "it can fail");
    let no = said(
        "state s = \"\"\naction go\n  s = `${crypto.jwt.verify(\"t\", \"k\")?}`\nbutton \"go\" press=go\ntext s\n",
    );
    assert!(no.contains("H092]: `crypto.jwt.verify` is the back end's"), "{no}");
    let no = said("state s = false\naction go\n  s = crypto.verify(\"k\", \"d\", \"s\", {alg: \"ES256\"})?\nbutton \"go\" press=go\ntext `${s}`\n");
    assert!(no.contains("H092]: `crypto.verify` is the back end's"), "{no}");
}

// ---- With the stages this one never saw: jobs and tests, writes that show at once, rows.

#[test]
fn warnings_of_every_kind_are_one_list() {
    let src = "model Note\n  text: string\n  by: id = me\n  read anyone\n  add if me != none\nserver fn slow(text: string): number\n  atomic\n    Note.add({text})?\n    proc.run([\"sleep\", \"0.1\"])?\n  return 1\naction go\n  auth.signIn(\"a@b.c\", \"a long password\")?\n  slow(\"a\")?\nbutton \"go\" press=go\n";
    let o =
        compile_str(src).unwrap_or_else(|e| panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")));
    // A fn with no `requires` where people sign in, and something that waits inside `atomic`: both are warnings.
    let ids: Vec<&str> = o.warnings.iter().map(|d| d.id).collect();
    assert!(ids.contains(&"H134") && ids.contains(&"H144") && ids.len() == 2, "{ids:?}");
    // `mote check` says each as a warning, and as data with its severity.
    assert!(o
        .warnings
        .iter()
        .all(|d| d.human_warning().contains(": warning[") && d.json_warning().contains("\"severity\":\"warning\"")));
    // A build says a line for each kind, the one for H134 as it always was.
    let said = crate::guard::warned(&o.warnings);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].starts_with(
            "mote: warning[H134]: 1 `server fn` with no `requires`, in a program where people sign in: slow."
        ),
        "{said:?}"
    );
    assert!(said[1].starts_with("mote: warning[H144]: 1 place inside `atomic`"), "{said:?}");
}

#[test]
fn what_guards_a_fn_and_what_a_models_door_is_are_two_fields() {
    // A program's fn has its `requires` test and its `limit` in the sixth field of its entry; a
    // model's operation says whether it is a read or a write in the seventh (it is answered once
    // under an id only if it writes). Neither is read for the other.
    let src = "rule staff = exists(Staff, {who: me})\nmodel Staff\n  who: id unique\n  read if who == me\n  add if me != none\nserver fn audit(): number requires staff limit 5 per minute\n  return Staff.count({})?\naction go\n  auth.signIn(\"a@b.c\", \"a long password\")?\n  audit()?\n  Staff.add({who: \"x\"})?\nbutton \"go\" press=go\n";
    let o =
        compile_str(src).unwrap_or_else(|e| panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")));
    let server = o.server.unwrap().0;
    assert!(
        server.contains("undefined,undefined,undefined,") || server.contains("void 0,void 0,void 0,"),
        "a model's door keeps its kind in the seventh field"
    );
    assert!(
        server.contains("entry[6]") || server.contains("[6]!==1") || server.contains("[6]===2"),
        "the server reads the seventh"
    );
    // The rule is asked, then the id's answer looked for, then the limit taken from: in that order.
    let (rule, once, limit) = (server.find("GRD({t:"), server.find("ANSB("), server.find("GRD({l:"));
    assert!(rule.is_some() && rule < once && once < limit, "{rule:?} {once:?} {limit:?}");
    // And a page's own write of the model shows at once, unless who is looking may change nothing.
    assert!(
        o.html.contains("MW(\"Staff\",\"add\"") && o.html.contains("?.look"),
        "the page's write does not wait for someone only looking"
    );
}

#[test]
fn a_secret_that_may_be_unset_is_hidden_and_not_needed_to_start() {
    let src = "server fn pay(n: number): string\n  let key = secret(\"PAY_KEY\", \"\")\n  return key == \"\" ? \"none\" : crypto.hmac(key, `${n}`)?.hex()\naction go\n  pay(1)?\nbutton \"go\" press=go\n";
    let o = compile_str(src).ok().unwrap();
    let s = o.server.as_ref().unwrap().0.clone();
    assert!(s.contains("SECS([],[\"PAY_KEY\"]);") && s.contains("SEC(\"PAY_KEY\",\"\")"), "{s}");
    assert!(o.secrets.is_empty(), "{:?}", o.secrets);
    assert_eq!(o.env.iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["PAY_KEY"]);
    // Anything but "" after the key is refused.
    let no = said(&src.replace("\"PAY_KEY\", \"\"", "\"PAY_KEY\", \"x\""));
    assert!(no.contains("H135]"), "{no}");
}

#[test]
fn a_certificate_read_whole_and_its_chain_are_the_back_ends() {
    let src = "server fn a(pem: string, der: bytes): string\n  let c = crypto.cert(pem)?\n  let d = crypto.cert(der)?\n  let got = crypto.cert.chain(pem, [der], [pem], {at: 0})?\n  return `${c.tbs.length} ${c.ca} ${c.pathLen} ${d.aaguid} ${c.keyUsage.join(\",\")} ${got.root} ${got.path.length}`\naction go\n  a(\"k\", bytes(\"d\"))?\nbutton \"go\" press=go\n";
    let (page, s) = ok(src);
    assert!(s.contains("(await CRTX($pem))") && s.contains("(await CRTC($pem,[$der],[$pem],{\"at\":0}))"), "{s}");
    assert!(s.contains("CRTC=async") && !page.contains("CRTC"), "{page}");
    // (A program that reads no certificate whole carries none of it; one that signs, only SIG.)
    let (_, signs) = ok("server fn a(key: string): bytes\n  return crypto.sign(key, \"x\", {alg: \"ES256\"})?\naction go\n  a(\"k\")?\nbutton \"go\" press=go\n");
    assert!(signs.contains("SIGN=async") && !signs.contains("CRTX") && !signs.contains("CRTC"), "{signs}");
    // In a page: refused, as every key and certificate of the back end's is.
    let no = said("action go\n  let got = crypto.cert.chain(\"a\", [], [\"b\"])?\nbutton \"go\" press=go\n");
    assert!(no.contains("H092") && no.contains("crypto.cert.chain"), "{no}");
    let no = said("server fn a(pem: string): string\n  return (crypto.cert.check(pem)?).root\naction go\n  a(\"k\")?\nbutton \"go\" press=go\n");
    assert!(no.contains("H063") && no.contains("crypto.cert has no `check`"), "{no}");
}
