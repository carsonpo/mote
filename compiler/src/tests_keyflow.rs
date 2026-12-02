//! Key bytes where they would be kept or seen (`H460`, keyflow.rs): each source into each
//! place it may not go, what is followed across fns, `crypto.reveal`, and what must not be said
//! (hashes of public data, public keys, ciphertexts, nonces, handles). And `crypto.hkdf` into a
//! handle (`as: "aes"`, `as: "hkdf"`, `crypto.hkdf.key`): `H461`–`H463`.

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

/// A page with these lines in an action, a state of each kind, and a server fn to call.
fn page(lines: &str) -> String {
    let body: String = lines.lines().map(|l| format!("  {l}\n")).collect();
    format!(
        "state kept = \"\" persist\nstate shown = \"\"\nserver fn send(x: string): string requires anyone\n  return \"\"\n\naction go\n{body}\nbutton \"go\" press=go\ntext shown\n"
    )
}

/// The sources: each gives key bytes.
const SOURCES: &[(&str, &str)] = &[
    ("let k = crypto.hkdf(\"ikm\", {info: \"x\"})?", "what `crypto.hkdf` gave"),
    ("let k = crypto.argon2id(\"pw\", \"a salt of sixteen\", {bytes: true})?", "what `crypto.argon2id(…, {bytes: true})` gave"),
    ("let k = crypto.pbkdf2(\"pw\", \"salt\", {iterations: 1000})?", "what `crypto.pbkdf2` gave"),
    ("let p = crypto.x25519.keyPair()?\nlet k = crypto.x25519.shared(p.private, p.public)?", "what `crypto.x25519.shared` gave"),
    ("let k = (crypto.x25519.keyPair()?).private", "the `private` key of `crypto.x25519.keyPair`"),
    ("let k = (crypto.ed25519.keyPair()?).private", "the `private` key of `crypto.ed25519.keyPair`"),
    ("let p = crypto.mlkem768.keyPair()?\nlet k = p.decaps", "the `decaps` key of `crypto.mlkem768.keyPair`"),
    ("let p = crypto.mlkem768.keyPair()?\nlet k = p.seed", "the `seed` of `crypto.mlkem768.keyPair`"),
    ("let p = crypto.mlkem768.keyPair()?\nlet k = (crypto.mlkem768.encaps(p.encaps)?).shared", "the `shared` of `crypto.mlkem768.encaps`"),
    ("let p = crypto.mlkem768.keyPair()?\nlet e = crypto.mlkem768.encaps(p.encaps)?\nlet k = crypto.mlkem768.decaps(p.decaps, e.ciphertext)?", "what `crypto.mlkem768.decaps` gave"),
    ("let got = passkey.get({})?\nlet k = got.prf.first ?? bytes.new(32)", "a passkey's PRF output (`prf.first`)"),
    ("let got = passkey.get({})?\nlet k = got.prf.second ?? bytes.new(32)", "a passkey's PRF output (`prf.second`)"),
    ("let k = crypto.randomBytes(32)\nlet h = crypto.aes.key(k)?", "random bytes that this program uses as a key"),
];

/// The places: each would keep or show them. (`@` is the value.)
const SINKS: &[(&str, &str)] = &[
    ("kept = @.hex()", "the `persist` state `kept` would keep, in the clear,"),
    ("log(@.hex())", "`log` would write out"),
    ("log.warn(\"made\", {key: @.base64()})", "`log.warn` would write out"),
    ("fail(`no: ${@.hex()}`)?", "`fail` would say, in its words or its data,"),
    ("toast(@.hex())", "`toast` would show"),
    ("shown = @.hex()", "`text` would show"),
    ("send(@.hex())?", "`send` is a `server fn`: this call would send to the back end"),
    ("store.set(\"k\", @.hex())", "`store.set` would keep, in the clear,"),
    ("db.set(\"k\", @)?", "`db.set` would keep, in the clear,"),
];

#[test]
fn each_source_into_each_place_is_refused_and_says_both() {
    for (source, what) in SOURCES {
        for (sink, how) in SINKS {
            let src = page(&format!("{source}\n{}", sink.replace('@', "k")));
            let no = said(&src);
            let want = format!("H460]: {how} key bytes: {what}");
            assert!(no.contains(&want), "{source} / {sink}: wanted {want:?}\n{no}\n{src}");
            assert!(no.contains("crypto.reveal(it)"), "{no}");
        }
    }
}

#[test]
fn made_of_a_key_is_a_key_and_what_the_host_made_of_it_is_not() {
    let k = "let k = crypto.hkdf(\"ikm\")?\n";
    // Sliced, joined, written out, put in text, a record, a list.
    for made in [
        "k.slice(0, 4).hex()",
        "bytes.join([bytes.new(1), k]).base64()",
        "`${k.base64url()}`",
        "\"key \" + k.hex()",
        "String(k)",
        "[k][0].hex()",
        "(true ? k : bytes.new(32)).hex()",
    ] {
        let no = said(&page(&format!("{k}log({made})")));
        assert!(no.contains("H460]: `log` would write out key bytes"), "{made}\n{no}");
    }
    let no = said(&page(&format!("{k}log.info(\"x\", {{inner: {{k}}}})")));
    assert!(no.contains("H460]"), "{no}");
    // A hash of it, a seal with it, a handle of it, a signature, a MAC, its length, a comparison.
    for made in [
        "crypto.hash(k)?",
        "crypto.aes.seal(k, crypto.randomBytes(12), \"note\")?.hex()",
        "crypto.hmac(k, \"data\")?.hex()",
        "`${k.length} bytes`",
        "`${k == bytes.new(32)}`",
        "`${crypto.equal(k, bytes.new(32))}`",
    ] {
        ok(&page(&format!("{k}log({made})\nkept = {made}\nshown = {made}")));
    }
    ok(&page("let h = crypto.aes.key(crypto.hkdf(\"ikm\")?)?\ndb.set(\"vault\", h)?"));
}

#[test]
fn public_parts_and_public_data_are_not_said() {
    // Public keys, ciphertexts, nonces kept beside them, hashes of public data, a signature.
    ok(&page(
        "let p = crypto.x25519.keyPair()?\nkept = p.public.hex()\nlog(p.public.hex())\nshown = p.public.base64()\nsend(p.public.hex())?",
    ));
    ok(&page("let p = crypto.ed25519.keyPair()?\nlet s = crypto.ed25519.sign(p.private, \"hi\")?\nkept = `${p.public.hex()}.${s.hex()}`\nsend(s.hex())?"));
    ok(&page("let p = crypto.mlkem768.keyPair()?\nlet e = crypto.mlkem768.encaps(p.encaps)?\nkept = p.encaps.base64()\nsend(e.ciphertext.base64())?"));
    ok(&page("let n = crypto.randomBytes(12)\nlet sealed = crypto.aes.seal(crypto.aes.key(crypto.randomBytes(32))?, n, \"x\")?\nkept = bytes.join([n, sealed]).base64()\nsend(n.hex())?"));
    ok(&page("kept = crypto.hash(\"public words\")?\nshown = crypto.random(16)\nlog(crypto.randomBytes(16).hex())"));
    ok(&page("let got = passkey.get({})?\nkept = got.id\nsend(got.signature)?\nlog(got.prf.first == none)"));
    // A password's argon2id hash (hex, a verifier) is not a key.
    ok(&page("kept = crypto.argon2id(\"pw\", \"a salt of sixteen\")?"));
}

#[test]
fn random_bytes_are_a_key_only_where_they_are_used_as_one() {
    // Used as a nonce: free. Used as a key (here, in another fn): kept bytes are refused.
    ok(&page("let n = crypto.randomBytes(32)\nkept = n.hex()"));
    let src = "state kept = \"\" persist\nfn sealWith(key: bytes, note: string): bytes\n  return crypto.aes.seal(key, crypto.randomBytes(12), note)?\nfn newKey(): bytes = crypto.randomBytes(32)\naction go\n  let k = newKey()\n  let s = sealWith(k, \"x\")?\n  kept = k.hex()\nbutton \"go\" press=go\n";
    let no = said(src);
    assert!(no.contains("H460]: the `persist` state `kept` would keep, in the clear, key bytes: random bytes that this program uses as a key"), "{no}");
    // A state of random bytes used as a key anywhere.
    let no = said("state k = crypto.randomBytes(32) persist\naction go\n  let s = crypto.aes.seal(k, crypto.randomBytes(12), \"x\")?\nbutton \"go\" press=go\n");
    assert!(no.contains("H460]: the `persist` state `k` would keep"), "{no}");
}

#[test]
fn it_is_followed_through_fns_and_components() {
    // Through what a fn gives back (twice over), and into a fn that logs what it is handed.
    let src = "state shown = \"\"\nfn wrap(out: bytes): bytes\n  return crypto.hkdf(out, {info: \"wrap\"})?\nfn twice(b: bytes): bytes = wrap(b)?\nfn say(what: bytes)\n  log(what.hex())\naction go\n  let k = twice(bytes.new(32))?\n  say(k)\n  shown = `${k.length}`\nbutton \"go\" press=go\ntext shown\n";
    let no = said(src);
    assert!(
        no.contains("H460]: `log` would write out key bytes: `what`, which is handed key bytes where `say` is called"),
        "{no}"
    );
    assert_eq!(no.matches("H460").count(), 1, "{no}");
    // What a fn gives back of its argument is the argument's: a public key in, a public key out.
    ok("state shown = \"\"\nfn hexOf(b: bytes): string = b.hex()\naction go\n  let p = crypto.x25519.keyPair()?\n  shown = hexOf(p.public)\nbutton \"go\" press=go\ntext shown\n");
    let no = said("state shown = \"\"\nfn hexOf(b: bytes): string = b.hex()\naction go\n  let p = crypto.x25519.keyPair()?\n  shown = hexOf(p.private)\nbutton \"go\" press=go\ntext shown\n");
    assert!(no.contains("H460]: `text` would show key bytes: the `private` key of `crypto.x25519.keyPair`"), "{no}");
    // A component's prop, shown inside it.
    let no = said("component Show(v: string)\n  text v\nstate k = \"\"\naction go\n  k = (crypto.hkdf(\"ikm\")?).hex()\nbutton \"go\" press=go\nShow v=k\n");
    assert!(
        no.contains("H460]: `text` would show key bytes: `v`, which is handed key bytes where `Show` is called"),
        "{no}"
    );
    // In a worker (`off fn`) and on the back end alike.
    let no = said("off fn work(): string\n  let k = crypto.hkdf(\"ikm\")?\n  log(k.hex())\n  return \"\"\naction go\n  work()?\nbutton \"go\" press=go\n");
    assert!(no.contains("H460]: `log` would write out key bytes"), "{no}");
    let no = said("server fn work(): string requires anyone\n  let k = crypto.hkdf(secret(\"MASTER\"), {info: \"x\"})?\n  fail(`no ${k.hex()}`)?\n  return \"\"\naction go\n  work()?\nbutton \"go\" press=go\n");
    assert!(no.contains("H460]: `fail` would say, in its words or its data, key bytes"), "{no}");
    // A server fn's own call of another server fn sends nothing to the back end.
    ok("server fn a(k: string): string requires anyone\n  return \"\"\nserver fn b(): string requires anyone\n  let k = crypto.hkdf(secret(\"M\"))?\n  return a(k.hex())?\naction go\n  b()?\nbutton \"go\" press=go\n");
}

#[test]
fn reveal_says_it_is_meant() {
    let html =
        ok(&page("let k = crypto.hkdf(\"ikm\")?\nshown = crypto.reveal(k).hex()\nkept = crypto.reveal(k.hex())"));
    // (Nothing is added at run time: it is the value.)
    assert!(!html.contains("reveal"), "{html}");
    let no = said(&page("let h = crypto.aes.key(crypto.randomBytes(32))?\nlet x = crypto.reveal(h)"));
    assert!(no.contains("H463]: `crypto.reveal` is given a key the host keeps"), "{no}");
}

#[test]
fn hkdf_into_a_handle() {
    // `as: "aes"`: what crypto.aes takes; it may go where key bytes may not.
    let html = ok(&page(
        "let k = crypto.hkdf(\"ikm\", {salt: \"s\", info: \"notes\", as: \"aes\"})?\nlet s = crypto.aes.seal(k, crypto.randomBytes(12), \"x\")?\ndb.set(\"k\", k)?\nlog(k)",
    ));
    assert!(html.contains("deriveKey"), "the part that derives a handle is there");
    // `crypto.hkdf.key` and `as: "hkdf"`: material to derive from, kept by the host.
    ok(&page("let m = crypto.hkdf.key(crypto.randomBytes(32))?\nlet next = crypto.hkdf(m, {info: \"level 2\", as: \"hkdf\"})?\nlet k = crypto.hkdf(next, {info: \"notes\", as: \"aes\"})?\nlet s = crypto.aes.seal(k, crypto.randomBytes(12), \"x\")?\ndb.set(\"m\", m)?"));
    // Bytes from a handle are bytes, and a key.
    let no = said(&page("let m = crypto.hkdf.key(crypto.randomBytes(32))?\nlog(crypto.hkdf(m)?.hex())"));
    assert!(no.contains("H460]"), "{no}");
    // The wrong handle, each way.
    let no = said(&page(
        "let m = crypto.hkdf.key(crypto.randomBytes(32))?\nlet s = crypto.aes.seal(m, crypto.randomBytes(12), \"x\")?",
    ));
    assert!(no.contains("H462]: `crypto.aes.seal`'s key is an AES key, and this is HKDF key material"), "{no}");
    let no = said(&page("let k = crypto.hkdf(\"ikm\", {as: \"aes\"})?\nlet m = crypto.hkdf(k, {info: \"x\"})?"));
    assert!(no.contains("H462]: `crypto.hkdf`'s key material is a text, bytes or what `crypto.hkdf.key` gave, and this is an AES key"), "{no}");
    // `as` written out, and an AES key of 32 bytes.
    let no = said(&page("let w = \"aes\"\nlet k = crypto.hkdf(\"ikm\", {as: w})?"));
    assert!(no.contains("H461]: `crypto.hkdf`'s `as` is written out"), "{no}");
    let no = said(&page("let k = crypto.hkdf(\"ikm\", {as: \"rsa\"})?"));
    assert!(
        no.contains("H461]: `crypto.hkdf` gives a handle `as: \"aes\"` or `as: \"hkdf\"`, and this says \"rsa\""),
        "{no}"
    );
    let no = said(&page("let k = crypto.hkdf(\"ikm\", {length: 16, as: \"aes\"})?"));
    assert!(no.contains("H461]: an AES key from `crypto.hkdf` is 32 bytes (AES-256), and this asks for 16"), "{no}");
    ok(&page("let k = crypto.hkdf(\"ikm\", {length: 32, as: \"aes\"})?\nlet s = crypto.aes.open(k, crypto.randomBytes(12), bytes.new(20))?"));
}

/// A program with these lines after a persist state, a fn to call, and an action to hold `go`.
fn with_fns(fns: &str, go: &str) -> String {
    let body: String = go.lines().map(|l| format!("  {l}\n")).collect();
    format!("state kept = \"\" persist\nserver fn send(x: json): string requires anyone\n  return \"\"\n{fns}\naction go\n{body}button \"go\" press=go\n")
}

#[test]
fn a_helper_handed_a_key_in_one_call_gives_it_back_in_that_call_only() {
    // A helper that joins pieces: key material in one call, public pieces in another.
    let fns = "fn cat(parts: bytes[]): bytes = bytes.join(parts)\nfn aad(kind: string, id: bytes): bytes = cat([bytes(\"v1/\"), bytes(kind), id])";
    ok(&with_fns(
        fns,
        "let k = crypto.hkdf(\"ikm\")?\nlet ikm = cat([k, bytes(\"more\")])\nlet a = aad(\"note\", crypto.randomBytes(16))\nlet sealed = crypto.aes.seal(cat([ikm]), crypto.randomBytes(12), \"x\", {aad: a})?\nkept = cat([a, sealed]).base64()\nsend({aad: a, sealed})?\nlog(cat([bytes(\"public\"), a]).hex())",
    ));
    // The call that is handed the key still gives it back.
    let no = said(&with_fns(
        fns,
        "let k = crypto.hkdf(\"ikm\")?\nlet a = cat([bytes(\"x\"), bytes(\"y\")])\nkept = cat([a, k]).hex()",
    ));
    assert!(
        no.contains("H460]: the `persist` state `kept` would keep, in the clear, key bytes: what `crypto.hkdf` gave"),
        "{no}"
    );
    assert_eq!(no.matches("H460").count(), 1, "{no}");
    // Random bytes a helper makes are each call's own: used as a key in one, a nonce in another.
    let fns = "fn fresh(): bytes = crypto.randomBytes(32)";
    ok(&with_fns(
        fns,
        "let k = fresh()\nlet n = fresh()\nlet s = crypto.aes.seal(k, n.slice(0, 12), \"x\")?\nkept = n.hex()",
    ));
    let no = said(&with_fns(
        fns,
        "let k = fresh()\nlet n = fresh()\nlet s = crypto.aes.seal(k, n.slice(0, 12), \"x\")?\nkept = k.hex()",
    ));
    assert!(no.contains("random bytes that this program uses as a key"), "{no}");
    // A helper that makes its own and uses them as a key: every call's are a key.
    let no = said(&with_fns(
        "fn fresh(): bytes\n  let k = crypto.randomBytes(32)\n  let s = crypto.aes.seal(k, crypto.randomBytes(12), \"x\")?\n  return k",
        "kept = fresh().hex()",
    ));
    assert!(no.contains("random bytes that this program uses as a key"), "{no}");
}

#[test]
fn a_fn_that_seals_or_signs_with_a_key_gives_back_a_ciphertext_or_a_signature() {
    let fns = "fn cat(parts: bytes[]): bytes = bytes.join(parts)\nfn seal(key: bytes, plain: bytes): bytes\n  let n = crypto.randomBytes(12)\n  return cat([bytes.of([1]), n, crypto.aes.seal(key, n, plain, {aad: cat([bytes(\"kind\")])})?])\nfn sign(seed: bytes, body: bytes): bytes = crypto.ed25519.sign(seed, cat([bytes(\"sig/\"), body]))?\nfn tag(key: bytes, body: bytes): string = crypto.hmac(key, body)?.hex()";
    ok(&with_fns(
        fns,
        "let k = crypto.hkdf(\"ikm\")?\nlet seed = crypto.randomBytes(32)\nlet ct = seal(k, bytes(\"note\"))?\nlet sig = sign(seed, ct)?\nkept = cat([ct, sig]).base64()\nsend({ct, sig, mac: tag(k, ct)?, pub: crypto.ed25519.keyPair(seed)?.public})?\nlog(seal(seed, bytes(\"x\"))?.hex())",
    ));
    // What gives the key itself back is still said.
    let no = said(&with_fns(
        "fn keep(key: bytes, plain: bytes): json = {ct: crypto.aes.seal(key, crypto.randomBytes(12), plain)?, key}",
        "let k = crypto.hkdf(\"ikm\")?\nlet got = keep(k, bytes(\"x\"))?\nsend(got.ct)?\nsend(got)?",
    ));
    assert_eq!(no.matches("H460").count(), 1, "{no}");
    assert!(
        no.contains(
            "H460]: `send` is a `server fn`: this call would send to the back end key bytes: what `crypto.hkdf` gave"
        ),
        "{no}"
    );
    assert!(no.contains("in its field `key`"), "{no}");
}

#[test]
fn a_record_keeps_its_fields_apart_through_fns_states_and_lists() {
    // A hash beside a key, made in a fn and handed to another: the hash goes, the key does not.
    let fns = "fn keysOf(ikm: bytes): json\n  let loc = crypto.hkdf(ikm, {info: \"loc\"})?\n  return {loc, loginId: crypto.hash(loc)?, pub: crypto.x25519.keyPair(loc)?.public}\nfn idOf(keys: json): string = `${keys.loginId}`\nfn signIn(keys: json)\n  send({id: keys.loginId, pub: keys.pub})?\n  log(\"in\", idOf(keys))";
    ok(&with_fns(fns, "let keys = keysOf(bytes(\"pw\"))?\nsignIn(keys)?\nkept = keys.loginId\nlet all = [keys]\nfor k in all\n  log(k.loginId)\nsend({...keys, loc: none}.loginId)?"));
    let no = said(&with_fns(
        &format!("{fns}\nfn leak(keys: json)\n  log(keys.loc.hex())"),
        "let keys = keysOf(bytes(\"pw\"))?\nsignIn(keys)?\nleak(keys)\nlet all = [keys]\nfor k in all\n  kept = k.loc.hex()",
    ));
    assert!(
        no.contains("H460]: `log` would write out key bytes: `keys`, which is handed key bytes where `leak` is called"),
        "{no}"
    );
    assert!(
        no.contains("H460]: the `persist` state `kept` would keep, in the clear, key bytes: what `crypto.hkdf` gave"),
        "{no}"
    );
    assert_eq!(no.matches("H460").count(), 2, "{no}");
    // A passkey's id beside its PRF output.
    ok(&with_fns(
        "fn madePublic(made: json): json = {id: made.id, type: made.type}",
        "let made = passkey.create({extensions: {prf: {eval: {first: bytes.new(32)}}}})?\nlet prf = made.prf.first ?? bytes.new(32)\nlet both = {id: made.id, prf}\nsend({id: both.id, made: madePublic(made)})?\nkept = both.id",
    ));
}

#[test]
fn a_fn_that_calls_itself_is_followed() {
    let no = said(&with_fns(
        "fn again(k: bytes, n: number): bytes = n == 0 ? k : again(bytes.join([k]), n - 1)\nfn one(k: bytes, n: number): bytes = n == 0 ? k : other(k, n)\nfn other(k: bytes, n: number): bytes = one(k.slice(0), n - 1)",
        "let k = crypto.hkdf(\"ikm\")?\nkept = again(k, 3).hex()\nlog(one(k, 2).hex())\nlog(one(bytes(\"public\"), 2).hex())",
    ));
    assert!(no.contains("H460]: the `persist` state `kept` would keep"), "{no}");
    assert!(no.contains("H460]: `log` would write out key bytes"), "{no}");
    assert_eq!(no.matches("H460").count(), 2, "{no}");
}

#[test]
fn it_says_the_way_the_bytes_went_and_which_argument() {
    let src = with_fns(
        "fn cat(parts: bytes[]): bytes = bytes.join(parts)\nfn hexOf(b: bytes): string = b.hex()",
        "let ikm = crypto.hkdf(\"ikm\")?\nlet both = cat([ikm, bytes(\"salt\")])\nlog(\"made\", hexOf(both))",
    );
    let no = said(&src);
    assert!(
        no.contains("H460]: `log` would write out key bytes: what `crypto.hkdf` gave (line 7) → `ikm` → `cat(…)` (its argument 1) → `both` → `hexOf(…)` (its argument 1), in argument 2 of 2"),
        "{no}"
    );
    // A field of a record, and a fn's own bytes.
    let no = said(&with_fns(
        "fn derive(ikm: bytes): json\n  let k = crypto.hkdf(ikm)?\n  return {key: k, id: crypto.hash(k)?}",
        "let d = derive(bytes(\"x\"))?\nsend({id: d.id, key: d.key})?",
    ));
    assert!(
        no.contains("H460]: `send` is a `server fn`: this call would send to the back end key bytes: what `crypto.hkdf` gave (line 5) → `derive(…)` → `d.key`, in its field `key`"),
        "{no}"
    );
    // A parameter: where its fn is called with key bytes, and what they were there.
    let no = said(&with_fns("fn say(what: bytes)\n  log(what.hex())", "let k = crypto.hkdf(\"ikm\")?\nsay(k)"));
    assert!(
        no.contains("H460]: `log` would write out key bytes: `what`, which is handed key bytes where `say` is called (line 8: what `crypto.hkdf` gave (line 7))"),
        "{no}"
    );
}

/// A passkey's result handed to a fn that runs in a worker keeps its hidden PRF output: part PKW
/// and the worker pool's `if PASSKEY` side, in a page with both passkeys and workers only.
#[test]
fn a_passkeys_result_goes_to_a_worker_with_its_prf_output() {
    let both = ok("state n = 0\noff fn len(made: json): number\n  let first: bytes? = made.prf.first\n  return first?.length ?? 0\naction go\n  let made = passkey.create({})?\n  n = len(made)\nbutton \"go\" press=go\ntext `${n}`\n");
    assert!(both.contains("pkyw=") && both.contains("pkyx="), "{both}");
    // (The worker is handed the fn that carries it, and the pool sends and takes through it.)
    assert!(both.contains("pkyw}") || both.contains(",pkyw"), "{both}");
    assert!(
        both.contains("pkyx(") && both.contains("postMessage([d,pkyw(k,true)") && both.contains("pkyh=1"),
        "{both}"
    );
    // Passkeys and no worker, or a worker and no passkeys: neither.
    let alone = ok(
        "state n = \"\"\naction go\n  let made = passkey.create({})?\n  n = made.id\nbutton \"go\" press=go\ntext n\n",
    );
    assert!(!alone.contains("pkyw") && !alone.contains("pkyh"), "{alone}");
    let workers = ok("state n = 0\noff fn sum(xs: number[]): number\n  let t = 0\n  for x in xs\n    t += x\n  return t\naction go\n  n = sum([1, 2])\nbutton \"go\" press=go\ntext `${n}`\n");
    assert!(!workers.contains("pky"), "{workers}");
}
