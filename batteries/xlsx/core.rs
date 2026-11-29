//! The xlsx battery's core: workbooks read and written (ECMA-376, Office
//! Open XML SpreadsheetML), with nothing but `core` and `alloc`. Also
//! compiled into the compiler's unit tests (`compiler/src/main.rs`).

#[path = "dec.rs"]
pub mod dec;
#[path = "json.rs"]
pub mod json;
#[path = "numfmt.rs"]
pub mod numfmt;
#[path = "ods.rs"]
pub mod ods;
#[path = "pkg.rs"]
pub mod pkg;
#[path = "read.rs"]
pub mod read;
#[path = "write.rs"]
pub mod write;
#[path = "xml.rs"]
pub mod xml;
