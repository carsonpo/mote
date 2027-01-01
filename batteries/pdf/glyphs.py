#!/usr/bin/env python3
"""Writes names.bin: the characters that glyph names stand for, for reading
the text of a PDF whose simple fonts name their glyphs (an `Encoding` with
`Differences`) and give no ToUnicode map. Names follow PostScript's
custom: a letter and its accent's name (`Aacute`, `scaron`), Greek letters
by name, and a list of the rest. `uniXXXX` and `uXXXXX` are read by the
battery itself. Run with Python 3 (its `unicodedata`, nothing else):

    python3 batteries/pdf/glyphs.py

The file, little-endian: a u32, how many names there are; for each, in order,
a u16 (where it starts among the names), a byte (its length), a byte of 0 and
a u32 (its character); then the names, one after another (enc.fl reads it)."""
import os
import struct
import unicodedata

names = {}
ascii_names = ("space exclam quotedbl numbersign dollar percent ampersand quotesingle parenleft parenright "
               "asterisk plus comma hyphen period slash zero one two three four five six seven eight nine colon "
               "semicolon less equal greater question at").split()
for i, n in enumerate(ascii_names):
    names[n] = 0x20 + i
for c in range(26):
    names[chr(65 + c)] = 65 + c
    names[chr(97 + c)] = 97 + c
for i, n in enumerate("bracketleft backslash bracketright asciicircum underscore grave".split()):
    names[n] = 0x5B + i
for i, n in enumerate("braceleft bar braceright asciitilde".split()):
    names[n] = 0x7B + i
latin1 = ("exclamdown cent sterling currency yen brokenbar section dieresis copyright ordfeminine guillemotleft "
          "logicalnot hyphen registered macron degree plusminus twosuperior threesuperior acute mu paragraph "
          "periodcentered cedilla onesuperior ordmasculine guillemotright onequarter onehalf threequarters "
          "questiondown Agrave Aacute Acircumflex Atilde Adieresis Aring AE Ccedilla Egrave Eacute Ecircumflex "
          "Edieresis Igrave Iacute Icircumflex Idieresis Eth Ntilde Ograve Oacute Ocircumflex Otilde Odieresis "
          "multiply Oslash Ugrave Uacute Ucircumflex Udieresis Yacute Thorn germandbls agrave aacute acircumflex "
          "atilde adieresis aring ae ccedilla egrave eacute ecircumflex edieresis igrave iacute icircumflex "
          "idieresis eth ntilde ograve oacute ocircumflex otilde odieresis divide oslash ugrave uacute ucircumflex "
          "udieresis yacute thorn ydieresis").split()
for i, n in enumerate(latin1):
    if n != "hyphen":
        names[n] = 0xA1 + i
names["sfthyphen"] = 0xAD
names["nbspace"] = 0xA0
names["nonbreakingspace"] = 0xA0
# Accents as PostScript names them, and Unicode's words for them.
accents = {"ACUTE": "acute", "GRAVE": "grave", "CIRCUMFLEX": "circumflex", "TILDE": "tilde", "DIAERESIS": "dieresis",
           "RING ABOVE": "ring", "CEDILLA": "cedilla", "CARON": "caron", "BREVE": "breve", "OGONEK": "ogonek",
           "MACRON": "macron", "DOT ABOVE": "dotaccent", "DOUBLE ACUTE": "hungarumlaut", "STROKE": "",
           "COMMA BELOW": "commaaccent"}
for cp in list(range(0x100, 0x250)) + list(range(0x1E00, 0x1F00)):
    try:
        nm = unicodedata.name(chr(cp))
    except ValueError:
        continue
    for case, word in (("CAPITAL", "LATIN CAPITAL LETTER "), ("SMALL", "LATIN SMALL LETTER ")):
        if nm.startswith(word) and " WITH " in nm:
            letter, acc = nm[len(word):].split(" WITH ", 1)
            if len(letter) != 1 or acc not in accents:
                continue
            base = letter if case == "CAPITAL" else letter.lower()
            if acc == "STROKE":
                special = {"L": "Lslash", "l": "lslash", "D": "Dcroat", "d": "dcroat", "H": "Hbar", "h": "hbar",
                           "T": "Tbar", "t": "tbar", "O": None, "o": None}
                n = special.get(base)
                if not n:
                    continue
            else:
                n = base + accents[acc]
            names.setdefault(n, cp)
# Cedilla's Romanian kin are commaaccent in Adobe's list, and these few too.
names.update({"Gcommaaccent": 0x122, "gcommaaccent": 0x123, "Kcommaaccent": 0x136, "kcommaaccent": 0x137,
              "Lcommaaccent": 0x13B, "lcommaaccent": 0x13C, "Ncommaaccent": 0x145, "ncommaaccent": 0x146,
              "Rcommaaccent": 0x156, "rcommaaccent": 0x157, "Scommaaccent": 0x218, "scommaaccent": 0x219,
              "Tcommaaccent": 0x162, "tcommaaccent": 0x163, "Idotaccent": 0x130, "dotlessi": 0x131,
              "IJ": 0x132, "ij": 0x133, "Eng": 0x14A, "eng": 0x14B, "OE": 0x152, "oe": 0x153, "kgreenlandic": 0x138,
              "Ldot": 0x13F, "ldot": 0x140, "napostrophe": 0x149, "longs": 0x17F, "florin": 0x192,
              "dotlessj": 0x237})
greek = "ALPHA BETA GAMMA DELTA EPSILON ZETA ETA THETA IOTA KAPPA LAMDA MU NU XI OMICRON PI RHO SIGMA TAU UPSILON PHI CHI PSI OMEGA".split()
for g in greek:
    word = "lambda" if g == "LAMDA" else g.lower()
    cap = unicodedata.lookup("GREEK CAPITAL LETTER " + g)
    small = unicodedata.lookup("GREEK SMALL LETTER " + g)
    names.setdefault(word[0].upper() + word[1:], ord(cap))
    if word != "mu":
        names.setdefault(word, ord(small))
rest = {
    "Euro": 0x20AC, "quotesinglbase": 0x201A, "quotedblbase": 0x201E, "ellipsis": 0x2026, "dagger": 0x2020,
    "daggerdbl": 0x2021, "circumflex": 0x2C6, "perthousand": 0x2030, "guilsinglleft": 0x2039,
    "guilsinglright": 0x203A, "quoteleft": 0x2018, "quoteright": 0x2019, "quotedblleft": 0x201C,
    "quotedblright": 0x201D, "bullet": 0x2022, "endash": 0x2013, "emdash": 0x2014, "tilde": 0x2DC,
    "trademark": 0x2122, "fi": 0xFB01, "fl": 0xFB02, "ff": 0xFB00, "ffi": 0xFB03, "ffl": 0xFB04,
    "fraction": 0x2044, "breve": 0x2D8, "dotaccent": 0x2D9, "ring": 0x2DA, "hungarumlaut": 0x2DD,
    "ogonek": 0x2DB, "caron": 0x2C7, "minus": 0x2212, "notequal": 0x2260, "infinity": 0x221E,
    "lessequal": 0x2264, "greaterequal": 0x2265, "partialdiff": 0x2202, "summation": 0x2211, "product": 0x220F,
    "integral": 0x222B, "radical": 0x221A, "approxequal": 0x2248, "lozenge": 0x25CA, "Delta": 0x2206,
    "Omega": 0x2126, "mu": 0xB5, "pi": 0x3C0, "apple": 0xF8FF, "onesuperior": 0xB9, "commaaccent": 0x326,
    "arrowleft": 0x2190, "arrowup": 0x2191, "arrowright": 0x2192, "arrowdown": 0x2193, "arrowboth": 0x2194,
    "arrowupdn": 0x2195, "arrowdblleft": 0x21D0, "arrowdblup": 0x21D1, "arrowdblright": 0x21D2,
    "arrowdbldown": 0x21D3, "arrowdblboth": 0x21D4, "universal": 0x2200, "existential": 0x2203,
    "emptyset": 0x2205, "gradient": 0x2207, "element": 0x2208, "notelement": 0x2209, "suchthat": 0x220B,
    "asteriskmath": 0x2217, "proportional": 0x221D, "angle": 0x2220, "logicaland": 0x2227, "logicalor": 0x2228,
    "intersection": 0x2229, "union": 0x222A, "therefore": 0x2234, "similar": 0x223C, "congruent": 0x2245,
    "equivalence": 0x2261, "propersubset": 0x2282, "propersuperset": 0x2283, "notsubset": 0x2284,
    "reflexsubset": 0x2286, "reflexsuperset": 0x2287, "circleplus": 0x2295, "circlemultiply": 0x2297,
    "perpendicular": 0x22A5, "dotmath": 0x22C5, "angleleft": 0x2329, "angleright": 0x232A, "aleph": 0x2135,
    "Ifraktur": 0x2111, "Rfraktur": 0x211C, "weierstrass": 0x2118, "club": 0x2663, "diamond": 0x2666,
    "heart": 0x2665, "spade": 0x2660, "minute": 0x2032, "second": 0x2033, "theta1": 0x3D1, "phi1": 0x3D5,
    "omega1": 0x3D6, "Upsilon1": 0x3D2, "sigma1": 0x3C2, "carriagereturn": 0x21B5, "degree": 0xB0,
    "copyrightserif": 0xF6D9, "registerserif": 0xF6DA, "trademarkserif": 0xF6DB, "colonmonetary": 0x20A1,
    "franc": 0x20A3, "lira": 0x20A4, "peseta": 0x20A7, "dong": 0x20AB, "afii57636": 0x20AA, "estimated": 0x212E,
    "numero": 0x2116, "afii61352": 0x2116, "careof": 0x2105, "onethird": 0x2153, "twothirds": 0x2154,
    "oneeighth": 0x215B, "threeeighths": 0x215C, "fiveeighths": 0x215D, "seveneighths": 0x215E,
    "exclamdbl": 0x203C, "zerosuperior": 0x2070, "foursuperior": 0x2074, "fivesuperior": 0x2075,
    "sixsuperior": 0x2076, "sevensuperior": 0x2077, "eightsuperior": 0x2078, "ninesuperior": 0x2079,
    "zeroinferior": 0x2080, "oneinferior": 0x2081, "twoinferior": 0x2082, "threeinferior": 0x2083,
    "fourinferior": 0x2084, "fiveinferior": 0x2085, "sixinferior": 0x2086, "seveninferior": 0x2087,
    "eightinferior": 0x2088, "nineinferior": 0x2089, "quotereversed": 0x201B, "figuredash": 0x2012,
    "underscoredbl": 0x2017, "twodotenleader": 0x2025, "onedotenleader": 0x2024, "house": 0x2302,
    "checkmark": 0x2713, "square": 0x25A1, "filledbox": 0x25A0, "triagup": 0x25B2, "triagdn": 0x25BC,
    "circle": 0x25CB, "blackcircle": 0x25CF, "uni00A0": 0xA0, "space.alt": 0x20,
    "a1": 0x2701, "a2": 0x2702, "a3": 0x2704, "a4": 0x260E, "a5": 0x2706, "a20": 0x2714, "a19": 0x2713,
}
for n, v in rest.items():
    names.setdefault(n, v)
pairs = sorted(names.items())
index, text = b"", b""
for n, v in pairs:
    index += struct.pack("<HBBI", len(text), len(n), 0, v)
    text += n.encode("ascii")
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "names.bin")
with open(out, "wb") as f:
    f.write(struct.pack("<I", len(pairs)) + index + text)
print(f"names.bin: {len(pairs)} names, {4 + len(index) + len(text)} bytes")
