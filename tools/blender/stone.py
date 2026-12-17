"""Weathered garden granite for the stone lanterns and the tsukubai basin: one Cycles node
material, baked to maps by bake.py.

Values follow docs/research/2026-12-13-garden-materials.md. The stone is gray biotite granite
(mikage-ishi), darker than fresh-cut because garden stone is old and dirty: the relief and the
mottling come from the CC0 Poly Haven scan `tiger_rock` (a granite boulder, warm brown, so only
its luminance is used, retinted gray), sampled by box projection in object space so the lathed
shapes need no seam-free unwrap. On top of it, each a mask:

* salt-and-pepper grain: one Voronoi cell per crystal, about 3 mm, a few pale feldspar and
  black mica among the gray;
* rain streaks: dark, vertical, on the side faces;
* crustose lichen: pale gray-green rosettes 1 to 6 cm across on the sides and tops;
* moss on the upward faces and in a band just above the ground, in patches;
* a damp, darker band at the foot, where rain splashes;
* soot inside a lantern's firebox: on faces within its posts that look inward or down,
  heaviest near its roof; with `soot_fan`, also a faint stain on the frame above the openings
  and the roof's underside nearby, and no moss or lichen inside, where the roof keeps the rain
  off;
* optional dressing (`tataki`): bush-hammered faces, fine pits a few millimeters apart, left
  smooth in a band along each arris (the mason's drafted margin);
* optional chips (`chips`): spots along the arrises where a flake has broken off, paler and
  set back;
* for a basin, a wet band (point attribute `wet`) that darkens the stone and makes it glossy,
  and a film of algae below the waterline (point attribute `algae`).

Newer options, all off by default so the stones that do not ask for them bake as before:

* `rosettes`: lichen as colonies instead of soft discs. Two layers of noise-warped Voronoi
  cells, 11 and 3.3 cm apart, carry colonies up to about 10 and 3 cm across: lobes radiating
  from the center (the radius varies with direction), faint concentric growth zones, older gray
  centers that crack away, a dark prothallus line round the crusts, areolate cracks, and
  fruiting discs (apothecia). The species follow what grows on garden granite: mostly pale
  gray-green foliose shields (Parmotrema, Flavoparmelia) and whitish crusts (Lecanora,
  Pertusaria); among the small colonies only, a few gray black-fruited crusts (Lecidea,
  Porpidia) and a little orange Xanthoria or Caloplaca on faces that look up. They grow in
  drifts where the stone is exposed: faces that look up or out, more on the rain side (`RAIN`),
  less in crevices and none where moss sits. Raised about a millimeter in the normal.
* `moss_field`: the name of a point attribute (0 to 1) that says where moss grows, in place of
  the built-in "faces that look up and a band at the foot". With it the moss in the texture is
  only a thin, dark, broken film; a caller that grows real moss cushions as geometry
  (lantern.py's yukimi) uses this for the film between them.
* `cushions`: the name of a point attribute (0 to 1), near and under such cushions, where the
  stone is a little darker and damp.
* `sabi`: a faint gray-green film of algae and young moss on faces that look up, in drifts.
* `soffit`: faces that look down (a roof's underside) are darker and damp, with a gray-green
  film of algae and rusty orange patches of Trentepohlia, an alga of shaded wet stone.

`moss(...)` is the node material for those moss cushions, baked by `bake_moss(...)`.

The object's origin is the center of its base, Blender Z up, so position Z is the height above
the ground. Callers pass the amounts for their stone through `granite(...)`.
"""

import os
import sys

import bpy

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from bake import TEX, Nodes, bake, finalize, mean_lum, sock  # noqa: E402

# Linear colors; sRGB equivalents in the research note.
GRANITE = (0.2, 0.2, 0.188)  # weathered garden granite; clean granite is near 0.30
FELDSPAR = 1.55  # pale crystals, times the granite
MICA = 0.3  # black crystals
LICHEN = (0.4, 0.41, 0.31)
MOSS_BASE = (0.045, 0.1, 0.018)
MOSS_TIP = (0.15, 0.24, 0.045)
SOOT = (0.021, 0.018, 0.014)
ALGAE = (0.035, 0.06, 0.02)
# Lichen colonies (`rosettes`).
LICHEN_FOLIOSE = (0.25, 0.285, 0.215)  # pale gray-green shields (Parmotrema, Flavoparmelia)
LICHEN_CRUST = (0.33, 0.33, 0.295)  # whitish crusts (Lecanora, Pertusaria)
LICHEN_ORANGE = (0.24, 0.095, 0.02)  # Xanthoria, Caloplaca
LICHEN_DARK = (0.11, 0.11, 0.1)  # gray, black-fruited crusts (Lecidea, Porpidia)
PROTHALLUS = (0.08, 0.08, 0.072)  # the dark fungal rim a crust grows out on
FRUIT = ((0.12, 0.07, 0.035), (0.3, 0.2, 0.09), (0.32, 0.08, 0.008), (0.008, 0.008, 0.008))  # apothecia, per species as above
RAIN = (0.35, -0.94, 0.0)  # the wet side, in the object's plan
# The thin moss film between cushions (`moss_field`), and the damp stone around them.
MOSS_FILM = (0.05, 0.068, 0.022)
MOSS_FILM_TIP = (0.11, 0.14, 0.04)
DAMP = (0.72, 0.75, 0.64)  # times the stone
# `sabi`: the faint gray-green film of algae and young moss that dulls a garden stone's upward
# faces, so it reads old from across the garden.
SABI = (0.1, 0.11, 0.06)
SABI_TIP = (0.15, 0.16, 0.085)
# A roof's underside (`soffit`).
SOFFIT_FILM = (0.075, 0.09, 0.055)
TRENTEPOHLIA = (0.22, 0.1, 0.03)
# Moss cushions (`moss`), per kind: (base in the cushion's shade, sunlit tips). Yellow-green
# carpet and cushion mosses (Hypnum, Bryum), dark Grimmia with hoary hair points, and the
# pale whitish green of Leucobryum.
MOSS_KINDS = (
    ((0.04, 0.055, 0.012), (0.25, 0.31, 0.045)),
    ((0.035, 0.048, 0.02), (0.14, 0.17, 0.065)),
    ((0.055, 0.075, 0.035), (0.22, 0.28, 0.13)),
)
MOSS_DEAD = (0.1, 0.085, 0.04)  # old straw-brown stems at a cushion's thin fringe
MOSS_HOAR = (0.4, 0.41, 0.37)  # Grimmia's white hair points
SCAN = "tiger_rock"
SCAN_M = 1.2  # the scan's width laid on the stone, m: half its real 2.55 m, for a finer grain
SCAN_CONTRAST = 0.45


def box_image(t, name, kind, size_m, color=True):
    """A scan sampled by box projection on object coordinates in meters."""
    img = bpy.data.images.load(os.path.join(TEX, name, f"{name}_{kind}_2k.jpg"), check_existing=True)
    img.colorspace_settings.name = "sRGB" if color else "Non-Color"
    coord = t.new("ShaderNodeTexCoord")
    m = t.new("ShaderNodeMapping")
    t.feed(m.inputs["Vector"], coord.outputs["Object"])
    m.inputs["Scale"].default_value = (1 / size_m,) * 3
    nd = t.new("ShaderNodeTexImage", image=img, projection="BOX", projection_blend=0.25)
    t.feed(nd.inputs["Vector"], m.outputs[0])
    return nd.outputs["Color"]


def voronoi(t, scale, stretch=(1.0, 1.0, 1.0)):
    """(distance to the nearest cell point, a random gray per cell) on object coordinates."""
    coord = t.new("ShaderNodeTexCoord")
    m = t.new("ShaderNodeMapping")
    t.feed(m.inputs["Vector"], coord.outputs["Object"])
    m.inputs["Scale"].default_value = stretch
    nd = t.new("ShaderNodeTexVoronoi", feature="F1")
    t.feed(nd.inputs["Vector"], m.outputs[0])
    nd.inputs["Scale"].default_value = scale
    return nd.outputs["Distance"], t.bw(nd.outputs["Color"])


def warp(t, scale, amount, offset=(0.0, 0.0, 0.0)):
    """Object coordinates pushed about by a smooth noise of `scale` by up to `amount` meters, then
    shifted by `offset` (so two layers sampling the same cells do not line up)."""
    coord = t.new("ShaderNodeTexCoord")
    nz = t.new("ShaderNodeTexNoise")
    t.feed(nz.inputs["Vector"], coord.outputs["Object"])
    nz.inputs["Scale"].default_value, nz.inputs["Detail"].default_value = scale, 3.0
    d = t.new("ShaderNodeVectorMath", operation="MULTIPLY_ADD")
    t.feed(d.inputs[0], nz.outputs["Color"])
    d.inputs[1].default_value = (2 * amount,) * 3
    d.inputs[2].default_value = tuple(o - amount for o in offset)
    add = t.new("ShaderNodeVectorMath", operation="ADD")
    t.feed(add.inputs[0], coord.outputs["Object"])
    t.feed(add.inputs[1], d.outputs["Vector"])
    return add.outputs["Vector"]


def cells(t, vec, scale, feature="F1"):
    """A Voronoi node on the vector `vec`."""
    nd = t.new("ShaderNodeTexVoronoi", feature=feature)
    t.feed(nd.inputs["Vector"], vec)
    nd.inputs["Scale"].default_value = scale
    return nd


def rgb(t, c):
    """A color socket's three channels."""
    sep = t.new("ShaderNodeSeparateColor")
    t.feed(sep.inputs[0], c)
    return sep.outputs["Red"], sep.outputs["Green"], sep.outputs["Blue"]


def pick(t, masks, colors):
    """colors[0], overlaid by each colors[i + 1] where masks[i] is 1."""
    c = colors[0]
    for m, col in zip(masks, colors[1:]):
        c = t.mix(m, c, col)
    return c


def colonies(t, scale, cover, exposure, offset, small=True):
    """One layer of lichen colonies on cells 1/`scale` m apart: a colony in a cell where the
    cell's first random number is below exposure * `cover`, its radius 0.2 to 0.42 of a cell, its
    species from the second, as in the module notes. Returns (coverage, color, height), each 0 to
    1 but the color. `small=False` leaves out the orange and the black-fruited species, which
    stay small on garden stone."""
    vec = warp(t, scale * 2.5, 0.18 / scale, offset)
    vor = cells(t, vec, scale)
    r1, r2, r3 = rgb(t, vor.outputs["Color"])
    # Lobes radiating from the colony's center: its radius varies with the direction from the
    # center (a noise on that unit vector), and a finer noise crenulates the margin.
    away = t.new("ShaderNodeVectorMath", operation="SUBTRACT")
    t.feed(away.inputs[0], vec)
    t.feed(away.inputs[1], vor.outputs["Position"])
    unit = t.new("ShaderNodeVectorMath", operation="NORMALIZE")
    t.feed(unit.inputs[0], away.outputs["Vector"])
    ang = t.new("ShaderNodeTexNoise", noise_dimensions="4D")
    t.feed(ang.inputs["Vector"], unit.outputs["Vector"])
    t.feed(sock(ang.inputs, "W"), t.mul(r1, 50.0))
    ang.inputs["Scale"].default_value, ang.inputs["Detail"].default_value = 2.6, 2.0
    lobe = t.smooth(ang.outputs["Fac"], 0.25, 0.75)
    fine = t.lin(t.noise(scale * 12.0, 1.0), 0.06, -0.03)
    rad = t.mul(t.lin(r3, 0.2, 0.25), t.lin(lobe, 0.45, 0.78))
    x = t.math("DIVIDE", t.add(vor.outputs["Distance"], fine), rad)
    body = t.smooth(x, 1.0, 0.93)
    present = t.smooth(t.math("SUBTRACT", r1, t.mul(exposure, cover)), 0.02, -0.02)
    up = t.smooth(t.nz, 0.2, 0.6)
    orange = t.mul(t.mul(t.smooth(r2, 0.84, 0.86), t.smooth(r2, 0.92, 0.9)), up) if small else 0.0
    dark = t.smooth(r2, 0.95, 0.96) if small else 0.0
    fol = t.smooth(r2, 0.56, 0.54)
    crust = t.math("MAXIMUM", t.math("SUBTRACT", 1.0, t.add(fol, orange, dark)), 0.0)
    color = pick(t, (fol, orange, dark), (LICHEN_CRUST, LICHEN_FOLIOSE, LICHEN_ORANGE, LICHEN_DARK))
    # Growth zones: faint bands parallel to the margin.
    zones = t.math("SINE", t.lin(x, 21.0, t.mul(r1, 40.0)))
    color = t.scale(color, t.lin(zones, 0.07, 0.95))
    # The young lobe tips are paler on the shields.
    color = t.scale(color, t.lin(t.mul(t.smooth(x, 0.7, 0.98), fol), 0.2, 1.0))
    # Big colonies die back in the middle: grayer, cracked, and partly gone to bare stone.
    old = t.mul(t.smooth(x, 0.42, 0.12), t.smooth(r3, 0.35, 0.6))
    color = t.mix(t.mul(old, 0.6), color, t.scale(color, (0.62, 0.6, 0.58)))
    body = t.mul(body, t.lin(t.mul(old, t.smooth(t.noise(scale * 14.0, 3.0), 0.5, 0.6)), -0.6, 1.0))
    # Areoles: the crusts crack into small plates.
    edge = cells(t, vec, scale * 16.0, feature="DISTANCE_TO_EDGE").outputs["Distance"]
    crack = t.mul(t.smooth(edge, 0.08, 0.0), t.add(crust, dark))
    color = t.scale(color, t.lin(crack, -0.3, 1.0))
    # The dark prothallus just outside a crust's margin.
    rim = t.mul(t.mul(t.smooth(x, 0.96, 1.0), t.smooth(x, 1.09, 1.03)), t.mul(crust, 0.8))
    color = t.mix(rim, color, PROTHALLUS)
    cover_ = t.math("MAXIMUM", body, t.mul(rim, 0.9))
    # Fruiting discs, in the colony's middle zone.
    fr = cells(t, vec, scale * 34.0)
    f1, _, _ = rgb(t, fr.outputs["Color"])
    dots = t.mul(t.smooth(fr.outputs["Distance"], 0.34, 0.2), t.smooth(f1, 0.5, 0.56))
    dots = t.mul(dots, t.mul(t.smooth(x, 0.15, 0.32), t.smooth(x, 0.85, 0.66)))
    dots = t.mul(dots, t.lin(fol, -0.7, 1.0))
    color = t.mix(dots, color, pick(t, (fol, orange, dark), (FRUIT[1], FRUIT[0], FRUIT[2], FRUIT[3])))
    height = t.add(t.mul(body, t.lin(t.mul(fol, t.smooth(x, 0.4, 0.95)), 0.5, 0.5)), t.mul(dots, 0.6))
    return t.mul(present, cover_), color, t.mul(present, height)


def granite(name, moss=1.0, lichen=1.0, streaks=1.0, damp=1.0, soot=None, wet=False, tataki=0.0, chips=0.0, soot_fan=0.0, rosettes=0.0, moss_field=None, cushions=None, soffit=0.0, sabi=0.0):
    """The stone's node material; returns (material, Nodes). `soot` is a lantern's firebox as
    (bottom, top, inner radius) in meters, or None. `tataki`, `chips`, `soot_fan`, `rosettes`
    and `soffit` are off (0) unless asked for; `moss_field` and `cushions` name point
    attributes, as in the module notes."""
    m = bpy.data.materials.new(name)
    t = Nodes(m, uv="bake")
    side = t.math("SUBTRACT", 1.0, t.math("ABSOLUTE", t.nz))
    # Where a basin stays wet, nothing grows but algae.
    dry = t.math("SUBTRACT", 1.0, t.attr("wet")) if wet else 1.0
    up = t.smooth(t.nz, 0.5, 0.85)

    # The scan's luminance, retinted to granite at a little under half its contrast: the
    # boulder's pale patches are larger and starker than a dressed stone's.
    lum = t.bw(box_image(t, SCAN, "diff", SCAN_M))
    mean = mean_lum(SCAN)
    color = t.scale(GRANITE, t.lin(lum, SCAN_CONTRAST / mean, 1.0 - SCAN_CONTRAST))
    # Large, soft weathering blotches.
    color = t.scale(color, t.lin(t.noise(2.5, 3.0), 0.45, 0.78))
    # Crystals: most mid-gray, some pale feldspar, a few black mica.
    _, crystal = voronoi(t, 330.0)
    pale = t.smooth(crystal, 0.8, 0.86)
    dark = t.smooth(crystal, 0.1, 0.05)
    grain = t.add(1.0, t.mul(pale, FELDSPAR - 1.0), t.mul(dark, MICA - 1.0))
    color = t.scale(color, t.lin(t.noise(400.0, 0.0), 0.2, 0.9))
    color = t.scale(color, grain)
    # Arrises worn a little paler; crevices hold dirt.
    color = t.scale(color, t.lin(t.edge(0.008), 0.12, 1.0))
    color = t.scale(color, t.lin(t.crevice(0.08), -0.25, 1.0))
    if chips:
        chip = t.mul(t.mul(t.edge(0.01), t.smooth(t.noise(22.0, 3.0), 0.6, 0.68)), chips)
        color = t.mix(chip, color, t.scale(color, 1.4))
    if tataki:
        pit, _ = voronoi(t, 220.0)
        pits = t.mul(t.mul(t.smooth(pit, 0.4, 0.05), t.math("SUBTRACT", 1.0, t.edge(0.02))), tataki)
        color = t.scale(color, t.lin(pits, -0.1, 1.0))
    rough = t.lin(t.bw(box_image(t, SCAN, "rough", SCAN_M, color=False)), 0.2, 0.7)

    # Rain streaks down the sides: noise stretched along Z.
    streak = t.smooth(t.noise(14.0, 4.0, stretch=(1.0, 1.0, 0.06)), 0.5, 0.66)
    streak = t.mul(t.mul(streak, side), streaks)
    color = t.mix(t.mul(streak, 0.65), color, t.scale(color, (0.5, 0.52, 0.47)))

    # Damp at the foot, where rain splashes.
    foot = t.mul(t.smooth(t.pz, 0.16, 0.0), damp)
    color = t.mix(t.mul(foot, 0.5), color, t.scale(color, (0.55, 0.56, 0.5)))

    if soot:
        z0, z1, r = soot
        flat = t.new("ShaderNodeVectorMath", operation="MULTIPLY")
        t.feed(flat.inputs[0], t.pos)
        flat.inputs[1].default_value = (1.0, 1.0, 0.0)
        out = t.new("ShaderNodeVectorMath", operation="NORMALIZE")
        t.feed(out.inputs[0], flat.outputs[0])
        facing = t.new("ShaderNodeVectorMath", operation="DOT_PRODUCT")
        t.feed(facing.inputs[0], t.normal)
        t.feed(facing.inputs[1], out.outputs[0])
        radius = t.new("ShaderNodeVectorMath", operation="LENGTH")
        t.feed(radius.inputs[0], flat.outputs[0])
        within = t.mul(t.smooth(radius.outputs["Value"], r + 0.012, r - 0.01), t.mul(t.smooth(t.pz, z0 - 0.01, z0 + 0.02), t.smooth(t.pz, z1 + 0.04, z1 + 0.01)))
        if soot_fan:
            # The floor included: it sits right at the firebox's bottom.
            inside = t.mul(t.smooth(radius.outputs["Value"], r + 0.012, r - 0.01), t.mul(t.smooth(t.pz, z0 - 0.02, z0 - 0.005), t.smooth(t.pz, z1 + 0.04, z1 + 0.01)))
            dry = t.mul(dry, t.math("SUBTRACT", 1.0, inside))

    # Lichen rosettes: some Voronoi cells (6 cm) carry a disc, paler at its center.
    dist, pick = voronoi(t, 16.0)
    disc = t.mul(t.smooth(dist, 0.42, 0.3), t.smooth(pick, 0.55, 0.62))
    patch = t.smooth(t.noise(3.0, 2.0), 0.45, 0.58)
    lich = t.mul(t.mul(t.mul(t.mul(disc, patch), t.smooth(t.nz, -0.4, 0.0)), lichen), dry)
    lich_col = t.scale(LICHEN, t.lin(t.smooth(dist, 0.4, 0.1), 0.25, 0.75))
    color = t.mix(lich, color, lich_col)
    rough = t.mixf(lich, rough, 0.95)

    if soffit:
        # Under a roof: damp and dark, a film of algae, and rusty patches of Trentepohlia.
        under = t.mul(t.smooth(t.nz, -0.3, -0.7), soffit)
        color = t.scale(color, t.lin(under, -0.28, 1.0))
        film = t.mul(under, t.smooth(t.noise(9.0, 4.0), 0.38, 0.62))
        color = t.mix(t.mul(film, 0.55), color, t.scale(SOFFIT_FILM, t.lin(t.noise(60.0, 2.0), 0.6, 0.7)))
        rust = t.mul(under, t.smooth(t.noise(22.0, 5.0), 0.66, 0.72))
        color = t.mix(t.mul(rust, 0.55), color, TRENTEPOHLIA)
        rough = t.mixf(t.mul(under, 0.5), rough, 0.55)

    wild = 1.0  # where lichen may grow: not under moss
    if moss_field:
        wild = t.math("SUBTRACT", 1.0, t.math("MINIMUM", t.mul(t.attr(moss_field), 1.5), 1.0))
    if cushions:
        wild = t.mul(wild, t.math("SUBTRACT", 1.0, t.attr(cushions)))
    if rosettes:
        # Lichen colonies where the stone is exposed: faces that look up or out, the rain side
        # more, crevices and the firebox's inside not at all.
        rain = t.new("ShaderNodeVectorMath", operation="DOT_PRODUCT")
        t.feed(rain.inputs[0], t.normal)
        rain.inputs[1].default_value = RAIN
        exposure = t.mul(t.smooth(t.nz, -0.35, 0.25), t.lin(rain.outputs["Value"], 0.3, 0.7))
        exposure = t.mul(exposure, t.lin(t.crevice(0.06), -0.85, 1.0))
        # In drifts: colonies crowd and run together in some places and leave others bare.
        exposure = t.mul(t.mul(exposure, t.smooth(t.noise(3.0, 2.0), 0.34, 0.6)), wild)
        exposure = t.mul(t.mul(exposure, dry), rosettes)
        big, big_col, big_h = colonies(t, 9.0, 1.1, exposure, (0.0, 0.0, 0.0), small=False)
        small, small_col, small_h = colonies(t, 30.0, 0.55, exposure, (3.7, 1.3, 2.9))
        color = t.mix(big, color, big_col)
        color = t.mix(small, color, small_col)
        lich = t.math("MAXIMUM", big, small)
        rough = t.mixf(lich, rough, 0.92)
        lich_h = t.math("MAXIMUM", big_h, small_h)

    if moss_field:
        # Moss given by the caller: here only a thin film, broken, round and between cushions.
        mossy = t.mul(t.attr(moss_field), t.smooth(t.noise(22.0, 4.0), 0.3, 0.62))
        mossy = t.mul(t.math("MINIMUM", t.mul(mossy, moss), 1.0), dry)
        fur = t.noise(260.0, 3.0)
        moss_col = t.mix(t.smooth(t.noise(120.0, 2.0), 0.45, 0.75), MOSS_FILM, MOSS_FILM_TIP)
        color = t.mix(t.mul(mossy, 0.8), color, moss_col)
        rough = t.mixf(mossy, rough, 0.95)
    else:
        # Moss: thick on the upward faces and a band above the ground, in patches.
        patchy = t.smooth(t.noise(5.0, 4.0), 0.4, 0.62)
        low = t.smooth(t.pz, 0.2, 0.05)
        mossy = t.mul(t.add(t.mul(up, 0.95), t.mul(low, 0.7), clamp=True), patchy)
        mossy = t.mul(t.math("MINIMUM", t.mul(mossy, moss), 1.0), dry)
        fur = t.noise(260.0, 3.0)
        moss_col = t.mix(t.smooth(fur, 0.35, 0.7), MOSS_BASE, MOSS_TIP)
        moss_col = t.scale(moss_col, t.lin(t.noise(40.0, 2.0), 0.5, 0.75))
        color = t.mix(mossy, color, moss_col)
        rough = t.mixf(mossy, rough, 0.97)
    if sabi:
        # In blotches, and off the lichen, which grows over it.
        film = t.mul(t.smooth(t.nz, 0.3, 0.85), t.smooth(t.noise(4.0, 3.0), 0.28, 0.62))
        film = t.mul(film, t.lin(t.smooth(t.noise(16.0, 3.0), 0.35, 0.65), 0.5, 0.5))
        if rosettes:
            film = t.mul(film, t.math("SUBTRACT", 1.0, t.math("MINIMUM", t.mul(lich, 1.5), 1.0)))
        film = t.mul(t.mul(film, dry), sabi * 0.85)
        color = t.mix(film, color, t.mix(t.smooth(t.noise(45.0, 3.0), 0.4, 0.7), SABI, SABI_TIP))
        rough = t.mixf(film, rough, 0.95)
    if cushions:
        # Under and around a cushion the stone stays wet: a little dark and olive, less rough.
        c = t.attr(cushions)
        color = t.mix(t.mul(c, 0.6), color, t.scale(color, DAMP))
        rough = t.mixf(t.mul(c, 0.5), rough, 0.6)

    if soot:
        inward = t.math("MAXIMUM", t.smooth(facing.outputs["Value"], -0.2, -0.6), t.smooth(t.nz, -0.4, -0.7))
        rising = t.lin(t.smooth(t.pz, z0, z1 + 0.02), 0.7, 0.3)
        s = t.mul(t.mul(inward, within), rising)
        s = t.mul(s, t.lin(t.noise(30.0, 3.0), 0.5, 0.75))
        if soot_fan:
            # Smoke leaving the openings: the frame just above them and the roof's underside
            # near the firebox, faint and uneven.
            above = t.mul(t.smooth(t.pz, z1 - 0.01, z1 + 0.005), t.smooth(t.pz, z1 + 0.09, z1 + 0.03))
            near = t.smooth(radius.outputs["Value"], r + 0.2, r + 0.03)
            fan = t.mul(t.mul(above, near), t.lin(t.noise(12.0, 3.0), 0.9, 0.0))
            s = t.math("MAXIMUM", s, t.mul(fan, soot_fan))
        color = t.mix(s, color, SOOT)
        rough = t.mixf(s, rough, 0.9)
    if wet:
        w = t.attr("wet")
        color = t.mix(w, color, t.scale(color, 0.55))
        rough = t.mixf(w, rough, 0.28)
        a = t.mul(t.attr("algae"), t.lin(t.noise(12.0, 3.0), 0.6, 0.6))
        color = t.mix(a, color, t.scale(ALGAE, t.lin(t.noise(50.0, 2.0), 0.5, 0.75)))
        rough = t.mixf(a, rough, 0.35)

    # Relief: the scan's luminance, the crystals, and the moss's fur.
    normal = t.bump(lum, 0.35, 0.004)
    normal = t.bump(t.mul(pale, 0.5), 0.15, 0.0005, normal)
    normal = t.bump(t.mul(fur, mossy), 0.5, 0.002, normal)
    if tataki:
        normal = t.bump(t.mul(pits, -1.0), 0.3, 0.001, normal)
    if chips:
        normal = t.bump(t.mul(chip, -1.0), 0.5, 0.003, normal)
    if rosettes:
        normal = t.bump(lich_h, 0.6, 0.0012, normal)
    t.finish(color, rough, 0.0, normal)
    return m, t


def bake_stone(ob, name, res, review_dir, **amounts):
    """Bakes `granite(**amounts)` onto `ob` (which needs a 'bake' UV map) and swaps in a plain
    material reading the maps. Returns the baked images."""
    m, t = granite(name, **amounts)
    ob.data.materials.clear()
    ob.data.materials.append(m)
    images = bake(ob, t, name.lower(), res, ("color", "rough", "normal"), review_dir)
    extra = tuple(a for a in (amounts.get("moss_field"), amounts.get("cushions")) if a)
    finalize(ob, name, images, drop_uvs=("UVMap",), drop_attrs=("wet", "algae") + extra)
    return images


def moss(name):
    """Moss cushions grown as geometry; returns (material, Nodes). Reads three point attributes:
    `tip` (0 at a cushion's margin to 1 at its crown), `kind` (0 to 1: which moss, see
    MOSS_KINDS) and `thick` (m), and the cushion geometry's own normals. Each cushion is a
    crowd of small domes 3 to 6 mm across, each of shoots about 2.5 mm across with leaves
    under a millimeter: olive in the cushion's shade and between the domes, yellow-green at
    the sunlit tops, straw-brown at the thin margin, which frays out in the alpha."""
    m = bpy.data.materials.new(name)
    t = Nodes(m, uv="bake")
    tip = t.attr("tip")
    kind = t.attr("kind")
    thick = t.attr("thick")
    grimmia = t.mul(t.smooth(kind, 0.6, 0.62), t.smooth(kind, 0.86, 0.84))
    leuco = t.smooth(kind, 0.86, 0.88)
    knob, _ = voronoi(t, 220.0)
    knob = t.smooth(knob, 0.8, 0.1)
    shoot, shoot_r = voronoi(t, 400.0)
    leaf, _ = voronoi(t, 1300.0)
    head = t.smooth(shoot, 0.55, 0.05)
    blade = t.smooth(leaf, 0.5, 0.08)
    sun = t.add(t.mul(t.smooth(tip, 0.0, 0.8), 0.45), t.mul(t.smooth(t.nz, -0.1, 0.9), 0.35), t.mul(knob, 0.2))
    sun = t.mul(sun, t.lin(t.noise(35.0, 3.0), 0.6, 0.7))
    base = pick(t, (grimmia, leuco), tuple(k[0] for k in MOSS_KINDS))
    tops = pick(t, (grimmia, leuco), tuple(k[1] for k in MOSS_KINDS))
    color = t.mix(t.smooth(sun, 0.1, 0.85), base, tops)
    # Light catches the domes and the shoot heads and dies in the gaps between them.
    color = t.scale(color, t.lin(knob, 0.35, 0.65))
    color = t.scale(color, t.lin(head, 0.5, 0.6))
    color = t.scale(color, t.lin(blade, 0.3, 0.8))
    color = t.scale(color, t.lin(shoot_r, 0.35, 0.8))
    color = t.scale(color, t.lin(t.crevice(0.025), -0.3, 1.0))
    hoary = t.add(grimmia, t.mul(t.smooth(t.noise(6.0, 2.0), 0.6, 0.75), 0.6), clamp=True)
    hoar = t.mul(t.mul(t.mul(hoary, head), t.smooth(t.noise(700.0, 1.0), 0.36, 0.6)), t.mul(t.smooth(tip, 0.1, 0.5), knob))
    color = t.mix(hoar, color, MOSS_HOAR)
    fringe = t.smooth(tip, 0.25, 0.0)
    color = t.mix(t.mul(fringe, 0.45), color, MOSS_DEAD)
    rough = t.lin(head, 0.08, 0.84)
    height = t.add(t.mul(head, 0.7), t.mul(blade, 0.3))
    normal = t.bump(knob, 0.9, 0.003)
    normal = t.bump(height, 1.0, 0.0015, normal)
    normal = t.bump(t.noise(70.0, 3.0), 0.4, 0.002, normal)
    t.finish(color, rough, 0.0, normal)
    # The margin frays: kept where the moss is over about 0.7 mm thick, give or take shoots.
    fray = t.add(t.mul(thick, 1400.0), t.lin(t.noise(180.0, 3.0), 1.1, -0.55), t.lin(head, 0.35, -0.15))
    t.signals["alpha"] = t.smooth(fray, 0.6, 1.4)
    return m, t


def bake_moss(ob, name, res, review_dir):
    """Bakes `moss(name)` onto `ob` (which needs a 'bake' UV map) and swaps in a plain material
    reading the maps. Writes the color with the alpha in it to `<name>_color_alpha.png` in
    `review_dir` and returns its path, for the caller to put in the .glb (the exporter writes
    JPEG, without alpha)."""
    import numpy as np

    m, t = moss(name)
    ob.data.materials.clear()
    ob.data.materials.append(m)
    images = bake(ob, t, name.lower(), res, ("color", "rough", "normal", "alpha"), review_dir)
    px = np.empty(res * res * 4, dtype=np.float32)
    images["color"].pixels.foreach_get(px)
    al = np.empty(res * res * 4, dtype=np.float32)
    images["alpha"].pixels.foreach_get(al)
    px[3::4] = al[0::4]
    rgba = bpy.data.images.new(f"{name.lower()}_color_alpha", res, res, alpha=True)
    rgba.colorspace_settings.name = "sRGB"
    rgba.pixels.foreach_set(px)
    path = os.path.join(review_dir, f"{name.lower()}_color_alpha.png")
    rgba.filepath_raw = path
    rgba.file_format = "PNG"
    rgba.save()
    finalize(ob, name, images, drop_uvs=("UVMap",), drop_attrs=("tip", "kind", "thick"))
    return path

