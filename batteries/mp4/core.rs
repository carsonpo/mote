//! MP4 and QuickTime files (ISO base media): reading a file's index of
//! samples, and writing a new file around samples that are already encoded.
//! Nothing here looks inside a sample; the browser's codecs do that.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Error {
    Damaged = 1,
    Short = 2,
    Memory = 3,
    /// No video or audio track.
    Empty = 4,
    /// Over 4 GiB, which needs 64-bit offsets that are not written.
    TooLarge = 5,
}

fn be(d: &[u8], at: usize, n: usize) -> Result<u64, Error> {
    let b = d.get(at..).and_then(|d| d.get(..n)).ok_or(Error::Short)?;
    Ok(b.iter().fold(0u64, |v, &x| v << 8 | x as u64))
}

fn be32(d: &[u8], at: usize) -> Result<usize, Error> {
    be(d, at, 4).map(|v| v as usize)
}

/// The boxes in `d`: each one's type and body. A box that runs past the end
/// stops the walk (QuickTime leaves odd bytes after some lists).
fn boxes(d: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 8 <= d.len() {
        let mut size = u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]) as u64;
        let mut head = 8;
        if size == 1 {
            let Ok(s) = be(d, at + 8, 8) else { break };
            size = s;
            head = 16;
        } else if size == 0 {
            size = (d.len() - at) as u64;
        }
        if size < head || size > (d.len() - at) as u64 {
            break;
        }
        out.push((&d[at + 4..at + 8], &d[at + head as usize..at + size as usize]));
        at += size as usize;
    }
    out
}

fn find<'a>(d: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(d).into_iter().find(|b| b.0 == kind).map(|b| b.1)
}

fn need<'a>(d: &'a [u8], kind: &[u8; 4]) -> Result<&'a [u8], Error> {
    find(d, kind).ok_or(Error::Damaged)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    /// Where its bytes are in the file.
    pub offset: u64,
    pub size: u32,
    /// When it is decoded, in the track's timescale.
    pub dts: u64,
    pub duration: u32,
    /// How much later than `dts` it is shown.
    pub shift: i32,
    /// Decodable without the samples before it.
    pub key: bool,
}

#[derive(Debug)]
pub struct Track {
    pub video: bool,
    /// Ticks per second for this track's times.
    pub timescale: u32,
    /// Width and height in pixels; for audio, the sample rate and the channels.
    pub size: (u32, u32),
    /// Degrees clockwise the picture is to be turned when shown.
    pub rotation: u32,
    /// The media time that is the start of the presentation.
    pub start: i64,
    /// As WebCodecs names it: `avc1.64001f`, `mp4a.40.2`. A kind this cannot
    /// name is given by its four letters.
    pub codec: String,
    /// What the decoder is configured with: the body of `avcC` or `hvcC`, or
    /// AAC's AudioSpecificConfig.
    pub config: Vec<u8>,
    /// In decode order. Audio that is not AAC lists none.
    pub samples: Vec<Sample>,
}

fn dec(s: &mut String, v: u32, width: usize) {
    let mut b = [b'0'; 10];
    let mut n = v;
    let mut i = 10;
    loop {
        i -= 1;
        b[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 && 10 - i >= width {
            break;
        }
    }
    b[i..].iter().for_each(|&c| s.push(c as char));
}

fn hex(s: &mut String, v: u32, width: usize, upper: bool) {
    let digits: &[u8; 16] = if upper { b"0123456789ABCDEF" } else { b"0123456789abcdef" };
    let n = ((32 - v.leading_zeros() as usize).div_ceil(4)).max(width).max(1);
    for i in (0..n).rev() {
        s.push(digits[(v >> (4 * i)) as usize & 15] as char);
    }
}

fn name(fourcc: &[u8]) -> String {
    fourcc.iter().map(|&c| if c.is_ascii_graphic() { c as char } else { '_' }).collect()
}

/// The codec's name and the decoder's configuration, from a video sample
/// entry's own boxes.
fn video_codec(fourcc: &[u8], kids: &[u8]) -> (String, Vec<u8>) {
    let mut s = name(fourcc);
    match fourcc {
        b"avc1" | b"avc3" => {
            if let Some(c) = find(kids, b"avcC").filter(|c| c.len() >= 4) {
                s.push('.');
                c[1..4].iter().for_each(|&b| hex(&mut s, b as u32, 2, false));
                return (s, c.to_vec());
            }
        }
        b"hvc1" | b"hev1" => {
            if let Some(c) = find(kids, b"hvcC").filter(|c| c.len() >= 13) {
                s.push('.');
                s.push_str(["", "A", "B", "C"][(c[1] >> 6) as usize]);
                dec(&mut s, (c[1] & 31) as u32, 1);
                s.push('.');
                hex(&mut s, u32::from_be_bytes([c[2], c[3], c[4], c[5]]).reverse_bits(), 1, true);
                s.push('.');
                s.push(if c[1] & 32 != 0 { 'H' } else { 'L' });
                dec(&mut s, c[12] as u32, 1);
                let flags = &c[6..12];
                let used = flags.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
                for &b in &flags[..used] {
                    s.push('.');
                    hex(&mut s, b as u32, 1, true);
                }
                return (s, c.to_vec());
            }
        }
        b"av01" => {
            if let Some(c) = find(kids, b"av1C").filter(|c| c.len() >= 4) {
                let profile = (c[1] >> 5) as u32;
                s.push('.');
                dec(&mut s, profile, 1);
                s.push('.');
                dec(&mut s, (c[1] & 31) as u32, 2);
                s.push(if c[2] & 128 != 0 { 'H' } else { 'M' });
                s.push('.');
                let depth = match (c[2] & 64 != 0, c[2] & 32 != 0 && profile == 2) {
                    (false, _) => 8,
                    (true, false) => 10,
                    (true, true) => 12,
                };
                dec(&mut s, depth, 2);
                return (s, Vec::new());
            }
        }
        b"vp09" => {
            if let Some(c) = find(kids, b"vpcC").filter(|c| c.len() >= 7) {
                for v in [c[4], c[5], c[6] >> 4] {
                    s.push('.');
                    dec(&mut s, v as u32, 2);
                }
                return (s, Vec::new());
            }
        }
        _ => {}
    }
    (s, Vec::new())
}

/// An MPEG-4 descriptor at `at`: its tag, where its body starts, and its length.
fn descriptor(d: &[u8], mut at: usize) -> Option<(u8, usize, usize)> {
    let tag = *d.get(at)?;
    at += 1;
    let mut len = 0;
    for _ in 0..4 {
        let b = *d.get(at)?;
        at += 1;
        len = len << 7 | (b & 0x7f) as usize;
        if b & 0x80 == 0 {
            break;
        }
    }
    Some((tag, at, len))
}

/// From an `esds` box: what kind of stream it is, and the decoder's
/// configuration (for AAC, the AudioSpecificConfig).
fn esds(d: &[u8]) -> Option<(u8, &[u8])> {
    let (3, mut at, _) = descriptor(d, 4)? else { return None };
    let flags = *d.get(at + 2)?;
    at += 3;
    if flags & 0x80 != 0 {
        at += 2;
    }
    if flags & 0x40 != 0 {
        at += 1 + *d.get(at)? as usize;
    }
    if flags & 0x20 != 0 {
        at += 2;
    }
    let (4, at, _) = descriptor(d, at)? else { return None };
    let kind = *d.get(at)?;
    match descriptor(d, at + 13) {
        Some((5, at, len)) => Some((kind, d.get(at..at + len)?)),
        _ => Some((kind, &[])),
    }
}

const RATES: [u32; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];

fn track(trak: &[u8], movie_scale: u64) -> Result<Option<Track>, Error> {
    let mdia = need(trak, b"mdia")?;
    let video = match need(mdia, b"hdlr")?.get(8..12) {
        Some(b"vide") => true,
        Some(b"soun") => false,
        _ => return Ok(None),
    };
    let mdhd = need(mdia, b"mdhd")?;
    let timescale = be32(mdhd, if mdhd.first() == Some(&1) { 20 } else { 12 })? as u32;
    if timescale == 0 {
        return Err(Error::Damaged);
    }
    let stbl = need(need(mdia, b"minf")?, b"stbl")?;
    let entries = boxes(need(stbl, b"stsd")?.get(8..).ok_or(Error::Short)?);
    let &(fourcc, entry) = entries.first().ok_or(Error::Damaged)?;

    let (size, codec, config);
    if video {
        size = (be(entry, 24, 2)? as u32, be(entry, 26, 2)? as u32);
        (codec, config) = video_codec(fourcc, entry.get(78..).unwrap_or(&[]));
    } else {
        // QuickTime's later versions of the entry are longer before the boxes.
        let version = be(entry, 8, 2)?;
        let kids = entry.get([28, 44, 64][version.min(2) as usize]..).unwrap_or(&[]);
        let mut rate = be(entry, 24, 2)? as u32;
        let mut channels = be(entry, 16, 2)? as u32;
        let es = find(kids, b"esds").or_else(|| find(kids, b"wave").and_then(|w| find(w, b"esds"))).and_then(esds);
        let mut c = name(fourcc);
        let mut cfg = Vec::new();
        match es {
            Some((0x40 | 0x66 | 0x67 | 0x68, asc)) => {
                c = String::from("mp4a.40.");
                let kind = asc.first().map_or(2, |b| b >> 3) as u32;
                dec(&mut c, kind, 1);
                // The stream's own word on its rate and channels is the one to trust.
                if asc.len() >= 2 && kind != 31 {
                    let index = ((asc[0] & 7) << 1 | asc[1] >> 7) as usize;
                    if index < RATES.len() {
                        rate = RATES[index];
                    }
                    match (asc[1] >> 3) & 15 {
                        0 => {}
                        7 => channels = 8,
                        n => channels = n as u32,
                    }
                }
                cfg = asc.to_vec();
            }
            Some((0x69 | 0x6b, _)) => c = String::from("mp3"),
            _ => {}
        }
        size = (rate, channels);
        (codec, config) = (c, cfg);
    }

    // Which way up: the track header's matrix, when it is a quarter turn.
    let tkhd = need(trak, b"tkhd")?;
    let m = if tkhd.first() == Some(&1) { 52 } else { 40 };
    let (a, b) = (be32(tkhd, m)? as i32, be32(tkhd, m + 4)? as i32);
    let rotation = match (a.signum(), b.signum()) {
        (0, 1) => 90,
        (-1, 0) => 180,
        (0, -1) => 270,
        _ => 0,
    };

    // The edit list: empty edits delay the start, and the first real one
    // says which media time the presentation starts at.
    let mut start = 0i64;
    if let Some(e) = find(trak, b"edts").and_then(|e| find(e, b"elst")) {
        let wide = e.first() == Some(&1);
        let (step, n) = (if wide { 20 } else { 12 }, be32(e, 4)?);
        let mut delay = 0u64;
        for i in 0..n.min(e.len() / step) {
            let at = 8 + i * step;
            let (len, time) = if wide {
                (be(e, at, 8)?, be(e, at + 8, 8)? as i64)
            } else {
                (be(e, at, 4)?, be(e, at + 4, 4)? as u32 as i32 as i64)
            };
            if time >= 0 {
                start = time - (delay.saturating_mul(timescale as u64) / movie_scale.max(1)) as i64;
                break;
            }
            delay += len;
        }
    }

    let mut samples: Vec<Sample> = Vec::new();
    if video || codec.starts_with("mp4a") {
        // A table, past its version and flags.
        let table = |kind: &[u8; 4]| find(stbl, kind).and_then(|b| b.get(4..));
        let stsz = table(b"stsz").ok_or(Error::Damaged)?;
        let (fixed, n) = (be32(stsz, 0)? as u32, be32(stsz, 4)?);
        if fixed == 0 && stsz.len() / 4 < n.saturating_add(2) {
            return Err(Error::Short);
        }
        if n > 1 << 26 {
            return Err(Error::Damaged);
        }
        samples.try_reserve(n).map_err(|_| Error::Memory)?;
        for i in 0..n {
            let size = if fixed != 0 { fixed } else { be32(stsz, 8 + 4 * i)? as u32 };
            samples.push(Sample { offset: 0, size, dts: 0, duration: 0, shift: 0, key: true });
        }
        // Where: chunks of consecutive samples, each chunk with one offset.
        let (offsets, wide) = match table(b"stco") {
            Some(t) => (t, 4),
            None => (table(b"co64").ok_or(Error::Damaged)?, 8),
        };
        let chunks = be32(offsets, 0)?.min(offsets.len() / wide);
        let stsc = table(b"stsc").ok_or(Error::Damaged)?;
        let runs = be32(stsc, 0)?.min(stsc.len() / 12);
        let (mut run, mut per, mut i) = (0, 0, 0);
        for c in 0..chunks {
            while run < runs && be32(stsc, 4 + 12 * run)? == c + 1 {
                per = be32(stsc, 8 + 12 * run)?;
                run += 1;
            }
            let mut at = be(offsets, 4 + wide * c, wide)?;
            for s in samples.iter_mut().skip(i).take(per) {
                s.offset = at;
                at += s.size as u64;
                i += 1;
            }
        }
        if i < n {
            return Err(Error::Damaged);
        }
        // When: runs of samples with one duration.
        let stts = table(b"stts").ok_or(Error::Damaged)?;
        let (mut i, mut t) = (0, 0u64);
        for r in 0..be32(stts, 0)?.min(stts.len() / 8) {
            let (count, d) = (be32(stts, 4 + 8 * r)?, be32(stts, 8 + 8 * r)? as u32);
            for s in samples.iter_mut().skip(i).take(count) {
                (s.dts, s.duration) = (t, d);
                t += d as u64;
                i += 1;
            }
        }
        if i < n {
            return Err(Error::Damaged);
        }
        if let Some(ctts) = table(b"ctts") {
            let mut i = 0;
            for r in 0..be32(ctts, 0)?.min(ctts.len() / 8) {
                let (count, d) = (be32(ctts, 4 + 8 * r)?, be32(ctts, 8 + 8 * r)? as u32 as i32);
                for s in samples.iter_mut().skip(i).take(count) {
                    s.shift = d;
                    i += 1;
                }
            }
        }
        // Without the list of key samples, every sample is one.
        if let Some(stss) = table(b"stss") {
            samples.iter_mut().for_each(|s| s.key = false);
            for r in 0..be32(stss, 0)?.min(stss.len() / 4) {
                if let Some(s) = be32(stss, 4 + 4 * r)?.checked_sub(1).and_then(|i| samples.get_mut(i)) {
                    s.key = true;
                }
            }
        }
    }
    if video && samples.is_empty() {
        return Ok(None);
    }
    Ok(Some(Track { video, timescale, size, rotation, start, codec, config, samples }))
}

/// The video and audio tracks a `moov` box (its body) describes.
pub fn read(moov: &[u8]) -> Result<Vec<Track>, Error> {
    let scale = match find(moov, b"mvhd") {
        Some(h) => be32(h, if h.first() == Some(&1) { 20 } else { 12 })? as u64,
        None => 1000,
    };
    let mut out = Vec::new();
    for (kind, body) in boxes(moov) {
        if kind == b"trak" {
            out.extend(track(body, scale)?);
        }
    }
    if out.is_empty() {
        return Err(Error::Empty);
    }
    Ok(out)
}

/// `read`, laid flat for the page. All little-endian: a u32 count of tracks,
/// then for each: u32 1 for video or 2 for audio, u32 timescale, u32 width
/// (or sample rate), u32 height (or channels), u32 rotation, f64 start, u32
/// length and the codec's name, u32 length and the configuration, u32 count
/// of samples, and each sample as f64 offset, f64 decode time, u32 size, u32
/// duration, i32 shift, u32 key.
pub fn index(moov: &[u8]) -> Result<Vec<u8>, Error> {
    let tracks = read(moov)?;
    let mut o: Vec<u8> = Vec::new();
    o.extend((tracks.len() as u32).to_le_bytes());
    for t in &tracks {
        for v in [2 - t.video as u32, t.timescale, t.size.0, t.size.1, t.rotation] {
            o.extend(v.to_le_bytes());
        }
        o.extend((t.start as f64).to_le_bytes());
        for b in [t.codec.as_bytes(), &t.config] {
            o.extend((b.len() as u32).to_le_bytes());
            o.extend(b);
        }
        o.extend((t.samples.len() as u32).to_le_bytes());
        o.try_reserve(t.samples.len() * 32).map_err(|_| Error::Memory)?;
        for s in &t.samples {
            o.extend((s.offset as f64).to_le_bytes());
            o.extend((s.dts as f64).to_le_bytes());
            o.extend(s.size.to_le_bytes());
            o.extend(s.duration.to_le_bytes());
            o.extend(s.shift.to_le_bytes());
            o.extend((s.key as u32).to_le_bytes());
        }
    }
    Ok(o)
}

// ---------------------------------------------------------------- writing

/// A track to write: H.264 video (`config` is the body of its `avcC`) or AAC
/// audio (`config` is its AudioSpecificConfig).
pub struct Out<'a> {
    pub video: bool,
    pub timescale: u32,
    /// Width and height; for audio, the sample rate and the channels.
    pub size: (u32, u32),
    /// Ticks of media to skip before the start: an AAC encoder's priming.
    pub start: u32,
    pub config: &'a [u8],
    /// Each sample's size, duration, and whether it is a key sample.
    pub samples: Vec<(u32, u32, bool)>,
}

/// The order samples lie in: (track, how many of its next samples).
pub type Runs = Vec<(u32, u32)>;

/// A box: its length, its type, and what `body` writes.
fn bx(o: &mut Vec<u8>, kind: &[u8; 4], body: impl FnOnce(&mut Vec<u8>)) {
    let at = o.len();
    o.extend([0; 4]);
    o.extend(kind);
    body(o);
    let n = (o.len() - at) as u32;
    o[at..at + 4].copy_from_slice(&n.to_be_bytes());
}

fn put(o: &mut Vec<u8>, vs: &[u32]) {
    vs.iter().for_each(|v| o.extend(v.to_be_bytes()));
}

const MATRIX: [u32; 9] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];
/// The movie's own timescale: milliseconds.
const MOVIE: u64 = 1000;

/// A run of samples from one track, as they lie in the file.
struct Chunk {
    track: usize,
    count: u32,
    offset: u64,
}

fn moov(tracks: &[Out], chunks: &[Chunk], base: u64) -> Vec<u8> {
    let ticks = |t: &Out| t.samples.iter().map(|s| s.1 as u64).sum::<u64>().saturating_sub(t.start as u64);
    let millis = |t: &Out| (ticks(t) * MOVIE).div_ceil(t.timescale.max(1) as u64) as u32;
    let mut o = Vec::new();
    bx(&mut o, b"moov", |o| {
        bx(o, b"mvhd", |o| {
            let longest = tracks.iter().map(millis).max().unwrap_or(0);
            put(o, &[0, 0, 0, MOVIE as u32, longest, 0x10000, 0x0100_0000, 0, 0]);
            put(o, &MATRIX);
            put(o, &[0, 0, 0, 0, 0, 0, tracks.len() as u32 + 1]);
        });
        for (i, t) in tracks.iter().enumerate() {
            bx(o, b"trak", |o| {
                bx(o, b"tkhd", |o| {
                    // Flags: enabled, and part of the movie.
                    put(o, &[3, 0, 0, i as u32 + 1, 0, millis(t), 0, 0, 0]);
                    put(o, &[if t.video { 0 } else { 0x0100_0000 }]);
                    put(o, &MATRIX);
                    let (w, h) = if t.video { t.size } else { (0, 0) };
                    put(o, &[w << 16, h << 16]);
                });
                if t.start != 0 {
                    bx(o, b"edts", |o| bx(o, b"elst", |o| put(o, &[0, 1, millis(t), t.start, 0x10000])));
                }
                bx(o, b"mdia", |o| {
                    // 0x55c4 is the language "und".
                    let all = ticks(t) + t.start as u64;
                    bx(o, b"mdhd", |o| put(o, &[0, 0, 0, t.timescale, all as u32, 0x55c4_0000]));
                    bx(o, b"hdlr", |o| {
                        put(o, &[0, 0]);
                        o.extend(if t.video { b"vide" } else { b"soun" });
                        put(o, &[0, 0, 0]);
                        o.extend(b"Mote\0");
                    });
                    bx(o, b"minf", |o| {
                        if t.video {
                            bx(o, b"vmhd", |o| put(o, &[1, 0, 0]));
                        } else {
                            bx(o, b"smhd", |o| put(o, &[0, 0]));
                        }
                        // The samples are in this file.
                        bx(o, b"dinf", |o| {
                            bx(o, b"dref", |o| {
                                put(o, &[0, 1]);
                                bx(o, b"url ", |o| put(o, &[1]));
                            })
                        });
                        bx(o, b"stbl", |o| tables(o, t, i, chunks, base));
                    });
                });
            });
        }
    });
    o
}

fn tables(o: &mut Vec<u8>, t: &Out, index: usize, chunks: &[Chunk], base: u64) {
    bx(o, b"stsd", |o| {
        put(o, &[0, 1]);
        if t.video {
            bx(o, b"avc1", |o| {
                // Data reference 1; then 72 dots per inch, one frame per
                // sample, no compressor name, 24-bit colour.
                put(o, &[0, 1, 0, 0, 0, 0]);
                o.extend((t.size.0 as u16).to_be_bytes());
                o.extend((t.size.1 as u16).to_be_bytes());
                put(o, &[0x48_0000, 0x48_0000, 0]);
                o.extend([0, 1]);
                o.extend([0; 32]);
                o.extend([0, 24, 0xff, 0xff]);
                bx(o, b"avcC", |o| o.extend(t.config));
            });
        } else {
            bx(o, b"mp4a", |o| {
                put(o, &[0, 1, 0, 0]);
                o.extend((t.size.1 as u16).to_be_bytes());
                o.extend([0, 16, 0, 0, 0, 0]);
                put(o, &[if t.size.0 < 65536 { t.size.0 << 16 } else { 0 }]);
                bx(o, b"esds", |o| {
                    // Three descriptors, one inside the next, each a tag and
                    // a length: the stream, its decoder (0x40: MPEG-4 audio;
                    // 0x15: an audio stream), and the decoder's configuration.
                    let n = t.config.len().min(100) as u8;
                    put(o, &[0]);
                    o.extend([3, n + 23, 0, 0, 0, 4, n + 15, 0x40, 0x15, 0, 0, 0]);
                    put(o, &[0, 0]);
                    o.extend([5, n]);
                    o.extend(&t.config[..n as usize]);
                    o.extend([6, 1, 2]);
                });
            });
        }
    });
    // Runs of samples that last the same.
    bx(o, b"stts", |o| {
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for s in &t.samples {
            match runs.last_mut() {
                Some(r) if r.1 == s.1 => r.0 += 1,
                _ => runs.push((1, s.1)),
            }
        }
        put(o, &[0, runs.len() as u32]);
        runs.iter().for_each(|r| put(o, &[r.0, r.1]));
    });
    if t.samples.iter().any(|s| !s.2) {
        bx(o, b"stss", |o| {
            let keys: Vec<u32> = (1..).zip(&t.samples).filter(|(_, s)| s.2).map(|(i, _)| i).collect();
            put(o, &[0, keys.len() as u32]);
            put(o, &keys);
        });
    }
    let mine: Vec<&Chunk> = chunks.iter().filter(|c| c.track == index).collect();
    bx(o, b"stsc", |o| {
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for (i, c) in (1..).zip(&mine) {
            if runs.last().map(|r| r.1) != Some(c.count) {
                runs.push((i, c.count));
            }
        }
        put(o, &[0, runs.len() as u32]);
        runs.iter().for_each(|r| put(o, &[r.0, r.1, 1]));
    });
    bx(o, b"stsz", |o| {
        put(o, &[0, 0, t.samples.len() as u32]);
        t.samples.iter().for_each(|s| put(o, &[s.0]));
    });
    bx(o, b"stco", |o| {
        put(o, &[0, mine.len() as u32]);
        mine.iter().for_each(|c| put(o, &[(base + c.offset) as u32]));
    });
}

/// Everything in the file before its first sample, and the order the samples
/// follow in: runs of (track, how many of its next samples). The index comes
/// first so that playing can start before the whole file has arrived, and
/// the tracks are interleaved about half a second at a time.
pub fn write(tracks: &[Out]) -> Result<(Vec<u8>, Runs), Error> {
    let mut chunks: Vec<Chunk> = Vec::new();
    let mut next = vec![0usize; tracks.len()];
    let mut time = vec![0u64; tracks.len()];
    let mut offset = 0u64;
    loop {
        // The track that is furthest behind goes next.
        let behind = (0..tracks.len()).filter(|&i| next[i] < tracks[i].samples.len()).min_by(|&i, &j| {
            // time[i] / scale[i] against time[j] / scale[j], without dividing.
            let (a, b) = (time[i] as f64 * tracks[j].timescale as f64, time[j] as f64 * tracks[i].timescale as f64);
            a.partial_cmp(&b).unwrap_or(core::cmp::Ordering::Equal)
        });
        let Some(i) = behind else { break };
        let t = &tracks[i];
        let (mut count, mut ticks, at) = (0, 0u64, offset);
        while next[i] < t.samples.len() && ticks * 2 < t.timescale as u64 {
            let s = t.samples[next[i]];
            offset += s.0 as u64;
            ticks += s.1 as u64;
            next[i] += 1;
            count += 1;
        }
        time[i] += ticks;
        chunks.push(Chunk { track: i, count, offset: at });
    }
    let mut head: Vec<u8> = Vec::new();
    bx(&mut head, b"ftyp", |o| o.extend(b"isom\0\0\x02\0isomiso2avc1mp41"));
    let size = moov(tracks, &chunks, 0).len() as u64;
    let base = head.len() as u64 + size + 8;
    if base + offset > 0xffff_fff0 {
        return Err(Error::TooLarge);
    }
    head.extend(moov(tracks, &chunks, base));
    head.extend((offset as u32 + 8).to_be_bytes());
    head.extend(b"mdat");
    Ok((head, chunks.iter().map(|c| (c.track as u32, c.count)).collect()))
}

/// `write` for the page. In, little-endian: a u32 count of tracks, and for
/// each: u32 1 for video or 2 for audio, u32 timescale, u32 width (or sample
/// rate), u32 height (or channels), u32 start, u32 length and the
/// configuration, u32 count of samples, and each as u32 size, u32 duration,
/// u32 key. Out: u32 length and the head of the file, a u32 count of runs,
/// and each run as u32 track, u32 samples.
pub fn plan(spec: &[u8]) -> Result<Vec<u8>, Error> {
    let le = |at: usize| -> Result<u32, Error> {
        spec.get(at..)
            .and_then(|d| d.get(..4))
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or(Error::Short)
    };
    let mut tracks = Vec::new();
    let mut at = 4;
    for _ in 0..le(0)? {
        let len = le(at + 20)? as usize;
        let config = spec.get(at + 24..).and_then(|d| d.get(..len)).ok_or(Error::Short)?;
        let n = le(at + 24 + len)? as usize;
        let from = at + 28 + len;
        if spec.len().saturating_sub(from) / 12 < n {
            return Err(Error::Short);
        }
        let mut samples = Vec::new();
        samples.try_reserve(n).map_err(|_| Error::Memory)?;
        for i in 0..n {
            samples.push((le(from + 12 * i)?, le(from + 12 * i + 4)?, le(from + 12 * i + 8)? != 0));
        }
        tracks.push(Out {
            video: le(at)? == 1,
            timescale: le(at + 4)?,
            size: (le(at + 8)?, le(at + 12)?),
            start: le(at + 16)?,
            config,
            samples,
        });
        at = from + 12 * n;
    }
    let (head, runs) = write(&tracks)?;
    let mut o = Vec::new();
    o.extend((head.len() as u32).to_le_bytes());
    o.extend(&head);
    o.extend((runs.len() as u32).to_le_bytes());
    for (track, count) in runs {
        o.extend(track.to_le_bytes());
        o.extend(count.to_le_bytes());
    }
    Ok(o)
}
