"""Builds Stream Garden's karikomi, clipped shrub mounds of satsuki azalea, tsuge (Japanese box) and
inutsuge (Japanese holly), some in late-spring flower, and exports each as glTF.

Run headless:

    blender -b --factory-startup --python tools/blender/karikomi.py -- --out assets/models/karikomi
            [--work DIR] [--review DIR] [--only NAME]

Output: <out>/<name>.glb for each variant in VARIANTS, and <out>/stats.json. The leaf atlases are
rendered through image files in --work (default .scratch/shrub/atlas); --review also renders
Eevee views of each shrub there.

The recipe and its sources are in docs/research/2026-12-15-shrubs.md. In short:

* Shape. A karikomi is a portion of a sphere at least twice as wide as tall, widest at the
  ground, its sides running nearly straight down. Each mound here is a smooth union of one to
  three superellipsoids (exponent about 2.5, so the skirt stands near vertical), with a faint
  unevenness from the shears.
* Leaves. Each species' shoot tips are modeled leaf by leaf: satsuki rosettes of 5 to 8
  lanceolate leaves, tsuge shoots of opposite oval leaf pairs, inutsuge shoots of alternate,
  finely toothed leaves; on the clipped shrubs about one leaf in six is cut across. Cycles
  renders them into a 4 by 2 atlas per species: four clusters of tips seen from above, one of
  pale new flush, one of the dark older growth inside the bush, and two seen from the side. Each
  cell is rendered flat for albedo, under a white sky for the occlusion inside a cluster, and as
  normals for a normal map. The game builds mips for both that keep their alpha coverage and
  their normals' length (`src/needles.rs`).
* Cards. Leaf cards cover an opaque inner shell, dark like the inside of a real bush. The outer
  layer lies nearly flat on the clipped surface, with some cards standing on edge so the outline
  is leafy; a sparser layer of old growth lies below it. Every card's normals are bent to the
  mound's own (SpeedTree's card smoothing), so the shrub shades as one mass and the normal map
  gives each leaf its own tilt. Vertex colors darken the base, the hollows between lobes and the
  deeper cards.
* Flowers. The azaleas carry a few hundred five-lobed flowers of real geometry, in clumps of one
  to three at the shoot tips, each cupped into a funnel, with its spotted upper lobe and its
  stamens painted on. The flowering shrubs have not been clipped yet this year (clipping follows
  the flowers), so their surface is shaggier.
* Twigs. A few dozen dark twigs run from the shell up into the leaves, where gaps show them.

Model units are the shrub's horizontal radius (the game scales each one by its radius, 0.26 to
0.75 m), Blender Z up, origin at the center of the base. Real sizes assume a radius of R_REF.
"""

import json
import math
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Vector, noise

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
Z = Vector((0.0, 0.0, 1.0))

# The radius (m) the game usually gives a shrub: one model unit is this many meters.
R_REF = 0.45
# How far out the clipped surface reaches at the base, in model units.
FOOT = 0.96

# ------------------------------------------------------------------------------------ atlas

# Cells are rendered at twice their stored size and averaged down, for clean edges.
CELL = 256
RENDER = 512
COLS, ROWS = 4, 2
# Where a shoot's base sits in a side cell, from the bottom.
BASE_V = 0.06
# What each cell holds.
CELLS = ["top", "top", "top", "top", "flush", "inner", "side", "side"]
TOP_CELLS = (0, 1, 2, 3)
FLUSH_CELL, INNER_CELL, SIDE_CELLS = 4, 5, (6, 7)

# Leaf colors are linear albedos.
SPECIES = {
    # Satsuki azalea: leaves 2 to 3.5 cm, lanceolate, dull dark green with a paler, hairy
    # underside, crowded in rosettes at the shoot tips.
    "azalea": dict(
        cell_m=0.085,
        tips=4,
        stem_r=0.0013,
        leaf=(0.034, 0.09, 0.022),
        flush=(0.07, 0.15, 0.03),
        old=(0.028, 0.062, 0.018),
        under=(0.06, 0.09, 0.045),
        rough=0.72,
        cut=0.0,
    ),
    # Tsuge: oval leaves 1 to 2 cm in opposite pairs, a fresher green, waxy.
    "tsuge": dict(
        cell_m=0.062,
        tips=8,
        stem_r=0.0008,
        leaf=(0.046, 0.115, 0.022),
        flush=(0.1, 0.19, 0.035),
        old=(0.03, 0.065, 0.016),
        under=(0.08, 0.13, 0.04),
        rough=0.56,
        cut=0.17,
    ),
    # Inutsuge: alternate leaves 1 to 2.5 cm with a finely toothed edge, dark and glossy.
    "inutsuge": dict(
        cell_m=0.066,
        tips=7,
        stem_r=0.0009,
        leaf=(0.026, 0.07, 0.018),
        flush=(0.06, 0.13, 0.03),
        old=(0.022, 0.048, 0.015),
        under=(0.05, 0.08, 0.035),
        rough=0.5,
        cut=0.17,
    ),
}
TWIG = (0.075, 0.055, 0.038)
CUT_EDGE = (0.16, 0.12, 0.06)

# ------------------------------------------------------------------------------------ shrubs

# name, seed, species, lobes (center x, center y, horizontal radius, height; before the
# footprint is scaled to FOOT), superellipse exponent, shagginess (0 freshly clipped, 1 a
# season's growth), and the flower color (linear) with the share of the upper surface in
# flower, or None.
VARIANTS = [
    ("box_low", 1, "tsuge", [(0.0, 0.0, 1.0, 0.44), (0.3, -0.22, 0.66, 0.5)], 2.7, 0.1, None),
    ("box_round", 2, "inutsuge", [(0.0, 0.0, 1.0, 0.7), (-0.16, 0.12, 0.82, 0.74)], 2.3, 0.05, None),
    (
        "azalea_pink",
        3,
        "azalea",
        [(-0.14, 0.02, 0.82, 0.54), (0.4, 0.3, 0.56, 0.62), (0.26, -0.42, 0.56, 0.48)],
        2.5,
        0.8,
        ((0.72, 0.16, 0.3), 0.95),
    ),
    (
        "azalea_white",
        4,
        "azalea",
        [(-0.04, 0.04, 0.9, 0.52), (0.36, -0.3, 0.56, 0.6)],
        2.5,
        0.7,
        ((0.78, 0.78, 0.72), 0.85),
    ),
    (
        "azalea_coral",
        5,
        "azalea",
        [(0.02, -0.06, 0.84, 0.56), (-0.42, 0.34, 0.54, 0.52), (0.4, 0.26, 0.52, 0.62)],
        2.5,
        0.85,
        ((0.8, 0.13, 0.07), 0.92),
    ),
]
# Flowers: satsuki flowers 4 to 5 cm across, in clumps of one to three.
FLOWER_M = 0.046
FLOWER_PX = 256


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out, work, review, only = "assets/models/karikomi", os.path.join(ROOT, ".scratch", "shrub", "atlas"), None, None
    i = 0
    while i < len(argv):
        a = argv[i]
        if a == "--out":
            out = argv[i + 1]
        elif a == "--work":
            work = argv[i + 1]
        elif a == "--review":
            review = argv[i + 1]
        elif a == "--only":
            only = argv[i + 1]
        i += 2
    return os.path.abspath(out), os.path.abspath(work), review and os.path.abspath(review), only


def lerp3(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def scale3(a, s):
    return tuple(x * s for x in a)


def perp(d):
    p = d.cross(Z) if abs(d.z) < 0.95 else d.cross(Vector((1.0, 0.0, 0.0)))
    return p.normalized()


def rotate(v, axis, ang):
    """Rodrigues: v turned by `ang` radians about the unit `axis`."""
    c, s = math.cos(ang), math.sin(ang)
    return v * c + axis.cross(v) * s + axis * axis.dot(v) * (1 - c)


def frames(pts):
    """Rotation-minimizing frames along a polyline: (tangent, side, other) at each point."""
    out = []
    t0 = (pts[1] - pts[0]).normalized()
    side = perp(t0)
    for i in range(len(pts)):
        t = (pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)]).normalized()
        side = (side - t * side.dot(t)).normalized()
        out.append((t, side, t.cross(side)))
    return out


# ----------------------------------------------------------------------------- leaf models


def blade_width(kind, s):
    """Half-width of a leaf blade at s (0 base, 1 tip), as a share of the widest point."""
    if kind == "azalea":
        # Lanceolate to elliptic: a wedge base, widest a little below the middle, an acute tip.
        return math.sin(math.pi * s**0.85) ** 0.8 * (1.0 - 0.12 * s) / 0.93
    if kind == "tsuge":
        # Obovate: widest beyond the middle, a broad rounded tip.
        return (s**0.6 * (1.0 - s) ** 0.3) / 0.645
    # Inutsuge: elliptic, the edge finely toothed (crenate).
    return math.sin(math.pi * s) ** 0.7 * (1.0 + 0.07 * abs(math.sin(math.pi * 7 * s)))


def leaf(lay, base, d, up, length, width, kind, color, under, rng, cut=1.0):
    """One leaf: a short stalk, then a blade folded along its midrib and bowed along its length.
    `d` points from stalk to tip, `up` is the blade's upper side. `cut` < 1 shears the blade off
    across at that share of its length, leaving a pale cut edge."""
    bm, col, und = lay
    d = d.normalized()
    side = up.cross(d)
    if side.length < 1e-6:
        side = perp(d)
    side.normalize()
    up = d.cross(side).normalized()
    # A little twist about the midrib.
    tw = rng.uniform(-0.35, 0.35)
    side, up = side * math.cos(tw) + up * math.sin(tw), up * math.cos(tw) - side * math.sin(tw)
    fold = {"azalea": 0.22, "tsuge": -0.12, "inutsuge": 0.06}[kind] * rng.uniform(0.6, 1.3)
    bow = {"azalea": -0.1, "tsuge": -0.06, "inutsuge": -0.04}[kind] * rng.uniform(0.3, 1.6)
    stalk = 0.07
    rows = [0.0, 0.07, 0.16, 0.3, 0.45, 0.6, 0.74, 0.86, 0.95, 1.0]
    if cut < 1.0:
        rows = [s for s in rows if s < cut] + [cut]
    cols = (-1.0, -0.5, 0.0, 0.5, 1.0)
    grid = []
    for s in rows:
        sb = max(0.0, (s - stalk) / (1 - stalk))
        hw = 0.5 * width * (blade_width(kind, sb) if s > stalk else 0.06)
        row = []
        for w in cols:
            p = base + d * (s * length) + side * (w * hw) + up * (fold * abs(w) * hw + bow * length * s * s)
            v = bm.verts.new(p)
            c = color
            if abs(w) < 0.01 and s > stalk:
                # The midrib, paler.
                c = lerp3(color, (color[0] * 1.6, color[1] * 1.45, color[2] * 1.3), 0.7)
            if s <= stalk:
                c = lerp3(color, TWIG, 0.5)
            if cut < 1.0 and s == cut:
                c = CUT_EDGE
            v[col] = (*c, 1.0)
            v[und] = (*(under if s > stalk else c), 1.0)
            row.append(v)
        grid.append(row)
    for i in range(len(rows) - 1):
        for j in range(len(cols) - 1):
            f = bm.faces.new([grid[i][j], grid[i][j + 1], grid[i + 1][j + 1], grid[i + 1][j]])
            f.smooth = True
            f.normal_update()
            if f.normal.dot(up) < 0:
                f.normal_flip()


def strand(lay, pts, radii, color, sides=6):
    """A thin twig through `pts`, ending in a point when the last radius is 0."""
    bm, col, und = lay
    fr = frames(pts)
    rings = []
    for p, r, (t, s, o) in zip(pts, radii, fr):
        ring = []
        for k in range(sides):
            a = 2 * math.pi * k / sides
            v = bm.verts.new(p + (s * math.cos(a) + o * math.sin(a)) * r)
            v[col] = (*color, 1.0)
            v[und] = (*color, 1.0)
            ring.append(v)
        rings.append(ring)
    for ra, rb in zip(rings, rings[1:]):
        for k in range(sides):
            f = bm.faces.new((ra[k], ra[(k + 1) % sides], rb[(k + 1) % sides], rb[k]))
            f.smooth = True


def leaf_color(base, rng, spread=0.18):
    v = rng.uniform(1 - spread, 1 + spread)
    return (base[0] * v * rng.uniform(0.85, 1.2), base[1] * v, base[2] * v * rng.uniform(0.85, 1.15))


def shoot(lay, species, tip, axis, rng, color, scale=1.0, stem=0.035, cut=0.0, young=False, leafy=0.024):
    """One shoot ending at `tip`, pointing along `axis`: a twig with the species' leaves over
    its last `leafy` meters."""
    sp = SPECIES[species]
    axis = axis.normalized()
    side = perp(axis)
    under = sp["under"]
    base = tip - axis * stem * scale
    bend = side * rng.uniform(-0.15, 0.15) * stem * scale
    r = sp["stem_r"] * scale
    strand(lay, [base, base.lerp(tip, 0.5) + bend, tip], [r * 1.25, r, r * 0.75], TWIG, 5)

    def cut_at():
        return rng.uniform(0.45, 0.8) if rng.random() < cut else 1.0

    if species == "azalea":
        # A terminal rosette, spiralled, and a looser whorl of older leaves below it.
        n = int(rng.integers(5, 9))
        phi0 = rng.uniform(0, 2 * math.pi)
        for k in range(n):
            phi = phi0 + k * 2.39996 + rng.uniform(-0.2, 0.2)
            radial = rotate(side, axis, phi)
            theta = math.radians(rng.uniform(46, 74) if not young else rng.uniform(25, 50))
            d = axis * math.cos(theta) + radial * math.sin(theta)
            ln = rng.uniform(0.018, 0.031) * scale * (0.75 if young else 1.0)
            b = tip - axis * rng.uniform(0.0, 0.004) * scale + radial * 0.0012 * scale
            leaf(lay, b, d, axis, ln, ln * rng.uniform(0.36, 0.46), "azalea", leaf_color(color, rng), under, rng)
        if not young:
            for k in range(int(rng.integers(2, 5))):
                phi = phi0 + 1.3 + k * 2.1 + rng.uniform(-0.3, 0.3)
                radial = rotate(side, axis, phi)
                theta = math.radians(rng.uniform(78, 100))
                d = axis * math.cos(theta) + radial * math.sin(theta)
                ln = rng.uniform(0.025, 0.034) * scale
                b = tip - axis * rng.uniform(0.01, 0.017) * scale
                leaf(lay, b, d, axis, ln, ln * rng.uniform(0.36, 0.44), "azalea", leaf_color(scale3(color, 0.8), rng), under, rng)
        # The bud at the tip.
        bud = lerp3(color, TWIG, 0.4)
        strand(lay, [tip, tip + axis * 0.004 * scale, tip + axis * 0.007 * scale], [0.0018 * scale, 0.0014 * scale, 0.0], bud, 5)
    elif species == "tsuge":
        # Opposite pairs, each pair turned a quarter from the last; the youngest pair at the tip
        # small and upright.
        pairs = max(3, int(leafy / 0.0065) + int(rng.integers(0, 2)))
        phi0 = rng.uniform(0, 2 * math.pi)
        for k in range(pairs):
            f = k / max(pairs - 1, 1)
            at = tip - axis * (0.002 + f * (leafy - 0.002)) * scale
            theta = math.radians(28 + 42 * f + rng.uniform(-8, 8)) if not young else math.radians(20 + 25 * f)
            ln = (0.007 + 0.009 * min(1.0, f * 1.8)) * rng.uniform(0.85, 1.15) * scale
            for sgn in (1, -1):
                turn = phi0 + k * math.pi / 2 + (0 if sgn > 0 else math.pi) + rng.uniform(-0.15, 0.15)
                radial = rotate(side, axis, turn)
                d = axis * math.cos(theta) + radial * math.sin(theta)
                c = cut_at() if f > 0.3 else 1.0
                leaf(lay, at, d, axis, ln, ln * rng.uniform(0.58, 0.7), "tsuge", leaf_color(color, rng, 0.14), under, rng, c)
    else:
        # Alternate leaves, spiralled.
        n = max(6, int(leafy / 0.0035) + int(rng.integers(0, 3)))
        phi0 = rng.uniform(0, 2 * math.pi)
        for k in range(n):
            f = k / (n - 1)
            at = tip - axis * (0.001 + f * (leafy + 0.002)) * scale
            radial = rotate(side, axis, phi0 + k * 2.39996)
            theta = math.radians(32 + 40 * f + rng.uniform(-8, 8)) if not young else math.radians(22 + 28 * f)
            ln = (0.009 + 0.011 * min(1.0, f * 1.6)) * rng.uniform(0.85, 1.15) * scale
            d = axis * math.cos(theta) + radial * math.sin(theta)
            c = cut_at() if f > 0.3 else 1.0
            leaf(lay, at, d, axis, ln, ln * rng.uniform(0.45, 0.55), "inutsuge", leaf_color(color, rng, 0.14), under, rng, c)


def build_cell(species, what, rng):
    """The leaf cluster one atlas cell shows, centered on the origin; top views look down -Z,
    side views look along +Y with the shoots rising along +Z from z = 0."""
    sp = SPECIES[species]
    bm = bmesh.new()
    lay = (bm, bm.verts.layers.float_color.new("Col"), bm.verts.layers.float_color.new("Under"))
    cm = sp["cell_m"]
    if what in ("top", "flush", "inner"):
        n = sp["tips"] + (1 if what == "flush" else 0) - (1 if what == "inner" else 0)
        # Tip positions spread over the cell, kept apart.
        pts = []
        tries = 0
        while len(pts) < n and tries < 2000:
            tries += 1
            q = Vector((rng.uniform(-0.3, 0.3) * cm, rng.uniform(-0.3, 0.3) * cm, 0.0))
            if all((q - p).length > cm * 0.75 / math.sqrt(n) for p in pts):
                pts.append(q)
        color = {"top": sp["leaf"], "flush": sp["flush"], "inner": sp["old"]}[what]
        # A lower layer of older tips fills the gaps between them.
        for _ in range(n // 2 if what != "inner" else 0):
            q = Vector((rng.uniform(-0.3, 0.3) * cm, rng.uniform(-0.3, 0.3) * cm, -0.016))
            axis = (Z + Vector((rng.normal(), rng.normal(), 0.0)) * 0.3).normalized()
            shoot(lay, species, q, axis, rng, scale3(sp["leaf"], 0.75), rng.uniform(0.9, 1.1), cut=sp["cut"])
        for q in pts:
            axis = (Z + Vector((rng.normal(), rng.normal(), 0.0)) * 0.22).normalized()
            depth = rng.uniform(-0.012, 0.0) if what != "inner" else rng.uniform(-0.02, -0.006)
            tip = q + Z * depth
            shoot(lay, species, tip, axis, rng, color, rng.uniform(0.9, 1.1), cut=sp["cut"], young=what == "flush")
        if what == "inner":
            # Bare twigs across the old growth.
            for _ in range(2):
                if rng.random() < 0.5:
                    a = Vector((rng.uniform(-0.4, 0.4) * cm, -0.48 * cm, -0.025))
                    b = Vector((rng.uniform(-0.4, 0.4) * cm, 0.48 * cm, -0.01))
                else:
                    a = Vector((-0.48 * cm, rng.uniform(-0.4, 0.4) * cm, -0.025))
                    b = Vector((0.48 * cm, rng.uniform(-0.4, 0.4) * cm, -0.01))
                mid = a.lerp(b, 0.5) + Vector((rng.normal() * 0.006, rng.normal() * 0.006, 0.004))
                strand(lay, [a, mid, b], [sp["stem_r"] * 1.8, sp["stem_r"] * 1.5, sp["stem_r"] * 1.2], TWIG, 6)
    else:
        n = 3 if species == "azalea" else 4
        for k in range(n):
            x = (-0.3 + 0.6 * (k + rng.uniform(0.25, 0.75)) / n) * cm
            axis = (Z + Vector((rng.uniform(-0.3, 0.3), rng.uniform(-0.15, 0.15), 0.0))).normalized()
            top = rng.uniform(0.5, 0.72) * cm
            tip = Vector((x, 0.0, 0.0)) + axis * top
            leafy = top * (0.45 if species == "azalea" else 0.8)
            shoot(lay, species, tip, axis, rng, sp["leaf"], rng.uniform(0.9, 1.1), stem=top, cut=sp["cut"], leafy=leafy)
            # A side shoot halfway up.
            s_axis = (axis + perp(axis) * rng.uniform(-0.7, 0.7)).normalized()
            s_tip = Vector((x, 0.0, 0.0)) + axis * top * 0.45 + s_axis * top * 0.35
            shoot(lay, species, s_tip, s_axis, rng, scale3(sp["leaf"], 0.85), 0.85, stem=top * 0.35, cut=sp["cut"], leafy=top * 0.3)
    # Keep everything inside the cell, so no leaf is cut by its edge.
    xs = [abs(v.co.x) for v in bm.verts]
    if what == "side":
        lim = max(max(xs) / (0.47 * cm), max(v.co.z for v in bm.verts) / ((0.95 - BASE_V) * cm), 1.0)
    else:
        lim = max(max(xs) / (0.47 * cm), max(abs(v.co.y) for v in bm.verts) / (0.47 * cm), 1.0)
    if lim > 1.0:
        for v in bm.verts:
            v.co /= lim
    return bm


def render_atlas(species, work, seed):
    """Renders one species' atlas with Cycles: returns (color RGBA, normal XYZ), top row first,
    color straight (not premultiplied) in linear light, normals in the card's tangent frame."""
    os.makedirs(work, exist_ok=True)
    rng = np.random.default_rng(seed)
    sp = SPECIES[species]
    cm = sp["cell_m"]
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    cy = scene.cycles
    cy.device = "CPU"
    cy.samples = 64
    cy.use_adaptive_sampling = False
    cy.use_denoising = False
    cy.seed = 0
    cy.use_animated_seed = False
    cy.max_bounces = 3
    cy.diffuse_bounces = 3
    cy.glossy_bounces = 0
    cy.transmission_bounces = 0
    cy.transparent_max_bounces = 0
    cy.filter_width = 1.2
    scene.render.film_transparent = True
    scene.render.resolution_x = scene.render.resolution_y = RENDER
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "OPEN_EXR"
    scene.render.image_settings.color_depth = "32"
    scene.view_settings.view_transform = "Standard"
    world = bpy.data.worlds.new("AtlasSky")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (1, 1, 1, 1)
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 1.0
    scene.world = world
    cam_data = bpy.data.cameras.new("AtlasCam")
    cam_data.type = "ORTHO"
    cam_data.ortho_scale = cm
    cam_data.clip_start, cam_data.clip_end = 0.01, 4.0
    cam = bpy.data.objects.new("AtlasCam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam

    def material(name, mode):
        m = bpy.data.materials.new(name)
        m.use_nodes = True
        nt = m.node_tree
        nt.nodes.clear()
        out = nt.nodes.new("ShaderNodeOutputMaterial")
        geo = nt.nodes.new("ShaderNodeNewGeometry")
        if mode == "normal":
            enc = nt.nodes.new("ShaderNodeVectorMath")
            enc.operation = "MULTIPLY_ADD"
            enc.inputs[1].default_value = (0.5, 0.5, 0.5)
            enc.inputs[2].default_value = (0.5, 0.5, 0.5)
            nt.links.new(geo.outputs["Normal"], enc.inputs[0])
            sh = nt.nodes.new("ShaderNodeEmission")
            nt.links.new(enc.outputs[0], sh.inputs["Color"])
        else:
            top = nt.nodes.new("ShaderNodeAttribute")
            top.attribute_name = "Col"
            und = nt.nodes.new("ShaderNodeAttribute")
            und.attribute_name = "Under"
            mix = nt.nodes.new("ShaderNodeMix")
            mix.data_type = "RGBA"
            nt.links.new(geo.outputs["Backfacing"], mix.inputs["Factor"])
            nt.links.new(top.outputs["Color"], mix.inputs["A"])
            nt.links.new(und.outputs["Color"], mix.inputs["B"])
            sh = nt.nodes.new("ShaderNodeBsdfDiffuse" if mode == "lit" else "ShaderNodeEmission")
            nt.links.new(mix.outputs["Result"], sh.inputs["Color"])
        nt.links.new(sh.outputs[0], out.inputs["Surface"])
        return m

    def lum(x):
        return x[..., 0] * 0.2126 + x[..., 1] * 0.7152 + x[..., 2] * 0.0722

    def down(x):
        return x.reshape(CELL, 2, CELL, 2, *x.shape[2:]).mean((1, 3))

    mats = [material("AtlasFlat", "flat"), material("AtlasLit", "lit"), material("AtlasNormal", "normal")]
    color_atlas = np.zeros((ROWS * CELL, COLS * CELL, 4))
    normal_atlas = np.zeros((ROWS * CELL, COLS * CELL, 3))
    for i, what in enumerate(CELLS):
        bm = build_cell(species, what, rng)
        me = bpy.data.meshes.new("Cell")
        bm.to_mesh(me)
        bm.free()
        ob = bpy.data.objects.new("Cell", me)
        scene.collection.objects.link(ob)
        if what == "side":
            cam.location = (0.0, -1.0, cm * (0.5 - BASE_V))
            cam.rotation_euler = (math.pi / 2, 0.0, 0.0)
        else:
            cam.location = (0.0, 0.0, 1.0)
            cam.rotation_euler = (0.0, 0.0, 0.0)
        shots = []
        for m in mats:
            me.materials.clear()
            me.materials.append(m)
            path = os.path.join(work, f"{species}_cell{i}_{m.name}.exr")
            scene.render.filepath = path
            bpy.ops.render.render(write_still=True)
            img = bpy.data.images.load(path)
            px = np.empty(RENDER * RENDER * 4, dtype=np.float32)
            img.pixels.foreach_get(px)
            bpy.data.images.remove(img)
            shots.append(px.reshape(RENDER, RENDER, 4)[::-1].astype(np.float64))
        bpy.data.objects.remove(ob)
        bpy.data.meshes.remove(me)
        f, lit, nrm = shots
        a = f[..., 3]
        # The share of the white sky each texel sees: leaves deep in a cluster are darker.
        seen = np.clip(lum(lit[..., :3]) / np.maximum(lum(f[..., :3]), 1e-5), 0.0, 1.0)
        seen = np.where(a > 1e-3, seen, 0.0)
        a2 = down(a)
        pre = down(f[..., :3] * (0.45 + 0.55 * seen)[..., None])
        color = np.where(a2[..., None] > 1e-4, pre / np.maximum(a2[..., None], 1e-4), 0.0)
        # Normals, premultiplied by coverage in the render: decode, face them toward the camera,
        # and turn them into the card's frame (u right, v up, out of the card to the viewer).
        n = (nrm[..., :3] / np.maximum(a[..., None], 1e-4)) * 2.0 - 1.0
        if what == "side":
            n = np.where(n[..., 1:2] > 0, -n, n)
            n = np.stack([n[..., 0], n[..., 2], -n[..., 1]], -1)
        else:
            n = np.where(n[..., 2:3] < 0, -n, n)
        flat = np.array([0.0, 0.0, 1.0])
        n = np.where(a[..., None] > 1e-3, n, flat)
        n = down(n * a[..., None])
        n = np.where(a2[..., None] > 1e-4, n / np.maximum(a2[..., None], 1e-4), flat)
        if what == "side":
            # A standing card's normal is the mound's, not its own: halve the leaves' tilt.
            n = n * 0.5 + flat * 0.5
        n = n / np.maximum(np.linalg.norm(n, axis=-1, keepdims=True), 1e-6)
        r, c = divmod(i, COLS)
        color_atlas[r * CELL : (r + 1) * CELL, c * CELL : (c + 1) * CELL] = np.concatenate([color, a2[..., None]], -1)
        normal_atlas[r * CELL : (r + 1) * CELL, c * CELL : (c + 1) * CELL] = n
    for m in mats:
        bpy.data.materials.remove(m)
    bpy.data.objects.remove(cam)
    color_atlas = bleed(color_atlas)
    normal_atlas = bleed(np.concatenate([normal_atlas, color_atlas[..., 3:4]], -1))[..., :3]
    normal_atlas /= np.maximum(np.linalg.norm(normal_atlas, axis=-1, keepdims=True), 1e-6)
    return color_atlas, normal_atlas


def bleed(rgba):
    """Spreads color into the transparent texels around the leaves, so filtering at their edges
    blends toward leaf color rather than black."""
    rgb, a = rgba[..., :3], rgba[..., 3:4]
    w = (a > 0.02).astype(np.float64)
    acc, wt = rgb * w, w.copy()
    out = rgb.copy()
    filled = w[..., 0] > 0
    for _ in range(24):
        acc = (acc + np.roll(acc, 1, 0) + np.roll(acc, -1, 0) + np.roll(acc, 1, 1) + np.roll(acc, -1, 1)) / 5
        wt = (wt + np.roll(wt, 1, 0) + np.roll(wt, -1, 0) + np.roll(wt, 1, 1) + np.roll(wt, -1, 1)) / 5
        grow = (~filled) & (wt[..., 0] > 1e-6)
        out[grow] = acc[grow] / wt[grow]
        filled |= grow
    mean = (rgb * w).sum((0, 1)) / max(w.sum(), 1.0)
    out[~filled] = mean
    out = np.where(w > 0, rgb, out)
    return np.concatenate([out, a], -1)


def to_image(name, arr, alpha, srgb=True):
    """A packed PNG from a top-down float array: color in linear light stored as sRGB, or data
    (a normal map) stored as it is."""
    h, w, c = arr.shape
    rgba = np.ones((h, w, 4))
    rgba[..., :3] = np.clip(arr[..., :3], 0, 1) ** (1 / 2.2) if srgb else np.clip(arr[..., :3], 0, 1)
    if alpha:
        rgba[..., 3] = np.clip(arr[..., 3], 0, 1)
    img = bpy.data.images.new(name, w, h, alpha=alpha)
    if not srgb:
        img.colorspace_settings.name = "Non-Color"
    img.pixels.foreach_set(np.ascontiguousarray(rgba[::-1]).astype(np.float32).ravel())
    img.file_format = "PNG"
    img.pack()
    return img


# ----------------------------------------------------------------------------- flower image


def flower_image(color, seed):
    """A satsuki flower seen face on, as RGBA (top row first, linear): five lobes fused for a
    third of their length, the upper lobe up with a blotch of darker spots, faint veins, a paler
    throat, and five stamens and a longer style curving up over the blotch."""
    rng = np.random.default_rng(seed)
    n = FLOWER_PX * 4
    y, x = np.mgrid[0:n, 0:n]
    u = (x + 0.5) / n * 2 - 1
    v = 1 - (y + 0.5) / n * 2
    r = np.hypot(u, v)
    phi = np.arctan2(v, u)
    # Lobe centers at 90 degrees (up) and every 72 from it.
    lobe = np.abs(np.cos((phi - math.pi / 2) * 2.5)) ** 0.55
    wobble = 1 + 0.02 * np.sin(phi * 23 + 1.3) + 0.015 * np.sin(phi * 37)
    outline = (0.58 + 0.37 * lobe) * wobble
    alpha = (r < outline).astype(np.float64)
    rgb = np.ones((n, n, 3)) * np.array(color)
    # Paler toward the throat, a little deeper toward the rims.
    throat = np.clip(1 - r / 0.2, 0, 1) ** 2
    pale = np.array(lerp3(color, (0.82, 0.85, 0.6), 0.4))
    rgb = rgb * (1 - throat[..., None]) + pale * throat[..., None]
    rgb *= (1.0 - 0.12 * np.clip((r - 0.5) / 0.4, 0, 1))[..., None]
    # The throat itself is deep and shaded.
    rgb *= (0.5 + 0.5 * np.clip(r / 0.16, 0, 1) ** 0.7)[..., None]
    # Veins: faint radial lines.
    veins = 0.5 + 0.5 * np.cos(phi * 70 + 2.0 * np.sin(phi * 9))
    rgb *= (1.0 - 0.07 * veins * np.clip(r / 0.5, 0, 1))[..., None]
    # The seams between lobes, a touch darker.
    seam = np.clip(1 - lobe / 0.12, 0, 1)
    rgb *= (1.0 - 0.18 * seam)[..., None]
    # The blotch: spots over the upper lobe's lower half; on a white flower they are green-brown.
    colored = max(color) - min(color) > 0.2
    spot_col = np.array(color) * np.array((0.45, 0.25, 0.32)) if colored else np.array((0.3, 0.3, 0.1))
    for _ in range(60):
        a = math.pi / 2 + rng.normal() * 0.32
        rr = rng.uniform(0.18, 0.55)
        cx, cy = rr * math.cos(a), rr * math.sin(a)
        rad = rng.uniform(0.012, 0.028) * (1.2 - rr)
        d = np.hypot(u - cx, v - cy)
        m = np.clip((rad - d) / (rad * 0.4) + 0.5, 0, 1)
        rgb = rgb * (1 - m[..., None]) + spot_col * m[..., None]
    # Stamens and the style: thin curves from the center up over the upper lobe.
    stamen = np.array(lerp3(color, (0.85, 0.8, 0.75), 0.4))
    for k in range(6):
        style = k == 5
        a = math.pi / 2 + ((k - 2) * 0.17 if not style else 0.0) + rng.normal() * 0.05
        length = rng.uniform(0.6, 0.72) if not style else 0.8
        curve = rng.uniform(-0.12, 0.12)
        ts = np.linspace(0.15, 1, 34)
        px = ts * length * np.cos(a + curve * ts)
        py = ts * length * np.sin(a + curve * ts)
        for qx, qy in zip(px, py):
            d = np.hypot(u - qx, v - qy)
            m = np.clip((0.008 - d) / 0.004 + 0.5, 0, 1) * 0.85
            rgb = rgb * (1 - m[..., None]) + stamen * m[..., None]
        d = np.hypot(u - px[-1], v - py[-1])
        m = np.clip((0.022 - d) / 0.01 + 0.5, 0, 1)
        tip = np.array((0.25, 0.4, 0.12) if style else (0.12, 0.06, 0.04))
        rgb = rgb * (1 - m[..., None]) + tip * m[..., None]
    rgba = np.concatenate([rgb, alpha[..., None]], -1)
    # Average down 4 by 4, color by coverage.
    sm = FLOWER_PX
    pre = (rgba[..., :3] * rgba[..., 3:4]).reshape(sm, 4, sm, 4, 3).mean((1, 3))
    a = rgba[..., 3].reshape(sm, 4, sm, 4).mean((1, 3))
    c = np.where(a[..., None] > 1e-4, pre / np.maximum(a[..., None], 1e-4), 0.0)
    return bleed(np.concatenate([c, a[..., None]], -1))


# ------------------------------------------------------------------------------------ shape


class Mound:
    """The clipped surface: a smooth union of superellipsoids, negative inside."""

    def __init__(self, lobes, expo, seed):
        self.lobes = np.array(lobes, dtype=np.float64)
        self.n = expo
        self.k = 0.13
        self.off = Vector((seed * 7.31, seed * 3.17, seed * 1.73))
        # Scale the footprint so it reaches FOOT at the base.
        reach = max(self.radius_at(a, 0.0) for a in np.linspace(0, 2 * math.pi, 360, endpoint=False))
        self.lobes[:, :3] *= FOOT / reach
        self.height = 1.0

    def fields(self, p):
        out = []
        for cx, cy, a, h in self.lobes:
            dxy = math.hypot(p[0] - cx, p[1] - cy) / a
            dz = max(p[2], 0.0) / h
            out.append(((dxy**self.n + dz**self.n) ** (1 / self.n) - 1.0) * min(a, h * 1.4))
        return out

    def value(self, p, detail=True):
        vals = self.fields(p)
        m = vals[0]
        for b in vals[1:]:
            h = max(self.k - abs(m - b), 0.0) / self.k
            m = min(m, b) - h * h * self.k * 0.25
        if detail:
            # The shears leave the surface faintly uneven.
            q = Vector(p) * 3.2 + self.off
            m += 0.012 * noise.noise(q) + 0.006 * noise.noise(q * 2.7)
        return m

    def crease(self, p):
        """0 on a lobe's face, toward 1 in the hollow where lobes meet."""
        vals = sorted(self.fields(p))
        if len(vals) < 2:
            return 0.0
        return max(0.0, 1.0 - (vals[1] - vals[0]) / self.k) ** 2

    def normal(self, p):
        e = 0.004
        g = Vector(
            (
                self.value((p[0] + e, p[1], p[2])) - self.value((p[0] - e, p[1], p[2])),
                self.value((p[0], p[1] + e, p[2])) - self.value((p[0], p[1] - e, p[2])),
                self.value((p[0], p[1], p[2] + e)) - self.value((p[0], p[1], p[2] - e)),
            )
        )
        return g.normalized() if g.length > 1e-9 else Z.copy()

    def surface(self, d, detail=True):
        """Where the ray from the base center along `d` leaves the mound."""
        lo, hi = 0.0, 3.0
        for _ in range(34):
            mid = 0.5 * (lo + hi)
            if self.value(d * mid, detail) < 0:
                lo = mid
            else:
                hi = mid
        return d * (0.5 * (lo + hi))

    def radius_at(self, az, z):
        d = Vector((math.cos(az), math.sin(az), 0.0))
        lo, hi = 0.0, 4.0
        for _ in range(30):
            mid = 0.5 * (lo + hi)
            if self.value((d.x * mid, d.y * mid, z), False) < 0:
                lo = mid
            else:
                hi = mid
        return lo


def shell_grid(mound, na=112, ne=26):
    """Points of the clipped surface on a grid of azimuth by elevation (0 at the ground, up to
    near the top), as rows of Vectors, and the top point. Sets the mound's height."""
    rows = []
    for i in range(ne):
        el = (math.pi / 2) * (i / ne) ** 1.1
        row = []
        for j in range(na):
            az = 2 * math.pi * j / na
            d = Vector((math.cos(el) * math.cos(az), math.cos(el) * math.sin(az), math.sin(el)))
            p = mound.surface(d)
            if i == 0:
                p.z = 0.0
            row.append(p)
        rows.append(row)
    top = mound.surface(Z.copy())
    mound.height = max([top.z] + [p.z for row in rows for p in row])
    return rows, top


def triangles(rows, top):
    tris = []
    na = len(rows[0])
    for i in range(len(rows) - 1):
        for j in range(na):
            a, b = rows[i][j], rows[i][(j + 1) % na]
            c, d = rows[i + 1][(j + 1) % na], rows[i + 1][j]
            tris.append((a, b, c))
            tris.append((a, c, d))
    for j in range(na):
        tris.append((rows[-1][j], rows[-1][(j + 1) % na], top))
    return tris


def scatter(tris, spacing, rng, keep=None):
    """Points spread over the triangles, area-weighted, at least `spacing` apart (Poisson disk by
    dart throwing on a grid hash). `keep(p)` can thin them."""
    areas = np.array([((b - a).cross(c - a)).length * 0.5 for a, b, c in tris])
    total = areas.sum()
    n = int(total / (spacing * spacing) * 6) + 50
    picks = rng.choice(len(tris), size=n, p=areas / total)
    r1, r2 = rng.random(n), rng.random(n)
    grid = {}
    out = []

    def near(p, key):
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                for dz in (-1, 0, 1):
                    for q in grid.get((key[0] + dx, key[1] + dy, key[2] + dz), ()):
                        if (q - p).length < spacing:
                            return True
        return False

    for t, x, y in zip(picks, r1, r2):
        a, b, c = tris[int(t)]
        sx = math.sqrt(x)
        p = a * (1 - sx) + b * (sx * (1 - y)) + c * (sx * y)
        if keep and not keep(p):
            continue
        key = (math.floor(p.x / spacing), math.floor(p.y / spacing), math.floor(p.z / spacing))
        if not near(p, key):
            grid.setdefault(key, []).append(p)
            out.append(p)
    return out


# ------------------------------------------------------------------------------------- build


def shade(mound, p, depth_share):
    """A card's vertex color: darker toward the base, in the hollows between lobes and deeper in
    the bush."""
    h = max(0.0, min(1.0, p.z / (mound.height * 0.75)))
    base = 0.6 + 0.4 * (h * (2 - h))
    hollow = 1.0 - 0.4 * mound.crease(p)
    deep = 1.0 - 0.45 * max(0.0, min(1.0, depth_share))
    return base * hollow * deep


def card(lay, normals, mound, corners, cell, flip, n_face, colors):
    """A leaf card: two faces back to back, sharing normals bent toward the mound's."""
    bm, uv, col = lay
    cx, cy = cell % COLS, cell // COLS
    quad = ((0, 0), (1, 0), (1, 1), (0, 1))
    shell_n = [mound.normal(p) for p in corners]
    for back in (False, True):
        verts = []
        for p, sn, c in zip(corners, shell_n, colors):
            v = bm.verts.new(p)
            v[col] = (*c, 1.0)
            nf = n_face if n_face.dot(sn) >= 0 else -n_face
            normals.append((nf * 0.12 + sn * 0.88).normalized())
            verts.append(v)
        order = (0, 1, 2, 3) if not back else (3, 2, 1, 0)
        f = bm.faces.new([verts[i] for i in order])
        f.smooth = True
        for loop, i in zip(f.loops, order):
            x, y = quad[i]
            x = 1 - x if flip else x
            loop[uv].uv = ((cx + 0.002 + 0.996 * x) / COLS, 1 - (cy + 1) / ROWS + (0.002 + 0.996 * y) / ROWS)


def build_leaves(mound, species, shag, rng, lay, normals, counts):
    """The leaf cards over the clipped surface and an inner layer of old growth below them.
    Returns the surface grid and its triangles."""
    sp = SPECIES[species]
    c = sp["cell_m"] / R_REF
    rows, top = shell_grid(mound)
    tris = triangles(rows, top)
    tint = rng.uniform(0.94, 1.04)

    def tone(p, depth, extra=1.0):
        s = shade(mound, p, depth) * extra * tint
        return (min(1.0, s * rng.uniform(0.96, 1.04)), min(1.0, s), min(1.0, s * rng.uniform(0.94, 1.04)))

    # The outer layer, flat on the surface, with standing cards among it.
    for p in scatter(tris, c * 0.36, rng):
        n = mound.normal(p)
        rim = 1.0 - abs(n.z)
        size = c * rng.uniform(0.85, 1.15)
        if rng.random() < 0.14 + 0.22 * rim + 0.1 * shag:
            axis = (n + Z * 0.25 + Vector((rng.normal(), rng.normal(), rng.normal())) * 0.18).normalized()
            e = rotate(perp(axis), axis, rng.uniform(0, math.pi))
            reach = rng.uniform(-0.08, 0.06) + shag * rng.uniform(0.0, 0.36)
            # The card's leaves top out near 0.9 of its height: put that `reach` past the surface.
            base = p + axis * (reach - 0.9 + BASE_V) * size
            corners = [base + e * (x - 0.5) * size + axis * (y - BASE_V) * size for x, y in ((0, 0), (1, 0), (1, 1), (0, 1))]
            colors = [tone(q, max(0.0, -mound.value(q)) / (0.6 * c)) for q in corners]
            cell = SIDE_CELLS[int(rng.integers(0, 2))]
            card(lay, normals, mound, corners, cell, rng.random() < 0.5, e.cross(axis).normalized(), colors)
            counts["standing"] = counts.get("standing", 0) + 1
        else:
            tilt_axis = rotate(perp(n), n, rng.uniform(0, 2 * math.pi))
            axis = rotate(n, tilt_axis, math.radians(rng.uniform(4, 12 + 14 * shag))).normalized()
            axis = (axis + Vector((rng.normal(), rng.normal(), rng.normal())) * 0.05).normalized()
            off = rng.uniform(-0.22, -0.02) + shag * rng.uniform(-0.05, 0.16)
            if rng.random() < 0.08:
                off -= rng.uniform(0.1, 0.25)
            center = p + n * off * size
            e1 = rotate(perp(axis), axis, rng.uniform(0, 2 * math.pi))
            e2 = axis.cross(e1)
            corners = [center + e1 * (x - 0.5) * size + e2 * (y - 0.5) * size for x, y in ((0, 0), (1, 0), (1, 1), (0, 1))]
            flush = rng.random() < (0.12 + 0.4 * max(0.0, n.z) ** 2) * (1.0 - 0.6 * shag)
            cell = FLUSH_CELL if flush else TOP_CELLS[int(rng.integers(0, 4))]
            colors = [tone(q, max(0.0, -off) / 0.6) for q in corners]
            card(lay, normals, mound, corners, cell, rng.random() < 0.5, axis, colors)
            counts["flat"] = counts.get("flat", 0) + 1
    # Old growth below, seen through the gaps.
    for p in scatter(tris, c * 0.55, rng):
        n = mound.normal(p)
        axis = (n + Vector((rng.normal(), rng.normal(), rng.normal())) * 0.25).normalized()
        size = c * rng.uniform(0.9, 1.2)
        center = p - n * rng.uniform(0.35, 0.5) * size
        e1 = rotate(perp(axis), axis, rng.uniform(0, 2 * math.pi))
        e2 = axis.cross(e1)
        corners = [center + e1 * (x - 0.5) * size + e2 * (y - 0.5) * size for x, y in ((0, 0), (1, 0), (1, 1), (0, 1))]
        cell = INNER_CELL if rng.random() < 0.7 else TOP_CELLS[int(rng.integers(0, 4))]
        colors = [tone(q, 0.6, 0.85) for q in corners]
        card(lay, normals, mound, corners, cell, rng.random() < 0.5, axis, colors)
        counts["inner"] = counts.get("inner", 0) + 1
    return rows, top, tris


def build_shell(mound, rows, top, depth, lay):
    """The opaque inner shell: the clipped surface pulled in by `depth`, dark like the inside of
    a bush, its rim tucked just under the ground."""
    bm, col = lay
    na = len(rows[0])
    vrows = []
    for i, row in enumerate(rows):
        vr = []
        for p in row:
            n = mound.normal(p)
            if i == 0:
                n = Vector((n.x, n.y, 0.0)).normalized()
            q = p - n * depth
            q.z = max(q.z, 0.0) if i > 0 else -0.03
            v = bm.verts.new(q)
            s = 0.55 + 0.45 * max(0.0, min(1.0, q.z / mound.height))
            v[col] = (0.014 * s, 0.022 * s, 0.009 * s, 1.0)
            vr.append(v)
        vrows.append(vr)
    vt = bm.verts.new(top - Z * depth)
    vt[col] = (0.014, 0.022, 0.009, 1.0)
    for i in range(len(vrows) - 1):
        for j in range(na):
            f = bm.faces.new((vrows[i][j], vrows[i][(j + 1) % na], vrows[i + 1][(j + 1) % na], vrows[i + 1][j]))
            f.smooth = True
    for j in range(na):
        f = bm.faces.new((vrows[-1][j], vrows[-1][(j + 1) % na], vt))
        f.smooth = True


def build_twigs(mound, tris, depth, rng, lay, count):
    """Dark twigs from the shell up into the leaves, where the gaps show them."""
    bm, col = lay
    for p in scatter(tris, 0.16, rng)[:count]:
        n = mound.normal(p)
        start = p - n * (depth + 0.02)
        end = p - n * rng.uniform(0.04, 0.09) + Vector((rng.normal(), rng.normal(), rng.normal())) * 0.02
        mid = start.lerp(end, 0.5) + perp(n) * rng.normal() * 0.012
        pts = [start, mid, end]
        r0 = rng.uniform(0.0035, 0.0055) / R_REF
        rings = []
        for p2, r, (t, s, o) in zip(pts, (r0, r0 * 0.75, r0 * 0.45), frames(pts)):
            ring = []
            for k in range(4):
                a = 2 * math.pi * k / 4 + 0.4
                v = bm.verts.new(p2 + (s * math.cos(a) + o * math.sin(a)) * r)
                g = rng.uniform(0.8, 1.1)
                v[col] = (0.06 * g, 0.045 * g, 0.032 * g, 1.0)
                ring.append(v)
            rings.append(ring)
        for ra, rb in zip(rings, rings[1:]):
            for k in range(4):
                f = bm.faces.new((ra[k], ra[(k + 1) % 4], rb[(k + 1) % 4], rb[k]))
                f.smooth = True


def flower_mesh(lay, normals, mound, center, axis, up, size, color):
    """A cupped funnel of 10 spokes by 3 rings, face on to `axis`, its upper lobe toward `up`;
    the lobes' outline comes from the flower image's alpha. Lobe tips and the notches between
    lie on spokes."""
    bm, uv, col = lay
    e2 = (up - axis * up.dot(axis)).normalized()
    e1 = e2.cross(axis).normalized()
    R = size * 0.5
    sn = mound.normal(center)
    rings = [0.0, 0.3, 0.66, 1.0]
    spokes = 10
    grid = []
    for i, s in enumerate(rings):
        row = []
        for k in range(1 if i == 0 else spokes):
            a = math.pi / 2 + 2 * math.pi * k / spokes
            radial = e1 * math.cos(a) + e2 * math.sin(a)
            # The funnel: a deep throat opening into a flat face, the rim just turned back.
            z = -0.42 * R * (1 - s) ** 2.2 - 0.04 * R * s**3
            v = bm.verts.new(center + radial * (s * R) + axis * z)
            # The cup's normal, bent part way to the mound's.
            slope = 0.42 * 2.2 * (1 - s) ** 1.2 - 0.12 * s * s
            nc = (axis - radial * slope).normalized() if i > 0 else axis.copy()
            normals.append((nc * 0.7 + sn * 0.3).normalized())
            g = 0.7 + 0.3 * s
            v[col] = (*(min(1.0, c * g) for c in color), 1.0)
            row.append((v, (0.5 + 0.5 * s * math.cos(a), 0.5 + 0.5 * s * math.sin(a))))
        grid.append(row)
    for k in range(spokes):
        tri = (grid[0][0], grid[1][k], grid[1][(k + 1) % spokes])
        f = bm.faces.new([x[0] for x in tri])
        f.smooth = True
        for loop, item in zip(f.loops, tri):
            loop[uv].uv = item[1]
    for i in range(1, len(rings) - 1):
        for k in range(spokes):
            q = [grid[i][k], grid[i][(k + 1) % spokes], grid[i + 1][(k + 1) % spokes], grid[i + 1][k]]
            f = bm.faces.new([x[0] for x in q])
            f.smooth = True
            for loop, item in zip(f.loops, q):
                loop[uv].uv = item[1]


def build_flowers(mound, tris, share, rng, lay, normals, counts):
    """Clumps of one to three flowers at the shoot tips over the upper surface: dense on top,
    thinning down the sides, some sunk among the leaves."""
    size = FLOWER_M / R_REF

    def keep(p):
        n = mound.normal(p)
        patch = 0.8 + 0.4 * (0.5 + 0.5 * noise.noise(p * 2.2 + mound.off))
        return rng.random() < share * max(0.0, min(1.0, (n.z + 0.35) / 0.9)) * patch

    for c in scatter(tris, size * 1.02, rng, keep):
        n = mound.normal(c)
        roll = rng.random()
        k = 1 if roll < 0.35 else (2 if roll < 0.85 else 3)
        side = rotate(perp(n), n, rng.uniform(0, 2 * math.pi))
        for j in range(k):
            at = c + rotate(side, n, j * 2 * math.pi / k) * size * 0.42 if k > 1 else c.copy()
            nn = mound.normal(at)
            axis = (nn * 0.75 + Z * 0.25 + Vector((rng.normal(), rng.normal(), rng.normal())) * 0.22).normalized()
            if k > 1:
                axis = (axis + (at - c).normalized() * 0.35).normalized()
            sunk = rng.uniform(-0.18, 0.12) * size
            if rng.random() < 0.22:
                sunk -= rng.uniform(0.1, 0.25) * size
            center = at + nn * sunk
            up = Z - axis * Z.dot(axis)
            up = perp(axis) if up.length < 0.1 else up.normalized()
            up = rotate(up, axis, rng.normal() * 0.35)
            g = rng.uniform(0.85, 1.0) * (0.75 if sunk < -0.15 * size else 1.0)
            g *= 0.8 + 0.2 * max(0.0, min(1.0, center.z / (mound.height * 0.7)))
            flower_mesh(lay, normals, mound, center, axis, up, size * rng.uniform(0.88, 1.1), (g, g, g))
            counts["flowers"] = counts.get("flowers", 0) + 1
        counts["clumps"] = counts.get("clumps", 0) + 1


# ------------------------------------------------------------------------------------ materials


def leaf_material(name, color_img, normal_img, rough):
    """The atlas times the vertex color, alpha cut at 0.5, and the normal map if there is one."""
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = color_img
    vc = nt.nodes.new("ShaderNodeVertexColor")
    vc.layer_name = "Color"
    mul = nt.nodes.new("ShaderNodeMix")
    mul.data_type = "RGBA"
    mul.blend_type = "MULTIPLY"
    mul.inputs["Factor"].default_value = 1.0
    nt.links.new(tex.outputs["Color"], mul.inputs["A"])
    nt.links.new(vc.outputs["Color"], mul.inputs["B"])
    nt.links.new(mul.outputs["Result"], bsdf.inputs["Base Color"])
    # Round on alpha is how the glTF exporter recognizes alphaMode MASK (cutoff 0.5).
    rnd = nt.nodes.new("ShaderNodeMath")
    rnd.operation = "ROUND"
    nt.links.new(tex.outputs["Alpha"], rnd.inputs[0])
    nt.links.new(rnd.outputs[0], bsdf.inputs["Alpha"])
    if normal_img is not None:
        ntex = nt.nodes.new("ShaderNodeTexImage")
        ntex.image = normal_img
        nmap = nt.nodes.new("ShaderNodeNormalMap")
        nt.links.new(ntex.outputs["Color"], nmap.inputs["Color"])
        nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])
    bsdf.inputs["Roughness"].default_value = rough
    return m


def plain_material(name, rough):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    vc = nt.nodes.new("ShaderNodeVertexColor")
    vc.layer_name = "Color"
    nt.links.new(vc.outputs["Color"], bsdf.inputs["Base Color"])
    bsdf.inputs["Roughness"].default_value = rough
    m.use_backface_culling = True
    return m


# --------------------------------------------------------------------------------------- review


def review(out_dir, name, height):
    """Eevee views of the shrub (scaled to R_REF) on a moss-colored ground."""
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE"
    scene.render.resolution_x, scene.render.resolution_y = 800, 600
    scene.render.film_transparent = False
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_depth = "8"
    scene.view_settings.view_transform = "AgX"
    world = bpy.data.worlds.new("Sky")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.42, 0.6, 0.92, 1)
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.8
    scene.world = world
    sun_data = bpy.data.lights.new("Sun", "SUN")
    sun_data.energy = 4.5
    sun_data.angle = math.radians(2)
    sun = bpy.data.objects.new("Sun", sun_data)
    sun.rotation_euler = (math.radians(50), math.radians(8), math.radians(140))
    scene.collection.objects.link(sun)
    gm = bpy.data.meshes.new("Ground")
    gbm = bmesh.new()
    bmesh.ops.create_grid(gbm, x_segments=1, y_segments=1, size=3.0)
    gbm.to_mesh(gm)
    gbm.free()
    gmat = bpy.data.materials.new("Moss")
    gmat.use_nodes = True
    gmat.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.05, 0.07, 0.03, 1)
    gmat.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 0.95
    gm.materials.append(gmat)
    ground = bpy.data.objects.new("Ground", gm)
    ground.location.z = -0.04 * R_REF
    scene.collection.objects.link(ground)
    cam = bpy.data.objects.new("Cam", bpy.data.cameras.new("Cam"))
    scene.collection.objects.link(cam)
    scene.camera = cam
    h = height * R_REF
    views = {
        "three_quarter": ((1.25, -1.1, 0.95), (0.0, 0.0, h * 0.45), 40),
        "top": ((0.05, -0.35, 1.6), (0.0, 0.0, h * 0.5), 45),
        "close": ((0.42, -0.36, h + 0.18), (0.12, -0.08, h * 0.75), 40),
        "base": ((0.75, -0.55, 0.08), (0.15, -0.1, h * 0.25), 40),
        "backlit": ((-1.2, 1.0, 0.7), (0.0, 0.0, h * 0.45), 40),
    }
    os.makedirs(out_dir, exist_ok=True)
    for view, (eye, target, lens) in views.items():
        cam.location = eye
        cam.rotation_euler = (Vector(target) - Vector(eye)).to_track_quat("-Z", "Y").to_euler()
        cam.data.lens = lens
        scene.render.filepath = os.path.join(out_dir, f"{name}_{view}.png")
        bpy.ops.render.render(write_still=True)


# ----------------------------------------------------------------------------------------- main


def main():
    out, work, review_dir, only = parse_args()
    os.makedirs(out, exist_ok=True)
    variants = [v for v in VARIANTS if only is None or v[0] == only]
    atlases = {}
    for species in sorted({v[2] for v in variants}):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        atlases[species] = render_atlas(species, work, 101 + 17 * sorted(SPECIES).index(species))
    stats = {}
    stats_path = os.path.join(out, "stats.json")
    if only and os.path.exists(stats_path):
        with open(stats_path) as f:
            stats = json.load(f)
    for name, seed, species, lobes, expo, shag, flower in variants:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        rng = np.random.default_rng(seed * 1009 + 7)
        mound = Mound(lobes, expo, seed)
        sp = SPECIES[species]
        counts = {}

        leaf_bm = bmesh.new()
        leaf_lay = (leaf_bm, leaf_bm.loops.layers.uv.new("UVMap"), leaf_bm.verts.layers.float_color.new("Color"))
        leaf_normals = []
        rows, top, tris = build_leaves(mound, species, shag, rng, leaf_lay, leaf_normals, counts)

        shell_bm = bmesh.new()
        shell_lay = (shell_bm, shell_bm.verts.layers.float_color.new("Color"))
        depth = 0.5 * sp["cell_m"] / R_REF
        build_shell(mound, rows, top, depth, shell_lay)
        build_twigs(mound, tris, depth, rng, shell_lay, 70 if species == "azalea" else 50)

        flower_bm = None
        if flower:
            flower_bm = bmesh.new()
            flower_lay = (flower_bm, flower_bm.loops.layers.uv.new("UVMap"), flower_bm.verts.layers.float_color.new("Color"))
            flower_normals = []
            build_flowers(mound, tris, flower[1], rng, flower_lay, flower_normals, counts)

        color, normal = atlases[species]
        leaf_img = to_image(f"{species}_leaves", color, True)
        normal_img = to_image(f"{species}_leaves_normal", normal * 0.5 + 0.5, False, srgb=False)

        root = bpy.data.objects.new(name, None)
        objs = [root]

        def add(obj_name, bm, mat, custom=None):
            me = bpy.data.meshes.new(obj_name)
            bm.to_mesh(me)
            bm.free()
            if custom is not None:
                me.normals_split_custom_set_from_vertices([tuple(v) for v in custom])
            me.materials.append(mat)
            me.color_attributes.active_color = me.color_attributes["Color"]
            me.color_attributes.render_color_index = list(me.color_attributes).index(me.color_attributes["Color"])
            ob = bpy.data.objects.new(obj_name, me)
            ob.parent = root
            objs.append(ob)
            return me

        shell_me = add("ShrubShell", shell_bm, plain_material("ShrubShell", 0.9))
        lm = leaf_material("ShrubLeaves", leaf_img, normal_img, sp["rough"])
        # Each card is two faces back to back with the same normals, so one-sided.
        lm.use_backface_culling = True
        leaf_me = add("ShrubLeaves", leaf_bm, lm, leaf_normals)
        flower_me = None
        if flower_bm is not None:
            fimg = to_image(f"{name}_flower", flower_image(flower[0], seed), True)
            fm = leaf_material("ShrubFlowers", fimg, None, 0.55)
            fm.use_backface_culling = False
            flower_me = add("ShrubFlowers", flower_bm, fm, flower_normals)
        scene = bpy.context.scene
        for o in objs:
            scene.collection.objects.link(o)
        bpy.ops.object.select_all(action="DESELECT")
        for o in objs:
            o.select_set(True)
        bpy.ops.export_scene.gltf(
            filepath=os.path.join(out, name + ".glb"),
            export_format="GLB",
            use_selection=True,
            export_yup=True,
            export_normals=True,
            # Blender's tangents came out a bit different from one run to the next; Bevy builds
            # them itself for a material with a normal map.
            export_tangents=False,
            export_vertex_color="NAME",
            export_vertex_color_name="Color",
            export_all_vertex_colors=False,
            export_apply=True,
            export_image_format="AUTO",
        )

        def tris_of(me):
            return sum(len(p.vertices) - 2 for p in me.polygons) if me else 0

        stats[name] = {
            "species": species,
            "height": round(mound.height, 3),
            "tris": tris_of(shell_me) + tris_of(leaf_me) + tris_of(flower_me),
            "shell_tris": tris_of(shell_me),
            "leaf_tris": tris_of(leaf_me),
            "flower_tris": tris_of(flower_me),
            "counts": dict(sorted(counts.items())),
            "atlas_px": [COLS * CELL, ROWS * CELL],
        }
        print("KARIKOMI_STATS " + name + " " + json.dumps(stats[name]))
        if review_dir:
            root.scale = (R_REF, R_REF, R_REF)
            bpy.context.view_layer.update()
            review(review_dir, name, mound.height)
    with open(stats_path, "w", newline="\n") as f:
        json.dump(dict(sorted(stats.items())), f, indent=1)


main()
