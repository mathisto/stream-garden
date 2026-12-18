# Cloth, water and blood: a body, a kimono, a guest and a red river (2026-12-17)

The owner's request, in short: cloth, then cloth that soaks up water, then cloth that soaks up
blood, and a blood river. The walker sees their own body in first person and wears a white kimono
that gets wet in the stream or the pond, and wet cloth and wet sandals pick up sand. An NPC sits
in the pavilion, also in a kimono, with a katana. The stretch goal is a duel in which each can cut
the other, so we can watch blood work through the kimono.

This note is the plan for that work: what we found, what we will build, in what order, and the
check that closes each phase. The raw research sweeps, with every source, are in
`2026-12-17-cloth-blood-notes/` (`cloth-sim.md`, `wet-cloth.md`, `blood.md`, `characters.md`).
Each sweep tags its claims as read in a source, seen only in a search snippet, or derived by us;
this note keeps those tags where a number matters.

## What the garden gives us to start

- **A walker with no body.** `src/walk.rs` walks at 1.3 m/s with the eyes at 1.62 m, sits on the
  pavilion's benches, and kneels. The feet follow the ground with a damped spring, and colliders
  are circles and capsules. There is no physics engine. Water deeper than `WADE` (10 cm) stops
  the walker, so today nobody can wade into the stream.
- **A river on the GPU.** `src/gpu.rs` and `assets/shaders/swe.wgsl` solve shallow water on a
  staggered grid (depth, two velocities, foam), with `src/sim.rs` as the CPU reference and
  `--gpu-check` comparing the two. A new carried quantity, such as blood, is one more channel in
  the state buffer and one more advection pass.
- **A pond that is not a fluid.** `src/ripple.rs` draws analytic ring trains from events. Blood in
  the pond needs a small field of its own.
- **Sand that remembers.** `src/gravel.rs` holds the dry garden as a height field with a packed
  core; the rake and the feet already press it. Taking grains out of it for a wet hem fits the
  same field.
- **Skinning without a library.** `src/koi_rig.rs` and `src/koi_mesh.rs` build a skinned mesh in
  code and drive its joints from a system. Bevy 0.20.1's `3d` feature already compiles
  `bevy_animation`, glTF skeletal animation, `AnimationGraph` and morph targets
  (`bevy-0.20.1/Cargo.toml`, `3d_api` and `3d_bevy_render`), so a human body needs no new crate.
- **Wind.** `src/wind.rs` has one gust field (`Wind::gust_at`) that already moves grass, trees
  and chimes. The kimono's sleeves can read the same field.
- **Models from scripts.** Everything in `assets/models/` comes from a Blender 5.3 script in
  `tools/blender/`, plus vendored CC0 scans.

## Prior art: adopted and rejected

### Cloth

- **Adopted: XPBD with many small substeps** (Macklin, Müller and Chentanez, "XPBD", MIG 2016,
  DOI 10.1145/2994258.2994272; Macklin et al., "Small Steps in Physics Simulation", SCA 2019,
  DOI 10.1145/3309486.3340247). Stiffness is set in physical units and does not change with the
  iteration count, and small substeps with one iteration each beat many iterations per frame.
- **Adopted: long-range attachments** (Kim, Chentanez and Müller, SCA 2012). Each particle keeps
  a maximum distance from its pin (the collar, the obi), which stops a long sleeve or a hem from
  stretching under its own weight without stiffening the cloth.
- **Adopted: spheres on the skeleton as colliders.** Spheres are the most reliable body collider
  in practice; capsules show alignment trouble in Unreal Chaos Cloth reports (forum evidence,
  `cloth-sim.md`). A limb is a chain of spheres.
- **Adopted: a skin-to-sim blend per vertex,** as Unreal's cloth painting does. The collar and the
  obi follow the skin exactly, and the sleeves and the hem are free.
- **Adopted: a solver on the CPU first,** with rayon, like `sim.rs`. Two garments of about 2,500
  particles each, 12 substeps and four constraints per particle come to roughly 240,000 constraint
  projections a frame, well inside a millisecond on worker threads. The CPU version is easy to
  unit-test and to read back for the wetness and sand systems. A WESL compute port waits until the
  CPU version is measured over its budget.
- **Rejected: a cloth crate.** `bevy_silk` is CPU Verlet and stops at Bevy 0.17; no XPBD cloth
  crate targets 0.20. `avian3d` 0.8 targets 0.20 but has no cloth, and a full physics engine for
  one robe is more than we need (`cloth-sim.md`, item 4).
- **Rejected for now: self-collision.** It is the most expensive part of cloth and a kimono
  mostly hangs. We revisit it if kneeling folds the robe through itself.
- **Unknown:** no shipped game gives a per-frame cost for character cloth in a primary source;
  we measure our own.

### Kimono

A kimono is cut from straight panels: two body panels, two sleeves, the front overlaps (okumi)
and a collar band. A garment generator can lay those rectangles out flat, stitch their edges, and
get both the simulation mesh and a UV layout in which every panel is a clean rectangle. That last
point matters for the wetness and blood maps (see below). The obi is a stiff band and is skinned,
not simulated. The hem's height is set by the waist tie (koshi-himo), which argues for pinning the
robe at the waist (`cloth-sim.md`, item 5). Furisode sleeves run 85 to 114 cm; an adult's everyday
kimono or yukata sleeve is much shorter, and we start short.

### Wet cloth

- **Adopted: saturation as a scalar,** as in Fei et al.'s porous mixture model ("A Multi-Scale
  Model for Simulating Liquid-Fabric Interactions", SIGGRAPH 2018, DOI 10.1145/3197517.3201392).
  We keep only its state, a saturation in [0, 1], and drop its offline fluid coupling.
- **Wicking constants:** cotton yarn has a Lucas-Washburn coefficient near 1.54 mm²/s and an
  equilibrium rise near 29 mm (snippet); a blend fabric spreads sideways at 4.9 to 5.2 mm/s (read,
  PMC9788630). So a hem dipped in the stream wets a band two or three centimeters above the
  waterline within a minute, and no higher.
- **Drying:** a thin cotton dries in about 2.25 hours and a heavy one in about 5.5 (snippet, DTIC
  ADA276420). We keep real rates and add `--dry-scale` to speed them up for tests and play.
- **Optics:** wet cloth darkens and passes more light, because water (index 1.33) fills the air
  between fibers and the fibers scatter less (WetSpongeCake, arXiv 2401.15628, qualitative). White
  cotton shows this mostly as translucency, which is why a wet white robe looks gray and lets skin
  show. We render it as lower albedo, more transmission and a small specular boost, after
  Lagarde's wet-surface work as summarized by fxguide (`wet-cloth.md`, item 3).
- **Unknown, to measure or estimate:** how much water cotton or silk holds when saturated (we
  start at 1.0 g of water per g of fabric, an estimate), and wicking speeds for silk and linen.

### Sand

Wet grains stick through capillary bridges (Mitarai and Nori's review; about 4e-4 N for
millimeter grains, snippet). No source gives grams of sand picked up per contact. The game
technique is a dirt mask that grows with contact and wetness and decays when dry, as in Uncharted
4's mud wash-off (forum summary). We adopt that mask and tie its growth to the sand that leaves
`gravel::Field`, so the bed loses what the robe gains.

### Blood

- **Fluid constants (read):** density 1,060 kg/m³, viscosity 3 to 4 mPa·s (we use 3.5), about 150 g
  of hemoglobin per liter (`blood.md`, item 1).
- **Color in water (derived from OMLC's hemoglobin spectra):** whole blood absorbs about 124 per
  centimeter (base 10) at 542 nm. A blood fraction of 1e-4 lets 75% of the light through 10 cm of
  water, which reads pink, and 1e-3 lets 6% through, which reads red. Beer-Lambert over the
  water's depth gives the river its color. At 1e-3 the mixture is only 0.006% denser than water,
  so the plume does not sink as a layer: the flow carries it.
- **Advection:** plain semi-Lagrangian advection smears dye. We adopt BFECC/MacCormack on top of
  it, with a limiter (Selle et al., "An Unconditionally Stable MacCormack Method", 2008; Kim et al.
  "Advections with Significantly Reduced Dissipation", the Georgia Tech paper in `blood.md`).
- **On fabric (forensic, read):** a drop lands in under 0.1 s, then wicking between and within yarns
  sets the final stain, which on woven cotton grows well past the drop (Wang, Gallardo, Michielsen
  and Fang, Forensic Science International 374, 2025; Michielsen et al., NIJ 248671). Blood wicks
  more slowly than water: the Lucas-Washburn coefficient goes with surface tension over viscosity,
  so blood's is about a fifth of water's (derived; blood's surface tension of 0.055 N/m is an
  estimate). In wet cloth the blood travels with the water, so it spreads further and paler.
- **Drying color:** oxyhemoglobin turns to methemoglobin and then hemichrome, red to brown. No
  source gave time constants; we tune them and say so.
- **Games:** wound masks as spheres on the body's UVs that grow over time (Tom Looman's Unreal
  write-up) and accumulation maps on skinned meshes (Shadow Warrior, ZTG 2014). No primary source
  covers Sekiro's, Red Dead Redemption 2's or Ghost of Tsushima's blood.

### Bodies, animation and the first-person view

- **Body mesh, two candidates:** Quaternius Universal Base Characters (CC0, glTF, rigged) and
  MakeHuman/MPFB2 for Blender (exports CC0 per the MakeHuman FAQ; the add-on is GPL, which binds
  the tool, not its output). MPFB2 is scriptable from Blender's Python and fits `tools/blender/`;
  Quaternius is lighter and ready today. Phase 1 renders both and picks one.
- **Rejected:** SMPL (research or paid license), raw Mixamo files (no redistribution), the CMU and
  Bandai Namco motion sets (non-commercial terms, conflicting reports). No permissive sword or
  iaido motion capture exists that we found.
- **Animation: procedural.** The walker already has a gait phase, a ground spring and postures.
  Two-bone IK for the legs and arms, a gait driven by that phase, and posture tables written in
  code (standing, bench sitting, seiza, the bow) avoid any license question. No IK crate supports
  Bevy 0.20, and two-bone IK is a few dozen lines.
- **First person:** the body is rendered without its head, and the head is drawn into shadows
  only, as Unreal's owner-no-see setting does; hiding head bones alone leaves a visible stump
  (forum evidence, `cloth-sim.md`). The near plane comes in to a few centimeters so looking down
  never cuts the chest. Mirror's Edge is the reference for a whole body seen in first person.
- **Kit:** zori with tabi socks for the walker. A katana with a blade of about 70 cm and a mass of
  1.0 to 1.3 kg, worn thrust through the obi on the left with the edge up. Seated, the NPC lays it
  on the floor at the right side, edge toward the body, which is common dojo etiquette for showing
  peaceful intent; the sweep could not confirm it in a primary source, so we treat it as a
  convention, not a fact.
- **Duels:** Bushido Blade (one cut can kill, a cut limb stops working), Ghost of Tsushima's
  standoffs and Sekiro's posture are the references. Hits are blade capsules swept between frames
  against the body's spheres. A ragdoll can reuse the XPBD solver on a chain of joints, so the
  stretch goal needs no physics engine either.

## The design

### The body

A human mesh with a skeleton, imported as glTF and driven by our own systems, as the koi are.

- `src/body.rs` owns the skeleton pose: pelvis from `Walker::feet` and the posture, legs by
  two-bone IK onto the ground (the terrain bed, the gravel field's `height_at`, stones and the
  bridge), feet planted on footfalls, arms swinging against the legs, the spine counter-rotating.
  Postures blend from tables: standing, bench sitting, kneeling (seiza), and the bow.
- The walker's camera stays where it is. The body hangs under it, its head is shadow-only, and the
  near plane comes in. Looking down shows the kimono front, the obi, the hands and the zori.
- A debug camera (`--third-person`, and a key) orbits the walker so every phase can be judged
  from outside as well as from the eyes.

### The kimono

- **Pattern.** A generator lays out the panels in meters (body length from shoulder to ankle,
  sleeve length and depth, collar), triangulates each panel at about 3 cm, and stitches the seams.
  The same layout is the UV map, with each panel a rectangle in the atlas, so a map texel never
  straddles two panels and diffusion across a seam follows the stitch table.
- **Solver** (`src/cloth.rs`): XPBD, distance constraints along edges, bending as distance across
  shared edges, long-range attachments to the collar and the obi, sphere colliders on the body,
  and the ground (bed and gravel height) as a floor. Twelve substeps at a fixed 60 Hz, with gravity,
  air drag and the wind field. Mass and stiffness per particle come from the wetness state.
- **Skinning blend.** A weight per vertex: 1 at the collar and under the obi, falling to 0 on the
  sleeves and the hem.
- **Rendering.** A material extension on `StandardMaterial` with the wetness, blood and grit maps
  (below), transmission for wet white cotton, and the fabric's sheen.

### Wading and wetness

- **Wading.** `WADE` becomes a wading depth with a slowdown: knee-deep water halves the pace and
  thigh-deep water is the limit. Each step sends ripples in the pond (`ripple.rs` events) and, in
  the stream, pushes the water (a moving obstacle in the shallow-water bed, so the legs leave a
  wake). Splashes and wading sounds come from the existing audio system.
- **Wetness maps.** Each garment carries texel maps at about 4 mm per texel: water saturation, blood
  (below) and grit. A particle under the water's surface (the river's height from the solver's
  readback, the pond's level) soaks the texels around it to saturation. Water then diffuses
  through the cloth with the cotton coefficient, falls under gravity once saturated, and
  evaporates at the drying rate. Saturated cloth drips: drops fall from the lowest wet particles
  and land in the water as ripples or on the ground as dark spots.
- **Physics of wet cloth.** A saturated particle weighs up to twice as much, bends more easily, and
  clings: a soft constraint pulls wet cloth toward the nearest body sphere. A soaked hem hangs
  straight and slaps against the shins.
- **Look.** Darker, more transmissive and slightly glossier with saturation, so skin shows
  through a wet white robe.

### Sand

- When a wet texel of the hem or a wet sandal sole touches the dry garden, grains move from
  `gravel::Field` into the grit map, in proportion to wetness and contact, and the field loses the
  same volume. Grit darkens and roughens the cloth in the shader.
- Grit stays while the cloth is wet, falls off as it dries (back onto whatever lies below), and
  rinses off in water. Wet sandals also leave damp prints on stone and gravel that dry away.

### The blood river

- **The dye channel.** A blood fraction `c` joins the river's state in `swe.wgsl` and in `sim.rs`.
  It is advected with BFECC and a limiter, diffuses slightly, and leaves at the outflow; total
  blood is conserved within the solver's mass error, and `--gpu-check` compares the CPU and GPU
  channels.
- **Sources.** "Blood river" in the panel and `--blood-river F` set the inflow's fraction (F about
  2e-3 turns the whole stream red; less gives pink threads). Any bleeding body in the water, and
  any bloody kimono rinsed in the stream, adds to `c` where it is.
- **Look.** The water shader absorbs by Beer-Lambert over depth, with hemoglobin's spectrum folded
  into three channels, and adds the red cells' scattering, so a deep pool reads dark red and a
  riffle reads pink in its foam.
- **The pond.** A small grid of blood fraction over the pond's surface, with diffusion and a slow
  drift, fed by bodies in the pond and by the river if the pond is joined to it (to check in
  `pond.rs`).

### Blood in the kimono

- **Sources.** A wound is a sphere on the body that bleeds at a rate. Blood reaches the cloth where
  the cloth touches the wound, and runs down the body under gravity beneath the cloth.
- **Spread.** Blood wicks at about a fifth of water's rate through dry cotton, and moves with the
  water through wet cotton, so it spreads wider and paler there. As it dries it darkens from red to
  brown, and the drying front leaves a darker rim, the coffee-ring effect the forensic papers show.
- **Washing.** Wet bloody texels lose blood into the water they are in, which feeds the river's dye
  channel: wading downstream in a bloody robe draws a red plume behind you.
- **Test hook.** `--bleed X,Y,Z,RATE` (a wound on the walker's body in its own frame) shows
  absorption long before any duel exists.

### The guest in the pavilion

- A second body from the same generator, with different proportions and face, sits on a pavilion
  bench (`pond::azumaya_spot`) in a pale kimono and a dark obi. The katana lies on the floor at
  their right side.
- They breathe, shift their weight now and then, turn their head toward the walker within a
  comfortable range, and return the walker's bow. Their kimono runs the same cloth, seated.
- `--npc 0` removes them, so shots of the garden stay comparable with older ones.

### Stretch goal: the duel

- The walker takes up a katana; the guest stands, bows and draws. Three stances and directional
  cuts from the mouse, a guard, and a simple opponent that keeps distance, waits for an opening and
  strikes.
- Hits: the blade's capsule is swept between frames against each body's spheres. A hit opens a
  wound (as in the blood-in-kimono section) at the contact, scaled by the blade's speed; a cut limb weakens; a deep cut to
  the torso or neck ends the duel. A falling body becomes an XPBD ragdoll.
- Blood drips onto the gravel (a stain map on the field), onto stone, and into the water (the dye
  channel).

## Phases and the check that closes each

Each phase ends with `cargo test --release`, clippy with no new warnings, shots on `--fixed-step`
with the ERROR grep, a contact sheet in `.scratch/cloth/`, a measured cost (`--bench 4 --passes`
and the CPU time of the new systems), and a dated paragraph in this note's status section. A phase
that cannot meet its bar after real attempts records why and what it tried; the work moves on.

| Phase | Builds | Closes when |
|---|---|---|
| 1 Body | Pick the mesh (both rendered), rig and import, `body.rs` with gait, leg IK and postures, the first-person view, `--third-person` | Walking, bench sitting and kneeling look right from outside and from the eyes; feet within 2 cm of the ground in a test along a scripted walk; looking straight down shows the body with no clipping |
| 2 Kimono | Pattern generator, `cloth.rs` XPBD, colliders, pins, skin blend, wind, the material | A 10-minute scripted walk with sits and kneels stays finite, keeps every particle within 2 cm of the collider surfaces and stretches under 5% (tests); cloth costs under 1.5 ms of CPU per garment |
| 3 Wading and wetness | Wading, wakes and ripples, the wetness map, wicking, drying, dripping, wet mass and cling, the wet look | A walk through the stream wets the hem to the waterline plus a wicking band of 2 to 3 cm; a unit test matches Lucas-Washburn's square-root rise; the robe dries at the set rate; total water is accounted for (soaked in, dripped, evaporated) |
| 4 Sand | Grit transfer with the field, falling off, rinsing, damp prints | Stream, then dry garden: grit shows on the hem and soles; the field's volume plus the grit stays constant in a test; dry cloth sheds its grit |
| 5 Blood river | The dye channel in CPU and GPU solvers, BFECC, the shader, the pond grid, the panel switch | `--gpu-check` agrees on `c`; blood is conserved; day, dusk and night shots read red, not brown or black; the channel costs under 0.2 ms of GPU |
| 6 Blood in cloth | Wounds, the blood map, slow wicking, dilution in wet cloth, drying color and rim, washing into the river, `--bleed` | A stain grows, darkens and rims over time in a shot sequence; it spreads wider and paler on a wet robe; rinsing it in the stream shows a plume downstream |
| 7 The guest | Second body, seated pose, katana, breathing, head tracking, the bow, their kimono | Shots of the pavilion by day and night; both garments together stay inside the cloth budget |
| 8 Duel (stretch) | Katana in hand, stances, cuts, hits, wounds, the opponent, the ragdoll, blood on gravel | A scripted duel (`--duel-script`) is deterministic on the fixed clock and ends with blood through both kimonos in the shots |

Phases 1 to 4 depend on each other in order. Phase 5 depends on nothing and can run in a lane
beside them. Phase 6 needs 3 and 5, phase 7 needs 1 and 2, and phase 8 needs all of them.

## Rules for the overnight run

- RULES.md in `.scratch/lanes/` applies: the GPU lock, never touching Satisfactory, never killing
  a rill.exe we did not start, the ERROR grep, the line endings, no `cargo fmt`. If the owner's
  game holds `target/release/rill.exe`, build into another target folder; never stop their game.
- New shaders get new names; existing assets are never overwritten.
- Downloads are limited to the body candidates (Quaternius Universal Base Characters from
  the Quaternius site; MPFB2 and the MakeHuman system assets from their official sites), each in its own
  folder under `downloads/`, with the license file kept beside it and listed in `docs/ASSETS.md`.
  Tools get the usual security check before install.
- At the end of each phase: back up the changed files under `.scratch/merge_backups/`, and if
  commits are allowed, commit that phase with no attribution lines and never push.

## Risks

- **The first human in the garden can look wrong.** A stiff or uncanny body will cost more than
  any cloth bug. The phase 1 comparison and the outside camera are there to catch it early.
- **Cloth instability while kneeling and sitting.** Seiza crushes the robe between thighs and
  calves; no source covers it. Knee and shin spheres, a looser hem constraint while kneeling and a
  higher skin weight around the knees are the first remedies.
- **Readback lag.** The river's height reaches the CPU a few times a second. A waterline that lags
  by a fifth of a second is invisible on a hem, but a wake needs the GPU side, so the legs go into
  the solver as an obstacle, not as a readback.
- **Unsourced constants.** Saturation capacity, sand pickup per contact, blood's drying times and
  its surface tension are estimates. Each lives in one named constant with its status in a comment.
- **GPU contention.** Satisfactory holds most of the GPU; timings swing by a third. Costs are
  medians of three runs, old and new exes alternated.

## Sources

The full lists, with status tags, are in `2026-12-17-cloth-blood-notes/`. The ones this design
leans on:

- Macklin, Müller, Chentanez, "XPBD: Position-Based Simulation of Compliant Constrained
  Dynamics", MIG 2016, <https://doi.org/10.1145/2994258.2994272>
- Macklin et al., "Small Steps in Physics Simulation", SCA 2019,
  <https://doi.org/10.1145/3309486.3340247>
- Kim, Chentanez, Müller, "Long Range Attachments: A Method to Simulate Inextensible Clothing in
  Computer Games", SCA 2012 (`cloth-sim.md`)
- Fei et al., "A Multi-Scale Model for Simulating Liquid-Fabric Interactions", SIGGRAPH 2018,
  <https://doi.org/10.1145/3197517.3201392>
- WetSpongeCake, <https://arxiv.org/abs/2401.15628>
- Fabric wicking and drying, <https://pmc.ncbi.nlm.nih.gov/articles/PMC9788630/>
- Hemoglobin spectra, Oregon Medical Laser Center, <https://omlc.org/spectra/hemoglobin/summary.html>
- Hemorheology, <https://en.wikipedia.org/wiki/Hemorheology>
- Wang, Gallardo, Michielsen, Fang, blood on three cotton fabrics, Forensic Science International
  374 (2025), <https://nij.ojp.gov/library/publications/dynamics-blood-falling-three-types-cotton-fabrics-and-resulting-bloodstains>
- Michielsen et al., NIJ report 248671, <https://www.ojp.gov/pdffiles1/nij/grants/248671.pdf>
- Stam, "Stable Fluids", SIGGRAPH 1999; BFECC advection,
  <https://faculty.cc.gatech.edu/~jarek/papers/Advect.pdf>
- Character wounds in Unreal, <https://tomlooman.com/unreal-engine-render-character-wounds/>
- Quaternius Universal Base Characters (CC0),
  <https://quaternius.com/packs/universalbasecharacters.html>
- MakeHuman license FAQ,
  <https://static.makehumancommunity.org/oldsite/faq/can_i_sell_models_created_with_makehuman.html>

## Status

**2026-12-17, phase 1 (the body).** We rendered both candidates at one pose and light and chose MakeHuman through MPFB
2 over Quaternius: the MakeHuman man has an adult's proportions and a face that reads as a person, the script can make
the guest of phase 7 with other settings, and its head splits off cleanly (sources and licenses in `docs/ASSETS.md`).
`tools/blender/body.py` builds `assets/models/body/body.glb`: a 1.75 m man with eyes at 1.64 m, an Unreal-style
skeleton of 53 joints renamed to plain names, at most four weights a vertex, the head as its own mesh, 30,464
triangles (18,620 body, 11,844 head with the hair). `src/body.rs` poses it from code every frame. The upper body is
posed first and the pelvis hangs where it puts the eyes at the walker's camera; the legs reach the ground by two-bone
IK, planted where they land and swung between footholds in step with `walk.rs`'s gait phase, heel up before toe-off
and toes up at heel strike; standing still, a foot out of place takes a step. Posture tables blend standing, the
bench, seiza and a bow over each (B, or `--pose bow`); the arms swing against the legs or rest on the thighs, palms
down. In first person the head draws only into the sun's and moon's shadow maps and the pond's mirror (render layer
3, added to every directional light), and the camera's near plane is 4 cm; `--third-person DEG` and V show the body
from 3 m. `BodyColliders` holds 51 spheres along the bones in world space each frame for the kimono. Tests: two-bone
IK meets reachable targets to 1e-5 m and straightens toward unreachable ones; along a 15 s scripted walk over bumpy,
sloping ground a planted foot touches the ground within 4.5 mm and no foot sinks more than 2.3 mm; stepping the
posture weights by 1% moves no joint more than 2.4 cm. Posing costs 0.043 ms of CPU a frame. With the walker
standing, three `--bench 4 --passes` runs each way put the passes' GPU time at a median of 16.17 ms with the body and
15.40 ms with `RILL_BODY=0`; that 0.8 ms is inside the runs' own 1 ms spread (Satisfactory and another lane's rill
shared the card), and the shadow pass read 3.07 ms against 3.12 ms, so the body's cost sits below what this bench
resolves. Shots and the contact sheet are in `.scratch/cloth/phase1/`. Weak points: the
undergarment is painted onto the skin with a jagged edge (the kimono will cover it); the arm swing is small and
stiff; at the pond's rim one knee can rest over the edge stone; the outside camera has no collision and can sit in a
tree; a bow from the bench or from seiza has only been tested in code, not shot (B needs the keyboard).

**2026-12-17, phase 2 (the kimono).** `src/kimono.rs` cuts the robe from a pattern sized for the 1.75 m body:
back, front and okumi panels, two sleeves and the collar, white cotton to the ankle. Nine panels hold 3.03 m2 of
cloth on a 3.5 cm grid; sewing the 18 seams leaves 2,592 particles and 5,008 triangles (a 3 cm grid cost 2.0 ms a
step). Each panel is one rectangle of the atlas, 598 by 379 texels at 4 mm with a two-texel gutter;
`Garment::texel_vertex` takes a texel to its particle and `Garment::seams` lists every seam's vertex pairs.
`KimonoSpec` holds the sizes and both colors for phase 7. The obi is a stiff band skinned to the pelvis and spine;
the zori and tabi are skinned to the feet. `src/cloth.rs` runs the robe on the CPU with small-steps XPBD at a fixed
60 Hz in 12 substeps. The first pass let each particle stray up to 40 cm from its skinned place by its skin weight,
dressed the robe with the arms level, and in play the sleeves bunched at the shoulders over bare forearms; the owner
saw the cloth jump about on a walk and the arms come through it. The second pass replaced the leash with NvCloth's
and Chaos Cloth's skin-relative constraints: each particle keeps within a max distance of its skinned place and no
deeper than a backstop behind it along the skin's normal. The collar, the band under the obi and the robe above it
have a max distance of 0 and ride the skin, which gives a clean V and a closed overlap; the sleeve's fold keeps
within 3.5 to 5.5 cm of the arm and its bag swings up to 30 cm; the skirt has 2 cm at the hips and 25 cm at the hem,
the front overlap twice that. The robe is now dressed with the arms 45 degrees down, so a hanging sleeve covers the
upper arm and half the forearm; the drape is relaxed toward the pattern where it squashed the sleeves on the bias,
and every edge rests at its dressed length. Skinned places are pushed out of the spheres, the ground and the seat;
the arms collide as tapered capsules from sphere to sphere rather than a run of three spheres with gaps between.
The jump came from the game's frames, which the cloth ignored: a frame long enough for two or three steps ran
them all to the frame's pose, and between steps the whole robe was carried rigidly with the skin and snapped back
at the next step. `cloth::Player` now ends each step at the body's pose for its own moment and draws the free
cloth blended between its last two steps. A new test measures it on a 0.7 m/s walk, as the RMS acceleration of the
free cloth against the pelvis: at 144 fps it fell from 588 to 35 m/s2, at a choppy 30 to 50 fps from 42 to 18,
at 23 fps from 22 to 13, and at 60 fps it is the cloth's own 30 m/s2, half of it the hem knocked by the legs.
Standing still, the free cloth moves 4.8 mm/s RMS and 1.8 mm over 5 s. On the walk an arm goes 1.6 to 1.9 cm into
a sleeve in the 99th-percentile frame, at the armhole under the shoulder seam and at the bag's inner corner.
The second pass closed one of the four bars over ten minutes of scripted walking, bench sits, seiza, bows,
turns and a teleport each minute: the cloth stayed finite and restarted only on the first frame and at the ten
teleports. The deepest free particle went 5.0 cm into a sphere, the median frame's worst free-to-free edge
stretched 37% and the worst 131%, and the kimono cost 1.89 to 2.08 ms a step in the game. Its weak points: in
seiza the forearms showed through gaps in the sleeves and a patch of knee through the skirt; a stride parted the
looser overlap to the knee; from behind the calf could show under the back hem; standing, the first-person view
saw the obi and the feet but little robe; the upper back read puffy. Shots and the comparison with the first pass
are in `.scratch/cloth/phase2b/`.

**Phase 2, third pass.** We measured against the body itself rather than the spheres. `src/bodysurf.rs` loads the
skin of `body.glb`, welds its UV seams (9,740 vertices to 8,792) and keeps a 1 cm grid in the bind pose that
names the nearest vertex of any point. A posed point is mapped back into the bind pose through one bone at a
time; the vertices that bone weighs at 0.1 or more are skinned to the pose, and their tangent planes give the
signed distance (Hoppe et al., SIGGRAPH 1992, in the nearest-point form of Unreal Chaos Cloth's skinned level
sets, <https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/ChaosCloth/FSkinnedLevelSetCollisionData>).
Measured that way, the second pass left free cloth 4.7 cm under the skin in the median frame, 14 cm in the
99th-percentile frame and 16.5 cm at worst: the upper front skirt against a thigh, the back skirt against the
calves, and seiza, where the skinned calf and thigh run into each other. A rigid signed-distance grid per bone,
which we built first, puts phantom limbs past every bent joint and has no inside at the cut ends, so we dropped
it; Macklin et al.'s local optimization against a signed distance field (SCA 2020,
<https://di.ku.dk/english/research/groups/simulation/research-results/local-optimization-for-robust-signed-distance-field-collision/>)
needs such a field and was not tried. Colliding the cloth with the skin surface (`RILL_CLOTH_SKIN=1`) brought the
median frame's depth to 3.5 cm, but the 99th-percentile frame stayed at 14 to 15 cm and the worst rose to 17.5
to 19.9 cm; the median frame's worst edge stretched 52 to 55% (40% on the spheres) and the worst 188 to 214%,
and a step cost about twice as much (3.2 to 3.9 ms on one thread against 1.6 to 1.9 ms). The spheres stay the
collider. The surface now dresses the robe instead: the drape sat up to 4 cm inside the mesh beside the
collar's V and over the thighs, and `kimono::build` pushes the riding cloth off the skin before `relax` and the
free cloth outside the sleeves during its last 100 rounds. That leaves 8 hanging sleeve particles inside the
skin, 1.8 cm at most, and every free edge at 0.90 of its pattern length or more.

The skinned places alone, before the cloth moves, were where much of the stretch came from. With the skirt
skinned to the thighs, the skirt's worst link between skinned places stretched 142% in the median frame, 340%
in the 99th-percentile frame and 518% at worst, with 35% of its links past 5%. A rig gives a skirt its own
bones for this, and `kimono::skirt_joints` adds two: one between the hips that turns by the mean of the
thighs' turns from the dress pose, and one between the knees that turns by the mean of the shins'. The skirt's
leg weights go to them. Its skinned places then stretch 14% in the median frame and 85% at worst, with 6.7% of
links past 5%, and the cloth's own worst edge fell from 116% to 61% in the 90th-percentile frame and from 132%
to 90% in the 99th. The joints cost sphere depth, since the thighs now push into a skirt that no longer follows
them: 6.2 cm at worst against 4.7 cm. Links whose two ends keep within 6 cm of their skinned places, where the
skin's stretch is forced on the cloth, stretch 47% in the median frame and 95% at worst on the skin alone. The
sleeve's armhole seam rides the trunk beside sleeve cloth that rides the arm and stretches 380% between them,
but that cloth is free on a 25 cm leash. The 5% bar therefore asks the cloth to be tighter than its own skinned
places, and it is not a fair bar until the held places stretch less than 5%, which needs a rest pose and
weights fitted per region of the robe rather than per bone segment.

The bars over the same ten minutes, the second pass's figure in parentheses. Finite, with restarts only on the
first frame and at the ten teleports: pass (pass). Under 2 cm inside the body: fail, 6.2 cm into a sphere
(5.0 cm); under the real skin 4.4 cm in the median frame (4.7 cm) and 13.2 cm at worst (16.5 cm).
Free-to-free edges under 5%: fail, the median frame's worst edge 38.5% (37%), the 99th-percentile frame's 90%
(84 to 90% in our reruns), the worst 111% (131%), and 6.0% of free edges past 5% in the median frame (6.5%).
Cost under 1.5 ms: fail, a median of 2.27 ms a step over three `--bench 4 --passes` runs standing
(2.21, 2.27 and 2.27 ms) against 2.28 ms for the second pass (2.18, 2.28 and 2.37 ms), alternated, while
Satisfactory and other lanes held the machine (frames took 53 to 142 ms). The cloth steps on the main thread,
so that figure is both the main thread's time and the total. Standing still, the free cloth moves 4.0 mm/s RMS (4.8 mm/s). Arms stay in the sleeves: 2.0, 1.8 and 1.8 cm
deep at 60, 144 and 23 fps (1.9, 1.6 and 1.7 cm), inside the test's 3 cm; pushing the sleeves' drape off the
arm's skin as well let the arm 3.0 cm in at 23 fps, so the sleeves keep the spheres' drape. The walk's free
cloth jolts about a fifth more against the pelvis, 36 m/s2 RMS at 60 fps (30), as the hem now meets legs it no
longer follows. `cargo test --release`
passes and clippy shows the four old warnings. The ten-minute test now guards 6.5 cm, 150%, 15.5% of free edges
past 5% in the 99th-percentile frame, and the skirt's skinned places under 100%.

We tried and measured in this pass, each over the ten minutes: colliding with the skin (above); one more
contact pass at the end of each colliding substep (2.8 cm into a sphere, but the median frame's worst edge rose
to 155% and the worst to 408%); keeping 30 or 50% of the legs' weight on the skirt beside its joints (the skirt's
skinned places stretched up to 425 and 835%, and the cloth's 99th-percentile edge was 120 and 109%); and
smoothing the weights over 40 rounds instead of 10 (the sleeves' skinned places reached 536% and the
99th-percentile edge 117%). From the second pass: skinning the skirt to the pelvis alone (the median frame's
worst edge went to 57%), capsules on the legs too (max 184%), collisions every substep (4.0 cm deep, but the
99th-percentile edge rose from 93% to 111% for 0.14 ms), 8, 10 and 24 substeps (24 changed nothing, so the
stretch does not come from too few iterations; 8 cost 1.17 ms but let cloth 6.0 cm into a sphere), a tighter
leash on the overlap (258% worst edge, against 120% with twice the room), a skirt 1 cm thicker (151%), and
turning the sleeves' drape to hang plumb, which squashed their cells to a sixth of their length. We did not try
self-collision for seiza's folds or a layered overlap: the deepest particles in seiza sit where the skinned
calf and thigh overlap each other, which neither would fix. On cost, the riding particles were already out of the
solve (links between two of them are dropped and the prediction skips them), the positions were already
`Vec3A`, and each particle already tests only the spheres its bone group can reach (1 to 3 on average). Running
the per-particle pass on rayon's four solver threads cost more in the game than it saved (a standing shot read
4.3 ms a frame against the second pass's 2.8 ms), so it stays serial. We did not try stepping the cloth on
`AsyncComputeTaskPool` a frame behind: it would take the cost off the main thread but not lower the total.
Shots and the comparison with the second
pass are in `.scratch/lanes/kimono3/` (`compare.png`, `shots/`). On the sheet, the side walk shows a fleck
of leg at the front opening where the second pass showed a streak from the thigh to the hem; seiza at the pond
no longer shows a knee through the skirt; the skirt lies smooth over the thighs in seiza's first-person view,
where the second pass had crumpled panels standing up; and standing in first person shows the robe below the
obi. Weak points: from behind, the stride kicks the back hem up over the calf, since the hem no longer follows
the legs; the upper back still reads puffy; the chest still shows in the collar's V in seiza.

**2026-12-17, phase 5 (the blood river).** Built in a lane beside phases 1 and 2; the details are in
`2026-12-17-blood-river.md`. The river carries a blood fraction on the CPU and the GPU in flux form with Zalesak's limiter, since a semi-Lagrangian
MacCormack step lost 5.7e-3 of the blood in a closed basin against 4.8e-7 for the flux form.
`--gpu-check` agrees on the fraction to 1.9e-7 with the same blood volume. A separate 128 by 128 grid
covers the pond, which is not joined to the river. Both shaders color the water with hemoglobin's
spectrum (8 merged bands) and the red cells' scattering. Day and dusk read red; at night the water
reads dark red where a lantern reaches it and near black in the unlit channel, under the night
grade's rod vision. On the GPU the blood passes take 0.045 ms a substep (0.18 ms at `--bench 4`,
0.09 ms in play) and the shading no measurable time. Phase 6 bleeds into the water through
`blood::BloodSources::bleed` and `pour`. The night shots are a partial pass: making the unlit
channel read red would need an exception in the night grade or light that never reaches the water.

**2026-12-17, phase 3 (wading and wetness).** Built beside the kimono lane in new modules, `src/wade.rs`,
`src/wet.rs` and `src/cloth_cling.rs`, with one `mod` line in `cloth.rs`. Wading replaces `WADE`. The pace falls as
1 / (1 + depth / 0.5 m), so knee-deep water halves it as the plan asks. Water deeper than 0.65 m, mid-thigh on the
1.75 m body, stops the walker, and so does a depth times speed over 0.6 m2/s, the low end of what people kept their
feet in when tested in floodwater (Abt et al. 1989; Jonkman and Penning-Rowsell 2008,
`doi:10.1111/j.1752-1688.2008.00217.x`). Each leg that crosses the river's surface becomes a disc of 6 to 8.5 cm in the
shallow-water solver, on the CPU in `sim.rs` and on the GPU in `swe_wade.wgsl`, a copy of the blood-river shader that
`gpu.rs` now runs. Faces inside the disc take the leg's velocity (a Brinkman penalty), and water running past it
makes foam. In a test a leg stands in a 0.6 m/s current: the water behind it runs at 0.07 m/s against 0.89 m/s
beside it, with foam of 0.30 round it and in its lee. With no walker `--gpu-check` still agrees, at 1.1e-4 m/s in u
and 1.7e-4 in w after 240 substeps with equal volume. In the pond, footfalls and moving legs send rings through
`ripple.rs`, and drops falling off the hem land as small plops. `cargo test --release wade_probe -- --ignored`
prints the settled river's depth and speed every half meter, and the pond's depth, for picking wading lines.

The wetness map covers the kimono's 598 by 379 texel atlas. Cloth below the water line fills to saturation; the
line is the pond's level, or the river's height from the solver's readback at the particle. Water then moves
through the cloth as a Richards equation with a sharp front: a capillary head that falls as the cloth fills,
gravity, and a conductivity for capillary water (above the 45% bound in the fibers) and for free water (above
80%). It crosses the 3,325 seam links between panels and drips off 1,574 free-edge texels. The drips gather at the
nearest particle and fall as 0.05 g drops. Evaporation runs at a constant rate set by a thin cotton drying in 2.9
hours, over `--dry-scale`. A ledger counts water soaked in, dripped and evaporated against what the cloth holds.
The tests: on a flat strip the front climbs as h = a + b times the square root of t, with b2 = 1.50 mm2/s against
the yarn's 1.54 (r2 0.99991 from 2 to 64 minutes; the capillary conductivity is calibrated to it). Hung, gravity
holds the front under the 29 mm equilibrium: 27.3 mm after an hour, against 28.6 mm from the rise equation. A
soaked strip dries in 175 s where the set rate gives 174 s, and the books balance to 1e-4 through a dip, a lift,
drips and drying. In play the ledger is off by 2 to 6 mg of 130 to 160 g soaked in.

The bar of a 2 to 3 cm band from a walk through the stream is met only by standing in it. With the yarn's own
coefficient the front climbs 4.9 mm above the line in a 12 s crossing and 20.9 mm after 15 minutes standing in
25 cm of water (both in a test on the real garment), because with gravity the rise needs about 9 minutes to reach
2 cm. The plan's "within a minute" came from a blend fabric's sideways spread of 5 mm/s, which the yarn's
coefficient does not support. We kept the yarn's number and added `--wet-lapse N`, which runs the cloth's water N
times fast: the shots stand 20 s midstream at 30 times, ten minutes of wicking.

Each particle's wetness sets its mass (its dry mass plus its water, twice the dry weight when soaked, at the
plan's estimate of 1 g of water per g of cotton) and its stiffness (half when soaked), and `Cloth::cling` pulls wet
free cloth within 4 cm of the body onto the nearest sphere, harder the wetter it is (`RILL_CLING=0` turns it off).
The shader treats the cloth as a layer that scatters and barely absorbs. When water replaces the air between the
fibers its scattering falls with the squared index contrast, to 0.16 of dry (fiber 1.55, water 1.33), so wet white
cotton reflects about 0.53 over the robe's own shade, and where the map says it lies on the body, the skin's color
comes through. It also loses its sheen, passes 0.2 more light from behind and turns glossier. Lekner and Dorf's
water-film darkening, the model behind the plan's wet-surface sources, leaves white at 0.81 of its brightness and
shows no skin, so we set it aside. `--wet-view` paints the map: blue for capillary water, red for free water.

Cost: a substep of the wetness takes 0.6 ms on one thread over a wet hem; spread over rayon's workers it took 2.3
ms (and 1.4 ms in chunks of 16 rows), so it runs on one. The game updates the wetness every 0.1 s, and only on the
runs of atlas rows that hold or meet water and their neighbors. Panels sit side by side in the atlas and share
its rows, and the folded skirt is wet 48 to 65 cm along the cloth, so standing in 38 cm of the stream an update
works 124 of the 379 rows and costs 2.9 ms on the main thread (0.2 ms for the water line, 0.7 for the rows'
heights, 1.3 for the step, 0.2 for the cloth, 0.04 for the skin and 0.4 for the map), down from 4.9 ms when the
step took every row from the hem to the highest wet one. That averages 0.3 ms a frame, as a 3 ms spike every
sixth frame; walking out and dripping, an update costs 3.2 to 3.4 ms. At `--wet-lapse 30` an update runs 12
substeps and costs 4.7 to 5.4 ms. The cling costs 0.05 to 0.12 ms a frame and the legs 0.008 ms. Three `--bench
4 --passes` runs each way, standing midstream against standing on the bank, read frame times of 33.6, 28.3 and
27.6 ms against 29.9, 27.1 and 44.6 ms, and the solver's GPU pass 0.69, 0.64 and 0.48 ms against 0.78, 0.56 and
0.49 ms, all inside the runs' spread while another lane shared the card. Shots and the contact sheet are in
`.scratch/cloth/phase3/`; the tools there take them again. Weak points: the update's spike could move to a
background task, or skip the dry sleeves, which share the skirt's atlas rows; in sun the wet skirt reads as a light
gray shade more than as wet cloth; the robe itself is no obstacle in the water and floats on no current, and it hides
the legs' wake, which at 6.25 cm cells is small; seen from behind, the wet skirt parts over a calf, with cling on
or off, as phase 2's dry skirt did on a walk; the pond's rim stones are not solid, so a walker passes through
them; the water line lags the river by its 0.1 s readback; first person looking down sees the water, the hands
and the feet, while the obi hides most of the robe; and the skin shows through only where cloth comes within 2 cm
of a body sphere. For phase 4, grit can use the same atlas and `wet::Sheet` (texel to particle, seam links and
free edges) and read `Wetness::s` for how well grains stick; the soles' wetness is not kept yet, and belongs per
foot in `wade::Wading`, from the depth at each footfall and a drying clock. For phase 6, blood can ride the same
fluxes: carry a stain amount per texel, move it with the water's face, link and drip fluxes, and give it its own
slower spread and the ledger's checks.

**2026-12-17, phase 4 (sand).** `src/grit.rs` moves sand between the dry garden's gravel (`gravel::Field`), the
robe, the zori, the river and the ground beside the garden, and books each transfer in a ledger. The robe's coat is a
bulk volume of sand per texel of phase 3's atlas, on the same `wet::Sheet`. A texel holds up to `GRIT_MAX`, a layer
0.2 mm thick, times its stickiness, which rises with saturation and reaches 1 at `wet::S_BOUND` (0.45), where
capillary water reaches the surface. Cloth within `CONTACT` (1 cm) of the sand takes it up within half a second. A
wet zori flicks sand up at each step on the garden (`KICK`, 4 cm3 from a soaked sole), spread over the wet cloth
within 30 cm of the foot, weighted to the lowest few centimeters and to the cloth behind the foot; only what a texel
has room for leaves the gravel, so the bed loses what the robe gains. Sand a drying texel no longer holds falls
within 1.5 s onto what lies under it: the gravel, the river (booked as rinsed) or the ground beside the garden.
Under water it rinses off within 2 s. Each sole keeps its wetness in `wade::Wading`: a footfall in water deeper than
2 cm over the sole soaks it, a foot standing in water keeps it soaked, it dries over 5.5 hours (the DTIC report's
cotton duck, for the tabi), and each damp print takes a tenth of its water. A step on the garden fills 60% of the
room left on the sole, up to 3 cm3 when soaked; a step sheds what a drier sole no longer holds, and a step into
water rinses it. A wet sole leaves a damp print on gravel, stone and wood: an alpha-blended oval in the zori's
outline that follows the ground, darkens it by up to 45% and adds a glossy film, and dries over 300 s. Soles and
prints dry on the game's clock times `--dry-scale`; `--wet-lapse` speeds only the cloth's wicking. The kimono's
shader draws the coat as 2 mm grains, each there or not by a hash against the coat's share, each with its own shade
and one in eight a dark fleck, darker when wet, rough, without sheen and passing no light. We chose 2 mm because a
wet capillary bridge on a grain of radius r holds about 2 pi gamma r, 4.5e-4 N at r = 1 mm, four times that grain's
weight in granite; in our trial shots 1 mm grains on the 4 mm texels barely showed on the wet hem from 1 m. The
zori and the tabi take sand and wetness as vertex colors per foot. `--grit-view` paints the coat orange over white,
and `RILL_GRIT=0` turns the module off. Every amount above is an estimate (we found no measurement of sand picked up
per contact) and lives in one named constant.

The tests: through two seconds of contact, three kicks, three steps and a minute of drying, with sand landing on the
gravel, on a stone, beside the garden and in water, the gravel's volume plus the sand on the cloth and the soles,
beside the garden and rinsed stays within 4.7e-10 m3 of the start: 5.8e-5 of the 8.05 cm3 moved and 6.5e-9 of the
gravel, against a stated tolerance of 1e-3 of what moved. That gap is the gravel's f32 heights rounding each deposit;
the ledger books the rounding apart and balances to 1e-12 m3. Wet cloth keeps its whole coat for a minute; at
saturation 0.3 it holds 0.667 of it, its stickiness; dry, it holds none, and all of it lands back on the gravel.
Ten seconds under water leave 0.7% of the coat. On the dressed robe, four kicks with the skirt wet to 30 cm leave
1,770 texels past half a coat, all of them below 12 cm.

In the game (`.scratch/cloth/phase4/tools/shots.sh`) the walker wades the stream for 8 s, crosses the stepping
stones and walks along the gravel. The lowest cloth stays 1.0 to 2.2 cm over the sand, above `CONTACT`, so the
hem's sand all comes from kicks: 9.0 to 10.7 cm3 on 12,200 to 12,600 texels, 2,200 to 2,700 of them past half a
coat, which show as dark grains along the bottom of the hem and up the back of the skirt. Each soaked sole holds
2.52 cm3. With `--dry-scale 10` the hem dries and its sand falls within 23 s: 4.24 cm3 back on the gravel and 0.04
cm3 beside it, while the soles, which dry over 33 minutes at that scale, keep theirs. Walking back into the stream
rinses 15.81 of the 15.83 cm3 picked up. Through every run the gravel plus the sand stays within 1e-6 to 3e-5 of
what moved. On the gravel the damp prints show as a darker, glossier oval inside the pressed print. On a stepping
stone a print lies on the stone's tilted, domed top (blue in `--grit-view`), but on the dark lichened stone in shade
it does not read.

Cost, on the main thread, as means over 600 frames in the shots: the soles 0.007 to 0.011 ms a frame, the coat 0.020
to 0.067 ms a frame (it updates every 0.1 s, so about 0.2 ms an update; the longest update in a run took 0.2 to 1.2
ms, and 4.0 ms in one run), the prints and the feet 0.004 to 0.006 ms. Three `--bench 4 --passes` runs each way
after the walk, alternated with `RILL_GRIT=0`, read frame times of 27.5, 27.1 and 29.9 ms against 28.3, 27.5 and
33.7 ms, the main opaque pass 1.04, 1.00 and 0.97 ms against 1.08, 1.01 and 1.02 ms, and the transparent pass, where
the prints draw, 0.37, 0.33 and 0.33 ms against 0.33 ms in each run. The differences sit inside the runs' spread, on
a machine other lanes shared.

Shots and the contact sheet are in `.scratch/cloth/phase4/`; the tools there take them again. Weak points: the hem
never touches the sand while walking, so contact pick-up only works when cloth drags or the walker kneels; the kick
model spreads sand by distance and height alone, with no trajectories, so it can land sand on cloth the foot could
not reach through the skirt; a damp print on sunlit gravel reads mainly as a gloss, and on the raked furrows its
darkening is lost in the furrows' shadows; the prints are 25 by 11 meshes, 40 at most, that drape over the ground
and do not take the gravel's later rakes or footprints; the soles hold their sand until a step into water while
they stay wet for hours; and runs with the same flags differ in the skirt's drape, so shots of the normal and
false-color views come from different runs. For phase 6, blood can follow the same pattern: a per-texel amount on
`wet::Sheet`, `TexelsOf` from particle to texels, `Below` and `land` for drops falling onto water, gravel or ground,
a ledger with its own test, and a channel of the kimono's map that the shader reads.

**2026-12-17, phase 6 (blood in the kimono).** `src/stain.rs` keeps blood per texel of phase 3's atlas, on the same
`wet::Sheet` as the water and the sand: the whole blood a texel holds, the part still liquid, and how much of it has
oxidized to methemoglobin and on to hemichrome. The liquid in a texel is the robe's water plus the liquid blood, one
mixture that moves by phase 3's Richards equation with its own constants. The capillary head scales with surface
tension over density and the conductivity with density over viscosity, so Lucas-Washburn's coefficient for blood alone
is 0.22 of water's (0.055 against 0.072 N/m, 3.5 against 1.0 mPa·s), and blood moves as its share of the mixture's
flux. In dry cotton the liquid is all blood and creeps; in wet cotton the blood joins water that already conducts, so
the same volume spreads wider and paler. Past saturation a film head of 1 cm per unit pushes the excess on, and past
twice saturation it drips. The weave's conductivity varies by up to 45% over 12 mm cells and runs 1.3 times faster
along the warp, so fronts come out uneven. Liquid blood dries at the robe's rate over its water, 80% of its volume;
at the stain's edge it dries twice as fast and the liquid within 12 mm flows out to make up the loss, carrying
hemoglobin to a rim, the coffee-ring effect. Fresh blood's oxyhemoglobin turns to methemoglobin with a time constant of 6 hours and
on to hemichrome over 72 hours, a tenth as fast while liquid. No source gave these times for a stain on cloth, so
they, and the powers of fresh blood's transmittance that color the oxidized forms, are estimates tuned by eye:
over white cotton a soaked texel reads sRGB (0.64, 0.03, 0.0) fresh and (0.26, 0.10, 0.0) as hemichrome. The map
holds the light each channel loses, from phase 5's hemoglobin spectrum over a light path of six layer thicknesses,
and the shader multiplies the cotton by what is left and makes it glossier where blood is liquid; the grit and
wetness code paths are unchanged. Under water liquid blood leaves a texel within 3 s and dried blood within 120 s,
into the river or the pond through `BloodSources::bleed`; overflow and run-off gather at the nearest particle into
0.05 mL drops that land in the water (the same sources) or on the ground, which is booked but not drawn.

A wound (`--bleed X,Y,Z,RATE[,START[,STOP]]`, in the body's rest frame, mL/s) rides the bone of the nearest collision
sphere and keeps its height over it, up to 6 cm, since the spheres sit inside the skin. Each 0.1 s its blood runs down
the spheres under gravity in 1 cm steps until cloth lies within 2.5 cm, it leaves the body, or it reaches the water.
The robe takes it as a spot 12 mm wide on the layer touching the skin and on any layer within 2 cm over it. The first
version gave it all to the nearest texels: those were the inner front panel's, under the outer one, and the stain held
0.44 mL without showing at all. `--blood-age N` runs the color's chemistry N times fast, `--wet-robe S` starts the
robe wet at saturation S, `--blood-view` paints the map in false color (gray clean, red fresh, blue oxidized, darker
for more blood), and `RILL_STAIN=0` turns the module off.

The tests: in a dry strip blood's front follows the square root of time with b^2 of 0.345 mm2/s against water's 1.502,
a ratio of 0.230 where surface tension over viscosity gives 0.218 (41.8 against 81.9 mm after an hour). 0.5 mL on dry
cloth covers 349 texels at a mean of 0.60 saturation; on cloth wet at 0.6 it covers 1,017 at 0.20, and green light
through the mean rises from 0.006 to 0.068. Before drying the edge holds 0.38 against 0.50 inside; dried, the edge holds
0.60 against 0.20, and the middle has gone from transmittance (0.48, 0.008, 0.0005) to (0.24, 0.12, 0.09), browner and
darker in the red. With dripping and washing both exercised, 0.24 mL in balances against 0.084 washed, 0.017 dripped and
0.139 held to 1e-4 of the total.

In the game (`.scratch/cloth/phase6/tools/shots.sh`) a wound on the left of the chest bleeds 0.05 mL/s from 1 s to 15
s. With the cloth's clock 20 times fast, drying 10 times fast and the chemistry 10 times more, the stain is crimson at
5 s, 0.45 mL on 245 texels at 15 s, and dry and dark brown at 60 s: 0.70 mL on 340 texels, a mean saturation of 0.86
and a peak of 2.3. With drying at the real rate, after 25 s the same wound covers 495 texels at a peak of 0.81 on the dry
robe and 4,253 texels at a peak of 0.33 on a robe wet at 0.6: 8.6 times the area at 0.41 of the depth, running down
toward the obi, and reading orange-red where the dry stain is crimson. A thigh wound bleeding 3 mL/s for 15 s on the
bank leaves 4.4 of its 45 mL in the robe; 40.6 mL drips onto the grass. Wading in, 1.4 mL washes out within 30 s and
1.5 mL by 45 s, which clears the stain below the waterline; the rest lies above it, since the wound sits 60 cm up
and the water is 38 cm deep. That is about 0.1 mL/s into a stream where phase 5's 50 mL/s source draws one plume, so
no plume shows. A 25 mL/s cut to the thigh while standing midstream, an arterial bleed, sends 540 of its 550 mL into
the river, nearly all as drops off the soaked robe and 4 to 5 mL washed out of it, and draws a dark red cloud from the
legs about a meter downstream to the riffle, by day and at dusk. Through every run the books close to 1.5e-5 mL or better.

Cost, on the main thread, as means over 600 frames in the shots: 0.04 to 0.49 ms a frame for a stain on a dry robe,
1.0 to 1.8 ms on the wet robe of 4,253 texels with the cloth's clock 20 times fast, whose longest update took 26 ms,
and 0.5 to 2.1 ms through the rinse. Three `--bench 4 --passes` runs each way at 21 s, with
the chest stain of 0.7 mL wicking at the real rate, alternated with `RILL_STAIN=0`, read frame times of 27.9, 26.9
and 25.9 ms against 28.3, 26.7 and 26.6 ms, and the main opaque pass 1.30, 1.26 and 1.29 ms against 1.26, 1.29 and
1.23 ms; there the stain took 0.11 to 0.12 ms a frame and its longest update 1.1 to 2.2 ms. The differences sit
inside the runs' spread.

Shots and the contact sheet are in `.scratch/cloth/phase6/`; the tools there take them again. The bar is met for
the stain: it grows, darkens and rims, and spreads wider and paler on the wet robe. It is met only in part for the
rinse: the robe washes out on cue and the books show it reaching the river, but a robe holds a few milliliters
against the tens per second a visible plume needs, so the plume shot uses a bleeding wound. Weak points: the rim is
clear in the numbers and in `--blood-view` but faint in the normal render; at 4 mm a texel the stain's edge reads as
pixel steps from 1 m; the dilute stain on wet cloth reads orange more than pink; blood on the skin and on the ground
is not drawn; and with the cloth's clock sped up, a large wet stain costs a hitch of up to 26 ms. For phase 8, a cut
can become a `WoundSpec` at the blade's contact point in the body's rest frame, set on the body by `place_wounds`
(today it runs once, on the command line's wounds, when the body first appears), the cloth will need its own slit, and `fall_drops` already
knows where each drop meets the ground, so a stain map on `gravel::Field` can take those drops beside the books'
total.

**2026-12-17, the kimono's weave.** Up close the robe was one flat color and read as plastic. `src/cloth_weave.rs`
now gives it a scanned weave, chosen with `--weave linen|fabric036|fabric122|none` (linen by default). Each weave is
one 1024 px RGBA8 map, linear, made by `tools/weave_maps.py`: the tangent-space normal's x and y, the weave's
brightness over its mean, and its roughness less its mean. The shader multiplies the brightness into the robe's own
color, so a white or dyed robe keeps its color and takes only the weave's light and shade, and it bends the normal in
a frame built from screen derivatives, since the solver moves the mesh every frame and the mesh has no tangents. The
atlas's texels are 4 mm of cloth, so the map repeats at its real size: Rough Linen's 27 cm tile, 18 by 14 threads a
centimeter. ambientCG gives no size for Fabric 036; it has about 90 yarns across its tile against about 430 across
Rough Linen's, and as a heavy cotton of 9 yarns a centimeter that makes 10 cm. Fabric 122 has about 4.2 px a
thread across; as raw cotton of 24 threads a centimeter, the 2048 px square we cut from its middle covers 20.5 cm.
Its map is made with plain filters only, as its terms require: an offset and a variance-keeping cross-fade over
96 px make it tile, a luminance high-passed at 12 px gives a height, and a Sobel normal of that height is scaled to
Rough Linen's RMS slope of 0.121. It lives in the gitignored `assets/vendor/cloth/`, and without it the robe falls
back to plain cloth with a warning. At 1024 px the linen's texel is 0.26 mm; from 0.5 m one screen pixel covers
0.46 mm (a 45 degree view, 900 px high), so a 2K map would only show closer than about 0.28 m.

Bevy builds no mips for a PNG, so the map's chain is built when it loads (2 x 2 box averages, 11 levels, 20 ms at
startup, 5.6 MB on the GPU) and sampled trilinear with 16x anisotropy. The averaged normal shortens as the threads
blur, so the relief fades to flat cloth with distance. Wet cloth keeps 0.6 of the relief and grains hide it; the
stain, the wet veil and the sand all draw over the weave as before.

The check for shimmer renders the standing figure at 4 m twice on the same frame with the camera 0.02 degrees
higher in the second, about a pixel of pan, and measures the high-passed change over the robe's interior. Plain
cloth reads 0.27 thousandths, linen 0.31, fabric036 2.0, fabric122 1.9, and linen without its mips
(`RILL_WEAVE_MIPS=0`) 18.3: the mips take the shimmer away. Three `--bench 4 --passes` runs each way at the 1.5 m
framing, alternated, read frame times of 38.0, 37.4 and 37.2 ms with linen against 38.4, 37.5 and 37.7 ms plain, and
the main opaque pass 1.56, 1.43 and 1.60 ms against 1.44, 1.57 and 1.82 ms, so the cost is inside the runs' spread.

Linen wins (`.scratch/cloth/fabric/sheet.png`; the tools there take the shots again). At 0.5 m it shows crossing
threads and slubs; at 1.5 m it adds a faint grain. At 4 m none of the three differs from plain cloth. Fabric
036's coarser yarn reads as scratchy streaks up close and as a mottled, dirty robe at 1.5 m. Fabric 122 is the
most like real cotton up close, but faint, and it cannot be shipped. Weak points: the solver shears the cloth
within its 3.5 cm triangles, so the threads kink at triangle edges where the drape is pulled hardest; the weave
breaks at every panel seam, as a real seam breaks it; Fabric 036's size is an estimate; and Fabric 122's
cross-fade leaves a faint blurred cross where the two layers of the tile overlap.

**2026-12-17, phase 7 (the guest).** A man of about 55 now sits on the pavilion's back bench in a pale kimono with a
dark obi, a katana on the floor at his right foot (`src/guest.rs`, `src/katana.rs`). `tools/blender/body.py --guest`
builds him from the walker's generator under a new name, `assets/models/body/guest.glb`: 1.70 m against the walker's
1.75, heavier and more muscular, with MakeHuman's middle-aged Asian skin, short hair and ten face targets (a squarer
head, broader chin and cheekbones, a wider nose with a hump, lower brows); 18,620 body triangles and 9,550 for the
head, eyes at 1.59 m. `body.rs` poses him with the walker's skeleton code, from a `BodyDrive` that `guest.rs` fills
each frame from `Mind`, a small state machine the tests run without the game. He breathes 12 to 14 times a minute,
each breath a little longer or shorter than the last, as a 0.03 rad extension of the chest and a 0.025 rad lift of
the clavicles, with the neck giving the head back; every 15 to 35 s he shifts his weight to one of four leans of up
to 2 degrees over 1.6 s. Once the walker is within 12 m and within 110 degrees of his front, his head turns toward
the walker's eyes, up to 60 degrees of yaw and 0.3 rad down or 0.2 up, eased at a rate of 3 a second and at most 1.6
rad/s, with the trunk taking a fifth of the turn as it does for the walker's own look. When the walker bows within 4
m and faces him within 45 degrees, he bows back from the bench 0.7 s after the walker is halfway down, on the
walker's 3.3 s bow curve, and not again until the walker has straightened. In scripted runs every clock runs on the
fixed 1/60 s step and starts at the river's first readback, as the shot's frames do, so a `--fixed-step` shot
catches him at the same moment each time. `--npc 0` leaves the pavilion empty.

The katana is a `KatanaSpec` in meters, for phase 8 to draw and hold: a 70 cm blade with 1.6 cm of curve, 3.1 cm wide
at the habaki and 2.2 cm at the 3.5 cm kissaki, a 7.5 cm tsuba, a 25.5 cm tsuka in a procedural ito wrap over same,
and a 74 cm saya. `lying` lays it on the flat of its omote side, resting on the tsuba's rim and the scabbard's end,
the edge toward its owner and the tsuka forward; the blade and the habaki are built and hidden in the saya.
`WalkWorld::seat_guest` adds a capsule from his hips to his feet to the walker's colliders and cuts the back bench
short 45 cm from his hips, so the walker cannot walk through him or sit in his lap.

His kimono is the walker's cut for his body (`KimonoSpec::guest`: cloth of sRGB (0.80, 0.81, 0.80), an obi of (0.05,
0.045, 0.05), sleeves 2 cm narrower and shorter), with the linen weave. To dress a second body, `cloth.rs` now reads
an `Outfit` from each body (its pattern, model, name, step rate and how much skin the robe hides), keeps the timing
per garment and logs it by name; wetness, grit and stains iterate every kimono, and wounds stay the walker's. A test
steps the walker's kimono through 3 s of walking alone and again with the guest's built and stepped between its
steps, and finds every particle within 1e-6 m. Seated, his skirt lies over the knees and his bent elbows press the
sleeves, so his outfit hides 30 cm of shin under the knee (the walker's 3 cm) and 12 cm of forearm past the elbow
(the walker's none); before that, skin poked through at the knee and the elbows.

The bar is met for cost. At the walker's 12 substeps the guest's kimono would cost about as much as the walker's,
and at 6 substeps in a 60 Hz step it cost 1.29 ms a frame in the game, 3.3 ms for the two. A seated body hardly
moves, so his cloth now steps at 30 Hz in 6 substeps, with `cloth::Player` drawing between the steps as it does for
the walker. Three `--bench 4 --passes` runs each way with the walker standing outside the pavilion, alternated with
`--npc 0`, read the walker's kimono at 1.79 to 2.01 ms a frame and the guest's at 0.66 to 0.80 ms (1.31 to 1.60 ms a
step), 2.44 to 2.82 ms for the two over six windows of 600 frames, under the 3 ms budget. The walker's own cost was the
same without the guest (1.79 to 1.96 ms). Frame times read 38.6, 40.0 and 39.4 ms against 39.3, 39.2 and 35.4 ms, and
the main opaque pass 1.34, 1.39 and 1.43 ms against 1.35, 1.27 and 1.38 ms, inside the runs' spread. The margin is
thin: phase 2 measured the walker's kimono at 2.21 to 2.37 ms a step while other work held the machine, and at that
the two would reach about 3.2 ms. In the test of three minutes seated the guest's kimono stays finite, at most 3.1 cm into a collision
sphere and 24 cm off the body, never restarts, and takes 0.91 ms a step at 30 Hz.

The shots and the contact sheet are in `.scratch/cloth/phase7/`, and its tools take them again: the pavilion by day
with the guest and with `--npc 0`, at dusk and at night, where the pale robe carries the figure; the guest seated
with the katana; the head turned 60 degrees to a walker at his side; the walker bowing and the guest bowing back;
and the walker's view on walking up to the bench, where the guest looks up at the walker's eyes. Weak points: the
seated bow is shallow, a forward lean with the head lowered, which reads plainly only from the side; a sliver of
skin of 2 to 3 px still shows at 1.5 m under his right arm, where the sleeve's opening meets the body; MakeHuman's
face reads as a person but without expression, and the eyes do not lead the head; his feet keep their tabi and zori
flat on the floor through a weight shift; the two kimono cuts take about 2.3 s each at startup on the main thread;
and on a busy machine the two garments may pass 3 ms by about 0.2 ms. For phase 8 the guest is the
opponent: `Mind` can grow states for rising, drawing and stances, `KatanaSpec::blade_segment` gives the blade as a
segment for hits, the `Katana` component names the blade's and the saya's entities so a draw can show one and move
the other, and a standing or fighting guest needs his cloth back at 60 Hz and 12 substeps (`Cloth::set_rate`), which
puts the two garments at about 4 ms.

**2026-12-17, phase 8 (the duel).** `--duel-script` plays a scripted bout on the dry garden's gravel
(`src/duel.rs`); `--duel-script FILE` plays one written in the same form, one line per beat, `TIME WHO ACTION
[ARGS]`. The pavilion is about 20 m from the gravel, so in the duel the guest does not sit on the bench: he kneels in
seiza on the lane by the river with the sword through his obi, as an iaido form begins, and the walker stands 2.4 m
west of him at (18.05, 2.41, 1.11) with a second katana worn the same way. In the built-in script of 25 lines he rises,
both bow, both draw, he takes hasso and the walker chudan, and they close to 1.7 m. The walker steps in with a shomen
that the guest's high guard stops at 8.85 s. The guest's kesa cuts the walker's right forearm as the walker gives
ground (10.17 s, 3.9 cm deep at 11.3 m/s, 2.4 mL/s); the walker's kote opens the guest's left upper arm (11.58 s,
1.1 mL/s), which slows the guest's cuts and lowers his guard; the walker guards the guest's slower shomen (12.97 s)
and cuts him from the shoulder through the chest (14.17 s, 11.6 cm into the chest's sphere at 6.9 m/s), and the guest
falls. These are the game's times; the test's are within 0.03 s of them, on a flat floor instead of the garden's
ground. Every clock runs on the fixed 1/60 s step from the river's first readback. The test plays the bout twice for
22 s and finds the event logs, both bodies' poses, both swords and both wound lists exactly equal.

Each stance and each stage of a cut is a pose of the sword in the body's frame (the right hand's grip, the blade's
direction and the edge's), and the hands reach for the hilt through the arm IK of `body.rs`, which now takes hand
targets, foot places, a trunk twist, a forward tilt and a drop of the hips from the `BodyDrive`. The sword rides the
right hand. The draw follows the owner's advice on how games cheat it. The blade slides kinematically along the
scabbard's own axis, so it cannot clip the scabbard, while the hands' IK reaches for the hilt and falls short where it
must; the left hand pulls the scabbard back 18 cm along the obi (iaido's saya-biki); at 50 cm out, about 70% of the
blade, the sword leaves the slide and is blended onto the right hand's grip over 4 frames as it swings up, which cut
the hand's lag at that moment from 36 cm to 17 cm. The scabbard is not turned, and the shots do not linger on the
moment the tip clears.

While a cut's edge is live its blade segment (`KatanaSpec::blade_segment`, a capsule 1.55 cm in radius) is swept from
last frame's place to this frame's in steps of 2 cm at the tip, against the other body's collision spheres and the
other sword. Only a sword whose owner is guarding stops it: an earlier rule let any crossing count as a guard, and
the sword held in a stance blocked every cut. When the edge goes dead the deepest contact becomes a `WoundSpec` on
the skin there, in the body's rest frame, with a score from its depth against the sphere and its edge speed; it
bleeds 0.4 to 4.4 mL/s on a limb, 0.8 to 6.8 mL/s shallow on the trunk or the neck, and a deep cut (score 0.55 and
up on the trunk or the neck) pours 8 to 30 mL/s for 60 s and ends the bout. Wounds now belong to every body, so
`stain.rs` runs both kimonos' blood the same way. The loser falls as an XPBD ragdoll on the joint chain
(`src/ragdoll.rs`, no physics crate): 23 particles in small steps (16 substeps, one iteration each), rigid clusters
for the lower trunk, the upper trunk and the head, soft spine and neck links, knees that only bend forward, ground contact with
friction, and the skeleton rebuilt from the particles each frame. In its test a body pushed over from standing lays
its head 0.13 m above the floor, never sinks below it by more than 0.1 mm, and moves at 6.7 mm/s at 10 s. 0.4 s
after the fall the hand lets go and the sword drops flat onto the gravel.

Blood that drips onto the dry garden lands on a new map over `gravel::Field`'s 1 cm grid (`gravel::Blood`), where
each point soaks up 0.4 mL and passes any excess to its neighbors; it shows through a copy of the gravel shader,
`assets/shaders/gravel_blood.wesl`, fresh red drying to brown on the chips. Its test lands 27.5 mL and keeps it to
1.1e-6 mL; in the game 437 mL had landed on 1,151 points 14 s after the fall, with the books off by 5.7e-4 mL. Drops that miss the gravel
land as before, in the water's dye channel where there is water. To keep the stances' bent knees from pushing skin
through the skirts, both outfits hide 25 cm of shin under the knee in the duel (the walker's 3 cm otherwise).

The bar's cost is missed, as phase 7 predicted. A standing, fighting guest needs his cloth at the walker's 60 Hz
and 12 substeps; it switches there once he is up from seiza, and back to 30 Hz in 6 when he has lain still for 5 s.
Three `--bench 4 --passes` runs looking at the arena, alternated with runs without `--duel-script` (the walker
standing, the guest seated in the pavilion out of view), read in the first 600 frames (the draw and the stances) the
walker's kimono at 2.32 to 2.65 ms a frame and the guest's at 1.86 to 2.13 ms (2.11 to 2.41 ms a step), 4.2 to 4.8
ms for the two against the 3 ms budget and the predicted 4 ms. In the next 600 frames, which hold the cuts and the
fall, the guest's kimono took 3.20 to 3.86 ms a frame, with one restart in each run as the body hit the ground: a
crumpled robe on a lying body at 60 Hz costs more than a standing one, so the 30 Hz return after 5 s matters. Without
the duel the two read 1.87 to 2.74 ms and 0.71 to 1.27 ms. Frame times read 48.9, 45.2 and 49.1 ms against 37.0,
38.7 and 54.6 ms, and the main opaque pass 3.28, 3.30 and 2.89 ms against 2.70, 3.12 and 2.71 ms. The new systems
are cheap beside the cloth: the duel's own two 0.028 to 0.038 ms a frame, posing both bodies with the ragdoll 0.07 to
0.12 ms (0.07 to 0.11 ms without the duel), the gravel's blood 0.01 to 0.06 ms an update at 10 Hz, and `stain.rs`
0.54 to 0.67 ms a frame while the chest wound pours (0.013 to 0.016 ms without a wound), of which the drops take
0.03 ms; its longest frame in that window reached 8.9 to 20.3 ms.

The shots and the contact sheet are in `.scratch/cloth/phase8/`, and its tools take them again: the guest in seiza
and rising, the draw, the stances, the guard, the cut on the walker's forearm, the kote, the kesa through the chest,
the fall, blood through the walker's sleeve and the guest's robe, blood on the gravel, and the end by day, at dusk
and at night. Not done: play by mouse and keys (three stances, cuts, a guard key and an opponent's mind) was not
started; the cloth is not slit where it is cut; blood does not stain the stones. Weak points: the cuts are authored
poses blended in smooth steps, so they read as stiff and slow beside real kendo; the bout only works at the authored
distances, and a script with other timings mostly misses; the blades pass through each other when neither fighter is
guarding; the fallen body folds at the hips into a heap with a foot by the head, and his kimono crumples into sharp
folds under it; a deep cut pours up to 1.8 L, and 14 s after the fall the guest had bled 475 mL, of which the
robe held 25 mL (saturated where the blood met it) and 436 mL ran off it onto the gravel, so the gravel reads redder
than the robe; both men still have MakeHuman's faces without expression.
