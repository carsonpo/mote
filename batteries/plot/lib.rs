//! The plot battery: every number a chart needs, so the page has none to work out. Scales and
//! their ticks, data kept by the chart (a million points cost one copy), lines and scatters
//! reduced to what a pixel shows, stacks, bins, quartiles, densities and fitted lines, the round
//! charts' layouts, and the answer to "what is under the pointer". It hands back a draw list
//! (`out.rs`) that the runtime paints on a canvas (`runtime/page/chart.mote`).
//!
//! Built with `rustc` alone: `core` and `alloc`, no crate and no `std`. The treemap, sunburst
//! and Sankey layouts are a battery of their own (`../layouts`).
#![no_std]

extern crate alloc;

mod data;
mod hit;
mod json;
mod layout;
mod m;
mod out;
mod reduce;
mod scale;
mod scene;
mod stats;
mod wire;

include!("wasm.rs");

fn draw(f: &mut data::Frame, spec: &json::J, drawn: &mut scene::Drawn) -> out::Out {
    scene::build(f, spec, drawn)
}
