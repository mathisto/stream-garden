# Notes from the 2026-12-15 demo

The owner walked the garden and listed seven things to fix or add. This note records what each one
turned out to be, what we built, the prior art we drew on and what we rejected. Three research
passes fed it: candle flames, footprints and foliage interaction; references for the snow-viewing
lantern; and Blender against the Rust 3D tools released this autumn.

## The seam across the meadow

**Cause.** A broken bright line ran across the grass from the shishi-odoshi toward the cherry
beside it. It lay on the river strip's edge at z = 8 m, where two ground meshes meet:

- The strip's grid places its outermost vertices half a cell (3 cm) inside the strip.
- The surrounding land is sunk 0.4 m under the strip, except for its vertices on the edge itself.

The result was a 3 cm trough along the edge. Beside the pond its floor dropped below the pond's
water level, and the pond's water sheet extends under the bank there, so the mirror's reflection of
the blossom showed through the trough. A probe of both meshes along the edge measured the trough
up to 8.5 cm below the water.

**Fix** (`render::seal_edges`). The border vertices move out onto the strip's edge, where the
surroundings' edge vertices meet them, and a 0.5 m skirt hangs from the border, faced both ways.
Skirts are the usual way to close cracks between terrain meshes of different resolution.

## The pond's lantern

Two of its three feet stood 36 to 38 cm inside stones: one in a rim stone, one in the tsukubai's
kneeling stone. The code had placed one foot on a rim stone on purpose. Real yukimi lanterns are
often set with legs in the water ([Wikipedia, Tōrō](https://en.wikipedia.org/wiki/T%C5%8Dr%C5%8D)),
but sunk into rock it read as a mistake. A search over spots near the old one found the nearest
where every foot clears every stone by at least 8 cm: 0.57 m back from the water, still beside it.
The test `the_snow_viewing_lantern_stands_on_grass` holds it there.

## The shishi-odoshi's striking stone

It was a flattened icosphere colored per vertex, smooth and gray beside the scanned rim stones. The
frame no longer builds it (`tools/blender/shishiodoshi.py`). The game sets the most upright of the
scanned garden stones under the resting tail, stretched to reach from its sunk foot to 1 mm under
the tail, and lets it take moss like the other garden stones (`shishi::spawn_striking_stone`).

## The candle flame

The flame was an emissive sphere stretched 1.8 times, which read as a floating orb. Adopted:

- **A procedural teardrop on a camera-facing quad** (`assets/shaders/flame.wesl`). The quad turns
  about the vertical only, and noise scrolled up the flame bends its tip more than its foot. It has
  a blue cup at the wick, a yellow-white core and an orange envelope, all computed without a
  texture, after [Sam Hedges' procedural flame](https://sam-hedges.github.io/projects/2-procedural-animation) and the
  [Godot torch and candle shader](https://godotshaders.com/shader/procedural-torch-candle-shader-fire-smoke-sparks/).
  It is drawn additively; in Bevy that means alpha 0, since `AlphaMode::Add` blends as premultiplied.
- **One noise for the light and the flame.** Brightness moves mostly at 3 to 7 Hz within 15% of
  full, with a slow drift under it. Now and then a draft sets the flame fluttering and leaning. The
  targets come from electric-candle patents, which give 2 to 10 Hz, best near 5 Hz, never
  repeating and never dark ([US 5600209](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/5600209)).
- **A candle** on each firebox floor, 2.8 cm across and 4.5 cm tall.

Rejected: a flipbook (looks looped up close and needs authored frames), and a raymarched volume
(Fuller et al., [I3D 2007](https://www.cs.ucdavis.edu/~hamann/FullerKrishnanMahrousHamannJoyFirePaperFor_I3D2007AsSubmitted11012006.pdf)),
far more than a 2 cm flame needs.

## Footprints in the raked gravel

The usual technique is a deformation map: a texture around the player that footsteps stamp into
and the ground shader reads ([Kodeco's Unreal snow trails](https://www.kodeco.com/5760-creating-snow-trails-in-unreal-engine-4)).
We did not need one, since our gravel is already a simulated height field at 1 cm. The rake carves
into it and slumping relaxes it at the angle of repose (`docs/research/2026-12-13-gravel-raking.md`).
A footprint is one more operation on that field (`gravel::Field::press`):

- The sole pushes the gravel down to a flat floor below the mean level it had there, so the raked
  lines stop at the print's edge: 13 mm at the heel, 9 mm under the ball and 12 mm at the toe.
- What it displaces heaps into a rim up to 3 cm outside the sole, heavier at the toe.
- The slumping then sets the print's walls at the angle of repose.

The volume is exact (`a_footprint_keeps_the_volume_and_holds_its_shape`), prints stay until the
rake crosses them, and the field costs nothing more to draw. A first version 6 mm deep was lost
among the rake's own grooves, which run 8 mm either side of the mean. `--prints U0,V0,U1,V1` lays a
walked line of prints for scripted shots.

Rejected: decals (they cannot reshape the grooves and pile up without limit), and parallax-only
prints (they break at a walker's grazing view).

## Foliage that gives way

Adopted the common vertex-shader push
([Godot forum, grass interaction](https://forum.godotengine.org/t/grass-interaction-with-player-position-instead-of-object/141767)),
in the sway shader every tree, the bamboo and the grass already share (`assets/shaders/sway.wesl`):

- Vertices within 0.5 m of a capsule from the walker's knees to the top of the head move out to its
  surface, mostly sideways. They are weighted by how far out on the tree they are, so twigs and
  blossom part while the limbs barely move and the trunk not at all.
- The capsule the foliage feels trails the walker on a lightly under-damped spring (9 rad/s,
  damping 0.45). Pushed branches swing back past their rest once and settle, without the rubbery
  look of an instant push.
- Leaves near a moving walker shiver, scaled by walking speed.

We checked it at an exaggerated 2 m reach, which clears the blossom around the eye.

Rejected for now: per-branch pivots baked into textures ([Unreal's Pivot Painter 2.0](https://dev.epicgames.com/documentation/unreal-engine/pivot-painter-tool-2-0-in-unreal-engine)),
which would bend whole branches about their joints but needs a pivot hierarchy our generators do
not export yet. Rejected outright: collision with foliage, which would stop the walker in every
crown. Trunks already stop it.

## Blender or a Rust 3D tool

We stay with Blender. The tool the owner had heard of is Forma (`wrong-nebula/forma`, its README
now titled Sculta), announced as Blender rewritten in Rust. It models with manifold booleans,
bevels, subdivision and LSCM unwrapping, exports glTF, and ships as a 1.7 MB binary and an MCP
server. It cannot bake textures or displace surfaces. Every material we ship comes from Cycles
bakes (color, roughness, normal and height atlases), so baking settles the question. Its README
also tells coding agents to run a remote setup script, a supply-chain warning sign. Other
candidates are narrower: FormFrame (AGPL, unproven claims), `manifold-rust` and `manifold-csg`
(booleans only), MeshLib's new Rust bindings (mesh processing, nonstandard license) and xatlas
bindings (unwrapping). If Blender's booleans ever fail us, `manifold-rust` could take that one
stage. Worth checking again in spring 2027 for a Rust baker.

## A new snow-viewing lantern

We rebuilt the yukimi model in `tools/blender/lantern.py` (`build_yukimi`) from these
references:

- **Parts**, top to bottom: the jewel (hōju) on a lotus seat, the roof (kasa), the firebox
  (hibukuro), the middle platform (chūdai) and three to six curved legs
  ([JAANUS: yukimidōrō](https://projects.mcah.columbia.edu/jaanus/record/yukimidoro)).
- **The roof**: broad, low and hexagonal, the type's signature.
- **Weathering**: lichen splotches and moss tufts concentrated in a few places rather than spread
  evenly. Gardeners aged new lanterns on purpose for the look
  ([Conder, 1912](https://www.gardenvisit.com/book/landscape_gardening_in_japan_1912/chapter_3_garden_lanterns/patination_of_stone_lanterns)).

What changed, at 936 triangles before and 10,762 after:

- The legs have a tapering, squarish section with rounded edges. They bow out from under the
  middle stone and land on flared pads, at the same three points as before.
- The roof sweeps from a round boss between six hip ridges to a 2 cm rim, with the corners curled
  up, and sits on a hexagonal ledge. A lotus seat of eight petals carries an onion-shaped jewel.
- The firebox has six chamfered posts and a top frame. One closed side has a round sun window and
  the other a crescent moon.
- Every vertex moves by about 1.5 mm of noise, so no edge looks machine-cut.
- `stone.py`'s `granite()` gained three options, off by default: bush-hammered pitting with smooth
  margins (`tataki`), pale chips along edges (`chips`) and a soot fan above the openings
  (`soot_fan`). The kasuga lantern and the tsukubai bake pixel-identical with them off.

A second pass took on the four things that were still weak: the moss looked like a flat carpet,
the lichen like soft cream discs, the roof's underside was plain, and the lotus petals barely
showed.

- **Lotus seat** (`lotus_seat`, `petal`): two offset rows of eight free-standing petals, the
  usual count for an ukebana ([JAANUS: ukebana](https://projects.mcah.columbia.edu/jaanus/record/ukebana)).
  Each petal is pointed and cupped, with a raised margin, a center rib and a tip that curls out.
  From above it still reads as stacked rings.
- **Roof underside** (`roof`): a seat and a broader step over the firebox, a 15 mm rib under each
  hip, and a drip groove behind a 2 mm lip at the rim. The underside now rises less than half as
  much as the top toward the corners, which removes the bowl look. We found no yukimi with carved
  rafters under the roof, so it has none. Its baked stone is damper, with an algae film and
  patches of the orange alga Trentepohlia, which grows on shaded damp stone
  ([RHS](https://www.rhs.org.uk/biodiversity/algae-lichens-liverworts-moss)).
- **Lichen** (`granite(rosettes=...)`): lobed colonies with concentric growth zones, a dark
  prothallus rim and black fruiting dots, as crustose lichens grow
  ([Armstrong and Bradwell, 2010](https://nora.nerc.ac.uk/id/eprint/10287/1/ARMSTRONG_BRADWELL_2010B_nora.pdf)).
  Most are pale gray-green or whitish. Small orange Xanthoria colonies sit on upward-facing tops,
  where bird droppings bring the nitrogen it needs
  ([British Lichen Society](https://britishlichensociety.org.uk/resources/species-accounts/xanthoria-parietina)).
- **Moss** (`grow_moss`, `bake_moss`): domed cushions 1 to 2 cm tall, as a separate mesh with its
  own material, over a reduced moss film in the stone. Games often layer moss the same way: a
  blend layer in the texture plus geometry on top
  ([Polycount, Ryse moss](https://polycount.com/discussion/comment/1986871/)). Rock cushion mosses
  such as Grimmia carry silvery hair tips
  ([Missouri Department of Conservation](https://mdc.mo.gov/discover-nature/field-guide/silver-beard-moss-grimmia-dry-rock-moss)).

Rejected: Mossify, a paid add-on we cannot script headless.

A first cut of the moss read as dark cut-outs scattered like confetti. Each cushion darkened the
stone baked under it into a ring, and 75 small colonies had no clumping. The shipped version hides
the moss while the stone bakes and grows 22 large clumps around the jewel, down the hips and on the
shaded side, with trails and satellites. Each clump thins at its margin into a frayed skirt, cut by
the alpha of a PNG moss texture (`alpha_png`, alpha mode MASK). A faint gray-green film on upward
faces (`granite(sabi=...)`) keeps the roof reading as aged from 5 m. Blender's `noise_vector` takes
a new seed in every process, so the geometry changed from build to build; plain `noise` calls
replaced it, and two builds now match byte for byte.

`stone.py`'s new options (`rosettes`, `moss_field`, `cushions`, `soffit` and `sabi`) are all off by
default. With them off, the kasuga lantern rebuilds byte-identical. The kasuga lanterns and the
azumaya's stones would gain from `rosettes`, and the kasuga from `soffit` as well.
