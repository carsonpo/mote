//! 2D vector, image compositing, and TrueType/OpenType text rasterizer for `img.draw`.
//! Zero external crates (`core` and `alloc` only): produces identical RGBA pixels in
//! browser Web Workers, Bun back ends, desktop native hosts, and native Rust tests.

use super::face::{self, Font, Seg};
use super::sfnt;
use super::{bytes, decode, ops, sized, Error, Image};
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

const PI: f32 = core::f32::consts::PI;

#[inline]
fn floor_f32(x: f32) -> f32 {
    let i = x as i32;
    let f = i as f32;
    if x < f {
        f - 1.0
    } else {
        f
    }
}

#[inline]
fn ceil_f32(x: f32) -> f32 {
    let i = x as i32;
    let f = i as f32;
    if x > f {
        f + 1.0
    } else {
        f
    }
}

#[inline]
fn sqrt_f32(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    // Fast IEEE-754 initial guess + 3 Newton-Raphson iterations (~24-bit accuracy).
    let mut y = f32::from_bits(0x1fbd_1df5 + (x.to_bits() >> 1));
    y = 0.5 * (y + x / y);
    y = 0.5 * (y + x / y);
    y = 0.5 * (y + x / y);
    y
}

fn sin_cos_deg(deg: f32) -> (f32, f32) {
    let mut rad = (deg % 360.0) * (PI / 180.0);
    if rad > PI {
        rad -= 2.0 * PI;
    } else if rad < -PI {
        rad += 2.0 * PI;
    }
    (sin_rad(rad), cos_rad(rad))
}

fn sin_rad(mut x: f32) -> f32 {
    // Reduce to [-PI/2, PI/2] for high-accuracy minimax polynomial.
    if x > PI * 0.5 {
        x = PI - x;
    } else if x < -PI * 0.5 {
        x = -PI - x;
    }
    let x2 = x * x;
    x * (1.0 - x2 * (1.0 / 6.0 - x2 * (1.0 / 120.0 - x2 * (1.0 / 5040.0 - x2 / 362880.0))))
}

fn cos_rad(x: f32) -> f32 {
    let mut r = x + PI * 0.5;
    if r > PI {
        r -= 2.0 * PI;
    }
    sin_rad(r)
}

#[inline]
fn unpack_rgba(c: u32) -> [u8; 4] {
    [(c >> 24) as u8, (c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// Source-over alpha blend of `src` (non-premultiplied RGBA8) scaled by `cov` (0..=1) onto `dst`.
#[inline]
fn blend_px(dst: &mut [u8], src: [u8; 4], cov: f32) {
    if cov <= 0.0 || src[3] == 0 {
        return;
    }
    let sa = (src[3] as f32 / 255.0) * cov.min(1.0);
    if sa >= 0.999 {
        dst[0] = src[0];
        dst[1] = src[1];
        dst[2] = src[2];
        dst[3] = 255;
        return;
    }
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-6 {
        return;
    }
    let inv = 1.0 / out_a;
    let k = da * (1.0 - sa);
    dst[0] = ((src[0] as f32 * sa + dst[0] as f32 * k) * inv + 0.5).clamp(0.0, 255.0) as u8;
    dst[1] = ((src[1] as f32 * sa + dst[1] as f32 * k) * inv + 0.5).clamp(0.0, 255.0) as u8;
    dst[2] = ((src[2] as f32 * sa + dst[2] as f32 * k) * inv + 0.5).clamp(0.0, 255.0) as u8;
    dst[3] = (out_a * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
}

/// Signed distance from point `(px, py)` to rounded rectangle `(x, y, w, h, r)`.
#[inline]
fn sdf_round_rect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let r = r.max(0.0).min(hw).min(hh);
    let qx = (px - (x + hw)).abs() - (hw - r);
    let qy = (py - (y + hh)).abs() - (hh - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    sqrt_f32(ox * ox + oy * oy) + qx.max(qy).min(0.0) - r
}

#[inline]
fn sdf_segment(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 1e-6 { ((px - x1) * dx + (py - y1) * dy) / len2 } else { 0.0 }.clamp(0.0, 1.0);
    let ex = px - (x1 + dx * t);
    let ey = py - (y1 + dy * t);
    sqrt_f32(ex * ex + ey * ey)
}

struct Reader<'a> {
    buf: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Reader { buf, at: 0 }
    }
    fn u8(&mut self) -> Result<u8, Error> {
        let b = *self.buf.get(self.at).ok_or(Error::Short)?;
        self.at += 1;
        Ok(b)
    }
    fn u32(&mut self) -> Result<u32, Error> {
        let s = self.buf.get(self.at..self.at + 4).ok_or(Error::Short)?;
        self.at += 4;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn i32(&mut self) -> Result<i32, Error> {
        Ok(self.u32()? as i32)
    }
    fn f32(&mut self) -> Result<f32, Error> {
        Ok(f32::from_bits(self.u32()?))
    }
    fn slice(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let end = self.at.checked_add(len).ok_or(Error::Short)?;
        let s = self.buf.get(self.at..end).ok_or(Error::Short)?;
        self.at = end;
        Ok(s)
    }
}

enum Asset<'a> {
    Bytes(&'a [u8]),
    Raw { w: usize, h: usize, data: &'a [u8] },
}

/// Renders a binary command stream into a fresh `w × h` RGBA8 image.
pub fn render(w: usize, h: usize, cmd: &[u8]) -> Result<Image, Error> {
    sized(w, h)?;
    let mut data = bytes(w.checked_mul(h).and_then(|n| n.checked_mul(4)).ok_or(Error::TooLarge)?)?;
    let mut r = Reader::new(cmd);

    let asset_count = r.u32()? as usize;
    if asset_count > 1024 {
        return Err(Error::Argument);
    }
    let mut assets: Vec<Asset> = Vec::with_capacity(asset_count);
    for _ in 0..asset_count {
        let kind = r.u8()?;
        if kind == 0 {
            let len = r.u32()? as usize;
            let raw = r.slice(len)?;
            assets.push(Asset::Bytes(raw));
        } else if kind == 1 {
            let aw = r.u32()? as usize;
            let ah = r.u32()? as usize;
            let len = r.u32()? as usize;
            let raw = r.slice(len)?;
            if aw == 0 || ah == 0 || aw.checked_mul(ah).and_then(|n| n.checked_mul(4)) != Some(len) {
                return Err(Error::Argument);
            }
            assets.push(Asset::Raw { w: aw, h: ah, data: raw });
        } else {
            return Err(Error::Argument);
        }
    }

    // Lazily unpacked WOFF buffers keyed by asset index so each font is unpacked at most once.
    let mut unpacked_fonts: Vec<Option<Vec<u8>>> = vec![None; asset_count];

    let op_count = r.u32()? as usize;
    if op_count > 100_000 {
        return Err(Error::Argument);
    }
    for _ in 0..op_count {
        let tag = r.u8()?;
        match tag {
            // 1: fill(color)
            1 => {
                let col = unpack_rgba(r.u32()?);
                if col[3] == 255 {
                    for px in data.chunks_exact_mut(4) {
                        px.copy_from_slice(&col);
                    }
                } else if col[3] > 0 {
                    for px in data.chunks_exact_mut(4) {
                        blend_px(px, col, 1.0);
                    }
                }
            }
            // 2: gradient(from, to, angle, x, y, w, h, r)
            2 => {
                let from = unpack_rgba(r.u32()?);
                let to = unpack_rgba(r.u32()?);
                let angle = r.f32()?;
                let rx = r.f32()?;
                let ry = r.f32()?;
                let rw = r.f32()?;
                let rh = r.f32()?;
                let rr = r.f32()?;
                let rw = if rw <= 0.0 { w as f32 } else { rw };
                let rh = if rh <= 0.0 { h as f32 } else { rh };
                draw_gradient(&mut data, w, h, from, to, angle, rx, ry, rw, rh, rr);
            }
            // 3: rect(x, y, w, h, r, fill, stroke, stroke_w)
            3 => {
                let rx = r.f32()?;
                let ry = r.f32()?;
                let rw = r.f32()?;
                let rh = r.f32()?;
                let rr = r.f32()?;
                let fill = unpack_rgba(r.u32()?);
                let stroke = unpack_rgba(r.u32()?);
                let sw = r.f32()?;
                if rw > 0.0 && rh > 0.0 {
                    draw_rect(&mut data, w, h, rx, ry, rw, rh, rr, fill, stroke, sw);
                }
            }
            // 4: circle(x, y, r, fill, stroke, stroke_w)
            4 => {
                let cx = r.f32()?;
                let cy = r.f32()?;
                let cr = r.f32()?;
                let fill = unpack_rgba(r.u32()?);
                let stroke = unpack_rgba(r.u32()?);
                let sw = r.f32()?;
                if cr > 0.0 {
                    draw_circle(&mut data, w, h, cx, cy, cr, fill, stroke, sw);
                }
            }
            // 5: line(x1, y1, x2, y2, color, width)
            5 => {
                let x1 = r.f32()?;
                let y1 = r.f32()?;
                let x2 = r.f32()?;
                let y2 = r.f32()?;
                let col = unpack_rgba(r.u32()?);
                let lw = r.f32()?.max(0.5);
                draw_line(&mut data, w, h, x1, y1, x2, y2, col, lw);
            }
            // 6: image(asset_idx, x, y, w, h, r, fit, opacity)
            6 => {
                let idx = r.u32()? as usize;
                let ix = r.f32()?;
                let iy = r.f32()?;
                let iw = r.f32()?;
                let ih = r.f32()?;
                let ir = r.f32()?;
                let fit = r.u8()?;
                let opacity = r.f32()?.clamp(0.0, 1.0);
                let asset = assets.get(idx).ok_or(Error::Argument)?;
                if iw > 0.0 && ih > 0.0 && opacity > 0.0 {
                    draw_image(&mut data, w, h, asset, ix, iy, iw, ih, ir, fit, opacity)?;
                }
            }
            // 7: text(font_idx, x, y, size, color, max_w, line_h, max_lines, align, text_len, text)
            7 => {
                let font_idx = r.i32()?;
                let tx = r.f32()?;
                let ty = r.f32()?;
                let size = r.f32()?.clamp(1.0, 2000.0);
                let col = unpack_rgba(r.u32()?);
                let max_w = r.f32()?.max(0.0);
                let line_h = r.f32()?;
                let line_h = if line_h <= 0.0 { 1.2 } else { line_h };
                let max_lines = r.u32()? as usize;
                let align = r.u8()?;
                let text_len = r.u32()? as usize;
                let text_bytes = r.slice(text_len)?;
                let text = core::str::from_utf8(text_bytes).map_err(|_| Error::Argument)?;
                if font_idx >= 0 {
                    let idx = font_idx as usize;
                    let raw = match assets.get(idx) {
                        Some(Asset::Bytes(b)) => *b,
                        _ => return Err(Error::Argument),
                    };
                    if unpacked_fonts[idx].is_none() && raw.get(0..4) == Some(b"wOFF") {
                        unpacked_fonts[idx] = Some(sfnt::unwoff(raw).ok_or(Error::Damaged)?);
                    }
                    let font_bytes = unpacked_fonts[idx].as_deref().unwrap_or(raw);
                    let font = Font::open(font_bytes, 0).map_err(|_| Error::Damaged)?;
                    draw_text_font(&mut data, w, h, &font, text, tx, ty, size, col, max_w, line_h, max_lines, align);
                } else {
                    draw_text_builtin(&mut data, w, h, text, tx, ty, size, col, max_w, line_h, max_lines, align);
                }
            }
            _ => return Err(Error::Argument),
        }
    }

    Ok(Image { w, h, data })
}

#[allow(clippy::too_many_arguments)]
fn draw_gradient(
    data: &mut [u8],
    cw: usize,
    ch: usize,
    from: [u8; 4],
    to: [u8; 4],
    angle: f32,
    rx: f32,
    ry: f32,
    rw: f32,
    rh: f32,
    rr: f32,
) {
    // CSS linear-gradient angle convention: 0° = bottom→top, 90° = left→right, 135° = top-left→bottom-right, 180° = top→bottom.
    let (sin_a, cos_a) = sin_cos_deg(angle);
    let (dir_x, dir_y) = (sin_a, -cos_a);
    let corners = [(rx, ry), (rx + rw, ry), (rx, ry + rh), (rx + rw, ry + rh)];
    let mut t_min = f32::MAX;
    let mut t_max = f32::MIN;
    for (cx, cy) in corners {
        let p = cx * dir_x + cy * dir_y;
        if p < t_min {
            t_min = p;
        }
        if p > t_max {
            t_max = p;
        }
    }
    let span = (t_max - t_min).max(1e-5);
    let x0 = (floor_f32(rx) as i32).max(0) as usize;
    let y0 = (floor_f32(ry) as i32).max(0) as usize;
    let x1 = (ceil_f32(rx + rw) as i32).clamp(0, cw as i32) as usize;
    let y1 = (ceil_f32(ry + rh) as i32).clamp(0, ch as i32) as usize;
    let masked = rr > 0.0 || rx > 0.0 || ry > 0.0 || rw < cw as f32 || rh < ch as f32;
    let opaque = from[3] == 255 && to[3] == 255;

    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        let row = py * cw * 4;
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let cov = if masked { (0.5 - sdf_round_rect(fx, fy, rx, ry, rw, rh, rr)).clamp(0.0, 1.0) } else { 1.0 };
            if cov <= 0.0 {
                continue;
            }
            let t = ((fx * dir_x + fy * dir_y) - t_min) / span;
            let t = t.clamp(0.0, 1.0);
            let col = [
                (from[0] as f32 + (to[0] as f32 - from[0] as f32) * t + 0.5) as u8,
                (from[1] as f32 + (to[1] as f32 - from[1] as f32) * t + 0.5) as u8,
                (from[2] as f32 + (to[2] as f32 - from[2] as f32) * t + 0.5) as u8,
                (from[3] as f32 + (to[3] as f32 - from[3] as f32) * t + 0.5) as u8,
            ];
            let at = row + px * 4;
            if opaque && cov >= 0.999 {
                data[at..at + 4].copy_from_slice(&col);
            } else {
                blend_px(&mut data[at..at + 4], col, cov);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rect(
    data: &mut [u8],
    cw: usize,
    ch: usize,
    rx: f32,
    ry: f32,
    rw: f32,
    rh: f32,
    rr: f32,
    fill: [u8; 4],
    stroke: [u8; 4],
    sw: f32,
) {
    let has_fill = fill[3] > 0;
    let has_stroke = stroke[3] > 0 && sw > 0.0;
    if !has_fill && !has_stroke {
        return;
    }
    let pad = 2.0;
    let x0 = (floor_f32(rx - pad) as i32).max(0) as usize;
    let y0 = (floor_f32(ry - pad) as i32).max(0) as usize;
    let x1 = (ceil_f32(rx + rw + pad) as i32).clamp(0, cw as i32) as usize;
    let y1 = (ceil_f32(ry + rh + pad) as i32).clamp(0, ch as i32) as usize;
    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        let row = py * cw * 4;
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let d = sdf_round_rect(fx, fy, rx, ry, rw, rh, rr);
            if d > 1.0 {
                continue;
            }
            let at = row + px * 4;
            if has_fill {
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    blend_px(&mut data[at..at + 4], fill, cov);
                }
            }
            if has_stroke {
                let ds = (d + sw * 0.5).abs() - sw * 0.5;
                let cov = (0.5 - ds).clamp(0.0, 1.0);
                if cov > 0.0 {
                    blend_px(&mut data[at..at + 4], stroke, cov);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_circle(
    data: &mut [u8],
    cw: usize,
    ch: usize,
    cx: f32,
    cy: f32,
    cr: f32,
    fill: [u8; 4],
    stroke: [u8; 4],
    sw: f32,
) {
    let has_fill = fill[3] > 0;
    let has_stroke = stroke[3] > 0 && sw > 0.0;
    if !has_fill && !has_stroke {
        return;
    }
    let pad = 2.0;
    let x0 = (floor_f32(cx - cr - pad) as i32).max(0) as usize;
    let y0 = (floor_f32(cy - cr - pad) as i32).max(0) as usize;
    let x1 = (ceil_f32(cx + cr + pad) as i32).clamp(0, cw as i32) as usize;
    let y1 = (ceil_f32(cy + cr + pad) as i32).clamp(0, ch as i32) as usize;
    for py in y0..y1 {
        let dy = (py as f32 + 0.5) - cy;
        let row = py * cw * 4;
        for px in x0..x1 {
            let dx = (px as f32 + 0.5) - cx;
            let d = sqrt_f32(dx * dx + dy * dy) - cr;
            if d > 1.0 {
                continue;
            }
            let at = row + px * 4;
            if has_fill {
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    blend_px(&mut data[at..at + 4], fill, cov);
                }
            }
            if has_stroke {
                let ds = (d + sw * 0.5).abs() - sw * 0.5;
                let cov = (0.5 - ds).clamp(0.0, 1.0);
                if cov > 0.0 {
                    blend_px(&mut data[at..at + 4], stroke, cov);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_line(data: &mut [u8], cw: usize, ch: usize, x1: f32, y1: f32, x2: f32, y2: f32, col: [u8; 4], lw: f32) {
    if col[3] == 0 {
        return;
    }
    let half = lw * 0.5;
    let pad = half + 1.5;
    let min_x = (floor_f32(x1.min(x2) - pad) as i32).max(0) as usize;
    let min_y = (floor_f32(y1.min(y2) - pad) as i32).max(0) as usize;
    let max_x = (ceil_f32(x1.max(x2) + pad) as i32).clamp(0, cw as i32) as usize;
    let max_y = (ceil_f32(y1.max(y2) + pad) as i32).clamp(0, ch as i32) as usize;
    for py in min_y..max_y {
        let fy = py as f32 + 0.5;
        let row = py * cw * 4;
        for px in min_x..max_x {
            let fx = px as f32 + 0.5;
            let d = sdf_segment(fx, fy, x1, y1, x2, y2) - half;
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_px(&mut data[row + px * 4..row + px * 4 + 4], col, cov);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_image(
    data: &mut [u8],
    cw: usize,
    ch: usize,
    asset: &Asset,
    dx: f32,
    dy: f32,
    dw: f32,
    dh: f32,
    rr: f32,
    fit: u8,
    opacity: f32,
) -> Result<(), Error> {
    let src: Image = match asset {
        Asset::Bytes(b) => decode(b)?.to_depth(false)?,
        Asset::Raw { w, h, data } => Image { w: *w, h: *h, data: data.to_vec() },
    };
    let tw = (dw + 0.5).max(1.0) as usize;
    let th = (dh + 0.5).max(1.0) as usize;
    // Compute scaled image according to fit: 0 = cover, 1 = contain, 2 = stretch.
    let (placed, ox, oy) = match fit {
        1 => {
            // contain: preserve aspect inside tw × th, centered.
            let s = (tw as f32 / src.w as f32).min(th as f32 / src.h as f32);
            let rw = ((src.w as f32 * s) + 0.5).max(1.0) as usize;
            let rh = ((src.h as f32 * s) + 0.5).max(1.0) as usize;
            let resized = if rw == src.w && rh == src.h { src } else { ops::resize(&src, rw, rh)? };
            (resized, (tw as f32 - rw as f32) * 0.5, (th as f32 - rh as f32) * 0.5)
        }
        2 => {
            // stretch
            let resized = if tw == src.w && th == src.h { src } else { ops::resize(&src, tw, th)? };
            (resized, 0.0, 0.0)
        }
        _ => {
            // cover: fill tw × th completely and center-crop excess.
            let s = (tw as f32 / src.w as f32).max(th as f32 / src.h as f32);
            let rw = ((src.w as f32 * s) + 0.5).max(tw as f32) as usize;
            let rh = ((src.h as f32 * s) + 0.5).max(th as f32) as usize;
            let resized = if rw == src.w && rh == src.h { src } else { ops::resize(&src, rw, rh)? };
            let cx = (rw.saturating_sub(tw)) / 2;
            let cy = (rh.saturating_sub(th)) / 2;
            let cropped = if rw == tw && rh == th { resized } else { ops::crop(&resized, cx, cy, tw, th)? };
            (cropped, 0.0, 0.0)
        }
    };
    let x0 = (floor_f32(dx) as i32).max(0) as usize;
    let y0 = (floor_f32(dy) as i32).max(0) as usize;
    let x1 = (ceil_f32(dx + dw) as i32).clamp(0, cw as i32) as usize;
    let y1 = (ceil_f32(dy + dh) as i32).clamp(0, ch as i32) as usize;
    for py in y0..y1 {
        let fy = py as f32 + 0.5;
        let sy = (floor_f32(fy - (dy + oy)) as i32) as isize;
        if sy < 0 || sy >= placed.h as isize {
            continue;
        }
        let srow = sy as usize * placed.w * 4;
        let drow = py * cw * 4;
        for px in x0..x1 {
            let fx = px as f32 + 0.5;
            let sx = (floor_f32(fx - (dx + ox)) as i32) as isize;
            if sx < 0 || sx >= placed.w as isize {
                continue;
            }
            let mask = if rr > 0.0 { (0.5 - sdf_round_rect(fx, fy, dx, dy, dw, dh, rr)).clamp(0.0, 1.0) } else { 1.0 };
            let cov = mask * opacity;
            if cov <= 0.0 {
                continue;
            }
            let sat = srow + sx as usize * 4;
            let spx = [placed.data[sat], placed.data[sat + 1], placed.data[sat + 2], placed.data[sat + 3]];
            blend_px(&mut data[drow + px * 4..drow + px * 4 + 4], spx, cov);
        }
    }
    Ok(())
}

// --- TrueType / OpenType / WOFF Text Wrapping + Anti-Aliased Scanline Rasterizer ---

#[derive(Clone, Copy)]
struct Edge {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    dir: i32,
}

fn push_edge(edges: &mut Vec<Edge>, x0: f32, y0: f32, x1: f32, y1: f32) {
    if (y1 - y0).abs() < 1e-6 {
        return;
    }
    if y0 < y1 {
        edges.push(Edge { x0, y0, x1, y1, dir: 1 });
    } else {
        edges.push(Edge { x0: x1, y0: y1, x1: x0, y1: y0, dir: -1 });
    }
}

#[allow(clippy::too_many_arguments)]
fn flatten_cubic(
    edges: &mut Vec<Edge>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    x3: f32,
    y3: f32,
    depth: u8,
) {
    // Distance of control points from chord (x0,y0)-(x3,y3) via cross-product flatness test.
    let dx = x3 - x0;
    let dy = y3 - y0;
    let d1 = ((x1 - x3) * dy - (y1 - y3) * dx).abs();
    let d2 = ((x2 - x3) * dy - (y2 - y3) * dx).abs();
    let tol = 0.18;
    if depth >= 6 || (d1 + d2) * (d1 + d2) <= tol * tol * (dx * dx + dy * dy + 1e-4) {
        push_edge(edges, x0, y0, x3, y3);
        return;
    }
    let x01 = (x0 + x1) * 0.5;
    let y01 = (y0 + y1) * 0.5;
    let x12 = (x1 + x2) * 0.5;
    let y12 = (y1 + y2) * 0.5;
    let x23 = (x2 + x3) * 0.5;
    let y23 = (y2 + y3) * 0.5;
    let x012 = (x01 + x12) * 0.5;
    let y012 = (y01 + y12) * 0.5;
    let x123 = (x12 + x23) * 0.5;
    let y123 = (y12 + y23) * 0.5;
    let xm = (x012 + x123) * 0.5;
    let ym = (y012 + y123) * 0.5;
    flatten_cubic(edges, x0, y0, x01, y01, x012, y012, xm, ym, depth + 1);
    flatten_cubic(edges, xm, ym, x123, y123, x23, y23, x3, y3, depth + 1);
}

fn rasterize_edges(data: &mut [u8], cw: usize, ch: usize, edges: &[Edge], col: [u8; 4]) {
    if edges.is_empty() || col[3] == 0 {
        return;
    }
    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    for e in edges {
        min_y = min_y.min(e.y0);
        max_y = max_y.max(e.y1);
        min_x = min_x.min(e.x0.min(e.x1));
        max_x = max_x.max(e.x0.max(e.x1));
    }
    let iy0 = (floor_f32(min_y) as i32).max(0) as usize;
    let iy1 = (ceil_f32(max_y) as i32).clamp(0, ch as i32) as usize;
    let ix0 = (floor_f32(min_x) as i32).max(0) as usize;
    let ix1 = (ceil_f32(max_x) as i32).clamp(0, cw as i32) as usize;
    if iy0 >= iy1 || ix0 >= ix1 {
        return;
    }

    // 4 vertical sub-scanlines × exact horizontal span coverage = crisp 16+ level AA.
    const SUBS: [f32; 4] = [0.125, 0.375, 0.625, 0.875];
    let span_w = ix1 - ix0;
    let mut cov_row: Vec<f32> = vec![0.0; span_w];
    let mut hits: Vec<(f32, i32)> = Vec::new();

    for py in iy0..iy1 {
        for v in cov_row.iter_mut() {
            *v = 0.0;
        }
        for &sub in &SUBS {
            let sy = py as f32 + sub;
            hits.clear();
            for e in edges {
                if sy >= e.y0 && sy < e.y1 {
                    let t = (sy - e.y0) / (e.y1 - e.y0);
                    let x = e.x0 + (e.x1 - e.x0) * t;
                    hits.push((x, e.dir));
                }
            }
            if hits.len() < 2 {
                continue;
            }
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0i32;
            for pair in hits.windows(2) {
                winding += pair[0].1;
                if winding != 0 {
                    let xa = pair[0].0.clamp(ix0 as f32, ix1 as f32);
                    let xb = pair[1].0.clamp(ix0 as f32, ix1 as f32);
                    if xb <= xa {
                        continue;
                    }
                    let px_start = floor_f32(xa) as usize;
                    let px_end = (ceil_f32(xb) as usize).min(ix1);
                    for px in px_start..px_end {
                        let lo = xa.max(px as f32);
                        let hi = xb.min((px + 1) as f32);
                        if hi > lo {
                            cov_row[px - ix0] += (hi - lo) * 0.25;
                        }
                    }
                }
            }
        }
        let row = py * cw * 4;
        for (i, &cov) in cov_row.iter().enumerate() {
            if cov > 0.001 {
                let at = row + (ix0 + i) * 4;
                blend_px(&mut data[at..at + 4], col, cov);
            }
        }
    }
}

fn measure_font(font: &Font, text: &str, scale: f32) -> f32 {
    let placed = face::shape(font, text, true, true);
    placed.iter().map(|g| g.advance as f32).sum::<f32>() * scale
}

fn wrap_lines<F: Fn(&str) -> f32>(text: &str, max_w: f32, max_lines: usize, ellipsis: &str, measure: F) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut truncated = false;

    for para in text.split('\n') {
        if max_w <= 0.0 {
            lines.push(String::from(para));
            continue;
        }
        let mut cur = String::new();
        for word in para.split_whitespace() {
            let cand = if cur.is_empty() {
                String::from(word)
            } else {
                let mut s = cur.clone();
                s.push(' ');
                s.push_str(word);
                s
            };
            if measure(&cand) <= max_w {
                cur = cand;
            } else {
                if !cur.is_empty() {
                    lines.push(cur);
                    cur = String::new();
                }
                if measure(word) <= max_w {
                    cur.push_str(word);
                } else {
                    // Single word wider than max_w: break by character.
                    for ch in word.chars() {
                        let mut next = cur.clone();
                        next.push(ch);
                        if !cur.is_empty() && measure(&next) > max_w {
                            lines.push(cur);
                            cur = String::new();
                        }
                        cur.push(ch);
                    }
                }
            }
        }
        lines.push(cur);
    }

    if max_lines > 0 && lines.len() > max_lines {
        lines.truncate(max_lines);
        truncated = true;
    }
    if truncated && max_w > 0.0 {
        if let Some(last) = lines.last_mut() {
            while !last.is_empty() {
                let mut cand = last.trim_end().to_string();
                cand.push_str(ellipsis);
                if measure(&cand) <= max_w {
                    *last = cand;
                    break;
                }
                last.pop();
            }
            if last.is_empty() {
                *last = String::from(ellipsis);
            }
        }
    }
    lines
}

#[allow(clippy::too_many_arguments)]
fn draw_text_font(
    data: &mut [u8],
    cw: usize,
    ch: usize,
    font: &Font,
    text: &str,
    tx: f32,
    ty: f32,
    size: f32,
    col: [u8; 4],
    max_w: f32,
    line_h: f32,
    max_lines: usize,
    align: u8,
) {
    if text.is_empty() || col[3] == 0 || font.units == 0 {
        return;
    }
    let scale = size / font.units as f32;
    let ellipsis = if font.glyph('\u{2026}' as u32) != 0 { "\u{2026}" } else { "..." };
    let lines = wrap_lines(text, max_w, max_lines, ellipsis, |s| measure_font(font, s, scale));
    let step_y = size * line_h;
    let mut edges: Vec<Edge> = Vec::new();

    for (li, line) in lines.iter().enumerate() {
        let placed = face::shape(font, line, true, true);
        let line_w: f32 = placed.iter().map(|g| g.advance as f32).sum::<f32>() * scale;
        let box_w = if max_w > 0.0 { max_w } else { line_w };
        let start_x = match align {
            1 => tx + (box_w - line_w) * 0.5,
            2 => tx + (box_w - line_w),
            _ => tx,
        };
        let baseline_y = ty + li as f32 * step_y;
        let mut pen_x = start_x;
        for g in placed {
            let segs = font.outline(g.id);
            if !segs.is_empty() {
                edges.clear();
                let gx = pen_x + g.dx as f32 * scale;
                let gy = baseline_y - g.dy as f32 * scale;
                let (mut sx, mut sy) = (0.0f32, 0.0f32);
                let (mut cx, mut cy) = (0.0f32, 0.0f32);
                let mut open = false;
                for seg in segs {
                    match seg {
                        Seg::Move(x, y) => {
                            if open {
                                push_edge(&mut edges, cx, cy, sx, sy);
                            }
                            sx = gx + x * scale;
                            sy = gy - y * scale;
                            cx = sx;
                            cy = sy;
                            open = true;
                        }
                        Seg::Line(x, y) => {
                            let nx = gx + x * scale;
                            let ny = gy - y * scale;
                            push_edge(&mut edges, cx, cy, nx, ny);
                            cx = nx;
                            cy = ny;
                        }
                        Seg::Curve(x1, y1, x2, y2, x, y) => {
                            let nx = gx + x * scale;
                            let ny = gy - y * scale;
                            flatten_cubic(
                                &mut edges,
                                cx,
                                cy,
                                gx + x1 * scale,
                                gy - y1 * scale,
                                gx + x2 * scale,
                                gy - y2 * scale,
                                nx,
                                ny,
                                0,
                            );
                            cx = nx;
                            cy = ny;
                        }
                    }
                }
                if open {
                    push_edge(&mut edges, cx, cy, sx, sy);
                }
                rasterize_edges(data, cw, ch, &edges, col);
            }
            pen_x += g.advance as f32 * scale;
        }
    }
}

// --- Built-in Clean Geometric Stroke Fallback Font (when no TTF/OTF/WOFF asset is passed) ---

#[allow(clippy::too_many_arguments)]
fn draw_text_builtin(
    data: &mut [u8],
    cw: usize,
    ch: usize,
    text: &str,
    tx: f32,
    ty: f32,
    size: f32,
    col: [u8; 4],
    max_w: f32,
    line_h: f32,
    max_lines: usize,
    align: u8,
) {
    if text.is_empty() || col[3] == 0 {
        return;
    }
    let adv = size * 0.62;
    let lines = wrap_lines(text, max_w, max_lines, "...", |s| s.chars().count() as f32 * adv);
    let step_y = size * line_h;
    let stroke_w = (size * 0.095).max(1.25);

    for (li, line) in lines.iter().enumerate() {
        let line_w = line.chars().count() as f32 * adv;
        let box_w = if max_w > 0.0 { max_w } else { line_w };
        let start_x = match align {
            1 => tx + (box_w - line_w) * 0.5,
            2 => tx + (box_w - line_w),
            _ => tx,
        };
        let baseline_y = ty + li as f32 * step_y;
        for (ci, ch_raw) in line.chars().enumerate() {
            let gx = start_x + ci as f32 * adv;
            let gy = baseline_y - size * 0.78;
            let gw = size * 0.46;
            let gh = size * 0.78;
            for &(a, b, c, d) in builtin_strokes(ch_raw.to_ascii_uppercase()) {
                draw_line(data, cw, ch, gx + a * gw, gy + b * gh, gx + c * gw, gy + d * gh, col, stroke_w);
            }
        }
    }
}

/// Compact geometric stroke segments in normalized `[0, 1] × [0, 1]` cell coordinates for ASCII fallback.
fn builtin_strokes(c: char) -> &'static [(f32, f32, f32, f32)] {
    match c {
        'A' => &[(0.0, 1.0, 0.5, 0.0), (0.5, 0.0, 1.0, 1.0), (0.18, 0.65, 0.82, 0.65)],
        'B' => &[
            (0.0, 0.0, 0.0, 1.0),
            (0.0, 0.0, 0.75, 0.0),
            (0.75, 0.0, 0.95, 0.22),
            (0.95, 0.22, 0.75, 0.48),
            (0.0, 0.48, 0.8, 0.48),
            (0.8, 0.48, 1.0, 0.72),
            (1.0, 0.72, 0.78, 1.0),
            (0.78, 1.0, 0.0, 1.0),
        ],
        'C' => &[
            (1.0, 0.2, 0.75, 0.0),
            (0.75, 0.0, 0.25, 0.0),
            (0.25, 0.0, 0.0, 0.25),
            (0.0, 0.25, 0.0, 0.75),
            (0.0, 0.75, 0.25, 1.0),
            (0.25, 1.0, 0.75, 1.0),
            (0.75, 1.0, 1.0, 0.8),
        ],
        'D' => &[
            (0.0, 0.0, 0.0, 1.0),
            (0.0, 0.0, 0.65, 0.0),
            (0.65, 0.0, 1.0, 0.3),
            (1.0, 0.3, 1.0, 0.7),
            (1.0, 0.7, 0.65, 1.0),
            (0.65, 1.0, 0.0, 1.0),
        ],
        'E' => &[(0.0, 0.0, 0.0, 1.0), (0.0, 0.0, 0.95, 0.0), (0.0, 0.5, 0.75, 0.5), (0.0, 1.0, 0.95, 1.0)],
        'F' => &[(0.0, 0.0, 0.0, 1.0), (0.0, 0.0, 0.95, 0.0), (0.0, 0.5, 0.75, 0.5)],
        'G' => &[
            (1.0, 0.2, 0.75, 0.0),
            (0.75, 0.0, 0.25, 0.0),
            (0.25, 0.0, 0.0, 0.25),
            (0.0, 0.25, 0.0, 0.75),
            (0.0, 0.75, 0.25, 1.0),
            (0.25, 1.0, 0.8, 1.0),
            (0.8, 1.0, 1.0, 0.8),
            (1.0, 0.8, 1.0, 0.52),
            (1.0, 0.52, 0.55, 0.52),
        ],
        'H' => &[(0.0, 0.0, 0.0, 1.0), (1.0, 0.0, 1.0, 1.0), (0.0, 0.5, 1.0, 0.5)],
        'I' => &[(0.2, 0.0, 0.8, 0.0), (0.5, 0.0, 0.5, 1.0), (0.2, 1.0, 0.8, 1.0)],
        'J' => &[(0.8, 0.0, 0.8, 0.75), (0.8, 0.75, 0.55, 1.0), (0.55, 1.0, 0.25, 1.0), (0.25, 1.0, 0.0, 0.78)],
        'K' => &[(0.0, 0.0, 0.0, 1.0), (0.95, 0.0, 0.0, 0.55), (0.25, 0.42, 1.0, 1.0)],
        'L' => &[(0.0, 0.0, 0.0, 1.0), (0.0, 1.0, 0.95, 1.0)],
        'M' => &[(0.0, 1.0, 0.0, 0.0), (0.0, 0.0, 0.5, 0.6), (0.5, 0.6, 1.0, 0.0), (1.0, 0.0, 1.0, 1.0)],
        'N' => &[(0.0, 1.0, 0.0, 0.0), (0.0, 0.0, 1.0, 1.0), (1.0, 1.0, 1.0, 0.0)],
        'O' | '0' => &[
            (0.25, 0.0, 0.75, 0.0),
            (0.75, 0.0, 1.0, 0.25),
            (1.0, 0.25, 1.0, 0.75),
            (1.0, 0.75, 0.75, 1.0),
            (0.75, 1.0, 0.25, 1.0),
            (0.25, 1.0, 0.0, 0.75),
            (0.0, 0.75, 0.0, 0.25),
            (0.0, 0.25, 0.25, 0.0),
        ],
        'P' => &[
            (0.0, 1.0, 0.0, 0.0),
            (0.0, 0.0, 0.75, 0.0),
            (0.75, 0.0, 1.0, 0.22),
            (1.0, 0.22, 0.75, 0.52),
            (0.75, 0.52, 0.0, 0.52),
        ],
        'Q' => &[
            (0.25, 0.0, 0.75, 0.0),
            (0.75, 0.0, 1.0, 0.25),
            (1.0, 0.25, 1.0, 0.75),
            (1.0, 0.75, 0.75, 1.0),
            (0.75, 1.0, 0.25, 1.0),
            (0.25, 1.0, 0.0, 0.75),
            (0.0, 0.75, 0.0, 0.25),
            (0.0, 0.25, 0.25, 0.0),
            (0.65, 0.7, 1.05, 1.05),
        ],
        'R' => &[
            (0.0, 1.0, 0.0, 0.0),
            (0.0, 0.0, 0.75, 0.0),
            (0.75, 0.0, 1.0, 0.22),
            (1.0, 0.22, 0.75, 0.52),
            (0.75, 0.52, 0.0, 0.52),
            (0.55, 0.52, 1.0, 1.0),
        ],
        'S' => &[
            (0.95, 0.18, 0.7, 0.0),
            (0.7, 0.0, 0.25, 0.0),
            (0.25, 0.0, 0.0, 0.2),
            (0.0, 0.2, 0.2, 0.45),
            (0.2, 0.45, 0.8, 0.55),
            (0.8, 0.55, 1.0, 0.78),
            (1.0, 0.78, 0.75, 1.0),
            (0.75, 1.0, 0.25, 1.0),
            (0.25, 1.0, 0.0, 0.82),
        ],
        'T' => &[(0.0, 0.0, 1.0, 0.0), (0.5, 0.0, 0.5, 1.0)],
        'U' => &[
            (0.0, 0.0, 0.0, 0.75),
            (0.0, 0.75, 0.25, 1.0),
            (0.25, 1.0, 0.75, 1.0),
            (0.75, 1.0, 1.0, 0.75),
            (1.0, 0.75, 1.0, 0.0),
        ],
        'V' => &[(0.0, 0.0, 0.5, 1.0), (0.5, 1.0, 1.0, 0.0)],
        'W' => &[(0.0, 0.0, 0.22, 1.0), (0.22, 1.0, 0.5, 0.42), (0.5, 0.42, 0.78, 1.0), (0.78, 1.0, 1.0, 0.0)],
        'X' => &[(0.0, 0.0, 1.0, 1.0), (1.0, 0.0, 0.0, 1.0)],
        'Y' => &[(0.0, 0.0, 0.5, 0.5), (1.0, 0.0, 0.5, 0.5), (0.5, 0.5, 0.5, 1.0)],
        'Z' => &[(0.0, 0.0, 1.0, 0.0), (1.0, 0.0, 0.0, 1.0), (0.0, 1.0, 1.0, 1.0)],
        '1' => &[(0.2, 0.22, 0.55, 0.0), (0.55, 0.0, 0.55, 1.0), (0.18, 1.0, 0.9, 1.0)],
        '2' => &[
            (0.05, 0.22, 0.3, 0.0),
            (0.3, 0.0, 0.75, 0.0),
            (0.75, 0.0, 0.98, 0.22),
            (0.98, 0.22, 0.0, 1.0),
            (0.0, 1.0, 1.0, 1.0),
        ],
        '3' => &[
            (0.05, 0.15, 0.3, 0.0),
            (0.3, 0.0, 0.78, 0.0),
            (0.78, 0.0, 0.98, 0.22),
            (0.98, 0.22, 0.72, 0.48),
            (0.4, 0.48, 0.72, 0.48),
            (0.72, 0.48, 1.0, 0.74),
            (1.0, 0.74, 0.75, 1.0),
            (0.75, 1.0, 0.25, 1.0),
            (0.25, 1.0, 0.0, 0.85),
        ],
        '4' => &[(0.78, 1.0, 0.78, 0.0), (0.78, 0.0, 0.0, 0.68), (0.0, 0.68, 1.0, 0.68)],
        '5' => &[
            (0.95, 0.0, 0.08, 0.0),
            (0.08, 0.0, 0.05, 0.45),
            (0.05, 0.45, 0.75, 0.45),
            (0.75, 0.45, 1.0, 0.7),
            (1.0, 0.7, 0.75, 1.0),
            (0.75, 1.0, 0.25, 1.0),
            (0.25, 1.0, 0.0, 0.85),
        ],
        '6' => &[
            (0.88, 0.12, 0.65, 0.0),
            (0.65, 0.0, 0.25, 0.0),
            (0.25, 0.0, 0.0, 0.3),
            (0.0, 0.3, 0.0, 0.78),
            (0.0, 0.78, 0.25, 1.0),
            (0.25, 1.0, 0.75, 1.0),
            (0.75, 1.0, 1.0, 0.75),
            (1.0, 0.75, 0.75, 0.48),
            (0.75, 0.48, 0.0, 0.48),
        ],
        '7' => &[(0.0, 0.0, 1.0, 0.0), (1.0, 0.0, 0.35, 1.0)],
        '8' => &[
            (0.25, 0.0, 0.75, 0.0),
            (0.75, 0.0, 0.95, 0.22),
            (0.95, 0.22, 0.75, 0.48),
            (0.75, 0.48, 0.25, 0.48),
            (0.25, 0.48, 0.05, 0.22),
            (0.05, 0.22, 0.25, 0.0),
            (0.25, 0.48, 0.0, 0.74),
            (0.0, 0.74, 0.25, 1.0),
            (0.25, 1.0, 0.75, 1.0),
            (0.75, 1.0, 1.0, 0.74),
            (1.0, 0.74, 0.75, 0.48),
        ],
        '9' => &[
            (0.12, 0.88, 0.35, 1.0),
            (0.35, 1.0, 0.75, 1.0),
            (0.75, 1.0, 1.0, 0.7),
            (1.0, 0.7, 1.0, 0.22),
            (1.0, 0.22, 0.75, 0.0),
            (0.75, 0.0, 0.25, 0.0),
            (0.25, 0.0, 0.0, 0.25),
            (0.0, 0.25, 0.25, 0.52),
            (0.25, 0.52, 1.0, 0.52),
        ],
        '-' => &[(0.15, 0.52, 0.85, 0.52)],
        '_' => &[(0.0, 1.0, 1.0, 1.0)],
        '.' => &[(0.45, 0.92, 0.55, 0.92)],
        ',' => &[(0.5, 0.88, 0.35, 1.08)],
        ':' => &[(0.45, 0.32, 0.55, 0.32), (0.45, 0.82, 0.55, 0.82)],
        '!' => &[(0.5, 0.0, 0.5, 0.68), (0.48, 0.92, 0.52, 0.92)],
        '?' => &[
            (0.12, 0.22, 0.35, 0.0),
            (0.35, 0.0, 0.78, 0.0),
            (0.78, 0.0, 0.95, 0.22),
            (0.95, 0.22, 0.5, 0.55),
            (0.5, 0.55, 0.5, 0.72),
            (0.48, 0.92, 0.52, 0.92),
        ],
        '/' => &[(0.1, 1.0, 0.9, 0.0)],
        '(' => &[(0.7, 0.0, 0.35, 0.28), (0.35, 0.28, 0.35, 0.72), (0.35, 0.72, 0.7, 1.0)],
        ')' => &[(0.3, 0.0, 0.65, 0.28), (0.65, 0.28, 0.65, 0.72), (0.65, 0.72, 0.3, 1.0)],
        '+' => &[(0.1, 0.5, 0.9, 0.5), (0.5, 0.15, 0.5, 0.85)],
        '=' => &[(0.1, 0.36, 0.9, 0.36), (0.1, 0.66, 0.9, 0.66)],
        _ => &[],
    }
}
