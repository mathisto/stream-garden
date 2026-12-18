# Clouds, light shafts and atmospheric beauty for the Japanese garden scene

Research sweep, 2026-12-15. Target: Rust/Bevy 0.20 scene with a physically based raymarched atmosphere, a horizontal-disc cumulus slab (1.5 to 2.7 km, Horizon Zero Dawn method), no temporal reprojection, clouds ending 9 degrees above the horizon, a tiled light cookie for cloud shadows, Bevy VolumetricFog only inside river-mist FogVolume boxes, and SMAA.

Sources were read as web pages or search excerpts. No files were downloaded. Where a claim rests only on a search excerpt, it is marked **(excerpt)**. Where I could not confirm a claim, it is marked **(unverified)**.

## Verification notes

- **Bevy PR #26253 (volumetric clouds):** I could not find this PR in search results. Its status in 0.20 or 0.21 is unverified. Check the bevyengine/bevy PR list directly.
- **Bevy 0.20 release notes:** The page at https://bevy.org/news/bevy-0-20/ covers Solari, ReSTIR (now optional and off by default) and Solari support for `Atmosphere` on cameras. It has no section on fog, clouds or god rays. The 0.18-to-0.19 migration guide says `Atmosphere`, `ScatteringMedium` and related types moved from `bevy_pbr` to `bevy_light`, and that `Atmosphere` is now spawned as an entity with `Transform` controlling scale. Check the 0.19-to-0.20 guide for any further moves.
- **Bevy `FogVolume` and `VolumetricFog` API:** The docs.rs path I tried returned 404. The Bevy examples page confirms that `VolumetricFog` sits on the camera, `FogVolume` is a separate entity scaled by `Transform`, and `VolumetricLight` is a marker that needs shadow maps enabled. Whether a fog volume can be made very large, or whether a global fog without a volume is possible, is unverified. Test it in code.

---

## 1. Volumetric clouds

### 1.1 Nubis lineage (Guerrilla Games; Schneider)

**What it is.** Andrew Schneider's Nubis system began with the 2015 Horizon Zero Dawn talk (weather map, Perlin-Worley shape and detail noise, Beer-Lambert light march, dual-lobe Henyey-Greenstein phase, Wrenninge multiple-scattering octaves). The 2017 Nubis talk described the Decima authoring pipeline. The 2022 talk "Nubis, Evolved" extended the system with superstorms, internal lightning and a flying-through-clouds mode. The 2023 talk "Nubis Cubed" moved to a voxel-based representation.

**What the sources say about the newer work:**
- 2022: "performant and detailed results at 1080p resolution without the use of temporal upscaling." Schneider says temporally upscaled clouds "struggle with fast motion and lighting effects." He describes a "near-zero-cost method for internal lighting in clouds." (https://www.guerrilla-games.com/read/nubis-evolved)
- 2023: The system is a "voxel-based volumetric cloud renderer." It uses "compressed signed distance fields" for ray march acceleration and "fluid simulation" for modeling. It moved away from the 2.5D methods of the 2015 and 2017 talks. The page gives no millisecond numbers and no treatment of powder or multiple-scattering detail. The "dark edges and inner glow" lighting it mentions is the closest thing to a powder analogue. (https://www.guerrilla-games.com/read/nubis-cubed)
- Full slides: https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-NubisEvolved-NoVideos.pdf and https://advances.realtimerendering.com/s2023/Nubis%20Cubed%20(Advances%202023).pdf. The fetch tool hit its 10 MB limit on both, so I did not read them. They are the next read for the lighting and reprojection details.

**Why it matters here.** The current scene already uses the Horizon method. The 2022 and 2023 work shows the next step is better lighting cost and internal structure, not a different sky model.

**Cost and difficulty.** Medium to high. The voxel and SDF path is a rewrite of the cloud representation. Internal lighting is a cheap add-on to the existing march.

### 1.2 Temporal reprojection and reduced-resolution cloud rendering

**What it is.** Earlier cloud renderers traced clouds at quarter resolution each frame and filled the rest from reprojected history. Toft, Bowles and Zimmermann (2016) take a different route: fewer steps (their claim: "visually similar results with 1/16 the number of steps"), jittered start offsets, analytic integration, and TAA to remove the resulting noise. They give no millisecond numbers. (https://arxiv.org/abs/1609.05344, read as an abstract page)

**Why it matters here.** The scene uses SMAA, not TAA. A cloud-only history buffer with its own reprojection is therefore needed if the current march is to get cheaper or less noisy. Adding TAA to the whole frame is a separate, larger decision. Note that Schneider's 2022 talk argues against temporal upscaling of clouds at 1080p, so the choice is not clear-cut. Either option needs the scene's motion vectors and history rejection to work at cloud altitude.

**Cost and difficulty.** Medium. Quarter-resolution tracing with temporal reconstruction is the standard route. Expect ghosting on fast-moving clouds unless history is rejected aggressively.

### 1.3 Frostbite physically based sky and clouds (Hillaire, 2016 and 2020)

**2016 talk.** "Physically Based Sky, Atmosphere & Cloud Rendering" at the SIGGRAPH 2016 PBS course. The slides cover sky, sun, clouds and the aerial-perspective link. (https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/s2016_pbs_frostbite_sky_clouds.pdf, PDF; not read due to size, cited from search excerpt **(excerpt)**)

**2020 paper.** "A Scalable and Production Ready Sky and Atmosphere Rendering Technique," Eurographics Symposium on Rendering / Computer Graphics Forum (DOI 10.1111/cgf.14050). It uses low-resolution lookup tables that keep high-frequency detail, plus a multiple-scattering LUT. It is the method in Unreal Engine's Sky Atmosphere. (https://diglib.eg.org/handle/10.1111/cgf14050) The paper states that soft shadows from clouds and area-light penumbrae are where "ray marching still has a definite advantage." (excerpt)

**Note.** The 2020 work is about the sky and aerial perspective. It is not a cloud method.

**Why it matters here.** The current sky is already a physically based atmosphere, so the 2020 LUT approach is the baseline it should be checked against. The paper's stated limitation (no soft volumetric shadows from the LUT) explains why the scene needs a separate shadow path for clouds.

**Cost and difficulty.** The 2020 method is medium and already available in Bevy. The fit question is whether the cloud and sky lighting are consistent.

### 1.4 Unreal Engine 5 volumetric clouds

Epic's documentation covers the pieces the scene is missing. (https://dev.epicgames.com/documentation/unreal-engine/volumetric-cloud-component-in-unreal-engine)

- **Cloud shadows and light shafts.** "Enabling Cast Cloud Shadows on an atmospheric light allows for the cloud volume to shadow scene elements and to cast sunlight shafts (also called God Rays) within the atmosphere." (excerpt from the same docs page)
- **Two shadow modes.** Ray-marched shadows and Beer shadow maps. Epic says Beer shadow maps are "usually enough for clouds viewed from the ground."
- **Shadow resolution.** The Cloud Shadow Map Resolution Scale "drives the resolution and performance cost of the sunlight shafts." A tighter Cloud Shadow Extent around the camera sharpens the shadow map.
- **Aerial perspective on clouds.** The Volumetric Cloud component has Rayleigh and Mie aerial-perspective start and fade distances, so distant clouds take on the sky's haze.

**Why it matters here.** This is the same architecture the scene needs for its cloud-shadow problem. The current cookie does not match the visible clouds. A Beer shadow map rendered from the same density field, projected from the sun, fixes that. The aerial-perspective fade on clouds is cheap and would help depth.

**Cost and difficulty.** Shadow map: medium (one extra march pass per frame, possibly reduced rate). Aerial perspective on clouds: low.

### 1.5 Red Dead Redemption 2 (Bauer, SIGGRAPH 2019)

The talk exists and its slides are on the SIGGRAPH Advances 2019 course page. I could not read them. Hillaire's 2020 slides list the RDR2 approach among the games that use volumetric sky clouds, and note that soft volumetric shadows from clouds are not handled by the sky LUT. (https://blog.selfshadow.com/publications/s2020-shading-course/hillaire/s2020_pbs_hillaire_slides.pdf, excerpt **(excerpt)**)

**Status.** Method details unverified. The 2019 course page is the next read.

### 1.6 Microsoft Flight Simulator 2020 and 2024

Reported facts only. PC Gamer covered the cloud update. 80.lv reports that the clouds are lit by the sun and built from 32 layers. A flight-sim guide says both versions use three-dimensional volumetric clouds. I did not find a GDC session on the cloud method.

- https://www.pcgamer.com/flight-simulators-volumetric-clouds-are-stunning-in-new-images-and-in-motion
- https://80.lv/articles/microsoft-flight-simulator-2020-redefining-game-production/

**Why it matters here.** The layered approach is a useful reference for the cirrus and altostratus question below. The 32-layer claim is secondhand.

### 1.7 Powder effect

Beer's powder term, also called the Schneider powder effect, brightens the edges of a cloud when viewed with the sun behind it. It is an extra term on the light march: `1 - exp(-2 * d)` multiplied into the in-scatter. The original formulation is in the 2015 Horizon Zero Dawn deck (http://advances.realtimerendering.com/s2015/The%20Real-time%20Volumetric%20Cloudscapes%20of%20Horizon%20-%20Zero%20Dawn%20-%20ARTR.pdf). I did not read the slide text, so the exact form, including the `1 - exp(-2 * d)` shape I have in mind, is **unverified** in this sweep. A Blender community study reports the same edge-brightening behavior (https://blenderartists.org/t/cloud-rendering-in-cycles-study-using-the-horizon-zero-dawns-volume-rendering-techniques/1392665/2, excerpt **(excerpt)**).

**Cost and difficulty.** Low. One multiply in the light march.

### 1.8 Cloud-to-atmosphere aerial perspective

Hillaire's 2020 LUT is the standard way to apply sky haze to distant objects. The same transmittance can be applied to cloud samples at their distance from the camera. Unreal's per-cloud Rayleigh and Mie fade distances are the model (section 1.4).

**Cost and difficulty.** Low.

### 1.9 Cloud shadows on the atmosphere (light shafts in the sky)

The scene has none today. Unreal's cast-cloud-shadow mode produces sky light shafts. Hillaire's 2020 slides say the sky's high frequencies come from the horizon and from volumetric shadows, and that the LUT cannot represent soft volumetric shadows. The 2023 HPG paper on hybrid volumetric shadows addresses this gap with a view-aligned near-field grid plus world-space caching (https://diglib7.eg.org/bitstream/handle/10.2312/hpg20231136/055-064.pdf, title and exact method unverified).

**Cost and difficulty.** Medium to high, depending on whether shafts are drawn in the sky only or through the whole atmosphere.

### 1.10 Cloud types beyond cumulus

- **Cirrus and altostratus as 2D layers.** The standard route is a 2D cloud texture on a shell above the cumulus slab. Flight-sim and Nubis-style skyboxes use this. No specific sources read beyond the MSFS layer note above.
- **Moonlit clouds.** The same march lit by the moon with a dimmer, bluer color temperature. Unreal treats the moon as an atmospheric light. No source read in detail.

### 1.11 Bevy implementations

- **evroon/bevy-volumetric-clouds (MIT).** A Horizon-style Bevy plugin. Versions: Bevy 0.18 uses crate 0.2.x, Bevy 0.17 uses 0.1.x. Limits from its README: no integration with Bevy's atmosphere (it uses a simple sky function), clouds drawn on a skybox that ignores the depth buffer (visible only from ground level), and cloud resolution fixed at 1920x1080. Useful as a reference implementation. It is not a drop-in. (https://github.com/evroon/bevy-volumetric-clouds)
- **Bevy PR #26253.** Not verified (see verification notes).
- **Bevy design proposal (HackMD).** A unified `VolumetricPlugin` that merges `AtmospherePlugin` and `VolumetricFogPlugin`, with a `VolumetricMedium` component (presets `EarthAtmosphere` and `Clouds`) and a proposal for a volumetric shadow map. It is an unfinished proposal and links tracking issue bevyengine/bevy#18151. (https://hackmd.io/@bevy/SyaDBESi1l)

---

## 2. Crepuscular rays and god rays

### 2.1 Screen-space radial blur (Mitchell, GPU Gems 3 ch. 13)

**What it is.** Render the sun as white and occluders as black, then apply a parameterized radial blur toward the sun's screen position and add it over the scene. Mitchell suggests rendering the effect at reduced resolution and blurring. Parameters: exposure, decay, density. (https://developer.nvidia.com/gpugems/GPUGems3/gpugems3_ch13.html)

**Why it matters here.** The sun is visible in the frame at dawn and dusk. A radial blur gives visible shafts from tree and roof edges at low cost. It does not respond to the mist volumes, so it complements rather than replaces them.

**Cost and difficulty.** Low. One fullscreen pass at half resolution, plus a mask pass with the occluders. Easy to add in Bevy as a post-process.

### 2.2 Froxel volumetric fog (Wronski, AC4, SIGGRAPH 2014; Hillaire, Frostbite 2015)

**What it is.** Light the scene into a camera-aligned 3D grid (froxels), integrate in-scatter along the view ray in a compute pass, and sample the grid when shading. The 2014 SIGGRAPH talk "Volumetric Fog: Unified, Compute Shader Based Solution to Atmospheric Scattering" is the reference. (https://www.advances.realtimerendering.com/s2014/wronski/bwronski_volumetric_fog_siggraph2014.pdf) The GDC 2014 AC4 deck covers the pipeline. (https://bartwronski.com/wp-content/uploads/2014/03/ac4_gdc.pdf)

**Why it matters here.** Bevy's `VolumetricFog` is a froxel-style implementation. Its cost is dominated by the number of froxel slices and the density resolution, not by scene complexity. Limiting it to mist boxes keeps the cost down; a global volume costs more.

**Cost and difficulty.** Medium. Bevy already has it. The open question is whether a large or global `FogVolume` gives shafts over the whole garden (see section 2.6).

### 2.3 Epipolar sampling (Engelhardt and Dachsbacher, 2010)

**What it is.** Place ray-march samples along epipolar lines from the light's projected position, and concentrate them at depth discontinuities. The paper targets single-scattering shafts from a sun or textured light. (https://www.doi.org/10.1145/1730804.1730823, with the PDF at https://faculty.digipen.edu/~gherron/references/References/LightEffects/VolumetricLighting/espmss10.pdf; read as search excerpt **(excerpt)**). The idea goes back to Max (1986).

**Why it matters here.** Komorebi through a canopy is a textbook case: sharp shadow edges, sparse in-scatter, and a need for many samples only where the light meets the air. Epipolar sampling is well suited to that. The implementation is substantial and does not fit the existing Bevy volumetric pipeline without a custom pass.

**Cost and difficulty.** High to implement. Low to run once built.

### 2.4 Ray-marched shadow maps in the atmosphere (UE, Hillaire 2020)

See section 1.9 and section 1.4. Unreal's Cast Cloud Shadows and Beer shadow maps, plus Hillaire's note that sky LUTs cannot carry soft volumetric shadows.

### 2.5 Komorebi and canopy light shafts

The practical options, in order of cost:
1. A sun-facing shadow map from the canopy, sampled in a froxel fog volume (the existing Bevy path with `VolumetricLight` on the sun).
2. Mitchell radial blur from the sun's screen position (section 2.1).
3. Epipolar sampling (section 2.3).

The third option is the only one that gives sharp shafts at canopy scale without a dense froxel grid.

### 2.6 Getting shafts into Bevy 0.20 without a `FogVolume` box

Possibilities, from the sources read:
- A large `FogVolume` with `Transform::from_scale` covering the garden. The Bevy example scales one volume uniformly by 35. Whether a very large scale is safe for the froxel grid is unverified. Test it and profile.
- `DistanceFog` has a `directional_light_color` term for sun-tinted haze. It is screen-space, not volumetric, so it cannot make shafts. The field name is from memory and was not re-read this session (**unverified**).
- The 2026 Bevy proposal (section 1.11) would merge atmosphere and fog into one volumetric system. It is not shipped.

**Cost.** Froxel cost scales with the grid's footprint and slice count. Expect a cost step when the volume covers the view, not only the mist.

---

## 3. Other atmospheric beauty for a garden

### 3.1 Height fog and haze layering

Height fog is a density falloff with altitude. Layered haze (a thin low band, a thicker band near the ground) gives depth to the distant hills. Bevy's `FogVolume` with a height-varying density texture is one route. The Frostbite and Unreal approaches (section 1.3, 1.4) are the references. Aerial perspective on distant geometry (Hillaire 2020) is the physically based baseline.

**Cost.** Low to medium. Mostly tuning.

### 3.2 Morning mist

The river mist is already a `FogVolume`. Extending the same volume to a low ground layer over the pond gives morning mist. Cost is the froxel cost of the box size. The 2023 HPG hybrid shadow paper (section 1.9) is relevant if the mist should cast soft shadows.

### 3.3 Rain and wet surfaces

Lagarde's work on wet environments is the reference. He notes that most engines just darken diffuse and boost specular, and argues for a physically based model where a wet surface is nearly a mirror under clear sky, with dual-layer water. (https://www.fxguide.com/?p=43362, excerpt **(excerpt)**). Tatarchuk's 2006 SIGGRAPH rain course covers puddles as reflection impostors with GPU ripple simulation from raindrop splashes. (https://advances.realtimerendering.com/s2006/Chapter3-Artist-Directable_Real-Time_Rain_Rendering_in_City_Environments.pdf, excerpt **(excerpt)**)

**Why it matters here.** A wet garden after rain is the strongest single improvement for the mood of the scene. It depends on surface work, not on the atmosphere.

**Cost and difficulty.** Low for darkened diffuse and boosted specular with a wetness mask. Medium for puddles with ripples.

### 3.4 Rainbows, fog bows, glories and halos

- **Approximate Mie phase (Jendersie and d'Eon, SIGGRAPH 2023 talk).** Blends Henyey-Greenstein and Draine phase functions to match about 95% of the Mie phase function for water droplets. It does not produce the back-scattering peaks behind fog bows and glories. (https://research.nvidia.com/labs/rtr/approximate-mie/publications/approximate-mie.pdf, excerpt **(excerpt)**)
- **Mie-based real-time atmosphere (Schneegans et al., Eurographics 2024).** Physically based Mie for planets and Earth. Whether it covers fog bows is unverified. (https://diglib.eg.org/handle/10.1111/cgf15010)
- **Riley et al., Eurographics Symposium on Rendering 2004.** "Efficient Rendering of Atmospheric Phenomena" targets rainbows, halos and glories directly. Older, but the closest match. (https://unpaywall.org/10.2312%2FEGWR%2FEGSR04%2F375-386, search excerpt **(excerpt)**)

**Practical route.** A rainbow is a sun-behind-viewer effect after rain. A cheap approach is an analytic rainbow band in the sky lookup, gated by the sun angle and a rain or mist factor. Fog bows need the back-scattering term, which the approximate Mie fit lacks.

**Cost.** Low for an analytic rainbow. Medium for a phase-function-based fog bow.

### 3.5 Sun glints and lens effects

Keep these restrained. A small bloom on water glints and a faint lens flare at the sun are fine. Large anamorphic flares read as game UI in a garden. No sources read on this topic beyond general practice.

### 3.6 Bevy-native reminder: atmosphere occlusion

Bevy 0.18 added atmosphere occlusion, so the procedural sky lights scene objects directly and sunlight warms near the horizon. The release notes say it "works seamlessly with volumetric fog." (https://bevy.org/news/bevy-0-18/, excerpt **(excerpt)**; PR #21383 by @mate-h). The scene should already have this on 0.20, but it is worth checking that the garden's sun light uses it.

---

## 4. Ranked shortlist: 10 most impactful additions

Ranked by visual impact per unit of cost, given the current scene.

1. **Cloud shadow map from the same density field, replacing the light cookie.** Fixes the clearest mismatch. Adopt Unreal's Beer shadow map mode (section 1.4). Cost: medium.
2. **Aerial perspective on clouds, with Rayleigh and Mie fade distances.** Gives the slab depth and tints distant clouds with sky haze (section 1.8). Cost: low.
3. **Cloud-only temporal reconstruction on quarter-resolution tracing, with its own history buffer.** Lets the march get cheaper or cleaner, independent of SMAA (section 1.2). Cost: medium. Test ghosting on fast clouds first.
4. **Full dome coverage: extend past the 9-degree cutoff, and add 2D cirrus or altostratus layers above the slab.** Removes the visible horizon edge and adds cloud types (sections 1.10 and 1.11). Cost: low to medium.
5. **Global or very large froxel fog for shafts over the garden.** Test whether a large `FogVolume` is safe in Bevy 0.20 and profile the froxel cost (section 2.6). Cost: medium, with a step increase when the volume covers the view.
6. **Powder term in the light march.** One multiply, edge brightening, visible on cloud tops and sun-facing edges (section 1.7). Cost: low.
7. **Mitchell radial blur for sun-in-frame glare at dawn and dusk.** Cheap, screen-space, works without any volume (section 2.1). Cost: low.
8. **Wet-surface shading with a rain wetness mask, then puddles.** Strongest mood gain after rain (section 3.3). Cost: low for diffuse and specular, medium for puddles.
9. **Approximate Mie phase for clouds and mist.** Replaces dual-lobe Henyey-Greenstein with a fit that matches Mie more closely (section 3.4). Cost: low to medium. It does not add fog bows.
10. **Analytic rainbow in the sky after rain, gated by sun angle and mist factor.** A cheap signature effect (section 3.4). Cost: low.

Not on the list for now: epipolar komorebi (section 2.3). It is the right answer for canopy shafts but high to build, and the froxel-plus-shadow-map route should be tried first.

---

## Source index

- Nubis, Evolved (Guerrilla, 2022): https://www.guerrilla-games.com/read/nubis-evolved
- Nubis Cubed (Guerrilla, 2023): https://www.guerrilla-games.com/read/nubis-cubed
- SIGGRAPH 2022 Advances, Nubis Evolved slides: https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-NubisEvolved-NoVideos.pdf
- SIGGRAPH 2023 Advances, Nubis Cubed slides: https://advances.realtimerendering.com/s2023/Nubis%20Cubed%20(Advances%202023).pdf
- Horizon Zero Dawn cloudscapes (SIGGRAPH 2015): http://advances.realtimerendering.com/s2015/The%20Real-time%20Volumetric%20Cloudscapes%20of%20Horizon%20-%20Zero%20Dawn%20-%20ARTR.pdf
- Nubis authoring (SIGGRAPH 2017): https://advances.realtimerendering.com/s2017/Nubis%20-%20Authoring%20Realtime%20Volumetric%20Cloudscapes%20with%20the%20Decima%20Engine%20-%20Final%20.pdf
- Toft, Bowles, Zimmermann, Optimisations for Real-Time Volumetric Cloudscapes (2016): https://arxiv.org/abs/1609.05344
- Frostbite PBS sky and clouds (SIGGRAPH 2016): https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/s2016_pbs_frostbite_sky_clouds.pdf
- Hillaire, A Scalable and Production Ready Sky and Atmosphere Rendering Technique (EGSR 2020): https://diglib.eg.org/handle/10.1111/cgf14050
- Hillaire, SIGGRAPH 2020 PBS course slides: https://blog.selfshadow.com/publications/s2020-shading-course/hillaire/s2020_pbs_hillaire_slides.pdf
- Hybrid volumetric shadows (HPG 2023): https://diglib7.eg.org/bitstream/handle/10.2312/hpg20231136/055-064.pdf
- Unreal Engine, Volumetric Cloud component: https://dev.epicgames.com/documentation/unreal-engine/volumetric-cloud-component-in-unreal-engine
- Unreal Engine, Sky Atmosphere component: https://dev.epicgames.com/documentation/unreal-engine/sky-atmosphere-component-in-unreal-engine
- Microsoft Flight Simulator clouds (PC Gamer): https://www.pcgamer.com/flight-simulators-volumetric-clouds-are-stunning-in-new-images-and-in-motion
- Microsoft Flight Simulator clouds (80.lv): https://80.lv/articles/microsoft-flight-simulator-2020-redefining-game-production/
- Bauer, RDR2 sky (SIGGRAPH 2019): slides not read; see the SIGGRAPH Advances 2019 course page
- Bevy 0.18 release notes: https://bevy.org/news/bevy-0-18/
- Bevy 0.20 release notes: https://bevy.org/news/bevy-0-20/
- Bevy 0.18 to 0.19 migration guide: https://bevy.org/learn/migration-guides/0-18-to-0-19/
- Bevy volumetric fog example: https://bevy.org/examples/3d-rendering/volumetric-fog/
- Bevy atmosphere and volumetric unification proposal (HackMD): https://hackmd.io/@bevy/SyaDBESi1l
- evroon/bevy-volumetric-clouds: https://github.com/evroon/bevy-volumetric-clouds
- Mitchell, GPU Gems 3 ch. 13: https://developer.nvidia.com/gpugems/GPUGems3/gpugems3_ch13.html
- Wronski, Volumetric Fog (SIGGRAPH 2014): https://www.advances.realtimerendering.com/s2014/wronski/bwronski_volumetric_fog_siggraph2014.pdf
- Wronski, AC4 GDC 2014: https://bartwronski.com/wp-content/uploads/2014/03/ac4_gdc.pdf
- Engelhardt and Dachsbacher, epipolar sampling (2010): https://www.doi.org/10.1145/1730804.1730823
- Lagarde, wet environments (fxguide): https://www.fxguide.com/?p=43362
- Tatarchuk, rain in city environments (SIGGRAPH 2006): https://advances.realtimerendering.com/s2006/Chapter3-Artist-Directable_Real-Time_Rain_Rendering_in_City_Environments.pdf
- Jendersie and d'Eon, approximate Mie phase (SIGGRAPH 2023): https://research.nvidia.com/labs/rtr/approximate-mie/publications/approximate-mie.pdf
- Schneegans et al., Mie atmosphere (EG 2024): https://diglib.eg.org/handle/10.1111/cgf15010
- Riley et al., atmospheric phenomena (EGSR 2004): https://unpaywall.org/10.2312%2FEGWR%2FEGSR04%2F375-386
