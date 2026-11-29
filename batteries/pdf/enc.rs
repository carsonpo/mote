//! Character encodings of simple fonts (ISO 32000-1, Annex D): which
//! character each code of a font's encoding stands for, and the names
//! glyphs are given (`names.rs`).

#[path = "names.rs"]
mod names;

/// The characters of codes 128 to 159 in WinAnsiEncoding (Windows code page
/// 1252); the rest are ISO Latin-1's, and below 128 ASCII's. 0: none.
const WIN_HIGH: [u16; 32] = [
    0x20ac, 0, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039, 0x152, 0, 0x17d, 0, 0,
    0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0, 0x17e, 0x178,
];

/// The characters of codes 128 to 255 in MacRomanEncoding.
const MAC_HIGH: [u16; 128] = [
    0xc4, 0xc5, 0xc7, 0xc9, 0xd1, 0xd6, 0xdc, 0xe1, 0xe0, 0xe2, 0xe4, 0xe3, 0xe5, 0xe7, 0xe9, 0xe8, 0xea, 0xeb, 0xed,
    0xec, 0xee, 0xef, 0xf1, 0xf3, 0xf2, 0xf4, 0xf6, 0xf5, 0xfa, 0xf9, 0xfb, 0xfc, 0x2020, 0xb0, 0xa2, 0xa3, 0xa7,
    0x2022, 0xb6, 0xdf, 0xae, 0xa9, 0x2122, 0xb4, 0xa8, 0x2260, 0xc6, 0xd8, 0x221e, 0xb1, 0x2264, 0x2265, 0xa5, 0xb5,
    0x2202, 0x2211, 0x220f, 0x3c0, 0x222b, 0xaa, 0xba, 0x3a9, 0xe6, 0xf8, 0xbf, 0xa1, 0xac, 0x221a, 0x192, 0x2248,
    0x2206, 0xab, 0xbb, 0x2026, 0xa0, 0xc0, 0xc3, 0xd5, 0x152, 0x153, 0x2013, 0x2014, 0x201c, 0x201d, 0x2018, 0x2019,
    0xf7, 0x25ca, 0xff, 0x178, 0x2044, 0x20ac, 0x2039, 0x203a, 0xfb01, 0xfb02, 0x2021, 0xb7, 0x201a, 0x201e, 0x2030,
    0xc2, 0xca, 0xc1, 0xcb, 0xc8, 0xcd, 0xce, 0xcf, 0xcc, 0xd3, 0xd4, 0xf8ff, 0xd2, 0xda, 0xdb, 0xd9, 0x131, 0x2c6,
    0x2dc, 0xaf, 0x2d8, 0x2d9, 0x2da, 0xb8, 0x2dd, 0x2db, 0x2c7,
];

/// StandardEncoding (Adobe's), from 161 up: 0 where it has no character.
const STD_HIGH: &[(u8, u16)] = &[
    (161, 0xa1),
    (162, 0xa2),
    (163, 0xa3),
    (164, 0x2044),
    (165, 0xa5),
    (166, 0x192),
    (167, 0xa7),
    (168, 0xa4),
    (169, 0x27),
    (170, 0x201c),
    (171, 0xab),
    (172, 0x2039),
    (173, 0x203a),
    (174, 0xfb01),
    (175, 0xfb02),
    (177, 0x2013),
    (178, 0x2020),
    (179, 0x2021),
    (180, 0xb7),
    (182, 0xb6),
    (183, 0x2022),
    (184, 0x201a),
    (185, 0x201e),
    (186, 0x201d),
    (187, 0xbb),
    (188, 0x2026),
    (189, 0x2030),
    (191, 0xbf),
    (193, 0x60),
    (194, 0xb4),
    (195, 0x2c6),
    (196, 0x2dc),
    (197, 0xaf),
    (198, 0x2d8),
    (199, 0x2d9),
    (200, 0xa8),
    (202, 0x2da),
    (203, 0xb8),
    (205, 0x2dd),
    (206, 0x2db),
    (207, 0x2c7),
    (208, 0x2014),
    (225, 0xc6),
    (227, 0xaa),
    (232, 0x141),
    (233, 0xd8),
    (234, 0x152),
    (235, 0xba),
    (241, 0xe6),
    (245, 0x131),
    (248, 0x142),
    (249, 0xf8),
    (250, 0x153),
    (251, 0xdf),
];

/// PDFDocEncoding's codes 24 to 31 and 128 to 160.
const DOC_LOW: [u16; 8] = [0x2d8, 0x2c7, 0x2c6, 0x2d9, 0x2dd, 0x2db, 0x2da, 0x2dc];
const DOC_HIGH: [u16; 33] = [
    0x2022, 0x2020, 0x2021, 0x2026, 0x2014, 0x2013, 0x192, 0x2044, 0x2039, 0x203a, 0x2212, 0x2030, 0x201e, 0x201c,
    0x201d, 0x2018, 0x2019, 0x201a, 0x2122, 0xfb01, 0xfb02, 0x141, 0x152, 0x160, 0x178, 0x17d, 0x131, 0x142, 0x153,
    0x161, 0x17e, 0, 0x20ac,
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Base {
    Standard,
    Win,
    Mac,
    Symbol,
    Dingbats,
}

/// The character a code stands for in a base encoding; `None` when it has none.
pub fn char_of(base: Base, code: u8) -> Option<char> {
    let c = code as u32;
    let u = match base {
        Base::Win => match c {
            0x80..=0x9f => WIN_HIGH[(c - 0x80) as usize] as u32,
            // (WinAnsi's 0x7f..: a bullet in Windows' fonts, nothing here.)
            0x20..=0x7e | 0xa0..=0xff => c,
            _ => 0,
        },
        Base::Mac => match c {
            0x80..=0xff => MAC_HIGH[(c - 0x80) as usize] as u32,
            0x20..=0x7e => c,
            _ => 0,
        },
        Base::Standard => match c {
            0x27 => 0x2019,
            0x60 => 0x2018,
            0x20..=0x7e => c,
            0xa1.. => STD_HIGH.iter().find(|e| e.0 == code).map(|e| e.1 as u32).unwrap_or(0),
            _ => 0,
        },
        Base::Symbol => from_codes(&super::std14::SYMBOL_CODES, code),
        Base::Dingbats => from_codes(&super::std14::DINGBATS_CODES, code),
    };
    if u == 0 {
        None
    } else {
        char::from_u32(u)
    }
}

fn from_codes(t: &[(u32, u8)], code: u8) -> u32 {
    // (Several characters may share a code; the first, and one that is not a private one.)
    t.iter()
        .find(|e| e.1 == code && !(0xf000..0xf900).contains(&e.0))
        .or_else(|| t.iter().find(|e| e.1 == code))
        .map(|e| e.0)
        .unwrap_or(0)
}

/// The WinAnsiEncoding code of a character, if it has one.
pub fn win_code(c: char) -> Option<u8> {
    let u = c as u32;
    match u {
        0x20..=0x7e | 0xa0..=0xff => Some(u as u8),
        _ => WIN_HIGH.iter().position(|v| *v as u32 == u && u != 0).map(|i| 0x80 + i as u8),
    }
}

/// A character of PDFDocEncoding (what a text string is in when it has no
/// byte order mark).
pub fn pdfdoc(c: u8) -> char {
    let u = match c {
        24..=31 => DOC_LOW[(c - 24) as usize] as u32,
        128..=160 => DOC_HIGH[(c - 128) as usize] as u32,
        c => c as u32,
    };
    char::from_u32(u).filter(|_| u != 0).unwrap_or('\u{fffd}')
}

/// The text a glyph's name stands for: a name in the list, `uniXXXX`
/// (one or more characters), `uXXXX`, a ligature of names joined by `_`,
/// and any of those with a suffix after a `.` (`a.sc`).
pub fn glyph_text(name: &[u8], out: &mut alloc::string::String) -> bool {
    let name = core::str::from_utf8(name).unwrap_or("");
    let base = name.split('.').next().unwrap_or("");
    if base.is_empty() {
        return false;
    }
    if base.contains('_') {
        let mut any = false;
        for part in base.split('_') {
            any |= glyph_text(part.as_bytes(), out);
        }
        return any;
    }
    if let Ok(i) = names::NAMES.binary_search_by(|e| e.0.cmp(base)) {
        if let Some(c) = char::from_u32(names::NAMES[i].1) {
            out.push(c);
            return true;
        }
    }
    let hex = |h: &str| -> Option<u32> {
        if h.bytes().all(|c| c.is_ascii_hexdigit()) {
            u32::from_str_radix(h, 16).ok()
        } else {
            None
        }
    };
    if let Some(rest) = base.strip_prefix("uni") {
        if !rest.is_empty() && rest.len() % 4 == 0 {
            let mut any = false;
            for k in 0..rest.len() / 4 {
                if let Some(c) = hex(&rest[k * 4..k * 4 + 4]).and_then(char::from_u32) {
                    out.push(c);
                    any = true;
                }
            }
            return any;
        }
    }
    if let Some(rest) = base.strip_prefix('u') {
        if (4..=6).contains(&rest.len()) {
            if let Some(c) = hex(rest).and_then(char::from_u32) {
                out.push(c);
                return true;
            }
        }
    }
    false
}
