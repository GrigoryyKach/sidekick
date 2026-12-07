#!/usr/bin/env python3
"""Builds assets/fonts/lucide-md.ttf: two Lucide glyphs under the code points that egui_commonmark_backend 0.26
uses for the copy button of a code block (U+1F5D0 "copy", U+2714 "copied"). Sidekick registers the font in front of
the fallback fonts, so the button shows Lucide `copy` and `check` instead of crude font characters. The library
is not forked.

Usage:  python tools/subset_copy_icons.py
Input:  assets/fonts/lucide.ttf (the shared Lucide subset; its code points come from src/lucide.rs).
"""
import os
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables._c_m_a_p import cmap_format_4, cmap_format_12
from fontTools import subset

here = os.path.dirname(os.path.abspath(__file__))
fonts = os.path.join(here, "..", "assets", "fonts")
SRC = {0x1F5D0: 0xE09E, 0x2714: 0xE06C}  # target code point -> Lucide code point (copy, check)

ft = TTFont(os.path.join(fonts, "lucide.ttf"))
opts = subset.Options()
opts.hinting = False
opts.layout_features = []
opts.notdef_outline = True
opts.name_IDs = [1, 2, 3, 4, 6]
s = subset.Subsetter(opts)
s.populate(unicodes=list(SRC.values()))
s.subset(ft)

best = ft.getBestCmap()
mapping = {target: best[src] for target, src in SRC.items()}
# Rebuild the cmap: a format 4 table for the BMP and a format 12 table for everything.
cm = newTable("cmap")
cm.tableVersion = 0
tables = []
for fmt, cls, pid, eid in ((4, cmap_format_4, 3, 1), (12, cmap_format_12, 3, 10)):
    t = cls(fmt)
    t.platformID, t.platEncID, t.language = pid, eid, 0
    t.cmap = {c: g for c, g in mapping.items() if fmt == 12 or c <= 0xFFFF}
    tables.append(t)
cm.tables = tables
ft["cmap"] = cm

glyf = ft["glyf"]
for g in ft.getGlyphOrder():
    adv, _ = ft["hmtx"][g]
    gl = glyf[g]
    gl.recalcBounds(glyf)
    ft["hmtx"][g] = (adv, getattr(gl, "xMin", 0))
out = os.path.join(fonts, "lucide-md.ttf")
ft.save(out)
print(f"{out} ({os.path.getsize(out)} bytes), cmap: " + ", ".join(f"U+{c:X}={g}" for c, g in mapping.items()))
