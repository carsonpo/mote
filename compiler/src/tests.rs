use crate::build::compile_str;

fn ok(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn ids(src: &str) -> Vec<&'static str> {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.id).collect()
}

#[test]
fn what_is_printed_as_json_is_json() {
    // `<` in a program's own JavaScript is `\x3c` (short, and safe in a `<script>`); JSON has
    // no `\x`, so what `--json` prints has it as `\u003c`.
    assert_eq!(crate::diag::json_str("a<b"), "\"a\\x3cb\"");
    assert_eq!(crate::diag::json_strict("a<b \"q\" \\x3c\n"), "\"a\\u003cb \\\"q\\\" \\\\x3c\\n\"");
    assert_eq!(crate::diag::json_plain("a<b"), "\"a<b\"");
    let mut d = crate::diag::Diag::new((3, 4), "H020", "unknown name `<x>`").fix("write </script>");
    d.file = "a<b/app.mote".into();
    let said = d.json();
    assert!(!said.contains("\\x") && !said.contains('<'), "{said}");
    assert!(said.contains("\"file\":\"a\\u003cb/app.mote\"") && said.contains("`\\u003cx>`"), "{said}");
    assert!(d.json_warning().ends_with(",\"severity\":\"warning\"}"), "{}", d.json_warning());
    let manifest = crate::pwa::manifest("A <b> app", "#fff", &[]);
    assert!(manifest.contains("\"name\":\"A \\u003cb> app\"") && !manifest.contains("\\x"), "{manifest}");
}

#[test]
fn a_static_page_ships_no_javascript() {
    let h = ok("column gap=8\n  text \"Hello\" color=dim\n  image \"a.png\" alt=\"A\" width=40\n");
    assert!(!h.contains("<script"), "{h}");
    assert!(h.contains("<img src=\"a.png\" alt=\"A\" width=\"40\">"), "{h}");
    assert!(h.contains("--dim:"), "{h}");
    assert!(h.contains("gap:8px"), "{h}");
}

#[test]
fn text_is_escaped() {
    let h = ok("text \"a < b & c\"\n");
    assert!(h.contains("a &lt; b &amp; c"), "{h}");
}

#[test]
fn the_runtime_is_only_what_the_page_uses() {
    let h = ok("state n = 0\nbutton \"+\" press={n += 1}\ntext `${n}`\n");
    assert!(h.contains(",S=") || h.contains("let S="), "{h}");
    assert!(!h.contains(",L=") && !h.contains("let L="), "no list, so no list runtime: {h}");
    assert!(!h.contains(",PG=") && !h.contains("let PG="), "no persist, so no storage helper: {h}");
}

#[test]
fn a_write_through_a_row_tells_the_list_it_came_from() {
    let h = ok("state xs = [{on: false}]\nfor x in xs\n  button \"t\" press={x.on = !x.on}\n");
    assert!(h.contains("$x.v.on=(!$x.v.on);$xs.n();"), "{h}");
}

#[test]
fn a_field_bound_to_state_writes_back() {
    let h = ok("state name = \"\"\ninput value=name\n");
    assert!(h.contains("\"input\",()=>{$name.v=CV($name.v,P("), "{h}");
    let h = ok("state name = \"\"\ninput value=name.trim()\n");
    assert!(!h.contains("O(_1"), "a computed value is one-way: {h}");
}

#[test]
fn a_longhand_is_emitted_after_its_shorthand() {
    let h = ok("view padding-left=4 padding=16\n  text \"x\"\n");
    assert!(h.find("{padding:16px}").unwrap() < h.find("{padding-left:4px}").unwrap(), "{h}");
}

#[test]
fn refusals_name_the_fix() {
    assert_eq!(ids("text nope\n"), ["H020"]);
    assert_eq!(ids("view className=\"a\"\n"), ["H041"]);
    let e = compile_str("view className=\"a\"\n").err().unwrap();
    assert_eq!(e[0].fix.as_deref(), Some("write `class`"));
    assert_eq!(ids("blink \"x\"\n"), ["H040"]);
    assert_eq!(ids("state n = 0\nfn bump()\n  n = 1\n"), ["H030"]);
    assert_eq!(ids("state xs = [2, 1]\ntext xs.sort().join(\",\")\n"), ["H030"]);
    assert_eq!(ids("state n = 0\nderive d = n * 2\naction a\n  d = 1\n"), ["H031"]);
    assert_eq!(ids("state n = 0\nstate n = 1\n"), ["H022"]);
    assert_eq!(ids("text \"unclosed\n"), ["H003"]);
}

#[test]
fn a_fn_may_change_what_it_made() {
    ok("fn evens(n: number)\n  let out = []\n  for i in Array(n).keys()\n    if i % 2 == 0 out.push(i)\n  return out\ntext evens(6).join(\",\")\n");
}

#[test]
fn components_take_props() {
    let h = ok("component Badge(label: string, tone: string)\n  text label color=tone\nstate n = 1\nBadge label=`${n}` tone=\"red\"\n");
    assert!(h.contains("$Badge({label:()=>`${$n.v}`,tone:()=>\"red\"})"), "{h}");
    assert_eq!(ids("component Badge(label: string)\n  text label\nBadge label=\"a\" nope=1\n"), ["H046"]);
}

fn fixes(src: &str) -> Vec<String> {
    let e = compile_str(src).err().unwrap_or_default();
    e.iter().map(|d| format!("{} {}", d.id, d.msg)).collect()
}

const TODO: &str =
    "shape Todo\n  id: string\n  title: string\n  done: bool\n  note: string?\nstate todos: Todo[] = []\n";

#[test]
fn a_literal_is_checked_field_by_field() {
    let src = |body: &str| format!("{TODO}action add\n  {body}\n");
    assert_eq!(ids(&src("todos.push({id: uid(), title: \"a\", done: false})")), [] as [&str; 0]);
    assert_eq!(fixes(&src("todos.push({id: uid(), titel: \"a\", done: false})")).len(), 2);
    let e = compile_str(&src("todos.push({id: uid(), titel: \"a\", done: false})")).err().unwrap();
    assert_eq!(e[0].fix.as_deref(), Some("did you mean `title`?"));
    assert_eq!(fixes(&src("todos.push({id: 1, title: \"a\", done: false})")), ["H067 `id` is string, not number"]);
    assert_eq!(fixes(&src("todos = 3")), ["H067 `todos` is Todo[], not number"]);
}

#[test]
fn members_and_methods_are_known() {
    assert_eq!(ids("state s = \"\"\ntext s.lenght\n"), ["H063"]);
    assert_eq!(ids("state s = \"\"\ntext `${s.length()}`\n"), ["H063"]);
    let e = compile_str("state xs = [1]\nif xs.contains(1)\n  text \"y\"\n").err().unwrap();
    assert_eq!(e[0].fix.as_deref(), Some("write `includes`"));
    assert_eq!(ids(&format!("{TODO}for t in todos\n  text t.name\n")), ["H063"]);
    ok(&format!(
        "{TODO}derive titles = todos.filter(t => !t.done).map(t => t.title.toUpperCase()).join(\", \")\ntext titles\n"
    ));
    // A derive that is a record is a value, not a block.
    let js = ok("state w = 2\nderive size = {width: w, height: 1}\ntext `${size.width}`\n");
    assert!(js.contains("D(()=>({\"width\":$w.v,\"height\":1}))"), "{js}");
}

#[test]
fn a_value_that_may_be_none_is_checked_first() {
    let find = "derive first = todos.find(t => t.done)\n";
    assert_eq!(ids(&format!("{TODO}{find}text first.title\n")), ["H062"]);
    ok(&format!("{TODO}{find}text (first?.title ?? \"none\")\n"));
    ok(&format!("{TODO}{find}if first\n  text first.title\n"));
    ok(&format!("{TODO}{find}text (first != none ? first.title : \"\")\n"));
    ok(&format!(
        "{TODO}action a(id: string)\n  let t = todos.find(t => t.id == id)\n  if t == none return\n  t.done = true\n"
    ));
    assert_eq!(ids(&format!("{TODO}for t in todos\n  text t.note.length\n")), ["H062"]);
    assert_eq!(ids(&format!("{TODO}action a\n  todos[0].title = none\n")), ["H067"]);
    ok(&format!("{TODO}action a\n  todos[0].note = none\n"));
}

#[test]
fn operators_and_calls_are_checked() {
    assert_eq!(ids("state n = 0\nstate s = \"\"\ntext `${n - s}`\n"), ["H065"]);
    assert_eq!(ids("state n = 0\nif n == \"1\"\n  text \"y\"\n"), ["H066"]);
    assert_eq!(ids("fn double(n: number) = n * 2\ntext double(\"2\")\n"), ["H067"]);
    assert_eq!(ids("fn double(n: number) = n * 2\ntext double(1, 2)\n"), ["H064"]);
    assert_eq!(ids("fn double(n: number) = n * 2\ntext double(2).trim()\n"), ["H063"]);
    assert_eq!(ids("fn late() = early() + 1\nfn early() = \"a\"\ntext late().toFixed(1)\n"), ["H063"]);
    assert_eq!(ids("fn f(n) = n\ntext \"x\"\n"), ["H060"]);
    assert_eq!(ids("state xs = []\ntext \"x\"\n"), ["H061"]);
    assert_eq!(ids("state x: strng = \"\"\ntext x\n"), ["H073"]);
}

#[test]
fn markup_is_checked() {
    assert_eq!(ids("state xs = [1]\ntext xs\n"), ["H069"]);
    assert_eq!(ids("state n = 1\nbutton \"x\" disabled=n\n"), ["H067"]);
    assert_eq!(ids("state n = 1\nfor x in n\n  text \"x\"\n"), ["H068"]);
    assert_eq!(ids("action del(id: string)\n  log(id)\nbutton \"x\" press=del\n"), ["H071"]);
    assert_eq!(ids("action set(on: bool)\n  log(on)\ninput input=set\n"), ["H067"]);
    ok("action set(on: bool)\n  log(on)\ninput type=checkbox change=set\n");
    ok("action set(k: string, v: number)\n  log(k)\ninput type=range change=set(\"size\")\n");
    assert_eq!(ids("state n = 1\nbutton \"x\" press=n\n"), ["H070"]);
    assert_eq!(ids("component B(label: string)\n  text label\nB label=3\n"), ["H067"]);
    assert_eq!(ids("component B(label: string)\n  text label\nB\n"), ["H072"]);
    ok("component B(label: string, hint: string?)\n  text label\nB label=\"a\"\n");
}

#[test]
fn none_is_the_css_keyword_on_a_style_and_loose_in_a_test() {
    let h = ok("state on = true\ntextarea resize=none display=(on ? \"block\" : none)\n");
    assert!(h.contains("{resize:none}"), "{h}");
    assert!(h.contains("\"block\":\"none\""), "{h}");
    let h = ok("state xs = [1]\naction a\n  let x = xs.find(x => x > 1)\n  if x == none return\n  log(x)\nbutton \"a\" press=a\n");
    assert!(h.contains("($x==null)"), "{h}");
}

#[test]
fn match_is_an_if_chain() {
    let h = ok("state t = \"a\"\nmatch t\n  \"a\", \"b\"\n    text \"ab\"\n  else\n    text `${t}`\n");
    assert!(h.contains("(($t.v===\"a\")||($t.v===\"b\"))"), "{h}");
    assert_eq!(ids("state t = \"a\"\nmatch t\n  1\n    text \"one\"\n"), ["H066"]);
}

#[test]
fn a_component_shows_its_children_at_slot() {
    let h = ok("component Card(title: string)\n  text title\n  slot\nstate n = 1\nCard title=\"a\"\n  text `${n}`\n");
    assert!(h.contains("p._?.()"), "{h}");
    assert!(h.contains("_:()=>{const f=F();"), "{h}");
    assert_eq!(ids("slot\n"), ["H048"]);
}

#[test]
fn a_generated_icon_is_a_png_of_the_size_asked() {
    let p = crate::pwa::icon(192, "Todos", "#0a84ff");
    assert_eq!(&p[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    assert_eq!(crate::pwa::png_size(&p), Some((192, 192)));
    assert_eq!(&p[p.len() - 8..p.len() - 4], b"IEND");
}

#[test]
fn routes_bind_their_params_and_make_links_hash_addresses() {
    let h = ok("route \"/\"\n  link \"Go\" href=\"/item/7\"\nroute \"/item/:id\"\n  text id.toUpperCase()\nroute \"*\"\n  text route.path\n");
    assert!(h.contains("href=\\\"#/item/7\\\""), "{h}");
    assert!(h.contains("[\"/item/:id\",({id:$id})=>"), "{h}");
    assert_eq!(ids("route \"/item/:id\"\n  text `${id * 2}`\n"), ["H065"]);
    assert_eq!(ids("route \"item\"\n  text \"x\"\n"), ["H074"]);
}

#[test]
fn let_in_markup_is_a_derived_value_that_narrows() {
    let h = ok("state xs = [{n: 1}]\nlet first = xs.find(x => x.n > 0)\nif first\n  text `${first.n}`\n");
    assert!(h.contains("const $first=D(()=>"), "{h}");
    assert_eq!(ids("state xs = [{n: 1}]\nlet first = xs.find(x => x.n > 0)\ntext `${first.n}`\n"), ["H062"]);
}

#[test]
fn what_can_fail_meets_an_else_or_a_question_mark() {
    let page = "\nbutton \"go\" press=a\n";
    assert_eq!(ids(&format!("action a\n  let x = net.get(\"u\")\n  log(x){page}")), ["H081"]);
    ok(&format!("action a\n  let x = net.get(\"u\")?\n  log(x){page}"));
    ok(&format!("action a\n  let x = net.text(\"u\") else \"\"\n  log(x.trim()){page}"));
    ok(&format!("action a\n  let x = net.text(\"u\") else err => err.toUpperCase()\n  log(x){page}"));
    assert_eq!(ids(&format!("action a\n  db.set(\"k\", 1){page}")), ["H081"]);
    assert_eq!(ids(&format!("action a\n  let x = 1 else 2\n  log(x){page}")), ["H080"]);
    // A fn that passes a failure on can itself fail; an action keeps it.
    let f = "fn load(u: string): string = net.text(u)?\n";
    assert_eq!(ids(&format!("{f}action a\n  log(load(\"u\")){page}")), ["H081"]);
    ok(&format!("{f}action a\n  log(load(\"u\")?){page}"));
    ok(&format!("action b\n  db.del(\"k\")?\naction a\n  b(){page}"));
}

#[test]
fn waiting_is_written_by_the_compiler() {
    let h = ok("state n = 0\naction a\n  n = (db.get(\"n\")? ?? 0)\nbutton \"go\" press=a\ntext `${pending(a)}`\n");
    assert!(h.contains("function $a(){return AC($a,async()=>{$n.v=((await DB(0,\"get\",[\"n\"]))??0);})}"), "{h}");
    assert!(h.contains("PD($a)"), "{h}");
    // A fn that calls one that waits also waits, and its caller awaits it.
    let h = ok("fn one(): string = net.text(\"u\")?\nfn two(): string = one()?\naction a\n  log(two() else \"\")\nbutton \"go\" press=a\n");
    // (`this` is the token of the resource run it is for, when it is for one.)
    assert!(h.contains("async function $two(){return (await $one.call(this));}"), "{h}");
    // A resource's run can be called off: its token goes to the fns it calls
    // and on to the worker calls they make, moved arguments or none.
    let h = ok("fn shrink(p: image, w: number): bytes\n  let s = img.fit(p, w)?\n  return img.png(s)?\nstate p: image? = none\nstate w = 9\nfn make(p: image?, w: number): bytes?\n  if p == none return none\n  return shrink(p, w)?\nresource r: bytes? = make(p, w)\ntext `${r?.length ?? w}`\n");
    assert!(h.contains("RC(async function(){return (await $make.call(this,$p.v,$w.v))}"), "{h}");
    assert!(h.contains("(await $shrink.call(this,$p,$w))"), "{h}");
    assert!(h.contains("W(\"IM\",[12,$p,$w],0,this)") && h.contains("W(\"IM\",[1,$s],[1],this)"), "{h}");
    assert_eq!(ids("text (net.text(\"u\") else \"\")\n"), ["H082"]);
    assert_eq!(
        ids("state us = [\"a\"]\naction a\n  log(us.map(u => net.text(u) else \"\"))\nbutton \"go\" press=a\n"),
        ["H082"]
    );
}

#[test]
fn a_resource_is_typed_by_its_annotation_and_fallback() {
    let post = "shape Post\n  title: string\n";
    ok(&format!("{post}resource posts: Post[] = net.get(\"p.json\") else []\nfor p in posts\n  text p.title\n"));
    assert_eq!(
        ids(&format!("{post}resource posts: Post[] = net.get(\"p.json\")\nfor p in posts\n  text p.title\n")),
        ["H062"]
    );
    assert_eq!(
        ids(&format!("{post}resource posts: Post[] = net.get(\"p.json\") else []\nfor p in posts\n  text p.name\n")),
        ["H063"]
    );
    assert_eq!(ids("resource t = net.fetch(\"u\") else \"\"\ntext t\n"), ["H063"]);
}

const SUM: &str = "fn sum(n: number): number\n  let t = 0\n  for i in Array(n).keys()\n    t += i\n  return t\n";

#[test]
fn a_fn_that_loops_runs_in_a_worker_when_an_action_calls_it() {
    let h = ok(&format!("{SUM}state r = 0\naction go2\n  r = sum(9)\nbutton \"go\" press=go2\ntext `${{sum(3)}}`\n"));
    assert!(h.contains("WK([$sum],{});"), "{h}");
    assert!(h.contains("$r.v=(await W(\"$sum\",[9]));"), "an action hands it to a worker: {h}");
    assert!(h.contains("T(_2,`${$sum(3)}`)") || h.contains("`${$sum(3)}`"), "a binding calls it directly: {h}");
}

#[test]
fn main_and_off_override_and_state_keeps_a_fn_on_the_page() {
    // `main fn` stays; so does a fn that calls nothing heavy.
    let h = ok(&format!(
        "{}state r = 0\naction a\n  r = sum(9)\nbutton \"go\" press=a\n",
        SUM.replace("fn sum", "main fn sum")
    ));
    assert!(!h.contains("WK("), "{h}");
    let h = ok("fn double(n: number) = n * 2\nstate r = 0\naction a\n  r = double(9)\nbutton \"go\" press=a\n");
    assert!(!h.contains("WK("), "{h}");
    // `off fn` sends even a light fn, and brings the fns it calls.
    let h = ok("fn double(n: number) = n * 2\noff fn quad(n: number) = double(double(n))\nstate r = 0\naction a\n  r = quad(9)\nbutton \"go\" press=a\n");
    assert!(h.contains("WK([$double,$quad],{});"), "{h}");
    // A fn that reads state cannot leave; written `off`, that is refused.
    let reads = "state k = 2\nfn scale(n: number): number\n  let t = 0\n  for i in Array(n).keys()\n    t += i * k\n  return t\n";
    let h = ok(&format!("{reads}state r = 0\naction a\n  r = scale(9)\nbutton \"go\" press=a\n"));
    assert!(!h.contains("WK("), "{h}");
    assert_eq!(ids(&reads.replace("fn scale", "off fn scale")), ["H084"]);
}

/// What H084 says, by the human form of each error.
fn h084(src: &str) -> Vec<String> {
    compile_str(src).err().unwrap_or_default().iter().filter(|d| d.id == "H084").map(|d| d.human()).collect()
}

#[test]
fn an_off_fn_may_call_what_touches_no_page() {
    let page = "state r = \"\"\naction a\n  r = go(\"x1\")\nbutton \"go\" press=a\n";
    // `re`, `url`, `xml`, `cbor`, `fmt`, `time`: their parts go with the workers, made there once.
    for call in [
        "re.replace(s, r\"\\d\", \"#\")",
        "url.encode(s)",
        "(xml.parse(s) else none)?.name ?? \"\"",
        "`${(cbor.encode(s) else bytes(\"\")).length}`",
        "fmt.number(s.length)",
        "time.stamp(s.length)",
    ] {
        let h = ok(&format!("off fn go(s: string): string = {call}\n{page}"));
        assert!(h.contains("WK([$go],{") && h.contains("WPS:{toString:()=>\"(()=>{"), "{call}: {h}");
    }
    // `re`: its engine made in the worker from what the page hands it, before a call that can
    // run a pattern; what only calls `url` is not waited for.
    let h = ok(&format!(
        "fn clean(s: string): string = re.replace(s, r\"\\s+\", \" \")\noff fn go(s: string): string = clean(s)\noff fn host(s: string): string = url.encode(s)\nstate h = \"\"\naction b\n  h = host(\"y\")\nbutton \"b\" press=b\n{page}"
    ));
    assert!(h.contains("RE:{toString:()=>\"WPS.RE\"}") && h.contains("UR:{toString:()=>\"WPS.UR\"}"), "{h}");
    assert!(h.contains("self.REN=async()=>{if(!rmo)rmo=await WX({},REW)}") && h.contains("WX,REW"), "{h}");
    assert!(h.contains("for(const k of[\\\"$go\\\"])"), "only `go` waits for the engine: {h}");
    // A fn that says nothing is not sent away for calling `re`, however it loops: as before.
    let h = ok(&format!("fn go(s: string): string\n  let t = s\n  for i in [1, 2]\n    t = re.replace(t, r\"x\", \"y\")\n  return t\n{page}"));
    assert!(!h.contains("WK([") && !h.contains("WPS:{"), "{h}");
    // A program's own `url` is its own: an `off fn` cannot read it.
    assert_eq!(h084(&format!("state url = 1\noff fn go(s: string): string = `${{url}}`\n{page}")).len(), 1);
}

#[test]
fn h084_names_the_call_and_where_it_is() {
    let page = "state r = 0\naction a\n  r = check(2)\nbutton \"go\" press=a\n";
    // Through a fn: each step, its line, and why the last is no worker's.
    let s = h084(&format!(
        "state k = 2\nfn validate(n: number): number\n  return n * k\noff fn check(n: number): number = validate(n)\n{page}"
    ));
    assert_eq!(s.len(), 1, "{s:?}");
    assert!(
        s[0].contains("`off fn check` calls `validate` (line 4), which reads `k` (line 3): `k` is state of the page's, which a worker has none of")
            && s[0].contains("pass it in as a parameter"),
        "{s:?}"
    );
    let one = |decl: &str, body: &str| {
        let s = h084(&format!("{decl}off fn check(n: number): number = {body}\n{page}"));
        assert_eq!(s.len(), 1, "{decl} {body}: {s:?}");
        s[0].clone()
    };
    let s = one("derive d = 3\n", "n + d");
    assert!(s.contains("reads `d` (line 2): `d` is a derive of the page's"), "{s}");
    let s = one("", "(net.text(\"/x\") else \"\").length");
    assert!(
        s.contains("calls `net.text` (line 1): that call needs the page") && s.contains("call it in the action"),
        "{s}"
    );
    let s = one("server fn there(n: number): number\n  return n\n", "there(n) else 0");
    assert!(s.contains("`there` is the back end's, and a worker does not call the back end"), "{s}");
    let s = one("", "(csv.read(\"a,b\") else []).length");
    assert!(s.contains("calls `csv.read` (line 1): that call runs in the page's worker pool"), "{s}");
    // `fmt` and `time` where the app has words of its own: the page chooses their language.
    let s = one("words \"en\"\n  a = \"x\"\n", "fmt.number(n).length");
    assert!(s.contains("calls `fmt.number` (line 3): that call speaks the language of the app's words"), "{s}");
}

#[test]
fn tasks_and_timers() {
    let h = ok("state n = 0\ntask\n  n = 1\nevery 1000\n  n += 1\nafter 50\n  n = 0\ntext `${n}`\n");
    assert!(h.contains("{$n.v=1;}"), "{h}");
    assert!(h.contains("EV(1,1000,()=>{$n.v+=1;});"), "{h}");
    assert!(h.contains("EV(0,50,()=>{$n.v=0;});"), "{h}");
    // A named task is an action that starts itself.
    let h =
        ok("state n = 0\ntask load\n  n = (db.get(\"n\")? ?? 0)\nbutton \"again\" press=load disabled=pending(load)\n");
    assert!(h.contains("function $load(){return AC($load,async()=>"), "{h}");
    assert!(h.contains("$load();"), "{h}");
    assert_eq!(ids("every \"soon\"\n  log(1)\ntext \"x\"\n"), ["H067"]);
}

#[path = "../../batteries/argon2/core.rs"]
#[allow(dead_code)]
mod argon2;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn blake2b_matches_rfc_7693() {
    let mut out = [0u8; 64];
    let mut b = argon2::Blake2b::new(64);
    b.update(b"abc");
    b.finish(&mut out);
    assert_eq!(
        hex(&out),
        "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923"
    );
}

#[allow(clippy::too_many_arguments)]
fn argon2id(pwd: &[u8], salt: &[u8], key: &[u8], ad: &[u8], t: u32, m: u32, p: u32, len: usize) -> String {
    let mut mem = vec![0u64; argon2::blocks(m, p) * 128];
    let mut out = vec![0u8; len];
    argon2::argon2id(pwd, salt, key, ad, t, m, p, &mut mem, &mut out);
    hex(&out)
}

#[test]
fn argon2id_matches_rfc_9106() {
    // RFC 9106 §5.3: the Argon2id test vector, with a secret and associated data.
    let tag = argon2id(&[1; 32], &[2; 16], &[3; 8], &[4; 12], 3, 32, 4, 32);
    assert_eq!(tag, "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659");
}

#[test]
fn argon2id_matches_openssl() {
    // `openssl kdf -kdfopt pass:… -kdfopt salt:… -kdfopt iter:… -kdfopt memcost:… -kdfopt lanes:… ARGON2ID` (3.5.2).
    assert_eq!(
        argon2id(b"password", b"somesalt", &[], &[], 2, 65536, 1, 32),
        "09316115d5cf24ed5a15a31a3ba326e5cf32edc24702987c02b6566f61913cf7"
    );
    assert_eq!(
        argon2id(b"correct horse", b"saltsalt", &[], &[], 2, 19456, 1, 32),
        "a44a134ff3d0254ad0fb8429dd7aed713b9f06e9f80fd142c3e763fcf06c5872"
    );
    assert_eq!(
        argon2id("pässwörd".as_bytes(), b"0123456789abcdef", &[], &[], 3, 1024, 3, 16),
        "659b4a70dcdd8cc5d8446ae94dad16fc"
    );
}

#[test]
fn a_battery_runs_in_the_pool_and_can_fail() {
    let h =
        ok("state k = \"\"\naction a\n  k = crypto.argon2id(\"pw\", \"saltsalt\")?\nbutton \"go\" press=a\ntext k\n");
    assert!(h.contains("$k.v=(await W(\"A2\",[\"pw\",\"saltsalt\"]));"), "{h}");
    assert!(h.contains("WK([],{A2,A2W:\""), "the wasm rides in the page, deflated, as base64: {h}");
    assert!(h.len() < 16_000, "{}", h.len());
    assert_eq!(
        ids("state k = \"\"\naction a\n  k = crypto.argon2id(\"pw\", \"saltsalt\")\nbutton \"go\" press=a\n"),
        ["H081"]
    );
    // A page that does not use it does not carry it.
    assert!(!ok("state k = crypto.random(8)\ntext k\nbutton \"x\" press={k = \"\"}\n").contains("A2W"));
    assert_eq!(crate::pwa::base64(b"hi!?"), "aGkhPw==");
}

/// Bytes that are neither random nor trivially repetitive.
fn sample(n: usize, seed: u32) -> Vec<u8> {
    let words: [&[u8]; 8] = [b"the ", b"mote ", b"of ", b"a ", b"seed ", b"\n", b"0123456789", b"zzzzzzzz"];
    let mut x = seed;
    let mut out = Vec::new();
    while out.len() < n {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        match x >> 28 {
            0 => out.push((x >> 8) as u8),
            k => out.extend(words[(k % 8) as usize]),
        }
    }
    out.truncate(n);
    out
}

#[test]
fn deflate_and_inflate_agree() {
    use crate::flate::*;
    let random: Vec<u8> = {
        let mut x = 7u32;
        (0..70_000)
            .map(|_| {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                (x >> 24) as u8
            })
            .collect()
    };
    let cases: Vec<Vec<u8>> = vec![
        vec![],
        vec![0],
        b"a".to_vec(),
        b"abcabcabcabcabcabcabc".to_vec(),
        vec![0; 100_000],
        sample(1, 1),
        sample(300, 2),
        sample(70_000, 3),
        sample(400_000, 4),
        random.clone(),
        include_bytes!("types.rs").to_vec(),
    ];
    for c in &cases {
        for level in [1, 6, 9] {
            let d = deflate(c, level);
            assert_eq!(&inflate(&d).unwrap(), c, "{} bytes at level {level}", c.len());
        }
        assert_eq!(&gunzip(&gzip(c, 6)).unwrap(), c);
        assert_eq!(&unzlib(&zlib(c, 6)).unwrap(), c);
    }
    // It compresses: text to under a third, zeros to almost nothing, and
    // what can't shrink grows only by the stored blocks' headers.
    let src = include_bytes!("types.rs");
    assert!(deflate(src, 6).len() * 4 < src.len(), "{} of {}", deflate(src, 6).len(), src.len());
    assert!(deflate(&vec![0; 100_000], 6).len() < 200);
    assert!(deflate(&random, 6).len() <= random.len() + 16);
    // RFC 1952 and RFC 1950 checksums: the standard check values.
    assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
}

#[test]
fn inflate_reads_what_gzip_wrote_and_refuses_damage() {
    use crate::flate::*;
    // `printf 'hello hello hello hello\n' | gzip -9n | xxd -p`
    let gz = [
        0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x03, 0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0xc8, 0x40,
        0x27, 0xb9, 0x00, 0x00, 0x88, 0x59, 0x0b, 0x18, 0x00, 0x00, 0x00,
    ];
    assert_eq!(gunzip(&gz).unwrap(), b"hello hello hello hello\n");
    let mut bad = gz;
    bad[24] ^= 1;
    assert_eq!(gunzip(&bad), Err(Error::Checksum));
    assert_eq!(gunzip(&gz[..20]), Err(Error::Short));
    assert_eq!(gunzip(b"not gzip at all"), Err(Error::Damaged));
    // A distance that reaches before the start of the output.
    assert_eq!(inflate(&[0x03, 0x02, 0x00]), Err(Error::Damaged));
    // Cut anywhere, a stream is an error and never a panic.
    let d = deflate(&sample(5000, 9), 6);
    for cut in 0..d.len() {
        assert!(inflate(&d[..cut]).is_err(), "cut at {cut}");
    }
    let mut x = 1u32;
    for _ in 0..2000 {
        let mut d = d.clone();
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        let at = x as usize % d.len();
        d[at] ^= 1 << (x >> 29);
        let _ = inflate(&d);
    }
}

/// A stream inflated a piece at a time: pieces of every size (one byte; codes and headers
/// cut anywhere), a little given each time, the state handed from step to step as bytes.
#[test]
fn inflate_goes_on_from_its_state_piece_by_piece() {
    use crate::flate::*;
    let random: Vec<u8> = {
        let mut x = 11u32;
        (0..90_000)
            .map(|_| {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                (x >> 24) as u8
            })
            .collect()
    };
    let mut mixed = sample(200_000, 7);
    mixed.extend(&random);
    mixed.extend(vec![b'z'; 70_000]);
    mixed.extend(sample(50_000, 8));
    let cases: Vec<Vec<u8>> =
        vec![vec![], b"a".to_vec(), sample(300, 2), random.clone(), mixed, include_bytes!("types.rs").to_vec()];
    // Each step is handed what is left of the last piece and at most `piece` more, and gives
    // at most `max`. Gives what came out, where the stream ended, and its CRC; or the error.
    let through = |d: &[u8], piece: usize, max: usize| -> Result<(Vec<u8>, usize, u32), Error> {
        let (mut state, mut at, mut out) = (Vec::new(), 0, Vec::new());
        let mut held: Vec<u8> = Vec::new();
        loop {
            let more = &d[at..(at + piece).min(d.len())];
            at += more.len();
            held.extend_from_slice(more);
            let step = inflate_more(&state, &held, max)?;
            assert!(step.out.len() <= max + 258);
            out.extend(&step.out);
            held.drain(..step.used);
            state = step.state;
            assert_eq!(step.total as usize, out.len());
            if step.done {
                return Ok((out, at - held.len(), step.crc));
            }
            if at == d.len() && step.out.is_empty() && step.used == 0 {
                return Err(Error::Short);
            }
        }
    };
    for c in &cases {
        for level in [1, 6] {
            let mut d = deflate(c, level);
            let end = d.len();
            d.extend(b"TRAILER");
            for (piece, max) in
                [(1, 1 << 20), (3, 7), (7, 1000), (64, 1), (4096, 65536), (1 << 20, 300), (1 << 22, 1 << 22)]
            {
                let (out, used, crc) = through(&d, piece, max).unwrap();
                assert_eq!(&out, c, "{} bytes, level {level}, pieces of {piece}, {max} at most", c.len());
                assert_eq!(used, end, "where the stream ends");
                assert_eq!(crc, crc32(c));
            }
        }
    }
    // A stream cut short is never done; damage is an error, never a panic.
    let d = deflate(&sample(20_000, 9), 6);
    for cut in [0, 1, d.len() / 2, d.len() - 1] {
        assert_eq!(through(&d[..cut], 50, 1000).err(), Some(Error::Short), "cut at {cut}");
    }
    assert_eq!(inflate_more(&[], &[0x03, 0x02, 0x00], 100).err(), Some(Error::Damaged));
    assert_eq!(inflate_more(&[1, 2, 3], &d, 100).err(), Some(Error::Damaged));
    let mut x = 5u32;
    for _ in 0..2000 {
        let mut d = d.clone();
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        let at = x as usize % d.len();
        d[at] ^= 1 << (x >> 29);
        let _ = through(&d, 1 + (x as usize >> 20) % 300, 1 + (x as usize >> 8) % 5000);
    }
}

fn frame(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut f = (files.len() as u32).to_le_bytes().to_vec();
    for (n, d) in files {
        f.extend((n.len() as u32).to_le_bytes());
        f.extend(n.as_bytes());
        f.extend((d.len() as u32).to_le_bytes());
        f.extend(*d);
    }
    f
}

#[test]
fn a_zip_packs_and_unpacks() {
    use crate::zip::*;
    let text = sample(20_000, 5);
    let f = frame(&[("a.txt", &text), ("dir/ü.bin", &[1, 2, 3]), ("empty", &[])]);
    let z = pack(&f, 0x5b6c_0000, 6).unwrap();
    assert!(z.len() < text.len() / 2);
    assert_eq!(unpack(&z).unwrap(), f);
    assert_eq!(unpack(b"hello"), Err(Error::NotZip));
    let mut bad = z.clone();
    bad[40] ^= 0x10;
    assert!(unpack(&bad).is_err());
    assert!(unpack(&z[..z.len() - 30]).is_err());
}

#[test]
fn bytes_are_a_type_and_zip_is_a_battery() {
    let src = "state out = \"\"\naction a\n  let z = zip.gzip(\"hello\")?\n  let b = zip.gunzip(z)?\n  out = `${z.length} ${b.text()} ${bytes(\"hi\").hex()} ${b[0] + 1}`\nbutton \"go\" press=a\ntext out\n";
    let h = ok(src);
    assert!(h.contains("let $z=(await W(\"ZP\",[2,\"hello\"]));"));
    assert!(h.contains("TX($b)") && h.contains("HX(BY(\"hi\"))"));
    assert!(h.contains("{ZP,ZPW:\""));
    // Bytes are not text, and text is not bytes.
    let bad = |body: &str| ids(&format!("state out = \"\"\naction a\n{body}\nbutton \"go\" press=a\ntext out\n"));
    assert_eq!(bad("  out = zip.gzip(\"x\")?"), ["H067"]);
    assert_eq!(bad("  let b = zip.gunzip(\"x\")?"), ["H067"]);
    assert_eq!(bad("  let b = zip.gzip(3)?"), ["H064"]);
    assert_eq!(bad("  let b = zip.gzip(\"x\")"), ["H081"]);
    assert_eq!(bad("  let b = zip.squash(\"x\")"), ["H063"]);
    assert_eq!(bad("  let b = bytes(\"x\").upper()"), ["H063"]);
    assert_eq!(ids("state b = bytes(\"x\")\ntext b\n"), ["H069"]);
    // A list of files in, a list of files out.
    let h = ok("state n = 0\naction a\n  let z = zip.pack([{name: \"a.txt\", data: \"hi\"}, {name: \"b\", data: bytes(\"x\")}])?\n  for f in zip.unpack(z)?\n    n += f.data.length + f.name.length\nbutton \"go\" press=a\ntext `${n}`\n");
    assert!(h.contains("W(\"ZP\",[4,[") && h.contains("W(\"ZP\",[5,$z],[1])"));
    assert_eq!(bad("  let z = zip.pack([{name: 1, data: \"hi\"}])?"), ["H067"]);
    assert_eq!(bad("  let b = bytes.utf16(\"x\")"), ["H063"]);
    assert_eq!(bad("  let b = bytes.hex(\"00\")"), ["H081"]);
}

#[test]
fn an_extrusion_takes_an_outline_and_a_height() {
    let page = |shape: &str| {
        format!("state tall = 72\nderive shape = {shape}\nderive world = three.scene([three.mesh(shape, {{color: \"#c8a878\"}}, {{position: [0, 0, 36]}})])\ncanvas scene=world\n")
    };
    let h = ok(&page("three.extrude([[0, 0], [90, 0], [90, 30], [30, 30], [30, 90], [0, 90]], tall)"));
    assert!(h.contains("TH.extrude([[0,0],[90,0],[90,30],[30,30],[30,90],[0,90]],$tall.v)"), "{h}");
    assert!(h.contains("extrude:("), "the runtime's three has it: {h}");
    // Holes, and an outline that is worked out.
    ok(&page("three.extrude([[0, 0], [90, 0], [90, 60], [0, 60]], 4, {holes: [[[20, 10], [60, 10], [60, 40]]]})"));
    ok(&page("three.extrude([0, 1, 2, 3].map(i => [i * tall, i * i]), 4)"));
    // What it takes is checked.
    assert_eq!(ids(&page("three.extrude([[0, 0], [90, 0], [90, 30]])")), ["H064"]);
    assert_eq!(ids(&page("three.extrude([[0, 0], [90, 0], [90, 30]], \"tall\")")), ["H067"]);
    assert_eq!(ids(&page("three.extrude([0, 90, 30], 4)")), ["H067"]);
    assert_eq!(ids(&page("three.extrude([[0, 0], [90, 0], [90, 30]], 4, {hole: []})")), ["H063"]);
    assert_eq!(
        ids(&page("three.extrude([[0, 0], [90, 0], [90, 30]], 4, {holes: [[0, 0], [1, 1], [2, 0]]})")),
        ["H067"]
    );
    // What can be seen to draw nothing is said: too few points, a point that is not [x, y], no height.
    assert_eq!(ids(&page("three.extrude([[0, 0], [90, 0]], 4)")), ["H064"]);
    assert_eq!(ids(&page("three.extrude([[0, 0], [90, 0, 5], [90, 30]], 4)")), ["H064"]);
    assert_eq!(ids(&page("three.extrude([[0, 0], [90, 0], [90, 30]], 0)")), ["H064"]);
    assert_eq!(ids(&page("three.extrude([[0, 0], [90, 0], [90, 30]], 4, {holes: [[[1, 1], [2, 2]]]})")), ["H064"]);
    assert_eq!(ids(&page("three.prism([[0, 0], [90, 0], [90, 30]], 4)")), ["H063"]);
}

#[test]
fn a_material_takes_a_picture() {
    let page = |material: &str, placed: &str, render: &str| {
        format!("state oak = \"data:image/png;base64,AAAA\"\nderive wood = three.material({material})\nderive world = three.scene([three.mesh(three.box(450, 18, 720), wood, {placed})])\ncanvas scene=world{render}\n")
    };
    // The code for pictures is in the page only where the program says `map` or `sides`, and the
    // lit picture's share of it only with `render=`.
    let plain = ok(&page("{color: \"#c8a878\"}", "{position: [0, 0, 360]}", " render=\"real\""));
    assert!(
        plain.contains("BX=") && plain.contains("BT=") && !plain.contains("BXP=") && !plain.contains("BTP="),
        "{plain}"
    );
    let dressed = ok(&page("{color: \"#c8a878\", map: oak, mapSize: [600, 600]}", "{grain: \"x\"}", ""));
    assert!(dressed.contains("BXP=") && !dressed.contains("BTP=") && dressed.contains("sampler2DArray"), "{dressed}");
    let lit = ok(&page("{color: \"#c8a878\"}", "{sides: {color: \"#f2efe8\"}}", " render=\"real\""));
    assert!(lit.contains("BXP=") && lit.contains("BTP="), "{lit}");
    // A program with no 3D canvas that says `map` carries none of it.
    assert!(!ok("state place = {map: \"x\"}\ntext place.map\n").contains("BXP="));
    // What is written out is checked: the picture, its size, the grain, the sides.
    ok(&page(
        "{map: oak, mapSize: [600, 300], mapOffset: [150, 0], mapTurn: 90, tint: true}",
        "{grain: \"y\", faces: \"x\", sides: wood}",
        "",
    ));
    assert_eq!(ids(&page("{map: 5}", "{}", "")), ["H296"]);
    assert_eq!(ids(&page("{map: [oak]}", "{}", "")), ["H296"]);
    assert_eq!(ids(&page("{map: oak, mapSize: 600}", "{}", "")), ["H297"]);
    assert_eq!(ids(&page("{map: oak, mapSize: [600]}", "{}", "")), ["H297"]);
    assert_eq!(ids(&page("{map: oak, mapSize: [600, 0]}", "{}", "")), ["H297"]);
    assert_eq!(ids(&page("{map: oak, mapSize: [600, -600]}", "{}", "")), ["H297"]);
    assert_eq!(ids(&page("{map: oak, mapOffset: 150}", "{}", "")), ["H297"]);
    assert_eq!(ids(&page("{map: oak, mapTurn: \"90\"}", "{}", "")), ["H297"]);
    assert_eq!(ids(&page("{map: oak}", "{grain: \"up\"}", "")), ["H298"]);
    assert_eq!(ids(&page("{map: oak}", "{grain: 2}", "")), ["H298"]);
    assert_eq!(ids(&page("{map: oak}", "{faces: \"w\"}", "")), ["H298"]);
    assert_eq!(ids(&page("{map: oak}", "{sides: \"#f2efe8\"}", "")), ["H298"]);
    assert_eq!(ids(&page("{map: oak}", "{sides: {map: oak, mapSize: [0, 0]}}", "")), ["H297"]);
    let e = compile_str(&page("{map: oak, mapSize: [600]}", "{}", "")).err().unwrap();
    assert!(e[0].fix.as_deref().is_some_and(|f| f.contains("mapSize: [600, 600]")), "{:?}", e[0].fix);
}

#[test]
fn files_clipboard_print_and_full_screen() {
    // Several files and a folder's: lists of {name, path, data}.
    let h = ok("state n = 0\naction a\n  let one = fs.pick(\".txt\")?\n  let some = fs.pickMany(\".txt\")?\n  let all = fs.pickFolder()?\n  n = some.length + all.filter(f => f.path.endsWith(\".txt\")).length + (one ? one.data.length : 0)\nbutton \"go\" press=a\ntext `${n}`\n");
    assert!(h.contains("FSK(\".txt\")") && h.contains("FSK(\".txt\",1)") && h.contains("FSK(void 0,2)"));
    // The clipboard waits and can fail; a picture or text goes to it, nothing else.
    let h = ok("state s = \"\"\naction a\n  clipboard.put(\"hi\")?\n  let p = clipboard.image()?\n  if p clipboard.put(p)?\n  s = clipboard.text()?\nbutton \"go\" press=a\ntext s\n");
    assert!(h.contains("(await CBP(\"hi\"))") && h.contains("(await CBI())") && h.contains("$s.v=(await CBT())"));
    let bad = |body: &str| ids(&format!("state out = \"\"\naction a\n{body}\nbutton \"go\" press=a\ntext out\n"));
    assert_eq!(bad("  out = clipboard.text()"), ["H081"]);
    assert_eq!(bad("  clipboard.put(4)?"), ["H064"]);
    assert_eq!(bad("  clipboard.cut()"), ["H063"]);
    assert_eq!(bad("  let f = fs.pickMany()?\n  out = f.name"), ["H063"]);
    // Pasting, and a dropped file's path.
    let h = ok("state s = \"\"\naction got(c: {text: string, files: {name: string, data: bytes}[]})\n  s = c.text\naction fell(f: {name: string, path: string, data: bytes})\n  s = f.path\ncolumn paste=got drop=fell\n  text s\n");
    assert!(h.contains("PST(_1,d=>{$got(d);});DR(_1,d=>{$fell(d);});"));
    // Printing and the whole screen, for the page or one element; a style that was refused.
    let h = ok("state box: element? = none\ncolumn ref=box image-rendering=pixelated\n  button \"p\" press={screen.print(box)}\n  button \"f\" press={screen.fullscreen(!screen.full, box)}\n  text `${screen.full}`\n");
    assert!(
        h.contains("SCP($box.v)") && h.contains("SCF((!SC.full),$box.v)") && h.contains("image-rendering:pixelated")
    );
    assert_eq!(ids("button \"f\" press={screen.fullscreen()}\n"), ["H064"]);
    // Styles for the printed page: they win over a computed value.
    let h = ok("state n = 1\nbutton \"p\" press={n += 1} width=(n * 10)\n  print display=none\n");
    assert!(h.contains("@media print{.") && h.contains("{display:none!important}}"));
    assert_eq!(ids("button \"f\" press={screen.shot()}\n"), ["H063"]);
}

#[test]
fn bytes_are_made_and_written() {
    // A buffer of a length, written into, joined; in a fn that runs in a worker, with what it needs sent there.
    let src = "state out = \"\"\noff fn mk(n: number): bytes\n  let d = bytes.new(n)\n  let i = 0\n  while i < n\n    d[i] = i\n    i += 1\n  d.set(bytes(\"hi\"), 2)\n  d.fill(0, 4)\n  d.write(0, \"u16be\", 7)\n  return bytes.join([d, bytes.of([1, 2])])\naction a\n  let b = mk(8)\n  out = `${b.read(0, \"u16be\")} ${b.text()}`\nbutton \"go\" press=a\ntext out\n";
    let h = ok(src);
    assert!(h.contains("let $d=new Uint8Array($n);") && h.contains("$d.set(BY(\"hi\"),2);$d.fill(0,4);"));
    assert!(h.contains("BWR($d,0,\"u16be\",7);return BYJ([$d,Uint8Array.from([1,2])]);"));
    assert!(h.contains("BRD($b,0,\"u16be\")"));
    assert!(h.contains("WK([$mk],{BY,TX,HX,B64,BYH,BYB,BYJ,BRD,BWR});"));
    // State that is bytes is written in an action like any other, and tells who reads it.
    let h = ok("state b = bytes.new(4)\naction a\n  b[0] = 1\n  b.set([2], 1)\n  b.write(2, \"u16\", 3)\nbutton \"go\" press=a\ntext b.hex()\n");
    assert!(h.contains("$b.v[0]=1;$b.n();$b.v.set([2],1);$b.n();BWR($b.v,2,\"u16\",3);$b.n();"));
    // A fn writes into bytes of its own, never into what it was handed.
    let fnb = |body: &str| {
        compile_str(&format!("state s = bytes.new(1)\nfn f(b: bytes): bytes\n{body}\ntext f(s).hex()\n"))
            .err()
            .unwrap_or_default()
    };
    let said = fnb("  b[0] = 1\n  return b");
    assert!(said.iter().any(|d| d.id == "H030"
        && d.msg.contains("write into `b`")
        && d.fix.as_deref().is_some_and(|f| f.contains(".slice()"))));
    assert!(fnb("  let d = b.slice()\n  d[0] = 1\n  d.set(b, 0)\n  return d").is_empty());
    let bad = |body: &str| ids(&format!("state out = \"\"\naction a\n{body}\nbutton \"go\" press=a\ntext out\n"));
    assert_eq!(bad("  let b = bytes.new(\"4\")"), ["H067"]);
    assert_eq!(bad("  let b = bytes.of(4)"), ["H064"]);
    assert_eq!(bad("  let b = bytes.join([bytes(\"a\"), \"b\"])"), ["H067"]);
    assert_eq!(bad("  let b = bytes.new(4)\n  b[0] = \"x\""), ["H067"]);
    assert_eq!(bad("  let b = bytes.new(4)\n  b.set(\"x\", 0)"), ["H064"]);
    assert_eq!(bad("  let b = bytes.new(4)\n  let n = b.read(0, \"u24\")"), ["H064"]);
    assert_eq!(bad("  let b = bytes.new(4)\n  b.write(0, \"u16\")"), ["H064"]);
    // Bytes made here, written into, then handed to a worker by name at their last use: moved.
    let h = ok("state n = 0\noff fn sum(b: bytes): number\n  let t = 0\n  for v in b\n    t += v\n  return t\naction a\n  let d = bytes.new(8)\n  d[0] = 1\n  d.set([2, 3], 1)\n  d.write(4, \"u16\", d[0] + 1)\n  n = sum(d)\nbutton \"go\" press=a\ntext `${n}`\n");
    assert!(h.contains("W(\"$sum\",[$d],[0])"), "{h}");
    // Kept somewhere as well (here in state): copied.
    let h = ok("state n = 0\nstate k = bytes.new(1)\noff fn sum(b: bytes): number\n  let t = 0\n  for v in b\n    t += v\n  return t\naction a\n  let d = bytes.new(8)\n  d[0] = 1\n  k = d\n  n = sum(d)\nbutton \"go\" press=a\ntext `${n}`\n");
    assert!(h.contains("W(\"$sum\",[$d])"), "{h}");
    // The zlib wrapper, both ways.
    let h = ok("state n = 0\naction a\n  let z = zip.zlib(\"hello\")?\n  let b = zip.unzlib(z)?\n  n = b.length\nbutton \"go\" press=a\ntext `${n}`\n");
    assert!(h.contains("W(\"ZP\",[6,\"hello\"])") && h.contains("W(\"ZP\",[7,$z],[1])"));
}

fn fixtures(ext: &str) -> Vec<(String, Vec<u8>)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/img");
    let mut v: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == ext))
        .map(|p| (p.file_stem().unwrap().to_string_lossy().to_string(), std::fs::read(&p).unwrap()))
        .collect();
    v.sort();
    v
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/img").join(name)).unwrap()
}

/// A PPM's pixels as RGBA.
fn ppm(d: &[u8]) -> (usize, usize, Vec<u8>) {
    let head: Vec<&[u8]> = d.splitn(4, |&b| b == b'\n' || b == b' ').collect();
    let num = |b: &[u8]| std::str::from_utf8(b).unwrap().parse::<usize>().unwrap();
    let (w, h) = (num(head[1]), num(head[2]));
    let body = &d[d.len() - w * h * if head[0] == b"P5" { 1 } else { 3 }..];
    let px: Vec<u8> = if head[0] == b"P5" {
        body.iter().flat_map(|&g| [g, g, g, 255]).collect()
    } else {
        body.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect()
    };
    (w, h, px)
}

/// The largest and the mean difference between two pictures' samples.
fn differ(a: &[u8], b: &[u8]) -> (u8, f64) {
    assert_eq!(a.len(), b.len());
    let max = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0);
    let sum: u64 = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as u64).sum();
    (max, sum as f64 / a.len() as f64)
}

/// A picture with edges, gradients, noise and (if asked) transparency.
fn picture(w: usize, h: usize, alpha: bool) -> crate::img::Image {
    let noise = sample(w * h, 21);
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let n = noise[y * w + x] / 16;
            let disc = (x as i32 - w as i32 / 2).pow(2) + (y as i32 - h as i32 / 2).pow(2) < (h as i32 / 3).pow(2);
            let (r, g, b) = if disc {
                (230, 40, 60)
            } else {
                ((x * 255 / w) as u8, (y * 255 / h) as u8, 255 - ((x + y) * 255 / (w + h)) as u8)
            };
            data.extend([
                r.saturating_add(n),
                g.saturating_add(n),
                b.saturating_sub(n),
                if alpha { (x * 255 / w) as u8 } else { 255 },
            ]);
        }
    }
    crate::img::Image { w, h, data }
}

#[test]
fn png_reads_every_kind_and_writes_what_it_reads() {
    use crate::img::*;
    let all = fixtures("png");
    assert_eq!(all.len(), 25);
    for (name, file) in &all {
        let im = decode(file).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!((im.w, im.h), (19, 13), "{name}");
        assert!(im.data == fixture(&format!("{name}.rgba")), "{name} decodes to other pixels");
        // And back through our own encoder, exactly.
        assert!(decode(&png::encode(&im).unwrap()).unwrap() == im, "{name} does not survive a round trip");
    }
    for alpha in [false, true] {
        let im = picture(200, 120, alpha);
        let file = png::encode(&im).unwrap();
        assert!(file.len() < im.data.len() / 2, "{} bytes", file.len());
        assert!(decode(&file).unwrap() == im);
        // Damage is an error, wherever it is.
        for cut in [0, 7, 20, 40, file.len() / 2, file.len() - 5] {
            assert!(decode(&file[..cut]).is_err(), "cut at {cut}");
        }
        let mut bad = file.clone();
        bad[file.len() / 2] ^= 0x55;
        assert!(decode(&bad).is_err());
    }
    assert_eq!(decode(b"a text file, which this does not read"), Err(Error::Unknown));
}

#[test]
fn the_dcts_are_dcts() {
    use crate::img::jpeg::*;
    let noise = sample(64, 77);
    let block: Vec<f64> = noise.iter().map(|&b| b as f64 - 128.0).collect();
    // The textbook forward transform, to hold the fast one to.
    let c = |k: usize| if k == 0 { (0.5f64).sqrt() } else { 1.0 };
    let mut want = [0f64; 64];
    for v in 0..8 {
        for u in 0..8 {
            let mut s = 0.0;
            for y in 0..8 {
                for x in 0..8 {
                    s += block[y * 8 + x]
                        * ((2 * x + 1) as f64 * u as f64 * std::f64::consts::PI / 16.0).cos()
                        * ((2 * y + 1) as f64 * v as f64 * std::f64::consts::PI / 16.0).cos();
                }
            }
            want[v * 8 + u] = 0.25 * c(u) * c(v) * s;
        }
    }
    let mut got = [0f32; 64];
    for i in 0..64 {
        got[i] = block[i] as f32;
    }
    fdct(&mut got);
    for i in 0..64 {
        let scaled = got[i] / (AAN[i / 8] * AAN[i % 8] * 8.0);
        assert!((scaled as f64 - want[i]).abs() < 0.01, "coefficient {i}: {scaled} for {}", want[i]);
    }
}

#[test]
fn jpeg_reads_what_libjpeg_wrote_as_libjpeg_reads_it() {
    use crate::img::*;
    let all = fixtures("jpg");
    assert_eq!(all.len(), 15);
    for (name, file) in &all {
        if name == "arithmetic" {
            assert_eq!(decode(file), Err(Error::Unsupported));
            continue;
        }
        let im = decode(file).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let (w, h, want) = ppm(&fixture(&format!("{name}.ppm")));
        assert_eq!((im.w, im.h), (w, h), "{name}");
        let (max, mean) = differ(&im.data, &want);
        // The two inverse DCTs round differently by a level here and there.
        // 4:1:1 is the exception: libjpeg repeats its colour samples where
        // this decoder blends between them.
        let (top, avg) = if name == "base411" { (80, 3.0) } else { (3, 0.3) };
        assert!(max <= top && mean < avg, "{name}: off by up to {max}, {mean:.3} on average");
        // Cut short, a file is an error or a picture, never a panic.
        for cut in (0..file.len()).step_by(7) {
            let _ = decode(&file[..cut]);
        }
        let mut x = 5u32;
        for _ in 0..300 {
            let mut bad = file.clone();
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            let at = x as usize % bad.len();
            bad[at] ^= 1 << (x >> 29);
            let _ = decode(&bad);
        }
    }
}

#[test]
fn jpeg_writes_what_it_can_read_back() {
    use crate::img::*;
    for (w, h) in [(160, 120), (53, 41), (1, 1), (17, 8)] {
        let im = picture(w, h, false);
        let mut last = 0;
        for (quality, floor) in [(30, 22.0), (75, 26.0), (95, 30.0)] {
            let file = jpeg::encode(&im, quality).unwrap();
            let back = decode(&file).unwrap();
            assert_eq!((back.w, back.h), (w, h));
            // Peak signal-to-noise ratio, in dB.
            let mse: f64 = im.data.iter().zip(&back.data).map(|(a, b)| (*a as f64 - *b as f64).powi(2)).sum::<f64>()
                / (w * h * 3) as f64;
            let psnr = 10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10();
            assert!(psnr > floor || w < 20, "{w}×{h} at quality {quality}: {psnr:.1} dB");
            assert!(file.len() > last || w < 20, "more quality is more bytes");
            last = file.len();
        }
    }
    // Transparent pixels go over white.
    let mut im = picture(32, 32, false);
    im.data.chunks_exact_mut(4).for_each(|p| p[3] = 0);
    let back = decode(&jpeg::encode(&im, 90).unwrap()).unwrap();
    assert!(back.data.chunks_exact(4).all(|p| p[0] > 250 && p[1] > 250 && p[2] > 250));
}

#[test]
fn a_jpeg_is_turned_as_its_exif_says() {
    use crate::img::*;
    // Left half dark, right half light, wider than tall.
    let mut im = Image::new(32, 16).unwrap();
    for (i, p) in im.data.chunks_exact_mut(4).enumerate() {
        let v = if i % 32 < 16 { 20 } else { 230 };
        p.copy_from_slice(&[v, v, v, 255]);
    }
    let file = jpeg::encode(&im, 90).unwrap();
    let with = |o: u8| {
        // An APP1 segment: a big-endian TIFF with one entry, tag 0x0112.
        let mut f = file[..2].to_vec();
        f.extend([0xff, 0xe1, 0, 34]);
        f.extend(b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
        f.extend([o, 0, 0, 0, 0, 0, 0]);
        f.extend(&file[2..]);
        decode(&f).unwrap()
    };
    let dark = |im: &Image, x: usize, y: usize| im.data[(y * im.w + x) * 4] < 128;
    let up = with(1);
    assert!((up.w, up.h) == (32, 16) && dark(&up, 2, 8) && !dark(&up, 29, 8));
    let m = with(2);
    assert!((m.w, m.h) == (32, 16) && !dark(&m, 2, 8) && dark(&m, 29, 8));
    let r = with(6);
    assert!((r.w, r.h) == (16, 32) && dark(&r, 8, 2) && !dark(&r, 8, 29), "a quarter turn clockwise");
    let l = with(8);
    assert!((l.w, l.h) == (16, 32) && !dark(&l, 8, 2) && dark(&l, 8, 29));
    let u = with(3);
    assert!((u.w, u.h) == (32, 16) && !dark(&u, 2, 8) && dark(&u, 29, 8));
}

#[test]
fn pictures_resize_turn_and_blur() {
    use crate::img::*;
    // One colour stays that colour at any size, opaque or not.
    for px in [[200, 100, 50, 255], [200, 100, 50, 128]] {
        let flat = Image { w: 40, h: 30, data: px.repeat(40 * 30) };
        for (w, h) in [(7, 5), (40, 30), (93, 71), (1, 1)] {
            let r = ops::resize(&flat, w, h).unwrap();
            assert_eq!((r.w, r.h, r.data.len()), (w, h, w * h * 4));
            assert!(
                r.data.chunks_exact(4).all(|p| p.iter().zip(&px).all(|(a, b)| a.abs_diff(*b) <= 1)),
                "{w}×{h} of {px:?}: {:?}",
                &r.data[..4]
            );
        }
        let b = ops::blur(flat.clone(), 3.0).unwrap();
        assert!(
            b.data.chunks_exact(4).all(|p| p.iter().zip(&px).all(|(a, b)| a.abs_diff(*b) <= 1)),
            "{:?}",
            &b.data[..4]
        );
    }
    // Halving a picture is close to averaging its pixels in fours.
    let im = picture(128, 96, false);
    let half = ops::resize(&im, 64, 48).unwrap();
    let mut boxed = Vec::new();
    for y in 0..48 {
        for x in 0..64 {
            for c in 0..4 {
                let at = |dx: usize, dy: usize| im.data[((2 * y + dy) * 128 + 2 * x + dx) * 4 + c] as u32;
                boxed.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
            }
        }
    }
    let (_, mean) = differ(&half.data, &boxed);
    assert!(mean < 3.0, "{mean}");
    // The same size is the same picture; growing and shrinking back is near it.
    assert!(ops::resize(&im, 128, 96).unwrap() == im);
    let there = ops::resize(&ops::resize(&im, 256, 192).unwrap(), 128, 96).unwrap();
    assert!(differ(&there.data, &im.data).1 < 2.0);
    // A transparent red pixel beside an opaque blue one does not turn it purple.
    let two = Image { w: 2, h: 1, data: vec![255, 0, 0, 0, 0, 0, 255, 255] };
    let one = ops::resize(&two, 1, 1).unwrap();
    assert!(one.data[0] < 8 && one.data[2] > 247, "{:?}", one.data);

    // Four quarter turns, two mirrors and two flips each come back to the start.
    let small = picture(7, 4, true);
    let mut t = small.clone();
    for _ in 0..4 {
        t = ops::rotate(t, 1).unwrap();
    }
    assert!(t == small);
    assert!(ops::mirror(ops::mirror(small.clone())) == small && ops::flip(ops::flip(small.clone())) == small);
    let q = ops::rotate(small.clone(), 1).unwrap();
    assert_eq!((q.w, q.h), (4, 7));
    // Clockwise: the top-left pixel goes to the top-right corner.
    assert_eq!(q.data[3 * 4..4 * 4], small.data[..4]);
    assert!(ops::rotate(ops::rotate(small.clone(), 1).unwrap(), 3).unwrap() == small);
    assert!(ops::rotate(small.clone(), 2).unwrap() == ops::flip(ops::mirror(small.clone())));
    let c = ops::crop(&small, 2, 1, 3, 2).unwrap();
    assert_eq!(c.data[..4], small.data[(7 + 2) * 4..(7 + 3) * 4]);
    assert_eq!(ops::crop(&small, 5, 0, 3, 1), Err(Error::Argument));

    // A blur keeps the picture's average and flattens it.
    let b = ops::blur(im.clone(), 4.0).unwrap();
    let avg = |d: &[u8]| d.iter().map(|&v| v as f64).sum::<f64>() / d.len() as f64;
    assert!((avg(&b.data) - avg(&im.data)).abs() < 1.0);
    let rough =
        |d: &[u8]| d.chunks_exact(12).map(|p| (p[0] as f64 - 2.0 * p[4] as f64 + p[8] as f64).abs()).sum::<f64>();
    assert!(rough(&b.data) < rough(&im.data) / 2.0);
    // A white line spreads into a bell with the width asked for.
    let mut dot = Image { w: 61, h: 61, data: [0, 0, 0, 255].repeat(61 * 61) };
    (0..61).for_each(|y| dot.data[(y * 61 + 30) * 4..][..3].fill(255));
    let d = ops::blur(dot, 5.0).unwrap();
    let (mut total, mut var) = (0.0, 0.0);
    for x in 0..61 {
        let col: f64 = (0..61).map(|y| d.data[(y * 61 + x) * 4] as f64).sum();
        total += col;
        var += col * (x as f64 - 30.0).powi(2);
    }
    let sigma = (var / total).sqrt();
    assert!((sigma - 5.0).abs() < 0.6, "sigma {sigma}");

    // Grey has equal channels; inverting twice and adjusting by nothing change nothing.
    let g = ops::adjust(im.clone(), 0.0, 0.0, -1.0);
    assert!(g.data.chunks_exact(4).all(|p| p[0] == p[1] && p[1] == p[2]));
    assert!(ops::invert(ops::invert(im.clone())) == im && ops::adjust(im.clone(), 0.0, 0.0, 0.0) == im);
    assert!(avg(&ops::adjust(im.clone(), 0.2, 0.0, 0.0).data) > avg(&im.data) + 20.0);
}

#[test]
fn img_is_a_battery_and_fresh_data_is_moved() {
    let page = |body: &str| {
        format!("state out: bytes? = none\nstate n = 0\naction a\n{body}\nbutton \"go\" press=a\nif out\n  image out.url()\ntext `${{n}}`\n")
    };
    let h = ok(&page("  let im = img.decode(net.bytes(\"a.jpg\")?)?\n  n = im.width * im.height\n  out = img.jpeg(img.resize(im, 800)?, 80)?"));
    // The bytes straight from `net` and the picture straight from `resize` are moved; so is `im`, at its last use.
    assert!(h.contains("W(\"IM\",[0,(await NET(\"GET\",\"a.jpg\",void 0,void 0,2))],[1])"));
    assert!(h.contains("W(\"IM\",[2,(await W(\"IM\",[3,$im,800],[1])),80],[1])"));
    assert!(h.contains("BU($out.v)") && h.contains("IM,IMW:\""));
    let bad = |body: &str| ids(&page(body));
    assert_eq!(bad("  out = img.png(img.decode(\"a.png\")?)?"), ["H067"]);
    assert_eq!(bad("  out = img.resize(img.decode(bytes(\"\"))?, 10)?"), ["H067"]);
    assert_eq!(bad("  let im = img.crop(img.decode(bytes(\"\"))?, 1, 2)?"), ["H064"]);
    assert_eq!(bad("  let im = img.grey(img.decode(bytes(\"\"))?)?"), ["H063"]);
    assert_eq!(bad("  let im = img.adjust(img.decode(bytes(\"\"))?, {brightnes: 1})?"), ["H063"]);
    assert_eq!(bad("  let im = img.decode(bytes(\"\"))"), ["H081"]);
    // `image` names the type.
    ok("state im: image? = none\naction a\n  im = img.decode(bytes(\"\"))?\nbutton \"go\" press=a\nif im\n  text `${im.width}`\n");
    // Other formats, deep pictures, colour, and what a file says of itself.
    let h = ok(&page("  let b = net.bytes(\"a.tif\")?\n  let said = img.info(b)?\n  n = said.width + said.exif.iso + (said.exif.lat ?? 0)\n  let im = img.decode(b, {deep: true, orient: false})?\n  n = (im.depth ?? 8) + (im.profile?.length ?? 0)\n  let fs = img.frames(b)?\n  n = fs[0].delay\n  out = img.tiff(img.convert(img.depth(im, 16)?, \"display-p3\")?, false)?\n  out = img.bmp(im)?"));
    assert!(h.contains("W(\"IM\",[16,$b])") && h.contains("W(\"IM\",[17,$b],[1])"), "{h}");
    assert!(h.contains("W(\"IM\",[0,$b,{\"deep\":true,\"orient\":false}])"), "{h}");
    assert!(
        h.contains("W(\"IM\",[14,(await W(\"IM\",[18,(await W(\"IM\",[19,$im,16])),\"display-p3\"],[1])),false],[1])"),
        "{h}"
    );
    assert_eq!(bad("  let im = img.decode(bytes(\"\"), {deeep: true})?"), ["H063"]);
    assert_eq!(bad("  let im = img.convert(img.decode(bytes(\"\"))?, 3)?"), ["H067"]);
    assert_eq!(bad("  let im = img.depth(img.decode(bytes(\"\"))?)?"), ["H064"]);
    assert_eq!(bad("  out = img.gif(img.decode(bytes(\"\"))?)?"), ["H063"]);
}

fn film(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/mp4").join(name)).unwrap()
}

/// The body of a file's `moov` box.
fn moov(file: &[u8]) -> &[u8] {
    let mut at = 0;
    while at + 8 <= file.len() {
        let n = u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        if &file[at + 4..at + 8] == b"moov" {
            return &file[at + 8..at + n];
        }
        at += n;
    }
    panic!("no moov");
}

#[test]
fn mp4_reads_the_index_ffprobe_reads() {
    use crate::mp4;
    for name in ["plain.mp4", "flat.mov", "turned.mp4", "silent.mp4", "hevc.mp4"] {
        let file = film(name);
        let tracks = mp4::read(moov(&file)).unwrap();
        // ffprobe's packets: track, offset, size, decode time, show time, duration, key.
        let list = String::from_utf8(film(&name.replace(".mp4", ".txt").replace(".mov", ".txt"))).unwrap();
        let mut want: Vec<Vec<i64>> =
            list.lines().map(|l| l.split(' ').map(|v| v.parse().unwrap()).collect()).collect();
        let mut got: Vec<Vec<i64>> = Vec::new();
        for (i, t) in tracks.iter().enumerate() {
            for s in &t.samples {
                let dts = s.dts as i64 - t.start;
                got.push(vec![
                    i as i64,
                    s.offset as i64,
                    s.size as i64,
                    dts,
                    dts + s.shift as i64,
                    s.duration as i64,
                    s.key as i64,
                ]);
            }
        }
        want.sort_by_key(|p| p[1]);
        got.sort_by_key(|p| p[1]);
        assert_eq!(got.len(), want.len(), "{name}");
        for (g, w) in got.iter().zip(&want) {
            assert_eq!(g, w, "{name}");
        }
    }
    let plain = mp4::read(moov(&film("plain.mp4"))).unwrap();
    assert!(plain[0].video && plain[0].size == (160, 120) && plain[0].rotation == 0);
    assert!(plain[0].codec.starts_with("avc1.") && plain[0].codec.len() == 11, "{}", plain[0].codec);
    assert_eq!(plain[0].config[0], 1);
    assert_eq!((plain[1].codec.as_str(), plain[1].size, plain[1].config[0] >> 3), ("mp4a.40.2", (48000, 2), 2));
    let flat = mp4::read(moov(&film("flat.mov"))).unwrap();
    assert_eq!((flat[1].codec.as_str(), flat[1].size), ("mp4a.40.2", (44100, 1)));
    // ffmpeg counts a turn anticlockwise: its 90 is 270 clockwise.
    assert_eq!(mp4::read(moov(&film("turned.mp4"))).unwrap()[0].rotation, 270);
    // x265's Main profile, as WebCodecs spells it.
    let hevc = mp4::read(moov(&film("hevc.mp4"))).unwrap();
    assert!(hevc[0].codec.starts_with("hvc1.1.6.L") && !hevc[0].config.is_empty(), "{}", hevc[0].codec);
    // Audio that is not AAC is named and its samples are not listed.
    let pcm = mp4::read(moov(&film("pcm.mov"))).unwrap();
    assert!(!pcm[1].video && pcm[1].samples.is_empty() && pcm[1].size == (8000, 1), "{:?}", pcm[1]);
    // A fragmented file's index has no samples in it.
    assert_eq!(mp4::read(moov(&film("pieces.mp4"))).unwrap_err(), mp4::Error::Empty);
    // Cut short or scrambled, it is an error and never a panic.
    let whole = moov(&film("plain.mp4")).to_vec();
    for n in (0..whole.len()).step_by(7) {
        let _ = mp4::read(&whole[..n]);
        let mut bad = whole.clone();
        bad[n] ^= 0x5a;
        let _ = mp4::index(&bad);
    }
}

#[test]
fn mp4_writes_a_file_it_reads_back() {
    use crate::mp4;
    let file = film("flat.mov");
    let tracks = mp4::read(moov(&file)).unwrap();
    let outs: Vec<mp4::Out> = tracks
        .iter()
        .map(|t| mp4::Out {
            video: t.video,
            timescale: t.timescale,
            size: t.size,
            start: t.start as u32,
            config: &t.config,
            samples: t.samples.iter().map(|s| (s.size, s.duration, s.key)).collect(),
        })
        .collect();
    let (mut out, runs) = mp4::write(&outs).unwrap();
    assert!(runs.len() > 4, "the tracks are interleaved: {runs:?}");
    let mut next = vec![0; tracks.len()];
    for (t, n) in &runs {
        for _ in 0..*n {
            let s = &tracks[*t as usize].samples[next[*t as usize]];
            out.extend(&file[s.offset as usize..][..s.size as usize]);
            next[*t as usize] += 1;
        }
    }
    let back = mp4::read(moov(&out)).unwrap();
    assert_eq!(back.len(), tracks.len());
    for (b, t) in back.iter().zip(&tracks) {
        assert_eq!(
            (b.video, b.timescale, b.size, b.start, &b.codec, &b.config),
            (t.video, t.timescale, t.size, t.start, &t.codec, &t.config)
        );
        assert_eq!(b.samples.len(), t.samples.len());
        for (x, y) in b.samples.iter().zip(&t.samples) {
            assert_eq!((x.size, x.dts, x.duration, x.key), (y.size, y.dts, y.duration, y.key));
            assert_eq!(out[x.offset as usize..][..x.size as usize], file[y.offset as usize..][..y.size as usize]);
        }
    }
    // For other software to judge (tests/fixtures/make-mp4.sh says how).
    std::fs::write(std::env::temp_dir().join("mote-remux.mp4"), &out).unwrap();

    // The same through the flat form the page uses.
    let mut spec: Vec<u8> = Vec::new();
    spec.extend((outs.len() as u32).to_le_bytes());
    for t in &outs {
        for v in [2 - t.video as u32, t.timescale, t.size.0, t.size.1, t.start, t.config.len() as u32] {
            spec.extend(v.to_le_bytes());
        }
        spec.extend(t.config);
        spec.extend((t.samples.len() as u32).to_le_bytes());
        for s in &t.samples {
            for v in [s.0, s.1, s.2 as u32] {
                spec.extend(v.to_le_bytes());
            }
        }
    }
    let flat = mp4::plan(&spec).unwrap();
    let n = u32::from_le_bytes(flat[..4].try_into().unwrap()) as usize;
    assert_eq!(out[..n], flat[4..4 + n]);
    assert_eq!(u32::from_le_bytes(flat[4 + n..8 + n].try_into().unwrap()) as usize, runs.len());
    for cut in 0..spec.len() {
        assert!(mp4::plan(&spec[..cut]).is_err());
    }
}

#[test]
fn vid_is_typed_a_reel_writes_its_time_back_and_a_pointer_says_where() {
    let page = "shape Clip\n  src: video\n  from: number\n  to: number\nstate clips: Clip[] = []\nstate t = 0\nstate on = false\n\
action add(b: bytes)\n  let v = vid.open(b)?\n  clips.push({src: v, from: 0, to: v.duration})\n\
action grab(p: {x: number, y: number})\n  t = p.x / 10\n";
    let js = ok(&format!(
        "{page}reel clips=clips at=t playing=on\nview pointerdown=grab pointermove=grab\n  text `${{vid.progress}}`\n"
    ));
    // The reel reads all three and can write the time and the flag.
    assert!(js.contains("RL(") && js.contains("v=>{$t.v=v") && js.contains("v=>{$on.v=v"), "{js}");
    assert!(js.contains("await VO($b)") && js.contains("VP.v") && js.contains("MPW:"));
    // Following the pointer keeps it; each event says where it is.
    assert!(js.contains(",1,d=>{$grab(d);},d=>{$grab(d);});") && js.contains("setPointerCapture("), "{js}");
    assert_eq!(ids(&format!("{page}reel at=t\n")), ["H049"]);
    assert_eq!(ids(&format!("{page}reel clips=t\n")), ["H067"]);
    assert_eq!(ids(&format!("{page}action a(b: bytes)\n  let v = vid.open(b)?\n  let p = vid.frame(v)?\n")), ["H064"]);
    assert_eq!(ids(&format!("{page}action a(b: bytes)\n  let v = vid.play(b)?\n")), ["H063"]);
    assert_eq!(ids(&format!("{page}action a(p: string)\n  t = 1\nview pointerdown=a\n")), ["H067"]);
    // Dropped files come one at a time, as a name and bytes.
    let js = ok(&format!(
        "{page}action got(f: {{name: string, data: bytes}})\n  t = f.data.length\nview drop=got\n  text `${{t}}`\n"
    ));
    assert!(js.contains("DR(") && js.contains("d=>{"), "{js}");
    assert_eq!(ids(&format!("{page}action a(n: number)\n  t = n\nview drop=a\n")), ["H067"]);
    // Layers go over the clips; a clip may be sped, pitched, faded and placed.
    let film = "shape L\n  at: number\n  len: number\n  text: string?\n  image: image?\n  scale: number?\nstate ls: L[] = []\n";
    let js = ok(&format!("{page}{film}reel clips=clips layers=ls at=t playing=on\naction out\n  let b = vid.export(clips.map(c => ({{...c, speed: 2, pitch: -3, fadeIn: 1, end: {{scale: 2}}}})), {{layers: ls}})?\n  t = b.length\n"));
    assert!(js.contains(",()=>$ls.v,0,0,0)") && js.contains("AU,AUW:"), "{js}");
    // A film is more than a row: tracks, ways in, keys, a grade; sounds with a speed and a side;
    // a reel says how loud it is and may be told its frame's shape.
    let more = "state heard = {peak: [0, 0], rms: [0, 0]}\nstate size = {width: 640, height: 360}\n\
reel clips=clips at=t levels=heard frame=size\ntext `${vid.levels.peak[0]}`\n\
action out(v: video, s: sound)\n  let b = vid.export([{src: v, from: 0, to: 1}, {src: v, from: 1, to: 2, at: 0.5, track: 1, \
dissolve: 0.2, wipe: \"iris\", reverse: true, hold: false, blend: \"screen\", mirror: true, pan: -1, bus: 1, crop: {left: 0.1, round: 0.2}, \
grade: {gain: [1, 1, 1], matrix: [1], curve: {all: [0, 1]}, lut: {size: 2, data: [0]}}, \
keys: [{at: 0.5, opacity: 0, crop: {left: 0.5}, volume: 0, ease: \"linear\"}], end: {x: 1, ease: \"out\"}}], \
{sounds: [{src: s, at: 0, speed: 2, pitch: 3, pan: 1, reverse: true, bus: 2, keys: [{at: 1, volume: 0}]}], \
layers: [{at: 0, len: 1, track: 0, grade: {lift: [0, 0, 0]}}]})?\n  t = b.length\n";
    let js = ok(&format!("{page}{more}"));
    assert!(js.contains(",v=>{$heard.v=v;},()=>$size.v)") && js.contains("VLV.v"), "{js}");
    assert_eq!(ids(&format!("{page}reel clips=clips levels=(clips.length)\n")), ["H067"]);
    let wrong = "action out(v: video)\n  let b = vid.export([{src: v, from: 0, to: 1, wipe: 2}])?\n";
    assert_eq!(ids(&format!("{page}{wrong}")), ["H067"]);
    let wrong = "action out(v: video)\n  let b = vid.export([{src: v, from: 0, to: 1, keys: [{opacity: 0}]}])?\n";
    assert_eq!(ids(&format!("{page}{wrong}")), ["H067"]);
    assert_eq!(ids(&format!("{page}reel clips=clips layers=clips at=t\n")), ["H067"]);
    assert_eq!(
        ids(&format!(
            "{page}action out(v: video)\n  let b = vid.export([{{src: v, from: 0, to: 1, speed: \"fast\"}}])?\n"
        )),
        ["H067"]
    );
    // The wheel says where the pointer is, how big the element is, and how far it turned.
    let js = ok(&format!("{page}action spin(p: {{x: number, width: number, dy: number, pinch: bool}})\n  t = p.dy / p.width\nview wheel=spin\n  text `${{t}}`\n"));
    assert!(js.contains("$spin(WH(e))") && js.contains("preventDefault"), "{js}");
    // The app can be dark whatever the system says.
    assert!(
        ok("app \"X\" scheme=dark\nstate n = 0\ntext `${n}`\n").contains(":root[data-scheme=dark]{color-scheme:dark}")
    );
}

/// The worker calls in a page's JavaScript, each up to its closing bracket.
fn worker_calls(js: &str) -> Vec<String> {
    js.match_indices("W(\"").map(|(i, _)| js[i..].split(")").next().unwrap().to_string()).collect()
}

#[test]
fn a_name_is_moved_at_its_last_use_and_copied_before() {
    let page = |body: &str| {
        ok(&format!("state out: bytes? = none\nstate keep: image? = none\nstate n = 3\n{body}text `${{n}}`\n"))
    };
    // Used again afterwards: copied, then moved at the last use.
    let js = page(
        "action go(b: bytes)\n  let a = img.decode(b)?\n  let g = img.gray(a)?\n  n = g.width\n  out = img.png(a)?\n",
    );
    assert_eq!(worker_calls(&js), ["W(\"IM\",[0,$b]", "W(\"IM\",[9,$a]", "W(\"IM\",[1,$a],[1]"]);
    // Given a new value by the very call it is passed to: moved each time.
    let js = page("action go(b: bytes)\n  let a = img.decode(b)?\n  while n > 0\n    a = img.blur(a, 1)?\n    n -= 1\n  out = img.png(a)?\n");
    assert_eq!(worker_calls(&js)[1..], ["W(\"IM\",[8,$a,1],[1]", "W(\"IM\",[1,$a],[1]"]);
    // Read again on the next turn of a loop: copied.
    let js = page("action go(b: bytes)\n  let a = img.decode(b)?\n  while n > 0\n    out = img.png(a)?\n    n -= 1\n");
    assert_eq!(worker_calls(&js)[1..], ["W(\"IM\",[1,$a]"]);
    // Made on each turn, and done with on that turn: moved.
    let js = page("action go(bs: bytes[])\n  for b in bs\n    let a = img.decode(b)?\n    out = img.png(a)?\n");
    assert_eq!(worker_calls(&js)[1..], ["W(\"IM\",[1,$a],[1]"]);
    // Kept somewhere, so something else holds it: copied, though it is the last use.
    let js = page("action go(b: bytes)\n  let a = img.decode(b)?\n  keep = a\n  out = img.png(a)?\n");
    assert_eq!(worker_calls(&js)[1..], ["W(\"IM\",[1,$a]"]);
    // Not new to begin with (a parameter, or another name for one): copied.
    let js = page("action go(p: image)\n  let a = p\n  out = img.png(a)?\n");
    assert_eq!(worker_calls(&js), ["W(\"IM\",[1,$a]"]);
    // Read in the same breath as it is passed: copied, to be sure of the order.
    let js = page(
        "action go(b: bytes)\n  let a = img.decode(b)?\n  let s = img.resize(a, a.width / 2)?\n  out = img.png(s)?\n",
    );
    assert_eq!(worker_calls(&js)[1..], ["W(\"IM\",[3,$a,($a.width/2", "W(\"IM\",[1,$s],[1]"]);
    // Asked its size first, then passed: moved.
    let js = page("action go(b: bytes)\n  let a = img.decode(b)?\n  n = a.width\n  out = img.png(a)?\n");
    assert_eq!(worker_calls(&js)[1..], ["W(\"IM\",[1,$a],[1]"]);
    // One branch reads it later, the other does not.
    let js = page("action go(b: bytes)\n  let a = img.decode(b)?\n  if n > 1\n    out = img.png(a)?\n  else\n    let g = img.gray(a)?\n    out = img.jpeg(a)?\n    n = g.width\n");
    assert_eq!(worker_calls(&js)[1..], ["W(\"IM\",[1,$a],[1]", "W(\"IM\",[9,$a]", "W(\"IM\",[2,$a],[1]"]);
    // A fn of the page's own that runs in a worker takes what is moved to it too.
    let js = page("fn sum(b: bytes): number\n  let t = 0\n  for x in b\n    t += x\n  return t\naction go(u: string)\n  let b = net.bytes(u)?\n  n = sum(b)\n");
    assert_eq!(worker_calls(&js), ["W(\"$sum\",[$b],[0]"]);
}

/// A sine of `hz` for `seconds`, on two channels a quarter turn apart.
fn tone(hz: f64, seconds: f64) -> Vec<Vec<f32>> {
    let n = (48000.0 * seconds) as usize;
    let wave = |shift: f64| {
        (0..n).map(|i| (0.5 * (i as f64 * hz * std::f64::consts::TAU / 48000.0 + shift).sin()) as f32).collect()
    };
    vec![wave(0.0), wave(1.5)]
}

/// The pitch of a channel, from how often it crosses zero going up, and its
/// loudness (root mean square), over the middle half.
fn pitch_and_level(c: &[f32]) -> (f64, f64) {
    let c = &c[c.len() / 4..c.len() * 3 / 4];
    let ups = c.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
    let rms = (c.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / c.len() as f64).sqrt();
    (ups as f64 * 48000.0 / c.len() as f64, rms)
}

#[test]
fn sound_is_stretched_and_shifted() {
    use crate::aud;
    let a = tone(440.0, 2.0);
    let level = pitch_and_level(&a[0]).1;
    let near = |got: f64, want: f64, within: f64| (got - want).abs() <= want * within;
    // Longer or shorter, the pitch and the loudness stay.
    for factor in [0.5, 0.8, 1.25, 2.0] {
        let b = aud::stretch(&a, factor);
        assert_eq!(b.len(), 2);
        assert!(near(b[0].len() as f64, 96000.0 * factor, 0.001), "{factor}: {}", b[0].len());
        for c in &b {
            let (hz, rms) = pitch_and_level(c);
            assert!(near(hz, 440.0, 0.01) && near(rms, level, 0.08), "{factor}: {hz} Hz at {rms}, from {level}");
        }
    }
    // Faster is higher and shorter.
    let b = aud::resample(&a, 1.5);
    assert!(near(b[0].len() as f64, 64000.0, 0.001) && near(pitch_and_level(&b[0]).0, 660.0, 0.01));
    // An octave up and a fifth down at the same length; the same pitch at twice the pace.
    for (pitch, speed) in [(2.0, 1.0), (2f64.powf(-7.0 / 12.0), 1.0), (1.0, 2.0), (1.5, 0.5)] {
        let b = aud::process(&a, pitch / speed, pitch);
        let (hz, rms) = pitch_and_level(&b[1]);
        assert!(near(b[0].len() as f64, 96000.0 / speed, 0.002), "{pitch} {speed}: {}", b[0].len());
        assert!(near(hz, 440.0 * pitch, 0.012) && near(rms, level, 0.1), "{pitch} {speed}: {hz} Hz at {rms}");
    }
    // What would fold back when played faster is filtered out first: 15 kHz
    // an octave up has nowhere to go.
    let high = aud::resample(&tone(15000.0, 0.5), 2.0);
    assert!(pitch_and_level(&high[0]).1 < 0.01, "{}", pitch_and_level(&high[0]).1);
    // Nothing, and next to nothing, come back as they are.
    assert_eq!(aud::process(&[vec![], vec![]], 2.0, 1.5), vec![Vec::<f32>::new(), Vec::new()]);
    assert_eq!(aud::stretch(&[vec![0.25; 100]], 2.0)[0].len(), 100);
    // Speech-like sound (noise with a beat) keeps its beat: stretched to
    // double, the bursts are twice as far apart.
    let mut seed = 7u32;
    let noise: Vec<f32> = (0..96000)
        .map(|i| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            if i % 12000 < 2400 {
                (seed >> 16) as f32 / 65536.0 - 0.5
            } else {
                0.0
            }
        })
        .collect();
    let b = aud::stretch(&[noise], 2.0);
    let loud = |c: &[f32], at: usize| c[at..at + 1200].iter().map(|v| v.abs()).sum::<f32>() / 1200.0;
    assert!(
        loud(&b[0], 24000 + 600) > 0.1 && loud(&b[0], 48000 + 600) > 0.1 && loud(&b[0], 12000) < 0.02,
        "{} {} {}",
        loud(&b[0], 24600),
        loud(&b[0], 48600),
        loud(&b[0], 12000)
    );
}

#[test]
fn widths_schemes_icons_and_the_kit_come_built_in() {
    // A line of styles for a width or a scheme; no JavaScript is needed for either.
    let h = ok("row gap=8\n  phone gap=2\n  dark background=#111111\n  text \"x\"\n");
    assert!(h.contains("@media(max-width:639px){") && !h.contains("<script"), "{h}");
    assert!(
        h.contains("@media(prefers-color-scheme:dark){:root:not([data-scheme=light]) .")
            && h.contains(":root[data-scheme=dark] .")
    );
    // The window's width class and scheme as values; `scheme` tells it one, and the head restores it.
    let h = ok("state n = 0\nbutton \"d\" press={scheme(screen.dark ? \"light\" : \"dark\")}\nif screen.phone\n  text `${n} ${screen.width}`\n");
    assert!(
        h.contains("SCH((SC.dark?") && h.contains("SC.phone") && h.contains("localStorage.getItem(\"mote:scheme\")"),
        "{h}"
    );
    assert_eq!(ids("text `${screen.tall}`\n"), ["H063"]);
    assert_eq!(ids("state n = 0\nbutton \"d\" press={scheme(\"sepia\")}\ntext `${n}`\n"), ["H064"]);
    assert!(ok("app \"X\" scheme=dark\ntext \"x\"\n").contains("<html lang=en data-scheme=dark>"));

    // An icon is its drawing, in a page that needs no JavaScript for it; only the one named is there.
    let h = ok("icon \"camera\" size=20 color=dim\n");
    assert!(
        h.contains("<svg") && h.contains("width=\"20\"") && h.contains("M13.997 4a2") && !h.contains("<script"),
        "{h}"
    );
    assert!(h.len() < 1200, "{}", h.len());
    let slip = compile_str("icon \"camra\"\n").err().unwrap();
    assert_eq!((slip[0].id, slip[0].fix.as_deref()), ("H045", Some("there is: camera, car")));
    // (A name that is a value: tests_lang_page_kit.rs.)
    assert_eq!(ids("icon\n"), ["H045"]);
    assert_eq!(ids("state n = \"x\"\ntext asset(n)\n"), ["H092"]);

    // A kit component is there for the naming, and only it (and what it uses) ships.
    let h = ok("state on = false\nstate n = 0\naction go\n  n += 1\nButton \"Go\" press=go id=\"b\" width=100%\nSwitch on=on\ntext `${n}`\n");
    assert!(
        h.contains("function $Button(p)")
            && h.contains("function $Switch(p)")
            && !h.contains("$Dialog")
            && !h.contains("$Card"),
        "{h}"
    );
    // An event's name is a handler; what can be written comes with a way to write it;
    // what is not a prop goes on the first element, styles first among equals.
    assert!(h.contains("press:()=>v=>{$go(v);}") && h.contains("on$:v=>{$on.v=v;}"), "{h}");
    assert!(
        h.contains("n.setAttribute(\"id\",\"b\")")
            && h.contains("n.style.setProperty(\"width\",\"100%\",\"important\")"),
        "{h}"
    );
    // The page's own component of the same name is used instead.
    let h = ok("component Button(label: string)\n  text label\nButton label=\"mine\"\n");
    assert!(h.contains("mine") && !h.contains("inline-flex"), "{h}");
    // A kit component does not see the page's names: `line` and `tab` here are the kit's own words.
    let h = ok("state line = 3\nstate tab = \"A\"\nTabs value=tab options=[\"A\", \"B\"]\nSeparator\ntext `${line}`\n");
    assert!(h.contains("\"role\":\"tab\"") && h.contains("var(--line)"), "{h}");
    // A dialog that opens is shown over the page, and tells the page when it closes.
    let h = ok("state open = false\nbutton \"o\" press={open = true}\ndialog open=open\n  text \"hi\"\n");
    assert!(
        h.contains("DG(")
            && h.contains(",()=>{$open.v=false;})")
            && h.contains("DGC(")
            && h.contains("dialog::backdrop"),
        "{h}"
    );
}

fn scan_fixture(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/scan").join(name)).unwrap()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

#[test]
fn qr_grids_read_as_another_library_wrote_them() {
    use crate::scan::qr;
    // A hundred vectors made by another QR library: every version, the four
    // levels in turn.
    let all = String::from_utf8(scan_fixture("qr.txt")).unwrap();
    let mut seed = 99u32;
    let mut rand = |n: usize| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as usize % n
    };
    assert_eq!(all.lines().count(), 100);
    for line in all.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let size: usize = f[0].parse().unwrap();
        let mut grid = Vec::new();
        for row in f[1].split(',') {
            let bytes = unhex(row);
            grid.extend((0..size).map(|x| bytes[x / 8] >> (7 - x % 8) & 1));
        }
        let want = String::from_utf8(unhex(f[2])).unwrap();
        assert!(matches!(qr::decode_grid(&grid, size), Ok(t) if t == want), "size {size}");
        // Mirrored, it still reads.
        let mirror: Vec<u8> = (0..size * size).map(|i| grid[i % size * size + i / size]).collect();
        assert!(matches!(qr::decode_grid(&mirror, size), Ok(t) if t == want), "size {size}, mirrored");
        // A few modules wrong are put right by the check codewords.
        let mut hurt = grid.clone();
        for _ in 0..(size * size / 150).max(2) {
            let i = rand(size * size);
            let (x, y) = (i % size, i / size);
            // (Away from the corners and edges that say how to read the rest.)
            if x > 9 && y > 9 && x < size - 9 && y < size - 9 {
                hurt[i] ^= 1;
            }
        }
        assert!(matches!(qr::decode_grid(&hurt, size), Ok(t) if t == want), "size {size}, damaged");
    }
    // Too much damage is an error, not a wrong answer; nonsense is not a panic.
    let mut block = vec![1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10, 0, 0, 0, 0, 0, 0];
    assert!(!qr::rs_correct(&mut block, 6) || block[..10] != [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    for size in [0, 20, 21, 25, 177, 181] {
        let _ = qr::decode_grid(&vec![1u8; size * size], size);
        let _ = qr::decode_grid(&(0..size * size).map(|_| rand(2) as u8).collect::<Vec<u8>>(), size);
    }
}

#[test]
fn codes_are_found_in_pictures() {
    use crate::scan;
    let list = String::from_utf8(scan_fixture("expect.txt")).unwrap();
    for line in list.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let im = crate::img::decode(&scan_fixture(f[0])).unwrap();
        let found = scan::scan(&im.data, im.w, im.h);
        assert_eq!(
            found,
            [scan::Code {
                format: match f[1] {
                    "qr_code" => "qr_code",
                    "ean_13" => "ean_13",
                    "ean_8" => "ean_8",
                    "code_128" => "code_128",
                    "code_39" => "code_39",
                    _ => "itf",
                },
                text: f[2].to_string()
            }],
            "{}",
            f[0]
        );
        // Upside down it is the same code.
        let mut flipped = im.data.clone();
        flipped.chunks_exact_mut(4).rev().zip(im.data.chunks_exact(4)).for_each(|(a, b)| a.copy_from_slice(b));
        assert_eq!(
            scan::scan(&flipped, im.w, im.h).first().map(|c| c.text.as_str()),
            Some(f[2]),
            "{} upside down",
            f[0]
        );
    }
    // Nothing is found where there is nothing, and noise is not a panic.
    assert!(scan::scan(&vec![255u8; 200 * 100 * 4], 200, 100).is_empty());
    let mut seed = 3u32;
    let noise: Vec<u8> = (0..300 * 200 * 4)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        })
        .collect();
    assert!(scan::scan(&noise, 300, 200).is_empty());
    assert!(scan::scan(&noise[..40], 0, 10).is_empty());
}

#[test]
fn floating_things_cameras_and_codes_compile() {
    // A popover and a tip are tied to the element they are written under; a toast is a call.
    let h = ok("state n = 0\nbutton \"Open\"\n  popover placement=\"right-start\" open=(n > 0)\n    text `${n}`\n  tip \"Opens it\"\nbutton \"t\" press={toast(\"Saved\", \"All of it.\")}\n");
    assert!(
        h.contains("PO(_")
            && h.contains(",0);")
            && h.contains(",1);")
            && h.contains("PS(_")
            && h.contains("TS(\"Saved\",\"All of it.\")"),
        "{h}"
    );
    assert!(h.contains("position-area:right span-bottom") && h.contains("margin:0 6px"), "{h}");
    assert_eq!(ids("button \"x\"\n  popover placement=\"under\"\n    text \"y\"\n"), ["H041"]);
    assert_eq!(ids("state n = 0\nbutton \"t\" press={toast(n)}\n"), ["H067"]);
    // A camera hands its handler each code it sees; a picture is read for codes, in a worker or by the browser.
    let h = ok("state live = true\nstate got = \"\"\naction found(c: {format: string, text: string})\n  got = c.text\naction snap\n  let cs = scan.read(cam.shot()?, {native: false})?\n  got = cs.map(c => c.format).join()\ncamera on=live facing=\"front\" scan=found\ntext (cam.error ?? got)\nbutton \"s\" press=snap\n");
    assert!(
        h.contains("()=>$live.v,v=>{$live.v=v;},\"front\",c=>{$found(c);},SR)")
            && h.contains("SR((await CSH()),{\"native\":false})")
            && h.contains("cme.v")
            && h.contains("SN,SNW:"),
        "{h}"
    );
    assert_eq!(ids("state live = 3\ncamera on=live\n"), ["H067"]);
    assert_eq!(ids("action a(t: string)\n  log(t)\ncamera scan=a\n"), ["H067"]);
    assert_eq!(ids("action a\n  let cs = scan.read(\"x\")?\nbutton \"b\" press=a\n"), ["H067"]);
    assert_eq!(ids("action a\n  let cs = scan.find(\"x\")?\nbutton \"b\" press=a\n"), ["H063"]);
}

#[test]
fn glass_and_notifications_compile() {
    // Glass is CSS that needs no script, and a call that bends the rim where the browser can.
    let h = ok("row glass padding=8\n  text \"x\"\ncolumn glass=24 background=#ffffff22\n  text \"y\"\n");
    assert!(
        h.contains("backdrop-filter:blur(14px) saturate(1.7)")
            && h.contains("backdrop-filter:blur(24px) saturate(1.7)"),
        "{h}"
    );
    assert!(h.contains(",14);") && h.contains(",24);") && h.contains("background:#ffffff22"), "{h}");
    assert_eq!(ids("state n = 3\nrow glass=n\n  text `${n}`\n"), ["H041"]);
    // A child follows the state of an element above it: `group`, and `in hover …` (named: `in card hover …`).
    let h = ok("row group\n  text \"x\" opacity=0\n    in hover opacity=1\n    in focus opacity=1\ncolumn group=\"card\"\n  text \"y\"\n    in card hover color=accent\n");
    assert!(
        h.contains(".hg:hover ._")
            && h.contains(".hg:focus-within ._")
            && h.contains(".hg-card:hover ._")
            && h.contains("class=\"")
            && h.contains("hg-card"),
        "{h}"
    );
    // Asking, showing, subscribing: each can fail, and waits.
    let h = ok("state said = \"\"\naction go\n  if notify.ask()?\n    notify.show(\"Hi\", \"there\")?\n  let s = push.subscribe(\"key\")?\n  said = JSON.stringify(s)\nbutton \"go\" press=go\ntext said\n");
    assert!(
        h.contains("(await NTA())")
            && h.contains("(await NTS(\"Hi\",\"there\"))")
            && h.contains("(await PSH(\"key\"))"),
        "{h}"
    );
    assert_eq!(ids("action go\n  notify.shout(\"x\")?\nbutton \"go\" press=go\n"), ["H063"]);
    // Sending is the back end's: in the page it is refused (and it takes who and what).
    assert_eq!(ids("action go\n  notify.send(\"x\")?\nbutton \"go\" press=go\n"), ["H064", "H097"]);
}

#[test]
fn sheets_are_painted_on_and_a_canvas_shows_them() {
    let page = "shape L\n  sheet: sheet\n  opacity: number\nstate ls: L[] = []\nstate c = \"#ff0000\"\n";
    let h = ok(&format!("{page}action go(p: {{x: number, y: number}})\n  let s = paint.new(40, 30, \"#ffffff\")\n  paint.line(s, 0, 0, p.x, p.y, {{color: c, size: 4, soft: 0.5}})\n  paint.put(s, img.fill(paint.image(s), 1, 2, c, 16)?)\n  ls.push({{sheet: s, opacity: 1}})\n  c = paint.color(ls, 1, 1)\ncanvas layers=ls width=40 height=30 pointerdown=go\n"));
    assert!(h.contains("PV(_") && h.contains("()=>$ls.v,()=>40,()=>30)"), "{h}");
    // The pixels read off a sheet are new, so they are moved to the worker that fills them.
    assert!(h.contains("PAP($s,(await W(\"IM\",[13,PAI($s),1,2,$c.v,16],[1])))"), "{h}");
    assert!(h.contains("PAN(40,30,\"#ffffff\")") && h.contains("PAK($ls.v,1,1)"), "{h}");
    assert_eq!(ids(&format!("{page}canvas layers=c width=4 height=4\n")), ["H067"]);
    assert_eq!(ids(&format!("{page}action a\n  let s = paint.new(4)\n")), ["H064"]);
    assert_eq!(ids(&format!("{page}action a\n  let s = paint.rect(4, 4)\n")), ["H063"]);
    // Outlines, a sheet drawn on a sheet, a dab that is a picture, words measured; layers with a mask and a clip.
    let h = ok(&format!("{page}state m = \"\"\naction go\n  let s = paint.new(40, 30)\n  let tip = paint.new(8, 8, c)\n  paint.path(s, [[0, 0], [9, 0], [0, 9]], {{color: c, fill: true, rule: \"evenodd\"}})\n  paint.draw(s, tip, 4, 4, {{turn: 45, blend: \"destination-in\", from: {{x: 0, y: 0, width: 4, height: 4}}}})\n  paint.draw(s, [{{sheet: tip, mask: s, clip: true, filter: \"blur(2px)\", turn: 10}}, {{filter: \"invert(1)\"}}])\n  paint.stamp(s, tip, 5, 5, {{size: 12, round: 0.5}})\n  paint.line(s, 0, 0, 9, 9, {{tip, spacing: 1.5, follow: true}})\n  paint.text(s, \"a\", 0, 0, {{italic: true, align: \"right\", spacing: 2}})\n  m = `${{paint.measure(\"words\", {{size: 12, italic: true}}).ascent}}`\nbutton \"go\" press=go\n"));
    assert!(
        h.contains("PAPA($s,")
            && h.contains("PADR($s,$tip,4,4,")
            && h.contains("PAST($s,$tip,5,5,")
            && h.contains("PAM(\"words\","),
        "{h}"
    );
    assert_eq!(
        ids(&format!("{page}action a\n  let s = paint.new(4, 4)\n  paint.path(s, [[0, 0]], {{colour: c}})\n")),
        ["H063"]
    );
}

#[test]
fn what_gl_drew_is_read_back_and_a_pen_need_not_be_on_the_page() {
    let fs = "\"out vec4 o; void main(){ o = vec4(1.0); }\"";
    let h = ok(&format!("state n = 0\naction go\n  let g = gl.pen(8, 8)\n  gl.clear(g, \"#ff0000ff\")\n  let p = gl.image(g, {{x: 0, y: 0, width: 4, height: 4}})\n  let f = gl.floats(g)\n  n = f.data[0] + p.width\n  let b = img.png(gl.filter(p, {fs}, {{gain: 2}}))?\n  n = b.length\nbutton \"go\" press=go\n"));
    // (`pen` ships short in the runtime's file, so the call is under another name.)
    assert!(h.contains("GLW.away(8,8)") && h.contains("GLW.image($g,") && h.contains("GLW.floats($g)"), "{h}");
    // What a shader made is new, so it is moved to the worker that encodes it.
    assert!(h.contains("GLW.filter($p,") && h.contains("],[1])"), "{h}");
    assert_eq!(ids("action go\n  let g = gl.pen(8, 8)\n  gl.read(g)\nbutton \"go\" press=go\n"), ["H063"]);
    // The bucket itself: joined pixels within the tolerance, and no others.
    let mut im = crate::img::Image::new(4, 1).unwrap();
    im.data.copy_from_slice(&[10, 10, 10, 255, 14, 10, 10, 255, 200, 0, 0, 255, 10, 10, 10, 255]);
    let filled = crate::img::ops::fill(im, 0, 0, [1, 2, 3, 255], 5).unwrap();
    assert_eq!(filled.data, [1, 2, 3, 255, 1, 2, 3, 255, 200, 0, 0, 255, 10, 10, 10, 255]);
}

#[test]
fn html_words_win_and_shortcuts_do_not_hear_fields() {
    // `type=color` is the colour field even when the page has a `color` of its own; a word HTML
    // does not have for that attribute is still the page's name.
    let h = ok("state color = \"#ff0000\"\nstate kind = \"email\"\ninput type=color value=color\ninput type=kind\nview role=tab\n  text color\n");
    assert!(
        h.contains("\"type\":\"color\"")
            && h.contains("A(_")
            && h.contains("\"type\",$kind.v")
            && h.contains("\"role\":\"tab\""),
        "{h}"
    );
    // So is it beside an action of that name (`type=search` in a page with `action search`).
    let h = ok("state q = \"\"\naction search(v: string)\n  q = v\ninput type=search value=q input=search\n");
    assert!(h.contains("\"type\":\"search\""), "{h}");
    // A key handler on a container is for shortcuts: typing in a field inside it is let be
    // (the runtime's `KF` says which keys are typing); a field's own handler hears every key.
    let h = ok("state n = 0\naction key(k: string)\n  n += 1\nview key=key tabindex=0\n  input value=\"x\"\n  text `${n}`\ninput key=key\n");
    assert!(h.contains("\"keydown\",e=>{if(KF(e))return;$key(e.key);});"), "{h}");
    assert!(h.contains("\"keydown\",e=>{$key(e.key);});"), "{h}");
    assert_eq!(h.matches("KF(e").count(), 1, "{h}");
}

#[test]
fn an_if_and_its_else_fit_on_one_line() {
    let h = ok("state n = 0\nstate s = \"\"\naction go\n  if n > 0 s = \"some\" else s = \"none\"\nbutton \"go\" press=go\ntext s\n");
    assert!(h.contains("if(($n.v>0)){$s.v=\"some\";}else{$s.v=\"none\";}") || h.contains("else"), "{h}");
    assert!(ids("action go\n  if true return else return\nbutton \"x\" press=go\n").is_empty());
}

#[test]
fn a_local_named_like_a_state_is_not_told_as_the_state() {
    // The record `l` may be part of any state that holds records, so each is told; `x0` here is one.
    let page = "shape L\n  x: number\nstate ls: L[] = []\nfor l in ls\n  button \"n\" press=act(l)\n";
    let h = ok(&format!(
        "{page}state x0: number[] = []\naction act(l: L)\n  let x0 = l.x\n  l.x = x0 + 1\ntext `${{x0.length}}`\n"
    ));
    assert!(h.contains("$l.x=($x0+1);$ls.n();$x0$.n();"), "{h}");
    assert!(h.contains("const $x0$=$x0;"), "{h}");
    // A loop's name, and a parameter's.
    let h = ok(&format!(
        "{page}state i: number[] = []\naction act(l: L)\n  for i in [1, 2]\n    l.x = i\ntext `${{i.length}}`\n"
    ));
    assert!(h.contains("$l.x=$i;$i$.n();$ls.n();"), "{h}");
    let h = ok("shape L\n  x: number\nstate ls: L[] = []\nstate x0: number[] = []\naction act(l: L, x0: number)\n  l.x = x0\nfor l in ls\n  button \"n\" press=act(l, 1)\ntext `${x0.length}`\n");
    assert!(h.contains("$ls.n();$x0$.n();"), "{h}");
    // Where nothing hides a state, nothing is added.
    let h = ok(&format!("{page}state x0: number[] = []\naction act(l: L)\n  l.x = x0.length\ntext `${{x0.length}}`\n"));
    assert!(h.contains("$ls.n();$x0.n();") && !h.contains("$x0$"), "{h}");
}

#[test]
fn a_write_into_what_was_handed_tells_only_who_may_hold_it() {
    // A number, a text, a bool (or one of those or none) holds nothing a write can be into.
    let page = "shape L\n  x: number\nstate ls: L[] = []\nfor l in ls\n  button \"n\" press=act(l)\n";
    let h = ok(&format!("{page}state n = 0\nstate s = \"\"\nstate on = false\nstate maybe: string? = none\nstate any: json = none\naction act(l: L)\n  l.x = 1\ntext `${{n}}${{s}}${{on}}${{maybe}}${{any}}`\n"));
    assert!(h.contains("$l.x=1;$any.n();$ls.n();}"), "{h}");
    // A component that writes into a prop asks its caller to tell: the states the value came from.
    let comp = "component Adder(list: json, label: string)\n  action add\n    list.push(1)\n  button label press=add\n";
    let h = ok(&format!("{comp}state a: number[] = []\nstate b: number[] = []\nstate name = \"x\"\nAdder list=a label=name\ntext `${{a.length}}${{b.length}}`\n"));
    assert!(h.contains("push(1);p.list$n?.();}") && h.contains("list$n:()=>{$a.n();}"), "{h}");
    assert!(!h.contains("label$n") && !h.contains("$b.n()"), "{h}");
    // Through a second component, which was handed it too; and a row of a list.
    let h = ok(&format!("{comp}component Outer(rows: json)\n  Adder list=rows label=\"x\"\nstate a: number[][] = [[]]\nOuter rows=a\nfor r in a\n  Adder list=r label=\"y\"\n"));
    assert!(h.contains("list$n:()=>{p.rows$n?.();}") && h.contains("rows$n:()=>{$a.n();}"), "{h}");
    assert_eq!(h.matches("list$n:()=>{$a.n();}").count(), 1, "{h}");
    // One that writes into nothing is handed no such thing.
    let h = ok("component Show(list: json)\n  text `${list.length}`\nstate a: number[] = []\nShow list=a\n");
    assert!(!h.contains("$n"), "{h}");
}

#[test]
fn a_handler_block_names_what_the_event_hands_over() {
    // `it`, typed as the event's payload: a number field's is a number, a pointer's a place.
    let h = ok("state n = 0\ninput type=number input={n = it + 1}\nview pointerdown={n = it.x}\ntext `${n}`\n");
    assert!(h.contains("e=>{const $it=P(_1);$n.v=($it+1);}") && h.contains("const $it=PT(e);$n.v=$it.x;"), "{h}");
    assert_eq!(ids("state s = \"\"\ninput type=number input={s = it}\ntext s\n"), ["H067"]);
    assert_eq!(ids("state n = 0\nview pointerdown={n = it.nope}\ntext `${n}`\n"), ["H063"]);
    // Where nothing is handed over there is no `it`; and the page's own `it` is the page's.
    assert_eq!(ids("state n = 0\nbutton \"x\" press={n = it}\ntext `${n}`\n"), ["H020"]);
    let h = ok("state n = 0\nfor it in [1, 2]\n  input type=number input={n = it}\ntext `${n}`\n");
    assert!(h.contains("$n.v=$it.v;") && !h.contains("const $it"), "{h}");
    // Through a component: what the component hands the prop.
    let comp = "component Num(value: number, change: json)\n  input type=number value=`${value}` change=change\nstate n = 0\nstate s = \"\"\n";
    let h = ok(&format!("{comp}Num value=n change={{n = it}}\n"));
    assert!(h.contains("change:()=>v=>{const $it=v;$n.v=$it;}"), "{h}");
    assert_eq!(ids(&format!("{comp}Num value=n change={{s = it}}\n")), ["H067"]);
}

#[test]
fn an_event_that_is_not_a_prop_is_heard_as_on_the_element() {
    let comp = "component Entry(value: string)\n  input value=value\ncomponent Choice(value: string)\n  select value=value\n    option \"a\"\nstate s = \"\"\nstate n = 0\naction picked(v: string)\n  s = v\naction count(v: number)\n  n = v\n";
    let h = ok(&format!("{comp}Entry value=s change=picked submit={{n += 1}} focus={{n += 1}}\ntext `${{n}}`\n"));
    assert!(h.contains("O(n,\"change\",e=>{$picked(P(e.target));});"), "{h}");
    assert!(h.contains("O(n,n.tagName==\"FORM\"?\"submit\":\"keydown\",e=>{if(e.type==\"submit\")e.preventDefault();else if(e.key!=\"Enter\"||e.isComposing||e.keyCode==229)return;$n.v+=1;});"), "{h}");
    assert!(h.contains("O(n,\"focusin\",e=>{if(n.contains(e.relatedTarget))return;$n.v+=1;});"), "{h}");
    // Checked against what the first element hands over.
    assert_eq!(ids(&format!("{comp}Choice value=s change=count\n")), ["H067"]);
    assert_eq!(ids(&format!("{comp}Entry value=s press=picked\n")), ["H071"]);
}

#[test]
fn widgets_hear_the_keyboard_inside_them() {
    let h = ok("state s = \"\"\nstate n = 0\naction key(k: string)\n  n += 1\neditor value=s key=key focus={n += 1} blur={n -= 1}\ntext `${n}`\n");
    assert!(h.contains("O(_1,\"keydown\",e=>{$key(e.key);});"), "{h}");
    assert!(h.contains("O(_1,\"focusin\",e=>{if(_1.contains(e.relatedTarget))return;$n.v+=1;});"), "{h}");
    assert!(h.contains("O(_1,\"focusout\",e=>{if(_1.contains(e.relatedTarget))return;$n.v-=1;});"), "{h}");
    // A drawn one takes the keyboard when it has a handler for it.
    let draw = "fn d(g: pen, size: {width: number, height: number, time: number})\n  draw.clear(g)\nstate n = 0\ntext `${n}`\n";
    assert!(ok(&format!("{draw}surface draw=d key={{n += 1}}\n")).contains("\"tabindex\":\"0\""));
    assert!(!ok(&format!("{draw}surface draw=d pointerdown={{n += 1}}\n")).contains("tabindex"));
    assert!(ok(&format!("{draw}surface draw=d key={{n += 1}} tabindex=-1\n")).contains("\"tabindex\":\"-1\""));
}

#[test]
fn a_watch_runs_after_a_change_and_may_not_set_itself_off() {
    let page = "state a = 0\nstate b = 0\nstate c: {n: number}[] = []\ntext `${a} ${b} ${c.length}`\n";
    let h = ok(&format!("{page}watch a\n  b = a + 1\n"));
    assert!(h.contains("WA(()=>$a.v,()=>{$b.v=($a.v+1);});"), "{h}");
    // It writes what it watches: itself, through an action, into a record, through what an action is handed.
    assert_eq!(ids(&format!("{page}watch a\n  a = 0\n")), ["H100"]);
    assert_eq!(
        ids(&format!("{page}action reset\n  inner()\naction inner\n  a = 0\nwatch a + b\n  reset()\n")),
        ["H100"]
    );
    assert_eq!(ids(&format!("{page}watch c\n  for x in c\n    x.n = 1\n")), ["H100"]);
    assert_eq!(
        ids(&format!("{page}action touch(x: {{n: number}})\n  x.n = 1\nwatch c.length\n  touch(c[0])\n")),
        ["H100"]
    );
    // An action that writes into what it is handed writes only that: other states may be watched.
    assert_eq!(
        ids(&format!("{page}action touch(x: {{n: number}})\n  x.n = 1\nwatch a\n  touch(c[0])\n")),
        [] as [&str; 0]
    );
    // A round of two is said once, at the first; a chain that ends is fine.
    let errs = compile_str(&format!("{page}watch a\n  b = a\nwatch b\n  a = b\n")).err().unwrap();
    assert_eq!(errs.len(), 1);
    assert!(
        errs[0].human().contains(
            "writes `b`, which sets off the `watch` on line 7, which writes `a`, which sets this one off again"
        ),
        "{}",
        errs[0].human()
    );
    assert_eq!(ids(&format!("{page}watch a\n  b = a\nwatch b\n  c.push({{n: b}})\n")), [] as [&str; 0]);
    // Through a derive, and a component's own state and props.
    assert_eq!(ids(&format!("{page}derive twice = a * 2\nwatch twice\n  a = 1\n")), ["H100"]);
    assert_eq!(
        ids("component C(value: number)\n  watch value\n    value = 0\n  text `${value}`\nstate n = 0\nC value=n\n"),
        ["H100"]
    );
    assert_eq!(ids("component C(value: number)\n  state open = false\n  watch value\n    open = true\n  text `${open}`\nstate open = 0\nwatch open\n  log(open)\nC value=open\n"), [] as [&str; 0]);
}

#[test]
fn what_is_dragged_and_what_receives_it() {
    let page = "state xs = [\"a\", \"b\"]\nstate s = \"\"\naction landed(to: string, d: {value: string, y: number, height: number})\n  s = `${d.value} ${to}`\ntext s\n";
    let h = ok(&format!("{page}for x in xs\n  row drag=x kind=\"word\" dropped=landed(x) takes=\"word file\"\n    over top border-top=\"2px solid\"\n    over background=accent\n    dragging opacity=0.4\n    text x\n"));
    assert!(h.contains("DD(_3,()=>$x.v,()=>\"word\");DDT(_3,d=>{$landed($x.v,d);},()=>\"word file\");"), "{h}");
    assert!(
        h.contains("[data-over]{background:var(--accent)}") && h.contains("[data-over~=top]{border-top:2px solid}"),
        "{h}"
    );
    assert!(h.contains("[data-dragging]{opacity:0.4}"), "{h}");
    // (`top=` after `over` is the style of that name.)
    let h = ok(&format!("{page}view dropped={{s = \"\"}} position=relative\n  over top=4\n  text s\n"));
    assert!(h.contains("[data-over]{top:4px}"), "{h}");
    // A record may be carried; in a block, `it` is what landed and where.
    let h = ok(&format!("{page}view drag=({{id: 1}})\nview dropped={{s = `${{it.kind}} at ${{it.x}}`}}\n"));
    assert!(h.contains("()=>({\"id\":1}));") && h.contains("d=>{const $it=d;"), "{h}");
    assert_eq!(ids(&format!("{page}view dropped={{s = it.nope}}\n")), ["H063"]);
    assert_eq!(ids(&format!("{page}view drag=s kind=3\n")), ["H067"]);
    // `over=` hears it while it is held over the receiver, and `none` once it is not.
    let h = ok(&format!("{page}view over={{s = it ? it.kind : \"\"}} takes=\"word\"\n"));
    assert!(h.contains("DDO(_3,d=>{const $it=d;") && h.contains(",()=>\"word\");"), "{h}");
    assert!(!ids(&format!("{page}view over={{s = it.kind}}\n")).is_empty());
    // `kind` and `takes` belong beside them.
    assert_eq!(ids(&format!("{page}view takes=\"word\"\n")), ["H041"]);
    // Through a component, on its first element.
    let h = ok(&format!(
        "{page}component Chip(label: string)\n  text label\nChip label=s drag=s dropped=landed(\"chip\")\n"
    ));
    assert!(h.contains("DD(n,()=>$s.v);") && h.contains("DDT(n,d=>{$landed(\"chip\",d);});"), "{h}");
}

#[test]
fn a_write_through_a_typed_alias_tells_its_state() {
    let h = ok("shape F\n  x: number\nstate doc: {frames: F[]} = {frames: []}\naction set(i: number, key: string, v: number)\n  let fj: json = doc.frames[i]\n  fj[key] = v\nbutton \"s\" press=set(0, \"x\", 1)\ntext `${doc.frames.length}`\n");
    assert!(h.contains("$fj[$key]=$v;$doc.n();"), "{h}");
}

#[test]
fn a_colour_role_written_bare_is_the_role_whatever_the_page_names() {
    let h = ok("state accent = \"violet\"\ntext accent color=accent\nbutton \"x\" press={accent = \"red\"}\n");
    assert!(h.contains("color:var(--accent)"), "{h}");
}

#[test]
fn pdf_parts_are_records_and_its_calls_wait() {
    let src = "state n = 0\naction a\n  let b = pdf.make([pdf.heading(\"Hi\"), pdf.text(\"x\", {align: \"right\"}), pdf.table([[\"a\", \"b\"]])], {size: \"A4\"})?\n  let t = pdf.read(b)?\n  n = t.length\nbutton \"go\" press=a\ntext `${n}`\n";
    let h = ok(src);
    assert!(
        h.contains("PDP.heading(\"Hi\")") && h.contains("PDF(0,\"make\",[") && h.contains("PDF(3,\"read\",["),
        "{h}"
    );
    let bad = |line: &str| ids(&format!("action a\n{line}\nbutton \"go\" press=a\n"));
    assert_eq!(bad("  let b = pdf.write([])?"), ["H270"]);
    assert_eq!(bad("  let b = pdf.make()?"), ["H271"]);
    assert_eq!(bad("  let b = pdf.make([pdf.text(\"x\", {align: \"middle\"})])?"), ["H272"]);
    assert_eq!(bad("  let b = pdf.rotate(bytes(\"x\"), 45)?"), ["H273"]);
    assert_eq!(bad("  let b = pdf.make([pdf.rect(0, 0, 9, 9, {fill: \"#12\"})])?"), ["H274"]);
    assert_eq!(bad("  let b = pdf.make([pdf.image(\"logo.png\")])?"), ["H275"]);
}

#[test]
fn lambdas_accept_return_types_and_block_bodies() {
    let h = ok(concat!(
        "fn run(xs: number[]): number[]\n",
        "  let a = xs.map((x: number): number => x * 2)\n",
        "  let b = a.map(x => { let t = x + 1; return t * 3 })\n",
        "  let c = b.map((x: number): number => {\n",
        "    let y = x - 1\n",
        "    if y < 0 return 0\n",
        "    return y\n",
        "  })\n",
        "  return c\n",
        "text `${run([1, 2]).length}`\n",
    ));
    assert!(h.contains("(($x)=>(($x*2)))") && h.contains("(($x)=>{let $t=($x+1);return ($t*3);})"), "{h}");
    // Object-literal lambda bodies without parens still work.
    let obj = ok("fn f(xs: string[]): {k: string}[] = xs.map(x => {k: x})\ntext `${f([\"a\"]).length}`\n");
    assert!(obj.contains("(($x)=>({\"k\":$x}))"), "{obj}");
    // Mismatched declared return type is reported.
    let bad = ids("fn f(xs: number[]): number[] = xs.map((x: number): string => x * 2)\ntext `${f([1]).length}`\n");
    assert!(bad.iter().any(|id| *id == "H067"), "{bad:?}");
}

#[test]
fn data_from_supports_text_and_bytes_and_xlsx_widths() {
    let dir = std::env::temp_dir().join(format!("mote-data-tb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tpl.html"), "<h1>__BODY__</h1>").unwrap();
    std::fs::write(dir.join("raw.bin"), [1u8, 2, 3, 255]).unwrap();
    let entry = dir.join("app.mote");
    std::fs::write(
        &entry,
        concat!(
            "data page: text from \"./tpl.html\"\n",
            "data raw: bytes from \"./raw.bin\"\n",
            "server fn render(s: string): string\n",
            "  return page.replace(\"__BODY__\", s) + String(raw.length)\n",
            "action save\n",
            "  let b = xlsx.write([{name: \"S\", header: false, freeze: [1, 1], widths: [24, 12], rows: [[\"A\", 1]]}])?\n",
            "  fs.save(b, \"s.xlsx\")?\n",
            "button \"go\" press=save\n",
            "text page\n",
            "text raw.hex()\n",
        ),
    )
    .unwrap();
    let o = crate::build::compile(&entry, crate::build::Mode::Single).unwrap();
    assert!(o.html.contains("\\x3ch1>__BODY__\\x3c/h1>"), "{}", o.html);
    assert!(o.html.contains("BYB(\"AQID/w==\")"), "{}", o.html);
    let srv = o.server.unwrap().0;
    assert!(srv.contains("\\x3ch1>__BODY__\\x3c/h1>") && srv.contains("BYB(\"AQID/w==\")"), "{srv}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn route_code_splitting_keeps_route_code_and_heavy_parts_out_of_shell() {
    let src = concat!(
        "app \"SplitDemo\" routes=paths policy=strict\n",
        "state title = \"Hello\"\n",
        "fn homeFmt(s: string): string = `[${s}]`\n",
        "component HomeCard(label: string)\n",
        "  column\n",
        "    h1 homeFmt(label)\n",
        "    text \"welcome home\"\n",
        "component ChartPanel()\n",
        "  let pts = [{x: 1, y: 2}, {x: 2, y: 5}]\n",
        "  column\n",
        "    h2 \"Analytics\"\n",
        "    LineChart data=pts x=\"x\" y=\"y\" label=\"L\"\n",
        "component NoteDetail(nid: string)\n",
        "  column\n",
        "    h2 `Note ${nid}`\n",
        "    text title\n",
        "column\n",
        "  row\n",
        "    link \"Home\" href=\"/\"\n",
        "    link \"Chart\" href=\"/chart\"\n",
        "  route \"/\"\n",
        "    HomeCard label=title\n",
        "  route \"/chart\"\n",
        "    ChartPanel\n",
        "  route \"/notes/:id\"\n",
        "    NoteDetail nid=id\n",
        "  route \"*\"\n",
        "    text \"404\"\n",
    );
    let o = crate::build::compile_str_built(src).unwrap();
    let chunks: Vec<(&str, String)> = o
        .files
        .iter()
        .filter(|(n, _)| n.starts_with("assets/r.") && n.ends_with(".js"))
        .map(|(n, b)| (n.as_str(), String::from_utf8(b.clone()).unwrap()))
        .collect();
    assert_eq!(chunks.len(), 3, "expected 3 split route chunks: {:?}", chunks.iter().map(|c| c.0).collect::<Vec<_>>());
    let home = chunks.iter().find(|(n, _)| n.starts_with("assets/r.home.")).expect("home chunk");
    let chart = chunks.iter().find(|(n, _)| n.starts_with("assets/r.chart.")).expect("chart chunk");
    let notes = chunks.iter().find(|(n, _)| n.starts_with("assets/r.notes_id.")).expect("notes chunk");
    // Shell stays small: route-owned components/fns and heavy chart runtime stay OUT of index.html.
    assert!(!o.html.contains("function $HomeCard"), "HomeCard leaked into shell");
    assert!(!o.html.contains("function $homeFmt"), "homeFmt leaked into shell");
    assert!(!o.html.contains("function $ChartPanel"), "ChartPanel leaked into shell");
    assert!(!o.html.contains("function $NoteDetail"), "NoteDetail leaked into shell");
    assert!(!o.html.contains("CHI("), "chart runtime leaked into shell");
    // Chunks carry their exclusive items and exclusive runtime parts.
    assert!(home.1.contains("function $HomeCard") && home.1.contains("function $homeFmt"), "{}", home.1);
    assert!(chart.1.contains("function $ChartPanel") && chart.1.contains("CHI("), "{}", chart.1);
    assert!(notes.1.contains("function $NoteDetail"), "{}", notes.1);
    // Home chunk is preloaded in <head>, strict CSP includes 'self', and fallback "*" stays inline.
    assert!(o.html.contains(&format!("<link rel=modulepreload href=\"{}\">", home.0)), "{}", o.html);
    assert!(o.html.contains("script-src 'self'"), "{}", o.html);
    assert!(o.html.contains("RSL(") && o.html.contains("const __M={"), "{}", o.html);
    assert!(o.html.contains("404"), "tiny wildcard route stays inline");
    // Deterministic across builds.
    let o2 = crate::build::compile_str_built(src).unwrap();
    assert_eq!(o.html, o2.html);
    assert_eq!(o.files, o2.files);
    // `--single` mode stays completely inline with no route chunk files.
    let single = crate::build::compile_str(src).unwrap();
    assert!(single.files.iter().all(|(n, _)| !n.starts_with("assets/r.")));
    assert!(single.html.contains("function $ChartPanel") && single.html.contains("CHI("));

    // Routes hosted inside a root-mounted shell component (`component Shell`) are also split.
    let shelled = concat!(
        "app \"Shelled\" routes=paths\n",
        "state title = \"Hi\"\n",
        "component PgHome\n",
        "  column\n",
        "    h1 title\n",
        "    text \"Home body\"\n",
        "component PgAlpha\n",
        "  column\n",
        "    h2 \"Alpha\"\n",
        "    text \"Alpha body\"\n",
        "component Shell\n",
        "  column\n",
        "    row\n",
        "      link \"Home\" href=\"/\"\n",
        "      link \"Alpha\" href=\"/alpha\"\n",
        "    route \"/\"\n",
        "      PgHome\n",
        "    route \"/alpha\"\n",
        "      PgAlpha\n",
        "Shell\n",
    );
    let sh = crate::build::compile_str_built(shelled).unwrap();
    let sh_chunks: Vec<&str> =
        sh.files.iter().filter(|(n, _)| n.starts_with("assets/r.")).map(|(n, _)| n.as_str()).collect();
    assert_eq!(sh_chunks.len(), 2, "expected 2 shell-component route chunks: {sh_chunks:?}");
    assert!(!sh.html.contains("function $PgHome") && !sh.html.contains("function $PgAlpha"), "route comps leaked");
    assert!(!sh.html.contains("__MOTE_CHUNK_"), "unreplaced chunk placeholder in decls");
}

#[test]
fn compile_lib_and_server_off_fn_work() {
    let dir = std::env::temp_dir().join(format!("mote-lib-off-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let entry = dir.join("app.mote");
    std::fs::write(
        &entry,
        concat!(
            "fn add(a: number, b: number): number = a + b\n",
            "server off fn heavy(n: number): number requires anyone\n",
            "  let acc = 0\n",
            "  let i = 0\n",
            "  while i < n\n",
            "    if cancelled() return -1\n",
            "    acc += i\n",
            "    if i % 10 == 0 progress({i, n})\n",
            "    i += 1\n",
            "  return acc\n",
            "server fn viaPlain(n: number): number requires anyone\n",
            "  return heavy(n)? + 1\n",
            "state out = 0\n",
            "action go\n",
            "  out = heavy(100)?\n",
            "action goPlain\n",
            "  out = viaPlain(100)?\n",
            "button \"Run\" press=go\n",
            "button \"Plain\" press=goPlain\n",
            "button \"Stop\" press={cancel(go)}\n",
            "text `${out} ${JSON.stringify(progress(go))}`\n",
        ),
    )
    .unwrap();
    let lib = crate::build::compile_lib(&entry).unwrap();
    assert!(lib.exports.iter().any(|(n, _)| n == "add") && lib.exports.iter().any(|(n, _)| n == "heavy"));
    assert!(lib.js.contains("export {") && lib.js.contains("$add as add"), "{}", lib.js);
    let built = crate::build::compile(&entry, crate::build::Mode::Single).unwrap();
    assert!(built.html.contains("PRG($go)") && built.html.contains("ACC($go)"), "{}", built.html);
    // Host properties on ReadableStreamDefaultReader chunks (`chunk.value`) and AbortController
    // (`stop.abort()`) must never be renamed by `short` aliases in the page runtime.
    assert!(built.html.contains(".value,{stream:true})") && built.html.contains(".abort()"), "{}", built.html);
    assert!(!built.html.contains(".ab()"), "{}", built.html);
    let srv = built.server.unwrap().0;
    assert!(srv.contains("const SOWS=") && srv.contains("SOFFR("), "{srv}");
    assert!(srv.contains(".timeout?.(") && srv.contains("\"k:\""), "{srv}");
    assert!(srv.contains("async function $viaPlain(") && srv.contains("SOFFR(\"heavy\",[$n],null,false)"), "{srv}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn desktop_native_fns_and_hybrid_partitioning() {
    let pure = concat!(
        "app \"DeskPad\"\n",
        "native start\n",
        "  log(\"desk-up\")\n",
        "native stop\n",
        "  log(\"desk-down\")\n",
        "native fn localRead(name: string): string\n",
        "  return \"local:\" + name\n",
        "native off fn localWork(n: number): number\n",
        "  let s = 0\n",
        "  let i = 0\n",
        "  while i < n\n",
        "    if cancelled() return -1\n",
        "    s += i\n",
        "    if i % 5 == 0 progress({i})\n",
        "    i += 1\n",
        "  return s\n",
        "native live fn localTick(prefix: string): string\n",
        "  return prefix + \":ok\"\n",
        "state picked = \"\"\n",
        "state total = 0\n",
        "live status: string = localTick(\"desk\") else \"\"\n",
        "action pick\n",
        "  if app.desktop\n",
        "    desktop.setTitle(\"Picking on \" + desktop.platform)\n",
        "    let p = desktop.openFile({title: \"Pick\"})?\n",
        "    if p != none && p.length > 0\n",
        "      picked = localRead(p[0])?\n",
        "action runWork\n",
        "  total = localWork(20)?\n",
        "button \"Pick\" press=pick\n",
        "button \"Work\" press=runWork\n",
        "text `${picked} ${total} ${status}`\n",
    );
    let o = crate::build::compile_str_built(pure).unwrap();
    // Pure desktop app emits desktop_host ONLY (no remote server/main.js).
    assert!(o.server.is_none(), "pure desktop app should not emit remote server");
    let (host, calls) = o.desktop_host.as_ref().expect("desktop_host emitted");
    assert_eq!(calls, &vec!["localRead", "localWork", "localTick"]);
    assert!(host.contains("MOTE_DESKTOP_TOKEN"), "desktop token check missing");
    assert!(host.contains("const SOWS=") && host.contains("SOFFR("), "native off fn worker missing");
    assert!(host.contains("BG(["), "native start/stop missing");
    assert!(host.contains("LVS(") || host.contains("/live"), "native live missing");
    assert!(o.html.contains("DSK()") && o.html.contains("DSKP()"), "{}", o.html);
    assert!(o.html.contains("DSKF(\"setTitle\"") && o.html.contains("DSKI(\"openFile\""), "{}", o.html);
    assert!(o.html.contains("native:1"), "native RPC marker missing");
    assert!(o.html.contains(",1)"), "native live marker missing");

    // Hybrid app: BOTH remote `server fn` and local `native fn` stay cleanly separated.
    let hybrid = concat!(
        "app \"HybridPad\"\n",
        "server fn cloudEcho(s: string): string requires anyone\n",
        "  return \"cloud:\" + s\n",
        "native fn diskEcho(s: string): string\n",
        "  return \"disk:\" + s\n",
        "state a = \"\"\n",
        "state b = \"\"\n",
        "action go\n",
        "  a = cloudEcho(\"hi\")?\n",
        "  b = diskEcho(\"hi\")?\n",
        "button \"Go\" press=go\n",
        "text `${a} ${b}`\n",
    );
    let h = crate::build::compile_str_built(hybrid).unwrap();
    let (srv, srv_calls, _) = h.server.as_ref().expect("remote server emitted");
    let (desk, desk_calls) = h.desktop_host.as_ref().expect("desktop host emitted");
    assert_eq!(srv_calls, &vec!["cloudEcho"]);
    assert_eq!(desk_calls, &vec!["diskEcho"]);
    assert!(srv.contains("$cloudEcho") && !srv.contains("$diskEcho"), "native fn leaked into remote server");
    assert!(desk.contains("$diskEcho") && !desk.contains("$cloudEcho"), "server fn leaked into desktop host");
    assert!(h.html.contains("RPC(\"cloudEcho\",[\"hi\"])"), "{}", h.html);
    assert!(h.html.contains("RPC(\"diskEcho\",[\"hi\"],{native:1})"), "{}", h.html);
}

#[test]
fn desktop_rich_os_apis_and_fs_watch() {
    let src = concat!(
        "app \"RichDesk\"\n",
        "native fn startWatch(dir: string): string\n",
        "  return fs.watch(dir, ev => emit(\"changed\", {kind: ev.kind, path: ev.path}))?\n",
        "native fn stopWatch(id: string): bool\n",
        "  return fs.unwatch(id)\n",
        "state msg = \"\"\n",
        "action setup\n",
        "  desktop.tray({title: \"RD\", items: [{id: \"open\", label: \"Open\"}]})\n",
        "  desktop.on(\"tray\", ev => { msg = `${ev.id}` })\n",
        "  let hk = desktop.hotkey(\"quick\", \"cmd+shift+m\")?\n",
        "  let s1 = desktop.secretSet(\"tok\", \"abc\")?\n",
        "  let s = desktop.secretGet(\"tok\")?\n",
        "  let s2 = desktop.secretDel(\"tok\")?\n",
        "  let picked = desktop.menu([{id: \"a\", label: \"Alpha\"}])?\n",
        "  let w1 = desktop.openWindow({title: \"Child\", path: \"/\", width: 640, height: 480})?\n",
        "  let wv = desktop.webView({id: \"mail\", url: \"https://example.com\", left: 220, top: 44})?\n",
        "  let upd = desktop.checkUpdate()?\n",
        "  if upd != none\n",
        "    let u1 = desktop.installUpdate()?\n",
        "    msg = `${u1}`\n",
        "  let wid = startWatch(\"/tmp\")?\n",
        "  let w2 = stopWatch(wid)?\n",
        "  msg = `${hk} ${s1} ${s2} ${w1} ${wv} ${w2} ${s ?? \"\"} ${picked ?? \"\"}`\n",
        "button \"Setup\" press=setup\n",
        "text msg\n",
    );
    let o = crate::build::compile_str_built(src).unwrap();
    let (host, _) = o.desktop_host.as_ref().expect("desktop host");
    assert!(host.contains("FSWA(") && host.contains("FSWU("), "fs.watch/unwatch missing in host");
    assert!(host.contains("MOTE_PARENT_PID"), "parent-death watchdog missing in host");
    for needle in [
        "DSKF(\"tray\"",
        "DSKO(\"tray\"",
        "DSKI(\"hotkey\"",
        "DSKI(\"secretSet\"",
        "DSKI(\"secretGet\"",
        "DSKI(\"secretDel\"",
        "DSKI(\"menu\"",
        "DSKI(\"openWindow\"",
        "DSKI(\"webView\"",
        "DSKI(\"checkUpdate\"",
        "DSKI(\"installUpdate\"",
    ] {
        assert!(o.html.contains(needle), "missing {needle} in page HTML");
    }

    // `fs.watch` on the page is refused with H092.
    let bad = "app \"BadWatch\"\naction go\n  let _ = fs.watch(\"/tmp\", ev => none)?\nbutton \"Go\" press=go\n";
    let errs = crate::build::compile_str_built(bad).err().expect("fs.watch on page must fail");
    assert!(errs.iter().any(|d| d.id == "H092"), "expected H092, got {errs:?}");

    // `mote.toml [desktop]` config parsing.
    let tmp = std::env::temp_dir().join(format!("mote-desk-toml-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(
        tmp.join("mote.toml"),
        "[desktop]\nidentifier = \"com.example.studio\"\nversion = \"2.3.4\"\nwidth = 1280\nheight = 820\nmin_width = 720\nmin_height = 500\ntitlebar = \"standard\"\nvibrancy = \"hud\"\nscheme = \"mystudio\"\nupdate_url = \"https://example.com/latest.json\"\nupdate_pubkey = \"d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a\"\n",
    )
    .unwrap();
    let cfg = crate::desktop::load_config(&tmp.join("app.mote"));
    let _ = std::fs::remove_dir_all(&tmp);
    assert_eq!(cfg.identifier.as_deref(), Some("com.example.studio"));
    assert_eq!(cfg.version, "2.3.4");
    assert_eq!((cfg.width, cfg.height, cfg.min_width, cfg.min_height), (1280, 820, 720, 500));
    assert_eq!(cfg.titlebar, "standard");
    assert_eq!(cfg.vibrancy, "hud");
    assert_eq!(cfg.scheme.as_deref(), Some("mystudio"));
    assert_eq!(cfg.update_url.as_deref(), Some("https://example.com/latest.json"));
}
