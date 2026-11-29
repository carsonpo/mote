#!/usr/bin/env python3
"""Makes tests/fixtures/img/formats: TIFF, GIF and BMP files written here, by
encoders that share nothing with the battery (Python and its zlib only), and
the pixels each should decode to. Run by hand when the set should change; the
tests only read what it left. `make-webp.real.mjs` beside it makes the WebP
ones with Chrome's encoder, and the `sips-*` and `tiffutil-*` files come from
macOS's `sips` and `tiffutil` (skipped where there are none).

A file's name starts with the picture it holds:
  rgb rgba grey pal bw    8 bits a sample; should decode to <name>.rgba
  rgb16 rgba16 grey16     16 bits; <name>.raw is 16-bit RGBA, low byte first,
                          and its 8-bit decode is the high byte of each
  palkey                  pal with its first colour clear
moving.gif is three frames (moving.rgba: each whole, one after another).
The raw files (fake.dng, fake.arw, fake.rw2, fake.raf) are made up: a real
JPEG preview inside the directories a camera would write, and no sensor data
worth the name.
"""
import os, struct, subprocess, zlib

here = os.path.dirname(os.path.abspath(__file__))
W, H = 23, 17


def rand(seed):
    x = seed
    while True:
        x = (x * 1664525 + 1013904223) & 0xFFFFFFFF
        yield x >> 16


def write(name, data):
    with open(os.path.join(here, name), "wb") as f:
        f.write(bytes(data))


# ---------------- the pictures ----------------
noise = rand(7)
rgb16 = []  # rows of (r, g, b, a) in 16 bits
for y in range(H):
    row = []
    for x in range(W):
        n = next(noise)
        disc = (x - 8) ** 2 + (y - 8) ** 2 < 30
        r = 60000 if disc else x * 65535 // (W - 1)
        g = 9000 + n % 3000 if disc else y * 65535 // (H - 1)
        b = (n if (x + y) % 3 == 0 else 65535 - (x + y) * 1600) & 0xFFFF
        a = 0 if x < 4 and y < 3 else (0x8080 if x > 15 and y > 10 else 65535)
        row.append((r, g, b, a))
    rgb16.append(row)

flat = lambda rows: [p for row in rows for p in row]
hi = lambda v: v >> 8
RGBA16 = flat(rgb16)
RGB16 = [(r, g, b, 65535) for r, g, b, a in RGBA16]
GREY16 = [((r + g + b) // 3,) * 3 + (65535,) for r, g, b, a in RGBA16]
RGBA8 = [tuple(map(hi, p)) for p in RGBA16]
RGB8 = [tuple(map(hi, p)) for p in RGB16]
GREY8 = [tuple(map(hi, p)) for p in GREY16]
# Sixteen colours, and which each pixel is.
PALETTE = [(i * 17, 255 - i * 13, (i * 67) % 256) for i in range(16)]
PAL_IDX = [(x // 2 + y * 3 + (next(noise) % 2)) % 16 for y in range(H) for x in range(W)]
PAL = [PALETTE[i] + (255,) for i in PAL_IDX]
PALKEY = [(0, 0, 0, 0) if i == 0 else PALETTE[i] + (255,) for i in PAL_IDX]
BW_IDX = [1 if ((x // 3) + (y // 2)) % 2 else 0 for y in range(H) for x in range(W)]
BW = [(255, 255, 255, 255) if i else (0, 0, 0, 255) for i in BW_IDX]

write("rgb.rgba", [c for p in RGB8 for c in p])
write("rgba.rgba", [c for p in RGBA8 for c in p])
write("grey.rgba", [c for p in GREY8 for c in p])
write("pal.rgba", [c for p in PAL for c in p])
write("palkey.rgba", [c for p in PALKEY for c in p])
write("bw.rgba", [c for p in BW for c in p])
for name, px in (("rgb16", RGB16), ("rgba16", RGBA16), ("grey16", GREY16)):
    write(name + ".raw", b"".join(struct.pack("<4H", *p) for p in px))
    write(name + ".rgba", [hi(c) for p in px for c in p])


# ---------------- LZW, PackBits ----------------
def lzw(data, lit, tiff):
    """Codes that grow from lit+1 bits to 12. A TIFF packs them high bit
    first and widens one code early; a GIF low bit first."""
    clear, end = 1 << lit, (1 << lit) + 1
    codes, widths = [], []
    table = {bytes([i]): i for i in range(clear)}
    width, nxt = lit + 1, end + 1
    codes.append(clear)
    widths.append(width)
    cur = b""
    for v in data:
        seq = cur + bytes([v])
        if seq in table:
            cur = seq
            continue
        codes.append(table[cur])
        widths.append(width)
        table[seq] = nxt
        nxt += 1
        if nxt + (1 if tiff else 0) > (1 << width) and width < 12:
            width += 1
        if nxt >= 4094:
            codes.append(clear)
            widths.append(width)
            table = {bytes([i]): i for i in range(clear)}
            width, nxt = lit + 1, end + 1
        cur = bytes([v])
    if cur:
        codes.append(table[cur])
        widths.append(width)
        # (The reader has added one more code by now, which may widen the next.)
        nxt += 1
        if nxt + (1 if tiff else 0) > (1 << width) and width < 12:
            width += 1
    codes.append(end)
    widths.append(width)
    out, acc, n = bytearray(), 0, 0
    for c, w in zip(codes, widths):
        if tiff:
            acc = (acc << w) | c
            n += w
            while n >= 8:
                out.append((acc >> (n - 8)) & 255)
                n -= 8
        else:
            acc |= c << n
            n += w
            while n >= 8:
                out.append(acc & 255)
                acc >>= 8
                n -= 8
    if n:
        out.append((acc << (8 - n)) & 255 if tiff else acc & 255)
    return bytes(out)


def packbits(row):
    out, i = bytearray(), 0
    while i < len(row):
        run = 1
        while i + run < len(row) and row[i + run] == row[i] and run < 128:
            run += 1
        if run > 1:
            out += bytes([257 - run, row[i]])
            i += run
            continue
        j = i
        while j < len(row) and j - i < 128 and not (j + 1 < len(row) and row[j] == row[j + 1]):
            j += 1
        out += bytes([j - i - 1]) + bytes(row[i:j])
        i = j
    return bytes(out)


# ---------------- TIFF ----------------
SIZE = {1: 1, 2: 1, 3: 2, 4: 4, 5: 8, 7: 1, 11: 4}


class Tiff:
    """A file being put together: data first, then directories."""

    def __init__(self, big=False, magic=42):
        self.e = ">" if big else "<"
        self.out = bytearray((b"MM" if big else b"II") + struct.pack(self.e + "HI", magic, 0))

    def put(self, data):
        if len(self.out) % 2:
            self.out.append(0)
        at = len(self.out)
        self.out += data
        return at

    def value(self, kind, vals):
        if kind in (2, 7):
            return bytes(vals)
        if kind == 5:
            return b"".join(struct.pack(self.e + "II", *v) for v in vals)
        return b"".join(struct.pack(self.e + {1: "B", 3: "H", 4: "I", 11: "f"}[kind], v) for v in vals)

    def ifd(self, entries, link=True):
        """entries: (tag, type, values). Says where the directory is; `link`
        makes it the file's first (or hangs it after the last one linked)."""
        fields = []
        for tag, kind, vals in sorted(entries):
            data = self.value(kind, vals)
            count = len(data) // SIZE[kind]
            if len(data) <= 4:
                fields.append(struct.pack(self.e + "HHI", tag, kind, count) + data.ljust(4, b"\0"))
            else:
                fields.append(struct.pack(self.e + "HHII", tag, kind, count, self.put(data)))
        at = self.put(struct.pack(self.e + "H", len(fields)) + b"".join(fields) + b"\0\0\0\0")
        if link:
            spot = getattr(self, "last", 4)
            self.out[spot : spot + 4] = struct.pack(self.e + "I", at)
            self.last = at + 2 + 12 * len(fields)
        return at


def samples(px, chans, bits, big, white0=False):
    """Rows of pixels (tuples) as the bytes a TIFF stores, `chans` samples each."""
    rows = []
    for y in range(len(px)):
        if bits < 8:
            acc, n, row = 0, 0, bytearray()
            for p in px[y]:
                acc = (acc << bits) | p[0]
                n += bits
                while n >= 8:
                    row.append((acc >> (n - 8)) & 255)
                    n -= 8
            if n:
                row.append((acc << (8 - n)) & 255)
            rows.append(bytes(row))
        elif bits == 8:
            rows.append(bytes(c for p in px[y] for c in p[:chans]))
        elif bits == 16:
            rows.append(b"".join(struct.pack((">" if big else "<") + "H", c) for p in px[y] for c in p[:chans]))
        else:
            rows.append(b"".join(struct.pack((">" if big else "<") + "f", c / 65535) for p in px[y] for c in p[:chans]))
    return rows


def predict(row, chans, bits, big):
    if bits == 8:
        return bytes((row[i] - (row[i - chans] if i >= chans else 0)) & 255 for i in range(len(row)))
    e = (">" if big else "<") + "%dH" % (len(row) // 2)
    v = struct.unpack(e, row)
    return struct.pack(e, *[(v[i] - (v[i - chans] if i >= chans else 0)) & 0xFFFF for i in range(len(v))])


def squeeze(data, comp):
    return {1: lambda d: d, 5: lambda d: lzw(d, 8, True), 8: lambda d: zlib.compress(d), 32773: lambda d: b"".join(packbits(d[i : i + 64]) for i in range(0, len(d), 64))}[comp](data)


def tiff(name, px, chans, bits, photo, comp=1, big=False, pred=False, strip=None, tile=None, planar=False, extra=None, cmap=None, more=(), w=W, h=H, kind=1):
    """px: a flat list of pixel tuples, already what should be stored."""
    t = Tiff(big)
    rows2d = [px[y * w : (y + 1) * w] for y in range(h)]
    planes = [[[(p[c],) for p in row] for row in rows2d] for c in range(chans)] if planar else [rows2d]
    per = 1 if planar else chans
    offs, counts = [], []
    for plane in planes:
        if tile:
            tw, th = tile
            for ty in range(0, h, th):
                for tx in range(0, w, tw):
                    blank = (0,) * per
                    block = [[plane[y][x] if y < h and x < w else blank for x in range(tx, tx + tw)] for y in range(ty, ty + th)]
                    rows = samples(block, per, bits, big)
                    if pred:
                        rows = [predict(r, per, bits, big) for r in rows]
                    data = squeeze(b"".join(rows), comp)
                    offs.append(t.put(data))
                    counts.append(len(data))
        else:
            n = strip or h
            for y0 in range(0, h, n):
                rows = samples(plane[y0 : y0 + n], per, bits, big)
                if pred:
                    rows = [predict(r, per, bits, big) for r in rows]
                data = squeeze(b"".join(rows), comp)
                offs.append(t.put(data))
                counts.append(len(data))
    e = [(256, 3, [w]), (257, 3, [h]), (258, 3, [bits] * chans), (259, 3, [comp]), (262, 3, [photo]), (277, 3, [chans]), (284, 3, [2 if planar else 1])]
    if tile:
        e += [(322, 3, [tile[0]]), (323, 3, [tile[1]]), (324, 4, offs), (325, 4, counts)]
    else:
        e += [(273, 4, offs), (278, 3, [strip or h]), (279, 4, counts)]
    if pred:
        e.append((317, 3, [2]))
    if extra is not None:
        e.append((338, 3, [extra]))
    if cmap:
        e.append((320, 3, cmap))
    if kind != 1:
        e.append((339, 3, [kind] * chans))
    t.ifd(e + list(more))
    write(name, t.out)


tiff("rgb-plain.tif", RGB8, 3, 8, 2)
tiff("rgb-motorola.tif", RGB8, 3, 8, 2, big=True, strip=4)
tiff("rgb-lzw.tif", RGB8, 3, 8, 2, comp=5)
tiff("rgb-lzw-predicted.tif", RGB8, 3, 8, 2, comp=5, pred=True, strip=6)
tiff("rgb-deflate-tiles.tif", RGB8, 3, 8, 2, comp=8, pred=True, tile=(16, 16))
tiff("rgb-packbits.tif", RGB8, 3, 8, 2, comp=32773, strip=5)
tiff("rgb-planes.tif", RGB8, 3, 8, 2, comp=5, planar=True, strip=7)
tiff("rgba-alpha.tif", RGBA8, 4, 8, 2, comp=8, extra=2)
tiff("rgba-planes-tiles.tif", RGBA8, 4, 8, 2, comp=32773, planar=True, tile=(16, 16), extra=2)
# Alpha multiplied in, as most writers store it.
tiff("rgba-multiplied.tif", [tuple((c * p[3] + 127) // 255 for c in p[:3]) + (p[3],) for p in RGBA8], 4, 8, 2, extra=1)
tiff("rgb16-deflate.tif", RGB16, 3, 16, 2, comp=8, pred=True)
tiff("rgb16-motorola.tif", RGB16, 3, 16, 2, big=True, strip=3)
tiff("rgb16-motorola-predicted.tif", RGB16, 3, 16, 2, big=True, comp=5, pred=True)
tiff("rgb16-float.tif", RGB16, 3, 32, 2, comp=8, kind=3)
tiff("rgba16-lzw.tif", RGBA16, 4, 16, 2, comp=5, pred=True, extra=2, tile=(16, 16))
tiff("grey-plain.tif", GREY8, 1, 8, 1)
tiff("grey-white0.tif", [(255 - p[0],) for p in GREY8], 1, 8, 0, comp=5)
tiff("grey16-motorola.tif", GREY16, 1, 16, 1, big=True, comp=8)
tiff("bw-bits.tif", [(1 - i,) for i in BW_IDX], 1, 1, 0, comp=32773)
# The colour map: every red, then every green, then every blue.
cmap = lambda n, scale: [PALETTE[i][k] * scale if i < 16 else 0 for k in range(3) for i in range(n)]
tiff("pal-4.tif", [(i,) for i in PAL_IDX], 1, 4, 3, comp=5, cmap=cmap(16, 257))
tiff("pal-8.tif", [(i,) for i in PAL_IDX], 1, 8, 3, cmap=cmap(256, 257), strip=5)
# (Some writers fill the map with 8-bit values.)
tiff("pal-8bitmap.tif", [(i,) for i in PAL_IDX], 1, 4, 3, cmap=cmap(16, 1))


# ---------------- a colour profile, version 2 ----------------
def matrix_for(xy, white):
    """Primaries (x, y each) and a white point to the XYZ columns a profile
    stores: scaled to add up to white, then Bradford's adaptation to D50."""

    def inv(m):
        a, b, c, d, e, f, g, h, i = [v for r in m for v in r]
        det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
        return [[(e * i - f * h) / det, (c * h - b * i) / det, (b * f - c * e) / det], [(f * g - d * i) / det, (a * i - c * g) / det, (c * d - a * f) / det], [(d * h - e * g) / det, (b * g - a * h) / det, (a * e - b * d) / det]]

    def mul(m, n):
        return [[sum(m[i][k] * n[k][j] for k in range(3)) for j in range(3)] for i in range(3)]

    def vec(m, v):
        return [sum(m[i][k] * v[k] for k in range(3)) for i in range(3)]

    xyz = lambda x, y: [x / y, 1, (1 - x - y) / y]
    cols = [xyz(*xy[0:2]), xyz(*xy[2:4]), xyz(*xy[4:6])]
    m = [[cols[j][i] for j in range(3)] for i in range(3)]
    wp = xyz(*white)
    s = vec(inv(m), wp)
    m = [[m[i][j] * s[j] for j in range(3)] for i in range(3)]
    brad = [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]]
    d50 = [0.9642, 1.0, 0.8249]
    src, dst = vec(brad, wp), vec(brad, d50)
    gain = [[dst[i] / src[i] if i == j else 0 for j in range(3)] for i in range(3)]
    return mul(mul(inv(brad), mul(gain, brad)), m)


def profile(title, xy, white, curve):
    """An ICC version 2 profile: a matrix and one curve (a list of 16-bit values, or a gamma)."""
    fixed = lambda v: struct.pack(">i", int(round(v * 65536)))
    m = matrix_for(xy, white)
    desc = b"desc\0\0\0\0" + struct.pack(">I", len(title) + 1) + title.encode() + b"\0" + b"\0" * 78
    if isinstance(curve, list):
        trc = b"curv\0\0\0\0" + struct.pack(">I", len(curve)) + b"".join(struct.pack(">H", v) for v in curve)
    else:
        trc = b"curv\0\0\0\0" + struct.pack(">I", 1) + struct.pack(">H", int(round(curve * 256)))
    col = lambda j: b"XYZ \0\0\0\0" + fixed(m[0][j]) + fixed(m[1][j]) + fixed(m[2][j])
    tags = [(b"desc", desc), (b"cprt", b"text\0\0\0\0free\0"), (b"wtpt", b"XYZ \0\0\0\0" + fixed(0.9505) + fixed(1) + fixed(1.089)), (b"rXYZ", col(0)), (b"gXYZ", col(1)), (b"bXYZ", col(2)), (b"rTRC", trc), (b"gTRC", trc), (b"bTRC", trc)]
    head = bytearray(128)
    head[8:12] = b"\x02\x40\0\0"
    head[12:24] = b"mntrRGB XYZ "
    head[36:40] = b"acsp"
    head[68:80] = fixed(0.9642) + fixed(1) + fixed(0.8249)
    table, body, at = b"", b"", 128 + 4 + 12 * len(tags)
    seen = {}
    for name, data in tags:
        if data not in seen:
            seen[data] = (at + len(body), len(data))
            body += data + b"\0" * (-len(data) % 4)
        table += name + struct.pack(">II", *seen[data])
    out = bytes(head) + struct.pack(">I", len(tags)) + table + body
    return struct.pack(">I", len(out)) + out[4:]


def srgb_curve(n):
    f = lambda x: x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4
    return [int(round(f(i / (n - 1)) * 65535)) for i in range(n)]


D65 = (0.3127, 0.3290)
P3 = profile("A wide screen", (0.68, 0.32, 0.265, 0.69, 0.15, 0.06), D65, srgb_curve(1024))
ADOBE = profile("Opal", (0.64, 0.33, 0.21, 0.71, 0.15, 0.06), D65, 563 / 256)
ODD = profile("An odd one", (0.60, 0.35, 0.25, 0.65, 0.14, 0.08), D65, 2.0)
write("p3.icc", P3)
write("adobe.icc", ADOBE)
write("odd.icc", ODD)


# ---------------- what a camera writes ----------------
def exif_block(big, turn, extra=()):
    """A TIFF that is only directories: the camera's, and where it was."""
    t = Tiff(big)
    cam = t.ifd([(33434, 5, [(1, 250)]), (33437, 5, [(28, 10)]), (34855, 3, [400]), (36867, 2, b"2024:05:17 14:03:22\0"), (37385, 3, [1]), (37386, 5, [(35, 1)]), (41989, 3, [52]), (42036, 2, b"Sums 35mm f/2\0"), (37380, 5, [(0, 1)])], link=False)
    gps = t.ifd([(1, 2, b"S\0"), (2, 5, [(33, 1), (51, 1), (2532, 100)]), (3, 2, b"E\0"), (4, 5, [(151, 1), (12, 1), (3600, 100)]), (5, 1, [0]), (6, 5, [(58, 1)])], link=False)
    t.ifd([(271, 2, b"Mote \0"), (272, 2, b"Fixture One\0"), (274, 3, [turn]), (305, 2, b"make.py\0"), (306, 2, b"2024:05:18 09:00:00\0"), (315, 2, b"A. Tester\0"), (33432, 2, b"(c) nobody\0"), (34665, 4, [cam]), (34853, 4, [gps])] + list(extra))
    return bytes(t.out)


def segment(marker, body):
    return bytes([0xFF, marker]) + struct.pack(">H", len(body) + 2) + body


jpg = open(os.path.join(here, "..", "base444.jpg"), "rb").read()
# (Its size is in its frame header: height, then width.)
JH, JW = struct.unpack(">HH", jpg[jpg.index(b"\xff\xc0") + 5 :][:4])
# The same JPEG with what a camera adds: Exif (lying on its side) and a profile in two pieces.
write("exif.jpg", jpg[:2] + segment(0xE1, b"Exif\0\0" + exif_block(True, 6)) + segment(0xE2, b"ICC_PROFILE\0\x01\x02" + P3[:300]) + segment(0xE2, b"ICC_PROFILE\0\x02\x02" + P3[300:]) + jpg[2:])
tiff("rgb-exif.tif", RGB8, 3, 8, 2, comp=5, more=[(274, 3, [3]), (34675, 7, ADOBE), (271, 2, b"Mote\0"), (272, 2, b"Fixture Two\0")])
tiff("rgb16-profiled.tif", RGB16, 3, 16, 2, comp=8, pred=True, more=[(34675, 7, P3)])
# A JPEG as a TIFF's one strip.
t = Tiff()
at = t.put(jpg)
t.ifd([(256, 3, [JW]), (257, 3, [JH]), (258, 3, [8, 8, 8]), (259, 3, [7]), (262, 3, [6]), (277, 3, [3]), (273, 4, [at]), (278, 3, [JH]), (279, 4, [len(jpg)])])
write("jpeg-inside.tif", t.out)


def png_chunk(kind, body):
    return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))


def png(px, deep, extra):
    rows = b"".join(b"\0" + b"".join(struct.pack(">4H", *p) if deep else bytes(p) for p in px[y * W : (y + 1) * W]) for y in range(H))
    return b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 16 if deep else 8, 6, 0, 0, 0)) + extra + png_chunk(b"IDAT", zlib.compress(rows)) + png_chunk(b"IEND", b"")


write("rgba16-profiled.png", png(RGBA16, True, png_chunk(b"iCCP", b"wide\0\0" + zlib.compress(P3)) + png_chunk(b"eXIf", exif_block(False, 1))))
write("rgba-srgb.png", png(RGBA8, False, png_chunk(b"sRGB", b"\0") + png_chunk(b"gAMA", struct.pack(">I", 45455))))
# A gamma and primaries that are Adobe RGB's, and ones that are nobody's.
chrm = lambda *v: png_chunk(b"cHRM", b"".join(struct.pack(">I", int(round(x * 100000))) for x in v))
write("rgba-gamma.png", png(RGBA8, False, png_chunk(b"gAMA", struct.pack(">I", 45470)) + chrm(0.3127, 0.3290, 0.64, 0.33, 0.21, 0.71, 0.15, 0.06)))
write("rgba-gamma-odd.png", png(RGBA8, False, png_chunk(b"gAMA", struct.pack(">I", 50000)) + chrm(0.3127, 0.3290, 0.60, 0.35, 0.25, 0.65, 0.14, 0.08)))

# ---------------- raw files, made up ----------------
thumb = samples([RGB8[y * W : y * W + 8] for y in range(6)], 3, 8, False)
sensor = b"".join(struct.pack("<H", (x * 97 + y * 31) % 4096) for y in range(6) for x in range(8))
# A DNG: a thumbnail first, and under it the sensor's data and a JPEG preview.
t = Tiff()
raw_at, thumb_at, jpg_at = t.put(sensor), t.put(b"".join(thumb)), t.put(jpg)
raw = t.ifd([(254, 4, [0]), (256, 3, [8]), (257, 3, [6]), (258, 3, [16]), (259, 3, [1]), (262, 3, [32803]), (277, 3, [1]), (273, 4, [raw_at]), (278, 3, [6]), (279, 4, [len(sensor)])], link=False)
pre = t.ifd([(254, 4, [1]), (256, 3, [JW]), (257, 3, [JH]), (258, 3, [8, 8, 8]), (259, 3, [7]), (262, 3, [6]), (277, 3, [3]), (273, 4, [jpg_at]), (278, 3, [JH]), (279, 4, [len(jpg)])], link=False)
cam = t.ifd([(33434, 5, [(1, 8000)]), (33437, 5, [(56, 10)]), (34855, 3, [100]), (36867, 2, b"2025:01:02 03:04:05\0"), (37386, 5, [(85, 1)])], link=False)
t.ifd([(254, 4, [1]), (256, 3, [8]), (257, 3, [6]), (258, 3, [8, 8, 8]), (259, 3, [1]), (262, 3, [2]), (277, 3, [3]), (273, 4, [thumb_at]), (278, 3, [6]), (279, 4, [len(b"".join(thumb))]), (271, 2, b"Mote\0"), (272, 2, b"Raw One\0"), (274, 3, [8]), (330, 4, [raw, pre]), (34665, 4, [cam]), (50706, 1, [1, 4, 0, 0])])
write("fake.dng", t.out)
# Sony's: the preview named in the first directory (old-style), the sensor under it; high byte first to be awkward.
t = Tiff(big=True)
raw_at, jpg_at = t.put(sensor), t.put(jpg)
raw = t.ifd([(256, 3, [8]), (257, 3, [6]), (258, 3, [12]), (259, 3, [32767]), (262, 3, [32803]), (277, 3, [1]), (273, 4, [raw_at]), (279, 4, [len(sensor)])], link=False)
t.ifd([(254, 4, [1]), (259, 3, [6]), (271, 2, b"SONY\0"), (272, 2, b"Raw Two\0"), (274, 3, [1]), (330, 4, [raw]), (513, 4, [jpg_at]), (514, 4, [len(jpg)])])
write("fake.arw", t.out)
# Panasonic's: another number where 42 goes, and the JPEG as a value.
t = Tiff(magic=0x55)
t.ifd([(2, 3, [8]), (3, 3, [6]), (0x2E, 7, jpg), (271, 2, b"Panasonic\0"), (274, 3, [3])])
write("fake.rw2", t.out)
# Fuji's: its own header, which says where the JPEG is and how long.
head = bytearray(b"FUJIFILMCCD-RAW 0201FF159501X-Fixture".ljust(148, b"\0"))
head[84:92] = struct.pack(">II", 148, len(jpg))
write("fake.raf", bytes(head) + jpg + sensor)
# A raw with nothing to show.
t = Tiff()
raw_at = t.put(sensor)
t.ifd([(256, 3, [8]), (257, 3, [6]), (258, 3, [16]), (259, 3, [34713]), (262, 3, [32803]), (277, 3, [1]), (273, 4, [raw_at]), (279, 4, [len(sensor)]), (271, 2, b"NIKON\0")])
write("bare.nef", t.out)


# ---------------- GIF ----------------
def blocks(data):
    return b"".join(bytes([len(data[i : i + 255])]) + data[i : i + 255] for i in range(0, len(data), 255)) + b"\0"


def table(colours, n):
    return b"".join(bytes(c) for c in colours) + b"\0\0\0" * (n - len(colours))


def frame(idx, w, h, x=0, y=0, lit=4, local=None, laced=False, control=None):
    out = b""
    if control:
        dispose, delay, key = control
        out += b"\x21\xf9\x04" + bytes([dispose << 2 | (1 if key is not None else 0)]) + struct.pack("<H", delay) + bytes([key or 0, 0])
    flags = (0x80 | (len(local).bit_length() - 2) if local else 0) | (0x40 if laced else 0)
    if laced:
        rows = [idx[r * w : (r + 1) * w] for r in range(h)]
        order = list(range(0, h, 8)) + list(range(4, h, 8)) + list(range(2, h, 4)) + list(range(1, h, 2))
        idx = [v for r in order for v in rows[r]]
    out += b"\x2c" + struct.pack("<HHHHB", x, y, w, h, flags)
    if local:
        out += table(local, len(local))
    return out + bytes([lit]) + blocks(lzw(bytes(idx), lit, False))


screen = lambda version, colours: version + struct.pack("<HHBBB", W, H, 0x80 | 3, 0, 0) + table(colours, 16)
write("pal-87a.gif", screen(b"GIF87a", PALETTE) + frame(PAL_IDX, W, H) + b"\x3b")
write("pal-laced.gif", screen(b"GIF89a", PALETTE) + frame(PAL_IDX, W, H, laced=True) + b"\x3b")
write("palkey-clear.gif", screen(b"GIF89a", PALETTE) + frame(PAL_IDX, W, H, laced=True, control=(0, 0, 0)) + b"\x3b")
# Three frames: the whole picture; a patch with colours of its own that is
# taken back afterwards; a patch that is cleared afterwards. Then a fourth
# over what is left.
canvas = [list(p) for p in PALKEY]
shots = []
LOCAL = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (250, 250, 250)]


def lay(idx, w, h, x0, y0, colours, key):
    for j in range(h):
        for i in range(w):
            v = idx[j * w + i]
            if v != key:
                canvas[(y0 + j) * W + x0 + i] = list(colours[v]) + [255]


def shoot():
    shots.append(bytes(c for p in canvas for c in p))


moving = screen(b"GIF89a", PALETTE) + b"\x21\xff\x0bNETSCAPE2.0\x03\x01\0\0\0"
moving += frame(PAL_IDX, W, H, control=(1, 10, 0))
lay(PAL_IDX, W, H, 0, 0, PALETTE, 0)
shoot()
patch = [(i + j) % 4 for j in range(6) for i in range(9)]
moving += frame(patch, 9, 6, x=5, y=4, lit=2, local=LOCAL, control=(3, 25, 3))
kept = [p[:] for p in canvas]
lay(patch, 9, 6, 5, 4, LOCAL, 3)
shoot()
canvas = kept
patch2 = [(i * j) % 16 for j in range(5) for i in range(7)]
moving += frame(patch2, 7, 5, x=14, y=10, control=(2, 0, None))
lay(patch2, 7, 5, 14, 10, PALETTE, None)
shoot()
for j in range(5):
    for i in range(7):
        canvas[(10 + j) * W + 14 + i] = [0, 0, 0, 0]
patch3 = [5] * 12
moving += frame(patch3, 4, 3, x=1, y=1, control=(0, 7, None))
lay(patch3, 4, 3, 1, 1, PALETTE, None)
shoot()
write("moving.gif", moving + b"\x3b")
write("moving.rgba", b"".join(shots))


# ---------------- BMP ----------------
def bmp(name, rows, bits, comp=0, palette=None, masks=None, head=40, down=False, raw=None):
    """rows: each a row's bytes as stored (top first), without padding."""
    pad = lambda r: r + b"\0" * (-len(r) % 4)
    body = raw if raw is not None else b"".join(pad(r) for r in (rows if down else rows[::-1]))
    if head == 12:
        info = struct.pack("<IHHHH", 12, W, H, 1, bits)
        pal = b"".join(bytes(c[::-1]) for c in palette)
    else:
        info = struct.pack("<IiiHHIIiiII", head, W, -H if down else H, 1, bits, comp, len(body), 2835, 2835, len(palette or []), 0)
        if masks:
            info += b"".join(struct.pack("<I", m) for m in masks)
        info = info.ljust(head if head > 40 else len(info), b"\0")
        pal = b"".join(bytes(c[::-1]) + b"\0" for c in (palette or []))
    at = 14 + len(info) + len(pal)
    write(name, b"BM" + struct.pack("<IHHI", at + len(body), 0, 0, at) + info + pal + body)


row_of = lambda px, f: [b"".join(f(p) for p in px[y * W : (y + 1) * W]) for y in range(H)]
bits_of = lambda idx, bits: [samples([[(i,) for i in idx[y * W : (y + 1) * W]]], 1, bits, False)[0] for y in range(H)]
bmp("rgb-24.bmp", row_of(RGB8, lambda p: bytes([p[2], p[1], p[0]])), 24)
bmp("rgb-24-down.bmp", row_of(RGB8, lambda p: bytes([p[2], p[1], p[0]])), 24, down=True)
bmp("rgb-32.bmp", row_of(RGB8, lambda p: bytes([p[2], p[1], p[0], 0])), 32)
bmp("rgba-masks.bmp", row_of(RGBA8, lambda p: bytes([p[3], p[2], p[1], p[0]])), 32, comp=3, masks=[0xFF000000, 0xFF0000, 0xFF00, 0xFF], head=108)
bmp("pal-8.bmp", bits_of(PAL_IDX, 8), 8, palette=PALETTE)
bmp("pal-4.bmp", bits_of(PAL_IDX, 4), 4, palette=PALETTE)
bmp("pal-os2.bmp", bits_of(PAL_IDX, 4), 4, palette=PALETTE, head=12)
bmp("bw-1.bmp", bits_of(BW_IDX, 1), 1, palette=[(0, 0, 0), (255, 255, 255)])


def rle(idx, bits):
    """Runs where there are any, the rest as they are; each row ended, then the picture."""
    out = bytearray()
    for y in range(H - 1, -1, -1):
        row = idx[y * W : (y + 1) * W]
        i = 0
        while i < W:
            run = 1
            while i + run < W and row[i + run] == row[i] and run < 255:
                run += 1
            if run >= 3 or W - i < 3:
                out += bytes([run, row[i] if bits == 8 else row[i] * 17])
                i += run
                continue
            n = min(W - i, 5)
            part = row[i : i + n]
            if bits == 8:
                data = bytes(part)
            else:
                part = part + [0] * (n % 2)
                data = bytes(part[k] << 4 | part[k + 1] for k in range(0, len(part), 2))
            out += bytes([0, n]) + data + b"\0" * (len(data) % 2)
            i += n
        out += b"\0\0"
    return bytes(out + b"\0\1")


bmp("pal-rle8.bmp", None, 8, comp=1, palette=PALETTE, raw=rle(PAL_IDX, 8))
bmp("pal-rle4.bmp", None, 4, comp=2, palette=PALETTE, raw=rle(PAL_IDX, 4))
# 16 bits: five each (and one spare), and five-six-five by masks. What comes back is each field spread over 8 bits, to the nearest.
spread = lambda v, top: (v * 255 + top // 2) // top
five = lambda v: v >> 3
x555 = [(five(r), five(g), five(b)) for r, g, b, a in RGB8]
bmp("x555-16.bmp", row_of(x555, lambda p: struct.pack("<H", p[0] << 10 | p[1] << 5 | p[2])), 16)
write("x555.rgba", [c for p in x555 for c in (spread(p[0], 31), spread(p[1], 31), spread(p[2], 31), 255)])
r565 = [(r >> 3, g >> 2, b >> 3) for r, g, b, a in RGB8]
bmp("r565-16.bmp", row_of(r565, lambda p: struct.pack("<H", p[0] << 11 | p[1] << 5 | p[2])), 16, comp=3, masks=[0xF800, 0x07E0, 0x001F])
write("r565.rgba", [c for p in r565 for c in (spread(p[0], 31), spread(p[1], 63), spread(p[2], 31), 255)])

# ---------------- what other software writes ----------------
src = os.path.join(here, "..")
try:
    for out, args, of in (("sips-lzw.tif", ["-s", "format", "tiff", "-s", "formatOptions", "lzw"], "rgba8.png"), ("sips-plain.tif", ["-s", "format", "tiff"], "rgb8.png"), ("sips-16.tif", ["-s", "format", "tiff"], "rgb16.png"), ("sips.gif", ["-s", "format", "gif"], "pal8.png"), ("sips.bmp", ["-s", "format", "bmp"], "rgb8.png"), ("sips-alpha.bmp", ["-s", "format", "bmp"], "rgba8.png"), ("sips.avif", ["-s", "format", "avif"], "rgb8.png")):
        subprocess.run(["sips", *args, os.path.join(src, of), "--out", os.path.join(here, out)], check=True, capture_output=True)
    # (And PackBits from macOS's other TIFF tool.)
    subprocess.run(["tiffutil", "-packbits", os.path.join(here, "sips-plain.tif"), "-out", os.path.join(here, "tiffutil-packbits.tif")], check=True, capture_output=True)
except (FileNotFoundError, subprocess.CalledProcessError) as e:
    print("no sips here, so no sips-* files:", e)
print("made", len(os.listdir(here)), "files in", here)
