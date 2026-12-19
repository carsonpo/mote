//! How a build is delivered: what names it (`build.txt`, a SHA-256 of each file a browser is
//! sent, and the hash of that list), and the strict policy a program may ask for
//! (`app "Mail" policy=strict`): a Content-Security-Policy made from the page as it was built
//! (each inline script and style by its hash, nothing by `unsafe-inline` or `unsafe-eval`), and
//! the other headers that go with it.
//!
//! Nothing here reads a clock, a path or the environment: the same page gives the same policy.

use crate::pwa::base64;

// ---- SHA-256 (FIPS 180-4) ----

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
    0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
    0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
    0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend(((data.len() as u64) * 8).to_be_bytes());
    let mut w = [0u32; 64];
    for block in msg.chunks(64) {
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ---- what names a build ----

/// The name of the list in a build's folder.
pub const BUILD_FILE: &str = "build.txt";

/// Whether a file a build wrote is one a browser is sent, and so is in the list. Not the list
/// itself; not what is beside the back end (`server/`, never served); not what is for whoever
/// runs it (`Dockerfile`, `.env.example`, `_headers`: a host reads that one, and sends none of
/// it); and not a `.gz`, which is a listed file as it travels.
pub fn listed(name: &str) -> bool {
    name != BUILD_FILE
        && !name.starts_with("server/")
        && name != "Dockerfile"
        && name != HEADERS_FILE
        && !name.split('/').any(|part| part.starts_with('.') && part != ".well-known")
        && !name.ends_with(".gz")
}

/// The list: a line a file, its SHA-256 in hex, two spaces, its path from the build's folder,
/// in the order of the paths' bytes. It is what `shasum -a 256` writes and what `shasum -a 256
/// -c build.txt` checks; the build's hash is the SHA-256 of this text.
pub fn build_list(files: &[(String, Vec<u8>)]) -> String {
    let mut lines: Vec<(&str, String)> =
        files.iter().filter(|f| listed(&f.0)).map(|f| (f.0.as_str(), hex(&sha256(&f.1)))).collect();
    lines.sort();
    lines.dedup_by(|a, b| a.0 == b.0);
    lines.iter().map(|(name, hash)| format!("{hash}  {name}\n")).collect()
}

/// The build's hash: of its list.
pub fn build_hash(list: &str) -> String {
    hex(&sha256(list.as_bytes()))
}

// ---- the strict policy ----

/// The file a build with the policy writes for a host that only serves files (Netlify,
/// Cloudflare Pages and others read it; `mote serve` does too).
pub const HEADERS_FILE: &str = "_headers";

/// What the program says of how it is delivered.
#[derive(Clone, Default, Debug)]
pub struct Said {
    /// `policy=strict`.
    pub strict: bool,
    /// `connect="https://api.example.com wss://relay.example.com"`: where else the page may ask.
    pub connect: Vec<String>,
    /// `images=`, `media=`, `frames=`: where else pictures, sound and film, and framed pages may come from.
    pub images: Vec<String>,
    pub media: Vec<String>,
    pub frames: Vec<String>,
    /// `update=ask`, in a build that has a service worker to keep one (`mote build`, not `--single`).
    pub ask: bool,
    /// The app says `update=ask`, whatever is being built.
    pub ask_said: bool,
}

/// One source of a list (`connect=`, `images=`, `media=`, `frames=`), as the policy takes it:
/// an origin (`https://api.example.com`, `wss://relay.example.com:8443`, `https://*.example.com`)
/// or a scheme alone (`https:`, `wss:`, `data:`, `blob:`). Never a keyword in quotes, and never
/// a `*` alone: a list that allows everything is no list.
pub fn source_ok(s: &str) -> bool {
    let plain = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'));
    if let Some(scheme) = s.strip_suffix(':') {
        return matches!(scheme, "https" | "wss" | "data" | "blob" | "http" | "ws");
    }
    let Some((scheme, rest)) = s.split_once("://") else { return false };
    if !matches!(scheme, "https" | "wss" | "http" | "ws") {
        return false;
    }
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (rest, None),
    };
    let host = host.strip_prefix("*.").unwrap_or(host);
    plain(host)
        && !host.starts_with('.')
        && !host.ends_with('.')
        && port.is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.chars().all(|c| c.is_ascii_digit()))
}

/// The inline scripts that run and the inline styles of a page, each as it stands between its
/// tags. A script with `src=` is another file, and one of a type that is data
/// (`application/json`) runs nothing.
pub fn inline(html: &str) -> (Vec<&str>, Vec<&str>) {
    let (mut scripts, mut styles) = (Vec::new(), Vec::new());
    let mut at = 0;
    // (One pass, in the page's order: a `<style>` written inside a script's text is that script's text.)
    loop {
        let next = [("<script", "</script>", 0), ("<style", "</style>", 1)]
            .into_iter()
            .filter_map(|(tag, end, into)| html[at..].find(tag).map(|i| (at + i, tag, end, into)))
            .min();
        let Some((open, tag, end, into)) = next else { break };
        // (`<scripted>` is no script: the tag's name ends there.)
        let after = html[open + tag.len()..].chars().next();
        if !matches!(after, Some('>' | ' ' | '\t' | '\n' | '/')) {
            at = open + tag.len();
            continue;
        }
        let Some(close) = html[open..].find('>').map(|c| open + c) else { break };
        let Some(stop) = html[close..].find(end).map(|c| close + c) else { break };
        let attrs = &html[open + tag.len()..close];
        let text = &html[close + 1..stop];
        if into == 1 {
            styles.push(text);
        } else if !attrs.contains("src=") && !attrs.contains("application/json") {
            scripts.push(text);
        }
        at = stop + end.len();
    }
    (scripts, styles)
}

/// `'sha256-…'`, as a policy names an inline script or style.
pub fn source_hash(text: &str) -> String {
    format!("'sha256-{}'", base64(&sha256(text.as_bytes())))
}

/// What a page needs of the policy that is read off the page itself.
#[derive(Default)]
pub struct Needs {
    /// It loads script files of its own (`mote.js`, an `extern js` file): `'self'` in `script-src`.
    pub own_scripts: bool,
    /// Other sites' scripts, by their exact addresses (`extern script`).
    pub scripts: Vec<String>,
    /// It has a service worker.
    pub worker: bool,
    /// Its `<base>` (routes that are paths).
    pub base: bool,
}

/// The Content-Security-Policy of a page as built, without `frame-ancestors` (which a `<meta>`
/// cannot say, and the back end says by `MOTE_FRAME`).
pub fn csp_with(html: &str, extra_scripts: &[&str], said: &Said, needs: &Needs) -> String {
    let (scripts, styles) = inline(html);
    let uniq = |all: Vec<String>| {
        let mut out: Vec<String> = Vec::new();
        for one in all {
            if !out.contains(&one) {
                out.push(one);
            }
        }
        out
    };
    let mut script_text: String = scripts.concat();
    for s in extra_scripts {
        script_text.push_str(s);
    }
    let mut script: Vec<String> = uniq(scripts.iter().map(|s| source_hash(s)).collect());
    if needs.own_scripts {
        script.insert(0, "'self'".into());
    }
    // (A battery is wasm, compiled where it is first called: the one word that lets it be.)
    if script_text.contains("WebAssembly") {
        script.push("'wasm-unsafe-eval'".into());
    }
    script.extend(needs.scripts.iter().cloned());
    let style: Vec<String> = uniq(styles.iter().map(|s| source_hash(s)).collect());
    // (A worker of the page's is made from text, at a `blob:` address.)
    let mut worker: Vec<&str> = Vec::new();
    if needs.worker {
        worker.push("'self'");
    }
    if script_text.contains("new Worker(") {
        worker.push("blob:");
    }
    let list = |own: &[&str], more: &[String]| -> String {
        let mut all: Vec<String> = own.iter().map(|s| s.to_string()).collect();
        for m in more {
            if !all.contains(m) {
                all.push(m.clone());
            }
        }
        all.join(" ")
    };
    let none = |v: String| if v.is_empty() { "'none'".to_string() } else { v };
    let mut out = vec![
        "default-src 'none'".to_string(),
        format!("script-src {}", none(script.join(" "))),
        format!("style-src {}", none(style.join(" "))),
        format!("img-src {}", list(&["'self'", "data:", "blob:"], &said.images)),
        "font-src 'self' data:".to_string(),
        format!("media-src {}", list(&["'self'", "data:", "blob:"], &said.media)),
        // (An address the page itself made of bytes it holds, `bytes.url()`, is the page's to read back: it leaves nothing.)
        format!(
            "connect-src {}",
            list(
                if script_text.contains("createObjectURL") { &["'self'", "blob:"] } else { &["'self'"] },
                &said.connect
            )
        ),
    ];
    if !worker.is_empty() {
        out.push(format!("worker-src {}", worker.join(" ")));
    }
    if needs.worker {
        out.push("manifest-src 'self'".to_string());
    }
    if !said.frames.is_empty() {
        out.push(format!("frame-src {}", list(&[], &said.frames)));
    }
    out.push(format!("base-uri {}", if needs.base { "'self'" } else { "'none'" }));
    out.push("form-action 'self'".to_string());
    out.join("; ")
}

/// `Permissions-Policy`: what the page's own code never asks for is not to be had, by it or by
/// anything in it. (Read off the page's script: the runtime's part for a camera is there only
/// where the program uses one.)
pub fn permissions_with(html: &str, extra_scripts: &[&str]) -> String {
    let (scripts, _) = inline(html);
    let mut text: String = scripts.concat();
    for s in extra_scripts {
        text.push_str(s);
    }
    let has = |word: &str| text.contains(word);
    let mut out = Vec::new();
    for (feature, used) in [
        ("accelerometer", false),
        ("bluetooth", false),
        ("camera", has("getUserMedia")),
        ("display-capture", has("getDisplayMedia")),
        ("geolocation", has("geolocation")),
        ("gyroscope", false),
        ("hid", false),
        ("magnetometer", false),
        ("microphone", has("getUserMedia")),
        ("midi", false),
        ("payment", false),
        ("serial", false),
        ("usb", false),
    ] {
        out.push(format!("{feature}=({})", if used { "self" } else { "" }));
    }
    out.join(", ")
}

pub const HSTS: &str = "max-age=63072000; includeSubDomains";
pub const REFERRER: &str = "no-referrer";
pub const OPENER: &str = "same-origin";

/// The `<meta>` a strict page carries, for a host that sends no header of its own: the policy
/// (all of it but `frame-ancestors`, which the standard does not take from a `<meta>`) and the
/// referrer's. `Strict-Transport-Security`, `Cross-Origin-Opener-Policy` and
/// `Permissions-Policy` are headers only.
pub fn meta(csp: &str) -> String {
    format!(
        "<meta http-equiv=Content-Security-Policy content=\"{}\"><meta name=referrer content=no-referrer>",
        csp.replace('&', "&amp;").replace('"', "&quot;")
    )
}

/// `_headers`: the same, and the headers a `<meta>` cannot say, for every address of the build.
pub fn headers_file(csp: &str, permissions: &str) -> String {
    format!(
        "/*\n  Content-Security-Policy: {csp}; frame-ancestors 'self'\n  Strict-Transport-Security: {HSTS}\n  Referrer-Policy: {REFERRER}\n  Cross-Origin-Opener-Policy: {OPENER}\n  Permissions-Policy: {permissions}\n  X-Content-Type-Options: nosniff\n"
    )
}

/// A `_headers` file whose `style-src` also names the style hashes a page's own policy (its
/// `<meta>`) names: a page a build wrote drawn has one more than the page as built.
pub fn with_styles_of(headers: &str, page: &str) -> String {
    let Some(at) = page.find("<meta http-equiv=Content-Security-Policy content=\"") else { return headers.to_string() };
    let rest = &page[at..];
    let Some(end) = rest.find("\">") else { return headers.to_string() };
    let Some(styles) = rest[..end].split("; ").find_map(|d| d.strip_prefix("style-src ")) else {
        return headers.to_string();
    };
    let Some(mine) = headers.find("style-src ") else { return headers.to_string() };
    let stop = headers[mine..].find(';').map(|i| mine + i).unwrap_or(headers.len());
    let mut all: Vec<&str> = headers[mine + "style-src ".len()..stop].split(' ').collect();
    for one in styles.split(' ') {
        if !all.contains(&one) {
            all.push(one);
        }
    }
    format!("{}style-src {}{}", &headers[..mine], all.join(" "), &headers[stop..])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FIPS 180-4's own examples (and NIST's two-block and million-`a` messages).
    #[test]
    fn sha256_is_the_standards() {
        let cases: [(&[u8], &str); 3] = [
            (b"", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
            (b"abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
            (
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
        ];
        for (data, want) in cases {
            assert_eq!(hex(&sha256(data)), want);
        }
        let long = vec![b'a'; 1_000_000];
        assert_eq!(hex(&sha256(&long)), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
        // (Every length around a block's edge pads rightly: 55, 56, 63, 64, 65 bytes.)
        assert_eq!(hex(&sha256(&[b'a'; 55])), "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318");
        assert_eq!(hex(&sha256(&[b'a'; 56])), "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a");
        assert_eq!(hex(&sha256(&[b'a'; 64])), "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb");
    }

    #[test]
    fn a_page_is_read_for_what_runs() {
        let page = "<meta charset=utf-8><script>a()</script><style>b{}</style><script type=\"application/json\" id=x>{}</script><script defer src=\"https://x.test/a.js\"></script><script type=module>c(\"<style>d{}<\\/style>\")</script><scripted>";
        let (scripts, styles) = inline(page);
        assert_eq!(scripts, vec!["a()", "c(\"<style>d{}<\\/style>\")"]);
        assert_eq!(styles, vec!["b{}"]);
    }

    #[test]
    fn sources_are_origins_or_schemes() {
        for ok in
            ["https://api.example.com", "wss://relay.example.com:8443", "https://*.example.com", "https:", "data:"]
        {
            assert!(source_ok(ok), "{ok}");
        }
        for no in
            ["*", "'unsafe-inline'", "https://a.test/path", "example.com", "https://", "javascript:", "https://a b"]
        {
            assert!(!source_ok(no), "{no}");
        }
    }

    #[test]
    fn the_list_is_what_shasum_writes() {
        let files = vec![
            ("index.html".to_string(), b"abc".to_vec()),
            ("assets/a.txt".to_string(), b"".to_vec()),
            ("server/main.js".to_string(), b"x".to_vec()),
            ("index.html.gz".to_string(), b"x".to_vec()),
            (".env.example".to_string(), b"x".to_vec()),
        ];
        assert_eq!(
            build_list(&files),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  assets/a.txt\nba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  index.html\n"
        );
    }
}
