"""Builds hero dragonfly and damselfly models for the garden, one .glb per species.

Run headless:

    blender -b --factory-startup --python tools/blender/dragonfly.py -- --out <dir> \
            [--species all | shiokara_m,shiokara_f,ginyanma,haguro] [--bake <dir>]             [--views top side threeq head perch face legs]

Output per species: <out>/<species>.glb and <out>/<species>.json; with --views, renders of the
re-imported .glb in <out>/review/<species>_<view>.png and a contact sheet <out>/review/sheet.png
(rows in SPECIES order, columns in the order the views were given; `face` and `legs` are
close-ups of the face and of the thorax and perching legs). Baked maps and the wing textures
also land in <bake>/<species>/, by default .scratch/dragonfly/bake/.

Species (sizes are body length and hindwing length):

* shiokara_m: Orthetrum albistylum speciosum, male (shiokara-tombo), 52 mm, 43 mm. Thorax and
  abdominal segments S1-S7 under a pale blue-gray pruinescence, a matte powdery bloom, thinner
  at the joints and the sides of the thorax where the dark cuticle shows; S8-S10 black; white
  cerci (albistylum, "white appendages"); blue-gray eyes; black legs; clear wings with a dark
  pterostigma.
* shiokara_f: the female (mugiwara-tombo, "straw dragonfly"): same size, a broader abdomen,
  straw yellow with a black dorsal stripe and black lateral lines on each segment, black
  stripes on the thorax, green eyes, pale cerci, a yellow-brown pterostigma.
* ginyanma: Anax parthenope julius, male, a hawker: 70 mm, wings about 50 mm. Plain bright
  yellow-green thorax, green eyes (blue-green above), brown abdomen with darker dorsal markings,
  S2 and the base of S3 a sky-blue saddle, wings faintly amber, a long pterostigma.
* haguro: Atrocalopteryx atrata, male, a damselfly: 62 mm, hindwing 40 mm. Slender metallic
  emerald abdomen, black thorax with a green sheen, a head wider than long with the eyes set
  far apart on its ends, stalked black-brown wings with round tips and no pterostigma.

Anatomy common to all: compound eyes (meeting on top of the head in the dragonflies) with facets
about 0.07 mm across in the normal map, larger on the upper eye, given half again their share of
the atlas; the face as one lofted shell (frons, postclypeus, anteclypeus, labrum, each receding
a little under the one above, with fine sutures between them), the mandibles' tips at the
labrum's corners, the labium, short antennae; a synthorax skewed so the legs sit forward and the
wings back, its humeral, interpleural (incomplete) and metapleural sutures modeled as grooves
along the slant with each plate bulging between them; a prothorax collar; an abdomen of ten
segments with joint rings, cerci and an epiproct; six legs, each a coxa in the body's color, a
femur swelling past its base, a slender tibia, three tarsomeres, two rows of spines on femur
and tibia, and a pair of curved claws, the segments separate tapered tubes whose rounded ends
make knobbed joints. Each wing is a planform polygon (its outline is geometry, not alpha) whose
texture is drawn here in numpy: costa, subcosta ending at the nodus, radius and the radial
sector (RP1, RP2, IR2, RP3/4), media, cubitus and anal veins, and the radial and median
supplements, as curves across the chord that waver slightly where cross-veins meet them;
cross-veins as irregular Voronoi cells in rows between each pair of longitudinal veins (ladders
where the gap is narrow, polygons where it is wide), smaller toward the trailing edge and the
distal margin; antenodal and postnodal ladders along the leading edge, the discoidal triangle,
the anal loop of the hindwing, and the pterostigma as a parallelogram with slanted ends and a
brace vein. The clear membranes carry a faint thin-film tint (the reflectance of a chitin film
of slowly varying thickness for red, green and blue light), and the wing material has a
specular tint and a clear coat for its glint.

Node contract (the game's src/dragonflies.rs depends on it). glTF axes: +X is the head, +Y up,
+Z the insect's right side. All nodes have identity rotation and scale; pivots are translations.


* root node named after the species, at the wing-root center on top of the thorax;
* `body` (thorax, prothorax, wing-root sclerites), origin at the root;
* `head` (eyes, face, antennae), origin at the neck, so the game can turn it;
* `abdomen` (S1-S10, cerci), origin at the thorax-abdomen joint, so the game can pitch it;
* `fore_pz`, `fore_nz`, `hind_pz`, `hind_nz`: origin at the wing's hinge; at rest the wing
  lies flat in the XZ plane, leading edge toward +X, spreading toward +Z (pz) or -Z (nz), with
  no sweep, so the leading edge runs along the local Z axis. The game flaps a wing about its
  local X axis and twists it about its local Z axis, which is then about the leading edge;
* `legs_flight` (folded forward under the thorax) and `legs_perch` (gripping; every tarsus
  ends on one low plane), origin at the root; the game shows one or the other.

The <species>.json beside each .glb gives, in meters and glTF axes, read back from the .glb
itself: body length, wingspan, triangles per node, `perch_drop` (from the root down to the
lowest point of legs_perch), wing lengths and node pivots.

Materials: body, head, abdomen and legs share one 1024 px atlas baked by Cycles from node
materials (base color, roughness, normal; metallic too for haguro, whose material also gets a
clear coat). The wings share a 1024 x 512 PNG with real alpha (forewing in the top half,
hindwing below), alphaMode BLEND, double-sided, with KHR_materials_specular (a specular color)
and KHR_materials_clearcoat, both of which Bevy's glTF loader reads. Bevy scales a blended
material's specular by its alpha, so on the clear wings the glint is faint except at grazing
angles.

Sources for the species' colors and proportions:
https://ja.wikipedia.org/wiki/シオカラトンボ ,
https://japantimes.co.jp/life/2001/08/24/environment/salty-dragonfly-2 ,
https://ja.wikipedia.org/wiki/ギンヤンマ , https://ja.wikipedia.org/wiki/ハグロトンボ ;
wing venation after the Comstock-Needham scheme as used for Odonata (costa, subcosta, radius,
radial sector, media, cubitus, anal veins; nodus, arculus, discoidal triangle, pterostigma).
"""

import itertools
import json
import math
import os
import struct
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Vector

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from bake import ROOT, Nodes, bake_uvs, finalize, setup_cycles  # noqa: E402

MM = 0.001  # geometry is written in millimeters and stored in meters
BAKE = 1024  # body atlas, px
WING_W, WING_H = 1024, 256  # one wing's rectangle in the wing atlas (span x chord), px
SS = 2  # the wing texture is drawn at this supersampling and averaged down
NODES = ("body", "head", "abdomen", "legs_flight", "legs_perch")
BODY, HEAD, ABDOMEN, LEGS_FLIGHT, LEGS_PERCH = range(5)
# Material slots while baking; all end up in one atlas material.
M_THORAX, M_FACE, M_EYE, M_ABD, M_LEG, M_CERCI = range(6)
VIEW_ORDER = ("top", "side", "threeq", "head", "perch")
# The thorax's pleural sutures (humeral, interpleural, metapleural) as u along its slant, 1 at the
# front end and -1 at the back; the paint draws its dark lines in the same grooves.
SUTURES = (0.4, -0.08, -0.54)

# Abdominal segment lengths, S1 to S10, as fractions (normalized when used).
LIBELLULID_SEGS = (0.035, 0.085, 0.115, 0.12, 0.12, 0.12, 0.115, 0.1, 0.08, 0.055)
AESHNID_SEGS = (0.03, 0.08, 0.12, 0.12, 0.12, 0.12, 0.115, 0.1, 0.08, 0.06)
DAMSEL_SEGS = (0.03, 0.075, 0.13, 0.13, 0.13, 0.13, 0.125, 0.09, 0.07, 0.05)

# Legs: lengths (coxa, femur, tibia, tarsus) per pair and radii, in mm, for a 52 mm libellulid.
# `coxa`: where each pair's coxa leaves the thorax, as (x / L, y / W, z / H) from the thorax's
# lowest point. `flight`: segment directions (coxa, femur, tibia, tarsus), y toward the leg's
# own side. `perch`: the plane under the thorax's lowest point, the ankle targets (x from that
# point, y out), the tarsi's directions in plan and where each knee points.
LEGS = {
    "front": (1.0, 3.2, 3.4, 1.5),
    "mid": (1.0, 4.2, 4.2, 1.7),
    "hind": (1.1, 5.8, 5.6, 1.9),
    "r": (0.4, 0.215, 0.155, 0.09),
    "spine": 0.35,
    "coxa": ((0.3, 0.1, 0.24), (0.06, 0.13, 0.07), (-0.16, 0.15, 0.1)),
    "flight": {
        "front": ((0.3, 0.2, -1), (0.85, 0.2, 0.2), (-0.88, 0.1, -0.25), (0.88, -0.2, -0.2)),
        "mid": ((0.15, 0.25, -1), (0.92, 0.22, -0.08), (-0.93, 0.05, -0.2), (0.92, -0.2, -0.15)),
        "hind": ((0.0, 0.25, -1), (0.94, 0.2, -0.12), (-0.94, 0.02, -0.18), (0.94, -0.15, -0.12)),
    },
    "perch": {
        "z": -3.0,
        "ankle": ((4.2, 2.4), (0.7, 3.3), (-3.6, 3.3)),
        "tarsus": ((0.8, -0.45), (0.25, -0.95), (-0.55, -0.8)),
        "pole": ((0.5, 1.0, 0.7), (0.0, 1.0, 0.9), (-0.5, 1.0, 0.8)),
    },
}


def scaled_legs(k, spine=None, **over):
    """LEGS scaled by k (lengths, radii, the perch plane and ankle targets)."""
    d = dict(LEGS)
    for pair in ("front", "mid", "hind"):
        d[pair] = tuple(v * k for v in LEGS[pair])
    d["r"] = tuple(v * k for v in LEGS["r"])
    d["spine"] = (spine if spine is not None else LEGS["spine"]) * k
    p = dict(LEGS["perch"])
    p["z"] = p["z"] * k
    p["ankle"] = tuple((x * k, y * k) for x, y in p["ankle"])
    d["perch"] = p
    d.update(over)
    return d


# Wing planforms: `plan` rows are (s, leading edge x, trailing edge x) in mm, s along the span
# from the hinge, up to L - tipR; then the tip rounds off over tipR, its point `tipc` of the
# chord back from the leading edge. `sweep` (deg) leans the wing forward (0 for all now, so the
# game's twist about local Z turns the wing about its leading edge). `nod` and `ptero` are
# fractions of L. `cell` is the cross-vein spacing in mm, `costal` the antenodal spacing.
SPECIES = {
    "shiokara_m": {
        "paint": "shiokara_m",
        "head": {"kind": "aniso", "eye_y": 1.05, "eye_r": (2.3, 2.45, 2.55), "eye_z": 0.35, "antenna": 1.6},
        "thorax": {"L": 8.4, "W": 5.8, "H": 6.8, "k": 0.58},
        "abd": {"L": 37.0, "segs": LIBELLULID_SEGS, "belly": 0.8, "sag": 0.5, "genital": True,
                 "w": (2.0, 1.95, 1.55, 1.32, 1.27, 1.27, 1.33, 1.3, 1.15, 0.95),
                 "h": (1.95, 1.9, 1.5, 1.25, 1.2, 1.2, 1.22, 1.17, 1.05, 0.88)},
        "cerci": ({"y": 0.33, "z": 0.15, "L": 1.9, "r": 0.2, "d": (-1, 0.1, 0.06), "droop": 0.3},
               {"y": 0.0, "z": -0.35, "L": 1.3, "r": 0.24, "d": (-1, 0, 0.15), "flat": 1.6, "droop": -0.1}),
        "hinge": {"fore": 1.7, "hind": -1.75, "y": 0.95},
        "wings": {
            "fore": {"L": 42.0, "tipR": 4.5, "tipc": 0.32, "sweep": 0.0, "nod": 0.47, "ptero": (0.835, 0.905), "cell": 0.78, "costal": 1.3, "veins": "aniso_fore",
                      "plan": ((0, 0.25, -1.2), (2, 0.4, -3.4), (5, 0.5, -5.4), (10, 0.55, -7.0), (18, 0.5, -7.9), (26, 0.35, -8.2), (33, 0.1, -8.0), (37.5, -0.15, -7.6))},
            "hind": {"L": 43.0, "tipR": 5.0, "tipc": 0.33, "sweep": 0.0, "nod": 0.4, "ptero": (0.845, 0.915), "cell": 0.82, "costal": 1.3, "veins": "aniso_hind",
                      "plan": ((0, 0.25, -1.6), (1.5, 0.4, -5.0), (3.5, 0.5, -10.0), (6, 0.55, -12.6), (9, 0.55, -12.8), (12, 0.55, -11.8), (16, 0.5, -10.5), (24, 0.4, -9.6), (32, 0.15, -9.0), (38, -0.1, -8.3))},
        },
        "wing_paint": {"membrane": (0.93, 0.94, 0.95, 0.1), "vein": (0.09, 0.08, 0.07, 0.93), "costa": (0.09, 0.08, 0.07),
                        "ptero": (0.07, 0.055, 0.045), "base": ((0.3, 0.2, 0.1), 0.45, 0.035), "rough": 0.22,
                        "film": (0.3, 300.0, 420.0), "sheen": ((1.06, 0.97, 1.05), 0.5, 0.05)},
        "legs": scaled_legs(1.0),
    },
    "shiokara_f": {
        "paint": "shiokara_f",
        "head": {"kind": "aniso", "eye_y": 1.05, "eye_r": (2.3, 2.45, 2.55), "eye_z": 0.35, "antenna": 1.6},
        "thorax": {"L": 8.4, "W": 6.0, "H": 6.8, "k": 0.58},
        "abd": {"L": 36.0, "segs": LIBELLULID_SEGS, "belly": 0.72, "sag": 0.4, "genital": False,
                 "w": (2.2, 2.25, 2.1, 2.0, 1.95, 1.9, 1.85, 1.7, 1.35, 1.05),
                 "h": (1.9, 1.8, 1.55, 1.4, 1.35, 1.3, 1.3, 1.25, 1.1, 0.9)},
        "cerci": ({"y": 0.3, "z": 0.1, "L": 1.1, "r": 0.16, "d": (-1, 0.12, 0.05), "droop": 0.1},),
        "hinge": {"fore": 1.7, "hind": -1.75, "y": 0.95},
        "wings": None,  # the male's
        "wing_paint": {"membrane": (0.93, 0.93, 0.9, 0.1), "vein": (0.12, 0.1, 0.07, 0.93), "costa": (0.32, 0.26, 0.12),
                        "ptero": (0.62, 0.46, 0.22), "base": ((0.42, 0.3, 0.12), 0.4, 0.035), "rough": 0.22,
                        "film": (0.3, 300.0, 420.0), "sheen": ((1.06, 0.98, 1.0), 0.5, 0.05)},
        "legs": scaled_legs(1.0),
    },
    "ginyanma": {
        "paint": "ginyanma",
        "head": {"kind": "aniso", "eye_y": 1.3, "eye_r": (3.0, 3.5, 3.2), "eye_z": 0.5, "antenna": 2.0},
        "thorax": {"L": 11.5, "W": 8.2, "H": 9.2, "k": 0.55},
        "abd": {"L": 51.0, "segs": AESHNID_SEGS, "belly": 0.85, "sag": 0.6, "genital": True,
                 "w": (2.9, 2.6, 1.65, 1.85, 1.85, 1.85, 1.85, 1.8, 1.65, 1.45),
                 "h": (2.7, 2.4, 1.75, 1.9, 1.9, 1.9, 1.9, 1.85, 1.7, 1.45)},
        "cerci": ({"y": 0.32, "z": 0.2, "L": 4.6, "r": 0.2, "d": (-1, 0.07, 0.0), "droop": 0.25, "leaf": 0.55, "flat": 0.4},
               {"y": 0.0, "z": -0.45, "L": 1.6, "r": 0.28, "d": (-1, 0, 0.12), "flat": 1.4, "droop": 0.0}),
        "hinge": {"fore": 2.3, "hind": -2.35, "y": 1.3},
        "wings": {
            "fore": {"L": 51.0, "tipR": 5.5, "tipc": 0.32, "sweep": 0.0, "nod": 0.45, "ptero": (0.79, 0.9), "cell": 0.8, "costal": 1.25, "veins": "aniso_fore",
                      "plan": ((0, 0.3, -1.4), (2.5, 0.5, -4.0), (6, 0.6, -6.5), (12, 0.65, -8.6), (22, 0.6, -9.7), (32, 0.4, -10.0), (40, 0.1, -9.6), (45.5, -0.2, -8.8))},
            "hind": {"L": 50.0, "tipR": 6.0, "tipc": 0.33, "sweep": 0.0, "nod": 0.4, "ptero": (0.8, 0.9), "cell": 0.85, "costal": 1.25, "veins": "aniso_hind",
                      "plan": ((0, 0.3, -1.8), (2, 0.5, -5.5), (5, 0.6, -10.5), (8, 0.65, -13.6), (12, 0.65, -14.2), (16, 0.62, -13.2), (22, 0.55, -12.0), (30, 0.4, -11.2), (38, 0.1, -10.3), (44, -0.2, -9.2))},
        },
        "wing_paint": {"membrane": (0.88, 0.78, 0.55, 0.11), "vein": (0.13, 0.1, 0.06, 0.93), "costa": (0.55, 0.45, 0.15),
                        "ptero": (0.6, 0.45, 0.2), "base": ((0.78, 0.52, 0.18), 0.32, 0.16), "rough": 0.22,
                        "film": (0.28, 320.0, 450.0), "sheen": ((1.05, 1.0, 0.96), 0.5, 0.05)},
        "legs": scaled_legs(1.28),
    },
    "haguro": {
        "paint": "haguro",
        "head": {"kind": "damsel", "width": 6.8, "eye_r": 1.35, "antenna": 2.4},
        "thorax": {"L": 6.4, "W": 4.0, "H": 5.0, "k": 0.75},
        "abd": {"L": 50.0, "segs": DAMSEL_SEGS, "belly": 0.95, "sag": 0.6, "genital": True,
                 "w": (1.25, 0.95, 0.72, 0.7, 0.7, 0.7, 0.72, 0.78, 0.8, 0.72),
                 "h": (1.3, 1.0, 0.76, 0.74, 0.74, 0.74, 0.76, 0.82, 0.84, 0.76)},
        "cerci": ({"y": 0.28, "z": 0.1, "L": 1.2, "r": 0.14, "d": (-1, -0.05, 0.02), "droop": 0.25, "curl": -0.35},
               {"y": 0.2, "z": -0.3, "L": 0.8, "r": 0.12, "d": (-1, 0.05, 0.0), "droop": 0.0}),
        "hinge": {"fore": 1.3, "hind": -1.35, "y": 0.7},
        "wings": {
            "fore": {"L": 41.0, "tipR": 7.0, "tipc": 0.46, "sweep": 0.0, "nod": 0.3, "ptero": None, "cell": 0.46, "costal": 0.75, "veins": "damsel",
                      "plan": ((0, 0.12, -0.6), (4, 0.25, -1.3), (7.5, 0.4, -2.2), (11, 0.55, -4.6), (16, 0.62, -7.6), (22, 0.6, -9.8), (28, 0.45, -11.0), (34, 0.2, -11.2))},
            "hind": {"L": 40.0, "tipR": 7.0, "tipc": 0.46, "sweep": 0.0, "nod": 0.3, "ptero": None, "cell": 0.46, "costal": 0.75, "veins": "damsel",
                      "plan": ((0, 0.12, -0.6), (4, 0.25, -1.3), (7.0, 0.4, -2.4), (10.5, 0.55, -5.0), (15, 0.62, -8.2), (21, 0.6, -10.4), (27, 0.45, -11.5), (33, 0.2, -11.6))},
        },
        "wing_paint": {"membrane": (0.05, 0.04, 0.035, 0.88), "vein": (0.018, 0.015, 0.012, 0.97), "costa": (0.018, 0.015, 0.012),
                        "ptero": None, "base": None, "rough": 0.3,
                        "film": None, "sheen": ((0.94, 1.01, 1.1), 0.35, 0.18)},
        "legs": scaled_legs(1.0, spine=0.75, front=(0.8, 3.4, 3.6, 1.4), mid=(0.8, 4.4, 4.6, 1.6), hind=(0.9, 5.8, 6.0, 1.8),
                         r=(0.3, 0.165, 0.125, 0.078)),
    },
}
SPECIES["shiokara_f"]["wings"] = SPECIES["shiokara_m"]["wings"]
ORDER = ("shiokara_m", "shiokara_f", "ginyanma", "haguro")


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out = os.path.join(ROOT, ".scratch", "dragonfly", "out")
    bake = os.path.join(ROOT, ".scratch", "dragonfly", "bake")
    species, views = "all", []
    i = 0
    while i < len(argv):
        a = argv[i]
        if a == "--out":
            out = argv[i + 1]
            i += 2
        elif a == "--bake":
            bake = argv[i + 1]
            i += 2
        elif a == "--species":
            species = argv[i + 1]
            i += 2
        elif a == "--views":
            i += 1
            while i < len(argv) and not argv[i].startswith("--"):
                views.append(argv[i])
                i += 1
        else:
            i += 1
    names = list(ORDER) if species == "all" else [s for s in species.split(",") if s]
    return os.path.abspath(out), names, views, os.path.abspath(bake)


def ss(e0, e1, x):
    t = min(max((x - e0) / (e1 - e0), 0.0), 1.0)
    return t * t * (3 - 2 * t)


def sgnpow(v, p):
    return math.copysign(abs(v) ** p, v)


def pchip(xs, ys, x):
    """Monotone cubic interpolation (Fritsch-Carlson) of the points (xs, ys) at x; no overshoot."""
    xs, ys = np.asarray(xs, float), np.asarray(ys, float)
    x = np.asarray(x, float)
    if len(xs) == 1:
        return np.full_like(x, ys[0])
    h = np.diff(xs)
    dl = np.diff(ys) / h
    m = np.zeros_like(ys)
    m[0], m[-1] = dl[0], dl[-1]
    for i in range(1, len(xs) - 1):
        if dl[i - 1] * dl[i] <= 0:
            m[i] = 0.0
        else:
            w1, w2 = 2 * h[i] + h[i - 1], h[i] + 2 * h[i - 1]
            m[i] = (w1 + w2) / (w1 / dl[i - 1] + w2 / dl[i])
    i = np.clip(np.searchsorted(xs, x) - 1, 0, len(xs) - 2)
    t = np.clip((x - xs[i]) / h[i], 0.0, 1.0)
    t2, t3 = t * t, t * t * t
    return (2 * t3 - 3 * t2 + 1) * ys[i] + (t3 - 2 * t2 + t) * h[i] * m[i] + (-2 * t3 + 3 * t2) * ys[i + 1] + (t3 - t2) * h[i] * m[i + 1]


# ---------------------------------------------------------------------------------------------
# Geometry


class Builder:
    """One bmesh for everything but the wings: a face attribute `node` says which glTF node a
    face goes to, the material index which part material bakes it; the abdomen's points carry
    `seg` (segment coordinate, S1 starts at 0), `jd` (mm to the nearest joint), `dors` (1 on top,
    -1 underneath) and `lat` (-1 to 1 across) for its markings."""

    def __init__(self):
        self.bm = bmesh.new()
        self.node = self.bm.faces.layers.int.new("node")
        self.attrs = {k: self.bm.verts.layers.float.new(k) for k in ("seg", "jd", "dors", "lat")}

    def vert(self, p, at=None):
        v = self.bm.verts.new((p[0] * MM, p[1] * MM, p[2] * MM))
        if at:
            for k, val in at.items():
                v[self.attrs[k]] = val
        return v

    def face(self, vs, node, mat):
        f = self.bm.faces.new(vs)
        f[self.node] = node
        f.material_index = mat
        f.smooth = True
        return f

    def loft(self, rings, node, mat, start=None, end=None, attrs=None, start_at=None, end_at=None):
        """Quads between rings of points (mm, all the same length), closed with a fan to the
        `start` and `end` apexes."""
        vs = [[self.vert(p, attrs[i][j] if attrs else None) for j, p in enumerate(r)] for i, r in enumerate(rings)]
        n = len(vs[0])
        for a, b in itertools.pairwise(vs):
            for k in range(n):
                self.face((a[k], a[(k + 1) % n], b[(k + 1) % n], b[k]), node, mat)
        for ring, apex, at, flip in ((vs[0], start, start_at, True), (vs[-1], end, end_at, False)):
            if apex is None:
                continue
            c = self.vert(apex, at)
            for k in range(n):
                f = (ring[k], ring[(k + 1) % n], c)
                self.face(f[::-1] if flip else f, node, mat)

    def ellipsoid(self, c, r, node, mat, nu=16, nv=10, shape=None, at=None):
        """An ellipsoid at c with radii r (mm); shape(direction) scales the radius; `at` sets the
        same attributes on all its points."""
        def pt(d):
            k = shape(d) if shape else 1.0
            return (c[0] + r[0] * d[0] * k, c[1] + r[1] * d[1] * k, c[2] + r[2] * d[2] * k)

        rings = []
        for i in range(1, nv):
            ph = math.pi * i / nv
            rings.append([pt((math.sin(ph) * math.cos(2 * math.pi * k / nu), math.sin(ph) * math.sin(2 * math.pi * k / nu), math.cos(ph))) for k in range(nu)])
        attrs = [[at] * nu for _ in rings] if at else None
        self.loft(rings, node, mat, start=pt((0, 0, 1)), end=pt((0, 0, -1)), attrs=attrs, start_at=at, end_at=at)

    def tube(self, pts, radii, node, mat, sides=5, tangents=None, flat=1.0, ref=(0.0, 0.0, 1.0), start_cap=0.5, end_cap=0.8):
        """Rings of `sides` points round a polyline (mm), carried along by parallel transport;
        `flat` scales the rings across `ref`."""
        P = [Vector(p) for p in pts]
        if tangents is None:
            tangents = [(P[min(i + 1, len(P) - 1)] - P[max(i - 1, 0)]).normalized() for i in range(len(P))]
        T = [Vector(t).normalized() for t in tangents]
        u = Vector(ref) - T[0] * Vector(ref).dot(T[0])
        if u.length < 1e-6:
            u = T[0].orthogonal()
        u.normalize()
        rings = []
        prev = T[0]
        for p, t, r in zip(P, T, radii):
            u = prev.rotation_difference(t) @ u
            u = (u - t * u.dot(t)).normalized()
            v = t.cross(u)
            prev = t
            rings.append([tuple(p + (u * math.cos(a) * flat + v * math.sin(a)) * r) for a in (2 * math.pi * k / sides for k in range(sides))])
        start = tuple(P[0] - T[0] * radii[0] * start_cap) if start_cap is not None else None
        end = tuple(P[-1] + T[-1] * radii[-1] * end_cap)
        self.loft(rings, node, mat, start=start, end=end)

    def spike(self, base, d, length, r, node, mat):
        """A three-sided spine from `base` along `d`."""
        d = Vector(d).normalized()
        u = d.orthogonal().normalized()
        v = d.cross(u)
        b = [self.vert(base + (u * math.cos(a) + v * math.sin(a)) * r) for a in (0.0, 2.094, 4.189)]
        tip = self.vert(base + d * length)
        for k in range(3):
            self.face((b[k], b[(k + 1) % 3], tip), node, mat)
        self.face((b[2], b[1], b[0]), node, mat)


def build_thorax(B, sp, G):
    """The pterothorax as a superellipsoid sheared so its top (the wing bases) sits back and its
    bottom (the legs) forward, narrower below; the prothorax as a collar in front; a sclerite
    lump at each wing's hinge. Records the neck, the abdomen joint and the lowest point in G."""
    T = sp["thorax"]
    L, W, H, k = T["L"], T["W"], T["H"], T["k"]
    zc = -H / 2 + 0.35
    xc = k * H / 2
    G.update(xc=xc, zc=zc)
    nu = 28
    # Rings at constant u lie along the slant, as the pleural sutures do; extra rings flank each
    # suture so its groove is modeled, not only painted.
    extra = [s + d for s in SUTURES for d in (-0.075, -0.035, 0.0, 0.035, 0.075)]
    base = [u for u in np.linspace(1, -1, 17)[1:-1] if min(abs(u - e) for e in extra) > 0.03]
    us = sorted(base + extra, reverse=True)
    depth = 0.17 * L / 8.4  # mm
    rings, pts = [], []
    for u in us:
        pe = 2.7 if u > 0 else 2.1
        prof = (1 - abs(u) ** pe) ** (1 / pe)
        x0 = xc + u * L / 2
        gs = [math.exp(-(((u - s) / 0.032) ** 2)) for s in SUTURES]
        # Each plate between two sutures bulges a little, so the panels read as separate.
        panel = 1.0 - max(math.exp(-(((u - s) / 0.13) ** 2)) for s in SUTURES)
        ring = []
        for j in range(nu):
            th = 2 * math.pi * j / nu
            sy, cz = math.sin(th), math.cos(th)
            y = W / 2 * prof * sgnpow(sy, 2 / 3.1)
            z = H / 2 * prof * sgnpow(cz, 2 / 2.9)
            y *= 0.74 + 0.26 * ss(-1.0, 0.5, cz)
            # A low dorsal crest between the wing bases, and a slightly fuller front (mesepisternum).
            z += 0.25 * math.exp(-((y / 0.8) ** 2)) * max(cz, 0.0) * prof
            # Sutures and plates on the sides (the pleura), fading out below and at the wing roots.
            side = ss(0.3, 0.75, abs(sy)) * ss(-0.75, -0.35, cz) * ss(0.85, 0.55, cz) * prof
            # The humeral suture is the deepest; the interpleural is incomplete, fading out
            # halfway down the side, as in most Anisoptera; the metapleural is in between.
            groove = max(gs[0], gs[1] * 0.6 * (1 - 0.85 * math.exp(-(((cz - 0.05) / 0.28) ** 2))), gs[2] * 0.75)
            d = side * (0.35 * depth * panel - depth * groove)
            rr = math.hypot(y, z) + 1e-9
            y, z = y + d * y / rr, z + d * z / rr
            p = (x0 - k * z, y, zc + z)
            ring.append(p)
            pts.append(p)
        rings.append(ring)
    B.loft(rings, BODY, M_THORAX, start=(xc + L / 2, 0.0, zc), end=(xc - L / 2, 0.0, zc))
    P = np.array(pts)
    zn = zc + 0.2 * H
    x_front = P[np.abs(P[:, 2] - zn) < 0.5][:, 0].max()
    zj = zc + 0.22 * H
    x_back = P[np.abs(P[:, 2] - zj) < 0.5][:, 0].min()
    low = P[np.argmin(P[:, 2])]
    G["bottom"] = Vector((xc + k * H / 2, 0.0, low[2]))
    # Prothorax: a short collar between the synthorax and the head.
    pr = (0.85 * L / 8.4, 0.27 * W, 0.2 * H)
    B.ellipsoid((x_front - 0.25 * pr[0], 0.0, zn - 0.75 * pr[2]), pr, BODY, M_THORAX, nu=12, nv=8)
    G["neck"] = Vector((x_front + 0.55 * pr[0], 0.0, zn))
    G["joint"] = Vector((x_back + 0.5, 0.0, zj))
    # Wing-root sclerites.
    hg = sp["hinge"]
    for x in (hg["fore"], hg["hind"]):
        for s in (1, -1):
            B.ellipsoid((x, s * hg["y"], -0.2), (0.6 * L / 8.4, 0.5 * W / 5.8, 0.24), BODY, M_THORAX, nu=8, nv=5)


# The face in profile, top down, as rows (z, x of the front, half-width, region): for the
# dragonflies in fractions of the eye radii (erz, erx, ery) from the head's center, for the
# damselfly in mm. The region runs 0-1 over the frons, 1-2 the postclypeus, 2-3 the
# anteclypeus, 3-4 the labrum; the grooves between them fall on the whole numbers.
FACE_ANISO = (
    (0.16, 0.55, 0.28, 0.0), (0.06, 0.82, 0.5, 0.05), (-0.06, 0.98, 0.66, 0.2), (-0.2, 1.06, 0.76, 0.45),
    (-0.34, 1.07, 0.79, 0.7), (-0.45, 1.04, 0.78, 0.88), (-0.52, 1.01, 0.76, 1.0), (-0.57, 1.0, 0.75, 1.25),
    (-0.65, 0.985, 0.72, 1.7), (-0.7, 0.967, 0.69, 2.0), (-0.74, 0.962, 0.67, 2.5), (-0.78, 0.947, 0.655, 3.0),
    (-0.82, 0.947, 0.645, 3.3), (-0.89, 0.932, 0.63, 3.6), (-0.95, 0.87, 0.58, 3.85), (-0.99, 0.76, 0.46, 4.0),
)
FACE_DAMSEL = (
    (0.7, 0.7, 0.55, 0.0), (0.45, 1.05, 0.85, 0.1), (0.15, 1.24, 0.98, 0.4), (-0.15, 1.28, 1.0, 0.7),
    (-0.4, 1.23, 0.96, 0.92), (-0.52, 1.18, 0.93, 1.0), (-0.62, 1.16, 0.89, 1.4), (-0.76, 1.13, 0.84, 1.8),
    (-0.84, 1.1, 0.8, 2.0), (-0.9, 1.09, 0.77, 2.5), (-0.98, 1.06, 0.75, 3.0), (-1.06, 1.07, 0.75, 3.3),
    (-1.2, 1.05, 0.72, 3.6), (-1.32, 0.98, 0.66, 3.85), (-1.4, 0.86, 0.5, 4.0),
)


def face_loft(B, c, rows, xb, n=18, p=2.25):
    """The face as one shell lofted down through horizontal rings: each ring a superellipse in
    plan, broad and flat across the front and round at the sides, reaching back to xb inside the
    head. Its points carry the region in `seg` and the side (-1 to 1) in `lat` for the paint."""
    rings, attrs = [], []
    for z, xf, wy, reg in rows:
        cx, dx = (xf + xb) / 2, (xf - xb) / 2
        ring, at = [], []
        for j in range(n):
            th = 2 * math.pi * j / n
            co, si = math.cos(th), math.sin(th)
            e = 2 / p if co > 0 else 1.0
            ring.append((c.x + cx + dx * sgnpow(co, e), c.y + wy * sgnpow(si, e), c.z + z))
            at.append({"seg": reg, "lat": si})
        rings.append(ring)
        attrs.append(at)
    (z0, x0, _w0, r0), (z1, x1, _w1, r1) = rows[0], rows[-1]
    B.loft(rings, HEAD, M_FACE, start=(c.x + (x0 + xb) / 2, c.y, c.z + z0 + 0.08), end=(c.x + 0.45 * x1 + 0.55 * xb, c.y, c.z + z1 - 0.06),
           attrs=attrs, start_at={"seg": r0, "lat": 0.0}, end_at={"seg": r1, "lat": 0.0})


def mandibles(B, c, base, inward, down, fwd, r):
    """The mandibles' tips showing below the labrum's corners: short curved teeth closing
    toward the midline."""
    for s in (1, -1):
        b = c + Vector((base[0], s * base[1], base[2]))
        pts = [b, b + Vector((fwd, -s * 0.45 * inward, -0.6 * down)), b + Vector((1.35 * fwd, -s * inward, -down))]
        B.tube(pts, (r, 0.7 * r, 0.25 * r), HEAD, M_FACE, sides=5, start_cap=0.5, end_cap=0.8)


def build_head(B, sp, G):
    """Anisoptera: two big compound eyes meeting along the top, the face below their seam as one
    sculpted shell (the frons bulging forward, then postclypeus, anteclypeus and labrum, each a
    plate receding a little under the one above, the sutures between them fine grooves in the
    normal map), the mandibles' tips at the labrum's corners, the labium under
    the mouth, the occiput behind. Damselfly: a transverse capsule with an eye on each end and the
    same face in front. Records each eye's points and center in G["uv_boost"], so the atlas can
    give them more of its area."""
    Hd = sp["head"]
    N = G["neck"]
    G.setdefault("uv_boost", [])

    def boosted(fn, center, k):
        v0 = len(B.bm.verts)
        fn()
        G["uv_boost"].append((v0, len(B.bm.verts), Vector(center), k))

    if Hd["kind"] == "aniso":
        erx, ery, erz = Hd["eye_r"]
        ey = Hd["eye_y"]
        c = N + Vector((0.92 * erx, 0.0, 0.15 * erz))
        G["head_c"] = c
        G["eye_c"] = c + Vector((0.0, 0.0, Hd["eye_z"]))
        G["eye_r"] = (erx, ery, erz)

        def eye_shape(d):
            # Flatter behind (the occiput), fuller in front.
            return 1.0 - 0.12 * max(-d[0], 0.0) ** 2 + 0.03 * max(d[0], 0.0)

        for s in (1, -1):
            ec = c + Vector((0.0, s * ey, Hd["eye_z"]))
            boosted(lambda ec=ec: B.ellipsoid(ec, (erx, ery, erz), HEAD, M_EYE, nu=26, nv=16, shape=eye_shape), ec, 1.5)
        rows = [(z * erz, x * erx, w * ery, r) for z, x, w, r in FACE_ANISO]
        boosted(lambda: face_loft(B, c, rows, 0.1 * erx), c, 1.25)
        v0 = len(B.bm.verts)
        mandibles(B, c, (0.66 * erx, 0.46 * ery, -0.93 * erz), 0.14 * ery, 0.07 * erz, 0.08 * erx, 0.15 * erx / 2.3)
        mand = (v0, len(B.bm.verts))
        B.ellipsoid(c + Vector((0.36 * erx, 0.0, -1.0 * erz)), (0.46 * erx, 0.5 * ery, 0.15 * erz), HEAD, M_FACE, nu=14, nv=6, at={"seg": 4.5})
        B.ellipsoid(c + Vector((-0.45 * erx, 0.0, -0.05 * erz)), (0.35 * erx, 0.9 * ery, 0.72 * erz), HEAD, M_FACE, nu=12, nv=8, at={"seg": -1.0})
        # The vertex, a small bump in front of the eyes' seam carrying the ocelli.
        B.ellipsoid(c + Vector((0.5 * erx, 0.0, 0.3 * erz)), (0.25 * erx, 0.3 * ery, 0.2 * erz), HEAD, M_FACE, nu=10, nv=6, at={"seg": -0.5})
        ab = c + Vector((0.92 * erx, 0.0, 0.1 * erz))
        G["face_x"] = c.x + 1.0 * erx
    else:
        width, er = Hd["width"], Hd["eye_r"]
        c = N + Vector((1.15, 0.0, 0.35))
        G["head_c"] = c
        ey = width / 2 - er
        G["eye_c"] = c + Vector((0.05, 0.0, 0.25))
        G["eye_r"] = (er, er, er)
        B.ellipsoid(c, (1.1, ey, 1.2), HEAD, M_FACE, nu=20, nv=10, at={"seg": -1.0})
        for s in (1, -1):
            ec = c + Vector((0.05, s * ey, 0.25))
            boosted(lambda ec=ec: B.ellipsoid(ec, (er, er * 0.95, er), HEAD, M_EYE, nu=22, nv=13), ec, 1.5)
        boosted(lambda: face_loft(B, c, FACE_DAMSEL, 0.0), c, 1.25)
        v0 = len(B.bm.verts)
        mandibles(B, c, (0.82, 0.56, -1.3), 0.2, 0.08, 0.08, 0.12)
        mand = (v0, len(B.bm.verts))
        B.ellipsoid(c + Vector((0.45, 0.0, -1.42)), (0.6, 0.75, 0.24), HEAD, M_FACE, nu=14, nv=6, at={"seg": 4.5})
        ab = c + Vector((0.9, 0.0, 0.55))
        G["face_x"] = c.x + 1.4
    B.bm.verts.ensure_lookup_table()
    for i in range(*mand):
        B.bm.verts[i][B.attrs["seg"]] = 5.0
    # Antennae: a stout scape and pedicel, then a bristle.
    for s in (1, -1):
        base = ab + Vector((0.0, s * 0.3, 0.0))
        d = Vector((0.85, s * 0.15, 0.5)).normalized()
        L = Hd["antenna"]
        pts = [base, base + d * 0.25 * L, base + d * 0.4 * L, base + (d + Vector((0.25, 0, -0.1))).normalized() * L]
        B.tube(pts, (0.12, 0.1, 0.06, 0.02), HEAD, M_LEG, sides=5)


def section(c, w, h, belly, keel, n=12, bump=0.0):
    """One ring of the abdomen: a superellipse w by h (half sizes, mm) at c, flatter beneath
    (`belly`), with a dorsal carina (`keel`) and a ventral lump (`bump`, the male's genitalia on
    S2). Returns (points, attributes)."""
    pts, at = [], []
    for j in range(n):
        th = 2 * math.pi * j / n
        s, co = math.sin(th), math.cos(th)
        y = w * sgnpow(s, 2 / 2.3)
        z = h * sgnpow(co, 2 / 2.3)
        if co < 0:
            z *= belly
            z -= bump * h * max(-co, 0.0) ** 3
        a = th if th <= math.pi else 2 * math.pi - th
        z += keel * h * math.exp(-(a * a) / 0.12)
        pts.append((c.x, c.y + y, c.z + z))
        at.append({"dors": co, "lat": s})
    return pts, at


def build_abdomen(B, sp, G):
    """Ten segments along a gently sagging spine from the joint, each tucked in at its front,
    full in the middle, a little flared at its hind margin and pinched at the joint."""
    A = sp["abd"]
    fr = np.array(A["segs"], float)
    fr = fr / fr.sum() * A["L"]
    edges = np.concatenate([[0.0], np.cumsum(fr)])
    mids = (edges[:-1] + edges[1:]) / 2
    J = G["joint"]

    def spine(t):
        u = min(max(t / A["L"], 0.0), 1.0)
        return Vector((J.x - t, 0.0, J.z - 0.025 * t - A["sag"] * math.sin(math.pi * u)))

    rings, attrs = [], []

    def ring(t, sc, seg, jd, bump=0.0):
        w = float(np.interp(t, mids, A["w"])) * sc
        h = float(np.interp(t, mids, A["h"])) * sc
        pts, at = section(spine(t), w, h, A["belly"], 0.07, bump=bump)
        for d in at:
            d.update(seg=seg, jd=jd)
        rings.append(pts)
        attrs.append(at)

    ring(-1.2, 0.8, -0.3, 1.2)
    ring(-0.5, 0.95, -0.12, 0.5)
    stations = ((0.0, 0.92), (0.07, 0.97), (0.45, 1.0), (0.88, 1.01), (0.96, 0.985))
    for k in range(10):
        for f, sc in stations:
            if k == 0 and f == 0.0:
                sc = 1.0
            t = edges[k] + f * fr[k]
            jd = min(f, 1 - f) * fr[k]
            bump = 0.2 * ss(0.1, 0.5, f) * ss(1.0, 0.6, f) if (k == 1 and A["genital"]) else 0.0
            ring(t, sc, k + f, jd, bump)
    end = spine(edges[-1])
    ring(edges[-1], 0.82, 10.0, 0.0)
    B.loft(rings, ABDOMEN, M_ABD, start=None, end=tuple(end + Vector((-0.25, 0, 0))), attrs=attrs, end_at={"seg": 10.0, "jd": 0.0, "dors": 0.0, "lat": 0.0})
    # Close the front end inside the thorax.
    B.loft([rings[0]], ABDOMEN, M_ABD, start=tuple(spine(-1.6)))
    G["tail"] = end
    G["tip_r"] = float(np.interp(edges[-1], mids, A["w"]))
    # Appendages: the cerci, and the epiproct (or paraprocts) below.
    for c in sp["cerci"]:
        sides = (1, -1) if c["y"] > 0 else (0,)
        for s in sides:
            base = end + Vector((0.35, s * c["y"], c["z"]))
            d = Vector((c["d"][0], s * c["d"][1], c["d"][2])).normalized()
            n = 6
            pts, rad = [], []
            for i in range(n):
                f = i / (n - 1)
                side = Vector((0, s, 0)) * c.get("curl", 0.0) * f * f * c["L"]
                p = base + d * (f * c["L"]) + Vector((0, 0, -c["droop"] * f * f)) + side
                pts.append(p)
                if "leaf" in c:
                    r = c["r"] + (c["leaf"] - c["r"]) * math.sin(math.pi * min(f * 1.15, 1.0)) ** 0.8 * (1 - f ** 4)
                else:
                    r = c["r"] * (1 - 0.65 * f)
                rad.append(max(r, 0.03))
            B.tube(pts, rad, ABDOMEN, M_CERCI, sides=6, flat=c.get("flat", 1.0) if "leaf" not in c else 1.0, ref=(0, 0, 1), start_cap=None, end_cap=0.6)


# Each leg segment's radius profile as (fraction along it, radius factor): the coxa and
# trochanter in one piece, the femur swelling past its base and thinning to the knee, the tibia
# slenderer, and three tarsomeres, the last the longest.
LEG_PROFILE = (
    ((0.0, 1.0), (0.45, 1.06), (0.72, 0.8), (0.95, 0.86)),
    ((0.0, 0.78), (0.1, 0.98), (0.32, 1.02), (0.66, 0.9), (0.9, 0.78), (1.0, 0.72)),
    ((0.0, 0.74), (0.07, 0.92), (0.45, 0.88), (0.85, 0.76), (1.0, 0.72)),
)
TARSOMERES = ((0.0, 0.22, 1.0), (0.22, 0.5, 0.92), (0.5, 1.0, 0.84))  # (from, to, radius factor)


def leg(B, node, J, rad, spine_len):
    """One leg along its joints J (base, coxa end, knee, ankle, tip): coxa, femur and tibia as
    separate tapered tubes of seven or eight sides whose rounded ends overlap into knobbed
    joints; three tarsomeres; two rows of spines on the flexor sides of femur and tibia, longer
    toward the tip, as the basket a dragonfly catches prey with; and a pair of curved claws."""
    dirs = [(J[i + 1] - J[i]).normalized() for i in range(4)]
    for i, (prof, sides) in enumerate(zip(LEG_PROFILE, (7, 8, 8))):
        a, b = J[i], J[i + 1]
        v0 = len(B.bm.verts)
        B.tube([a + (b - a) * f for f, _ in prof], [rad[i] * k for _, k in prof], node, M_LEG, sides=sides,
               tangents=[dirs[i]] * len(prof), start_cap=0.55, end_cap=0.55)
        if i == 0:
            # The coxa takes the body's color in the paint (seg 1); the rest of the leg is dark.
            B.bm.verts.ensure_lookup_table()
            for vi in range(v0, len(B.bm.verts)):
                B.bm.verts[vi][B.attrs["seg"]] = 1.0
    a, b = J[3], J[4]
    for f0, f1, k in TARSOMERES:
        p0, p1 = a + (b - a) * f0, a + (b - a) * f1
        r = rad[3] * k
        B.tube([p0, p0 + (p1 - p0) * 0.2, p1], [0.82 * r, r, 0.86 * r], node, M_LEG, sides=6, tangents=[dirs[3]] * 3, start_cap=0.5, end_cap=0.6)
    _dc, df, dt, ds = dirs
    down = Vector((0, 0, -1))

    def inner(along, toward):
        v = toward - along * toward.dot(along)
        if v.length < 0.15:
            v = down - along * down.dot(along)
        return v.normalized()

    fin = inner(df, dt)
    tin = inner(dt, -df)
    for seg, (a, b), d, n_in, fracs, r, k in (
        (1, (J[1], J[2]), df, fin, (0.3, 0.45, 0.6, 0.75, 0.88), rad[1], 0.6),
        (2, (J[2], J[3]), dt, tin, (0.14, 0.28, 0.42, 0.56, 0.7, 0.84), rad[2], 1.0),
    ):
        for row in (-0.6, 0.6):
            n_row = (n_in * math.cos(row) + d.cross(n_in) * math.sin(row)).normalized()
            for i, f in enumerate(fracs):
                f = f + (0.035 if row > 0 else -0.01)
                base = a + (b - a) * f + n_row * r * 0.78
                sd = (n_row * 0.62 + d * 0.78).normalized()
                B.spike(base, sd, spine_len * k * (0.65 + 0.55 * f), r * 0.15, node, M_LEG)
    # The claws: a pair at the tip of the last tarsomere, curving down and apart.
    side = ds.cross(down)
    side = side.normalized() if side.length > 1e-6 else Vector((0, 1, 0))
    r3 = rad[3]
    tip = J[4] - ds * r3 * 0.3
    for s in (1, -1):
        sv = side * s
        pts = [tip, tip + ds * 1.3 * r3 + sv * 0.35 * r3 + down * 0.8 * r3, tip + ds * 1.75 * r3 + sv * 0.55 * r3 + down * 3.2 * r3]
        B.tube(pts, (0.36 * r3, 0.24 * r3, 0.06 * r3), node, M_LEG, sides=4, start_cap=None, end_cap=0.5)


def ik(C, A, l1, l2, pole):
    """Two-bone IK: the knee for a femur l1 from C and tibia l2 to A, bending toward `pole`."""
    d = A - C
    dist = min(d.length, (l1 + l2) * 0.995)
    dn = d.normalized()
    ca = (l1 * l1 + dist * dist - l2 * l2) / (2 * l1 * dist)
    a = math.acos(min(max(ca, -1.0), 1.0))
    p = (pole - dn * pole.dot(dn)).normalized()
    K = C + (dn * math.cos(a) + p * math.sin(a)) * l1
    return K, C + dn * dist


def build_legs(B, sp, G, node, pose):
    Lg = sp["legs"]
    T = sp["thorax"]
    B0 = G["bottom"]
    plane = B0.z + Lg["perch"]["z"]
    for li, pair in enumerate(("front", "mid", "hind")):
        lens = Lg[pair]
        cx, cy, cz = Lg["coxa"][li]
        for s in (1, -1):
            base = Vector((B0.x + cx * T["L"], s * cy * T["W"], B0.z + cz * T["H"]))
            if pose == "flight":
                dirs = [Vector((d[0], s * d[1], d[2])).normalized() for d in Lg["flight"][pair]]
                J = [base]
                for d, ln in zip(dirs, lens):
                    J.append(J[-1] + d * ln)
            else:
                C = base + Vector((0.15, s * 0.35, -1.0)).normalized() * lens[0]
                ax, ay = Lg["perch"]["ankle"][li]
                A = Vector((B0.x + ax, s * ay, plane + Lg["r"][3]))
                pole = Vector(Lg["perch"]["pole"][li])
                pole.y *= s
                K, A = ik(C, A, lens[1], lens[2], pole)
                tx, ty = Lg["perch"]["tarsus"][li]
                td = Vector((tx, s * ty, 0.0)).normalized()
                tip = A + td * lens[3]
                tip.z = plane + Lg["r"][3] * 0.6
                J = [base, C, K, A, tip]
            leg(B, node, J, Lg["r"], Lg["spine"])


# ---------------------------------------------------------------------------------------------
# Body materials (Cycles node materials, baked)


def sep(t, sock):
    nd = t.new("ShaderNodeSeparateXYZ")
    t.feed(nd.inputs[0], sock)
    return nd.outputs[0], nd.outputs[1], nd.outputs[2]


def absf(t, x):
    return t.math("ABSOLUTE", x)


def sub(t, a, b):
    return t.math("SUBTRACT", a, b)


def band(t, x, c, half, soft):
    """1 within `half` of c, fading out over `soft`."""
    return t.smooth(absf(t, sub(t, x, c)), half + soft, half)


def smoothv(t, x, lo, hi):
    """Smoothstep whose edges may be sockets."""
    nd = t.new("ShaderNodeMapRange", interpolation_type="SMOOTHSTEP", clamp=True)
    t.feed(nd.inputs["Value"], x)
    t.feed(nd.inputs["From Min"], lo)
    t.feed(nd.inputs["From Max"], hi)
    return nd.outputs["Result"]


def maxf(t, *xs):
    acc = xs[0]
    for x in xs[1:]:
        acc = t.math("MAXIMUM", acc, x)
    return acc


def voronoi_edge(t, scale):
    nd = t.new("ShaderNodeTexVoronoi", feature="DISTANCE_TO_EDGE")
    t.feed(nd.inputs["Vector"], t.pos)
    nd.inputs["Scale"].default_value = scale
    return nd.outputs["Distance"]


def new_mat(name):
    m = bpy.data.materials.new(name)
    return m, Nodes(m, uv="bake")


def paint_thorax(sp, G):
    m, t = new_mat("thorax")
    X, Y, Z = sep(t, t.pos)
    _NX, NY, NZ = sep(t, t.normal)
    T = sp["thorax"]
    k, L = T["k"], T["L"] * MM
    zc, xc = G["zc"] * MM, G["xc"] * MM
    w = t.add(X, t.mul(sub(t, Z, zc), k))  # along the thorax's slant
    ay = absf(t, Y)
    side = t.smooth(absf(t, NY), 0.25, 0.7)
    under = t.smooth(NZ, -0.35, -0.8)
    hum = band(t, w, xc + 0.2 * L, 0.00016, 0.00012)
    mid = band(t, w, xc - 0.04 * L, 0.0001, 0.0001)
    # The interpleural suture is incomplete: it fades out halfway down, as the groove does.
    hm = T["H"] * MM
    mid_full = mid  # the female's black stripe follows the whole suture
    mid = t.mul(mid, t.lin(band(t, Z, zc + 0.025 * hm, 0.08 * hm, 0.14 * hm), -0.85 * 0.6, 0.6))
    post = band(t, w, xc - 0.27 * L, 0.0001, 0.0001)
    sut = t.mul(maxf(t, hum, mid, post), side)
    carina = t.mul(t.smooth(ay, 0.00016, 0.00005), t.smooth(NZ, -0.3, 0.2))
    dust = t.noise(9000.0, 2.0)
    grain = t.noise(6000.0, 3.0)
    roots = t.mul(t.smooth(Z, -0.0012, 0.0), t.smooth(ay, 0.0, 0.0012))  # the wing-root area on top
    fuzz = t.smooth(t.noise(4000.0, 1.0, (1.0, 1.0, 3.0)), 0.5, 0.8)
    fine = t.noise(16000.0, 2.0)
    height = t.add(t.mul(sut, -0.8), t.mul(grain, 0.15), t.mul(carina, 0.3), t.mul(fuzz, 0.25), t.mul(fine, 0.12))
    # The modeled grooves and the joints at the coxae, darkened a little by their occlusion.
    crev = t.crevice(0.0007)
    metal = 0.0
    p = sp["paint"]
    if p == "shiokara_m":
        dark = (0.03, 0.028, 0.026)
        pruin = (0.2, 0.26, 0.33)
        cov = t.lin(side, -0.2, 0.88)
        cov = t.mul(cov, t.lin(sut, -0.4, 1.0))
        cov = t.mul(cov, t.lin(under, -0.85, 1.0))
        cov = t.mul(cov, t.lin(roots, -0.6, 1.0))
        cov = t.mul(cov, t.lin(t.smooth(dust, 0.25, 0.75), 0.15, 0.85))
        cov = t.mul(cov, t.lin(t.noise(300.0, 2.0), 0.2, 0.9))
        cov = t.math("ADD", cov, 0.0, clamp=True)
        color = t.mix(cov, dark, pruin)
        rough = t.mixf(cov, 0.35, 0.88)
        height = t.add(height, t.mul(t.mul(dust, cov), 0.12))
    elif p == "shiokara_f":
        straw = (0.42, 0.3, 0.075)
        black = (0.014, 0.012, 0.01)
        humw = t.mul(band(t, w, xc + 0.2 * L, 0.00035, 0.0001), side)
        lines = maxf(t, humw, t.mul(maxf(t, mid_full, post), side), carina, t.mul(roots, 0.8))
        color = t.mix(lines, straw, black)
        color = t.mix(t.mul(under, 0.6), color, (0.36, 0.28, 0.12))
        color = t.scale(color, t.lin(grain, 0.2, 0.9))
        rough = t.mixf(lines, 0.45, 0.35)
    elif p == "ginyanma":
        # Not one flat green: a deeper green on the front plates, yellower low on the sides,
        # mottled at two scales, olive in the sutures, with a fine matte grain and short pale
        # hairs on the front, so the light breaks up instead of sliding off a plastic shell.
        mott = t.smooth(t.noise(450.0, 3.0), 0.3, 0.7)
        color = t.mix(mott, (0.15, 0.36, 0.03), (0.23, 0.45, 0.04))
        front = t.smooth(t.math("ABSOLUTE", NY), 0.55, 0.2)
        color = t.mix(t.mul(t.mul(front, t.smooth(NZ, -0.2, 0.4)), 0.6), color, (0.11, 0.3, 0.035))
        color = t.mix(t.mul(t.smooth(Z, zc + 0.0002, zc - 0.0025), side), color, (0.3, 0.46, 0.06))
        color = t.mix(t.mul(under, 0.7), color, (0.33, 0.43, 0.08))
        color = t.mix(t.mul(roots, 0.7), color, (0.1, 0.07, 0.025))
        color = t.mix(t.mul(sut, 0.6), color, (0.05, 0.08, 0.015))
        hair = t.mul(t.smooth(t.noise(5000.0, 1.0, (1.0, 1.0, 2.5)), 0.62, 0.75), front)
        color = t.mix(t.mul(hair, 0.35), color, (0.4, 0.45, 0.25))
        color = t.scale(color, t.lin(grain, 0.3, 0.82))
        color = t.scale(color, t.lin(t.smooth(t.noise(1500.0, 2.0), 0.2, 0.8), 0.18, 0.86))
        rough = t.add(t.lin(grain, 0.2, 0.38), t.mul(sut, 0.15), t.mul(hair, 0.2))
        height = t.add(height, t.mul(hair, 0.2), t.mul(t.noise(3000.0, 3.0), 0.12))
    else:  # haguro
        color = t.mix(t.smooth(t.noise(800.0, 2.0), 0.3, 0.7), (0.012, 0.035, 0.022), (0.02, 0.075, 0.045))
        rough = t.lin(grain, 0.1, 0.27)
        metal = 0.75
    color = t.scale(color, t.lin(crev, -0.45, 1.0))
    normal = t.bump(height, 1.0, 0.00004)
    t.finish(color, rough, metal, normal)
    return m, t


def paint_face(sp, G):
    """The face by region (`seg`, from face_loft): the frons, the two clypeal plates and the
    labrum, a dark line in each groove between them, the labrum's dark lower margin, the
    mandibles' dark tips; the occiput (seg -1), the vertex (-0.5) and the labium (4.5) apart."""
    m, t = new_mat("face")
    seg = t.attr("seg")
    grain = t.noise(7000.0, 3.0)
    hairs = t.smooth(t.noise(2500.0, 1.0), 0.55, 0.75)
    on_face = t.mul(t.smooth(seg, -0.15, -0.02), t.smooth(seg, 4.15, 4.05))
    groove = t.mul(maxf(t, band(t, seg, 1.0, 0.035, 0.05), band(t, seg, 2.0, 0.03, 0.05), band(t, seg, 3.0, 0.035, 0.05)), on_face)
    frons = t.mul(t.smooth(seg, -0.15, -0.02), t.smooth(seg, 1.05, 0.95))
    frons_top = t.mul(t.smooth(seg, -0.15, -0.02), t.smooth(seg, 0.4, 0.15))
    postcl = t.mul(t.smooth(seg, 0.95, 1.05), t.smooth(seg, 2.05, 1.95))
    antecl = t.mul(t.smooth(seg, 1.95, 2.05), t.smooth(seg, 3.05, 2.95))
    labrum = t.mul(t.smooth(seg, 2.95, 3.05), t.smooth(seg, 4.15, 4.05))
    margin = t.mul(t.smooth(seg, 3.72, 3.9), t.smooth(seg, 4.15, 4.05))
    labium = band(t, seg, 4.5, 0.1, 0.1)
    mand = t.smooth(seg, 4.8, 4.95)
    height = t.add(t.mul(grain, 0.2), t.mul(hairs, 0.15), t.mul(groove, -0.9), t.mul(t.mul(frons, t.noise(1800.0, 2.0)), 0.25))
    metal = 0.0
    rough = t.add(t.lin(grain, 0.12, 0.32), t.mul(groove, 0.2))
    p = sp["paint"]
    # back (occiput), frons, frons top, postclypeus, anteclypeus, labrum, labium
    pal = {
        "shiokara_m": ((0.025, 0.025, 0.025), (0.17, 0.18, 0.17), (0.03, 0.03, 0.03), (0.22, 0.21, 0.17), (0.3, 0.28, 0.2), (0.2, 0.17, 0.11), (0.3, 0.27, 0.18)),
        "shiokara_f": ((0.28, 0.2, 0.06), (0.5, 0.4, 0.15), (0.3, 0.2, 0.06), (0.52, 0.42, 0.16), (0.56, 0.47, 0.2), (0.55, 0.44, 0.18), (0.5, 0.42, 0.2)),
        "ginyanma": ((0.2, 0.3, 0.04), (0.3, 0.47, 0.05), (0.015, 0.015, 0.012), (0.38, 0.47, 0.09), (0.45, 0.45, 0.12), (0.5, 0.42, 0.1), (0.45, 0.42, 0.15)),
        "haguro": ((0.012, 0.03, 0.02), (0.016, 0.045, 0.03), (0.012, 0.03, 0.02), (0.016, 0.045, 0.03), (0.02, 0.05, 0.035), (0.018, 0.04, 0.03), (0.02, 0.035, 0.03)),
    }[p]
    back, fr, frt, pc, ac, lb, lm = pal
    color = t.mix(frons, back, fr)
    color = t.mix(frons_top, color, frt)
    color = t.mix(postcl, color, pc)
    color = t.mix(antecl, color, ac)
    color = t.mix(labrum, color, lb)
    color = t.mix(labium, color, lm)
    dark = (0.01, 0.009, 0.008) if p != "haguro" else (0.008, 0.015, 0.01)
    color = t.mix(maxf(t, t.mul(groove, 0.35), t.mul(margin, 0.85)), color, dark)
    color = t.mix(mand, color, (0.012, 0.009, 0.006))
    if p == "haguro":
        color = t.scale(color, t.lin(t.smooth(t.noise(900.0, 2.0), 0.3, 0.7), 0.5, 0.75))
        metal = t.mixf(groove, 0.6, 0.2)
        rough = t.lin(grain, 0.1, 0.24)
    color = t.scale(color, t.lin(grain, 0.25, 0.88))
    normal = t.bump(height, 1.0, 0.00003)
    t.finish(color, rough, metal, normal)
    return m, t


def paint_eye(sp, G):
    """Compound eyes: facets as Voronoi cells about 0.07 mm across, larger above (the dorsal
    fovea) than below, with darker walls between them; the upper and lower eye in their own
    colors; a faint mottling. The facets' bumps break the
    highlight into a fine glitter."""
    m, t = new_mat("eye")
    _X, _Y, Z = sep(t, t.pos)
    ec = G["eye_c"] * MM
    erz = G["eye_r"][2] * MM
    up = t.smooth(Z, ec.z - 0.1 * erz, ec.z + 0.75 * erz)
    small = voronoi_edge(t, 15000.0)
    large = voronoi_edge(t, 11000.0)
    fu = t.smooth(Z, ec.z - 0.05 * erz, ec.z + 0.35 * erz)
    facet = t.mixf(fu, small, large)
    rim = t.smooth(facet, 0.0, 0.16)
    p = sp["paint"]
    lo, hi = {
        "shiokara_m": ((0.06, 0.12, 0.12), (0.035, 0.055, 0.075)),
        "shiokara_f": ((0.11, 0.2, 0.05), (0.14, 0.12, 0.06)),
        "ginyanma": ((0.09, 0.32, 0.06), (0.04, 0.2, 0.24)),
        "haguro": ((0.02, 0.024, 0.02), (0.012, 0.014, 0.014)),
    }[p]
    color = t.mix(up, lo, hi)
    # A faint mottling across the eye, and darker walls between facets.
    color = t.scale(color, t.lin(t.noise(900.0, 2.0), 0.3, 0.85))
    color = t.scale(color, t.lin(rim, 0.35, 0.65))
    rough = t.lin(rim, -0.05, 0.16)
    normal = t.bump(t.math("SQRT", rim), 0.3, 0.000012)
    t.finish(color, rough, 0.0, normal)
    return m, t


def paint_abdomen(sp, G):
    m, t = new_mat("abdomen")
    seg, jd, dors, lat = t.attr("seg"), t.attr("jd"), t.attr("dors"), t.attr("lat")
    jf = t.math("FRACT", seg)
    alat = absf(t, lat)
    joint = t.smooth(jd, 0.1, 0.0)
    dust = t.noise(9000.0, 2.0)
    grain = t.noise(6500.0, 3.0)
    height = t.add(t.mul(joint, -1.0), t.mul(t.smooth(dors, 0.94, 1.0), 0.35), t.mul(grain, 0.12))
    # A faint transverse carina a third of the way along each segment.
    height = t.add(height, t.mul(band(t, jf, 0.3, 0.004, 0.01), 0.25))
    metal = 0.0
    p = sp["paint"]
    if p == "shiokara_m":
        dark = (0.012, 0.012, 0.014)
        pruin = (0.3, 0.41, 0.55)
        cov = t.smooth(seg, 7.06, 6.94)
        cov = t.mul(cov, t.smooth(dors, -0.85, -0.35))
        cov = t.mul(cov, t.lin(t.smooth(jd, 0.04, 0.5), 0.75, 0.25))
        cov = t.mul(cov, t.lin(t.smooth(dust, 0.25, 0.75), 0.15, 0.85))
        cov = t.mul(cov, t.lin(t.noise(250.0, 2.0), 0.2, 0.9))
        cov = t.math("ADD", cov, 0.0, clamp=True)
        color = t.mix(cov, dark, pruin)
        rough = t.mixf(cov, 0.3, 0.9)
        height = t.add(height, t.mul(t.mul(dust, cov), 0.12))
    elif p == "shiokara_f":
        straw = (0.5, 0.36, 0.085)
        black = (0.012, 0.01, 0.008)
        base = t.mix(t.smooth(dors, 0.0, -0.5), straw, (0.4, 0.3, 0.11))
        dw = t.lin(jf, 0.18, 0.1)
        dorsal = t.mul(smoothv(t, alat, t.math("ADD", dw, 0.05), dw), t.smooth(dors, 0.2, 0.5))
        dorsal = t.mul(dorsal, t.smooth(seg, 0.6, 1.0))
        lateral = t.mul(band(t, dors, 0.08, 0.07, 0.04), t.smooth(jf, 0.05, 0.2))
        tail = t.mul(t.smooth(seg, 7.0, 7.4), t.smooth(dors, -0.15, 0.35))
        spot = t.mul(t.mul(band(t, jf, 0.45, 0.15, 0.08), band(t, dors, 0.45, 0.15, 0.1)), t.smooth(seg, 7.2, 7.4))
        tail = t.mul(tail, t.lin(spot, -1.0, 1.0))
        marks = maxf(t, dorsal, lateral, joint, t.mul(tail, 0.95))
        color = t.mix(marks, base, black)
        rough = t.mixf(marks, 0.42, 0.33)
    elif p == "ginyanma":
        green = (0.2, 0.43, 0.035)
        blue = (0.08, 0.42, 0.8)
        brown = (0.14, 0.075, 0.028)
        dark = (0.028, 0.016, 0.007)
        color = t.mix(t.smooth(dors, -0.3, -0.8), brown, (0.22, 0.15, 0.06))
        band_d = t.mul(t.mul(smoothv(t, alat, t.lin(jf, 0.25, 0.3), t.lin(jf, 0.25, 0.15)), t.smooth(dors, 0.05, 0.4)), t.smooth(seg, 2.3, 2.6))
        color = t.mix(band_d, color, dark)
        color = t.mix(t.mul(t.mul(t.smooth(jd, 0.7, 0.1), t.smooth(seg, 2.4, 2.7)), 0.7), color, dark)
        spot = t.mul(t.mul(band(t, dors, 0.3, 0.1, 0.06), band(t, jf, 0.2, 0.07, 0.05)), t.mul(t.smooth(seg, 2.5, 2.7), t.smooth(seg, 8.1, 7.9)))
        color = t.mix(spot, color, (0.42, 0.36, 0.17))
        saddle = t.mul(t.mul(t.smooth(seg, 0.95, 1.05), t.smooth(seg, 2.5, 2.4)), t.smooth(dors, -0.65, -0.25))
        color = t.mix(saddle, color, blue)
        color = t.mix(t.smooth(seg, 1.05, 0.95), color, green)
        color = t.mix(maxf(t, joint, t.mul(t.smooth(dors, 0.975, 0.995), t.smooth(seg, 2.6, 2.3))), color, dark)
        color = t.scale(color, t.lin(grain, 0.2, 0.9))
        rough = t.mixf(saddle, 0.36, 0.45)
    else:  # haguro
        emerald = (0.06, 0.55, 0.2)
        teal = (0.03, 0.38, 0.3)
        darkm = (0.015, 0.08, 0.04)
        color = t.mix(t.mul(t.smooth(dors, 0.4, 1.0), 0.6), emerald, teal)
        color = t.mix(t.mul(t.smooth(t.noise(400.0, 2.0), 0.3, 0.7), 0.25), color, (0.08, 0.5, 0.1))
        color = t.mix(joint, color, darkm)
        color = t.mix(t.mul(t.smooth(dors, -0.4, -0.9), 0.65), color, darkm)
        metal = t.mixf(joint, 1.0, 0.6)
        rough = t.lin(t.add(t.mul(joint, 0.6), grain), 0.12, 0.14)
    normal = t.bump(height, 1.0, 0.00004)
    t.finish(color, rough, metal, normal)
    return m, t


def paint_leg(sp, G):
    m, t = new_mat("leg")
    grain = t.noise(7000.0, 3.0)
    hairs = t.smooth(t.noise(3000.0, 1.0, (1.0, 1.0, 4.0)), 0.55, 0.8)
    coxa = {"shiokara_m": (0.1, 0.12, 0.14), "shiokara_f": (0.36, 0.27, 0.08), "ginyanma": (0.22, 0.3, 0.05), "haguro": (0.015, 0.04, 0.025)}[sp["paint"]]
    color = t.mix(t.smooth(t.attr("seg"), 0.3, 0.9), (0.014, 0.013, 0.012), coxa)
    color = t.scale(color, t.lin(grain, 0.4, 0.8))
    metal = 0.3 if sp["paint"] == "haguro" else 0.0
    normal = t.bump(t.add(t.mul(grain, 0.3), t.mul(hairs, 0.3)), 1.0, 0.00002)
    t.finish(color, t.lin(grain, 0.15, 0.32), metal, normal)
    return m, t


def paint_cerci(sp, G):
    m, t = new_mat("cerci")
    grain = t.noise(7000.0, 3.0)
    base = {"shiokara_m": (0.68, 0.68, 0.64), "shiokara_f": (0.55, 0.48, 0.3), "ginyanma": (0.06, 0.04, 0.02), "haguro": (0.012, 0.02, 0.015)}[sp["paint"]]
    color = t.scale(base, t.lin(grain, 0.2, 0.85))
    normal = t.bump(grain, 1.0, 0.00002)
    t.finish(color, 0.5 if sp["paint"].startswith("shiokara") else 0.3, 0.5 if sp["paint"] == "haguro" else 0.0, normal)
    return m, t


def bake_multi(ob, ts, part, res, maps, review):
    """Like bake.bake, for an object with several node materials baked into one set of images."""
    for o in bpy.context.view_layer.objects:
        o.select_set(o == ob)
    bpy.context.view_layer.objects.active = ob
    targets = []
    for t in ts:
        nd = t.new("ShaderNodeTexImage")
        t.tree.nodes.active = nd
        targets.append(nd)
    images = {}
    for kind in maps:
        img = bpy.data.images.new(f"{part}_{kind}", res, res, alpha=False)
        img.colorspace_settings.name = "sRGB" if kind == "color" else "Non-Color"
        for t, nd in zip(ts, targets):
            nd.image = img
            if kind == "normal":
                t.feed(t.out.inputs["Surface"], t.signals["bsdf"])
            else:
                em = t.new("ShaderNodeEmission")
                t.feed(em.inputs["Color"], t.signals[kind])
                t.feed(t.out.inputs["Surface"], em.outputs[0])
        if kind == "normal":
            bpy.ops.object.bake(type="NORMAL", normal_space="TANGENT", uv_layer="bake", margin=8)
        else:
            bpy.ops.object.bake(type="EMIT", uv_layer="bake", margin=8)
        img.filepath_raw = os.path.join(review, f"{part}_{kind}.png")
        img.file_format = "PNG"
        img.save()
        images[kind] = img
        print(f"BAKED {part} {kind}", flush=True)
    return images


# ---------------------------------------------------------------------------------------------
# Wings


def outline(W, n=4001):
    """Dense (s, leading edge x, trailing edge x) in mm for a wing spec."""
    L, R, tc = W["L"], W["tipR"], W["tipc"]
    plan = np.array(W["plan"], float)
    s = np.linspace(0.0, L, n)
    s0 = L - R
    sb = np.minimum(s, s0)
    le = pchip(plan[:, 0], plan[:, 1], sb)
    te = pchip(plan[:, 0], plan[:, 2], sb)
    le0, te0 = le[-1], te[-1]
    xt = le0 - tc * (le0 - te0)
    u = np.clip((s - s0) / R, 0.0, 1.0)
    tip = s > s0
    le[tip] = xt + (le0 - xt) * (1 - u[tip] ** 2.6) ** (1 / 2.6)
    te[tip] = xt - (xt - te0) * (1 - u[tip] ** 2.0) ** 0.5
    sw = math.tan(math.radians(W["sweep"])) * s
    return s, le + sw, te + sw


def wing_stations(W):
    """The mesh's span stations (mm): finer at the root and the tip, ending just short of it."""
    L, R = W["L"], W["tipR"]
    nb, nt = 24, 14
    sb = (L - R) * (np.arange(nb) / nb) ** 1.1
    st = (L - R) + R * np.sin(np.linspace(0.0, math.pi / 2, nt + 1))[:-1]
    return np.concatenate([sb, st])


def wing_rect(W, S, LE, TE):
    return -0.3, W["L"] + 0.3, float(TE.min()) - 0.3, float(LE.max()) + 0.3


CHORD_Q = (0.0, 0.14, 0.38, 0.68, 1.0)


def wing_mesh(name, W, side, v0):
    """A wing's planform polygon as a grid of span stations by CHORD_Q, fanned to the tip, with
    a faint corrugation; flat in Blender's XY plane, the span along -Y for side +1 (glTF +Z) and
    +Y for -1. UVs map (span, chord) onto the wing's rectangle of the atlas starting at v0."""
    S, LE, TE = outline(W)
    s_lo, s_hi, x_lo, x_hi = wing_rect(W, S, LE, TE)
    L = W["L"]
    bm = bmesh.new()
    uvl = bm.loops.layers.uv.new("UVMap")
    rows = []
    uvs = {}

    def add(s, x, z):
        v = bm.verts.new((x * MM, -side * s * MM, z * MM))
        uvs[v] = ((s - s_lo) / (s_hi - s_lo), v0 + 0.5 * (x - x_lo) / (x_hi - x_lo))
        return v

    for s in wing_stations(W):
        le, te = np.interp(s, S, LE), np.interp(s, S, TE)
        row = []
        for q in CHORD_Q:
            x = le - q * (le - te)
            # Corrugation: the leading veins ride a little high, the field behind them a little low.
            z = (0.12 * math.sin(math.pi * q) - 0.06 * math.sin(3 * math.pi * q)) * (1 - 0.6 * s / L) + 0.25 * (s / L) ** 2 * (1 - q)
            row.append(add(s, x, z))
        rows.append(row)
    tip = add(L, float(np.interp(L, S, LE)), 0.25)
    faces = []
    n = len(CHORD_Q)
    for a, b in itertools.pairwise(rows):
        for k in range(n - 1):
            faces.append(bm.faces.new((a[k], a[k + 1], b[k + 1], b[k])))
    for k in range(n - 1):
        faces.append(bm.faces.new((rows[-1][k], rows[-1][k + 1], tip)))
    bm.normal_update()
    for f in faces:
        if f.normal.z < 0:
            f.normal_flip()
    for f in bm.faces:
        f.smooth = True
        for lp in f.loops:
            lp[uvl].uv = uvs[lp.vert]
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    return me


def vein_set(W):
    """Longitudinal veins as (name, control points [(s / L, q)], parent, width mm); q is the
    fraction of the chord back from the leading edge. Before its first point a vein follows its
    parent (where it branches off)."""
    nod = W["nod"]
    kind = W["veins"]
    if kind == "aniso_fore":
        return [
            ("Sc", [(0, 0.075), (0.25, 0.065), (nod - 0.04, 0.04), (nod, 0.0), (1, 0.0)], None, 0.1),
            ("R1", [(0, 0.14), (0.5, 0.115), (0.96, 0.115), (1, 0.3)], None, 0.11),
            ("RP1", [(0.3, 0.125), (0.42, 0.17), (0.7, 0.2), (1, 0.42)], "R1", 0.08),
            ("IR2", [(0.42, 0.17), (0.6, 0.27), (0.8, 0.33), (1, 0.62)], "RP1", 0.07),
            ("RP2", [(0.5, 0.185), (0.7, 0.26), (0.9, 0.36), (1, 0.5)], "RP1", 0.06),
            ("RP3", [(0.16, 0.24), (0.35, 0.3), (0.6, 0.42), (0.85, 0.62), (1, 0.95)], "MA", 0.08),
            ("MA", [(0, 0.2), (0.12, 0.22), (0.16, 0.26), (0.4, 0.45), (0.7, 0.75), (0.85, 1.0)], None, 0.09),
            ("Cu", [(0, 0.34), (0.12, 0.38), (0.2, 0.55), (0.35, 0.8), (0.5, 1.0)], None, 0.08),
            ("A", [(0, 0.55), (0.1, 0.7), (0.2, 0.9), (0.27, 1.0)], None, 0.08),
            # Intercalary veins: the radial and median supplements, branching off and running
            # out to the trailing margin, where the cells get small and many.
            ("Rspl", [(0.45, 0.32), (0.6, 0.5), (0.76, 0.7), (0.93, 1.0)], "RP3", 0.05),
            ("Mspl", [(0.3, 0.39), (0.4, 0.6), (0.5, 0.8), (0.6, 1.0)], "MA", 0.05),
        ]
    if kind == "aniso_hind":
        return [
            ("Sc", [(0, 0.08), (0.2, 0.06), (nod - 0.04, 0.035), (nod, 0.0), (1, 0.0)], None, 0.1),
            ("R1", [(0, 0.14), (0.4, 0.105), (0.96, 0.11), (1, 0.3)], None, 0.11),
            ("RP1", [(0.28, 0.12), (0.4, 0.16), (0.7, 0.19), (1, 0.42)], "R1", 0.08),
            ("IR2", [(0.38, 0.16), (0.55, 0.25), (0.8, 0.31), (1, 0.6)], "RP1", 0.07),
            ("RP2", [(0.43, 0.165), (0.6, 0.21), (0.85, 0.28), (1, 0.5)], "RP1", 0.06),
            ("RP3", [(0.12, 0.2), (0.3, 0.25), (0.55, 0.36), (0.8, 0.55), (1, 0.92)], "MA", 0.08),
            ("MA", [(0, 0.17), (0.08, 0.18), (0.12, 0.22), (0.35, 0.38), (0.6, 0.62), (0.8, 1.0)], None, 0.09),
            ("Cu", [(0, 0.24), (0.08, 0.27), (0.14, 0.38), (0.3, 0.62), (0.45, 0.85), (0.55, 1.0)], None, 0.08),
            ("A1", [(0, 0.32), (0.05, 0.45), (0.12, 0.62), (0.25, 0.88), (0.32, 1.0)], None, 0.08),
            ("A2", [(0, 0.42), (0.04, 0.62), (0.1, 0.85), (0.16, 1.0)], None, 0.07),
            ("Rspl", [(0.4, 0.3), (0.55, 0.45), (0.72, 0.64), (0.9, 1.0)], "RP3", 0.05),
            ("Mspl", [(0.25, 0.31), (0.35, 0.46), (0.5, 0.73), (0.64, 1.0)], "MA", 0.05),
        ]
    # A calopterygid's fan: many parallel veins leave the stalk and run out to the margin.
    V = [
        ("Sc", [(0, 0.12), (nod - 0.05, 0.05), (nod, 0.0), (1, 0.0)], None, 0.07),
        ("R1", [(0, 0.22), (0.2, 0.12), (0.97, 0.1), (1, 0.3)], None, 0.08),
    ]
    n = 9
    for k in range(n):
        q0 = 0.2 + 0.68 * k / (n - 1)
        e = 1.1 - 0.62 * (k / (n - 1)) ** 1.2
        pts = [(0.0, 0.3 + 0.45 * k / (n - 1)), (0.2, q0)]
        for s in np.linspace(0.3, min(e, 1.0), 6):
            pts.append((float(s), q0 + (1 - q0) * ((s - 0.2) / (e - 0.2)) ** 1.8))
        V.append((f"V{k}", pts, None, 0.055 if k % 2 else 0.065))
    return V


def extra_lines(W):
    """Short veins drawn as polylines of (s / L, q): arculus, discoidal triangle, anal loop."""
    kind = W["veins"]
    if kind == "aniso_fore":
        return [[(0.13, 0.13), (0.13, 0.24)], [(0.135, 0.22), (0.215, 0.3), (0.155, 0.42), (0.135, 0.22)]]
    if kind == "aniso_hind":
        return [
            [(0.105, 0.13), (0.105, 0.21)],
            [(0.11, 0.2), (0.165, 0.27), (0.12, 0.36), (0.11, 0.2)],
            [(0.06, 0.42), (0.12, 0.5), (0.2, 0.62), (0.26, 0.78), (0.24, 0.86), (0.16, 0.8), (0.1, 0.7), (0.06, 0.6), (0.06, 0.42)],
        ]
    return []


def vein_curves(W, S, LE=None, TE=None):
    """The veins as q arrays over the dense span S, sorted from the leading edge back and made
    non-crossing; with the costa (q = 0) first and the margin (q = 1) last. Given the outline,
    each vein wavers a few hundredths of a mm, as real veins kink where cross-veins meet them."""
    L = W["L"]
    sf = S / L
    spec = vein_set(W)
    ch = np.maximum(LE - TE, 1.0) if LE is not None else None
    done = {}
    while len(done) < len(spec):
        for name, pts, parent, w in spec:
            if name in done or (parent and parent not in done):
                continue
            p = np.array(pts, float)
            q = pchip(p[:, 0], p[:, 1], sf)
            if parent:
                q = np.where(sf < p[0, 0], done[parent][0], q)
            else:
                q = np.where(sf < p[0, 0], p[0, 1], q)
            if ch is not None:
                i = len(done)
                q = q + 0.03 / ch * np.sin(2 * math.pi * S / (1.15 * W["cell"]) + 1.7 * i) * np.sin(2 * math.pi * S / 7.3 + 0.9 * i)
            done[name] = (np.clip(q, 0.0, 1.0), w)
    order = sorted(done, key=lambda n: float(np.mean(done[n][0])))
    Q = np.array([done[n][0] for n in order])
    Q = np.maximum.accumulate(Q, axis=0)
    curves = [("C", np.zeros_like(S), 0.0)] + [(n, Q[i], done[n][1]) for i, n in enumerate(order)] + [("M", np.ones_like(S), 0.0)]
    return curves


def gap_seeds(rng, S, LE, TE, qa, qb, L, cellf, ladder=0.95, fixed=None):
    """Voronoi seeds (s, x) in mm for the cells between two veins: rows across the gap, as many
    as fit at the local cell size, staggered so wide gaps get polygons and narrow ones a ladder."""
    seeds = []
    n_s = len(S)

    def idx(s):
        return int(np.clip(s / L * (n_s - 1), 0, n_s - 1))

    def place(s, f):
        j = idx(s)
        q = qa[j] + f * (qb[j] - qa[j])
        seeds.append((s, LE[j] - q * (LE[j] - TE[j])))

    if fixed is not None:
        for s in fixed:
            j = idx(s)
            if (qb[j] - qa[j]) * (LE[j] - TE[j]) > 0.05:
                place(s, 0.5 + rng.normal(0, 0.04))
        return np.array(seeds).reshape(-1, 2)
    s = rng.uniform(0.0, 0.4)
    flip = 0
    while s < L:
        j = idx(s)
        g = (qb[j] - qa[j]) * (LE[j] - TE[j])
        if g < 0.06:
            s += 0.2
            continue
        c = cellf(s / L, 0.5 * (qa[j] + qb[j]))
        n = max(1, round(g / c))
        step = c * (ladder if n == 1 else 0.88) * rng.uniform(0.82, 1.18)
        for k in range(n):
            f = float(np.clip((k + 0.5) / n + rng.normal(0, 0.12 / n), 0.08, 0.92))
            off = step * rng.uniform(0.35, 0.65) if (k + flip) % 2 else 0.0
            place(s + off + rng.normal(0, 0.16 * step), f)
        flip ^= 1
        s += step
    return np.array(seeds).reshape(-1, 2)


def seg_dist(P, a, b):
    """Distance from points P (n, 2) to the segment a-b."""
    ab = b - a
    t = np.clip(((P - a) @ ab) / max(ab @ ab, 1e-12), 0.0, 1.0)
    return np.linalg.norm(P - (a + t[:, None] * ab), axis=1)


def wing_texture(W, paint, seed):
    """Draws one wing's venation, membrane and pterostigma into an RGBA array (sRGB, straight
    alpha, rows bottom-up) covering the wing's atlas rectangle."""
    rng = np.random.default_rng(seed)
    L = W["L"]
    S, LE, TE = outline(W)
    s_lo, s_hi, x_lo, x_hi = wing_rect(W, S, LE, TE)
    nx, ny = WING_W * SS, WING_H * SS
    cs = s_lo + (np.arange(nx) + 0.5) / nx * (s_hi - s_lo)
    rx = x_lo + (np.arange(ny) + 0.5) / ny * (x_hi - x_lo)
    pix = max((s_hi - s_lo) / nx, (x_hi - x_lo) / ny)
    le = np.interp(cs, S, LE)
    te = np.interp(cs, S, TE)
    ch = np.maximum(le - te, 1e-3)
    sg = np.broadcast_to(cs[None, :], (ny, nx))
    xg = np.broadcast_to(rx[:, None], (ny, nx))
    q = (le[None, :] - xg) / ch[None, :]
    inside = (q >= 0) & (q <= 1) & (sg >= 0) & (sg <= L)
    cov = np.zeros((ny, nx), np.float32)

    def stroke(d, w, k=1.0):
        np.maximum(cov, (k * np.clip((w / 2 - d) / pix + 0.5, 0.0, 1.0)).astype(np.float32), out=cov)

    curves = vein_curves(W, S, LE, TE)
    taper = np.clip(1.5 - 0.9 * cs / L, 0.55, 1.5)
    qcols = {}
    for name, qd, w0 in curves:
        qv = np.interp(cs, S, qd)
        qcols[name] = qv
        if name == "M":
            continue
        xv = le - qv * ch
        slope = np.gradient(xv, cs)
        d = np.abs(xg - xv[None, :]) / np.sqrt(1 + slope[None, :] ** 2)
        w = (0.2 * taper * (1 - 0.4 * cs / L) if name == "C" else w0 * taper)
        stroke(d, np.maximum(w, 0.035)[None, :])
    # The margin, along the mesh's own outline polygon.
    st = wing_stations(W)
    poly = [(s, np.interp(s, S, LE)) for s in st] + [(L, float(np.interp(L, S, LE)))] + [(s, np.interp(s, S, TE)) for s in st[::-1]]
    poly = np.array(poly)
    P = np.stack([sg.ravel(), xg.ravel()], axis=1)
    dm = np.full(len(P), 1e9)
    for a, b in zip(poly, np.roll(poly, -1, axis=0)):
        lo = np.minimum(a, b) - 0.3
        hi = np.maximum(a, b) + 0.3
        sel = np.flatnonzero((P[:, 0] > lo[0]) & (P[:, 0] < hi[0]) & (P[:, 1] > lo[1]) & (P[:, 1] < hi[1]))
        if len(sel):
            dm[sel] = np.minimum(dm[sel], seg_dist(P[sel], a, b))
    stroke(dm.reshape(ny, nx), 0.07)
    # Extra lines: arculus, triangle, anal loop.
    for line in extra_lines(W):
        pts = []
        for f, qq in line:
            s = f * L
            l_, t_ = np.interp(s, S, LE), np.interp(s, S, TE)
            pts.append((s, l_ - qq * (l_ - t_)))
        pts = np.array(pts)
        d = np.full(len(P), 1e9)
        for a, b in itertools.pairwise(pts):
            d = np.minimum(d, seg_dist(P, a, b))
        stroke(d.reshape(ny, nx), 0.075)
    # Cross-veins: Voronoi cell walls within each gap between neighboring veins.
    base_cell = W["cell"]
    if W["veins"] == "damsel":
        cellf = lambda f, qm: base_cell * (1.05 - 0.15 * f)
    else:
        def cellf(f, qm):
            qm = min(max(qm, 0.0), 1.0)
            return base_cell * (1.15 - 0.3 * f) * (1.22 - 0.55 * qm) * (1 - 0.22 * ss(0.45, 0.9, f) * ss(0.35, 0.9, qm))
    costal_s = np.arange(0.6, L * 0.97, W["costal"]) + rng.normal(0, 0.06, len(np.arange(0.6, L * 0.97, W["costal"])))
    ptero = W.get("ptero")
    if ptero:
        costal_s = costal_s[(costal_s < ptero[0] * L - 0.3) | (costal_s > ptero[1] * L + 0.012 * L + 0.3)]
    nod_i = next(i for i, c in enumerate(curves) if c[0] == "R1")
    for gi in range(len(curves) - 1):
        qa_d, qb_d = curves[gi][1], curves[gi + 1][1]
        fixed = costal_s if gi < nod_i else None
        seeds = gap_seeds(rng, S, LE, TE, qa_d, qb_d, L, cellf, fixed=fixed)
        if len(seeds) < 2:
            continue
        qa, qb = qcols[curves[gi][0]], qcols[curves[gi + 1][0]]
        mask = inside & (q >= qa[None, :]) & (q < qb[None, :])
        sel = np.flatnonzero(mask.ravel())
        if not len(sel):
            continue
        Sd = seeds.astype(np.float32)
        out = np.empty(len(sel), np.float32)
        for c0 in range(0, len(sel), 32768):
            p = P[sel[c0 : c0 + 32768]].astype(np.float32)
            d2 = ((p[:, None, :] - Sd[None, :, :]) ** 2).sum(-1)
            two = np.argpartition(d2, 1, axis=1)[:, :2]
            ar = np.arange(len(p))
            da, db = d2[ar, two[:, 0]], d2[ar, two[:, 1]]
            swap = da > db
            ia = np.where(swap, two[:, 1], two[:, 0])
            ib = np.where(swap, two[:, 0], two[:, 1])
            da, db = np.minimum(da, db), np.maximum(da, db)
            out[c0 : c0 + 32768] = (db - da) / (2 * np.linalg.norm(Sd[ia] - Sd[ib], axis=1) + 1e-6)
        d = np.full(nx * ny, 1e9, np.float32)
        d[sel] = out
        stroke(d.reshape(ny, nx), 0.043 if W["veins"] != "damsel" else 0.04, 1.0)
    # Nodus, pterostigma.
    qR1 = qcols["R1"][None, :]
    lead = inside & (q <= qR1 * 1.25)
    d = np.where(lead, np.abs(sg - W["nod"] * L), 1e9)
    stroke(d, 0.15)
    pmask = np.zeros((ny, nx), bool)
    if ptero:
        # The pterostigma is a parallelogram between the costa and R1, its ends slanting back
        # toward the tip, braced beneath its inner end by an oblique cross-vein.
        p0, p1 = ptero[0] * L, ptero[1] * L
        sl = 0.012 * L * np.clip(q / qR1, 0.0, 1.0)
        pmask = inside & (sg >= p0 + sl) & (sg <= p1 + sl) & (q <= qR1)
        # No cross-vein shows through the stigma; its edges are drawn next.
        cov[pmask & (q > 0.035) & (q < qR1 - 0.012)] = 0.0
        for e in (p0, p1):
            stroke(np.where(inside & (q <= qR1 + 0.02), np.abs(sg - e - sl), 1e9), 0.09)
        if "RP1" in qcols:
            def at(s_, qv):
                j = int(np.clip(np.searchsorted(cs, s_), 0, nx - 1))
                return np.array((s_, le[j] - qv[j] * ch[j]))
            a0 = at(p0 + 0.012 * L, qcols["R1"])
            b0 = at(p0 + 0.012 * L + 0.55, qcols["RP1"])
            stroke(seg_dist(P, a0, b0).reshape(ny, nx), 0.07)
    # Membrane, with a tinted base.
    mem = np.empty((ny, nx, 4), np.float32)
    mem[..., :3] = paint["membrane"][:3]
    mem[..., 3] = paint["membrane"][3]
    if paint.get("base"):
        col, a, ext = paint["base"]
        ext = max(ext * L, 1.2)
        f = (np.clip(1 - sg / ext, 0.0, 1.0) ** 1.5) * (0.6 + 0.4 * np.clip(q, 0, 1))
        mem[..., :3] = mem[..., :3] * (1 - f[..., None]) + np.array(col, np.float32) * f[..., None]
        mem[..., 3] = mem[..., 3] + (a - mem[..., 3]) * f
    film = paint.get("film")
    if film:
        # Thin-film interference: the membrane, about half a micron to a micron of chitin,
        # reflects some wavelengths more than others as its thickness changes, which is the
        # faint rainbow sheen of a clear wing. Thickness grows toward the tip and ripples in
        # broad waves; the reflectance of a film of index 1.57 in air at normal incidence, for
        # red, green and blue light, tints the membrane and adds a trace of alpha where it is
        # strongest. Seeded numpy only, so the texture repeats.
        k, d0, d1 = film
        fr = np.random.default_rng(seed + 7)
        wav = np.zeros((ny, nx))
        for _ in range(5):
            ang, lam, ph = fr.uniform(0, math.pi), fr.uniform(5.0, 14.0), fr.uniform(0, 2 * math.pi)
            wav += np.sin(2 * math.pi * (sg * math.cos(ang) + xg * math.sin(ang)) / lam + ph)
        dnm = d0 + (d1 - d0) * np.clip(sg / L, 0.0, 1.0) + 18.0 * wav
        nf = 1.57
        r2 = ((nf - 1) / (nf + 1)) ** 2
        R = []
        for lam in (620.0, 540.0, 465.0):
            cd = np.cos(4 * math.pi * nf * dnm / lam)
            R.append(2 * r2 * (1 - cd) / (1 + r2 * r2 - 2 * r2 * cd))
        R = np.stack(R, -1)
        Rm = R.mean(-1, keepdims=True)
        tint = 1 + k * (np.clip(R / np.maximum(Rm, 1e-4), 0.45, 1.7) - 1)
        mem[..., :3] = np.clip(mem[..., :3] * tint, 0.0, 1.0)
        mem[..., 3] = mem[..., 3] + 0.3 * k * Rm[..., 0]
    vein = np.empty_like(mem)
    vein[..., :3] = paint["vein"][:3]
    vein[..., 3] = paint["vein"][3]
    # The costa and the strip by it take the costa's color.
    cst = np.clip(1 - q / 0.04, 0.0, 1.0)[..., None]
    vein[..., :3] = vein[..., :3] * (1 - cst) + np.array(paint["costa"], np.float32) * cst
    c = cov[..., None]
    img = mem * (1 - c) + vein * c
    if ptero:
        pc = np.array(paint["ptero"] + (1.0,), np.float32)
        pm = (pmask & (cov < 0.5))[..., None]
        img = np.where(pm, pc, img)
    outside = ~inside
    img[outside] = vein[outside]
    img[outside, :3] = np.array(paint["vein"][:3], np.float32)
    # Average down, weighting color by alpha.
    rgb = (img[..., :3] * img[..., 3:4]).reshape(WING_H, SS, WING_W, SS, 3).sum((1, 3))
    al = img[..., 3].reshape(WING_H, SS, WING_W, SS).sum((1, 3))
    outp = np.empty((WING_H, WING_W, 4), np.float32)
    outp[..., :3] = rgb / np.maximum(al, 1e-6)[..., None]
    outp[..., 3] = al / (SS * SS)
    return outp


def wing_material(name, png_path, rough):
    img = bpy.data.images.load(png_path)
    img.alpha_mode = "STRAIGHT"
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = img
    nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    nt.links.new(tex.outputs["Alpha"], bsdf.inputs["Alpha"])
    bsdf.inputs["Roughness"].default_value = rough
    bsdf.inputs["Metallic"].default_value = 0.0
    try:
        m.surface_render_method = "BLENDED"
    except (AttributeError, TypeError):
        pass
    m.use_backface_culling = False
    return m


# ---------------------------------------------------------------------------------------------
# glb post-processing and inspection


def read_glb(path):
    with open(path, "rb") as f:
        data = f.read()
    jlen = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20 : 20 + jlen])
    blen = struct.unpack_from("<I", data, 20 + jlen)[0]
    return doc, bytearray(data[28 + jlen : 28 + jlen + blen])


def write_glb(path, doc, binc):
    js = json.dumps(doc, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    binc = bytes(binc) + b"\0" * (-len(binc) % 4)
    out = struct.pack("<III", 0x46546C67, 2, 12 + 8 + len(js) + 8 + len(binc))
    out += struct.pack("<II", len(js), 0x4E4F534A) + js + struct.pack("<II", len(binc), 0x004E4942) + binc
    with open(path, "wb") as f:
        f.write(out)


def patch_wings(glb, mat_name, png, sheen=None):
    """Makes the wing material read the PNG (with its alpha), blended and double-sided, gives it
    its sheen, and drops buffer views nothing uses any more. The sheen is a specular color
    (KHR_materials_specular, Bevy's specular_tint: it tints the reflection at normal incidence,
    while the grazing reflection stays white) and a clear coat (KHR_materials_clearcoat) for a
    crisper glint than the membrane's own roughness gives."""
    doc, binc = read_glb(glb)
    mat = next(m for m in doc["materials"] if m.get("name") == mat_name)
    mat["alphaMode"] = "BLEND"
    mat.pop("alphaCutoff", None)
    mat["doubleSided"] = True
    if sheen:
        tint, coat, coat_rough = sheen
        ext = mat.setdefault("extensions", {})
        ext["KHR_materials_specular"] = {"specularColorFactor": list(tint)}
        ext["KHR_materials_clearcoat"] = {"clearcoatFactor": coat, "clearcoatRoughnessFactor": coat_rough}
        used = doc.setdefault("extensionsUsed", [])
        for e in ("KHR_materials_clearcoat", "KHR_materials_specular"):
            if e not in used:
                used.append(e)
        used.sort()
    tex = doc["textures"][mat["pbrMetallicRoughness"]["baseColorTexture"]["index"]]
    img = doc["images"][tex["source"]]
    if img.get("mimeType") != "image/png":
        with open(png, "rb") as f:
            pngb = f.read()
        binc += b"\0" * (-len(binc) % 4)
        doc["bufferViews"].append({"buffer": 0, "byteOffset": len(binc), "byteLength": len(pngb)})
        binc += pngb
        img.update(bufferView=len(doc["bufferViews"]) - 1, mimeType="image/png")
        img.pop("uri", None)
    used = {a["bufferView"] for a in doc.get("accessors", []) if "bufferView" in a} | {i["bufferView"] for i in doc.get("images", []) if "bufferView" in i}
    remap, views, newbin = {}, [], bytearray()
    for i, bv in enumerate(doc["bufferViews"]):
        if i not in used:
            continue
        newbin += b"\0" * (-len(newbin) % 4)
        chunk = binc[bv.get("byteOffset", 0) : bv.get("byteOffset", 0) + bv["byteLength"]]
        nb = dict(bv, byteOffset=len(newbin))
        newbin += chunk
        remap[i] = len(views)
        views.append(nb)
    for a in doc.get("accessors", []):
        if "bufferView" in a:
            a["bufferView"] = remap[a["bufferView"]]
    for i in doc.get("images", []):
        if "bufferView" in i:
            i["bufferView"] = remap[i["bufferView"]]
    doc["bufferViews"] = views
    newbin += b"\0" * (-len(newbin) % 4)
    doc["buffers"][0]["byteLength"] = len(newbin)
    write_glb(glb, doc, newbin)


def inspect_glb(path):
    """Reads the node tree back from the .glb: names, translations, rotations, triangles and
    bounds in the root's frame (glTF axes)."""
    doc, _ = read_glb(path)
    nodes = doc["nodes"]
    parent = {c: i for i, n in enumerate(nodes) for c in n.get("children", [])}
    info = {}
    for i, n in enumerate(nodes):
        t = Vector(n.get("translation", (0, 0, 0)))
        rot = n.get("rotation", [0, 0, 0, 1])
        p = parent.get(i)
        world = Vector(t)
        while p is not None:
            world += Vector(nodes[p].get("translation", (0, 0, 0)))
            p = parent.get(p)
        e = {"translation": list(t), "world": list(world), "rotation": rot, "scale": n.get("scale", [1, 1, 1]), "parent": nodes[parent[i]]["name"] if i in parent else None}
        if "mesh" in n:
            mesh = doc["meshes"][n["mesh"]]
            tris, lo, hi = 0, [1e9] * 3, [-1e9] * 3
            for prim in mesh["primitives"]:
                acc = doc["accessors"][prim["attributes"]["POSITION"]]
                lo = [min(a, b) for a, b in zip(lo, acc["min"])]
                hi = [max(a, b) for a, b in zip(hi, acc["max"])]
                tris += doc["accessors"][prim["indices"]]["count"] // 3
            e.update(tris=tris, local_min=lo, local_max=hi, min=[a + b for a, b in zip(lo, world)], max=[a + b for a, b in zip(hi, world)],
                     material=[doc["materials"][p["material"]]["name"] for p in mesh["primitives"]])
        info[n.get("name", str(i))] = e
    mats = {m["name"]: {"alphaMode": m.get("alphaMode", "OPAQUE"), "doubleSided": m.get("doubleSided", False), "extensions": sorted(m.get("extensions", {}))} for m in doc["materials"]}
    images = [{"mime": i.get("mimeType"), "bytes": doc["bufferViews"][i["bufferView"]]["byteLength"]} for i in doc.get("images", [])]
    return info, mats, images


# ---------------------------------------------------------------------------------------------
# Building one species


def build_species(name, out, bake_root):
    sp = SPECIES[name]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bake_dir = os.path.join(bake_root, name)
    os.makedirs(bake_dir, exist_ok=True)
    G = {}
    B = Builder()
    build_thorax(B, sp, G)
    build_head(B, sp, G)
    build_abdomen(B, sp, G)
    build_legs(B, sp, G, LEGS_FLIGHT, "flight")
    build_legs(B, sp, G, LEGS_PERCH, "perch")
    bmesh.ops.recalc_face_normals(B.bm, faces=B.bm.faces)
    bmesh.ops.triangulate(B.bm, faces=B.bm.faces[:], quad_method="BEAUTY", ngon_method="BEAUTY")
    # Unwrap with the eyes and the face scaled up about their centers, so the atlas gives them
    # more texels (they are what a close look lands on), then put them back.
    B.bm.verts.ensure_lookup_table()
    orig = [v.co.copy() for v in B.bm.verts]
    for v0, v1, c, k in G["uv_boost"]:
        cm = c * MM
        for i in range(v0, v1):
            B.bm.verts[i].co = cm + (B.bm.verts[i].co - cm) * k
    me = bpy.data.meshes.new("Insect")
    B.bm.to_mesh(me)
    B.bm.free()
    ob = bpy.data.objects.new("Insect", me)
    bpy.context.collection.objects.link(ob)
    painters = (paint_thorax, paint_face, paint_eye, paint_abdomen, paint_leg, paint_cerci)
    mts = [f(sp, G) for f in painters]
    for m, _ in mts:
        me.materials.append(m)
    me.uv_layers.new(name="UVMap")
    bake_uvs(ob, smart=True, source="UVMap")
    for v, co in zip(me.vertices, orig):
        v.co = co
    me.update()
    setup_cycles(samples=16)
    maps = ("color", "rough", "normal") + (("metal",) if sp["paint"] == "haguro" else ())
    images = bake_multi(ob, [t for _, t in mts], name, BAKE, maps, bake_dir)
    finalize(ob, "Body_" + name, images, drop_uvs=("UVMap",), drop_attrs=("seg", "jd", "dors", "lat"))
    body_mat = ob.data.materials[0]
    body_mat.use_backface_culling = True
    if sp["paint"] == "haguro":
        bsdf = body_mat.node_tree.nodes["Principled BSDF"]
        bsdf.inputs["Coat Weight"].default_value = 0.5
        bsdf.inputs["Coat Roughness"].default_value = 0.06

    root = bpy.data.objects.new(name, None)
    bpy.context.collection.objects.link(root)
    pivots = {"body": Vector(), "head": G["neck"], "abdomen": G["joint"], "legs_flight": Vector(), "legs_perch": Vector()}
    keep = [root]
    for idx, node in enumerate(NODES):
        bm = bmesh.new()
        bm.from_mesh(ob.data)
        lay = bm.faces.layers.int.get("node")
        bmesh.ops.delete(bm, geom=[f for f in bm.faces if f[lay] != idx], context="FACES")
        bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context="VERTS")
        piv = pivots[node] * MM
        for v in bm.verts:
            v.co -= piv
        nme = bpy.data.meshes.new(node)
        bm.to_mesh(nme)
        bm.free()
        if "node" in nme.attributes:
            nme.attributes.remove(nme.attributes["node"])
        nme.materials.append(body_mat)
        o = bpy.data.objects.new(node, nme)
        bpy.context.collection.objects.link(o)
        o.location = piv
        o.parent = root
        keep.append(o)
    bpy.data.objects.remove(ob)

    # Wings: one atlas, forewing on top.
    paint = sp["wing_paint"]
    atlas = np.zeros((2 * WING_H, WING_W, 4), np.float32)
    atlas[WING_H:] = wing_texture(sp["wings"]["fore"], paint, seed=11)
    atlas[:WING_H] = wing_texture(sp["wings"]["hind"], paint, seed=23)
    wimg = bpy.data.images.new(f"wings_{name}", WING_W, 2 * WING_H, alpha=True)
    wimg.pixels.foreach_set(np.clip(atlas, 0, 1).ravel())
    png = os.path.join(bake_dir, f"wings_{name}.png")
    wimg.filepath_raw = png
    wimg.file_format = "PNG"
    wimg.save()
    bpy.data.images.remove(wimg)
    wmat = wing_material("Wing_" + name, png, paint["rough"])
    hg = sp["hinge"]
    for pair, x, v0 in (("fore", hg["fore"], 0.5), ("hind", hg["hind"], 0.0)):
        for side, tag in ((1, "pz"), (-1, "nz")):
            wme = wing_mesh(f"{pair}_{tag}", sp["wings"][pair], side, v0)
            wme.materials.append(wmat)
            o = bpy.data.objects.new(f"{pair}_{tag}", wme)
            bpy.context.collection.objects.link(o)
            o.location = (x * MM, -side * hg["y"] * MM, 0.0)
            o.parent = root
            keep.append(o)

    os.makedirs(out, exist_ok=True)
    glb = os.path.join(out, name + ".glb")
    for o in bpy.data.objects:
        o.select_set(o in keep)
    bpy.context.view_layer.objects.active = root
    bpy.ops.export_scene.gltf(
        filepath=glb,
        export_format="GLB",
        use_selection=True,
        export_tangents=True,
        export_vertex_color="NONE",
        export_image_format="JPEG",
        export_image_quality=90,
    )
    patch_wings(glb, "Wing_" + name, png, paint.get("sheen"))
    return glb, write_stats(name, glb, out)


def write_stats(name, glb, out):
    info, mats, images = inspect_glb(glb)
    parts = [info[n] for n in ("body", "head", "abdomen")]
    xs = [p["min"][0] for p in parts] + [p["max"][0] for p in parts]
    wz = [info[n]["max"][2] for n in ("fore_pz", "hind_pz")] + [info[n]["min"][2] for n in ("fore_nz", "hind_nz")]
    lp = info["legs_perch"]
    stats = {
        "species": name,
        "units": "meters; glTF axes: +X head, +Y up, +Z toward the pz wings",
        "body_length": round(max(xs) - min(xs), 5),
        "wingspan": round(max(wz) - min(wz), 5),
        "perch_drop": round(-lp["min"][1], 5),
        "wing_length": {"fore": round(info["fore_pz"]["local_max"][2], 5), "hind": round(info["hind_pz"]["local_max"][2], 5)},
        "tris": {n: info[n]["tris"] for n in NODES + ("fore_pz", "fore_nz", "hind_pz", "hind_nz")},
        "pivots": {n: [round(v, 5) for v in info[n]["translation"]] for n in NODES + ("fore_pz", "fore_nz", "hind_pz", "hind_nz")},
        "bounds": {n: {"min": [round(v, 5) for v in info[n]["min"]], "max": [round(v, 5) for v in info[n]["max"]]} for n in info if "min" in info[n]},
        "materials": mats,
        "images": images,
        "file_bytes": os.path.getsize(glb),
    }
    stats["tris_total"] = sum(stats["tris"].values())
    stats["tris_body_legs_one_set"] = stats["tris_total"] - sum(stats["tris"][n] for n in ("fore_pz", "fore_nz", "hind_pz", "hind_nz", "legs_perch"))
    stats["check"] = {
        "rotations_identity": all(v["rotation"] in ([0, 0, 0, 1], [0.0, 0.0, 0.0, 1.0]) for v in info.values()),
        "root": [n for n, v in info.items() if v["parent"] is None],
        "wings_pz_positive": [info[n]["local_min"][2] > -1e-4 for n in ("fore_pz", "hind_pz")],
        "wings_nz_negative": [info[n]["local_max"][2] < 1e-4 for n in ("fore_nz", "hind_nz")],
        "wing_thickness": [round(info[n]["local_max"][1] - info[n]["local_min"][1], 6) for n in ("fore_pz", "hind_pz")],
        "head_forward": info["head"]["max"][0] > info["body"]["max"][0],
        "abdomen_back": info["abdomen"]["min"][0] < info["body"]["min"][0],
    }
    with open(os.path.join(out, name + ".json"), "w") as f:
        json.dump(stats, f, indent=1)
    print("DRAGONFLY_STATS", json.dumps({k: stats[k] for k in ("species", "body_length", "wingspan", "perch_drop", "wing_length", "tris_total", "check")}), flush=True)
    return stats


# ---------------------------------------------------------------------------------------------
# Review renders, from the re-imported .glb


def review(name, glb, stats, out, views):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=glb)
    objs = {o.name: o for o in bpy.data.objects}
    scene = bpy.context.scene
    for eng in ("BLENDER_EEVEE_NEXT", "BLENDER_EEVEE"):
        try:
            scene.render.engine = eng
            break
        except TypeError:
            continue
    try:
        scene.eevee.taa_render_samples = 64
    except AttributeError:
        pass
    scene.render.resolution_x, scene.render.resolution_y = 960, 720
    scene.view_settings.view_transform = "AgX"
    world = bpy.data.worlds.new("Sky")
    scene.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (0.55, 0.62, 0.68, 1)
    bg.inputs["Strength"].default_value = 0.9
    sun = bpy.data.objects.new("Sun", bpy.data.lights.new("Sun", "SUN"))
    sun.data.energy = 4.0
    sun.data.angle = math.radians(4)
    sun.rotation_euler = (math.radians(38), math.radians(8), math.radians(-30))
    scene.collection.objects.link(sun)
    ground_m = bpy.data.materials.new("Ground")
    ground_m.use_nodes = True
    ground_m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.42, 0.4, 0.34, 1)
    ground_m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 0.95
    bpy.ops.mesh.primitive_plane_add(size=1.0, location=(0, 0, -0.04))
    ground = bpy.context.active_object
    ground.data.materials.append(ground_m)
    stick_m = bpy.data.materials.new("Stick")
    stick_m.use_nodes = True
    stick_m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.16, 0.1, 0.06, 1)
    stick_m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 0.8
    drop = stats["perch_drop"]
    r = 0.0018
    bpy.ops.mesh.primitive_cylinder_add(radius=r, depth=0.07, vertices=24, location=(0.012, 0, -drop - r), rotation=(0, math.pi / 2, 0))
    stick = bpy.context.active_object
    stick.data.materials.append(stick_m)
    cam = bpy.data.objects.new("Cam", bpy.data.cameras.new("Cam"))
    scene.collection.objects.link(cam)
    scene.camera = cam
    cam.data.clip_start = 0.0005
    cam.data.clip_end = 5.0
    b = stats["bounds"]
    x0 = min(b[n]["min"][0] for n in ("body", "head", "abdomen"))
    x1 = max(b[n]["max"][0] for n in ("body", "head", "abdomen"))
    cx = (x0 + x1) / 2
    length = x1 - x0
    span = stats["wingspan"]
    k = length / 0.052
    head = Vector(stats["pivots"]["head"])
    head_bl = Vector((head.x, -head.z, head.y))
    os.makedirs(os.path.join(out, "review"), exist_ok=True)
    for v in views:
        perch = v in ("perch", "legs")
        objs["legs_perch"].hide_render = not perch
        objs["legs_flight"].hide_render = perch
        stick.hide_render = not perch
        ground.location.z = -drop - 2 * r - 0.004 if perch else -0.04
        cam.data.type = "PERSP"
        if v == "top":
            cam.data.type = "ORTHO"
            cam.data.ortho_scale = 1.08 * max(span, length * 960 / 720)
            cam.location = (cx, 0.0, 0.3)
            cam.rotation_euler = (0.0, 0.0, -math.pi / 2)
        elif v == "side":
            cam.data.type = "ORTHO"
            cam.data.ortho_scale = 1.12 * length
            cam.location = (cx, -0.3, -0.004)
            cam.rotation_euler = (math.pi / 2, 0.0, 0.0)
        else:
            if v == "head":
                target = head_bl + Vector((0.0025 * k, 0.0, -0.0005 * k))
                loc = target + Vector((0.026, -0.026, 0.012)) * k
                cam.data.lens = 60
            elif v == "face":
                target = head_bl + Vector((0.0028 * k, 0.0, -0.0008 * k))
                loc = target + Vector((0.017, -0.01, 0.004)) * k
                cam.data.lens = 60
            elif v == "legs":
                target = Vector((head.x - 0.0055 * k, 0.0, -drop * 0.62))
                loc = target + Vector((0.008, -0.027, 0.004)) * k
                cam.data.lens = 60
            elif perch:
                target = Vector((cx * 0.6, 0.0, -drop * 0.55))
                loc = target + Vector((0.045, -0.095, 0.022)) * k
                cam.data.lens = 50
            else:
                target = Vector((cx, 0.0, -0.003 * k))
                loc = target + Vector((0.075, -0.09, 0.07)) * k
                cam.data.lens = 50
            cam.location = loc
            cam.rotation_euler = (target - loc).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(out, "review", f"{name}_{v}.png")
        bpy.ops.render.render(write_still=True)
        print("RENDERED", name, v, flush=True)


def contact_sheet(out, names, views, cell=(384, 288)):
    """All species' review renders in one image: a row per species, a column per view."""
    w, h = cell
    rows = [n for n in ORDER if n in names]
    sheet = np.zeros((len(rows) * h, len(views) * w, 4), np.float32)
    sheet[..., 3] = 1.0
    for i, n in enumerate(rows):
        for j, v in enumerate(views):
            p = os.path.join(out, "review", f"{n}_{v}.png")
            if not os.path.exists(p):
                continue
            img = bpy.data.images.load(p)
            img.scale(w, h)
            px = np.empty(w * h * 4, np.float32)
            img.pixels.foreach_get(px)
            y0 = (len(rows) - 1 - i) * h
            sheet[y0 : y0 + h, j * w : (j + 1) * w] = px.reshape(h, w, 4)
            bpy.data.images.remove(img)
    img = bpy.data.images.new("sheet", len(views) * w, len(rows) * h, alpha=False)
    img.pixels.foreach_set(sheet.ravel())
    img.filepath_raw = os.path.join(out, "review", "sheet.png")
    img.file_format = "PNG"
    img.save()
    print("SHEET", img.filepath_raw, flush=True)


def main():
    out, names, views, bake_root = parse_args()
    results = {}
    for name in names:
        glb, stats = build_species(name, out, bake_root)
        results[name] = (glb, stats)
    if views:
        for name, (glb, stats) in results.items():
            review(name, glb, stats, out, views)
        bpy.ops.wm.read_factory_settings(use_empty=True)
        contact_sheet(out, names, views)


main()
