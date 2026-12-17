"""Builds an original clump of bamboo and exports it as glTF.

Run headless:

    blender -b --factory-startup --python tools/blender/bamboo.py -- --out assets/models/bamboo --seed 5 --name grove_a

Output: <out>/<name>.glb and <out>/<name>.json (stats).

A clump is a few dozen culms rising from a footprint about 2.6 m by 1.1 m, each 4 m to 6.5 m tall,
tapering, leaning a little outward and curving more toward the top. Every culm is a ringed tube
with a swelling at each node, a dark scar line on it and a pale waxy bloom just below it, and is
colored per vertex by age with the measured olive greens of docs/research/2026-12-13-bamboo-
materials.md: young culms greener with more bloom, old ones yellower. The shared culm texture
(culm.py: fibers, streaks, satin roughness, a fiber normal map) wraps each culm. From the upper
nodes, thin branchlets reach up and out and end in fans of narrow, drooping leaves.

Wind: a per-vertex `_WIND` attribute for the game's sway shader, as in sakura.py (r: flex,
growing with height to about 2 at a culm's tip, so the tops move most; g: a phase per culm and
per leaf fan). It is a custom attribute; the color attribute goes out as COLOR_0 because the
materials read it.

Origin at the clump's center on the ground; Blender X runs along the clump, Z is up.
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
import culm as surface  # noqa: E402

# Linear culm colors by age (research note: fresh moso measures about L* 41, a* -7, b* 18).
AGES = {"young": (0.075, 0.115, 0.04), "mature": (0.095, 0.105, 0.045), "old": (0.14, 0.13, 0.06)}
BLOOM = (0.30, 0.32, 0.27)  # the pale wax below a node, strongest on young culms
BLOOM_BY_AGE = {"young": 0.55, "mature": 0.25, "old": 0.1}
LEAF_GREENS = [(0.06, 0.115, 0.03), (0.07, 0.13, 0.035), (0.05, 0.1, 0.03), (0.08, 0.125, 0.04)]
LEAF_OLD = (0.2, 0.16, 0.05)  # about one leaf in ten yellows


def parse():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    opt = {"out": "assets/models/bamboo", "seed": 5, "name": "grove", "culms": 30}
    for k in list(opt):
        if f"--{k}" in argv:
            v = argv[argv.index(f"--{k}") + 1]
            opt[k] = type(opt[k])(v)
    opt["out"] = os.path.abspath(opt["out"])
    return opt


def lerp(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


class Builder:
    def __init__(self, bm):
        self.bm = bm
        self.color = bm.loops.layers.float_color.new("Color")
        self.uv = bm.loops.layers.uv.new("UVMap")
        self.wind = bm.verts.layers.float_color.new("_WIND")
        self.vcolor = {}

    def vert(self, co, color, flex, phase):
        v = self.bm.verts.new(co)
        v[self.wind] = (flex, phase % 1.0, 0.0, 1.0)
        self.vcolor[v] = color
        return v

    def face(self, verts, mat, uvs=None):
        f = self.bm.faces.new(verts)
        f.material_index = mat
        f.smooth = True
        if uvs:
            for loop, c in zip(f.loops, uvs):
                loop[self.uv].uv = c
        return f

    def finish(self):
        for f in self.bm.faces:
            for loop in f.loops:
                loop[self.color] = (*self.vcolor[loop.vert], 1.0)


def culm(b, rng, base, height, radius, lean, phase):
    """One culm: a curved, tapering ringed tube. Returns its node points (position, direction,
    height fraction) for the branchlets."""
    segs = 10
    spacing = rng.uniform(0.24, 0.32)
    # The axis: a lean that grows toward the top, as a culm arches under its own leaves.
    def axis(s):
        t = s / height
        return base + Vector((lean.x * (0.25 * t + 0.75 * t * t), lean.y * (0.25 * t + 0.75 * t * t), 0.0)) * height + Vector((0, 0, s))

    age = "young" if phase < 0.3 else "old" if phase > 0.82 else "mature"
    base_tone = tuple(c / surface.MEAN for c in AGES[age])
    stations = []
    s = 0.0
    while s < height:
        stations.append((s, ""))
        node = (math.floor(s / spacing) + 1) * spacing
        # A plain ring 5 cm under the node bounds the bloom band; the node itself is the scar.
        for ds, kind in ((-0.05, ""), (-0.012, "bloom"), (0.0, "node"), (0.012, "")):
            if s < node + ds < height:
                stations.append((node + ds, kind))
        s = node + 0.012 + spacing * 0.5
    stations.append((height, ""))
    stations.sort()
    rings = []
    nodes = []
    for s, kind in stations:
        is_node = kind == "node"
        t = s / height
        c = axis(s)
        d = (axis(min(height, s + 0.05)) - axis(max(0.0, s - 0.05))).normalized()
        side = d.cross(Vector((0, 1, 0))).normalized()
        up = d.cross(side).normalized()
        r = radius * (1.0 - 0.7 * t ** 1.3) * (1.1 if is_node else 1.0)
        # A little yellower toward the top.
        tone = tuple(x * f for x, f in zip(base_tone, (1.0 + 0.25 * t, 1.0 + 0.12 * t, 1.0)))
        if kind == "bloom":
            tone = lerp(tone, tuple(x / surface.MEAN for x in BLOOM), BLOOM_BY_AGE[age])
        if is_node:
            tone = tuple(x * 0.55 for x in tone)
            nodes.append((c, d, t))
        flex = 2.0 * t ** 1.4
        ring = []
        for k in range(segs):
            a = 2 * math.pi * k / segs
            shade = 0.9 + 0.1 * math.cos(a * 3 + phase * 7)
            ring.append(b.vert(c + (side * math.cos(a) + up * math.sin(a)) * r, tuple(x * shade for x in tone), flex, phase))
        rings.append((s, ring))
    for (s0, r0), (s1, r1) in zip(rings, rings[1:]):
        for k in range(segs):
            uv = [surface.uv(k, segs, s0), surface.uv(k + 1, segs, s0), surface.uv(k + 1, segs, s1), surface.uv(k, segs, s1)]
            b.face((r0[k], r0[(k + 1) % segs], r1[(k + 1) % segs], r1[k]), 0, uv)
    rings = [r for _, r in rings]
    b.face(list(reversed(rings[0])), 0)
    b.face(rings[-1], 0)
    return nodes


def leaf(b, rng, at, direction, length, phase, flex):
    """A narrow drooping leaf: a five-point blade folded a little along its midrib."""
    d = direction.normalized()
    side = d.cross(Vector((0, 0, 1)))
    if side.length < 1e-3:
        side = Vector((1, 0, 0))
    side.normalize()
    width = length * rng.uniform(0.15, 0.2)
    droop = Vector((0, 0, -length * rng.uniform(0.25, 0.45)))
    tip = at + d * length + droop
    mid = at + d * length * 0.38 + droop * 0.2
    fold = d.cross(side).normalized() * width * 0.15
    if fold.z < 0:
        fold = -fold
    color = lerp(rng.choice(LEAF_GREENS), rng.choice(LEAF_GREENS), rng.random())
    if (at.x * 31.7 + at.y * 17.3 + length * 97.1) % 1.0 < 0.1:  # no extra draw: keeps the layout
        color = LEAF_OLD
    pale = lerp(color, (0.2, 0.24, 0.08), 0.35)
    vs = [
        b.vert(at, color, flex, phase),
        b.vert(mid + side * width * 0.5, pale, flex + 0.15, phase),
        b.vert(mid + fold, color, flex + 0.15, phase),
        b.vert(mid - side * width * 0.5, pale, flex + 0.15, phase),
        b.vert(tip, color, flex + 0.35, phase),
    ]
    b.face((vs[0], vs[1], vs[2]), 1)
    b.face((vs[0], vs[2], vs[3]), 1)
    b.face((vs[1], vs[4], vs[2]), 1)
    b.face((vs[2], vs[4], vs[3]), 1)


def branchlet(b, rng, node, phase):
    c, d, t = node
    out = Vector((rng.uniform(-1, 1), rng.uniform(-1, 1), 0)).normalized()
    direction = (out * 0.8 + d * 0.6).normalized()
    length = rng.uniform(0.4, 0.9) * (1.2 - t * 0.5)
    end = c + direction * length
    flex = 2.0 * t ** 1.4
    # The branchlet: a thin four-sided twig.
    side = direction.cross(Vector((0, 0, 1))).normalized() * 0.004
    up = direction.cross(side).normalized() * 0.004
    twig = [[b.vert(p + side * math.cos(a) + up * math.sin(a), (0.09, 0.11, 0.04), flex, phase) for a in (0, 1.57, 3.14, 4.71)] for p in (c, end)]
    for k in range(4):
        b.face((twig[0][k], twig[0][(k + 1) % 4], twig[1][(k + 1) % 4], twig[1][k]), 0)
    # Leaf fans along the outer half of the branchlet and at its end.
    for f in range(rng.randint(4, 6)):
        at = c + direction * length * rng.uniform(0.35, 1.0)
        fan_phase = phase + rng.uniform(0, 0.3)
        heading = math.atan2(direction.y, direction.x)
        for k in range(rng.randint(4, 7)):
            a = heading + rng.uniform(-1.1, 1.1)
            leaf_dir = Vector((math.cos(a), math.sin(a), rng.uniform(-0.15, 0.35)))
            leaf(b, rng, at, leaf_dir, rng.uniform(0.2, 0.32), fan_phase, flex + 0.1)


def clump(b, rng, count):
    stats = {"culms": 0, "branchlets": 0}
    placed = []
    while len(placed) < count:
        # A footprint 2.6 m by 1.1 m, denser toward its middle.
        p = Vector((rng.gauss(0, 0.65), rng.gauss(0, 0.28), 0.0))
        if abs(p.x) > 1.3 or abs(p.y) > 0.55 or any((p - q).length < 0.12 for q in placed):
            continue
        placed.append(p)
    for p in placed:
        height = rng.uniform(4.0, 6.5)
        radius = rng.uniform(0.022, 0.038) * (height / 5.0)
        lean = Vector((p.x, p.y, 0)) * 0.08 + Vector((rng.uniform(-0.04, 0.04), rng.uniform(-0.04, 0.04), 0))
        phase = rng.random()
        nodes = culm(b, rng, p, height, radius, lean, phase)
        stats["culms"] += 1
        for node in nodes:
            if node[2] > 0.3:
                for _ in range(1 if rng.random() < 0.6 else 2):
                    branchlet(b, rng, node, phase)
                    stats["branchlets"] += 1
    return stats


def material(ob, name, rough, double):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = rough
    attr = m.node_tree.nodes.new("ShaderNodeVertexColor")
    attr.layer_name = "Color"
    m.node_tree.links.new(attr.outputs["Color"], bsdf.inputs["Base Color"])
    m.use_backface_culling = not double
    ob.data.materials.append(m)


def main():
    opt = parse()
    os.makedirs(opt["out"], exist_ok=True)
    rng = random.Random(opt["seed"])
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bm = bmesh.new()
    b = Builder(bm)
    stats = clump(b, rng, opt["culms"])
    b.finish()
    bmesh.ops.recalc_face_normals(bm, faces=[f for f in bm.faces if f.material_index == 0])
    me = bpy.data.meshes.new(opt["name"])
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new(opt["name"], me)
    bpy.context.collection.objects.link(ob)
    ob.data.materials.append(surface.material("Culm"))
    material(ob, "Leaf", 0.6, True)
    surface.export_vertex_colors(me)
    ob.select_set(True)
    bpy.ops.export_scene.gltf(
        filepath=os.path.join(opt["out"], opt["name"] + ".glb"),
        export_format="GLB",
        use_selection=True,
        export_attributes=True,
        **surface.EXPORT,
    )
    stats["tris"] = sum(len(p.vertices) - 2 for p in me.polygons)
    stats["seed"] = opt["seed"]
    with open(os.path.join(opt["out"], opt["name"] + ".json"), "w") as f:
        json.dump(stats, f, indent=1)
    print("bamboo", opt["name"], stats)


main()
