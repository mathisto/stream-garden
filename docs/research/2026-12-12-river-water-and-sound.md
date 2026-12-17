# River water and sound: prior art (2026-12-12)

Why this lab exists: two breakdowns of Crimson Desert's rivers (Pearl Abyss, BlackSpace engine)
made the case that live simulation beats hand-painted flow maps. This note records what we read,
what we took and what we left.

## What Pearl Abyss has said

Only that the engine combines an FFT ocean with a shallow-water simulation, presented at GDC 2025.
No talk, slides or paper on the solver have surfaced.

- [GamesRadar on the BlackSpace showcase](https://gamesradar.com/games/open-world/at-a-ridiculously-detailed-showcase-of-the-open-world-engine-behind-the-rpg-crimson-desert-i-asked-a-ridiculously-detailed-question-about-water-and-all-hell-broke-loose)
- [80.lv on BlackSpace tech](https://80.lv/articles/pearl-abyss-demonstrated-crimson-desert-s-blackspace-engine-tech-advancements)

## The two videos

- David O'Reilly (former Rockstar river artist, RDR2), "Why Crimson Desert's Water Tech Is
  Next-Level", <https://www.youtube.com/watch?v=RtpajrHsckQ>. The primary source. Honest that it
  is inference from footage.
- Next Level Game Art, "Crimson Desert's 250K Particle Water Simulation Is Insane",
  <https://www.youtube.com/watch?v=Q2whUVDcs7I>. Follows O'Reilly's video point for point.

Observations from O'Reilly that shaped the build:

| Observation | What we did |
|---|---|
| Water seeks level; rivers are pools and drops, never a "sloppy ribbon" (5:38) | Step-pool bed generator (`src/bed.rs`) |
| Banks that fight the water get overrun by a sim (20:30) | `Sim::escaped_cells` counts water outside the channel mask |
| Flow drags along the banks; fastest mid-channel (25:30) | Manning bed friction in the solver |
| Standing waves where shallow fast water meets deep (24:30) | Flux-form upwind scheme, which captures hydraulic jumps |
| Sim settles from a default state (17:00) | 20 s warm-up before the first frame |
| Objects only disturb the sim while moving (8:00) | Noted for floating objects, not built yet |
| Coarser sim when the camera stops (17:30) | Not copied; looks like a bug or a cheap LOD |
| Waterfalls are VFX, not sim (8:50) | Same plan when we add falls |

The "250,000 particles" figure is attributed to Pearl Abyss in both videos without a citation.
It fits SPH-based shallow water (Solenthaler et al. 2011), where 2D particles carry the water
height. We started on a grid instead; particles stay an open alternative.

## Solver

Adopted: grid shallow-water equations with semi-Lagrangian velocity advection and upwind,
outflow-limited height fluxes, after Chentanez and Müller. Particles only for spray, later.

- [Raging Rapids Rides, Chentanez and Müller (SIGGRAPH)](https://history.siggraph.org/?p=149345)
- [Müller, heightfield fluid notes](https://matthias-research.github.io/pages/publications/hfFluid.pdf)
- [80.lv on real-time river rendering, Uncharted 4 notes](https://80.lv/articles/river-editor-water-simulation-in-real-time/)

Rejected for now: the virtual-pipe model (no advection, so no eddies behind rocks), and a GPU
compute solver. The CPU solver is simpler to change and gives free readback for sound and floating
objects; we move it to WGSL once the model settles or the grid outgrows the CPU.

## GPU port (2026-12-12)

The CPU solver cost 3.2 ms a substep on four threads, which held the app to 28 to 42 fps. We
moved it to compute shaders following Bevy 0.20's own `gpu_readback` and
`compute_shader_game_of_life` examples: the state lives in `ShaderBuffer` assets, the passes run
as a render-graph system before the camera, and `ReadbackOnce` returns the state to the CPU ten
times a second for sound and the HUD.

- Adopted: one entry point per CPU stage, writing to a scratch buffer and copying back, so each
  pass reads exactly what its CPU twin reads. `--gpu-check` then matches the CPU to 1e-4 m/s
  after 240 substeps.
- Adopted: the vertex shader reads the surface from a storage texture, so the mesh never changes.
- Deferred: fusing passes and ping-ponging buffers instead of copying. A substep costs 0.24 ms,
  mostly per-dispatch overhead, so this would help only if we raise the grid resolution or the
  substep count.

## Rendering

Flow-map texture advection (two phases, half a cycle apart) driven by the simulated velocity,
foam from the simulation, Bevy screen-space transmission for refraction. Bevy's `bevy_water` only
renders waves, so it did not fit.

The owner's first verdict on the look (2026-12-12): a moire pattern or an oil sheen on top, the
currents not behaving like water. Screenshots showed why. The ripple map was the gradient of 24
sine waves, which draws even, fingerprint-like rings; the flow then sheared those rings into
marbled swirls over a 1.6 s cycle, and the map had no mip chain, so it shimmered at distance.
What we changed:

- The ripple map is now layered gradient noise, warped, with a full mip chain, plus a foam lace
  (Worley cell edges) and a slow noise channel.
- The flow cycle is 0.8 s and staggered from place to place by that slow noise, as Valve did for
  Portal 2 ([Vlachos, "Water Flow in Portal 2", SIGGRAPH 2010](https://alex.vlachos.com/graphics/Vlachos-SIGGRAPH10-WaterFlow.pdf)),
  so the river does not pulse in step. The 50/50 point of the blend keeps its contrast.
- Pools keep only a share of the ripples; fast water gets all of them.
- Where the ripple map is finer than a pixel, roughness rises instead.
- Water under 1.5 cm deep is not drawn, and the surface is cut where the blended depth crosses
  that line. Films over rock tops had hung sheets of surface down the rock faces.

- Under a rock, the drawn surface carries on at the level of the water within five cells, where
  that level is above the bare ground. The solver's bed is solid up to a rock's top, so the gap
  under an overhanging rock had shown the ground through it, which the owner read as an X-ray.
- The foam lace is soft-edged and broken into patches; a hard threshold had drawn it as crisp
  white cracks.
- The warm-up is 50 s. Run longer on the CPU, the pools kept filling until about 45 s, when the
  outflow reached the 533 L/s coming in and the volume held at 19.3 m3; with 12 s, every early
  screenshot showed a river still rising.

- A cell beside the drawn water without water of its own takes the level of the water next to
  it, so the fading depth cuts the edge flat. Kept to its own ground height, it pulled the mesh
  down into a sheer wall, drawn as a pale shard at a rock's foot. Under a rock the level comes
  from the nearest ground water, weighted by the inverse fourth power of distance, so a pile
  that dams the river does not blend the pools on either side into a step. On a five-rock pile
  this cut the drawn/undrawn cliffs from about 20 to 7 and the steps at the rock's edge from 24
  to 13.
- A cell under a rock with no ground water within five cells sinks under the bare ground; left
  under the rock's top, it spiked up into the rock (the owner's "ferrofluid"). A puddle on a
  rock's top more than 4 cm above the water around it is not drawn.

- Whitewater on steep drops. Where the mesh normal tilts past a slope sine of 0.3 (about 17
  degrees, steeper than any standing wave here), the surface fades to foam, full by 0.7. It is
  held at 0.8 of solid foam so the lace streaks it, and it is rougher and bumpier than calm
  water; as smooth solid white it read as plastic. The "Whitewater" slider sets it (0 is off).
  The drops it whitens are steps of 20 to 40 cm that the solver puts between neighboring cells
  where water pours over a pile or a step, which drew as glass shards.

Still open: a spring pond in a hollow of the bank spills down the steep cut bank as a glassy
sheet; the outline of the water around a pile is jagged at the 6 cm cell size; and the owner saw a cliff of water on a
bank with no rocks, not yet reproduced from the reference cameras (the HUD now shows the camera
position so a screenshot locates it).

## Editing and the panel (2026-12-12)

- Rocks land on what is under them (`Rock::settle`, between the highest and the average height
  under the footprint), so drops stack and a dragged line builds a dam. A new rock is pressed
  into the bed alone; erasing re-presses only the square around the removed rock. A full press
  took 21 to 34 ms with 100 to 136 rocks, which painting at several rocks a second could not
  afford.
- Springs are a per-cell source term in the height update, on the CPU and the GPU alike;
  `--gpu-check` now runs with a spring by the side edge and still matches.
- The side edges of the strip are open: past them lies dry ground at the edge cell's height, so
  spring water that reaches them runs off. They were walls, and water piled against them.
- The panel uses [`bevy_egui`](https://crates.io/crates/bevy_egui) 0.43.2, the release for
  Bevy 0.20 (no advisories on OSV or GitHub on 2026-12-12). Bevy's own widget set would have
  needed far more code for the same sliders.

## Sound

The Steam Audio notes below are history: it came out on 2026-12-14 (see the next section).

- Propagation (built 2026-12-12): Steam Audio 4.8.1 through
  [`bevy_audionimbus`](https://crates.io/crates/bevy_audionimbus) 0.2.1, which runs
  [audionimbus](https://github.com/MaxenceMaire/audionimbus) 0.17 on simulation threads of its
  own and adds a Firewheel node, `SteamAudioNode`, that plays as a seedling sample effect. It is
  three weeks old with one author, so we read its 3.5k lines before taking it (no network, file
  or process calls; one documented `unsafe impl Sync`), and the owner approved it. We left out
  `bevy_steam_audio` 0.3.0-rc.1 because it pins Bevy 0.18 and seedling 0.7, and writing our own
  node on audionimbus because it would repeat what `bevy_audionimbus` already does.
- The acoustic scene (`src/acoustics.rs`) is the bed with rocks pressed in at 12.5 cm, split into
  a reflective channel and absorbing banks, plus the valley at 2 m. The water surface is left out.
- What went wrong first, found from the live output with a peak meter on the main bus
  (`--pan-check`): every emitter played silent. Its gain sat in a seedling `VolumeNode` effect, and
  `get_effect_mut` reported two matching effects, so the gain stayed at its spawn value of zero.
  The only audible sound was a flat stereo bed loop, the same wherever the listener stood. The
  gain now lives in Steam Audio's `direct_gain`, and the bed is six positioned emitters. Turning
  in place from the low camera now swings the balance between the ears by 12.3 dB, against
  0.0 dB with Steam Audio switched off (B).
- Reflections are off. `--audio-check` renders a click through a fresh processor per emitter.
  Six renders per chute, 25 ms apart, found the impulse response empty in most renders and once
  returned garbage 27 dB above the direct sound. `bevy_audionimbus` documents that the reflections
  pass rewrites each impulse response in place while the audio thread reads it, so we read this
  as that race. The first measurement of reflections (7 to 16 dB under the direct sound) happened
  to land between passes. Raising `max_sources`, or limiting reflections to the seven chutes,
  did not change it. Steam Audio's parametric reverb, or a copy of each impulse response per
  pass, would avoid the race; both need changes inside the crate.
- One unexplained outlier: in about ten click tests, the nearest chute's direct sound read once
  +7.2 dB instead of -3.8 dB. The live meter has shown no such spike.
- Playback: [`bevy_seedling`](https://docs.rs/bevy_seedling) 0.9 (Firewheel).
- Generation: recorded loops whose gain follows the simulated agitation. Procedural bubble
  synthesis is the later goal: [van den Doel](https://www.cs.ubc.ca/~kevinlb/LCI/03/vandendoel-040312.html)
  and [Sounding Liquids (Moss et al.)](https://gamma.cs.unc.edu/SoundingLiquids/soundingliquids.pdf),
  which coupled bubble sound to a shallow-water brook.

## Plain panning and a gentle brook (2026-12-14)

The owner heard the river as loud, empty, stringy and metallic, and asked to drop the ray-traced
audio for plain directional sound and a gentle stream recording. What we changed and why:

- The metallic ring was most likely comb filtering, from the layout rather than the recording.
  About ten bed emitters played the same 40 s loop at five playback speeds (`0.92 + 0.04 (n % 5)`)
  and all started together, so beds five apart played identical noise in step. Identical
  broadband noise heard from several directions sums into a spectrum of evenly spaced notches,
  which the ear hears as a pitched, hollow ring ([comb filter](https://en.wikipedia.org/wiki/Comb_filter)).
  The HRTF filters on top of it made each copy differently colored. The two chute loops were 12 s
  and 26 s long, short enough to hear repeat.
- Steam Audio is gone: the crate, `acoustics.rs`, the B toggle and `phonon.dll`. Every positioned
  sound now goes through seedling's `SpatialBasicNode` (Firewheel 0.15): equal-power left-right
  panning (with `panning_threshold` 0.7, a sound hard to one side still reaches the far ear 13 dB
  down), level falling as 1/r past 1 m, and a gentle one-pole muffle with distance ([source](https://docs.rs/firewheel-nodes/0.15.0/firewheel_nodes/spatial_basic/struct.SpatialBasicNode.html)).
  A `Gain` component carries each sound's own gain to its panner. Seedling's `hrtf` feature is
  off too.
- The recording: [TRP, "Brook, Stream, flowing water, close, gentle"](https://freesound.org/people/TRP/sounds/567730/),
  CC0, 4 min, a small forest stream close-miked with a spaced pair. We took Freesound's public
  high-quality preview (Vorbis, 48 kHz stereo, 192 kb/s), since the original needs a login. We
  measured eight CC0 candidates from Freesound's "gentle stream brook" search (band shares, tonal
  peaks between 1.5 and 8 kHz as a sign of birdsong, level swing). It was the only one long
  enough for two different 110 s loops with plenty of body (42% of its energy at 300 Hz to 1 kHz)
  and no birdsong; its level holds within 4 dB over four minutes. AudioPapkin's "Little river"
  had more body (52%) but lasts 46 s; Hano van Dalen's creek is 42% rumble under 300 Hz and has
  birds; the 7 min Cornwall brook is mostly hiss above 1 kHz, with birds. One faint rumble near
  35 s, likely a car on the road nearby, is under a 70 Hz high-pass.
- `tools/make_loops.py` cuts it into two 110 s mono loops, one per microphone and from different
  minutes (`stream_a`, `stream_b`, -24 LUFS). Neither is a sum of the two channels: a spaced pair
  summed to mono comb-filters as well.
- Emitters: four chutes at the most agitated water and beds every 6 m (eight in all from camera 3,
  down from about seventeen), alternating between the loops. Along each loop, start points step by
  the golden ratio of its length, so no two emitters on one loop are ever within 8 s of each other
  (`audio::tests`). All play at speed 1.0. Each emitter's gain follows the agitation around it,
  as `(agitation / agitation when placed)^0.6`, capped at 1.6 times, so the stream quiets as the
  flow drops and grows a little in a flood.
- Measured (`--audio-check --cam 3`): all eight emitters play, and the closest two playheads on
  one loop are 26 s apart. Turning in place (`--pan-check --cam 3`) swings the balance between
  the ears by 6.1 dB, with the output peaking near -25 dBFS. `tools/mix.py` puts the river 3 dB
  under the koto music at camera 3, 18 dB under at the overview (camera 4) and 12 dB under the
  rustle and knock beside the shishi-odoshi (camera 9).
- Not done: listening. Which emitter sounds best placed, and the overall level, still need the
  owner's ears.

## Assets

Free assets first (owner, 2026-12-12). The local libraries (`asset-archive`, `cyberia/assets/library`) hold only stylized rocks and a
four-second babbling loop, so we fetched these and recorded them in `assets/PROVENANCE.csv`:

- Eight Poly Haven photo-scanned rock models, CC0, 1k textures.
- "Park Ambiences" river recording by Thimras, OpenGameArt, CC0.
- "Stream Sounds" by kurt, OpenGameArt, CC-BY 3.0 (credit required). Unused since 2026-12-14.
- "Brook, Stream, flowing water, close, gentle" by TRP, Freesound 567730, CC0 (2026-12-14): the
  river's sound now.

Also usable locally: FilmCow splash recordings (`cyberia/assets/library/filmcow/recorded-sfx`)
for objects hitting the water.
