# Dragonflies

The garden's dragonflies were a blue capsule with two gray ovals for wings, flapping at 11 Hz and
darting between random points. This pass replaces them with four species of a Japanese pond in late
spring, modeled in Blender from their anatomy, flown by a small steering model, and given the
behaviors a person sitting by a pond sees: a male that owns a perch, a female tapping
eggs into the water, a hawker patrolling a beat, and black-winged damselflies fluttering along the
river.

Code: `src/dragonflies.rs`. Models: `tools/blender/dragonfly.py` builds
`assets/models/dragonfly/{shiokara_m,shiokara_f,ginyanma,haguro}.glb`, each with a JSON file of its
measurements.

## Species

| Species | Where | Body, wingspan | Look | Behavior |
|---|---|---|---|---|
| Shiokara-tombo male, Orthetrum albistylum speciosum | Pond (2), river (1) | 52 mm, 88 mm | Blue-gray powder on thorax and front abdomen, black tip, blue eyes | Holds a perch, sallies, chases rivals |
| Shiokara-tombo female | Pond (1) | 50 mm, 88 mm | Yellow with black marks, green eyes | Perches low, hovers and taps eggs into the water |
| Ginyanma, Anax parthenope | Pond (1), river (1) | 74 mm, 105 mm | Green thorax, blue band at the waist, brown abdomen | Patrols a beat, hovers, inspects the visitor |
| Haguro-tombo, Atrocalopteryx atrata | River (3) | 61 mm, 83 mm | Metallic green body, black wings | Flutters low, rests with wings closed over its back |

Sources: the Japanese Wikipedia pages for
[shiokara-tombo](https://ja.wikipedia.org/wiki/シオカラトンボ),
[ginyanma](https://ja.wikipedia.org/wiki/ギンヤンマ) and
[haguro-tombo](https://ja.wikipedia.org/wiki/ハグロトンボ), and a
[Japan Times nature column](https://japantimes.co.jp/life/2001/08/24/environment/salty-dragonfly-2)
on the shiokara-tombo. All three fly from April or May. Haguro-tombo prefers gently flowing,
vegetated water, which is why it lives on the river and not the pond.

Left out: shōjō-tombo (Crocothemis servilia), the red one, peaks later in the year, and
chō-tombo (Rhyothemis fuliginosa) emerges from mid-June. Either would suit a later season.

## Models

`dragonfly.py` builds each species from parts: a sheared superellipsoid thorax, ten abdomen
segments, wraparound compound eyes, three leg pairs in two poses, and four wings whose outlines and
veins follow the Comstock-Needham scheme, with nodus and pterostigma. The hindwing is broader at
the base than the forewing, as in the
[Wikipedia anatomy summary](https://en.wikipedia.org/wiki/External_morphology_of_Odonata). Each
body is 5.1k to 5.7k triangles, with a 1024 px atlas for color, roughness and normal, and a
1024 by 512 wing texture with alpha. The haguro adds a metallic map and a clearcoat for its green
sheen. A run of all four takes about 90 s and repeats to the byte.

The glb is a rig by naming: under a root at the wing roots sit `body`, `head`, `abdomen`,
`fore_pz`, `fore_nz`, `hind_pz`, `hind_nz`, `legs_flight` and `legs_perch`, each pivot a plain
translation. +X is forward, Y up, +Z the insect's right. Each wing lies flat in XZ with its leading
edge toward +X, so the code flaps it about local X and twists it about local Z. `rig_up` finds the
nodes once the scene loads.

Rejected: the [CC0 Greater Blue Skimmer](https://sketchfab.com/3d-models/cc0-greater-blue-skimmer-cde335d1ac534a99a6a4e1d8ac816329)
on Sketchfab is the only permissively licensed dragonfly model found, but it is 30k triangles, not
one of our species, and not rigged. The other scans found are CC BY-NC.

Known weak points after the second pass (below), seen in close review renders: the venation
follows the scheme with irregular cells, but no wing was traced from a specimen photo, so cell
counts per field are plausible rather than right for each species; the flight fold of the legs is
still estimated; the thin-film sheen is baked into the color, so it does not shift with the view;
the face is one smooth shell whose top meets the eyes in a crisp line, where a real frons tucks
under them; there are no setae (hairs) as geometry, only as paint. The glb textures load
without mips, so at a distance the finer eye facets and venation can shimmer; the needle atlas in
`src/needles.rs` shows how the game could build a mip chain for them.

## Models, second pass

The first models read well at a few meters but fell short within 10 to 40 cm. We reworked the
parts a close look lands on and kept the node contract, the pivots and `perch_drop` (to within
0.01 mm). Before and after renders of the same views are in `.scratch/dfly2/compare.png`.

- Thorax: the humeral, interpleural and metapleural sutures are now grooves in the mesh, about
  0.17 mm deep on a shiokara-tombo, with extra rings along the slant at each one, and every plate
  bulges a little between them. The interpleural groove fades out halfway down the side, since
  that suture is incomplete in most Anisoptera. The bake darkens the grooves by their ambient
  occlusion. The ginyanma's green is no longer one flat color: deeper on the front plates,
  yellower low on the sides, mottled at two scales, olive in the sutures, with a matte grain and
  pale hairs painted on the front, and rougher in the sutures and the hairs.
- Legs: coxa, femur and tibia are separate tubes of seven or eight sides that taper and swell
  along their length, and their rounded ends overlap into knobbed joints. The tarsus has three
  tarsomeres. Femur and tibia carry two rows of spines that lengthen toward the tip, and each
  tarsus ends in a pair of curved claws. The coxae take the body's color. The legs are also about
  15 percent slimmer.
- Face: the stack of ellipsoids is now one lofted shell, the frons bulging forward and the
  postclypeus, anteclypeus and labrum receding beneath it, with fine sutures between them in the
  normal map, the labrum's dark lower margin, and the mandibles' dark tips at its corners. The
  damselfly's face is smaller than before and sits between its eyes.
- Eyes: facets are about 0.07 mm across, down from 0.15 mm, and larger on the upper eye. The
  unwrap scales the eyes up by half before packing, which gives them about twice their former
  share of the 1024 px atlas, and the face a quarter more.
- Venation: RP2 and the radial and median supplements join the longitudinal veins, which now
  waver slightly where cross-veins meet them. Cells are irregular in size and placement, large
  near the leading edge and smaller toward the trailing edge and the distal margin. Cross-veins
  are thinner than the main veins. The pterostigma is a parallelogram with slanted ends and a
  brace vein, with no cross-vein through it. The forewings no longer lean forward 5 degrees; all
  wings have zero sweep, so the game's twist about the wing's Z axis turns it about its leading
  edge. The hinges did not move.
- Sheen: the clear membranes carry a faint thin-film tint, computed as the reflectance of a
  chitin film (index 1.57) 300 to 450 nm thick for red, green and blue light, with slow waves in
  the thickness. The wing materials add `KHR_materials_specular` (a specular color, which Bevy
  reads as `specular_tint`) and `KHR_materials_clearcoat`. Bevy multiplies a blended material's
  whole output, specular included, by alpha, so on the clear wings the glint is weak except at
  grazing angles. A real view-dependent sheen would need a small custom wing shader: a thin-film
  term from the view angle, added after the alpha multiply. We describe it here and did not
  write it.

Each insect with one leg set is now 8.3k to 8.7k triangles, up from 5.1k to 5.7k, and 12.4k to
12.7k with both leg sets and the wings. The atlas stays at 1024 px and the wing texture at 1024 by
512. Each glb grew from 1.1 to 1.5 MB to 1.6 to 2.2 MB, most of it the wing PNG, which compresses
less with the tint. Two runs still produce byte-identical files.

## Flight

Each dragonfly is a point mass steered toward a goal with an acceleration limit (28 m/s² for the
shiokara, 32 for the ginyanma, 6 for the haguro) and an arrive behavior that slows it into the
goal. The peak vertical acceleration measured in a take-off study was about 20 m/s²
([Pantala flavescens, PMC5772656](https://pmc.ncbi.nlm.nih.gov/articles/PMC5772656)). The body
banks with lateral acceleration and pitches with forward acceleration, and the head turns ahead of
the body in quick glances, as in interception flights where the head tracks the prey first
([Mischiati et al. 2015, Nature](https://www.nature.com/articles/nature14045)).

Wingbeats are 28.7 Hz for the shiokara and 31.3 Hz for the ginyanma, inside the 25–36 Hz measured
for hovering and take-off in
[PMC5772656](https://pmc.ncbi.nlm.nih.gov/articles/PMC5772656) and
[physics/0404041](https://arxiv.org/pdf/physics/0404041). They are off round numbers, so at 60 fps
the stroke never locks into the same few frames. A dragonfly's hindwings counterstroke (half a beat
apart) while hovering and lead by a quarter beat in fast flight, the two modes in the
[Wikipedia flight summary](https://en.wikipedia.org/wiki/Dragonfly) and
a [hovering study of Sympetrum sanguineum (PMC2607445)](https://pmc.ncbi.nlm.nih.gov/articles/PMC2607445).
The haguro beats at 13.7 Hz, our estimate for its slow, butterfly-like flutter, with its hindwings a
tenth of a beat ahead, nearly together with the forewings. No source gave a damselfly frequency.

At about 30 Hz a wing drawn 60 times a second lands on two points of its stroke and strobes. Each
wing in flight therefore also draws two to four copies of itself spread across the stroke at a
third of its opacity, which reads as the blur the eye sees. The copies hide when the wings stop.
The closest documented game technique is the translucent wing cards of
[Gears 5 Hivebusters](https://80.lv/articles/creating-hovering-predators-for-gears-5-hivebusters).
Rejected: per-object motion blur, which smears the body along with the wings.

## Behavior

- Perching. A shiokara male picks a perch that stands proud of its surroundings, near home and high,
  flies a short sally after prey or a rival, and comes back to the same seat. The best perch in the
  garden is the jewel on top of the pond lantern.
- Rivals. A male chases another male that flies over its patch; the intruder flees. Chases are
  capped at 0.6 m above the species' flying band: without it, each flee from a chaser below lifted
  both, and a test pair climbed to 6 m above the water.
- Egg-laying. The female hovers low over the pond and taps the water with her abdomen a little more
  than once a second, leaving a spreading ring each time, while a male may hover above as a guard. The
  shiokara's laying is triggered by flat, reflective water, per its Wikipedia page.
- Patrol. The ginyanma sweeps long loops over the water, stops to hover, and now and then comes to
  hover in front of the camera and look at it.
- Damselflies. The haguro flutters low along the river and settles on low stones with its wings
  standing up and folded back over its abdomen, flicking them open now and then.
- People. Anything perched or laying flies off when the camera comes within about a meter.
- Evening. At dusk each one flies off high and away, and comes back by day.

Not done: the mating wheel, the obelisk posture at midday and head-cocking at prey while perched.

## Perches

Perches come from the scene: rays straight down onto named scenery (rim stones, stepping stones,
lanterns, the shishi-odoshi, fence posts, the bridge) and the river's rocks within reach of a home,
keeping points with an upward-facing surface that stand above the water. The lily pads are added
directly, since they are drawn on the GPU only.

The first version used Bevy's `MeshRayCast`. It walks every mesh in the garden for each ray, and the
perch pass cost 150 ms a frame, which dropped the game to 6–9 fps. The pass now builds a grid of each
object's upward-facing triangles seen from above and looks a ray up in it, one object a frame. It
costs about 1 ms a frame on average and 13 ms at most, for the pond lantern's first pass. The
scenery is searched once and the rocks every 6 s, so rocks the user paints become perches. With the
models loaded, the frame time at camera 7 was the same with and without dragonflies (41–45 ms over
four runs).

## Water

The river runs deeper in play than the bed's starting water level. Dragonflies kept above that
starting level flew under the live surface. `DragonflyWorld::sense` now takes the river's surface
from each read-back of the GPU solver (a few times a second), and a dragonfly skips a perch the
water has risen over.

## Checks

- Tests in `src/dragonflies.rs` fly the behaviors headless at 60 Hz: a percher holds one perch for
  most of 90 s and comes back to it 9 times; a ginyanma keeps moving 67% of the time; a female taps
  19 times in 15 s; two rival males chase and stay within 1.45 m of the water; the wing poses
  stroke, rest, and fold a damselfly's wings back over its abdomen.
- `--follow-dragonfly N` holds the camera 22 cm beside dragonfly N, for stills of the model in
  flight and at rest.
