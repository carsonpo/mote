//! What the checker knows of the cryptography a page does for itself (and the back end the
//! same): `crypto.aes`, `crypto.x25519`, `crypto.ed25519`, `crypto.mlkem768`, and beside them
//! `crypto.randomBytes`, `crypto.pow` and what `crypto.argon2id` gives. Keys are raw bytes.

use super::{opt, Checker, Type, Y};
use crate::ast::{Expr, Pos};

/// The words after `crypto.` that are groups of calls (`crypto.aes.seal(…)`).
pub const GROUPS: &[&str] = &["aes", "x25519", "ed25519", "mlkem768", "hkdf"];

/// The hashes `crypto.hash` has only where one is written out (each is a battery's, which a
/// page that never asks does not carry): SHA-3 and SHAKE (FIPS 202), and BLAKE2b (RFC 7693).
pub const WRITTEN_HASHES: &[&str] = &["sha3-256", "sha3-512", "shake128", "shake256", "blake2b"];

/// What `crypto.aes.key` gives: a key the host keeps, which cannot be read back out.
fn held_key() -> Type {
    Y::Rec(vec![("$key".into(), Y::Str)])
}

/// What `crypto.hkdf.key` gives, and `crypto.hkdf(…, {as: "hkdf"})`: key material the host keeps,
/// to derive from and never read.
fn hkdf_key() -> Type {
    Y::Rec(vec![("$hkdf".into(), Y::Str)])
}

/// Which handle a type is: `"$key"` (AES), `"$hkdf"`, or neither.
fn handle_of(t: &Type) -> Option<&'static str> {
    let Y::Rec(fs) = t else { return None };
    ["$key", "$hkdf"].into_iter().find(|w| fs.iter().any(|f| f.0 == *w))
}

fn pair(a: &str, b: &str) -> Type {
    Y::Rec(vec![(a.into(), Y::Bytes), (b.into(), Y::Bytes)])
}

impl Checker {
    /// A call's arguments counted, `least` to `most` of them.
    fn keys_count(&mut self, args: &[Expr], least: usize, most: usize, what: &str, takes: &str, fix: &str, p: Pos) {
        if args.len() < least || args.len() > most {
            self.err(p, "H064", &format!("`{what}` takes {takes}"), Some(fix));
        }
    }

    /// `crypto.<group>.<m>(…)` for a group of `GROUPS`.
    pub(super) fn keys_call(&mut self, group: &str, m: &str, args: &[Expr], p: Pos) -> Type {
        let what = format!("crypto.{group}.{m}");
        let bytes = |c: &mut Checker, i: usize, said: &str| {
            if let Some(a) = args.get(i) {
                c.fit(a, &Y::Bytes, said);
            }
        };
        match (group, m) {
            ("aes", "seal" | "open") => {
                let fix = "crypto.aes.seal(key, nonce, data, {aad})? is the ciphertext and its 16-byte tag; crypto.aes.open(key, nonce, sealed, {aad})? what was sealed. The key is 32 bytes, the nonce 12: a nonce is never used twice with one key";
                self.keys_count(args, 3, 4, &what, "a key, a nonce, the data, and perhaps {aad}", fix, p);
                if let Some(key) = args.first() {
                    let t = self.infer(key, None);
                    let held = handle_of(&t) == Some("$key");
                    if handle_of(&t) == Some("$hkdf") {
                        let msg = format!("`{what}`'s key is an AES key, and this is HKDF key material (what `crypto.hkdf.key` gave): it is derived from, never sealed with");
                        let fix = "derive the AES key from it: crypto.hkdf(material, {info: \"…\", as: \"aes\"})?";
                        self.err(self.at(key), "H462", &msg, Some(fix));
                    } else if !held && !matches!(t, Y::Bytes | Y::Unknown) {
                        let msg = format!(
                            "`{what}`'s key is 32 bytes, or what `crypto.aes.key` gave, and this is {}",
                            self.show(&t)
                        );
                        self.err(self.at(key), "H064", &msg, Some(fix));
                    }
                }
                bytes(self, 1, "the nonce");
                if m == "seal" {
                    if args.len() > 2 {
                        self.data_arg(args.get(2), &format!("`{what}`"), p);
                    }
                } else {
                    bytes(self, 2, "what was sealed");
                }
                if let Some(a) = args.get(3) {
                    self.fit(
                        a,
                        &Y::Rec(vec![("aad".into(), Y::Opt(Box::new(Y::Unknown)))]),
                        &format!("the options of `{what}`"),
                    );
                    if let Expr::Object(fs) = a {
                        if let Some((_, aad)) = fs.iter().find(|f| f.0 == "aad") {
                            self.data_arg(Some(aad), &format!("`{what}`'s aad"), p);
                        }
                    }
                }
                Y::Fail(Box::new(Y::Bytes))
            }
            ("aes", "key") => {
                let fix = "crypto.aes.key(raw)? is the key as the browser keeps it: crypto.aes.seal and crypto.aes.open take it, and nothing reads its bytes back out";
                self.keys_count(args, 1, 1, &what, "the key's 32 bytes", fix, p);
                bytes(self, 0, "the key's bytes");
                Y::Fail(Box::new(held_key()))
            }
            ("hkdf", "key") => {
                let fix = "crypto.hkdf.key(raw)? is the bytes as key material the host keeps: crypto.hkdf takes it in their place, and nothing reads them back out";
                self.keys_count(args, 1, 1, &what, "the key material's bytes", fix, p);
                bytes(self, 0, "the key material");
                Y::Fail(Box::new(hkdf_key()))
            }
            ("x25519" | "ed25519", "keyPair") => {
                let fix = format!("crypto.{group}.keyPair()? is {{private, public}}, 32 bytes each; crypto.{group}.keyPair(seed)? the pair of that 32-byte seed, the same each time");
                self.keys_count(args, 0, 1, &what, "nothing, or a 32-byte seed", &fix, p);
                bytes(self, 0, "the seed");
                Y::Fail(Box::new(pair("private", "public")))
            }
            ("x25519", "shared") => {
                let fix = "crypto.x25519.shared(myPrivate, theirPublic)? is the 32 bytes both sides come to: a key is made of them with crypto.hkdf, never used as they are";
                self.keys_count(args, 2, 2, &what, "your private key and their public key", fix, p);
                bytes(self, 0, "the private key");
                bytes(self, 1, "the public key");
                Y::Fail(Box::new(Y::Bytes))
            }
            ("ed25519", "sign") => {
                let fix = "crypto.ed25519.sign(private, data)? is the signature, 64 bytes";
                self.keys_count(args, 2, 2, &what, "a private key and what to sign", fix, p);
                bytes(self, 0, "the private key");
                if args.len() > 1 {
                    self.data_arg(args.get(1), &format!("`{what}`"), p);
                }
                Y::Fail(Box::new(Y::Bytes))
            }
            ("ed25519", "verify") => {
                let fix = "crypto.ed25519.verify(public, data, signature)? is whether that key signed it: a bool";
                self.keys_count(args, 3, 3, &what, "a public key, what was signed, and the signature", fix, p);
                bytes(self, 0, "the public key");
                if args.len() > 1 {
                    self.data_arg(args.get(1), &format!("`{what}`"), p);
                }
                bytes(self, 2, "the signature");
                Y::Fail(Box::new(Y::Bool))
            }
            ("mlkem768", "keyPair") => {
                let fix = "crypto.mlkem768.keyPair()? is {decaps, encaps, seed}: keep `seed` (64 bytes), from which crypto.mlkem768.keyPair(seed)? makes the pair again";
                self.keys_count(args, 0, 1, &what, "nothing, or a 64-byte seed", fix, p);
                bytes(self, 0, "the seed");
                Y::Fail(Box::new(Y::Rec(vec![
                    ("decaps".into(), Y::Bytes),
                    ("encaps".into(), Y::Bytes),
                    ("seed".into(), Y::Bytes),
                ])))
            }
            ("mlkem768", "encaps") => {
                let fix =
                    "crypto.mlkem768.encaps(theirEncapsKey)? is {ciphertext, shared}: send `ciphertext`, keep `shared`";
                self.keys_count(args, 1, 2, &what, "an encapsulation key", fix, p);
                bytes(self, 0, "the encapsulation key");
                if let Some(a) = args.get(1) {
                    self.fit(a, &Y::Rec(vec![("random".into(), opt(Y::Bytes))]), &format!("the options of `{what}`"));
                }
                Y::Fail(Box::new(pair("ciphertext", "shared")))
            }
            ("mlkem768", "decaps") => {
                let fix = "crypto.mlkem768.decaps(myDecapsKey, ciphertext)? is the 32 shared bytes";
                self.keys_count(args, 2, 2, &what, "your decapsulation key and the ciphertext", fix, p);
                bytes(self, 0, "the decapsulation key");
                bytes(self, 1, "the ciphertext");
                Y::Fail(Box::new(Y::Bytes))
            }
            _ => {
                for a in args {
                    self.infer(a, None);
                }
                let has = match group {
                    "aes" => "seal, open, key",
                    "hkdf" => "key (and is itself a call: crypto.hkdf(material, {salt, info, length, as}))",
                    "x25519" => "keyPair, shared",
                    "ed25519" => "keyPair, sign, verify",
                    _ => "keyPair, encaps, decaps",
                };
                self.err(
                    p,
                    "H063",
                    &format!("crypto.{group} has no `{m}`"),
                    Some(&format!("crypto.{group} has {has}")),
                );
                Y::Unknown
            }
        }
    }

    /// `crypto.randomBytes(n)`, `crypto.pow(prefix, {bits, length})`.
    pub(super) fn keys_plain(&mut self, m: &str, args: &[Expr], p: Pos) -> Type {
        if m == "randomBytes" {
            if args.len() != 1 {
                self.err(
                    p,
                    "H064",
                    "`crypto.randomBytes` takes how many bytes",
                    Some("crypto.randomBytes(32) is 32 random bytes"),
                );
            }
            if let Some(a) = args.first() {
                self.fit(a, &Y::Num, "how many bytes");
            }
            return Y::Bytes;
        }
        let fix = "crypto.pow(prefix, {bits: 18})? is 16 bytes that, after `prefix`, give the two a SHA-256 beginning with 18 zero bits; {length} for another count of bytes";
        if args.len() != 2 {
            self.err(p, "H064", "`crypto.pow` takes what the hash begins with, and {bits}", Some(fix));
        }
        if !args.is_empty() {
            self.data_arg(args.first(), "`crypto.pow`", p);
        }
        if let Some(a) = args.get(1) {
            self.fit(
                a,
                &Y::Rec(vec![("bits".into(), Y::Num), ("length".into(), opt(Y::Num))]),
                "the options of `crypto.pow`",
            );
            // (Each bit more doubles the work: forty is days of it, and no page means that.)
            if let Expr::Object(fs) = a {
                if let Some((_, Expr::Num(n))) = fs.iter().find(|f| f.0 == "bits") {
                    if n.parse::<f64>().is_ok_and(|n| !(0.0..=40.0).contains(&n) || n.fract() != 0.0) {
                        self.err(
                            p,
                            "H341",
                            &format!("`crypto.pow` searches for 0 to 40 zero bits, a whole number, and this says {n}"),
                            Some(fix),
                        );
                    }
                }
            }
        }
        Y::Fail(Box::new(Y::Bytes))
    }

    /// `crypto.hkdf(material, {salt, info, length, kind, as})`: bytes, or with `as` written out a
    /// handle: `"aes"` an AES-GCM key (32 bytes), `"hkdf"` key material to derive from again.
    /// The material is a text, bytes, or an HKDF handle.
    pub(super) fn hkdf_call(&mut self, args: &[Expr], p: Pos) -> Type {
        let fix = "crypto.hkdf(key, {salt, info: \"mote push\", length: 32})?: bytes; crypto.hkdf(key, {info: \"notes\", as: \"aes\"})?: an AES key the host keeps";
        let (key, how) = match args {
            [key] => (key, None),
            [key, how] => (key, Some(how)),
            _ => {
                self.err(p, "H064", "`crypto.hkdf` takes the key material and {salt, info, length}", Some(fix));
                return Y::Fail(Box::new(Y::Bytes));
            }
        };
        let t = self.infer(key, None);
        match handle_of(&t) {
            Some("$hkdf") => {}
            Some(_) => {
                let msg = "`crypto.hkdf`'s key material is a text, bytes or what `crypto.hkdf.key` gave, and this is an AES key, which only seals and opens";
                self.err(
                    self.at(key),
                    "H462",
                    msg,
                    Some("derive from the material the AES key was made of, kept as crypto.hkdf.key(raw)?"),
                );
            }
            None if !matches!(t, Y::Str | Y::Bytes | Y::Unknown) => {
                let msg = format!("`crypto.hkdf` takes text or bytes, and this is {}", self.show(&t));
                self.err(self.at(key), "H064", &msg, None);
            }
            None => {}
        }
        let Some(how) = how else { return Y::Fail(Box::new(Y::Bytes)) };
        let data = || Y::Opt(Box::new(Y::Unknown));
        let t = Y::Rec(vec![
            ("salt".into(), data()),
            ("info".into(), data()),
            ("length".into(), opt(Y::Num)),
            ("kind".into(), opt(Y::Str)),
            ("as".into(), opt(Y::Str)),
        ]);
        self.fit(how, &t, "how `crypto.hkdf` is made");
        let as_fix = "crypto.hkdf(material, {info: \"notes\", as: \"aes\"})? is an AES key the host keeps (32 bytes, never read); as: \"hkdf\" key material to derive from again; with no `as`, bytes";
        let Expr::Object(fs) = how else {
            // (What the call gives depends on `as`: a record of options with one is refused.)
            if matches!(self.infer(how, None), Y::Rec(ref fs) if fs.iter().any(|f| f.0 == "as")) {
                self.err(p, "H461", "`crypto.hkdf`'s `as` is written out where it is called: what the call gives (bytes, or a handle) depends on it", Some(as_fix));
            }
            return Y::Fail(Box::new(Y::Bytes));
        };
        if let Some((_, kind)) = fs.iter().find(|(k, _)| k == "kind") {
            self.hash_kind(Some(kind), fix, p, false);
        }
        let gives = match fs.iter().find(|f| f.0 == "as").map(|f| &f.1) {
            None => Y::Bytes,
            Some(Expr::Str(w)) if w == "aes" => {
                let length = fs.iter().find(|f| f.0 == "length").map(|f| &f.1);
                if let Some(l) = length.filter(|l| !matches!(l, Expr::Num(n) if n.parse::<f64>() == Ok(32.0))) {
                    let msg = match l {
                        Expr::Num(n) => format!("an AES key from `crypto.hkdf` is 32 bytes (AES-256), and this asks for {n}"),
                        _ => "an AES key from `crypto.hkdf` is 32 bytes (AES-256): its `length` is 32 written out, or unsaid".to_string(),
                    };
                    self.err(p, "H461", &msg, Some(as_fix));
                }
                held_key()
            }
            Some(Expr::Str(w)) if w == "hkdf" => hkdf_key(),
            Some(Expr::Str(w)) => {
                self.err(
                    p,
                    "H461",
                    &format!("`crypto.hkdf` gives a handle `as: \"aes\"` or `as: \"hkdf\"`, and this says {w:?}"),
                    Some(as_fix),
                );
                Y::Unknown
            }
            Some(_) => {
                self.err(p, "H461", "`crypto.hkdf`'s `as` is written out, \"aes\" or \"hkdf\": what the call gives (bytes, or a handle) depends on it", Some(as_fix));
                Y::Unknown
            }
        };
        Y::Fail(Box::new(gives))
    }

    /// `crypto.reveal(value)`: the value, as it is, said to be meant to be seen or kept (keyflow.rs).
    /// A handle has no bytes to show.
    pub(super) fn reveal_call(&mut self, args: &[Expr], p: Pos) -> Type {
        let fix = "crypto.reveal(recoveryKey) is the same bytes, said to be meant to be shown or kept: a recovery key shown once, a key written out for another program";
        let [a] = args else {
            self.err(p, "H064", "`crypto.reveal` takes the one value that is meant to be seen", Some(fix));
            return Y::Unknown;
        };
        let t = self.infer(a, None);
        if handle_of(&t).is_some() {
            self.err(
                self.at(a),
                "H463",
                "`crypto.reveal` is given a key the host keeps, which has no bytes to show: nothing reads them back out",
                Some("a key that must be shown or kept as bytes is made as bytes (crypto.hkdf with no `as`) and revealed; a handle is kept whole with db.set"),
            );
        }
        t
    }

    /// What `crypto.argon2id` gives: hex, or bytes where its options say `bytes: true`. The word
    /// is written out, since what the call gives depends on it.
    pub(super) fn argon2_gives(&mut self, options: Option<&Expr>, p: Pos) -> Type {
        let Some(Expr::Object(fs)) = options else { return Y::Str };
        match fs.iter().find(|f| f.0 == "bytes") {
            None => Y::Str,
            Some((_, Expr::Bool(true))) => Y::Bytes,
            Some((_, Expr::Bool(false))) => Y::Str,
            Some(_) => {
                self.err(
                    p,
                    "H340",
                    "`crypto.argon2id`'s `bytes` is written out, `true` or `false`: what the call gives (bytes, or hex) depends on it",
                    Some("crypto.argon2id(password, salt, {bytes: true})? is bytes; without it, hex"),
                );
                Y::Unknown
            }
        }
    }
}
