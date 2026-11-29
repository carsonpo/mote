//! What crosses between the page's worker and the battery, and the charts the battery keeps by
//! their number.
//!
//! Data comes as bytes, little-endian: a whole frame is
//! `cap u32, columns u32`, then for each column `name length u32, name, categories u32, rows u32,
//! rows × f64`; rows added to one are `drop u32` (how many of the oldest to let go first),
//! `columns u32`, then for each column `rows u32, rows × f64`, in the frame's order.

use super::data::Frame;
use super::scene::Drawn;
use alloc::string::String;
use alloc::vec::Vec;

pub struct Chart {
    pub id: u32,
    pub frame: Frame,
    pub drawn: Drawn,
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn u32(&mut self) -> Option<u32> {
        let v = u32::from_le_bytes(self.b.get(self.i..self.i + 4)?.try_into().ok()?);
        self.i += 4;
        Some(v)
    }
    fn f64s(&mut self, n: usize) -> Option<Vec<f64>> {
        let end = self.i.checked_add(n.checked_mul(8)?)?;
        let raw = self.b.get(self.i..end)?;
        self.i = end;
        Some(raw.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect())
    }
    fn text(&mut self, n: usize) -> Option<String> {
        let raw = self.b.get(self.i..self.i + n)?;
        self.i += n;
        String::from_utf8(raw.to_vec()).ok()
    }
}

pub fn frame(b: &[u8]) -> Option<Frame> {
    let mut r = Reader { b, i: 0 };
    let cap = r.u32()? as usize;
    let n = r.u32()? as usize;
    let (mut names, mut cols, mut cats) = (Vec::new(), Vec::new(), Vec::new());
    let mut len = None;
    for _ in 0..n {
        let k = r.u32()? as usize;
        names.push(r.text(k)?);
        cats.push(r.u32()?);
        let rows = r.u32()? as usize;
        if *len.get_or_insert(rows) != rows {
            return None;
        }
        cols.push(r.f64s(rows)?);
    }
    Some(Frame::new(names, cols, cats, cap))
}

pub fn append(f: &mut Frame, b: &[u8]) -> Option<()> {
    let mut r = Reader { b, i: 0 };
    let drop = r.u32()? as usize;
    let n = r.u32()? as usize;
    let mut tail = Vec::new();
    for _ in 0..n {
        let rows = r.u32()? as usize;
        tail.push(r.f64s(rows)?);
    }
    if tail.len() != f.cols.len() || tail.iter().any(|t| t.len() != tail[0].len()) {
        return None;
    }
    f.drop_front(drop);
    f.append(&tail);
    Some(())
}

/// Bytes of a frame, as the page sends them (for tests).
pub fn encode(cap: u32, cols: &[(&str, u32, &[f64])]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&cap.to_le_bytes());
    b.extend_from_slice(&(cols.len() as u32).to_le_bytes());
    for (name, cats, v) in cols {
        b.extend_from_slice(&(name.len() as u32).to_le_bytes());
        b.extend_from_slice(name.as_bytes());
        b.extend_from_slice(&cats.to_le_bytes());
        b.extend_from_slice(&(v.len() as u32).to_le_bytes());
        for x in *v {
            b.extend_from_slice(&x.to_le_bytes());
        }
    }
    b
}
