//! Images: PNG, JPEG, TIFF, GIF, BMP and lossless WebP in; PNG, JPEG, TIFF
//! and BMP out; the pixel operations between; colour profiles; and what a
//! camera wrote about a picture. `core` and `alloc` only, so a result is the
//! same bytes on every engine and natively. A picture in memory is RGBA, rows
//! top to bottom, alpha not premultiplied: 8 bits a sample, or (a deep one)
//! 16 bits a sample, low byte first.

use alloc::vec::Vec;

#[path = "bmp.rs"]
pub mod bmp;
#[allow(dead_code)]
#[path = "../font/cff.rs"]
pub mod cff;
#[path = "color.rs"]
pub mod color;
#[allow(dead_code)]
#[path = "../font/face.rs"]
pub mod face;
#[allow(dead_code)]
#[path = "../font/otl.rs"]
pub mod otl;
#[allow(dead_code)]
#[path = "../font/sfnt.rs"]
pub mod sfnt;
pub(crate) use crate::flate;
#[allow(unused_imports)]
pub use face::*;
#[allow(dead_code)]
#[path = "draw.rs"]
pub mod draw;
#[path = "gif.rs"]
pub mod gif;
#[path = "info.rs"]
pub mod info;
#[path = "jpeg.rs"]
pub mod jpeg;
#[path = "ops.rs"]
pub mod ops;
#[path = "png.rs"]
pub mod png;
#[path = "tiff.rs"]
pub mod tiff;
#[path = "webp.rs"]
pub mod webp;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Error {
    /// The file breaks a rule of its format.
    Damaged = 1,
    /// The file stops before it is finished.
    Short = 2,
    Memory = 3,
    /// Not a kind of file this reads.
    Unknown = 4,
    /// A kind of file the decoder does not read (CMYK, arithmetic coding, 12-bit, lossless JPEG;
    /// lossy or moving WebP; a TIFF with a compression or a layout that is not baseline).
    Unsupported = 5,
    Checksum = 6,
    /// Over 100 megapixels, or a side over 65,535.
    TooLarge = 7,
    /// An argument that makes no picture: a size of zero, a crop outside the image.
    Argument = 8,
    /// An operation that takes 8-bit pictures only, given a deep one.
    Deep = 9,
    /// A colour profile that is not a matrix and three curves, or a colour space with no name here.
    Profile = 10,
    /// A camera's raw file with no preview in it that this finds.
    NoPreview = 11,
}

impl From<crate::flate::Error> for Error {
    fn from(e: crate::flate::Error) -> Error {
        use crate::flate::Error as F;
        match e {
            F::Damaged => Error::Damaged,
            F::Short => Error::Short,
            F::Memory => Error::Memory,
            F::Checksum => Error::Checksum,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    /// `w * h * 4` bytes; `w * h * 8` for a deep picture (16-bit samples, low byte first).
    pub data: Vec<u8>,
}

pub const MAX_PIXELS: usize = 100_000_000;

/// `n` zero bytes, or `Memory`.
pub fn bytes(n: usize) -> Result<Vec<u8>, Error> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).map_err(|_| Error::Memory)?;
    v.resize(n, 0);
    Ok(v)
}

pub fn sized(w: usize, h: usize) -> Result<(), Error> {
    if w == 0 || h == 0 {
        return Err(Error::Damaged);
    }
    if w > 65535 || h > 65535 || w * h > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    Ok(())
}

impl Image {
    pub fn new(w: usize, h: usize) -> Result<Image, Error> {
        Ok(Image { w, h, data: bytes(w * h * 4)? })
    }

    /// A picture of 16-bit samples.
    pub fn new_deep(w: usize, h: usize) -> Result<Image, Error> {
        Ok(Image { w, h, data: bytes(w * h * 8)? })
    }

    /// One of the same depth as this one.
    pub fn like(&self, w: usize, h: usize) -> Result<Image, Error> {
        Ok(Image { w, h, data: bytes(w * h * self.px())? })
    }

    pub fn deep(&self) -> bool {
        self.data.len() == self.w * self.h * 8
    }

    /// Bytes a pixel: 4, or 8 in a deep picture.
    pub fn px(&self) -> usize {
        if self.deep() {
            8
        } else {
            4
        }
    }

    /// To 16 bits a sample (each 8-bit value v becomes v × 257) or back (the high byte, rounded).
    pub fn to_depth(self, deep: bool) -> Result<Image, Error> {
        if self.deep() == deep {
            return Ok(self);
        }
        if deep {
            let mut out = Image::new_deep(self.w, self.h)?;
            for (o, &v) in out.data.chunks_exact_mut(2).zip(&self.data) {
                o[0] = v;
                o[1] = v;
            }
            Ok(out)
        } else {
            let mut out = Image::new(self.w, self.h)?;
            for (o, v) in out.data.iter_mut().zip(self.data.chunks_exact(2)) {
                *o = narrow(u16::from_le_bytes([v[0], v[1]]));
            }
            Ok(out)
        }
    }
}

/// A 16-bit sample as the nearest 8-bit one.
pub fn narrow(v: u16) -> u8 {
    ((v as u32 * 255 + 32895) >> 16) as u8
}

/// What a file says about its picture besides the pixels.
#[derive(Debug, Default)]
pub struct Meta {
    /// Its ICC profile, as it is in the file (or made from a PNG's gAMA and cHRM).
    pub icc: Option<Vec<u8>>,
    /// Its colour space by name, when the file names one without a profile (a PNG's sRGB chunk).
    pub space: &'static str,
    /// The Exif orientation the pixels were stored in, 1 to 8.
    pub turn: u8,
}

/// Which kind of file this is, by how it starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Format {
    Png,
    Jpeg,
    Gif,
    Bmp,
    Webp,
    Tiff,
    /// A camera's raw file: a TIFF in shape (DNG, CR2, NEF, ARW, …), or Fuji's RAF.
    Raw,
}

pub fn format(d: &[u8]) -> Option<Format> {
    Some(if png::is(d) {
        Format::Png
    } else if jpeg::is(d) {
        Format::Jpeg
    } else if gif::is(d) {
        Format::Gif
    } else if webp::is(d) {
        Format::Webp
    } else if tiff::is_raw(d) {
        Format::Raw
    } else if tiff::is(d) {
        Format::Tiff
    } else if bmp::is(d) {
        Format::Bmp
    } else {
        return None;
    })
}

/// A file's picture, 8 bits a sample, upright.
pub fn decode(d: &[u8]) -> Result<Image, Error> {
    decode_with(d, false, true).map(|r| r.0)
}

/// What is wanted of a file's picture.
#[derive(Clone, Copy)]
pub struct How {
    /// 16 bits a sample, where the file has them.
    pub deep: bool,
    /// Turned upright, as its Exif orientation says.
    pub orient: bool,
    /// The most pixels its long side may have; 0 for all there are.
    pub fit: usize,
}

impl How {
    /// Every pixel, as it is stored.
    pub const STORED: How = How { deep: false, orient: false, fit: 0 };

    /// The orientation to undo, for a file that says `turn`.
    pub fn turn(&self, turn: u8) -> u8 {
        if self.orient {
            turn
        } else {
            1
        }
    }
}

pub fn decode_with(d: &[u8], deep: bool, orient: bool) -> Result<(Image, Meta), Error> {
    decode_as(d, &How { deep, orient, fit: 0 })
}

/// A file's picture. A raw file gives the JPEG preview its camera put in it.
/// A JPEG, a PNG (but an interlaced one) and a BMP are shrunk and turned as
/// they are read; the rest are read whole first.
pub fn decode_as(d: &[u8], how: &How) -> Result<(Image, Meta), Error> {
    let mut meta = Meta { turn: 1, ..Meta::default() };
    let whole = |im: Image, turn: u8| ops::through(im, how.fit, how.turn(turn));
    let im = match format(d).ok_or(Error::Unknown)? {
        Format::Png => png::decode_as(d, how, &mut meta)?,
        Format::Jpeg => jpeg::decode_as(d, how, 1, &mut meta)?,
        Format::Gif => whole(gif::decode(d)?, 1)?,
        Format::Bmp => bmp::decode_as(d, how)?,
        Format::Webp => webp::decode_as(d, how, &mut meta)?,
        Format::Tiff => {
            let im = tiff::decode(d, how.deep, &mut meta)?;
            whole(im, meta.turn)?
        }
        Format::Raw => tiff::preview(d, how, &mut meta)?,
    };
    Ok((im, meta))
}

/// EXIF orientation: 1 is upright; the rest are quarter turns and mirrors.
pub fn upright(im: Image, turn: u8) -> Result<Image, Error> {
    Ok(match turn {
        2 => ops::mirror(im),
        3 => ops::rotate(im, 2)?,
        4 => ops::flip(im),
        5 => ops::mirror(ops::rotate(im, 1)?),
        6 => ops::rotate(im, 1)?,
        7 => ops::flip(ops::rotate(im, 1)?),
        8 => ops::rotate(im, 3)?,
        _ => im,
    })
}
