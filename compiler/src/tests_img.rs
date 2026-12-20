//! The img battery's other formats (TIFF, GIF, BMP, lossless WebP), deep
//! pictures, colour profiles and Exif, against tests/fixtures/img/formats
//! (which `make.py` and `make-webp.real.mjs` there wrote).

use crate::img::*;

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/img")
}

fn file(name: &str) -> Vec<u8> {
    std::fs::read(dir().join("formats").join(name)).unwrap_or_else(|_| panic!("no fixture {name}"))
}

/// Every fixture with one of these endings, by name.
fn files(exts: &[&str]) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<_> = std::fs::read_dir(dir().join("formats"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|n| exts.iter().any(|e| n.ends_with(e)))
        .map(|n| (n.clone(), file(&n)))
        .collect();
    v.sort();
    v
}

fn differ(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
}

/// A picture with edges, gradients and noise; `alpha` makes some of it clear.
fn picture(w: usize, h: usize, alpha: bool, deep: bool) -> Image {
    let mut x = 9u32;
    let mut data = Vec::new();
    for i in 0..w * h {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        let (px, py) = (i % w, i / w);
        let v = [
            (px * 65535 / w) as u16,
            (py * 65535 / h) as u16,
            (x >> 16) as u16,
            if alpha { (px * 65535 / w) as u16 | 255 } else { 65535 },
        ];
        for c in v {
            if deep {
                data.extend(c.to_le_bytes());
            } else {
                data.push((c >> 8) as u8);
            }
        }
    }
    Image { w, h, data }
}

/// Cut short or with a bit turned, a file is an error or a picture, never a panic.
fn damage(name: &str, f: &[u8]) {
    // (A file that now claims to be enormous is not decoded: that is slow, and nothing new.)
    let small = |f: &[u8]| {
        let said = info::info(f).map(|j| String::from_utf8(j).unwrap()).unwrap_or_default();
        let num = |k: &str| said.split(k).nth(1).and_then(|s| s.split(',').next()?.parse::<usize>().ok()).unwrap_or(0);
        num("\"width\":") * num("\"height\":") < 1 << 20
    };
    for cut in (0..f.len()).step_by(f.len() / 97 + 1) {
        if small(&f[..cut]) {
            let _ = decode_with(&f[..cut], true, true);
        }
    }
    let mut x = 5u32;
    for _ in 0..200 {
        let mut bad = f.to_vec();
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        let at = x as usize % bad.len();
        bad[at] ^= 1 << (x >> 29);
        if small(&bad) {
            let _ = decode_with(&bad, true, true);
            if name.ends_with(".gif") {
                let _ = gif::frames(&bad);
            }
        }
    }
}

#[test]
fn tiff_gif_and_bmp_decode_to_the_pixels_they_hold() {
    let all = files(&[".tif", ".gif", ".bmp"]);
    assert!(all.len() >= 45, "{} fixtures", all.len());
    let mut seen = 0;
    for (name, f) in &all {
        if name.starts_with("sips")
            || name.starts_with("tiffutil")
            || name.starts_with("moving")
            || name.starts_with("jpeg")
        {
            continue;
        }
        seen += 1;
        let class = name.split(['-', '.']).next().unwrap();
        // (As stored: one of them says it is upside down.)
        let im = decode_with(f, false, false).unwrap_or_else(|e| panic!("{name}: {e:?}")).0;
        assert_eq!((im.w, im.h), (23, 17), "{name}");
        let want = file(&format!("{class}.rgba"));
        if name.contains("multiplied") {
            // Alpha that was multiplied in comes back out within a rounding; under none, the colour is gone.
            for (g, w) in im.data.chunks(4).zip(want.chunks(4)) {
                assert!(g[3] == w[3] && (w[3] == 0 || (0..3).all(|c| g[c].abs_diff(w[c]) <= 2)), "{g:?} for {w:?}");
            }
        } else {
            assert!(im.data == want, "{name} decodes to other pixels (off by {})", differ(&im.data, &want));
        }
        // Deep: 16 bits where the file has them, the same 8 where it has not.
        let (deep, _) = decode_with(f, true, false).unwrap();
        if class.ends_with("16") {
            assert!(deep.deep() && deep.data == file(&format!("{class}.raw")), "{name} decodes deep to other pixels");
        } else {
            assert!(deep == im, "{name}");
        }
        damage(name, f);
    }
    assert_eq!(seen, 39);
    assert_eq!(decode(b"GIF89a, which stops"), Err(Error::TooLarge));
    assert_eq!(decode(b"a text file, which this does not read"), Err(Error::Unknown));
}

#[test]
fn a_moving_gif_gives_every_frame() {
    let f = file("moving.gif");
    let (all, delays) = gif::frames(&f).unwrap();
    assert_eq!((all.w, all.h), (23, 17));
    assert_eq!(delays, [100, 250, 0, 70]);
    let want = file("moving.rgba");
    for (i, (got, want)) in all.data.chunks(23 * 17 * 4).zip(want.chunks(23 * 17 * 4)).enumerate() {
        assert!(got == want, "frame {i}");
    }
    assert!(decode(&f).unwrap().data == want[..23 * 17 * 4]);
    assert_eq!(gif::info(&f).unwrap(), (23, 17, 4, true));
    damage("moving.gif", &f);
}

#[test]
fn what_other_software_wrote_reads_the_same() {
    let png = |n: &str| decode_with(&std::fs::read(dir().join(n)).unwrap(), true, true).unwrap().0;
    // macOS writes alpha multiplied in.
    let a = decode(&file("sips-lzw.tif")).unwrap();
    let want = png("rgba8.png");
    assert_eq!((a.w, a.h), (want.w, want.h));
    for (g, w) in a.data.chunks(4).zip(want.data.chunks(4)) {
        let slack = if w[3] == 0 { 255 } else { 255 / w[3] as u16 + 1 } as u8;
        assert!(g[3] == w[3] && (0..3).all(|c| g[c].abs_diff(w[c]) <= slack), "{g:?} for {w:?}");
    }
    assert!(decode(&file("sips-plain.tif")).unwrap() == png("rgb8.png"));
    assert!(decode(&file("tiffutil-packbits.tif")).unwrap() == png("rgb8.png"));
    assert!(decode(&file("sips.bmp")).unwrap() == png("rgb8.png"));
    let (deep, _) = decode_with(&file("sips-16.tif"), true, true).unwrap();
    assert!(deep.deep() && deep == png("rgb16.png"));
    // A JPEG as a TIFF's strip is that JPEG.
    assert!(
        decode(&file("jpeg-inside.tif")).unwrap()
            == decode(&std::fs::read(dir().join("base444.jpg")).unwrap()).unwrap()
    );
    for n in ["sips-lzw.tif", "sips-16.tif", "sips.gif", "sips.bmp", "sips-alpha.bmp", "jpeg-inside.tif"] {
        decode(&file(n)).unwrap_or_else(|e| panic!("{n}: {e:?}"));
        damage(n, &file(n));
    }
}

#[test]
fn lossless_webp_reads_what_chrome_wrote() {
    let all = files(&[".webp"]);
    let mut lossless = 0;
    for (name, f) in &all {
        if name.contains("lossy") {
            // Not this battery's to read; it still says what it is.
            assert_eq!(decode(f), Err(Error::Unsupported), "{name}");
            let said = String::from_utf8(info::info(f).unwrap()).unwrap();
            assert!(
                said.contains(r#""format":"webp","width":64,"height":48"#) && said.contains(r#""own":false"#),
                "{said}"
            );
            continue;
        }
        lossless += 1;
        let im = decode(f).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let want = file(&name.replace(".webp", ".rgba"));
        assert_eq!(im.data.len(), want.len(), "{name}");
        assert!(im.data == want, "{name} decodes to other pixels (off by {})", differ(&im.data, &want));
        damage(name, f);
    }
    assert!(lossless >= 5, "{lossless} lossless fixtures");
}

#[test]
fn tiff_bmp_and_deep_png_write_what_they_read_back() {
    for alpha in [false, true] {
        for deep in [false, true] {
            let im = picture(61, 37, alpha, deep);
            for packed in [false, true] {
                let f = tiff::encode(&im, None, packed).unwrap();
                assert!(decode_with(&f, true, true).unwrap().0 == im, "tiff alpha {alpha} deep {deep} packed {packed}");
                assert!(!packed || f.len() < im.data.len(), "{} bytes", f.len());
            }
            let f = png::encode(&im).unwrap();
            assert!(decode_with(&f, true, true).unwrap().0 == im, "png alpha {alpha} deep {deep}");
            // Without `deep`, sixteen bits come back as their high bytes.
            let flat = decode(&f).unwrap();
            assert!(
                !flat.deep()
                    && flat.data.iter().zip(im.data.chunks(im.px() / 4)).all(|(a, b)| *a == *b.last().unwrap())
            );
        }
        let im = picture(61, 37, alpha, false);
        assert!(decode(&bmp::encode(&im).unwrap()).unwrap() == im, "bmp alpha {alpha}");
    }
    // To 16 bits and back is where it started; and 16 to 8 rounds.
    let im = picture(40, 30, true, false);
    let deep = im.clone().to_depth(true).unwrap();
    assert!(deep.deep() && deep.clone().to_depth(false).unwrap() == im);
    let one =
        Image { w: 1, h: 1, data: [0x81u16, 0x7f, 0xff7f, 0xff80].iter().flat_map(|v| v.to_le_bytes()).collect() };
    assert_eq!(one.to_depth(false).unwrap().data, [1, 0, 255, 255]);
}

#[test]
fn deep_pictures_are_worked_on_or_refused() {
    let im = picture(48, 36, true, false);
    let deep = im.clone().to_depth(true).unwrap();
    let flat = |i: Image| i.to_depth(false).unwrap();
    // The same operation at 16 bits is the 8-bit one, to within a level.
    let near = |a: &Image, b: &Image, what: &str| {
        assert_eq!((a.w, a.h), (b.w, b.h), "{what}");
        assert!(differ(&a.data, &b.data) <= 1, "{what}: off by {}", differ(&a.data, &b.data));
    };
    near(&flat(ops::crop(&deep, 5, 6, 20, 10).unwrap()), &ops::crop(&im, 5, 6, 20, 10).unwrap(), "crop");
    near(&flat(ops::mirror(deep.clone())), &ops::mirror(im.clone()), "mirror");
    near(&flat(ops::flip(deep.clone())), &ops::flip(im.clone()), "flip");
    for q in 1..4 {
        near(&flat(ops::rotate(deep.clone(), q).unwrap()), &ops::rotate(im.clone(), q).unwrap(), "rotate");
    }
    near(&flat(ops::invert(deep.clone())), &ops::invert(im.clone()), "invert");
    near(&flat(ops::adjust(deep.clone(), 0.1, 0.2, -0.3)), &ops::adjust(im.clone(), 0.1, 0.2, -0.3), "adjust");
    let opaque = picture(48, 36, false, false);
    let opaque_deep = opaque.clone().to_depth(true).unwrap();
    for (w, h) in [(24, 18), (70, 50), (48, 36)] {
        near(&flat(ops::resize(&opaque_deep, w, h).unwrap()), &ops::resize(&opaque, w, h).unwrap(), "resize");
        assert!(ops::resize(&deep, w, h).unwrap().deep());
    }
    assert_eq!(ops::blur(deep.clone(), 2.0), Err(Error::Deep));
    assert_eq!(ops::fill(deep.clone(), 1, 1, [0; 4], 0), Err(Error::Deep));
    // Turned as a file says: a deep TIFF lying on its side.
    let mut f = tiff::encode(&opaque_deep, None, false).unwrap();
    let at = f.windows(8).position(|w| w == [0x12, 1, 3, 0, 1, 0, 0, 0]).unwrap();
    f[at + 8] = 6;
    let (up, meta) = decode_with(&f, true, true).unwrap();
    assert!(meta.turn == 6 && up == ops::rotate(opaque_deep.clone(), 1).unwrap());
    assert!(decode_with(&f, true, false).unwrap().0 == opaque_deep);
}

#[test]
fn raw_files_give_their_preview_and_say_so() {
    let jpg = std::fs::read(dir().join("base444.jpg")).unwrap();
    let plain = jpeg::decode(&jpg).unwrap();
    for (name, turn) in [("fake.dng", 8), ("fake.arw", 1), ("fake.rw2", 3), ("fake.raf", 1)] {
        let f = file(name);
        assert_eq!(format(&f), Some(Format::Raw), "{name}");
        let (im, meta) = decode_with(&f, true, true).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(meta.turn, turn, "{name}");
        assert!(im == upright(plain.clone(), turn).unwrap(), "{name}");
        let said = String::from_utf8(info::info(&f).unwrap()).unwrap();
        let (w, h) = if turn == 8 { (41, 53) } else { (53, 41) };
        assert!(said.starts_with(&format!(r#"{{"format":"raw","width":{w},"height":{h},"depth":8"#)), "{name}: {said}");
        assert!(said.contains(r#""preview":true"#), "{said}");
        damage(name, &f);
    }
    let said = String::from_utf8(info::info(&file("fake.dng")).unwrap()).unwrap();
    assert!(
        said.contains(r#""make":"Mote","model":"Raw One""#)
            && said.contains(r#""exposure":0.000125,"aperture":5.6,"focal":85"#),
        "{said}"
    );
    assert!(said.contains(r#""taken":"2025:01:02 03:04:05","iso":100"#), "{said}");
    assert_eq!(decode(&file("bare.nef")), Err(Error::NoPreview));
    // A plain TIFF is not a raw file.
    assert_eq!(format(&file("rgb-plain.tif")), Some(Format::Tiff));
}

#[test]
fn info_says_what_a_file_is_and_what_the_camera_wrote() {
    let said = |n: &str| String::from_utf8(info::info(&file(n)).unwrap()).unwrap();
    // On its side: width and height are the upright picture's.
    assert_eq!(
        said("exif.jpg"),
        concat!(
            r#"{"format":"jpeg","width":41,"height":53,"depth":8,"alpha":false,"frames":1,"space":"display-p3","#,
            r#""orientation":6,"own":true,"preview":false,"exif":{"make":"Mote","model":"Fixture One","#,
            r#""lens":"Sums 35mm f/2","software":"make.py","artist":"A. Tester","copyright":"(c) nobody","#,
            r#""taken":"2024:05:17 14:03:22","iso":400,"exposure":0.004,"aperture":2.8,"focal":35,"focal35":52,"#,
            r#""bias":0,"flash":true,"lat":-33.857033333,"lon":151.21,"alt":58}}"#
        )
    );
    let t = said("rgb-exif.tif");
    assert!(t.starts_with(r#"{"format":"tiff","width":23,"height":17,"depth":8,"alpha":false,"frames":1,"space":"adobe-rgb","orientation":3"#), "{t}");
    assert!(t.contains(r#""model":"Fixture Two""#) && t.contains(r#""lat":null,"lon":null,"alt":null"#), "{t}");
    assert!(said("rgb16-profiled.tif").contains(r#""depth":16,"alpha":false,"frames":1,"space":"display-p3""#));
    let p = said("rgba16-profiled.png");
    assert!(p.starts_with(r#"{"format":"png","width":23,"height":17,"depth":16,"alpha":true,"frames":1,"space":"display-p3","orientation":1"#), "{p}");
    assert!(p.contains(r#""model":"Fixture One""#), "{p}");
    assert!(said("rgba-srgb.png").contains(r#""space":"srgb""#));
    assert!(said("rgba-gamma.png").contains(r#""space":"adobe-rgb""#));
    assert!(said("rgba-gamma-odd.png").contains(r#""space":"PNG gAMA and cHRM""#));
    assert!(said("moving.gif")
        .starts_with(r#"{"format":"gif","width":23,"height":17,"depth":8,"alpha":true,"frames":4,"space":"""#));
    assert!(said("rgba-masks.bmp").starts_with(r#"{"format":"bmp","width":23,"height":17,"depth":8,"alpha":true"#));
    assert!(said("sips.avif").starts_with(r#"{"format":"avif","width":19,"height":13,"depth":8,"alpha":false,"frames":1,"space":"","orientation":1,"own":false"#), "{}", said("sips.avif"));
    assert_eq!(info::info(b"neither one thing nor another"), Err(Error::Unknown));
    // The decoded picture is turned, and its profile comes with it, byte for byte.
    let (im, meta) = decode_with(&file("exif.jpg"), false, true).unwrap();
    assert_eq!((im.w, im.h, meta.turn), (41, 53, 6));
    assert!(meta.icc.as_deref() == Some(&file("p3.icc")[..]));
    let (im, meta) = decode_with(&file("rgb-exif.tif"), false, true).unwrap();
    assert!(meta.icc.as_deref() == Some(&file("adobe.icc")[..]));
    let want = Image { w: 23, h: 17, data: file("rgb.rgba") };
    assert!(im == ops::rotate(want, 2).unwrap());
}

#[test]
fn profiles_are_kept_named_and_written() {
    use color::*;
    // The mathematics `core` lacks.
    for x in [1e-9, 0.0031308, 0.04045, 0.5, 1.0, 2.5, 65535.0] {
        assert!((ln(x) - f64::ln(x)).abs() < 1e-12, "ln {x}");
        assert!((pow(x, 2.4) - f64::powf(x, 2.4)).abs() <= 1e-12 * f64::powf(x, 2.4), "pow {x}");
    }
    for x in [-30.0, -1.0, 0.0, 0.3, 5.0] {
        assert!((exp(x) - f64::exp(x)).abs() <= 1e-13 * f64::exp(x), "exp {x}");
    }
    // Profiles written by other hands (version 2, a table for a curve) are known by what they describe.
    assert_eq!(name(&file("p3.icc")), b"display-p3");
    assert_eq!(name(&file("adobe.icc")), b"adobe-rgb");
    assert_eq!(name(&file("odd.icc")), b"An odd one");
    // A grey profile does not suit an RGB picture: what it says is carried as an RGB space with its curve.
    let mut grey = file("adobe.icc");
    grey[16..20].copy_from_slice(b"GRAY");
    let at = grey.windows(4).position(|w| w == b"rTRC").unwrap();
    grey[at..at + 4].copy_from_slice(b"kTRC");
    let (named, icc) = carried(Some(grey), "");
    let made = Space::parse(&icc.unwrap()).unwrap();
    let srgb = Space::named("srgb").unwrap().to_xyz;
    assert!(named == b"Opal" && made.curves[0] == Curve::gamma(563.0 / 256.0));
    assert!((0..9).all(|k| (made.to_xyz[k / 3][k % 3] - srgb[k / 3][k % 3]).abs() < 1e-4));
    assert!(carried(Some(file("p3.icc")), "") == (b"display-p3".to_vec(), Some(file("p3.icc"))));
    assert!(carried(None, "srgb") == (b"srgb".to_vec(), None));
    // And the ones written here read back as themselves.
    for n in [
        "srgb",
        "display-p3",
        "adobe-rgb",
        "prophoto",
        "linear-srgb",
        "linear-display-p3",
        "linear-adobe-rgb",
        "linear-prophoto",
    ] {
        let icc = profile(n).unwrap();
        assert_eq!(u32::from_be_bytes([icc[0], icc[1], icc[2], icc[3]]) as usize, icc.len());
        assert_eq!(Space::parse(&icc).unwrap().name(), Some(n), "{n}");
        assert!(icc.len() < 600, "{n}: {} bytes", icc.len());
    }
    assert!(profile("cmyk").is_none());
    assert_eq!(title(&profile("linear-display-p3").unwrap()), b"Linear Display P3");
    // Through every file format that carries one.
    let im = picture(31, 17, false, false);
    let p3 = file("p3.icc");
    let through = |f: Result<Vec<u8>, Error>| decode_with(&f.unwrap(), false, true).unwrap().1.icc;
    assert!(through(png::encode_with(&im, Some(&p3), "")).as_deref() == Some(&p3[..]));
    assert!(through(jpeg::encode_with(&im, 90, Some(&p3))).as_deref() == Some(&p3[..]));
    assert!(through(tiff::encode(&im, Some(&p3), true)).as_deref() == Some(&p3[..]));
    // (One too long for a JPEG segment goes in several.)
    let long: Vec<u8> = (0..150_000u32).map(|i| (i * 7) as u8).collect();
    assert!(through(jpeg::encode_with(&im, 90, Some(&long))) == Some(long));
    let (_, meta) = decode_with(&png::encode_with(&im, None, "srgb").unwrap(), false, true).unwrap();
    assert!(meta.icc.is_none() && meta.space == "srgb");
    assert!(decode_with(&png::encode(&im).unwrap(), false, true).unwrap().1.space.is_empty());
}

#[test]
fn colours_convert_through_linear_light() {
    use color::*;
    let space = |n: &str| Space::named(n).unwrap();
    let one = |rgb: [u8; 3], from: &str, to: &str| {
        let im = Image { w: 1, h: 1, data: vec![rgb[0], rgb[1], rgb[2], 200] };
        let out = convert(im, &space(from), &space(to));
        assert_eq!(out.data[3], 200);
        [out.data[0], out.data[1], out.data[2]]
    };
    // sRGB's red, as the other spaces write it (the published figures).
    assert_eq!(one([255, 0, 0], "srgb", "display-p3"), [234, 51, 35]);
    assert_eq!(one([255, 0, 0], "srgb", "adobe-rgb"), [219, 0, 0]);
    assert_eq!(one([255, 0, 0], "srgb", "prophoto"), [179, 70, 26]);
    assert_eq!(one([255, 255, 255], "srgb", "prophoto"), [255, 255, 255]);
    assert_eq!(one([128, 128, 128], "srgb", "linear-srgb"), [55, 55, 55]);
    assert_eq!(one([128, 128, 128], "srgb", "adobe-rgb"), [127, 127, 127]);
    // P3's green is outside sRGB: cut off at its edge.
    assert_eq!(one([0, 255, 0], "display-p3", "srgb"), [0, 255, 0]);
    // There and back: within a few dozen of 65,535 at 16 bits, and near enough at 8.
    for deep in [false, true] {
        let im = picture(64, 48, true, deep);
        for to in ["display-p3", "adobe-rgb", "prophoto", "linear-srgb"] {
            let back = convert(convert(im.clone(), &space("srgb"), &space(to)), &space(to), &space("srgb"));
            if deep {
                let worst = im
                    .data
                    .chunks(2)
                    .zip(back.data.chunks(2))
                    .map(|(a, b)| u16::from_le_bytes([a[0], a[1]]).abs_diff(u16::from_le_bytes([b[0], b[1]])))
                    .max()
                    .unwrap();
                // (A dark channel beside bright ones comes back from a small difference of large numbers.)
                assert!(worst <= 48, "{to} at 16 bits: off by {worst}");
            } else if to != "linear-srgb" {
                // (Linear light in 8 bits has too few dark levels to come back from.)
                // A wider space spends fewer of its 256 levels on these colours, and a
                // channel near nothing comes back from a difference of two that are not.
                let mean = im.data.iter().zip(&back.data).map(|(a, b)| a.abs_diff(*b) as f64).sum::<f64>()
                    / im.data.len() as f64;
                assert!(mean < 0.5, "{to}: off by {mean} on average");
            }
        }
    }
    // A profile read from a file converts as the space it names.
    let p3 = Space::parse(&file("p3.icc")).unwrap();
    let im = picture(40, 30, false, true);
    let a = convert(im.clone(), &p3, &space("srgb"));
    let b = convert(im, &space("display-p3"), &space("srgb"));
    let worst = a
        .data
        .chunks(2)
        .zip(b.data.chunks(2))
        .map(|(a, b)| u16::from_le_bytes([a[0], a[1]]).abs_diff(u16::from_le_bytes([b[0], b[1]])))
        .max()
        .unwrap();
    assert!(worst <= 40, "off by {worst}");
    // What is not a matrix and curves is refused.
    assert_eq!(Space::parse(b"not a profile").err(), Some(Error::Profile));
}

/// The peak signal to noise ratio of two pictures' levels, in decibels.
fn close(a: &Image, b: &Image) -> f64 {
    assert_eq!((a.w, a.h, a.data.len()), (b.w, b.h, b.data.len()));
    let sum: u64 = a.data.iter().zip(&b.data).map(|(x, y)| (x.abs_diff(*y) as u64).pow(2)).sum();
    10.0 * (65025.0 * a.data.len() as f64 / sum.max(1) as f64).log10()
}

/// A picture as smooth as a photo: shapes with soft edges.
fn soft(w: usize, h: usize) -> Image {
    let mut data = Vec::new();
    for i in 0..w * h {
        let (x, y) = ((i % w) as f32, (i / w) as f32);
        let t = (x / 11.0).sin() * (y / 13.0).cos() + ((x + y) / 31.0).sin();
        data.extend(
            [128.0 + 55.0 * t, 120.0 - 40.0 * t + y / 9.0, 90.0 + 30.0 * (x / 47.0).sin(), 255.0].map(|v| v as u8),
        );
    }
    Image { w, h, data }
}

#[test]
fn a_picture_is_decoded_no_larger_than_it_is_wanted() {
    let fitted = |d: &[u8], deep: bool, orient: bool, fit: usize| decode_as(d, &How { deep, orient, fit }).unwrap().0;
    // Every kind but JPEG: the very pixels of decoding it whole and shrinking, however it is turned.
    let other = files(&[".tif", ".gif", ".bmp", ".webp", ".png"]);
    for (name, d) in other.iter().filter(|(n, _)| n != "web-lossy.webp") {
        for deep in [false, true] {
            let (stored, meta) = decode_with(d, deep, false).unwrap();
            for fit in [1, 5, 16, 22, 23, 40, 4000] {
                let (w, h) = ops::fitted(stored.w, stored.h, fit, fit);
                let small = ops::resize(&stored, w, h).unwrap();
                let small = if (w, h) == (stored.w, stored.h) { stored.clone() } else { small };
                assert!(fitted(d, deep, false, fit) == small, "{name} to {fit}");
                assert!(fitted(d, deep, true, fit) == upright(small, meta.turn).unwrap(), "{name} upright to {fit}");
            }
        }
    }
    // A JPEG is read at 1/2, 1/4 or 1/8 where it can be: close to the same, and the same size, all eight ways up.
    let im = soft(641, 427);
    for quality in [85, 95] {
        let plain = jpeg::encode(&im, quality).unwrap();
        let whole = jpeg::decode(&plain).unwrap();
        for fit in [500, 320, 200, 101, 9] {
            let (w, h) = ops::fitted(641, 427, fit, fit);
            let small = ops::resize(&whole, w, h).unwrap();
            let got = fitted(&plain, false, true, fit);
            let db = close(&got, &small);
            assert!(db > if fit < 20 { 30.0 } else { 38.0 }, "quality {quality} to {fit}: {db} dB");
            for turn in (1..=8u8).filter(|_| fit == 200 && quality == 85) {
                let mut f = vec![0xff, 0xd8, 0xff, 0xe1, 0, 34];
                f.extend(b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
                f.extend([turn, 0, 0, 0, 0, 0, 0]);
                f.extend(&plain[2..]);
                assert!(fitted(&f, false, true, fit) == upright(got.clone(), turn).unwrap(), "turn {turn} to {fit}");
                assert!(fitted(&f, false, false, fit) == got, "turn {turn} as stored");
            }
        }
        // Never enlarged.
        assert!(fitted(&plain, false, true, 641) == whole && fitted(&plain, false, true, 9999) == whole);
    }
    // A progressive file keeps only the coefficients it needs: the same pixels as the baseline file of the same ones.
    let jpg = |n: &str| std::fs::read(dir().join(n)).unwrap();
    for (a, b) in [
        ("base420.jpg", "prog420.jpg"),
        ("base444.jpg", "prog444.jpg"),
        ("grey.jpg", "grey-prog.jpg"),
        ("base422.jpg", "prog422-restart.jpg"),
    ] {
        for fit in [0, 40, 26, 20, 13, 10, 7, 6, 3, 1] {
            assert!(fitted(&jpg(a), false, true, fit) == fitted(&jpg(b), false, true, fit), "{b} to {fit}");
        }
    }
    // Every sampling, with restarts and without.
    for n in ["base411.jpg", "base440.jpg", "restart-blocks.jpg", "restart-rows.jpg", "fixed-tables.jpg", "q100.jpg"] {
        let whole = jpeg::decode(&jpg(n)).unwrap();
        let (w, h) = ops::fitted(whole.w, whole.h, 13, 13);
        let db = close(&fitted(&jpg(n), false, true, 13), &ops::resize(&whole, w, h).unwrap());
        assert!(db > 24.0, "{n}: {db} dB");
    }
    // A raw file's preview, and cut short or with a bit turned: an error or a picture.
    for (n, f) in files(&[".nef", ".dng", ".png", ".bmp", ".jpg"]) {
        if let Ok((im, _)) = decode_as(&f, &How { deep: false, orient: true, fit: 9 }) {
            assert!(im.w.max(im.h) <= 9, "{n}");
        }
    }
    let mut x = 11u32;
    for n in ["base420.jpg", "prog420.jpg", "restart-rows.jpg", "grey-prog.jpg"] {
        for _ in 0..150 {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            let mut f = jpg(n);
            let at = x as usize % f.len();
            f[at] ^= 1 << (x >> 29);
            if jpeg::size(&f).is_some_and(|(w, h)| w * h < 1 << 20) {
                for fit in [30, 12, 6] {
                    let _ = decode_as(&f, &How { deep: false, orient: true, fit });
                }
                let _ = decode_as(&f[..at], &How { deep: false, orient: true, fit: 12 });
            }
        }
    }
}

#[test]
fn draw_renders_shapes_gradients_and_truetype_text() {
    let font =
        std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/font/mote-test.ttf"))
            .unwrap();
    // Build a binary command buffer: 1 font asset + gradient + rounded rect + circle + line + TTF text + builtin text.
    let mut cmd = Vec::new();
    let push_u32 = |v: &mut Vec<u8>, n: u32| v.extend_from_slice(&n.to_le_bytes());
    let push_i32 = |v: &mut Vec<u8>, n: i32| v.extend_from_slice(&n.to_le_bytes());
    let push_f32 = |v: &mut Vec<u8>, n: f32| v.extend_from_slice(&n.to_le_bytes());

    push_u32(&mut cmd, 1); // 1 asset
    cmd.push(0); // raw bytes
    push_u32(&mut cmd, font.len() as u32);
    cmd.extend_from_slice(&font);

    push_u32(&mut cmd, 6); // 6 ops
                           // 1: gradient
    cmd.push(2);
    push_u32(&mut cmd, 0x0f17_2aff);
    push_u32(&mut cmd, 0x1e1b_4bff);
    push_f32(&mut cmd, 135.0);
    for v in [0.0f32, 0.0, 0.0, 0.0, 0.0] {
        push_f32(&mut cmd, v);
    }
    // 2: rounded rect
    cmd.push(3);
    for v in [24.0f32, 24.0, 352.0, 152.0, 18.0] {
        push_f32(&mut cmd, v);
    }
    push_u32(&mut cmd, 0xffff_ff22);
    push_u32(&mut cmd, 0x6366_f1ff);
    push_f32(&mut cmd, 2.0);
    // 3: circle
    cmd.push(4);
    for v in [340.0f32, 56.0, 28.0] {
        push_f32(&mut cmd, v);
    }
    push_u32(&mut cmd, 0x38bd_f8cc);
    push_u32(&mut cmd, 0);
    push_f32(&mut cmd, 0.0);
    // 4: line
    cmd.push(5);
    for v in [44.0f32, 132.0, 280.0, 132.0] {
        push_f32(&mut cmd, v);
    }
    push_u32(&mut cmd, 0xa5b4_fcff);
    push_f32(&mut cmd, 2.0);
    // 5: TTF text
    cmd.push(7);
    push_i32(&mut cmd, 0);
    for v in [44.0f32, 92.0, 36.0] {
        push_f32(&mut cmd, v);
    }
    push_u32(&mut cmd, 0xf8fa_fcff);
    push_f32(&mut cmd, 310.0);
    push_f32(&mut cmd, 1.2);
    push_u32(&mut cmd, 2);
    cmd.push(0);
    let txt = b"Hello Mote";
    push_u32(&mut cmd, txt.len() as u32);
    cmd.extend_from_slice(txt);
    // 6: builtin fallback text
    cmd.push(7);
    push_i32(&mut cmd, -1);
    for v in [44.0f32, 162.0, 18.0] {
        push_f32(&mut cmd, v);
    }
    push_u32(&mut cmd, 0x94a3_b8ff);
    push_f32(&mut cmd, 310.0);
    push_f32(&mut cmd, 1.2);
    push_u32(&mut cmd, 1);
    cmd.push(0);
    let sub = b"DYNAMIC OG";
    push_u32(&mut cmd, sub.len() as u32);
    cmd.extend_from_slice(sub);

    let im = draw::render(400, 200, &cmd).unwrap();
    assert_eq!((im.w, im.h), (400, 200));
    // Top-left pixel matches gradient start (~#0f172a), bottom-right matches gradient end (~#1e1b4b).
    assert!(im.data[0].abs_diff(0x0f) <= 2 && im.data[2].abs_diff(0x2a) <= 2);
    let last = (400 * 200 - 1) * 4;
    assert!(im.data[last].abs_diff(0x1e) <= 2 && im.data[last + 2].abs_diff(0x4b) <= 2);
    // Circle center (340, 56) was tinted cyan (#38bdf8).
    let cpx = (56 * 400 + 340) * 4;
    assert!(im.data[cpx + 2] > 180, "circle pixel: {:?}", &im.data[cpx..cpx + 4]);
    // Encodes cleanly to a valid PNG and decodes back bit-identically.
    let encoded = png::encode(&im).unwrap();
    let decoded = decode(&encoded).unwrap();
    assert_eq!(decoded, im);
}
