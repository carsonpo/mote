//! What a review of the language found open, each closed: a value's constructor (and from it
//! `Function`, which runs any text as code) refused by name and taken away at run time, ...

use crate::build::compile_str;

fn ok(src: &str) -> crate::build::Output {
    match compile_str(src) {
        Ok(o) => o,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn ids(src: &str) -> Vec<&'static str> {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.id).collect()
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

fn act(line: &str) -> String {
    format!("state r: json = none\naction go\n  r = {line}\nbutton \"go\" press=go\n")
}

#[test]
fn a_constructor_and_a_prototype_are_not_names_a_program_may_write() {
    for line in [
        "performance.constructor.constructor(\"return window\")()",
        "JSON.parse(\"{}\").constructor",
        "JSON.parse(\"{}\")[\"constructor\"]",
        "JSON.parse(\"{}\").__proto__",
        "Object.prototype",
        "Object.getPrototypeOf(JSON.parse(\"{}\"))",
        "Object.getOwnPropertyDescriptor(JSON.parse(\"{}\"), \"a\")",
        "Object.defineProperty(JSON.parse(\"{}\"), \"a\", {})",
        "{__proto__: JSON.parse(\"{}\")}",
    ] {
        assert!(ids(&act(line)).contains(&"H246"), "{line}: {:?}", said(&act(line)));
    }
    let words = said(&act("performance.constructor"));
    assert!(
        words.contains("`constructor` is not a field a program may name")
            && words.contains("`{...x}`")
            && words.contains("`Object.keys(x)`")
            && words.contains("as a last resort, a file of your own: `extern js"),
        "{words}"
    );
    // (On the back end too, where it would reach Bun itself.)
    let src = "server fn f(): json requires anyone\n  return Object.constructor(\"return Bun\")()\ntext \"x\"\n";
    assert!(ids(src).contains(&"H246"), "{}", said(src));
    // The names that run text as code, or reach what does, are refused as the same thing.
    for line in ["Function(\"return 1\")()", "eval(\"1\")", "globalThis", "self", "import(\"x\")"] {
        assert!(ids(&act(line)).contains(&"H246"), "{line}: {:?}", said(&act(line)));
    }
    // Others of the host's are not names at all.
    for line in ["this", "window", "Reflect.get(Object, \"a\")"] {
        assert!(ids(&act(line)).contains(&"H020"), "{line}: {:?}", said(&act(line)));
    }
    // A field of a value's own that only sounds like one is still a field: `kind`, `proto`.
    ok(&act("{proto: 1, kind: \"constructors\"}"));
}

#[test]
fn a_key_worked_out_at_run_time_finds_no_function_that_runs_text() {
    // `o[k]` with `k` the word "constructor", twice, would be `Function`: the page, its workers and
    // the back end begin by taking it away (`HARDEN`), so what is found there only refuses.
    let o = ok("state k = \"constructor\"\nstate r: json = none\nserver fn f(k: string): string requires anyone\n  let o: json = JSON.parse(\"{}\")\n  return `${o[k][k]}`\naction go\n  let o: json = JSON.parse(\"{}\")\n  r = o[k][k]\nbutton \"go\" press=go\n");
    assert!(o.html.contains(&format!("<script type=module>{}", crate::build::HARDEN)), "{}", o.html);
    let (server, _, _) = o.server.unwrap();
    assert!(
        server.starts_with(&format!(
            "// Made by mote: do not edit. Run with `bun server/main.js --port 4870`.\n{}\n",
            crate::build::HARDEN
        )),
        "{server}"
    );
    // A worker is begun with it too.
    let o = ok("fn heavy(n: number): number\n  let t = 0\n  for i in Array(n).keys()\n    t += i\n  return t\nstate r = 0\naction go\n  r = heavy(1000)\nbutton \"go\" press=go\n");
    assert!(o.html.contains("WK([$heavy]") && o.html.contains("`(${MOTEH})();"), "{}", o.html);
}
