//! What the checker knows of a connection the back end opens below HTTP (`tcp.open`,
//! `ws.open`, the pools of `tcp.take`), of `bytes.buffer()` and `bytes.find`, and of
//! `crypto.pbkdf2`: what each takes, and what the handles they give can do.

use super::{opt, strip, Checker, Type, Y};
use crate::ast::{Expr, Guard, Pos};

/// A connection `tcp.open` made (runtime/server/socket.mote, part `TCP`).
pub(super) fn socket() -> Type {
    Y::Rec(vec![
        ("host".into(), Y::Str),
        ("port".into(), Y::Num),
        ("tls".into(), Y::Bool),
        ("open".into(), Y::Bool),
        ("pool".into(), Y::Str),
        // Who is at the other end, and the address of this side it came to (a listened one's
        // `local` says which of the machine's addresses and ports was reached).
        ("remote".into(), end()),
        ("local".into(), end()),
        // A listened connection, once the back end has begun to stop (always false for one opened).
        ("stopping".into(), Y::Bool),
        ("$socket".into(), Y::Num),
    ])
}

/// An end of a connection: `{address, port}`.
fn end() -> Type {
    Y::Rec(vec![("address".into(), Y::Str), ("port".into(), Y::Num)])
}

/// A WebSocket the back end opened (`ws.open`).
pub(super) fn websocket() -> Type {
    Y::Rec(vec![
        ("url".into(), Y::Str),
        ("state".into(), Y::Str),
        ("protocol".into(), Y::Str),
        ("code".into(), Y::Num),
        ("reason".into(), Y::Str),
        ("opens".into(), Y::Num),
        ("dropped".into(), Y::Num),
        ("$websocket".into(), Y::Num),
    ])
}

/// Bytes that grow as they are added to (`bytes.buffer()`).
pub(super) fn buffer() -> Type {
    Y::Rec(vec![("length".into(), Y::Num), ("$buffer".into(), Y::Num)])
}

/// One message of a WebSocket: its text (or its bytes, `binary`), or the word that it opened
/// again after it was lost (`reopened`), when what it was told must be told again.
fn ws_message() -> Type {
    Y::Rec(vec![
        ("text".into(), Y::Str),
        ("bytes".into(), Y::Bytes),
        ("binary".into(), Y::Bool),
        ("reopened".into(), Y::Bool),
    ])
}

/// What TLS is told, by `tcp.open` and a socket's `startTls`.
fn tls_fields() -> Vec<(String, Type)> {
    let pem = || Y::Opt(Box::new(Y::Unknown));
    vec![
        ("servername".into(), opt(Y::Str)),
        ("ca".into(), pem()),
        ("pin".into(), opt(Y::Str)),
        ("cert".into(), pem()),
        ("key".into(), opt(Y::Str)),
        ("verify".into(), opt(Y::Bool)),
    ]
}

fn tcp_options() -> Type {
    let mut fs = vec![
        ("tls".into(), opt(Y::Bool)),
        ("timeout".into(), opt(Y::Num)),
        ("max".into(), opt(Y::Num)),
        ("pool".into(), opt(Y::Str)),
        // Through a proxy's CONNECT: its address, or `true` for HTTPS_PROXY's.
        ("proxy".into(), Y::Opt(Box::new(Y::Unknown))),
    ];
    fs.extend(tls_fields());
    Y::Rec(fs)
}

fn ws_options() -> Type {
    Y::Rec(vec![
        ("headers".into(), Y::Opt(Box::new(Y::Unknown))),
        ("protocols".into(), opt(Y::Array(Box::new(Y::Str)))),
        ("timeout".into(), opt(Y::Num)),
        ("max".into(), opt(Y::Num)),
        // `true`, or how: tries (0: for ever), the first wait, the longest (checked where written out).
        ("reconnect".into(), Y::Opt(Box::new(Y::Unknown))),
    ])
}

/// A number written out.
fn number(e: &Expr) -> Option<f64> {
    match e {
        Expr::Num(n) => n.replace('_', "").parse().ok(),
        _ => None,
    }
}

const TCP_FIX: &str = "tcp.open(host, 5432, {tls: true, timeout: 10000})?: read(n), readUntil(\"\\r\\n\"), readSome(), line(), write(data), end(), close()";
const WS_FIX: &str = "ws.open(\"wss://stream.example/v1\", {headers: {authorization: key}, reconnect: true})?: then send(text), next(30000)?, ping(), close()";
pub(super) const SOCKET_HAS: &str = "a socket has host, port, tls, open, pool, remote, local, stopping, read(n), readUntil(end), readSome(), line(), write(data), startTls({…}), end(), close(), give(), keep(key, value), kept(key)";
pub(super) const WEBSOCKET_HAS: &str =
    "a websocket has url, state, protocol, code, reason, opens, dropped, send(data), next(ms), ping(ms), close(code, reason)";
pub(super) const BUFFER_HAS: &str = "a buffer has length, add(data), byte(n), put(kind, n), bytes(), clear()";

impl Checker {
    /// `tcp.…`, `ws.…`, `bytes.buffer`, `bytes.find`, `crypto.pbkdf2`; None for any other call.
    pub(super) fn sockets_call(&mut self, g: &str, m: &str, args: &[Expr], p: Pos) -> Option<Type> {
        Some(match (g, m) {
            ("tcp", "open") => {
                match args {
                    [host, port, rest @ ..] => {
                        self.fit(host, &Y::Str, "the host `tcp.open` connects to");
                        self.fit(port, &Y::Num, "the port `tcp.open` connects to");
                        if let Some(n) = number(port) {
                            if !(1.0..=65535.0).contains(&n) || n.fract() != 0.0 {
                                let msg = format!("{n} is not a port: a port is a whole number from 1 to 65535");
                                self.err(p, "H291", &msg, Some(TCP_FIX));
                            }
                        }
                        if let Some(o) = rest.first() {
                            self.fit(o, &tcp_options(), "the options of `tcp.open`");
                            self.no_check_written(o, p);
                        }
                        if rest.len() > 1 {
                            self.err(p, "H064", "`tcp.open` takes a host, a port, and options", Some(TCP_FIX));
                        }
                    }
                    _ => {
                        self.err(p, "H064", "`tcp.open` takes a host and a port (and options if wanted)", Some(TCP_FIX))
                    }
                }
                Y::Fail(Box::new(socket()))
            }
            ("tcp", "take") => {
                let fix = "let c = tcp.take(\"pg\", {size: 10, idle: 30000, wait: 5000})?: an idle one, or none (then open one with tcp.open(host, port, {pool: \"pg\"})); c.give() when done";
                match args {
                    [name] | [name, _] => {
                        self.fit(name, &Y::Str, "the pool's name");
                        if let Some(o) = args.get(1) {
                            let t = Y::Rec(vec![
                                ("size".into(), opt(Y::Num)),
                                ("idle".into(), opt(Y::Num)),
                                ("wait".into(), opt(Y::Num)),
                            ]);
                            self.fit(o, &t, "how the pool is kept");
                        }
                    }
                    _ => self.err(p, "H064", "`tcp.take` takes a pool's name and how it is kept", Some(fix)),
                }
                Y::Fail(Box::new(opt(socket())))
            }
            ("tcp", "pools") => {
                if !args.is_empty() {
                    self.err(p, "H064", "`tcp.pools` takes nothing", None);
                }
                let one = Y::Rec(vec![
                    ("name".into(), Y::Str),
                    ("size".into(), Y::Num),
                    ("out".into(), Y::Num),
                    ("idle".into(), Y::Num),
                ]);
                Y::Array(Box::new(one))
            }
            ("tcp", _) => {
                let msg = if m == "listen" {
                    "tcp has no `listen`: connections are accepted by a block of the program's own, `server listen`"
                        .to_string()
                } else {
                    format!("tcp has no `{m}`")
                };
                let fix = if m == "listen" {
                    "tcp has open(host, port, {…}), take(pool, {…}), pools(); to accept connections: server listen smtp(c) port=2525, and the block under it is run for each"
                } else {
                    "tcp has open(host, port, {…}), take(pool, {…}), pools()"
                };
                self.err(p, "H063", &msg, Some(fix));
                Y::Unknown
            }
            ("ws", "open") => {
                match args {
                    [url] | [url, _] => {
                        self.fit(url, &Y::Str, "the address `ws.open` opens");
                        if let Expr::Str(u) = url {
                            if !u.starts_with("ws://") && !u.starts_with("wss://") {
                                let msg = format!("`{u}` is not a WebSocket's address: it begins ws:// or wss://");
                                self.err(p, "H292", &msg, Some(WS_FIX));
                            }
                        }
                        if let Some(o) = args.get(1) {
                            self.fit(o, &ws_options(), "the options of `ws.open`");
                            if let Expr::Object(fs) = o {
                                if let Some((_, v)) = fs.iter().find(|(k, _)| k == "reconnect") {
                                    if !matches!(v, Expr::Bool(_) | Expr::Object(_)) {
                                        let msg = "`reconnect` is `true`, or how: {tries, wait, most}, written there";
                                        self.err(p, "H292", msg, Some(WS_FIX));
                                    }
                                    if let Expr::Object(_) = v {
                                        let t = Y::Rec(vec![
                                            ("tries".into(), opt(Y::Num)),
                                            ("wait".into(), opt(Y::Num)),
                                            ("most".into(), opt(Y::Num)),
                                        ]);
                                        self.fit(v, &t, "how `ws.open` reconnects");
                                    }
                                }
                            }
                        }
                    }
                    _ => self.err(p, "H064", "`ws.open` takes an address (and options if wanted)", Some(WS_FIX)),
                }
                Y::Fail(Box::new(websocket()))
            }
            ("ws", _) => {
                self.err(
                    p,
                    "H063",
                    &format!("ws has no `{m}`"),
                    Some("ws has open(url, {headers, protocols, reconnect})"),
                );
                Y::Unknown
            }
            ("bytes", "buffer") => {
                if !args.is_empty() {
                    let fix = "let b = bytes.buffer(), then b.add(data), b.byte(n), b.put(\"u32be\", n), and b.bytes() at the end";
                    self.err(p, "H064", "`bytes.buffer` takes nothing", Some(fix));
                }
                buffer()
            }
            ("bytes", "find") => {
                let fix = "bytes.find(b, \"\\r\\n\") is where it first stands (-1: nowhere); bytes.find(b, end, from) from `from` on";
                match args {
                    [within, what, rest @ ..] if rest.len() <= 1 => {
                        self.fit(within, &Y::Bytes, "the bytes `bytes.find` looks in");
                        self.data_arg(Some(what), "`bytes.find`", p);
                        if let Some(from) = rest.first() {
                            self.fit(from, &Y::Num, "where `bytes.find` begins");
                        }
                    }
                    _ => self.err(
                        p,
                        "H064",
                        "`bytes.find` takes bytes, what to find, and where to begin if wanted",
                        Some(fix),
                    ),
                }
                Y::Num
            }
            ("crypto", "pbkdf2") => {
                let fix = "crypto.pbkdf2(password, salt, {iterations: 4096, length: 32})?: bytes; `kind: \"sha1\"` … for another hash";
                match args {
                    [password, salt, how] => {
                        self.data_arg(Some(password), "`crypto.pbkdf2`", p);
                        self.data_arg(Some(salt), "`crypto.pbkdf2`", p);
                        let t = Y::Rec(vec![
                            ("iterations".into(), Y::Num),
                            ("length".into(), opt(Y::Num)),
                            ("kind".into(), opt(Y::Str)),
                        ]);
                        self.fit(how, &t, "how `crypto.pbkdf2` is made");
                        if let Expr::Object(fs) = how {
                            if let Some((_, kind)) = fs.iter().find(|(k, _)| k == "kind") {
                                self.hash_kind(Some(kind), fix, p, false);
                            }
                        }
                    }
                    _ => self.err(p, "H064", "`crypto.pbkdf2` takes a password, a salt and {iterations}", Some(fix)),
                }
                Y::Fail(Box::new(Y::Bytes))
            }
            ("crypto", "hkdf") => {
                let fix = "crypto.hkdf(key, {salt, info: \"mote push\", length: 32})?: bytes";
                match args {
                    [key] | [key, _] => {
                        self.data_arg(Some(key), "`crypto.hkdf`", p);
                        if let Some(how) = args.get(1) {
                            let data = || Y::Opt(Box::new(Y::Unknown));
                            let t = Y::Rec(vec![
                                ("salt".into(), data()),
                                ("info".into(), data()),
                                ("length".into(), opt(Y::Num)),
                                ("kind".into(), opt(Y::Str)),
                            ]);
                            self.fit(how, &t, "how `crypto.hkdf` is made");
                            if let Expr::Object(fs) = how {
                                if let Some((_, kind)) = fs.iter().find(|(k, _)| k == "kind") {
                                    self.hash_kind(Some(kind), fix, p, false);
                                }
                            }
                        }
                    }
                    _ => {
                        self.err(p, "H064", "`crypto.hkdf` takes the key material and {salt, info, length}", Some(fix))
                    }
                }
                Y::Fail(Box::new(Y::Bytes))
            }
            ("crypto", "encrypt" | "decrypt") => {
                let fix = "crypto.encrypt(publicKey, data, {alg: \"RSA-OAEP-256\"})?; crypto.decrypt(privateKey, sealed, {alg: \"RSA-OAEP-256\"})?";
                match args {
                    [key, data, how] => {
                        self.data_arg(Some(key), &format!("`crypto.{m}`'s key"), p);
                        self.data_arg(Some(data), &format!("`crypto.{m}`"), p);
                        self.fit(how, &Y::Rec(vec![("alg".into(), Y::Str)]), &format!("the options of `crypto.{m}`"));
                        if let Expr::Object(fs) = how {
                            if let Some((_, Expr::Str(alg))) = fs.iter().find(|f| f.0 == "alg") {
                                if !matches!(alg.as_str(), "RSA-OAEP-256" | "RSA-OAEP") {
                                    self.err(p, "H064", &format!("`crypto.{m}` has no alg \"{alg}\""), Some(fix));
                                }
                            }
                        }
                    }
                    _ => self.err(p, "H064", &format!("`crypto.{m}` takes a key, the data, and {{alg}}"), Some(fix)),
                }
                Y::Fail(Box::new(Y::Bytes))
            }
            _ => return None,
        })
    }

    /// A `server listen` block: what it says after its name (its `every`), its `limit`, and
    /// the one parameter it is handed, a `socket`. `ports` holds the ports written out so far.
    pub(super) fn listen_block(
        &mut self,
        name: &str,
        params: &[String],
        every: Option<&Expr>,
        guard: Option<&Guard>,
        ports: &mut Vec<(f64, String)>,
        p: Pos,
    ) -> Vec<Type> {
        let shown = crate::listen::name_of(name).to_string();
        let fix = crate::listen::FIX;
        if params.len() != 1 {
            let msg = format!("`server listen {shown}` is handed each connection: one name for it, `{shown}(c)`");
            self.err(p, "H390", &msg, Some(fix));
        }
        let fs: Vec<(String, Expr)> = match every {
            Some(Expr::Object(fs)) => fs.clone(),
            _ => Vec::new(),
        };
        let has = |k: &str| fs.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        match has("port") {
            None => {
                let msg =
                    format!("`server listen {shown}` does not say its port: `port=2525`, or `port=env(\"SMTP_PORT\")`");
                self.err(p, "H390", &msg, Some(fix));
            }
            Some(e) => {
                let t = self.infer(&e, None);
                if !matches!(strip(&t), Y::Num | Y::Str | Y::Unknown) {
                    let msg =
                        format!("the port of `server listen {shown}` is a number, or a setting's text that is one");
                    self.err(p, "H390", &msg, Some(fix));
                }
                if let Some(n) = number(&e) {
                    if !(1.0..=65535.0).contains(&n) || n.fract() != 0.0 {
                        let msg = format!("{n} is not a port: a port is a whole number from 1 to 65535");
                        self.err(p, "H291", &msg, Some(fix));
                    } else if let Some((_, other)) = ports.iter().find(|(q, _)| *q == n) {
                        let msg = format!("`server listen {shown}` and `server listen {other}` both say port {n}: one port is one listener's");
                        self.err(p, "H393", &msg, Some("give each its own port"));
                    } else {
                        ports.push((n, shown.clone()));
                    }
                }
            }
        }
        for (k, want) in [
            ("host", Y::Str),
            ("cert", Y::Str),
            ("key", Y::Str),
            ("timeout", Y::Num),
            ("max", Y::Num),
            ("maxIp", Y::Num),
            ("refuse", Y::Str),
        ] {
            if let Some(e) = has(k) {
                self.fit(&e, &want, &format!("`{k}=` of `server listen {shown}`"));
            }
        }
        if has("cert").is_some() != has("key").is_some() {
            let msg = format!("`server listen {shown}` says one of `cert=` and `key=`: TLS needs both files");
            self.err(p, "H392", &msg, Some("cert=\"tls/cert.pem\" key=\"tls/key.pem\": the certificate (with its chain) and its private key, PEM files"));
        } else if has("tls").is_some() && has("cert").is_none() {
            let msg = format!("`server listen {shown}` is TLS from the first byte (`tls`) and says no certificate");
            self.err(p, "H392", &msg, Some("add cert=\"tls/cert.pem\" key=\"tls/key.pem\""));
        }
        if has("tls").is_some() && has("refuse").is_some() {
            let msg = format!("`server listen {shown}` is TLS from the first byte: one it turns away cannot be told anything before a handshake, so `refuse=` would reach it as noise");
            self.err(p, "H392", &msg, Some("leave `refuse=` out: a connection turned away is closed"));
        }
        if let Some(l) = guard.and_then(|g| g.limit.as_ref()) {
            if let Err(d) = crate::listen::limit(&shown, l) {
                self.errs.push(d);
            }
        }
        params.iter().map(|_| socket()).collect()
    }

    /// `verify: false` written out turns every check of the certificate off: said, so it is a choice.
    fn no_check_written(&mut self, o: &Expr, p: Pos) {
        let Expr::Object(fs) = o else { return };
        let has = |n: &str| fs.iter().find(|(k, _)| k == n).map(|(_, v)| v);
        if let Some(Expr::Bool(false)) = has("verify") {
            if has("pin").is_some() {
                let msg = "`verify: false` checks nothing, so the `pin` beside it is not checked either";
                self.err(
                    p,
                    "H293",
                    msg,
                    Some("keep the `pin` and leave `verify` out: a pinned certificate needs no authority"),
                );
            }
        }
        if has("tls").is_none() && (has("ca").is_some() || has("pin").is_some() || has("servername").is_some()) {
            let msg = "this says how TLS is checked, and the connection is not TLS: `tls: true` is not said";
            self.err(
                p,
                "H293",
                msg,
                Some(
                    "tcp.open(host, port, {tls: true, ca: …}); for one that turns TLS on later, give these to startTls",
                ),
            );
        }
    }

    /// A handle of these: what its `m` gives, and whether it waits.
    pub(super) fn socket_method(&mut self, handle: &str, m: &str, args: &[Expr], p: Pos) -> (Type, bool) {
        let ms = |c: &mut Self, a: Option<&Expr>, what: &str| {
            if let Some(a) = a {
                c.fit(a, &opt(Y::Num), &format!("how long `{what}` waits, in ms"));
            }
        };
        let cap = |c: &mut Self, a: Option<&Expr>, what: &str| {
            if let Some(a) = a {
                c.fit(a, &opt(Y::Num), &format!("the most bytes `{what}` takes"));
            }
        };
        let most = |c: &mut Self, n: usize, form: &str| {
            if args.len() > n {
                c.err(p, "H064", &format!("`{m}` takes {form}"), None);
            }
        };
        match (handle, m) {
            ("socket", "read") => {
                match args.first() {
                    Some(a) => {
                        self.fit(a, &Y::Num, "how many bytes `read` waits for");
                    }
                    None => self.err(
                        p,
                        "H064",
                        "a socket's `read` takes how many bytes",
                        Some("c.read(4)?, c.read(n, 5000)?"),
                    ),
                }
                ms(self, args.get(1), "read");
                most(self, 2, "how many bytes, and how long to wait");
                (Y::Fail(Box::new(Y::Bytes)), true)
            }
            ("socket", "readUntil") => {
                match args.first() {
                    Some(a) => self.data_arg(Some(a), "a socket's `readUntil`", p),
                    None => {
                        self.err(p, "H064", "`readUntil` takes what ends the part", Some("c.readUntil(\"\\r\\n\")?"))
                    }
                }
                ms(self, args.get(1), "readUntil");
                cap(self, args.get(2), "readUntil");
                most(self, 3, "what ends the part, how long to wait, and the most bytes it may be");
                (Y::Fail(Box::new(Y::Bytes)), true)
            }
            ("socket", "readSome") => {
                ms(self, args.first(), "readSome");
                cap(self, args.get(1), "readSome");
                most(self, 2, "how long to wait, and the most bytes it gives");
                (Y::Fail(Box::new(opt(Y::Bytes))), true)
            }
            ("socket", "line") => {
                ms(self, args.first(), "line");
                cap(self, args.get(1), "line");
                most(self, 2, "how long to wait, and the most bytes a line may be");
                (Y::Fail(Box::new(opt(Y::Str))), true)
            }
            ("socket", "write") => {
                match args {
                    [a] => self.data_arg(Some(a), "a socket's `write`", p),
                    _ => self.err(p, "H064", "a socket's `write` takes text or bytes", None),
                }
                (Y::Fail(Box::new(Y::None)), true)
            }
            ("socket", "startTls") => {
                if let Some(a) = args.first() {
                    self.fit(a, &Y::Rec(tls_fields()), "how `startTls` checks the other side");
                }
                most(self, 1, "how TLS is checked, if anything");
                (Y::Fail(Box::new(Y::None)), true)
            }
            ("socket", "end" | "close" | "give") => {
                most(self, 0, "nothing");
                (Y::None, false)
            }
            ("socket", "keep") => {
                match args {
                    [k, _] => {
                        self.fit(k, &Y::Str, "the note's name");
                    }
                    _ => self.err(p, "H064", "`keep` takes a name and a value", Some("c.keep(\"statements\", names)")),
                }
                (Y::None, false)
            }
            ("socket", "kept") => {
                match args {
                    [k] => {
                        self.fit(k, &Y::Str, "the note's name");
                    }
                    _ => self.err(p, "H064", "`kept` takes a name", Some("c.kept(\"statements\")")),
                }
                (Y::Opt(Box::new(Y::Unknown)), false)
            }
            ("websocket", "send") => {
                match args {
                    [a] => self.data_arg(Some(a), "a websocket's `send`", p),
                    _ => self.err(p, "H064", "a websocket's `send` takes text or bytes", None),
                }
                (Y::Fail(Box::new(Y::None)), false)
            }
            ("websocket", "next") => {
                ms(self, args.first(), "next");
                most(self, 1, "how long to wait, if anything");
                (Y::Fail(Box::new(opt(ws_message()))), true)
            }
            ("websocket", "ping") => {
                ms(self, args.first(), "ping");
                most(self, 1, "how long to wait for the pong, if anything");
                (Y::Fail(Box::new(Y::Num)), true)
            }
            ("websocket", "close") => {
                if let Some(a) = args.first() {
                    self.fit(a, &Y::Num, "the close code");
                    if let Some(n) = number(a) {
                        if n != 1000.0 && !(3000.0..=4999.0).contains(&n) {
                            let msg = format!("{n} is not a code a program closes with: 1000, or one of 3000 to 4999");
                            self.err(
                                p,
                                "H294",
                                &msg,
                                Some("ws.close(1000), or ws.close(4000, \"why\") for the program's own"),
                            );
                        }
                    }
                }
                if let Some(a) = args.get(1) {
                    self.fit(a, &Y::Str, "why it is closed");
                }
                most(self, 2, "a code and a reason, both optional");
                (Y::None, false)
            }
            ("buffer", "add") => {
                match args {
                    [a] => self.data_arg(Some(a), "a buffer's `add`", p),
                    _ => self.err(p, "H064", "a buffer's `add` takes text or bytes", None),
                }
                (buffer(), false)
            }
            ("buffer", "byte") => {
                match args {
                    [a] => {
                        self.fit(a, &Y::Num, "the byte");
                    }
                    _ => self.err(p, "H064", "a buffer's `byte` takes a number, 0 to 255", None),
                }
                (buffer(), false)
            }
            ("buffer", "put") => {
                match args {
                    [kind, n] => {
                        match kind {
                            Expr::Str(k) if super::BYTES_KINDS.contains(&k.as_str()) => {}
                            _ => {
                                let fix = "b.put(\"u32be\", n): i8 u16 i16 u32 i32 f32 f64 (little-endian), or u16be … for big-endian";
                                self.err(p, "H064", "a buffer's `put` takes a kind of number, written out", Some(fix));
                            }
                        }
                        self.fit(n, &Y::Num, "the number `put` adds");
                    }
                    _ => self.err(
                        p,
                        "H064",
                        "a buffer's `put` takes a kind of number and the number",
                        Some("b.put(\"i32be\", n)"),
                    ),
                }
                (buffer(), false)
            }
            ("buffer", "bytes") => (Y::Bytes, false),
            ("buffer", "clear") => (buffer(), false),
            _ => (Y::Unknown, false),
        }
    }
}
