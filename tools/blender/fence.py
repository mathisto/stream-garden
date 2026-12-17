"""Builds an original bamboo garden fence (yotsume-gaki style) and exports it as glTF.

Run headless:

    blender -b --factory-startup --python tools/blender/fence.py -- --out assets/models/fence

Output: <out>/bay.glb (one 1.8 m bay without its right-hand post), <out>/post.glb (a lone post
to close the run) and <out>/stats.json.

A yotsume-gaki is an open lattice: thick bamboo posts, thin uprights every 30 cm, and four
horizontal rails that alternate front and back of the uprights, tied at every crossing with
black palm-fiber twine. Each pole is a 10-sided tube with a slight bulge at every node, wrapped in
the shared culm texture (culm.py) and tinted per vertex: three dried-bamboo tones from
docs/research/2026-12-13-bamboo-materials.md (cured straw to weathering gray), a dark line at each
node, splash-darkened feet and pale fibrous cut ends. Origin at the
bay's left post, on the ground; Blender X runs along the fence and Z is up.
"""

import json
import math
import os
import sys

import bmesh
import bpy
from mathutils import Vector

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import culm as surface  # noqa: E402

BAY = 1.8
HEIGHT = 1.05
RAILS = [0.28, 0.52, 0.76, 0.98]
UPRIGHT_SPACING = 0.3
TONES = [(0.24, 0.2, 0.1), (0.2, 0.17, 0.085), (0.26, 0.24, 0.2)]  # linear: straw, cured, graying
CUT = (0.45, 0.38, 0.22)  # a cut end's pale fibrous ring
TWINE = (0.015, 0.014, 0.012)  # black shuro-nawa


def layers(bm):
    uv = bm.loops.layers.uv.get("UVMap") or bm.loops.layers.uv.new("UVMap")
    col = bm.loops.layers.float_color.get("Color") or bm.loops.layers.float_color.new("Color")
    return uv, col


def paint(bm, f, colors, uvs=None):
    uv, col = layers(bm)
    for i, loop in enumerate(f.loops):
        loop[col] = (*colors[i], 1.0)
        if uvs:
            loop[uv].uv = uvs[i]


def parse_out():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out = "assets/models/fence"
    if "--out" in argv:
        out = argv[argv.index("--out") + 1]
    return os.path.abspath(out)


def tube(bm, p0, p1, r, mat, node_every=0.32, segs=10, cap=True):
    """A bamboo pole from p0 to p1: rings along the axis, swelling 12% at each node."""
    p0, p1 = Vector(p0), Vector(p1)
    axis = p1 - p0
    length = axis.length
    d = axis.normalized()
    side = d.cross(Vector((0, 0, 1)) if abs(d.z) < 0.9 else Vector((1, 0, 0))).normalized()
    up = d.cross(side).normalized()
    stations = [0.0]
    t = node_every * 0.5
    while t < length - 0.02:
        for dt, bulge in ((-0.008, 1.0), (0.0, 1.12), (0.008, 1.0)):
            if 0.0 < t + dt < length:
                stations.append((t + dt, bulge))
        t += node_every
    rings = []
    tone = tuple(c / surface.MEAN for c in TONES[mat])
    for st in stations + [length]:
        s, bulge = (st, 1.0) if not isinstance(st, tuple) else st
        c = p0 + d * s
        ring = [bm.verts.new(c + (side * math.cos(2 * math.pi * k / segs) + up * math.sin(2 * math.pi * k / segs)) * r * bulge) for k in range(segs)]
        # Darker at the node line, and on the feet where rain splashes soil.
        shade = (0.6 if bulge > 1.0 else 1.0) * (0.7 + 0.3 * min(1.0, max(0.0, c.z / 0.2)))
        rings.append((s, ring, tuple(x * shade for x in tone)))
    for (s0, a, c0), (s1, b, c1) in zip(rings, rings[1:]):
        for k in range(segs):
            f = bm.faces.new((a[k], a[(k + 1) % segs], b[(k + 1) % segs], b[k]))
            f.material_index = 0
            f.smooth = True
            paint(bm, f, [c0, c0, c1, c1], [surface.uv(k, segs, s0), surface.uv(k + 1, segs, s0), surface.uv(k + 1, segs, s1), surface.uv(k, segs, s1)])
    if cap:
        for _, ring, _ in (rings[0], rings[-1]):
            f = bm.faces.new(ring)
            f.material_index = 0
            paint(bm, f, [tuple(x / surface.MEAN for x in CUT)] * len(ring))


def tie(bm, at, size=0.022):
    """A twine binding: a small dark cross-wrapped block at a crossing."""
    x, y, z = at
    h = size / 2
    for sx, sz in ((h, h * 0.45), (h * 0.45, h)):
        geom = bmesh.ops.create_cube(bm, size=1.0)
        for v in geom["verts"]:
            v.co = Vector((x + v.co.x * 2 * sx, y + v.co.y * 2 * (h * 1.6), z + v.co.z * 2 * sz))
        for f in {f for v in geom["verts"] for f in v.link_faces}:
            f.material_index = 1
            paint(bm, f, [(1.0, 1.0, 1.0)] * len(f.loops))


def materials(ob):
    ob.data.materials.append(surface.material("Bamboo"))
    m = bpy.data.materials.new("Twine")
    m.use_nodes = True
    m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*TWINE, 1)
    m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 0.9
    ob.data.materials.append(m)
    surface.export_vertex_colors(ob.data)


def post(bm, x):
    tube(bm, (x, 0, -0.1), (x, 0, HEIGHT + 0.12), 0.034, 1, node_every=0.36, segs=12)


def bay(bm):
    post(bm, 0.0)
    n = 0
    x = UPRIGHT_SPACING * 0.5
    while x < BAY - 0.05:
        tube(bm, (x, 0, -0.05), (x, 0, HEIGHT), 0.015, n % len(TONES))
        n += 1
        x += UPRIGHT_SPACING
    for i, z in enumerate(RAILS):
        y = 0.03 if i % 2 == 0 else -0.03
        tube(bm, (0.0, y, z), (BAY, y, z), 0.013, (i + 2) % len(TONES), node_every=0.4, segs=8)
        x = UPRIGHT_SPACING * 0.5
        while x < BAY - 0.05:
            tie(bm, (x, y * 0.5, z))
            x += UPRIGHT_SPACING
        tie(bm, (0.0, y * 0.6, z), 0.03)


def export(name, build, out):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bm = bmesh.new()
    build(bm)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    materials(ob)
    ob.select_set(True)
    bpy.ops.export_scene.gltf(filepath=os.path.join(out, name + ".glb"), export_format="GLB", use_selection=True, **surface.EXPORT)
    return sum(len(p.vertices) - 2 for p in me.polygons)


def main():
    out = parse_out()
    os.makedirs(out, exist_ok=True)
    stats = {"bay_tris": export("bay", bay, out), "post_tris": export("post", lambda bm: post(bm, 0.0), out), "bay_m": BAY}
    with open(os.path.join(out, "stats.json"), "w") as f:
        json.dump(stats, f, indent=1)
    print("fence", stats)


main()
