"""Builds rill's garden pine, a cloud-pruned Japanese black pine (kuromatsu niwaki), and exports
it as glTF.

Run headless:

    blender -b --factory-startup --python tools/blender/pine.py -- --out assets/models/pine
            [--seed 3] [--work DIR] [--review DIR]

Output: <out>/pine.glb and <out>/stats.json. The needle atlas is rendered through image files in
--work (default .scratch/pine/atlas); --review also renders a few Eevee views of the tree there.

The recipe and its sources are in docs/research/2026-12-15-pine.md. In short:

* Needles. Five kinds of needle tuft are modeled from real geometry: a short shoot with 8 to 18
  needle pairs (7 to 8 pairs is what momiage leaves on a garden pine) of 6 to 8.5 cm needles,
  splayed in a spiral around it, with gray winter buds or this spring's pale candles at the tip.
  Cycles renders each from the side and some from above into a 4 by 2 atlas (2048 by 1024),
  once flat for the albedo and once under a white sky so that the needles deep in a tuft come
  out darker. The game builds coverage-preserving mips for it (`src/needles.rs`), so a tuft
  keeps its body at 10 m instead of dissolving.
* Pads. Each limb ends in a half-dome cloud. Underneath is a flat fan of branches that splits
  like the veins of a leaf, seen from below. Over it, whorls of one to three shoots are spread
  7 cm apart over a half-ellipsoid with a flat underside, plus a sparser inner layer, and a thin
  spur carries each whorl up from the nearest branch. Each shoot is a tuft of two crossed side
  cards and, for most kinds, a card across it. Card normals are bent toward the dome around the
  pad's center (SpeedTree's Card Smoothing), and every card is two faces back to back with the
  same outward normals, so a pad shades as one soft mass from any side. Pads stand apart, with
  sky between them.
* Trunk and limbs. An S-curved trunk leaning about 20 degrees, tapering from 13.5 cm to 4.5 cm,
  with a lobed root flare, swollen collars where limbs leave it, and the plates of the CC0
  Poly Haven `pine_bark` scan pushed out of its surface from the scan's own height map, so the
  outline is plated too. Limbs leave near level, dip and rise into their pads. Thin branches
  wear a paler, smoother bark (`PineTwig`).
* Wind. Every vertex carries `_WIND` (r: how far out on the tree, g: a phase per pad) for
  `assets/shaders/sway.wesl`, as on the sakura; the trunk barely moves and the pads move most.

Origin at the trunk's base, Blender Z up, about 2.9 m tall; the game plants it at scale 1.2 and
turns its +X (the lean) toward the garden.
"""

import json
import math
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Vector, noise

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from bake import ROOT, TEX, load_scan  # noqa: E402

Z = Vector((0.0, 0.0, 1.0))

# ------------------------------------------------------------------------------------- bark

BARK_SCAN = "pine_bark"
# The scan is 2 m across; laid at 1 m, since a garden pine's plates are smaller than the scanned
# trunk's. src/relief.rs reads the bark at this scale (meters_per_uv), so change both together.
BARK_SCAN_M = 1.0
BARK_PX = 1024
# Black pine bark is dark gray plates over muted rust fissures (research note). The scan is a
# warm brown with orange fissures: take away half its color, then aim the mean near sRGB
# (62, 59, 56).
BARK_DESAT = 0.5
BARK_GAIN = (0.42, 0.50, 0.62)
# Young branches are lighter, gray-brown and smoother.
TWIG_GAIN = (0.62, 0.56, 0.50)
TWIG_DESAT = 0.65
TWIG_PX = 256
TWIG_M = 0.25
# How far the scan's plates stand out of the trunk, at most (m), and the blur that keeps them to
# what the trunk's rings and sides can carry.
PLATE_AMP = 0.016
PLATE_BLUR_PX = 18

# ------------------------------------------------------------------------------------- atlas

CELL = 512
COLS, ROWS = 4, 2
# One cell covers this many meters of tuft.
TUFT_M = 0.17
# Where the shoot's base sits in a side cell, from the bottom.
BASE_V = 0.06
# The atlas: which tuft each cell holds, seen from the side or from above (down the shoot).
CELLS = [("A", "side"), ("B", "side"), ("C", "side"), ("D", "side"), ("A", "top"), ("B", "top"), ("C", "top"), ("E", "side")]
# The tuft kinds: needle pairs, angle from the shoot (degrees, lowest pair to highest), needle
# length (m), how far the two needles of a pair part (degrees), candles, and old needles.
KINDS = {
    "A": dict(pairs=15, theta=(64, 30), length=(0.060, 0.078), splay=12, candles=0, old=False),
    "B": dict(pairs=13, theta=(72, 38), length=(0.066, 0.085), splay=16, candles=0, old=False),
    "C": dict(pairs=14, theta=(66, 34), length=(0.058, 0.074), splay=13, candles=2, old=False),
    "D": dict(pairs=8, theta=(82, 52), length=(0.055, 0.075), splay=18, candles=0, old=True),
    "E": dict(pairs=18, theta=(56, 26), length=(0.058, 0.072), splay=10, candles=0, old=False),
}
SHOOT_M = 0.045
# Linear albedos. The needle green is a dark, slightly blue green; the base of each needle is
# yellower, the tip a little browner; old needles are yellow-brown.
GREEN = (0.030, 0.062, 0.022)
NEEDLE_BASE = (0.085, 0.105, 0.035)
NEEDLE_TIP = (0.060, 0.068, 0.026)
OLD = (0.110, 0.090, 0.032)
SHEATH = (0.120, 0.080, 0.045)
SHOOT = (0.150, 0.105, 0.060)
BUD = (0.170, 0.150, 0.118)
CANDLE = (0.200, 0.200, 0.135)
CANDLE_TIP = (0.150, 0.105, 0.060)

# ------------------------------------------------------------------------------------- tree

TRUNK_H = 2.5
TRUNK_R = (0.135, 0.045)
TRUNK_SIDES = 40
# Limbs: where on the trunk (0 base, 1 top), which way (degrees from +X, the lean), how far they
# reach (m), the radius of the pad at the end (m), and a side pad (angle off the limb, its reach
# and radius) or None.
LIMBS = [
    (0.31, -38.0, 1.22, 0.54, (58.0, 0.40, 0.31)),
    (0.41, 152.0, 0.82, 0.41, None),
    (0.51, 62.0, 0.98, 0.47, (-62.0, 0.32, 0.27)),
    (0.61, -118.0, 0.74, 0.37, None),
    (0.70, 14.0, 0.80, 0.40, None),
    (0.80, 118.0, 0.60, 0.34, None),
    (0.88, -64.0, 0.52, 0.30, None),
]
APEX_R = 0.4
# Pad shape: the dome's height over the branch plane at its center, as a share of the radius.
DOME = 0.78
# Whorls of shoots over a pad's dome stand this far apart (m).
WHORL_SPACING = 0.072
# Shares of tuft kinds at twig ends: plain, wide, dense, and this spring's candles.
TUFT_MIX = [("A", 0.32), ("B", 0.22), ("E", 0.26), ("C", 0.2)]
# The top card's cell for each side kind (the old kind has none).
TOP_OF = {"A": 4, "B": 5, "C": 6, "E": 4}
SIDE_OF = {"A": 0, "B": 1, "C": 2, "D": 3, "E": 7}


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out, seed, work, review = "assets/models/pine", 3, os.path.join(ROOT, ".scratch", "pine", "atlas"), None
    i = 0
    while i < len(argv):
        a = argv[i]
        if a == "--out":
            out = argv[i + 1]
        elif a == "--seed":
            seed = int(argv[i + 1])
        elif a == "--work":
            work = argv[i + 1]
        elif a == "--review":
            review = argv[i + 1]
        i += 2
    return os.path.abspath(out), seed, os.path.abspath(work), review and os.path.abspath(review)


def lerp3(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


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


# ------------------------------------------------------------------------------- tuft models


def strand(bm, col, pts, radii, sides, colors):
    """A thin tube for the atlas tufts, colored per ring; ends in a point when the last radius
    is 0."""
    fr = frames(pts)
    rings = []
    for p, r, (t, s, o), c in zip(pts, radii, fr, colors):
        ring = []
        for k in range(sides):
            a = 2 * math.pi * k / sides
            v = bm.verts.new(p + (s * math.cos(a) + o * math.sin(a)) * r)
            v[col] = (*c, 1.0)
            ring.append(v)
        rings.append(ring)
    for ra, rb in zip(rings, rings[1:]):
        for k in range(sides):
            f = bm.faces.new((ra[k], ra[(k + 1) % sides], rb[(k + 1) % sides], rb[k]))
            f.smooth = True
    cap = bm.faces.new(rings[-1][::-1])
    cap.smooth = True


def needle_color(s, green):
    if s < 0.05:
        return SHEATH
    if s < 0.22:
        return lerp3(NEEDLE_BASE, green, (s - 0.05) / 0.17)
    if s < 0.86:
        return green
    return lerp3(green, NEEDLE_TIP, (s - 0.86) / 0.14)


def build_tuft(kind, rng):
    """One shoot with its needle pairs, along +Z from the origin."""
    k = KINDS[kind]
    bm = bmesh.new()
    col = bm.verts.layers.float_color.new("Col")
    strand(bm, col, [Vector((0, 0, 0)), Vector((0.0008, 0, SHOOT_M * 0.5)), Vector((0, 0, SHOOT_M))], [0.0029, 0.0025, 0.002], 7, [SHOOT] * 3)
    top = Vector((0, 0, SHOOT_M))
    if k["candles"]:
        for c in range(k["candles"]):
            d = rotate(Z, Vector((math.cos(c * 2.6 + 0.4), math.sin(c * 2.6 + 0.4), 0)), math.radians(rng.uniform(6, 16)))
            length = rng.uniform(0.034, 0.05)
            pts = [top + d * length * s for s in (0, 0.15, 0.5, 0.8, 0.95, 1.0)]
            radii = [0.0028, 0.0042, 0.0043, 0.0037, 0.0022, 0.0]
            colors = [CANDLE, CANDLE, CANDLE, lerp3(CANDLE, CANDLE_TIP, 0.4), CANDLE_TIP, CANDLE_TIP]
            strand(bm, col, pts, radii, 7, colors)
    else:
        for c in range(4):
            if c == 0:
                d, length, r = Z, 0.013, 0.0034
            else:
                d = rotate(Z, Vector((math.cos(c * 2.1), math.sin(c * 2.1), 0)), math.radians(32))
                length, r = rng.uniform(0.006, 0.009), 0.0024
            pts = [top + d * length * s for s in (0, 0.25, 0.6, 0.88, 1.0)]
            strand(bm, col, pts, [r * 0.7, r, r * 0.9, r * 0.5, 0.0], 6, [BUD] * 5)
    n = k["pairs"]
    for i in range(n):
        f = i / (n - 1)
        z = SHOOT_M * (0.06 + 0.88 * f)
        phi = i * 2.39996 + rng.uniform(-0.25, 0.25)
        theta = math.radians(k["theta"][0] + (k["theta"][1] - k["theta"][0]) * f + rng.uniform(-7, 7))
        radial = Vector((math.cos(phi), math.sin(phi), 0.0))
        d = radial * math.sin(theta) + Z * math.cos(theta)
        around = Z.cross(radial)
        green = GREEN
        if k["old"]:
            green = lerp3(GREEN, OLD, rng.uniform(0.45, 0.85))
        green = tuple(c * rng.uniform(0.82, 1.18) for c in green)
        for sgn in (-1, 1):
            splay = math.radians(k["splay"] + rng.uniform(-5, 5))
            nd = (d * math.cos(splay) + around * sgn * math.sin(splay)).normalized()
            length = rng.uniform(*k["length"])
            # Needles bow a little, mostly back toward the shoot, and some droop.
            bow = (Z - nd * nd.dot(Z)).normalized() * rng.uniform(-0.06, 0.16) + around * rng.uniform(-0.05, 0.05)
            base = Vector((0, 0, z)) + radial * 0.0022
            ss = [0, 0.05, 0.2, 0.4, 0.6, 0.8, 0.93, 1.0]
            pts = [base + nd * length * s + bow * length * s * s for s in ss]
            radii = [0.00075 if s < 0.05 else 0.0006 * min(1.0, (1 - s) * 3.2) for s in ss[:-1]] + [0.0]
            strand(bm, col, pts, radii, 5, [needle_color(s, green) for s in ss])
    return bm


def render_atlas(seed, work):
    """Renders every cell of the needle atlas with Cycles and returns it as an RGBA array, top
    row first, straight (not premultiplied) color in linear light."""
    os.makedirs(work, exist_ok=True)
    rng = np.random.default_rng(seed * 7919 + 1)
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    cy = scene.cycles
    cy.device = "CPU"
    cy.samples = 96
    cy.use_adaptive_sampling = False
    cy.use_denoising = False
    cy.seed = 0
    cy.use_animated_seed = False
    cy.max_bounces = 2
    cy.diffuse_bounces = 2
    cy.glossy_bounces = 0
    cy.transmission_bounces = 0
    cy.transparent_max_bounces = 0
    cy.filter_width = 1.2
    scene.render.film_transparent = True
    scene.render.resolution_x = scene.render.resolution_y = CELL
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
    cam_data.ortho_scale = TUFT_M
    cam_data.clip_start, cam_data.clip_end = 0.01, 4.0
    cam = bpy.data.objects.new("AtlasCam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam

    def material(name, lit):
        m = bpy.data.materials.new(name)
        m.use_nodes = True
        nt = m.node_tree
        nt.nodes.clear()
        out = nt.nodes.new("ShaderNodeOutputMaterial")
        attr = nt.nodes.new("ShaderNodeAttribute")
        attr.attribute_name = "Col"
        sh = nt.nodes.new("ShaderNodeBsdfDiffuse" if lit else "ShaderNodeEmission")
        nt.links.new(attr.outputs["Color"], sh.inputs["Color"])
        nt.links.new(sh.outputs[0], out.inputs["Surface"])
        return m

    flat, lit = material("AtlasFlat", False), material("AtlasLit", True)
    tufts = {}
    for kind in KINDS:
        bm = build_tuft(kind, rng)
        me = bpy.data.meshes.new("Tuft" + kind)
        bm.to_mesh(me)
        bm.free()
        tufts[kind] = me
    atlas = np.zeros((ROWS * CELL, COLS * CELL, 4))
    for i, (kind, view) in enumerate(CELLS):
        ob = bpy.data.objects.new("Tuft", tufts[kind])
        scene.collection.objects.link(ob)
        if view == "side":
            cam.location = (0.0, -1.0, TUFT_M * (0.5 - BASE_V))
            cam.rotation_euler = (math.pi / 2, 0.0, 0.0)
        else:
            cam.location = (0.0, 0.0, 1.0)
            cam.rotation_euler = (0.0, 0.0, 0.0)
        shots = []
        for m in (flat, lit):
            ob.data.materials.clear()
            ob.data.materials.append(m)
            path = os.path.join(work, f"cell{i}_{m.name}.exr")
            scene.render.filepath = path
            bpy.ops.render.render(write_still=True)
            img = bpy.data.images.load(path)
            px = np.empty(CELL * CELL * 4, dtype=np.float32)
            img.pixels.foreach_get(px)
            bpy.data.images.remove(img)
            shots.append(px.reshape(CELL, CELL, 4)[::-1].astype(np.float64))
        bpy.data.objects.remove(ob)
        (f, l) = shots
        a = f[..., 3:4]
        safe = np.maximum(a, 1e-4)
        albedo = np.where(a > 1e-4, f[..., :3] / safe, 0.0)

        def lum(x):
            return x[..., 0] * 0.2126 + x[..., 1] * 0.7152 + x[..., 2] * 0.0722

        # The share of the white sky each texel sees: the needles deep in a tuft are darker.
        seen = np.clip(lum(l[..., :3]) / np.maximum(lum(f[..., :3]), 1e-5), 0.0, 1.0)[..., None]
        for _ in range(2):
            seen = (seen * 4 + np.roll(seen, 1, 0) + np.roll(seen, -1, 0) + np.roll(seen, 1, 1) + np.roll(seen, -1, 1)) / 8
        color = albedo * (0.4 + 0.6 * seen)
        r, c = divmod(i, COLS)
        atlas[r * CELL : (r + 1) * CELL, c * CELL : (c + 1) * CELL] = np.concatenate([color, a], -1)
    for me in tufts.values():
        bpy.data.meshes.remove(me)
    bpy.data.objects.remove(cam)
    return bleed(atlas)


def bleed(rgba):
    """Spreads color into the transparent texels around the needles, so filtering at their edges
    blends toward needle color rather than black."""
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


def to_image(name, arr, alpha):
    """A packed PNG from a top-down float array in linear light (stored as sRGB)."""
    h, w, c = arr.shape
    rgba = np.ones((h, w, 4))
    rgba[..., :3] = np.clip(arr[..., :3], 0, 1) ** (1 / 2.2)
    if alpha:
        rgba[..., 3] = np.clip(arr[..., 3], 0, 1)
    img = bpy.data.images.new(name, w, h, alpha=alpha)
    img.pixels.foreach_set(np.ascontiguousarray(rgba[::-1]).astype(np.float32).ravel())
    img.file_format = "PNG"
    img.pack()
    return img


# ------------------------------------------------------------------------------------ bark


def plate_height():
    """The bark scan's height map, blurred to plate scale, as a sampler of (u, v) in scan
    units (wrapping), about -1 (fissure) to 1 (plate)."""
    img = bpy.data.images.load(os.path.join(TEX, BARK_SCAN, f"{BARK_SCAN}_disp_2k.jpg"))
    img.colorspace_settings.name = "Non-Color"
    w, h = img.size
    px = np.empty(w * h * 4, dtype=np.float32)
    img.pixels.foreach_get(px)
    bpy.data.images.remove(img)
    g = px.reshape(h, w, 4)[..., 0].astype(np.float64)
    # Box blur three times, about a Gaussian.
    r = PLATE_BLUR_PX // 3
    for _ in range(3):
        for axis in (0, 1):
            pad = np.concatenate([g.take(range(-r - 1, 0), axis), g, g.take(range(0, r), axis)], axis)
            c = np.cumsum(pad, axis)
            n = c.shape[axis]
            g = (c.take(range(2 * r + 1, n), axis) - c.take(range(0, n - 2 * r - 1), axis)) / (2 * r + 1)
    g = np.clip((g - g.mean()) / (g.std() * 2.5), -1, 1)
    hh, ww = g.shape

    def sample(u, v):
        x, y = (u % 1.0) * ww, (v % 1.0) * hh
        x0, y0 = int(x) % ww, int(y) % hh
        fx, fy = x - int(x), y - int(y)
        x1, y1 = (x0 + 1) % ww, (y0 + 1) % hh
        top = g[y0, x0] * (1 - fx) + g[y0, x1] * fx
        bot = g[y1, x0] * (1 - fx) + g[y1, x1] * fx
        return top * (1 - fy) + bot * fy

    return sample


def tube(bm, lay, pts, radii, sides, mat, winds, phase, uv_m, int_reps, plates=None, amp=0.0, shape=None, cap=True):
    """A tube along a polyline. u runs around (in whole repeats of the texture with `int_reps`,
    so no seam shows), v along, both in units of `uv_m` meters. `plates` pushes the surface out
    by the bark's height map; `shape(i, a, side, other)` scales the radius at ring i, angle a."""
    uv, wind = lay
    fr = frames(pts)
    length = [0.0]
    for a, b in zip(pts, pts[1:]):
        length.append(length[-1] + (b - a).length)
    mean_r = sum(radii) / len(radii)
    reps = 2 * math.pi * mean_r / uv_m
    reps = max(1, round(reps)) if int_reps else reps
    rings = []
    for i, (p, r, (t, s, o)) in enumerate(zip(pts, radii, fr)):
        ring = []
        for k in range(sides):
            a = 2 * math.pi * k / sides
            rr = r * (shape(i, a, s, o) if shape else 1.0)
            if plates:
                rr += min(amp, 0.14 * r) * plates(k / sides * reps, length[i] / uv_m)
            v = bm.verts.new(p + (s * math.cos(a) + o * math.sin(a)) * rr)
            v[wind] = (winds[i], phase, 0.0, 1.0)
            ring.append(v)
        rings.append(ring)
    for i, (ra, rb) in enumerate(zip(rings, rings[1:])):
        for k in range(sides):
            f = bm.faces.new((ra[k], ra[(k + 1) % sides], rb[(k + 1) % sides], rb[k]))
            f.material_index = mat
            f.smooth = True
            for loop, (kk, ii) in zip(f.loops, ((k, i), (k + 1, i), (k + 1, i + 1), (k, i + 1))):
                loop[uv].uv = (kk / sides * reps, length[ii] / uv_m)
    if cap:
        f = bm.faces.new(rings[-1])
        f.material_index = mat
        f.smooth = True
        for loop in f.loops:
            loop[uv].uv = (0.5, length[-1] / uv_m)


def smooth_path(ctrl, step):
    """Catmull-Rom through control points, resampled every `step` meters (a number, or a
    function of the share of the way along)."""
    dense = []
    c = [ctrl[0] * 2 - ctrl[1]] + list(ctrl) + [ctrl[-1] * 2 - ctrl[-2]]
    for i in range(1, len(c) - 2):
        p0, p1, p2, p3 = c[i - 1], c[i], c[i + 1], c[i + 2]
        for j in range(24):
            t = j / 24
            dense.append(0.5 * (2 * p1 + (p2 - p0) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t + (3 * p1 - p0 - 3 * p2 + p3) * t ** 3))
    dense.append(ctrl[-1].copy())
    acc = [0.0]
    for a, b in zip(dense, dense[1:]):
        acc.append(acc[-1] + (b - a).length)
    total = acc[-1]
    out, d, j = [dense[0].copy()], 0.0, 0
    while True:
        d += step(d / total) if callable(step) else step
        if d >= total - 1e-4:
            break
        while acc[j + 1] < d:
            j += 1
        f = (d - acc[j]) / max(acc[j + 1] - acc[j], 1e-9)
        out.append(dense[j].lerp(dense[j + 1], f))
    out.append(dense[-1].copy())
    return out, total


# ------------------------------------------------------------------------------------ pads


class Pad:
    def __init__(self, entry, heading, radius, phase, apex=False):
        self.entry = entry
        self.h = heading
        self.s = Z.cross(heading)
        self.R = radius
        self.a, self.b = radius * 1.02, radius * 0.92
        self.phase = phase
        self.apex = apex
        # The pad's center on its branch plane; a limb enters at its near edge, the apex rises
        # into the middle of its own.
        self.c = entry + heading * (0.0 if apex else self.a * 0.55) + Z * 0.015
        self.top = radius * (1.0 if apex else DOME)

    def world(self, x, y, z):
        return self.c + self.h * x + self.s * y + Z * z

    def rho(self, x, y):
        return math.hypot(x / self.a, y / self.b)

    def to_edge(self, x, y, dx, dy):
        """How far from (x, y) along the unit (dx, dy) to the pad's rim."""
        A = (dx / self.a) ** 2 + (dy / self.b) ** 2
        B = 2 * (x * dx / self.a ** 2 + y * dy / self.b ** 2)
        C = (x / self.a) ** 2 + (y / self.b) ** 2 - 1
        disc = B * B - 4 * A * C
        return max(0.0, (-B + math.sqrt(max(disc, 0.0))) / (2 * A))

    def dome_normal(self, p):
        q = p - self.c
        x, y, z = q.dot(self.h), q.dot(self.s), q.z
        n = self.h * (x / self.a ** 2) + self.s * (y / self.b ** 2) + Z * (z / (self.top * 0.8) ** 2)
        return n.normalized() if n.length > 1e-9 else Z.copy()


def branch_line(pad, x0, y0, z0, dx, dy, length, rng, rise, n=5, curl=0.0):
    """A pad branch from (x0, y0) along (dx, dy), curling by `curl` radians, in pad
    coordinates."""
    pts = []
    ang = math.atan2(dy, dx)
    x, y = x0, y0
    step = length / (n - 1)
    for i in range(n):
        f = i / (n - 1)
        pts.append((x, y, z0 + rise * f + 0.004 * noise.noise(Vector((x * 9, y * 9, 0.3)))))
        ang += (curl + rng.uniform(-0.12, 0.12)) / (n - 1)
        x += math.cos(ang) * step
        y += math.sin(ang) * step
    return pts


def grow_pad(pad, rng):
    """The pad's branches (pad coordinates, radii) and its twig ends."""
    R = pad.R
    branches = []
    # The main axis runs from where the limb enters to the far side.
    if pad.apex:
        x0, length = -0.55 * pad.a, 1.25 * pad.a
    else:
        x0, length = -0.55 * pad.a, 1.35 * pad.a
    main = branch_line(pad, x0, 0.0, 0.0, 1.0, 0.0, length, rng, 0.02, n=8)
    branches.append(("main", main, 0.02, 0.004))
    secondaries = []
    side = 1 if rng.random() < 0.5 else -1
    x = x0 + 0.2 * R
    while x < x0 + length * 0.88:
        f = (x - x0) / length
        y = main[min(int(f * 7), 6)][1]
        ang = math.radians(rng.uniform(46, 74))
        dx, dy = math.cos(ang), side * math.sin(ang)
        L = pad.to_edge(x, y, dx, dy) * rng.uniform(0.74, 0.9)
        if L > 0.07:
            line = branch_line(pad, x, y, 0.004, dx, dy, L, rng, 0.022, n=5, curl=-side * 0.25)
            branches.append(("sec", line, 0.0095, 0.0022))
            secondaries.append(line)
        side = -side
        x += rng.uniform(0.075, 0.11) * (0.7 + 0.3 * R / 0.45)
    for line in secondaries:
        total = sum(math.dist(a[:2], b[:2]) for a, b in zip(line, line[1:]))
        t = rng.uniform(0.28, 0.4)
        side = 1 if rng.random() < 0.5 else -1
        while t < 0.86:
            i = min(int(t * (len(line) - 1)), len(line) - 2)
            f = t * (len(line) - 1) - i
            px = line[i][0] + (line[i + 1][0] - line[i][0]) * f
            py = line[i][1] + (line[i + 1][1] - line[i][1]) * f
            pz = line[i][2] + (line[i + 1][2] - line[i][2]) * f
            base = math.atan2(line[i + 1][1] - line[i][1], line[i + 1][0] - line[i][0])
            ang = base + side * math.radians(rng.uniform(34, 56))
            dx, dy = math.cos(ang), math.sin(ang)
            L = min(pad.to_edge(px, py, dx, dy) * 0.86, 0.2) * rng.uniform(0.55, 1.0)
            if L > 0.045:
                branches.append(("ter", branch_line(pad, px, py, pz, dx, dy, L, rng, 0.01, n=4), 0.0045, 0.0016))
            side = -side
            t += rng.uniform(0.085, 0.12) / max(total, 0.1)
    return branches


def shell(pad, rng, scale, spacing):
    """Whorl sites over the pad's dome: points on a half-ellipsoid (a flat underside at the
    branch plane), kept `spacing` apart, with the dome's outward normal at each."""
    a, b, top = pad.a * scale, pad.b * scale, pad.top * scale
    n = int(5000 * scale * scale * (pad.R / 0.45) ** 2) + 200
    cand = []
    for _ in range(n):
        u = rng.uniform(-0.18, 1.0)
        phi = rng.uniform(0, 2 * math.pi)
        rr = math.sqrt(1 - u * u)
        x, y = rr * math.cos(phi), rr * math.sin(phi)
        # Below the rim the shell only curls a little under: the underside stays flat.
        z = u * top if u >= 0 else u * top * 0.3
        nl = Vector((x / a, y / b, (u if u >= 0 else u * 0.3) / top)) if top > 0 else Vector((0, 0, 1))
        cand.append((x * a, y * b, z, nl.normalized()))
    kept = np.zeros((0, 3))
    out = []
    for x, y, z, nl in cand:
        q = np.array([x, y, z])
        if len(kept) and np.min(np.sum((kept - q) ** 2, axis=1)) < spacing * spacing:
            continue
        kept = np.vstack([kept, q])
        out.append(((x, y, z), nl))
    return out


def anchors(branches):
    """Points every 2 cm along the pad's branches, where spurs can leave."""
    pts = []
    for _, line, _, _ in branches:
        for a, b in zip(line, line[1:]):
            n = max(1, int(math.dist(a, b) / 0.02))
            for k in range(n):
                f = k / n
                pts.append(tuple(a[i] + (b[i] - a[i]) * f for i in range(3)))
        pts.append(line[-1])
    return np.array(pts)


def card(lay, normals, corners, cell, flip, n_face, pad, wind):
    """A tuft card: two faces back to back, sharing outward normals bent toward the pad's
    dome."""
    bm, uv, wl = lay
    col, row = cell % COLS, cell // COLS
    quad = ((0, 0), (1, 0), (1, 1), (0, 1))
    for back in (False, True):
        verts = []
        for p in corners:
            v = bm.verts.new(p)
            v[wl] = (wind, pad.phase, 0.0, 1.0)
            dome = pad.dome_normal(p)
            nf = n_face if n_face.dot(dome) >= 0 else -n_face
            normals.append((nf * 0.3 + dome * 0.7).normalized())
            verts.append(v)
        order = (0, 1, 2, 3) if not back else (3, 2, 1, 0)
        f = bm.faces.new([verts[i] for i in order])
        f.smooth = True
        for loop, i in zip(f.loops, order):
            x, y = quad[i]
            x = 1 - x if flip else x
            loop[uv].uv = ((col + 0.004 + 0.992 * x) / COLS, 1 - (row + 1) / ROWS + (0.004 + 0.992 * y) / ROWS)


def tuft(lay, normals, pad, p, axis, kind, scale, rng, wind):
    """One shoot's needles: two crossed side cards along the shoot and, for most kinds, a card
    across it."""
    S = TUFT_M * scale
    e = rotate(perp(axis), axis, rng.uniform(0, math.pi))
    flip = rng.random() < 0.5
    for k in range(2):
        e1 = rotate(e, axis, k * math.pi / 2 + rng.uniform(-0.2, 0.2))
        corners = [p + e1 * (x - 0.5) * S + axis * (y - BASE_V) * S for x, y in ((0, 0), (1, 0), (1, 1), (0, 1))]
        card(lay, normals, corners, SIDE_OF[kind], flip, e1.cross(axis).normalized(), pad, wind)
    if kind in TOP_OF:
        e1 = rotate(e, axis, rng.uniform(0, 2 * math.pi))
        e2 = axis.cross(e1)
        c = p + axis * S * 0.42
        corners = [c + e1 * (x - 0.5) * S * 0.95 + e2 * (y - 0.5) * S * 0.95 for x, y in ((0, 0), (1, 0), (1, 1), (0, 1))]
        card(lay, normals, corners, TOP_OF[kind], flip, axis, pad, wind)


def build_pad(pad, bark_lay, needle_lay, normals, rng, counts):
    branches = grow_pad(pad, rng)
    for kind, line, r0, r1 in branches:
        pts = [pad.world(*q) for q in line]
        n = len(pts)
        radii = [r0 + (r1 - r0) * i / (n - 1) for i in range(n)]
        if kind == "main":
            winds = [0.46 + 0.14 * i / (n - 1) for i in range(n)]
        else:
            winds = [0.6 + 0.08 * i / (n - 1) for i in range(n)]
        sides = {"main": 10, "sec": 6, "ter": 5}[kind]
        mat = 0 if kind == "main" else 1
        tube(bark_lay[0], bark_lay[1:], pts, radii, sides, mat, winds, pad.phase, BARK_SCAN_M if mat == 0 else TWIG_M, mat == 0)
        counts[kind] = counts.get(kind, 0) + 1
    anchor = anchors(branches)
    picks = [k for k, _ in TUFT_MIX]
    weights = np.array([w for _, w in TUFT_MIX])
    weights = weights / weights.sum()
    reach = TUFT_M * 0.78
    layers = [(1.0, WHORL_SPACING, False), (0.62, WHORL_SPACING * 1.5, True)]
    for scale, spacing, inner in layers:
        for (x, y, z), nl in shell(pad, rng, scale, spacing):
            n_world = (pad.h * nl.x + pad.s * nl.y + Z * nl.z).normalized()
            axis = (n_world + Z * 0.35).normalized()
            axis = (axis + Vector((rng.normal(), rng.normal(), rng.normal())) * 0.14).normalized()
            size = rng.uniform(0.95, 1.22) * (0.8 if inner else 1.0)
            surface = pad.world(x, y, z)
            # The whorl's base sits a tuft's reach inside the dome, so its needles reach out to it.
            base = surface - axis * reach * size
            if (base - pad.c).dot(Z) < 0.004:
                base.z = pad.c.z + 0.004
            # The spur: from the nearest branch point that is not farther out than the whorl,
            # rising to it.
            bl = base - pad.c
            bx, by = bl.dot(pad.h), bl.dot(pad.s)
            d2 = (anchor[:, 0] - bx) ** 2 + (anchor[:, 1] - by) ** 2
            out = np.hypot(anchor[:, 0] / pad.a, anchor[:, 1] / pad.b) > pad.rho(bx, by) + 0.08
            d2 = d2 + out * 1.0
            ax, ay, az = anchor[int(np.argmin(d2))]
            root = pad.world(ax, ay, az)
            if (base - root).length > 0.012:
                mid = root.lerp(base, 0.55) + Z * 0.25 * (base - root).length * 0.3
                mid += Vector((rng.normal(), rng.normal(), 0)) * 0.005
                tube(bark_lay[0], bark_lay[1:], [root, mid, base], [0.0036, 0.0031, 0.0026], 3, 1, [0.66, 0.7, 0.72], pad.phase, TWIG_M, False)
                counts["spur"] = counts.get("spur", 0) + 1
            roll = rng.random()
            shoots = 1 if roll < 0.12 else (2 if roll < 0.7 else 3)
            fork = rotate(perp(axis), axis, rng.uniform(0, 2 * math.pi))
            for j in range(shoots):
                if shoots == 1:
                    ax_j = axis
                else:
                    spread = math.radians(rng.uniform(16, 28))
                    turn = (j - (shoots - 1) / 2) / ((shoots - 1) / 2)
                    ax_j = rotate(axis, fork, spread * turn).normalized()
                if inner:
                    kind = "D" if rng.random() < 0.5 else "A"
                else:
                    kind = picks[int(rng.choice(len(picks), p=weights))]
                tuft(needle_lay, normals, pad, base, ax_j, kind, size * rng.uniform(0.92, 1.08), rng, 0.74)
                counts["tufts"] = counts.get("tufts", 0) + 1
            counts["whorls"] = counts.get("whorls", 0) + 1


# ------------------------------------------------------------------------------------ tree


def trunk_axis(t):
    x = 1.02 * max(t, 0.0) ** 1.35 + 0.17 * math.sin(math.pi * 1.7 * t)
    y = 0.15 * math.sin(math.pi * 2.2 * t + 0.5)
    return Vector((x, y, TRUNK_H * t))


def trunk_radius(t):
    return TRUNK_R[1] + (TRUNK_R[0] - TRUNK_R[1]) * (1 - t) ** 1.25


def build_tree(seed, bark_lay, needle_lay, normals):
    rng = np.random.default_rng(seed)
    plates = plate_height()
    counts = {}
    ctrl = [trunk_axis(-0.04)] + [trunk_axis(i / 12) for i in range(13)]
    pts, _ = smooth_path(ctrl, lambda f: 0.022 + 0.022 * f)
    n = len(pts)
    ts = [max(0.0, p.z / TRUNK_H) for p in pts]
    radii = [trunk_radius(t) for t in ts]
    lengths = [0.0]
    for a, b in zip(pts, pts[1:]):
        lengths.append(lengths[-1] + (b - a).length)
    # Where each limb leaves, and which way.
    limbs = []
    for t, az, reach, pad_r, side in LIMBS:
        az = math.radians(az + rng.uniform(-6, 6))
        i = min(range(n), key=lambda j: abs(ts[j] - t))
        limbs.append((i, Vector((math.cos(az), math.sin(az), 0.0)), reach * rng.uniform(0.94, 1.06), pad_r, side))

    def trunk_shape(i, a, s, o):
        out = s * math.cos(a) + o * math.sin(a)
        z = lengths[i]
        flare = 1.0 + 0.42 * max(0.0, 1.0 - (z - 0.1) / 0.3) ** 2 * (1.0 + 0.3 * math.sin(a * 5 + 0.7))
        gnarl = 1.0 + 0.09 * noise.noise(Vector((math.cos(a) * 1.4, math.sin(a) * 1.4, z * 2.6)))
        collar = 1.0
        for li, d, _, _, _ in limbs:
            dz = lengths[i] - lengths[li]
            collar += 0.22 * math.exp(-((dz / 0.09) ** 2)) * max(0.0, out.dot(d)) ** 2
        return flare * gnarl * collar

    winds = [0.12 * t * t for t in ts]
    tube(bark_lay[0], bark_lay[1:], pts, radii, TRUNK_SIDES, 0, winds, 0.0, BARK_SCAN_M, True, plates, PLATE_AMP, trunk_shape, cap=False)
    pads = []
    for li, d, reach, pad_r, side in limbs:
        base = pts[li]
        phase = float(rng.random())
        r0 = trunk_radius(ts[li]) * 0.42
        # Out near level, a dip, a rise into the pad; a kink or two sideways.
        sideways = Z.cross(d)
        k = rng.uniform(0, 6.28)
        lctrl = []
        for j in range(7):
            s = j / 6
            lift = reach * (0.16 * s - 0.3 * s * s + 0.17 * s ** 3)
            kink = 0.07 * reach * math.sin(s * 5.5 + k) * s
            lctrl.append(base + d * reach * s + Z * lift + sideways * kink)
        lpts, _ = smooth_path(lctrl, 0.035)
        m = len(lpts)
        lacc = [0.0]
        for a, b in zip(lpts, lpts[1:]):
            lacc.append(lacc[-1] + (b - a).length)
        trunk_r = trunk_radius(ts[li])
        lrad = [r0 + (0.02 - r0) * (j / (m - 1)) ** 0.8 for j in range(m)]
        lrad = [r * (1 + 0.35 * math.exp(-max(0.0, lacc[j] - trunk_r) / 0.05)) for j, r in enumerate(lrad)]
        lw = [0.14 + 0.32 * (j / (m - 1)) for j in range(m)]
        tube(bark_lay[0], bark_lay[1:], lpts, lrad, 14, 0, lw, phase, BARK_SCAN_M, True, plates, PLATE_AMP * 0.4)
        end_dir = lpts[-1] - lpts[-2]
        end_dir = Vector((end_dir.x, end_dir.y, 0.0)).normalized()
        pads.append(Pad(lpts[-1], end_dir, pad_r * rng.uniform(0.94, 1.06), phase))
        if side:
            ang, sreach, sr = side
            j = int(m * 0.55)
            sd = rotate(d, Z, math.radians(ang))
            sctrl = [lpts[j]]
            for q in range(1, 5):
                s = q / 4
                sctrl.append(lpts[j] + sd * sreach * s + Z * sreach * (0.25 * s - 0.12 * s * s))
            spts, _ = smooth_path(sctrl, 0.03)
            mm = len(spts)
            srad = [lrad[j] * 0.62 + (0.014 - lrad[j] * 0.62) * q / (mm - 1) for q in range(mm)]
            sw = [lw[j] + 0.1 * q / (mm - 1) for q in range(mm)]
            sphase = float(rng.random())
            tube(bark_lay[0], bark_lay[1:], spts, srad, 10, 0, sw, sphase, BARK_SCAN_M, True, plates, PLATE_AMP * 0.3)
            pads.append(Pad(spts[-1], Vector((sd.x, sd.y, 0)).normalized(), sr, sphase))
    # The apex: the trunk's top turns into a rounder pad.
    top_dir = pts[-1] - pts[-6]
    top_dir = Vector((top_dir.x, top_dir.y, 0.0)).normalized()
    pads.append(Pad(pts[-1] - Z * 0.03, top_dir, APEX_R, float(rng.random()), apex=True))
    for pad in pads:
        build_pad(pad, bark_lay, needle_lay, normals, rng, counts)
    height = max(p.c.z + p.top + TUFT_M * 0.3 for p in pads)
    return counts, len(pads), height


# ------------------------------------------------------------------------------- materials


def retint(img, desat, gain):
    px = np.empty(len(img.pixels), dtype=np.float32)
    img.pixels.foreach_get(px)
    px = px.reshape(-1, 4)
    lin = px[:, :3] ** 2.2
    lum = (lin @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32))[:, None]
    lin = (lin * (1 - desat) + lum * desat) * np.asarray(gain, dtype=np.float32)
    px[:, :3] = np.clip(lin, 0, 1) ** (1 / 2.2)
    img.pixels.foreach_set(px.ravel())
    img.pack()
    return img


def bark_material():
    m = bpy.data.materials.new("PineBark")
    m.use_nodes = True
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = retint(load_scan(BARK_SCAN, "diff", BARK_PX), BARK_DESAT, BARK_GAIN)
    ntex = nt.nodes.new("ShaderNodeTexImage")
    ntex.image = load_scan(BARK_SCAN, "nor_gl", BARK_PX, color=False)
    nmap = nt.nodes.new("ShaderNodeNormalMap")
    nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    nt.links.new(ntex.outputs["Color"], nmap.inputs["Color"])
    nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])
    bsdf.inputs["Roughness"].default_value = 0.9
    m.use_backface_culling = True
    return m


def twig_material():
    m = bpy.data.materials.new("PineTwig")
    m.use_nodes = True
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    tex = nt.nodes.new("ShaderNodeTexImage")
    img = load_scan(BARK_SCAN, "diff", TWIG_PX)
    img.name = "pine_twig"
    tex.image = retint(img, TWIG_DESAT, TWIG_GAIN)
    nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    bsdf.inputs["Roughness"].default_value = 0.85
    m.use_backface_culling = True
    return m


def needle_material(atlas):
    m = bpy.data.materials.new("PineNeedles")
    m.use_nodes = True
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = to_image("pine_needle_atlas", atlas, True)
    # Round on alpha is how the glTF exporter recognizes alphaMode MASK (cutoff 0.5).
    rnd = nt.nodes.new("ShaderNodeMath")
    rnd.operation = "ROUND"
    nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    nt.links.new(tex.outputs["Alpha"], rnd.inputs[0])
    nt.links.new(rnd.outputs[0], bsdf.inputs["Alpha"])
    bsdf.inputs["Roughness"].default_value = 0.55
    # Each card is two faces back to back with the same outward normals, so one-sided.
    m.use_backface_culling = True
    return m


# ------------------------------------------------------------------------------------ review


def review(out_dir):
    scene = bpy.context.scene
    for engine in ("BLENDER_EEVEE", "BLENDER_EEVEE_NEXT"):
        try:
            scene.render.engine = engine
            break
        except TypeError:
            continue
    scene.render.resolution_x, scene.render.resolution_y = 960, 720
    scene.render.film_transparent = False
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_depth = "8"
    scene.view_settings.view_transform = "AgX"
    world = bpy.data.worlds.new("Sky")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.42, 0.6, 0.92, 1)
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.7
    scene.world = world
    sun_data = bpy.data.lights.new("Sun", "SUN")
    sun_data.energy = 5.0
    sun_data.angle = math.radians(2)
    sun = bpy.data.objects.new("Sun", sun_data)
    sun.rotation_euler = (math.radians(45), math.radians(8), math.radians(140))
    scene.collection.objects.link(sun)
    cam = bpy.data.objects.new("Cam", bpy.data.cameras.new("Cam"))
    scene.collection.objects.link(cam)
    scene.camera = cam
    views = {
        "front": ((5.6, -1.2, 1.7), (0.6, 0.0, 1.5), 30),
        "side": ((0.6, -6.5, 1.6), (0.6, 0.0, 1.5), 30),
        "close": ((1.9, -1.6, 1.55), (0.9, -0.6, 1.0), 24),
        "under": ((1.4, -0.8, 0.9), (0.6, 0.2, 2.0), 20),
        "far": ((14.0, -6.0, 2.2), (0.6, 0.0, 1.5), 50),
    }
    os.makedirs(out_dir, exist_ok=True)
    for name, (eye, target, lens) in views.items():
        cam.location = eye
        cam.rotation_euler = (Vector(target) - Vector(eye)).to_track_quat("-Z", "Y").to_euler()
        cam.data.lens = lens
        scene.render.filepath = os.path.join(out_dir, f"{name}.png")
        bpy.ops.render.render(write_still=True)


# --------------------------------------------------------------------------------------- main


def main():
    out, seed, work, review_dir = parse_args()
    os.makedirs(out, exist_ok=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    atlas = render_atlas(seed, work)

    bark_bm = bmesh.new()
    bark_lay = (bark_bm, bark_bm.loops.layers.uv.new("UVMap"), bark_bm.verts.layers.float_color.new("_WIND"))
    needle_bm = bmesh.new()
    needle_lay = (needle_bm, needle_bm.loops.layers.uv.new("UVMap"), needle_bm.verts.layers.float_color.new("_WIND"))
    normals = []
    counts, pads, height = build_tree(seed, bark_lay, needle_lay, normals)

    bark_me = bpy.data.meshes.new("PineBark")
    bark_bm.to_mesh(bark_me)
    bark_bm.free()
    needle_me = bpy.data.meshes.new("PineNeedles")
    needle_bm.to_mesh(needle_me)
    needle_bm.free()
    needle_me.normals_split_custom_set_from_vertices([tuple(v) for v in normals])
    bark_me.materials.append(bark_material())
    bark_me.materials.append(twig_material())
    needle_me.materials.append(needle_material(atlas))

    scene = bpy.context.scene
    root = bpy.data.objects.new("Pine", None)
    bark = bpy.data.objects.new("PineBark", bark_me)
    needles = bpy.data.objects.new("PineNeedles", needle_me)
    for o in (root, bark, needles):
        scene.collection.objects.link(o)
    bark.parent = root
    needles.parent = root
    bpy.ops.object.select_all(action="DESELECT")
    for o in (root, bark, needles):
        o.select_set(True)
    bpy.ops.export_scene.gltf(
        filepath=os.path.join(out, "pine.glb"),
        export_format="GLB",
        use_selection=True,
        export_yup=True,
        export_normals=True,
        export_attributes=True,
        # _WIND is a color attribute; without this it also goes out as COLOR_0, which Bevy
        # multiplies into the base color.
        export_vertex_color="NONE",
        export_all_vertex_colors=False,
        export_active_vertex_color_when_no_material=False,
        export_apply=True,
    )

    def tris(me, mat=None):
        return sum(len(p.vertices) - 2 for p in me.polygons if mat is None or p.material_index == mat)

    stats = {
        "seed": seed,
        "height_m": round(height, 2),
        "tris": tris(bark_me) + tris(needle_me),
        "bark_tris": tris(bark_me, 0),
        "twig_tris": tris(bark_me, 1),
        "needle_tris": tris(needle_me),
        "pads": pads,
        "counts": dict(sorted(counts.items())),
        "atlas_px": [COLS * CELL, ROWS * CELL],
        "bark_px": BARK_PX,
        "twig_px": TWIG_PX,
    }
    with open(os.path.join(out, "stats.json"), "w", newline="\n") as f:
        json.dump(stats, f, indent=1)
    print("PINE_STATS " + json.dumps(stats))
    if review_dir:
        review(review_dir)


main()
