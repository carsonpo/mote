#!/usr/bin/env python3
"""Writes std14.rs: the advances of the 14 standard PDF fonts, which a PDF
names without embedding them. They are measured on the faces macOS carries
under the same names (Helvetica, Times, Courier, Symbol, ZapfDingbats, all
of the same designs and metrics), scaled to 1000 units to the em. The table
is checked in; run this on a Mac only to make it again:

    python3 batteries/pdf/std14.py > batteries/pdf/std14.rs

Every PDF the battery writes lists these widths for the fonts it uses, so
a reader that draws a standard font with a face of its own still sets each
glyph where the battery measured it."""
import struct

F = "/System/Library/Fonts/"
FACES = [
    ("Helvetica.ttc", "Helvetica"), ("Helvetica.ttc", "Helvetica-Bold"),
    ("Helvetica.ttc", "Helvetica-Oblique"), ("Helvetica.ttc", "Helvetica-BoldOblique"),
    ("Times.ttc", "Times-Roman"), ("Times.ttc", "Times-Bold"),
    ("Times.ttc", "Times-Italic"), ("Times.ttc", "Times-BoldItalic"),
    ("Courier.ttc", "Courier"), ("Courier.ttc", "Courier-Bold"),
    ("Courier.ttc", "Courier-Oblique"), ("Courier.ttc", "Courier-BoldOblique"),
]


def u16(d, at): return struct.unpack(">H", d[at:at + 2])[0]
def u32(d, at): return struct.unpack(">I", d[at:at + 4])[0]


def faces(path):
    d = open(path, "rb").read()
    if d[:4] == b"ttcf":
        return d, [u32(d, 12 + 4 * i) for i in range(u32(d, 8))]
    return d, [0]


def tables(d, base):
    t = {}
    for i in range(u16(d, base + 4)):
        r = base + 12 + 16 * i
        t[d[r:r + 4].decode("latin1")] = (u32(d, r + 8), u32(d, r + 12))
    return t


def postscript(d, t):
    at = t["name"][0]
    n, strings = u16(d, at + 2), u16(d, at + 4)
    for i in range(n):
        p, e, l, nid, ln, o = struct.unpack(">HHHHHH", d[at + 6 + 12 * i:at + 18 + 12 * i])
        if nid == 6:
            raw = d[at + strings + o:at + strings + o + ln]
            return raw.decode("utf-16-be") if p in (0, 3) else raw.decode("latin1")


def cmap(d, t, platform):
    """{code: glyph} of the first subtable of that platform (format 0 or 4)."""
    at = t["cmap"][0]
    for i in range(u16(d, at + 2)):
        p, e, o = struct.unpack(">HHI", d[at + 4 + 8 * i:at + 12 + 8 * i])
        if p != platform:
            continue
        s = at + o
        fmt = u16(d, s)
        if fmt == 0:
            return {c: d[s + 6 + c] for c in range(256)}
        if fmt == 4:
            n = u16(d, s + 6) // 2
            m = {}
            for k in range(n):
                end, start = u16(d, s + 14 + 2 * k), u16(d, s + 16 + 2 * n + 2 * k)
                delta, ro = u16(d, s + 16 + 4 * n + 2 * k), u16(d, s + 16 + 6 * n + 2 * k)
                for c in range(start, end + 1):
                    if c == 0xFFFF:
                        continue
                    if ro == 0:
                        g = (c + delta) & 0xFFFF
                    else:
                        g = u16(d, s + 16 + 6 * n + 2 * k + ro + 2 * (c - start))
                        g = (g + delta) & 0xFFFF if g else 0
                    if g:
                        m[c] = g
            return m


def advances(d, t):
    units = u16(d, t["head"][0] + 18)
    n = u16(d, t["hhea"][0] + 34)
    hm = t["hmtx"][0]
    return lambda g: round(u16(d, hm + 4 * min(g, n - 1)) * 1000 / units)


def face(file, ps):
    d, bases = faces(F + file)
    for b in bases:
        t = tables(d, b)
        if postscript(d, t) == ps:
            return d, t
    raise SystemExit("no " + ps + " in " + file)


def row(ws):
    return "[" + ", ".join(str(w) for w in ws) + "]"


out = ["// Made by std14.py from the faces macOS carries: do not edit.",
       "// The advance, in thousandths of an em, of each code 32 to 255.", ""]
out.append("/// Helvetica, its Bold, Oblique, BoldOblique; Times Roman, Bold, Italic,")
out.append("/// BoldItalic; Courier, the same four: WinAnsiEncoding's codes.")
out.append("pub static WIN: [[u16; 224]; 12] = [")
for file, ps in FACES:
    d, t = face(file, ps)
    uni, adv = cmap(d, t, 0), advances(d, t)
    ws = []
    for c in range(32, 256):
        try:
            u = ord(bytes([c]).decode("cp1252"))
        except UnicodeDecodeError:
            u = None
        if c == 0xA0:
            u = 0x20
        g = uni.get(u) if u is not None else None
        ws.append(adv(g) if g else 0)
    out.append("    " + row(ws) + ",")
out.append("];")
for name, file, ps in [("SYMBOL", "Symbol.ttf", "Symbol"), ("DINGBATS", "ZapfDingbats.ttf", "ZapfDingbatsITC")]:
    d, t = face(file, ps)
    uni, mac, adv = cmap(d, t, 0), cmap(d, t, 1), advances(d, t)
    ws = [adv(mac[c]) if mac.get(c) else 0 for c in range(32, 256)]
    code_of = {}
    for c in range(32, 256):
        if mac.get(c):
            code_of.setdefault(mac[c], c)
    pairs = sorted({(u, code_of[g]) for u, g in uni.items() if g in code_of and u >= 32 and not 0xF000 <= u <= 0xF0FF})
    out.append("")
    out.append(f"/// {ps}: its own encoding's codes; then each character it has, and its code.")
    out.append(f"pub static {name}: [u16; 224] = {row(ws)};")
    out.append(f"pub static {name}_CODES: [(u32, u8); {len(pairs)}] = [")
    for k in range(0, len(pairs), 8):
        out.append("    " + " ".join(f"(0x{u:04x}, {c})," for u, c in pairs[k:k + 8]))
    out.append("];")
print("\n".join(out))
