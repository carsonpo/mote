//! What makes a build installable: the manifest, the
//! service worker, and an icon when the app brings none. The PNG encoder is
//! in-tree; its deflate is the `flate` battery's.

use crate::diag::{json_str, json_strict};
use crate::flate;

// ---- PNG ----

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(data);
    let crc = flate::crc32(&out[start..]);
    out.extend(crc.to_be_bytes());
}

/// A two-colour PNG, one bit per pixel. `on(x, y)` picks the second colour.
pub fn png(size: u32, colors: [[u8; 3]; 2], on: impl Fn(u32, u32) -> bool) -> Vec<u8> {
    let row = (size as usize).div_ceil(8);
    let mut raw = Vec::with_capacity((row + 1) * size as usize);
    let mut prev = vec![0u8; row];
    for y in 0..size {
        let mut cur = vec![0u8; row];
        for x in 0..size {
            if on(x, y) {
                cur[x as usize / 8] |= 0x80 >> (x % 8);
            }
        }
        // Filter 2 (Up): a row that repeats the one above becomes zeros.
        raw.push(2);
        raw.extend(cur.iter().zip(&prev).map(|(c, p)| c.wrapping_sub(*p)));
        prev = cur;
    }
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut ihdr = Vec::new();
    ihdr.extend(size.to_be_bytes());
    ihdr.extend(size.to_be_bytes());
    ihdr.extend([1, 3, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"PLTE", &colors.concat());
    chunk(&mut out, b"IDAT", &flate::zlib(&raw, 9));
    chunk(&mut out, b"IEND", &[]);
    out
}

/// The width and height a PNG file declares.
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let n = |i: usize| u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    Some((n(16), n(20)))
}

/// The width and height a JPEG file declares: in its first frame header (an SOF marker),
/// found by stepping over the segments before it.
pub fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 4 || bytes[0] != 0xff || bytes[1] != 0xd8 {
        return None;
    }
    let mut i = 2;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xff {
            return None;
        }
        let marker = bytes[i + 1];
        // (Fill bytes, and the markers that stand alone.)
        if marker == 0xff {
            i += 1;
            continue;
        }
        if marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            i += 2;
            continue;
        }
        let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
        // SOF0–SOF15, but for DHT (c4), JPG (c8) and DAC (cc), which share the range.
        if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            if i + 9 > bytes.len() {
                return None;
            }
            let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
            let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
            return Some((w, h));
        }
        if len < 2 {
            return None;
        }
        i += 2 + len;
    }
    None
}

/// A PNG's or a JPEG's width and height.
pub fn picture_size(bytes: &[u8]) -> Option<(u32, u32)> {
    png_size(bytes).or_else(|| jpeg_size(bytes))
}

// ---- the generated icon ----

/// A 5×7 face for A–Z and 0–9, one row per item, the left pixel the high bit.
const FACE: [[u8; 7]; 36] = [
    [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
    [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e],
    [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e],
    [0x1e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1e],
    [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
    [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
    [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f],
    [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
    [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e],
    [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0c],
    [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
    [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
    [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
    [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
    [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
    [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10],
    [0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d],
    [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
    [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e],
    [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
    [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
    [0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04],
    [0x11, 0x11, 0x11, 0x15, 0x15, 0x1b, 0x11],
    [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11],
    [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04],
    [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f],
    [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
    [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
    [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f],
    [0x1e, 0x01, 0x01, 0x0e, 0x01, 0x01, 0x1e],
    [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
    [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e],
    [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e],
    [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
    [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
    [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c],
];

/// `#rgb` or `#rrggbb` to bytes.
pub fn rgb(hex: &str) -> [u8; 3] {
    let h: Vec<u32> = hex.trim_start_matches('#').chars().filter_map(|c| c.to_digit(16)).collect();
    match h.len() {
        3 | 4 => [(h[0] * 17) as u8, (h[1] * 17) as u8, (h[2] * 17) as u8],
        6 | 8 => [(h[0] * 16 + h[1]) as u8, (h[2] * 16 + h[3]) as u8, (h[4] * 16 + h[5]) as u8],
        _ => [10, 108, 255],
    }
}

/// The app's first letter in white on its accent colour, full bleed with the
/// letter inside the middle 60%, so the system's mask never cuts it.
pub fn icon(size: u32, title: &str, accent: &str) -> Vec<u8> {
    let glyph = title.chars().find(|c| c.is_ascii_alphanumeric()).map(|c| {
        let c = c.to_ascii_uppercase();
        FACE[if c.is_ascii_digit() { 26 + (c as usize - '0' as usize) } else { c as usize - 'A' as usize }]
    });
    let cell = size / 12;
    let (x0, y0) = ((size - cell * 5) / 2, (size - cell * 7) / 2);
    png(size, [rgb(accent), [255, 255, 255]], |x, y| {
        if x < x0 || y < y0 {
            return false;
        }
        let (cx, cy) = ((x - x0) / cell, (y - y0) / cell);
        match glyph {
            Some(g) => cx < 5 && cy < 7 && g[cy as usize] & (0x10 >> cx) != 0,
            // No letter to show: a plain mark.
            None => cx < 5 && (1..6).contains(&cy),
        }
    })
}

// ---- manifest and service worker ----

pub struct Icon {
    pub src: String,
    pub sizes: String,
    pub mime: &'static str,
}

/// What an installed app is beside its name and icons, as the `app` line says it: a fixed `id`
/// and `scope`, what may be shared into it, the links it handles and the files it opens, and
/// the shortcuts on its icon. Unsaid, each is what it was before there were any.
#[derive(Default, Clone)]
pub struct Installed {
    /// `id="mail"`: the app's own name to the browser, kept as the app moves (unsaid: `./`).
    pub id: Option<String>,
    /// `scope="/mail/"`: which addresses are the app's (unsaid: `./`, the folder of the page).
    pub scope: Option<String>,
    /// `share="text links image/* .eml"`: a share target. The kinds of files it takes, if any.
    pub share: Option<Vec<String>>,
    /// `handles="mailto"`: the links it opens (`protocol_handlers`).
    pub handles: Vec<String>,
    /// `opens=".eml .mbox"`: the files the system opens with it (`file_handlers`).
    pub opens: Vec<String>,
    /// `shortcuts="New message: #/compose; Inbox: #/inbox"`: on the app's icon.
    pub shortcuts: Vec<(String, String)>,
}

/// The media type a file's ending is opened as (a file handler names both).
fn kind_of(ending: &str) -> &'static str {
    match ending.trim_start_matches('.').to_ascii_lowercase().as_str() {
        "eml" => "message/rfc822",
        "mbox" => "application/mbox",
        "ics" => "text/calendar",
        "vcf" => "text/vcard",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

impl Installed {
    /// The manifest's fields for it, each after a comma; "" when nothing is said.
    fn fields(&self) -> String {
        let mut o = String::new();
        let list = |xs: &[String]| xs.iter().map(|x| json_strict(x)).collect::<Vec<_>>().join(",");
        if let Some(kinds) = &self.share {
            let files = if kinds.is_empty() {
                String::new()
            } else {
                format!(",\"files\":[{{\"name\":\"files\",\"accept\":[{}]}}]", list(kinds))
            };
            o.push_str(&format!(",\"share_target\":{{\"action\":\"./mote-share\",\"method\":\"POST\",\"enctype\":\"multipart/form-data\",\"params\":{{\"title\":\"title\",\"text\":\"text\",\"url\":\"url\"{files}}}}}"));
        }
        if !self.handles.is_empty() {
            let one: Vec<String> = self
                .handles
                .iter()
                .map(|p| format!("{{\"protocol\":{},\"url\":\"./?mote-link=%s\"}}", json_strict(p)))
                .collect();
            o.push_str(&format!(",\"protocol_handlers\":[{}]", one.join(",")));
        }
        if !self.opens.is_empty() {
            // (Grouped by kind, each kind once, in the order first said.)
            let mut kinds: Vec<(&str, Vec<String>)> = Vec::new();
            for e in &self.opens {
                let k = kind_of(e);
                match kinds.iter_mut().find(|(n, _)| *n == k) {
                    Some((_, es)) => es.push(e.clone()),
                    None => kinds.push((k, vec![e.clone()])),
                }
            }
            let accept: Vec<String> =
                kinds.iter().map(|(k, es)| format!("{}:[{}]", json_strict(k), list(es))).collect();
            o.push_str(&format!(",\"file_handlers\":[{{\"action\":\"./\",\"accept\":{{{}}}}}]", accept.join(",")));
        }
        if !self.shortcuts.is_empty() {
            let one: Vec<String> = self
                .shortcuts
                .iter()
                .map(|(n, u)| format!("{{\"name\":{},\"url\":{}}}", json_strict(n), json_strict(u)))
                .collect();
            o.push_str(&format!(",\"shortcuts\":[{}]", one.join(",")));
        }
        o
    }
}

/// (A file read as JSON: a `<` in the app's name is `\u003c`, not JavaScript's `\x3c`.)
#[cfg(test)]
pub fn manifest(title: &str, theme: &str, icons: &[Icon]) -> String {
    manifest_with(title, theme, icons, &Installed::default())
}

/// The manifest, with what the `app` line says of the installed app.
pub fn manifest_with(title: &str, theme: &str, icons: &[Icon], said: &Installed) -> String {
    let icons: Vec<String> = icons
        .iter()
        .map(|i| {
            format!(
                "{{\"src\":{},\"sizes\":{},\"type\":{},\"purpose\":\"any maskable\"}}",
                json_strict(&i.src),
                json_strict(&i.sizes),
                json_strict(i.mime)
            )
        })
        .collect();
    format!(
        "{{\"name\":{0},\"short_name\":{0},\"id\":{3},\"start_url\":\"./\",\"scope\":{4},\"display\":\"standalone\",\"background_color\":\"#ffffff\",\"theme_color\":{1},\"icons\":[{2}]{5}}}",
        json_strict(title),
        json_strict(theme),
        icons.join(","),
        json_strict(said.id.as_deref().unwrap_or("./")),
        json_strict(said.scope.as_deref().unwrap_or("./")),
        said.fields()
    )
}

/// FNV-1a: names a build's cache. It only has to change when the build does.
pub fn hash(parts: &[&[u8]]) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for p in parts {
        for &b in *p {
            h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

/// The service worker. It stores the build at install and answers from
/// that store first, so the app opens offline. A new build is a new worker
/// with a new store; the browser installs it in the background and it takes
/// over once every window of the old one has closed.
/// `push`: the page shows notifications a server sends ({title, body, url,
/// data, tag, silent, renotify} as JSON); a press on one brings a window of
/// the app forward and tells it (`on notify.opened`), or opens the app at the
/// note's `url` when it has no window.
/// `ahead`: the back end sends each page drawn, with its data (`render=ahead`): a page is then
/// asked of the back end first, and the stored one is for when it cannot be reached (it holds
/// the data of the day it was stored).
pub fn service_worker(title: &str, build: &str, files: &[String], push: bool, ahead: bool, more: &More) -> String {
    let slug: String =
        title.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let prefix = format!("mote:{slug}:");
    // (Each file once: a name both the program's `public/` and the build give is one file, and a
    // browser refuses to store a list that names an address twice, which leaves no worker at all.)
    let mut seen = std::collections::HashSet::new();
    let list: Vec<String> = std::iter::once("./".to_string())
        .chain(files.iter().map(|f| format!("./{f}")))
        .filter(|f| seen.insert(f.clone()))
        .map(|f| json_str(&f))
        .collect();
    format!(
        "const P={p},C=P+{b},A=[{a}];\
addEventListener(\"install\",e=>e.waitUntil(caches.open(C).then(c=>c.addAll(A)).then(()=>skipWaiting())));\
addEventListener(\"activate\",e=>e.waitUntil(caches.keys().then(k=>Promise.all(k.filter(n=>n.startsWith(P)&&n!=C).map(n=>caches.delete(n)))).then(()=>clients.claim())));\
addEventListener(\"fetch\",e=>{{const r=e.request;if(r.method!=\"GET\"||new URL(r.url).origin!=location.origin)return;{n}\
e.respondWith(caches.open(C).then(c=>c.match(r,{{ignoreSearch:true}})).then(m=>m||fetch(r).catch(()=>r.mode==\"navigate\"?caches.match(\"./\"):Response.error())))}});",
        p = json_str(&prefix),
        n = if ahead {
            "if(r.mode==\"navigate\"){e.respondWith(fetch(r).catch(()=>caches.open(C).then(c=>c.match(r,{ignoreSearch:true})).then(m=>m||caches.match(\"./\"))));return}"
        } else {
            ""
        },
        b = json_str(build),
        a = list.join(",")
    ) + &more.push_part(push, title, false)
        + &more.share_part()
}

/// Self-unregistering service worker emitted for `offline=off`: never intercepts fetches,
/// immediately clears any previous offline caches for this app, and unregisters itself so
/// returning visitors never stay pinned to an older cached build.
pub fn service_worker_off(title: &str) -> String {
    let slug: String =
        title.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let prefix = format!("mote:{slug}:");
    format!(
        "const P={p};\
addEventListener(\"install\",()=>skipWaiting());\
addEventListener(\"activate\",e=>e.waitUntil(caches.keys().then(k=>Promise.all(k.filter(n=>n.startsWith(P)).map(n=>caches.delete(n)))).then(()=>registration.unregister())));",
        p = json_str(&prefix),
    )
}

/// What the worker carries beyond its build, by what the program says: its own push handler
/// (`on push.received`, sw.rs), notifications with buttons (`notify.show(…, {actions})`), and a
/// share target (`app … share=`). All false: the worker is the bytes it was before there were any.
#[derive(Default)]
pub struct More {
    /// `on push.received`: the worker loads `push.js`, and hands each push to it.
    pub handler: bool,
    /// A press is told with the button pressed, and a window opened for one is told too.
    pub actions: bool,
    /// `share=`: the POST of a share is taken here (`./mote-share`), and the page sent to it.
    pub share: bool,
    /// The pages show calls' rings (`rtc.rings()`) and the program notifies: a ring pushed by the
    /// back end is shown with Answer and Decline, and closed when it is over (`RING`).
    pub rings: bool,
}

/// What a worker shows for a push whose handler showed nothing (or failed, or is not the build's):
/// a browser requires a notification for each push. The app's name and these words, never
/// anything the push carried.
pub const DEFAULT_BODY: &str = "Something new";

impl More {
    fn push_part(&self, push: bool, title: &str, ask: bool) -> String {
        if !push && !self.handler {
            return String::new();
        }
        // (A ring is the runtime's own, heard before anything else: what follows never sees one.)
        let ring = if self.rings { RING } else { "" };
        ring.to_string() + &self.rest_part(title, ask)
    }

    fn rest_part(&self, title: &str, ask: bool) -> String {
        if !self.handler && !self.actions {
            // What arrives is shown, and keeps what it was sent with ({id, title, body, url, data}). A press
            // closes it; then the window in front (or any) is told which one was pressed and brought forward,
            // or, with no window, the app is opened at the note's `url`.
            return PUSH.into();
        }
        let mut o = String::new();
        if self.handler {
            // The handler: `push.js`, a file of the build (sw.rs). Loaded as the worker starts, as
            // a browser lets a worker load a script only then; a worker whose file could not be had
            // has no handler, and shows the default.
            o.push_str(&format!("let H$,R$;try{{importScripts(\"{}\");H$=self.MPF}}catch{{}}", crate::sw::FILE));
            // Whether the handler is the one of the build the app runs: under `update=ask`, the text
            // of the one loaded is held against the build's own kept copy (whose SHA-256 its list
            // names); else the worker is the build's, and so is what it loaded.
            if ask {
                o.push_str("let V$=async()=>{if(!H$)return false;const n=await G(\"now\"),c=n&&await caches.open(P+n),m=c&&await c.match(\"push.js\");return!!m&&await m.text()==\"self.MPF=\"+H$+\";\"};");
            } else {
                o.push_str("let V$=async()=>!!H$;");
            }
            let t = json_str(title);
            o.push_str(&format!(
                "addEventListener(\"push\",e=>e.waitUntil((async()=>{{let d=null;if(e.data){{try{{d=e.data.json()}}catch{{d=e.data.text()}}}}const n=self.__motenotes||0;\
try{{if(await V$())await(R$||=H$())(d)}}catch(x){{console.warn(\"mote: on push.received failed: \"+(x&&x.message||x))}}\
if((self.__motenotes||0)==n)await registration.showNotification({t},{{body:{b},data:{{id:0,title:{t},body:{b},url:\"\",data:null}}}})}})()));",
                b = json_str(DEFAULT_BODY)
            ));
        } else {
            o.push_str(PUSH_SHOW);
        }
        o.push_str(CLICK);
        o
    }

    fn share_part(&self) -> String {
        if !self.share {
            return String::new();
        }
        SHARE.into()
    }
}

/// The share target's POST (`share_target`, at `./mote-share`): what came in (title, text, url
/// and files) is kept in the database `mote:handed` under a new id, and the page is sent to
/// `?mote-handed=<id>`, where it takes it (`on app.handed`, runtime/page/delivery.mote, APH).
const SHARE: &str = "addEventListener(\"fetch\",e=>{const r=e.request,u=new URL(r.url),s=new URL(registration.scope).pathname;if(r.method!=\"POST\"||u.origin!=location.origin||u.pathname!=s+\"mote-share\")return;\
e.respondWith((async()=>{const f=await r.formData(),i=crypto.randomUUID(),v={title:String(f.get(\"title\")||\"\"),text:String(f.get(\"text\")||\"\"),url:String(f.get(\"url\")||\"\"),files:f.getAll(\"files\").filter(x=>typeof x!=\"string\")};\
await new Promise((ok,no)=>{const q=indexedDB.open(\"mote:handed\",1);q.onupgradeneeded=()=>q.result.createObjectStore(\"given\");q.onerror=()=>no(q.error);q.onsuccess=()=>{const d=q.result,t=d.transaction(\"given\",\"readwrite\");t.objectStore(\"given\").put(v,i);t.oncomplete=()=>{d.close();ok()};t.onerror=()=>no(t.error)}});\
return Response.redirect(s+\"?mote-handed=\"+i,303)})())});";

/// A call's ring, pushed by the back end (runtime/server/rtc.mote, part RTSP): `{ring: {id, s:
/// "ringing", room, from, name, at, url}}` is shown as "<name> is calling" with Answer and
/// Decline, under the tag `mote-ring:<id>`, until it is dealt with; `{ring: {id, s, name}}`, the
/// ring over (answered, declined, missed), closes it. A browser wants something shown for every
/// push, so then, unless a window of the app is in view, a quiet note of how it ended is shown
/// under a tag of its own (`…:over`: never the ringing one's tag, which a browser may hold as one
/// place until the first is gone). A ring the device shows already is not shown again.
///
/// Decline is the call `rtc.decline` (POST /rpc/rtc.decline, with the browser's own session).
/// Answer, or a press on the notification itself (a browser that draws no buttons has only that),
/// brings the app's window forward, or opens the app at the ring's `url`, and tells it
/// `{mote: "answer", ring}`: `on rtc.answer` (part RTCA). Each listener stops the event there,
/// so the program's own push handler and the press of other notifications never see a ring.
const RING: &str = "addEventListener(\"push\",e=>{let d=null;try{d=e.data&&e.data.json()}catch{}const r=d&&typeof d==\"object\"?d.ring:null;if(!r||typeof r!=\"object\")return;e.stopImmediatePropagation();\
const t=\"mote-ring:\"+r.id;e.waitUntil((async()=>{const o=await registration.getNotifications({tag:t});\
if(r.s==\"ringing\"){if(o.length)return;const n=String(r.name||\"\")||\"Someone\";\
return registration.showNotification(n+\" is calling\",{body:\"Answer to join the call.\",tag:t,requireInteraction:true,actions:[{action:\"answer\",title:\"Answer\"},{action:\"decline\",title:\"Decline\"}],\
data:{ring:{id:String(r.id),room:String(r.room||\"\"),from:String(r.from||\"\"),name:String(r.name||\"\")},url:String(r.url||\"./\")}})}\
for(const n of o)n.close();const w=await clients.matchAll({type:\"window\",includeUncontrolled:true});if(w.some(c=>c.focused||c.visibilityState==\"visible\"))return;\
const s={missed:\"Missed call\",declined:\"Call declined\",answered:\"Call answered\"}[r.s]||\"Call ended\";\
return registration.showNotification(s,{body:String(r.name||\"\"),tag:t+\":over\",silent:true,data:{ringOver:String(r.id)}})})())});\
addEventListener(\"notificationclick\",e=>{const n=e.notification,k=n.data;if(!k||typeof k!=\"object\"||!(k.ring||k.ringOver))return;e.stopImmediatePropagation();n.close();\
if(k.ring&&e.action==\"decline\")return e.waitUntil(fetch(\"/rpc/rtc.decline\",{method:\"POST\",headers:{\"content-type\":\"application/json\"},body:JSON.stringify([k.ring.id])}).catch(()=>{}));\
const m=k.ring?{mote:\"answer\",ring:k.ring}:null;\
e.waitUntil(clients.matchAll({type:\"window\",includeUncontrolled:true}).then(async w=>{let c=w.find(c=>c.focused)||w.find(c=>c.visibilityState==\"visible\")||w[0];\
if(!c){c=await clients.openWindow(k.url||\"./\");if(c&&m)c.postMessage(m);return}if(m)c.postMessage(m);return c.focus().catch(()=>{})}))});";

/// What a push from the back end shows (as `PUSH`), with the buttons it names.
const PUSH_SHOW: &str = "addEventListener(\"push\",e=>{let d={};try{d=e.data.json()}catch{d={title:e.data?e.data.text():\"\"}}if(!d||typeof d!=\"object\")d={title:String(d??\"\")};\
const o={body:d.body,data:{id:d.id||0,title:String(d.title||\"\"),body:String(d.body||\"\"),url:String(d.url||\"\"),data:d.data??null}};\
if(d.tag){o.tag=String(d.tag);if(d.renotify)o.renotify=true}if(d.silent)o.silent=true;\
e.waitUntil(registration.showNotification(d.title||\"\",o))});";

/// A press on a notification, or on one of its buttons: `{id, title, body, url, data, action}` to
/// the window in front (or any), brought forward; with no window, the app is opened at the note's
/// `url` and that window is told (it hears it once it listens, `on notify.opened`).
const CLICK: &str = "addEventListener(\"notificationclick\",e=>{const n=e.notification,k=n.data,d=k&&typeof k==\"object\"?{...k}:{id:0,title:n.title,body:n.body||\"\",url:typeof k==\"string\"?k:\"\",data:null};d.action=e.action||\"\";n.close();\
e.waitUntil(clients.matchAll({type:\"window\",includeUncontrolled:true}).then(async w=>{let c=w.find(c=>c.focused)||w.find(c=>c.visibilityState==\"visible\")||w[0];\
if(!c){c=await clients.openWindow(d.url||\"./\");if(c)c.postMessage({mote:\"opened\",note:d});return}c.postMessage({mote:\"opened\",note:d});return c.focus().catch(()=>{})}))});";

/// What a service worker does with a notification a server pushed, and with a press on one.
const PUSH: &str = "addEventListener(\"push\",e=>{let d={};try{d=e.data.json()}catch{d={title:e.data?e.data.text():\"\"}}if(!d||typeof d!=\"object\")d={title:String(d??\"\")};\
const o={body:d.body,data:{id:d.id||0,title:String(d.title||\"\"),body:String(d.body||\"\"),url:String(d.url||\"\"),data:d.data??null}};\
if(d.tag){o.tag=String(d.tag);if(d.renotify)o.renotify=true}if(d.silent)o.silent=true;\
e.waitUntil(registration.showNotification(d.title||\"\",o))});\
addEventListener(\"notificationclick\",e=>{const n=e.notification,k=n.data,d=k&&typeof k==\"object\"?k:{id:0,title:n.title,body:n.body||\"\",url:typeof k==\"string\"?k:\"\",data:null};n.close();\
e.waitUntil(clients.matchAll({type:\"window\",includeUncontrolled:true}).then(w=>{const c=w.find(c=>c.focused)||w.find(c=>c.visibilityState==\"visible\")||w[0];\
if(!c)return clients.openWindow(d.url||\"./\");c.postMessage({mote:\"opened\",note:d});return c.focus().catch(()=>{})}))});";

/// The service worker of an app that says `update=ask`. It holds no build's name and no list of
/// files: it is the same bytes for every build of the program (by one compiler), so a new build
/// is not a new worker, and the browser has nothing to install over the old one.
///
/// What it keeps (the Cache API, under `mote:<app>:`): one store a build, named by the build's
/// hash (the SHA-256 of `build.txt`); and in the store `@`, which build is the app's now (`now`)
/// and which waits (`next`). A build is kept only whole and only as listed: each file of
/// `build.txt` is fetched and its SHA-256 held against the list's, and one that differs keeps
/// the build out.
///
/// It answers from the build that is the app's now, and from no other; an address in the app
/// (one with no file) is that build's page. Each time the page is opened it asks the server for
/// `build.txt`; a list that is neither build's is fetched beside them, and the windows are told
/// (`{mote:"update",build}`). A window's `{mote:"update"}` makes the waiting build the app's,
/// drops the old one and tells every window (`{mote:"switched"}`), which load again.
///
/// A build that never starts is not kept for ever. A page tells the worker it started once it is
/// drawn (`{mote:"waiting"}`, which a page of an older Mote sends as it begins), and the worker
/// marks the build it runs as one that started (`ok`). A navigation to a build that has never
/// started in this browser is watched (`Y`): if its window is still open `D` (20 s) later and
/// has not said it started, or after three such navigations over at least `D` (where the
/// browser stopped the worker meanwhile, `tries`), the build is left (`Z`): for the one that
/// waits, or for the server's newest (asked for then) if none waits, and every window is loaded
/// again; the page then hears it as `forced` (`{mote:"forced"}`). A build that started once is
/// never left without the person's word.
///
/// `back`: the paths the back end answers itself (`server route`s, as written: `/hooks/:token`),
/// which are never the page.
pub fn service_worker_ask(title: &str, push: bool, back: &[String], more: &More) -> String {
    let slug: String =
        title.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let prefix = format!("mote:{slug}:");
    let back: Vec<String> = back.iter().map(|b| json_str(b)).collect();
    format!(
        "const P={p},M=P+\"@\",B=[{b}];\
const X=async b=>[...new Uint8Array(await crypto.subtle.digest(\"SHA-256\",b))].map(x=>x.toString(16).padStart(2,\"0\")).join(\"\");\
const G=async k=>(await(await caches.open(M)).match(k))?.text()||\"\";\
const K=async(k,v)=>{{const c=await caches.open(M);return v?c.put(k,new Response(v)):c.delete(k)}};\
const T=async m=>{{for(const c of await clients.matchAll({{type:\"window\",includeUncontrolled:true}}))c.postMessage(m)}};\
const F=async t=>{{const h=await X(new TextEncoder().encode(t)),c=await caches.open(P+h);\
try{{await Promise.all(t.split(\"\\n\").filter(Boolean).map(async l=>{{const n=l.slice(66),r=await fetch(n,{{cache:\"no-store\",headers:{{\"x-mote-built\":\"1\"}}}});\
if(!r.ok)throw Error(\"mote: \"+n+\" could not be fetched (\"+r.status+\")\");const b=await r.arrayBuffer();\
if(await X(b)!=l.slice(0,64))throw Error(\"mote: \"+n+\" is not the file build.txt names (its SHA-256 differs): something between the server and the browser changed it, such as a CDN that adds a script to a page or rewrites the addresses in it. Turn that off for this site: see Mote's docs/delivery.md, A host that rewrites pages\");\
const d=new Headers(r.headers);d.delete(\"content-encoding\");d.delete(\"content-length\");await c.put(n,new Response(b,{{headers:d}}))}}));\
await c.put(\"build.txt\",new Response(t,{{headers:{{\"content-type\":\"text/plain; charset=utf-8\"}}}}))}}catch(e){{await caches.delete(P+h);throw e}}return h}};\
const L=async()=>(await fetch(\"build.txt\",{{cache:\"no-store\"}}).then(r=>r.ok?r.text():\"\")).replace(/^(?![0-9a-f]{{64}}  \\S)[^]*$/,\"\");\
let W;const U=()=>W||=(async()=>{{const t=await L();if(!t)return G(\"next\");const h=await X(new TextEncoder().encode(t)),n=await G(\"now\"),w=await G(\"next\");\
if(h==n){{if(w){{await K(\"next\");await caches.delete(P+w)}}return\"\"}}\
if(h!=w){{await F(t);await K(\"next\",h);if(w)await caches.delete(P+w)}}await T({{mote:\"update\",build:h}});return h}})().finally(()=>W=0);\
const D=20000,Q=new Map,R=new Map;\
const O=async i=>{{const n=await G(\"now\"),b=Q.get(i)||n;Q.delete(i);if(n&&b==n){{if(await G(\"ok\")!=n){{await K(\"ok\",n);await K(\"tries\")}}for(const k of R.values())k();R.clear()}}}};\
const Z=async n=>{{const v=async()=>await G(\"now\")==n&&await G(\"ok\")!=n;if(!await v())return;let w=await G(\"next\");if(!w){{await U().catch(()=>0);w=await G(\"next\")}}if(!w||!await v())return;\
await K(\"now\",w);await K(\"next\");await K(\"tries\");await K(\"forced\",w);await caches.delete(P+n);\
for(const c of await clients.matchAll({{type:\"window\"}}))c.navigate(c.url).catch(()=>0)}};\
const Y=async(n,i)=>{{const t=(await G(\"tries\")).split(\" \"),s=t[0]==n,c=s?+t[1]+1:1,f=s?+t[2]:Date.now();await K(\"tries\",n+\" \"+c+\" \"+f);\
if(c>=3&&Date.now()-f>=D)return Z(n);if(!i)return;await new Promise(k=>{{R.set(i,k);setTimeout(k,D)}});R.delete(i);Q.delete(i);if(await G(\"ok\")!=n&&await clients.get(i))await Z(n)}};\
addEventListener(\"install\",e=>e.waitUntil((async()=>{{if(!await G(\"now\")){{const t=await L();if(!t)throw Error(\"mote: no build.txt\");await K(\"now\",await F(t))}}{v}await skipWaiting()}})()));\
addEventListener(\"activate\",e=>e.waitUntil((async()=>{{const n=await G(\"now\"),w=await G(\"next\");\
await Promise.all((await caches.keys()).filter(k=>k.startsWith(P)&&k!=M&&k!=P+n&&k!=P+w).map(k=>caches.delete(k)));await clients.claim()}})()));\
const S=new URL(registration.scope).pathname;\
const A=u=>{{const p=u.pathname.slice(S.length-1),s=p.split(\"/\");if(s.pop().includes(\".\")||/^\\/(rpc|file)\\/|^\\/(live|healthz|readyz)$/.test(p))return 0;\
const g=p.split(\"/\");return!B.some(b=>{{const q=b.split(\"/\");return q.length==g.length&&q.every((x,i)=>x[0]==\":\"?g[i]!=\"\":x==g[i])}})}};\
addEventListener(\"fetch\",e=>{{const r=e.request,u=new URL(r.url);if(r.method!=\"GET\"||u.origin!=location.origin||!u.pathname.startsWith(S))return;\
e.respondWith((async()=>{{const n=await G(\"now\"),c=n&&await caches.open(P+n);let f=u.pathname.slice(S.length);if(!f||f.endsWith(\"/\"))f+=\"index.html\";\
let m=c&&await c.match(f);if(!m&&c&&r.mode==\"navigate\"&&A(u))m=await c.match(\"index.html\");\
if(m){{if(r.mode==\"navigate\"){{e.waitUntil(U().catch(()=>0));if(n&&await G(\"ok\")!=n){{const i=e.resultingClientId;if(i)Q.set(i,n);e.waitUntil(Y(n,i).catch(()=>0))}}}}return m}}\
return fetch(r).catch(()=>r.mode==\"navigate\"&&c?c.match(\"index.html\"):Response.error())}})())}});\
addEventListener(\"message\",e=>{{const d=e.data,p=e.ports[0];if(!d)return;if(d.mote==\"waiting\")e.waitUntil(O(e.source&&e.source.id));if(!p)return;e.waitUntil((async()=>{{\
if(d.mote==\"check\")p.postMessage(await U().catch(()=>\"\"));\
else if(d.mote==\"waiting\")p.postMessage(await G(\"next\"));\
else if(d.mote==\"forced\"){{const f=await G(\"forced\");if(f)await K(\"forced\");p.postMessage(f)}}\
else if(d.mote==\"build\")p.postMessage(await G(\"now\"));\
else if(d.mote==\"update\"){{const w=await G(\"next\"),n=await G(\"now\");if(!w)return p.postMessage(false);\
await K(\"now\",w);await K(\"next\");await caches.delete(P+n);p.postMessage(true);await T({{mote:\"switched\",build:w}}){u}}}}})())}});",
        p = json_str(&prefix),
        b = back.join(","),
        // (With a push handler of the program's: the worker is asked to load the new build's `push.js`.)
        // (And one whose `push.js` is not the one the build it keeps names is not installed: the
        // worker there now stays, with the handler of the build the app runs.)
        v = if more.handler { "if(!await V$())throw Error(\"mote: push.js is not the one of the build this app keeps\");" } else { "" },
        u = if more.handler { ";registration.update().catch(()=>0)" } else { "" }
    ) + &more.push_part(push, title, true)
        + &more.share_part()
}

/// Standard base64, for wasm carried inside a page.
pub fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        o.push(A[(n >> 18) as usize & 63] as char);
        o.push(A[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 { A[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if c.len() > 2 { A[n as usize & 63] as char } else { '=' });
    }
    o
}
