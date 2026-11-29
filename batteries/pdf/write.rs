//! A PDF file put together object by object (7.5): the header, each object
//! at a byte offset that is noted, a cross-reference table of those
//! offsets, and the trailer. Objects may be written in any order once
//! their numbers are given out.

use super::obj::{Dict, Obj, W};
use alloc::vec::Vec;

pub struct Pdf {
    pub out: W,
    /// Each object's offset, by number (0 for one not written).
    offsets: Vec<usize>,
}

impl Default for Pdf {
    fn default() -> Self {
        Self::new()
    }
}

impl Pdf {
    pub fn new() -> Pdf {
        let mut out = W::default();
        // (The second line's high bytes tell whoever reads it that the file is not text.)
        out.b(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n");
        Pdf { out, offsets: alloc::vec![0] }
    }

    /// A new object number.
    pub fn alloc(&mut self) -> u32 {
        self.offsets.push(0);
        (self.offsets.len() - 1) as u32
    }

    pub fn put(&mut self, n: u32, o: &Obj) {
        self.offsets[n as usize] = self.out.0.len();
        self.out.i(n as i64).s("0 obj\n").obj(o).s("\nendobj\n");
    }

    /// A stream; `pack` deflates its data (when that makes it smaller).
    pub fn stream(&mut self, n: u32, mut dict: Dict, data: &[u8], pack: bool) {
        self.offsets[n as usize] = self.out.0.len();
        let packed;
        let mut body = data;
        if pack && !dict.has(b"Filter") && data.len() > 40 {
            packed = super::flate::zlib(data, 6);
            if packed.len() < data.len() {
                dict.set(b"Filter", Obj::name("FlateDecode"));
                body = &packed;
            }
        }
        dict.set(b"Length", Obj::Int(body.len() as i64));
        self.out.i(n as i64).s("0 obj\n").dict_with(&dict, &[], &mut |r| r).s("\nstream\n");
        self.out.b(body);
        self.out.s("\nendstream\nendobj\n");
    }

    /// The cross-reference table and the trailer; the file's bytes.
    pub fn finish(mut self, trailer: Dict) -> Vec<u8> {
        let at = self.out.0.len();
        let n = self.offsets.len();
        self.out.s("xref\n0 ").i(n as i64).s("\n0000000000 65535 f\r\n");
        for i in 1..n {
            let o = self.offsets[i];
            let line =
                if o == 0 { alloc::format!("{:010} 00001 f\r\n", 0) } else { alloc::format!("{o:010} 00000 n\r\n") };
            self.out.s(&line);
        }
        let trailer = trailer.with(b"Size", Obj::Int(n as i64));
        self.out.s("trailer\n").obj(&Obj::Dict(trailer)).s("\nstartxref\n").i(at as i64).s("\n%%EOF\n");
        self.out.0
    }
}

/// A file's identifier (14.4): two byte strings made from what is in it.
pub fn file_id(seed: &[u8]) -> Obj {
    let mut a: u64 = 0xcbf29ce484222325;
    let mut b: u64 = 0x84222325cbf29ce4;
    for (i, c) in seed.iter().enumerate() {
        a = (a ^ *c as u64).wrapping_mul(0x100000001b3);
        if i % 3 == 0 {
            b = (b ^ a).wrapping_mul(0x100000001b3).rotate_left(13);
        }
    }
    let mut id = Vec::with_capacity(16);
    id.extend_from_slice(&a.to_be_bytes());
    id.extend_from_slice(&b.to_be_bytes());
    Obj::Arr(alloc::vec![Obj::Str(id.clone()), Obj::Str(id)])
}

/// A date as a PDF writes it (7.9.4), from milliseconds since 1970 (UTC).
pub fn date(ms: f64) -> Vec<u8> {
    let secs = super::obj::floor(ms / 1000.0) as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    // Days to a civil date (Howard Hinnant's method, from its description).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    alloc::format!("D:{y:04}{m:02}{d:02}{:02}{:02}{:02}Z", rem / 3600, rem / 60 % 60, rem % 60).into_bytes()
}
