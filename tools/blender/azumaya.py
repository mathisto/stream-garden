"""Builds an original rustic garden pavilion (azumaya) and exports it as glTF.

Run headless:

    blender -b --factory-startup --python tools/blender/azumaya.py -- --out assets/models/azumaya \
            [--views ref]

Output: <out>/azumaya.glb and <out>/stats.json; <out>/review/<view>.png for each view asked for.
The baked maps are also written to .scratch/bake/azumaya/ for review.

An azumaya is the small open shelter a Japanese stroll garden sets where its best view is, for
sitting and looking. This one is 2.2 m square between post centers:

- four round cedar posts, barked and slightly tapered, each on a rough footing stone that runs
  half a meter down so it stays planted on a slope;
- beams tying the post tops, projecting past the corners, with wall plates on the lower pair;
- benches of three planks along the back and both sides, the front left open toward the view;
- a pyramid (hogyo) roof of thick thatch, 0.25 m deep at the eaves and overhanging 0.75 m,
  rising to 4 m, capped at the top with a dark wooden box. It is open underneath: barked rafters
  (taruki) run from the beams up to the peak, a hip rafter at each corner and four commons a side.

Origin at the floor's center, Blender Z up, the open front facing -Y (glTF +Z).

Materials are Cycles node materials over CC0 Poly Haven scans, baked to color, roughness and
normal maps by bake.py (values from docs/research/2026-12-13-garden-materials.md):

- posts and rafters: `japanese_cedar_bark`, a little grayed, darker at the foot where rain splashes, with
  green algae low on the north (+Y) side;
- beams and benches: `japanese_cedar_planks` retinted to weathered sugi, silver-gray with the
  grain raised, bleached on the seats' tops and darker in the joints. Each face samples inside
  one clean board of the scan, so no board seams cross a beam;
- roof: `thatch_roof_angled`, its stalks laid down the slope, retinted to aged kaya, silvering
  toward the peak, greener with algae and moss toward the eaves and on the north slope; the cut
  face of the eave shows the stalks' ends in layers;
- footing stones: stone.py's granite;
- cap: the plank scan, dark.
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
from bake import ROOT, TEX, Nodes, bake, bake_uvs, finalize, mean_lum, setup_cycles, tint  # noqa: E402
from stone import MOSS_BASE, MOSS_TIP, bake_stone  # noqa: E402

HALF = 1.1  # post centers at +-HALF
EAVE_Z = 2.05  # top of the beams, where the roof sits
EAVE_HALF = HALF + 0.75
APEX_Z = 3.95
UNDER_PEAK_Z = APEX_Z - 0.5  # the roof's underside at the peak

# Linear colors (research note, section 1).
KAYA = (0.18, 0.14, 0.085)  # aged thatch
KAYA_SILVER = (0.24, 0.22, 0.19)  # the sunny upper slope, bleached
SUGI = (0.20, 0.17, 0.14)  # weathered cedar board
SUGI_BLEACHED = (0.26, 0.24, 0.21)  # seat tops, in the sun and sat on
DARK_WOOD = (0.045, 0.035, 0.028)
ALGAE = (0.05, 0.075, 0.028)

# The plank scan is 1.13 m square, boards about 8 cm wide. Centers of clean boards, as a fraction
# of the scan's width (found from its displacement map's column profile).
PLANKS_M = 1.13
BOARDS = [225 / 2048, 371 / 2048, 517 / 2048, 661 / 2048, 1398 / 2048, 1549 / 2048, 1694 / 2048, 1836 / 2048]
BOARD_HALF = 0.032  # usable half-width of a board, m
BARK_W, BARK_H = 1.0, 2.0  # the bark scan's size, m
THATCH_M = 0.54

BAKE = {"Posts": 2048, "Timber": 2048, "Thatch": 2048, "Cap": 512, "Stone": 512}


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out, views = "assets/models/azumaya", []
    i = 0
    while i < len(argv):
        if argv[i] == "--out":
            out = argv[i + 1]
            i += 2
        elif argv[i] == "--views":
            views = argv[i + 1].split(",")
            i += 2
        else:
            i += 1
    return out, views


class Builder:
    """A bmesh with a 'grain' UV map, in meters, written as each piece is made."""

    def __init__(self, seed):
        self.bm = bmesh.new()
        self.uv = self.bm.loops.layers.uv.new("grain")
        self.rng = random.Random(seed)

    def box(self, center, size, grain):
        """A board or beam whose grain runs along axis `grain` (0 x, 1 y, 2 z). Each face samples
        inside one board of the plank scan, squeezed across the grain to fit."""
        m = Matrix.Translation(Vector(center)) @ Matrix.Diagonal((*size, 1.0))
        verts = bmesh.ops.create_cube(self.bm, size=1.0, matrix=m)["verts"]
        faces = {f for v in verts for f in v.link_faces}
        board = self.rng.choice(BOARDS) * PLANKS_M
        along = self.rng.uniform(0.0, PLANKS_M)
        for f in faces:
            f.normal_update()
            ax = max(range(3), key=lambda i: abs(f.normal[i]))
            if ax == grain:
                # End grain: any small patch.
                a, b = [i for i in range(3) if i != ax]
                for loop in f.loops:
                    loop[self.uv].uv = (board + (loop.vert.co[a] - center[a]) * 0.5, along + loop.vert.co[b])
                continue
            across = 3 - ax - grain
            k = min(1.0, BOARD_HALF / (size[across] / 2))
            for loop in f.loops:
                p = loop.vert.co
                loop[self.uv].uv = (board + (p[across] - center[across]) * k, along + p[grain])

    def log(self, x, y, z0, z1, r0, r1, sides=16):
        """A tapered upright post from z0 to z1."""
        self.pole(Vector((x, y, z0)), Vector((x, y, z1)), r0, r1, sides)

    def pole(self, a, b, r0, r1, sides=8):
        """A tapered round pole from `a` to `b`, unwrapped around its axis: u is the distance
        around (m), v the distance along."""
        axis = b - a
        rot = axis.to_track_quat("Z", "Y").to_matrix().to_4x4()
        m = Matrix.Translation((a + b) / 2) @ rot
        verts = bmesh.ops.create_cone(self.bm, cap_ends=True, segments=sides, radius1=r0, radius2=r1, depth=axis.length, matrix=m)["verts"]
        faces = {f for v in verts for f in v.link_faces}
        inv = m.inverted()
        r = (r0 + r1) / 2
        turn = self.rng.uniform(0.0, BARK_W)
        for f in faces:
            local = [inv @ lp.vert.co for lp in f.loops]
            if all(abs(q.z - local[0].z) < 1e-6 for q in local):
                # An end cap.
                for loop, q in zip(f.loops, local):
                    loop[self.uv].uv = (q.x, q.y)
                continue
            us = [math.atan2(q.y, q.x) * r for q in local]
            if max(us) - min(us) > math.pi * r:
                us = [u + 2 * math.pi * r if u < 0 else u for u in us]
            for loop, u, q in zip(f.loops, us, local):
                loop[self.uv].uv = (u + turn, q.z + axis.length / 2)

    def planar(self, faces):
        """u across each face, v down its slope, so the straw runs the right way: v is the height
        for steep faces, and the distance from the axis for gentle ones."""
        for f in faces:
            f.normal_update()
            nrm = f.normal
            ax = max(range(3), key=lambda i: abs(nrm[i]))
            for loop in f.loops:
                p = loop.vert.co
                if ax == 2:
                    u, v = (p.y, p.x) if abs(nrm[0]) > abs(nrm[1]) else (p.x, p.y)
                else:
                    u, v = (p.y, p.z) if ax == 0 else (p.x, p.z)
                loop[self.uv].uv = (u, v)


def footing(bm, x, y, rng):
    """A rough stone, 0.1 m proud of the floor line and 0.5 m deep."""
    sides = 9
    top, bottom = [], []
    for k in range(sides):
        a = 2 * math.pi * k / sides + rng.uniform(-0.15, 0.15)
        r = 0.17 * rng.uniform(0.85, 1.15)
        top.append(bm.verts.new((x + r * 0.86 * math.cos(a), y + r * 0.86 * math.sin(a), 0.1 + rng.uniform(-0.015, 0.015))))
        bottom.append(bm.verts.new((x + r * 1.15 * math.cos(a), y + r * 1.15 * math.sin(a), -0.5)))
    for k in range(sides):
        bm.faces.new((bottom[k], bottom[(k + 1) % sides], top[(k + 1) % sides], top[k]))
    bm.faces.new(top)
    bm.faces.new(bottom[::-1])


def posts(b):
    for sx in (-1, 1):
        for sy in (-1, 1):
            b.log(sx * HALF, sy * HALF, 0.08, EAVE_Z - 0.06, 0.075, 0.062)
    # Rafters (taruki), barked poles under the open roof: a hip rafter up each corner to the
    # peak, and four commons on each side from the beam to the peak, all just under the thatch.
    peak = Vector((0.0, 0.0, UNDER_PEAK_Z - 0.06))
    for k in range(4):
        c, sn = math.cos(k * math.pi / 2), math.sin(k * math.pi / 2)
        corner = Vector((HALF * (c - sn), HALF * (c + sn), EAVE_Z + 0.02))
        b.pole(corner, peak, 0.05, 0.035)
        for t in (-0.6, -0.2, 0.2, 0.6):
            foot = Vector((HALF * c - t * HALF * sn, HALF * sn + t * HALF * c, EAVE_Z + 0.04))
            b.pole(foot, peak.lerp(foot, 0.08), 0.03, 0.022, sides=6)


def timber(b):
    # Beams: x-running pair under, y-running pair over, both projecting past the posts.
    for sy in (-1, 1):
        b.box((0, sy * HALF, EAVE_Z - 0.1), (2 * HALF + 0.42, 0.11, 0.13), 0)
    for sx in (-1, 1):
        b.box((sx * HALF, 0, EAVE_Z - 0.0), (0.11, 2 * HALF + 0.42, 0.11), 1)
    # Wall plates (keta) on the lower pair, up to the thatch, for the rafters to sit on.
    for sy in (-1, 1):
        b.box((0, sy * HALF, EAVE_Z - 0.005), (2 * HALF - 0.12, 0.1, 0.11), 0)
    # A tie beam across the middle, under the roof.
    b.box((0, 0, EAVE_Z + 0.02), (2 * HALF, 0.09, 0.1), 0)
    # Benches: back (+Y) and both sides, seat at 0.42 m, three planks on board supports.
    seat_z, depth = 0.42, 0.38
    for side in ("back", "left", "right"):
        for p in range(3):
            off = HALF - 0.08 - depth * (p + 0.5) / 3
            w = depth / 3 - 0.012
            if side == "back":
                b.box((0, off, seat_z), (2 * HALF - 0.16, w, 0.04), 0)
            else:
                sx = -1 if side == "left" else 1
                # From the open front to the back bench's front edge, not into it.
                y0, y1 = -(HALF - 0.19), HALF - 0.08 - depth - 0.005
                b.box((sx * off, (y0 + y1) / 2, seat_z), (w, y1 - y0, 0.04), 1)
        for t in (-0.75, 0.75):
            if side == "back":
                b.box((t, HALF - 0.08 - depth / 2, seat_z / 2 - 0.01), (0.045, depth - 0.1, seat_z - 0.02), 2)
            else:
                sx = -1 if side == "left" else 1
                b.box((sx * (HALF - 0.08 - depth / 2), t * 0.75 - 0.12, seat_z / 2 - 0.01), (depth - 0.1, 0.045, seat_z - 0.02), 2)


def roof(b):
    """The thatch: a square pyramid, closed underneath, as a 4-sided lathe turned so its edges
    run along x and y. Points are (distance from the axis to a corner, z)."""
    bm = b.bm
    s = math.sqrt(2)
    # Open underneath: the underside rises from the beams to half a meter under the peak, so
    # from the bench you look up into the pyramid and its rafters.
    profile = [
        (0.0, UNDER_PEAK_Z),
        (HALF * s, EAVE_Z + 0.06),
        (EAVE_HALF * s, EAVE_Z - 0.06),
        (EAVE_HALF * s + 0.02, EAVE_Z + 0.2),
        ((EAVE_HALF - 0.08) * s, EAVE_Z + 0.32),
        (0.95 * s, EAVE_Z + 1.25),
        (0.22 * s, APEX_Z - 0.05),
        (0.0, APEX_Z),
    ]
    rings = []
    for r, z in profile:
        ring = [bm.verts.new((r * math.cos(math.pi / 4 + k * math.pi / 2), r * math.sin(math.pi / 4 + k * math.pi / 2), z)) for k in range(4)]
        rings.append(ring)
    for a, c in zip(rings, rings[1:]):
        for k in range(4):
            q = (a[k], a[(k + 1) % 4], c[(k + 1) % 4], c[k])
            if len({v.co.to_tuple(5) for v in q}) < 3:
                continue
            try:
                bm.faces.new(q)
            except ValueError:
                pass
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    # The long slopes, cut finer, so the bake's normals and the shading follow the moss and the
    # layers rather than four flat triangles.
    slopes = [e for e in bm.edges if all(v.co.z > EAVE_Z + 0.3 for v in e.verts)]
    bmesh.ops.subdivide_edges(bm, edges=slopes, cuts=3, use_grid_fill=True)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    b.planar(bm.faces)


def cap(b):
    """A dark wooden box over the thatch's peak, and a short post on it."""
    b.box((0, 0, APEX_Z - 0.12), (0.5, 0.5, 0.2), 0)
    b.box((0, 0, APEX_Z + 0.02), (0.36, 0.36, 0.1), 1)
    b.log(0, 0, APEX_Z + 0.07, APEX_Z + 0.2, 0.05, 0.035, sides=10)


def scan(t, name, kind, w, h, color=True, rot=0.0):
    """A scan on the grain UVs, `w` by `h` meters."""
    img = bpy.data.images.load(os.path.join(TEX, name, f"{name}_{kind}_2k.jpg"), check_existing=True)
    img.colorspace_settings.name = "sRGB" if color else "Non-Color"
    m = t.new("ShaderNodeMapping")
    t.feed(m.inputs["Vector"], t.uv)
    m.inputs["Scale"].default_value = (1 / w, 1 / h, 1.0)
    m.inputs["Rotation"].default_value = (0.0, 0.0, rot)
    nd = t.new("ShaderNodeTexImage", image=img)
    t.feed(nd.inputs["Vector"], m.outputs[0])
    return nd.outputs["Color"]


def nx_ny(t):
    sep = t.new("ShaderNodeSeparateXYZ")
    t.feed(sep.inputs[0], t.normal)
    return sep.outputs["X"], sep.outputs["Y"]


def bark_material(m):
    t = Nodes(m)
    name = "japanese_cedar_bark"
    diff = scan(t, name, "diff", BARK_W, BARK_H)
    # A little grayed: the posts have stood in the weather for years.
    hsv = t.new("ShaderNodeHueSaturation")
    t.feed(hsv.inputs["Saturation"], 0.75)
    t.feed(hsv.inputs["Value"], 0.95)
    t.feed(hsv.inputs["Color"], diff)
    color = hsv.outputs["Color"]
    _, ny = nx_ny(t)
    # Damp at the foot, where rain splashes off the footing stone.
    foot = t.smooth(t.pz, 0.45, 0.1)
    color = t.mix(t.mul(foot, 0.4), color, (0.0, 0.0, 0.0))
    # Algae low on the north side, in patches.
    north = t.smooth(ny, 0.0, 0.7)
    low = t.smooth(t.pz, 1.2, 0.2)
    patches = t.smooth(t.noise(6.0, 3.0), 0.42, 0.62)
    color = t.mix(t.mul(t.mul(north, low), t.lin(patches, 0.6, 0.15)), color, ALGAE)
    rough = t.math("MULTIPLY_ADD", t.bw(scan(t, name, "rough", BARK_W, BARK_H, color=False)), 0.2, 0.75)
    normal = t.normal_map(scan(t, name, "nor_gl", BARK_W, BARK_H, color=False), 1.2)
    normal = t.bump(t.bw(scan(t, name, "disp", BARK_W, BARK_H, color=False)), 0.35, 0.01, normal)
    t.finish(color, rough, 0.0, normal)
    return t


def plank_material(m, target, bleached=None, contrast=0.8):
    t = Nodes(m)
    name = "japanese_cedar_planks"
    lum = t.bw(scan(t, name, "diff", PLANKS_M, PLANKS_M))
    mean = mean_lum(name)
    lum = t.lin(lum, contrast, (1 - contrast) * mean)
    color = tint(t, lum, target, mean)
    if bleached is not None:
        # The seats' tops: bleached by sun and worn by sitting.
        up = t.smooth(t.nz, 0.6, 0.9)
        color = t.mix(up, color, tint(t, lum, bleached, mean))
    # Darker in the joints and under the beams, where dirt and damp collect.
    color = t.mix(t.mul(t.crevice(0.08), 0.45), color, (0.0, 0.0, 0.0))
    disp = t.bw(scan(t, name, "disp", PLANKS_M, PLANKS_M, color=False))
    rough = t.math("MULTIPLY_ADD", disp, -0.08, 0.93)
    normal = t.normal_map(scan(t, name, "nor_gl", PLANKS_M, PLANKS_M, color=False), 0.8)
    # Weathering eats the soft earlywood deeper than the latewood: the grain stands up.
    normal = t.bump(disp, 0.6, 0.004, normal)
    t.finish(color, rough, 0.0, normal)
    return t


def thatch_material(m):
    t = Nodes(m)
    name = "thatch_roof_angled"
    nx, ny = nx_ny(t)
    lum = t.bw(scan(t, name, "diff", THATCH_M, THATCH_M))
    mean = mean_lum(name)
    color = tint(t, lum, KAYA, mean)
    # Silver toward the peak, where the sun and rain bleach the stalks most.
    high = t.smooth(t.pz, EAVE_Z + 0.5, APEX_Z - 0.4)
    color = t.mix(t.mul(high, t.lin(t.noise(2.0, 2.0), 0.8, 0.2)), color, tint(t, lum, KAYA_SILVER, mean))
    # The eaves and the north (+Y) slope stay damp: algae, then moss in clumps.
    eave = t.smooth(t.pz, EAVE_Z + 1.1, EAVE_Z + 0.15)
    north = t.smooth(ny, -0.1, 0.6)
    damp = t.add(t.mul(eave, 0.7), t.mul(north, 0.45), clamp=True)
    patches = t.noise(3.5, 4.0)
    color = t.mix(t.mul(damp, t.smooth(patches, 0.35, 0.65)), color, tint(t, lum, ALGAE, mean))
    clumps = t.smooth(t.noise(9.0, 5.0), 0.58, 0.7)
    up = t.smooth(t.nz, 0.3, 0.6)
    moss = t.mul(t.mul(clumps, up), t.lin(damp, 1.0, -0.15))
    fur = t.noise(180.0, 2.0)
    moss_color = t.mix(fur, MOSS_BASE, MOSS_TIP)
    color = t.mix(moss, color, moss_color)
    # The eave's cut face: the stalks' ends, about 5 mm across, in layers laid one over another.
    side = t.smooth(t.nz, 0.55, 0.25)
    under = t.smooth(t.nz, -0.3, -0.6)
    ends = t.new("ShaderNodeTexVoronoi", feature="F1")
    t.feed(ends.inputs["Vector"], t.pos)
    ends.inputs["Scale"].default_value = 190.0
    gap = t.smooth(ends.outputs["Distance"], 0.25, 0.05)
    layers = t.lin(t.noise(3.0, 2.0, stretch=(1.0, 1.0, 9.0)), 0.6, 0.6)
    end_color = t.scale(tint(t, t.lin(t.bw(ends.outputs["Color"]), 0.5, 0.75), (0.2, 0.16, 0.1), 1.0), layers)
    end_color = t.mix(t.mul(gap, 0.8), end_color, (0.01, 0.008, 0.006))
    color = t.mix(side, color, end_color)
    # Underneath, out of the weather, the straw keeps more of fresh kaya's gold (research note).
    color = t.mix(under, color, tint(t, lum, (0.2, 0.15, 0.08), mean))
    rough = t.mixf(moss, t.math("MULTIPLY_ADD", t.bw(scan(t, name, "rough", THATCH_M, THATCH_M, color=False)), 0.15, 0.8), 0.95)
    normal = t.normal_map(scan(t, name, "nor_gl", THATCH_M, THATCH_M, color=False), 1.3)
    height = t.bw(scan(t, name, "disp", THATCH_M, THATCH_M, color=False))
    normal = t.bump(height, 0.5, 0.02, normal)
    normal = t.bump(t.mul(gap, side), 0.8, 0.004, normal)
    normal = t.bump(t.mul(fur, moss), 0.5, 0.003, normal)
    t.finish(color, rough, 0.0, normal)
    # The scan's height, baked beside the other maps for relief mapping (src/relief.rs).
    t.signals["height"] = height
    return t


def mesh_object(name, bm):
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    try:
        me.set_sharp_from_angle(angle=math.radians(35))
    except AttributeError:
        pass
    for poly in me.polygons:
        poly.use_smooth = True
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    return ob


def favor_top(ob, shrink=0.35):
    """Shrinks the 'bake' UVs of downward faces (the roof's underside, seen only from the bench)
    and repacks, so the slopes get the texels."""
    bm = bmesh.new()
    bm.from_mesh(ob.data)
    uv = bm.loops.layers.uv["bake"]
    under = [f for f in bm.faces if f.normal.z < -0.5]
    loops = [lp for f in under for lp in f.loops]
    cu = sum(lp[uv].uv.x for lp in loops) / len(loops)
    cv = sum(lp[uv].uv.y for lp in loops) / len(loops)
    for lp in loops:
        lp[uv].uv = (cu + (lp[uv].uv.x - cu) * shrink, cv + (lp[uv].uv.y - cv) * shrink)
    bm.to_mesh(ob.data)
    bm.free()
    bpy.context.view_layer.objects.active = ob
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.pack_islands(rotate=True, margin=0.004)
    bpy.ops.object.mode_set(mode="OBJECT")


def baked_part(name, build, material, seed, review):
    b = Builder(seed)
    build(b)
    ob = mesh_object(name, b.bm)
    m = bpy.data.materials.new(name + "Nodes")
    t = material(m)
    ob.data.materials.append(m)
    bake_uvs(ob, smart=True, source="grain")
    if name == "Thatch":
        favor_top(ob)
    maps = ("color", "rough", "normal", "height") if name == "Thatch" else ("color", "rough", "normal")
    images = bake(ob, t, name.lower(), BAKE[name], maps, review)
    finalize(ob, name, images)
    return ob


def main():
    out, views = parse_args()
    out = os.path.abspath(out)
    os.makedirs(out, exist_ok=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    review = os.path.join(ROOT, ".scratch", "bake", "azumaya")
    os.makedirs(review, exist_ok=True)
    setup_cycles()
    obs = [
        baked_part("Posts", posts, bark_material, 1, review),
        baked_part("Timber", timber, lambda m: plank_material(m, SUGI, SUGI_BLEACHED), 2, review),
        baked_part("Thatch", roof, thatch_material, 3, review),
        baked_part("Cap", cap, lambda m: plank_material(m, DARK_WOOD, contrast=0.6), 4, review),
    ]
    # Footing stones: stone.py's granite, mossy at the floor line.
    rng = random.Random(4)
    bm = bmesh.new()
    for sx in (-1, 1):
        for sy in (-1, 1):
            footing(bm, sx * HALF, sy * HALF, rng)
    b = Builder(5)
    b.bm.free()
    b.bm, b.uv = bm, bm.loops.layers.uv.new("UVMap")
    b.planar(bm.faces)
    stone = mesh_object("Stone", bm)
    bake_uvs(stone, smart=True, source="UVMap")
    bake_stone(stone, "AzumayaStone", BAKE["Stone"], review, moss=1.2, lichen=1.0)
    obs.append(stone)

    for o in bpy.data.objects:
        o.select_set(o in obs)
    bpy.ops.export_scene.gltf(
        filepath=os.path.join(out, "azumaya.glb"),
        export_format="GLB",
        use_selection=True,
        export_tangents=True,
        export_vertex_color="NONE",
        export_image_format="JPEG",
        export_image_quality=90,
    )
    tris = {ob.name: sum(len(p.vertices) - 2 for p in ob.data.polygons) for ob in obs}
    stats = {"tris": tris, "height_m": APEX_Z + 0.2, "post_half": HALF, "eave_half": EAVE_HALF}
    with open(os.path.join(out, "stats.json"), "w") as f:
        json.dump(stats, f, indent=1)
    if views:
        render_views(out, views)
    print("AZUMAYA_STATS", json.dumps(stats))


def render_views(out, views):
    scene = bpy.context.scene
    try:
        scene.render.engine = "BLENDER_EEVEE_NEXT"
    except TypeError:
        scene.render.engine = "BLENDER_EEVEE"
    scene.render.resolution_x, scene.render.resolution_y = 900, 720
    world = bpy.data.worlds.new("Sky")
    scene.world = world
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.42, 0.6, 0.92, 1)
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.6
    sun = bpy.data.objects.new("Sun", bpy.data.lights.new("Sun", "SUN"))
    sun.data.energy = 5.0
    sun.rotation_euler = (math.radians(50), 0, math.radians(35))
    bpy.context.collection.objects.link(sun)
    bpy.ops.mesh.primitive_plane_add(size=30)
    cam = bpy.data.objects.new("Cam", bpy.data.cameras.new("Cam"))
    bpy.context.collection.objects.link(cam)
    scene.camera = cam
    os.makedirs(os.path.join(out, "review"), exist_ok=True)
    for v in views:
        cam.location = Vector((5.2, -6.4, 2.3))
        cam.rotation_euler = (Vector((0, 0, 1.6)) - cam.location).to_track_quat("-Z", "Y").to_euler()
        cam.data.lens = 40
        scene.render.filepath = os.path.join(out, "review", v + ".png")
        bpy.ops.render.render(write_still=True)


main()
