//! A long list a window at a time (`live xs = T.find(f, {order, window: n})`): what it is typed
//! as, what is refused and why (H327 to H332), what the page and the back end carry, and that a
//! program that says no `window` carries none of it.

use crate::build::compile_str;

const ORDER: &str = "model Order\n  shop: string\n  customer: string\n  placed: int\n  total: number\n  index shop, placed\n  read anyone\n  add anyone\n";

fn ok(src: &str) -> crate::build::Output {
    match compile_str(src) {
        Ok(o) => o,
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

/// The errors, as `id: message (fix)`.
fn errs(src: &str) -> Vec<String> {
    match compile_str(src) {
        Ok(_) => Vec::new(),
        Err(e) => e.iter().map(|d| format!("{}: {} ({})", d.id, d.msg, d.fix.clone().unwrap_or_default())).collect(),
    }
}

fn one(src: &str, id: &str) -> String {
    let all = errs(src);
    let found: Vec<&String> = all.iter().filter(|e| e.starts_with(id)).collect();
    assert_eq!(found.len(), 1, "{all:#?}");
    found[0].clone()
}

const LIST: &str = "column height=480 overflow-y=auto\n  for o, i in orders key=o?.id virtual=36\n    if o\n      text o.customer\n    else\n      text \"…\"\n";

#[test]
fn a_windowed_read_is_a_list_of_rows_or_none() {
    let src = format!("{ORDER}live orders = Order.find({{shop: \"a\"}}, {{order: \"placed desc\", window: 200}}) else []\n{LIST}text `${{orders.length}} orders`\n");
    let o = ok(&src);
    // (The page keeps it a window at a time, and its virtual list says which rows it draws.)
    assert!(
        o.html.contains("WV(()=>[\"Order.find\",{\"shop\":\"a\"},{\"order\":\"placed desc\",\"window\":200}],()=>[])"),
        "{}",
        o.html
    );
    assert!(o.html.contains("WVD($orders,") && o.html.contains("WVK($orders,("), "{}", o.html);
    let server = o.server.unwrap().0;
    assert!(server.contains("\nWINS();") && server.contains("let WINS="), "{server}");
    // A place not come yet is none: a row's field is read through `?.`, and `.` is refused.
    let src = format!("{ORDER}live orders = Order.find({{shop: \"a\"}}, {{order: \"placed\", window: 200}}) else []\nfor o in orders key=o.id virtual=36\n  text o.customer\n");
    let all = errs(&src);
    assert!(all.iter().any(|e| e.contains("none")), "{all:#?}");
    // Written out, its type is `Order?[]`; `Order[]` is not what it is.
    ok(&format!("{ORDER}live orders: Order?[] = Order.find({{shop: \"a\"}}, {{order: \"placed\", window: 200}}) else []\n{LIST}"));
    let all = errs(&format!("{ORDER}live orders: Order[] = Order.find({{shop: \"a\"}}, {{order: \"placed\", window: 200}}) else []\ntext \"\"\n"));
    assert!(all.iter().any(|e| e.starts_with("H067") && e.contains("Order?[]")), "{all:#?}");
}

#[test]
fn only_a_live_value_is_kept_a_window_at_a_time() {
    let e = one(
        &format!("{ORDER}resource orders = Order.find({{}}, {{order: \"placed\", window: 200}}) else []\ntext \"\"\n"),
        "H327",
    );
    assert!(e.contains("only a `live` value is kept") && e.contains("live rows = Order.find"), "{e}");
    let e = one(
        &format!(
            "{ORDER}server fn all(): json\n  return Order.find({{}}, {{order: \"placed\", window: 200}})?\ntext \"\"\n"
        ),
        "H327",
    );
    assert!(e.contains("read once, whole"), "{e}");
    // (Not a read inside a live value's arguments either.)
    let all = errs(&format!("{ORDER}live n = Order.count({{shop: Order.find({{}}, {{order: \"placed\", window: 200}})[0]?.shop ?? \"\"}}) else 0\ntext `${{n}}`\n"));
    assert!(all.iter().any(|e| e.starts_with("H327")), "{all:#?}");
}

#[test]
fn a_window_needs_an_order_written_out() {
    let e = one(&format!("{ORDER}live orders = Order.find({{}}, {{window: 200}}) else []\n{LIST}"), "H328");
    assert!(e.contains("kept in an order") && e.contains("shop desc"), "{e}");
    let e = one(
        &format!(
            "{ORDER}state by = \"placed\"\nlive orders = Order.find({{}}, {{order: by, window: 200}}) else []\n{LIST}"
        ),
        "H328",
    );
    assert!(e.contains("written out"), "{e}");
}

#[test]
fn a_local_model_is_not_kept_a_window_at_a_time() {
    let src = "local model Note\n  text: string\n  at: int\n  index at\nlive notes = Note.find({}, {order: \"at\", window: 200}) else []\ntext \"\"\n";
    let e = one(src, "H329");
    assert!(e.contains("local model") && e.contains("for … virtual"), "{e}");
}

#[test]
fn a_window_has_no_limit_last_after_or_with() {
    for (k, v) in [("limit", "50"), ("last", "50"), ("after", "\"x\""), ("with", "[\"shop\"]")] {
        let src = format!("{ORDER}live orders = Order.find({{shop: \"a\"}}, {{order: \"placed\", window: 200, {k}: {v}}}) else []\n{LIST}");
        let all = errs(&src);
        let e = all.iter().find(|e| e.starts_with("H330")).unwrap_or_else(|| panic!("{k}: {all:#?}"));
        assert!(e.contains(&format!("has no `{k}`")), "{e}");
    }
}

#[test]
fn a_window_is_a_whole_number_of_rows_from_10_to_1000() {
    for n in ["5", "2000", "20.5"] {
        let e = one(
            &format!(
                "{ORDER}live orders = Order.find({{shop: \"a\"}}, {{order: \"placed\", window: {n}}}) else []\n{LIST}"
            ),
            "H331",
        );
        assert!(e.contains("from 10 to 1000"), "{e}");
    }
    for n in ["10", "1000", "200"] {
        ok(&format!(
            "{ORDER}live orders = Order.find({{shop: \"a\"}}, {{order: \"placed\", window: {n}}}) else []\n{LIST}"
        ));
    }
}

#[test]
fn a_window_is_found_along_an_index_of_its_order() {
    // `index shop, placed` serves a read of one shop by `placed`, and the key serves itself.
    ok(&format!(
        "{ORDER}live orders = Order.find({{shop: \"a\"}}, {{order: \"placed\", window: 200}}) else []\n{LIST}"
    ));
    ok(&format!("{ORDER}live orders = Order.find({{}}, {{order: \"id desc\", window: 200}}) else []\n{LIST}"));
    // Not every shop's rows by `placed`, and nothing serves `total`.
    for (filter, order) in [("{}", "placed"), ("{shop: \"a\"}", "total desc")] {
        let e = one(
            &format!("{ORDER}live orders = Order.find({filter}, {{order: \"{order}\", window: 200}}) else []\n{LIST}"),
            "H332",
        );
        let field = order.split(' ').next().unwrap();
        assert!(e.contains(&format!("in the order of `{field}`")) && e.contains(&format!("`index {field}`")), "{e}");
    }
}

#[test]
fn a_program_with_no_window_carries_none_of_it() {
    let o = ok(&format!("{ORDER}live orders = Order.find({{shop: \"a\"}}, {{order: \"placed\", limit: 100}}) else []\nfor o in orders key=o.id virtual=36\n  text o.customer\n"));
    assert!(
        !o.html.contains("WV(()=>")
            && !o.html.contains("let WV=")
            && !o.html.contains("WVD(")
            && !o.html.contains("WNS="),
        "{}",
        o.html
    );
    let server = o.server.unwrap().0;
    assert!(!server.contains("WINS") && !server.contains("WNS="), "{server}");
    // A plain `for` over a windowed value draws what it holds (the first window, and none for the rest): it tells nothing.
    let o = ok(&format!("{ORDER}live orders = Order.find({{}}, {{order: \"id\", window: 50}}) else []\nfor o in orders\n  text (o?.customer ?? \"…\")\n"));
    assert!(o.html.contains("WV(()=>") && !o.html.contains("WVD("), "{}", o.html);
}
