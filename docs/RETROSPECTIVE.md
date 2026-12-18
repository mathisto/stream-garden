# Stream Garden: retrospective and handoff

Stream Garden was retired on 2026-12-17, after six days of work (2026-12-12 to 2026-12-17). The owner
moved to another project and asked that the code, the research and the lessons survive while the
build output and the workshop scratch go. This note is the entry point for anyone who comes back:
what Stream Garden is, what it does, what we learned, where everything lives and how to pick it up again.
The README remains the full feature and module reference; the dated notes in `docs/research/` hold
the evidence behind each decision.

## What Stream Garden is

A Japanese garden you walk through in first person, built around a mountain stream simulated as
shallow water on the GPU, written in Rust on Bevy 0.20.1 for native Windows. It began as a water lab
after a video about Crimson Desert's rivers: the first goal was water flowing past rocks with sound
that follows the flow. It grew into a whole scene: a koi pond, sakura, maples, a cloud-pruned pine,
clipped azaleas, bamboo, lanterns, raked gravel, a thatched pavilion, a shishi-odoshi, dragonflies,
fireflies, weather, seasons, a full-moon night, and in its last two days a clothed body, a seated
guest and a scripted sword duel with blood in cloth, gravel and water.

At retirement the repository holds about 56,000 lines of Rust in 69 files under `src/`, 52 shaders
in `assets/shaders/`, 49 asset and audio tools under `tools/` (Python and headless Blender), 173
passing tests (23 more ignored as probes or slow checks), and about 50 dated research notes.
The linter, clippy, shows 4 warnings, all old.

## Timeline

| Date | What happened |
|---|---|
| 2026-12-12 | The decisions: Rust and Bevy, native Windows only, a grid shallow-water solver in the style of Chentanez and Müller with particles only for spray. The solver moved to GPU compute the same day, with the CPU solver kept as the reference (`--gpu-check`). Steam Audio gave ray-traced sound. Rock painting, stacking and a spring brush; the settings panel. Stream Garden starts muted and its window opens unfocused, because the owner plays games on the same PC. |
| 2026-12-13 | Sixty-odd short passes turned the stream into a garden: our own sakura, maples, bamboo, pine, shrubs, lanterns, tsukubai and pavilion from headless Blender scripts; the koi pond with a planar mirror; dusk; fireflies; mist; scanned CC0 materials; gravel you can rake; clouds; the koi with their own shoal behavior, rig and skin. |
| 2026-12-14 | Walking, sitting and kneeling; the furin; a physical shishi-odoshi that fills, tips and knocks (the owner called it "ON POINT"). Steam Audio was removed: the river sounded loud, thin and metallic through it. Recorded stream and leaf options replaced the synthesized ones. Volumetric clouds; relief mapping on bark. |
| 2026-12-15 | Demo fixes, dragonflies with real species, lily pads, the pine rebuilt, the dry garden's edge. Then an overnight run of parallel agents in "lanes" on the night plan: full-moon night, stars, haze, dawn, photo mode, night sounds. |
| 2026-12-16 | Two more waves of lanes: highlights, light shafts, rain, wind, seasons, clouds, Solari, DLSS, and a long anti-aliasing study that kept SMAA as the default. The packed-sand moon-viewing cone. |
| 2026-12-17 | The first commit (a baseline of everything so far), then the cloth, water and blood plan in eight phases, each committed: the first-person body, the XPBD kimono, wading and wetness, sand, the blood river, blood in the kimono, the guest in the pavilion and the duel. The kimono's linen weave. A plan for motion capture, not carried out. Retirement. |

## What works

The README's "The garden" and "Layout" sections list every feature and module. In short:

- **Water.** A 384 by 128 shallow-water grid (24 by 8 m, 6.25 cm cells) in GPU compute, two 120 Hz
  substeps per tick, rocks pressed into its bed, a blood dye channel advected with BFECC, a pond on
  its own grid, ripples and wakes, caustics, reflections, foam from the solved velocity.
- **The garden.** Every tree, shrub, lantern, basin, fence, bridge and pavilion is built by our own
  Blender script from CC0 scans; grass, moss and ground shading follow one meadow model; gravel is a
  1 cm height field you can rake, press with your feet and stain.
- **Light and sky.** Bevy's atmosphere with its haze terms corrected, a raymarched cloud slab with
  shadows, dusk, a full-moon night exposed day-for-night, stars, seasons, rain, mist and light
  shafts, a highlight rule that keeps emitters bright without burning out.
- **Life.** Koi that shoal, startle, kiss the surface and crowd a person kneeling at the rim;
  dragonflies of four species; fireflies; petals that float.
- **Sound.** Recorded stream and leaves with live options, synthesized shishi-odoshi, furin,
  footsteps, frogs, crickets, an owl, a bell and koto music, all panned by direction.
- **People.** A MakeHuman body seen from its own eyes, a kimono simulated as XPBD cloth that gets
  wet, carries sand and stains with blood, a guest who breathes, looks at you and returns your bow,
  and a scripted duel that ends in a ragdoll fall.

## What was left open

- **Cloth cost.** One kimono costs 1.8 to 2.7 ms of CPU a frame against a budget of 1.5 ms; two
  standing garments cost 4.2 to 4.8 ms against 3 ms. Phase 2's bars for penetration and stretch
  were also missed, with the reasons in the cloth doc's Status section.
- **The duel.** Only the scripted bout exists. Interactive play (mouse-direction cuts, stances, a
  guard key, an opponent that waits for openings) was never started. The cuts are posed and stiff;
  the fallen body folds into a heap; the cloth has no slit at a cut.
- **Captured motion.** Every motion is posed from code. We planned to replace the walk and the sword
  cuts with motion solved from phone video, and stopped before filming anything. That plan is
  personal, so it is not in the public repository.
- **Owner calls never made.** SMAA or TAA as the default, the night haze look, the warbler's gain,
  the DLSS license. Many sounds were added while the owner played with Stream Garden muted and were never
  heard by them.
- **Rendering.** Relief mapping on bark barely shows at normal distance; self-shadowing relief and
  displaced trunks were planned and not built. Fog under TAA over the reactive river still flickers
  more than under SMAA.

## Lessons

### Bevy 0.20.1

- glTF materials load as `GltfMaterial`. A `Handle<StandardMaterial>` from the `Material0` label
  never loads; convert with `bevy::pbr::gltf::standard_material_from_gltf_material`.
- glTF scenes spawn with `WorldAssetRoot`, not `SceneRoot`. A custom attribute named `_WIND`
  arrives as `WIND` because the glTF loader drops the leading mark.
- `ScatteringMedium::earth` has the haze's scattering and absorption swapped; `main.rs` swaps them back.
- A shadowless volumetric directional light is sorted first and breaks the fog loop, so fog was
  never lit by the sun or moon until `mist::keep_shafts_lit` hid it.
- The transmission node ignores `MainPassResolutionOverride`, so the river vanished under DLSS
  upscaling; `aa.rs` works around it. Worth an upstream issue.
- Contact shadows expect TAA: under SMAA their jitter shows as dither, their default thickness turns
  grass blades into 10 cm walls, and their length stair-steps shadow edges under a low sun.
- Any depth prepass needs the sway shader to sway in the prepass too, or trees draw holes.
- Atmosphere components on a second camera blanked the main camera. Every camera query filters
  `With<MainCamera>`, and the panel's context is pinned to the main camera.
- `MeshRayCast` walks every mesh per ray: 150 ms a frame for the dragonflies, against about 1 ms for
  our own top-down triangle grid.
- The first `Update` has a delta of zero. The koi computed 0/0 and every fish went NaN in every
  interactive run for three passes, while every scripted shot (on a fixed step) looked fine.
  Anything stepped by time must survive `dt == 0`, and scripted shots cannot vouch for real-time
  paths.
- A failed shader only logs a line, and its meshes vanish. Every shot log is grepped for ERROR and
  "failed to process"; an A/B taken with a broken shader is invalid.

### Look and light

- Several "material" problems were something else: the lemon meadow was the distance fog, the moiré
  on the water was a ripple map sheared by its own flow cycle, the navy stone was the darkest scan
  laid in shade, the blocky grass shadows were contact shadows.
- Real moonlight cannot be exposed for without burning out physically lit lanterns, so the night is
  day-for-night: exposure follows 62% of the way and the moon is 160 times too bright.
- Blender material colors are linear; sRGB values typed in export nearly white. Vertex-color detail
  must be coarser than vertex spacing.
- Check the winding of every hand-built mesh. The koi were inside out until `--mesh-audit` existed.
- Use integer hashes in shaders; a sine hash makes blocks at world coordinates.

### Simulation

- Gravel slumps by angle of repose, but narrow rake tines cut grooves steeper than repose, so lanes
  take a 34-degree V profile and the moon-viewing cone needed a packed core that only loose sand
  slides off.
- An explicit spring for floating lily pads blew up on long scripted frames; backward Euler held.
- For cloth, the stretch came from the skinned places, not from too few iterations: a cloth pinned
  to skin inherits the skin's own stretch, which needs a rest pose to fix.
- Every quantity that moves between systems (water in cloth, sand, blood in cloth, blood on gravel,
  blood in the river) keeps books, and a test closes them to a stated tolerance. That caught real
  leaks.

### Sound

- Ray-traced audio was the reason for going native, and we removed it: ten bed emitters on one loop
  at related speeds made a comb filter, and the result sounded metallic. A good recording panned by
  direction beat it.
- Synthesized water and leaves sounded "white noisy, tin canny" and "like dead leaves"; recordings
  with measured targets (energy below 1 kHz, a 1 to 2 kHz centroid) fixed both.
- The shishi-odoshi is the bar: a physical fill-and-tip with sounds driven by its own state.

### People and cloth

- MakeHuman through MPFB2 (CC0 output) beat Quaternius's base characters for a body seen up close.
- A seated body hardly moves, so its cloth can step at 30 Hz; a standing or fighting one needs 60 Hz
  in 12 substeps.
- Sword draws are hard to animate honestly and games cheat (the owner's tip): the blade slides along
  the scabbard's axis, the left hand pulls the scabbard back, and the blade blends onto the grip
  near the end.
- Kurosawa's films are reference only, not a motion-capture source: they are under copyright until
  the end of 2036 in Japan, and the footage would defeat the solvers anyway.

### Working on this PC

- The owner plays games on the same machine. Stream Garden starts muted and unfocused, scripted runs ignore
  input, and Satisfactory holds about 10 GB of the GPU, so benchmarks are noisy: alternate old and
  new builds and take medians of three.
- Parallel agents worked in lane copies under `.scratch/lanes/` with a shared GPU lock and an assets
  folder linked by junction. Lanes must copy a shader to a new name before editing it (one lane once
  broke the live clouds), and a lane's `work/assets` junction must be removed with `rmdir` before the
  lane is deleted, or the delete reaches into the real assets.
- A fixed 1/60 s shot clock (`--fixed-step`) was needed before temporal anti-aliasing could be
  judged fairly, and it made the duel deterministic.
- The repository mixes CRLF and LF files. `sed -i` in git-bash and `cargo fmt` both rewrite line
  endings; edit CRLF files with Python's `newline=''`.
- Commit early. Nothing was committed for the first five days, so there was no `git show HEAD:` to
  compare against, and the first commit is one baseline of everything up to 2026-12-17.

## Where things live

| Path | What | In git |
|---|---|---|
| `src/` | The game, one module per feature; the README's Layout table maps them | yes |
| `assets/shaders/` | WGSL/WESL shaders, read at launch (edit and relaunch, no rebuild) | yes |
| `assets/models/`, `assets/audio/`, `assets/textures/` | Our own built models, sounds and maps | yes |
| `assets/vendor/` | CC0 rocks, recordings and scans fetched by `tools/fetch_assets.py` and `tools/fetch_textures.py` | no |
| `assets/PROVENANCE.csv`, `docs/ASSETS.md` | Where every asset came from and its license | yes |
| `tools/`, `tools/blender/` | Asset builders: Blender scripts, audio synthesis, texture and map makers | yes |
| `docs/research/` | Fifty dated notes, one per decision or feature, with sources | yes |
| `docs/research/2026-12-15-raw-sweeps/` | Six unedited agent sweeps behind the 2026-12-15 and 2026-12-16 notes, moved out of `.scratch/` at retirement | yes |
| `docs/review-2026-12-17.jpg` | Contact sheets of the eight cloth phases, stacked | yes |
| `downloads/` | Source archives for the CC0 fabric scans and the owner's Texturelabs fabric, each with its LICENSE.txt | no |
| `styles/` and `.vale.ini` | The Vale prose style and the project vocabulary | yes |

The Texturelabs fabric (`downloads/texturelabs-fabric_122/`) is free to use but not to redistribute;
nothing made from it is in git, and its derived maps live only in `assets/vendor/`.

## Coming back

1. `python -I tools/fetch_assets.py` and `python -I tools/fetch_textures.py` refill `assets/vendor/`;
   `python -I tools/make_loops.py` rebuilds the sound loops, which are already in git. Weave maps from downloaded scans come
   from `tools/weave_maps.py`.
2. `cargo run --release`. The first build takes several minutes; `target/` was deleted at
   retirement.
3. `cargo test --release` should report 173 passed.
4. Rebuilding the two bodies (`tools/blender/body.py`) needs a Blender user folder with MPFB 2 installed
   from `downloads/mpfb2/` and the MakeHuman system assets from `downloads/makehuman-system-assets/`;
   the folder it names, `.scratch/cloth/blender_user`, was deleted at retirement. The built
   `body.glb` and `guest.glb` are in git, so the game itself does not need it.
5. DLSS needs NVIDIA's SDK, the Vulkan SDK and clang (README, "DLSS (optional)").
6. Read the cloth doc's Status section before touching the body, cloth or duel; it ends with notes
   written for the next phase.

The public copy is <https://github.com/mathisto/stream-garden>. Its history leaves out the capture plan and a
third-party set of Blender how-to files (EL4CTEO's blender-skills 2.0.0, MIT) that earlier commits held.
Many notes point at `.scratch/` for shots and logs; that folder was deleted at retirement, so those
paths are a record of where the evidence was, and no longer lead anywhere.

## Cleanup at retirement

Deleted on 2026-12-17 with the owner's go-ahead: the Cargo `target/` folder (14 GB) and the
`.scratch/` workshop (twenty lane copies with their builds and shots, review renders, backups of
files before each pass, probe shaders and logs). Each lane's `work/assets` junction was removed
first. Kept: everything in git, `downloads/` and `assets/vendor/`, because the game needs the vendor
files to run and the downloads to rebuild the maps.
