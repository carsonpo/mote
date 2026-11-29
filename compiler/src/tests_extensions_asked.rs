//! What building three extensions asked of the language. A rule that reads a
//! setting and `me.email`; an upsert and an increment on a model; one aggregate read
//! (`count` / `sum` by fields); a fn a package wants of the program that takes it
//! (`wants fn`), and a package's `use "pkg:…"` looked up through the taker; `given env`
//! in a test; and the small ones (a lone word as a component's bool prop, …).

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

/// What follows the first `at` in `text`, for a failing test to say.
fn near<'a>(text: &'a str, at: &str) -> &'a str {
    let i = text.find(at).unwrap_or(0);
    &text[i..(i + 300).min(text.len())]
}

fn access(src: &str) -> String {
    let o = match compile_str(src) {
        Ok(o) => o,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    };
    let schema = o.models.as_ref().map(|m| m.schema.clone()).unwrap_or_default();
    let r = crate::access::survey(o.program.as_ref().expect("a back end"), &schema, &o.sources, "page.mote");
    r.text(None).split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---- 1. A rule that reads a setting

const SETTINGS: &str = "rule admin = me.email in setting.list(\"SHOP_ADMINS\")\nrule open = setting(\"SHOP_MODE\") == \"open\"\nmodel Note\n  text: string\n  owner: id = me\n  read if owner == me || admin\n  add if me != none\n  change if admin\nserver fn wipe(): number requires admin\n  return Note.del({})?\nserver fn hours(): string requires open || admin\n  return \"9\"\naction go\n  auth.signIn(\"a\", \"b\")?\nbutton \"go\" press=go\n";

#[test]
fn a_rule_reads_the_address_and_a_setting() {
    let (_, server) = ok(SETTINGS);
    // A model's line: `me.email` is a value of the call, and the list is the setting's, in lower case.
    assert!(
        server.contains(
            "read:[\"or\",[\"==\",[\"f\",\"owner\"],[\"me\"]],[\"in\",[\"email\"],[\"setl\",\"SHOP_ADMINS\",1]]]"
        ),
        "{server}"
    );
    // `requires`: the same values, in the guard's trees.
    assert!(server.contains("\"admin\":[0,[\"in\",[\"email\"],[\"setl\",\"SHOP_ADMINS\",1]]]"), "{server}");
    assert!(server.contains("\"open\":[0,[\"==\",[\"set\",\"SHOP_MODE\"],[\"v\",\"open\"]]]"), "{server}");
    // Who it admits, in words.
    let a = access(SETTINGS);
    assert!(a.contains("= whoever's address is in the setting SHOP_ADMINS"), "{a}");
    // The settings are listed for whoever runs the back end, and in api.json.
    let o = compile_str(SETTINGS).ok().unwrap();
    let keys: Vec<&str> = o.env.iter().map(|(k, _)| k.as_str()).collect();
    assert!(keys.contains(&"SHOP_ADMINS") && keys.contains(&"SHOP_MODE"), "{keys:?}");
    let example = crate::ops::env_example_with(&o.env, &o.secrets, &o.server.as_ref().unwrap().0);
    assert!(example.contains("SHOP_ADMINS="), "{example}");
    let api = o.api.unwrap();
    assert!(api.contains("\"env\":[\"SHOP_ADMINS\",\"SHOP_MODE\"]") || api.contains("\"SHOP_ADMINS\""), "{api}");
    // `me.email == setting(…)`: that setting is compared in lower case too; any other is as written.
    let (_, eq) = ok(&SETTINGS.replace("me.email in setting.list(\"SHOP_ADMINS\")", "me.email == setting(\"OWNER\")"));
    assert!(eq.contains("[\"==\",[\"email\"],[\"set\",\"OWNER\",1]]"), "{eq}");
}

#[test]
fn what_a_rule_may_not_read_is_said() {
    let no = said(&SETTINGS.replace("setting.list(\"SHOP_ADMINS\")", "[secret(\"PAY_KEY\")]"));
    assert!(no.contains("H163") && no.contains("a rule cannot read `secret(\"PAY_KEY\")`"), "{no}");
    let no = said(&SETTINGS.replace("setting(\"SHOP_MODE\")", "secret(\"SHOP_MODE\")"));
    assert!(no.contains("H163") && no.contains("is printed by `mote check --access`"), "{no}");
    let no = said(&SETTINGS.replace("setting(\"SHOP_MODE\")", "env(\"SHOP_MODE\")"));
    assert!(no.contains("H163") && no.contains("as `setting(\"KEY\")`"), "{no}");
    let no = said(&SETTINGS.replace("me.email in", "me.name in"));
    assert!(no.contains("H163") && no.contains("`me.name`"), "{no}");
    let no = said(&SETTINGS.replace("setting(\"SHOP_MODE\") ==", "setting.list(\"SHOP_MODE\") =="));
    assert!(no.contains("H163") && no.contains("it stands after `in`"), "{no}");
    let no = said(&SETTINGS.replace("setting(\"SHOP_MODE\")", "setting(mode)"));
    assert!(no.contains("H163") && no.contains("a setting's name written out"), "{no}");
    // An address with a capital never matches `me.email`.
    let no = said(&SETTINGS.replace("setting.list(\"SHOP_ADMINS\")", "[\"Ada@Shop.example\"]"));
    assert!(no.contains("H163") && no.contains("write it `\"ada@shop.example\"`"), "{no}");
    // The same in a model's own line.
    let no = said(&SETTINGS.replace("change if admin", "change if me.email == \"Bo@X\""));
    assert!(no.contains("H163") && no.contains("write it `\"bo@x\"`"), "{no}");
}

// ---- 2. put, and inc

const COUNTERS: &str = "model Tally\n  slug: string key\n  day: string\n  n: int = 0\n  ms: number = 0\n  note: string = \"\"\n  read anyone\n  add if me != none\n  change n if me != none\nmodel Vote\n  poll: string\n  who: id = me\n  choice: string\n  unique poll, who\n  read anyone\n  add if me != none\n  change choice if who == me\n";

#[test]
fn put_and_inc_compile_to_the_engine_s_words() {
    let src = format!("{COUNTERS}server fn hit(slug: string): Tally requires anyone\n  return Tally.put({{slug, day: \"d\", n: 1}}, {{n: inc(1), ms: inc(2.5)}})?\naction bump(s: string)\n  Tally.set(s, {{n: inc(1)}}) else none\n  Vote.put({{poll: \"p\", choice: \"a\"}}) else none\nbutton \"go\" press=bump(\"a\")\n");
    let (html, server) = ok(&src);
    assert!(
        server.contains(
            "MD(\"Tally\",\"put\",[{\"slug\":$slug,\"day\":\"d\",\"n\":1},{\"n\":{\"$inc\":1},\"ms\":{\"$inc\":2.5}}]"
        ),
        "{}",
        near(&server, "MD(\"Tally\"")
    );
    // The page: a set with inc shows at once (MW); a put waits for the back end (a plain call).
    assert!(html.contains("MW(\"Tally\",\"set\",[$s,{\"n\":{\"$inc\":1}}]"), "{}", near(&html, "\"Tally\",\"set\""));
    assert!(html.contains("RPC(\"Vote.put\"") && !html.contains("MW(\"Vote\",\"put\""), "{html}");
}

#[test]
fn what_put_and_inc_refuse_is_said() {
    let page = "button \"go\" press={log(1)}\n";
    // A row that names neither its key nor a whole set that may not repeat.
    let no =
        said(&format!("{COUNTERS}server fn f(): Tally requires anyone\n  return Tally.put({{day: \"d\"}})?\n{page}"));
    assert!(no.contains("H164") && no.contains("give `slug`"), "{no}");
    // `= me` counts: `{poll, choice}` names the set `poll, who`.
    let fine = format!(
        "{COUNTERS}server fn f(): Vote requires signedIn\n  return Vote.put({{poll: \"p\", choice: \"a\"}})?\n{page}"
    );
    ok(&fine);
    // inc on a field that is no number, in an added row, and anywhere else.
    let no = said(&format!(
        "{COUNTERS}server fn f(): Tally requires anyone\n  return Tally.set(\"a\", {{note: inc(1)}})?\n{page}"
    ));
    assert!(no.contains("H164") && no.contains("`Tally.note` is not a number"), "{no}");
    let no = said(&format!("{COUNTERS}server fn f(): Tally requires anyone\n  return Tally.add({{slug: \"a\", day: \"d\", n: inc(1)}})?\n{page}"));
    assert!(no.contains("H164") && no.contains("is given its first value"), "{no}");
    let no = said(&format!("{COUNTERS}server fn f(): number requires anyone\n  let x = inc(1)\n  return 1\n{page}"));
    assert!(no.contains("H164") && no.contains("is not one"), "{no}");
    // A page's put needs both rules; a model with no add rule is told which.
    let shut = COUNTERS.replace("  add if me != none\n  change n", "  change n");
    let no =
        said(&format!("{shut}action go\n  Tally.put({{slug: \"a\", day: \"d\"}}) else none\nbutton \"go\" press=go\n"));
    assert!(no.contains("H112") && no.contains("`Tally` has no `add` rule"), "{no}");
}

// ---- 3. Rows taken together

const SALES: &str = "model Sale\n  day: string\n  shop: string\n  total: number\n  secret: number = 0 hidden\n  meta: json = {}\n  read anyone\n";

#[test]
fn rows_taken_together_are_typed_by_what_they_name() {
    let src = format!("{SALES}shape Row\n  shop: string\n  total: number\nserver fn a(day: string): Row[] requires anyone\n  return Sale.sum({{day}}, \"total\", {{by: [\"shop\"], order: \"total desc\", limit: 5}})?\nserver fn b(): number requires anyone\n  let c = Sale.count({{}}, {{by: [\"shop\"]}})?\n  let n: number = Sale.sum({{}}, \"total\")?\n  let most: number? = Sale.max({{}}, \"total\")?\n  return c[0].count + n + (most ?? 0)\nserver fn c(): number requires signedIn\n  return (Sale.as(me).count({{}}, {{by: [\"day\"]}})?).length\naction go\n  log(a(\"x\") else [])\nbutton \"go\" press=go\n");
    let (_, server) = ok(&src);
    assert!(
        server.contains(
            "MD(\"Sale\",\"sum\",[{\"day\":$day},\"total\",{\"by\":[\"shop\"],\"order\":\"total desc\",\"limit\":5}]"
        ),
        "{}",
        near(&server, "MD(\"Sale\"")
    );
    // What comes back is the fields named: there is no `c[0].total` in a count by shop.
    let no = said(&src.replace("return c[0].count + n", "return c[0].total + n"));
    assert!(no.contains("total"), "{no}");
}

#[test]
fn what_rows_taken_together_refuse_is_said() {
    let page = "button \"go\" press={log(1)}\n";
    let no = said(&format!(
        "{SALES}action go\n  log(Sale.count({{}}, {{by: [\"shop\"]}}) else [])\nbutton \"go\" press=go\n"
    ));
    assert!(no.contains("H165") && no.contains("the back end's to ask"), "{no}");
    let no = said(&format!("{SALES}server fn f(): number requires anyone\n  return Sale.sum({{}}, \"shop\")?\n{page}"));
    assert!(no.contains("H165") && no.contains("`Sale.shop` is not a number"), "{no}");
    let no = said(&format!(
        "{SALES}server fn f(): number requires anyone\n  return (Sale.count({{}}, {{by: [\"meta\"]}})?).length\n{page}"
    ));
    assert!(no.contains("H165") && no.contains("a record or bytes"), "{no}");
    let no = said(&format!("{SALES}server fn f(): number requires signedIn\n  return (Sale.as(me).count({{}}, {{by: [\"secret\"]}})?).length\n{page}"));
    assert!(no.contains("H165") && no.contains("kept from the page"), "{no}");
    let no = said(&format!("{SALES}server fn f(): number requires anyone\n  return (Sale.count({{}}, {{by: [\"shop\"], top: 1}})?).length\n{page}"));
    assert!(no.contains("H165") && no.contains("has no option `top`"), "{no}");
    let no = said(&format!(
        "{SALES}server fn f(field: string): number requires anyone\n  return Sale.sum({{}}, field)?\n{page}"
    ));
    assert!(no.contains("H165") && no.contains("written out"), "{no}");
}

// ---- 4. What a package wants of its taker

/// A program of several files in folders (the first is the entry), built as an app.
fn built(name: &str, files: &[(&str, &str)]) -> Result<crate::build::Output, String> {
    let dir = std::env::temp_dir().join(format!("mote-g1-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (f, src) in files {
        let at = dir.join(f);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, src).unwrap();
    }
    let out = crate::build::compile(&dir.join(files[0].0), crate::build::Mode::Pwa);
    let _ = std::fs::remove_dir_all(&dir);
    let at = format!("{}/", dir.display());
    let real = format!("{}/", dir.canonicalize().unwrap_or(dir.clone()).display());
    out.map_err(|e| {
        e.iter().map(|d| d.human().replace(&real, "").replace(&at, "").replace("./", "")).collect::<Vec<_>>().join("\n")
    })
}

const TOML: &str = "[packages]\nshop = \"shop\"\nextra = \"extra\"\n";
const WANTING: &str = "wants fn shopMay(): bool\nwants fn shopHello(name: string): string = `Hello, ${name}`\nserver fn shopAsk(): string requires signedIn\n  if !(shopMay() else false) fail(\"no\")?\n  return shopHello(\"Ada\")\n";

#[test]
fn a_package_wants_a_fn_of_its_taker() {
    let entry = "use \"pkg:shop/shop.mote\"\nfn shopMay(): bool = true\naction go\n  log(shopAsk() else \"\")\nbutton \"go\" press=go\n";
    let o =
        built("wants", &[("app/app.mote", entry), ("app/mote.toml", TOML), ("app/shop/shop.mote", WANTING)]).unwrap();
    let server = o.server.unwrap().0;
    // The program's own, and the package's default for what the program left out.
    assert!(server.contains("$shopMay") && server.contains("Hello, "), "{}", near(&server, "$shopHello"));
    // Not declared: said at the program's entry, with the line to write; nothing said in the package.
    let no = built(
        "wants-none",
        &[
            ("app/app.mote", &entry.replace("fn shopMay(): bool = true\n", "")),
            ("app/mote.toml", TOML),
            ("app/shop/shop.mote", WANTING),
        ],
    )
    .err()
    .unwrap_or_default();
    assert!(
        no.starts_with("app/app.mote:1:1: error[H166]: the program must declare `fn shopMay(): bool` for pkg:shop"),
        "{no}"
    );
    assert!(no.contains("`wants fn shopMay` at shop.mote:1") && !no.contains("H020") && !no.contains("H080"), "{no}");
    // Declared otherwise than wanted.
    let no = built(
        "wants-other",
        &[
            ("app/app.mote", &entry.replace("fn shopMay(): bool = true", "fn shopMay(who: string): bool = true")),
            ("app/mote.toml", TOML),
            ("app/shop/shop.mote", WANTING),
        ],
    )
    .err()
    .unwrap_or_default();
    assert!(
        no.contains("H166")
            && no.contains(
                "pkg:shop wants `fn shopMay(): bool`, and the program declares `fn shopMay(who: string): bool`"
            ),
        "{no}"
    );
    // The default replaced by the program's own; and two of the program's is H022 as ever.
    let mine = entry
        .replace("fn shopMay(): bool = true", "fn shopMay(): bool = true\nfn shopHello(name: string): string = name");
    let o = built("wants-mine", &[("app/app.mote", &mine), ("app/mote.toml", TOML), ("app/shop/shop.mote", WANTING)])
        .unwrap();
    assert!(!o.server.unwrap().0.contains("Hello, "));
    let twice = entry.replace("fn shopMay(): bool = true", "fn shopMay(): bool = true\nfn shopMay(): bool = false");
    let no =
        built("wants-twice", &[("app/app.mote", &twice), ("app/mote.toml", TOML), ("app/shop/shop.mote", WANTING)])
            .err()
            .unwrap_or_default();
    assert!(no.contains("H022"), "{no}");
    // Without its types, a `wants fn` is refused where it is written.
    let no = said("wants fn f(x)\nfn f(x: string): bool = true\ntext \"x\"\n");
    assert!(no.contains("H166") && no.contains("says the types"), "{no}");
}

#[test]
fn a_package_takes_another_through_the_takers_packages() {
    // `extra` is nowhere but the program's mote.toml: the package's own `use` finds it there.
    let entry = "use \"pkg:shop/shop.mote\"\nfn shopMay(): bool = true\naction go\n  log(extraWord() + (shopAsk() else \"\"))\nbutton \"go\" press=go\n";
    let shop = format!("use \"pkg:extra/extra.mote\"\n{WANTING}");
    let o = built(
        "taker",
        &[
            ("app/app.mote", entry),
            ("app/mote.toml", TOML),
            ("app/shop/shop.mote", &shop),
            ("app/extra/extra.mote", "fn extraWord(): string = \"more\"\n"),
        ],
    );
    assert!(o.is_ok(), "{}", o.err().unwrap_or_default());
    // A name the program's mote.toml does not have is looked up from the package, as before.
    let no = built(
        "taker-none",
        &[
            ("app/app.mote", entry),
            ("app/mote.toml", "[packages]\nshop = \"shop\"\n"),
            ("app/shop/shop.mote", &shop),
            ("app/extra/extra.mote", "fn extraWord(): string = \"more\"\n"),
        ],
    )
    .err()
    .unwrap_or_default();
    assert!(no.contains("H091") && no.contains("has no package `extra`"), "{no}");
}

// ---- 5. given env

#[test]
fn given_env_is_the_whole_tests() {
    let src = "fn days(): number = Number(env(\"KEEP\")) || 90\nserver fn d(): number requires anyone\n  return days()\ntest \"kept\"\n  clock \"2026-03-01T09:00\"\n  given env \"KEEP\" is \"30\"\n  given secret \"PAY\" is \"sk-test\"\n  expect d() == 30\ntest \"plain\"\n  expect d() == 90\ntext \"x\"\n";
    let o = match crate::build::compile_str_test(src) {
        Ok(o) => o,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    };
    let server = o.server.unwrap().0;
    // In the tests' table, read by the runner before the test's back end starts.
    assert!(server.contains("{\"KEEP\":\"30\",\"PAY\":\"sk-test\"}]"), "{}", near(&server, "return TEST("));
    assert!(server.contains("[\"plain\",\"line 9\",$test$9_1]"), "{}", near(&server, "return TEST("));
    let no = said(&src.replace("  given env \"KEEP\" is \"30\"\n", "  trusted\n    given env \"KEEP\" is \"30\"\n"));
    assert!(no.contains("H167") && no.contains("not inside a block"), "{no}");
    let no = said(&src.replace("is \"30\"", "is String(30)"));
    assert!(no.contains("H167") && no.contains("both written out"), "{no}");
    let no = said(&src.replace("is \"30\"", "\"30\""));
    assert!(no.contains("H167"), "{no}");
}

// ---- 6. The small ones

#[test]
fn a_lone_word_is_a_components_bool_prop() {
    let src = "component Pill(label: string, loud: bool?)\n  text label font-weight=(loud == true ? 700 : 400)\nPill loud label=\"x\"\n";
    let (html, _) = ok(src);
    assert!(html.contains("\"x\"") && html.contains("true"), "{html}");
    // A name in scope is the text it always was; and without a prop of that name, the word is the text.
    let (html, _) = ok("state loud = \"hi\"\ncomponent Pill(loud: bool?)\n  text \"p\"\n  slot\nPill loud\n");
    assert!(html.contains("$loud"), "{html}");
    let no = said("component Pill(label: string?)\n  text \"p\"\nPill quiet\n");
    assert!(no.contains("H020") && no.contains("`quiet`"), "{no}");
    // The kit's own: `Separator vertical`.
    ok("Separator vertical\n");
}

#[test]
fn a_try_before_the_colon_of_a_choice() {
    let (html, _) = ok("server fn one(): number requires anyone\n  return 1\nserver fn two(): number requires anyone\n  return 2\nstate n = 0\naction go(c: bool)\n  n = c ? one()? : two()?\nbutton \"go\" press=go(true)\ntext `${n}`\n");
    assert!(html.contains("$c?") && html.contains("RPC(\"one\"") && html.contains("RPC(\"two\""), "{html}");
}

#[test]
fn expect_takes_a_bracket_and_derive_a_type() {
    let o = crate::build::compile_str_test(
        "server fn one(): number requires anyone\n  return 1\ntest \"b\"\n  expect (one()? + 1) == 2\ntext \"x\"\n",
    );
    assert!(o.is_ok(), "{}", o.err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n"));
    ok("state got: json = {}\nderive rows: json[] = got.rows ?? []\nderive first: string? = rows.at(0)\ntext `${first ?? \"none\"} ${rows.length}`\n");
    let no = said("state xs: string[] = []\nderive n: string = xs.length\ntext n\n");
    assert!(no.contains("H067"), "{no}");
}
