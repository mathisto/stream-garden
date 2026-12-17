# A better sky and real volumetric clouds (2026-12-14)

The owner finds the sky and clouds flat and wants a better skybox and genuine volumetric clouds. This note records
what exists, what the literature gives, and the plan we recommend. Research only: no Rust or shader was changed.
Facts marked VERIFIED were read in the installed Bevy 0.20.1 source or on the cited page today; ESTIMATE means we
derived it and have not measured it.

## Summary of the recommendation

**Build our own Nubis-style cloud pass on Bevy's atmosphere.** No maintained crate gives us what we need, but one
crate and one unmerged Bevy branch are good prior art to read.

1. **Technique.** A raymarched cloud layer in the Horizon Zero Dawn / Frostbite family: a tileable 2D weather map
   (coverage, cloud type) plus a 128^3 Perlin-Worley base noise and a 32^3 Worley detail noise, height gradients,
   Beer's law, a two-lobe Henyey-Greenstein phase, and Wrenninge's multiple-scattering octaves (two or three).
   Marched at one quarter of the screen size per axis, one pixel in sixteen per frame (a 4x4 pattern), reprojected by
   view direction, and resolved to full size only where the depth buffer shows sky.
2. **Layers.** Fair-weather cumulus (humilis, some mediocris), bases near 1.4 km, tops near 2.2 km, 25 to 40 percent
   cover. A thin 2D altocumulus layer near 4 km. A 2D cirrus layer near 8.5 km. The two upper layers cost almost
   nothing and fix most of the flat look at the top of the frame.
3. **Integration.** A custom system in Bevy 0.20's `Core3d` schedule (there is no `ViewNode` or render graph any
   more), ordered after `main_transparent_pass_3d` and before `Core3dSystems::EarlyPostProcess`, so it runs in HDR
   before tonemapping. It reuses the atmosphere's own bind group (`AtmosphereBindGroups.render_sky`) and shader
   functions for sun color, ambient light and aerial perspective, so clouds redden at dusk with no extra work.
4. **Cloud shadows.** Keep the `DirectionalLightTexture` cookie, but crop it each frame from the same weather map
   the sky uses, so the shadows on the garden match the clouds overhead.
5. **Cost.** ESTIMATE 0.4 to 0.7 ms at 2560x1440 for the Schneider-style 1/4-per-axis, 1/16-per-frame setup, and 1 to
   1.5 ms if we march at 1/2 per axis with a 2x2 pattern. Both fit the 1.5 to 2 ms budget. We must measure with
   `--bench --passes` on an idle GPU before believing it.
6. **The sky itself.** Before clouds, three cheap changes are worth an A/B: the tonemapper (Khronos PBR Neutral has
   no toe or shoulder, which flattens a sky gradient), the sun's aureole (aerosol load), and the spring_aerosols
   concession at dusk. Details in the sky section.

## 1. Prior art in Bevy

**Bevy itself has no clouds.** Bevy 0.20 (released 2026-10-08) has `Atmosphere` and `ScatteringMedium` but no cloud
type. The tracking issue is [bevyengine/bevy#17895 "Support Volumetric Clouds"](https://github.com/bevyengine/bevy/issues/17895)
(open, labels S-Needs-Design and D-Complex, last activity 2026-01-09). The maintainers' direction there is a unified
volumetrics API (volume primitives, one renderer for `FogVolume` and `Atmosphere`) before any cloud-specific types.
The [0.20 release notes](https://bevy.org/news/bevy-0-20/) mention nothing on clouds or fog volumes.

**`bevy-volumetric-clouds` (evroon).** [Repo](https://github.com/evroon/bevy-volumetric-clouds),
[crate](https://crates.io/crates/bevy-volumetric-clouds), MIT, 60 stars.
- Versions: 0.1.0 (2025-11-22) to 0.2.0 (2026-01-19) on crates.io. The README maps Bevy 0.18 to 0.2.x. Master's
  `Cargo.toml` says version 0.2.0 with `bevy = 0.20.1`, and the last commit (2026-11-16) is "Fix CI for Bevy 0.20.1
  upgrade (#40)". So a git dependency should target our Bevy; the crates.io release does not. We did not build it.
- Technique (read from `src/shaders/clouds_compute.wgsl`): a compute shader; 32^3 Worley texture plus a 2D
  Perlin-fBm/Voronoi atlas as the coverage map; jittered primary march; secondary march toward the sun with growing
  steps; Beer's law; Frostbite's energy-conserving integration; dual Henyey-Greenstein; no powder term; an ambient
  gradient; temporal blend only when the camera is still.
- Limits stated in its README: it draws on a skybox that ignores the depth buffer, uses its own simple sky and has
  no integration with Bevy's atmosphere, and renders at a fixed 1920x1080. No timings are published.
- Verdict: not usable for us as is (it ignores Bevy's atmosphere and the depth buffer, renders at a fixed resolution and draws no cloud shadows). Worth reading
  for how a compute pass is wired into a Bevy app.

**Bevy PR #26253 "WIP: NUBIS based Volumetric clouds" (mate-h).**
[PR](https://github.com/bevyengine/bevy/pull/26253), head branch `mate-h:volumetric-clouds-nubis`, based on Bevy
`main` (after 0.20). The PR was opened and closed within nine seconds on 2026-10-20 with no description, so it reads
as a published snapshot, not a rejection (we could not find a reason stated). It is 44 files, +10,282 lines, with new
`cloud_field.wesl`, `clouds.wesl`, `clouds_raymarch.wesl` (897 lines), `cloud_shadow_map.wesl`,
`cloud_shadow_temporal.wesl` and `cloud_shadow_filter.wesl` under `bevy_pbr/src/atmosphere/`. Commit messages describe
a Nubis-style weather map and Perlin-Worley detail, a cloud shadow map with temporal filtering, multiple-scattering
approximations, a cirrus layer after Hogan and Kew 2005, a half-resolution haze prepass with depth-aware upsampling,
and an `AtmosphereWind` profile. The cost figures in the commit messages are small deltas (the raymarch adds 0.05 to
0.36 ms, the shadow map 0.66 to 0.82 ms on the author's two test scenes), not a full benchmark.
This is the closest thing to what we want, written against the same atmosphere. It targets Bevy `main`, not 0.20.1,
so it is a design reference (read the diff at <https://github.com/bevyengine/bevy/pull/26253/files>), not a drop-in.
Bevy is dual MIT/Apache-2.0, so borrowing structure with credit is fine.

**Other crates checked.** [`bevy_atmosphere`](https://github.com/neopallium/bevy_atmosphere) and `bevy_sky` are
procedural skies from old Bevy versions. `degen_toon_clouds` is a stylized material, not volumetric. Bevy's own
`FogVolume` is a local box with a 3D density texture; we rejected it for clouds (see section 7).

## 2. State of the art for real-time clouds

| Source | What it gives | Cost and notes |
|---|---|---|
| Schneider 2015, [Real-Time Volumetric Cloudscapes of Horizon Zero Dawn](https://www.guerrilla-games.com/read/the-real-time-volumetric-cloudscapes-of-horizon-zero-dawn) ([slides](https://advances.realtimerendering.com/s2015/The%20Real-time%20Volumetric%20Cloudscapes%20of%20Horizon%20-%20Zero%20Dawn%20-%20ARTR.pdf)) | A 128^3 Perlin-Worley plus three Worley octaves for base shape, a 32^3 Worley for erosion, a 128^2 curl noise for turbulence, three height-gradient presets blended by a weather map (red coverage, green precipitation, blue type), Beer's law with Henyey-Greenstein and a "powdered sugar" dark-edge term, 6 cone light samples, 2D scrolling textures above 4 km | VERIFIED from the slide text: the full march "costs around 20 milliseconds"; the shipped version updates 1 of 16 pixels per 4x4 block each frame into a quarter-size buffer, reprojects the previous frame, and targets about 2 ms on PS4 (10x or more faster). 64 to 128 march samples, 6 light samples. Low-altitude volumetric clouds 1500 to 4000 m, 2D layers above 4000 m |
| Schneider 2017, [Nubis](https://guerrilla-games.com/read/nubis-authoring-real-time-volumetric-cloudscapes-with-the-decima-engine) | An authoring tool and a modeling pipeline for the same renderer; the talk cites a 2 ms budget | We did not read the slides; the budget is from the search summary |
| Schneider 2022-2023, [Nubis Evolved](https://www.guerrilla-games.com/read/nubis-evolved) and [Nubis Cubed](https://www.guerrilla-games.com/read/nubis-cubed) ([slides](https://advances.realtimerendering.com/s2023/Nubis%20Cubed%20(Advances%202023).pdf)) | Voxel clouds: compressed signed distance fields for march acceleration, fluid-simulation modeling, light-sample acceleration, approximations for dark edges and inner glow. Moves away from the 2.5D method of 2015 and 2017 | The Guerrilla page gives no timings. The slides are over 10 MB and we did not download them. We do not need voxels: our sky is a fixed-view backdrop, not a flyable cloudscape |
| Hillaire 2016, [Physically Based Sky, Atmosphere and Cloud Rendering in Frostbite](https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/s2016_pbs_frostbite_sky_clouds.pdf) | The energy-conserving scattering integral per march step, clouds lit through the atmosphere's transmittance, and a sky/aerial-perspective pipeline | The search summary lists 0.42 ms for sky and aerial perspective on Xbox One at 720p. The PDF was over 10 MB and we did not read it, so the cloud details here come from memory and the crate's README, which cites it |
| Hillaire 2020, [A Scalable and Production Ready Sky and Atmosphere Rendering Technique](https://sebh.github.io/publications/egsr2020.pdf) | The transmittance, multiple-scattering, sky-view and aerial-perspective LUTs that Bevy's atmosphere implements | Bevy's code follows it. UE5 uses it for Sky Atmosphere |
| Wrenninge, Kulla and Lundqvist 2013, [Oz: the Great and Volumetric](https://fpsunflower.github.io/ckulla/data/oz_volumes.pdf) | Multiple scattering as a sum of N octaves, each with attenuation a, contribution b and anisotropy c scaled by powers of the octave index | Costs no extra marching: it reuses the one light sample. Frostbite and UE use it; the search summary did not confirm the definition of c, so check the PDF when we implement it |
| [UE Volumetric Cloud docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/volumetric-cloud-component-in-unreal-engine) | Production settings: multiple-scattering octaves 0 to 2 (games should use one), Beer Shadow Maps for cloud shadows (faster than ray-marched, recommended for consoles), quarter-resolution "Reactive Mode 0", a high-quality aerial-perspective switch, cloud shadows through the atmosphere light | The docs give no ms figures. They give a budgeting example of 0.6 ms for sky and cloud |
| Bauer 2019, "Creating the Atmospheric World of Red Dead Redemption 2" (SIGGRAPH Advances) | The reference that Bevy's own issue thread points to for a cloud look beyond HZD | Not read |

What each ingredient buys and costs, for us:
- **Weather map** (coverage, type, wetness): puts clouds where we want them and makes shadows derivable from the same
  data. Cost: one 2D fetch per sample.
- **Perlin-Worley base plus Worley detail**: the cauliflower shapes the current disc fakes with 2D cells. Cost: two 3D
  fetches per sample; the 128^3 RGBA8 base is 8 MB and the 32^3 detail is small, so both stay cache-resident.
- **Beer's law with a cone light march**: self-shadowing, dark undersides, bright flanks. Cost: 4 to 6 extra samples
  per lit march sample, and the biggest line in the budget.
- **Powder term**: a view-independent dark edge on sunward faces. Cheap, but a hack. The multiple-scattering octaves
  and a two-lobe phase give most of the silver lining, so we plan to add powder last and only if edges look too soft.
- **Dual-lobe HG** (forward g near 0.6 to 0.8, backward near -0.2 to -0.3): silver lining plus the bright back-lit
  look. Free.
- **Multiple-scattering octaves**: stops thick clouds going black and keeps their cores milky. Free beyond the loop.
- **Temporal reprojection with a low-resolution march**: the only way to reach 2 ms. Blue-noise or interleaved-gradient
  jitter (Jimenez 2014) hides the step banding; Christoph Peters' blue-noise textures are CC0
  ([momentsingraphics.de/BlueNoise.html](https://momentsingraphics.de/BlueNoise.html)). Ghosting is the cost, and it is
  small for us because the clouds are far away: only the view rotation matters, not translation.

## 3. Recommendation for this scene

### Cloud types for a hazy Japanese spring afternoon

We did not find numeric cloud climatology for Kansai in the sources searched. JMA publishes monthly airport tables
for Kansai (RJBB) with cloud base and visibility frequencies
([RJBB](https://www.jma.go.jp/jma/kishou/know/kouku/2_kannsoku/28_kikohyo/RJBB_e.pdf)), but the text did not extract,
so the numbers below are textbook values and judgment, not Kansai measurements. JMA's Kinki overview says spring
brings alternating migratory anticyclones and cyclones, long sunshine in the second half of spring, and occasional
kosa (Asian dust) that yellows the haze
([JMA Kinki](https://ds.data.jma.go.jp/gmd/cpd/longfcst/en/tourist/file/Kinki.html)). A 1925 study describes kasumi
(spring haze) as a layer 10 to 200 m deep that is commonest in spring
([J-STAGE](https://www.jstage.jst.go.jp/article/jmsj1923/3/3/3_3_75/_article)). Genera and height bands follow the
[WMO Cloud Atlas](https://cloudatlas.wmo.int/): low cloud below about 2 km, middle 2 to 7 km, high 5 to 13 km in
temperate latitudes.

| Layer | Genus and species | Base to top | Cover | Method |
|---|---|---|---|---|
| Low | Cumulus humilis, a few mediocris | 1.4 to 2.2 km (thickness 300 to 800 m) | 25 to 40% | Volumetric march |
| Middle | Altocumulus stratiformis or floccus ("sheep clouds") | about 3.5 to 4.5 km, thin | 20 to 30% | 2D layer, one noise lookup |
| High | Cirrus fibratus or uncinus | about 8 to 9 km | 15 to 25% | 2D layer, streaked noise, west-east |

The current disc already uses 1.5 km bases and 38 percent cover; we keep those numbers. Cumulus tops are limited by
the haze lid, which is why we stay at mediocris at most. A thin high veil (cirrostratus, the "hanagumori" weather
around cherry-blossom time, from our own knowledge, not searched) is a good later weather preset: it milkifies the sun
and softens shadows, which the owner may or may not want.

At camera 4 the ridges hide the sky below about 9 degrees, so most visible cloud is at 9 to 40 degrees, 2 to 10 km
away for the low layer. That is cheap to march, and it is where aerial perspective and layer perspective sell depth.

### Technique and budget

Following Schneider's shipped scheme, at 2560x1440:

| Setup | March buffer | Marched per frame | ESTIMATE |
|---|---|---|---|
| A (default) | 640x360, 4x4 pattern | 14,400 pixels | 0.4 to 0.7 ms |
| B (quality) | 1280x720, 2x2 pattern | 230,400 pixels | 1.0 to 1.5 ms |

How we got the estimate: setup A marches about 14 thousand pixels, at 64 to 96 steps with about 4 light samples where
density is nonzero, roughly 4 million texture reads, which is trivial on an RTX 5070 Ti. The time goes to the
reprojection (230 thousand pixels) and the full-size resolve (3.7 million pixels, only where depth shows sky and with
an early-out), which we put at 0.2 to 0.4 ms. Setup B marches 16 times more pixels, about 70 million reads from
cache-resident noise. HZD's 2 ms was on a 1.8 TFLOP console; the 5070 Ti has roughly 25 times that in raw shader
throughput, so we expect to stay under budget with room. Caveats: these are unmeasured, the GPU is shared with the
owner's games (the project's benches are noise while one runs), and cost scales with the sky's share of the frame.
Ship setup A first, behind a quality field, and measure.

### Integration in Bevy 0.20.1

**Fullscreen post pass, not a sky dome.** A dome mesh in the transparent phase would draw at full resolution with no
history texture, which loses the whole performance scheme. A custom `Core3d` system gives us the low-resolution
buffer and reprojection. The existing disc material goes away.

Placement (VERIFIED in source):
- Bevy 0.20 has no `ViewNode` or render graph labels. A pass is a system in the `Core3d` schedule, taking
  `ViewQuery<...>` and `RenderContext`. The 0.19 migration guide has a "Render Graph as Systems" section
  ([0-18-to-0-19](https://bevy.org/learn/migration-guides/0-18-to-0-19/)). If a view lacks the components in the
  `ViewQuery`, the system is skipped for that view
  (`bevy_render-0.20.1/src/renderer/render_context.rs:375-403`), so the pond mirror camera is safe without a filter.
- The sets are `Core3dSystems::{Prepass, MainPass, EarlyPostProcess, PostProcess}`, chained weakly
  (`bevy_core_pipeline-0.20.1/src/schedule.rs:49-73`). The 0.20 migration guide says weak chaining only orders systems
  whose data accesses conflict, so we must add explicit `.after(...)` orderings
  ([0-19-to-0-20](https://bevy.org/learn/migration-guides/0-19-to-0-20/)).
- The atmosphere sky pass is `render_sky`, ordered `.after(main_opaque_pass_3d).before(main_transparent_pass_3d)`
  (`bevy_pbr-0.20.1/src/atmosphere/mod.rs:190-200`). `render_sky` and `atmosphere_luts` live in a private `mod node`, so
  we cannot name them in an ordering. We therefore run after `main_transparent_pass_3d`, which guarantees we are after
  the sky, and before `Core3dSystems::EarlyPostProcess`, the same slot `volumetric_fog` uses
  (`bevy_pbr-0.20.1/src/volumetric_fog/mod.rs:100-103`). Tonemapping is in `PostProcess`
  (`bevy_core_pipeline-0.20.1/src/core_3d/mod.rs:165`), so we are in HDR before it.
- `main_opaque_pass_3d` and `main_transparent_pass_3d` are public
  (`bevy_core_pipeline-0.20.1/src/core_3d/main_opaque_pass_3d_node.rs:21`, `main_transparent_pass_3d_node.rs:19`).
- Write into the main target the way `render_sky` does: `view_target.get_color_attachment()` in a render pass
  (`bevy_pbr-0.20.1/src/atmosphere/node.rs:186-193`), not `post_process_write()`, which ping-pongs the target and is
  meant for full-image effects. Use `ctx.diagnostic_recorder()` and `pass_span` (node.rs:181-194) so `--passes` lists
  the cost.
- The simplest starting point is the built-in `FullscreenMaterial` trait
  (`bevy_core_pipeline-0.20.1/src/fullscreen_material.rs`), "a pluginified version of the `custom_post_processing`
  example", which defaults to `Core3dSystems::PostProcess` before `tonemapping`. It binds only the main color texture
  and a uniform, and it cannot blend or read depth, so we need our own pipeline for depth and the atmosphere bindings.
  Examples to copy: [`examples/shader_advanced/custom_post_processing.rs`](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/shader_advanced/custom_post_processing.rs)
  (registered as `post_process_system.in_set(Core3dSystems::PostProcess)`) and
  [`examples/shader_advanced/fullscreen_material.rs`](https://github.com/bevyengine/bevy/blob/v0.20.1/examples/shader_advanced/fullscreen_material.rs)
  (both exist at tag v0.20.1).

**Reading Bevy's atmosphere.**
- `AtmosphereBindGroups` is public (`bevy_pbr-0.20.1/src/atmosphere/resources.rs:598-602`, `pub mod resources` at
  `mod.rs:41`) and holds the `render_sky` bind group: atmosphere, settings, transforms, view and lights uniforms
  (bindings 0 to 4), the medium LUTs (5 to 7), transmittance, multiple-scattering, sky-view and aerial-view LUTs and
  their sampler (8 to 12), and the view's depth texture at 13. The layout descriptor type for it is `pub(crate)`, but
  its definition is 25 lines (`resources.rs:170-194`), so we can rebuild an identical descriptor. We bind that group
  at group 0 with the five dynamic offsets copied from `node.rs:210-220`, and our own data (history, weather map,
  noises, params) at group 1.
- The depth is already bindable: `configure_camera_depth_usages` adds `TEXTURE_BINDING` to cameras with an atmosphere
  (`mod.rs:411-417`).
- Shader functions to reuse (`bevy_pbr-0.20.1/src/atmosphere/functions.wesl`): `sample_transmittance_lut` (line 119),
  `sample_multiscattering_lut` (124), `sample_sky_view_lut` (129), `sample_aerial_view_lut` (147),
  `sample_sun_radiance` (225), `ndc_to_camera_dist` (136), `uv_to_ray_direction` (335), `get_view_position` (293) and
  `raymarch_atmosphere` (407). It imports its bindings through `package::atmosphere::bindings`, so a shader of ours
  that imports `bevy_pbr::atmosphere::functions` must match that group-0 layout. We have not tried the import path
  from outside `bevy_pbr`; this is the one API risk we cannot settle by reading.
- Exposure: `render_sky.wesl` line 72 multiplies by `view.exposure`. We must do the same.
- Atmosphere scale: world units are meters, the planet center is 6,360,000 m below the origin
  (`bevy_light-0.20.1/src/atmosphere.rs:60-84`), so a cloud at world height 1500 m is a real 1.5 km. Use spherical
  shells (as HZD does) rather than flat slabs so low clouds sink into the horizon correctly.
- The `AtmosphereMode::Raymarched` docs already say it "produces sharp volumetric (cloud/fog) shadows"
  (`mod.rs:428-436`), a hint that clouds were planned. We already run Raymarched mode (`src/main.rs:910-913`).

**Sun color and ambient for a cloud sample** at position p, radius r, local sun cosine mu:
- Direct: `lights.directional_lights[0]` color times illuminance, times `sample_transmittance_lut(r, mu)`. Taking r and
  mu at the sample (not at the camera) makes distant clouds darken at the right time at dusk.
- Ambient: `sample_sky_view_lut` toward the zenith for the top, and `ground_albedo` (`Atmosphere`, 0.3 by default;
  the lush valley is nearer 0.15 to 0.2) times the sun's ground-level light for the underside. Add
  `sample_multiscattering_lut` for the octave energy.

**Aerial perspective on a cloud.** Clouds at 5 to 40 km need the haze between us and them. The default aerial-view
LUT only reaches 32 km (`aerial_view_lut_max_distance = 3.2e4`, `mod.rs:336, 357`), and in Raymarched mode Bevy skips
it for opaque geometry anyway. Instead, call `raymarch_atmosphere(world_pos, dir, t, samples, uv, false)` for the
cloud's transmittance-weighted mean distance t, at the marched pixel's low resolution (cheap). With `T_c` the cloud
transmittance, `T_a` and `S_a` the atmosphere's transmittance and in-scatter to t, and `L_c` the cloud's lit
luminance, the sky already in the target is `dst = S_a + T_a * L_beyond`, and the correct result for a single slab is
`final = dst * T_c + (1 - T_c) * S_a + T_a * L_c`. So the pass outputs premultiplied color
`(1 - T_c) * S_a + T_a * L_c` with alpha `T_c`, blended as `src + dst * src_alpha`
(`BlendFactor::One`, `BlendFactor::SrcAlpha`). That is our derivation (Hillaire's UE integration does it per pixel and
may differ in detail); it needs a render check against a reference. It avoids the dual-source blending extension that
`render_sky` uses, so it runs on any adapter.

**Cloud shadows.** Keep `DirectionalLightTexture` on the sun (`src/clouds.rs:118-122`). Replace `shadow_texture()`'s
fixed pattern with a small compute pass (512x512, about 0.02 ms) that crops the weather map around the point the sun's
rays reach the garden from the cloud layer, multiplies coverage by the layer thickness, applies Beer's law, and writes
the same 8-bit light texture. Because the weather map scrolls with the wind, the cookie tracks it with no special
case; `place_cloud_shadows` already positions the cookie. This also fixes the current mismatch: the cookie's 340 m
patches and the disc's 1.1 km cells are two different patterns. UE's "Beer Shadow Maps" are the same idea
([UE docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/volumetric-cloud-component-in-unreal-engine)).
Bevy's atmosphere does not yet sample cascaded shadow maps or cloud shadows on the sky.

**Weather map and noises.** The 2D weather map is a tileable 1024^2 RGBA8 texture covering about 32 km (31 m per
texel; cumulus 500 to 1000 m across are 16 to 32 texels), built at startup from the `periodic_noise` and
`periodic_cells` code already in `src/clouds.rs`. The 3D noises (128^3 and 32^3) are also built at startup, either on
the CPU in a second or on the GPU; Bevy's `Image` supports `TextureDimension::D3`. Wind scrolls the weather map and
the noise lookups; keep the wind offset counted on the CPU as `drift_clouds` does, because the shader clock wraps.

**Dusk.** The sun reaches about -1 degree. A cloud at height h sees the sun until it is sqrt(2h/R) below the geometric
horizon: 1.2 degrees at 1.5 km, 2.9 degrees at 8 km (our arithmetic, R = 6,360 km). So at Dusk 1 the low clouds are
just going dark while the cirrus still glows, and per-sample transmittance gives that for free. The ridges and local
hills do not block it because the clouds are above them. Three things need explicit care:
1. The Dusk slider changes lighting every frame, so the history blend should drop to a fast mode (blend 0.5) while
   `settings.dusk` is changing and relax to slow (0.05 to 0.1) when still.
2. `spring_aerosols` eases to clean air by Dusk 0.65 as a concession (`src/main.rs:663-679`). The clouds' aerial
   perspective reads the same medium, so the concession carries through; fine, but note it.
3. Cloud ambient at night should fall with the sky-view LUT; check that the exposure lift past Dusk 0.7
   (`src/main.rs:630`) does not blow out the 8 km layer.

**Reprojection details.** History stored in the low-resolution buffer, reprojected by view direction only (clouds are
effectively at infinity: at a walking pace parallax on a 1.5 km layer is under a thousandth of a degree per second).
Fill holes from the freshly marched pixels, clamp history to the 3x3 neighborhood of the new samples to limit
ghosting, and reset on a camera cut (`--cam`, `--view`). Scripted shots (`--shot`) must freeze wind and run a fixed
number of warm-up frames so the history converges (16 frames for the 4x4 pattern, at least 32 to be safe). Pass 64's
lesson applies: nothing here may divide by `delta_secs`.

**Replace, do not stack.** Delete the disc (`spawn_clouds`, `cloud.wesl`) when the new pass lands, and keep
`--no-clouds`. Keep one cloud path so A/B is the flag.

## 4. The sky itself

What we can say from source and the project history, without a render:
- **The medium is complete.** `earth_air` is built from `ScatteringMedium::earth(256, 256)`
  (`src/main.rs:651-661`), which has Rayleigh (8 km scale height), Mie (1.2 km, asymmetry 0.8) and ozone
  (`bevy_light-0.20.1/src/atmosphere.rs:197-229`). The multiple-scattering LUT is 32x32 and the sky-view LUT 400x200
  (`mod.rs:346-362`), both Hillaire's sizes. None of that is why it looks flat.
- **A cloudless gradient is flat by construction.** Without structure, a physically correct sky is a smooth
  gradient. Cloud structure, a visible aureole around the sun and a high cirrus veil are what photographs have.
- **Tonemapper.** Pass 37 switched to Khronos PBR Neutral to keep base colors as authored
  (`src/main.rs:916-925`). Neutral applies almost no contrast curve (no toe, little shoulder), which suits albedo
  fidelity and flattens a sky gradient. `--tonemap agx` and `--tonemap tony` already exist for an A/B on the sky band.
  This is a hypothesis; the render comparison will settle it.
- **Aureole and haze.** The Mie term gives the white glow around the sun. At AOD 0.15 (`SPRING_AOD`,
  `src/main.rs:668`) the aureole is weak. The comment there cites Osaka AERONET AOD of 0.3 to 0.5 in spring, and
  the 10 km visibility implies about 0.4. The 0.15 value was a compromise to keep the shade from going deep blue.
  Raising the day AOD toward 0.3 whitens the horizon and enlarges the aureole; the shade-color cost may be handled by
  raising `ground_albedo` or the sky-light intensity instead. Worth one A/B once the clouds exist, since clouds and
  haze interact.
- **Horizon match.** The distance fog (`HAZE_DAY`), the ridges' baked haze (`MIST`) and the sky above the crest must
  be the same color. They were tuned by hand in passes 46 and 40; any change to AOD means retuning all three.
- **Ground albedo.** The default 0.3 (`bevy_light-0.20.1/src/atmosphere.rs:77`) feeds the multiple-scattering LUT; a
  green valley in spring is darker, which would deepen the lower sky slightly.
- **The magenta line** at camera 4 was a Bevy 0.20.1 LUT-ratio bug at the horizon; Raymarched mode avoids it (pass 60).
  Our cloud pass must not reintroduce a ratio of two tiny LUT values; use `raymarch_atmosphere`.

We cannot say more without a rendered reference comparison. The plan is to render the same camera against the
reference images below with and without clouds and read the sky band's luminance gradient and color.

## 5. Risks

1. **Private ordering handles.** `render_sky` cannot be named; we order after the transparent pass. Transparent objects
   that do not write depth, over sky pixels, will be multiplied by cloud transmittance. In this scene that is the
   additive lantern halos near lanterns (not sky) and possibly fireflies at dusk; petals write depth (pass 21). We
   expect it to be invisible but will check.
2. **`bevy_pbr` internals.** Reusing `AtmosphereBindGroups.render_sky`, copying its offsets, and importing
   `bevy_pbr::atmosphere::functions` depend on internals that may move in 0.21. Pin Bevy at 0.20.1 (the project does).
   Fallback if the shader import fails: copy the 10 functions we use into our own shader and bind the LUTs ourselves.
3. **Two cameras.** Pass 38 found that atmosphere components on the pond mirror camera blanked the main camera. Our
   `ViewQuery` requires our own component on the `MainCamera` only, and the system skips other views.
4. **WESL.** Bevy 0.20 shaders are WESL and the naga_oil preprocessor is gone (migration guide). The project already
   uses `.wesl`; `@if` shader-defs replace `#ifdef`.
5. **Weak set chaining.** The `Core3d` sets are `chain_weak` since 0.20; add explicit `.after(main_transparent_pass_3d)`.
6. **MSAA.** The atmosphere has a separate layout for multisampled depth (`resources.rs:196-220`). The project uses SMAA
   (no MSAA), so we use the single-sample layout only.
7. **Cost scales with sky share.** Cameras that see more sky (camera 5, the seated view; a future skyward view) cost more
   in the resolve. Measure at the worst camera.
8. **History and dusk.** See the Dusk section: fast blend while the slider moves, plus a hard reset on camera jumps.
9. **Owner's GPU.** Benches are unreliable while a game runs. Measure idle, and use `--passes`.

## 6. Adopted and rejected

| Idea | Decision | Why |
|---|---|---|
| Use `bevy-volumetric-clouds` | Rejected, read as reference | Own sky that ignores Bevy's atmosphere and the depth buffer, fixed 1920x1080, and it draws no cloud shadows. MIT, Bevy 0.20.1 on master but unreleased |
| Port Bevy PR #26253 | Rejected as a dependency, adopted as a design reference | Targets Bevy `main`, 44 files, touches `bevy_pbr` itself. Its split (cloud field, raymarch, shadow map, temporal shadow filter) is the structure we follow |
| Nubis^3 voxel clouds | Rejected | Built for flyable clouds; we have a ground-level backdrop and no modeling tool |
| Schneider 2015 / Nubis 2017 style 2.5D clouds with weather map and 1/16-per-frame reprojection | Adopted | Fits the budget by design (HZD targeted 2 ms on a console) and the view (ground-level) |
| Frostbite energy-conserving integration and atmosphere-lit clouds | Adopted | Bevy's atmosphere is Hillaire's, so sun and ambient come from its LUTs |
| Wrenninge multiple-scattering octaves | Adopted, 2 to 3 octaves | Free; keeps cores bright |
| Powder term | Deferred | View-independent hack; add only if edges look soft |
| Dual-lobe Henyey-Greenstein | Adopted | Free silver lining |
| Voxel/fog-volume clouds with Bevy `FogVolume` | Rejected | A 3D density box 8 km wide at 128^3 is 62 m per voxel, too coarse for cumulus edges; pass 9 and 10 found every volumetric light lights every box and ambient ignores the density texture |
| Sky-dome mesh with a per-pixel march | Rejected | Full-resolution only, no history, cannot meet 2 ms; but it would give correct ordering for free |
| Flat slab | Rejected | Spherical shells sink distant clouds into the horizon, as HZD notes |
| Keep the disc as a fallback | Rejected | Two cloud paths double the A/B and the shadow mismatch |

## 7. Reference images

All Poly Haven assets are CC0 ([license](https://polyhaven.com/license)); the CC0 status of `kloofendal_48d_partly_cloudy`
was confirmed in a search result, and we expect the same for the others. None is Japanese. The sites are South African
(Kloofendal, Kloppenheim) and dry-air; use them for cloud shape, sun aureole and gradient, not for haze.
Each page offers 1K to 24K EXR; fetch the 1K or 2K when we compare.

Daytime shape and gradient:
- [kloofendal_48d_partly_cloudy_puresky](https://polyhaven.com/a/kloofendal_48d_partly_cloudy_puresky): sky only, scattered
  cumulus, sun 48 degrees. Best match for the afternoon shot (our sun is about 35 degrees).
- [kloofendal_38d_partly_cloudy_puresky](https://polyhaven.com/a/kloofendal_38d_partly_cloudy_puresky): sky only, sun 38
  degrees, closest to our afternoon sun.
- [kloofendal_43d_clear_puresky](https://polyhaven.com/a/kloofendal_43d_clear_puresky): clear sky, for the gradient and
  aureole without clouds.
- [cloud_layers](https://polyhaven.com/a/cloud_layers) and [kloppenheim_05](https://polyhaven.com/a/kloppenheim_05):
  layered cloud over a meadow, for layer perspective toward the horizon.
- [je_gray_park](https://polyhaven.com/a/je_gray_park): scattered afternoon clouds over a park.

Haze:
- [kloofendal_28d_misty_puresky](https://polyhaven.com/a/kloofendal_28d_misty_puresky): the nearest we found to a hazy,
  whitened sky.

Dusk (the sun going to about -1 degree):
- [belfast_sunset_puresky](https://polyhaven.com/a/belfast_sunset_puresky),
  [industrial_sunset_puresky](https://polyhaven.com/a/industrial_sunset_puresky),
  [evening_road_01_puresky](https://polyhaven.com/a/evening_road_01_puresky): sky-only low-sun skies.

Genera, for naming and shape:
- [WMO Cloud Atlas](https://cloudatlas.wmo.int/) (cumulus humilis, altocumulus, cirrus). Reference only; its images are
  WMO-copyrighted, not CC.
- Wikimedia Commons cumulus category (<https://commons.wikimedia.org/wiki/Category:Cumulus>), license per file: check
  each before use. We did not find a verified CC-BY or CC0 photograph of Japanese spring haze; that gap is open.
  Search Commons for "Category:Haze" and "kasumi" when we start comparing.

The Poly Haven list is from the [Poly Haven API](https://api.polyhaven.com/assets?t=hdris) (first 89 assets read).

## 8. Next steps

1. A/B the tonemapper and `SPRING_AOD` on the sky band (one hour). This does not need clouds.
2. Spike: a `Core3d` system that renders a solid color into the sky pixels using the `render_sky` bind group at group
   0 and reads depth. That settles every API risk above before we write any cloud shading.
3. Build the weather map and noises, then the march at setup A, then reprojection, then aerial perspective and the
   cookie, with a per-pass `--passes` reading after each.
4. Render against the reference EXRs at cameras 4 and 5 and at Dusk 0, 0.5, 0.9.

## 9. What we built (2026-12-14, evening)

We took a shorter path than section 8's plan. The existing cloud disc stays as the surface the shader runs on, and its
fragment shader now marches the line of sight through a slab from 1.5 to 2.7 km, inside Bevy's existing transparent
pass. The shading follows section 2:

- **Shape.** `clouds.rs` bakes three tileable textures at startup: a 256² weather map (coverage in r, cloud height
  in g), a 64³ Perlin-Worley shape volume with three Worley octaves, and a 32³ detail volume. The shader uses
  Schneider's height profile and remaps, plus two changes we found by looking. Coverage carves less near the base, so
  each cloud sits on a flat base. Coverage carves more with height, so tops dome instead of rising as walls.
- **Light.** A 6-sample march toward the sun, a two-lobed Henyey-Greenstein phase (g 0.8 and -0.2) and four
  Wrenninge octaves. Each step's light is integrated exactly. The sun is the directional light times Bevy's
  transmittance LUT at cloud height, so dusk colors the clouds with no extra code. Ambient is one
  `apply_pbr_lighting` call on a white surface facing away from the sun. Calling it facing the sun would also have
  applied the cloud-shadow cookie to the clouds.
- **Steps.** 40 looking up and 96 near the horizon, with an interleaved-gradient start offset. The scene runs SMAA,
  not TAA, so the offset is fixed per pixel and does not shimmer.

Tuning notes:

- A first pass with extinction 0.03/m and the plain octave sum came out gray, about a sixth as bright as a white
  sunlit surface. We raised extinction to 0.06/m and added `SUN_GAIN` 2.2 for the light the finite sum misses.
- With straight weather-map walls, distant clouds read as boxes. The height-dependent carve fixed that.

Cost: the transparent pass reads 0.70 ms of GPU time with the sky filling most of the frame (`--bench 1 --passes`,
`--view 20,4.5,6,60,22,-30`). The frame time does not change: 18.36 ms against 18.34 ms with `--no-clouds`.

Still open:

- **Shadows.** The cookie is the old 340 m pattern and does not match the clouds overhead. Baking it from the same
  weather map would fix that.
- **Disc edge.** Clouds stop at the disc's edge, 9° above the horizon.
- **Reprojection.** Section 3's temporal reprojection and the full-screen pass would buy more steps if the clouds ever
  need sharper detail.
- **Comparison shots.** Before and after are in `.scratch/sky/`: `before_up` and `vol_up4`, plus `vol_dusk_up` at
  Dusk 0.85.
