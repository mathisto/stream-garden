# Raking the gravel: research and plan

Research done on 2026-12-13 for an interactive karesansui in rill. The owner wants to hold a rake in first person and rake the dry garden's gravel while it reacts. Today the gravel is a static plane with a baked rake pattern (`tools/karesansui.py`, `spawn_garden` in `src/scenery.rs`). The garden is 5.0 m by 2.6 m (`GARDEN_U`, `GARDEN_V`).

The working plan was a height-field granular model on the GPU. The literature and the shipped games support it. The plan needs four refinements: a hysteresis in the repose test, a rake stamp that moves volume instead of deleting it, an integer-exact or symmetric-flux relaxation so volume is conserved, and a single camera with the rake in world space.

## 1. What raked gravel does in the real world

**Material.** Kyoto's raked gravel is called shirakawa-suna: crushed granite, a speckle of white feldspar, grey quartz and black mica, originally dug from the upper Shirakawa River. Quarrying was banned in the late 1950s, so gardeners now use crushed, sieved granite substitutes, and the Portland Japanese Garden reports that substitutes lack the corners and size spread that help the original hold a groove ([Wikipedia, Japanese rock garden](https://en.wikipedia.org/wiki/Japanese_rock_garden)). The one quantitative field survey is Zhang et al. on 166 Kyoto temples (341 gravel areas, over 29,000 m2). Its most common values were a grain size of about 9 mm and a gravel depth of 2 to 5 cm, with areas under 100 m2 ([Zhang, Fukamachi, Shibata, Amasaki, J. Japanese Institute of Landscape Architecture](https://jila-zouen.org/wpdata/wp-content/uploads/2015/04/497.pdf); abstract also at [J-STAGE](https://www.jstage.jst.go.jp/article/jila/80/5/80_437/_article/-char/en)). Maintenance was mostly two to three times a month, so the common claim of daily raking is true at most for a few famous gardens. Commercial guides say 2 to 6 mm; the survey is the better guide, and it matters for the plan below.

**Angle of repose.** Granite is listed at 35 to 40 degrees, and crushed gravel anywhere from 30 to 45 degrees depending on the table ([Wikipedia, Angle of repose](https://en.wikipedia.org/wiki/Angle_of_repose); [Engineering ToolBox](https://www.engineeringtoolbox.com/dumping-angles-d_1531.html)). Sharper grains interlock and give higher angles; rounded beach sand sits lower. Tables give typical ranges, and moisture, fines and drop height move the number. We take 38 degrees as the rake's ridge limit and tune by eye.

**Ridge profile.** We found no measured profile of a raked line. The geometry is simple enough to derive. A tine cuts a trench; the gravel it pushes aside piles between neighboring trenches. Each ridge between two trenches is a triangle whose sides cannot exceed the repose angle. For tine spacing s the crest rises at most (s/2)·tan(38 degrees), about 0.39·s above the trench floor. At s = 5 cm that is about 2 cm, and the trench cannot go deeper than the gravel layer (2 to 5 cm). So a crisp ridge is only a few grains wide. A 9 mm grain is roughly a fifth of the pitch. The crispness of the real thing therefore comes from interlocking angular grains, and a continuum height field will always read slightly softer unless we add a hysteresis (section 3).

**Stroke ends and stones.** The Emergent Mind generative demo shows the geometry we want: near a stone, furrow height is a cosine of the distance to the stone's edge, so the rings are offset curves of the outline, and the rings from nearby stones merge by smooth minimum ([Emergent Mind, zen garden](https://www.emergentmind.com/visualizations/zen-garden)). Its full demo rakes a five-tooth cosine profile along each stroke. This is a procedural look, but it confirms how a person works: the rake follows the stone's outline. Where a stroke starts and stops, the rake displaces gravel forward and to the sides. When the rake lifts, the pile in front stays as a small mound at the end of each furrow. No source we found describes this, and the Sumner model below produces it without extra code.

**Patterns and practice.** The survey lists four patterns: lines, waves, scrolls and checks. The names are samon and hokime ([Wikipedia](https://en.wikipedia.org/wiki/Japanese_rock_garden)). Tofuku-ji is raked in a checkerboard, and Honen-in's monks rake abstract designs and change them about twice a month ([Bowdoin, The Japanese Gardens](https://learn.bowdoin.edu/japanesegardens/elements/sand/sand.html)). Ryoan-ji's monks rake early in the morning before visitors arrive ([Japan Journal](https://www.japanjournal.jp/society/culture/pt20211009394.html)). We could not find a source for the rake's tine count or width, or for the claim that raking is done walking backward. The backward walk is widely repeated and sensible (it erases your own footprints), but treat it as unverified. A commercial Ryoan-ji kit lists a 12.8 cm bamboo rake, which is a toy.

**Design values, not sourced.** Rake head 0.30 to 0.36 m wide, 7 tines at 5 cm pitch, tines 1.5 cm penetration, long wooden handle. Revise if we find a photograph with a scale.

**Reference photos on Wikimedia Commons.** These are the files the Wikipedia article uses for raked gravel; open them at `https://commons.wikimedia.org/wiki/File:<name>`: `Kare-sansui_zen_garden,_Ryōan-ji,_Kyoto_20190416_1.jpg`, `Ryoanji_rock_garden_close_up.jpg`, `Daisen-in3.jpg`, `Toufuku-ji_kaizandou3.JPG`, `Gravel_replica_of_Mount_Fuji_in_the_garden_of_Ginkaku-ji.jpg`. For video, the searches returned [Kyoto Travel's sand-raking experience page](https://kyoto.travel/en/see-and-do/sone_experience.html) and a [commercial stock photo of Zuiho-in's raked sand](https://www.alamy.com/carefully-raked-sand-in-the-zen-garden-of-zuiho-in-temple-kyoto-japan-image3069558.html). We did not find a primary video of a monk raking, and did not watch any.

## 2. Real-time methods

**Sumner, O'Brien and Hodgins 1998.** The ground is a uniform grid whose points are vertical columns, and the grid spacing is chosen for the features (they used 1 cm for bicycle tracks 8 cm wide). Each step runs four stages ([Graphics Interface '98 PDF](https://graphicsinterface.org/wp-content/uploads/gi1998-16.pdf); [proceedings page](https://graphicsinterface.org/proceedings/gi1998/gi1998-16/); journal version in [Computer Graphics Forum 18(1)](https://diglib.eg.org/items/a18f4810-e22f-4f61-971f-e33e29d70ee0)):

1. Collision: lower any column that penetrates the object until it no longer does.
2. Displacement: the removed material, minus a user "compression" fraction, is spread equally among the nearest ring of columns that are not in contact with the object.
3. Erosion: examine every pair of 8-connected neighbors and move material down any slope that exceeds a threshold, with separate "inside slope" and "outside slope" thresholds and a "roughness" that adds irregularity.
4. Optional spray particles.

Five parameters control sand, mud and snow: liquidity (erosion passes per step), roughness, inside slope, outside slope and compression. They limited work to an active region around the objects. A 3-second run on a 1 cm grid took under 2 minutes on a single 1990s MIPS R10000, so the cost is trivial today. What it gets right for us: displaced material lands in a ring beside the tool, which is exactly a ridge. What it lacks: it is serial and scatter-based, and its limits are the height field's: no overhangs and no clumps.

**Onoue and Nishita.** "Virtual Sandbox" (2003, University of Tokyo) kept deposited sand in a height field and lifted moving sand into particles; their 2005 paper added a layered Height Span Map so concave solids can push sand ([Computer Graphics Forum 24(1)](https://diglib.eg.org/handle/10.2312/CGF.v24i1pp051-060); the 2003 work is described in [Benes et al. 2006](https://www.cs.purdue.edu/homes/bbenes/papers/Benes06WSCG.pdf)). We reject the particle layer: a rake never throws gravel. We also reject the span map: a rake's tines are simple vertical probes and the gravel never overhangs. We did not read the Onoue papers themselves, only their abstracts and citations.

**Thermal erosion and slope relaxation on the GPU.** The same slope-relaxation idea appears in terrain work. Jako and Toth moved thermal sediment through virtual pipes between neighbors ([Eurographics 2011 short paper](https://diglib.eg.org/bitstreams/a5c270b1-da1c-498d-bb6d-5fa372ec54e0/download); [CESCG version](https://www.old.cescg.org/CESCG-2011/papers/TUBudapest-Jako-Balazs.pdf)). The scatter version races, because several cells write to one neighbor. Two ways round it are documented. One is an integer buffer with `atomicAdd` ([makeitshaded](https://makeitshaded.github.io/terrain-erosion)). The other is a gather form, where each cell reads neighbors and writes only itself, with swapped buffers. It is deterministic and 4 to 5 times slower in the author's benchmark ([Axel Paris, GPU terrain erosion 2](https://perso.liris.cnrs.fr/aparis/public_html/posts/terrain_erosion_2.html)). Paris moves a fixed amplitude per step rather than a slope-proportional amount, and a fixed amplitude oscillates; we use a proportional flux. A simple avalanche model sets the angle of repose at 34 degrees on a cell grid, sliding grains down the steepest slope ([cond-mat/0403312](https://pdf.arxiv.org/pdf/cond-mat/0403312)).

**Shipped games.**

- **Batman: Arkham Origins (2013).** Objects are rendered from below the surface with an orthographic camera at ankle height into a heightmap of at most 512 by 512, blurred with a 4-tap filter and accumulated with ping-pong textures. Snow refills by subtracting a small value per update. Under 1 ms on PS3 and Xbox 360, 2 to 4 MB. PC adds DX11 tessellation with a minimum height field and a projected displacement, so banks can form. ([GDC 2014 slides](https://www.slideshare.net/colinbb/gdc2014-deformable-snow-rendering-in-batman-arkham-origins); [GDC Vault](https://www.gdcvault.com/play/1020177/Deformable-Snow-Rendering-in-Batman).) Good at trails, cheap. It deletes snow where an object stands and does not move it into ridges, so it cannot make raked ridges.
- **Rise of the Tomb Raider (2015).** A compute-shader and hardware-tessellation technique that does not depend on the original snow mesh ([SIGGRAPH 2015 talk abstract](https://history.siggraph.org/wp-content/uploads/2022/10/2015-Talks-Michels_Labs-R_D-Rendering-Techniques-in-Rise-of-the-Tomb-Raider.pdf); full write-up is the chapter "Deferred Snow Deformation in Rise of the Tomb Raider" in GPU Pro 7, [Taylor and Francis](https://www.taylorfrancis.com/books/9780203705179/chapters/10.1201/b22483-18)). We only read the abstract. Same limit: it sells trails, not conserved piles.
- **Journey (2012/2013).** The sand is a shading achievement (sharpened mipmaps, anisotropic masking, glitter specular, ocean specular), not a simulation of grains ([GDC Vault, Sand Rendering in Journey](https://gdcvault.com/play/1017742/Sand-Rendering-in); [Alan Zucconi's walkthrough](https://www.alanzucconi.com/2019/10/08/journey-sand-shader-1/)). Worth borrowing for grain sparkle, nothing else.
- **Horizon Zero Dawn, Red Dead Redemption 2, Death Stranding, Uncharted 4.** We found no primary source (talk, paper or engineer post) describing their snow or mud, only press coverage. We make no claim about their methods.

**Hobby zen-garden and sand games.** Sand Flag's devlog describes sand as a grid of points with heights that lose height when touched and then stay unstable for 0.5 s ([How the sand works](https://peacefield.itch.io/sand-flag/devlog/268288/how-the-sand-works)). A GitHub demo flows sand node to node by height difference ([SandTest](https://github.com/Synert/SandTest)). Rake & Reflect ([itch.io](https://graphite-lim.itch.io/rake-reflect)) and Zen Box ([itch.io](https://dennismac.itch.io/zen-box)) let a player rake, but we found no write-up of how either one works. Commercial Blender tooling (Zenrake, [Superhive](https://superhivemarket.com/products/zenrake-procedural-zen-garden-patterns)) generates the patterns procedurally. We found no shipped game that conserves volume in a rake simulation, so we are building on the paper and on terrain erosion, not on a game's solution.

**Not chosen.** Particle or MPM sand ([Zhu and Bridson, Animating Sand as a Fluid](https://www.cs.ubc.ca/~rbridson/docs/zhu-siggraph05-sandfluid.pdf)) is accurate but costs far more than a 5 by 2.6 m patch needs, and it has no ridge crispness we cannot get from a height field. A baked or procedural pattern (the current approach, and the Emergent Mind style) cannot react to the player.

## 3. Recommended algorithm

### Grid and storage

- The garden is 5.0 by 2.6 m. A 1 cm cell gives 500 by 260 cells (130,000). A 5 cm pitch is then five cells per period, and a 2 cm ridge is two cells wide at the crest, which reads crisp enough. If shading shows stair steps, 0.5 cm gives 1000 by 520 (520,000 cells, 2 MB) and still costs microseconds. Start at 1 cm.
- Fields: `H` height of gravel above the base layer, f32 (storage buffer, two copies for ping-pong); `M` obstacle and border mask, R8 (stones, moss islands, kerb); a per-cell random threshold jitter, baked once. Output textures: `HeightTex` R32Float for the vertex shader, and `NormalTex` Rgba8 (normal plus a cavity term).
- Initial `H` is a flat layer of 3 cm, inside the 2 to 5 cm the survey found. The current baked ridges can seed `H` once at load.

### Per-frame passes

The existing GPU solver already shows the pattern to reuse: one `PASSES` list of entry points, storage buffers plus `texture_storage_2d` outputs, and compute pipelines queued in `init_pipelines` (`src/gpu.rs` around lines 137 to 345; `assets/shaders/swe.wgsl`). Add `assets/shaders/gravel.wgsl` and a `src/gravel.rs` in that shape.

1. **Stamp (rake).** Uniforms: rake head pose this frame and last frame, tine positions, tine bottom height `T` (rest level minus penetration, clamped to the base), and a "down" flag. For each cell, take the distance to the swept segment of each tine between last and current pose (a capsule sweep; at 1.5 m/s the head moves 2.5 cm per frame, so a point stamp would leave gaps). Where the cell is inside a tine and `H > T`, remove `r = H - T`. Clamp rake speed to about 1.2 m/s in rake mode, which is also how a person rakes.
2. **Deposit.** Move what was removed; never delete it. Following Sumner, deposit `r` equally into the ring of cells just outside the tine's footprint (one to two cells wide), biased to the sides and the leading edge. Use a compression of 1.0 (a rake loosens gravel slightly, so an optional 1.05 dilation is a feel parameter, off by default, and then the volume check must allow for it). Implementation: cells accumulate removals and deposits in an `atomic<i32>` delta buffer in micrometer units, then a resolve pass adds the delta to `H`. Integer addition is order independent, so the result is deterministic and exact. Quantize each source's split so the weights sum to its removal, giving the remainder to one cell.
3. **Relax, repeated 6 to 8 times per frame.** Gather form with ping-pong buffers. For each cell and each 8-connected neighbor `n` at distance `d` (cell size, or sqrt(2) times it): let `dh = H_c - H_n`. If `dh > tan(phi_hi)·d`, flux out is `alpha · (dh - tan(phi_lo)·d)`, else zero. The neighbor evaluates the same pair and gets the opposite sign. Net change is inflow minus outflow, each thread writing only its own cell. Cells with the obstacle mask set neither send nor receive.
   - `phi_hi = 38` degrees, `phi_lo = 34` degrees. This is the hysteresis: a slope up to `phi_hi` is left alone, and once exceeded it relaxes to `phi_lo`. It is stateless (no flag buffer), so ridges that the stamp leaves at up to 38 degrees stay crisp, while an overshoot slumps cleanly. Real piles also show a gap between the angle at which an avalanche starts and the one where it stops; we did not fetch a primary source for the size of the gap, so the 4 degrees is a starting guess.
   - `alpha = 0.1` for 8 neighbors keeps the total outflow below the cell's excess, which is the stability limit; do not raise it above 1/8.
   - Per-cell threshold jitter of 5 percent on `tan(phi_hi)` (Sumner's roughness) keeps ridges from looking machine-cut.
   - 6 to 8 iterations is enough because the slope violations the stamp creates span two to three cells. If a heap near the rake ever outruns the relaxation, raise the count only for the active region, or let it settle over a few frames (Sumner's liquidity parameter).
   - The whole grid is about one million cell updates per frame, so skip Sumner's sparse active region.
4. **Pack.** Write `HeightTex` and `NormalTex` (central differences of four neighbors, plus cavity as `H` minus a 3 by 3 blur).

### Volume conservation

The stamp and deposit are exact by construction in integer units. Relaxation uses pair-symmetric fluxes, so each transfer is subtracted in one cell and added to the other, and the sum drifts only by float rounding. Check it the way the repo checks the water solver: add `rill --gravel-check` that runs a CPU reference of the relax pass from one state and compares it with the GPU, and sums `H` before and after 10,000 frames of scripted raking. Acceptance: relative drift under 1e-5 with dilation off. If the drift is larger, store `H` as fixed-point `i32` and do the relax flux in integers as well.

### Obstacles

- **Stones and moss islands.** Rasterize each stone's footprint, plus moss, into `M` from the same data `spawn_garden` and `karesansui.py` use. Masked cells are walls: they exchange nothing in relaxation, and the stamp is zeroed there. Dilate the mask by the tine radius for the rake's reach, so tines stop at the stone and the player rakes around it by following its outline, as in the real garden. Stones should sit slightly proud of the gravel so a ridge ending against one looks right.
- **Border and kerb.** Mark the outer ring as walls. Gravel then piles against the kerb, which is what happens in the real thing.
- **Optional help.** Offer a rake-assist toggle that snaps tine paths to offset curves of a stone's outline (the Emergent Mind rule: furrow `cos(2π·d/s)` of the distance `d`). Leave it off by default; the owner asked for raking, not generating.

### Rendering

- **Geometry.** The current gravel mesh is 101 by 53 vertices (5 cm). Replace it with a 1 cm grid (500 by 260, about 130,000 vertices, 260,000 triangles) displaced in the vertex stage from `HeightTex`, using a material extension on `StandardMaterial` in the style of the existing custom shaders (`water_vertex.wesl`, `sway.wesl`). The displacement must also run in the prepass and shadow vertex stage, or shadows will fit the flat plane.
- **Shading.** Normals from `NormalTex`, multiplied by the existing granite detail normal and a high-frequency sparkle term from Journey's approach (sharpened mip, glitter specular). Darken troughs with the cavity term. A cheap sun-direction march of 8 to 16 steps through `HeightTex` gives soft contact shadows on the ridges, which the shadow map at this scale cannot.
- **Fallback.** If the extension path hits a Bevy 0.20 limitation, keep the 5 cm mesh and render the ridges with normals plus parallax only. Close up at eye height that will show flat silhouettes.
- **Detail grain.** The sim stops at 1 cm; a tiled grain texture (grain 9 mm) supplies everything below it.

### Parameters at a glance

| Parameter | Value | Basis |
|---|---|---|
| Cell size | 1.0 cm (0.5 cm option) | Sumner used 1 cm for 8 cm features; our ridge pitch 5 cm |
| Gravel layer | 3 cm | Survey: 2 to 5 cm |
| Grain size | 9 mm (render detail only) | Survey, most common |
| Repose, start and stop | 38 and 34 degrees | Granite 35 to 40 degrees |
| Relax flux alpha, iterations | 0.1, 6 to 8 | Stability limit 1/8 |
| Tine count, pitch, penetration | 7, 5 cm, 1.5 cm | Design, unsourced |
| Compression | 1.0 | Conservation |
| Rake speed cap | 1.2 m/s | Design |
| Threshold jitter | 5 percent | Sumner roughness |

## 4. First-person rake in Bevy 0.20

**Version check.** rill is on Bevy 0.20.1. We confirmed these exist for 0.20.1: `MeshRayCast` ([docs.rs](https://docs.rs/bevy/0.20.1/bevy/picking/mesh_picking/ray_cast/struct.MeshRayCast.html), needs the `bevy_picking` and `mesh_picking` features, which rill's `default-features = false` list does not enable). The `first_person_view_model` example is on bevy.org with current paths (`bevy::camera::visibility::RenderLayers`, `bevy::light::NotShadowCaster`), but the page does not state its version, so compile it against our tree before relying on it ([example page](https://bevy.org/examples/camera/first-person-view-model/); [introducing PR](https://github.com/bevyengine/bevy/pull/13828)). The 0.19 to 0.20 migration guide was still a draft when we looked ([guide](https://bevy.org/learn/migration-guides/0-19-to-0-20/)), so re-check cursor-grab names (`CursorOptions` with `grab_mode` and `visible`, per [0.18.1 docs](https://docs.rs/bevy/0.18.1/bevy/window/struct.CursorOptions.html) and the [0.18 mouse_grab example](https://docs.rs/bevy/0.18.0/src/mouse_grab/mouse_grab.rs.html)).

**Recommended: one camera, rake in world space.** The official example uses two cameras (world at 90 degrees fov, view model at 70 degrees on `RenderLayers::layer(1)` with `order: 1`) so the held model has its own field of view and never clips into walls. That does not suit rill, for three concrete reasons found in the code:

1. The main camera carries `Atmosphere`, `AtmosphereSettings`, `AtmosphereEnvironmentMapLight`, `DistanceFog`, `Bloom`, `Tonemapping::AcesFitted`, `ScreenSpaceTransmission` and `Exposure` (`src/main.rs` around lines 534 to 566). A second camera needs its own copy of some of these, or the rake renders with different fog, exposure and tonemapping.
2. At least seven systems use `Single<..., With<Camera3d>>` or a `Camera3d` query (`main.rs`, `moon.rs`, `scenery.rs`). A second `Camera3d` breaks every `Single`.
3. The rake must touch the gravel and sink into it. A view-model layer draws over the world with no depth against it, so tines would never be hidden by a ridge.

So: spawn the rake as an ordinary entity and move it each frame to a pose computed from the camera (a rig entity that follows the camera transform with a spring, offset about 0.35 m down, 0.5 m right, 0.6 m forward, and a lowering pose when the rake is "down"). It gets real depth, fog, shadows and exposure. If clipping into fence or stone proves a problem, add a thin `RenderLayers` second camera later and fix the `Single` queries with a marker component such as `With<MainCamera>`, which is a small refactor worth doing anyway.

**Where the tines land, no ray cast needed.** The gravel is a level terrace (`spawn_garden` sets one `level`), so the tine plane is the rest level of the gravel minus the penetration depth; the compute stamp reads `H` itself. The rake rig only needs the garden's level and the rake's xz position, which are already known. For a reticle or a ghost rake on a stone-free spot, intersect the camera ray with the plane `y = level`; that is two lines of math. Skip `MeshRayCast` and its feature flags unless we later need to pick stones.

**Switching modes.** rill's camera already has `FreeCamera` (the `free_camera` feature; `main.rs` line 566, `walk_speed: 3.0`). Add a `RakeMode` resource toggled by a key (and gamepad button). On enter: remove or disable `FreeCamera` (check its fields in 0.20 for an `enabled` flag before choosing), lock and hide the cursor, clamp the camera to a eye height of about 1.5 m on the garden's level and inside a walk box around the garden, set walk speed to 1.0 m/s, and spawn the rake rig. On exit: restore the saved camera transform, the cursor and `FreeCamera`. Mouse look uses `AccumulatedMouseMotion` like the example, with pitch clamped. Left mouse (or trigger) lowers the rake. Mouse motion with the rake down drags it, and the head's speed cap applies.

## 5. What we adopt and what we reject

**Adopt:** the Sumner displacement ring and erosion with an inside/outside threshold (as the hysteresis); the gather-form, double-buffered relaxation (Paris and Jako-Toth) for determinism and no atomics in relaxation; integer atomics only for the stamp's deposits; a grid at 1 cm because the paper shows that works for tool marks; Journey's sparkle tricks for shading; a CPU reference check as `--gpu-check` already does for water.

**Reject:** particle or MPM sand (cost, no payoff); Onoue's particle layer and Height Span Map (no throwing, no overhangs); the Batman and Tomb Raider heightmap-subtraction technique (deletes volume, so no piles or ridges); Paris's fixed-amplitude step (oscillates); a second camera with a view-model layer (breaks the atmosphere stack and the `Single<..., With<Camera3d>>` queries); `MeshRayCast` (not needed on a level terrace); procedural pattern generators as the main mechanism (they do not react).

**Prior art check.** No shipped game or open tool we found does exactly this (raked, volume-conserving gravel, first person). Rake & Reflect and Zen Box exist, but we found no description of their method.

## 6. Risks

- **Grain size versus cell size.** A 9 mm grain against a 1 cm cell and a 5 cm pitch means the continuum assumption is at its edge. Ridge crispness depends on the hysteresis and on shading, so a first prototype should test 1 cm and 0.5 cm cells side by side with one fixed rake path.
- **Vertex displacement through Bevy's prepass and shadows.** Needs the extended material's vertex shader in all three passes. We have not built it on 0.20; prototype this first because it decides whether we render with real displacement or with normals only.
- **Volume drift.** Float flux sums drift slowly. The `--gravel-check` test will show whether f32 is enough.
- **Tool feel is unsourced.** Tine count, spacing, penetration and rake speed are design values. The sound and haptics of the stroke matter more to feel than the ridge shape; reuse the audio stack once the simulation reports a per-frame moved volume (a cheap readback, or a reduction in the pack pass).
- **Sparse sources on technique.** No primary source on rake dimensions, the backward walk or the avalanche hysteresis size. Tune by eye against the Commons photos.

## Sources

- Sumner, O'Brien and Hodgins, Animating Sand, Mud, and Snow: <https://graphicsinterface.org/wp-content/uploads/gi1998-16.pdf>, <https://graphicsinterface.org/proceedings/gi1998/gi1998-16/>, <https://diglib.eg.org/items/a18f4810-e22f-4f61-971f-e33e29d70ee0>
- Onoue and Nishita, An Interactive Deformation System for Granular Material: <https://diglib.eg.org/handle/10.2312/CGF.v24i1pp051-060>
- Benes et al., on Virtual Sandbox: <https://www.cs.purdue.edu/homes/bbenes/papers/Benes06WSCG.pdf>
- Jako and Toth, Fast Hydraulic and Thermal Erosion on GPU: <https://diglib.eg.org/bitstreams/a5c270b1-da1c-498d-bb6d-5fa372ec54e0/download>, <https://www.old.cescg.org/CESCG-2011/papers/TUBudapest-Jako-Balazs.pdf>
- GPU terrain erosion write-ups: <https://makeitshaded.github.io/terrain-erosion>, <https://perso.liris.cnrs.fr/aparis/public_html/posts/terrain_erosion_2.html>
- Cell-based avalanche model (34 degree repose): <https://pdf.arxiv.org/pdf/cond-mat/0403312>
- Zhu and Bridson, Animating Sand as a Fluid: <https://www.cs.ubc.ca/~rbridson/docs/zhu-siggraph05-sandfluid.pdf>
- Batman: Arkham Origins snow: <https://www.slideshare.net/colinbb/gdc2014-deformable-snow-rendering-in-batman-arkham-origins>, <https://www.gdcvault.com/play/1020177/Deformable-Snow-Rendering-in-Batman>
- Rise of the Tomb Raider snow: <https://history.siggraph.org/wp-content/uploads/2022/10/2015-Talks-Michels_Labs-R_D-Rendering-Techniques-in-Rise-of-the-Tomb-Raider.pdf>, <https://www.taylorfrancis.com/books/9780203705179/chapters/10.1201/b22483-18>
- Journey sand: <https://gdcvault.com/play/1017742/Sand-Rendering-in>, <https://www.alanzucconi.com/2019/10/08/journey-sand-shader-1/>
- Hobby sand and zen-garden projects: <https://peacefield.itch.io/sand-flag/devlog/268288/how-the-sand-works>, <https://github.com/Synert/SandTest>, <https://graphite-lim.itch.io/rake-reflect>, <https://dennismac.itch.io/zen-box>, <https://superhivemarket.com/products/zenrake-procedural-zen-garden-patterns>, <https://www.emergentmind.com/visualizations/zen-garden>
- Shirakawa-suna and karesansui: <https://jila-zouen.org/wpdata/wp-content/uploads/2015/04/497.pdf>, <https://www.jstage.jst.go.jp/article/jila/80/5/80_437/_article/-char/en>, <https://en.wikipedia.org/wiki/Japanese_rock_garden>, <https://learn.bowdoin.edu/japanesegardens/elements/sand/sand.html>, <https://www.japanjournal.jp/society/culture/pt20211009394.html>, <https://kyoto.travel/en/see-and-do/sone_experience.html>, <https://www.alamy.com/carefully-raked-sand-in-the-zen-garden-of-zuiho-in-temple-kyoto-japan-image3069558.html>
- Angle of repose: <https://en.wikipedia.org/wiki/Angle_of_repose>, <https://www.engineeringtoolbox.com/dumping-angles-d_1531.html>
- Bevy: <https://bevy.org/examples/camera/first-person-view-model/>, <https://github.com/bevyengine/bevy/pull/13828>, <https://docs.rs/bevy/0.20.1/bevy/picking/mesh_picking/ray_cast/struct.MeshRayCast.html>, <https://bevy.org/learn/migration-guides/0-19-to-0-20/>, <https://docs.rs/bevy/0.18.1/bevy/window/struct.CursorOptions.html>, <https://docs.rs/bevy/0.18.0/src/mouse_grab/mouse_grab.rs.html>
