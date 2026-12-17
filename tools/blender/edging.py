"""Builds the dry garden's edge: weathered cedar boards set on edge, and the stakes that hold
them, and exports each piece as glTF.

Run headless:

    blender -b --factory-startup --python tools/blender/edging.py -- --out assets/models/edging \
            [--views ref]

Output: <out>/board_<n>.glb for each of BOARDS, <out>/stake.glb and <out>/stats.json;
<out>/review/<view>.png for each view asked for. The baked maps also go to .scratch/bake/edging/.

Temple gardens mostly let the gravel meet a wall, a veranda or moss with no edge at all; a board
on edge is a later, garden-made adaptation, so it stays low, thin and a little irregular
(docs/research/2026-12-15-garden-edge.md). Each board is sugi, 30 mm thick, standing 40 mm
proud of the gravel and sunk 90 mm, with its top arrises worn round, a few chips out of them, a
slight bow along its length and a top that is never quite straight. The wood is the azumaya's
bench timber (`japanese_cedar_planks`, retinted to weathered sugi), each board a slightly
different gray, silvered on top, darker and damp below the gravel line, grit drifted against
its foot, darker at the end grain, and moss and algae creeping up the outer face from the ground.

Origin at the middle of the board's length on the gravel line, Blender Z up, the outer face
toward +Y (glTF -Z). The game cuts the runs into boards, stretches each a little to fit, and
offsets and tilts them by a few millimeters.
"""

import json
import math
import os
import random
import sys

import bmesh
import bpy
from mathutils import Vector, noise

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from bake import ROOT, TEX, Nodes, bake, bake_uvs, finalize, mean_lum, setup_cycles, tint  # noqa: E402
from stone import MOSS_BASE, MOSS_TIP  # noqa: E402

PLANKS = "japanese_cedar_planks"
# The plank scan is 1.13 m square, boards about 8 cm wide (azumaya.py measured the clean ones).
PLANKS_M = 1.13
SCAN_BOARDS = [225 / 2048, 371 / 2048, 517 / 2048, 661 / 2048, 1398 / 2048, 1549 / 2048, 1694 / 2048, 1836 / 2048]
BOARD_HALF = 0.032

THICK = 0.03  # m
PROUD = 0.04  # top above the gravel line
DEPTH = 0.09  # sunk below it
ROUND = 0.0035  # radius the weather has worn the top arrises to
STEP = 0.025  # stations along a board
# Each board: (length m, tint on the weathered gray, how gray it has gone). One board of each;
# the game picks among them.
BOARDS = [
    (1.6, (1.0, 1.0, 1.0), 0.6),
    (1.9, (1.06, 1.02, 0.97), 0.45),
    (1.3, (0.94, 0.95, 0.97), 0.75),
    (2.2, (1.03, 0.99, 0.94), 0.5),
    (1.5, (0.98, 1.0, 1.02), 0.7),
    (1.75, (1.08, 1.03, 0.96), 0.4),
    (1.4, (0.92, 0.93, 0.95), 0.8),
    (2.0, (1.0, 0.98, 0.95), 0.55),
]
STAKE = (0.034, 0.2, 0.012)  # side, depth below the gravel line, height above a board's top

# Linear colors.
SUGI = (0.20, 0.17, 0.14)  # weathered cedar board (azumaya.py)
SILVER = (0.21, 0.2, 0.185)  # the gray old sugi goes in the sun
DAMP = (0.07, 0.055, 0.042)  # below the gravel line, wet and dirty
SOIL = (0.085, 0.07, 0.055)
GRIT = (0.32, 0.3, 0.27)  # gravel dust
ALGAE = (0.05, 0.075, 0.028)
RES = 1024
STAKE_RES = 256


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out, views = "assets/models/edging", []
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


def scan(t, kind, color=True):
    img = bpy.data.images.load(os.path.join(TEX, PLANKS, f"{PLANKS}_{kind}_2k.jpg"), check_existing=True)
    img.colorspace_settings.name = "sRGB" if color else "Non-Color"
    m = t.new("ShaderNodeMapping")
    t.feed(m.inputs["Vector"], t.uv)
    m.inputs["Scale"].default_value = (1 / PLANKS_M, 1 / PLANKS_M, 1.0)
    nd = t.new("ShaderNodeTexImage", image=img)
    t.feed(nd.inputs["Vector"], m.outputs[0])
    return nd.outputs["Color"]


def profile(top, half, chip_in, chip_out):
    """The board's cross-section at one station, as (y, z) points from the inner foot round to the
    outer foot. `chip_in`/`chip_out` are how deep a chip has bitten into that top arris."""
    r = ROUND
    pts = [(-half, -DEPTH)]
    for side, chip in ((-1, chip_in), (1, chip_out)):
        rr = r + chip * 1.6
        arc = [(side * half, top - rr - chip * 0.4), (side * (half - 0.29 * rr), top - 0.29 * rr - chip * 0.6), (side * (half - rr), top - chip * 0.5)]
        pts += arc if side < 0 else arc[::-1]
    pts.append((half, -DEPTH))
    return pts


def board_mesh(name, length, seed):
    rng = random.Random(seed)
    n = max(2, round(length / STEP)) + 1
    xs = [-length / 2 + length * i / (n - 1) for i in range(n)]
    # Chips: a few bites out of the top arrises, on either face.
    chips = [(rng.uniform(-length / 2 + 0.05, length / 2 - 0.05), rng.uniform(0.012, 0.035), rng.uniform(0.0012, 0.003), rng.choice((-1, 1))) for _ in range(rng.randint(2, 5))]
    bow = rng.uniform(-0.004, 0.004)
    off = Vector((rng.uniform(0, 50), rng.uniform(0, 50), seed * 3.1))

    def chip_at(x, side):
        d = 0.0
        for cx, w, depth, s in chips:
            if s == side:
                f = max(0.0, 1.0 - abs(x - cx) / w)
                d = max(d, depth * (f * f * (3 - 2 * f)))
        return d

    bm = bmesh.new()
    uv = bm.loops.layers.uv.new("grain")
    rings = []
    for x in xs:
        top = PROUD + 0.0009 * noise.noise(off + Vector((x * 9.0, 0, 0))) + 0.0005 * noise.noise(off + Vector((x * 40.0, 3.0, 0)))
        half = THICK / 2 * (1.0 + 0.03 * noise.noise(off + Vector((x * 5.0, 7.0, 0))))
        y0 = bow * math.sin(math.pi * (x / length + 0.5)) + 0.0006 * noise.noise(off + Vector((x * 6.0, 11.0, 0)))
        pts = profile(top, half, chip_at(x, -1), chip_at(x, 1))
        rings.append([bm.verts.new((x, y0 + y, z)) for y, z in pts])
    m = len(rings[0])
    col = rng.choice(SCAN_BOARDS) * PLANKS_M
    along = rng.uniform(0.0, PLANKS_M)
    kz = min(1.0, BOARD_HALF / ((PROUD + DEPTH) / 2))
    for i in range(n - 1):
        for j in range(m):
            a, b = rings[i][j], rings[i][(j + 1) % m]
            c, d = rings[i + 1][(j + 1) % m], rings[i + 1][j]
            f = bm.faces.new((a, d, c, b))
            f.normal_update()
            for lp in f.loops:
                p = lp.vert.co
                across = p.z * kz if abs(f.normal.y) > abs(f.normal.z) else p.y * 1.0
                lp[uv].uv = (col + across, along + p.x)
    for ring, sign in ((rings[0], -1), (rings[-1], 1)):
        f = bm.faces.new(ring if sign > 0 else ring[::-1])
        for lp in f.loops:
            p = lp.vert.co
            lp[uv].uv = (col + p.y * 0.5 + 0.3 * sign, along + p.z)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return finish_mesh(name, bm)


def stake_mesh(name, seed):
    rng = random.Random(seed)
    side, depth, above = STAKE
    top = PROUD + above
    bm = bmesh.new()
    uv = bm.loops.layers.uv.new("grain")
    s = side / 2
    # A square post, its top cut to a low pyramid, the corners worn.
    zs = [-depth, -0.02, 0.0, top - 0.008]
    rings = [[bm.verts.new((x, y, z)) for x, y in ((-s, -s), (s, -s), (s, s), (-s, s))] for z in zs]
    peak = bm.verts.new((rng.uniform(-0.003, 0.003), rng.uniform(-0.003, 0.003), top))
    for i in range(len(rings) - 1):
        for j in range(4):
            bm.faces.new((rings[i][j], rings[i][(j + 1) % 4], rings[i + 1][(j + 1) % 4], rings[i + 1][j]))
    for j in range(4):
        bm.faces.new((rings[-1][j], rings[-1][(j + 1) % 4], peak))
    bm.faces.new(rings[0][::-1])
    bmesh.ops.bevel(bm, geom=[e for e in bm.edges if abs(e.verts[0].co.z - e.verts[1].co.z) > 0.01 and e.verts[0].co.z > -0.05 or e.verts[0] is peak or e.verts[1] is peak], offset=0.002, segments=2, affect="EDGES")
    col = rng.choice(SCAN_BOARDS) * PLANKS_M
    for f in bm.faces:
        f.normal_update()
        ax = max(range(3), key=lambda i: abs(f.normal[i]))
        for lp in f.loops:
            p = lp.vert.co
            across = p.x if ax == 1 else p.y
            lp[uv].uv = (col + across, 0.4 + p.z)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    return finish_mesh(name, bm)


def finish_mesh(name, bm):
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    try:
        me.set_sharp_from_angle(angle=math.radians(50))
    except AttributeError:
        pass
    for poly in me.polygons:
        poly.use_smooth = True
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    return ob


def wood_material(m, tint_k, gray, stake=False):
    t = Nodes(m)
    sep = t.new("ShaderNodeSeparateXYZ")
    t.feed(sep.inputs[0], t.normal)
    nx, ny = sep.outputs["X"], sep.outputs["Y"]
    lum = t.bw(scan(t, "diff"))
    mean = mean_lum(PLANKS)
    # More grain contrast than the benches: at a board's height above the gravel the eye is close.
    lum = t.lin(lum, 1.25, -0.25 * mean)
    base = tuple(c * k for c, k in zip(SUGI, tint_k))
    color = tint(t, lum, base, mean)
    # Silvered where the sun and rain reach: the top, and the face high up; patchy.
    up = t.smooth(t.nz, 0.4, 0.85)
    high = t.smooth(t.pz, 0.0, PROUD)
    patch = t.lin(t.noise(14.0, 3.0, stretch=(0.3, 1.0, 1.0)), 0.5, 0.5)
    silver = t.mul(t.add(t.mul(up, 0.6), t.mul(high, 0.25), clamp=True), t.mul(patch, gray))
    color = t.mix(silver, color, tint(t, lum, SILVER, mean))
    # Worn arrises: the grain polished pale where hands and rakes have rubbed.
    color = t.mix(t.mul(t.edge(0.004), 0.35), color, tint(t, lum, (0.3, 0.28, 0.25), mean))
    # End grain soaks up water and darkens; a few checks open in it.
    ends = t.smooth(t.math("ABSOLUTE", nx), 0.6, 0.85)
    color = t.mix(t.mul(ends, 0.55), color, (0.03, 0.025, 0.02))
    # Below the gravel line: damp and dirty, with soil in the grain.
    below = t.smooth(t.pz, 0.004, -0.012)
    dirt = t.lin(t.noise(60.0, 3.0), 0.5, 0.6)
    color = t.mix(below, color, t.scale(tint(t, lum, DAMP, mean), dirt))
    # Grit drifted against the foot: gravel dust on the inner face, soil and dust on the outer.
    band = t.mul(t.smooth(t.pz, -0.002, 0.004), t.smooth(t.pz, 0.016, 0.004))
    specks = t.smooth(t.noise(260.0, 2.0), 0.55, 0.7)
    inner = t.smooth(ny, -0.3, -0.7)
    outer = t.smooth(ny, 0.3, 0.7)
    color = t.mix(t.mul(t.mul(band, inner), t.lin(specks, 0.6, 0.35)), color, GRIT)
    color = t.mix(t.mul(t.mul(band, outer), t.lin(specks, 0.4, 0.4)), color, SOIL)
    # Algae and moss up the outer face from the ground, in patches; the top stays bare.
    rise = t.lin(t.noise(5.0, 3.0), 0.03, -0.006)  # how far up it has crept here
    film = t.mul(outer, t.smooth(t.math("SUBTRACT", t.pz, rise), 0.01, -0.004))
    color = t.mix(t.mul(film, 0.5), color, tint(t, lum, ALGAE, mean))
    clumps = t.mul(t.smooth(t.noise(38.0, 5.0), 0.56, 0.68), t.smooth(t.noise(7.0, 2.0), 0.4, 0.6))
    moss = t.mul(t.mul(outer, clumps), t.smooth(t.math("SUBTRACT", t.pz, t.lin(rise, 0.6)), 0.008, -0.006))
    if stake:
        moss = t.mul(moss, 0.6)
    fur = t.noise(320.0, 2.0)
    # Shaded moss on a north-facing board foot: darker than the stones' sunlit cushions.
    moss_dark = tuple(c * 0.55 for c in MOSS_BASE)
    moss_tip = tuple(c * 0.6 for c in MOSS_TIP)
    color = t.mix(moss, color, t.mix(fur, moss_dark, moss_tip))
    disp = t.bw(scan(t, "disp", color=False))
    rough = t.math("MULTIPLY_ADD", disp, -0.08, 0.92)
    rough = t.mixf(below, rough, 0.82)
    rough = t.mixf(moss, rough, 0.96)
    normal = t.normal_map(scan(t, "nor_gl", color=False), 0.8)
    # The soft earlywood weathers away first and the grain stands up.
    normal = t.bump(disp, 0.7, 0.004, normal)
    normal = t.bump(t.mul(fur, moss), 0.6, 0.003, normal)
    normal = t.bump(t.mul(specks, band), 0.3, 0.001, normal)
    t.finish(color, rough, 0.0, normal)
    return t


def export(ob, path):
    for o in bpy.data.objects:
        o.select_set(o == ob)
    bpy.ops.export_scene.gltf(
        filepath=path,
        export_format="GLB",
        use_selection=True,
        export_tangents=True,
        export_vertex_color="NONE",
        export_image_format="JPEG",
        export_image_quality=90,
    )


def main():
    out, views = parse_args()
    out = os.path.abspath(out)
    os.makedirs(out, exist_ok=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    review = os.path.join(ROOT, ".scratch", "bake", "edging")
    os.makedirs(review, exist_ok=True)
    setup_cycles()
    obs, stats = [], {"thick": THICK, "proud": PROUD, "depth": DEPTH, "stake": STAKE[0], "boards": [], "tris": {}}
    for i, (length, k, gray) in enumerate(BOARDS):
        name = f"Board{i}"
        ob = board_mesh(name, length, 100 + i)
        m = bpy.data.materials.new(name + "Nodes")
        t = wood_material(m, k, gray)
        ob.data.materials.append(m)
        bake_uvs(ob, smart=True, source="grain")
        images = bake(ob, t, f"board{i}", RES, ("color", "rough", "normal"), review)
        finalize(ob, f"EdgeBoard{i}", images)
        obs.append(ob)
        stats["boards"].append(length)
    ob = stake_mesh("Stake", 200)
    m = bpy.data.materials.new("StakeNodes")
    t = wood_material(m, (0.95, 0.94, 0.93), 0.7, stake=True)
    ob.data.materials.append(m)
    bake_uvs(ob, smart=True, source="grain")
    images = bake(ob, t, "stake", STAKE_RES, ("color", "rough", "normal"), review)
    finalize(ob, "EdgeStake", images)
    obs.append(ob)
    for i, ob in enumerate(obs):
        export(ob, os.path.join(out, f"board_{i}.glb" if i < len(BOARDS) else "stake.glb"))
        stats["tris"][ob.name] = sum(len(p.vertices) - 2 for p in ob.data.polygons)
    with open(os.path.join(out, "stats.json"), "w") as f:
        json.dump(stats, f, indent=1)
    if views:
        render_views(out, obs, views)
    print("EDGING_STATS", json.dumps(stats))


def flat_material(name, color):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*color, 1)
    m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 0.95
    return m


def render_views(out, obs, views):
    """Lays the pieces out as a garden corner on a gravel-colored plane and renders it."""
    scene = bpy.context.scene
    try:
        scene.render.engine = "BLENDER_EEVEE_NEXT"
    except TypeError:
        scene.render.engine = "BLENDER_EEVEE"
    scene.render.resolution_x, scene.render.resolution_y = 1400, 900
    world = bpy.data.worlds.new("Sky")
    scene.world = world
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.42, 0.6, 0.92, 1)
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.6
    sun = bpy.data.objects.new("Sun", bpy.data.lights.new("Sun", "SUN"))
    sun.data.energy = 4.0
    sun.rotation_euler = (math.radians(55), 0, math.radians(-40))
    bpy.context.collection.objects.link(sun)
    # A row of boards along x, a second run along y butting the first, a stake at each joint.
    x = 0.0
    for i in range(3):
        ob = obs[i]
        ln = BOARDS[i][0]
        ob.location = (x + ln / 2, 0.0, 0.0)
        x += ln + 0.003
    ob = obs[3]
    ob.rotation_euler = (0, 0, math.radians(90))
    ob.location = (-THICK / 2, -BOARDS[3][0] / 2 - THICK / 2, 0.0)
    stake = obs[-1]
    stake.location = (BOARDS[0][0] + 0.0015, THICK / 2 + STAKE[0] / 2 + 0.001, 0.0)
    for z, size, c in ((0.0, 12, (0.4, 0.39, 0.36)),):
        bpy.ops.mesh.primitive_plane_add(size=size, location=(0, -size / 2, z))
        bpy.context.object.data.materials.append(flat_material("Gravel", c))
    bpy.ops.mesh.primitive_plane_add(size=12, location=(0, 6.0 + THICK / 2, -0.025))
    bpy.context.object.data.materials.append(flat_material("Grass", (0.05, 0.1, 0.025)))
    cam = bpy.data.objects.new("Cam", bpy.data.cameras.new("Cam"))
    bpy.context.collection.objects.link(cam)
    scene.camera = cam
    os.makedirs(os.path.join(out, "review"), exist_ok=True)
    shots = {
        "ref": ((1.6, -1.5, 0.9), (1.2, 0.0, 0.0), 35),
        "close": ((1.35, -0.32, 0.16), (1.6, 0.0, 0.01), 40),
        "outer": ((1.3, 0.45, 0.14), (1.6, 0.0, 0.0), 40),
        "corner": ((0.35, -0.5, 0.3), (0.0, -0.05, 0.0), 40),
    }
    for v in views:
        eye, target, lens = shots.get(v, shots["ref"])
        cam.location = Vector(eye)
        cam.rotation_euler = (Vector(target) - cam.location).to_track_quat("-Z", "Y").to_euler()
        cam.data.lens = lens
        scene.render.filepath = os.path.join(out, "review", v + ".png")
        bpy.ops.render.render(write_still=True)


main()
