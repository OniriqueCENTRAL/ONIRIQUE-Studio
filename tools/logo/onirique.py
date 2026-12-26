# Copyright (C) 2026 ONIRIQUE
# SPDX-License-Identifier: GPL-3.0-or-later
# This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

"""Draws the ONIRIQUE Studio logo: a record whose grooves glow in a crescent, under the ONIRIQUE emblem.

    python tools/logo/onirique.py [preview.png]      (from the repository root; needs Pillow and numpy)

Writes the logo's shapes into crates/os-session/src/logo.rs (startup splash, watermark, toolbar) and the app icon,
crates/os-app/assets/lemonstudio.{ico,png}. The emblem is traced from assets/logo/onirique-embleme.png.
"""
import math
import os
import re
import sys

import numpy as np
from PIL import Image, ImageDraw

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
ASSETS = os.path.join(ROOT, "crates", "os-app", "assets")
LOGO_RS = os.path.join(ROOT, "crates", "os-session", "src", "logo.rs")

# The splash's units: the disc's centre and radius (crates/lemonstudio/src/splash.rs).
C, R = (490.4, 488.1), 476.5
VIEW = (982.257, 977.451)
# The crescent: what a disc of radius MOON, moved MOVE towards the upper right, leaves uncovered.
MOVE, MOON, TOWARD = 150.0, 380.0, -45.0
# Its grooves, outer edge inwards: from and to, as parts of its width.
BANDS = [(0.0, 0.13), (0.17, 0.35), (0.39, 0.57), (0.61, 0.79), (0.83, 1.0)]
FILLS = ["#ff5a68", "#e5384a", "#b8293a", "#861526", "#56101b"]
BONE, INK = "#f6eeee", "#0d0809"
# The emblem's width and centre on the disc, and the thickness of the dark line that lifts it off the grooves.
EMBLEM_W, EMBLEM_AT, HALO = 800.0, (505.0, 500.0), 13.0


def trace(alpha, eps, speck):
    """Closed outlines of `alpha` >= 0.5 (marching squares), points nearer than `eps` px to the line left out."""
    a = np.pad(alpha, 1)
    h, w = a.shape
    on = a >= 0.5
    code = on[:-1, :-1] * 8 + on[:-1, 1:] * 4 + on[1:, 1:] * 2 + on[1:, :-1] * 1
    # Edges crossed, leaving the inside on the right: top 0, right 1, bottom 2, left 3.
    turns = {1: [(3, 2)], 2: [(2, 1)], 3: [(3, 1)], 4: [(1, 0)], 5: [(3, 0), (1, 2)], 6: [(2, 0)], 7: [(3, 0)],
             8: [(0, 3)], 9: [(0, 2)], 10: [(0, 1), (2, 3)], 11: [(0, 1)], 12: [(1, 3)], 13: [(1, 2)], 14: [(2, 3)]}

    def at(y, x, e):
        (y0, x0), (y1, x1) = [((y, x), (y, x + 1)), ((y, x + 1), (y + 1, x + 1)), ((y + 1, x), (y + 1, x + 1)), ((y, x), (y + 1, x))][e]
        t = (0.5 - a[y0, x0]) / (a[y1, x1] - a[y0, x0])
        return (round(x0 + (x1 - x0) * t - 1, 3), round(y0 + (y1 - y0) * t - 1, 3))

    after = {}
    for y, x in zip(*np.nonzero((code > 0) & (code < 15))):
        for e0, e1 in turns[int(code[y, x])]:
            after[at(y, x, e0)] = at(y, x, e1)
    loops = []
    while after:
        p, loop = next(iter(after)), []
        while p in after:
            loop.append(p)
            p = after.pop(p)
        if len(loop) > 8:
            loops.append(thin(loop, eps))
    # Specks of the scan smaller than the eye sees at any size the logo has here.
    area = lambda p: abs(sum(x0 * y1 - x1 * y0 for (x0, y0), (x1, y1) in zip(p, p[1:] + p[:1]))) / 2
    return [p for p in loops if len(p) > 2 and area(p) > speck]


def thin(loop, eps):
    """Douglas-Peucker on a closed line."""
    pts = np.array(loop)
    far = int(np.argmax(((pts - pts[0]) ** 2).sum(1)))
    keep, stack = {0, far}, [(0, far), (far, len(pts))]
    ring = np.vstack([pts, pts[:1]])
    while stack:
        i, j = stack.pop()
        if j - i < 2:
            continue
        a, d = ring[i], ring[j] - ring[i]
        off = np.abs(d[0] * (ring[i + 1 : j, 1] - a[1]) - d[1] * (ring[i + 1 : j, 0] - a[0])) / (math.hypot(*d) or 1.0)
        k = int(off.argmax())
        if off[k] > eps:
            k += i + 1
            keep.add(k)
            stack += [(i, k), (k, j)]
    return [loop[k] for k in sorted(keep)]


def path(loops):
    return " ".join("M " + " L ".join("%.1f %.1f" % p for p in loop) + " Z" for loop in loops)


def circle(r, back=False):
    pts = [(C[0] + r * math.cos(math.radians(a)), C[1] + r * math.sin(math.radians(a))) for a in range(0, 360, 2)]
    return pts[::-1] if back else pts


def inner(deg):
    """Distance from the centre to the crescent's inner edge at `deg` (degrees clockwise from +x)."""
    a = math.radians(deg - TOWARD)
    return min(R, MOVE * math.cos(a) + math.sqrt(MOON**2 - (MOVE * math.sin(a)) ** 2))


def band(lo, hi):
    half = math.degrees(math.acos((R * R + MOVE * MOVE - MOON * MOON) / (2 * R * MOVE)))
    angles = np.linspace(TOWARD + half, TOWARD + 360 - half, 140)
    edge = lambda f: [(C[0] + r * math.cos(math.radians(a)), C[1] + r * math.sin(math.radians(a))) for a in angles for r in [R + (inner(a) - R) * f]]
    return edge(lo) + edge(hi)[::-1]


def shapes():
    im = Image.open(os.path.join(ASSETS, "logo", "onirique-embleme.png")).getchannel("A")
    im = im.crop(im.getbbox())
    k = EMBLEM_W / im.width
    place = lambda x, y: (EMBLEM_AT[0] + (x - im.width / 2) * k, EMBLEM_AT[1] + (y - im.height / 2) * k)
    emblem = [[place(*p) for p in loop] for loop in trace(np.asarray(im, float) / 255, 0.55, 12)]
    # The mark in one tint for the toolbar, where the fine rays would only blur: the same emblem, less detailed.
    small = [[place(*p) for p in loop] for loop in trace(np.asarray(im, float) / 255, 1.4, 60)]
    return {"LABEL": [circle(R)], "SHIMMER": [circle(176.0), circle(170.0, True)], "RECORD": [circle(R)], "CENTER": emblem,
            "RIND": [band(*BANDS[0])], "SLICES": [[band(*b)] for b in BANDS[1:]], "MARK": small}


def write_rs(sh):
    t = open(LOGO_RS, encoding="utf-8").read()
    for name in ("LABEL", "SHIMMER", "RECORD", "CENTER", "RIND"):
        t, n = re.subn(r'pub const %s: &str = ".*?";' % name, lambda _: 'pub const %s: &str = "%s";' % (name, path(sh[name])), t)
        assert n == 1, name
    slices = "".join('\n    "%s",' % path(s) for s in sh["SLICES"])
    t = re.sub(r"pub const SLICES: \[&str; 4\] = \[.*?\n\];", lambda _: "pub const SLICES: [&str; 4] = [%s\n];" % slices, t, flags=re.S)
    t = re.sub(r"pub const PATHS: &\[&str\] = &\[.*?\];", lambda _: 'pub const PATHS: &[&str] = &["%s"];' % path(sh["MARK"]), t, flags=re.S)
    open(LOGO_RS, "w", encoding="utf-8", newline="\n").write(t)


def fill(im, loops, colour, k, at=(0, 0), grow=0.0):
    """Fills `loops` with `colour` (even-odd), `k` px a unit, optionally grown by `grow` units."""
    m = Image.new("1", im.size)
    for loop in loops:
        one = Image.new("1", im.size)
        ImageDraw.Draw(one).polygon([(x * k + at[0], y * k + at[1]) for x, y in loop], fill=1)
        m = Image.fromarray(np.asarray(m) ^ np.asarray(one))
    if grow:
        from PIL import ImageFilter
        m = m.convert("L").filter(ImageFilter.GaussianBlur(grow * k / 2)).point(lambda v: 255 if v > 40 else 0)
    im.paste(Image.new("RGBA", im.size, colour), (0, 0), m.convert("L"))


def disc(side, sh, detail):
    """The logo on a transparent square; `detail` 0: the crescent in three broad grooves and a bolder emblem."""
    q = 4
    n = side * q
    im = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    k = n / (2 * R)
    at = (-(C[0] - R) * k, -(C[1] - R) * k)
    yy, xx = np.mgrid[0:n, 0:n]
    t = np.clip(((n - xx) + (n - yy)) / (2 * n), 0, 1)[..., None]
    top, bottom = np.array([0x3A, 0x16, 0x1A]), np.array([0x0B, 0x05, 0x06])
    shade = Image.fromarray(np.dstack([(bottom + (top - bottom) * (1 - t)).astype("uint8"), np.full((n, n), 255, "uint8")]), "RGBA")
    m = Image.new("L", (n, n), 0)
    ImageDraw.Draw(m).ellipse((0, 0, n - 1, n - 1), fill=255)
    im.paste(shade, (0, 0), m)
    d = ImageDraw.Draw(im)
    if detail:
        for r in range(190, 470, 14):
            x, y, rr = n / 2, n / 2, r * k
            d.ellipse((x - rr, y - rr, x + rr, y + rr), outline=(255, 210, 214, 16), width=max(1, round(1.6 * k)))
    bands = list(zip([sh["RIND"]] + sh["SLICES"], FILLS)) if detail else [([band(0.0, 0.24)], FILLS[0]), ([band(0.32, 0.60)], FILLS[1]), ([band(0.68, 1.0)], FILLS[3])]
    for loops, c in bands:
        fill(im, loops, c, k, at)
    if detail:
        fill(im, sh["CENTER"], INK, k, at, HALO)
        fill(im, sh["CENTER"], BONE, k, at)
    return im.resize((side, side), Image.LANCZOS)


def write_icons(sh):
    sizes = (256, 128, 64, 48, 40, 32, 24, 20, 16)
    imgs = [disc(s, sh, s >= 40) for s in sizes]
    imgs[0].save(os.path.join(ASSETS, "lemonstudio.ico"), sizes=[(s, s) for s in sizes], append_images=imgs[1:])
    imgs[0].save(os.path.join(ASSETS, "lemonstudio.png"))
    return imgs


if __name__ == "__main__":
    sh = shapes()
    if len(sys.argv) > 1:
        big = disc(700, sh, True)
        out = Image.new("RGBA", (1500, 760), "#1a1110")
        out.alpha_composite(big, (20, 30))
        x = 750
        for s in (256, 128, 64, 48, 40, 32, 24, 20, 16):
            i = disc(s, sh, s >= 40)
            out.alpha_composite(i, (x, 30)) if s > 128 else out.alpha_composite(i, (x, 330))
            x = 750 if s > 128 else x + s + 14
        for i, s in enumerate((48, 32, 24, 16)):
            z = disc(s, sh, s >= 40).resize((160, 160), Image.NEAREST)
            out.alpha_composite(z, (750 + i * 176, 540))
        out.save(sys.argv[1])
    else:
        write_rs(sh)
        write_icons(sh)
