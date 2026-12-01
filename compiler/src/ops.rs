//! What `mote build` writes for whoever runs the back end: `Dockerfile`,
//! `.env.example`, and a `.gz` beside each text file. All of it is text the
//! compiler composes from what it knows of the program: nothing is downloaded,
//! nothing is run. The back end never serves the first two.

use crate::ast::{walk_body, Body, Expr};
use crate::parse::FILE_LINES;
use std::path::PathBuf;

/// The Bun image a built back end is run on: a version, never `latest`, so that
/// the same build makes the same container tomorrow.
pub const BUN_IMAGE: &str = "oven/bun:1.4.5-slim";

/// Every `env("KEY")` the program reads with its key written out: the key, and
/// each place that reads it (`app.mote:12`), in the order met.
/// A rule's `setting("KEY")` is one too.
pub fn env_keys(body: &Body, sources: &[PathBuf]) -> Vec<(String, Vec<String>)> {
    let mut out = keys_of(body, sources, "env");
    // (A secret that may be left unset, `secret("KEY", "")`, is a setting of this kind too.)
    if !crate::guard::own(body, "secret") {
        walk_body(body, &mut |e| {
            let Expr::Call(f, args) = e else { return };
            let (Expr::Id(n, pos), [Expr::Str(key), Expr::Str(_)]) = (&**f, &args[..]) else { return };
            if n != "secret" {
                return;
            }
            let at = place(sources, *pos);
            match out.iter_mut().find(|(k, _)| k == key) {
                Some((_, places)) => {
                    if !places.contains(&at) {
                        places.push(at)
                    }
                }
                None => out.push((key.clone(), vec![at])),
            }
        });
    }
    for (key, pos) in crate::guard::settings_read(body) {
        let at = place(sources, pos);
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some((_, places)) => {
                if !places.contains(&at) {
                    places.push(at)
                }
            }
            None => out.push((key, vec![at])),
        }
    }
    out
}

pub fn place(sources: &[PathBuf], pos: crate::ast::Pos) -> String {
    let file = sources
        .get((pos.0 / FILE_LINES) as usize)
        .and_then(|f| f.file_name())
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| "line".into());
    format!("{file}:{}", pos.0 % FILE_LINES)
}

/// Every `secret("KEY")` the program reads, likewise: the back end does not start without them.
pub fn secret_keys(body: &Body, sources: &[PathBuf]) -> Vec<(String, Vec<String>)> {
    keys_of(body, sources, "secret")
}

fn keys_of(body: &Body, sources: &[PathBuf], word: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    // (A program's own fn called `secret` is not the built-in.)
    if crate::guard::own(body, word) {
        return out;
    }
    walk_body(body, &mut |e| {
        let Expr::Call(f, args) = e else { return };
        let (Expr::Id(n, pos), [Expr::Str(key)]) = (&**f, &args[..]) else { return };
        if n != word {
            return;
        }
        let at = place(sources, *pos);
        match out.iter_mut().find(|(k, _)| k == key) {
            Some((_, places)) => {
                if !places.contains(&at) {
                    places.push(at)
                }
            }
            None => out.push((key.clone(), vec![at])),
        }
    });
    out
}

/// The runtime's own settings: the name, what it is when unset, and what it is for.
/// One is listed for a program only when that program's back end reads it.
const SETTINGS: &[(&str, &str, &str)] = &[
    ("MOTE_DATA", "data", "Where its databases and files are kept (a folder; made if it is not there)."),
    (
        "MOTE_SQL",
        "",
        "A folder several apps keep their models in, as file:/srv/shop/shared (their files and accounts too).",
    ),
    (
        "MOTE_BACKUP",
        "",
        "Snapshots of every database: a folder, how often, how many are kept (backups?every=1h&keep=30).",
    ),
    (
        "MOTE_PEER_SECRET",
        "",
        "What back ends that call each other share: the same long random value on each (new,old to change it).",
    ),
    ("MOTE_LOG", "info", "The least level its log writes: debug, info, warn, error, off."),
    ("MOTE_STOP_MS", "10000", "How long, in ms, stopping may wait for the calls being answered (SIGTERM)."),
    ("MOTE_BYE_MS", "1000", "Over how long, in ms, its pages come back after it stops (each after 100 ms and a random part of this)."),
    ("MOTE_JOBS", "4", "How many jobs (`job fn`) this back end runs at once; 0: it runs none, and still queues them."),
    ("MOTE_JOBS_DONE", "24h", "How long a finished job's row is kept (a number and s, m, h or d)."),
    ("MOTE_JOBS_FAILED", "30d", "How long a failed or cancelled job's row is kept."),
    ("MOTE_AT_LATE", "1h", "How late a `server at` moment the back end was down for is still made up when it starts."),
    ("MOTE_USAGE_MS", "5000", "Usage: how often, in ms, what was gathered is handed to the `server on usage` blocks."),
    ("MOTE_USAGE_HELD", "50000", "Usage: how many events wait at most between two handings over; more are dropped."),
    ("MOTE_USAGE_ANON", "3000", "Usage: how many events a minute are taken from everyone who is signed out, together."),
    (
        "MOTE_USAGE_ADDRESS",
        "1500",
        "Usage: how many events a minute are taken from people who are signed out at one address.",
    ),
    (
        "MOTE_GEO_HEADER",
        "",
        "Usage: the header a proxy in front writes the visitor's country in (cf-ipcountry, x-vercel-ip-country, cloudfront-viewer-country, x-country-code); believed only with MOTE_PROXY.",
    ),
    ("MOTE_GEO_REGION_HEADER", "", "Usage, with geo=city: the header the proxy writes a region in (cf-region …)."),
    ("MOTE_GEO_CITY_HEADER", "", "Usage, with geo=city: the header the proxy writes a city in (cf-ipcity …)."),
    (
        "MOTE_GEO_DB",
        "",
        "Usage: a file of start_ip,end_ip,country lines (IPv4 and IPv6), read at start, for a country where no proxy says one.",
    ),
    ("MOTE_MAX_BODY", "16777216", "The most a call or a route may be sent, in bytes."),
    (
        "MOTE_NET_TIMEOUT",
        "30000",
        "How long, in ms, a request to another machine may take when the program does not say (0: no limit).",
    ),
    (
        "MOTE_PROXY",
        "",
        "How many proxies stand in front (1, 2, …): the caller's address is then read from X-Forwarded-For. Unset: the socket's own.",
    ),
    (
        "MOTE_URL",
        "",
        "The app's whole address (https://shop.example), written into the page's shared-link tags. Unset: the address each request was sent to (its Host; with MOTE_PROXY, what the proxy says).",
    ),
    (
        "MOTE_ORIGINS",
        "",
        "Other origins whose pages may call with the session's cookie and open the line (https://a.example.com,https://b.example.com).",
    ),
    ("MOTE_FRAME", "", "Who may show the page in a frame: unset, its own site only; `none`; `any`; or origins with spaces between."),
    ("MOTE_AHEAD", "", "Pages drawn ahead (render=ahead): 0 turns it off, and every page goes as built."),
    ("MOTE_AHEAD_MS", "300", "Pages drawn ahead: the longest a drawing may take, in milliseconds."),
    ("MOTE_AHEAD_KEEP", "", "Pages drawn ahead: how many seconds a drawing is kept for the next asker of its address (unset: drawn for each request)."),
    ("MOTE_AHEAD_MB", "400", "Pages drawn ahead: the memory, in megabytes, past which the process that draws is let go for a new one."),
    ("MOTE_AHEAD_TURNS", "500", "Pages drawn ahead: how many pages the process that draws draws before it is let go for a new one."),
    (
        "MOTE_AUTH_LIMIT",
        "10",
        "Tries a minute at signing in, signing up or changing a password, for one email (three times that from one address); off: no limit.",
    ),
    ("MOTE_AS_MINUTES", "240", "The longest one acting as someone (`auth.as`) may last, in minutes."),
    ("MOTE_LIVE_SUBS", "500", "The open line: the most live values one page keeps."),
    ("MOTE_LIVE_RATE", "50", "The open line: the most messages a page sends in a second; more closes it."),
    ("MOTE_LIVE_MESSAGE", "1048576", "The open line: the most one message from a page may be, in bytes."),
    ("MOTE_LIVE_SOCKETS", "1000", "The open line: the most lines one address holds open."),
    ("MOTE_MAX_FILE", "104857600", "The most a kept file may be, in bytes."),
    (
        "MOTE_FILES",
        "",
        "An S3-compatible bucket the stored files are kept in, as s3://bucket/folder?endpoint=https://<account>.r2.cloudflarestorage.com (its key: MOTE_FILES_KEY_ID, MOTE_FILES_SECRET). Unset: files/ in the data folder.",
    ),
    (
        "MOTE_DISK",
        "",
        "ephemeral: the disk goes with the machine, and the back end says as it starts what it keeps there; kept: never said. Unset: said where the models are in Postgres.",
    ),
    (
        "MOTE_FILES_SWEEP_UNKNOWN",
        "",
        "1: the sweep also takes away stored files no row knows (kept and counted otherwise). Only once the database is known to be the right one and whole.",
    ),
    (
        "MOTE_VAPID",
        "",
        "A secret: the key pushes are signed with, as the JWK vapid.json holds. Unset: in Postgres with the models, else vapid.json.",
    ),
    ("MOTE_ACCOUNTS", "", "A folder several apps share for one set of accounts and sessions."),
    (
        "MOTE_COOKIE_DOMAIN",
        "",
        "The Domain the session cookie is given (.example.com), for apps on sibling subdomains.",
    ),
    ("MOTE_CONTACT", "mailto:admin@localhost", "The mailto: address push services are told."),
    (
        "MOTE_PUSH_ALLOW",
        "",
        "Push services of your own a device may be signed up at: names, *.names, addresses, with commas between.",
    ),
    ("MOTE_STUN", "", "Calls: STUN addresses, with commas between."),
    ("MOTE_TURN", "", "Calls: TURN addresses, with commas between."),
    ("MOTE_TURN_SECRET", "", "Calls: the secret shared with the TURN server."),
    ("MOTE_TURN_TTL", "3600", "Calls: how long a TURN password lasts, in seconds."),
    ("MOTE_TURN_USER", "", "Calls: instead of a secret, one TURN name for everybody."),
    ("MOTE_TURN_PASSWORD", "", "Calls: and its password."),
    ("MOTE_CALL_MAX", "8", "Calls: the most members a room takes."),
    ("MOTE_CALL_RECHECK", "30", "Calls: how often, in seconds, `server call` is asked again about everyone in a call."),
];

/// `.env.example`: every setting this back end reads. `server_js` is the built module: a
/// setting of the runtime's is listed when the module reads it.
#[cfg(test)]
pub fn env_example(keys: &[(String, Vec<String>)], server_js: &str) -> String {
    env_example_with(keys, &[], server_js)
}

/// As `env_example`, with the program's secrets (`secret("KEY")`) first, marked as required.
pub fn env_example_with(keys: &[(String, Vec<String>)], secrets: &[(String, Vec<String>)], server_js: &str) -> String {
    let mut o = String::from(
        "# What this back end reads from its surroundings. Made by `mote build`: do not edit, it is written again.\n\
         # Copy it to a file of your own (Bun reads `.env` in the folder it is started in), or set these where it runs.\n\
         # The back end never serves this file, nor any file whose name begins with a dot.\n",
    );
    if !secrets.is_empty() {
        o.push_str(
            "\n# REQUIRED. Its secrets: each `secret(\"KEY\")` it reads, and where. The back end does not start while\n# one is unset, and none is ever written to its log. Keep their values out of version control.\n",
        );
        for (key, places) in secrets {
            o.push_str(&format!("# {} (required)\n{key}=\n", places.join(", ")));
        }
    }
    if !keys.is_empty() {
        o.push_str(
            "\n# The program's own: each `env(\"KEY\")` it reads, and where. One that is not set reads as \"\".\n",
        );
        for (key, places) in keys {
            o.push_str(&format!("# {}\n{key}=\n", places.join(", ")));
        }
    }
    o.push_str("\n# Mote's own. Each is optional; what is written is what it is when unset.\n");
    o.push_str("# The port it listens on (`--port` on the command line says it too).\n# PORT=4870\n");
    for (name, unset, what) in SETTINGS {
        // (The server itself reads these four to know what never to serve: they are a setting of
        // this program's only when it keeps something, signs people in, has models, or a database.)
        let read = match *name {
            "MOTE_DATA" => server_js.contains("let DATA="),
            "MOTE_ACCOUNTS" => server_js.contains("mote_auth.sqlite"),
            "MOTE_SQL" => server_js.contains("mote_lease"),
            "MOTE_BACKUP" => server_js.contains("VACUUM INTO"),
            _ => server_js.contains(&format!("process.env.{name}")),
        };
        if read {
            o.push_str(&format!("# {what}\n# {name}={unset}\n"));
        }
    }
    o
}

/// `Dockerfile`: the built folder in a container, run by someone who is not root, its data
/// in `/data`, watched through `/healthz`.
pub fn dockerfile() -> String {
    format!(
        "# Made by `mote build`: do not edit, it is written again. This back end in a container.\n\
         # From the folder this file is in:\n\
         #   docker build -t app .\n\
         #   docker run -p 4870:4870 -v app-data:/data --env-file my.env app\n\
         # Keep secrets out of this folder (everything in it is copied): give them with -e or --env-file.\n\
         FROM {BUN_IMAGE}\n\
         WORKDIR /app\n\
         COPY . .\n\
         # What it keeps (databases, files) lives in /data: mount a volume there, or it goes with the container.\n\
         ENV MOTE_DATA=/data PORT=4870\n\
         RUN mkdir -p /data && chown bun:bun /data\n\
         VOLUME /data\n\
         USER bun\n\
         EXPOSE 4870\n\
         # `/healthz`: the process is up. (`/readyz` is 200 once it takes calls, and 503 once it is stopping.)\n\
         HEALTHCHECK --interval=30s --timeout=3s --start-period=5s CMD [\"bun\", \"-e\", \"fetch('http://127.0.0.1:'+(process.env.PORT||4870)+'/healthz').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))\"]\n\
         # On SIGTERM it finishes the calls it is answering (MOTE_STOP_MS, 10 s), tells its pages, and exits 0.\n\
         STOPSIGNAL SIGTERM\n\
         CMD [\"bun\", \"server/main.js\"]\n"
    )
}

/// Whether a file of the built app gets a `.gz` beside it: text (and a battery's wasm, which
/// packs as text does), and big enough to be worth it.
pub fn zips(name: &str, len: usize) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    len >= 1024
        && matches!(
            ext.as_str(),
            "html"
                | "js"
                | "mjs"
                | "css"
                | "svg"
                | "json"
                | "webmanifest"
                | "txt"
                | "xml"
                | "map"
                | "md"
                | "csv"
                | "wasm"
        )
}
