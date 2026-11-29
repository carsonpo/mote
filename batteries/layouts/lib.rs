//! The fuller chart battery: the plot battery's code built with its rarer charts kept (`--cfg
//! rare`: the round charts, box plots, violins, histograms, candles, heat maps, calendars,
//! waterfalls, fitted lines, bullets, timelines) and the treemap, sunburst and Sankey layouts
//! (`../plot/treescene.rs`, `../plot/hier.rs`). The same calls as the plot battery
//! (`../plot/wasm.rs`); a page carries it only when its program names one of those.
#![no_std]

extern crate alloc;

#[path = "../plot/data.rs"]
mod data;
#[path = "../plot/hier.rs"]
mod hier;
#[path = "../plot/hit.rs"]
mod hit;
#[path = "../plot/json.rs"]
mod json;
#[path = "../plot/layout.rs"]
mod layout;
#[path = "../plot/m.rs"]
mod m;
#[path = "../plot/out.rs"]
mod out;
#[path = "../plot/reduce.rs"]
mod reduce;
#[path = "../plot/scale.rs"]
mod scale;
#[path = "../plot/scene.rs"]
mod scene;
#[path = "../plot/stats.rs"]
mod stats;
#[path = "../plot/treescene.rs"]
mod treescene;
#[path = "../plot/wire.rs"]
mod wire;

include!("../plot/wasm.rs");

fn draw(f: &mut data::Frame, spec: &json::J, drawn: &mut scene::Drawn) -> out::Out {
    match spec.s("kind") {
        "treemap" | "sunburst" | "sankey" => treescene::build(f, spec, drawn),
        _ => scene::build(f, spec, drawn),
    }
}
