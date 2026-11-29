//! The way out: a back end described (`api.json`, and `openapi.json` and
//! `client.ts` made from it), a call from one back end to another (`extern server fn`,
//! `requires peer`), and one program's declarations held against another's
//! (`mote check --against`). What happens when two back ends really talk, and what someone
//! with no secret is told, is tests/peer_calls.real.mjs; the client really called is
//! tests/api_described.real.mjs.

use crate::api::{against, client_ts, openapi, parse, Json};
use crate::build::compile_str;

fn out(src: &str) -> crate::build::Output {
    match compile_str(src) {
        Ok(o) => o,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

fn server(src: &str) -> String {
    out(src).server.map(|s| s.0).unwrap_or_default()
}

fn api(src: &str) -> Json {
    parse(&out(src).api.expect("a back end, so an api.json")).expect("api.json reads")
}

const SHAPES: &str = "shape Cabinet\n  name: string\n  width: number\nshape Kitchen\n  id: string\n  cabinets: Cabinet[]\n  note: string?\n";
const PAGE: &str = "action go\n  log(send(\"a\") else \"\")\nbutton \"go\" press=go\n";

/// The planner: it calls the shop's `receiveKitchen`.
fn planner(decl: &str) -> String {
    format!("{SHAPES}{decl}\nserver fn send(id: string): string\n  return receiveKitchen({{id, cabinets: [], note: none}})?\n{PAGE}")
}

/// The shop: it answers it.
fn shop(decl: &str) -> String {
    format!("{SHAPES}{decl}\n  return pack.id\nserver fn hello(name: string): string\n  return name\naction go\n  log(hello(\"a\") else \"\")\nbutton \"go\" press=go\n")
}

const EXTERN: &str = "extern server fn receiveKitchen(pack: Kitchen): string at env(\"DESIGN_URL\")";
const PEER: &str = "server fn receiveKitchen(pack: Kitchen): string requires peer";

#[test]
fn an_extern_server_fn_is_a_signed_call_the_runtime_makes() {
    let o = out(&planner(EXTERN));
    let s = o.server.as_ref().unwrap().0.clone();
    // The address, the arguments, what it is to give (checked when it comes back), the time allowed, and as whom.
    assert!(
        s.contains("async function $receiveKitchen($pack){return PEER(\"receiveKitchen\",ENV(\"DESIGN_URL\"),[$pack],\"s\",0,0)}"),
        "{s}"
    );
    // Whoever calls it waits for it.
    assert!(s.contains("async function $send($id){return (await $receiveKitchen.call(this,"), "{s}");
    // The runtime's part: the header, the secret's setting, the five minutes, and no secret is no start.
    for part in ["x-mote-peer", "MOTE_PEER_SECRET", "300000", "process.exit(1)"] {
        assert!(s.contains(part), "{part} is not in the back end");
    }
    // The page has its own call, and nothing of the other back end's.
    assert!(o.html.contains("RPC(\"send\"") && !o.html.contains("receiveKitchen") && !o.html.contains("DESIGN_URL"));
    // It is no call of this back end's: nothing answers /rpc/receiveKitchen here.
    assert!(!s.contains("\"receiveKitchen\":["), "{s}");

    // `timeout=`, `as me`, in either order; a shape or bytes for what it gives.
    let s = server(
        &planner("extern server fn receiveKitchen(pack: Kitchen): Kitchen? at env(\"DESIGN_URL\") as me timeout=60000")
            .replace("): string\n  return receiveKitchen", "): string\n  let k = receiveKitchen")
            .replace("note: none})?\n", "note: none})?\n  return k?.id ?? \"\"\n"),
    );
    assert!(s.contains("[$pack],[\"o\",[\"$\",\"Kitchen\"]],60000,1)"), "{s}");
    // Bytes either way are packed on the back end; the page, which sends none, carries nothing for them.
    let o = out(&format!(
        "extern server fn thumb(data: bytes): bytes at env(\"IMG_URL\")\nserver fn send(id: string): string\n  let b = thumb(bytes(id))?\n  return b.hex()\n{PAGE}"
    ));
    let s = o.server.unwrap().0;
    assert!(
        s.contains("PEER(\"thumb\",ENV(\"IMG_URL\"),[$data],\"y\",0,0)") && s.contains("application/x-mote-bytes"),
        "{s}"
    );
    assert!(!o.html.contains("WBP="), "the page packs bytes it never sends");
    // An address that is one of its parameters is the caller's to give, and is not among what is sent.
    let s = server(&format!(
        "fn where(app: string): string = `http://${{app}}.internal`\nextern server fn hook(to: string, event: json): number at to timeout=3000\nserver fn send(id: string): string\n  return `${{hook(where(id), {{kind: \"x\"}})?}}`\n{PAGE}"
    ));
    assert!(s.contains("async function $hook($to,$event){return PEER(\"hook\",$to,[$event],\"n\",3000,0)}"), "{s}");
    // The address may be worked out by a fn of the program's: it comes to the back end with it.
    let s = server(&format!(
        "fn base(): string = env(\"A\") == \"\" ? \"http://localhost:1\" : env(\"A\")\nextern server fn ping(): number at base()\nserver fn send(id: string): string\n  return `${{ping()?}}`\n{PAGE}"
    ));
    assert!(s.contains("function $base()") && s.contains("PEER(\"ping\",$base(),[],\"n\",0,0)"), "{s}");
    // Called from a `server start`, an `every`, a route, a hook: all the back end's.
    assert_eq!(
        said(&format!(
            "extern server fn ping(): number at env(\"A\")\nserver start\n  ping()?\nserver every 60000\n  ping()?\nserver route GET \"/p\"(req)\n  return {{json: ping()?}}\nserver fn send(id: string): string\n  return id\n{PAGE}"
        )),
        ""
    );
}

#[test]
fn an_extern_server_fn_that_is_not_well_formed_is_said() {
    let bad = said(&planner("extern server fn receiveKitchen(pack: Kitchen): string"));
    assert!(
        bad.contains("H121]: `extern server fn receiveKitchen` does not say where it is") && bad.contains("at env("),
        "{bad}"
    );
    let bad = said(&planner("extern server fn receiveKitchen(pack: Kitchen) at env(\"U\")"));
    assert!(bad.contains("H121]: `extern server fn receiveKitchen` does not say what it returns"), "{bad}");
    let bad = said(&planner("extern server fn receiveKitchen(pack): string at env(\"U\")"));
    assert!(bad.contains("H121]: `extern server fn receiveKitchen`: `pack` has no type"), "{bad}");
    // It has no body, in either form.
    let bad = said(&planner("extern server fn receiveKitchen(pack: Kitchen): string at env(\"U\")\n  return pack.id"));
    assert!(bad.contains("H121]: an `extern server fn` has no body") && bad.matches("error[").count() == 1, "{bad}");
    let bad = said(&planner("extern server fn receiveKitchen(pack: Kitchen): string at env(\"U\") = pack.id"));
    assert!(bad.contains("H121]: an `extern server fn` has no body"), "{bad}");
    // The address is a text, the time a number.
    let bad = said(&planner("extern server fn receiveKitchen(pack: Kitchen): string at 4870"));
    assert!(bad.contains("H0"), "{bad}");
    let bad = said(&planner("extern server fn receiveKitchen(pack: Kitchen): string at env(\"U\") timeout=\"soon\""));
    assert!(bad.contains("H0"), "{bad}");
    // A handle stays where it is, as for any `server fn`.
    let bad = said(&planner("extern server fn receiveKitchen(pack: Kitchen): folder at env(\"U\")"));
    assert!(bad.contains("H093]"), "{bad}");
    // The arguments are checked against the declaration here, before anything is sent.
    let bad =
        said(&format!("{SHAPES}{EXTERN}\nserver fn send(id: string): string\n  return receiveKitchen(id)?\n{PAGE}"));
    assert!(bad.contains("error[H"), "{bad}");
    // It can fail: a call without `?` or `else` is said, as for any call that leaves the process.
    let bad = said(&format!("{SHAPES}{EXTERN}\nserver fn send(id: string): string\n  return receiveKitchen({{id, cabinets: [], note: none}})\n{PAGE}"));
    assert!(bad.contains("H081]"), "{bad}");
}

#[test]
fn a_page_cannot_make_a_call_between_back_ends() {
    // An action that calls the extern itself.
    let bad = said(&format!(
        "{SHAPES}{EXTERN}\nserver fn other(): number\n  return 1\naction go\n  log(receiveKitchen({{id: \"a\", cabinets: [], note: none}}) else \"\")\nbutton \"go\" press=go\n"
    ));
    assert!(bad.contains("H122]: `receiveKitchen` is a call between back ends: a page cannot make it"), "{bad}");
    assert!(bad.contains("call it in a `server fn` the page may call"), "{bad}");
    // The same of this program's own `requires peer` fn.
    let bad = said(&format!(
        "{SHAPES}{PEER}\n  return pack.id\naction go\n  log(receiveKitchen({{id: \"a\", cabinets: [], note: none}}) else \"\")\nbutton \"go\" press=go\n"
    ));
    assert!(bad.contains("H122]: `receiveKitchen` is a call between back ends"), "{bad}");
    // A plain fn that calls one, called by the page: the message says who calls it.
    let bad = said(&format!(
        "{SHAPES}{EXTERN}\nfn relay(id: string): string\n  return receiveKitchen({{id, cabinets: [], note: none}})?\nserver fn send(id: string): string\n  return relay(id)?\naction go\n  log(relay(\"a\") else \"\")\nbutton \"go\" press=go\n"
    ));
    assert!(bad.contains("H122]") && bad.contains("`relay` is a plain fn that the action `go` calls"), "{bad}");
    // The same plain fn, called only by the back end, is the back end's; and one nothing calls yet is nobody's.
    assert_eq!(
        said(&format!(
            "{SHAPES}{EXTERN}\nfn relay(id: string): string\n  return receiveKitchen({{id, cabinets: [], note: none}})?\nfn later(id: string): string\n  return receiveKitchen({{id, cabinets: [], note: none}})?\nserver fn send(id: string): string\n  return relay(id)?\n{PAGE}"
        )),
        ""
    );
    // A `live` value is not kept on one.
    let bad = said(&format!("{SHAPES}server fn n(): number requires peer\n  return 1\nserver fn send(id: string): string\n  return id\nlive x: number = n() else 0\ntext `${{x}}`\n{PAGE}"));
    assert!(bad.contains("error["), "{bad}");
}

#[test]
fn requires_peer_marks_a_fn_for_other_back_ends_only() {
    let o = out(&shop(PEER));
    let s = o.server.as_ref().unwrap().0.clone();
    // The door knows the rule, and the runtime's part that checks a signature is there.
    assert!(s.contains("\"receiveKitchen\":[$receiveKitchen,[[\"$\",\"Kitchen\"]],[\"pack\"],\"peer\"]"), "{s}");
    assert!(s.contains("x-mote-peer") && s.contains("\"hello\":[$hello,[\"s\"],[\"name\"]]"), "{s}");
    // Nothing a browser is sent names it: not the page, not what describes the app to agents.
    assert!(o.html.contains("RPC(\"hello\"") && !o.html.contains("receiveKitchen"), "{}", o.html);
    for (name, bytes) in &o.files {
        assert!(!String::from_utf8_lossy(bytes).contains("receiveKitchen"), "{name} names it");
    }
    // This back end's own code calls it as any fn.
    let s = server(&format!(
        "{SHAPES}{PEER}\n  return pack.id\nserver fn send(id: string): string\n  return receiveKitchen({{id, cabinets: [], note: none}})?\n{PAGE}"
    ));
    assert!(s.contains("$receiveKitchen({\"id\":$id"), "{s}");
    // It is a plain `server fn`'s word; and a word that is no rule of the program's is said.
    let bad = said(&shop("server live fn receiveKitchen(pack: Kitchen): string requires peer"));
    assert!(bad.contains("H094]: `requires peer` is for a plain `server fn`: a `server live fn`"), "{bad}");
    let bad = said(&format!("server route POST \"/k\"(req) requires peer\n  return {{text: \"\"}}\n{}", shop(PEER)));
    assert!(bad.contains("H094]: `requires peer` is for a plain `server fn`: a `server route`"), "{bad}");
    let bad = said(&shop("server fn receiveKitchen(pack: Kitchen): string requires admin"));
    assert!(bad.contains("H131]: `requires` of `receiveKitchen`: there is no rule `admin`"), "{bad}");
    // A program with neither has no such part.
    let s = server(&shop("server fn receiveKitchen(pack: Kitchen): string"));
    assert!(!s.contains("x-mote-peer") && !s.contains("process.env.MOTE_PEER_SECRET"), "{s}");
}

#[test]
fn api_json_describes_the_back_end() {
    let src = format!(
        "{SHAPES}model Job\n  name: string\n  owner: id = me\n  cost: number = 0 hidden\n  read anyone\n  add if me != none\n\
         // Takes a kitchen.\n// And says its id.\n{PEER}\n  return pack.id\n\
         // (An aside.)\nserver fn hello(name: string, loud: bool?)\n  emit(\"greeted\", name)\n  return {{said: name, n: 1, key: env(\"KEY\")}}\n\
         server live fn jobs(): Job[] requires signedIn\n  return Job.find({{}})?\n\
         extern server fn price(k: Kitchen): number at env(\"PRICING_URL\") as me timeout=5000\n\
         server route POST \"/hooks/:token\"(req)\n  return {{text: `${{price({{id: \"\", cabinets: [], note: none}})?}}`}}\n\
         on greeted(who: string)\n  log(who)\naction go\n  log(hello(\"a\", none) else none)\nbutton \"go\" press=go\n"
    );
    let a = api(&src);
    assert_eq!(a.get("mote").str(), env!("CARGO_PKG_VERSION"));
    assert_eq!(a.get("build").str().len(), 16);
    let calls = a.get("calls").arr();
    let names: Vec<&str> = calls.iter().map(|c| c.get("name").str()).collect();
    assert_eq!(names, ["receiveKitchen", "hello", "jobs"]);
    assert_eq!(
        calls[0].compact(),
        "{\"name\": \"receiveKitchen\", \"live\": false, \"requires\": \"peer\", \"params\": [{\"name\": \"pack\", \"type\": {\"shape\": \"Kitchen\"}}], \"returns\": \"string\"}"
    );
    // (The words above a fn are its `doc`, read from its file: tests/api_described.real.mjs shows them.)
    // A return type nobody wrote is the one the checker found.
    assert_eq!(
        calls[1].compact(),
        "{\"name\": \"hello\", \"live\": false, \"requires\": null, \"params\": [{\"name\": \"name\", \"type\": \"string\"}, {\"name\": \"loud\", \"type\": {\"optional\": \"bool\"}}], \"returns\": {\"record\": {\"said\": \"string\", \"n\": \"number\", \"key\": \"string\"}}}"
    );
    assert_eq!(calls[2].get("live"), &Json::Bool(true));
    assert_eq!(calls[2].get("requires").str(), "signedIn");
    assert_eq!(calls[2].get("returns").compact(), "{\"list\": {\"shape\": \"Job\"}}");
    assert_eq!(
        a.get("externs").compact(),
        "[{\"name\": \"price\", \"at\": \"env(\\\"PRICING_URL\\\")\", \"as\": \"me\", \"timeout\": 5000, \"params\": [{\"name\": \"k\", \"type\": {\"shape\": \"Kitchen\"}}], \"returns\": \"number\"}]"
    );
    // A model: its row, what is hidden, and what a page may do in the words the program used.
    let job = &a.get("models").arr()[0];
    assert_eq!(job.get("name").str(), "Job");
    assert_eq!(job.get("page").compact(), "{\"read\": \"anyone\", \"add\": \"if me != none\"}");
    assert!(job
        .get("fields")
        .compact()
        .contains("{\"name\": \"cost\", \"type\": {\"optional\": \"number\"}, \"hidden\": true}"));
    let shapes: Vec<&str> = a.get("shapes").arr().iter().map(|s| s.get("name").str()).collect();
    assert_eq!(shapes, ["Cabinet", "Kitchen"]);
    assert_eq!(a.get("events").compact(), "[{\"name\": \"greeted\", \"payload\": \"string\"}]");
    assert_eq!(a.get("routes").compact(), "[{\"method\": \"POST\", \"path\": \"/hooks/:token\", \"requires\": null}]");
    assert_eq!(a.get("env").compact(), "[\"KEY\", \"PRICING_URL\"]");
    // The same source gives the same text; and a page with no back end has none.
    assert_eq!(out(&src).api, out(&src).api);
    assert!(out("text \"hi\"\n").api.is_none());
    // What is written reads back as it was.
    let text = out(&src).api.unwrap();
    assert_eq!(parse(&text).unwrap().pretty(), text);
    assert!(parse("{\"a\": [1, 2,]}").is_err() && parse("{\"a\" 1}").is_err() && parse("[1] 2").is_err());
    assert_eq!(parse("\"a\\u00e9\\n<\"").unwrap().compact(), "\"a\u{e9}\\n<\"");
}

#[test]
fn openapi_and_the_client_are_made_from_api_json() {
    let a = api(&format!(
        "{SHAPES}{PEER}\n  return pack.id\n// Says hello.\nserver fn hello(name: string, loud: bool?): Kitchen[] requires signedIn\n  return []\n\
         server fn thumb(data: bytes): bytes\n  return data\nserver route GET \"/k/:id/:part\"(req)\n  return {{text: \"\"}}\n\
         action go\n  log(hello(\"a\", none) else none)\nbutton \"go\" press=go\n"
    ));
    let o = parse(&openapi(&a)).expect("openapi.json reads");
    assert_eq!(o.get("openapi").str(), "3.1.0");
    let hello = o.get("paths").get("/rpc/hello").get("post");
    assert_eq!(hello.get("operationId").str(), "hello");
    assert_eq!(hello.get("security").compact(), "[{\"session\": []}]");
    assert_eq!(
        hello.get("requestBody").get("content").get("application/json").get("schema").compact(),
        "{\"type\": \"array\", \"prefixItems\": [{\"title\": \"name\", \"type\": \"string\"}, {\"title\": \"loud\", \"anyOf\": [{\"type\": \"boolean\"}, {\"type\": \"null\"}]}], \"items\": false, \"minItems\": 1, \"maxItems\": 2}"
    );
    assert_eq!(
        hello.get("responses").get("200").get("content").get("application/json").get("schema").compact(),
        "{\"type\": \"object\", \"properties\": {\"v\": {\"type\": \"array\", \"items\": {\"$ref\": \"#/components/schemas/Kitchen\"}}}}"
    );
    assert!(hello.get("responses").get("401") != &Json::Null && hello.get("responses").get("422") != &Json::Null);
    assert_eq!(o.get("paths").get("/rpc/receiveKitchen").get("post").get("security").compact(), "[{\"peer\": []}]");
    assert_eq!(o.get("paths").get("/k/{id}/{part}").get("get").get("parameters").arr().len(), 2);
    let kitchen = o.get("components").get("schemas").get("Kitchen");
    assert_eq!(kitchen.get("required").compact(), "[\"id\", \"cabinets\"]");
    assert_eq!(o.get("components").get("securitySchemes").get("session").get("name").str(), "mote_sid");

    let ts = client_ts(&a);
    assert!(ts.contains("export type Kitchen = { id: string; cabinets: Cabinet[]; note?: string | null };"), "{ts}");
    assert!(ts.contains("    /** For someone signed in: 401 otherwise. */\n    hello: (name: string, loud?: boolean | null): Promise<Kitchen[]> => call<Kitchen[]>(\"hello\", [name, loud]),"), "{ts}");
    assert!(
        ts.contains("thumb: (data: Uint8Array): Promise<Uint8Array> => call<Uint8Array>(\"thumb\", [data]),"),
        "{ts}"
    );
    assert!(
        ts.contains("export class MoteError extends Error")
            && ts.contains("export function client(base: string, options: Options = {})")
    );
    // A fn for back ends only is no client's to call.
    assert!(!ts.contains("receiveKitchen"), "{ts}");
    // It asks for nothing but fetch.
    assert!(!ts.contains("import ") && !ts.contains("require("), "{ts}");
    // Every call goes under an id the client makes, and a failure says its kind and that id.
    assert!(ts.contains("\"x-mote-call\": id,") && ts.contains("kind: string;") && ts.contains("id: string;"), "{ts}");
    assert!(ts.contains("answer.headers.get(\"x-mote-call\") ?? id"), "{ts}");
}

#[test]
fn check_against_says_where_a_declaration_and_the_other_back_end_differ() {
    let theirs = api(&shop(PEER));
    // They agree: nothing is said, whatever each calls its parameters.
    assert_eq!(against(&api(&planner(EXTERN)), &[theirs.clone()]), Vec::<String>::new());
    assert_eq!(
        against(
            &api(&planner("extern server fn receiveKitchen(k: Kitchen): string at env(\"U\") as me timeout=9")),
            &[theirs.clone()]
        ),
        Vec::<String>::new()
    );
    // A shape of another name with the same fields is the same on the wire; so is a record written out.
    let same = "shape Sent\n  note: string?\n  cabinets: {width: number, name: string}[]\n  id: string\nextern server fn receiveKitchen(pack: Sent): string at env(\"U\")\nserver fn send(id: string): string\n  return receiveKitchen({id, cabinets: [], note: none})?\naction go\n  log(send(\"a\") else \"\")\nbutton \"go\" press=go\n";
    assert_eq!(against(&api(same), &[theirs.clone()]), Vec::<String>::new());
    // Another return type.
    let got = against(
        &api(&planner("extern server fn receiveKitchen(pack: Kitchen): number at env(\"U\")")
            .replace("return receiveKitchen", "return `${receiveKitchen")
            .replace("note: none})?", "note: none})?}`")),
        &[theirs.clone()],
    );
    assert_eq!(got.len(), 1);
    assert!(got[0].contains("`receiveKitchen`: it returns `string` there, and `number` here"), "{got:?}");
    assert!(got[0].contains("There: `server fn receiveKitchen(pack: Kitchen): string`; here: `extern server fn receiveKitchen(pack: Kitchen): number`"), "{got:?}");
    // A shape of the same name that is not the same shape: both are written out.
    let drifted = planner(EXTERN)
        .replace("  note: string?\n", "  note: string?\n  rush: bool\n")
        .replace("note: none}", "note: none, rush: true}");
    let got = against(&api(&drifted), &[theirs.clone()]);
    assert!(
        got[0].contains("parameter 1 (`pack`) is `Kitchen` there, and `Kitchen` here (written out: ")
            && got[0].contains("rush: bool"),
        "{got:?}"
    );
    // Another number of parameters; a fn that is not there; a fn pages may call.
    let got = against(
        &api(&planner("extern server fn receiveKitchen(pack: Kitchen, rush: bool): string at env(\"U\")")
            .replace("note: none})", "note: none}, true)")),
        &[theirs.clone()],
    );
    assert!(got[0].contains("it takes 1 parameter there, and 2 parameters here"), "{got:?}");
    let other = "extern server fn hello(name: string): string at env(\"U\")\nextern server fn gone(): number at env(\"U\")\nserver fn send(id: string): string\n  return `${hello(id)?} ${gone()?}`\naction go\n  log(send(\"a\") else \"\")\nbutton \"go\" press=go\n";
    let got = against(&api(other), &[theirs.clone()]);
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(
        got[0].contains(
            "`hello`: the other back end does not mark it `requires peer`: anyone, any page included, may call it"
        ),
        "{got:?}"
    );
    assert!(
        got[1].contains(
            "`gone`: the other back end has no `server fn gone` (its `requires peer` fns are: receiveKitchen)"
        ),
        "{got:?}"
    );
    // With several back ends given, each call is looked for in all of them.
    let second = api("server fn gone(): number requires peer\n  return 1\nserver fn x(): number\n  return 1\naction go\n  log(x() else 0)\nbutton \"go\" press=go\n");
    let got = against(&api(other), &[theirs, second]);
    assert_eq!(got.len(), 1, "{got:?}");
    // An address given by the caller is not a parameter the other side has.
    let to = "extern server fn gone(to: string): number at to\nserver fn send(id: string): string\n  return `${gone(id)?}`\naction go\n  log(send(\"a\") else \"\")\nbutton \"go\" press=go\n";
    let second = api("server fn gone(): number requires peer\n  return 1\nserver fn x(): number\n  return 1\naction go\n  log(x() else 0)\nbutton \"go\" press=go\n");
    assert_eq!(against(&api(to), &[second]), Vec::<String>::new());
}

#[test]
fn one_check_against_holds_both_the_models_and_the_externs() {
    use crate::{hold, Other};
    let page = "state n = 0\naction go\n  n = sum(\"a\") else 0\nbutton \"go\" press=go\n";
    let job = |width: &str| format!("model Job\n  width: {width}\n  read anyone\n");
    let caller = |width: &str, gives: &str| {
        format!(
            "{}extern server fn total(job: string): {gives} at env(\"LEDGER_URL\")\nserver fn sum(job: string): {gives}\n  return total(job)?\n{page}",
            job(width)
        )
    };
    let ledger = |width: &str, peer: &str| {
        format!("{}server fn total(job: string): number{peer}\n  return 1\nserver fn sum(job: string): number\n  return 2\n{page}", job(width))
    };
    let program = |src: &str| vec![("ledger".to_string(), Other::Program(Box::new(out(src))))];
    // Both have parted: a line of each kind, from the one check.
    let held = hold("mine", &out(&caller("string", "string")), &program(&ledger("int", " requires peer")));
    assert_eq!(held.models.len(), 1, "{:?}", held.models);
    assert_eq!(held.models[0].0, "ledger");
    assert!(held.models[0].1.contains("`Job.width`: `string` in mine, `int` in ledger"), "{:?}", held.models);
    assert_eq!((held.declared, held.externs.len()), (1, 1), "{:?}", held.externs);
    assert!(held.externs[0].contains("`total`: it returns `number` there, and `string` here"), "{:?}", held.externs);
    // Both fit: nothing is said, and what was compared is known.
    let held = hold("mine", &out(&caller("int", "number")), &program(&ledger("int", " requires peer")));
    assert!(held.models.is_empty() && held.externs.is_empty());
    assert_eq!((held.shared.clone(), held.declared), (vec![("ledger".to_string(), vec!["Job".to_string()])], 1));
    // A program with no extern is held against the other's models alone; one with no model in common, against its fns alone.
    let held = hold("mine", &out(&ledger("string", "")), &program(&ledger("int", "")));
    assert_eq!((held.models.len(), held.declared, held.externs.len()), (1, 0, 0));
    let alone = caller("int", "number").replace("model Job", "model Mine");
    let held = hold("mine", &out(&alone), &program(&ledger("int", " requires peer")));
    assert!(held.shared.is_empty() && held.models.is_empty() && held.externs.is_empty() && held.declared == 1);
    // An api.json: the externs are held against it; its models are named, and not compared.
    let described = vec![("api.json".to_string(), Other::Described(api(&ledger("int", ""))))];
    let held = hold("mine", &out(&caller("string", "number")), &described);
    assert!(held.models.is_empty() && held.shared.is_empty());
    assert_eq!(held.unread, vec![("api.json".to_string(), vec!["Job".to_string()])]);
    assert_eq!(held.externs.len(), 1, "{:?}", held.externs);
    assert!(held.externs[0].contains("does not mark it `requires peer`"), "{:?}", held.externs);
}

#[test]
fn a_model_this_program_only_reads_has_no_write_listed_as_open() {
    let src = "model Price\n  item: string unique\n  cents: int\n  read anyone\n  add anyone\n  change anyone\n  remove anyone\nREADONLYserver fn f(): number = 1\naction go\n  log(f() else 0)\nbutton \"go\" press=go\n";
    let page = |src: &str| {
        let a = api(src);
        let m = a.get("models").arr()[0].clone();
        let ops: Vec<String> = m.get("page").fields().iter().map(|f| f.0.clone()).collect();
        (ops.join(" "), m.get("readonly") == &Json::Bool(true))
    };
    assert_eq!(page(&src.replace("READONLY", "")), ("read add change remove".to_string(), false));
    assert_eq!(page(&src.replace("READONLY", "readonly Price\n")), ("read".to_string(), true));
}
