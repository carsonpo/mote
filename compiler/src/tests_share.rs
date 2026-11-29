//! What a shared link to the page shows: the title, description and picture, from the `app` line,
//! by convention (`share.png`, the icon), from a `route`'s own, and as the back end writes them in
//! (share.rs); and `share()`, the share sheet.

use crate::build::{compile, compile_str, compile_str_built, Mode, Output};

fn page(src: &str) -> String {
    match compile_str(src) {
        Ok(o) => o.html,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

/// The head between the title and the style: what a shared link shows.
fn head(h: &str) -> &str {
    let at = h.find("<title>").expect("title");
    &h[at..h[at..].find("<style>").map(|i| at + i).unwrap()]
}

/// A PNG's first bytes, enough for its size to be read.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 13];
    b.extend(b"IHDR");
    b.extend(w.to_be_bytes());
    b.extend(h.to_be_bytes());
    b.extend([8, 6, 0, 0, 0]);
    b
}

/// A JPEG's first bytes: a JFIF segment, then the frame's header.
fn jpeg(w: u16, h: u16) -> Vec<u8> {
    let mut b = vec![0xff, 0xd8, 0xff, 0xe0, 0, 16];
    b.extend(b"JFIF\0");
    b.extend([1, 1, 0, 0, 1, 0, 1, 0, 0]);
    b.extend([0xff, 0xc0, 0, 17, 8]);
    b.extend(h.to_be_bytes());
    b.extend(w.to_be_bytes());
    b.extend([3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    b
}

/// A program built as an app, in a folder of its own with these files beside the entry.
fn built(name: &str, src: &str, files: &[(&str, Vec<u8>)]) -> Result<Output, String> {
    let dir = std::env::temp_dir().join(format!("mote-share-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("public")).unwrap();
    std::fs::write(dir.join("app.mote"), src).unwrap();
    for (f, bytes) in files {
        std::fs::write(dir.join(f), bytes).unwrap();
    }
    let out = compile(&dir.join("app.mote"), Mode::Pwa);
    let _ = std::fs::remove_dir_all(&dir);
    let at = format!("{}/", dir.display());
    out.map_err(|e| e.iter().map(|d| d.human().replace(&at, "")).collect::<Vec<_>>().join("\n"))
}

fn ok(name: &str, src: &str, files: &[(&str, Vec<u8>)]) -> Output {
    built(name, src, files).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn nothing_said_still_says_the_title() {
    let h = page("app \"Shop\" accent=#0a84ff\ntext \"hi\"\n");
    for t in [
        "<meta name=theme-color content=\"#0a84ff\">",
        "<meta name=apple-mobile-web-app-title content=\"Shop\">",
        "<title>Shop</title>",
        "<meta property=\"og:type\" content=\"website\">",
        "<meta property=\"og:site_name\" content=\"Shop\">",
        "<meta property=\"og:title\" content=\"Shop\">",
        "<meta name=\"twitter:card\" content=\"summary\">",
        "<meta name=\"twitter:title\" content=\"Shop\">",
    ] {
        assert!(h.contains(t), "{t}\n{h}");
    }
    // No description is made up, and a page built as one file has no picture of its own.
    assert!(!h.contains("description") && !h.contains("og:image") && !h.contains("og:url"), "{h}");
}

#[test]
fn the_second_string_is_the_description() {
    let h = page("app \"Shop\" \"Cabinets, \\\"drawn\\\" by you\" accent=#0a84ff\ntext \"hi\"\n");
    let tags = head(&h);
    for t in [
        "<meta name=\"description\" content=\"Cabinets, &quot;drawn&quot; by you\">",
        "<meta property=\"og:description\" content=\"Cabinets, &quot;drawn&quot; by you\">",
        "<meta name=\"twitter:description\" content=\"Cabinets, &quot;drawn&quot; by you\">",
    ] {
        assert!(tags.contains(t), "{t}\n{tags}");
    }
    assert!(h.contains("<meta name=theme-color content=\"#0a84ff\">"), "{h}");
    // `description=` is the same, said the long way; said both ways it is said twice.
    let h = page("app \"Shop\" description=\"A shop\"\ntext \"hi\"\n");
    assert!(h.contains("<meta name=\"description\" content=\"A shop\">"), "{h}");
    let e = said("app \"Shop\" \"A shop\" description=\"A shop\"\ntext \"hi\"\n");
    assert!(e.contains("H168") && e.contains("said twice"), "{e}");
}

#[test]
fn what_is_said_is_written_with_whole_addresses() {
    let o = ok(
        "said",
        "app \"Shop\" \"A shop\" image=\"og.png\" url=\"https://shop.example/\"\ntext \"hi\"\n",
        &[("public/og.png", png(1200, 630))],
    );
    let tags = head(&o.html);
    for t in [
        "<meta property=\"og:url\" content=\"https://shop.example/\">",
        "<link rel=canonical href=\"https://shop.example/\">",
        "<meta property=\"og:image\" content=\"https://shop.example/og.png\">",
        "<meta property=\"og:image:width\" content=\"1200\">",
        "<meta property=\"og:image:height\" content=\"630\">",
        "<meta name=\"twitter:card\" content=\"summary_large_image\">",
        "<meta name=\"twitter:image\" content=\"https://shop.example/og.png\">",
    ] {
        assert!(tags.contains(t), "{t}\n{tags}");
    }
    // A picture given by its whole address needs no url=.
    let h = page("app \"Shop\" image=\"https://cdn.example/a.png\"\ntext \"hi\"\n");
    assert!(h.contains("<meta property=\"og:image\" content=\"https://cdn.example/a.png\">"), "{h}");
    assert!(h.contains("summary_large_image"), "{h}");
}

#[test]
fn the_picture_is_found_by_its_name() {
    // Beside the entry: shipped with the app, its size read, and not kept by the service worker.
    let o = ok("beside", "app \"Shop\" url=\"https://shop.example\"\ntext \"hi\"\n", &[("share.png", png(1200, 630))]);
    let tags = head(&o.html);
    assert!(tags.contains("<meta property=\"og:image\" content=\"https://shop.example/share.png\">"), "{tags}");
    assert!(tags.contains("content=\"1200\"") && tags.contains("summary_large_image"), "{tags}");
    assert!(o.files.iter().any(|f| f.0 == "share.png"), "shipped");
    let sw = o.files.iter().find(|f| f.0 == "sw.js").map(|f| String::from_utf8_lossy(&f.1).to_string()).unwrap();
    assert!(!sw.contains("share.png") && sw.contains("manifest.webmanifest"), "{sw}");
    // A JPEG in public/, its size read from its frame; share.* before og.*.
    let o =
        ok("jpeg", "app \"Shop\" url=\"https://shop.example\"\ntext \"hi\"\n", &[("public/og.jpg", jpeg(1200, 628))]);
    let tags = head(&o.html);
    assert!(tags.contains("https://shop.example/og.jpg") && tags.contains("content=\"628\""), "{tags}");
    let o = ok(
        "order",
        "app \"Shop\" url=\"https://shop.example\"\ntext \"hi\"\n",
        &[("og.png", png(800, 400)), ("public/share.jpg", jpeg(1200, 630))],
    );
    assert!(head(&o.html).contains("https://shop.example/share.jpg"), "{}", head(&o.html));
    // `image=` is taken over any found by its name.
    let o = ok(
        "said-wins",
        "app \"Shop\" image=\"cover.png\" url=\"https://shop.example\"\ntext \"hi\"\n",
        &[("share.png", png(1200, 630)), ("cover.png", png(1000, 500))],
    );
    let tags = head(&o.html);
    assert!(tags.contains("https://shop.example/cover.png") && !tags.contains("share.png"), "{tags}");
    assert!(o.files.iter().any(|f| f.0 == "cover.png") && !o.files.iter().any(|f| f.0 == "share.png"));
}

#[test]
fn with_no_picture_the_icon_is_a_small_card() {
    let o = ok("icon", "app \"Shop\" url=\"https://shop.example\"\ntext \"hi\"\n", &[]);
    let tags = head(&o.html);
    for t in [
        "<meta property=\"og:image\" content=\"https://shop.example/icon-512.png\">",
        "<meta property=\"og:image:width\" content=\"512\">",
        "<meta name=\"twitter:card\" content=\"summary\">",
    ] {
        assert!(tags.contains(t), "{t}\n{tags}");
    }
    let o = ok("own-icon", "app \"Shop\" url=\"https://shop.example\"\ntext \"hi\"\n", &[("icon.png", png(256, 256))]);
    let tags = head(&o.html);
    assert!(tags.contains("https://shop.example/icon.png") && tags.contains("content=\"256\""), "{tags}");
    // An icon that is a drawing is no picture for a link: none is written.
    let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec();
    let o = ok("svg-icon", "app \"Shop\" url=\"https://shop.example\"\ntext \"hi\"\n", &[("icon.svg", svg)]);
    assert!(!head(&o.html).contains("og:image"), "{}", head(&o.html));
}

#[test]
fn a_drawing_is_no_picture() {
    let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec();
    let e = built("og-svg", "app \"Shop\" url=\"https://shop.example\"\ntext \"hi\"\n", &[("og.svg", svg.clone())])
        .err()
        .unwrap();
    assert!(e.contains("H169") && e.contains("og.svg is a drawing") && e.contains("og.png"), "{e}");
    // Beside a PNG of it, the drawing is its source, and the PNG is the picture.
    let o = ok(
        "og-svg-png",
        "app \"Shop\" url=\"https://shop.example\"\ntext \"hi\"\n",
        &[("og.svg", svg), ("og.png", png(1200, 630))],
    );
    assert!(head(&o.html).contains("https://shop.example/og.png"));
    assert!(!o.files.iter().any(|f| f.0 == "og.svg"), "the drawing does not ship");
    let e = said("app \"Shop\" image=\"og.svg\" url=\"https://shop.example\"\ntext \"hi\"\n");
    assert!(e.contains("H169") && e.contains("cannot be an SVG") && e.contains("share.png"), "{e}");
    let e = built("missing", "app \"Shop\" image=\"cover.png\" url=\"https://shop.example\"\ntext \"hi\"\n", &[])
        .err()
        .unwrap();
    assert!(e.contains("H169") && e.contains("not a file in public/ or beside the entry"), "{e}");
}

#[test]
fn a_picture_of_its_own_needs_the_whole_address() {
    // Said, with no url= and no back end to know the address: refused.
    let e = said("app \"Shop\" image=\"og.png\"\ntext \"hi\"\n");
    assert!(e.contains("H169") && e.contains("whole address") && e.contains("url="), "{e}");
    let e = said("app \"Shop\" url=\"shop.example\"\ntext \"hi\"\n");
    assert!(e.contains("H168") && e.contains("whole address"), "{e}");
    let e = said("app \"Shop\" description=5\ntext \"hi\"\n");
    assert!(e.contains("H168") && e.contains("takes a string"), "{e}");
    // Found by its name, in a page with no back end: left out, and said.
    let o = ok("static", "app \"Shop\"\ntext \"hi\"\n", &[("share.png", png(1200, 630))]);
    assert!(!o.html.contains("og:image"), "{}", head(&o.html));
    let w: Vec<String> = o.warnings.iter().map(|d| d.human()).collect();
    assert!(w.iter().any(|d| d.contains("H169") && d.contains("share.png is not in the page's tags")), "{w:?}");
    // The icon is left out quietly.
    let o = ok("static-icon", "app \"Shop\"\ntext \"hi\"\n", &[]);
    assert!(
        !o.html.contains("og:image") && o.warnings.is_empty(),
        "{:?}",
        o.warnings.iter().map(|d| d.human()).collect::<Vec<_>>()
    );
}

#[test]
fn a_back_end_writes_the_address_in() {
    let src = "app \"Shop\" \"A shop\"\nserver fn hi(): string = \"hi\"\naction go\n  let x = hi()?\ntext \"hi\"\n";
    let o = ok("served", src, &[("share.png", png(1200, 630))]);
    // The built file has what needs no address; the back end is handed the rest, the origin and
    // the path to be put in where \0 and \1 stand.
    let tags = head(&o.html);
    assert!(!tags.contains("og:image") && !tags.contains("og:url") && tags.contains("og:title"), "{tags}");
    assert!(o.warnings.iter().all(|d| d.id != "H169"));
    let (code, _, _) = o.server.as_ref().expect("a back end");
    let call = &code[code.find("SHPS(").expect("handed the tags")..];
    assert!(call.contains("og:url\\\" content=\\\"\\u0000\\u0001\\\"") && call.contains("\\u0000/share.png"), "{call}");
    assert!(code.contains("SHP=") && code.contains("spgo"), "the part that writes them is there");
    // With url= and no route of its own, the built file is the whole of it: nothing is handed over.
    let o = ok("served-url", &src.replace("\"A shop\"", "\"A shop\" url=\"https://shop.example\""), &[]);
    assert!(!o.server.as_ref().unwrap().0.contains("SHPS("));
    // An image said with no url= is the back end's to make whole.
    let src =
        "app \"Shop\" image=\"cover.png\"\nserver fn hi(): string = \"hi\"\naction go\n  let x = hi()?\ntext \"hi\"\n";
    let o = ok("served-said", src, &[("cover.png", png(1000, 500))]);
    assert!(o.server.as_ref().unwrap().0.contains("\\u0000/cover.png"));
}

#[test]
fn a_route_says_its_own() {
    let src = "app \"Shop\" \"A shop\"\nserver fn hi(): string = \"hi\"\naction go\n  let x = hi()?\nroute \"/\"\n  text \"home\"\nroute \"/pricing\" title=\"Pricing\" description=\"What it costs\" image=\"pricing.png\"\n  text \"pricing\"\nroute \"/planet/:id\" title=\"A planet\"\n  text id\n";
    let o = ok("routes", src, &[("pricing.png", png(1200, 630))]);
    // In the page: the tab and the description follow the route (`RTH`).
    assert!(
        o.html.contains("{s:1,t:\"Pricing\",d:\"What it costs\"}") && o.html.contains("{s:1,t:\"A planet\"}"),
        "heads"
    );
    assert!(o.html.contains("],{t:\"Shop\",d:\"A shop\"});"), "the group follows its heads, and puts back the app's");
    // For the back end: each route's tags, at its pattern.
    let code = &o.server.as_ref().unwrap().0;
    let call = &code[code.find("SHPS(").unwrap()..];
    assert!(call.contains("[\"/pricing\",\"\\x3ctitle>Pricing\\x3c/title>"), "{call}");
    assert!(call.contains("\\u0000/pricing.png") && call.contains("[\"/planet/:id\""), "{call}");
    assert!(o.files.iter().any(|f| f.0 == "pricing.png"));
    // A group that says nothing of itself is as it was.
    let h = page("app \"Shop\"\nroute \"/\"\n  text \"home\"\nroute \"/a\"\n  text \"a\"\n");
    assert!(!h.contains("],{t:") && !h.contains("{s:1"), "{h}");
    // What a route cannot say.
    let e = said("app \"Shop\"\nroute \"/a\" colour=\"red\"\n  text \"a\"\n");
    assert!(e.contains("H172") && e.contains("no setting `colour`"), "{e}");
    let e = said("app \"Shop\"\nstate n = 1\nroute \"/a\" title=(`n ${n}`)\n  text \"a\"\n");
    assert!(e.contains("H172") && e.contains("takes a string written out") && e.contains("title("), "{e}");
    let e = said("app \"Shop\"\nroute \"*\" title=\"Lost\"\n  text \"a\"\n");
    assert!(e.contains("H172") && e.contains("every address"), "{e}");
    let e = said("app \"Shop\"\nroute \"/a\" image=\"a.svg\"\n  text \"a\"\n");
    assert!(e.contains("H169") && e.contains("cannot be an SVG"), "{e}");
}

#[test]
fn share_opens_the_share_sheet() {
    let h = page("app \"Shop\"\nbutton \"Share\" press=share()\n");
    assert!(h.contains("SHR()") && h.contains("navigator.share"), "the call and its part");
    let h = page("app \"Shop\"\naction send\n  let how = share({title: \"Oak\", text: \"A table\", url: \"https://shop.example/t/7\"})\n  toast(how)\nbutton \"Share\" press=send\n");
    assert!(h.contains("await SHR({\"title\":\"Oak\""), "it waits: {h}");
    // With a file someone picked.
    let h = page("app \"Shop\"\naction send\n  let f = fs.pick(\"image/*\")?\n  if f == none return\n  share({files: [f]})\nbutton \"Share\" press=send\n");
    assert!(h.contains("SHR({\"files\":["), "{h}");
    // What it cannot be told.
    let e = said("app \"Shop\"\nbutton \"Share\" press=share(\"x\", \"y\")\n");
    assert!(e.contains("H173") && e.contains("one record"), "{e}");
    let e = said("app \"Shop\"\nbutton \"Share\" press=share({link: \"x\"})\n");
    assert!(e.contains("H173") && e.contains("not `link`"), "{e}");
    let e = said("app \"Shop\"\nbutton \"Share\" press=share({title: 5})\n");
    assert!(e.contains("H067") && e.contains("`title` is string?"), "{e}");
    let e = compile_str_built(
        "app \"Shop\"\nserver fn tell(): string\n  share()\n  return \"\"\naction go\n  let x = tell()?\ntext \"hi\"\n",
    )
    .err()
    .unwrap_or_default()
    .iter()
    .map(|d| d.human())
    .collect::<Vec<_>>()
    .join("\n");
    assert!(e.contains("H173") && e.contains("the back end has none"), "{e}");
    // A program's own `share` is its own.
    let h = page(
        "app \"Shop\"\nfn share(total: number, people: number): number = total / people\ntext `${share(10, 2)}`\n",
    );
    assert!(!h.contains("SHR(") && !h.contains("navigator.share"), "{h}");
}

#[test]
fn a_jpeg_says_its_size() {
    assert_eq!(crate::pwa::jpeg_size(&jpeg(1200, 630)), Some((1200, 630)));
    assert_eq!(crate::pwa::picture_size(&png(640, 320)), Some((640, 320)));
    assert_eq!(crate::pwa::jpeg_size(b"not a jpeg"), None);
}
