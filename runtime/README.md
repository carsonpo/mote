# Mote's runtime, in Mote

What a compiled page (and the back end) runs on is written here, in Mote, and
compiled by the compiler itself (`compiler-fl/sys.fl`) to the compact
JavaScript that ships. Three folders:

- `page/`: what a page uses (the reactive core, the DOM, events, widgets, …)
- `shared/`: what both sides use as it is (bytes, hashing, patterns, the batteries' glue)
- `server/`: what the back end (Bun) uses

How the compiler chooses and writes out parts, and how to add one, is in
[docs/internals.md](../docs/internals.md#the-runtime); the rest of the docs
start at [docs/README.md](../docs/README.md).

`mote runtime` says whether it all compiles and how big each part is;
`mote runtime NAME` prints one part's JavaScript (`--server` for the back
end's). With `MOTE_RUNTIME=/some/folder` the compiler reads the runtime from
that folder (with these three inside) instead of the one built into it, so the
runtime can be worked on without building the compiler.

## The dialect

The logic is Mote's own ([docs/language.md](../docs/language.md#logic)): `let`, `if` / `else`,
`for x in xs`, `while`, `match`, `return`, `break`, `continue`, `x => e`,
`(a, b) => e`, `c ? a : b`, `a ?? b`, `a?.b`, templates `` `n is ${n}` ``,
`[a, ...b]`, `{k: v, k, ...o}`, `none`, strict `==` and `!=`, `//` comments,
blocks by indentation (spaces). A runtime needs more than a page does, and
has it here. Nothing is typed; names are checked.

```
host document, MutationObserver      // names of the host this file touches (the language's own,
                                     // Math JSON Object Map Promise fetch setTimeout …, need no line)
short observers o, sources s         // field names that ship short: `.observers` is written `.o`,
                                     // in this file, wherever it stands (so never shorten a name the
                                     // host also uses: value, children, length, name, type, id, data…)
part core                            // a section: in a page only when the program needs it
  let current as cur = none          // `as`: the name it ships under (what compiled pages and
  fn signal(v) as S                  //   other parts call it); without `as`, its own name
    …
part D needs core                    // `needs`: parts that must come with it
  fn derive(f) as D                  // `uses X`: a part it reads that whoever asks for this one
    …                                //   asks for too (no `needs`, no complaint)
```

A part holds `let`s, `fn`s and plain statements (run when the page loads, in
order; the `fn`s of a block are all made before its first statement, so a fn
may be called above where it is written). A name is looked up as: a local, a
`let`/`fn` of a part in this file, one in another file (if only one file has
it), the name something ships under (`S`, `E`), a `host` name. Anything else
is an error. A part that reads another part's name without `needs` (or
`uses`) reaching it is an error too.

What is added to the logic:

| | |
|---|---|
| `new Map()`, `new a.b.C(x)`, `new (pick())(x)` | making a host object |
| `typeof x`, `delete o.k`, `k in o`, `x instanceof Y` | as in JavaScript |
| `\| & ^ ~ << >> >>>`, `**`, `%` and all the `op=` forms (`\|\|=`, `??=`, `>>>=` …) | as in JavaScript |
| `x == none` | loose: true of `null` and of `undefined`. `undefined` is there by name |
| `loose(a, b)` | JavaScript's `==`, for the rare place that means it |
| `try` / `catch e` / `finally`, `throw e` | blocks under each; `catch` may leave the name out |
| `wait e` | awaits; a fn with a `wait` in it is async. `for wait x in stream` |
| `async fn f()`, `async x => e` | async by its own word, for one with nothing to wait for |
| `fn name(a, b = 2, ...rest)` inside a fn | a local fn; `fn f(x) = x * 2` is the one-line form |
| `xs.map(x =>` + an indented block + `)` | a lambda with a block: `=>` ends the line, the block is indented under that line, and the call goes on at the line that comes back out (`)`, or `, more)`) |
| `x => total += x` | a lambda of one statement |
| `for i in 0..n`, `for i in 0..=n`, `for i in n - 1..=0 by -1` | counting; the end is worked out again each turn, like `i < xs.length` |
| `for key k in obj` | an object's keys (JavaScript's `for…in`; fine with `none`) |
| `let [a, b] = pair`, `let {x, y: top} = point`, the same in parameters and `for` | taking apart; `[a, b] = [b, a]` assigns |
| `{get size() => n, set size(v) => n = v, [k]: v, "odd-key": 1}` | getters, setters, computed keys |
| `r"\d+"`, `r#"a "raw" string, any lines"#` | raw strings |
| lists, objects and arguments over several lines | a line end may stand for the comma; there a line that starts with `-`, `+`, `(` or `[` is the next item, not more of the one above |
| `0xff`, `12n` | numbers |

**What a build asked for.** These names are settled when a program is built,
not when it runs: `STRICT` (the app says [`policy=strict`](../docs/delivery.md#the-strict-policy)),
`ASK` ([`update=ask`](../docs/delivery.md#updates-that-ask)), `TOGETHER` (a
`richtext` says [`log=`](../docs/kit/richtext.md#several-people-at-once): the
editor's hooks for edits others make), and `SWORKER`:
the part is being written into the service worker's `push.js`
([`on push.received`](../docs/back-end.md#a-push-the-apps-own-code-opens)),
where there is no page (`db`'s store is the scope's, `notify.show` goes through
the worker's own registration). Others the compiler turns on for a side whose code has
a part: `CHARSETS` (`TXB`), `PASSKEY` (a page with both `PKY` and `WK`, which is
given `PKW`: a passkey's result carried to a worker and back with its hidden PRF
output) and `LOGGED` (a back end with `FKL`: a `fail` that said a `log` has it
written on the line of its call).

| | |
|---|---|
| `if STRICT` + a block, and an `else` block or none | The lines of one side are written where the `if` stands, and the other side is not there at all. No `let` and no `fn` under either (a side has no block of its own): call a fn of a part. `if ASK` is the same. |
| `STRICT ? a : b` | The same in an expression: one of the two is written. |
| `node.strictHTML = text` | `node.innerHTML = text`; under `STRICT`, `CSPH(node, text)` (part CSP, [page/delivery.mote](page/delivery.mote)), which makes the text's `style=` and `<style>` count under the policy. For text the runtime wrote itself. The part says `uses CSP`. |

A part's JavaScript holds both sides between marks, and `compiler-fl/sys.fl` keeps
one when a program's runtime is put together. So a program that asked for
neither carries the bytes it carried before these words were there: when
you add a side, hold `mote runtime <part>` against what it printed before
(`mote runtime <part> --strict` prints the other side). Write new behaviour
this way whenever it must cost a page that does not ask for it nothing.

Not there, on purpose: `x++` (write `x += 1`), assignment inside an
expression, the comma operator, `this`, classes, `switch`, `do…while`, labels,
regular-expression literals (`new RegExp(r"\s+", "g")`, made once at the
part's level if it is used in a loop). A statement is a line; put a long
expression in parentheses to carry it over lines.

## What ships

Locals ship under one- and two-letter names; a part's own names ship as
written or as their `as`; fields ship as written or as their `short`. So the
source can say `scheduled`, `observers`, `dispose` and the page still carries
`sch`, `.o`, `disp`. Blocks keep their braces (`if(a){b()}`), which costs a
few bytes over hand-minified code and is always right.
