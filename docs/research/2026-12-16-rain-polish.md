# Spring rain, second pass: cover, wet grass and gravel, puddles, drips (2026-12-16)

Item 17 of the night plan (`2026-12-15-night-and-next.md`) shipped a rain with streaks, rings and
wetting (`2026-12-16-water-light-and-rain.md`). Its weak points were that streaks fell through the
pavilion's roof, the bridge and the crowns of the trees, the ground under those roofs got wet anyway,
and the grass and the raked gravel stayed dry. This pass fixes those and adds puddles on the flat
stones and drips from the eaves.

## Prior art

- **The rain of the game Remember Me** (Lagarde, in fxguide's "Game environments, Part B: rain"): a top-down depth
  map, 256 by 256 over 20 by 20 m (about 7.8 cm a texel), rendered from a point a little above and
  ahead of the camera. Drops are tested against it as against a shadow map, and the CPU reads it
  back to place splashes. Artists tag which meshes go into it. It costs 0.2 to 0.3 ms on the
  consoles of the time.
  <https://www.fxguide.com/?p=42356>
- **Lagarde, "Water drop 2b: Dynamic rain and its effects"** (2013): the same map, rendered from the
  rain's direction, marks which surfaces the rain wets; walls parallel to the rain stay dry. Its
  limits are resolution and reach, softened by jitter and filtering. Puddles: a height map whose
  hollows fill to a flood level that rises with the rain, so small hollows only darken while deep
  ones fill; water raises gloss to 1, flattens the normal and takes F0 to 0.02. Drops ring the
  standing water through a tiled ring normal map, only where water stands.
  <https://seblagarde.wordpress.com/2013/01/03/water-drop-2b-dynamic-rain-and-its-effects/>
- **Lagarde, "Water drop 3b: Physically based wet surfaces"** (2013): porous surfaces darken by
  `lerp(1, 0.2, porosity)` when soaked and gain gloss by the same factor at half weight; smooth and
  metal surfaces do not darken. The rule the first pass adopted, kept here.
  <https://seblagarde.wordpress.com/2013/04/14/water-drop-3b-physically-based-wet-surfaces/>
- Engines' own tools: Unity and Flax rain assets capture a height map every frame with an
  orthographic camera; a devlog on 11th Dream notes that a height map cannot shelter the space
  beside a wall. We read these only in search summaries.

## What we built

### Cover map (`src/rain.rs`, `assets/shaders/rain_cover.wesl`)

A top-down height map of what keeps rain off, drawn once on the CPU from the meshes themselves:

- The meshes are chosen by the entity they hang from: roofs (the azumaya, the bridge, the stone
  lanterns, the fence, the shishi-odoshi frame) and crowns (the sakura, the maples, the garden
  pine, the bamboo and the clipped shrubs). Halos, flames, candles and water under them are left
  out. Rocks and the ground are not in it, so a surface never shelters itself.
- Their triangles are rasterized from above into 1024 by 1024 texels over their footprint and a
  meter round it, keeping the highest point per texel: r holds the top of the roofs, g the top of
  the crowns. A triangle smaller than a texel marks the texel under its middle, so leaf cards are
  not lost; one seen edge-on (a post, a wall) marks its corners.
- Crowns are rasterized at twice the resolution, and the share of each texel's four subtexels
  under a leaf is how much sky the leaves close. Blurred over about 9 cm and capped at 0.8 of the
  rain, it is b, the share of the rain the crown catches: leaf cards drawn solid overstate the cover,
  and a crown drips.
- The map waits until the covering meshes have loaded and no new one has appeared for 20 frames,
  then draws; it draws again if more load later. It is stored as Rgba16Float, linear filtered, and
  every material that wets binds it at 116 to 118 with a small uniform (the map's area, the wetness,
  the rain's drift and the rain falling).
- A point under a roof gets no rain; under a crown it gets the share the leaves pass, building over
  the first 60 cm into the crown. The rain drifts on the breeze, 0.1 m across per meter of fall, so
  the roof that shelters a point is looked up that far upwind of it. Surfaces take the mean of five
  lookups 12 cm apart, so the dry patch under an eave has a soft edge, as splashes and blown drops
  give it.

Adopted and rejected:

| Option | Decision | Reason |
|---|---|---|
| A top-down depth map from a second, orthographic camera each frame | Rejected | Bevy 0.20 has no depth-only render-to-texture without a custom render graph node, and the garden's covering meshes never move |
| Analytic shelters (boxes for the pavilion and the lantern caps, as the seasons' snow uses) | Rejected | Misses the bridge, the fence, the trees; every new prop would need hand fitting |
| The meshes rasterized once on the CPU | Adopted | Exact to the meshes, includes anything named, no pass at run time, and testable |
| Crowns as solid roofs | Rejected | Streaks would stop dead at the crown and the ground under a tree would stay bone dry |

### Streaks (`assets/shaders/rain_wind_rain2.wesl`)

A streak whose foot has fallen below the roof over it (looked up along its own drift) is gone; under
a crown it is caught with the map's chance by a hash of its index, so the rain thins through a crown
rather than stopping at its top.

### Wet surfaces

- Ground (`ground_seasons_water_rain2.wesl`) and stones (`rock_seasons_water_rain2.wesl`): the first
  pass's Lagarde wetting, times the share of the rain that reaches the point.
- Raked gravel (`gravel_seasons_rain2.wesl`): granite chips are dense, but a bed of them holds water
  between the grains and in their rough faces, so the bed darkens to half its albedo, toward
  Lagarde's 0.2 for porous surfaces, and the moss islands to 0.65. The film makes each chip smooth by
  its own amount (perceptual roughness 0.18 to 0.5, chip by chip, 1.2 cm chips), so the bed sparkles
  in a low sun and shines toward the sky; past a few pixels a chip, the mean.
- Grass (`sway_rain.wesl`, the swaying plants' new fragment shader: Bevy's standard forward
  fragment plus this): a blade's cuticle sheds water, so it barely darkens (to 0.82) and turns glossy
  (roughness 0.75 to 0.5), a sheen along the blades toward the sky. The first try, 0.32, made the
  blades, which lean up toward the sky, mirror the bright overcast and read as frost. Only the grass's material gets
  a wetness; the trees, bamboo and shrubs draw exactly as before.
- Puddles (`rain_cover.wesl`, used by the rock shader): on the level tops of stones (geometric normal
  within about 15 degrees of up) a noise of hollows 3 to 10 cm across fills to a flood level that
  rises with the wetness (Lagarde's rule), so the hollows darken first and then hold water. Standing
  water is smooth (roughness 0.05), level, and rung by drops: a 9 cm grid of drop sites, each ringing
  at a random place in its cell now and then, the ring running out at 0.25 m/s and dying in 0.6 s.
  The stepping stones and the tsukubai's kneeling stone moved from the standard material to the rock
  material (as `Mossy(0.0)`) so they wet at all.

### Drips (`assets/shaders/rain_drips.wesl`)

Where a roof texel's neighbor two texels out falls away by 25 cm or more, the roof has an edge. Up to
900 of those edges, evenly spread, become drip points half a texel out from the roof, each landing on
the lower roof under it, the river's water or the ground. A drop swells on the lip for a quarter of
its period, then falls from rest under gravity, drawn as long as the 1/25 s exposure smears it and
lit like the streaks. Each point drips every 0.55 to 2.4 s, faster in heavier rain, and skips beats
in light rain.

## Measurements

One `--bench 4 --passes` run per build at camera 11 in full rain, the live build of 11:46 against
this lane, under the shared GPU lock with Satisfactory holding 10 GB. The budget allowed one run
each, so these are single runs, not alternating medians, and whole-frame times (54 and 43 ms) measure
the queue, not the garden.

| Pass | Live (ms) | This lane (ms) | Change and cause |
|---|---|---|---|
| Opaque | 1.10 | 1.24 | +0.14: the cover lookups (five taps on the ground and stones, one on the grass) and the wet gravel and puddles |
| Shadows | 1.03 | 1.01 | Noise |
| Transparent | 0.053 | 0.053 | The streaks the roofs and crowns remove pay for the 900 drips |

The map takes about 0.8 to 1.0 s of CPU once, at load, for 56,000 roof and 2.7 million crown
triangles from 131 meshes over 28.6 by 29.5 m; it adds no GPU pass. Its texture is 8 MB.

At Rain 0, camera 11 rendered by the live build and by this lane differ only where things move
between runs (the swaying grass and foliage, the furin, the clouds): the pavilion's floor differs by
a mean of 0.4 of 255, which we take as run-to-run noise.

## Weak points

- Autumn rain leaves the grass dry: in autumn the Season control moves the grass onto its own
  regraded material (`SnowSwayMaterial`, `snow_std.wesl`), which does not read the wetness. The
  ground, the gravel and the stones under it still wet.
- The stepping stones and the kneeling stone now take the rock shader's snow in winter instead of
  the snowy copy of the standard material the other props get. Both use `snow.wesl`'s cover.
- The cover map is a height field: the space beside a wall, under an overhang's side, takes the
  roof's top, and a vertical face under a roof's edge counts as covered.
- `ground_solari.wesl` and `rock_solari.wesl` (the `--solari` path) wet everywhere, as before.
- The drips stop the moment the rain does; real eaves keep dripping for a minute or two.
- The leaves of the trees do not wet; only the grass blades do.
- Item 4, honami (the ground paling under a gust as the grass does), is not attempted.
