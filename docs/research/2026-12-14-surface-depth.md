# Surface depth: what Crimson Desert does, and what rill can do (2026-12-14)

The owner watched Next Level Game Art's breakdown of Crimson Desert's walls and asked whether a pipeline could give
rill's surfaces the same depth. His complaint is specific: the trunks look "like a flat photograph pasted onto a
cylinder". This note records what the video and its sources say, what Nanite does, what rill has today, and the
plan we recommend. Research only: no Rust, shader or asset changed. VERIFIED means we read it in rill, in the
installed Bevy 0.20.1 source, or on the cited page today.

## Summary

The trunks look flat for three reasons, and the fix for each is different:

1. **The outline is a 12-sided polygon.** Sakura and maple trunks over 10 cm radius have 12 sides and a ring every 16 to
   20 cm (`ring_sides` and `P["step"]` in `tools/blender/sakura.py`; VERIFIED). No shader fixes an outline. Real
   geometry does: denser rings, displaced by the bark's own height map at export.
2. **The crevices are not dark.** The bark material has a color photo and a normal map, roughness fixed at 0.88, and
   no height or occlusion (`bark_material` in `sakura.py`; VERIFIED). A normal map shades slopes but never casts a
   shadow, so the deep furrows of old cherry bark never go dark. Self-shadowing parallax mapping fixes this, and
   every practitioner we read says it is what sells the depth.
3. **Nothing moves with the view.** A height-driven relief march shifts the texture with the eye, so ridges hide the
   furrows behind them.

**We already own measured height maps for almost everything.** Poly Haven ships a photogrammetry height map
(`*_disp_2k.jpg`) with each scan, and `tools/fetch_textures.py` downloaded them: sakura bark, Japanese hackberry
bark (the maples), pine bark, thatch, Japanese cedar bark and planks, hinoki planks, moss wood, weathered and gray
planks, tiger rock (VERIFIED: the files are in `assets/vendor/textures/`). rill uses none of them. The textures we
generate ourselves (bamboo culm, the shrubs' leaf canopy, the raked gravel) can write an exact height map from the
same code that draws them. An AI depth estimator is needed only for a source with no height at all, and today that
is none of the surfaces the owner is looking at.

**Recommended path, cheapest first:**

1. **Measure first.** Turn on Bevy's built-in relief mapping on the bark and the thatch with the existing height maps
   (inverted: Bevy wants white for deep). It costs a few lines and shows how much of the gap a stock march closes.
2. **Geometry for the outlines.** Give `sakura.py` and `pine.py` a displaced trunk: more sides and rings near the
   ground, each vertex pushed out along its normal by the bark height map at its UV. Real geometry gets correct
   silhouettes, real shadow-map shadows and correct depth for SSAO and mist, with no shader work.
3. **A rill depth material** (the Crimson Desert part): a `MaterialExtension` fragment shader with a relief march,
   a second march toward the sun for soft self-shadows, and a pixel depth offset written to `frag_depth`, so SSAO
   and anything else that reads depth sees the relief. It would be used on the thatch, timber, planks, stone and the shrubs' canopy, where
   surfaces are flat enough for parallax to hold.
4. **Heights from our own generators** for the culm, leaves and gravel.

## 1. Crimson Desert, as the video tells it

Source: Next Level Game Art, "The 'Fake' Geometry of Crimson Desert: How it Really Works", 13:29, 2026-05-05
(https://www.youtube.com/watch?v=44PT8XRZRGA). Its auto-generated captions would not load in our browser, so this
is from the description, the chapter list and the comment thread; the description is detailed.

- The author pulled Crimson Desert's stone walls and buildings into 3ds Max: they are **low-poly meshes**.
- The detail comes from **screen-space displacement** (SSDM). After the geometry pass, a shader marches each pixel
  through a height map along the view vector and **rewrites the depth buffer**, which gives self-occlusion and, at
  edges, silhouettes.
- **The height map drives the look**, more than the color photo: it decides the shadows and the occlusion.
- The tells of a screen-space effect: wobble, clipping glitches, and the effect fading out near the screen edges.
  People in the comments add that it softens under upscaling (fewer pixels to march) and sharpens with supersampling.
- Pearl Abyss has not documented the technique. The 80.lv interview below says community research confirmed SSDM;
  a Russian write-up (shazoo.ru, 2026-04-15) reports developers naming parallax mapping with offset limiting and
  silhouette POM; PC Games Hardware's review found one object truly tessellated. The likely answer is a mix, with a
  screen-space march doing most of the work.

Related: TechArtAlex's recreation as a full-screen displacement buffer pass, which also fades at the screen edge
(https://www.patreon.com/TechArtAlex/posts/screen-space-171617266).

## 2. Practitioners on convincing parallax

Source: 80.lv, "How to Create Rich Surface Details Like Crimson Desert Using POM Silhouettes", interview with the
Surface Forge author, 2026-06-01
(https://80.lv/articles/how-to-create-rich-surface-details-like-crimson-desert-using-pom-silhouettes).

- **Self-shadowing is what sells it.** Without a second march along the light direction, POM "looks flat". The light
  direction must be taken into tangent space after any UV rotation, or shadows point the wrong way.
- **Keep the height scale conservative** and let shadows carry the depth; large depth exposes artifacts first.
- **Silhouettes:** mask pixels whose displaced UV leaves the face's 0-1 UV range. This needs clean per-face UVs, so it
  suits walls and planks. It cannot apply to a wrapped cylinder, which has no edge to cut.
- **Layer geometry and POM:** real displacement for the big shapes, POM for the fine dark crevices.
- **Cost:** POM costs steps times pixels covered, predictable and independent of mesh complexity. With TAA the step
  count can be dithered per pixel; rill uses SMAA, not TAA, so we scale steps with the view angle instead.
- **Distance fade inside the shader saves nothing**; the shader still runs. Switch materials by distance instead.

Background: Tatarchuk, "Practical Parallax Occlusion Mapping with Approximate Soft Shadows" (SIGGRAPH 2006,
https://advances.realtimerendering.com/s2006/Chapter5-Parallax_Occlusion_Mapping_for_detailed_surface_rendering.pdf),
the origin of soft self-shadowed POM; GPU Gems 3, chapter 4 (relief mapping, and silhouette fins on curved meshes,
https://developer.nvidia.com/gpugems/GPUGems3/gpugems3_ch04.html); Dachsbacher and Tatarchuk, "Prism Parallax
Occlusion Mapping with Accurate Silhouette Generation" (SI3D 2007).

## 3. Nanite for comparison

Nanite is Unreal Engine 5's virtualized geometry: meshes of millions of triangles, split into clusters, streamed
and drawn at roughly one triangle per pixel. Since 5.3 it can also tessellate and displace at runtime from a height
map ("Nanite tessellation"), with a fade below a screen-size threshold; the documentation still calls this
experimental, and forum reports note that displacement scales with the object and can break culling
(https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-virtualized-geometry-in-unreal-engine). Real
geometry gives it true silhouettes and real shadows. Its cost is memory and geometry work that varies with
the mesh, the trade the video says Crimson Desert avoided.

Bevy 0.20 has a Nanite-like path, `MeshletPlugin` (the `meshlet` feature): VERIFIED experimental, Vulkan and Metal
only, with limits on the materials it can draw. Not worth it for rill: our scene is small and its triangle counts
are modest, so plain dense meshes do the same job.

## 4. Parallax in Bevy 0.20 (VERIFIED in `bevy_pbr-0.20.1`)

- `StandardMaterial::depth_map` with `parallax_depth_scale`, `max_parallax_layer_count` and
  `ParallaxMappingMethod::{Occlusion, Relief { max_steps }}` (steep parallax plus a binary search).
- **Its depth map is inverted**: "white represents bottom and black the top". Poly Haven's height maps are the
  opposite, so we invert them once at build time.
- Its own documented limits: it "will look weird on bent/non-planar surfaces"; the pixel's depth does not move, so
  fog and SSAO ignore the relief; the silhouette stays the real geometry's. There is no self-shadowing.
- WGSL lets a fragment shader write `@builtin(frag_depth)`, and Bevy's prepass already writes it
  (`prepass.wesl`), so a material extension can offset depth in both the prepass and the shadow pass. Writing depth
  turns off early depth testing for that material, which matters on large surfaces and little on trunks.
- wgpu has no hardware tessellation stage, so runtime displacement would mean compute-generated geometry. For a
  fixed garden, displacing at export in Blender is simpler and free at runtime.

## 5. rill's surfaces today (VERIFIED)

| Surface | Mesh | Maps used | Height available |
|---|---|---|---|
| Sakura and maple trunks | 12/8/6/4/3-sided rings by radius, 16 to 20 cm apart (`sakura.py`) | color, normal | `sakura_bark`, `japanese_hackberry_bark` disp |
| Pine trunk | `pine.py` rings | color, normal | `pine_bark` disp |
| Thatch, timber and posts of the azumaya | `azumaya.py`, baked 2048 px | color, normal, roughness | `thatch_roof_angled`, cedar, hinoki disp |
| Bridge deck | `bridge.glb` | color, normal, roughness | planks disp |
| Lanterns, basin (granite) | glTF | color, normal, roughness | none downloaded |
| Bamboo culms, fence, shishi-odoshi | procedural culm texture (`culm.py`) | color, normal, roughness | generator can write it |
| Clipped shrubs (karikomi) | `leaves.py` canopy texture | color, normal, roughness | generator can write it |
| River rocks | photo-scanned meshes | color, normal, ARM | real geometry already |

## 6. Plan in detail

**Step 1, measure.** Add `depth_map` (inverted Poly Haven height, blurred one pixel as Bevy's docs advise) to the
bark and thatch materials, `Relief { max_steps: 5 }`, depth scale tuned to a centimeter or two of real relief.
Shoot the same frames with and without it: camera 6 (the koi pond under the far-bank sakura), a `--view` close to
one trunk, and camera 10 (the azumaya). This tells us whether the stock march is enough on flat surfaces and how badly it fails on the trunks.

**Step 2, displaced trunks.** In `sakura.py` and `pine.py`: for the trunk and the first limbs only, raise the side
count (24 to 32 near the base) and the ring density (a ring every 3 to 5 cm in the lower two meters), sample the bark
height map at each vertex's UV, and move the vertex along its normal by `height * relief`, with relief of 1 to 2 cm
for cherry and 3 to 4 cm for the pine's plates. Recompute normals, keep the normal map for the fine grain, and keep
the wind weights. A 3 m trunk at 32 sides and 4 cm rings is about 2,400 quads (about 4,800 triangles): small for the
handful of near trees. Far trees keep their low meshes.

**Step 3, the rill depth material.** A `MaterialExtension` on `StandardMaterial` (the same mechanism as
`trees::SwayExt`):

- relief march along the view ray in tangent space, steps scaled by the grazing angle (no TAA to dither for us);
- a short march from the hit point toward the sun for soft self-shadowing, the main win;
- pixel depth offset to `frag_depth` in the main pass and the prepass (which also draws the shadow maps), so SSAO
  and shadows cast onto the bark see the relief; lighting still uses the vertex's world position, so the cloud-shadow
  cookie does not;
- a height-derived cavity term darkening furrows in ambient light, since sun shadows alone leave shade-side bark
  flat;
- materials swapped by distance on the CPU, not faded in the shader.

It would be used on the thatch, timber, planks, granite and the shrubs' canopy, and on the trunks for the fine detail
that the displaced geometry does not carry.

**Step 4, generated heights.** `culm.py`, `leaves.py` and the gravel already know the shape they draw: node ridges,
leaf layers, raked grooves. Each writes a height map beside its color and normal.

**AI depth estimation, only as a fallback.** The game-asset-pipeline skill's ledger has a measured baseline (height
from blurred luminance, normals by Sobel) and Marigold (prs-eth, Apache-2.0) as an untried candidate. Neither is
needed for the surfaces above; a measured height map beats an estimated one.

## What we rejected, and why

- **Nanite-style virtual geometry (Bevy meshlets):** experimental, material limits, and solves a scale problem we do
  not have.
- **A full-screen SSDM pass like Crimson Desert's:** it needs every material's height in a screen buffer and still
  fails at screen edges and under upscaling. Per-material relief gives the same result on our few surfaces.
- **UV-bounds silhouette clipping on trunks:** a wrapped cylinder has no UV edge to clip. Geometry handles trunk
  outlines.
- **AI-generated height for scanned textures:** we already have the measured maps.

## 7. Step 1 measured (2026-12-14, evening)

We built step 1 as `src/relief.rs` with `tools/relief_maps.py`, and shot each view with relief on and off.

- **What it does.** Bevy's `Relief { max_steps: 5 }` march, 24 layers at grazing angles, on six materials: the
  bark of `sakura_a`, `sakura_b`, `maple_a`, `maple_b` and the pine, and the azumaya's thatch. The far trees stay
  flat. Depth at a gain of 1: cherry 1.5 cm, maple 0.6 cm, pine 3 cm, thatch 4 cm. The thatch height is a new
  `height` bake in `tools/blender/azumaya.py`. We ran it into `.scratch` and checked that the roof's triangles and
  UVs match the shipped `azumaya.glb` exactly, so the shipped model did not change.
- **Switches.** The panel's "Surface relief" box and "Relief depth" slider (0 to 4 times), and `--no-relief` and
  `--relief-gain` on the command line. Both reach the swaying copies of the bark that `trees::sway_trees` makes.
- **Result at measured depth: barely visible.** Close to the pine trunk, the plates read slightly crisper with
  relief on. On the cherry trunk and the thatch, both in shade in these views, we could not tell the frames apart.
- **Result at four times the depth: the march works but smears.** The pine's plates shift visibly. Toward the
  trunk's outline the texture stretches sideways, the artifact Bevy's documentation warns of on bent surfaces.
- **What no setting gives: dark furrows.** The march moves the texture but never darkens the furrows. In shade,
  where most of the bark and the near side of the roof sit in late-afternoon light, it has nothing to show.

Conclusion: step 1 confirms the plan's order of payoff. The depth the owner is missing comes from shadow and
occlusion inside the surface (step 3's self-shadow march and cavity term) and from real geometry at the outline
(step 2). The stock march stays as the base those build on. It is on by default at a gain of 1, where it is
harmless; its GPU cost is not yet measured.

Shots: `.scratch/relief/` (`pine_triple.png` is 4x, 1x and off side by side; `roof3_pair.png`,
`sakura_pair.png`).
