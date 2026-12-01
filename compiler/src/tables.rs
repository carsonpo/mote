//! The vocabulary: tags, attributes, style properties, events, colour roles.
//! This is the one table the checker and the docs are built from.

/// Mote tag → HTML tag and the styles it implies.
pub fn tag(t: &str) -> Option<(&'static str, &'static [(&'static str, &'static str)])> {
    const NONE: &[(&str, &str)] = &[];
    Some(match t {
        "view" | "box" => ("div", NONE),
        "row" => ("div", &[("display", "flex")]),
        "column" => ("div", &[("display", "flex"), ("flex-direction", "column")]),
        "grid" => ("div", &[("display", "grid")]),
        "text" => ("span", NONE),
        "image" => ("img", NONE),
        "link" => ("a", NONE),
        // The device's camera, live (the runtime's `CM`).
        "camera" => ("video", NONE),
        // What floats beside the element it is written under: a `popover`
        // opens when that element is pressed and closes on a press outside;
        // a `tip` shows while the pointer or the keyboard is on it. Both are
        // placed by the browser (the Popover API, anchored) and flip to stay
        // on the screen. The runtime's `PO` ties each to its element.
        "popover" => (
            "div",
            &[
                ("inset", "auto"),
                ("margin", "6px 0"),
                ("position-try-fallbacks", "flip-block,flip-inline,flip-block flip-inline"),
            ],
        ),
        "tip" => (
            "div",
            &[
                ("inset", "auto"),
                ("margin", "6px 0"),
                ("position-try-fallbacks", "flip-block,flip-inline"),
                ("pointer-events", "none"),
                ("border", "none"),
                ("padding", "4px 8px"),
                ("border-radius", "6px"),
                ("font-size", "12px"),
                ("background", "CanvasText"),
                ("color", "Canvas"),
                ("white-space", "nowrap"),
            ],
        ),
        // One of the icons that come with Mote, drawn in the text's colour.
        "icon" => ("svg", &[("flex-shrink", "0")]),
        // A sequence of video clips, playing (the runtime's `RL`).
        "reel" => ("canvas", NONE),
        // A surface the page's own code draws on (the runtime's `SF`).
        "surface" => ("canvas", NONE),
        // What the runtime builds itself (see `widget`).
        "editor" | "terminal" | "flow" | "chart" | "htmlframe" | "richtext" => ("div", NONE),
        _ => (*HTML_TAGS.iter().find(|h| **h == t)?, NONE),
    })
}

const HTML_TAGS: &[&str] = &[
    "div",
    "span",
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "a",
    "button",
    "input",
    "textarea",
    "select",
    "option",
    "label",
    "form",
    "ul",
    "ol",
    "li",
    "table",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "th",
    "td",
    "caption",
    "img",
    "video",
    "audio",
    "canvas",
    "datalist",
    "dialog",
    "details",
    "summary",
    "pre",
    "code",
    "strong",
    "em",
    "small",
    "kbd",
    "section",
    "header",
    "footer",
    "main",
    "nav",
    "article",
    "aside",
    "hr",
    "br",
    "pre",
    "code",
    "strong",
    "em",
    "small",
    "details",
    "summary",
    "dialog",
    "progress",
    "time",
    "iframe",
    "fieldset",
    "legend",
    "blockquote",
    "del",
    "ins",
    "sup",
    "sub",
    "mark",
    "figure",
    "figcaption",
    "dl",
    "dt",
    "dd",
    "mark",
    "kbd",
    "sub",
    "sup",
];

pub const VOID: &[&str] = &["input", "img", "hr", "br"];

/// Mote event → DOM event.
pub fn event(name: &str) -> Option<&'static str> {
    Some(match name {
        "press" => "click",
        // (Every press on the element or inside it, whatever inside took it: a wrapper's.)
        "presses" => "click",
        "input" => "input",
        "change" => "change",
        "submit" => "submit",
        "focus" => "focus",
        "blur" => "blur",
        "key" => "keydown",
        "keyup" => "keyup",
        "dblclick" => "dblclick",
        "contextmenu" => "contextmenu",
        "pointerdown" => "pointerdown",
        "pointerup" => "pointerup",
        "pointermove" => "pointermove",
        // The browser took the pointer away, or its drag could not be followed to the end.
        "pointercancel" => "pointercancel",
        "pointerenter" => "pointerenter",
        "pointerleave" => "pointerleave",
        "scroll" => "scroll",
        // The element's own size changed (its content grew, the window did).
        "resized" => "resized",
        // What is inside it changed: something added, taken away or reworded.
        "contents" => "contents",
        "drop" => "drop",
        // Something of the page's, carried here from an element that says `drag=`.
        "dropped" => "dropped",
        // The same, while it is held over the element.
        "over" => "over",
        "paste" => "paste",
        // A paste that carries files, in the element or a field inside it; the field keeps the words.
        "pastefiles" => "paste",
        "wheel" => "wheel",
        // Two fingers moving apart or together on it (or a trackpad's pinch).
        "pinch" => "pinch",
        // One finger drawn along it, the way `swipes=` says.
        "swipe" => "swipe",
        "load" => "load",
        // It came into view, or left it (`seen-margin=` beside it reaches further).
        "seen" => "seen",
        // An `htmlframe`'s: a link in the letter pressed (its address), and the letter cleaned (what was found).
        "link" => "link",
        "cleaned" => "cleaned",
        _ => return None,
    })
}

const HTML_ATTRS: &[&str] = &[
    "id",
    "class",
    "title",
    "hidden",
    "tabindex",
    "role",
    "lang",
    "dir",
    // An `iframe`'s: what the page in it may do, and the page it holds as text.
    "sandbox",
    "allow",
    "allowfullscreen",
    "srcdoc",
    "draggable",
    "contenteditable",
    "popover",
    "inert",
    "type",
    "value",
    "checked",
    "disabled",
    "placeholder",
    "start",
    "name",
    "href",
    "src",
    "alt",
    "target",
    "rel",
    "for",
    "min",
    "max",
    "step",
    "maxlength",
    "minlength",
    "pattern",
    "required",
    "readonly",
    "autofocus",
    "autocomplete",
    "autocapitalize",
    "multiple",
    "accept",
    "rows",
    "cols",
    "selected",
    "open",
    "download",
    "loading",
    "inputmode",
    "enterkeyhint",
    "datetime",
    "colspan",
    "rowspan",
    "controls",
    "autoplay",
    "loop",
    "muted",
    "playsinline",
    "poster",
    "preload",
    "srcset",
    "sizes",
    "method",
    "action",
    "spellcheck",
    "popovertarget",
    "command",
    "commandfor",
    "closedby",
    "list",
    "wrap",
    // What a browser fetches, and when: a sound not fetched until it is played, a picture decoded off the page's time.
    "preload",
    "decoding",
    "fetchpriority",
    "crossorigin",
    "referrerpolicy",
    "autocorrect",
];

/// Whether `word` is one of the words HTML gives attribute `attr`.
pub fn keyword(attr: &str, word: &str) -> bool {
    let words: &[&str] = match attr {
        "type" => &[
            "text", "password", "email", "number", "range", "checkbox", "radio", "color", "date", "time", "file",
            "search", "tel", "url", "button", "submit", "reset", "hidden", "month", "week",
        ],
        "role" => &[
            "button",
            "tab",
            "tablist",
            "tabpanel",
            "switch",
            "dialog",
            "menu",
            "menuitem",
            "option",
            "listbox",
            "status",
            "alert",
            "separator",
            "navigation",
            "combobox",
            "radiogroup",
            "radio",
            "checkbox",
            "progressbar",
            "tooltip",
            "img",
            "list",
            "listitem",
            "link",
            "slider",
            "textbox",
            "heading",
            "banner",
            "main",
            "region",
            "group",
            "presentation",
            "search",
            "form",
            "toolbar",
            "grid",
            "row",
            "cell",
        ],
        "loading" => &["lazy", "eager"],
        "decoding" => &["async", "sync", "auto"],
        "preload" => &["none", "metadata", "auto"],
        "fetchpriority" => &["high", "low", "auto"],
        "inputmode" => &["none", "text", "decimal", "numeric", "tel", "search", "email", "url"],
        "enterkeyhint" => &["enter", "done", "go", "next", "previous", "search", "send"],
        "autocapitalize" => &["off", "none", "on", "sentences", "words", "characters"],
        "autocorrect" => &["on", "off"],
        "crossorigin" => &["anonymous", "use-credentials"],
        "dir" => &["ltr", "rtl", "auto"],
        "translate" => &["yes", "no"],
        "wrap" => &["soft", "hard", "off"],
        "method" => &["get", "post", "dialog"],
        _ => &[],
    };
    words.contains(&word)
}

/// `translate="no"` (or `yes`, or a bool) is HTML's: whether a page translator may change the
/// words inside. Any other value is CSS's `translate`, which moves the element.
pub fn translate_attr(name: &str, val: &crate::ast::Expr) -> bool {
    name == "translate" && matches!(val, crate::ast::Expr::Str(s) if s == "yes" || s == "no")
}

/// Tags on which `width` and `height` are HTML attributes, not styles.
const SIZED: &[&str] = &["image", "img", "canvas", "video", "iframe"];

pub fn is_html_attr(tag: &str, name: &str) -> bool {
    name.starts_with("aria-")
        || name.starts_with("data-")
        || HTML_ATTRS.contains(&name)
        || ((name == "width" || name == "height") && SIZED.contains(&tag))
}

const CSS: &[&str] = &[
    "accent-color",
    "animation-delay",
    "animation-duration",
    "animation-play-state",
    "stroke-width",
    "scrollbar-width",
    "stroke",
    "fill",
    "animation-timing-function",
    "background-clip",
    "color-scheme",
    "align-content",
    "align-items",
    "align-self",
    "animation",
    "appearance",
    "aspect-ratio",
    "backdrop-filter",
    "background",
    "background-color",
    "background-image",
    "background-position",
    "background-repeat",
    "background-size",
    "border",
    "border-bottom",
    "border-collapse",
    "border-color",
    "border-left",
    "border-radius",
    "border-right",
    "border-spacing",
    "border-style",
    "border-top",
    "border-width",
    "bottom",
    "box-shadow",
    "box-sizing",
    "caret-color",
    "clip-path",
    "color",
    "column-gap",
    "column-count",
    "break-inside",
    "columns",
    "contain",
    "container-type",
    "content",
    "content-visibility",
    "cursor",
    "display",
    "fill",
    "filter",
    "flex",
    "flex-basis",
    "flex-direction",
    "flex-flow",
    "flex-grow",
    "flex-shrink",
    "flex-wrap",
    "font",
    "font-family",
    "font-size",
    "font-style",
    "font-variant-numeric",
    "font-weight",
    "gap",
    "grid-area",
    "grid-auto-columns",
    "grid-auto-flow",
    "grid-auto-rows",
    "grid-column",
    "grid-row",
    "grid-template",
    "grid-template-areas",
    "grid-template-columns",
    "grid-template-rows",
    "height",
    "inset",
    "isolation",
    "justify-content",
    "justify-items",
    "justify-self",
    "left",
    "letter-spacing",
    "line-clamp",
    "line-height",
    "list-style",
    "margin",
    "margin-block",
    "margin-bottom",
    "margin-inline",
    "margin-left",
    "margin-right",
    "margin-top",
    "mask",
    "max-height",
    "max-width",
    "min-height",
    "min-width",
    "mix-blend-mode",
    "image-rendering",
    "object-fit",
    "object-position",
    "opacity",
    "order",
    "outline",
    "outline-offset",
    "overflow",
    "overflow-wrap",
    "overflow-x",
    "overflow-y",
    "overscroll-behavior",
    "padding",
    "padding-block",
    "padding-bottom",
    "padding-inline",
    "padding-left",
    "padding-right",
    "padding-top",
    "place-content",
    "place-items",
    "place-self",
    "pointer-events",
    "position",
    "resize",
    "right",
    "rotate",
    "row-gap",
    "scale",
    "scroll-behavior",
    "scroll-snap-align",
    "scroll-snap-type",
    "stroke",
    "stroke-width",
    "scrollbar-width",
    "table-layout",
    "text-align",
    "text-decoration",
    "text-overflow",
    "text-shadow",
    "text-transform",
    "text-wrap",
    "top",
    "touch-action",
    "transform",
    "transform-origin",
    "transition",
    "translate",
    "user-select",
    "vertical-align",
    "view-transition-name",
    "visibility",
    "white-space",
    "width",
    "will-change",
    "word-break",
    "z-index",
    "zoom",
];

/// Longhands are too many to list: a name in one of these families is a style.
const CSS_FAMILIES: &[&str] = &[
    "align-",
    "animation-",
    "background-",
    "border-",
    "column-",
    "flex-",
    "font-",
    "grid-",
    "inset-",
    "justify-",
    "list-style-",
    "margin-",
    "mask-",
    "outline-",
    "overflow-",
    "overscroll-",
    "padding-",
    "place-",
    "row-",
    "scroll-",
    "text-",
    "transform-",
    "transition-",
];

pub fn is_css(name: &str) -> bool {
    CSS.contains(&name)
        || name.starts_with("--")
        || CSS_FAMILIES.iter().any(|f| name.starts_with(f))
        || vendor(name).is_some()
}

/// A property of one browser's own (`-webkit-line-clamp`), without its prefix.
pub fn vendor(name: &str) -> Option<&str> {
    ["-webkit-", "-moz-", "-ms-"].iter().find_map(|p| name.strip_prefix(p)).filter(|rest| !rest.is_empty())
}

/// Properties where a bare number is not a length.
const UNITLESS: &[&str] = &[
    "flex",
    "flex-grow",
    "flex-shrink",
    "opacity",
    "z-index",
    "line-height",
    "font-weight",
    "order",
    "aspect-ratio",
    "scale",
    "zoom",
    "line-clamp",
    "columns",
    "grid-column",
    "grid-row",
    "grid-area",
];

pub fn unitless(prop: &str) -> bool {
    UNITLESS.contains(&prop) || prop.starts_with("--") || vendor(prop).is_some_and(|p| UNITLESS.contains(&p))
}

/// Shorthands sort before the longhands they set, so a longhand always wins.
pub fn shorthand_rank(prop: &str) -> usize {
    const SHORT: &[&str] = &[
        "inset",
        "margin",
        "padding",
        "border",
        "background",
        "font",
        "flex",
        "gap",
        "overflow",
        "outline",
        "grid-template",
        "place-content",
        "place-items",
        "place-self",
        "flex-flow",
        "transition",
        "animation",
    ];
    // A side's shorthand (`border-bottom: 1px solid`) sets that side's colour
    // too, so it goes before `border-color`, which the page wrote to win.
    const SIDE: &[&str] =
        &["border-top", "border-right", "border-bottom", "border-left", "border-block", "border-inline"];
    if SHORT.contains(&prop) {
        0
    } else if SIDE.contains(&prop) {
        1
    } else {
        2 + prop.matches('-').count()
    }
}

/// Colour roles: a bare name on a colour property that follows the scheme.
pub fn role(name: &str) -> Option<&'static str> {
    Some(match name {
        "fg" => "CanvasText",
        "bg" => "Canvas",
        "dim" => "light-dark(#6b6b70,#9a9aa0)",
        "card" => "light-dark(#f2f2f5,#1c1c1f)",
        "line" => "light-dark(#d9d9de,#38383d)",
        "accent" => "light-dark(#0a6cff,#4a9bff)",
        "danger" => "light-dark(#d1242f,#ff6b6b)",
        "ok" => "light-dark(#1a7f37,#3fb950)",
        "warn" => "light-dark(#9a6700,#d29922)",
        _ => return None,
    })
}

pub fn takes_color(prop: &str) -> bool {
    prop.ends_with("color") || matches!(prop, "background" | "fill" | "stroke")
}

/// What an author coming from JSX or the DOM is likely to write, and Mote's
/// spelling.
pub fn habit(name: &str) -> Option<&'static str> {
    Some(match name {
        "className" => "class",
        "htmlFor" => "for",
        "onClick" | "onclick" | "click" | "onPress" => "press",
        "onChange" | "onchange" => "change",
        "onInput" | "oninput" => "input",
        "onSubmit" | "onsubmit" => "submit",
        "onKeyDown" | "onkeydown" | "keydown" => "key",
        "onFocus" => "focus",
        "onBlur" => "blur",
        "style" => "the property itself, e.g. `color=dim`",
        "tabIndex" => "tabindex",
        "readOnly" => "readonly",
        "maxLength" => "maxlength",
        "autoFocus" => "autofocus",
        "bg" => "background",
        "p" => "padding",
        "m" => "margin",
        _ => {
            return None;
        }
    })
}

/// Methods that change their receiver; calling one on state is a write.
pub const MUTATING: &[&str] =
    &["push", "pop", "shift", "unshift", "splice", "sort", "reverse", "fill", "remove", "copyWithin", "set"];

/// JavaScript globals a program may name directly.
pub const GLOBALS: &[&str] = &[
    "Math",
    "JSON",
    "console",
    "Date",
    "Number",
    "String",
    "Object",
    "Array",
    "Boolean",
    "parseInt",
    "parseFloat",
    "isNaN",
    "Infinity",
    "NaN",
    "structuredClone",
    "performance",
    "Map",
    "Set",
];

/// Animations every page may name in `animation=`; one that is named ships.
pub fn keyframes(name: &str) -> Option<&'static str> {
    Some(match name {
        "spin" => "to{rotate:360deg}",
        "pulse" => "50%{opacity:.4}",
        "fade" => "from{opacity:0}",
        "rise" => "from{opacity:0;translate:0 12px}",
        "pop" => "from{opacity:0;scale:.92}",
        _ => return None,
    })
}

/// An element the runtime builds and keeps itself: a runtime section, and the
/// attributes that are its own, each with the type it takes (`s` text, `n` a
/// number, `b` a bool, `j` anything, `h` a handler). The page's expression for
/// each is handed over as a getter, and for one that can be assigned a setter
/// too, so the element can write back (an editor's `value`). A handler is
/// handed over as the fn itself, which the element calls with what it hands
/// over (`types.rs`, `widget_payload`).
pub struct Widget {
    pub sec: &'static str,
    pub props: &'static [(&'static str, char)],
}

/// The tools a `richtext`'s toolbar may show (`tools="bold italic | bullet"`).
pub const RICHTEXT_TOOLS: &[&str] = &[
    "bold",
    "italic",
    "code",
    "link",
    "heading",
    "h1",
    "h2",
    "h3",
    "paragraph",
    "bullet",
    "number",
    "quote",
    "picture",
    "undo",
    "redo",
];

pub fn widget(tag: &str) -> Option<&'static Widget> {
    Some(match tag {
        // A code editor (runtime/page/editor.mote).
        "editor" => &Widget {
            sec: "ED",
            props: &[
                ("value", 's'),
                ("lang", 's'),
                ("lines", 'b'),
                ("readonly", 'b'),
                ("wrap", 'b'),
                ("tab", 'n'),
                ("placeholder", 's'),
            ],
        },
        // A rich text editor (runtime/page/richtext.mote): its document is the page's value
        // (`value`), `edit` and `picture` are handlers (`h`), handed the operations of each edit
        // and each picture put in as a file. `log` is a list of edits a server ordered, which
        // others made too, and `send` is handed the units to store in it (runtime/page/richlog.mote).
        "richtext" => &Widget {
            sec: "RX",
            props: &[
                ("value", 'j'),
                ("pictures", 'j'),
                ("placeholder", 's'),
                ("readonly", 'b'),
                ("toolbar", 'b'),
                ("tools", 's'),
                ("edit", 'h'),
                ("picture", 'h'),
                ("log", 'j'),
                ("send", 'h'),
            ],
        },
        // A terminal screen (runtime/page/terminal.mote).
        "terminal" => &Widget {
            sec: "TM",
            props: &[("output", 's'), ("cols", 'n'), ("rows", 'n'), ("scrollback", 'n'), ("cursor", 'b')],
        },
        // A canvas of boxes joined by lines, panned and zoomed (runtime/page/flow.mote).
        "flow" => {
            &Widget { sec: "FL", props: &[("edges", 'j'), ("zoom", 'n'), ("x", 'n'), ("y", 'n'), ("locked", 'b')] }
        }
        // A letter's HTML, cleaned and shown in a frame where nothing runs (runtime/page/htmlframe.mote).
        "htmlframe" => &Widget {
            sec: "HF",
            props: &[("html", 's'), ("images", 's'), ("proxy", 's'), ("cid", 'j'), ("styles", 'b')],
        },
        // A chart drawn from the plot battery's draw list (runtime/page/chart.mote).
        "chart" => &Widget {
            sec: "CH",
            props: &[
                ("data", 'j'),
                ("marks", 'j'),
                ("kind", 's'),
                ("x", 'j'),
                ("y", 'j'),
                ("y2", 'j'),
                ("series", 'j'),
                ("notes", 'j'),
                ("range", 'j'),
                ("picked", 'j'),
                ("hidden", 'j'),
                ("tooltip", 's'),
                ("legend", 's'),
                ("crosshair", 'b'),
                ("zoom", 's'),
                ("brush", 'b'),
                ("sync", 's'),
                ("label", 's'),
                ("window", 'n'),
                ("format", 's'),
                ("download", 'b'),
                ("flip", 'b'),
                ("grid", 's'),
                ("facet", 's'),
                ("zone", 's'),
                ("motion", 'b'),
            ],
        },
        _ => return None,
    })
}

/// Kinds of chart and of mark drawn by the fuller chart battery (`batteries/layouts`: the plot
/// battery's common charts and these); a page whose program names one carries it.
pub fn chart_rare(kind: &str) -> bool {
    matches!(
        kind,
        "treemap"
            | "sunburst"
            | "sankey"
            | "pie"
            | "donut"
            | "polar"
            | "radial"
            | "gauge"
            | "radar"
            | "funnel"
            | "calendar"
            | "box"
            | "violin"
            | "hist"
            | "candle"
            | "ohlc"
            | "heat"
            | "waterfall"
            | "fit"
            | "bullet"
            | "gantt"
    )
}

/// The keys a chord may name beside a single character, as the runtime's `KP` reads them
/// (a key event's own name, in small letters; the space bar is `space`).
const KEY_NAMES: &[&str] = &[
    "space",
    "enter",
    "escape",
    "tab",
    "backspace",
    "delete",
    "insert",
    "home",
    "end",
    "pageup",
    "pagedown",
    "arrowup",
    "arrowdown",
    "arrowleft",
    "arrowright",
    "capslock",
    "contextmenu",
    "pause",
    "printscreen",
];

const KEY_MODS: &[&str] = &["mod", "ctrl", "alt", "shift", "meta"];

/// What is wrong with the chords of a `shortcut` line (`"mod+k"`, `"mod+z mod+shift+z"`), and
/// what to write: none when the runtime's matcher (`KP`, the one `keys=` uses) can hear each.
pub fn chord_error(chords: &str) -> Option<(String, String)> {
    let named = |wrong: &str| match wrong {
        "esc" => Some("escape"),
        "return" | "ret" => Some("enter"),
        "cmd" | "command" | "super" | "win" | "windows" => Some("mod"),
        "control" | "ctl" => Some("ctrl"),
        "option" | "opt" => Some("alt"),
        "del" => Some("delete"),
        "ins" => Some("insert"),
        "up" | "down" | "left" | "right" => Some(match wrong {
            "up" => "arrowup",
            "down" => "arrowdown",
            "left" => "arrowleft",
            _ => "arrowright",
        }),
        "spacebar" | "spc" => Some("space"),
        "pgup" => Some("pageup"),
        "pgdn" | "pgdown" => Some("pagedown"),
        "bksp" | "back" => Some("backspace"),
        _ => None,
    };
    let fix = |wrong: &str| {
        match named(wrong) {
        Some(right) => format!("`{right}`"),
        None => "a key is one character (k, 1, /) or space enter escape tab backspace delete insert home end pageup pagedown arrowup arrowdown arrowleft arrowright f1…f24; before it, joined by `+`: mod (⌘ on Apple's machines, Ctrl elsewhere) ctrl alt shift meta".to_string(),
    }
    };
    let lower = chords.to_lowercase();
    if lower.split_whitespace().next().is_none() {
        return Some(("a `shortcut` needs the keys it hears".into(), "shortcut \"mod+k\" openSearch".into()));
    }
    for chord in lower.split_whitespace() {
        if chord == "all" {
            let msg = "a `shortcut` hears the chords it names, not every key".to_string();
            return Some((
                msg,
                "name them: shortcut \"mod+k\" openSearch (`key=` on an element hears every key typed in it)".into(),
            ));
        }
        let mut parts: Vec<&str> = chord.split('+').collect();
        let key = parts.pop().unwrap_or("");
        for m in &parts {
            if !KEY_MODS.contains(m) {
                let msg = match *m {
                    "" => format!("`{chord}` is not a chord: a `+` joins a held key to the next"),
                    m => format!("`{m}` in `{chord}` is not a key that is held"),
                };
                return Some((msg, fix(m)));
            }
        }
        let function = key.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=24).contains(&n));
        if KEY_MODS.contains(&key) {
            let msg = format!("`{chord}` ends in a key that is held: a chord ends in the key that is pressed");
            return Some((msg, format!("`{chord}+k`")));
        }
        if key.chars().count() != 1 && !KEY_NAMES.contains(&key) && !function {
            let msg = match key {
                "" => format!("`{chord}` names no key"),
                key => format!("`{key}` in `{chord}` is not a key's name"),
            };
            return Some((msg, fix(key)));
        }
    }
    None
}

/// The chords of a `shortcut` line, each as the runtime compares it: small letters, the held
/// keys in order. Two lines that share one hear the same keys.
pub fn chords(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split_whitespace()
        .map(|c| {
            let mut parts: Vec<&str> = c.split('+').collect();
            let key = parts.pop().unwrap_or("");
            parts.sort();
            parts.push(key);
            parts.join("+")
        })
        .collect()
}
