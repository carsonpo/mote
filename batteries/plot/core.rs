//! The plot battery's pure parts, as one module, for the compiler's unit tests (`main.rs` takes it
//! in by `#[path]`). The battery itself is `lib.rs` (and `../layouts/lib.rs`), over the same files.

#[path = "data.rs"]
pub mod data;
#[path = "hier.rs"]
pub mod hier;
#[path = "hit.rs"]
pub mod hit;
#[path = "json.rs"]
pub mod json;
#[path = "layout.rs"]
pub mod layout;
#[path = "m.rs"]
pub mod m;
#[path = "out.rs"]
pub mod out;
#[path = "reduce.rs"]
pub mod reduce;
#[path = "scale.rs"]
pub mod scale;
#[path = "scene.rs"]
pub mod scene;
#[path = "stats.rs"]
pub mod stats;
#[path = "treescene.rs"]
pub mod treescene;
#[path = "wire.rs"]
pub mod wire;
