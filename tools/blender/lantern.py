"""Builds an original stone garden lantern (kasuga-doro style) and exports it as glTF.

Run headless:

    blender -b --factory-startup --python tools/blender/lantern.py -- --out assets/models/lantern \
            [--views ref] [--blend]

Output: <out>/lantern.glb and <out>/stats.json; <out>/review/<view>.png for each view asked for.

With --style yukimi it builds a snow-viewing lantern (yukimi-doro) instead, the kind set at a
pond's edge, about 0.91 m tall and 1.04 m across the roof's corners. Output <out>/yukimi.glb,
two meshes: the stone ("LanternGranite") and its moss ("Moss", its own 1024 px atlas, its color
a PNG with alpha and the material alpha-masked, so the cushions' margins fray; `alpha_png`);
stats.json counts the moss's triangles in "tris" and again in "moss_tris".
Bottom to top: three legs of squarish, tapering section with rounded arrises, bowing out from
under the middle stone and landing upright on flared pads 0.39 m out at 30, 150 and 270 deg
(src/pond.rs checks those feet); the middle stone (chudai), a hexagonal slab chamfered below
and washed above; the firebox (hibukuro), whose sill top is the floor at 0.34 m (the game's
candle stands there), with six corner posts, a top frame, four open sides and two closed ones
pierced by a round sun and a crescent moon; the roof (kasa), broad and low, sweeping from a
round boss between six rounded hip ridges down to a thin rim, its corners curling up into a
small roll (warabi-de); underneath (kasa ura) a hexagonal seat on the firebox and a broader
step round it, a nearly flat soffit with a low rib under each hip, a drip groove near the edge
and the edge's lip hanging below it; and a lotus seat (ukebana): a cup carrying two rows of
eight carved petals, the inner row set between the outer, each with a raised margin and a
center rib, holding the onion-shaped jewel (hoju). The hexagonal parts have their
corners at 0, 60, ... deg and the legs stand under the middle of three faces; the closed sides
face 30 and 210 deg, as on the model this replaced, so the game's views see the same openings.
The arrises are rounded in the geometry and shaded with face-area weighted
normals, and every point is nudged by a millimeter or so of noise so nothing is machine-true.
Its granite also gets bush-hammered faces with smooth margins, chipped arrises, a faint soot
stain above the openings, lichen colonies (stone.py's `rosettes`) where the stone is exposed,
a damp underside to the roof with algae, a faint gray-green film (`sabi`) on the faces that look
up, so it reads old from across the garden, and no moss or lichen inside the firebox. The moss
is geometry (`grow_moss`): a few large clumps of small domed cushions, 3 to 20 mm proud, round
the roof's boss, down its slopes beside the hips, on the middle stone's top and at the feet,
more on the shaded +Y side, with trails and satellites thinning away from them and tiny bits
scattered; each cushion's margin thins to a frayed skirt over a halo of moss film baked into
the granite. Review views: ref,
near, side, top, low (from the ground, under the roof), fire (close on the firebox), lotus
(close on the jewel and its seat), moss (close on the roof's top), under (looking up at the
roof's underside) and mid (the middle stone).

Bottom to top, the parts of a kasuga-style lantern: a hexagonal base, a round pole with a band
at its middle, a flared platform, the firebox (six corner posts, two closed sides with a sun
and a moon window, four open), a hexagonal roof with upturned corners, and a flame-shaped
jewel on top. Origin at the base center, Blender Z up, about 1.35 m tall.

The stone is weathered granite from stone.py, baked by Cycles into one atlas (color, roughness,
normal): a gray granite scan with crystals, rain streaks, lichen, moss on the top faces and at
the foot, and soot inside the firebox. The baked maps also land in .scratch/bake/<name>/ (the
yukimi's moss atlas as moss_*.png beside them).
"""

import json
import math
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector, noise

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from bake import ROOT, bake_uvs, setup_cycles  # noqa: E402
from stone import bake_moss, bake_stone  # noqa: E402

BAKE = 2048  # atlas size, px: about 1.5 mm a pixel on the kasuga lantern
MOSS_BAKE = 1024  # the yukimi's moss atlas, px
# The firebox, (bottom, top, inner radius) in meters, recorded by the builder for the soot.
FIREBOX = []
# "kasuga" (the default) or "yukimi"; set by --style.
STYLE = ["kasuga"]
# Review cameras, by name: (location, target, lens mm). Unknown names get "ref".
VIEWS = {
    "ref": ((1.9, -2.6, 1.1), (0, 0, 0.68), 50),
    "near": ((1.0, -1.35, 0.8), (0, 0, 0.45), 50),
    "side": ((2.6, 0.0, 0.45), (0, 0, 0.45), 50),
    "top": ((0.7, -0.95, 2.2), (0, 0, 0.5), 50),
    "low": ((1.1, -1.4, 0.12), (0, 0, 0.42), 45),
    "fire": ((0.42, -0.58, 0.6), (0, 0, 0.43), 40),
    "lotus": ((0.36, -0.5, 0.98), (0, 0, 0.78), 70),
    "moss": ((0.12, -0.42, 1.02), (0.0, 0.1, 0.73), 45),
    "under": ((0.5, -0.7, 0.3), (0, 0, 0.62), 35),
    "mid": ((0.42, -0.55, 0.48), (0, 0, 0.27), 45),
}


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out, views, blend = "assets/models/lantern", [], False
    it = iter(argv)
    for a in it:
        if a == "--out":
            out = next(it)
        elif a == "--style":
            STYLE[0] = next(it)
        elif a == "--views":
            views = []
            for v in it:
                if v.startswith("--"):
                    break
                views.append(v)
        elif a == "--blend":
            blend = True
    return os.path.abspath(out), views, blend


def lathe(bm, profile, segments, z0=0.0, corner_lift=0.0):
    """Revolves (r, z) points about Z. With corner_lift, every other vertex of each ring rises by
    that much times how far out the ring is, which turns a 12-sided roof into six upturned eaves."""
    rings = []
    rmax = max(r for r, _ in profile) or 1.0
    for r, z in profile:
        ring = []
        for k in range(segments):
            a = 2 * math.pi * k / segments
            lift = corner_lift * (r / rmax) ** 4 if k % 2 == 0 else 0.0
            rr = r * (1.0 if k % 2 == 0 or not corner_lift else math.cos(math.pi / segments * 2))
            ring.append(bm.verts.new((rr * math.cos(a), rr * math.sin(a), z0 + z + lift)))
        rings.append(ring)
    for a, b in zip(rings, rings[1:]):
        for k in range(segments):
            bm.faces.new((a[k], a[(k + 1) % segments], b[(k + 1) % segments], b[k]))
    # Close the ends that sit on the axis or need a cap.
    for ring, flip in ((rings[0], True), (rings[-1], False)):
        if profile[0 if flip else -1][0] > 1e-4:
            bm.faces.new(ring[::-1] if flip else ring)
    return rings


def prism(bm, radius, z0, height, sides=6, rot=0.0):
    m = Matrix.Translation((0, 0, z0 + height / 2)) @ Matrix.Rotation(rot, 4, "Z")
    bmesh.ops.create_cone(bm, cap_ends=True, segments=sides, radius1=radius, radius2=radius, depth=height, matrix=m)


def box(bm, center, size, yaw=0.0):
    m = Matrix.Translation(Vector(center)) @ Matrix.Rotation(yaw, 4, "Z") @ Matrix.Diagonal((*size, 1.0))
    bmesh.ops.create_cube(bm, size=1.0, matrix=m)


def build(bm):
    z = 0.0
    # Base: a hexagon, then a softer lotus tier.
    prism(bm, 0.3, z, 0.12)
    z += 0.12
    lathe(bm, [(0.26, 0.0), (0.25, 0.03), (0.2, 0.06), (0.1, 0.07)], 12, z)
    z += 0.06
    # Pole with a band halfway.
    pole = 0.48
    lathe(bm, [(0.085, 0.0), (0.075, pole * 0.45), (0.095, pole * 0.47), (0.095, pole * 0.53), (0.075, pole * 0.55), (0.08, pole)], 16, z)
    z += pole
    # Platform: flares out, then a slab.
    lathe(bm, [(0.08, 0.0), (0.16, 0.04), (0.25, 0.08)], 12, z)
    z += 0.08
    prism(bm, 0.27, z, 0.05)
    z += 0.05
    # Firebox: six corner posts, frames top and bottom, two closed sides.
    fb_h, fb_r = 0.27, 0.19
    FIREBOX[:] = [z, z + fb_h, fb_r]
    for k in range(6):
        a = 2 * math.pi * k / 6
        box(bm, (fb_r * math.cos(a), fb_r * math.sin(a), z + fb_h / 2), (0.05, 0.05, fb_h), a)
    prism(bm, fb_r + 0.02, z, 0.035)
    prism(bm, fb_r + 0.02, z + fb_h - 0.035, 0.035)
    for k in (1, 4):
        # A closed side, set between two posts; the window holes are faked by a dark inset below.
        a = 2 * math.pi * (k + 0.5) / 6
        d = fb_r * math.cos(math.pi / 6)
        box(bm, (d * math.cos(a), d * math.sin(a), z + fb_h / 2), (0.035, fb_r * 0.95, fb_h - 0.06), a)
    z += fb_h
    # Roof: twelve-sided with the six corners lifted, concave like a temple roof.
    lathe(
        bm,
        [(0.0, 0.0), (0.36, 0.0), (0.4, 0.035), (0.33, 0.07), (0.22, 0.12), (0.12, 0.17), (0.06, 0.2), (0.0, 0.21)],
        12,
        z,
        corner_lift=0.05,
    )
    z += 0.21
    # Jewel: a small cup and the flame-shaped hoju.
    lathe(bm, [(0.0, 0.0), (0.05, 0.0), (0.075, 0.03), (0.06, 0.045), (0.0, 0.05)], 12, z)
    z += 0.045
    lathe(bm, [(0.0, 0.0), (0.055, 0.01), (0.07, 0.05), (0.06, 0.09), (0.03, 0.13), (0.008, 0.16), (0.0, 0.165)], 12, z)
    return z + 0.165


# The snow-viewing lantern (yukimi-doro). Every hexagonal part has its corners at 60k degrees,
# as the old model's firebox did, so the game's close views still look through an opening at
# the candle; the legs (30, 150, 270 deg) stand under the middle of three faces.
HEX_ROT = 0.0
FOOT_R = 0.39  # the feet's centers from the axis, m (src/pond.rs checks they clear the stones)
FLOOR_Z = 0.34  # the firebox floor, where the game stands its candle (YUKIMI_FLOOR_Y)
LEVELS = {}  # heights the moss needs, recorded by build_yukimi: the firebox's head, the roof's boss


def ss(e0, e1, x):
    """Smoothstep from e0 to e1."""
    t = min(max((x - e0) / (e1 - e0), 0.0), 1.0)
    return t * t * (3 - 2 * t)


def surface(bm, rings, start=None, end=None):
    """Quads between consecutive rings (closed loops of 3D points, all the same length).
    `start` and `end` close the first and last ring: an apex point to fan to, or "cap" for a
    flat n-gon."""
    vs = [[bm.verts.new(p) for p in ring] for ring in rings]
    n = len(vs[0])
    for a, b in zip(vs, vs[1:]):
        for k in range(n):
            bm.faces.new((a[k], a[(k + 1) % n], b[(k + 1) % n], b[k]))
    for ring, apex, flip in ((vs[0], start, True), (vs[-1], end, False)):
        if apex is None:
            continue
        if apex == "cap":
            bm.faces.new(ring[::-1] if flip else ring)
            continue
        c = bm.verts.new(apex)
        for k in range(n):
            f = (ring[k], ring[(k + 1) % n], c)
            bm.faces.new(f[::-1] if flip else f)


def revolve(bm, profile, segments, shape=None):
    """Turns (r, z) points about Z, closing both ends: at an axis point with a cone of
    triangles, otherwise with a flat fan. `shape(i, angle)` -> (radius scale, z offset) carves
    ring i, as for lotus petals."""
    ends = []
    for idx in (0, -1):
        r, z = profile[idx]
        ends.append((0.0, 0.0, z))
    body = [p for p in profile if p[0] > 1e-5]
    rings = []
    for i, (r, z) in enumerate(body):
        ring = []
        for k in range(segments):
            a = 2 * math.pi * k / segments
            sc, dz = shape(i, a) if shape else (1.0, 0.0)
            ring.append((r * sc * math.cos(a), r * sc * math.sin(a), z + dz))
        rings.append(ring)
    surface(bm, rings, ends[0], ends[1])


def rounded_hex(apothem, rr, steps=2):
    """A hexagon's outline in plan, corners at HEX_ROT + k*60 deg, its vertical arrises rounded
    to radius rr with `steps` facets each: 6 * (steps + 1) points, counterclockwise."""
    pts = []
    for k in range(6):
        ca = HEX_ROT + k * math.pi / 3
        c = (apothem - rr) / math.cos(math.pi / 6)
        for j in range(steps + 1):
            a = ca - math.pi / 6 + math.pi / 3 * j / steps
            pts.append((c * math.cos(ca) + rr * math.cos(a), c * math.sin(ca) + rr * math.sin(a)))
    return pts


def hex_stack(bm, profile, rr=0.01, steps=2, top=True):
    """A hexagonal stone dressed to a profile: (apothem, z) points from the bottom up, each a
    rounded hexagon; the chamfers and washes live in the profile. `top=False` leaves the top
    open where another stone covers it."""
    rings = [[(x, y, z) for x, y in rounded_hex(a, rr, steps)] for a, z in profile]
    surface(bm, rings, (0.0, 0.0, profile[0][1]), (0.0, 0.0, profile[-1][1]) if top else None)


def round_corners(poly, cuts):
    """Rounds each corner of a 2D polygon whose cut is nonzero: the corner gives way to three
    points, `cut` meters back along both edges and between."""
    out = []
    n = len(poly)
    for i, v in enumerate(poly):
        c = cuts[i]
        if not c:
            out.append(v)
            continue
        p = v + (poly[i - 1] - v).normalized() * c
        q = v + (poly[(i + 1) % n] - v).normalized() * c
        out += [p, (p + v * 2 + q) / 4, q]
    return out


def yukimi_leg(bm, a):
    """One leg: a squarish stone section, tapering and rounded at its arrises, leaving the
    middle stone's underside, bowing out and down, and flaring into a pad at the ground."""
    out = Vector((math.cos(a), math.sin(a), 0.0))
    side = Vector((-math.sin(a), math.cos(a), 0.0))
    # The centerline in (radius, height): a cubic Bezier from inside the middle stone to the
    # ankle, leaving at about 35 degrees below level and landing upright on the pad.
    ctrl = [(0.09, 0.225), (0.23, 0.145), (FOOT_R, 0.15), (FOOT_R, 0.058)]

    def at(t):
        u = 1 - t
        w = (u ** 3, 3 * u * u * t, 3 * u * t * t, t ** 3)
        r = sum(wi * c[0] for wi, c in zip(w, ctrl))
        z = sum(wi * c[1] for wi, c in zip(w, ctrl))
        return out * r + Vector((0, 0, z))

    def section(center, u_ax, v_ax, hu, hv, rr):
        pts = []
        for q, (su, sv) in enumerate(((1, 1), (-1, 1), (-1, -1), (1, -1))):
            cu, cv = su * (hu - rr), sv * (hv - rr)
            for j in range(3):
                ang = math.pi / 2 * (q + j / 2)
                pts.append(center + u_ax * (cu + rr * math.cos(ang)) + v_ax * (cv + rr * math.sin(ang)))
        return [tuple(p) for p in pts]

    rings = []
    n = 13
    for i in range(n):
        t = i / (n - 1)
        p = at(t)
        d = (at(min(t + 0.01, 1)) - at(max(t - 0.01, 0))).normalized()
        nrm = d.cross(side).normalized()
        # Tapering from the body to the ankle, a little fuller at the knee.
        hu = 0.031 - 0.004 * t + 0.002 * math.sin(math.pi * t)
        rings.append(section(p, side, nrm, hu, hu * 1.12, 0.008))
    # The pad: level sections flaring to the ground; the game sinks the lantern 2 cm.
    for z, h, rr in ((0.045, 0.0275, 0.008), (0.032, 0.029, 0.008), (0.022, 0.033, 0.009), (0.012, 0.039, 0.011), (0.003, 0.041, 0.011), (0.0, 0.039, 0.01)):
        rings.append(section(out * FOOT_R + Vector((0, 0, z)), side, out, h, h * 1.08, rr))
    top = at(0.0)
    surface(bm, rings, tuple(top), (out.x * FOOT_R, out.y * FOOT_R, 0.0))


def firebox_post(bm, k, apothem, wall, jamb, z0, z1):
    """Corner post k of the firebox: a stub of the hexagonal wall `wall` thick reaching `jamb`
    along each face from the corner, its outer arris rounded and its jambs eased."""
    rc = apothem / math.cos(math.pi / 6)
    ca = HEX_ROT + k * math.pi / 3

    def corner(ang):
        return Vector((rc * math.cos(ang), rc * math.sin(ang)))

    c, cn, cp = corner(ca), corner(ca + math.pi / 3), corner(ca - math.pi / 3)
    n1 = Vector((math.cos(ca + math.pi / 6), math.sin(ca + math.pi / 6)))
    n2 = Vector((math.cos(ca - math.pi / 6), math.sin(ca - math.pi / 6)))
    p1, p2 = c + (cn - c).normalized() * jamb, c + (cp - c).normalized() * jamb
    ci = c - Vector((math.cos(ca), math.sin(ca))) * (wall / math.cos(math.pi / 6))
    poly = round_corners([p2, c, p1, p1 - n1 * wall, ci, p2 - n2 * wall], [0.004, 0.011, 0.004, 0.003, 0, 0.003])
    surface(bm, [[(p.x, p.y, z) for p in poly] for z in (z0, z1)], "cap", "cap")


def scratch_object(name, bm):
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    return ob


def bar(name, center, yaw, size):
    bm = bmesh.new()
    box(bm, center, size, yaw)
    return scratch_object(name, bm)


def disc(name, center, yaw, radius, depth=0.2):
    """A cylinder lying along the direction `yaw` in plan, to cut a round window."""
    bm = bmesh.new()
    m = Matrix.Translation(Vector(center)) @ Matrix.Rotation(yaw, 4, "Z") @ Matrix.Rotation(math.pi / 2, 4, "Y")
    bmesh.ops.create_cone(bm, cap_ends=True, segments=40, radius1=radius, radius2=radius, depth=depth, matrix=m)
    return scratch_object(name, bm)


def boolean(ob, cutter):
    mod = ob.modifiers.new("cut", "BOOLEAN")
    mod.operation, mod.object, mod.solver = "DIFFERENCE", cutter, "EXACT"


def closed_side(k, apothem, wall, jamb, z0, z1, window):
    """Closed side k of the firebox, facing HEX_ROT + 30 + k*60 deg: a slab between two posts,
    set 5 mm back from their faces, with a `window` cut through it, "sun" (round) or "moon"
    (crescent), so the candle shows from that side too. Returns a mesh with its edges beveled."""
    fa = HEX_ROT + math.pi / 6 + k * math.pi / 3
    width = apothem / math.cos(math.pi / 6) - 2 * jamb + 0.016
    thick = wall - 0.006
    d = apothem - 0.005 - thick / 2
    zc = (z0 + z1) / 2
    slab = bar("Side", (d * math.cos(fa), d * math.sin(fa), zc), fa, (thick, width, z1 - z0))
    lateral = Vector((-math.sin(fa), math.cos(fa), 0.0))
    face = Vector((d * math.cos(fa), d * math.sin(fa), 0.0))
    hole_z = FLOOR_Z + 0.075
    scratch = [slab]
    if window == "sun":
        cut = disc("Sun", face + Vector((0, 0, hole_z)), fa, 0.034)
    else:
        cut = disc("Moon", face + Vector((0, 0, hole_z)), fa, 0.037)
        bite = disc("Bite", face + lateral * 0.021 + Vector((0, 0, hole_z + 0.009)), fa, 0.033, depth=0.3)
        boolean(cut, bite)
        scratch.append(bite)
    scratch.append(cut)
    boolean(slab, cut)
    bev = slab.modifiers.new("bevel", "BEVEL")
    bev.width, bev.segments, bev.limit_method, bev.angle_limit = 0.0025, 2, "ANGLE", math.radians(40)
    dg = bpy.context.evaluated_depsgraph_get()
    me = bpy.data.meshes.new_from_object(slab.evaluated_get(dg))
    for ob in scratch:
        data = ob.data
        bpy.data.objects.remove(ob)
        bpy.data.meshes.remove(data)
    return me


def roof(bm, z0, rc=0.52, per=16):
    """The kasa: a broad, low hexagonal umbrella `rc` to its corners. Its top sweeps down from
    a round boss in a concave curve between six rounded hip ridges, to a rim only 2.2 cm thick;
    the corners curl up (warabi-de) and thicken into a small roll at the tip. Underneath (kasa
    ura): a hexagonal seat on the firebox's frame and a broader step round it; a nearly flat
    soffit with a low rounded rib under each hip, lifting at the corners less than the top does,
    so they are thicker; a drip groove 1.5 cm in from the edge; and the edge's outer lip hanging
    2 mm below the soffit. Returns the boss's height."""
    a = rc * math.cos(math.pi / 6)
    seg = math.pi / 3
    thetas = []
    for k in range(6):
        for j in range(per):
            t = j / per
            # Closer together near the corners, where the curl is.
            thetas.append(HEX_ROT + (k + t - math.sin(2 * math.pi * t) / (2 * math.pi) * 0.55) * seg)
    boss, crest, rim_t, rim_b, soffit = 0.175, 0.153, 0.046, 0.026, 0.022
    s_ledge = 0.172 / a
    s_step, step_z = 0.212 / a, 0.013  # the step round the seat: its edge, and its underside

    def plan(s, th):
        phi = (th - HEX_ROT) % seg
        phi = min(phi, seg - phi)  # from the nearest corner, 0 to 30 deg
        cw = 1 - phi / (seg / 2)
        to_edge = a / math.cos(seg / 2 - phi)
        # Round near the boss, hexagonal from a third of the way out; corners drawn out a little.
        r = s * (a * 1.05 + (to_edge - a * 1.05) * ss(0.1, 0.3, s)) * (1 + 0.012 * s ** 4 * cw ** 3)
        return r, phi, cw

    def lift(s, cw):
        return 0.024 * ss(0.55, 1.0, s) ** 2 * cw ** 2.2

    boss_z = {0.05: boss, 0.09: boss - 0.001, 0.115: boss - 0.005, 0.13: boss - 0.012, 0.145: boss - 0.019}

    def top(s, th):
        r, phi, cw = plan(s, th)
        if s in boss_z:
            z = boss_z[s]
        else:
            u = (min(s, 1.0) - 0.16) / 0.84
            # A rounded shoulder below the boss, then the long concave sweep to the rim.
            z = rim_t + (crest - rim_t) * (1 - u) ** 1.6 * (1 + 0.9 * u)
        dist = r * math.sin(phi)  # from the hip line
        z += 0.009 * math.exp(-((dist / 0.016) ** 2)) * ss(0.15, 0.26, s)
        z += lift(s, cw) + 0.008 * ss(0.9, 1.0, s) * cw ** 10
        return r, z

    def bottom(s, th):
        r, phi, cw = plan(s, th)
        z = soffit + (rim_b - soffit) * ss(s_step, 0.9, s) + 0.45 * lift(s, cw)
        rib = math.exp(-(((r * math.sin(phi)) / 0.014) ** 2)) * ss(s_step, s_step + 0.1, s) * ss(0.97, 0.8, s)
        drip = ss(0.924, 0.929, s) * ss(0.946, 0.941, s)
        return r, z - 0.015 * rib + 0.006 * drip - 0.002 * ss(0.95, 0.975, s)

    def ring(f, s, dz=0.0, grow=1.0):
        pts = []
        for th in thetas:
            r, z = f(s, th)
            pts.append((r * grow * math.cos(th), r * grow * math.sin(th), z0 + z + dz))
        return pts

    rings = [ring(top, s) for s in (0.05, 0.09, 0.115, 0.13, 0.145, 0.16, 0.2, 0.26, 0.33, 0.41, 0.49, 0.57, 0.65, 0.73, 0.8, 0.86, 0.91, 0.95, 0.975, 0.99)]
    # The rim: eased arrises, the fascia a little convex.
    rings.append(ring(top, 1.0, -0.006))
    rims = [ring(top, 1.0), ring(bottom, 1.0)]
    rings.append([(x * 1.003, y * 1.003, (z + w) / 2) for (x, y, z), (_, _, w) in zip(*rims)])
    rings.append(ring(bottom, 1.0, 0.005))
    rings += [ring(bottom, s) for s in (0.99, 0.975, 0.955, 0.946, 0.941, 0.935, 0.929, 0.924, 0.912, 0.86, 0.78, 0.7, 0.62, 0.55, s_step + 0.012)]
    # The step: its edge eased, then flat in to the seat.
    rings.append(ring(lambda s, th: (plan(s, th)[0], soffit - 0.003), s_step))
    rings.append(ring(lambda s, th: (plan(s, th)[0], step_z + 0.003), s_step))
    rings.append(ring(lambda s, th: (plan(s, th)[0], step_z), s_step - 0.008))
    # The seat: its edge eased, then flat underneath.
    rings.append(ring(lambda s, th: (plan(s, th)[0], step_z - 0.003), s_ledge))
    rings.append(ring(lambda s, th: (plan(s, th)[0], 0.004), s_ledge))
    rings.append(ring(lambda s, th: (plan(s, th)[0], 0.0), s_ledge - 0.01))
    rings.append(ring(lambda s, th: (plan(s, th)[0], 0.0), s_ledge * 0.6))
    surface(bm, rings, (0.0, 0.0, z0 + boss), (0.0, 0.0, z0))
    return z0 + boss


def petal(bm, ang, base_r, base_z, length, tilt, half_w, thick, nu=7, nv=6):
    """One carved lotus petal at plan angle `ang`: a closed solid along a center line that
    leaves (base_r, base_z) leaning out `tilt[0]` from upright and curls out to `tilt[1]` at
    the tip. Its outline is pointed (ogee), widest a third of the way up, `half_w` across at
    most; it is cupped toward the axis, `thick` at its middle thinning to the edge, with a
    raised margin just inside the outline and a center rib on its face."""
    out = Vector((math.cos(ang), math.sin(ang), 0.0))
    side = Vector((-math.sin(ang), math.cos(ang), 0.0))
    up = Vector((0.0, 0.0, 1.0))
    p = out * base_r + up * base_z
    line = [(p, tilt[0])]
    for j in range(nv):
        t = tilt[0] + (tilt[1] - tilt[0]) * ss(0.25, 1.0, (j + 0.5) / nv)
        p = p + (out * math.sin(t) + up * math.cos(t)) * (length / nv)
        line.append((p, t))
    front, back = [], []
    for j, (c, t) in enumerate(line):
        v = j / nv
        nrm = out * math.cos(t) - up * math.sin(t)  # the face, looking out
        w = half_w * ((0.75 + 0.25 * ss(0.0, 0.35, v)) * (1 - ss(0.55, 1.0, v) ** 1.4) ** 0.8 + 0.03)
        fr, bk = [], []
        for i in range(nu):
            u = -1 + 2 * i / (nu - 1)
            s_ = c + side * (u * w) - nrm * (0.4 * u * u * w)
            th = thick * (1 - u * u) ** 0.5 * (1 - 0.55 * v) + 0.0012
            margin = 0.0009 * math.exp(-(((abs(u) - 0.67) / 0.14) ** 2)) * ss(1.0, 0.85, v)
            rib = 0.0007 * math.exp(-((u / 0.2) ** 2)) * ss(0.1, 0.3, v) * ss(0.95, 0.75, v)
            fr.append(s_ + nrm * (th / 2 + margin + rib))
            bk.append(s_ - nrm * (th / 2))
        front.append(fr)
        back.append(bk)
    # One closed ring of points per step along the petal: across the face, back across the back.
    rings = [[tuple(q) for q in fr + bk[::-1]] for fr, bk in zip(front, back)]
    surface(bm, rings, "cap", "cap")


def lotus_seat(bm, z0, n=8):
    """The lotus seat (ukebana) under the jewel: a round cup on a foot band, and on it two rows
    of `n` upturned petals carved free, the outer row low and spreading, the inner row between
    them standing up round the jewel's foot, each petal with a raised margin and a center rib,
    so the shadows between them read from a few meters off. Returns the height of the cup's
    top, where the jewel stands."""
    core = [(0.036, 0.0), (0.044, 0.003), (0.045, 0.007), (0.043, 0.01), (0.046, 0.02), (0.048, 0.032), (0.044, 0.042), (0.033, 0.048)]
    revolve(bm, [(0.0, z0)] + [(r, z0 + h) for r, h in core] + [(0.0, z0 + 0.049)], 32)
    for k in range(n):
        a = 2 * math.pi * k / n
        petal(bm, a, 0.036, z0 + 0.008, 0.042, (math.radians(24), math.radians(56)), 0.023, 0.009)
        petal(bm, a + math.pi / n, 0.028, z0 + 0.02, 0.036, (math.radians(8), math.radians(30)), 0.019, 0.008)
    return z0 + 0.048


def build_yukimi(bm):
    """A snow-viewing lantern; returns its height."""
    for k in range(3):
        yukimi_leg(bm, 2 * math.pi * k / 3 + math.pi / 6)
    # The middle stone (chudai), a hexagonal slab chamfered below and washed above, and on it
    # the firebox's sill, whose top is the floor: one stack, so no buried faces take atlas space.
    hex_stack(bm, [(0.17, 0.198), (0.186, 0.207), (0.192, 0.216), (0.192, 0.262), (0.187, 0.269), (0.172, 0.282), (0.165, 0.29), (0.157, 0.291), (0.161, 0.297), (0.161, 0.333), (0.155, FLOOR_Z)], rr=0.01)
    # The firebox (hibukuro): six corner posts, a top frame, and two closed sides with a sun
    # and a moon window; the other four sides are open.
    apothem, wall, jamb = 0.15, 0.032, 0.036
    head = 0.535
    FIREBOX[:] = [FLOOR_Z, head, 0.13]
    for k in range(6):
        firebox_post(bm, k, apothem, wall, jamb, FLOOR_Z - 0.004, head + 0.004)
    # The top frame; the roof's ledge covers its top.
    hex_stack(bm, [(0.155, head), (0.161, head + 0.006), (0.161, head + 0.025), (0.156, head + 0.03)], rr=0.01, top=False)
    for k, window in ((0, "sun"), (3, "moon")):
        me = closed_side(k, apothem, wall, jamb, FLOOR_Z - 0.004, head + 0.004, window)
        bm.from_mesh(me)
        bpy.data.meshes.remove(me)
    z = roof(bm, head + 0.029)
    LEVELS.update(head=head, boss=z)
    # The lotus seat (ukebana) and the onion-shaped jewel (hoju).
    z = lotus_seat(bm, z - 0.002)
    jewel = [(0.024, 0.0), (0.03, 0.006), (0.026, 0.012), (0.034, 0.02), (0.047, 0.034), (0.054, 0.05), (0.053, 0.064), (0.045, 0.08), (0.033, 0.093), (0.02, 0.104), (0.009, 0.113), (0.003, 0.12), (0.0, 0.123)]
    revolve(bm, [(0.0, z)] + [(r, z + h) for r, h in jewel], 24)
    # Hand-dressed, not machined: every point moves up to about 1.5 mm on a smooth noise, so
    # faces wander slightly out of true and the long arrises are not ruler-straight.
    # (noise.noise_vector is seeded afresh in every Blender process; noise.noise is not.)
    for v in bm.verts:
        p = v.co * 9.0
        v.co += Vector([noise.noise(p + Vector(o)) for o in ((0, 0, 0), (17.1, 3.3, 5.7), (-9.2, 11.4, 2.6))]) * 0.0015
    bmesh.ops.triangulate(bm, faces=bm.faces[:], quad_method="BEAUTY", ngon_method="BEAUTY")
    return z + 0.123


def weighted_normals(ob):
    """Face-area weighted normals: broad faces shade flat and the narrow bevels between them
    round off, so the arrises catch the light without the faces going soft."""
    mod = ob.modifiers.new("WeightedNormal", "WEIGHTED_NORMAL")
    mod.mode, mod.weight, mod.keep_sharp = "FACE_AREA", 50, True
    bpy.context.view_layer.update()
    for o in bpy.data.objects:
        o.select_set(o == ob)
    bpy.context.view_layer.objects.active = ob
    bpy.ops.object.modifier_apply(modifier=mod.name)


# Moss cushions on the yukimi, grown as geometry. Cushion mosses on garden stone (Grimmia,
# Bryum, Hypnum) stand 5 to 20 mm proud in clumps of small domes, where water lingers
# and the sun is short: the roof round the boss and along the hips, the middle stone's top at
# the firebox's foot, the feet, the tops of the legs; more on the shaded side.
MOSS_SHADE = (0.0, 1.0)  # the shaded side in plan (+Y, away from the game's usual views)
MOSS_SEED = 5
MOSS_EDGE = 0.0055  # longest edge of the moss shell before it is cut and raised, m
MOSS_CUT = 0.0002  # the shell is cut where the moss is thinner than this, m
MOSS_SKIRT = 0.0018  # the thin margin round every cushion, at most this thick, m
MOSS_TRIS = 8700  # the shell is decimated to about this many triangles


def ssn(e0, e1, x):
    """Smoothstep from e0 to e1 on numpy arrays."""
    t = np.clip((x - e0) / (e1 - e0), 0.0, 1.0)
    return t * t * (3 - 2 * t)


def vertex_normals(V, F):
    """Area-weighted vertex normals of a triangle mesh, ignoring split and custom normals, so
    a shell raised along them wraps over the arrises."""
    c = np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]])
    N = np.zeros_like(V)
    for i in range(3):
        np.add.at(N, F[:, i], c)
    return N / np.maximum(np.linalg.norm(N, axis=1, keepdims=True), 1e-12)


def noise_at(P, scale, offset=0.0):
    return np.array([noise.noise(Vector(p) * scale + Vector((offset, 0, 0))) for p in P])


def moss_score(P, N):
    """How much moss each point (rows of P, normals N) of the yukimi carries, 0 to 1."""
    head, boss = LEVELS["head"], LEVELS["boss"]
    x, y, z = P[:, 0], P[:, 1], P[:, 2]
    r = np.hypot(x, y) + 1e-9
    nz = N[:, 2]
    up = ssn(0.15, 0.75, nz)
    seg = math.pi / 3
    phi = np.mod(np.arctan2(y, x) - HEX_ROT, seg)
    hip = r * np.sin(np.minimum(phi, seg - phi))  # from the nearest hip line, m
    # The roof: thickest round the boss and in the creases beside each hip, thinning to the
    # rim, which dries first.
    roof = (z > head + 0.045) & (z < boss + 0.012)
    inner = 0.35 + 0.65 * ssn(0.26, 0.08, r)
    crease = np.exp(-(((hip - 0.024) / 0.014) ** 2)) * ssn(0.43, 0.2, r)
    s_roof = up * np.maximum(inner, 0.9 * crease) * ssn(0.46, 0.34, r)
    # The middle stone's washed top, nearest the firebox's foot.
    mid = (z > 0.255) & (z < 0.3) & (r > 0.15)
    s_mid = 0.9 * ssn(0.1, 0.5, nz) * ssn(0.197, 0.163, r) * (0.3 + 0.7 * ssn(-0.2, 0.3, noise_at(P, 9.0, 11.0)))
    # The feet where they meet the ground, and the top of each leg's bow.
    feet = ssn(0.075, 0.02, z) * (r > 0.28) * ssn(-0.6, -0.2, nz)
    legs = (z > 0.05) & (z < 0.235) & (r > 0.12) & (r < 0.34)
    s_legs = 0.45 * ssn(0.55, 0.9, nz)
    s = np.where(roof, s_roof, 0.0) + np.where(mid, s_mid, 0.0) + 0.9 * feet + np.where(legs, s_legs, 0.0)
    shade = 0.8 + 0.2 * (x * MOSS_SHADE[0] + y * MOSS_SHADE[1]) / r
    patch = 0.45 + 0.75 * ssn(-0.35, 0.35, noise_at(P, 5.0))
    s = s * shade * patch
    # Nothing grows inside the firebox, which the roof keeps dry.
    inside = (r < 0.165) & (z > FLOOR_Z - 0.01) & (z < head + 0.035)
    return np.clip(np.where(inside, 0.0, s), 0.0, 1.0)


def pick_cushions(V, F, rng, count=16000, most=22):
    """Moss as a few large clumps with satellites. Clump centers go on the best moss spots
    (round the boss, down the hip creases, on the shaded side), spaced so neighbors may run
    together; each is 5 to 19 cm across and packed with domes 1 to 3 cm across that merge into
    one lumpy cushion, tallest in its middle. Around each clump a few small cushions trail off,
    and tiny ones are scattered where moss can grow at all. Returns the domes: (center,
    normal, radius, height, tangent u, v, phases, kind); a clump's domes share a kind of moss."""
    A = np.linalg.norm(np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]]), axis=1)
    tri = rng.choice(len(F), size=count, p=A / A.sum())
    b = rng.random((count, 2))
    flip = b.sum(axis=1) > 1
    b[flip] = 1 - b[flip]
    a0, a1, a2 = V[F[tri, 0]], V[F[tri, 1]], V[F[tri, 2]]
    P = a0 + (a1 - a0) * b[:, :1] + (a2 - a0) * b[:, 1:]
    Nf = np.cross(a1 - a0, a2 - a0)
    Nf /= np.maximum(np.linalg.norm(Nf, axis=1, keepdims=True), 1e-12)
    S = moss_score(P, Nf)
    order = np.argsort(-(S ** 2 * rng.uniform(0.7, 1.0, count)))
    clumps = []
    for i in order:
        if S[i] < 0.35 or len(clumps) >= most:
            break
        Rc = 0.025 + 0.07 * S[i] ** 1.5 * rng.uniform(0.6, 1.0)
        if any(np.linalg.norm(P[i] - c[0]) < 0.75 * (Rc + c[1]) for c in clumps):
            continue
        clumps.append((P[i], Rc, Nf[i]))

    def dome(j, R, H, kind):
        n = Nf[j]
        u = np.cross(n, (0.0, 0.0, 1.0) if abs(n[2]) < 0.9 else (1.0, 0.0, 0.0))
        u /= np.linalg.norm(u)
        return (P[j], n, R, float(np.clip(H, 0.0025, 0.02)), u, np.cross(n, u), rng.uniform(0, 2 * math.pi, 3), kind)

    domes = []
    taken = np.zeros(count, dtype=bool)
    for c, Rc, cn in clumps:
        kind = float(np.clip(0.5 + 0.55 * noise.noise(Vector(c) * 4.0 + Vector((7.0, 0, 0))) + rng.normal(0, 0.08), 0.0, 1.0))
        dist = np.linalg.norm(P - c, axis=1)
        ok = (Nf @ cn > 0.3) & (S > 0.1)
        taken |= dist < 1.3 * Rc
        inner = np.flatnonzero(ok & (dist < 0.9 * Rc))
        outer = np.flatnonzero(ok & (dist > Rc) & (dist < 2.3 * Rc))
        k = int(np.clip(4 + 10 * (Rc / 0.025) ** 2, 4, 110))
        for j in rng.choice(inner, size=min(k, len(inner)), replace=False) if len(inner) else []:
            f = 1 - dist[j] / Rc
            R = rng.uniform(0.006, 0.015) * (0.7 + 0.6 * f)
            domes.append(dome(j, R, R * rng.uniform(0.5, 0.85) * (0.5 + 0.7 * f), kind))
        # A trail running downhill from a clump on the roof, as moss follows the water off it,
        # thinning out: smaller domes, more spread, the farther it goes.
        g = np.array((0.0, 0.0, -1.0)) + cn * cn[2]
        if cn[2] > 0.4 and np.linalg.norm(g) > 0.1:
            g /= np.linalg.norm(g)
            side = np.cross(cn, g)
            L = Rc * rng.uniform(1.8, 3.2)
            for _ in range(int(rng.integers(8, 18))):
                f = rng.random() ** 1.3
                q = c + g * (Rc * 0.6 + f * L) + side * rng.normal(0, Rc * (0.25 + 0.2 * f))
                j = int(np.argmin(np.linalg.norm(P - q, axis=1)))
                if S[j] < 0.08 or np.linalg.norm(P[j] - q) > 0.01:
                    continue
                taken |= np.linalg.norm(P - P[j], axis=1) < 0.02
                R = rng.uniform(0.005, 0.011) * (1 - 0.6 * f)
                domes.append(dome(j, R, R * rng.uniform(0.5, 0.8) * (1 - 0.4 * f), kind))
        # Satellites trailing off, smaller the farther out.
        for j in rng.choice(outer, size=min(int(rng.integers(3, 9)), len(outer)), replace=False) if len(outer) else []:
            f = 1 - (dist[j] - Rc) / (1.3 * Rc)
            R = rng.uniform(0.003, 0.006) + 0.004 * f
            domes.append(dome(j, R, R * rng.uniform(0.5, 0.8), kind))
    # Tiny bits scattered wherever moss can grow at all.
    loose = np.flatnonzero((S > 0.15) & ~taken)
    for j in rng.choice(loose, size=min(40, len(loose)), replace=False) if len(loose) else []:
        R = rng.uniform(0.0025, 0.0055)
        domes.append(dome(j, R, R * rng.uniform(0.5, 0.8), float(rng.random())))
    print("MOSS clumps", len(clumps), "domes", len(domes), flush=True)
    return domes


def cushion_field(Q, NQ, cushions):
    """At points Q (normals NQ): (thickness of moss, m; the dominant dome's height, m; its kind;
    `damp`, 0 to 1, just round and under the moss; `halo`, 0 to 1, a few centimeters round it).
    Domes have slightly ragged outlines and run together where they meet (a soft maximum).
    Round every dome lies a thin skirt, up to MOSS_SKIRT thick and broken by noise, so the
    cushion's margin thins out over a centimeter or so; the moss's alpha frays it."""
    acc = np.zeros(len(Q))
    best = np.zeros(len(Q))
    height = np.full(len(Q), 1e-3)
    kind = np.zeros(len(Q))
    skirt = np.zeros(len(Q))
    damp = np.zeros(len(Q))
    halo = np.zeros(len(Q))
    for c, n, R, H, u, v, ph, k in cushions:
        d = Q - c
        dist = np.linalg.norm(d, axis=1)
        near = dist < 3.6 * R
        if not near.any():
            continue
        dn = d[near]
        ang = np.arctan2(dn @ v, dn @ u)
        Rt = R * (1 + 0.1 * np.sin(3 * ang + ph[0]) + 0.06 * np.sin(5 * ang + ph[1]) + 0.05 * np.sin(9 * ang + ph[2]))
        x = dist[near] / Rt
        facing = ssn(-0.35, 0.3, NQ[near] @ n)
        Ti = H * np.clip(1 - x * x, 0.0, 1.0) ** 0.6 * facing
        acc[near] += Ti ** 6
        win = np.zeros(len(Q), dtype=bool)
        win[near] = Ti > best[near]
        best[win] = Ti[win[near]]
        height[win] = H
        kind[win] = k
        skirt[near] = np.maximum(skirt[near], ssn(1.9, 0.95, x) * facing)
        damp[near] = np.maximum(damp[near], ssn(1.2, 0.8, x) * facing)
        halo[near] = np.maximum(halo[near], ssn(3.0, 1.0, x) * facing)
    lumps = 0.9 + 0.15 * ssn(-0.5, 0.5, noise_at(Q, 70.0))
    fray = 0.35 + 0.8 * ssn(-0.4, 0.4, noise_at(Q, 110.0, 5.0))
    T = np.maximum(acc ** (1 / 6) * lumps, MOSS_SKIRT * skirt * fray)
    return T, height, kind, damp, halo


def grow_moss(stone):
    """Builds the moss over `stone` as an object 'Moss' with point attributes `tip`, `kind` and
    `thick` for its bake, and gives the stone `mossfilm` (where a film of moss and algae grows:
    the moss's own spots, and a halo a few centimeters round every cushion) and `cushion` (just
    round a cushion, where the stone is damp) for its own. Returns the moss object."""
    me = stone.data
    n = len(me.vertices)
    V = np.empty(n * 3)
    me.vertices.foreach_get("co", V)
    V = V.reshape(-1, 3)
    me.calc_loop_triangles()
    F = np.empty(len(me.loop_triangles) * 3, dtype=np.int64)
    me.loop_triangles.foreach_get("vertices", F)
    F = F.reshape(-1, 3)
    NV = vertex_normals(V, F)
    rng = np.random.default_rng(MOSS_SEED)
    cushions = pick_cushions(V, F, rng)
    _, _, _, damp, halo = cushion_field(V, NV, cushions)
    film = np.clip(np.maximum(0.45 * moss_score(V, NV), 0.9 * halo), 0.0, 1.0)
    for name, vals in (("mossfilm", film), ("cushion", damp)):
        at = me.attributes.new(name, "FLOAT", "POINT")
        at.data.foreach_set("value", vals.astype(np.float32))

    # The shell: the stone's faces near any cushion, split finer, then cut where the moss is
    # thinner than MOSS_CUT and raised by its thickness along the averaged normals.
    keep = (halo[F] > 0.0).any(axis=1)
    bm = bmesh.new()
    remap = {i: bm.verts.new(V[i]) for i in np.unique(F[keep])}
    for f in F[keep]:
        try:
            bm.faces.new([remap[i] for i in f])
        except ValueError:
            pass
    # Split finely where there is moss; the shell is decimated to MOSS_TRIS at the end, which
    # keeps the triangles where the shape bends: the cushions' sides.
    for _ in range(6):
        bm.verts.index_update()
        X = np.array([v.co for v in bm.verts])
        T, _, _, _, _ = cushion_field(X, vertex_normals(X, np.array([[v.index for v in f.verts] for f in bm.faces])), cushions)
        long = [e for e in bm.edges if e.calc_length() > MOSS_EDGE and max(T[e.verts[0].index], T[e.verts[1].index]) > 0.0]
        if not long:
            break
        bmesh.ops.subdivide_edges(bm, edges=long, cuts=1, use_grid_fill=False)
        bmesh.ops.triangulate(bm, faces=bm.faces[:])
    bm.verts.index_update()
    Q = np.array([v.co for v in bm.verts])
    G = np.array([[v.index for v in f.verts] for f in bm.faces])
    bm.free()
    NQ = vertex_normals(Q, G)
    T, H, K, _, _ = cushion_field(Q, NQ, cushions)
    # Nothing on the lotus or the jewel above the moss at its foot, nor in the firebox.
    r = np.hypot(Q[:, 0], Q[:, 1])
    T = np.where(Q[:, 2] > LEVELS["boss"] + 0.012, 0.0, T)
    T = np.where((r < 0.163) & (Q[:, 2] > FLOOR_Z - 0.006) & (Q[:, 2] < LEVELS["head"] + 0.04), 0.0, T)

    # Cut each triangle to where T >= MOSS_CUT; new points on the cut edges are shared.
    verts, normals, thick, hs, ks, faces = list(Q), list(NQ), list(T), list(H), list(K), []
    cut = {}

    def on_edge(a, b):
        key = (min(a, b), max(a, b))
        if key not in cut:
            t = (MOSS_CUT - T[a]) / (T[b] - T[a])
            cut[key] = len(verts)
            verts.append(Q[a] + (Q[b] - Q[a]) * t)
            nn = NQ[a] + (NQ[b] - NQ[a]) * t
            normals.append(nn / np.linalg.norm(nn))
            thick.append(MOSS_CUT)
            win = a if T[a] >= T[b] else b
            hs.append(H[win])
            ks.append(K[win])
        return cut[key]

    for tri in G:
        inside = T[tri] >= MOSS_CUT
        if inside.all():
            faces.append(tuple(tri))
            continue
        if not inside.any():
            continue
        poly = []
        for j in range(3):
            a, b = tri[j], tri[(j + 1) % 3]
            if inside[j]:
                poly.append(a)
            if inside[j] != inside[(j + 1) % 3]:
                poly.append(on_edge(a, b))
        faces += [(poly[0], poly[i], poly[i + 1]) for i in range(1, len(poly) - 1)]
    live = np.unique(np.array(faces))
    idx = {old: new for new, old in enumerate(live)}
    P = np.array(verts)[live]
    Nn = np.array(normals)[live]
    th = np.array(thick)[live]
    # Half a millimeter off the stone at the cut, where the alpha has already faded the moss
    # out, so the fringe lies on the stone without fighting it for depth.
    P = P + Nn * (th + 0.0004)[:, None]
    mesh = bpy.data.meshes.new("Moss")
    mesh.from_pydata(P.tolist(), [], [tuple(idx[i] for i in f) for f in faces])
    mesh.validate()
    for poly in mesh.polygons:
        poly.use_smooth = True
    tip = np.clip((th - MOSS_SKIRT) / np.maximum(np.array(hs)[live] - MOSS_SKIRT, 1e-4), 0.0, 1.0)
    vals = {"thick": th, "tip": tip, "kind": np.array(ks)[live]}
    for name, val in vals.items():
        at = mesh.attributes.new(name, "FLOAT", "POINT")
        at.data.foreach_set("value", val.astype(np.float32))
    mesh.uv_layers.new(name="UVMap")
    ob = bpy.data.objects.new("Moss", mesh)
    bpy.context.collection.objects.link(ob)
    if len(faces) > MOSS_TRIS:
        dec = ob.modifiers.new("decimate", "DECIMATE")
        dec.decimate_type, dec.ratio, dec.use_collapse_triangulate = "COLLAPSE", MOSS_TRIS / len(faces), True
        bpy.context.view_layer.update()
        for o in bpy.data.objects:
            o.select_set(o == ob)
        bpy.context.view_layer.objects.active = ob
        bpy.ops.object.modifier_apply(modifier=dec.name)
    print("MOSS", len(cushions), "domes", len(faces), "tris, kept", len(ob.data.polygons), flush=True)
    return ob


def alpha_png(glb, mesh, png):
    """Swaps the base color image of the material on `mesh` in the .glb at `glb` for the PNG
    file `png` and makes the material alpha-masked (cutoff 0.5). The exporter writes every image as JPEG
    (small, and right for the stone), which would drop the moss's alpha; the old JPEG stays in
    the buffer, unused."""
    import struct

    with open(glb, "rb") as f:
        data = f.read()
    jlen = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20 : 20 + jlen])
    blen = struct.unpack_from("<I", data, 20 + jlen)[0]
    binc = bytearray(data[28 + jlen : 28 + jlen + blen])
    prim = next(m for m in doc["meshes"] if m.get("name") == mesh)["primitives"][0]
    mat = doc["materials"][prim["material"]]
    tex = doc["textures"][mat["pbrMetallicRoughness"]["baseColorTexture"]["index"]]
    with open(png, "rb") as f:
        pngb = f.read()
    while len(binc) % 4:
        binc.append(0)
    doc["bufferViews"].append({"buffer": 0, "byteOffset": len(binc), "byteLength": len(pngb)})
    binc += pngb
    while len(binc) % 4:
        binc.append(0)
    doc["buffers"][0]["byteLength"] = len(binc)
    img = doc["images"][tex["source"]]
    img.update(bufferView=len(doc["bufferViews"]) - 1, mimeType="image/png")
    img.pop("uri", None)
    mat["alphaMode"], mat["alphaCutoff"] = "MASK", 0.5
    # Repack the buffer without the views nothing uses now (the old JPEG).
    users = [a for a in doc.get("accessors", []) if "bufferView" in a] + [i for i in doc["images"] if "bufferView" in i]
    used = sorted({u["bufferView"] for u in users})
    new_index, packed, views = {}, bytearray(), []
    for old in used:
        bv = dict(doc["bufferViews"][old])
        chunk = binc[bv.get("byteOffset", 0) : bv.get("byteOffset", 0) + bv["byteLength"]]
        while len(packed) % 4:
            packed.append(0)
        bv["byteOffset"] = len(packed)
        packed += chunk
        new_index[old] = len(views)
        views.append(bv)
    for u in users:
        u["bufferView"] = new_index[u["bufferView"]]
    doc["bufferViews"] = views
    while len(packed) % 4:
        packed.append(0)
    binc = packed
    doc["buffers"][0]["byteLength"] = len(binc)
    js = json.dumps(doc, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    out = struct.pack("<III", 0x46546C67, 2, 12 + 8 + len(js) + 8 + len(binc))
    out += struct.pack("<II", len(js), 0x4E4F534A) + js + struct.pack("<II", len(binc), 0x004E4942) + bytes(binc)
    with open(glb, "wb") as f:
        f.write(out)


def cube_uvs(bm, scale=1.6):
    uv = bm.loops.layers.uv.new("UVMap")
    for f in bm.faces:
        nrm = f.normal
        ax = max(range(3), key=lambda i: abs(nrm[i]))
        for loop in f.loops:
            p = loop.vert.co
            u, v = [(p.y, p.z), (p.x, p.z), (p.x, p.y)][ax]
            loop[uv].uv = (u * scale, v * scale)


def main():
    out, views, blend = parse_args()
    os.makedirs(out, exist_ok=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bm = bmesh.new()
    height = build_yukimi(bm) if STYLE[0] == "yukimi" else build(bm)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    cube_uvs(bm)
    me = bpy.data.meshes.new("Lantern")
    bm.to_mesh(me)
    bm.free()
    yukimi = STYLE[0] == "yukimi"
    try:
        me.set_sharp_from_angle(angle=math.radians(75 if yukimi else 40))
    except AttributeError:
        pass
    for poly in me.polygons:
        poly.use_smooth = True
    ob = bpy.data.objects.new("Lantern", me)
    bpy.context.collection.objects.link(ob)
    moss = None
    if yukimi:
        weighted_normals(ob)
        moss = grow_moss(ob)
    name = "yukimi" if STYLE[0] == "yukimi" else "lantern"
    review_dir = os.path.join(ROOT, ".scratch", "bake", name)
    os.makedirs(review_dir, exist_ok=True)
    bake_uvs(ob, smart=True, source="UVMap")
    setup_cycles()
    if yukimi:
        # Chiseled faces with chipped arrises; lichen colonies where the stone is exposed, a
        # thin moss film round the cushions and the stone damp under them; a damp underside
        # to the roof; moss and lichen kept out of the firebox, whose smoke stains the frame
        # and the roof just above it. The moss is hidden while the stone bakes: its thin,
        # frayed margin is mostly cut away by its alpha, and its shadow in the stone's crevice
        # term drew a dark ring round every cushion.
        moss.hide_render = True
        bake_stone(ob, "LanternGranite", BAKE, review_dir, moss=1.0, soot=tuple(FIREBOX), lichen=0.0, tataki=1.0, chips=1.0, soot_fan=0.6, rosettes=1.0, moss_field="mossfilm", cushions="cushion", soffit=1.0, sabi=1.0)
        moss.hide_render = False
        bake_uvs(moss, smart=True, source="UVMap")
        moss_png = bake_moss(moss, "Moss", MOSS_BAKE, review_dir)
    else:
        bake_stone(ob, "LanternGranite", BAKE, review_dir, moss=1.0, soot=tuple(FIREBOX))
    for o in bpy.data.objects:
        o.select_set(o == ob or o == moss)
    bpy.ops.export_scene.gltf(
        filepath=os.path.join(out, name + ".glb"),
        export_format="GLB",
        use_selection=True,
        export_tangents=True,
        export_vertex_color="NONE",
        export_image_format="JPEG",
        export_image_quality=90,
    )
    if moss is not None:
        alpha_png(os.path.join(out, name + ".glb"), "Moss", moss_png)
    tris = sum(len(p.vertices) - 2 for p in me.polygons)
    stats = {"tris": tris, "height_m": height}
    if moss is not None:
        stats["moss_tris"] = sum(len(p.vertices) - 2 for p in moss.data.polygons)
        stats["tris"] += stats["moss_tris"]
    with open(os.path.join(out, "stats.json"), "w") as f:
        json.dump(stats, f, indent=1)
    if views:
        scene = bpy.context.scene
        try:
            scene.render.engine = "BLENDER_EEVEE_NEXT"
        except TypeError:
            scene.render.engine = "BLENDER_EEVEE"
        scene.render.resolution_x, scene.render.resolution_y = 720, 900
        world = bpy.data.worlds.new("Sky")
        scene.world = world
        world.use_nodes = True
        world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.42, 0.6, 0.92, 1)
        world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.6
        sun = bpy.data.objects.new("Sun", bpy.data.lights.new("Sun", "SUN"))
        sun.data.energy = 5.0
        sun.rotation_euler = (math.radians(50), 0, math.radians(35))
        bpy.context.collection.objects.link(sun)
        bpy.ops.mesh.primitive_plane_add(size=20)
        cam = bpy.data.objects.new("Cam", bpy.data.cameras.new("Cam"))
        bpy.context.collection.objects.link(cam)
        scene.camera = cam
        os.makedirs(os.path.join(out, "review"), exist_ok=True)
        for v in views:
            loc, target, lens = VIEWS.get(v, VIEWS["ref"])
            cam.location = Vector(loc)
            cam.rotation_euler = (Vector(target) - cam.location).to_track_quat("-Z", "Y").to_euler()
            cam.data.lens = lens
            scene.render.filepath = os.path.join(out, "review", v + ".png")
            bpy.ops.render.render(write_still=True)
    if blend:
        bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out, "lantern.blend"), compress=True)
    print("LANTERN_STATS", json.dumps({**stats, "height_m": round(height, 3)}))


main()
