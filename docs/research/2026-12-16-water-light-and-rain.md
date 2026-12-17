# Water light and spring rain: caustics, river reflections, haru-same (2026-12-16)

Items 18, 24 and 17 of the night plan (`2026-12-15-night-and-next.md`): caustics under the river and the koi
pond, reflections on the river of what stands beside it, and a spring rain. This note records what we read,
what we adopted and rejected, and what we measured.

## Caustics (item 18)

### Prior art

- **GPU Gems, chapter 2** (Guardado and Sánchez-Crespo, "Rendering Water Caustics"): a backward
  approximation. For each floor point, go straight up to the surface, refract the vertical ray there by the
  surface normal, and use how close the refracted ray points to the sun as the light. The authors assume the
  sun overhead and call the result physically incorrect but convincing.
  <https://developer.nvidia.com/gpugems/gpugems/part-i-natural-effects/chapter-2-rendering-water-caustics>
- **Evan Wallace's WebGL Water** (2011): forward. A mesh of the surface is refracted onto the floor plane in
  a vertex shader, and the fragment shader writes the area ratio, old area over new area from screen-space
  derivatives, into a caustics texture that the floor samples.
  <https://github.com/evanw/webgl-water/blob/master/renderer.js>
- **Unity HDRP's water system** computes caustics from one band of its simulation (ripples by default, a
  swell band for rivers) and projects them at a "virtual plane distance"; larger waves need a farther plane
  for sharp caustics, and a short absorption distance hides them.
  <https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/water-caustics-in-the-water-system.html>
- **Our own pond research** (`docs/research/koi/optics.md`, section 1.4): a ripple of amplitude a and
  wavelength L focuses at f = n / ((n - 1) a (2 pi / L)^2); a mirror-still pond has no caustics, and the floor
  needs ripples of about 0.5 mm.

### What we built

The area ratio of Wallace's method, in closed form, gathered per pixel instead of scattered from a mesh. A
ray coming down near the vertical through a surface with slope grad h is bent sideways by (1 - 1/n) grad h
per meter of water. A patch of surface therefore lands on a bed d meters down stretched by
J = 1 + d (1 - 1/n) lap h, to first order, and the light there is 1/|J| of the light above. That needs only
the Laplacian of the surface, which we have:

- **River:** a second texture built from the same noise draws as the ripple map the water shader uses
  (`render::ripple_curvature_image`) holds the divergence of its slopes. The caustic shader moves it with the
  simulated flow on the water shader's own two-phase cycle, at the same tiling, stagger and choppiness, so the
  net on the bed follows the ripples on the surface above it. The simulated surface's own curvature (standing
  waves, the bulge over a stone) adds in from the solver's height texture.
- **Koi pond:** the divergence of its live rings (`ripple.rs`'s wave packets, evaluated as `pond.wesl` does)
  and of its faint breeze.

Then:

- Each directional light above the horizon adds its own pattern, refracted toward the vertical, through its
  own shadow map: the sun by day and the moon at night. Lanterns add none (see below). Under the
  river the shadow map is read first, so a shaded bed skips the curvature, which costs more; under the
  pond the curvature comes first, since with no ring in reach it is cheap and too slight to show, and
  then the shadow map is never read. A ring's wave packets are skipped where the pixel lies more than 4.5
  widths outside their envelope.
- The surface point is the one the refracted light came through, so the pattern shifts with the sun's
  azimuth as a real one does.
- Depth sets the sharpness: choppy riffles focus within centimeters and draw tight nets; deeper water lets
  the folds cross and blur. The pattern also fades by a factor of 4 per meter of water, for the light the
  water scatters, and fades out in the last few millimeters at the shore.
- Foam scatters the light before it can focus, so the caustics vanish under whitewater.
- The net draws 1.75 times as bright as the first-order ratio gives (`CAUSTIC_GAIN` in `caustics.rs`). The
  lane shipped 2.5, which glittered cyan in the shallows beside camera 3's rock; a sweep of 1.75 and 1.25 at
  camera 3 kept 1.75 as the brightest setting that still reads as a net of sunlight. At 1
  it barely showed at camera 3: the ripple map is read a mip or two down under the water, which keeps
  the net from shimmering but smooths away its sharpest curvature, and the map has none of the capillary
  ripples that focus most of a real stream's light. A probe of the map's full-resolution curvature gave a
  median of 12.7 per meter, which focuses at 0.32 m, so most of the river's 5 to 30 cm runs sit short
  of focus, where the contrast is mild. `RILL_CAUSTICS` scales the gain (0 turns the caustics off).
- Where there is no water (the flow texture's depth), there is nothing to add.
- A review of the first sheet found two faults at camera 3. A bright green, speckled patch lay on the step
  beside the waterfall: the solver's water level there drops by tens of centimeters from one cell to the
  next, so its Laplacian is huge and the bed under the fall drew it as a fierce focus. The caustics now fade
  out where the four level cells around the bed point, or around the surface point the light came through,
  differ by more than 2 to 6 cm, which is a fall. Just above the lip the level curves by up to 40 per
meter without stepping, and the solver's cells, read nearest, drew themselves there as blocks of light; the
solver's curvature is now held to 10 per meter, the ripples' own scale. And the net read as cyan glitter: the ripple
  map was read too sharp for the footprint, and the light took the bed's full color under the water's tint.
  The map is now read 1.5 mips further down, the focus is softened (1/sqrt(J^2 + 0.06), capped at 4 times the
  light above), and the light is tinted by the bed's albedo at 35% of its saturation, so the net is the
  sun's color, dimmed by the bed's brightness. The water's own transmission tint (the panel's Tint and
  Clarity) still greens everything seen through it, the net included.

Applied in copies of the ground and rock shaders and in a new shader for the pond's silt
(`silt_water.wesl`), all importing one module (`water_light.wesl`). When the Season control landed, its
shaders (`ground_seasons.wesl`, `rock_seasons.wesl`) became the ground's and the rocks' forward shaders, so
the copies in use are `ground_seasons_water.wesl` and `rock_seasons_water.wesl`: the season's shaders with
the water's blocks marked `WATER:`. `ground_water.wesl` and `rock_water.wesl` are the copies made before the
merge, now unused, and the module's bindings moved to 110 through 115 to clear the season's 105 through 107. The varying data
(ripple settings, the pond's rings, the rain's wetness) lives in one storage buffer that every one of these
materials binds; writing it updates the GPU buffer in place, so no material changes from frame to frame.

### Adopted and rejected

| Option | Decision | Reason |
|---|---|---|
| Closed-form area ratio from the surface's curvature | Adopted | Exact to first order, follows our own ripples and flow, no extra pass |
| Wallace's scattered mesh into a caustics texture | Rejected | An extra pass and a texture per water body, and the river is 24 m long |
| A tiled animated caustics texture scrolled by the flow | Rejected | Would not match the ripples drawn on the surface, which the brief asked for |
| GPU Gems' straight-up gather | Rejected | Assumes the sun overhead, and our sun is low most of the day |
| Lantern caustics | Rejected | The lanterns are point lights spread over the clustered lights; iterating them per bed pixel costs more than their faint, warm caustic is worth |

## River reflections (item 24)

### What Bevy 0.20.1 offers

`ScreenSpaceReflections` (`bevy_pbr-0.20.1/src/ssr/mod.rs`) requires `DepthPrepass` and `DeferredPrepass`
and runs as a pass over the deferred G-buffer: "Screen-space reflections are currently only supported with
deferred rendering." Our river is a transmissive forward material, which never writes the G-buffer, so
Bevy's SSR cannot reach it, and switching the garden to deferred would take every custom material with it.

### What we built

A screen-space march in the water shader copy (`water_water.wesl`), as the pond's refraction already does
against the depth prepass. The reflected ray leaves the rippled surface and steps from 4 cm, each step 18%
longer, out to about 40 m in 30 steps, then bisects five times onto the first surface it passes behind. The
transmission copy of the frame (the scene as it stood before the water drew) gives the color there. Where
the ray leaves the screen or finds only sky, the sky's reflection stays; hits fade out over the last 8% of
the frame toward its edges, and with rough water and foam. Fresnel for the material's F0 (0.04) weighs the
reflection against the light through the water. The ripples tilt the ray, so the reflections waver,
but only partway (70% of the way back to the surface's smooth normal up close, 92% past 12 m): at full
tilt, neighboring pixels' rays split between a bank and the sky, and the bridge's reflection broke into
red speckles in the first passes (full tilt, then 45%) instead of wavering.

A hit replaces only the environment's specular light, the sky's reflection. The water is lit a second
time with Bevy's specular occlusion at 0, which scales nothing but that term, so the light through the
water and the glints of the sun, the moon and the lanterns stay; the reflection, times Fresnel, is
added in the sky's place. The first passes lit the water with no specular at all under a hit, and at
night that put out the lanterns' sparkle on the river.

### Adopted and rejected

| Option | Decision | Reason |
|---|---|---|
| Bevy `ScreenSpaceReflections` | Rejected | Deferred pixels only; the river is forward and transmissive |
| A second mirror camera for the river | Rejected | The river is not a plane: it falls over steps and rocks |
| Our own march against the depth prepass | Adopted | The pond's refraction already proves the bindings work |

## Spring rain (item 17)

### Prior art

- **Lagarde, "Water drop 3b: Physically based wet surfaces"** (2013): porosity from roughness,
  saturate((roughness - 0.5) / 0.4); albedo times lerp(1, factor, wet) with factor = lerp(1, 0.2, porosity);
  gloss = lerp(1, gloss, lerp(1, factor, 0.5 wet)). We adopted the rule with 0.45 in place of 0.2, the
  darkening `rock.wesl` already uses below the waterline, so a stone wet by rain matches one wet by the river.
  <https://seblagarde.wordpress.com/2013/04/14/water-drop-3b-physically-based-wet-surfaces/>
- **Tatarchuk, "Artist-Directable Real-Time Rain Rendering in City Environments"** (SIGGRAPH 2006): rain as
  camera-relative streaks with motion blur, ripples on puddles, and wet materials.
- **Farnell, "Designing Sound"** (2010), the rain chapter: rain as many small impacts, a hiss far off and
  clicks near.
- **Prosperetti and Oguz** (Annual Review of Fluid Mechanics 25, 1993): a raindrop on water entrains a small
  bubble that rings at the Minnaert frequency, f = 3.26 / r kHz for r in mm, rising as it surfaces.

### What we built

- A Rain slider (0 to 1) and `--rain N`.
- Streaks: 24,000 quads in one mesh, placed and moved entirely by `rain.wesl` from their index and the clock,
  in a 24 m box round the camera that wraps in world space. Terminal speed 6.5 m/s for a 2 mm drop, a light
  breeze slanting them, motion-blur length, at least a pixel wide with opacity cut by coverage. Lit by a share
  of each directional light with a forward-scattering flash toward it.
- River rings in the water shader copy: a jittered grid of drop sites, each ringing now and then, rings
  running out at 0.24 m/s and dying within a second, carried down with the flow.
- Pond rings: each drop is a small kiss-like disturbance in `ripple.rs`, eight a second at full rain, so the
  pond's own ring physics draws them. The ring list grew from 16 to 32 events for this.
- Wet ground and stones in the shader copies, following a wetness that lags the setting (25 s to wet, 120 s
  to dry; a scripted shot holds it at the setting).
- Sound: `tools/rain.py` synthesizes a 40 s rain bed and 40 s of drops on water; `rain.rs` plays the bed
  everywhere and the drops at the pond, at the main bus, so the mute applies.
- Clouds: `clouds.rs` offers no public setter, so they stay fair; `Settings::rain` is the value a cloud
  setter would read.
- Winter: the Season control's snowfall (`snowfall.rs`) and the rain never fall together. In winter the
  Rain slider rests (`rain::falling` reads 0), so no streaks, rings, wetting or rain sound; the slider keeps
  its value and the rain returns with spring or autumn.

## Measurements

GPU time per pass, from `--bench 4 --passes`, the median of 2 to 4 runs per build, alternating the build
before this work (`old`) with this one. Other lanes held the GPU between runs, and Satisfactory held 10 GB of
it throughout, so whole-frame times (30 to 160 ms) measure the queue, not the garden; the pass times held
steady to about 0.05 ms between runs of one build.

| Camera, pass | Old (ms) | New (ms) | Change and cause |
|---|---|---|---|
| 3, opaque | 0.63 | 0.91 | +0.27: the caustics on the bed and stones |
| 3, transmissive | 0.51 | 1.26 | +0.75: the reflection march (about 0.5) and the water lit a second time to keep its glints (about 0.26) |
| 3 in full rain, transparent | 0.02 | 0.03 | The streaks, 24,000 quads (48,000 triangles), cost almost nothing |
| 6 (koi pond), opaque | 2.95 | 3.05 to 3.32 | Under 0.1 to 0.4; with the caustics off (`RILL_CAUSTICS=0`), 3.00 |
| 6, transmissive | 0.40 | 0.52 | +0.12: the march, on a pond that mostly reflects the sky |

At the pond the curvature-first order pays off: a still pond skips the shadow map, and before that change
the pond's caustics cost about 0.5 ms with nothing to show. The rain adds 48,000 triangles in one draw;
the caustics and the reflections add none.

## Weak points

- The moon's caustics are in the code, but no shot showed them: the moon rides low, and at camera 3 the
  bank shades the bed. A still pond shows no caustics at all, which is right but makes them invisible at
  camera 6 and the pond view until a koi or a drop rings the water.
- The lanterns cast no caustics (rejected above).
- Just above camera 3's waterfall a green, moss-colored patch lies under a few centimeters of water; it was
  there before this work, and it now carries a soft, mottled light where it used to carry bright cyan specks.
- At night the reflections of the red bridge break into speckles where the ripples are strongest, and a
  reflection near the frame's edge fades to the sky's reflection.
- The rain is a sunshower: the clouds stay fair until `clouds.rs` gains a setter. Streaks fall under roofs
  and the bridge, and the grass and the raked gravel do not wet. Polished stone barely changes when wet,
  which is Lagarde's rule but reads as no change.
- The pond's rain is a sprinkle: eight drops a second at full rain, capped by the 32 ring events the pond
  shader holds.
- The water still writes no motion vectors, so it softens under TAA as before. The reflection march reads
  the depth prepass, which the transmissive water is not in.
