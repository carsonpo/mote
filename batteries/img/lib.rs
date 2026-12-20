//! The img battery: `core.rs` and its parts behind a wasm interface. Built by
//! the compiler's build script with `rustc` alone: `core` and `alloc`, no
//! crate and no `std`. `../rt.rs` is the allocator and how data crosses.
#![no_std]

extern crate alloc;

#[path = "../flate/core.rs"]
mod flate;
#[path = "core.rs"]
mod img;

use alloc::vec::Vec;
use img::{ops, Error, Image};

include!("../rt.rs");

static mut SIZE: (usize, usize) = (0, 0);
/// What goes in beside the picture: its colour profile, its colour space by
/// name, and the name of the space to convert it to.
static mut AUX: [(usize, usize); 3] = [(0, 0); 3];
/// What comes out beside the result.
static mut SIDE: (usize, usize) = (0, 0);

#[no_mangle]
pub unsafe extern "C" fn out_w() -> usize {
    SIZE.0
}

#[no_mangle]
pub unsafe extern "C" fn out_h() -> usize {
    SIZE.1
}

#[no_mangle]
pub unsafe extern "C" fn side_ptr() -> usize {
    SIDE.0
}

#[no_mangle]
pub unsafe extern "C" fn side_len() -> usize {
    SIDE.1
}

/// Before each call: everything given back, and nothing beside the picture.
#[no_mangle]
pub unsafe extern "C" fn fresh() {
    reset();
    AUX = [(0, 0); 3];
    SIDE = (0, 0);
}

/// Says where one of the things beside the picture is (written into memory
/// from `alloc`), for the next `run` only: 0 its ICC profile, 1 the name of
/// its colour space, 2 the name of the space to take it to.
#[no_mangle]
pub unsafe extern "C" fn aux(slot: usize, ptr: usize, len: usize) {
    AUX[slot % 3] = (ptr, len);
}

unsafe fn aux_bytes(slot: usize) -> Option<&'static [u8]> {
    let (ptr, len) = AUX[slot];
    if len == 0 {
        None
    } else {
        Some(core::slice::from_raw_parts(ptr as *const u8, len))
    }
}

unsafe fn aux_text(slot: usize) -> &'static str {
    aux_bytes(slot).and_then(|b| core::str::from_utf8(b).ok()).unwrap_or("")
}

/// A colour space's name, then its profile if it has one: the name's length
/// in four bytes, the name, the profile.
fn colour(name: &[u8], icc: Option<&[u8]>) -> Vec<u8> {
    let mut side = (name.len() as u32).to_le_bytes().to_vec();
    side.extend_from_slice(name);
    side.extend_from_slice(icc.unwrap_or(&[]));
    side
}

/// What `run` made: a picture, or a file, with (for some) something beside it.
enum Made {
    Picture(Image),
    File(Vec<u8>),
}

/// `op` 0 decodes the file at `ptr` (`a`: 1 keeps 16 bits a sample, 2 leaves
/// it as stored, not upright; 3 both; `b`: the most its long side may have, 0
/// for all there is), 16 says what the file is (JSON), 17
/// gives every frame of it, one after another. Every other takes the `w` ×
/// `h` RGBA picture there (which must have come from `alloc`), 4 bytes a
/// pixel or 8: 1 PNG, 2 JPEG (`a`: quality), 3 resize (to `a` × `b`; a zero
/// side keeps the shape), 4 crop (`a`, `b`: corner; `c`, `d`: size), 5
/// rotate (`a`: degrees clockwise), 6 mirror, 7 flip, 8 blur (`a`: sigma),
/// 9 grey, 10 invert, 11 adjust (`a` brightness, `b` contrast, `c`
/// saturation), 12 fit (inside `a` × `b`, never enlarged), 13 fill (from
/// `a`, `b`, with colour `c` as 0xRRGGBBAA, through pixels within `d` of the
/// first), 14 TIFF (`a`: 1 leaves it uncompressed), 15 BMP, 18 convert (to
/// the colour space named with `aux`), 19 depth (`a`: 8 or 16). Returns 0,
/// or an `Error`. A picture comes back as pixels, with its size in `out_w`,
/// `out_h`; a decoded or converted one has its colour space beside it (see
/// `colour`), and frames have their delays (four bytes each, milliseconds).
#[no_mangle]
pub unsafe extern "C" fn run(
    op: u32,
    ptr: *mut u8,
    len: usize,
    w: usize,
    h: usize,
    a: f64,
    b: f64,
    c: f64,
    d: f64,
) -> u32 {
    SIDE = (0, 0);
    let mut side: Option<Vec<u8>> = None;
    let done: Result<Made, Error> = (|| {
        if matches!(op, 0 | 16 | 17 | 20) {
            let file = core::slice::from_raw_parts(ptr, len);
            return Ok(match op {
                0 => {
                    let flags = a as u32;
                    if !(0.0..4294967296.0).contains(&b) {
                        return Err(Error::Argument);
                    }
                    let how = img::How { deep: flags & 1 != 0, orient: flags & 2 == 0, fit: b as usize };
                    let (im, meta) = img::decode_as(file, &how)?;
                    let (name, icc) = img::color::carried(meta.icc, meta.space);
                    side = Some(colour(&name, icc.as_deref()));
                    Made::Picture(im)
                }
                16 => Made::File(img::info::info(file)?),
                20 => Made::Picture(img::draw::render(w, h, file)?),
                _ => {
                    let (all, delays) = match img::format(file) {
                        Some(img::Format::Gif) => img::gif::frames(file)?,
                        // Anything else has one frame.
                        _ => (img::decode(file)?, alloc::vec![0]),
                    };
                    side = Some(delays.iter().flat_map(|d| d.to_le_bytes()).collect());
                    Made::Picture(all)
                }
            });
        }
        let pixels = w.checked_mul(h).and_then(|n| n.checked_mul(4));
        if w == 0 || h == 0 || (pixels != Some(len) && pixels.and_then(|n| n.checked_mul(2)) != Some(len)) {
            return Err(Error::Argument);
        }
        // The page's buffer, taken over as it is.
        let im = Image { w, h, data: Vec::from_raw_parts(ptr, len, len) };
        let whole = |v: f64| if v >= 0.0 && v < 1e9 { Ok((v + 0.5) as usize) } else { Err(Error::Argument) };
        // The profile a file is written with: the picture's own, or the one its space's name stands for.
        let named = if aux_text(1) == "srgb" { None } else { img::color::profile(aux_text(1)) };
        let icc = aux_bytes(0).or(named.as_deref());
        Ok(Made::Picture(match op {
            1 => return Ok(Made::File(img::png::encode_with(&im, icc, aux_text(1))?)),
            2 => {
                let quality = if a > 0.0 { a as u32 } else { 85 };
                return Ok(Made::File(img::jpeg::encode_with(&im.to_depth(false)?, quality, icc)?));
            }
            14 => return Ok(Made::File(img::tiff::encode(&im, icc, a != 1.0)?)),
            15 => return Ok(Made::File(img::bmp::encode(&im.to_depth(false)?)?)),
            3 => {
                let (mut nw, mut nh) = (whole(a)?, whole(b)?);
                if nw == 0 {
                    nw = ((nh * w) as f64 / h as f64 + 0.5) as usize;
                }
                if nh == 0 {
                    nh = ((nw * h) as f64 / w as f64 + 0.5) as usize;
                }
                ops::resize(&im, nw.max(1), nh.max(1))?
            }
            4 => ops::crop(&im, whole(a)?, whole(b)?, whole(c)?, whole(d)?)?,
            5 => {
                let turns = a / 90.0;
                if turns != (turns as i64) as f64 {
                    return Err(Error::Argument);
                }
                ops::rotate(im, (turns as i64).rem_euclid(4) as u32)?
            }
            6 => ops::mirror(im),
            7 => ops::flip(im),
            8 => ops::blur(im, a as f32)?,
            9 => ops::adjust(im, 0.0, 0.0, -1.0),
            10 => ops::invert(im),
            12 => {
                // Inside `a` × `b`, keeping the shape, and never enlarged.
                let (bw, bh) = (whole(a)?, whole(b)?);
                let (bw, bh) = (bw.max(1), if bh == 0 { bw.max(1) } else { bh });
                let to = ops::fitted(w, h, bw, bh);
                if to == (w, h) {
                    return Ok(Made::Picture(im));
                }
                ops::resize(&im, to.0, to.1)?
            }
            // The colour comes as 0xRRGGBBAA.
            13 => {
                let colour = (c as u64 as u32).to_be_bytes();
                ops::fill(im, whole(a)?, whole(b)?, colour, d.clamp(0.0, 255.0) as u8)?
            }
            18 => {
                use img::color::Space;
                // A picture that says nothing of its colour is taken to be sRGB.
                let from = match (aux_bytes(0), aux_text(1)) {
                    (Some(icc), _) => Space::parse(icc)?,
                    (None, "") => Space::named("srgb").ok_or(Error::Profile)?,
                    (None, name) => Space::named(name).ok_or(Error::Profile)?,
                };
                let name = aux_text(2);
                let to = Space::named(name).ok_or(Error::Profile)?;
                side = Some(colour(name.as_bytes(), img::color::profile(name).as_deref()));
                if from.name() == Some(to.name().unwrap_or("")) {
                    im
                } else {
                    img::color::convert(im, &from, &to)
                }
            }
            19 => im.to_depth(a == 16.0)?,
            _ => ops::adjust(im, a as f32, b as f32, c as f32),
        }))
    })();
    AUX = [(0, 0); 3];
    match done {
        Ok(made) => {
            if let Some(side) = side {
                SIDE = (side.as_ptr() as usize, side.len());
                core::mem::forget(side);
            }
            match made {
                Made::Picture(im) => {
                    SIZE = (im.w, im.h);
                    give(im.data);
                }
                Made::File(file) => give(file),
            }
            0
        }
        Err(e) => e as u32,
    }
}
