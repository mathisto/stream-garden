"""Builds Stream Garden's sakura (Somei-Yoshino cherry in full bloom) in Blender, from parameters.

Run headless:
    blender -b --factory-startup --python tools/blender/sakura.py -- --out assets/models/sakura
            [--species maple] [--seed 7] [--set key=value ...] [--views ref side top]
            [--no-export] [--blend]

With --species maple_green the maple's leaves are spring green instead. With --species maple it grows a red-leaved Japanese maple instead (Acer palmatum, a spring-red
cultivar): a smaller, lower tree with a wider, layered crown, whose cards carry clusters of
seven-lobed leaves in place of blossoms. MAPLE below holds the parameters it changes.

The branch skeleton and the blossom atlas are generated here, and every look decision is a
parameter in P below. The cherry's bark is the CC0 Poly Haven scan `sakura_bark` (fetched by
tools/fetch_textures.py), darkened toward photographs of old trunks; the maples' bark is
generated. References (viewed only, never copied into textures) are listed in
tools/blender/REFERENCES.md.

Output: <out>/<species>.glb and <out>/stats.json; <out>/review/<view>.png for each view asked for;
<out>/sakura.blend with --blend.

Skeleton: a short trunk splits into a few thick scaffold limbs that lean out and curve; smaller
branches leave each limb in a spiral (137.5 degrees apart) and every branch end is kept inside an
umbrella-shaped crown envelope, wider than tall, which gives the Somei-Yoshino silhouette. Branch
radii follow the pipe model (the parent's cross-section is the sum of its children's).

Blossoms: alpha-clipped cards from a 4x4 atlas of drawn flower clusters, placed along the outer
twigs. Their normals bend outward from the crown center, so the crown lights as one soft mass
rather than as thousands of flat cards.

Wind: a per-vertex `_WIND` attribute (r: how far out on the tree, 0 at the root to 1 at the tips;
g: a per-branch phase) for a sway shader. It is a custom attribute, not COLOR_0, because Bevy
multiplies base color by COLOR_0.
"""

import json
import math
import os
import random
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Quaternion, Vector

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from bake import load_scan  # noqa: E402

# ---------------------------------------------------------------------------------- parameters

P = {
    "seed": 7,
    # Trunk
    "trunk_height": 1.0,  # m to the first split
    "trunk_radius": 0.24,
    "trunk_lean_deg": 6.0,
    # Scaffold limbs from the split
    "scaffolds": 5,
    "scaffold_tilt_deg": [58.0, 76.0],  # from vertical
    "scaffold_length": [5.4, 6.6],
    # Per level (0 trunk, 1 scaffolds, 2.., last = twigs)
    "levels": 4,
    "children_per_m": [0.0, 2.4, 3.4, 5.5, 0.0],
    "child_tilt_deg": [0.0, 38.0, 44.0, 50.0, 0.0],
    "child_length": [0.0, 0.0, 2.2, 1.1, 0.5],  # base length of a child at this level (m)
    "droop": [0.0, 0.09, 0.12, 0.18, 0.26],  # bend toward the ground along the branch
    "rise": [0.0, 0.07, 0.06, 0.04, 0.02],  # bend toward the sky
    "wiggle": [0.03, 0.08, 0.12, 0.16, 0.2],
    "step": [0.18, 0.2, 0.18, 0.16, 0.16],  # m between rings
    "min_radius": 0.005,
    # Crown envelope: an ellipsoid that branch ends stay inside
    "crown_center_z": 3.2,
    "crown_radius_xy": 6.2,
    "crown_radius_z": 2.5,
    # Blossoms
    "card_size": [0.42, 0.64],
    "card_spacing": 0.09,  # m between cards along a twig
    "card_spacing_inner": 0.17,  # along the outer half of the level before twigs
    "card_jitter": 0.08,
    "card_outward": 0.9,  # how strongly cards face out of the crown
    "normal_bend": 0.7,  # 0 card normal, 1 crown-sphere normal
    # Textures
    "atlas_px": 2048,
    "bark_px": 1024,
    "bark_tile_m": 0.9,
}

# What --species maple changes. Japanese maples branch low into several stems that spread nearly
# level, so the crown is wide, low and layered, its outer twigs drooping a little.
MAPLE = {
    "trunk_height": 0.55,
    "trunk_radius": 0.15,
    "trunk_lean_deg": 9.0,
    "scaffolds": 4,
    "scaffold_tilt_deg": [48.0, 72.0],
    "scaffold_length": [3.4, 4.2],
    "children_per_m": [0.0, 2.8, 3.8, 6.0, 0.0],
    "child_length": [0.0, 0.0, 1.5, 0.8, 0.4],
    "droop": [0.0, 0.06, 0.1, 0.2, 0.3],
    "crown_center_z": 2.3,
    "crown_radius_xy": 4.2,
    "crown_radius_z": 1.7,
    "card_size": [0.34, 0.48],
    "card_spacing": 0.08,
}
# Spring leaves of a red cultivar: deep crimson, scarlet new growth, a few burgundy.
LEAF_REDS = [np.array(c) for c in ([0.62, 0.07, 0.06], [0.78, 0.14, 0.07], [0.45, 0.05, 0.07], [0.84, 0.26, 0.1])]
# Fresh spring green for the green-leaved maples (--species maple_green) on the far hills.
LEAF_GREENS = [np.array(c) for c in ([0.32, 0.5, 0.12], [0.42, 0.58, 0.14], [0.26, 0.42, 0.1], [0.5, 0.62, 0.2])]
MAPLE_BARK = np.array([0.27, 0.25, 0.22])

FLOWER_WHITE = np.array([1.0, 0.92, 0.93])
FLOWER_PINK = np.array([0.98, 0.6, 0.7])
CENTER_RED = np.array([0.9, 0.5, 0.58])
STAMEN = np.array([0.96, 0.8, 0.35])
SEPAL = np.array([0.45, 0.13, 0.12])
BARK_BASE = np.array([0.24, 0.2, 0.18])
# The cherry's bark scan: its real width, and the gain that darkens its mean (linear 0.21, 0.15,
# 0.10, sRGB 125, 106, 90) toward the dark gray-brown of old trunks (research note, section 1).
SAKURA_SCAN = "sakura_bark"
SAKURA_SCAN_M = 1.6
# Per channel, linear: the scan's mean is a warm gray-tan (sRGB 123, 105, 88); Yoshino cherry
# bark is a darker, glossy purplish brown, so this aims the mean near sRGB (78, 60, 56).
SAKURA_SCAN_GAIN = (0.36, 0.29, 0.34)
# Japanese maples have smooth gray bark with faint pale stripes. Poly Haven has no Acer palmatum
# scan (its trident maple is rough and flaky), so they take the smooth hackberry scan, 1.89 m
# across, with its yellow lichen tint pulled from sRGB (128, 111, 81) toward (92, 88, 80).
MAPLE_SCAN, MAPLE_SCAN_M, MAPLE_SCAN_GAIN = "japanese_hackberry_bark", 1.89, (0.48, 0.60, 0.95)
BARK_LICHEN = np.array([0.33, 0.37, 0.28])


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out, views, export, blend = "assets/models/sakura", ["ref", "side", "top"], True, False
    i = 0
    while i < len(argv):
        a = argv[i]
        if a == "--out":
            out = argv[i + 1]
            i += 1
        elif a == "--species":
            P["species"] = argv[i + 1]
            if P["species"] in ("maple", "maple_green"):
                P.update(MAPLE)
            i += 1
        elif a == "--seed":
            P["seed"] = int(argv[i + 1])
            i += 1
        elif a == "--set":
            k, v = argv[i + 1].split("=", 1)
            P[k] = json.loads(v)
            i += 1
        elif a == "--views":
            views = []
            while i + 1 < len(argv) and not argv[i + 1].startswith("--"):
                views.append(argv[i + 1])
                i += 1
        elif a == "--no-export":
            export = False
        elif a == "--blend":
            blend = True
        i += 1
    return os.path.abspath(out), views, export, blend


# ------------------------------------------------------------------------------------ skeleton


class Branch:
    def __init__(self, level, pts, radii, phase):
        self.level = level
        self.pts = pts
        self.radii = radii
        self.phase = phase
        self.children = []

    def length(self):
        return sum((b - a).length for a, b in zip(self.pts, self.pts[1:]))


def inside_crown(p):
    c = Vector((0.0, 0.0, P["crown_center_z"]))
    d = p - c
    rx, rz = P["crown_radius_xy"], P["crown_radius_z"]
    # Below the crown center the envelope widens into a skirt, so low limbs can reach out.
    if d.z < 0:
        rz = rz * 1.6
    return (d.x / rx) ** 2 + (d.y / rx) ** 2 + (d.z / rz) ** 2 <= 1.0


def rand_vec(rng):
    return Vector((rng.gauss(0, 1), rng.gauss(0, 1), rng.gauss(0, 1)))


def perpendicular(v):
    a = Vector((0, 0, 1)) if abs(v.z) < 0.9 else Vector((1, 0, 0))
    return v.cross(a).normalized()


def grow(rng, level, start, direction, length, r0, r_tip):
    """A polyline from start, bending by tropism and noise, clipped to the crown envelope."""
    step = P["step"][level]
    n = max(2, int(math.ceil(length / step)))
    step = length / n
    pts, d = [start.copy()], direction.normalized()
    for i in range(n):
        t = i / n
        bend = (
            rand_vec(rng) * P["wiggle"][level]
            + Vector((0, 0, -1)) * P["droop"][level] * t
            + Vector((0, 0, 1)) * P["rise"][level] * (1 - t)
        )
        d = (d + bend).normalized()
        nxt = pts[-1] + d * step
        if level >= 2 and not inside_crown(nxt) and i >= 1:
            break
        pts.append(nxt)
    m = len(pts) - 1
    radii = [r0 + (r_tip - r0) * (i / max(1, m)) ** 0.8 for i in range(len(pts))]
    return pts, radii


def frame_dir(pts, i):
    if i < len(pts) - 1:
        return (pts[i + 1] - pts[i]).normalized()
    return (pts[i] - pts[i - 1]).normalized()


def build_skeleton(rng):
    lean = math.radians(P["trunk_lean_deg"])
    trunk_dir = Vector((math.sin(lean), 0, math.cos(lean)))
    pts, radii = grow(rng, 0, Vector((0, 0, -0.15)), trunk_dir, P["trunk_height"] + 0.15, P["trunk_radius"] * 1.25, P["trunk_radius"])
    trunk = Branch(0, pts, radii, rng.random())
    branches = [trunk]

    # Scaffold limbs share the trunk's cross-section (pipe model).
    k = P["scaffolds"]
    r_limb = P["trunk_radius"] / math.sqrt(k) * 1.05
    base_angle = rng.uniform(0, 2 * math.pi)
    for j in range(k):
        az = base_angle + 2 * math.pi * j / k + rng.uniform(-0.3, 0.3)
        tilt = math.radians(rng.uniform(*P["scaffold_tilt_deg"]))
        if j == 0:
            # A central leader keeps the middle of the crown full.
            tilt = math.radians(rng.uniform(15.0, 25.0))
        d = Vector((math.sin(tilt) * math.cos(az), math.sin(tilt) * math.sin(az), math.cos(tilt)))
        length = rng.uniform(*P["scaffold_length"])
        if j == 0:
            # Short enough to end inside the crown, so no bare stick shows above the bloom.
            length *= 0.5
        start = trunk.pts[-1] - trunk_dir * 0.12
        lp, lr = grow(rng, 1, start, d, length, r_limb, r_limb * 0.18)
        limb = Branch(1, lp, lr, rng.random())
        trunk.children.append(limb)
        branches.append(limb)
        spawn_children(rng, limb, branches)
    return branches


def spawn_children(rng, parent, branches):
    level = parent.level + 1
    if level > P["levels"]:
        return
    count = int(round(P["children_per_m"][parent.level] * parent.length()))
    if count <= 0:
        return
    golden = math.radians(137.5)
    roll = rng.uniform(0, 2 * math.pi)
    ts = sorted(rng.uniform(0.18, 0.98) for _ in range(count))
    for n, t in enumerate(ts):
        idx = min(len(parent.pts) - 2, int(t * (len(parent.pts) - 1)))
        base = parent.pts[idx]
        axis = frame_dir(parent.pts, idx)
        r_here = parent.radii[idx]
        side = perpendicular(axis)
        side = Quaternion(axis, roll + golden * n) @ side
        tilt = math.radians(P["child_tilt_deg"][parent.level] + rng.uniform(-10, 10))
        d = (axis * math.cos(tilt) + side * math.sin(tilt)).normalized()
        # Children face away from the ground a little: branches seek light.
        d = (d + Vector((0, 0, 0.25))).normalized()
        # Longer near the base of the parent, shorter toward its tip.
        length = P["child_length"][level] * rng.uniform(0.75, 1.25) * (1.15 - 0.55 * t)
        r0 = max(P["min_radius"], r_here * rng.uniform(0.45, 0.65))
        r_tip = max(P["min_radius"] * 0.6, r0 * 0.3)
        start = base - d * r_here * 0.5
        cp, cr = grow(rng, level, start, d, length, r0, r_tip)
        if len(cp) < 2:
            continue
        child = Branch(level, cp, cr, rng.random())
        parent.children.append(child)
        branches.append(child)
        spawn_children(rng, child, branches)


# -------------------------------------------------------------------------------------- meshes


def ring_sides(r):
    if r > 0.1:
        return 12
    if r > 0.04:
        return 8
    if r > 0.015:
        return 6
    if r > 0.008:
        return 4
    return 3


def bark_mesh(branches):
    bm = bmesh.new()
    uv = bm.loops.layers.uv.new("UVMap")
    wind = bm.verts.layers.float_color.new("_WIND")
    tile = P["bark_tile_m"]
    levels = P["levels"]
    for b in branches:
        sides = ring_sides(b.radii[0])
        u_repeat = max(1, round(2 * math.pi * b.radii[0] / tile))
        frame = perpendicular(frame_dir(b.pts, 0))
        prev_t = frame_dir(b.pts, 0)
        rings, v_along = [], 0.0
        for i, (p, r) in enumerate(zip(b.pts, b.radii)):
            t = frame_dir(b.pts, i)
            frame = (prev_t.rotation_difference(t) @ frame).normalized()
            prev_t = t
            other = t.cross(frame)
            if i > 0:
                v_along += (p - b.pts[i - 1]).length / tile
            flex = min(1.0, (b.level + i / max(1, len(b.pts) - 1)) / (levels + 1))
            ring = []
            for s in range(sides):
                a = 2 * math.pi * s / sides
                v = bm.verts.new(p + (frame * math.cos(a) + other * math.sin(a)) * r)
                v[wind] = (flex, b.phase, 0.0, 1.0)
                ring.append(v)
            rings.append((ring, v_along))
        for (r0, v0), (r1, v1) in zip(rings, rings[1:]):
            for s in range(sides):
                s2 = (s + 1) % sides
                f = bm.faces.new((r0[s], r0[s2], r1[s2], r1[s]))
                for loop, (uu, vv) in zip(f.loops, ((s, v0), (s + 1, v0), (s + 1, v1), (s, v1))):
                    loop[uv].uv = (uu / sides * u_repeat, vv)
    mesh = bpy.data.meshes.new("SakuraBark")
    bm.to_mesh(mesh)
    bm.free()
    for poly in mesh.polygons:
        poly.use_smooth = True
    return mesh


def blossom_points(rng, branches):
    """Where cards go: along the twigs, and along the outer half of the level below them."""
    out = []
    last = P["levels"]
    for b in branches:
        if b.level == last:
            spacing, t0 = P["card_spacing"], 0.15
        elif b.level == last - 1:
            spacing, t0 = P["card_spacing_inner"], 0.4
        else:
            continue
        total = b.length()
        if total <= 0:
            continue
        acc = 0.0
        target = t0 * total + rng.uniform(0, spacing)
        for a, c in zip(b.pts, b.pts[1:]):
            seg = (c - a).length
            while acc + seg >= target:
                f = (target - acc) / seg
                out.append((a.lerp(c, f), b))
                target += spacing * rng.uniform(0.7, 1.3)
            acc += seg
        out.append((b.pts[-1], b))
    return out


def blossom_mesh(rng, branches):
    pts = blossom_points(rng, branches)
    center = Vector((0, 0, P["crown_center_z"]))
    bm = bmesh.new()
    uv = bm.loops.layers.uv.new("UVMap")
    wind = bm.verts.layers.float_color.new("_WIND")
    normals = []
    for p, b in pts:
        p = p + rand_vec(rng) * P["card_jitter"]
        out = (p - center)
        out.z *= 0.6
        out = out.normalized() if out.length > 1e-6 else Vector((0, 0, 1))
        n = (out * P["card_outward"] + rand_vec(rng) * 0.6).normalized()
        u = perpendicular(n)
        u = Quaternion(n, rng.uniform(0, 2 * math.pi)) @ u
        w = n.cross(u)
        s = rng.uniform(*P["card_size"]) * 0.5
        corners = [p + (u * x + w * y) * s for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
        verts = [bm.verts.new(c) for c in corners]
        for v in verts:
            v[wind] = (1.0, b.phase, 0.0, 1.0)
            sphere = (v.co - center)
            sphere.z *= 0.6
            normals.append((n * (1 - P["normal_bend"]) + sphere.normalized() * P["normal_bend"]).normalized())
        f = bm.faces.new(verts)
        tile = rng.randrange(16)
        tu, tv = tile % 4, tile // 4
        flip = rng.random() < 0.5
        for loop, (x, y) in zip(f.loops, ((0, 0), (1, 0), (1, 1), (0, 1))):
            x = 1 - x if flip else x
            loop[uv].uv = ((tu + 0.02 + 0.96 * x) / 4, (tv + 0.02 + 0.96 * y) / 4)
    mesh = bpy.data.meshes.new("SakuraBlossom")
    bm.to_mesh(mesh)
    bm.free()
    mesh.normals_split_custom_set_from_vertices([tuple(v) for v in normals])
    return mesh, len(pts)


# ------------------------------------------------------------------------------------ textures


def tileable_noise(rng, n, scale_px, octaves=4):
    """Tileable fractal noise in [0, 1] by filtering white noise in the frequency domain."""
    out = np.zeros((n, n))
    amp, total = 1.0, 0.0
    fy = np.fft.fftfreq(n)[:, None]
    fx = np.fft.fftfreq(n)[None, :]
    f = np.sqrt(fx * fx + fy * fy)
    for o in range(octaves):
        cutoff = 1.0 / (scale_px / (2**o))
        white = rng.standard_normal((n, n))
        spec = np.fft.fft2(white) * np.exp(-((f / cutoff) ** 2))
        layer = np.real(np.fft.ifft2(spec))
        layer /= np.abs(layer).max() + 1e-9
        out += amp * layer
        total += amp
        amp *= 0.5
    out /= total
    return (out - out.min()) / (out.max() - out.min() + 1e-9)


def bark_textures(rng):
    n = P["bark_px"]
    nrng = np.random.default_rng(rng.randrange(1 << 30))
    big = tileable_noise(nrng, n, 180)
    fine = tileable_noise(nrng, n, 14, octaves=3)
    lichen = np.clip((tileable_noise(nrng, n, 28) - 0.6) * 3.0, 0, 1) * 0.6
    height = 0.6 * big + 0.4 * fine
    # Lenticels: short horizontal dashes, cherry bark's signature (u runs around the branch).
    for _ in range(int(n * n / 2600)):
        cy, cx = nrng.integers(0, n, 2)
        length, thick = nrng.integers(n // 40, n // 14), nrng.integers(2, 5)
        ys = (np.arange(cy, cy + thick) % n)[:, None]
        xs = (np.arange(cx, cx + length) % n)[None, :]
        height[ys, xs] -= 0.35
    height = np.clip(height, 0, 1)
    shade = 0.75 + 0.5 * height
    base = MAPLE_BARK if P.get("species", "").startswith("maple") else BARK_BASE
    color = base[None, None, :] * shade[..., None]
    color = color * (1 - lichen[..., None] * 0.7) + BARK_LICHEN[None, None, :] * (lichen[..., None] * 0.7) * shade[..., None]
    # Normal map from the height field (tileable via roll).
    strength = 6.0
    dx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) * strength
    dy = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) * strength
    nz = np.ones_like(dx)
    nl = np.sqrt(dx * dx + dy * dy + nz * nz)
    normal = np.stack([-dx / nl, -dy / nl, nz / nl], -1) * 0.5 + 0.5
    return color, normal


def draw_flower(img, cx, cy, radius, rot, squash, shade, rng):
    """Draws one five-petal Somei-Yoshino flower into an RGBA float image (premultiplied over)."""
    h, w, _ = img.shape
    x0, x1 = int(max(0, cx - radius - 2)), int(min(w, cx + radius + 3))
    y0, y1 = int(max(0, cy - radius - 2)), int(min(h, cy + radius + 3))
    if x0 >= x1 or y0 >= y1:
        return
    ys, xs = np.mgrid[y0:y1, x0:x1].astype(np.float64)
    dx, dy = xs - cx, ys - cy
    c, s = math.cos(rot), math.sin(rot)
    lx, ly = c * dx + s * dy, (-s * dx + c * dy) / squash  # flower plane, tilted away
    r = np.sqrt(lx * lx + ly * ly) / radius
    phi = np.arctan2(ly, lx)
    # Nearest petal axis, then petal-local coordinates.
    k = np.round(phi / (2 * math.pi / 5))
    dphi = phi - k * (2 * math.pi / 5)
    u, v = r * np.cos(dphi), r * np.sin(dphi)
    petal = ((u - 0.5) / 0.5) ** 2 + (v / 0.36) ** 2 <= 1.0
    notch = (u > 0.84) & (np.abs(v) < 0.1 * (u - 0.84) / 0.16 + 0.015)
    inside = petal & ~notch
    if not inside.any():
        return
    pink = np.clip(1 - r / 0.75, 0, 1) ** 1.2
    col = FLOWER_WHITE[None, None, :] * (1 - pink[..., None]) + FLOWER_PINK[None, None, :] * pink[..., None]
    col = col * (0.9 + 0.1 * np.cos(dphi * 9)[..., None])  # faint veins
    centre = r < 0.09
    col[centre] = CENTER_RED
    stamen_ring = (r > 0.2) & (r < 0.3) & (np.cos(phi * 23 + rot) > 0.85)
    col[stamen_ring] = STAMEN
    col = col * shade
    alpha = inside.astype(np.float64)
    a = alpha[..., None]
    region = img[y0:y1, x0:x1]
    region[..., :3] = col * a + region[..., :3] * (1 - a)
    region[..., 3] = alpha + region[..., 3] * (1 - alpha)


def draw_bud(img, cx, cy, size, rot):
    h, w, _ = img.shape
    x0, x1 = int(max(0, cx - size * 2)), int(min(w, cx + size * 2))
    y0, y1 = int(max(0, cy - size * 2)), int(min(h, cy + size * 2))
    if x0 >= x1 or y0 >= y1:
        return
    ys, xs = np.mgrid[y0:y1, x0:x1].astype(np.float64)
    dx, dy = xs - cx, ys - cy
    c, s = math.cos(rot), math.sin(rot)
    lx, ly = (c * dx + s * dy) / (size * 1.5), (-s * dx + c * dy) / size
    inside = lx * lx + ly * ly <= 1
    col = np.where((lx < -0.2)[..., None], SEPAL[None, None, :], (FLOWER_PINK * 0.95)[None, None, :])
    a = inside.astype(np.float64)[..., None]
    region = img[y0:y1, x0:x1]
    region[..., :3] = col * a + region[..., :3] * (1 - a)
    region[..., 3] = a[..., 0] + region[..., 3] * (1 - a[..., 0])


def draw_leaf(img, cx, cy, size, rot, color, rng):
    """Draws one seven-lobed Japanese maple leaf, stem toward rot + pi, into an RGBA image.
    Each lobe is a lance from the leaf's center, the middle ones longest, with a pale midrib."""
    h, w, _ = img.shape
    x0, x1 = int(max(0, cx - size - 2)), int(min(w, cx + size + 3))
    y0, y1 = int(max(0, cy - size - 2)), int(min(h, cy + size + 3))
    if x0 >= x1 or y0 >= y1:
        return
    ys, xs = np.mgrid[y0:y1, x0:x1].astype(np.float64)
    dx, dy = (xs - cx) / size, (ys - cy) / size
    inside = np.zeros(dx.shape, bool)
    rib = np.zeros(dx.shape, bool)
    for k in range(7):
        ang = rot + (k - 3) * math.radians(38)
        length = (1.0, 0.92, 0.78, 0.5)[abs(k - 3)]
        c, s = math.cos(ang), math.sin(ang)
        u, v = (c * dx + s * dy) / length, -s * dx + c * dy
        half = 0.2 * np.clip(np.sin(np.pi * np.clip(u, 0, 1)), 0, 1) ** 0.7 * (1 - 0.45 * np.clip(u, 0, 1))
        lobe = (u > 0) & (u < 1) & (np.abs(v) < half * length)
        # Fine teeth along the edges.
        lobe &= ~((np.abs(v) > half * length * 0.82) & (np.sin(u * 70) > 0.4))
        inside |= lobe
        rib |= (u > 0) & (u < 0.85) & (np.abs(v) < 0.012)
    stem = np.abs(-math.sin(rot) * dx + math.cos(rot) * dy) < 0.02
    stem &= (math.cos(rot) * dx + math.sin(rot) * dy > -0.45) & (math.cos(rot) * dx + math.sin(rot) * dy < 0)
    if not (inside | stem).any():
        return
    r = np.sqrt(dx * dx + dy * dy)
    col = color[None, None, :] * (0.8 + 0.3 * np.clip(r, 0, 1))[..., None]
    col = np.where(rib[..., None], col * 1.25 + 0.03, col)
    col = np.where(stem[..., None], (color * 0.7)[None, None, :], col)
    alpha = (inside | stem).astype(np.float64)
    a = alpha[..., None]
    region = img[y0:y1, x0:x1]
    region[..., :3] = np.clip(col, 0, 1) * a + region[..., :3] * (1 - a)
    region[..., 3] = alpha + region[..., 3] * (1 - alpha)


def leaf_tile(rng, t):
    """One atlas tile for the maple: a spray of 7 to 11 leaves, back ones darker."""
    img = np.zeros((t, t, 4))
    palette = LEAF_GREENS if P.get("species") == "maple_green" else LEAF_REDS
    base = palette[rng.randrange(len(palette))]
    leaves = rng.randint(7, 11)
    for i in range(leaves):
        depth = i / max(1, leaves - 1)
        ang, dist = rng.uniform(0, 2 * math.pi), (rng.random() ** 0.7) * t * 0.28
        cx, cy = t / 2 + math.cos(ang) * dist, t / 2 + math.sin(ang) * dist
        tint = palette[rng.randrange(len(palette))] if rng.random() < 0.3 else base
        color = tint * (0.7 + 0.3 * depth) * rng.uniform(0.9, 1.1)
        draw_leaf(img, cx, cy, t * rng.uniform(0.13, 0.18), ang + rng.uniform(-0.6, 0.6), color, rng)
    return img


def blossom_atlas(rng):
    """16 tiles, each a clump of flowers and buds (or, for the maple, a spray of leaves); drawn
    at 2x and box-filtered down."""
    n = P["atlas_px"]
    t = n // 4 * 2
    big = np.zeros((t * 4, t * 4, 4))
    for tile in range(16):
        tx, ty = tile % 4, tile // 4
        if P.get("species", "").startswith("maple"):
            big[ty * t : (ty + 1) * t, tx * t : (tx + 1) * t] = leaf_tile(rng, t)
            continue
        img = np.zeros((t, t, 4))
        flowers = rng.randint(9, 15)
        # Back to front: back flowers are darker and smaller.
        for i in range(flowers):
            depth = i / max(1, flowers - 1)
            ang, dist = rng.uniform(0, 2 * math.pi), (rng.random() ** 0.7) * t * 0.33
            cx, cy = t / 2 + math.cos(ang) * dist, t / 2 + math.sin(ang) * dist
            radius = t * rng.uniform(0.085, 0.12) * (0.85 + 0.15 * depth)
            draw_flower(img, cx, cy, radius, rng.uniform(0, 2 * math.pi), rng.uniform(0.55, 1.0), 0.86 + 0.14 * depth, rng)
        for _ in range(rng.randint(1, 3)):
            ang, dist = rng.uniform(0, 2 * math.pi), t * rng.uniform(0.3, 0.42)
            draw_bud(img, t / 2 + math.cos(ang) * dist, t / 2 + math.sin(ang) * dist, t * 0.025, ang)
        big[ty * t : (ty + 1) * t, tx * t : (tx + 1) * t] = img
    small = big.reshape(n, 2, n, 2, 4).mean(axis=(1, 3))
    # Bleed color into transparent texels so mipmaps don't darken the edges.
    rgb, a = small[..., :3], small[..., 3:4]
    filled = np.where(a > 0, rgb / np.maximum(a, 1e-6), 0)
    blur = filled.copy()
    weight = (a > 0).astype(np.float64)
    for _ in range(6):
        blur = (np.roll(blur, 1, 0) + np.roll(blur, -1, 0) + np.roll(blur, 1, 1) + np.roll(blur, -1, 1) + blur) / 5
        weight = (np.roll(weight, 1, 0) + np.roll(weight, -1, 0) + np.roll(weight, 1, 1) + np.roll(weight, -1, 1) + weight) / 5
    bled = np.where(a > 0, filled, blur / np.maximum(weight[..., :1] if weight.ndim == 3 else weight[..., None], 1e-6))
    return np.concatenate([np.clip(bled, 0, 1), a], -1)


def to_image(name, arr, non_color=False):
    h, w, c = arr.shape
    rgba = arr if c == 4 else np.concatenate([arr, np.ones((h, w, 1))], -1)
    img = bpy.data.images.new(name, w, h, alpha=(c == 4), float_buffer=False)
    if non_color:
        img.colorspace_settings.name = "Non-Color"
    # Blender images are bottom-up; our arrays are top-down.
    img.pixels.foreach_set(np.ascontiguousarray(rgba[::-1]).astype(np.float32).ravel())
    img.file_format = "PNG"
    img.pack()
    return img


# ----------------------------------------------------------------------------------- materials


def bark_material(color, normal):
    """`color` and `normal` are images."""
    m = bpy.data.materials.new("SakuraBark")
    m.use_nodes = True
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = color
    ntex = nt.nodes.new("ShaderNodeTexImage")
    ntex.image = normal
    nmap = nt.nodes.new("ShaderNodeNormalMap")
    nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    nt.links.new(ntex.outputs["Color"], nmap.inputs["Color"])
    nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])
    bsdf.inputs["Roughness"].default_value = 0.88
    m.use_backface_culling = True
    return m


def blossom_material(atlas):
    m = bpy.data.materials.new("SakuraBlossom")
    m.use_nodes = True
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = to_image("sakura_blossom_atlas", atlas)
    # Round on alpha is how the glTF exporter recognizes alphaMode MASK (cutoff 0.5).
    rnd = nt.nodes.new("ShaderNodeMath")
    rnd.operation = "ROUND"
    nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    nt.links.new(tex.outputs["Alpha"], rnd.inputs[0])
    nt.links.new(rnd.outputs[0], bsdf.inputs["Alpha"])
    bsdf.inputs["Roughness"].default_value = 0.6
    # Petals glow a little when the sun is behind them.
    if "Subsurface Weight" in bsdf.inputs:
        bsdf.inputs["Subsurface Weight"].default_value = 0.0
    m.use_backface_culling = False
    try:
        m.surface_render_method = "DITHERED"
    except AttributeError:
        m.blend_method = "CLIP"
    return m


# ------------------------------------------------------------------------------------- review


def setup_review_scene():
    scene = bpy.context.scene
    for engine in ("BLENDER_EEVEE", "BLENDER_EEVEE_NEXT"):
        try:
            scene.render.engine = engine
            break
        except TypeError:
            continue
    scene.render.resolution_x, scene.render.resolution_y = 960, 720
    scene.render.film_transparent = False
    world = scene.world or bpy.data.worlds.new("World")
    scene.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (0.42, 0.6, 0.92, 1)  # spring sky, as in the reference
    bg.inputs["Strength"].default_value = 0.55
    sun_data = bpy.data.lights.new("Sun", "SUN")
    sun_data.energy = 7.0
    sun_data.angle = math.radians(3)
    sun = bpy.data.objects.new("Sun", sun_data)
    sun.rotation_euler = (math.radians(50), math.radians(10), math.radians(-40))
    scene.collection.objects.link(sun)
    ground_mesh = bpy.data.meshes.new("Ground")
    bm = bmesh.new()
    bmesh.ops.create_grid(bm, x_segments=1, y_segments=1, size=20)
    bm.to_mesh(ground_mesh)
    bm.free()
    ground = bpy.data.objects.new("Ground", ground_mesh)
    gm = bpy.data.materials.new("Ground")
    gm.use_nodes = True
    gm.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.25, 0.32, 0.16, 1)
    ground_mesh.materials.append(gm)
    scene.collection.objects.link(ground)
    cam_data = bpy.data.cameras.new("Cam")
    cam = bpy.data.objects.new("Cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    return scene, cam, ground


def look_at(obj, eye, target):
    obj.location = eye
    obj.rotation_euler = (Vector(target) - Vector(eye)).to_track_quat("-Z", "Y").to_euler()


VIEWS = {
    # Like the riverbank reference: standing a few trees away, eye height, looking a little up.
    "ref": dict(eye=(7.0, -8.0, 1.5), target=(0, 0, 2.6), lens=18),
    "side": dict(eye=(0, -16, 2.6), target=(0, 0, 2.6), lens=30),
    "top": dict(eye=(0, 0, 20), target=(0, 0, 0), lens=30, up=True),
    "under": dict(eye=(1.2, -1.8, 1.2), target=(-0.5, 1.0, 3.6), lens=18),
}


def render_views(out, views, cam, hide=()):
    scene = bpy.context.scene
    os.makedirs(os.path.join(out, "review"), exist_ok=True)
    paths = []
    for name in views:
        v = VIEWS[name]
        cam.data.lens = v["lens"]
        if v.get("up"):
            cam.location = v["eye"]
            cam.rotation_euler = (0, 0, 0)
        else:
            look_at(cam, v["eye"], v["target"])
        path = os.path.join(out, "review", f"{name}.png")
        scene.render.filepath = path
        bpy.ops.render.render(write_still=True)
        paths.append(path)
    return paths


# ---------------------------------------------------------------------------------------- main


def main():
    out, views, export, blend = parse_args()
    os.makedirs(out, exist_ok=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    rng = random.Random(P["seed"])

    if P.get("species", "sakura").startswith("maple"):
        scan, P["bark_tile_m"], gain = MAPLE_SCAN, MAPLE_SCAN_M, MAPLE_SCAN_GAIN
    else:
        scan, P["bark_tile_m"], gain = SAKURA_SCAN, SAKURA_SCAN_M, SAKURA_SCAN_GAIN
    branches = build_skeleton(rng)
    bark = bpy.data.objects.new("SakuraBark", bark_mesh(branches))
    blossom_data, cards = blossom_mesh(rng, branches)
    blossom = bpy.data.objects.new("SakuraBlossom", blossom_data)
    # Drawn but unused, so the blossom atlas keeps the random numbers it was built from.
    bark_textures(rng)
    n = P["bark_px"]
    bark.data.materials.append(bark_material(load_scan(scan, "diff", n, gain), load_scan(scan, "nor_gl", n, color=False)))
    blossom.data.materials.append(blossom_material(blossom_atlas(rng)))
    root = bpy.data.objects.new("Sakura", None)
    scene = bpy.context.scene
    for o in (root, bark, blossom):
        scene.collection.objects.link(o)
    bark.parent = root
    blossom.parent = root

    stats = {
        "params": P,
        "branches": len(branches),
        "branches_per_level": {str(l): sum(1 for b in branches if b.level == l) for l in range(P["levels"] + 1)},
        "bark_tris": sum(len(p.vertices) - 2 for p in bark.data.polygons),
        "blossom_cards": cards,
        "bounds_m": [list(v) for v in (
            Vector([min(v.co[i] for v in bark.data.vertices) for i in range(3)]),
            Vector([max(v.co[i] for v in bark.data.vertices) for i in range(3)]),
        )],
    }

    if export:
        bpy.ops.object.select_all(action="DESELECT")
        for o in (root, bark, blossom):
            o.select_set(True)
        bpy.ops.export_scene.gltf(
            filepath=os.path.join(out, P.get("species", "sakura") + ".glb"),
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

    if views:
        _, cam, _ = setup_review_scene()
        stats["renders"] = render_views(out, views, cam)

    if blend:
        bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out, "sakura.blend"), compress=True)
    with open(os.path.join(out, "stats.json"), "w") as f:
        json.dump(stats, f, indent=1, default=list)
    print("SAKURA_STATS " + json.dumps({k: v for k, v in stats.items() if k != "params"}, default=list))


main()
