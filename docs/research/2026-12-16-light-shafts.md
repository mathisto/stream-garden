# Light shafts (2026-12-16)

Item 6 of the ranked plan in `2026-12-15-night-and-next.md`: beams of low sun between the bamboo culms and through
the sakura crowns. The garden has a haze for them (`mist.rs`, `Air`) and the sun carries `VolumetricLight`, yet no
beam has shown in any shot. The temporal anti-aliasing lane ruled out the march's step count and jitter
(`2026-12-16-taa.md`). This note tests the remaining suspects, finds the cause in Bevy's light order, and
checks the fix by day, at the golden hour, at sunset and under the moon.

## The cause: the fog never saw the sun

Bevy 0.20.1 sorts the directional lights before the fog pass with
`sort_by_cached_key(|light| (light.volumetric, light.shadow_maps_enabled, entity))`
(`bevy_pbr-0.20.1/src/render/light.rs`, line 1288). That sort is ascending, so lights that are volumetric and
shadowed come last, though the comment above it says they come first. Each light gets the volumetric flag only if
it is volumetric and shadowed, and the fog's march stops at the first light without the flag
(`volumetric_fog.wesl`: "the first time we come to a non-volumetric light, we know we've seen them all").

Since the moon became a second `DirectionalLight` (2026-12-16 01:30), it carries `VolumetricLight` with its shadow
maps off until Dusk 1. Through the evening it sorts ahead of the sun, the march stops at it, and the sun never
lights any fog volume: the haze and the river mist only dim what lies behind them. At night the sun, its shadows
off from Night 0.02, sorts ahead of the moon and does the same to it. This matches every symptom on record: the
moon note's gray veil at 0.03 per meter, the smooth haze the TAA lane saw at every step count and jitter, and
the darkening in our tests below, where haze at 20 times its density turned the sky behind it slate.

The fix (`mist::keep_shafts_lit`) hides a directional light that casts no shadows while the other one casts them:
the moon until its own shadows come on, and the sun past Night 0.8, when it is far below the horizon. Hidden
lights are not extracted, so the fog sees only lights it can march. The moon's shadows used to wait for Dusk 1;
they now start at Dusk 0.85 (`moon::hang_moon`), when the sun is under 3 degrees and the moon's light begins to
show on the faces turned to it. Hidden until then, the moon costs nothing visible: earlier the sun drowns it. The
alternatives were to give the moon shadow maps all evening, a second set of four cascades from Dusk 0, or to
patch Bevy, which the lane rules exclude.

Between Night 0.02 and 0.8 the moon still does not light the haze. We weighed hiding the sun sooner. Below the
horizon it still lights the sky: `time_of_day` sets it to `RAW_SUNLIGHT` times the twilight table's fall, about
2,250 lux at Night 0.3 (6 degrees down), 69 at Night 0.5 and 1.9 at Night 0.8, against the moon's 48 at most
(`MOON_LUX` times `MOON_GAIN`, less earlier in the night). Hidden from Night 0.05, the blue hour would lose most of
its sky light; at Night 0.8 the sun is 4% of the moon. Keeping the sun's shadows on through the stretch instead
would cost its four cascades for no light on the ground, so we kept Night 0.8.


## Prior art

- **Bevy 0.20.1's volumetric fog** (`bevy_pbr-0.20.1/src/volumetric_fog/volumetric_fog.wesl`, and the
  [`FogVolume` docs](https://docs.rs/bevy/latest/bevy/light/struct.FogVolume.html)): a full-resolution ray march
  through each fog box, one hardware shadow-map tap per step per volumetric directional light, Henyey-Greenstein
  phase. The docs tie shafts to `scattering_asymmetry` only: higher values make shafts stronger looking toward
  the light.
- **Unreal's volumetric fog** ([docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/volumetric-fog-in-unreal-engine)):
  for visible shafts, keep the global density low, raise the light's volumetric scattering intensity, set the
  scattering distribution near 0.9, or add density only where the shafts should be. We adopted the last two as
  the plan: forward scattering of 0.8 and local haze in and below the crowns.
- **Wronski's froxel fog** ([SIGGRAPH 2014](https://www.advances.realtimerendering.com/s2014/wronski/bwronski_volumetric_fog_siggraph2014.pdf))
  and its descendants in [The Last of Us Part II](https://history.siggraph.org/learning/volumetric-effects-of-the-last-of-us-part-two-by-kovalovs)
  and [Godot 4](https://godotengine.org/article/fog-volumes-arrive-in-godot-4): a camera-aligned voxel grid lit
  once per voxel, with temporal reprojection. Rejected for now: Bevy has no froxel path, and the march is not
  the bottleneck.
- **Ghost of Yotei** ([PlayStation blog](https://blog.playstation.com/?p=411201)): crepuscular rays come from a
  light-space shadow map read in the fog, and artists place "god ray targets" where shafts should appear, which
  is local density by another name.
- **Rockstar's RDR2 atmosphere** ([SIGGRAPH 2019 course](https://advances.realtimerendering.com/s2019/index.htm)):
  froxels near the camera and rays far off, both reading the shadow map. Same family as the above.

## What the haze is at the golden hour

The research notes quote 0.024 per meter. At the golden-hour shots that is not what renders. The ramp
`smoothstep(0.3, 0.9, dusk)` is only half in at Dusk 0.6, the Mist slider's default 0.5 scales the haze by 0.65,
and the density texture is 0.75 or less near the ground and falls with height. At Dusk 0.6 the haze is about
0.005 to 0.009 per meter where people stand.

## The haze box missed the bamboo

A layout probe (a throwaway test, since removed) printed every tree and the ground along the view.
The haze box ran 10 m past the river's strip (z 0 to 8), so z -10 to 18, with its density fading over the outer
quarter of each side. The bamboo stands at the garden's flanks stand at z 15 to 16 and z -3 to -7: inside the
fade, where the haze was a quarter as thick or less. We widened the box to span every tree, z -17 to 26, then
put it back: the grove boxes give the stands their own haze, and the wider box only added haze over the far meadow.

## The reference view sits in the pond rim's shadow

At `--view 5.75,4.60,7.60,9.50,5.40,13.52 --dusk 0.6` the eye is 0.5 m above the ground (4.08 m), and 2 m
toward the sun the ground rises to 5.00 m, above the sun's ray (4.84 m at 7.3 degrees). The camera and the air
in front of it are in the rim's shadow, so that view cannot show beams near the eye whatever the haze does. We
used a second view for the tests: from the near bank looking up the sun's heading into the bamboo stand at
x 21, z 10.5, `--view 16.6,4.0,3.0,21.4,4.9,10.5`, which puts the sun behind the stand at the middle of the
frame.

## Tests at the second view (Dusk 0.6)

| Shot | Change | Result |
|---|---|---|
| `b_v2_gold06` | Live build | The air in front of the stand shows neither haze nor beams |
| `n1_v2_gold06` | Grove haze, 0.05 per meter at full golden hour, forward scattering 0.8 | Same as live |
| `n2_v2_grove20x` | Grove haze at 20 times | The stand and the sky behind the box go dark: only extinction, no glow |
| `n3_v2_sunward` | Grove haze on the stand's sunward side only, garden haze at 4 times | Haze in plainly sunlit air renders as a dark gray blotch; the garden haze darkens the meadow and sky |

The third run read at first as the stand's shadow at work: the grove box sits downsun of the stand, and at a 7
degree sun the light crosses 2 to 3 m of crowns and culms. The fourth run put haze only where the sun plainly
reaches, and it rendered dark too, which pointed away from shadows and toward the light list.

## With the fix

| Shot | Change | Result |
|---|---|---|
| `f1_v2_gold06` | Light-order fix, grove haze on | Golden shafts fan out from the sun behind the stand's crown, between the culms and leaves |
| `f5_v2_gold06_nogrove` | Light-order fix, grove haze off | A faint warm glow behind the crown and no beams |

The fix alone is not enough: at Dusk 0.6 the garden haze is too thin for beams, and thickening it past 0.03 per
meter would dim it (see below). The grove haze supplies the density where the shafts fall, at 0.05 per meter at
the full golden hour, without graying the open meadow.

### Checks with the final build

Each pair is a live build against this lane's, 400 frames, logs free of shader errors. The view 2 pairs use the
12:08 live build (with the DLSS and river merges); the cam 4 pairs use the 12:42 one (with the rain and highlights
merges and the moon at 760 m), each against the lane synced to it. Mean luma is over the frame below the overlay,
0 to 255.

| View | Live | Lane | What changed |
|---|---|---|---|
| View 2, Dusk 0.6 | 95.2 | 92.9 | Shafts fan out from the sun behind the bamboo crown; the rest matches |
| Cam 4, Dusk 0 | 91.5 | 91.8 | Nothing visible: the sunlit river mist and haze neither glow nor gray the afternoon |
| Cam 1, Dusk 0 (earlier pair, before the log rule) | 67.8 | 68.0 | Nothing visible |
| View 2, Dusk 0.95 | 84.0 | 87.0 | Strong orange shafts fan out behind the bamboo; the meadow and sakura keep their light |
| Cam 4, Night 1 | 24.9 | 29.5 | The moonlit garden haze lays a soft silver glow over the middle distance and softens the lantern-lit sakura (contrast 56.6 to 51.7); the darkest areas barely lift (13.9 to 14.7); no distinct beams |

Two earlier versions failed these checks. With the moon hidden until Dusk 1, the sunset darkened to 77.7: the
moon stands behind this camera and lights the sakura and meadow from the front, while the sun on the horizon lights
them from behind. Fading the grove haze out over Dusk 0.8 to 0.9 made it worse (75.9), which ruled the haze out;
turning the moon's shadows on at Dusk 0.85 brought the light back. With grove haze at night as well (0.02 per
meter), cam 4 lifted to 42.4 under a gray veil with no beams, so the groves now take only the golden hour and the
garden haze alone takes the moon.

### Cost

View 2 at Dusk 0.6, live and lane builds alternating, three runs each, 400 frames, GPU timings from the
diagnostics overlay. Other lanes shared the GPU, so the frame times are noisy; the pass times are steadier.

| Median | Live | Lane |
|---|---|---|
| Frame | 22.0 ms | 20.4 ms |
| `volumetric_lighting` | 0.78 ms | 2.61 ms |
| `per_view_shadow_pass` | 0.82 ms | 0.86 ms |

The fog pass costs 1.8 ms more: the sun now lights every step of the march, and the ten grove boxes add their
own. The frame time does not show it under the shared load. Between Dusk 0.85 and 1 the moon's cascades add a
second shadow pass, which we did not measure.

### Cost by day, fixed at merge

The lane benched only the golden hour. At merge, camera 4 by day showed the fog pass at 5.08 ms,
against 0.77 ms before the fix, with no visible change in the frame. Two changes in `mist.rs`
bring it to 1.7 ms. `sun_lights_fog` gives the sun its `VolumetricLight` only from Dusk 0.3 or at
night; without it the fog loop stops at the sun, as it did before. `park_groves` moves each grove
box's `FogVolume` into a `Parked` component while the grove haze is zero, because Bevy extracts
and marches every `FogVolume` whatever its density or visibility. At Dusk 0.6 the pass costs
6.2 ms at camera 4. Two runs each, with Satisfactory on the GPU. The cost pass (`2026-12-16-cost.md`)
found the ten grove boxes held 4.1 ms of it, baked them into one box and cut the fog to 32 steps: 3.1 ms in
one bench, about 3.7 ms by the probe's paired rounds.

## Bevy quirks found in the source

- **Light reaching each sample is dimmed by the whole box.** The march multiplies each step's light by
  `exp(-density * bounding_radius * extinction)`, where `bounding_radius` is half the box's diagonal, about 33 m for
  the garden haze. In-scatter per meter is then proportional to `density * exp(-33 * density)`, which peaks at
  0.03 per meter and falls beyond it. Thickening the garden haze past that makes it dimmer and grayer, which is
  what the moon note saw at 0.03. Small local boxes have a small radius and do not suffer it.
- **A sample outside every cascade counts as dark.** The surface shader treats a point outside the shadow map as
  lit; the fog shader (`local_light_attenuation = f32(light_local.w != 0.0)`) treats it as unlit. Air beyond the
  last cascade (150 m) never scatters.
- **One hardware tap per step.** No PCF kernel, so shaft edges are as hard as the cascade's texel, 1.5 cm in the
  second cascade at this distance. The cascade is not what blurs the shafts away.

## State of the code

`src/mist.rs`: the grove haze (`Grove`, `spawn_groves`; since the cost pass one box, `grove_layer`; ten stands, each running from
2.5 m sunward of its trees to 9 m downsun, `GROVE_DUSK` 0.05 per meter at its thickest, faded out over Dusk 0.9
to 1), and `keep_shafts_lit`. `src/main.rs`: `keep_shafts_lit` runs beside `mist::drift`. `src/moon.rs`: the
moon's shadows come on at Dusk 0.85 instead of 1.
