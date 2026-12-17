"""Builds an original arched Japanese garden bridge (taiko-bashi style) and exports it as glTF.

Run headless (fetch the texture sets once first with `python tools/fetch_textures.py`):

    blender -b --factory-startup --python tools/blender/bridge.py -- --out assets/models/bridge \
            [--set key=value ...] [--views ref side under cap] [--blend]

Output: <out>/bridge.glb and <out>/stats.json; <out>/review/<view>.png for each view asked for,
plus the baked maps as .scratch/bake/bridge/<part>_<map>.png (gitignored).

The bridge spans Blender X (end to end), its deck is Blender Y wide, Z is up; glTF turns that into
X along the span, Y up. Its origin is the middle of the span at the height of the two ends, so the
game sets it on the bank tops. Parts:

* two vermilion stringers following the arch, and cross beams under the deck;
* weathered gray deck planks across the width, each a slightly different tone;
* a railing each side: posts, a top rail and a middle rail following the arch, all lacquered;
* bronze onion caps (giboshi) on the four end posts, the classic ornament;
* an end pier of two round lacquered piles at each end, sunk into the ground.

Materials follow docs/research/2026-12-13-bridge-materials.md. Each part gets a Cycles node
material that weathers it: vermilion paint, faded on top faces, streaked on the sides and flaking
at edges, joints and the damp underside to gray hinoki; dark damp wood and moss low down and
underneath; a worn, polished strip on the handrails; gray deck boards with a lighter walked path
and moss in the gaps; dark brown-black bronze caps with green streaks below the bulb and polished
high points. The grain comes from CC0 Poly Haven scans (tools/fetch_textures.py), laid along each
member by a 'grain' UV map in meters. Cycles bakes each part's color, roughness, metallic and
normal into one atlas per part, and the exported glTF carries only those baked maps.
"""

import json
import math
import os
import random
import sys

import bmesh
import bpy
from mathutils import Matrix, Vector

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from bake import ROOT, Nodes, bake, bake_uvs, finalize, mean_lum, setup_cycles, tint  # noqa: E402

P = {
    "span": 5.6,  # end to end, m
    "rise": 0.62,  # arch height at the middle, m
    "width": 1.35,  # deck width, m
    "plank": 0.16,  # plank width along the span, m
    "plank_gap": 0.012,
    "deck_thick": 0.05,
    "stringer": [0.12, 0.22],  # width, depth
    "posts": 7,  # posts per side
    "post": 0.085,
    "rail_height": 0.78,
    "rail": [0.07, 0.06],  # width, depth of the top rail
    "mid_rail": 0.36,  # height of the middle rail
    "pile_radius": 0.085,
    "pile_depth": 0.6,  # how far the piles go below the end height
    "bevel": 0.006,  # rounded arris on every beam and board, m
    "bake": 2048,  # atlas size for the frame and the deck, px
    "cap_bake": 512,
    "samples": 16,
    "threads": 6,  # Cycles CPU threads: leave the rest of the machine to whatever else runs
    "gpu": False,
}

# Linear colors, from the research note's tables (mostly estimates; see the note).
PAINT_SUN = (0.46, 0.048, 0.026)  # aged vermilion, faded on sunny top faces
PAINT_SHADE = (0.34, 0.032, 0.018)  # sides and shade: deeper, toward maroon
UNDERCOAT = (0.16, 0.032, 0.017)  # dull red-brown under the flaked edges
HANDRAIL = (0.31, 0.10, 0.06)  # rail tops polished toward the wood by hands
WOOD_DRY = (0.188, 0.162, 0.138)  # weathered gray hinoki
WOOD_DAMP = (0.045, 0.034, 0.026)
ALGAE = (0.061, 0.102, 0.021)
PATINA = (0.053, 0.030, 0.018)  # nikurome brown-black bronze
BRONZE = (0.49, 0.25, 0.09)  # polished high points
VERDIGRIS = (0.156, 0.305, 0.205)


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out, views, blend = "assets/models/bridge", [], False
    it = iter(argv)
    for a in it:
        if a == "--out":
            out = next(it)
        elif a == "--set":
            k, v = next(it).split("=", 1)
            P[k] = json.loads(v)
        elif a == "--views":
            views = []
            for v in it:
                if v.startswith("--"):
                    break
                views.append(v)
        elif a == "--blend":
            blend = True
    return os.path.abspath(out), views, blend


def arch(x):
    """Deck height at x along the span (0 at the ends, `rise` in the middle)."""
    t = x / P["span"] + 0.5
    return P["rise"] * math.sin(math.pi * max(0.0, min(1.0, t)))


def slope(x):
    t = x / P["span"] + 0.5
    return P["rise"] * math.pi / P["span"] * math.cos(math.pi * max(0.0, min(1.0, t)))


# ---------------------------------------------------------------------------------------------
# Geometry


class Parts:
    """A bmesh being built, with a 'grain' UV map in meters that runs along each member's length
    (or across it, with `grain_v`, for scans whose grain runs down the image), a per-face 'tone'
    and 'railtop', and per-vertex 'h' and 'r' for the caps."""

    def __init__(self, seed, grain_v=False):
        self.bm = bmesh.new()
        self.uv = self.bm.loops.layers.uv.new("grain")
        self.tone = self.bm.faces.layers.float.new("tone")
        self.railtop = self.bm.faces.layers.float.new("railtop")
        self.h = self.bm.verts.layers.float.new("h")
        self.r = self.bm.verts.layers.float.new("r")
        self.rng = random.Random(seed)
        self.grain_v = grain_v

    def face(self, verts, uvs, tone=1.0, railtop=0.0):
        f = self.bm.faces.new(verts)
        for loop, (u, v) in zip(f.loops, uvs):
            loop[self.uv].uv = (v, u) if self.grain_v else (u, v)
        f[self.tone] = tone
        f[self.railtop] = railtop
        return f

    def offset(self):
        return self.rng.uniform(0, 20), self.rng.uniform(0, 20)

    def box(self, center, size, pitch=0.0, tone=1.0):
        """A box at `center` sized (x, y, z), pitched about Y; grain along its longest side."""
        m = Matrix.Translation(Vector(center)) @ Matrix.Rotation(-pitch, 4, "Y")
        long = max(range(3), key=lambda i: size[i])
        ou, ov = self.offset()
        for a in range(3):
            b, c = (a + 1) % 3, (a + 2) % 3
            for s in (-1, 1):
                quad = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
                if s < 0:
                    quad.reverse()
                locs = []
                for qb, qc in quad:
                    p = [0.0, 0.0, 0.0]
                    p[a], p[b], p[c] = s * size[a] / 2, qb * size[b] / 2, qc * size[c] / 2
                    locs.append(p)
                ua, va = (long, c if long == b else b) if long in (b, c) else (b, c)
                verts = [self.bm.verts.new(m @ Vector(p)) for p in locs]
                self.face(verts, [(p[ua] + ou, p[va] + ov) for p in locs], tone)

    def sweep(self, y, z_off, w, d, steps=48, railtop=False):
        """A beam of w x d section following the arch, z_off above the deck line."""
        s = P["span"]
        rings, arcs = [], [0.0]
        for i in range(steps + 1):
            x = -s / 2 + s * i / steps
            c = Vector((x, y, arch(x) + z_off))
            t = Vector((1.0, 0.0, slope(x))).normalized()
            n = Vector((-t.z, 0.0, t.x))
            side = Vector((0.0, 1.0, 0.0))
            rings.append([self.bm.verts.new(c + side * (a * w / 2) + n * (b * d / 2)) for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1))])
            if i:
                arcs.append(arcs[-1] + (rings[i][0].co - rings[i - 1][0].co).length)
        per = [0.0, w, w + d, 2 * w + d, 2 * w + 2 * d]
        ou, ov = self.offset()
        for i in range(steps):
            for j in range(4):
                k = (j + 1) % 4
                verts = [rings[i][j], rings[i][k], rings[i + 1][k], rings[i + 1][j]]
                uvs = [(arcs[i], per[j]), (arcs[i], per[j + 1]), (arcs[i + 1], per[j + 1]), (arcs[i + 1], per[j])]
                self.face(verts, [(u + ou, v + ov) for u, v in uvs], railtop=1.0 if railtop and j == 2 else 0.0)
        for ring, flip in ((rings[0], True), (rings[-1], False)):
            prof = [(-w / 2, -d / 2), (w / 2, -d / 2), (w / 2, d / 2), (-w / 2, d / 2)]
            vs, uvs = list(ring), prof
            if flip:
                vs, uvs = vs[::-1], uvs[::-1]
            self.face(vs, [(u + ou, v + ov) for u, v in uvs])

    def cylinder(self, base, radius, height, segments=16):
        ou, ov = self.offset()
        rings = []
        for z in (0.0, height):
            rings.append([self.bm.verts.new(Vector(base) + Vector((radius * math.cos(a), radius * math.sin(a), z)))
                          for a in (2 * math.pi * k / segments for k in range(segments))])
        for k in range(segments):
            j = (k + 1) % segments
            v0, v1 = radius * 2 * math.pi * k / segments, radius * 2 * math.pi * (k + 1) / segments
            self.face([rings[0][k], rings[0][j], rings[1][j], rings[1][k]], [(ou, v0 + ov), (ou, v1 + ov), (height + ou, v1 + ov), (height + ou, v0 + ov)])
        for ring, flip in ((rings[0], True), (rings[1], False)):
            vs = ring[::-1] if flip else ring
            self.face(vs, [(v.co.x + ou, v.co.y + ov) for v in vs])

    def giboshi(self, top):
        """The onion-shaped cap: a lathed Catmull-Rom profile with a point."""
        ctrl = [(0.07, 0.0), (0.075, 0.03), (0.06, 0.05), (0.085, 0.1), (0.09, 0.14), (0.07, 0.19), (0.035, 0.24), (0.012, 0.29), (0.0, 0.31)]
        prof = []
        for i in range(len(ctrl) - 1):
            p0, p1, p2, p3 = (ctrl[max(i - 1, 0)], ctrl[i], ctrl[i + 1], ctrl[min(i + 2, len(ctrl) - 1)])
            for k in range(4):
                t = k / 4
                prof.append(tuple(0.5 * (2 * p1[j] + (-p0[j] + p2[j]) * t + (2 * p0[j] - 5 * p1[j] + 4 * p2[j] - p3[j]) * t * t
                                         + (-p0[j] + 3 * p1[j] - 3 * p2[j] + p3[j]) * t ** 3) for j in range(2)))
        rmax, htop = max(r for r, _ in prof), ctrl[-1][1]
        seg, rings = 32, []
        for r, h in prof:
            ring = []
            for k in range(seg):
                a = 2 * math.pi * k / seg
                v = self.bm.verts.new(Vector(top) + Vector((r * math.cos(a), r * math.sin(a), h)))
                v[self.h], v[self.r] = h / htop, r / rmax
                ring.append(v)
            rings.append(ring)
        tip = self.bm.verts.new(Vector(top) + Vector((0, 0, htop)))
        tip[self.h], tip[self.r] = 1.0, 0.0
        bottom = self.bm.verts.new(Vector(top))
        bottom[self.h], bottom[self.r] = 0.0, 0.0
        for a, b in zip(rings, rings[1:]):
            for k in range(seg):
                j = (k + 1) % seg
                self.face((a[k], a[j], b[j], b[k]), [(k, 0), (k + 1, 0), (k + 1, 1), (k, 1)])
        for k in range(seg):
            j = (k + 1) % seg
            self.face((rings[-1][k], rings[-1][j], tip), [(0, 0), (1, 0), (0.5, 1)])
            self.face((rings[0][j], rings[0][k], bottom), [(0, 0), (1, 0), (0.5, 1)])

    def object(self, name):
        me = bpy.data.meshes.new(name)
        self.bm.normal_update()
        self.bm.to_mesh(me)
        self.bm.free()
        for poly in me.polygons:
            poly.use_smooth = True
        ob = bpy.data.objects.new(name, me)
        bpy.context.collection.objects.link(ob)
        return ob


def bevel(ob):
    """Round every arris by P['bevel'] and keep the faces flat (hardened normals), applied."""
    mod = ob.modifiers.new("Bevel", "BEVEL")
    mod.width, mod.segments, mod.limit_method = P["bevel"], 2, "ANGLE"
    mod.angle_limit = math.radians(40)
    mod.harden_normals = True
    dg = bpy.context.evaluated_depsgraph_get()
    me = bpy.data.meshes.new_from_object(ob.evaluated_get(dg), preserve_all_data_layers=True, depsgraph=dg)
    ob.modifiers.remove(mod)
    old, ob.data = ob.data, me
    bpy.data.meshes.remove(old)


def build():
    rng = random.Random(11)
    s, w = P["span"], P["width"]

    # Deck planks, each a slightly different tone. The gray plank scan's grain runs down the image.
    deck = Parts(1, grain_v=True)
    n = int(s / P["plank"])
    for i in range(n):
        x = -s / 2 + (i + 0.5) * s / n
        deck.box((x, 0, arch(x) - P["deck_thick"] / 2), (s / n - P["plank_gap"], w, P["deck_thick"]), math.atan(slope(x)), tone=rng.uniform(0.8, 1.2))
    deck = deck.object("BridgeDeck")

    frame = Parts(2)
    sw, sd = P["stringer"]
    for y in (-w / 2 + sw / 2, w / 2 - sw / 2):
        frame.sweep(y, -P["deck_thick"] - sd / 2, sw, sd)
    # Cross beams under the deck.
    for i in range(9):
        x = -s / 2 + s * (i + 0.5) / 9
        frame.box((x, 0, arch(x) - P["deck_thick"] - sd * 0.6), (0.09, w, 0.1), math.atan(slope(x)))
    # Posts, rails.
    k = P["posts"]
    pw, rh = P["post"], P["rail_height"]
    caps = []
    for y in (-w / 2 + pw / 2, w / 2 - pw / 2):
        for i in range(k):
            x = -s / 2 + 0.12 + (s - 0.24) * i / (k - 1)
            z0 = arch(x) - P["deck_thick"] - sd
            top = arch(x) + rh + (0.12 if i in (0, k - 1) else 0.0)
            frame.box((x, y, (z0 + top) / 2), (pw, pw, top - z0))
            if i in (0, k - 1):
                caps.append((x, y, top))
        frame.sweep(y, rh, P["rail"][0], P["rail"][1], railtop=True)
        frame.sweep(y, P["mid_rail"], 0.045, 0.045)
    # End piers: two round piles each end, and a cap beam across them.
    for x in (-s / 2 + 0.12, s / 2 - 0.12):
        for y in (-w / 2 + 0.1, w / 2 - 0.1):
            frame.cylinder((x, y, -P["pile_depth"]), P["pile_radius"], P["pile_depth"] - sd * 0.5)
        frame.box((x, 0, -P["deck_thick"] - sd * 0.75), (0.16, w + 0.12, 0.12))
    frame = frame.object("BridgeFrame")

    cap = Parts(3)
    for c in caps:
        cap.giboshi(c)
    cap = cap.object("BridgeCaps")

    for ob in (deck, frame):
        bevel(ob)
    return deck, frame, cap


# ---------------------------------------------------------------------------------------------
# Materials: a small helper for writing Cycles node trees as expressions.


def frame_material():
    m = bpy.data.materials.new("BridgeLacquer")
    t = Nodes(m)
    up, down = t.smooth(t.nz, 0.3, 0.9), t.smooth(t.math("MULTIPLY", t.nz, -1.0), 0.3, 0.9)
    vertical = t.math("SUBTRACT", 1.0, t.math("ABSOLUTE", t.nz))
    low = t.smooth(t.pz, 0.25, -0.5)  # 1 at the pile feet, 0 from the deck ends up
    edge, crev = t.edge(0.03), t.crevice()
    big, fine = t.noise(1.6), t.noise(18.0, 6.0)
    streak = t.smooth(t.noise(1.0, 3.0, (14.0, 14.0, 0.9)), 0.52, 0.72)
    railtop = t.mul(t.attr("railtop"), t.smooth(big, 0.3, 0.6))

    # Where the paint has gone: the scan's flake pattern, opened up by wear.
    paint_mask = t.bw(t.image("wood_peeling_paint_weathered", "mask", 0.762, color=False))
    wear = t.add(0.14, t.mul(edge, 0.55), t.mul(down, 0.7), t.mul(low, 0.45), t.mul(crev, 0.2), t.lin(big, 0.3, -0.15))
    bare = t.add(t.mul(t.math("SUBTRACT", 1.0, paint_mask), t.smooth(wear, 0.3, 0.55)),
                 t.mul(t.smooth(wear, 0.85, 1.1), t.smooth(fine, 0.42, 0.58)), clamp=True)

    hinoki = t.bw(t.image("hinoki_planks", "diff", 1.89))
    mean = mean_lum("hinoki_planks")
    damp = t.add(t.mul(down, 0.8), t.mul(low, 0.7), clamp=True)
    wood = t.mix(damp, tint(t, hinoki, WOOD_DRY, mean), tint(t, hinoki, WOOD_DAMP, mean))
    wood = t.mix(t.mul(t.math("SUBTRACT", 1.0, damp), 0.3), wood, UNDERCOAT)

    paint = t.mix(t.add(t.mul(up, 0.7), t.mul(big, 0.3), clamp=True), PAINT_SHADE, PAINT_SUN)
    paint = t.mix(t.mul(streak, t.mul(vertical, 0.3)), paint, t.scale(paint, 0.6))
    paint = t.scale(paint, t.lin(fine, 0.16, 0.92))  # mottle
    paint = t.mix(t.mul(crev, 0.6), paint, t.scale(paint, 0.5))
    # The underside stays damp: grime, then a green film of algae, heaviest low down.
    paint = t.mix(t.mul(down, 0.55), paint, t.scale(paint, 0.45))
    paint = t.mix(t.add(t.mul(low, 0.35), t.mul(down, t.lin(big, 0.5, 0.1)), clamp=True), paint, ALGAE)
    paint = t.mix(t.mul(railtop, 0.65), paint, HANDRAIL)

    moss = t.smooth(t.add(t.mul(low, 0.6), t.mul(down, 0.35), t.mul(crev, 0.4), t.lin(big, 0.35, -0.175), t.lin(fine, 0.3, -0.15)), 0.6, 0.78)
    moss_c = t.scale(t.image("moss_wood", "diff", 1.0, rot=math.pi / 2), 0.7)
    color = t.mix(moss, t.mix(bare, paint, wood), moss_c)

    rough_paint = t.add(0.45, t.lin(big, 0.12, -0.06), t.mul(streak, 0.1), t.mul(down, 0.08))
    rough_paint = t.mixf(railtop, rough_paint, 0.3)
    rough = t.mixf(moss, t.mixf(bare, rough_paint, t.lin(damp, -0.25, 0.85)), 0.92)

    wood_n = t.normal_map(t.image("hinoki_planks", "nor_gl", 1.89, color=False), t.lin(bare, 0.65, 0.35))
    normal = t.bump(t.math("SUBTRACT", 1.0, bare), 0.6, 0.0008, wood_n)
    t.finish(color, rough, 0.0, normal)
    return m, t


def deck_material():
    m = bpy.data.materials.new("BridgeDeck")
    t = Nodes(m)
    up, down = t.smooth(t.nz, 0.3, 0.9), t.smooth(t.math("MULTIPLY", t.nz, -1.0), 0.3, 0.9)
    low = t.smooth(t.pz, 0.2, -0.2)
    crev = t.crevice(0.06)
    big, fine = t.noise(1.4), t.noise(16.0, 6.0)
    walk = t.mul(up, t.smooth(t.math("ABSOLUTE", t.py), 0.45, 0.12))

    grey = t.bw(t.image("wood_planks_grey", "diff", 1.5))
    mean = mean_lum("wood_planks_grey")
    tone = t.attr("tone")
    damp = t.add(t.mul(down, 0.9), t.mul(low, 0.4), t.mul(crev, 0.4), clamp=True)
    dry = t.scale(tint(t, grey, WOOD_DRY, mean), t.lin(tone, 1.0, t.mul(walk, 0.18)))
    wood = t.mix(damp, dry, tint(t, grey, WOOD_DAMP, mean))
    moss = t.smooth(t.add(t.mul(crev, 0.55), t.mul(low, 0.4), t.mul(down, 0.45), t.lin(big, 0.35, -0.175), t.lin(fine, 0.3, -0.15)), 0.55, 0.75)
    moss_c = t.scale(t.image("moss_wood", "diff", 1.0), 0.7)
    color = t.mix(moss, wood, moss_c)

    rough = t.add(0.88, t.mul(walk, -0.15), t.mul(damp, -0.25), t.lin(big, 0.08, -0.04))
    rough = t.mixf(moss, rough, 0.92)
    normal = t.normal_map(t.image("wood_planks_grey", "nor_gl", 1.5, color=False), 1.0)
    t.finish(color, rough, 0.0, normal)
    return m, t


def cap_material():
    m = bpy.data.materials.new("BridgeBronze")
    t = Nodes(m)
    h, r = t.attr("h"), t.attr("r")
    crev = t.crevice(0.03)
    big, fine = t.noise(9.0), t.noise(60.0, 6.0)
    # Rain runs off the bulb's belly and down the neck: thin vertical streaks of verdigris there,
    # and a little in the collar's crease.
    streak = t.smooth(t.noise(1.0, 3.0, (160.0, 160.0, 4.0)), 0.6, 0.74)
    below = t.mul(t.math("SUBTRACT", 1.0, t.smooth(h, 0.38, 0.5)), t.smooth(h, 0.12, 0.2))  # belly to collar
    verd = t.smooth(t.add(t.mul(streak, below), t.mul(below, 0.2), t.mul(crev, 0.45), t.lin(big, 0.3, -0.15)), 0.3, 0.6)
    # Polished: the very tip, and scuffed patches on the upper belly where it gets touched.
    belly = t.mul(t.smooth(r, 0.9, 1.0), t.smooth(h, 0.4, 0.5))
    polish = t.math("MAXIMUM", t.smooth(h, 0.9, 0.97), t.mul(belly, t.smooth(big, 0.55, 0.7)))
    color = t.mix(polish, t.scale(PATINA, t.lin(fine, 0.4, 0.8)), BRONZE)
    color = t.mix(verd, color, t.scale(VERDIGRIS, t.lin(fine, 0.4, 0.8)))
    metal = t.mul(t.lin(polish, 0.7, 0.25), t.math("SUBTRACT", 1.0, verd))
    rough = t.add(0.55, t.mul(polish, -0.22), t.mul(verd, 0.2), t.lin(fine, 0.1, -0.05))
    normal = t.bump(t.noise(140.0, 4.0), 0.15, 0.0005)
    t.finish(color, rough, metal, normal)
    return m, t


# ---------------------------------------------------------------------------------------------
# Baking


VIEWS = {
    "ref": dict(eye=(4.5, -5.5, 1.6), target=(0, 0, 0.4), lens=28),
    "side": dict(eye=(0, -8, 0.6), target=(0, 0, 0.4), lens=35),
    "under": dict(eye=(1.4, -2.6, -0.55), target=(0, 0, 0.25), lens=24),
    "cap": dict(eye=(-2.05, -1.35, 1.35), target=(-2.68, -0.63, 1.08), lens=60),
}


def review(out, views):
    scene = bpy.context.scene
    try:
        scene.render.engine = "BLENDER_EEVEE_NEXT"
    except TypeError:
        scene.render.engine = "BLENDER_EEVEE"
    scene.render.resolution_x, scene.render.resolution_y = 960, 720
    world = bpy.data.worlds.new("Sky")
    scene.world = world
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.42, 0.6, 0.92, 1)
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.6
    sun = bpy.data.objects.new("Sun", bpy.data.lights.new("Sun", "SUN"))
    sun.data.energy = 5.0
    sun.rotation_euler = (math.radians(50), 0, math.radians(35))
    bpy.context.collection.objects.link(sun)
    bpy.ops.mesh.primitive_plane_add(size=40, location=(0, 0, -0.62))
    cam = bpy.data.objects.new("Cam", bpy.data.cameras.new("Cam"))
    bpy.context.collection.objects.link(cam)
    scene.camera = cam
    for v in views:
        spec = VIEWS[v]
        cam.location = Vector(spec["eye"])
        cam.rotation_euler = (Vector(spec["target"]) - cam.location).to_track_quat("-Z", "Y").to_euler()
        cam.data.lens = spec["lens"]
        scene.render.filepath = os.path.join(out, "review", v + ".png")
        bpy.ops.render.render(write_still=True)


def main():
    out, views, blend = parse_args()
    os.makedirs(os.path.join(out, "review"), exist_ok=True)
    # The baked maps, for inspection; they ship inside the glb, so they stay out of the repo.
    review_dir = os.path.join(ROOT, ".scratch", "bake", "bridge")
    os.makedirs(review_dir, exist_ok=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    deck, frame, cap = build()
    parts = [(deck, "deck", deck_material, P["bake"], ("color", "rough", "normal"), "BridgeDeck"),
             (frame, "frame", frame_material, P["bake"], ("color", "rough", "normal"), "BridgeLacquer"),
             (cap, "caps", cap_material, P["cap_bake"], ("color", "rough", "metal", "normal"), "BridgeBronze")]
    trees = {}
    for ob, part, make, *_ in parts:
        mat, trees[part] = make()
        ob.data.materials.append(mat)
        bake_uvs(ob, smart=part == "caps")
    setup_cycles(P["samples"], P["threads"], P["gpu"])
    baked = {part: bake(ob, trees[part], part, res, maps, review_dir) for ob, part, _, res, maps, _ in parts}
    for ob, part, _, _, _, name in parts:
        finalize(ob, name, baked[part], drop_attrs=("tone", "railtop", "h", "r"))
    objs = [deck, frame, cap]
    for ob in bpy.data.objects:
        ob.select_set(ob in objs)
    bpy.ops.export_scene.gltf(
        filepath=os.path.join(out, "bridge.glb"),
        export_format="GLB",
        use_selection=True,
        export_apply=True,
        export_tangents=True,
        export_vertex_color="NONE",
        export_all_vertex_colors=False,
        export_image_format="JPEG",
        export_image_quality=90,
    )
    tris = sum(sum(len(p.vertices) - 2 for p in ob.data.polygons) for ob in objs)
    stats = {"tris": tris, "params": P}
    with open(os.path.join(out, "stats.json"), "w") as f:
        json.dump(stats, f, indent=1)
    if views:
        review(out, views)
    if blend:
        bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out, "bridge.blend"), compress=True)
    print("BRIDGE_STATS", json.dumps({"tris": tris}))


main()
