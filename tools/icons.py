#!/usr/bin/env python3
"""Packs an icon set into icons/<set>.txt, the one file the compiler embeds:
a line for each icon, its name, a tab, and what goes inside its <svg>.

  tools/icons.py <directory of .svg files> icons/lucide.txt

The icons are Lucide's (https://lucide.dev, ISC licence: icons/LICENSE),
taken from the `lucide-static` package's `icons/` directory. Every icon is
drawn on a 24 × 24 grid with a stroke and no fill, which is what `icon`
assumes. Run by hand to take a newer set; nothing fetches it at build time.
"""
import os, re, sys

src, out = sys.argv[1], sys.argv[2]
lines = []
for f in sorted(os.listdir(src)):
    if not f.endswith(".svg"):
        continue
    text = open(os.path.join(src, f), encoding="utf-8").read()
    m = re.search(r"<svg[^>]*>(.*)</svg>", text, re.S)
    inner = re.sub(r"\s+", " ", m.group(1)).strip().replace(" />", "/>").replace("> <", "><")
    assert "\t" not in inner and '"#' not in inner
    lines.append(f[:-4] + "\t" + inner)
open(out, "w", encoding="utf-8").write("\n".join(lines) + "\n")
print(len(lines), "icons,", os.path.getsize(out), "bytes")
