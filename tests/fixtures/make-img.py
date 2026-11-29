#!/usr/bin/env python3
"""Makes tests/fixtures/img: pictures written by other software, with the
pixels each should decode to. Run by hand when the set should change; the
tests only read what it left. Needs libjpeg's cjpeg and djpeg on the path.

  *.png + *.rgba   PNGs written here (Python's zlib), every colour type, bit
                   depth and filter, plain and interlaced; the .rgba is the
                   8-bit RGBA the decoder should give.
  *.jpg + *.ppm    JPEGs from cjpeg, and what djpeg makes of each.
"""
import os, struct, subprocess, zlib

out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "img")
os.makedirs(out, exist_ok=True)


def rand(seed):
    x = seed
    while True:
        x = (x * 1664525 + 1013904223) & 0xFFFFFFFF
        yield x >> 24


# ---------------- PNG ----------------
W, H = 19, 13


def chunk(kind, body):
    return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))


def paeth(a, b, c):
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    return a if pa <= pb and pa <= pc else b if pb <= pc else c


def filtered(rows, step):
    """Each row with a filter, cycling through all five."""
    o, prev = b"", bytes(len(rows[0])) if rows else b""
    for n, row in enumerate(rows):
        f = n % 5
        line = bytearray()
        for i, v in enumerate(row):
            a = row[i - step] if i >= step else 0
            b = prev[i]
            c = prev[i - step] if i >= step else 0
            line.append((v - [0, a, b, (a + b) // 2, paeth(a, b, c)][f]) & 255)
        o += bytes([f]) + bytes(line)
        prev = row
    return o


def pack(samples, depth):
    """A row of samples (ints of `depth` bits) as bytes."""
    if depth == 16:
        return b"".join(struct.pack(">H", s) for s in samples)
    if depth == 8:
        return bytes(samples)
    o, acc, n = bytearray(), 0, 0
    for s in samples:
        acc = acc << depth | s
        n += depth
        if n == 8:
            o.append(acc)
            acc = n = 0
    if n:
        o.append(acc << (8 - n))
    return bytes(o)


ADAM = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)]


def png(name, kind, depth, px, lace=False, pal=None, trns=None):
    """px(x, y) gives the samples of one pixel, as stored."""
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[kind]
    step = max(1, channels * depth // 8)
    raw = b""
    for x0, y0, dx, dy in ADAM if lace else [(0, 0, 1, 1)]:
        rows = []
        for y in range(y0, H, dy):
            samples = [s for x in range(x0, W, dx) for s in px(x, y)]
            if samples:
                rows.append(pack(samples, depth))
        raw += filtered(rows, step)
    z = zlib.compress(raw, 9)
    body = chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, depth, kind, 0, 0, 1 if lace else 0))
    body += chunk(b"gAMA", struct.pack(">I", 45455))
    if pal:
        body += chunk(b"PLTE", b"".join(bytes(p[:3]) for p in pal))
    if trns is not None:
        body += chunk(b"tRNS", trns)
    # The data in three pieces, as encoders that stream do.
    third = len(z) // 3
    for part in (z[:third], z[third : 2 * third], z[2 * third :]):
        body += chunk(b"IDAT", part)
    body += chunk(b"IEND", b"")
    open(os.path.join(out, name + ".png"), "wb").write(b"\x89PNG\r\n\x1a\n" + body)

    # What it should decode to.
    top = (1 << depth) - 1
    wide = lambda v: v >> 8 if depth == 16 else v * 255 // top
    o = bytearray()
    for y in range(H):
        for x in range(W):
            s = px(x, y)
            if kind == 0:
                a = 0 if trns is not None and s[0] == struct.unpack(">H", trns)[0] else 255
                o += bytes([wide(s[0])] * 3 + [a])
            elif kind == 2:
                a = 0 if trns is not None and tuple(s) == struct.unpack(">HHH", trns) else 255
                o += bytes([wide(v) for v in s] + [a])
            elif kind == 3:
                p = pal[s[0]]
                o += bytes(p[:3]) + bytes([trns[s[0]] if trns is not None and s[0] < len(trns) else 255])
            elif kind == 4:
                o += bytes([wide(s[0])] * 3 + [wide(s[1])])
            else:
                o += bytes(wide(v) for v in s)
    open(os.path.join(out, name + ".rgba"), "wb").write(bytes(o))


r = rand(11)
noise = [[next(r) for _ in range(W)] for _ in range(H)]
for depth in (8, 16):
    top = (1 << depth) - 1
    g = lambda x, y, m=top: (x * m // (W - 1) + noise[y][x] * m // 2040) % (m + 1)
    png(f"grey{depth}", 0, depth, lambda x, y: [g(x, y)])
    png(f"rgb{depth}", 2, depth, lambda x, y: [g(x, y), g(W - 1 - x, y), (y * top // (H - 1))])
    png(f"greya{depth}", 4, depth, lambda x, y: [g(x, y), y * top // (H - 1)])
    png(f"rgba{depth}", 6, depth, lambda x, y: [g(x, y), g(W - 1 - x, y), y * top // (H - 1), x * top // (W - 1)])
    png(f"rgba{depth}-laced", 6, depth, lambda x, y: [g(x, y), g(W - 1 - x, y), y * top // (H - 1), x * top // (W - 1)], lace=True)
for depth in (1, 2, 4):
    top = (1 << depth) - 1
    png(f"grey{depth}", 0, depth, lambda x, y: [(x + y * 3 + noise[y][x] // 64) & top])
    png(f"grey{depth}-laced", 0, depth, lambda x, y: [(x + y * 3 + noise[y][x] // 64) & top], lace=True)
r = rand(5)
palette = [(next(r), next(r), next(r)) for _ in range(256)]
for depth in (1, 2, 4, 8):
    n = 1 << depth
    png(f"pal{depth}", 3, depth, lambda x, y: [(x * 7 + y * 5 + noise[y][x] // 32) % n], pal=palette[:n])
png("pal8-clear", 3, 8, lambda x, y: [(x * 7 + y * 5) % 200], pal=palette[:200], trns=bytes((i * 3) % 256 for i in range(120)))
png("pal4-laced", 3, 4, lambda x, y: [(x * 7 + y * 5) % 16], pal=palette[:16], lace=True, trns=bytes([0, 128]))
png("grey8-key", 0, 8, lambda x, y: [(x * 13) % 256], trns=struct.pack(">H", 26))
png("rgb8-key", 2, 8, lambda x, y: [(x % 4) * 60, (y % 3) * 90, 7], trns=struct.pack(">HHH", 60, 90, 7))
png("rgb16-key", 2, 16, lambda x, y: [(x % 4) * 6000, (y % 3) * 9000, 7], trns=struct.pack(">HHH", 6000, 9000, 7))

# ---------------- JPEG ----------------
JW, JH = 53, 41
r = rand(3)
ppm = bytearray()
for y in range(JH):
    for x in range(JW):
        n = next(r) // 16
        inside = (x - 30) ** 2 + (y - 18) ** 2 < 120
        red = 230 if inside else x * 255 // (JW - 1)
        green = 40 if inside else y * 255 // (JH - 1)
        blue = 60 if inside else 255 - (x + y) * 255 // (JW + JH - 2)
        ppm += bytes([min(255, red + n), min(255, green + n), max(0, blue - n)])
src = os.path.join(out, "source.ppm")
open(src, "wb").write(b"P6\n%d %d\n255\n" % (JW, JH) + bytes(ppm))

for name, flags in {
    "base420": ["-sample", "2x2"],
    "base444": ["-sample", "1x1"],
    "base422": ["-sample", "2x1"],
    "base440": ["-sample", "1x2"],
    "base411": ["-sample", "4x1"],
    "prog420": ["-progressive", "-sample", "2x2"],
    "prog444": ["-progressive", "-sample", "1x1"],
    "prog422-restart": ["-progressive", "-sample", "2x1", "-restart", "2"],
    "restart-rows": ["-restart", "1", "-sample", "2x2"],
    "restart-blocks": ["-restart", "3B", "-sample", "1x1"],
    "grey": ["-grayscale"],
    "grey-prog": ["-grayscale", "-progressive"],
    "fixed-tables": ["-quality", "40"],
    "q100": ["-quality", "100", "-sample", "1x1"],
    "arithmetic": ["-arithmetic"],
}.items():
    extra = [] if name == "fixed-tables" or name == "arithmetic" else ["-optimize"]
    jpg = os.path.join(out, name + ".jpg")
    subprocess.run(["cjpeg", "-quality", "85", *extra, *flags, "-outfile", jpg, src], check=True)
    if name != "arithmetic":
        subprocess.run(["djpeg", "-ppm", "-outfile", os.path.join(out, name + ".ppm"), jpg], check=True)
print(len(os.listdir(out)), "files in", out)
