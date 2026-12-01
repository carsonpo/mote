//! The batteries `crypto` is made of that are Mote's own code, natively, against the published
//! vectors of their standards: ML-KEM-768 (NIST's ACVP vectors, and C2SP's CCTV: strcmp,
//! unluckysample, and every encapsulation key out of range), SHA-3 and
//! SHAKE (the Keccak team's ShortMsgKAT), BLAKE2b (BLAKE2's own known answers), Argon2id (the
//! reference implementation's known answer and its tests), and the proof-of-work search's SHA-256.
//! The vector files are fetched, not kept in the repository: `sh tests/crypto/fetch.sh`
//! (tests/crypto/README.md). Where they are not there, the tests that read them say so on one
//! line each and pass; the others run.

use crate::api::{parse, Json};
use crate::build::{compile, compile_str, Mode};

fn ok(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// A program with a back end, built as files: its page and its back end's module.
fn built(name: &str, src: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("mote-crypto-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.mote"), src).unwrap();
    let out = compile(&dir.join("app.mote"), Mode::Pwa);
    let _ = std::fs::remove_dir_all(&dir);
    match out {
        Ok(o) => (o.html, o.server.map(|s| s.0).unwrap_or_default()),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

#[path = "../../batteries/argon2/core.rs"]
#[allow(dead_code)]
mod argon2;
#[path = "../../batteries/mlkem/core.rs"]
#[allow(dead_code, clippy::needless_range_loop)]
mod mlkem;
#[path = "../../batteries/pow/core.rs"]
#[allow(dead_code, clippy::needless_range_loop)]
mod pow;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn text<'a>(j: &'a Json, key: &str) -> &'a str {
    match j.get(key) {
        Json::Str(s) => s,
        other => panic!("{key} is {other:?}"),
    }
}

fn bytes(j: &Json, key: &str) -> Vec<u8> {
    unhex(text(j, key))
}

fn pair(seed: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let (mut ek, mut dk) = ([0u8; mlkem::EK], [0u8; mlkem::DK]);
    mlkem::keygen(seed.try_into().unwrap(), &mut ek, &mut dk);
    (ek.to_vec(), dk.to_vec())
}

fn encaps(ek: &[u8], m: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let (mut ct, mut ss) = ([0u8; mlkem::CT], [0u8; 32]);
    mlkem::encaps(ek, m.try_into().unwrap(), &mut ct, &mut ss).then(|| (ct.to_vec(), ss.to_vec()))
}

fn decaps(dk: &[u8], ct: &[u8]) -> Option<Vec<u8>> {
    let mut ss = [0u8; 32];
    mlkem::decaps(dk, ct.try_into().unwrap(), &mut ss).then(|| ss.to_vec())
}

fn sha3(kind: u32, data: &[u8], len: usize) -> String {
    let mut out = vec![0u8; len];
    mlkem::hash(kind, &[data], &mut out);
    hex(&out)
}

/// The files of published vectors `test` reads, from tests/crypto/vectors/; or, where that folder
/// has not been fetched, one line on the terminal saying the test did not run, and `None`.
fn vectors(test: &str, names: &[&str]) -> Option<Vec<String>> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/crypto/vectors");
    let mut out = vec![];
    for name in names {
        match std::fs::read_to_string(dir.join(name)) {
            Ok(text) => out.push(text),
            Err(_) => {
                // (Written past the test harness's capture, so that it is seen when the test passes.)
                use std::io::Write;
                let _ = writeln!(
                    std::io::stderr(),
                    "{test}: did not run: tests/crypto/vectors/{name} is not there (`sh tests/crypto/fetch.sh` fetches the published vectors)"
                );
                return None;
            }
        }
    }
    Some(out)
}

/// The records of a known-answer file of `Name = value` lines, a blank line after each.
fn records(text: &str) -> Vec<Vec<(String, String)>> {
    let mut out = vec![];
    let mut one: Vec<(String, String)> = vec![];
    for line in text.lines() {
        if let Some((name, value)) = line.split_once(" = ") {
            one.push((name.trim().to_string(), value.trim().to_string()));
        } else if line.trim().is_empty() && !one.is_empty() {
            out.push(std::mem::take(&mut one));
        }
    }
    if !one.is_empty() {
        out.push(one);
    }
    out
}

fn field<'a>(record: &'a [(String, String)], name: &str) -> &'a str {
    &record.iter().find(|f| f.0 == name).unwrap_or_else(|| panic!("no {name} in {record:?}")).1
}

#[test]
fn sha3_and_shake_match_the_keccak_teams_kats() {
    let names = [
        "ShortMsgKAT_SHA3-256.txt",
        "ShortMsgKAT_SHA3-512.txt",
        "ShortMsgKAT_SHAKE128.txt",
        "ShortMsgKAT_SHAKE256.txt",
    ];
    let Some(files) = vectors("sha3_and_shake_match_the_keccak_teams_kats", &names) else { return };
    for (kind, file) in files.iter().enumerate() {
        let mut done = 0;
        for r in records(file) {
            // (Messages of whole bytes: the files also hold messages of bits.)
            let bits: usize = field(&r, "Len").parse().unwrap();
            if bits % 8 != 0 {
                continue;
            }
            let data = &unhex(field(&r, "Msg"))[..bits / 8];
            let want = if kind < 2 { field(&r, "MD") } else { field(&r, "Squeezed") }.to_lowercase();
            assert_eq!(sha3(kind as u32, data, want.len() / 2), want, "{} of {} bytes", names[kind], bits / 8);
            done += 1;
        }
        assert_eq!(done, 256, "{}", names[kind]);
    }
    // FIPS 202's own: the empty message.
    assert_eq!(sha3(0, b"", 32), "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a");
}

#[test]
fn mlkem768_matches_nist_acvp() {
    let Some(files) = vectors("mlkem768_matches_nist_acvp", &["acvp-mlkem-keygen.json", "acvp-mlkem-encapdecap.json"])
    else {
        return;
    };
    let files: Vec<Json> = files.iter().map(|f| parse(f).unwrap()).collect();
    let tests = |which: &str| -> Vec<&Json> {
        files
            .iter()
            .flat_map(|f| f.get("testGroups").arr())
            .filter(|g| text(g, "parameterSet") == "ML-KEM-768")
            .filter(|g| match g.get("function") {
                Json::Str(f) => f == which,
                _ => which == "keyGen",
            })
            .flat_map(|g| g.get("tests").arr())
            .collect()
    };
    let low = |t: &Json, key: &str| text(t, key).to_lowercase();
    assert_eq!(tests("keyGen").len(), 25);
    for t in tests("keyGen") {
        let (ek, dk) = pair(&[bytes(t, "d"), bytes(t, "z")].concat());
        assert_eq!(hex(&ek), low(t, "ek"));
        assert_eq!(hex(&dk), low(t, "dk"));
    }
    assert_eq!(tests("encapsulation").len(), 25);
    for t in tests("encapsulation") {
        let (ct, ss) = encaps(&bytes(t, "ek"), &bytes(t, "m")).unwrap();
        assert_eq!(hex(&ct), low(t, "c"));
        assert_eq!(hex(&ss), low(t, "k"));
    }
    assert_eq!(tests("decapsulation").len(), 10);
    for t in tests("decapsulation") {
        assert_eq!(hex(&decaps(&bytes(t, "dk"), &bytes(t, "c")).unwrap()), low(t, "k"), "{}", text(t, "reason"));
    }
    for t in tests("encapsulationKeyCheck") {
        assert_eq!(mlkem::check_ek(&bytes(t, "ek")), *t.get("testPassed") == Json::Bool(true), "{}", text(t, "reason"));
    }
    for t in tests("decapsulationKeyCheck") {
        assert_eq!(mlkem::check_dk(&bytes(t, "dk")), *t.get("testPassed") == Json::Bool(true), "{}", text(t, "reason"));
    }
    assert_eq!(tests("encapsulationKeyCheck").len() + tests("decapsulationKeyCheck").len(), 20);
}

#[test]
fn mlkem768_matches_cctv() {
    let names = ["cctv-mlkem768-strcmp.txt", "cctv-mlkem768-unluckysample.txt", "cctv-mlkem768-modulus.txt"];
    let Some(files) = vectors("mlkem768_matches_cctv", &names) else { return };
    // A ciphertext a comparison that stops at a zero byte would take for the one expected.
    for r in records(&files[0]) {
        assert_eq!(hex(&decaps(&unhex(field(&r, "dk")), &unhex(field(&r, "c"))).unwrap()), field(&r, "K"));
    }
    // Encapsulation to a key whose matrix takes unusually many reads of SHAKE128 to sample. (Its
    // keys were made by FIPS 203's draft, whose key generation hashed d alone: the standard makes
    // others from that d and z. The matrix is sampled from the key's public seed, so encapsulation
    // to that key still meets it.)
    for r in records(&files[1]) {
        let (ct, ss) = encaps(&unhex(field(&r, "ek")), &unhex(field(&r, "m"))).unwrap();
        assert_eq!(hex(&ct), field(&r, "c"));
        assert_eq!(hex(&ss), field(&r, "K"));
        assert_eq!(hex(&decaps(&unhex(field(&r, "dk")), &ct).unwrap()), field(&r, "K"));
    }
    // Every key with one coefficient out of range (q to 4095, at every place): refused.
    let mut refused = 0;
    for line in files[2].lines().filter(|l| !l.trim().is_empty()) {
        let ek = unhex(line.trim());
        assert!(!mlkem::check_ek(&ek), "key {refused}");
        assert!(encaps(&ek, &[0; 32]).is_none());
        refused += 1;
    }
    assert_eq!(refused, 780);
}

#[test]
fn mlkem768_reduces_and_compresses_as_division_does() {
    // Every reduction and every Compress here is a multiplication and a shift: held to the
    // division it stands for, over everything it can be given.
    for d in [1u32, 4, 10] {
        for x in 0..3329u32 {
            let true_one = (((x << d) + 1664) / 3329) & ((1 << d) - 1);
            assert_eq!(mlkem::compress(x as u16, d) as u32, true_one);
        }
    }
    for x in (0..=u32::MAX).step_by(9973).chain([u32::MAX, 3328, 3329, 3330, 2 * 3329 - 1, 2 * 3329]) {
        assert_eq!(mlkem::red(x), x % 3329);
    }
}

#[test]
fn pow_sha256_matches_fips_180_4() {
    // FIPS 180-4's two-block message (56 bytes), and one of 119 bytes that ends a block's padding.
    assert_eq!(
        hex(&pow::sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_eq!(hex(&pow::sha256(b"abcd")), "88d4266fd4e6338d13b845fcf289579d209c897823b9217da3e161936f031589");
}

#[test]
fn pow_finds_what_it_says() {
    for len in [4usize, 20, 55, 56, 59, 60, 63, 64, 67, 68, 100, 119, 120, 128, 200] {
        let mut msg: Vec<u8> = (0..len).map(|i| (i * 7 + len) as u8).collect();
        let found = pow::search(&mut msg, 10, 0, 1 << 20).expect("ten bits within a million tries");
        assert_eq!(msg[len - 4..], found.to_be_bytes());
        let h = pow::sha256(&msg);
        assert!(h[0] == 0 && h[1] >> 6 == 0, "{len}: {}", hex(&h));
        // (And it is the first: no count before it does.)
        for earlier in 0..found {
            msg[len - 4..].copy_from_slice(&earlier.to_be_bytes());
            let h = pow::sha256(&msg);
            assert!(!(h[0] == 0 && h[1] >> 6 == 0));
        }
    }
    // None where none of the tries does; and a message too short to hold a count.
    let mut msg = *b"a prefix and then 0000";
    assert_eq!(pow::search(&mut msg, 40, 0, 1000), None);
    assert_eq!(pow::search(&mut [0u8; 3], 0, 0, 10), None);
}

#[test]
fn blake2b_matches_blake2_own_kat() {
    let Some(files) = vectors("blake2b_matches_blake2_own_kat", &["blake2-kat.json"]) else { return };
    let mut done = 0;
    for c in parse(&files[0]).unwrap().arr() {
        // (BLAKE2b's with no key: the battery's BLAKE2b takes none, as Argon2id asks for none.)
        if text(c, "hash") != "blake2b" || !text(c, "key").is_empty() {
            continue;
        }
        let mut out = vec![0u8; text(c, "out").len() / 2];
        let mut b = argon2::Blake2b::new(out.len());
        b.update(&bytes(c, "in"));
        b.finish(&mut out);
        assert_eq!(hex(&out), text(c, "out"));
        done += 1;
    }
    assert_eq!(done, 256);
    // RFC 7693's own (Appendix A): BLAKE2b-512 of "abc".
    let mut out = [0u8; 64];
    let mut b = argon2::Blake2b::new(64);
    b.update(b"abc");
    b.finish(&mut out);
    assert_eq!(hex(&out), "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923");
}

#[test]
fn argon2id_matches_the_reference() {
    let Some(files) = vectors("argon2id_matches_the_reference", &["argon2id-kat.txt", "argon2-test.c"]) else {
        return;
    };
    let run = |password: &[u8], salt: &[u8], secret: &[u8], data: &[u8], t: u32, m: u32, p: u32, len: usize| {
        let mut mem = vec![0u64; argon2::blocks(m, p) * 128];
        let mut out = vec![0u8; len];
        argon2::argon2id(password, salt, secret, data, t, m, p, &mut mem, &mut out);
        hex(&out)
    };
    // kats/argon2id: one hash, its parameters and inputs on lines of their own.
    let kat = &files[0];
    let line = |label: &str| -> &str {
        let at = kat.find(&format!("\n{label}")).unwrap_or_else(|| panic!("no {label}")) + 1 + label.len();
        kat[at..].lines().next().unwrap().trim()
    };
    let spaced = |l: &str| unhex(&l[l.find(':').map_or(0, |c| c + 1)..].replace(' ', ""));
    let shape: Vec<u32> = line("Memory: ")
        .split(", ")
        .map(|p| p.split(": ").last().unwrap().split(' ').next().unwrap().parse().unwrap())
        .collect();
    let tag = spaced(line("Tag: "));
    let (password, salt) = (spaced(line("Password[")), spaced(line("Salt[")));
    let (secret, data) = (spaced(line("Secret[")), spaced(line("Associated data[")));
    assert_eq!(run(&password, &salt, &secret, &data, shape[1], shape[0], shape[2], shape[3] as usize), hex(&tag));
    // src/test.c: hashtest(version, t, log2 of m, p, password, salt, the hash in hex, its encoded form, …).
    let mut done = 0;
    for piece in files[1].split("hashtest(version, ").skip(1) {
        let parts: Vec<&str> = piece.split('"').collect();
        if parts.len() < 8 || !parts[7].starts_with("$argon2id$") {
            continue;
        }
        let n: Vec<u32> = parts[0].split(',').take(3).map(|s| s.trim().parse().unwrap()).collect();
        assert_eq!(
            run(parts[1].as_bytes(), parts[3].as_bytes(), &[], &[], n[0], 1 << n[1], n[2], 32),
            parts[5],
            "{piece}"
        );
        done += 1;
    }
    assert_eq!(done, 8);
}

const PAGE: &str = "state said = \"\"\naction go\n  said = work(bytes(\"k\"))?\nbutton \"Go\" press=go\ntext said\n";

#[test]
fn the_calls_compile_to_the_host_and_to_batteries() {
    let h = ok(&format!(
        "fn work(k: bytes): string\n  let sealed = crypto.aes.seal(k, crypto.randomBytes(12), \"x\", {{aad: \"a\"}})?\n  let pair = crypto.x25519.keyPair()?\n  let both = crypto.x25519.shared(pair.private, pair.public)?\n  let signer = crypto.ed25519.keyPair(k)?\n  let ok = crypto.ed25519.verify(signer.public, \"m\", crypto.ed25519.sign(signer.private, \"m\")?)?\n  return `${{sealed.length}} ${{both.length}} ${{ok}}`\n{PAGE}"
    ));
    // The host's own, called where they are written: no worker, and no battery in the page.
    for call in ["AES(0,", "RNB(12)", "X25(0,", "X25(1,", "EDS(0,", "EDS(1,", "EDS(2,"] {
        assert!(h.contains(call), "{call}: {h}");
    }
    assert!(!h.contains("KEMW") && !h.contains("POWW") && !h.contains("A2W"), "{h}");
    // ML-KEM, the search and argon2id are batteries, in the worker pool.
    let h = ok(&format!(
        "fn work(k: bytes): string\n  let pair = crypto.mlkem768.keyPair()?\n  let sent = crypto.mlkem768.encaps(pair.encaps)?\n  let got = crypto.mlkem768.decaps(pair.decaps, sent.ciphertext)?\n  let nonce = crypto.pow(k, {{bits: 4}})?\n  let raw = crypto.argon2id(k, \"saltsalt\", {{bytes: true}})?\n  let hex = crypto.argon2id(k, \"saltsalt\")?\n  return `${{got.length + nonce.length + raw.length}}${{hex.toUpperCase()}}`\n{PAGE}"
    ));
    for call in ["W(\"KEM\",[0,", "W(\"KEM\",[1,", "W(\"KEM\",[2,", "W(\"POW\",[", "W(\"A2\",["] {
        assert!(h.contains(call), "{call}: {h}");
    }
    assert!(h.contains("KEM,KEMW:\"") && h.contains("POW,POWW:\"") && h.contains("A2,A2W:\""), "{h}");
    // SHA-3 and BLAKE2b, written out: the batteries that are made of them.
    let h = ok(&format!(
        "fn work(k: bytes): string = crypto.hash(k, \"sha3-256\")? + crypto.hash(k, \"shake128\", {{length: 8}})? + crypto.hash(k, \"blake2b\", {{key: k}})?\n{PAGE}"
    ));
    assert!(h.contains("W(\"KEM\",[3,") && h.contains(",0]") && h.contains("{blake2b:{\"key\":"), "{h}");
}

#[test]
fn a_page_that_calls_none_of_it_carries_none_of_it() {
    let h = ok(&format!("fn work(k: bytes): string = crypto.hash(k)?\n{PAGE}"));
    for name in ["AES", "X25", "EDS", "RNB", "KEM", "POW", "A2W", "mlkem", "pbkdf"] {
        assert!(!h.contains(name), "{name}: {h}");
    }
    // As files of the build, a battery is a path in the page and nothing more.
    let (page, _) = built(
        "files",
        &format!("fn work(k: bytes): string = crypto.reveal(crypto.mlkem768.keyPair()?.seed).hex()\n{PAGE}"),
    );
    assert!(page.contains("KEMW:\"assets/mlkem.") && !page.contains("POWW") && !page.contains("A2W"), "{page}");
}

#[test]
fn the_back_end_has_them_too() {
    let (_, back) = built(
        "back",
        "server fn work(k: bytes): string requires anyone\n  let pair = crypto.mlkem768.keyPair()?\n  let nonce = crypto.pow(k, {bits: 4})?\n  let raw = crypto.argon2id(k, \"saltsalt\", {bytes: true})?\n  let sealed = crypto.aes.seal(raw, crypto.randomBytes(12), nonce)?\n  let both = crypto.x25519.shared(crypto.x25519.keyPair()?.private, crypto.x25519.keyPair()?.public)?\n  return `${pair.seed.length + sealed.length + both.length}`\nstate said = \"\"\naction go\n  said = work(bytes(\"k\"))?\nbutton \"Go\" press=go\ntext said\n",
    );
    for has in [
        "const A2W=\"",
        "const KEMW=\"",
        "const POWW=\"",
        "(await W(\"KEM\",[0,",
        "(await W(\"POW\",[",
        "(await W(\"A2\",[",
        "AES(0,",
        "X25(1,",
        "KEM:typeof KEM!==\"undefined\"?KEM:0",
    ] {
        assert!(back.contains(has), "{has}");
    }
}

#[test]
fn an_off_fn_may_call_crypto() {
    let page = "state said = \"\"\naction go\n  said = away(bytes(\"k\"))?\nbutton \"Go\" press=go\ntext said\n";
    let h = ok(&format!(
        "fn digest(k: bytes): string = crypto.hash(k)? + `${{crypto.crc32(k)}}`\noff fn away(k: bytes): string\n  let pair = crypto.mlkem768.keyPair()?\n  let sealed = crypto.aes.seal(crypto.randomBytes(32), crypto.randomBytes(12), k)?\n  return digest(sealed)? + crypto.reveal(pair.seed).hex()\n{page}"
    ));
    // The action calls the worker; the worker is sent the fn, what it calls, and what `crypto` is
    // made of there: the host's parts by name, the battery's driver, and a `W` that is the battery.
    assert!(h.contains("W(\"$away\",["), "{h}");
    let sent = &h[h.find("WK([").expect("the worker pool")..];
    let sent = &sent[..sent.find(");").unwrap()];
    for name in ["$digest", "$away", "KEM,KEMW:", "shn,shb,SHA", "CRC:{toString", "RNB", "AES", "W:{toString"] {
        assert!(sent.contains(name), "{name}: {sent}");
    }
    // In the worker its waits are plain ones: no run of an action is there to be called off.
    let body = &h[h.find("async function $away(").expect("the fn waits")..];
    assert!(body[..body.find("function $go").unwrap_or(400).min(400)].contains("(await AES(0,"), "{body}");
    // A fn that says nothing is not sent away for calling `crypto`, however it loops: as before.
    let h = ok(&format!(
        "fn away(k: bytes): string\n  let out = \"\"\n  for n in [1, 2, 3]\n    out += crypto.hash(k)?\n  return out\n{page}"
    ));
    assert!(!h.contains("WK(["), "{h}");
    // What only the back end has is still refused, in an `off fn` as on the page; and state is still not an `off fn`'s.
    assert!(said(&format!("off fn away(k: bytes): string = crypto.seal(k, \"x\")?.hex()\n{page}")).contains("H092"));
    assert!(said(&format!("state n = 0\noff fn away(k: bytes): string = crypto.hash(k)? + `${{n}}`\n{page}"))
        .contains("H084"));
    // A program's own `crypto` is its own.
    assert!(
        said(&format!("state crypto = 1\noff fn away(k: bytes): number = crypto + k.length\n{page}")).contains("H084")
    );
}

#[test]
fn what_is_written_wrongly_is_said() {
    let bad = |line: &str| said(&format!("fn work(k: bytes): string\n  let x = {line}\n  return \"\"\n{PAGE}"));
    assert!(bad("crypto.aes.seal(k, k)?")
        .contains("H064]: `crypto.aes.seal` takes a key, a nonce, the data, and perhaps {aad}"));
    assert!(bad("crypto.aes.seal(\"a text\", k, k)?")
        .contains("H064]: `crypto.aes.seal`'s key is 32 bytes, or what `crypto.aes.key` gave, and this is string"));
    assert!(bad("crypto.aes.open(k, k, \"text\")?").contains("what was sealed"));
    assert!(bad("crypto.aes.shut(k)?").contains("H063]: crypto.aes has no `shut` (crypto.aes has seal, open, key)"));
    assert!(bad("crypto.x25519.shared(k)?")
        .contains("H064]: `crypto.x25519.shared` takes your private key and their public key"));
    assert!(bad("crypto.ed25519.verify(k, k)?").contains("H064"));
    assert!(bad("crypto.ed25519.keys()?").contains("crypto.ed25519 has keyPair, sign, verify"));
    assert!(bad("crypto.mlkem768.encaps()?").contains("H064]: `crypto.mlkem768.encaps` takes an encapsulation key"));
    assert!(bad("crypto.mlkem768.decaps(k, 3)?").contains("the ciphertext"));
    assert!(bad("crypto.randomBytes(\"12\")").contains("how many bytes"));
    assert!(bad("crypto.pow(k)?").contains("H064]: `crypto.pow` takes what the hash begins with, and {bits}"));
    assert!(bad("crypto.pow(k, {bits: 64})?")
        .contains("H341]: `crypto.pow` searches for 0 to 40 zero bits, a whole number, and this says 64"));
    assert!(bad("crypto.argon2id(k, k, {bytes: k.length > 2})?")
        .contains("H340]: `crypto.argon2id`'s `bytes` is written out"));
    assert!(bad("crypto.hash(k, \"sha3-384\")?").contains("is not a hash: there are sha1, sha256, sha384 and sha512, and for crypto.hash sha3-256, sha3-512, shake128, shake256, blake2b and md5"));
    assert!(bad("crypto.hmac(k, k, \"sha3-256\")?").contains("is not a hash"));
    // What each gives is known: bytes, a pair of them, a bool.
    assert!(bad("crypto.aes.seal(k, k, k)?.nope").contains("H0"));
    assert!(bad("crypto.x25519.keyPair()?.secret").contains("H0"));
    assert!(bad("crypto.ed25519.verify(k, k, k)?.length").contains("H0"));
    assert!(bad("crypto.argon2id(k, k, {bytes: true})?.toUpperCase()").contains("H0"));
    assert!(bad("crypto.argon2id(k, k)?.hex()").contains("H0"));
    assert!(bad("crypto.mlkem768.keyPair()?.private").contains("H0"));
    // A held key is taken where a key is, and is not bytes.
    assert!(bad("crypto.aes.key(k)?.length").contains("H0"));
    ok(&format!("fn work(k: bytes): string\n  let held = crypto.aes.key(k)?\n  return crypto.aes.open(held, k, crypto.aes.seal(held, k, \"x\")?)?.text()\n{PAGE}"));
}
