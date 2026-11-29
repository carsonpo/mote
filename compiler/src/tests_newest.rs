//! What waits, and for whom: a component's own fns and actions are its own (a name another
//! component uses says nothing of them); and `action name newest`.

use crate::build::compile_str;

fn ok(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_components_fn_is_not_judged_by_anothers_of_its_name() {
    // `find` waits in B, and not in A: a binding may call A's, and A's `go` does not wait.
    let two = "component A()\n  state got = 0\n  fn find(x: string): number = x.length\n  action go\n    got = find(\"a\")\n  text `${find(\"abc\")} ${got}`\n  button \"go\" press=go\ncomponent B()\n  state got = \"\"\n  action find\n    got = net.text(\"x.txt\") else \"\"\n  button got press=find\nA\nB\n";
    let h = ok(two);
    assert!(
        h.contains("function $go(){$got.v=$find(\"a\");}") && h.contains("function $find(){return AC($find,"),
        "{h}"
    );
    // The same the other way round: the program's own waits, and the component's hides it.
    let h = ok("state n = 0\nfn heavy(x: number): number\n  let t = 0\n  for i in [1, 2, x]\n    t += i\n  return t\naction count\n  n = heavy(3)\ncomponent A()\n  state got = 0\n  fn heavy(x: number): number = x\n  action go\n    got = heavy(2)\n  button `${got}` press=go\nA\nbutton `${n}` press=count\n");
    assert!(h.contains("function $go(){$got.v=$heavy(2);}") && h.contains("await W(\"$heavy\",[3])"), "{h}");
    // One that does wait is still refused where nothing can.
    let e = said("component A()\n  fn find(x: string): string = net.text(x)?\n  text (find(\"a\") else \"\")\nA\n");
    assert!(e.contains("H082"), "{e}");
    // A component's own action is seen as it is by its own `=>`, whatever it is named.
    let h = ok("component A()\n  state got = \"\"\n  action load(x: string)\n    got = net.text(x) else \"\"\n  action go\n    [\"a\"].forEach(x => load(x))\n  button got press=go\ncomponent B()\n  fn load(x: string): number = x.length\n  text `${load(\"a\")}`\nA\nB\n");
    assert!(h.contains("forEach((($x)=>{$load($x)}))"), "{h}");
}

const HEAVY: &str = "fn heavy(x: number): number\n  let t = 0\n  for i in [1, 2, x]\n    t += i\n  return t\n";

#[test]
fn a_newest_actions_waits_are_where_it_may_stop() {
    let h = ok(&format!(
        "state n = 0\n{HEAVY}action preview(x: number) newest\n  n = heavy(x)\nbutton `${{n}}` press=preview(2)\n"
    ));
    // Its run has a token, which the worker call carries; what came is looked at only if it still stands.
    assert!(
        h.contains("function $preview($x){return NW($preview,async function(){$n.v=(this.b=await NWB(W(\"$heavy\",[$x],0,this)),this.c&&await NWN(),NWO(this));})}"),
        "{h}"
    );
    assert!(h.contains("NW=(") && h.contains("NWS="), "{h}");
    // Without the word nothing of it is there.
    let h = ok(&format!(
        "state n = 0\n{HEAVY}action preview(x: number)\n  n = heavy(x)\nbutton `${{n}}` press=preview(2)\n"
    ));
    assert!(h.contains("AC($preview,async()=>{$n.v=(await W(\"$heavy\",[$x]));})"), "{h}");
    assert!(!h.contains("NWS=") && !h.contains("NWB"), "{h}");
    // One that waits for no worker carries nothing that ends one; `else` around a wait is one wait more.
    let h = ok("state got = \"\"\naction find(q: string): string newest\n  return net.text(q) else \"\"\naction go\n  got = find(\"a\")\nbutton got press=go\n");
    assert!(!h.contains("NWS=") && h.contains("NWB((async()=>{try{return (this.b=await NWB("), "{h}");
    // A named task takes it; a fn such a run may call stops at its waits; the action that waits for one is ordinary.
    let h = ok("state got = \"\"\nfn two(q: string): string\n  return net.text(q)?\ntask load newest\n  got = two(\"a\")?\nbutton got press=load\n");
    assert!(
        h.contains("async function $two($q){return (await NWK(this,") && h.contains("NWB($two.call(this,\"a\"))"),
        "{h}"
    );
}

#[test]
fn a_newest_actions_call_to_the_back_end_is_let_go_of_and_its_turn_is_not() {
    let src = "model Note\n  text: string\n  read anyone\n  add anyone\nserver fn look(q: string): string\n  return q\nstate got = \"\"\naction find(q: string) newest\n  got = look(q) else \"\"\n  let n = Note.find({text: q}) else []\n  confirmed Note.add({text: q}) else none\n  got = `${n.length}`\nbutton got press=find(\"a\")\n";
    match compile_str(src) {
        Ok(o) => {
            let h = o.html;
            assert!(
                h.contains("RPC(\"look\",[$q],0,this)") && h.contains("RPC(\"Note.find\",[{\"text\":$q}],0,this)"),
                "{h}"
            );
            // (A write is sent, and seen through.)
            assert!(h.contains("RPC(\"Note.add\",[") && !h.contains("RPC(\"Note.add\",[{\"text\":$q}],0,this)"), "{h}");
        }
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
    // A block that is one is finished before the run ends.
    let h = ok("local model Line\n  text: string\nstate n = 0\naction write newest\n  atomic\n    Line.add({text: \"a\"})?\n    Line.add({text: \"b\"})?\n  n = Line.count({})?\nbutton `${n}` press=write\n");
    assert!(h.contains("=(await MDB());") && h.contains(");this.c&&await NWN()}}"), "{h}");
    assert!(h.contains("(await MD(\"Line\",\"add\"") && h.contains("NWB(MD(\"Line\",\"count\""), "{h}");
}

#[test]
fn newest_is_said_of_an_action_that_waits_after_its_name() {
    let one = |src: &str, id: &str, words: &str| {
        let e = said(src);
        assert!(e.contains(id) && e.contains(words), "{e}");
    };
    let tail = "state n = 0\ntext `${n}`\n";
    one(&format!("{tail}action go newest\n  n += 1\nbutton \"go\" press=go\n"), "H190", "waits for nothing");
    one(
        &format!("{tail}{HEAVY}main fn here(x: number): number = heavy(x)\naction go newest\n  n = here(2)\nbutton \"go\" press=go\n"),
        "H190",
        "off fn",
    );
    one(&format!("{tail}newest action go\n  n += 1\nbutton \"go\" press=go\n"), "H191", "`action go newest`");
    one(&format!("{tail}fn two(x: number): number newest = x\ntext `${{two(1)}}`\n"), "H191", "this is a fn");
    one(&format!("{tail}newest fn two(x: number): number = x\ntext `${{two(1)}}`\n"), "H191", "this is a `fn`");
    one(
        &format!("{tail}newest resource got = net.text(\"a\") else \"\"\ntext got\n"),
        "H191",
        "always its newest answer",
    );
    one(&format!("{tail}newest watch n\n  log(\"a\")\n"), "H191", "in an action");
    // (A name of the program's own is no word.)
    let h = ok("state newest = 1\naction go(newest: number)\n  log(newest)\nbutton `${newest}` press=go(2)\n");
    assert!(h.contains("$newest"), "{h}");
}
