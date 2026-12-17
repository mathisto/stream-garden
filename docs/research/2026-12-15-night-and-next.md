# Night, moonlight and what to build next (2026-12-15)

The owner asked for a moonlit night with crisp moonlight, better volumetric clouds, crepuscular rays, and a ranked list
of the 25 additions that would do most for the garden. Three web sweeps gathered the sources: night rendering, clouds and
light shafts, and Bevy features with weather and water. Their raw notes are in `.scratch/research/next/`. We checked the
claims that decide the plan against the Bevy 0.20.1 source in the cargo registry.

## What the garden already has

- **Sky and air:** Bevy's raymarched atmosphere with one sun, distance haze, and a Dusk slider that runs from late
  afternoon past sunset into the blue hour (`time_of_day` in `src/main.rs`). Exposure is set by hand (ev100 13 down to
  10.8).
- **Moon:** an additive billboard disc 6 degrees up, upstream, fading in with Dusk (`src/moon.rs`). It lights nothing.
- **Clouds:** a slab of cumulus raymarched from a disc in the transparent pass, after Schneider's Horizon Zero Dawn
  method (`src/clouds.rs`). They stop 9 degrees above the horizon, and the cloud shadows on the ground are a tiled
  pattern that does not match the clouds overhead.
- **Light shafts:** the sun is a `VolumetricLight`, but Bevy's volumetric fog only exists inside fog volumes, and ours
  are the low river mist (`src/mist.rs`). Shafts appear where the sun crosses that mist and nowhere else.
- **Night life:** fireflies, candle-lit lanterns, and frog choruses that come in with Dusk.
- **Wind:** each system sways on its own (sakura, grass, pine pads, chimes). The shrubs do not move.
- **Water:** the pond reflects through a mirror camera with no sky (`src/reflect.rs`), so the billboard moon never
  appears in it.

## What Bevy 0.20.1 gives us (read in the source)

- **The atmosphere scatters every directional light.** The sky's scattering loops over all directional lights
  (`bevy_pbr-0.20.1/src/atmosphere/functions.wesl`, lines 200, 232 and 475), and `SunDisk` is a per-light component.
  A moon added as a second `DirectionalLight` with a `SunDisk` 0.52 degrees across lights the night sky through the same
  physics as the day, draws its own disc, and casts shadows like any directional light. The night sweep could not
  confirm this from docs; the source settles it.
- **The atmosphere never reads shadow maps.** Its only occlusion test is the planet's ground
  (`ray_intersects_ground`). Shafts in open air need a fog volume, not a sky setting.
- **Volumetric fog needs a volume.** `VolumetricFog` on the camera draws nothing outside a `FogVolume`. A low-density
  volume over the whole garden would give shafts through the trees and the pavilion. Its cost grows with the screen area
  it covers, so it must be measured.
- **Present but unused:** TAA, DLSS (super resolution and ray reconstruction), screen-space reflections, auto exposure,
  depth of field and motion blur.
- **Solari's limits.** Solari lights only with directional lights and emissive meshes
  (`bevy_solari-0.20.1/src/scene/bindings.wesl`: `LIGHT_SOURCE_KIND_EMISSIVE_MESH`, `LIGHT_SOURCE_KIND_DIRECTIONAL`),
  and it requires the deferred prepass, which every custom material here (water, gravel, koi, clouds) would need to
  support.

## The night we recommend

A full moon gives 0.05 to 0.3 lux at the ground, about a millionth of noon sunlight (Bevy's `DirectionalLight` docs;
Unity HDRP's physical light units). Its disc spans half a degree, as the sun's does, so its shadows are as sharp as the
sun's, and that sharpness reads as crisp moonlight. Moonlight has nearly the sun's color with slight reddening; the blue
of a moonlit night comes from the eye. At these levels the rods take over: colors fade, blues hold on longer than reds,
and fine detail softens. Sucker Punch modeled this in Ghost of Tsushima as a shift in opponent color space, with one
strength control (Patry, SIGGRAPH 2021), building on Kirk and O'Brien's perceptual tone mapping for low light (2011).

So the night is a physical moon light, exposure that follows the light, and a perceptual grade that turns the eye's
night vision into the picture. The lanterns and fireflies stay the only warm light, which gives the scene its contrast.

Japanese gardens were built for this. Ginkakuji's raked sand cone, the kōgetsudai, sits in front of a pavilion whose
upper floor was used for moon viewing, and Katsura Villa's Ko-shoin has a moon-viewing veranda over its pond. The moon
in the pond, seen from a viewing spot, is the subject of the tradition.

## The ranked 25

Ranked by what each adds to this garden for its cost, with the owner's night request weighted first. Effort is S (one
focused change), M (a new system or shader) or L (several systems, or new content in Blender).

| # | Addition | Why it matters here | Effort |
|---|---|---|---|
| 1 | **The moon as a real light.** A second `DirectionalLight` with a `SunDisk`, and a Night range on the slider past the blue hour. The sun's light goes to zero below the horizon and its shadows hand over to the moon's. | The whole night rests on it. The atmosphere then draws a moonlit sky and the disc, and the garden gets sharp moon shadows. | S to M |
| 2 | **Exposure that follows the light.** Drive ev100 from the sun and moon illuminance, or Bevy's `AutoExposure` clamped to a night range, in place of the hand-set curve. | The garden reads as night, not as a dim day, and the lanterns glow against it. | S |
| 3 | **A night-vision grade.** Patry's opponent-space shift toward blue, loss of saturation and slight softening, scaled by scene brightness so day is untouched. | Turns physically dim into night as people see it. | M |
| 4 | **Stars and the Milky Way.** A catalog star list drawn as points with magnitude-based brightness, dimming near the horizon, plus a faint Milky Way and airglow under the atmosphere. The moonlit sky will drown the faint stars by itself. | An empty black sky is the most obvious tell of a game night. | M |
| 5 | **The moon in the pond.** Add the moon disc to the pond's reflection, which has no sky today, and check the lanterns' reflections. | Moon viewing in a pond is the point of the Japanese night garden. | S to M |
| 6 | **Light shafts across the whole garden.** A large, thin fog volume over the garden so the existing `VolumetricLight` makes shafts through the sakura, pine and pavilion at golden hour, and through mist under the moon. | Crepuscular rays where people look for them, between the trees, using Bevy's own path. Needs a cost measurement. | M |
| 7 | **Clouds lit by the moon.** The cloud shader lights with every directional light, not only the sun, and adds Schneider's powder term for darker edges facing the light. | Silver-edged clouds crossing the moon are the classic moonlit sky. | S |
| 8 | **Cloud shadows that match the clouds.** Bake the shadow texture from the clouds' own weather map, as Unreal's cloud shadow map does, in place of the unrelated tiled pattern. | Fixes the clearest mismatch in the sky, and the shafts in item 6 then line up with the clouds. | M |
| 9 | **Clouds down to the horizon and a high layer.** Carry the clouds past the 9-degree edge and add a thin cirrus or altostratus layer as a 2D shell above the cumulus. | Removes the visible edge, and a thin high layer under a full moon gives a halo. | M |
| 10 | **Yozakura: the cherry trees lit at night.** Warm uplights under the sakura, as at Kyoto's spring night light-ups. | A real Japanese spring night sight, and it fits the trees we already have. | S |
| 11 | **Moon halo and corona.** A 22-degree ring and a soft colored glow when thin cloud crosses the moon, from the same layer as item 9. | Small, cheap, and true to a hazy spring night. | S |
| 12 | **A better moon disc.** Phase from the sun and moon positions, darkening toward the rim, earthshine on the dark side, and a real albedo map (NASA's CGI Moon Kit, terms to check). | Close views of the moon look painted today. | S to M |
| 13 | **The night soundscape.** Bell crickets (suzumushi), an owl far off, frogs already there, and a mixer that moves the layers with the time of day. | Sound sells night as much as light does, and the audio system is ready for it. | S |
| 14 | **TAA or DLSS.** Temporal anti-aliasing, or DLSS on the RTX card, in place of SMAA. Custom shaders with moving vertices (koi, petals, sway) need motion vectors first. | Stops the shrub and grass shimmer, and lets the fog, clouds and SSAO use jittered sampling, which cuts their cost or noise. It enables items 6 and 18. | M |
| 15 | **A moon-viewing corner.** A kōgetsudai sand cone in the dry garden, susuki grass, and a viewing spot (a camera preset) placed so the moon rises over the pond. | Gives the night a subject and a place to stand. | M |
| 16 | **One wind field with gusts that travel.** A single gust field moving across the garden drives grass, sakura, bamboo, pine, shrubs, petals and chimes, as in Ghost of Tsushima's wind (GDC 2021). The shrubs start swaying. | You see wind as a front moving over the lawn and into the trees. Today each plant sways on its own. | M to L |
| 17 | **Spring rain.** Raindrops as ripple impulses into the existing water simulation, wet darkening and shine on stones and wood (Lagarde), rain streaks, and a rain sound bed. | The strongest mood change after night, and the water simulation does half the work. | L |
| 18 | **Caustics.** Light patterns on the pond floor and the river shallows, projected from the water surface's own normals. | Sunlit water over stones looks alive with them. | M |
| 19 | **Dawn and morning mist.** Extend the slider into a full day cycle, with a dawn that brings the mist up low and dew on the grass. | A second beautiful light besides dusk, from systems we already have. | S to M |
| 20 | **Temporal reprojection for the clouds.** March a fraction of the pixels each frame and reuse the rest. | Sharper clouds for the same cost, or the same clouds for less. | M |
| 21 | **Snow.** Snow on upward faces of the yukimi lantern, the roofs and the stones, falling flakes, a quiet audio bed. | The snow-viewing lantern was built to be seen in snow. | L |
| 22 | **Autumn.** Momiji reds on the maples, fallen leaves on the gravel and the water. | A full second look for the garden. | L |
| 23 | **A photo mode with depth of field.** Bevy's bokeh depth of field, a free camera and a hidden interface. | Good for sharing shots of everything above. | S |
| 24 | **Reflections on the river.** Bevy's screen-space reflections on the river, which has no mirror camera, for lanterns and the moon on moving water. | The river is dark at night without them. | M |
| 25 | **A Solari experiment.** Ray-traced global illumination behind a flag, lighting only from the sun, the moon and emissive candle meshes. | The most photographic light Bevy offers, but our custom materials need the deferred prepass first. A spike, not a plan. | L |

## Status after the overnight build (2026-12-16)

All 25 have code in the live tree. Three of them land differently from what the table asks:

- **6, light shafts:** done. Bevy 0.20.1 sorts directional lights so a shadowless one reaches the
  fog first, and the fog's light loop stops there, so neither the sun nor the moon had ever lit
  the haze. `mist::keep_shafts_lit` hides the shadowless light, and ten grove boxes add the haze
  the beams need. Shafts are strong from Dusk 0.9 and faint at 0.6. Note:
  `2026-12-16-light-shafts.md`.
- **14, TAA or DLSS:** SMAA stays the default, by a narrow margin. Under TAA the river is now
  reactive (TAA shows each new frame of the water whole) and keeps 158% and 217% of SMAA's
  sharpness at cameras 1 and 3, against 25% and 32% before, but TAA's sharpening (CAS 0.6) makes
  it crawl 8% to 10% more than under SMAA, 21% more in mist. Lowering CAS fixes the river and
  softens the sakura. The river is now drawn without the jitter under TAA: at CAS 0.6 it crawls
  97% of SMAA's at camera 3 and 102% to 108% at camera 1, but mist still crawls 21% more and the
  sakura matches SMAA's half-size detail only near CAS 0.9 (`2026-12-16-margin.md`). A copy of
  Bevy's CAS pass now reads the river's reactive motion vector as a mask and sharpens the river at
  0.3 and the rest at 0.9, for 0.01 ms more than Bevy's pass: the river meets SMAA's flicker (101%
  on the mean of three runs at camera 1, 92% at camera 3) at 125% and 166% of its sharpness, and
  the sakura keeps 109% of SMAA's half-size detail. SMAA stays, because mist on the river still
  flickers 14% to 16% more than under SMAA (bar 5%); neither sharpening (3 points) nor the fog's
  march jitter (none) explains it (`2026-12-16-rcas.md`). The sharpening after DLAA is now 0.6:
  the sakura under DLAA matches SMAA's at half size with 44% less flicker. DLSS is a cargo feature (`--features dlss`, then `--aa dlaa`). Notes:
  `2026-12-16-aa-tuning.md`, `2026-12-16-taa-fair.md`, `2026-12-16-river-taa.md`,
  `2026-12-16-dlss.md`.
- **20, cloud reprojection:** reprojection rejected; the clouds met the cost target another way. A
  second camera re-renders the shadow cascades and the atmosphere, and a render-graph node was too
  large for the round. Instead the march takes a third fewer texture reads, longer steps past 5 km
  in fair weather and 96 steps in place of 128: the clouds cost 0.81 ms at midday and 1.0 ms at
  Dusk 0.85, against a 1 ms target, with no margin at dusk. Notes: `2026-12-16-clouds-polish.md`,
  `2026-12-16-cost.md`.

The night itself changed after the owner's review ("the moon is a blown-out orb, the candle is
blown out"). `src/highlight.rs` gives every art-directed light a ceiling in stops over middle
gray, and the moon now shows its maria through thin cloud. The vocabulary for asking for this is
in `2026-12-16-highlights.md`.

The shafts' price is the fog pass. At camera 4 by day it was 0.77 ms before them and 5.08 ms
after, for no visible change, because the sun then marched through every fog box. Two fixes bring
the day back to 1.7 ms: the sun lights the fog only from Dusk 0.3 or at night
(`mist::sun_lights_fog`), and the ten grove boxes leave the pass while their haze is zero
(`mist::park_groves`; Bevy marches every `FogVolume`, whatever its density). In the golden hour
the pass cost 6.2 ms at camera 4. The ten grove boxes stood one behind another along the line of
sight, and Bevy marches every step in every box, so they now share one fog box, and the march
takes 32 steps in place of 40: 3.1 ms at camera 4, Dusk 0.6 (`2026-12-16-cost.md`). These are
single runs with Satisfactory holding the GPU, and fog timings swing by about a third.

## Adopted and rejected

| Option | Decision | Reason |
|---|---|---|
| Moon as a second `DirectionalLight` with `SunDisk` | Adopted | Bevy 0.20.1's atmosphere loops over all directional lights, so the moonlit sky comes from the same physics as the day |
| Moon light at its physical 0.1 to 0.3 lux, with exposure to match | Adopted | Lets the lanterns and fireflies keep their physical brightness against it. A brighter "game moon" would wash them out |
| A cool blue tint on the moon light itself | Rejected | Moonlight is nearly sunlight in color. The blue belongs in the night-vision grade, which also shifts the sky and shade consistently |
| `bevy_atmosphere` and other night-sky crates | Rejected | The newest found targets Bevy 0.15 |
| Screen-space radial blur for god rays (Mitchell, GPU Gems 3) | Kept as a fallback | Cheap, but it only works with the light source on screen. The fog volume gives shafts from any angle |
| Epipolar sampling for canopy shafts | Deferred | The right answer for sharp shafts at leaf scale, but much more work than a fog volume, which we try first |
| Hipparcos star data | Rejected | CC BY-NC. We need a catalog with clear terms, such as the Yale Bright Star Catalog or the HYG database, checked before use |
| Solari as the lighting path | Deferred to item 25 | No point lights, and it needs the deferred prepass across our custom materials |

## Risks

- **Frame time.** The garden runs at 18 to 36 ms, limited by the CPU and the water simulation. Items 6, 14 and 17 add GPU
  work; each needs a `--bench --passes` reading before and after.
- **Two shadow casters.** A sun and a moon both casting cascaded shadows doubles the shadow passes. Only one is above
  the horizon at a time in this scene, so the one below can switch its shadows off.
- **The mirror camera.** It has no atmosphere (adding one broke the main camera's frames on 2026-12-13), so item 5 has
  to draw the moon into the reflection another way.

## Sources

- Bevy 0.20.1 source: `bevy_pbr/src/atmosphere/functions.wesl`, `bevy_light/src/directional_light.rs` (`SunDisk`),
  `bevy_light/src/volumetric.rs`, `bevy_solari/src/scene/bindings.wesl`.
- Bevy `DirectionalLight` docs, illuminance table: <https://docs.rs/bevy_light/latest/bevy_light/struct.DirectionalLight.html>
- Unity HDRP physical light units: <https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/Physical-Light-Units.html>
- Patry, "Real-Time Samurai Cinema," SIGGRAPH 2021 Advances: <https://advances.realtimerendering.com/s2021/jpatry_advances2021/index.html>
- Kirk and O'Brien, "Perceptually Based Tone Mapping for Low-Light Conditions," ACM TOG 30(4), 2011:
  <https://doi.org/10.1145/2010324.1964937>
- Jensen et al., "A Physically-Based Night Sky Model," SIGGRAPH 2001: <https://cseweb.ucsd.edu/~henrik/papers/nightsky/>
- Krisciunas and Schaefer, "A Model of the Brightness of Moonlight," PASP 103, 1991 (abstract only).
- Schneider, "The Real-time Volumetric Cloudscapes of Horizon Zero Dawn," SIGGRAPH 2015:
  <http://advances.realtimerendering.com/s2015/The%20Real-time%20Volumetric%20Cloudscapes%20of%20Horizon%20-%20Zero%20Dawn%20-%20ARTR.pdf>
- Unreal Engine volumetric clouds and cloud shadows: <https://dev.epicgames.com/documentation/unreal-engine/volumetric-cloud-component-in-unreal-engine>
- Toft et al., temporal reprojection of clouds, 2016: <https://arxiv.org/abs/1609.05344>
- Mitchell, "Volumetric Light Scattering as a Post-Process," GPU Gems 3, chapter 13:
  <https://developer.nvidia.com/gpugems/GPUGems3/gpugems3_ch13.html>
- Rockenbeck, "Blowing from the West: Simulating Wind in Ghost of Tsushima," GDC 2021:
  <https://gdcvault.com/play/1027350/Blowing-from-the-West-Simulating>
- Tatarchuk, "Artist-Directable Real-Time Rain Rendering in City Environments," SIGGRAPH 2006:
  <https://advances.realtimerendering.com/s2006/Chapter3-Artist-Directable_Real-Time_Rain_Rendering_in_City_Environments.pdf>
- Ray Tracing Gems II, chapter 30, real-time ray-traced caustics:
  <https://developer.download.nvidia.com/ray-tracing-gems/rtg2-chapter30-preprint.pdf>
- Ginkakuji and its moon-viewing sand cone: <https://www.worldhistory.org/Ginkakuji/>
- Katsura Villa's moon-viewing veranda: <https://en.japantravel.com/kyoto/kyoto-katsura-imperial-villa/13027>

The sweeps could not read several primary PDFs (Nubis, Hillaire 2016, Krisciunas and Schaefer, Bauer 2019); their
notes mark which claims rest on abstracts or excerpts. None of the ranking depends on those alone.
