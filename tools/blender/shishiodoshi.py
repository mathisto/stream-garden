"""Builds an original shishi-odoshi (a bamboo rocker that fills, tips, empties and knocks back
against a stone) and exports it as glTF.

Run headless:

    blender -b --factory-startup --python tools/blender/shishiodoshi.py -- --out assets/models/shishiodoshi

Output: <out>/frame.glb, <out>/rocker.glb and <out>/stats.json.

The frame is two short bamboo posts with a pin through them and a kakehi (a bamboo supply pipe on its own post) that drips into the rocker's mouth. The
rocker is a bamboo tube cut on a long bias at its open end, the scoop: a septum (an internal
node) just ahead of the pivot closes the water chamber, and the cut opens the top of the bore over
the front 40 cm, so the water can be seen pooling and creeping toward the lip. Its origin is the
pivot, so the game can tilt it. Blender X runs from the tail toward the mouth (the side that pours), Z is up, and the
frame's origin is on the ground under the pivot. Colors are per vertex, as in tsukubai.py, whose
helpers this script uses. The stone the rocker's tail strikes is not here: the game sets one of
its scanned garden stones under the resting tail (`src/shishi.rs`).
"""

import json
import math
import os
import sys

import bmesh
from mathutils import Vector, noise

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import tsukubai as t  # noqa: E402

PIVOT_Z = 0.45
TAIL = -0.34
# Where the cut crosses the axis; the cut's top edge is set back SLANT times the height above the
# axis, so the bore is open on top from MOUTH - SLANT * R (0.302) to the lower lip at
# MOUTH + SLANT * R (0.698).
MOUTH = 0.50
SLANT = 4.4
# The outer radius and the bore: a culm 9 cm across with an 8 mm wall. Shisen-do's is about 10 cm.
R = 0.045
RI = 0.037
# The septum that closes the water chamber, ahead of the pivot, and a node on the tail side.
SEPTUM = 0.08
TAIL_NODE = -0.20
# The rest angle (mouth up, tail on the stone) and the tipped angle (mouth down, pouring),
# degrees, positive with the mouth raised.
REST = 20.0
TIPPED = -32.0
SPOUT = Vector((0.55, -0.03, 0.78))


def color(bm):
    layer = bm.loops.layers.float_color.new("Color")
    for f in bm.faces:
        for loop in f.loops:
            loop[layer] = (*t.SHADES[loop.vert], 1.0)


def frame(bm):
    # Two posts either side of the rocker, and the pin through them.
    for y in (-0.072, 0.072):
        t.tube(bm, (0, y, -0.08), (0, y, PIVOT_Z + 0.06), 0.022, 0, node_every=0.25, segs=10)
    t.tube(bm, (0, -0.1, PIVOT_Z), (0, 0.1, PIVOT_Z), 0.006, 1, node_every=1.0, segs=6)
    # The kakehi: a post on the bank behind the rocker and a pipe that slopes to the mouth.
    post = Vector((-0.12, -0.42, 0.0))
    top = 0.92
    t.tube(bm, (post.x, post.y, -0.1), (post.x, post.y, top), 0.03, 0, node_every=0.3, segs=12)
    t.tube(bm, (post.x, post.y - 0.07, top - 0.03), (post.x, post.y + 0.07, top - 0.03), 0.012, 1, node_every=1.0, segs=8)
    start = Vector((post.x - 0.08, post.y - 0.06, top + 0.03))
    t.tube(bm, start, SPOUT, 0.019, 1, node_every=0.3, segs=10, open_end=True)
    color(bm)


def rocker(bm):
    """The rocker along +X from the tail: an outer culm with nodes at TAIL_NODE and SEPTUM, a bore
    from the cut back to the septum, the cut face between them, and a cap at the tail."""
    segs = 20
    uvl = bm.loops.layers.uv.new("UVMap")
    tone = tuple(c / t.surface.MEAN for c in t.BAMBOO[0])
    # The inside of a culm is pale and dry; the cut face shows its fibers.
    inner_tone = tuple(c / t.surface.MEAN for c in (0.36, 0.32, 0.21))
    cut_tone = tuple(c / t.surface.MEAN for c in (0.44, 0.38, 0.24))
    seed = Vector((1.7, 0.3, 2.9))
    straight_end = MOUTH - SLANT * R - 0.012
    blend = 8

    def cut_x(r, a):
        return MOUTH - SLANT * r * math.sin(a)

    def ring(xs, r, bulge, shade):
        out = []
        for k in range(segs):
            a = 2 * math.pi * k / segs
            v = bm.verts.new((xs[k], r * bulge * math.cos(a), r * bulge * math.sin(a)))
            t.SHADES[v] = shade(k, a, xs[k])
            out.append(v)
        return out

    def outer_shade(bulge):
        def f(k, a, x):
            streak = noise.fractal(seed + Vector((math.cos(a) * 2.5, math.sin(a) * 2.5, x * 0.6)), 0.6, 2.0, 3)
            shade = (0.82 + 0.3 * streak) * (0.55 if bulge > 1.0 else 1.0)
            return tuple(c * shade for c in tone)
        return f

    def inner_shade(k, a, x):
        # Darker deeper in, where little light reaches.
        open_ = min(1.0, max(0.0, (x - SEPTUM) / (MOUTH - SEPTUM)))
        return tuple(c * (0.35 + 0.65 * open_) for c in inner_tone)

    # Outer stations: the tail cap, two nodes, then rings that lean into the cut.
    stations = [(TAIL, 1.0)]
    for node in (TAIL_NODE, SEPTUM):
        stations += [(node - 0.008, 1.0), (node, 1.1), (node + 0.008, 1.0)]
    stations += [(0.2, 1.0), (straight_end, 1.0)]
    outer = [ring([x] * segs, R, b, outer_shade(b)) for x, b in stations]
    xs_outer = []
    for j in range(1, blend + 1):
        f = j / blend
        xs = [straight_end + (cut_x(R, 2 * math.pi * k / segs) - straight_end) * f for k in range(segs)]
        outer.append(ring(xs, R, 1.0, outer_shade(1.0)))
        xs_outer.append(xs)
    # The bore, from the cut back to the septum's face.
    inner = []
    for j in range(blend, 0, -1):
        f = j / blend
        xs = [straight_end + (cut_x(RI, 2 * math.pi * k / segs) - straight_end) * f for k in range(segs)]
        inner.append(ring(xs, RI, 1.0, inner_shade))
    for x in (straight_end, 0.2, SEPTUM + 0.012):
        inner.append(ring([x] * segs, RI, 1.0, inner_shade))

    def quads(rings, length_of):
        for a, b in zip(rings, rings[1:]):
            for k in range(segs):
                k1 = (k + 1) % segs
                f = bm.faces.new((a[k], a[k1], b[k1], b[k]))
                f.smooth = True
                for loop, (kk, v) in zip(f.loops, ((k, a[k]), (k + 1, a[k1]), (k + 1, b[k1]), (k, b[k]))):
                    loop[uvl].uv = t.surface.uv(kk, segs, length_of(v))

    along = lambda v: v.co.x - TAIL  # noqa: E731
    quads(outer, along)
    quads(inner, along)
    # The cut face: the annulus between the outer and inner cut rings.
    for k in range(segs):
        k1 = (k + 1) % segs
        o0, o1, i0, i1 = outer[-1][k], outer[-1][k1], inner[0][k], inner[0][k1]
        f = bm.faces.new((o0, o1, i1, i0))
        f.smooth = False
        for loop in f.loops:
            loop[uvl].uv = (loop.vert.co.y * 4.0, loop.vert.co.z * 4.0)
    cut_face = [f for f in bm.faces if not f.smooth]
    # Caps: the tail end and the septum's face.
    for ring_, shade in ((outer[0], None), (inner[-1], (0.5, 0.45, 0.3))):
        f = bm.faces.new(ring_)
        for loop in f.loops:
            loop[uvl].uv = (loop.vert.co.y * 4.0, loop.vert.co.z * 4.0)
    layer = bm.loops.layers.float_color.new("Color")
    for f in bm.faces:
        for loop in f.loops:
            c = cut_tone if f in cut_face else t.SHADES[loop.vert]
            loop[layer] = (*c, 1.0)


def main():
    out = t.parse_out()
    if "--out" not in sys.argv:
        out = os.path.abspath("assets/models/shishiodoshi")
    os.makedirs(out, exist_ok=True)
    stats = {
        "frame_tris": t.export("frame", frame, [("Bamboo", None, 0.5)], out),
        "rocker_tris": t.export("rocker", rocker, [("Bamboo", None, 0.5)], out),
        # glTF is Y-up: Blender (x, y, z) exports as (x, z, -y).
        "pivot_y": PIVOT_Z,
        "tail": TAIL,
        "mouth": MOUTH,
        "slant": SLANT,
        "radius": R,
        "bore": RI,
        "septum": SEPTUM,
        "rest_deg": REST,
        "tipped_deg": TIPPED,
        "spout": [SPOUT.x, SPOUT.z, -SPOUT.y],
    }
    with open(os.path.join(out, "stats.json"), "w") as f:
        json.dump(stats, f, indent=1)
    print("shishiodoshi", stats)


main()
