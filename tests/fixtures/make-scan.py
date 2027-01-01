#!/usr/bin/env python3
"""Makes tests/fixtures/scan: pictures of codes, and `expect.txt` saying what
each holds (file, kind, text). Run by hand when the set should change.

The barcodes are drawn here from the tables in batteries/scan/bars.fl, so on
their own they would only show that the reader agrees with itself; the
browser test (tests/scan.real.mjs) has the browser's own BarcodeDetector
read the same pictures, which shares no code with ours. The QR codes come
from a file of test vectors made by another QR library (a Go program, not part
of this repository): `qr.txt` holds all hundred as grids, and a few are drawn
as pictures. That file is JSON, a list of {"version", "size", "rows" (each row
of modules in hex), "text"}; give its path as the first argument or in
QR_VECTORS. Without it, qr.txt and the QR pictures are left as they are.

    python3 tests/fixtures/make-scan.py path/to/qr.json
"""
import json, os, re, struct, sys, zlib

here = os.path.dirname(os.path.abspath(__file__))
out = os.path.join(here, "scan")
os.makedirs(out, exist_ok=True)
src = open(os.path.join(here, "../../batteries/scan/bars.fl")).read()


def fn(name):
    return re.search(r"\nfn %s\(.*?\n}" % name, src, re.S).group(0)


def widths(name, n):
    digits = re.search(r'"(\d+)"', fn(name)).group(1)
    return [[int(c) for c in digits[i : i + n]] for i in range(0, len(digits), n)]


def bits(name):
    """A match's arms, turned round: {what it gives: the bits}."""
    return {int(v): int(k) for k, v in re.findall(r"(\d+) => (\d+),", fn(name))}


def in_order(name):
    return [b for _, b in sorted(bits(name).items())]


EAN = widths("ean_pat", 4)
FIRST = in_order("ean_first_digit")
C128 = widths("c128_pat", 6)
C39 = {chr(c): b for c, b in bits("c39_char").items()}
ITF = in_order("itf_digit")
assert len(EAN) == 10 and len(C128) == 106 and len(C39) == 44 and len(ITF) == 10


def png(rows, path):
    """rows: lists of grey 0-255."""
    h, w = len(rows), len(rows[0])
    raw = b"".join(b"\0" + bytes(r) for r in rows)
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 0, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def bars(widths, unit=3, height=80, margin=12, shade=False):
    """widths: runs starting with a bar. A picture with a margin all round."""
    line = [255] * (margin * unit)
    dark = True
    for w in widths:
        line += [0 if dark else 255] * (w * unit)
        dark = not dark
    line += [255] * (margin * unit)
    if shade:  # a shadow falling across it, and grey for black
        line = [max(0, min(255, int((v * 0.55 + 60) * (0.45 + 0.55 * i / len(line))))) for i, v in enumerate(line)]
    blank = [line[0] if not shade else 200] * len(line)
    return [blank] * 10 + [line] * height + [blank] * 10


def ean13(d):
    d = [int(c) for c in d]
    par = FIRST[d[0]]
    w = [1, 1, 1]
    for k in range(6):
        p = EAN[d[1 + k]]
        w += p[::-1] if par >> (5 - k) & 1 else p
    w += [1, 1, 1, 1, 1]
    for k in range(6):
        w += EAN[d[7 + k]]
    return w + [1, 1, 1]


def ean8(d):
    d = [int(c) for c in d]
    w = [1, 1, 1]
    for k in range(4):
        w += EAN[d[k]]
    w += [1, 1, 1, 1, 1]
    for k in range(4):
        w += EAN[d[4 + k]]
    return w + [1, 1, 1]


def check(digits):
    s = sum(int(c) * (3 if i % 2 == 0 else 1) for i, c in enumerate(reversed(digits)))
    return digits + str((10 - s % 10) % 10)


def code128(text, digits=False):
    if digits:
        codes = [105] + [int(text[i:i + 2]) for i in range(0, len(text), 2)]
    else:
        codes = [104] + [ord(c) - 32 for c in text]
    codes.append((codes[0] + sum(i * c for i, c in enumerate(codes[1:], 1))) % 103)
    w = []
    for c in codes:
        w += C128[c]
    return w + [2, 3, 3, 1, 1, 1, 2]


def code39(text):
    w = []
    for c in "*" + text + "*":
        bits = C39[c]
        w += [3 if bits >> (8 - i) & 1 else 1 for i in range(9)] + [1]
    return w[:-1]


def itf(d):
    w = [1, 1, 1, 1]
    for i in range(0, len(d), 2):
        a, b = ITF[int(d[i])], ITF[int(d[i + 1])]
        for k in range(5):
            w += [3 if a >> (4 - k) & 1 else 1, 3 if b >> (4 - k) & 1 else 1]
    return w + [3, 1, 1]


def turned(rows):
    return [list(r) for r in zip(*rows[::-1])]


expect = []
def put(name, kind, text, rows):
    png(rows, os.path.join(out, name))
    expect.append("%s\t%s\t%s" % (name, kind, text))

put("ean13.png", "ean_13", check("590123412345"), bars(ean13(check("590123412345"))))
put("upc.png", "ean_13", check("003600029145"), bars(ean13(check("003600029145")), unit=2))
put("ean8.png", "ean_8", check("9638507"), bars(ean8(check("9638507"))))
put("code128.png", "code_128", "Mote-128 ok", bars(code128("Mote-128 ok"), unit=2))
put("code128c.png", "code_128", "0123456789012345", bars(code128("0123456789012345", True)))
put("code39.png", "code_39", "MOTE-39", bars(code39("MOTE-39"), unit=2))
put("itf.png", "itf", "00012345678905", bars(itf("00012345678905")))
put("ean13-turned.png", "ean_13", check("400638133393"), turned(bars(ean13(check("400638133393")))))
put("ean13-shaded.png", "ean_13", check("978014300723"), bars(ean13(check("978014300723")), shade=True))

# QR: the vectors, as "size<TAB>rows in hex, comma-separated<TAB>text in hex".
vectors_file = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("QR_VECTORS")
vectors = json.load(open(vectors_file)) if vectors_file and os.path.exists(vectors_file) else None
if vectors:
    with open(os.path.join(out, "qr.txt"), "w") as f:
        for v in vectors:
            f.write("%d\t%s\t%s\n" % (v["size"], ",".join(v["rows"]), v["text"].encode("utf-8").hex()))
    def grid(v):
        n = v["size"]
        return [[int(r, 16) >> (len(r) * 4 - 1 - x) & 1 for x in range(n)] for r in v["rows"]]
    def draw(g, unit, margin=4):
        n = len(g)
        rows = []
        for y in range(-margin, n + margin):
            row = []
            for x in range(-margin, n + margin):
                dark = 0 <= x < n and 0 <= y < n and g[y][x]
                row += [0 if dark else 255] * unit
            rows += [row] * unit
        return rows
    for i, unit in ((0, 6), (4, 4), (9, 3), (24, 3)):
        v = vectors[i]
        if all(ord(c) < 128 and c not in "\t\n" for c in v["text"]):
            put("qr%d.png" % v["version"], "qr_code", v["text"], draw(grid(v), unit))
    put("qr-turned.png", "qr_code", vectors[0]["text"], turned(draw(grid(vectors[0]), 5)))
# A camera's view of a barcode, for the browser to play as its camera: two
# frames of raw video (YUV4MPEG2), 320 × 240, the code in the middle.
code = check("471234500012")
rows = bars(ean13(code), unit=2, height=120, margin=12)
W, H = 320, 240
frame = bytearray([235]) * (W * H)
x0, y0 = (W - len(rows[0])) // 2, (H - len(rows)) // 2
for y, row in enumerate(rows):
    for x, v in enumerate(row):
        frame[(y0 + y) * W + x0 + x] = 16 if v < 128 else 235
with open(os.path.join(out, "camera.y4m"), "wb") as f:
    f.write(b"YUV4MPEG2 W%d H%d F5:1 Ip A1:1 C420jpeg\n" % (W, H))
    for _ in range(2):
        f.write(b"FRAME\n" + bytes(frame) + bytes([128]) * (W * H // 2))
print("camera.y4m shows", code)

open(os.path.join(out, "expect.txt"), "w").write("\n".join(expect) + "\n")
print("\n".join(expect))
