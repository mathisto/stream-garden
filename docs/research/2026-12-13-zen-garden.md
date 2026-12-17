# The garden scene: decisions and sources

Notes from building the sakura garden on 2026-12-13, so the next pass starts from what we know.

## Ground and grass

- The meadow texture is Poly Haven's `aerial_grass_rock` by Rob Tuytel (CC0,
  <https://polyhaven.com/a/aerial_grass_rock>). `tools/ground_detail.py` keeps 35% of its chroma
  and sets its linear mean to 0.5, so it modulates the terrain's own vertex tints instead of
  replacing them.
- Grass blades are geometry: three-segment tapered strips in 4 m chunk meshes, three blades a
  tuft. They reuse the trees' wind attribute (`WIND`, r = flex along the blade), so one breeze
  drives both. The first build, 273,000 blades in one LOD, ran the garden view at 36 fps. Bevy's
  `VisibilityRange` (dithered hierarchical LOD,
  <https://docs.rs/bevy/latest/bevy/camera/visibility/struct.VisibilityRange.html>) now swaps each
  chunk past 16 m to a copy holding 30% of the tufts with wider blades, which brought that view to
  46 fps. A GPU-instanced grass pass would go further. We left it for later because the scene
  holds its frame rate.

## The dry garden on a slope

The first site fell 2.8 m across the garden's footprint. A scan of 63 candidate footprints found
none that fell under 0.54 m, so we grade the land instead of searching for a flat spot.
`bed::Terrace` cuts and fills a pad to a level at the 20th percentile of the ground under it.
The pad sinks into the hill rather than standing on a fill, and it blends back over 2.4 m. Its
weight fades to zero before the cut bank, so the channel and the water solver never see it.

## Light

We rendered three low-sun directions from camera 4. The sun behind the downstream end
(direction 0.45, 0.34, 0.85) lights the blossom and the bridge from the front and lays long
shadows across the meadow. Bevy's `DistanceFog` with an atmospheric falloff at 95 m visibility
adds a warm haze that fades the far hills without washing out the near garden. 140 m was too
faint to read and 70 m flattened the hills.

## Music

The koto is synthesized (`tools/koto.py`) rather than sampled. Each note is a sum of decaying,
slightly stretched string partials plucked near the bridge, plus a pick transient, a small body
resonance and a late vibrato on long notes. A synthesized room adds a 2.4 s tail. The melody is
"Sakura Sakura", a traditional song in the public domain. A first render let the body resonance
lift 185 Hz about fourfold and bury the melody. We measured that offline from the spectrum, with
no playback, and fixed it. The final render puts the melody's fundamental on top and the bass at
about half its level. `--audio-check` reports whether the music sampler is playing, and it works
while muted.

## Second pass: backdrop, moss, fence, lanterns, pine

- **Far ridges.** The meadow ended at a bare horizon line. `src/backdrop.rs` draws four rings
  of ridges, at 150 m to 380 m. They are unlit and ignore the distance fog: at 95 m visibility
  the fog turned every ring the same tone, so each ring carries its own hand-set aerial
  perspective, paler with distance, and its foot fades into the horizon's sky color.
- **Moss islands.** As at Ryoan-ji, each stone sits in moss with a ragged edge, and the rake
  rings follow that edge instead of the stone (`tools/karesansui.py`).
- **Bamboo fence.** A yotsume-gaki lattice (`tools/blender/fence.py`) runs along the garden's
  back. Camera 5 moved to the garden's downstream end, so the fence frames the view instead of
  blocking it. Blender reads material colors as linear, and the first build in sRGB values came
  out nearly white.
- **Candles.** Each lantern holds an emissive flame with a small warm point light and a slow,
  uneven flicker. An unlit material ignores emissive and rendered the flame black.
- **Pine.** A niwaki-pruned black pine (`tools/blender/pine.py`). Its cloud pads read as clay
  until needle tufts covered their upper surfaces, which brought it to about 41,000 triangles.

## Third pass: horizon, pond, dusk

- **Horizon.** The meadow mesh still ended in a straight line in front of the ridges. Its outer
  band now rises into a ring of low hills whose crest wanders between 40 m and 46 m out, and
  falls away behind the crest, so the horizon is that crest. The first try at 4 m to 8 m high
  hid the ridges; 1.2 m to 3.4 m lets them show.
- **Koi pond.** `Bed::terraces` became a list, and a terrace can now sink below the ground it
  is cut into. The pond is a level pad plus a basin sunk 0.42 m into it. The ground outside the
  strip is a 0.5 m grid, too coarse for a clean waterline, so the water stops at a ring of rim
  stones that hides the edge. A dark silt liner keeps the sunlit grass texture from showing
  through, clamped just under the water so the coarse ground cannot poke through it. With water's
  real reflectance (2% head-on) the koi show from above and the sky shows at a slant.
- **Dusk.** The atmosphere reddens a low sun on its own. The Dusk slider moves the sun from the
  afternoon direction to about 2° above the horizon (first 1°; see the fifth pass) and closes the exposure by 1.4 stops. Opening it by
  3 stops kept the scene bright enough to read as afternoon. The unlit ridges and the fog color
  are tinted by hand, and the candles brighten fourfold.

## Fourth pass: quieter stones, fireflies, a falling evening

- **Stones.** The Namaqualand boulders are orange granite and glowed in the low sun around the
  pond. The garden, the pond rim and the stepping stones now draw only the gray and mossy kinds
  (`scenery::garden_kinds`); the river keeps every kind.
- **Fireflies.** 46 over the river and its banks and 18 over the pond, each a speck of emissive
  light that bloom turns into a glow, so they cost no light sources. They fade in between Dusk
  0.55 and 0.9 and flash for about half a second every 2.5 s to 6 s, rising fast and dying slowly.
- **Evening.** "Let evening fall" moves the Dusk slider from 0 to 1 over 300 s. The `egui` slider
  rounds its value to two decimals each frame, which swallowed the per-frame step of about
  0.00005, so the evening keeps its own clock and adopts the slider's value only when someone
  drags it.

## Fifth pass: petals on the pond, a tsukubai, lit fireflies

- **Petals on the pond.** The pond lies outside the river's simulation strip, where the petal
  shader rests petals on a height map of the land. That map now takes the pond's water level
  wherever the water covers the ground, so petals that fall in the pond lie on its surface.
- **Tsukubai.** A tsukubai is the low stone basin of a tea garden, fed by a kakehi, a bamboo
  spout. `tools/blender/tsukubai.py` lathes the basin from a profile with a bowl carved into its
  top, roughens it with 3D noise and colors it per vertex: mottled granite, darker in dents and
  where it stays wet, moss and lichen on the upper outside. The first try used noise that varied
  only with angle, which made vertical lobes like a sack. The bamboo gets the same treatment:
  faint streaks along each pole and darker nodes. The game draws the bowl's water, the thread of
  water from the spout, and three rings that spread where it lands.
- **Lit fireflies.** Six of the pond's fireflies carry a point light, peaking at 220 lm with no
  shadows, so a flash touches the grass and water under it. The glow of the specks was halved:
  at full flash near the camera they bloomed into a white ball.
- **Dusk sun.** At 1° above the horizon the sun reached the tsukubai only through a thin gap
  between the far terrain's shadow and the sakura's, which drew a hard red stripe across the
  stone. The dusk end of the slider now stops at about 2°.

## Sixth pass: the tsukubai's sound and setting

- **Trickle.** `tools/trickle.py` synthesizes the sound of a thin stream landing in still water.
  Each entrained air bubble rings once at its Minnaert frequency (about 3.26 m/s divided by its
  radius), decaying in a few milliseconds and rising in pitch as it nears the surface. With
  bubbles of 0.4 mm to 1 mm radius, 97% of the time, the energy sits at 1.6 kHz to 4 kHz; the
  render reports 95% of it between 1.5 kHz and 4.5 kHz. The first render gave the rare large
  bubbles a longer ring and a louder start, and they carried most of the energy, which put the
  spectral centroid at 765 Hz: a burble, too deep for a bowl this size. The bubbles sit on a
  circle of time, so the 16 s clip loops without a seam. It plays from the bowl through Steam
  Audio at a fixed gain of 0.55; the muted `--audio-check` from camera 7 reports it playing
  2.1 m away with a distance attenuation of 0.48 and no occlusion.
- **Setting.** The first placement put the mae-ishi, the flat stone you kneel on, half in the
  pond. The tsukubai now stands half a meter farther back, and its stone is a cooler gray.

## Seventh pass: a path to the pond, and one gray for the garden's stones

- **Path.** Ten stepping stones run on a cubic curve from the far foot of the bridge, straight
  up the bank and then upstream under the sakura, to the pond's downstream end, stepping around
  any trunk within 0.75 m. Grass is bare at each stone and thins to 15% for 0.45 m around it,
  so the path reads as worn. Two placement bugs hid most of the stones at first: each was set
  at the ground height of its center, so on the bank's slope the uphill side buried it (each
  now sits on the highest ground under its rim), and the mossy rock kinds disappeared into the
  grass (paths now use only bare stone, `scenery::path_kinds`).
- **One gray.** Every vendored rock texture averages a warm brown, from (80, 61, 42) to (128,
  92, 70) in sRGB, and next to the gray tsukubai and the raked gravel the garden's stones read
  orange. The garden's stones, the pond rim, the paths and the kneeling stone now use a copy of
  their rock's material multiplied by (0.72, 0.85, 1.0), which cools them toward gray
  (`render::cool_rock`). The river keeps its rocks as they are.
- **Kneeling stone.** It is now the flattest bare stone, by height over width, laid at 30%.

## Eighth pass: bamboo

- **Groves.** `tools/blender/bamboo.py` grows a clump of 30 culms, 4 m to 6.5 m tall, in a
  footprint of about 2.6 m by 1.1 m. Each culm is a ringed tube that tapers and arches a little,
  with a swelling and a pale band at every node. From each node in the upper 70%, one or two
  branchlets reach up and out and end in fans of narrow, drooping leaves. Color is per vertex,
  so the model needs no textures: 104,000 and 114,000 triangles for the two clumps. One stands
  behind the dry garden's fence and one behind the tsukubai.
- **Foliage density.** With leaves 11 cm to 20 cm long, as a real bamboo's are, and two or three
  fans to a branchlet, the clumps read as bare poles from more than 10 m away. The leaves are now
  20 cm to 32 cm long on branchlets twice as long, with four to six fans each.
- **Sway.** The clumps carry the same `_WIND` attribute as the sakura, growing to about 2 at a
  culm's tip, so the tops move up to 30 cm while the bases stay put.
- **A pipeline bug.** Nothing that sways had carried vertex colors before. The sway material
  rebuilt every pass's vertex layout with color at location 5, but Bevy's prepass shader reads
  it at location 7, and the render quit on a validation error. The sway material now leaves the
  prepass layout as Bevy builds it.
- **Checked.** Two shots from camera 4, 2 s apart: 21% of the far grove's crown pixels change,
  against 0.14% for the still ridges behind it, so the clumps sway. Up close (camera 7) only the
  lower culms are in frame, and they barely move, since flex grows with height. Frame time with
  `--bench 4 --after 600`, two runs each: camera 4 shows no difference beyond run-to-run noise
  (13.5 ms and 13.9 ms with the groves, 14.2 ms and 13.3 ms without); camera 8, which looks
  into one grove, costs about 1.4 ms (14.0 ms and 14.6 ms with, 13.3 ms and 12.4 ms without).

## Ninth pass: mist

- **Shape.** Bevy 0.20's `FogVolume` is a box of fog that takes a 3D density texture, which is
  sampled only inside the box and can be offset to scroll. We set one box on each 3.4 m reach of
  the river, 24 m across and 1.1 m tall, standing on that reach's water level so the mist follows
  the valley down. One more box, faded on every side, sits over the koi pond. They share a 64 by
  16 by 64 texture of wisps made of 36 plane waves with whole-number frequencies along the river.
  The noise therefore repeats exactly across a box, and each box's whole-number offset runs it
  on into the next box without a seam. The wisps thin out with height and toward the box's long
  sides, and drift down the valley at 12 cm a second.
- **Ambient off.** `VolumetricFog::ambient_intensity` adds light through the whole box, density
  texture or not (`volumetric_fog.wesl`, the line after "accumulate the ambient light"), so it
  showed every box as a flat, pale slab. With it at zero, only the sun, the lanterns and the
  lit pond fireflies (now `VolumetricLight`) light the mist. Absorption is zero, so the mist
  brightens and never darkens the scene.
- **Visible where it is lit.** At dusk the valley floor is in the hill's shadow, so the mist there
  only shows where the low sun reaches the water: a warm veil over the river that softens the
  white water. Density follows the Mist slider and rises from 40% in the afternoon to full at
  dusk.
- **Cost.** `--cam 4 --dusk 0.9 --bench 4 --after 600`, two runs each: 14.2 ms and 14.7 ms with
  full mist, 13.8 ms and 14.7 ms with none, within run-to-run noise.

## Tenth pass: lantern halos

- **Fog volumes failed.** A 1.6 m fog box around each flame, with a round density texture,
  glowed only with its light response raised 25 times, and that also raised the low sun's
  light. The halo came out as an orange smear with a hard edge where the lantern's roof
  shadowed it. Bevy lights a fog volume with every volumetric light, so one box can't answer
  the flame and ignore the sun.
- **Sprites instead.** Each lantern now has a 1.3 m square facing the camera, drawn unlit and
  added to the scene, with a round falloff: a bright core and a long, faint skirt. It fades in
  between dusk 0.55 and 0.95 and is gone in daylight.
- **Pond mist left faint.** Raising the pond box's light response 30 times, so the fireflies
  would light it, turned the whole pond white in the afternoon sun and still showed no glow
  around the fireflies at dusk. We reverted it: the pond lies in the hill's shadow at dusk, and
  the mist there stays faint.
- **Cost at camera 1**, which looks along the water from close up and is the heaviest view:
  17.4 ms and 18.5 ms with mist, 17.0 ms and 18.0 ms without, in the afternoon; 17.7 ms with
  and 16.2 ms without at dusk. One afternoon run took 23.5 ms and did not repeat.

## Eleventh pass: shishi-odoshi

- **Model.** `tools/blender/shishiodoshi.py` reuses the tsukubai script's bamboo tube and granite
  coloring. The tube gained a bias cut (`slant`), so the rocker's open mouth faces up and
  forward. The frame is two posts and a pin, an upright knock stone under the resting tail, and a
  kakehi on its own post that drips into the mouth. The rocker is 0.96 m long and pivots 0.45 m
  up; it rests 20 degrees mouth-up and tips to 32 degrees mouth-down. The frame stands on the pad
  0.72 m back from the basin edge, behind the rim stones, so the tipped mouth pours inside them.
  The frame has 2,136 triangles and the rocker 332.
- **Motion.** `src/shishi.rs` runs the cycle as a function of time: the mouth sinks 9 degrees
  while it fills (ten seconds, varied by up to 15% from cycle to cycle so it never ticks like a
  metronome), tips in 0.42 s, pours for 0.55 s while a gush and three spreading rings show at
  the pond, swings back in 0.2 s and rebounds off the stone. A unit test checks that it always
  returns to rest, never swings past the stone, and repeats every 10 s to 14 s.
- **Sound.** `tools/shishiodoshi.py` synthesizes the knock from a struck tube's free-free bending
  modes (760 Hz, then 2.76, 5.40 and 8.93 times that), the hollow quarter-wave note of the air
  inside (212 Hz), a 3 ms contact click, a rebound 85 ms later and a faint echo. Its strongest
  partials measure 212 Hz, 760 Hz and 2.1 kHz, and it falls 40 dB within 0.63 s. The pour is
  dense Minnaert bubbles of 1.5 mm to 5 mm radius over splash noise, centered on 1.7 kHz. Both
  play as one-shot Steam Audio sources that despawn when they finish.
- **Checked muted.** `--cam 9 --audio-check` reports one pour and one knock played, with neither
  still sounding: both ran to the end and despawned. We have not heard them.

## Twelfth pass: evening frogs

- **Call.** `tools/frogs.py` synthesizes a loose take on a Japanese stream frog's song: a few
  clear whistles that start apart and run together into a trill. Each note is a near-pure tone
  sliding up from about 2 kHz to 2.6 kHz, with a faint second harmonic. A phrase holds 4 to 11
  notes, its gaps shrinking from 0.4 s to 0.09 s, and each voice sings every 4 s to 11 s. Three
  voices share each 40 s clip, so voices sing only 8% to 9% of the time and the chorus is mostly
  rest. Phrases sit on a circle of time: the clips loop without a seam (the largest step across
  the loop point is 0.06, against 0.23 inside the clip, where a note runs across it).
- **Place and time.** Three clips play as Steam Audio sources: at the pond's far edge and on two
  reaches of the near bank, away from the tsukubai and the shishi-odoshi. Their gain is 0 in the
  afternoon and rises to 0.5 between dusk 0.5 and 0.95, with the fireflies.
- **Checked muted.** `--cam 6 --audio-check` reports all three playing, at gain 0 at `--dusk 0`
  and 0.5 at `--dusk 1`, 4.6 m to 10.4 m from the pond view. We have not heard them.

## Thirteenth pass: the koi

- **Inside out.** Every koi body was wound clockwise seen from outside: the ring of each
  cross-section runs from +Z toward +Y and the cross-sections step toward +X, so the triangle
  normal (ring step × station step) pointed inward. The renderer culled the outer surface, and
  from above we saw the inside of the white belly through the missing back. The red, black and
  gold patterns were all on the culled top. The body triangles are now wound the other way, and
  the material is double-sided for the thin, single-sheet fins.
- **Colors.** The palette was written as sRGB values but stored as vertex colors, which Bevy reads
  as linear, so the red of a kohaku (0.85, 0.2, 0.04) showed as salmon. The colors now go through
  `Color::srgb(..).to_linear()`: vermilion (0.88, 0.12, 0.03), a warm white, near-black, gold and
  tea brown. The body has 30 stations of 18 sides with smooth normals, up from 14 of 12 with flat
  ones, so the patches have cleaner edges.
- **Water.** At 62% opacity with a 0.35 reflectance, the pond surface laid a pale sky-blue veil
  over fish that swim 7 cm to 20 cm down. It is now 32% opaque with a 0.25 reflectance, the koi
  swim 5 cm to 15 cm down, and their own reflectance dropped from 0.4 to 0.15, which had added
  enough white sheen to turn the red pink. The dark silt shows through more, and the pond now
  reads as dark, still water with the koi clear in it.

## Fourteenth pass: a mesh audit

- **Why.** The koi rendered inside out through twelve passes of screenshots, so we stopped
  trusting the eye for winding and wrote a check. `--mesh-audit` waits for the scene to load,
  then tests every mesh on screen and exits.
- **How.** A closed mesh wound counterclockwise from outside encloses a positive signed volume;
  a negative one means its faces point in. Only meshes with no open edges are judged this way:
  an open surface's signed volume depends on where its bounding box's center falls, and the
  first version flagged the ground, the dry garden's kerb and the bamboo leaves for that reason.
  The ground's grid closes 99% of its edges and is still open. Meshes with their own normals are
  also checked against their winding. Unit tests prove the check flags a flipped sphere and
  passes a good one, and that the koi body now winds outward.
- **Result.** Zero suspects among 58 meshes, 35 of them closed: every Blender model, rock,
  stepping stone, stream and the fireflies. Eight hand-built meshes exist only on the GPU and
  can't be read back: the grass, the petals, the koi, the lily pads, the pond's water and silt,
  and the far ridges. All eight draw both faces, so a winding mistake could not hide them as it
  hid the koi's backs.

## Fifteenth pass: lily pads and water lilies

- **Pads.** Each pad was a flat disc in one green. It is now six rings of 72 segments with the
  rim turned up a little and colored per vertex: darker at the heart, pale veins radiating from
  the stem, a faint mottle, and a reddish edge, as on many water-lily leaves. Three seeds give
  three greens. A unit test checks that every pad triangle faces the sky.
- **Flowers.** Three water lilies, built in code: three whorls of pointed, cupped petals (8 lying
  open, 8 half open, 6 upright) shading from white to pink at the tips, around a gold ring of
  stamens, 11 cm to 15 cm across. Each sits against a pad. They draw from their own random
  stream, so adding them did not move the koi's paths.

## Sixteenth pass: karikomi

- **What was missing.** A survey of six cameras showed open lawn between every feature: the pond,
  the lanterns and the dry garden each sat alone on grass. Japanese gardens fill that ground
  with karikomi, shrubs sheared into low rounded mounds, often run together, and in late spring
  the azaleas among them flower so densely the leaves nearly disappear.
- **Model.** `tools/blender/karikomi.py` builds five variants: two boxwood shapes and azaleas
  in white, pink and coral. Each is an icosphere squashed low, swollen into a few broad lobes,
  flattened at the base and roughened at three small scales so it reads as packed leaves. Color
  is per vertex: darker in the hollows and toward the ground, fresher on top, with florets on
  the azaleas.
- **What went wrong first.** The first florets were finer than the mesh's vertices and broke
  into single bright triangles, a camouflage pattern instead of blossoms; the first leaf bumps
  were too shallow to see, so the boxwood looked like a smooth green blob. Florets are now
  about 5 cm on a 40 cm shrub, several vertices across, on a mesh one subdivision denser (20k
  triangles), and the bumps are deeper. The first pink, linear (0.62, 0.05, 0.24), was a hot
  magenta; a softer azalea pink suits the scene better.
- **Planting.** Six along the dry garden's back edge, a pair at each lantern, two at the
  bridge's near foot and five around the pond outside the rim stones, 26 cm to 75 cm in
  radius. A spot that would land on a stepping stone or a trunk is dropped.
- **Cost.** The owner's game shared the GPU during this pass, so frame times ran 23 ms to 32 ms
  and can't be compared with earlier passes. Alternating runs with the shrub models hidden and
  present showed no difference beyond that noise.

## Seventeenth pass: Japanese maples

- **Why.** Every color in the garden was pink, green or the bridge's vermilion. Gardens planted
  for spring often set a red-leaved maple (Acer palmatum; cultivars such as 'Deshojo' open
  red) against the cherries, which gives a second accent darker and quieter than the blossom.
- **Model.** `tools/blender/sakura.py --species maple` reuses the sakura's skeleton, bark and
  card machinery with the parameters in its `MAPLE` table: a 0.55 m trunk splitting into four
  limbs that spread nearly level, and a crown 4.2 m wide by 1.7 m tall, so the tree is low and
  layered. The atlas draws sprays of seven-lobed leaves with toothed edges and a pale midrib, in
  four reds. The cards carry the same wind attribute, so the maples sway with the sakura with
  no game code.
- **Placement.** One at the dry garden's downstream back corner, at 0.68 scale; one beyond the
  pond at 0.62. The first two pond spots put the crown into camera 7's view and then over
  camera 6, so an ignored test (`cargo test maple_scan -- --ignored --nocapture`) now scans
  far-side spots for the one farthest from cameras 6 to 9, away from the sakura trunks. It
  chose the upstream far corner, 5.4 m from the nearest camera. Karikomi keep clear of the
  maple trunks as they do of the sakura.
- **Cost.** With the owner's game still on the GPU, alternating runs gave 24.2 ms to 26.5 ms
  with the maples and 22.6 ms to 31 ms without; the medians differ by about 1 ms at camera 4
  and 3 ms at camera 8, where both trees are in view. Each maple carries about 4,000 cards and
  21,000 bark triangles.

## Eighteenth pass: far groves

- **Why.** Cameras 4 and 8 both ended on a bare grass hill. The views read as a garden placed in
  an empty field, where a garden borrows its calm from the woods around it (shakkei, the
  borrowed view).
- **Trees.** Four low-detail models from `tools/blender/sakura.py`, with one branch level less,
  cards about twice as large and spaced about three times as far apart, and smaller textures:
  a sakura, a red maple and two green-leaved maples. The green ones use a new
  `--species maple_green` palette of four spring greens. A far maple has about 650 cards and
  10,000 bark triangles, against 4,000 cards and 21,000 triangles for a garden maple. The exact
  commands are in `assets/PROVENANCE.csv`.
- **Planting.** `trees::spawn_far_groves` puts 4 to 7 trees in each of eleven groves, 14 m to
  30 m from the strip, at 0.6 to 0.9 scale. Weighted picks give about 60% green maple, 25% sakura
  and 15% red maple. The first layout, seven groves of three to five smaller trees 10 m to 20 m
  out, barely showed from either camera; the groves now sit on the slopes the two long views
  face.
- **Cost.** With the owner's game still sharing the GPU, alternating runs gave medians about
  1 ms higher with the groves, inside a noise range of 23 ms to 34 ms.

## Nineteenth pass: dragonflies

- **Why.** By day nothing small moved in the garden but petals and koi. Dragonflies are the
  classic sight over a Japanese pond, and their way of hunting (hover, a quick dart, hover
  again) is calm to watch because it mostly holds still.
- **Model.** Built in code from Bevy primitives (`src/dragonflies.rs`): a 7 cm blue abdomen
  in the powder blue of a male shiokara-tombo, a dark thorax, a head, and four clear, glossy
  wings that catch the sun. The fore and hind pairs beat out of step. Real wings beat about 30
  times a second, which at 60 frames a second would alias into a stutter; 11 beats a second
  with a small sweep reads as a shimmer.
- **Behavior.** Four patrol the pond within 0.7 m of home and five the river within 1.4 m,
  0.18 m to 0.7 m above the water. Each hovers for 1.2 s to 4.5 s with a slow bob, turns to face
  its next spot, darts there in 0.35 s to 0.7 s and hovers again. They shrink away between Dusk
  0.35 and 0.65, before the fireflies appear at 0.55.
- **Tooling.** `--view EX,EY,EZ,TX,TY,TZ` places the camera by hand; the presets were too far
  away to see a 7 cm insect.

## Twentieth pass: dragonfly test, azalea florets

- **Dragonfly motion, tested.** The nineteenth pass checked the dragonflies only in stills. A
  headless test (`dragonflies::tests::hovers_darts_and_stays_home`) now flies one for 30 s at
  60 frames a second on a fixed clock. It holds still 88% of the time, makes 8 darts peaking
  at 7.8 m/s, strays at most 1.33 m from home against a 1.4 m patrol, and stays 0.17 m to
  0.69 m above the water. The test asserts each of those bounds.
- **Azaleas.** Up close the flowering karikomi still read as pink and green camouflage,
  because bloom came from smooth noise: patches of flower faded into patches of leaf. Each
  floret is now a Voronoi cell about 6 cm across (`mathutils.noise.voronoi`), in flower or not
  as a whole, paler where its petals open out and darker toward its throat, with a thin edge of
  shadowed leaf between neighbors. About 88% of the upper surface flowers, thinning toward the
  base. From the pond's far side the pink shrub now reads as packed trusses of flowers.

## Twenty-first pass: two refraction artifacts

- **What we looked for.** The overview seemed to show faint bands across the far hillside; up
  close they were tree shadow edges, which we left alone. The river close-up on camera 3 had
  two real faults, both from Bevy's screen-space transmission, which draws the river's
  refraction by sampling the screen at a point moved by the material's thickness.
- **Streaks at the frame's bottom edge.** There the moved point falls off screen and the last
  row repeats as vertical stripes. With the thickness at zero the stripes vanished, which
  confirmed the cause. `water.wesl` now fades the thickness to zero toward the edges: over 12% of
  the screen at the sides and top, and over 30% at the bottom, where looking down into water
  pushes the point. The first try, 12% all round, left the bottom streaked.
- **A ghost beside each floating petal.** Masked petals draw in the opaque pass, which the
  refraction samples, so each petal on the river also showed as a refracted gray-green copy.
  The petals now blend, which draws them after the refraction has read the screen. Blended
  materials skip depth writes by default; the petal material turns them back on, because all
  petals are one mesh that nothing sorts, and the pond's own blended water must not draw over
  a petal floating on it.

## Twenty-second pass: dusk, and a moon

- **Survey.** Tonight's additions had only been judged in afternoon light. At Dusk 0.9 the
  maples, groves and shrubs settle in, with two exceptions: the white azalea by the pond
  was the brightest thing in the scene, and the sky above the ridges was empty.
- **White azalea.** Its flower color drops from linear 0.82 to 0.7. It still reads white in
  the afternoon and now glows softly at dusk instead of blowing out.
- **Moon.** `src/moon.rs` hangs an additive disc 500 m from the camera along a fixed heading,
  so it moves with the sky, and keeps it out of the distance fog, which would hide anything
  that far. The disc is generated: darker toward the rim, with soft gray seas. It spans 1.4
  degrees, about three times the real moon, which would be a 10-pixel dot in these views. It
  fades in from Dusk 0.4, warm at first and paler by full dusk.
- **Placement.** The first try, 12 degrees up and away from the cameras' headings, appeared in
  no view. An ignored test (`cargo test sky_probe -- --ignored --nocapture`) prints each preset
  camera's heading and how high its frame reaches: cameras 1, 4, 5 and 8 look within about 20
  degrees of each other, and camera 4's frame reaches only 10.6 degrees up. The moon now
  hangs 6 degrees up on that heading, just above the far ridges in camera 4's view. On
  cameras 5 and 8 the near hills and trees hide it, as they would a real moon that low.

## Twenty-third pass: a temple bell at dusk

- **Why.** In Japan the evening bell (bonsho) rings out from temples at dusk, and heard from
  far off it is one of the calmest sounds there is: a low hum that lasts most of a minute.
- **Synthesis.** `tools/bell.py`: six inharmonic partials over a 110 Hz fundamental, each split
  into an unequal pair 0.35 Hz to 1.6 Hz apart. A bell that is not perfectly round splits its
  modes this way, and the pairs beat into the slow throb the Japanese call unari. The strike is
  a dull wooden thump, since a bonsho is struck from outside with a swung beam. Distance comes
  from a low-pass that steepens above 1 kHz and a faint, slow echo off the hills. Measured from
  the file: strongest partials 110, 218, 288 and 381 Hz, centroid 149 Hz, a fall of 40 dB over
  27 s, and a throb of plus or minus 30% at 0.39 Hz.
- **Two fixes on the way.** Pairs split evenly nearly cancel on each beat (a throb of plus or
  minus 87%, a tremolo); splitting them 80/20 gives a swell. The first fundamental, 98 Hz, was
  a G, a whole step under the koto's tonic A, so we retuned it to A2.
- **In the game.** `audio::toll_bell` tolls it once soon after Dusk reaches 0.55, then every
  70 s to 110 s, at a gain rising to 0.35 by Dusk 0.9. It plays without a position: a sound
  that far off arrives from no clear direction. The muted audio check reports no tolls at Dusk
  0 and, at Dusk 1, one toll ringing within two seconds of the start. Nobody has listened to
  it yet.

## Twenty-fourth pass: a snow-viewing lantern by the pond

- **Why.** The pond was the one body of water without a lantern. The traditional lantern for
  a pond's edge is the yukimi-doro, the snow-viewing lantern: low, on three or four legs that
  bow out to the ground, under a broad umbrella roof made to catch snow. It is often set with
  a foot on a stone at the water, its roof reaching over the pond.
- **Model.** `tools/blender/lantern.py --style yukimi` reuses the kasuga lantern's lathe, firebox
  and granite: three round legs bowed from steep under the firebox to a flared foot, a short
  hexagonal firebox with two closed sides, and a roof 1 m across with its six corners turned
  up. It is 0.86 m tall and 936 triangles. The first version read as a stool: thin, nearly
  straight legs under a thin flat sheet. Thicker legs with more bow and a heavier rim fixed it.
- **Placement.** `pond::yukimi_spot`, on the pond's upstream end just behind the rim stones,
  with one foot on a rim stone. From camera 6 the first spot put it directly in front of the
  tsukubai; moving it toward the river side sets the two side by side, the usual pairing of a
  lantern with a water basin. Its flame flickers and glows with the others.
- **Reflection.** The pond mirrors only the sky, so the flame left no mark on the water. Each
  frame, `scenery::reflect_flames` finds where the line from the camera to the flame's mirror
  image (as far below the water as the flame is above it) crosses the surface, and lays the
  halo's glow there, flat and stretched toward the camera into the narrow streak small ripples
  make of a light. It hides when that point is not open water, so the river lanterns never
  reflect in the pond. A round glow first, 0.3 by 0.8 of the halo quad, read as a smudge; 0.15
  by 1.2 reads as a reflection.

## Twenty-fifth pass: let the sun set

- **Problem.** At Dusk 1 the sun stood 1.8 degrees up at full strength. The atmosphere
  reddened it, so every face turned toward it (the near bank, the bridge, the raked ridges)
  glowed hard orange and, behind the pond, the far bank read as embers, all under lit
  lanterns, fireflies and a risen moon.
- **Two tries that failed.** Dimming the sun dims the sky with it, because the atmosphere
  computes the sky from the same light, so the sunlit faces kept their contrast against the
  shade and the frame just went dark and brown. Raising the atmosphere's fill light
  (`AtmosphereEnvironmentMapLight::intensity`, 2.5 times) barely helped, because by then the
  sky itself is dim.
- **Fix.** The sun's path now ends 0.9 degrees below the horizon, so it sets at about Dusk
  0.96 and its direct light goes, while the sky keeps a rose afterglow. Past Dusk 0.7 the
  exposure lifts by up to 0.8 EV, the sky fill rises to 2.5 times, and the haze cools from
  sunset orange to blue-gray, so the lanterns are the warm lights in the air. Camera 4 at Dusk
  0.6, 0.8, 0.9 and 1 now reads as afternoon, golden hour, sunset and twilight.

## Twenty-sixth pass: every camera in twilight, and camera 7

- **Survey.** After the sun began to set, cameras 2, 3, 7, 8 and 9 were shot at Dusk 1. All
  read as calm twilight. On camera 7 the new snow-viewing lantern stood just off the right
  edge, so its roof showed as a dark slab cut by the frame.
- **Camera 7.** `pond::tsukubai_view` now aims at a point 60% of the way from the basin's bowl
  to the lantern and looks from 1.7 m out across the pond's corner, so the basin and the
  lantern stand side by side, the lantern lighting the basin at dusk and its reflection
  lying on the water in front.
- **Rejected: an evening star.** Venus is never more than 47 degrees from the sun, so it would
  hang over the sunset, which is behind every preset camera. The rose band that camera 4 sees
  above the ridges is the Belt of Venus, the afterglow on the side of the sky opposite the
  sunset, and the moon rising in it is where a full moon rises.
- **Koi rings.** The pond's surface never moved; the only rings in the scene were in the
  tsukubai's bowl. Each koi now rises to 2 cm under the surface once every 45 s to 90 s (its
  cycle set from its index, so no other random draw in the pond changes), and at the top two
  thin rings spread from its mouth to 0.58 m over 4.5 s, slowing as they widen, the second
  fainter and 0.45 s behind. The first timing, every 26 s to 47 s, gave 12.6 rings a minute
  over the pond, which felt busy; the slower cycle gives 7. The rings are unlit, so they fade
  to 35% by Dusk 1 to match the darkening water. A test runs ten minutes of the clock and checks
  that every koi reaches the surface on each cycle and that every kiss lands inside the rim
  stones.
- **Gusts.** The breeze swayed each tree and each 4 m grass patch on its own swell, so nothing
  traveled. `sway.wesl` now adds a gust front 14 m from crest to crest that rolls downwind at
  2.2 m/s, wavering along its length and stronger in some stretches than others. It leans the
  grass and branch tips further as it passes and tips their normals with the lean, so a gust
  shows as a band of sheen moving through the meadow. At first (lean 1.3, normal 0.7 times the
  flex) the wide-band contrast of camera 8's meadow did not change: 72 with gusts, 71 without.
  At lean 2.2 and normal 1.8 times the square root of the flex, the low-pass difference
  against a gust-free render shows a crest lifting the grass by up to 13 levels of 255, faint
  in a still and plain in motion.
- **A seam that was a shadow.** Camera 8's meadow shows a straight diagonal line, which looked
  like a grass patch or level-of-detail edge. It is in the gust-free render too, it is not
  along either world axis from above, and at Dusk 0.5 it is gone: the long afternoon shadow
  of something tall, so it stays.

## Twenty-seventh pass: the bamboo rustles in the gusts

- **Why.** The gusts of the last pass were seen and not heard. The rustle of bamboo leaves is
  one of the defining sounds of a Japanese garden.
- **Synthesis.** `tools/rustle.py`: noise shaped to a broad hump around 2.5 kHz with a slow,
  uneven flutter, plus leaf ticks (1 ms to 4 ms bursts through a resonance between 2 kHz and
  5.5 kHz) whose rate follows the flutter, all on a circle of time so the 30 s clip loops
  without a seam. The first version measured a 6.9 kHz centroid, a hiss rather than leaves.
  Lowering the hump moved it only to 5.1 kHz, because the ticks' noise bursts were white, so
  the tick track is now low-passed above 6 kHz. The decoded file has a power-weighted
  centroid of 3.1 kHz and 0.1% of its power above 8 kHz.
- **Two slow scripts.** A per-tick Python loop and a direct 12,000-tap convolution in the level
  report made each run take about ten minutes. One vectorized pass for the ticks and a running
  sum for the level brought it to four seconds.
- **In the game.** `trees::gust` is the shader's gust front written again in Rust, and
  `audio::drive_rustle` sets each grove's gain from it, 0.12 in still air up to 0.6 at a crest,
  so a band of sheen and a swell of rustle reach a grove together. The source sits 2.5 m up
  the culms of each clump (`scenery::bamboo_groves`, now shared with the models). A test runs
  ten minutes of the gust at one spot: it blows hard 15% of the time, in 5.5 swells a minute.
  The muted audio check shows both groves playing at gains that differ by the gust at each.
  Nobody has listened to it yet.

## Twenty-eighth pass: a pagoda on the far ridge

- **Why.** The evening bell rings from a temple beyond the hills, and none was in sight.
  Japanese gardens borrow distant scenery (shakkei), framing a far hill or a temple roof as
  part of the garden.
- **Model.** At 280 m only the outline counts, so `backdrop::pagoda` builds it in code: a
  plinth, five stories each narrower than the one below under broad, shallow roofs with
  flaring eaves, and a finial with nine rings. It stands on the second ring of ridges, its
  foot sunk into the crest, in that ring's color made 14% darker, and shares the ridges'
  unlit material, so it fades into the same haze and turns violet with them at dusk.
- **Size.** At 26 m it towered over the ridge like a landmark and sat near camera 4's top
  corner. At 16 m, and moved toward the middle of the view, it is a glimpse, balancing the
  moon on the other side of the sky. Cameras 1, 5 and 8 do not see it: nearer trees and hills
  hold that part of the skyline.

## Twenty-ninth pass: a suikinkutsu under the tsukubai

- **Why.** A suikinkutsu is a jar buried upside down in the gravel in front of a stone basin.
  Overflow seeps down and drips through a hole in its top into a little standing water, and
  each drop rings the hollow jar like a faint, echoing koto note. It is among the quietest and
  most loved sounds a Japanese garden has, and our tsukubai had only its trickle.
- **Synthesis.** `tools/suikinkutsu.py`: each drop makes a small rising bubble tone (0.9 kHz
  to 2.2 kHz) that rings five jar modes tuned around A (880 Hz, the koto's tonic three octaves
  up, with inharmonic overtones), lasting 0.4 s to 1.6 s. Each drop excites the modes near its
  own pitch most, so successive drips sound like different notes. A short, dark echo inside the
  jar and a roll-off above 4 kHz place it underground. Measured: 25 drips in 40 s, gaps of 0.12
  s (a double drop) to 3.65 s with a median of 1.43 s, strongest partials 1761, 882, 2411 and
  1316 Hz, power centroid 1.6 kHz. The first timing, a median gap of 0.9 s, was a patter rather
  than a drip; the clip is circular throughout, so it loops without a seam.
- **In the game.** `pond::suikinkutsu_spot`, on the ground between the basin and its front
  stone, gain 0.5. The muted audio check shows it playing with nothing in the way, 1.6 m from camera 9,
  2.6 m from camera 7 and 5.7 m from camera 6, where distance has cut it to 0.17. Nobody has
  listened to it yet.

## Thirtieth pass: balancing the mix without hearing it

- **Why.** The garden now has river, tsukubai trickle, suikinkutsu, shishi-odoshi, bamboo
  rustle, frogs, temple bell and koto, and nobody has heard them together. A calm soundscape
  depends on the balance more than on any one sound.
- **Method.** `tools/mix.py` reads each clip's loudness (the mean for loops, the loudest second
  for the bell, knock and pour), runs the muted `--audio-check` at cameras 9, 7, 6, 4, 1 and 5
  in the afternoon and at dusk, and adds each source's gain and Steam Audio's distance
  attenuation and occlusion. It leaves out HRTF coloring, reflections and masking, so it
  catches a layer that is 10 dB out of place, not a 2 dB nuance. The audio check now also
  reports the shishi-odoshi's distance.
- **Findings.** The bell's strike arrived 12 dB above everything else at every camera, the
  loudest thing in the garden for a sound meant to come from beyond the hills: its gain drops
  from 0.35 to 0.09, so the strike peaks level with the koto. The bamboo rustle arrived 22 dB
  to 38 dB under the loudest layer, inaudible even beside a grove: its gain rises from 0.12
  to 0.3 in still air and from 0.6 to 1.3 at a crest, putting it 6 dB to 14 dB under the main
  layers near the groves. The rest sat where they should: the trickle and suikinkutsu 8 dB to
  13 dB under the music up close and fading with distance, the knock a brief accent near the
  pond, the river leading where it is in view. The music's level is the panel's default and
  stays.

## Thirty-first pass: measuring frame time

- **Why.** Calm motion needs a steady frame rate, and tonight added trees, groves, lanterns,
  koi rings, gusts and eight sound layers.
- **Method.** The mesh audit (`--mesh-audit`) now also tallies the triangles each object draws.
  The scene draws 3.85 M triangles in CPU-readable meshes: the sakura's bark 1.29 M (33%), the
  25 stepping stones 0.84 M (22%, each a 10,000 to 16,000 triangle scan), the pond's rim stones
  0.25 M. `--bench N` reports frame time with vsync off.
- **Findings.** Frame time held at 18 ms to 20 ms whatever changed. Decimating the stepping and
  rim stones to 3,000 triangles each (`tools/blender/rock_lite.py`, writing `lite/` copies next
  to each vendored rock) removed 0.6 M triangles and left the frame time inside its 1 ms noise.
  Raising the water sim from 1 to 16 substeps a frame moved it by less than 2 ms. Another game
  held the GPU at 77% to 88% throughout, so the floor is most likely that contention, not the
  garden. The stones went back to their full scans, which keep their close-up detail. The
  decimation script and its `lite/` copies stay for a later measurement on an idle GPU.

## Thirty-second pass: a pavilion to sit in

- **Why.** A Japanese stroll garden is laid out to be seen from somewhere: a veranda, a tea
  house, or a small open pavilion (azumaya) set where the best view is. Ours had paths,
  lanterns and a pond but nowhere to sit and look. The first idea for this pass, evening haze
  over the water, turned out to exist already (`src/mist.rs`), so it was dropped.
- **Model.** `tools/blender/azumaya.py`, original and built in code: four tapered round cedar
  posts 2.2 m apart on rough footing stones that reach half a meter down, beams tying their
  tops, benches of three planks along the back and both sides, and a pyramid (hogyo) roof of
  thatch 0.25 m thick at the eaves, overhanging 0.75 m and rising to 4 m under a dark wooden
  cap. Cedar, thatch with moss toward the eaves, and stone are small textures drawn in NumPy. 600
  triangles. The first roof rose to 3.4 m and read as a flat umbrella; thatch needs a steeper
  pitch to shed rain, so it rose to 4 m.
- **Placement.** `pond::azumaya_spot`, 3.2 m behind the pond's back rim and turned to face
  the water. The floor sits at the highest ground under its posts; the ground falls 0.43 m
  across it, which the footing stones cover. A test (`azumaya_tests`) keeps it more than 2.4 m
  from every trunk and 1.5 m from every stepping stone (measured: 4.5 m and 6 m). Grass is
  worn bare under its roof. Set first 2.6 m behind the rim, it crowded the top of camera 8's
  view up the path; 0.6 m further back helped only a little, and it now frames the path on
  the left rather than blocking it.
- **Camera 10** (key 0): on the back bench at seated eye height, looking out between the
  front posts over the pond, the snow-viewing lantern, the tsukubai and the sakura. At dusk
  the lantern's candle and the fireflies fill the same frame.

## Thirty-third pass: a ditch along the grid's edge

- **Symptom.** From above, a dead-straight dark band about 0.25 m wide ran across the meadow
  for the river grid's full 24 m, along its near edge (z = 0). It moved with the camera's
  offset like a world feature, and showed in the afternoon sun but not at dusk, like a sunlit
  slope.
- **Cause.** `render::surroundings_height` sinks the land 0.4 m wherever its distance to the
  grid is zero, to tuck it under the grid's own ground. The surrounding mesh has a vertex row
  exactly on z = 0 and x = 0, at distance zero, so it sank too, and the half-meter strip of
  land between it and the next row out became a ditch along the whole edge. The far edges
  were spared only because their rows land 0.01 m outside the grid.
- **Fix.** Only points strictly inside the grid sink; a vertex on its edge keeps the edge's
  height. A test (`edge_tests::no_ditch_at_the_strip_edge`) walks all four edges and fails
  if the land drops more than 0.15 m onto any of them: it failed on the old code with a
  0.48 m drop and passes now. The wide top view, and cameras 1, 5 and 8, show no line. The
  straight-edged shadow in camera 8's grass is the bridge's, which an earlier pass found
  moving with the sun, and stays.

## Thirty-fourth pass: where the stream comes from

- **Symptom.** The stream entered the grid at x = 0 from a straight cut in the meadow, with
  nothing upstream to explain it.
- **Change.** The land rises 1.4 m upstream of the grid (`render::surroundings_height`, a
  smoothstep over 4 m, falling off across the channel), and ten mossy stones from the rock
  library stand at the inflow: a tall back row of three, three lower stones in front, one in
  each gap and one on each bank (`scenery::spawn_source`). Each stone's top is set a fixed
  rise above the water or ground under it, and it is stretched upward (up to 1.7 times) until
  its foot reaches the ground, so none floats or drowns. `RILL_SOURCE_DEBUG=1` prints each
  stone's top, foot and the ground under it: nine feet sit within 0.08 m of the ground, and
  the small middle stone's foot stays under the water surface.

## Thirty-fifth pass: materials from photographs and measurements

Four research notes, written before any change, hold the reference photographs (linked, with
licenses) and the values used:
[bridge](2026-12-13-bridge-materials.md), [bamboo](2026-12-13-bamboo-materials.md),
[garden materials](2026-12-13-garden-materials.md) and
[gravel raking](2026-12-13-gravel-raking.md). Most color and roughness values are estimates
from photographs; the notes mark which few are measured.

- **Bridge.** `tools/blender/bridge.py` now bakes its materials. The beams are continuous
  sweeps with a 6 mm rounded arris, each carrying a grain UV map in meters along its length.
  Cycles node materials layer four CC0 Poly Haven scans (`tools/fetch_textures.py`: hinoki
  planks, gray deck planks, a peeling-paint mask, mossy wood) under masks for faces that point
  down, height above the ground, edges (a Bevel node) and joints (ambient occlusion). The
  paint is aged vermilion, linear (0.46, 0.048, 0.026) on top faces: the old (0.72, 0.12,
  0.03) had too much green and read orange. It flakes at edges, joints and underneath to
  gray hinoki, darkens and greens with damp and algae underneath, and wears to a polished
  strip on the handrails. The deck boards are gray, lighter where walked, and mossy in their
  gaps. The four caps are cast bronze in the dark brown-black nikurome finish, with thin
  verdigris streaks below the bulb and polished high points: metallic 0.25 on the patina,
  0 on the verdigris, near 1 where polished. Cycles bakes color, roughness, metallic and
  normal into one atlas per part (2048 pixels square; 512 for the caps), in 6 minutes on 6 CPU threads.
  The model file carries the maps as JPEG, 4.4 MB.
- **Bamboo.** Measured gloss on an untreated culm is 8.8 gloss units at 60 degrees, satin, so our
  roughness of 0.4 made every culm a mirror tube. `tools/blender/culm.py` generates one tiling
  culm texture from filtered noise (no CC0 culm scan exists): fibers, streaks and specks, a
  roughness map from 0.52 to 0.68, and a fiber normal map. The groves, fence, tsukubai spout
  and shishi-odoshi all wrap it. Living culms take the measured olive (fresh moso is about
  L* 41, a* -7, b* 18) by age, with a pale bloom below each node on young culms and a dark
  scar line at the node; the dried bamboo takes cured-straw and graying tones, with pale
  fibrous cut ends and black palm-fiber twine. Each culm's age comes from its existing random
  phase, so the groves keep their layout.
- **Export.** glTF multiplies COLOR_0 into the base color texture, and so does Bevy, so the
  vertex colors are divided by the texture's mean. The exporter's ACTIVE mode silently
  dropped COLOR_0; its NAME mode, exporting the `Color` attribute by name, keeps it.
- **Tsukubai stone.** Its granite was nearly black (linear 0.07 to 0.14); it is now 0.12 to
  0.22. In the bamboo's shade it still reads as a smooth dark lump, which a scanned stone
  surface will fix better than a color change.

## Thirty-sixth pass: gravel you can rake

The garden's ridges were a normal map on a flat plane. They are geometry now, simulated
(`src/gravel.rs`, after [the gravel research](2026-12-13-gravel-raking.md)): a height field of
the gravel's thickness on a 1 cm grid, 500 by 260 points, meshed one vertex per point.
`tools/karesansui.py` writes its starting state, the same raked lines and rings as before, to
`assets/textures/karesansui_field.bin` along with a wall mask for the moss islands, and the
textures keep only the grain and the moss.

- **Slumping.** As the research recommends: eight neighbors, flow starts above 38 degrees and
  stops at 34, flux 0.1, 5% jitter per point on where it starts. Each pair computes its
  transfer identically from both sides, so volume holds; the tests rake four strokes,
  including one into a stone, and the drift is under 1e-5 (in the game, about 1e-10).
- **The rake.** The research's capsule stamp, which cuts a narrow tine down 1.5 cm and heaps
  what it cut beside the groove, failed on contact with the slump rule: a groove 1.8 cm wide
  and 1.5 cm deep is steeper than 38 degrees and filled back in to 6 mm. Seven grooves 5 cm
  apart whose walls stand at 34 degrees can only be about 8 mm either side of the mean, so
  each tine now shapes its whole 5 cm lane into that profile. A second fault showed in the
  shots: shaping each frame's short strip to keep its own volume left the old ridges as a
  dotted lattice under a crossing stroke. Each tine now rakes to a running mean of the level
  it has crossed over the last 15 cm, carries the difference, and sets it down at the end of
  the stroke.
- **Cost.** Relaxing all 130,000 points six times a frame took 12.9 ms. Since any slide moves
  at least about 0.1 mm, only points within two of a recent change can still slide; relaxing
  per-row spans around those, and rewriting only the changed mesh rows, brings a diagonal
  stroke down to about 3 ms a frame, and nothing once the gravel rests. The first settle of
  the drawn pattern at load takes 12 ms.
- **Holding it.** The rake is a third brush (T): a wooden head, seven tines and a handle
  leaning back at 40 degrees, under the cursor. The left button lowers it into the gravel;
  the head moves no faster than 1.2 m/s and turns to lie across the way it is dragged. We
  kept it in the existing brush rather than a first-person view model, for the reasons in
  the research note. `--rake U0,V0,U1,V1` rakes a scripted stroke for a shot, and leaves the
  rake where it ended.


## Thirty-seventh pass: stone, leaves, shade and thatch

The second half of the materials plan in [the garden materials note](2026-12-13-garden-materials.md):
the lanterns, the basin, the shrubs and the pavilion, then the light that falls on all of them.

- **Granite.** `tools/blender/stone.py` builds one Cycles material for the two lanterns and the
  tsukubai basin, and `tools/blender/bake.py` (split out of `bridge.py`) bakes it to color,
  roughness and normal maps. The relief and mottling are the luminance of Poly Haven's
  `tiger_rock`, a granite boulder, sampled by box projection so the lathed shapes need no
  seam-free unwrap and retinted to weathered gray (linear 0.2). Over it: a Voronoi cell per
  3 mm crystal, rain streaks, lichen rosettes, moss on the up faces and in a band at the
  ground, a damp foot, soot inside each firebox, and on the basin a wet band and algae below
  the waterline. The first bake read as terrazzo; the scan's contrast is now 0.45 of its own.
  The basin's wet and algae masks are point attributes, and bmesh orphans vertex references
  when a layer is added after the vertices, so the layers are made first.
- **Clipped shrubs.** `tools/leaves.py` composites a tiling 20 cm canopy from ambientCG's
  Leaf001 scan, four layers deep, each leaf rotated with its normal map and tilted, in a boxwood
  and an azalea version. The shrubs' vertex colors are now multipliers on that texture, since
  glTF multiplies COLOR_0 into the base color, and the azalea florets have their own material.
- **Shade.** The camera now has screen-space ambient occlusion and the sun casts contact
  shadows. Both need a depth prepass, which exposed a fault: the sway material's prepass ran
  Bevy's own shader, which reads no wind, so the trees and grass wrote depth where they were
  not and the swaying canopy drew holes. `assets/shaders/sway.wesl` now serves both passes
  (Bevy marks the prepass with `PREPASS_PIPELINE`, and binds its globals at a different slot),
  so the shadows sway with the trees too. SSAO's default 0.73 m reach darkened the whole pond
  bowl; at 0.3 m it shades creases and contact. Together they cost about 1.5 ms a frame at the
  garden view (22.8 to 24.2 ms at `--bench 4`, average of two runs each).
- **The pond.** SSAO took away the sky light that had made the silt look blue, which showed the
  water's reflection was weak: its `reflectance` of 0.25 gives Bevy an F0 of 1%, half water's 2%.
  It is 0.354 now. Premultiplied blending would also stop the alpha from dimming the
  reflection, but with the prepass on it washed the koi out to lavender, and we did not find
  why (contact shadows are not the cause). The pond dropped blending later in this pass (below).
- **Pavilion.** `tools/blender/azumaya.py` keeps its shape and bakes from scans: Japanese cedar
  bark on the posts, cedar planks retinted to weathered sugi on the beams and benches, and
  `thatch_roof_angled` retinted to aged kaya on the roof, silvering toward the peak and greener
  with algae and moss toward the eaves and on the north slope, with the stalks' cut ends in
  layers on the eave. The plank scan is a wall of boards about 8 cm wide, so each beam face
  samples inside one clean board, found from the scan's displacement profile, and no false
  seam crosses it. The roof is open underneath now, with barked rafters running up to the
  peak and wall plates under them, and the side benches no longer run into the back bench.
  The materials note had found no CC0 thatch besides ambientCG's; Poly Haven has four.
- **Bark.** The cherries and the pine now wrap Poly Haven's `sakura_bark` and `pine_bark` scans
  at their real tile sizes (1.6 m and 1 m) in place of the procedural bark, with the branch
  geometry unchanged. Neither scan has the right color as shipped, so `bake.load_scan` takes a
  gain per channel. The cherry scan is a warm gray-tan and Yoshino bark a glossy purplish brown,
  so it is darkened toward sRGB (78, 60, 56). The pine scan has bright orange fissures, a red
  pine's, and the garden pine is a black pine, so its plates go gray and the fissures a muted
  rust. Japanese maples have smooth gray bark, and Poly Haven's trident maple scan is rough and
  flaky, so the maples take the smooth `japanese_hackberry_bark` with its yellow lichen tint
  grayed toward sRGB (92, 88, 80). Each tinted scan's mean lands within 3 levels of its target.
  The cherry models shrank from 9.8 MB to 7.3 MB, since the bark ships as a JPEG.
- **Wet rocks.** River rocks now get wet where the river reaches them (`assets/shaders/rock.wesl`,
  `render::wet_rocks`). The solver's surface texture holds the water level of every cell, and
  over a rock's dry top it holds the level of the water around the rock, so the shader compares
  each fragment's height with the river's; the flow texture's depth keeps rocks on dry ground
  dry. We followed Lagarde's wet-surface model
  ([Water drop 2b](https://seblagarde.wordpress.com/2013/04/14/water-drop-2b-dynamic-rain-and-its-effects/)):
  water in the pores darkens the albedo, to 0.45 here, and the film over it lowers roughness
  toward 0.12 at the water. Submerged stone takes a faint green-brown biofilm, and an uneven band
  4 to 12 cm high stays wet above the line. The koi pond's rim stones carry
  `render::StillWater` with the pond's level and wet to it. A run with the wet mask painted red
  showed it on the sides at the water and over any rock the river pours across, never on a dry
  top. We did not measure its cost, a few texture reads per rock fragment.
- **Moss and lichen.** The same rock shader grows moss on stones marked `render::Mossy`: the three
  gravel-garden stones (0.8), the pond's rim stones (0.6) and the spring's source stones (1.0).
  Moss takes the faces that point up, in clumps from two octaves of noise, never under water,
  in sunlit cushion-moss green (sRGB 72, 88, 36) with roughness 0.9, and flattens the scan's
  normal detail beneath it. Pale crustose lichen grows in rosettes a few centimeters across on
  the bare faces. The first lichen was 8 cm blotches that read as paint; 40 cycles a meter with
  a finer noise eating the edges reads as flecks. Stepping stones stay bare, as feet wear them.
  `patch` is a reserved word in WGSL, and the shader that used it failed to compile with only
  a logged error, so a shot's log should be searched for "failed to process shader".
- **Tonemapping.** The camera used ACES Fitted, which Bevy's documentation describes as having
  intentional and dramatic hue shifts and a contrast of its own. We compared it with TonyMcMapface, AgX
  and Khronos PBR Neutral at cameras 4, 5 and 6 at dusk (`--tonemap NAME`); AgX washed the
  scene gray. Under ACES the lower quartile of the blossoms' hue sat at 300 degrees, violet,
  and about two thirds of the blossom pixels fell too dark to count as pink; under Neutral the
  quartile is 312 degrees, the blossoms are paler and pinker, and the sky is a cleaner blue.
  Khronos PBR Neutral ([the Khronos spec](https://github.com/KhronosGroup/ToneMapping/tree/main/PBR_Neutral))
  is built to show base colors as authored, which is what the measured albedos of this pass
  want, so it is the default now. At dusk it keeps the lantern glow and adds no banding.
- **Pond water.** The pond blended its surface with an alpha of 0.32, which scales the sky's
  reflection by the alpha too, and it read as black oil with ghostly koi and a dark band under
  the rim stones. It is now lit like the river: opaque, with screen-space transmission showing
  the koi and the silt through a green-tea tint. Two corrections followed. At water's true 2%
  F0 the pond went milky sky blue, because without screen-space reflections the surface can
  only mirror the open sky; a real pond mirrors its banks and trees, which hide most of it, so
  the reflectance stands in at 0.2 (F0 0.64%). The next pass mirrors the banks and restores 2%. And at 0.35 m of thickness the refraction shift
  drew each lily pad twice, so the thickness is 6 cm, with a 12 cm attenuation distance to keep
  the tint. The koi now keep their red, and the rim stones continue below the waterline.

## Thirty-eighth pass: the pond's reflection

- **A mirror camera.** The pond now reflects the banks, the bamboo, the lantern and the cherries
  (`src/reflect.rs`, `assets/shaders/pond.wesl`). Bevy's screen-space reflections need the
  deferred renderer, which this scene does not use, and could not show the bamboo above the top
  of the frame anyway. A planar reflection is exact for a flat pond, so we adapted Bevy's
  [mirror example](https://github.com/bevyengine/bevy/blob/main/examples/3d/mirror.rs): a second
  camera is the main camera reflected through the water plane, with culling inverted for the
  flipped winding and an oblique near plane on the water, so the koi and the silt stay out of the
  image. It renders before the main camera into an HDR image at the main camera's exposure, with
  no tonemapping, and only while the pond is in the main camera's frustum and the camera is
  above the water.
- **Sky from the environment map.** Bevy's atmosphere on the second camera stopped the main
  camera's frames from reaching the window, so the mirror clears to transparent. The water's
  shader lights the surface twice, with water's own reflectance and with none, and takes the
  difference as the reflection of the sky and the sun. Where the mirror saw geometry (alpha 1)
  its light, weighted by Schlick's Fresnel with F0 2%, replaces that difference; where it saw
  nothing, the sky stays. The sky term is divided by the sky light's intensity, since
  `time_of_day` raises that intensity after sunset to fill the shade, and the sky seen in the
  water must keep its own brightness.
- **True reflectance.** With the banks hiding the sky in the reflection, the pond's
  reflectance went back from 0.2 to water's 0.354 (F0 2%). At camera 6 the far half of the pond
  now mirrors the dark bank and the lantern's glow and the near half the open sky. We checked
  the near half's brightness against the grass: the displayed sky at camera 10 is 5.6 times as
  bright as sunlit grass, both in the range where Khronos Neutral stays near linear, which fits
  a sun 19.5 degrees up lighting the ground at a shallow angle. A 3.4% reflection of that sky
  (Schlick at this view angle) gives the pale sheen we see.
- **Resolution and filtering.** At half resolution the blossoms' reflection went blocky. A
  quarter-resolution mirror cost the same frame time as a half-resolution one, so the pass is
  bound by geometry, and it now renders at full size. The shader averages four taps a texel and
  a half apart and moves them by about a millimeter of slow wobble, as the finest ripples blur a
  real reflection. Grass is on a render layer the mirror leaves out: shots with and without it
  in the reflection could not be told apart.
- **Cost.** With the GPU shared with a running game, camera 6 measured 33 to 38 ms a frame with
  the mirror and 17 to 26 ms without (`--no-mirror`), too noisy to give one number. Per-pass GPU
  timings (`--bench 4 --passes`, Bevy's `RenderDiagnosticsPlugin`) put the shadow pass first at
  3.1 ms: Bevy fits shadow cascades to every active camera, so the mirror renders its own.
- **Screenshot harness.** `--shot` waited a fixed 30 frames after asking for the capture, and
  with the mirror's extra work and a busy GPU the app exited before the capture arrived. It now
  exits when the file is written, gives up after 900 frames, and counts frames from the solver's
  first readback, since earlier frames could still show the blank startup window.

## Thirty-ninth pass: the ground under the grass

- **What was wrong.** One vertex tint, a pale yellow-green of about 0.25 in linear light, covered
  every patch of ground: under the grass, on the river's cut bank where no grass grows, on the
  worn spots and on the terraces round the pond and the dry garden. Close to the camera the
  grass is 170 tufts of three blades a square meter, so the ground shows between the blades,
  and on the bank at camera 1 it read as hay or plaster. A probe test
  (`grass_bank_probe`, ignored) showed the bank's grass at full density on 30 to 40 degree
  slopes, so the fault was the ground, not the grass placement.
- **Ground that matches what grows on it.** `grass::Meadow` now drives the grass and the
  ground's tints from the same fields, as Serious Sam 4's terrain does with its density and
  color maps ([GDC 2019](https://gpuopen.com/gdc-presentations/2019/gdc-2019-agtd2-4-million-acres-serious-sam-4.pdf)).
  Under the blades the ground takes their own tint at their root shade, 0.55 of it where they
  are thickest, so the gaps read as depth in the grass; where the blades thin out it rises to
  0.85, their average. The dry patches line up because both use the same noise. Where the grass
  stops at the cut bank or wears away round a stepping stone, the ground is bare soil, from damp
  (0.12, 0.095, 0.07) to dry (0.2, 0.16, 0.11). We looked at Poly Haven's grass scans for a
  reference color: `aerial_grass_rock`, the detail photo we already use, has red above green in
  every pixel, which is dry grass and rock, and none of the others is a green lawn.
- **Moss lawns.** The terraces round the pond and the dry garden, where the grass is cut out,
  first came out as bare soil and made a dirt yard of the pond's surround. Japanese gardens
  keep moss there, so those terraces now carry sugigoke: ambientCG's CC0
  [Moss002](https://ambientcg.com/view?id=Moss002) cushion-moss scan, scaled by
  `tools/ground_detail.py` to a linear mean of (0.07, 0.11, 0.025), next to the scan's own
  (0.074, 0.142, 0.008). The moss weight rides in the ground mesh's vertex alpha and a small
  ground shader (`assets/shaders/ground.wesl`, `render::GroundExt`) draws the moss there. The
  scan tiled every half meter read as felt; tiled every meter, sampled twice at different
  scales and angles to hide the repeat, with its normal map applied in a tangent frame of the
  world x and z axes laid onto the surface (the ground's texture coordinates are its world position), and with slow noise
  for drier, yellower patches, the cushions take the low sun.

## Fortieth pass: the distant ridges

- **What was wrong.** The four rings of hills were unlit bands in flat colors set by hand, each
  paler than the one in front, the way an ink painting layers far hills. The layering is true to
  hills in haze, but no hill is one flat tone: even far off, the slopes facing the sun are
  brighter than those facing away, and the forest shows as a grain of crowns.
- **Lit, then hazed.** The rings now carry a forest lit like the rest of the scene, and the haze
  goes over it by aerial perspective: seen = lit x T + haze x (1 - T), where T is the
  transmittance along the line of sight. Koschmieder's law gives T = exp(-3.9 d / V) for
  visibility V; for spring haze of about 10 km, the rings' haze shares of 0.82, 0.68, 0.52 and
  0.38 stand for hills about 4.4, 2.9, 1.9 and 1.2 km away. We first tried 2 to 8 km (0.54 to
  0.95), and the two rings that show over the meadow went flatter and paler than before. The
  haze's color is the rendered sky just above the crests at camera 4 (sRGB 177, 216, 237), a
  little whiter, where the old gray-green (204, 210, 206) had been picked by hand.
- **Shape.** Each ring has nine rows up to the crest in place of four, a slope that rounds over
  at the top, and spurs and gullies running down it from a second noise, with normals from the
  geometry, so its faces turn toward and away from the sun.
- **Canopy.** `assets/shaders/ridge.wesl` draws tree crowns as the cells of 3D Worley noise
  about 6 m across. Each crown's normal tilts away from its center, so the sun lights one side
  of it, and the gaps between crowns go dark. Each takes a green of a mixed spring forest, from
  evergreen (0.035, 0.06, 0.03) to fresh broadleaf (0.07, 0.12, 0.04), a few a yellower new
  green, and 3% the pale pink of wild cherries (yamazakura) in flower.
- **Dusk.** `tint_for_dusk` now tints the haze alone; the forest under it darkens with the
  sinking sun by its own lighting. At the golden hour the rings stand as blue-gray layers
  against the bright sky, and at dusk as violet ones under the orange.
- **Pagoda.** It stands on the second ring as before, now in weathered wood (0.06, 0.045,
  0.035) under that ring's haze.

## Forty-first pass: round grass blades

- Each blade was a flat ribbon with one normal across its width, so a blade lit evenly from
  edge to edge. A real blade folds along its midrib. The normal now turns out toward each edge
  (0.6 of the blade's sideways direction added to its up-leaning normal), so the light grades
  across the blade and a tuft reads as round leaves. Ghost of Tsushima's procedural grass (GDC
  2021) uses the same trick on its blades.
- The blade's color also shifts along its length: a little yellower toward the tip, where the
  leaf is thinnest and oldest, on top of the darkening toward the root the sward already had.
- In the shots the change is small at a distance and shows in the close tufts by the bench
  (camera 10).

## Forty-second pass: fewer petals

- The owner asked for a flurry, not a blizzard: one or two petals every few seconds. The
  Petals setting put a share of the whole buffer, 16,384 petals, in play, and its default of
  0.6 made about 140 fall a second.
- Full on the setting is now 512 petals, and the default is 0.2. A petal's cycle runs 70 to 90
  s (a wait of 25 s on average, a fall of a few seconds, then about 40 s on the bank or up to
  150 s afloat), so the default lets 1 or 2 fall a second across the eight crowns, about one
  every five seconds from each tree. Full gives about 6 a second.
- The river and the koi pond now carry a few petals at a time where they used to be strewn
  with them.

## Forty-third pass: white balance

- Measured off the sunlit gravel (albedo known from its texture), the 19.5 degree morning sun
  comes to CIE `xy` (0.355, 0.362), about 4700 K. The display shows the scene balanced for D65,
  so that light came out yellow: sunlit grass had hues of 52 to 64 degrees, lemon and olive.
- A camera on its daylight preset balances for about 5500 K, CIE D55 at (0.3324, 0.3474), and
  keeps low sun a little warm. The main camera now does the same through Bevy's
  `ColorGradingGlobal`, which sets the white point at D65 plus (-temperature, tint).
- Sunlit gravel went from a red-to-blue ratio of 2.35 to 1.79 and the grass to hues of 56 to
  70 degrees. The preset is fixed, as a photographer's would be, so the golden hour stays
  golden and dusk stays orange.

## Forty-fourth pass: clouds

- The sky was a bare gradient. Bevy 0.20's atmosphere draws no clouds, and a spring sky over a
  valley seldom has none. We added a layer of fair-weather cumulus (`src/clouds.rs`,
  `assets/shaders/cloud.wesl`).
- **Prior art.** Schneider's clouds for Horizon Zero Dawn ("The Real-time Volumetric
  Cloudscapes of Horizon Zero Dawn", SIGGRAPH 2015) and Hillaire's for Frostbite
  ("Physically Based Sky, Atmosphere and Cloud Rendering in Frostbite", SIGGRAPH 2016) ray-march
  a volume of Perlin-Worley noise. We took three of their ideas: Worley cells for the cumulus
  domes, erosion of the edges by finer noise that only takes cloud away, and Beer's law for the
  light lost toward the sun, with a Henyey-Greenstein lobe for the glow of thin cloud toward
  the sun. We left out the volume march: the clouds stand 1.5 km off and seldom fill the frame,
  and a 2D layer costs a fraction of it.
- **A stand-in layer.** The camera's far plane is 1000 m, so the clouds cannot be drawn where
  they are. A disc at 150 m stands for cloud bases at 1.5 km. From one point a plane at height h
  with features of size s looks the same as one at 10 h with features of 10 s, so the shader
  samples the clouds at the camera plus ten times the offset from it, which also keeps them
  fixed against the sky as the camera moves.
- **Shape.** Fields of coarse noise, broken into cumulus cells about 1.1 km across on a warped
  grid. The rim is eroded by smaller cells (240 m and 90 m) and frayed by fine noise, more at
  the thin rim than in the core. A first try added the small cells to the density, which
  scattered specks over the sky and spotted each cloud's base. A second eroded evenly and left
  a few blurred puffs.
- **Light.** The bases are lit by the sky from below and go gray, darker where the cloud above
  is thick (four samples along the sun's bearing); the flanks, which show toward the horizon,
  take the sun. The sun's color comes from Bevy's atmosphere, so at dusk the clouds go pink
  against the gray-violet sky without any code of their own.
- **Haze.** The cloud's alpha is its cover times the transmittance to its true distance: 0.16
  per km, the valley's 0.39 thinned with height over the 1.5 km climb. Alpha blending over the
  sky gives seen = cloud x T + sky x (1 - T), so low clouds near the horizon fade into the haze
  as they do in a spring sky.
- **The pond.** The mirror camera blends onto a transparent clear, so its color is already
  weighted by alpha. The pond mixed it by alpha a second time, which darkened anything partly
  covered: the reflected clouds and the edges of reflected banks and trees. It now adds the
  mirror's color to the sky weighted by 1 - alpha.

## Forty-fifth pass: cloud shadows

- Under a sky with clouds, their shadows cross the land: patches of shade with soft edges that
  drift with the wind. Bevy 0.20 can put a texture on a directional light
  (`DirectionalLightTexture`, a light cookie, behind the `pbr_light_textures` feature), which
  every lit material samples, our extended ones included. That gives the shadows with one
  texture read a pixel; we found nothing cheaper or more widely used.
- `src/clouds.rs` makes a tileable texture at startup: shadow patches about 340 m across on a
  2 km tile, a third of the ground covered, eroded at the rim like the clouds. Under a cloud 20%
  of the direct sun is left (cumulus a few hundred meters thick pass 10 to 30%); the skylight
  is untouched, so the shade stays blue-lit. The edge is soft over some 13 m, the blur of a
  half-degree sun 1.5 km up.
- The patches are smaller than the 1.1 km clouds overhead. Shadows of those would cover the
  whole garden or none of it; at 340 m, the size of small cumulus, their edges cross the meadow
  in view. The shadows also do not line up with the clouds drawn in the sky, which stand 1.5 km
  up at a tenth of that height.
- Bevy projects the texture along the light, so the patches stretch along the sun's bearing:
  three times under the 19.5 degree morning sun. Placing the garden's center 60 m (across the
  rays) from a shadow's edge put every shadow out of view at camera 4; 25 m brings one across
  the near meadow.
- The tile moves with the clouds' wind, 4.3 m/s. Shots hold it still, since startup takes
  from 10 to 40 s and a moving shadow would make no two shots alike.

## The black screenshot

- One shot saved a 72-byte PNG: black, and far smaller than a black 1600 by 900 image, which
  compresses to a few kilobytes. The harness waited for the solver's first readback but not for
  the window; one opened minimized or behind a game renders at a sliver of its size. The shot
  now waits for a window at least 64 pixels each way and refuses to save a smaller capture, exiting
  with code 1.

## Forty-sixth pass: the meadow's green, and the haze

- The meadow 30 to 100 m off read lemon, hue 58 to 59. We first blamed the grass: its green
  (0.2, 0.32, 0.07) had too little blue next to the ColorChecker's Foliage patch, measured leaf
  color (about sRGB 87, 108, 67, linear red/green 0.6 and blue/green 0.3), and its dryness noise
  was centered on 0.5, so the meadow on average was half way to the dry straw color. The green
  is now (0.155, 0.255, 0.075), luminance 0.22, inside the 0.2 to 0.25 albedo charts give short
  green grass ([studio-397](https://docs.studio-397.com/x/EgBDAg),
  [Shinsoj](https://shinsoj.artstation.com/blog/Q9j6/pbr-color-space-conversion-and-albedo-chart)),
  and dryness runs from 0.15 to 0.75 in scattered patches. The hue moved by one degree.
- **The real cause was the haze.** `DistanceFog` was set to 95 m visibility with Bevy's
  split-color falloff, warm beige inscatter and a blue-heavy extinction. At 50 m it kept 98% of
  the red and 88% of the blue and added a beige veil worth 60% of the meadow's red. It dates
  from the first pass, when the far hills were flat bands it had to fade; the ridges now carry
  their own haze and ignore the fog. Koschmieder's law with the 10 km spring visibility the
  ridges assume puts 1.5% haze at 50 m.
- The haze is now `FogFalloff::from_visibility(10 km)`, neutral extinction, with the color of
  the horizon sky by day (sRGB 186, 210, 222); the warm sun glow toward the sun and the dusk
  colors stay. The middle-distance meadow went from hue 59 to 80, and the far trees keep their
  color and contrast. At the golden hour the low sun now gives warm light against blue shade
  where the beige veil had given a uniform glow.
- **Measurements on an idle GPU** (RTX 5070 Ti, nothing else running), frame time over two
  interleaved rounds: the clouds cost nothing measurable looking up (9.2 and 10.4 ms with them,
  9.4 and 9.8 ms without). The pond's mirror costs 3.4 to 4.7 ms at camera 6 (19.3 and 17.9 ms
  against 14.6 and 14.5 ms). Per-pass GPU timings differ by only about 0.3 ms, so the mirror's
  cost is on the CPU: Bevy extracts and queues the scene a second time for its camera.
- `--drop` and `--rake` still work through the brushes' systems, which take the main camera
  with `With<MainCamera>`: a scripted shot dropped its rock (28 rocks, from 27) and logged the
  rake stroke.

## Forty-seventh pass: the pond's snow

- A review of all nine cameras showed the koi pond's open water, where it reflects the sky, as
  a flat, grainy pale blue that read as ice or snow (cameras 6, 7 and 9). Rendering the
  shader's two terms apart at camera 7 put it in the sky term: sRGB (52, 94, 134) with a spread
  of 50 in blue.
- The brightness is right. Kneeling by the basin, the camera sees the water 15 to 20 degrees
  from flat, where Schlick's Fresnel for water is 0.1 to 0.25, and a quarter of the sky there
  is as bright as a sunlit lawn. A pond seen low is a mirror of the sky.
- The grain was the screen-space ambient occlusion. Bevy turns it into specular occlusion,
  `pow(NdotV + ao, exp2(-16 roughness - 1)) - 1 + ao`, which on a surface of roughness 0.05
  seen at a grazing angle follows the AO almost one for one, noise and all, and it darkened
  the reflection by some 30%. Open water has nothing over it to occlude the sky, and the
  mirror camera carries what stands near it, so `pond.wesl` sets both occlusions to 1.
- First we blamed the transmission, whose randomly offset screen taps could differ between
  the shader's two lighting passes, and lit the reflection from a pair without it. The grain stayed and
  the water went saturated blue: Bevy trades diffuse against specular, so the pair did not
  cancel. That change is reverted.

## Forty-eighth pass: azalea flowers

- Up close at camera 9 the pink azalea read as a smooth pink skin with green holes. The mound
  from `karikomi.py` gives its flowering faces a material named "Flower", colored per vertex
  and nothing more, so at half a meter the Voronoi florets it bakes in are only flat patches.
- Clipped Kurume azaleas carry funnel-shaped flowers 2.5 to 4 cm across, five lobes each, the
  upper lobe marked with a blotch of darker spots, packed so densely in May that the leaves
  barely show. `src/bloom.rs` finds the "Flower" faces by their glTF material name and swaps in
  `assets/shaders/flower.wesl`, which draws one flower per cell of 3D Worley noise 3.2 cm
  apart: five rounded lobes on the surface's tangent plane with the upper lobe toward the sky,
  a deeper, greener throat, the spotted blotch, faint veins, and a normal cupped toward the
  center so the sun lights one side of each. Petals reach past their cell, so neighbors overlap
  with a line of shade at the seam, as in full bloom. Past a few pixels a flower the detail
  fades to its average color so the far mounds do not shimmer.
- The material keeps the vertex color for each variant's hue and adds a diffuse transmission
  of 0.25, since petals let the sun through.
- A first try kept each flower within its cell; the gaps of dark leaves between them read as
  scales on a reptile. Reaching to 0.72 of the cell spacing closed them.

## Forty-ninth pass: the dither on the shrubs

- Magnified, camera 9's azalea showed diagonal dotted stripes in its shaded flowers and leaves.
  Turning the flower shader's blotch and cupped normal off left them in place; turning the
  sun's contact shadows off removed them.
- Bevy's contact shadows march each pixel's ray toward the sun through the depth buffer, and
  offset its start by a per-pixel noise (blue noise, or interleaved gradient noise) that changes
  every frame, so that temporal anti-aliasing averages the steps into a smooth edge. Rill uses
  SMAA, which works on one frame, so the noise stayed: wherever a 0.3 m ray toward the low sun
  crossed the mound's own bumps, half the pixels hit and half did not.
- With 32 steps in place of 16, each step is half as long and the dither is gone from the
  shrubs while the contact shadows keep their reach. At camera 9 the frame time measured 21.4
  and 23.4 ms with 32 steps against 22.1 ms twice with 16, within run-to-run noise.
- The flower shader also fades its spots and veins to their average once they fall under about
  two pixels, so they cannot alias on their own.

## Fiftieth pass: blue shade and the spring haze

- The raked gravel's shaded groove walls rendered a saturated blue at camera 5: sRGB (36, 63,
  89), a red to blue ratio of 0.24 in linear light. Shade from a clear sky runs about 7,500 to
  15,000 K, which at our 5500 K white balance is a ratio of 0.5 to 0.75.
- Two causes, both upstream of the gravel. Bevy's environment map is the sky's in-scattering
  alone, with no sunlit ground below the horizon to bounce into the shade. And Bevy 0.20.1's
  `ScatteringMedium::earth` swaps the aerosols' scattering and absorption: it absorbs 3.996e-6
  per meter and scatters 0.444e-6, where Hillaire's reference (`SetupEarthAtmosphere` in
  [sebh/UnrealEngineSkyAtmosphere](https://github.com/sebh/UnrealEngineSkyAtmosphere), 0.003996
  scattering and 0.00444 extinction per km) and
  [Bevy 0.16's `Atmosphere::EARTH`](https://docs.rs/bevy_pbr/0.16.0/src/bevy_pbr/atmosphere/mod.rs.html)
  scatter 3.996e-6 and absorb 0.444e-6. `earth_air` in `main.rs` swaps them back.
- The swap alone barely shows (0.22 to 0.24, with the bounce below in both), because Bevy's aerosol load is tiny: an optical
  depth of 0.005, a visibility near 900 km. The view's own haze assumes 10 km, an optical depth
  near 0.4, and Osaka's AERONET record runs 0.3 to 0.5 in spring, the season of haru-gasumi, the spring haze.
  At 0.15, with a single-scattering albedo of 0.9, the aerosols' glow pales the sky and warms the
  skylight. The groove shade went to (62, 75, 92), ratio 0.46, and the geometric-mean brightness
  of cameras 4 and 5 moved by under 0.05 EV, since the brighter sky makes up for the dimmer sun.
  At 0.25 the ratio reached 0.57 but the sunlit gravel lost 16%.
- A concession: real haze stays at sunset, and a sun 3 degrees up crosses about 19 times the
  vertical air, so even 0.15 left the golden hour gray. `spring_aerosols` eases the load to clean
  air between Dusk 0.15 and 0.65, and the golden hour came out matching the old one to a tenth
  of a level in mean color.
- `assets/shaders/gravel.wesl` adds the light each groove's sunlit wall bounces onto its shaded
  one: the facing wall as this wall's mirror across the groove, lit at its own angle to the sun,
  over a view factor of 1 minus the cosine of the slope (0.17 at 34 degrees). It lifts the
  shade by a few levels, about a quarter of the skylight.
- Turning the gravel's screen-space AO off lifted the shade another 15 to 20%. We left the AO
  on, since it also darkens the gravel where it meets the stones and the kerb.

## Fifty-first pass: moss islands

- The moss islands in the raked gravel read as a cut lawn at cameras 4 and 5: flat, evenly
  bright, with a crisp edge on the gravel. Kyoto's temple gardens grow sugigoke, the hair-cap moss Polytrichum: a
  close pile of star-tipped shoots a few millimeters apart, with fresher, yellower tips over a
  deep green shade, raised in hummocks and rounded where they meet the gravel.
- The islands exist only in the gravel's color texture, so `gravel.wesl` finds them by color:
  (G - R) / (G + R) in linear light is near -0.04 on the gravel and 0.18 to 0.27 on the moss. On
  the moss it adds hummocks some 20 cm across rising 12 mm, lumps on them down to a centimeter,
  shoots 4 mm apart that fade to their mean under two pixels, and a rounded edge: the moss mask
  read from mip 4 of the texture, about 4 cm of blur, taken as a 2 cm rise. The edge's slope
  maps the texture's u to +x over 5 m and v to -z over 2.6 m, as `scenery::garden_xz` lays it.
- The first noise used a hash of `sin`, which loses its precision some hundreds of cells from the
  origin and printed sharp-edged blocks on the moss; an integer hash replaced it.

## Fifty-second pass: stair-stepped shadows

- At camera 5 each garden stone's shadow on its moss island ended in a hard, stair-stepped
  edge, the steps a screen pixel wide.
- Bevy's sun shadow map is 2048 texels over four cascades, the first spanning 10 m, about 7 mm a
  texel at that distance. At 4096 the edge was unchanged, so the map was not the cause.
- With contact shadows off, the steps went and the shadow map's soft, Gaussian-filtered edge
  remained. A debug view of the shadow lookup on the gravel showed the map's shadows in place
  for every stone and along the kerb. Contact shadows march a ray per pixel toward the sun, and
  with the default length of 30 cm under a 19.5 degree sun they laid a darker, hard-edged band a
  hand's width beyond each stone over the map's shadow, which nothing anti-aliased.
- At 10 cm the band is gone and the edge is the map's. At camera 7 the small shadows where the
  lantern's feet and the stepping stones meet the ground, which contact shadows are there for,
  look the same at 10 and 30 cm.

## Fifty-third pass: the navy kneeling stone

- At camera 7 the mae-ishi, the flat stone in front of the tsukubai, rendered as a navy slab,
  sRGB (12, 28, 42). Painting it red confirmed which object it was. With a plain gray material
  (albedo 0.2, roughness 0.8) it rendered (56, 72, 95), the ordinary cool gray of shade, so the
  light there was sound and the stone's own textures were not.
- The garden's stones all pass through `cool_rock`, which multiplied every scan by sRGB (0.72,
  0.85, 1.0) to take the scans' brown out. That multiply also took a third off their luminance:
  their mean albedos fell to 0.035 to 0.11, where garden granite and chert run 0.15 to 0.3, and
  the grayer scans turned blue. `gray_tint` now divides each texture's own mean color into its
  luminance, keeping a fifth of the color, so each stone keeps the brightness of its scan.
- Two scans are glossy for dry stone, rock_07 with a mean roughness of 0.3 and rock_09 with
  0.51, where weathered granite and sandstone run 0.7 to 0.95. `dry_roughness` scales each
  set's roughness map up to a mean of at least 0.7; the river's wet-stone shader still makes
  wet rock glossy.
- Neither change fixed the slab. The mae-ishi took the flattest of the bare sets, rock_09, the
  darkest scan at a mean albedo of 0.056. Laid flat in shade, so dark a surface shows little but
  the sky's reflection. It now takes the least warm of the sets with an albedo of 0.1 or more;
  the flattest of those, stone_01, is the reddest scan and stayed maroon. The stone is now a
  gray boulder scan squashed flat, rougher on top than a dressed kneeling stone; none of the
  vendored scans is a flat slab.

## Fifty-fourth pass: the river banks

- The ground's detail photo (Poly Haven's `aerial_grass_rock`) is mapped by world x and z, so on
  the steep bare banks of the river each texel stretched down the slope, and at camera 1 the
  banks read as brushed streaks. Ground steeper than about 45 degrees now blends in the photo
  projected along x and z as well, weighted by the normal to the fourth power (triplanar
  mapping), and takes the surface's own normal in place of the photo's smeared one.
- Up close the bank was one flat brown. A cut stream bank is earth with gravel through it, so
  bare soil, found by its vertex tint, now carries pebbles of 1.5 to 3.5 cm on a 4 cm Worley
  lattice, each a sphere cap standing 0.6 of its radius proud of the soil, gray to warm brown
  and 0.85 to 1.3 times the earth's brightness, with a faint ring of shadow where it sits. A
  slow noise sets their density from a tenth of the cells to nearly all, because gravel lies in
  drifts. Crumbs of earth a few millimeters across mottle the rest. All of it fades out by
  distance before it can alias.
- The dome's normal comes from its closed-form gradient, one Worley lookup a pixel instead of
  three. The first version of that gradient was masked to zero at the rim, where a half-buried
  stone is steepest, and the pebbles all but vanished; running it to the rim restored them. At
  camera 2, the shot with the most bank, the opaque pass costs 0.44 ms against 0.37 ms before
  this pass, measured twice on an idle GPU.

## Fifty-fifth pass: the wet earth at the waterline

- At camera 3 the channel wall behind the falls, in shade, rendered sRGB (60, 68, 74), a
  blue-gray like asphalt. Turning off its environment specular changed it by one step, so the
  sky's reflection was not the cause. Setting the atmosphere's ground albedo to pure red turned
  the wall plainly red, so Bevy's sky map does carry light bounced from the ground below the
  horizon (Lambert, `EARTH_ALBEDO` 0.3) and the lighting was sound.
- Rendered unlit, the wall's albedo was nearly neutral. The channel walls take the riverbed's
  damp tint, linear (0.16, 0.13, 0.10). Wet earth is darker and more saturated: the moist colors
  of brown loams in the Munsell soil charts run 10YR 3/2 to 3/3, very dark grayish brown to dark
  brown, about linear (0.08, 0.056, 0.035). The damp tint is now that. The wall renders (52, 56,
  56), dark wet earth under a blue sky, and the banks at cameras 1 and 2 gained a darker band at
  the waterline.
- Munsell soil color charts: <https://munsell.com/color-products/color-communications-products/environmental-color-communication/munsell-soil-color-charts/>.

## Fifty-sixth pass: the settings panel in the pond

- At camera 9 the pond's reflection stopped at a hard vertical edge: past it the water was a dark
  slab, and in that slab the settings panel's labels showed faintly. The slab sat exactly where
  the panel sits on screen. `bevy_egui` gives its primary context to the first new camera its
  query meets, and the main camera and the pond's mirror camera are both spawned in the first
  frame, so in some runs the panel went to the mirror camera. There it was drawn into the mirror
  image, which the water samples in screen space, and it went missing from the window. That is
  also why only some of these passes' screenshots showed the panel.
- `main` now turns off the automatic context (`EguiGlobalSettings::auto_create_primary_context`)
  and marks the main camera with `PrimaryEguiContext`. Shot three times with the panel shown,
  it was on the window each time and the reflection covered the whole pond. Scripted runs now
  hide the panel, so every screenshot shows the whole scene.

## Fifty-seventh pass: the lattice in the lawn

- At camera 8 the lawn in the foreground was tiled with dark parallelograms, one behind each
  tuft, in a lattice that gave the grass away as placed. The blades cast no shadow-map shadows
  (`NotShadowCaster`); these came from the screen-space contact shadows. Marching the depth
  buffer, those take each depth sample as a solid of a set thickness, 10 cm by default. A blade
  is under a millimeter thick, so each stood as a 10 cm wall behind itself, and a tuft of three
  laid a solid block of shadow.
- The thickness is now 2 cm, still well inside a stone or a shrub. Each blade now casts a thin
  streak, as a blade does, and the lattice is gone. The garden stones at camera 5 and the
  stones round the tsukubai at camera 7, where pass 52 tuned the contact shadows' length, look
  the same as before.

## Fifty-eighth pass: stepping stones that are flat

- The stepping stones and the kneeling stone were rock scans squashed to a fraction of their
  height. None of the scans is a slab, so they kept a boulder's dome and ragged outline and read
  as chips lying on the grass, about 6 cm thick; on the bank one hovered with its shadow off to
  the side, and the warmer scans showed red-brown patches, one as a maroon slab.
- Tobi-ishi are chosen flat on top and set a few centimeters proud of the soil, most of their
  thickness buried. `src/slab.rs` now builds them: an outline from harmonics 2 to 5 of a
  circle, stretched to an aspect of 0.72 to 0.92; a top that domes 1.2 cm with 4 mm of grain;
  an edge rounded over 3 cm; and a wall down into the soil. They wear Poly Haven's CC0
  `mossy_rock`, gray stone with lichen, vendored earlier and unused until now.
- Set level on the highest ground under the rim, as the scans had been, the stones on the bank
  stood 20 cm proud on their downhill side. Each slab is now laid to a plane fitted to the
  ground at eight points round its rim, with its wall reaching 8 cm past the farthest the ground
  strays from that plane. Projected straight down, the texture ran in stripes down the walls;
  the walls' texture coordinates are now the top's plan unrolled outward by their depth below the rim.
- The mae-ishi at the tsukubai is the same slab, 0.3 m across the radius, which settles pass
  53's open item: it was a boulder squashed flat because no scan was a slab.

## Fifty-ninth pass: azalea flowers that overlap

- Close up at camera 9 the azalea read as pink paper chips: polygons with straight edges. The
  flower shader drew, at each point, the nearest flower of a 3D Worley lattice, so what showed
  was the cells' tessellation, each flower filling its cell out to the straight bisectors with
  its neighbors, plus a dark seam along each.
- On a bush in full bloom the flowers lie over one another, so their edges are the curved
  lobes of whichever is on top. The shader now takes, of the flowers whose five-lobed outline
  covers a point, the one whose center stands furthest out from the surface, and darkens the
  band just outside the rim of any flower standing above the one shown. That first gave a
  continuous pink mass with no leaves between: every neighbor's center, even one a cell deep in
  the bush, was projected flat onto the surface at full size. Counting only the flowers centered
  within half a cell of the surface, about one to a cell of area, opened the gaps.
- The throat is now darker, linear (0.5, 0.42, 0.42) of the petal at its center, easing out by
  a third of the radius, so each flower reads as a funnel. The opaque pass at camera 9 costs
  1.21 ms against 1.19 to 1.21 ms before, within noise.

## Sixtieth pass: a dirt road and a magenta line

- At camera 4 a strip of bare earth ran from the stream's source up the hill to the horizon, like
  a dirt road. The meadow grows the bare bank by distance across the channel, measured at the
  strip's end, and past the strip that measure stayed in the channel even where
  `render::surroundings_height` closes the land over it. `grass.rs` now fades the bare bank to
  grass over the first 0.5 to 3 m past either end of the strip.
- With the road gone, a one-pixel magenta line about 120 pixels long showed through a gap in the
  far trees, at the same screen row over trees and hill alike. Hiding entities by name, then
  camera effects one by one, traced it to Bevy's atmosphere: with `AtmosphereSettings` removed it
  went, and it showed only in the full spring haze (Dusk 0 to 0.1, aerosol depth 0.15).
- On the scene's surfaces Bevy 0.20.1 reads the transmittance to each pixel as a quotient of two
  lookups from its transmittance table (`sample_transmittance_lut_segment` in
  `bruneton_functions.wesl`). For rays that graze the planet's horizon both lookups are tiny, and
  table resolution and float precision skew the quotient, here into one row of magenta. Bruneton's
  reference implementation
  ([functions.glsl](https://ebruneton.github.io/precomputed_atmospheric_scattering/atmosphere/functions.glsl.html))
  guards against artifacts near the horizon; Bevy's port does not.
- `AtmosphereMode::Raymarched` integrates along each pixel's ray instead and draws no line at
  Dusk 0, 0.05, 0.1 or 0.6. The sky and the far ridges match the lookup render within one level
  of 255. The sky pass costs 0.2 ms against 0.04 ms, and the lookup tables 0.2 ms against
  0.35 ms, so the frame costs the same.
