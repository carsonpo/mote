//! `schema(X)` (types/schema.rs): a shape's fields, or a fn's parameters, as a JSON Schema
//! written into the program when it is compiled; and what has none (H313, and H318 for what is no type). And a route's
//! answer as server-sent events (`req.event`), what an AI product streams to other clients.

use crate::build::{compile_str, compile_str_built};

fn server(src: &str) -> String {
    match compile_str_built(src) {
        // (The back end's code is laid out again when written: its spaces are not the schema's.)
        Ok(o) => o.server.map(|s| s.0).unwrap_or_default().replace(' ', ""),
        Err(e) => panic!("{}", e.iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")),
    }
}

fn said(src: &str) -> String {
    compile_str(src).err().unwrap_or_default().iter().map(|d| d.human()).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_shape_is_written_out_whole_with_its_optional_fields_not_required() {
    let js = server("shape Step\n  text: string\n  hot: bool\n\nshape Recipe\n  title: string\n  steps: Step[]\n  note: string?\n  extra: json\n\nserver fn s(): json\n  return schema(Recipe)\n\ntext \"x\"\n");
    assert!(js.contains(r#"{"type":"object","properties":{"title":{"type":"string"},"steps":{"type":"array","items":{"type":"object","properties":{"text":{"type":"string"},"hot":{"type":"boolean"}},"required":["text","hot"],"additionalProperties":false}},"note":{"anyOf":[{"type":"string"},{"type":"null"}]},"extra":{}},"required":["title","steps"],"additionalProperties":false}"#), "{js}");
}

#[test]
fn a_fns_parameters_are_an_object_of_their_names() {
    let js = server("fn weatherIn(city: string, days: number?): string = city\n\nserver fn s(): json\n  return schema(weatherIn)\n\ntext \"x\"\n");
    assert!(js.contains(r#"{"type":"object","properties":{"city":{"type":"string"},"days":{"anyOf":[{"type":"number"},{"type":"null"}]}},"required":["city"],"additionalProperties":false}"#), "{js}");
}

#[test]
fn what_has_no_schema_is_refused_with_the_fix() {
    let s = said("server fn s(): json\n  return [schema(nothing), schema(\"x\")]\n\ntext \"x\"\n");
    assert!(s.contains("H073") && s.contains("unknown type `nothing`"), "{s}");
    assert!(s.contains("H318") && s.contains("`schema` takes a shape's name"), "{s}");
    // A shape that holds itself is written once, under `$defs`.
    let js = server(
        "shape Loop\n  name: string\n  next: Loop?\n\nserver fn s(): json\n  return schema(Loop)\n\ntext \"x\"\n",
    );
    assert!(
        js.contains(r##""next":{"anyOf":[{"$ref":"#/$defs/Loop"},{"type":"null"}]}"##)
            && js.contains(r##""$defs":{"Loop":{"type":"object""##),
        "{js}"
    );
}

#[test]
fn bytes_are_a_base64_string_and_strict_requires_every_field() {
    let js = server("shape Blob\n  data: bytes\n  note: string?\n\nserver fn s(): json\n  return [schema(Blob), schema(Blob, {strict: true})]\n\ntext \"x\"\n");
    assert!(js.contains(r#"{"type":"object","properties":{"data":{"type":"string","contentEncoding":"base64"},"note":{"anyOf":[{"type":"string"},{"type":"null"}]}},"required":["data"],"additionalProperties":false}"#), "{js}");
    assert!(js.contains(r#""required":["data","note"],"additionalProperties":false}"#), "{js}");
}

#[test]
fn a_route_sends_events_with_a_name_or_without() {
    let js = server("server route GET \"/count\"(req) requires anyone\n  if !req.event(\"tick\", {i: 1})\n    return\n  req.event(\"done\")\n\ntext \"x\"\n");
    assert!(js.contains("text/event-stream"), "{js}");
    let s = said("server route GET \"/count\"(req) requires anyone\n  req.event()\n  req.event(1, 2)\n\ntext \"x\"\n");
    assert!(s.contains("a request's `event` takes the data, or an event's name and the data"), "{s}");
    assert!(s.contains("the event's name"), "{s}");
}

#[test]
fn two_vectors_of_floats_are_multiplied_at_once() {
    let js = server("server fn d(a: bytes, b: bytes): number\n  return a.dot(b)\n\ntext \"x\"\n");
    assert!(js.contains("BYD("), "{js}");
    let s = said("server fn d(a: bytes): number\n  return a.dot()\n\ntext \"x\"\n");
    assert!(s.contains("`dot` takes the other vector's bytes"), "{s}");
}

#[test]
fn a_parameter_of_a_fns_type_is_left_out_of_a_fns_schema() {
    let js = server("fn countTo(n: number, tell: (done: number) => bool): number = n\n\nserver fn s(): json\n  return schema(countTo)\n\ntext \"x\"\n");
    assert!(
        js.contains(
            r#"{"type":"object","properties":{"n":{"type":"number"}},"required":["n"],"additionalProperties":false}"#
        ),
        "{js}"
    );
}

#[test]
fn a_route_answers_in_pieces_with_ids_a_stream_passed_on_or_a_file() {
    let src = "server route GET \"/a\"(req) requires anyone\n  req.head({status: 200, headers: {\"content-type\": \"text/csv\"}})\n  if req.closed()\n    return\n  req.write(\"a,b\\n\")\n  req.write(bytes(\"c\"))\n\nserver route GET \"/b\"(req) requires anyone\n  req.event(\"tick\", {n: 1}, `${req.lastEventId}1`)\n\nserver route GET \"/c\"(req) requires anyone\n  let s = net.stream(\"GET\", \"https://example.com/x\")?\n  return {stream: s}\n\nserver route GET \"/d/:name\"(req) requires anyone\n  return {file: req.params.name, folder: fs.folder(\"/tmp\")?}\n\ntext \"x\"\n";
    let js = server(src);
    assert!(js.contains("routeFile") || js.contains("rtf"), "{js}");
    let s = said("server route GET \"/a\"(req) requires anyone\n  req.write(1)\n  req.write()\n  req.closed(1)\n  req.head(3)\n  req.event(\"a\", 1, 2)\n  return {file: 3}\n\ntext \"x\"\n");
    assert!(s.contains("a request's `write` takes text or bytes"), "{s}");
    assert!(s.contains("a request's `write` takes one piece"), "{s}");
    assert!(s.contains("a request's `closed` takes nothing"), "{s}");
    assert!(s.contains("the head"), "{s}");
    assert!(s.contains("the event's id"), "{s}");
}
