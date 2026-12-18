# Bevy 0.20 Japanese garden: missing techniques and what Bevy can do

Research date: 2026-12-15. Scope: web pages read only, no downloads. Each claim carries its source URL. Items marked **UNVERIFIED** came from search snippets or prior knowledge and were not confirmed on a primary page.

## Status of the Bevy release line

- Bevy 0.20 is the current release (bevy.org news dated 2026-10-08). Bevy 0.19 was 2026-06-19 and 0.18 was 2026-01-13. Source: https://bevy.org/news/
- No Bevy 0.21 release post exists on bevy.org as of this date. Anything described as "0.21" below is roadmap, not shipped. Source: https://bevy.org/news/ (index page), https://bevy.org/news/bevy-0-20/

## 1. Bevy engine: what exists, by release

### Solari (realtime path tracing) and DLSS Ray Reconstruction

- What it is: Bevy's raytraced GI and shadows path. ReSTIR DI/GI with a world cache, specular GI with 0 to 3 bounces, DLSS Ray Reconstruction as the denoiser, and primary surface replacement (PSR) for smooth metals.
- 0.18: specular reflections, physically based soft shadows for directional lights, better large-scene performance, still labeled experimental. Source: https://bevy.org/news/bevy-0-18/
- 0.19: mirror BRDF, PSR, world cache LOD refinements (finest cell 0.25 m to 0.15 m). Source: https://jms55.github.io/posts/2026-04-12-solari-bevy-0-19
- 0.19 numbers: 2.65 ms to update every world-cache cell in Bistro; 0.47 ms for 40,000 random cells with the soft cap. Hardware figures not stated. Source: https://jms55.github.io/posts/2026-04-12-solari-bevy-0-19
- 0.20: ReSTIR made optional and off by default in 0.19 (re-enable with `SolariLighting::restir`), runs on macOS via Metal, supports `Atmosphere` and `EnvironmentMapLight` on cameras, `DirectionalLight` and emissive meshes. Point, spot and rect lights are not supported yet. Without a denoiser on macOS there is no built-in one. DLSS-RR 4.5 via the `dlss_wgpu` crate, which needs the newest DLSS SDK. Source: https://bevy.org/news/bevy-0-20/
- Caveats: no hardware requirement stated in the articles; a retained scene layer lowers CPU cost (per the 0.20 post). Mirror and non-metal handling still has gaps (PSR only for smooth metals, flat-surface assumption). Source: https://jms55.github.io/posts/2026-04-12-solari-bevy-0-19
- Fit for this scene: Solari would light the pavilion, lanterns and water with real bounce. It cannot yet light the many point-light lanterns, which is the main blocker. Its cost on a 5070 Ti is not published, so it must be measured. Verdict: prototype only behind a flag, after the water and CPU work.

### Anti-aliasing and upscaling (DLSS, TAA, SMAA)

- `bevy_anti_alias` has an optional `dlss` feature (it pulls in `dlss_wgpu` and enables `raw_vulkan_init`), a `force_disable_dlss` mock, and an `smaa_luts` feature. FSR and CAS are not in the crate's feature list. TAA is a camera component under `experimental::taa` in the crate versions checked. Source: https://docs.rs/crate/bevy_anti_alias/latest/features, https://docs.rs/bevy_core_pipeline/latest/bevy_core_pipeline/all.html
- Fit: DLSS Super Resolution (not Ray Reconstruction) would cut shading cost on the 5070 Ti and buy budget for the water pass. This is probably the largest single frame-time win available without code redesign. Caveat: the user's frame budget is CPU and water-sim bound, so upscaling helps only GPU-bound frames. Measure first.
- Gap: TAA is needed for stable thin foliage, petals and the azalea edges. Current setup uses SMAA, which shimmers on sub-pixel foliage.

### Screen-space reflections and AO

- 0.19: screen-space reflections use a physically based algorithm. Source: https://bevy.org/news/bevy-0-19/
- 0.15: `ScreenSpaceAmbientOcclusion` and `ScreenSpaceReflections` are camera components; SSAO moved to Visibility Bitmask AO (VBAO), replacing GTAO. Source: https://bevy.org/news/bevy-0-15/
- Fit: the project already uses SSAO and custom water reflections. The 0.19 SSR rewrite is worth testing against `reflect.rs` for the pond.

### Atmosphere and fog

- 0.18: the procedural atmosphere now affects scene lighting, sunlight shifts orange near the horizon, works with volumetric fog. New `ScatteringMedium` asset for custom atmospheres. Source: https://bevy.org/news/bevy-0-18/
- 0.20 post mentions `Atmosphere` only as a Solari input. Source: https://bevy.org/news/bevy-0-20/
- Local fog volumes and cloud shadow maps for crepuscular rays are not in Bevy (these are Yotei features, see section 2). **UNVERIFIED** whether Bevy has a cloud shadow map; none found.

### Post-processing: depth of field, motion blur, auto exposure

- `bevy_post_process` (checked on 0.18.x source) provides `auto_exposure`, `dof` (Gaussian and bokeh kernels, focus distance in meters) and `motion_blur`. `MotionBlur` requires `DepthPrepass` and `MotionVectorPrepass` (0.15). Sources: https://docs.rs/crate/bevy_post_process/0.18.0/source/src/dof/mod.rs, https://docs.rs/bevy_post_process, https://bevy.org/news/bevy-0-15/
- 0.19 added `Vignette` and `LensDistortion` camera components, and chromatic aberration (0.18 added a fullscreen-material trait). Source: https://bevy.org/news/bevy-0-19/, https://bevy.org/news/bevy-0-18/
- Fit: DoF for macro shots of petals and lanterns, plus a walk-camera focus pull. Motion blur is useful for falling petals and the shishi-odoshi swing, but needs the motion vector prepass cost accepted. Auto exposure should replace manual exposure once the scene has a sky range (dusk and night).

### Order-independent transparency (OIT)

- 0.15 added an option to use OIT for transparent meshes. Source: https://bevy.org/news/bevy-0-15/
- Fit: petals, bamboo leaves and fine foliage are alpha-blended. OIT could remove sorting popping. Cost is not published here; measure. **UNVERIFIED** interaction with transmission.

### Decals, light textures, clustering, GPU-driven work

- 0.19: lights, light probes and decals are clustered on the GPU (about 20x on the `many_lights` benchmark; that figure is for that benchmark only). Visibility ranges moved to the GPU; `NoCpuCulling` marker; batched depth prepasses. Source: https://bevy.org/news/bevy-0-19/
- 0.19 `many_cubes`: 49.47 ms to 18.77 ms with culling enabled. Source: https://bevy.org/news/bevy-0-19/
- Fit: the scene's CPU bottleneck is directly relevant. Move the bamboo, azalea and gravel instances to GPU-driven instancing and check whether the `NoCpuCulling` and batched-prepass path applies to their material type.
- Light textures (cookies) and clustered decals for dappled light under pines: **UNVERIFIED** availability in 0.20; not in the 0.18–0.20 notes read.

### Mesh shaders and meshlets

- 0.20: initial mesh shader support; replaces the classic vertex stage with a compute-style stage; not on web; `StandardMaterial` integration is future work. Named use cases include meshlets, procedural grass, voxels and particles. Source: https://bevy.org/news/bevy-0-20/
- Fit: for grass and bamboo blades, a mesh-shader path is attractive, but the 0.20 notes say it is not general yet. Treat as a research spike, not a plan item.

### Water-related rendering in Bevy

- No caustics, foam or screen-space water API found in the 0.18–0.20 notes. The project's custom water stays the owner. **UNVERIFIED** whether `bevy_water`-style crates target 0.20; not checked.

### Render architecture changes (0.19)

- The render graph is replaced by ECS schedules; `RenderErrorHandler` added. The post warns that repeated-failure flicker is a photosensitivity risk and needs testing. Source: https://bevy.org/news/bevy-0-19/
- Fit: any custom render-graph nodes in the project need porting. Check before upgrading.

### Shaders and textures (0.20)

- WESL replaces the old WGSL dialect; `.wgsl` custom shaders must be translated. Source: https://bevy.org/news/bevy-0-20/
- Texture compression produces full mip chains automatically (new backend). Source: https://bevy.org/news/bevy-0-20/

### Foliage and wind in Bevy (community)

- `bevy_feronia` (0.8 targets Bevy 0.18) provides grass scattering and wind simulation shaders, based on the Ghost of Tsushima approach; early development, examples need Git LFS. Source: https://docs.rs/crate/bevy_feronia/latest/source/README.md
- `bevy_procedural_grass` 0.2.0 targets Bevy 0.12 (Dec 2023), effectively stale. Source: https://docs.rs/crate/bevy_procedural_grass/latest
- `bevy_grass` (GEMI) has a `GrassFieldOverrides::wind_scale` option and a custom wind example; Bevy target not confirmed. Source: https://github.com/GEMI/bevy-grass/releases
- Fit: evaluate `bevy_feronia` wind code for the gust-front model, then reuse the idea in the project's own shader. Do not adopt a dependency without a Bevy 0.20 check.

## 2. Nature realism techniques from shipped games and talks

### Wind with traveling gusts (Ghost of Tsushima)

- Sucker Punch's GDC 2021 talk "Blowing from the West: Simulating Wind in Ghost of Tsushima" (Bill Rockenbeck) covers fast, believable wind on PS4-class hardware; the simulation prioritizes volume over accuracy; cloth, particles and grass are driven by the same wind field. Sources: https://gdcvault.com/play/1027350/Blowing-from-the-West-Simulating, https://gdconf.com/news/see-how-ghost-tsushima’s-guiding-wind-came-life-gdc-2021
- The grass and foliage are rigged with joints that respond to local wind speed; the same coarse gust noise is applied to trees and bushes so the layers match. Source: https://gamedeveloper.com/design/using-vorticles-to-simulate-wind-in-i-ghost-of-tsushima-i- (search snippet; PlayStation blog summary at https://blog.playstation.com/2020/07/09/crafting-the-world-of-tsushima/)
- A separate AGS talk, "Procedural Grass in Ghost of Tsushima" (Eric Wohllaib), covers acres of grass and per-blade animation. Source: https://gdcvault.com/play/1027214/contactUs (search snippet only; verify the title on GDC Vault).
- Fit: this is the core of the "wind moves across the garden" feel. Plan a single wind field (gust fronts moving with direction, sampled by grass, bamboo, azalea, pine needles, petals, chimes, and water ripple bias). It is cheaper than per-object noise.
- Cost: medium. Bevy availability: custom shader plus CPU wind volume; `bevy_feronia` as reference.

### Horizon-style vegetation and deferred texturing

- Guerrilla's GDC 2022 talk "Adventures with Deferred Texturing in Horizon Forbidden West" covers a loosely tiled deferred texturing system used to speed up foliage and alpha-tested geometry. Source: https://www.gdcvault.com/play/1027553/contactUs (session page), https://www.guerrilla-games.com/read/adventures-with-deferred-texturing-in-horizon-forbidden-west
- Horizon Zero Dawn vegetation: a global wind force field at the base of the vegetation sim, with three levels of motion (whole-asset bend, branch, leaf). Source: GDC 2018 talk summary via an unofficial mirror; treat as secondary: https://wiki.kwonsh.duckdns.org/Between-Tech-and-Art--The-Vegetation-of-/Between-Tech-and-Art--The-Vegetation-of-.html
- Fit: the three-level bend (whole, branch, leaf) maps directly to bamboo culms, azalea branches and pine branches.

### Ghost of Yotei (weather and nature cues)

- Wind affects "everything on the screen" (cloth, tassels, hanging cloth); grass and small plants bend with wind and character movement; snow terrain deforms; wetness is layered into character textures; GPU particles sample a water flow field; local fog volumes; cloud shadow map drives crepuscular rays in volumetric fog; short-range ray-traced GI on PS5 Pro. Source: https://blog.playstation.com/?p=411201
- Fit: the wind-as-one-field idea and the particle flow sampling are directly reusable for petals in the river.

### Interactive grass and foliage response

- Ghost of Tsushima and Yotei: foliage responds to character movement (see above). Source: https://blog.playstation.com/2020/07/09/crafting-the-world-of-tsushima/, https://blog.playstation.com/?p=411201
- Fit: a simple displacement from the player's capsule plus the wind field covers the walkable camera.

### Foliage translucency and wet-leaf specular

- **UNVERIFIED in this sweep.** Standard practice (thin-surface transmission on leaves, roughness reduction and specular boost on wet surfaces). Not sourced to a primary page in this pass. Check with the Yotei and Tsushima talks or the Dontnod wet-surface write-up below.
- Wet darkening and specular for wetness: the fxguide write-up of Dontnod's "Remember Me" describes darkening the diffuse term and boosting specular for wet surfaces, and that puddles from low depth first break up the water. Source: https://www.fxguide.com/?p=43362 (search snippet).

### Hero lighting, grading and exposure

- Tsushima's team described "a rich, vibrant color palette" and tested "pushing color values" and "increasing translucency levels". Source: https://blog.playstation.com/2020/07/09/crafting-the-world-of-tsushima/
- Bevy has auto exposure (section 1) and Khronos PBR Neutral already in use; a LUT-based grade is **UNVERIFIED** as a Bevy 0.20 feature in this pass (Bevy has color grading components in prior releases; confirm).

## 3. Weather and seasons

### Spring rain: ripples, wetness and rain on water

- Tatarchuk and Isidoro (2006): GPU water simulation for puddle ripples from raindrop splashes; view-dependent warped reflections on wet surfaces and puddles via reflection impostors; droplets on glass. Sources: https://advances.realtimerendering.com/s2006/Tatarchuk-Rain.pdf, https://advances.realtimerendering.com/s2006/Chapter3-Artist-Directable_Real-Time_Rain_Rendering_in_City_Environments.pdf, https://doi.org/10.2312/NPH/NPH06/061-073
- Their guidance: a few rain particles do not make rain; rain must react to lighting. Source: https://www.pcgamer.com/au/how-developers-make-perfect-rain-in-games/ (search snippet).
- Fit: the pond and river already have a GPU shallow-water sim. A ripple impulse per raindrop into that sim is the cheapest realistic rain on water. Wet darkening is the diffuse-down, specular-up rule above, with a per-material wetness mask from a height-based puddle map.
- Rain sound: see section 5.

### Snow and yukimi lanterns

- Yotei: snow terrain deforms with characters and a snow sparkle effect was added. Source: https://blog.playstation.com/?p=411201
- Snow on lantern caps and pavilion roofs: **UNVERIFIED**; no source read. Standard approach: a height-or-normal-based snow mask on upward faces with a roughness/albedo shift.

### Autumn momiji and seasonal transitions

- **UNVERIFIED**; no source read in this pass. Plan: per-season material tint and instance replacement, cross-faded through a single season parameter.

### Morning dew and mist

- Local fog volumes and cloud-driven crepuscular rays appear in Yotei. Source: https://blog.playstation.com/?p=411201
- Bevy has volumetric fog (currently local mist volumes in this project) and DistanceFog. Dew on foliage is a surface wetness mask (section 2).

## 4. Water extras

### Caustics under the pond and river

- Real-time ray-traced water caustics: NVIDIA Ray Tracing Gems II, chapter 30 "Real-Time Ray Traced Caustics" (Yang and Ouyang), includes a single-bounce water caustic method for large areas, fully dynamic with no preprocessing, shown on JX3 HD Remake. Source: https://developer.nvidia.com/ray-tracing-gems-ii/preview, https://developer.download.nvidia.com/ray-tracing-gems/rtg2-chapter30-preprint.pdf
- Rasterized heightfield caustics: Baboud and Décoret (Eurographics 2006), real-time water volumes with reflection, refraction and caustics on GPU heightfield. Source: https://diglib.eg.org/xmlui/handle/10.2312/NPH.NPH06.025-032 (search snippet).
- Cheap caustic-texture projection onto the pond floor from the water heightfield normals: a standard technique (texture projection with animated Voronoi or sum-of-sines pattern); it cannot respond to true geometry changes. Source: https://gamedeveloper.com/programming/inexpensive-underwater-caustics-using-cg (search snippet).
- Fit: for a koi pond, projected caustics from the existing heightfield are the realistic first step. Solari-based caustics are not a 0.20 option for this scene: Solari lacks point, spot and rect lights (https://bevy.org/news/bevy-0-20/), and the lanterns are point lights. Measure before committing.

### Foam, reflections of the moon and lanterns, refraction

- Moon and lantern reflection: the existing `reflect.rs` path plus SSR (section 1). Re-test on the 0.19 SSR rewrite.
- Refraction: screen-space transmission already in use; the koi visibility under the surface can use the same path.
- Foam at lily-pad edges and stones: **UNVERIFIED** in this sweep; standard practice is a shoreline mask plus a noise-advected foam texture.

## 5. Night audio ambience

- Kajika frogs and crickets along a river during firefly season. Source: https://www.japannatureguides.com/wild-watch/tune-in-to-nature039s-sounds (search snippet covers the layer mix; the Swiss field-recording page was the direct source for kajika with crickets).
- Temple bell with cicada and cricket beds. Source: https://www.japannatureguides.com/wild-watch/tune-in-to-nature039s-sounds
- Bell crickets (suzumushi) specifically: **not found** in this pass. Sources to check: Freesound and the Wikimedia Commons suzumushi entry, which this search did not reach.
- Layering model from a Kyoto garden night ambience listing: water, then wind chimes, then insects. Source: https://artlist.io/sfx/track/unique-ambiences---kyoto-zen-garden-night-time-crickets/102731 (product page; used for layer order only).
- Japanese garden studies note strong preference scores and attention to sound. Source: a PMC article found in search (https://pmc.ncbi.nlm.nih.gov/articles/PMC6926712), not read in full.
- Fit: time-of-day is a mixer parameter. Day: birds, water, chimes on wind gusts (driven by the same wind field). Dusk: frogs and cicadas ramp up. Night: frogs and bell crickets, owls at low level. Rain: a rain bed that scales with the wetness parameter, with ripple-sound events from the water sim.

## Ranked shortlist: 12 most impactful additions

1. **Single wind field with traveling gust fronts** driving grass, bamboo, azalea, pine, petals, chimes and water ripple bias (Tsushima, Yotei). Largest realism gain per cost.
2. **Rain as ripple impulses into the existing water sim, plus wet darkening and specular** (Tatarchuk 2006). Fastest visible weather win.
3. **DLSS Super Resolution (not Ray Reconstruction) or TAA** for stable foliage and GPU headroom (bevy_anti_alias DLSS feature; 0.20 notes). Measure GPU vs CPU first.
4. **Projected water caustics from the pond heightfield** as the first caustic pass, with Ray Tracing Gems II single-bounce as a later option.
5. **GPU-driven instancing and batched prepasses for bamboo, azalea and gravel** (0.19 notes); targets the CPU bottleneck directly.
6. **Three-level bend (whole, branch, leaf) for trees and shrubs** (Horizon Zero Dawn talk summary).
7. **Time-of-day audio mixer with frogs, bell crickets, chimes and rain bed** (section 5); cheap and high impact.
8. **Auto exposure and DoF for walk-camera dusk shots** (0.15 and 0.18 post-process modules).
9. **Solari prototype with `SolariLighting` for the pavilion and water**, gated by a flag; point lights not supported in 0.20, so limit to the directional and emissive set. Measure first.
10. **Atmosphere lighting (0.18) tuned for dawn and dusk color** with volumetric fog for mist; already partly in use.
11. **Screen-space reflections rewrite (0.19) tested against `reflect.rs`** for moon and lantern reflection.
12. **Season and snow masks as material parameters** (snow on roofs and lantern caps, autumn tint), since no Bevy-native system exists; treat as project work. Autumn and snow details are UNVERIFIED.

## Open items and next checks

- Confirm Bevy 0.20 SSR, DoF and motion-blur behavior against docs.rs/bevy_post_process/0.20.x (only 0.18 source was read).
- Confirm whether 0.20 has light textures (cookies) and clustered decals in the examples.
- Find the Wohllaib AGS grass talk slides and the Tsushima wind slides if available.
- Find a bell cricket (suzumushi) recording source.
- Measure Solari and OIT cost on the 5070 Ti before any adoption decision; no published numbers for this scene size.
