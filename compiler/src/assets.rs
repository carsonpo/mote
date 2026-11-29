//! Files a page names with `asset("…")`, or as an `image`'s source: looked
//! for in `assets/` beside the entry, checked at build time, and shipped only
//! if named. A built app carries each under a name with its contents' hash
//! in it, so a changed file is a new address; a single-file build carries it
//! inside the page; `mote dev` serves it as it lies.

use std::path::PathBuf;

#[derive(Default)]
pub struct Assets {
    /// The entry's directory; `None` when there is no file behind the source.
    pub dir: Option<PathBuf>,
    /// 0: as they lie (dev). 1: hashed names beside the page. 2: inside the page.
    pub how: u8,
    /// What ships: the name it goes by, and its bytes.
    pub files: Vec<(String, Vec<u8>)>,
}

/// What `find` knows of a file: its address in the page, and its size in
/// pixels when it is a picture whose header says.
pub struct Found {
    pub url: String,
    pub size: Option<(u32, u32)>,
}

fn mime(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        "woff2" => "font/woff2",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "json" => "application/json",
        "txt" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// A picture's width and height, from the first bytes of a PNG, JPEG, GIF or WebP.
pub fn picture_size(b: &[u8]) -> Option<(u32, u32)> {
    let be16 = |i: usize| b.get(i..i + 2).map(|v| u16::from_be_bytes([v[0], v[1]]) as u32);
    let le16 = |i: usize| b.get(i..i + 2).map(|v| u16::from_le_bytes([v[0], v[1]]) as u32);
    if b.starts_with(b"\x89PNG") {
        return crate::pwa::png_size(b);
    }
    if b.starts_with(b"GIF8") {
        return Some((le16(6)?, le16(8)?));
    }
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        return match b.get(12..16)? {
            b"VP8X" => {
                let n =
                    |i: usize| b.get(i..i + 3).map(|v| 1 + (v[0] as u32 | (v[1] as u32) << 8 | (v[2] as u32) << 16));
                Some((n(24)?, n(27)?))
            }
            b"VP8 " => Some((le16(26)? & 0x3fff, le16(28)? & 0x3fff)),
            b"VP8L" => {
                let v = u32::from_le_bytes(b.get(21..25)?.try_into().ok()?);
                Some((1 + (v & 0x3fff), 1 + ((v >> 14) & 0x3fff)))
            }
            _ => None,
        };
    }
    if b.starts_with(&[0xff, 0xd8]) {
        // Segments, each a marker and a length, up to the frame header.
        let mut at = 2;
        while b.get(at) == Some(&0xff) {
            let marker = *b.get(at + 1)?;
            if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                return Some((be16(at + 7)?, be16(at + 5)?));
            }
            at += 2 + be16(at + 2)? as usize;
        }
    }
    None
}

impl Assets {
    /// Whether `name` is a file in `public/`, which ships whole and unchanged.
    pub fn public(&self, name: &str) -> bool {
        self.dir.as_ref().is_some_and(|d| d.join("public").join(name).is_file())
    }

    /// The names in `assets/`, for a message that says what there is.
    pub fn names(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .dir
            .iter()
            .flat_map(|d| std::fs::read_dir(d.join("assets")).into_iter().flatten().flatten())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| !n.starts_with('.'))
            .collect();
        out.sort();
        out
    }

    /// The file `assets/<name>`, noted as one to ship.
    pub fn find(&mut self, name: &str) -> Option<Found> {
        let dir = self.dir.as_ref()?;
        if name.contains("..") || name.starts_with('/') {
            return None;
        }
        let bytes = std::fs::read(dir.join("assets").join(name)).ok()?;
        let size = picture_size(&bytes);
        let url = match self.how {
            0 => format!("assets/{name}"),
            1 => {
                let hash = crate::pwa::hash(&[&bytes]);
                let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
                let dot = if ext.is_empty() { "" } else { "." };
                let published = format!("assets/{stem}.{}{dot}{ext}", &hash[..hash.len().min(8)]);
                if !self.files.iter().any(|f| f.0 == published) {
                    self.files.push((published.clone(), bytes));
                }
                published
            }
            _ => format!("data:{};base64,{}", mime(name), crate::pwa::base64(&bytes)),
        };
        Some(Found { url, size })
    }
}
