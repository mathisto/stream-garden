# Stream Garden

A Japanese garden you walk through in first person, built around a mountain stream simulated on the GPU.
Rust, [Bevy](https://bevy.org) 0.20.1, native Windows.

![Sakura over the river and the vermilion bridge](docs/images/river-bridge.jpg)

**Nobody is working on Stream Garden right now.** We built it in six days, 2026-12-12 to 2026-12-17, then stopped. It is
a tech demo: it builds and runs, there is no goal to play toward, and parts of it are rough. The sections below
say which parts. If you want to continue it, please do.

Until 2026-12-18 the project was called rill, an old word for a small stream. The research notes and the `RILL_`
environment variables still use that name.

| | |
|---|---|
| ![The raked dry garden beside the bridge](docs/images/dry-garden.jpg) | ![A snow-viewing lantern and stone basin at dusk](docs/images/lantern-dusk.jpg) |
| ![The stream and bridge in snow](docs/images/river-winter.jpg) | ![Two figures in white kimono with swords drawn](docs/images/duel.jpg) |

## Where it started

We watched a video about the rivers in Crimson Desert and wanted to see how far we could get: water flowing past
rocks, with sound that follows the flow. The first day produced a river you can dam with stones. Then the banks
looked bare, so it got a garden. The last two days added a body, a kimono, a guest in the pavilion and a scripted
sword duel, because we wanted to see water, sand and blood move through cloth.

## What works

- **The river.** A shallow-water solver on the GPU, 384 x 128 cells of 6.25 cm, 120 steps a second. Rocks you
  paint in reroute it, and springs you place feed it. Foam, ripples and sound read from the solved flow.
- **The garden.** A koi pond, sakura, maples, a pine, bamboo, lanterns, a thatched pavilion and gravel you can
  rake or leave footprints in. Our own Blender scripts and startup code build the plants and structures.
- **Time and weather.** Day, dusk, a full-moon night and dawn; spring, autumn and winter; rain, mist and clouds.
- **Animals.** Koi that shoal, startle and come to a person kneeling at the rim, four species of dragonfly, and
  fireflies after dark.
- **Cloth.** Your kimono is simulated. It soaks in the stream, drips, dries, picks up sand from the gravel and
  stains with blood, and tests check that each of those amounts adds up.
- **People.** You can walk, wade, sit, kneel and bow. A guest in the pavilion watches you come and bows back.

## What falls short

- **The duel is a scripted scene.** `--duel-script` plays one bout from a text file. There are no controls for
  fighting and no opponent that reacts. The cuts look stiff, the blades pass through each other when neither
  fighter is guarding, and the loser folds into a heap.
- **The cloth costs more than we budgeted.** One kimono takes 1.8 to 2.7 ms of CPU time a frame (the target was
  1.5), and two standing figures take 4.2 to 4.8 ms (the target was 3). It also stretches and cuts into the body
  more than we wanted.
- **Some sounds have had no real listening test.** Many were added while Stream Garden ran muted, and we checked them by
  measurement only.
- **Surface relief on the bark** is barely visible from where you normally stand.
- **Camera 10 is blocked.** The preset on the pavilion's back bench now sits behind the guest's shoulder. Start with
  `--npc 0` to see its view.
- **The upscaling DLSS modes** are experimental. They gain under 1 ms.
- **It has run on one PC:** Windows 11, a Ryzen 9 7900X and an RTX 5070 Ti. We have not tried Linux, macOS or a
  smaller GPU.

## If you pick it up

Start with [docs/RETROSPECTIVE.md](docs/RETROSPECTIVE.md): the timeline, the lessons, and where everything lives.
The work we know is left, most useful first:

1. Make the duel playable: stances, cuts by mouse direction, a guard key and an opponent that looks for openings.
2. Replace the hand-posed walk and sword cuts with captured motion.
3. Bring the kimono under its CPU budget, or move it to the GPU. The Status section of
   [the cloth notes](docs/research/2026-12-17-cloth-water-blood.md) lists the misses, with measurements.
4. Listen to all of it, and set the levels by ear.
5. Choose between SMAA and TAA as the default anti-aliasing. SMAA is sharper on the water; TAA holds leaves and
   gravel still. The measurements are in `docs/research/2026-12-16-taa-fair.md`.
6. Report the Bevy problems we worked around, listed in the retrospective's lessons.

`cargo test --release` passed all 173 tests on 2026-12-18, from a fresh clone set up as described under Run. Another 23
are slow checks that only run when asked for.

`docs/research/` holds about 50 dated notes with the sources and measurements behind each decision. They are
working notes, written quickly, and some describe approaches we later dropped. Many refer to files under
`.scratch/`, a folder we deleted when the project stopped.

## Run

You need Windows, Rust 1.97.1 or newer, Python 3 and a GPU that can run Bevy's compute shaders. The first build
compiles Bevy: ours took 30 minutes on a 12-core virtual machine that was also running a game.

```
python -I tools/fetch_assets.py     # CC0 rocks and recordings into assets/vendor/
python -I tools/fetch_textures.py   # CC0 texture scans, also into assets/vendor/
cargo run --release -- --sound
```

Without `--sound`, Stream Garden starts muted; M turns the sound on. WASD walks, the right mouse button turns your head, and
the panel on the right holds the river, weather, season and time of day.

## Controls

You walk the garden as a person, eyes at 1.62 m: WASD walks (Shift is brisk), the right mouse button
turns your head, E sits on the bench you stand near and stands you up again, and C kneels in seiza
(C or W rises). B bows, standing, sitting or kneeling. Looking down shows your own body, posed from
code each frame (`src/body.rs`) and dressed in a white cotton kimono with a dark obi, tabi and
zori (`src/cloth.rs`; `RILL_CLOTH=0` or `--cloth 0` leaves it off). Up close the robe shows a linen weave
at its real thread size, from a CC0 scan (`src/cloth_weave.rs`; `--weave none` leaves it plain). V puts the camera 3 m behind
you to see it from outside, and V again takes you back. You can wade into the stream and the pond, slower the deeper
it gets; water past mid-thigh (65 cm), or deep and fast enough to sweep you off your feet, stops you, as do trunks,
lanterns and the pavilion; the bridge and the stepping stones are dry. Your legs part the current and ring the pond
(`src/wade.rs`), and the robe soaks to the waterline, wicks a little above it, drips, hangs heavier and limper, darkens
where it lies on the skin, and dries (`src/wet.rs`). Out of the water, wet zori pick up sand from the raked gravel and
flick it onto a wet hem, and leave damp prints on gravel and stone that dry away; the sand falls back off as the robe
dries and rinses off in the stream, and the gravel loses what the robe and the sandals gain (`src/grit.rs`). A wound on
the body (`--bleed X,Y,Z,RATE`) bleeds down the skin into the robe: the stain wicks slowly through dry cotton and
wider and paler through wet, browns with a darker rim as it dries, drips, and rinses out of the robe in the stream as a
red plume (`src/stain.rs`). In the pavilion a guest sits on the back bench in a pale kimono with a dark obi and a
katana on the floor at their right foot. They breathe, shift their weight now and then, turn their head up to 60
degrees toward you as you come near, and bow back from the seat when you bow to them within 4 m (`src/guest.rs`,
`src/katana.rs`; `--npc 0` leaves the pavilion empty). With `--duel-script` the guest kneels on the dry garden's gravel
instead, and the two of you draw, take stances and trade cuts in a scripted bout: a cut that lands opens a wound that
bleeds through the kimono and onto the gravel, and the loser falls as a ragdoll (`src/duel.rs`, `src/ragdoll.rs`;
`--duel-script FILE` plays a script of your own). F swaps to the free camera (right mouse + WASD/QE flies, Shift is faster) and
back; a number key jumps to a reference camera and flies from there. The "Head bob" slider in the
panel sets how far the head rises and sways with each step (`src/walk.rs`,
`docs/research/2026-12-14-walking.md`). Each step on the raked gravel presses a footprint into it,
until the rake goes over it again, and low branches, blossom and grass part around you as you brush
through (`docs/research/2026-12-15-demo-notes.md`). Hold the left mouse button to paint rocks: they go down as the
brush moves, and one lands on top of the last every 0.3 s while it holds still, so a line dragged
back and forth across the channel builds a dam. Hold X to erase the top rock under the brush,
Z undoes the last rock, Tab picks a rock kind, [ and ] resize. T cycles the brush to springs: a
click places a spring that adds water there, on the bank or in the channel. T again picks up the
rake: hold the left button over the dry garden and drag, and the gravel takes seven grooves that
slump to the angle crushed granite rests at (`src/gravel.rs`). R resets the rocks
and springs, P pauses, M turns the sound on and off, 1-9 and 0 jump
to reference cameras (flying), F12 saves a screenshot, H hides the settings panel. O enters photo mode:
the interface hides and the camera takes a lens focused where the middle of the frame meets the ground;
comma and period set the aperture (f/1.4 to f/11), minus and equals the focal length (18 to 135 mm),
and O leaves (`src/photo.rs`). Stream Garden starts muted and
opens its window behind whatever has focus, so it can run beside a game; click the window to use
it, and `cargo run --release -- --sound` starts it with sound on.

The panel on the right sets the brush, the river (inflow depth and speed, bed roughness, time
scale), the foam and the look of the surface (ripple strength, size and cycle, calm-water
ripples, foam brightness, whitewater on steep drops, clarity, gloss, tint). Every slider moves the live river, and each
has a hover note saying what it controls. The "Blood river" slider (off by default) sets the share of
blood in the water entering upstream, in parts per thousand: about 0.3 draws pink threads, 2 turns the
stream red; the river carries it, mixes it and washes it out (`src/blood.rs`,
`docs/research/2026-12-17-blood-river.md`).

## How the water and the sound work

The water is a 384 x 128 grid (24 m x 8 m, 6.25 cm cells) solved in GPU compute shaders, two
120 Hz substeps per 60 Hz tick. The vertex shader lifts a flat mesh to the solved surface, so
the CPU never touches the water per frame. The CPU solver stays as the reference. Rocks are
pressed into the riverbed the solver sees, so dropping a rock in reroutes the river. The look and
the sound both read from the simulation: foam and ripples from its velocity, emitter volume from
its agitation. The river's own sound has five options, switched live in the panel (Sound, Stream)
or with `--stream a|b|c|d|e`, so they can be compared by ear: A, the default, is one stereo
recording of a mountain stream that grows louder near the water; B places the two microphones of a
wide recording on the river beside you and moves them with you, with sparse plinks; C is the
earlier eight single-microphone emitters along the channel; D layers a low body, mid babble and
high sparkle; E is synthesized bubbles. At camera 3 all five arrive within 0.3 LU of option C.
The wind in the leaves has four options of its own (Sound, Leaves, or `--leaves a|b|c|d`), played
from the crown of each of the 19 trees and bamboo stands at one loudness: A, the default, is a
recording of wind in summer trees; B is a recording of one close tree in gusts with the far
treetops roaring between them; C is a green canopy synthesized offline; D is the old dry bamboo
rustle, kept for comparison.
Every other sound has a place: it is panned left or right by its direction and falls off with
distance (seedling's `SpatialBasicNode`). Steam Audio's HRTF, occlusion and ray tracing were taken
out on 2026-12-14: the river sounded loud, thin and metallic through them.

## The garden

The banks hold a small Japanese garden, built from code and Blender scripts at startup or ahead of
time. Nine sakura trees (`tools/blender/sakura.py`) sway in the garden's one wind (`src/wind.rs`): a breeze down the valley with gust fronts riding on it at the wind's speed, so you can watch each gust come over the meadow, reach the trees and pass. The grass, bamboo, pine, clipped shrubs, petals and the furin all move in the same field. Eight stand in an
alley along the river, 1.2 to 1.6 m back from the water and leaning 11 to 17 degrees over it,
so their crowns arch over the channel and about half their petals fall on the water. A GPU pass
tumbles the petals down, lands on the water and floats on the solved flow until they strand or
sink. A vermilion taiko bridge crosses at x 14.6 m. On the near bank a dry garden of raked gravel
sits on a terrace graded into the hillside, edged with weathered cedar boards set on edge and
bent to its curve (`tools/blender/edging.py`, `src/edging.rs`). Its three stones stand in moss islands that the
rake rings follow, a bamboo fence runs along its back, and a cloud-pruned black pine leans
over it from the upstream corner, each limb ending in a domed pad of needle tufts with sky
between the pads. Stepping stones lead to it from the bridge, and a kasuga lantern with
a flickering candle stands on each bank. On the far bank, under the sakura, seven koi of
five varieties drift in a loose shoal, now and then rising to kiss the surface and send a ring
across it, and scatter with a C-shaped flick when a pebble drops in. Stand still at the rim
and within seconds they crowd the water below you, mouths at the surface. They live in a stone-rimmed pond among clumps of lily pads, notched to the stem and grooved
along their veins, with smaller reddish young leaves among the big ones, and three pink water lilies. The
pads rock on the rings a pebble sends out, and fallen petals settle on its water. At its upstream end stands a tsukubai, a low stone basin with a bamboo spout pouring
a thread of water into its bowl. Beside it, one foot on a rim stone, a low snow-viewing
lantern (yukimi-doro) spreads its broad roof toward the water; camera 7 looks at the two
together. With the sound on, you hear the
trickle from a step or two away, under the river, and below it, from a jar buried in the gravel (a suikinkutsu), drips ringing like faint koto notes. On the pond's river side a shishi-odoshi, a
bamboo rocker fed by a thin spout, fills for about fourteen seconds (the water runs down the tube and its weight tips it, nothing is scripted), tips and pours into the pond,
then swings back and knocks its tail on a stone; camera 9 stands beside it. The pool rises in its open scoop, the jet and the pour are drawn from the simulation's flow, droplets
splash where they land, and the stream into the tube rings higher as the air above the water shortens. Behind the pond, away from the river, stands a small open pavilion (azumaya, `tools/blender/azumaya.py`) of cedar posts on footing stones under a steep thatched roof, with benches on three sides; camera 10 (key 0) sits on its back bench and looks out between its posts across the pond. Under its front eave hangs a Nambu iron furin, a wind bell whose paper strip catches the gusts; its clapper strikes the rim and each strike rings out from the bell (`src/chime.rs`, camera 11 by `--cam 11`). Stepping stones lead from the far foot of the
bridge up the bank and under the sakura to the pond, through grass worn short around them;
camera 8 stands at the bridge and looks up the path. Bamboo grows in twelve clumps: behind the
dry garden's fence and the tsukubai, flanking the pavilion, and in stands along the far bank. Karikomi, clipped mounds of Japanese box and holly and of satsuki azalea in
white, pink and coral flower, made of leaf cards over a dark shell, run along the dry garden's back edge and gather at the lanterns,
the bridge's near foot and the pond; in a gust their mass barely leans while the outer leaves and flowers flutter. Two red-leaved Japanese maples, grown by the sakura script
with `--species maple`, stand at the dry garden's downstream corner and beyond the pond. Eleven
groves of low-detail trees, mostly green-leaved maples with some sakura and red maples, stand
on the slopes 14 m to 30 m out, so the long views end in woods. By day nine dragonflies of four
Japanese species work the water (`tools/blender/dragonfly.py`): shiokara-tombo males hold the
highest perches, the pond lantern's jewel first, and sally out and chase each other off; a
yellow female taps eggs into the pond, leaving a ring each time; a green ginyanma patrols and
stops to hover in front of the camera; black-winged damselflies flutter along the river and
rest with their wings closed over their backs. They fly off if the camera comes within a meter,
and leave high as Dusk passes the middle, before the fireflies come out. As evening falls a pale moon
rises over the far ridges upstream, best seen from camera 4, where a small pagoda stands far off on the ridges, and with the sound on a temple
bell tolls far beyond the hills every minute and a half or so. About 90,000 tufts of grass sway on the meadow and lie over as each gust front crosses it, a band of sheen running downwind (with the sound on, each tree's leaves rush louder as each gust reaches it), and
each 4 m chunk swaps to a sparser copy past 16 m. A low late-afternoon sun and a warm haze light
it all, and four rings of far ridges fade into mist past a soft ring of hills. The Dusk slider
(or `--dusk 1`) sinks the sun to the horizon: the blossom and the bridge catch its last red
light, the ridges turn violet and the candles brighten. Past the slider's middle, fireflies
come out over the pond and along the river and flash in slow, uneven rhythms, and frogs begin
to call from the pond and the banks in slow, whistled trills. By day a bush warbler sings "hoo-hokekyo" from a far thicket every ten seconds or so, falling silent as the light goes; bell crickets join the frogs in the last of the sunset, and past dusk (the Night slider, or `--night 1`) they slow and soften as the air cools, the wind in the leaves drops, and now and then an owl hoots from the far trees. Tick "Let time
pass" (or start with `--evening`) and the Dusk slider moves from afternoon to dusk over five minutes. Near the end the sun sets, and the
garden passes through twilight under a rose afterglow into the night.
Low mist drifts down the valley over the river and the pond, thickens toward dusk and glows
where the low sun lights it, and after sunset each lantern gathers a soft glow, and the snow-viewing lantern's flame shows as a
wavering streak on the pond; the Mist slider (or `--mist 0` to `--mist 1`) sets how
much. A synthesized koto plays "Sakura Sakura" (a traditional song, in the public domain) and
then rests for 16 s before it repeats. The Music slider sets its volume, and muting silences it
with everything else.

The Night slider (or `--night 1`) carries on past dusk. The sky darkens to astronomical night and a
full moon climbs upstream to 15 degrees, low enough to throw long, hard shadows across the meadow
and the raked gravel. The moon is a second sun with its own shadows, lit brighter than the real one
while the exposure opens only part of the way (day for night, as films do), and a night grade
drains color from the dark tones and cools them, so the garden turns moonlit blue while the
lantern candles and the fireflies stay warm. About 900 stars come out, twinkling hardest near the
hills. A thin haze over the whole garden catches shafts of light: the low sun through the crowns in
the golden hour, the moon at night, a glow around each lantern. The Dawn slider (or `--dawn 1`) runs
it all back: the moon sinks, the stars go, the sky pales to rose, mist gathers on the water, and
the sun comes up beside where the moon went down. Tick "Let time pass" (or `--evening`) and Dusk,
Night and Dawn run on their own, five minutes each
(`docs/research/2026-12-16-full-moon-night.md`). The Season picker (or `--season autumn`, `--season winter`) turns the garden to koyo, with red maples, straw-gold grass and fallen leaves, or to snow on every roof, stone and branch with flakes falling and the water left open (`docs/research/2026-12-16-seasons.md`). Camera 5 sits at the dry garden's downstream end and looks up the raked
gravel to the bridge; camera 6 stands at the koi pond.
Sunlight and moonlight through the river's ripples and the pond's rings draw caustics on the
bed, the stones and the silt, and the river reflects the banks, the bridge and the lanterns
where the view allows. The Rain slider (or `--rain 0` to `--rain 1`) brings a spring rain:
streaks, rings on the river and the pond, ground, gravel, grass and stones that darken and shine
as they wet, puddles rung by drops on the stepping stones, drips from the eaves, and its sound.
The pavilion's roof, the bridge and the lanterns keep the rain off what is under them, and the
trees' crowns catch part of it.
SMAA smooths the edges by default, which keeps the river's flow lines sharp. The panel's
Anti-aliasing setting or `--aa taa` switches to temporal anti-aliasing (TAA), under which swaying
leaves, grass and raked gravel hold still instead of crawling. Under TAA the river is reactive:
TAA shows each new frame of the water whole, so its flow lines keep SMAA's detail, and more once
TAA's sharpening runs. The reactive river is also drawn without TAA's jitter, and the sharpening
after TAA is 0.3 on the river and 0.9 elsewhere, so the river crawls no more than under SMAA and the
sakura keeps SMAA's detail. SMAA stays the default because in mist the water still flickers 14% to
16% more under TAA (`docs/research/2026-12-16-taa-fair.md`, `docs/research/2026-12-16-aa-tuning.md`,
`docs/research/2026-12-16-margin.md`, `docs/research/2026-12-16-rcas.md`).
In the golden hour the low sun throws shafts through the bamboo crowns and the sakura, from a haze that
gathers in and below each stand of trees (`docs/research/2026-12-16-light-shafts.md`; its cost and the
clouds' are in `docs/research/2026-12-16-cost.md`).

### DLSS (optional)

A build with the `dlss` cargo feature adds NVIDIA's DLSS to the Anti-aliasing setting: `--aa dlaa`
anti-aliases at full size, and `--aa dlss` (Quality, 67% render scale), `dlss-balanced` (58%) and
`dlss-performance` (50%) render smaller and upscale. It needs an RTX card and runs on Vulkan, which
Stream Garden already uses on Windows; without DLSS support at run time it falls back to TAA. The normal build
needs none of this. DLAA is the mode to use: sharper and calmer than TAA for about 0.6 ms of GPU
time, and with its sharpening at 0.6 it matches SMAA's detail on the sakura at half size with 44% less flicker. The upscaling modes are experimental: they save under 1 ms at this size, and `src/aa.rs` works
around a Bevy 0.20.1 bug that drew the river and the pond at the window's size under them. Building it needs NVIDIA's DLSS SDK v310.9.1 (the version `dlss_wgpu` 6.0.0
links, which Bevy 0.20.1 pins), the Vulkan SDK and clang:

```
export DLSS_SDK=C:/sdk/nvidia-dlss/v310.9.1   # absolute path
export VULKAN_SDK=C:/VulkanSDK/1.4.363.0
export LIBCLANG_PATH="C:/Program Files/LLVM/bin"
cargo build --release --features dlss
python -P tools/dlss_dll.py          # nvngx_dlss.dll and NVIDIA's license next to the exe
cargo run --release --features dlss -- --aa dlaa
```

The DLL must sit beside `stream-garden.exe`, or DLSS reports itself unsupported and TAA runs. Shipping a
DLSS build means shipping NVIDIA's `nvngx_dlss.dll` (the release one, never the `dev` one) with
the SDK's `LICENSE.txt` and the third-party notices in sections 9.5 and 9.6 of
`doc/DLSS_Programming_Guide_Release.pdf`; the SDK itself is not ours to redistribute. Under the
upscaling modes Bevy 0.20.1 also draws the ambient occlusion, the contact shadows and photo mode's
depth of field wrong, since it reads them at the window's size while the frame is smaller
(`docs/research/2026-12-16-dlss.md`).

Checks without playing:

```
cargo test --release
cargo run --release -- --gpu-check                # GPU vs CPU solver from one state
cargo run --release -- --bench 40                 # frame time at 40 substeps a frame
cargo run --release -- --cam 6 --bench 4 --passes  # also GPU time per render pass
cargo run --release -- --cam 6 --bench 4 --no-mirror  # the same, with the pond's reflection off
cargo run --release -- --cam 5 --bench 4 --no-clouds  # the same, without the clouds and their shadows
cargo run --release -- --cam 10 --no-relief       # bark and thatch without relief mapping, to compare
cargo run --release -- --cam 5 --prints 0.4,1.0,4.6,1.6  # a line of footprints across the dry garden
cargo run --release -- --follow-dragonfly 2      # the camera beside dragonfly 2 (0 to 8)
cargo run --release -- --audio-check --cam 3      # every positioned sound and its level
cargo run --release -- --audio-check --cam 3 --stream b  # the same for stream option B
cargo run --release -- --audio-check --cam 3 --leaves c  # the same, with leaf option C
cargo run --release -- --audio-check --cam 6 --night 1   # the night layers: crickets, owl, mixer levels
cargo run --release -- --mesh-audit               # meshes wound inside out
cargo run --release -- --pan-check --cam 3        # each ear's live level while turning
cargo run --release -- --stats                    # CPU flow statistics, step cost
cargo run --release -- --cam 1 --shot shots/1.png # render one frame and exit
cargo run --release -- --cam 6 --aa smaa --burst 2,4 --shot shots/s.png  # SMAA, and two frames 4 and 8 before the shot
cargo run --release -- --cam 1 --aa taa --fixed-step --after 400 --burst 2,4 --shot shots/t.png  # every frame steps 1/60 s, so TAA is judged as at 60 fps
cargo run --release -- --cam 8 --bench 4 --passes --after 100000 --aa-bench 300 --aa-modes smaa,taa --shot shots/c8.png  # anti-aliasing modes alternated in one run: GPU time and frames
cargo run --release -- --cam 5 --night 1 --shot shots/moon.png  # the full-moon night (--dawn 0..1 for the dawn)
cargo run --release -- --cam 7 --season winter --shot shots/snow.png  # the yukimi lantern in snow (spring, autumn, winter)
RILL_TOUR=stops.txt cargo run --release -- --shot unused.png --after 100000  # many shots in one run (`src/tour.rs`)
cargo run --release -- --cam 6 --night 1 --photo 2 --lens 85 --shot shots/f2.png  # photo mode at 85 mm f/2
cargo run --release -- --cam 12 --night 1          # the moon-viewing seat: the moon in the sky and in the pond
cargo run --release -- --cam 1 --blood-river 2e-3 --fixed-step --after 600 --shot shots/blood.png  # blood fraction of the inflow (0.0003 pink, 0.002 red)
cargo run --release -- --cam 3 --bleed 8,3.6,0.05  # a wound bleeding 0.05 L/s into the water at x, z
cargo run --release -- --cam 6 --bleed-pond 0.03   # 0.03 L/s bleeding into the pond's middle
cargo run --release -- --cam 3 --pour 8,3.6,2      # 2 L poured in at once
cargo run --release -- --view 5.6,4.0,10.9,5.8,3.8,9.0 --shot shots/pond.png  # eye, then target
cargo run --release -- --cam 4 --tonemap aces --shot shots/aces.png  # neutral (default), aces, tony, agx, filmic
cargo run --release -- --cam 2 --drop 11,3.63,0.5 --after 400 --shot shots/drop.png
cargo run --release -- --view 6.2,4.7,10.7,5.8,3.4,8.6 --plop 5.5,8.7,0.06 --after 120 --shot shots/plop.png  # a pebble into the pond
cargo run --release -- --cam 1 --drop 18.2,4.1,0.28 --drop 18.2,4.1,0.28 --spring 8,1 --shot shots/stack.png
cargo run --release -- --fixed-step --after 120 --pose sit --third-person 30 --shot shots/sit.png  # the walker's body from 3 m, 30 degrees round from behind toward its left (--pose stand|sit|kneel|bow)
cargo run --release -- --fixed-step --after 400 --pose kneel --third-person 150 --cloth 0 --shot shots/bare.png  # the same without the kimono (or RILL_CLOTH=0)
cargo run --release -- --fixed-step --after 300 --pose stand --third-person 180 --third-frame 0.5,5,1.25 --weave linen --shot shots/weave.png  # the robe's weave from 0.5 m (--weave linen|fabric036|fabric122|none; fabric122 needs its map built locally by tools/weave_maps.py)
cargo run --release -- --fixed-step --after 1750 --walk 22.5,1.6,22.5,3.8,22.5,6.4 --walk-pause 20 --wet-lapse 30 --third-person 150 --third-frame 1.5,8,0.45 --shot shots/hem.png  # wade the stream, stand 20 s midstream with the cloth's water running 30 times fast, and look at the hem from 1.5 m, 8 degrees up, aimed 0.45 m over the feet
cargo run --release -- --fixed-step --after 1750 --walk 22.5,1.6,22.5,3.8,22.5,6.4 --walk-pause 20 --wet-lapse 30 --dry-scale 10 --wet-view --walk-look 55  # the same, drying ten times fast, the wetness map in false color (white dry, blue wicked, red free water), looking 55 degrees down
cargo run --release -- --fixed-step --after 1600 --walk 16.0,3.3,16.0,3.95,16.3,0.72,19.6,0.4 --walk-pause 8 --wet-lapse 60 --third-person 10 --third-frame 0.9,8,0.25 --grit-view  # wade the stream, cross the stepping stones into the dry garden, and look at the hem's sand in false color (orange: the share of a full coat on the cloth and the feet; blue: damp prints; RILL_GRIT=0 turns the sand off)
cargo run --release -- --fixed-step --after 3600 --pose stand --third-person 180 --third-frame 0.9,5,1.15 --bleed 0.08,1.22,0.12,0.05,1,15 --wet-lapse 20 --dry-scale 10 --blood-age 10 --shot shots/stain.png  # a wound on the left of the chest bleeds 0.05 mL/s from 1 s to 15 s; the stain wicks 20 times fast and dries and browns 2,000 times fast (--blood-view: gray to red for more blood, red to blue as it oxidizes; --wet-robe 0.6 starts the robe wet; RILL_STAIN=0 turns stains off)
cargo run --release -- --fixed-step --after 200 --pose bow --view 5.57,5.3,12.73,5.39,4.9,14.92 --third-person 65 --third-frame 3.6,6,1.0 --shot shots/guest.png  # bow to the guest from 2.2 m in front of the pavilion; they bow back from the bench 0.7 s later (--npc 0 leaves the pavilion empty)
cargo run --release -- --fixed-step --after 1800 --duel-script --view 19.2,4.3,-2.2,19.2,3.4,0.75 --shot shots/duel.png  # the scripted bout on the dry garden's gravel, 30 s in: the guest fallen, the walker's sword lowered, blood on both robes and on the gravel (--duel-script FILE plays a script of TIME WHO ACTION lines)
```

Measured 2026-12-12 on the RTX 5070 Ti: the GPU matches the CPU to 1e-4 m/s after 240 substeps,
with equal volume. A substep costs about 0.24 ms (the slope of frame time from 0 to 200 substeps
a frame), mostly per-dispatch overhead. Frames run at 99 to 129 fps at 1600 x 900 without vsync.
The CPU solver ran at 28 to 42 fps.

## Layout

| Path | What |
|---|---|
| `src/bed.rs` | Seeded step-pool riverbed |
| `src/rocks.rs` | Rock library from glTF, pressing rocks into the bed, seeded layout |
| `src/sim.rs` | Reference shallow-water solver on the CPU, foam, flow statistics |
| `src/gpu.rs` | GPU solver buffers, render-graph passes, state read-back |
| `assets/shaders/swe.wgsl` | The solver passes as compute shaders, one per `sim.rs` stage; `swe_bloodriver.wgsl` is the same with the blood channel (three passes: face fluxes, low-order update, limited update) and the blood texture; `swe_wade.wgsl` adds the walker's legs as obstacles in the current and is the one `gpu.rs` runs |
| `src/blood.rs` | Blood in the water: the sources (`BloodSources::bleed`, `pour`), the `--bleed`, `--bleed-pond` and `--pour` flags, the pond's own blood grid with its slow circulation, and the optical constants |
| `assets/shaders/water_bloodriver.wesl`, `pond_bloodriver.wesl` | The river's and the pond's shaders as they now run: `water_water_rivermv_dlss.wesl` and `pond_dlss.wesl` with hemoglobin's absorption over the light's path and the red cells' scattering (hemoglobin's spectrum in 8 merged bands); water without blood renders as before |
| `tools/blood_bands.py` | Prints the spectral band table `blood.rs` holds, from Prahl's hemoglobin spectrum and the CIE 1931 observer, and its merge into the 8 bands the blood shaders sum |
| `assets/shaders/water_vertex.wesl` | Lifts the water mesh to the solved surface |
| `assets/shaders/water_vertex_margin.wesl` | The same, and with `RIVER_STEADY` (`WaterExt::steady`, set while the river is reactive under TAA) it projects without TAA's jitter; `RILL_RIVER_STEADY=0` turns that off (`docs/research/2026-12-16-margin.md`) |
| `src/render.rs` | Ground, rocks, water mesh and material, the ripple and foam map, wet and mossy stone (`assets/shaders/rock.wesl`) |
| `assets/shaders/water.wesl` | Flow-advected ripples, foam lace, distance roughness, shoreline cut |
| `assets/shaders/water_water_rivermv.wesl` | The river's shader as it now runs: `water.wesl` plus reflections of the banks marched through the depth prepass, with the ripples' tilt of the reflected ray capped and the reflection faded where neighboring rays part (no speckle at night), and raindrop rings |
| `assets/shaders/water_water.wesl` | The river's shader before the reflection's speckle fix, kept for reference |
| `src/caustics.rs`, `assets/shaders/water_light.wesl` | Light under the water: caustics from the river's and the pond's ripples on the bed, the stones and the silt, by sun and moon; the rain's wetness. `RILL_CAUSTICS=0` and `RILL_SSR=0` turn caustics and river reflections off to compare |
| `assets/shaders/ground_seasons_water.wesl`, `rock_seasons_water.wesl`, `silt_water.wesl` | The ground, the stones and the pond's silt as they now run: the season's shaders with caustics and wetting by rain (blocks marked `WATER:`), and the silt's caustics; `ground_water.wesl` and `rock_water.wesl` are the same water blocks on the pre-season shaders, kept for reference |
| `src/rain.rs`, `assets/shaders/rain_wind_rain2.wesl` | Spring rain: the Rain slider and `--rain`, GPU streaks that drift on the garden's wind and lean in its gusts and stop under roofs and crowns, drops ringing the pond, and its sound; `rain_wind.wesl` is the streak shader before cover |
| `assets/shaders/rain_cover.wesl` | The rain's cover map (roofs and crowns, drawn once on the CPU from their meshes by `rain.rs`), which every wet surface and the streaks read, and the puddles and drop rings on flat stone |
| `assets/shaders/rain_drips.wesl` | Drops falling from the edges of the roofs, the bridge and the lanterns in the rain |
| `assets/shaders/ground_seasons_water_rain2.wesl`, `rock_seasons_water_rain2.wesl`, `gravel_seasons_rain2.wesl`, `sway_rain.wesl` | The ground, the stones, the raked gravel and the swaying plants as they now run: their previous shaders with rain blocks marked `RAIN:` (wetting only where rain reaches, puddles on level stone, wet gravel), and the standard fragment with wet grass blades |
| `src/edit.rs` | Rock painting, stacking, erasing, springs |
| `src/panel.rs` | The settings panel (`bevy_egui`) and how settings reach the solvers and material |
| `src/audio.rs` | The five stream sound options (`StreamStyle`), the four leaf options (`LeafStyle`), their voices and gains, the panner every positioned sound shares, and the time-of-day soundscape: one mixer (`layers`) for the bush warbler, frogs, bell crickets, owl and wind, and the crickets' and far birds' schedules |
| `src/audit.rs` | `--mesh-audit`: finds meshes whose faces point inward |
| `src/trees.rs` | Sakura plantings (the leaning river alley) and the wind-sway material (`assets/shaders/wind_sway.wesl`, which also writes where each swaying vertex was a frame ago, for TAA) |
| `src/wind.rs` | The garden's one wind: the breeze and the traveling gust fronts every swaying thing samples (`Wind::gust_at`, `velocity_at`), each plant's stiffness, and the wind values the karikomi's leaf cards and flowers get at load |
| `src/walk.rs` | The walker: gait and head bob, ground following, colliders, sitting on the benches and kneeling, the pace in water, and scripted walks (`--walk` through several points, `--walk-pause`, `--walk-look`) |
| `src/wade.rs` | Wading: the pace against depth, the depth and speed that stop a walker, where each leg meets the water, the legs as moving obstacles in the river solver (on the CPU in `sim.rs` and the GPU in `swe_wade.wgsl`, with foam), and rings on the pond from footfalls and moving legs |
| `src/wet.rs`, `src/cloth_cling.rs` | The robe's wetness map over the kimono's atlas: soaking below the waterline, capillary wicking (Lucas-Washburn) within panels and across seams, free water draining and dripping from low edges as drops that ring the pond, drying at a set rate (`--dry-scale`, `--wet-lapse`), and a ledger of the water; wet cloth's mass, limpness and cling to the body, and the map's channels for the shader (`--wet-view`) |
| `src/grit.rs` | Sand from the dry garden: wet cloth and wet soles take it from `gravel::Field` by touch and by the sand a wet sandal flicks up, hold it by their wetness, shed it onto what lies below as they dry, rinse it off in water, and book every transfer; damp zori prints on gravel, stone and wood that dry away; sand and wetness on the zori and tabi as vertex colors; the grit map for the kimono's shader (`--grit-view`, `RILL_GRIT=0`) |
| `src/stain.rs` | Blood in the kimono: wounds on any body (`--bleed X,Y,Z,RATE[,START[,STOP]]` on the walker's, in the body's frame, mL/s; the duel's cuts on both) whose blood runs down the skin to the robe; the blood map over the kimono's atlas, wicking with the robe's water as one mixture (a fifth of water's pace through dry cotton), drying with a darker rim, browning from oxyhemoglobin to methemoglobin and hemichrome, dripping, and washing out into the river's and the pond's blood; and a ledger of it all (`--blood-view`, `--blood-age`, `--wet-robe`, `RILL_STAIN=0`) |
| `src/body.rs` | The walker's body: a skeleton posed from code each frame (two-bone IK onto the ground, planted feet, arm swing, standing, bench, seiza and bow postures), the head drawn only into shadows and the pond's mirror in first person, `--third-person DEG` (placed by `--third-frame DIST,ELEV,AIM`) and V, and the collision spheres along the bones (`BodyColliders`) for cloth |
| `src/guest.rs` | The guest in the pavilion: a second body (`assets/models/body/guest.glb`) seated on the back bench, breathing and shifting their weight, turning the head toward the walker (up to 60 degrees of yaw, eased) and bowing back from the seat, in their own kimono, whose cloth steps at 30 Hz in 6 substeps; `--npc 0` leaves them out; with `--duel-script` they kneel on the dry garden's gravel for the duel instead |
| `src/katana.rs` | The katana as a spec in meters (a 70 cm curved blade, the habaki, the tsuba, the wrapped tsuka and the saya), its meshes and wrap texture, and how it lies on a floor, edge toward its owner; drawn and held in the duel |
| `src/duel.rs` | The duel (`--duel-script [FILE]`): the script of timed lines, the stances and the cuts as sword poses in the body's frame reached by the arm IK, the draw (the blade slides along the scabbard, which the left hand pulls back, then is blended onto the grip), the blades swept between frames against the other body's spheres and the other guard, wounds from depth and edge speed, the weakened arm, the fall, the arena on the gravel by the river, and the guest's cloth at 60 Hz while he stands |
| `src/ragdoll.rs` | The fallen body: an XPBD ragdoll of 23 particles on the skeleton's joints (rigid trunk and head clusters, soft spine and neck links, knees that bend only forward, ground contact with friction) from which the skeleton is rebuilt each frame |
| `src/kimono.rs` | The kimono's pattern: its panels in meters for the 1.75 m body, cut on a 3.5 cm grid with the seams sewn, the panels laid out as the texture atlas (4 mm a texel), the seam table, the drape onto the body in an A-pose, each particle's max distance and backstop from its skinned place, and the skin weights (the skirt's on two skirt joints that average the legs, so a stride does not tear its skin apart); the obi, zori and tabi; and which of the body's skin the robe hides |
| `src/bodysurf.rs` | The body's skinned mesh as a surface for cloth: the skin welded and its weights mapped to the skeleton, a 1 cm grid in the bind pose that finds the nearest vertex of a point mapped back through one bone, and the tangent planes of those vertices skinned to the pose (Hoppe's signed distance); the kimono's drape is pushed off it, the tests measure depth under the real skin with it, and `RILL_CLOTH_SKIN=1` collides the cloth with it instead of the spheres |
| `src/cloth.rs`, `src/cloth_weave.rs`, `assets/shaders/kimono_cloth.wesl` | The kimono's simulation on the CPU (XPBD at 60 Hz in 12 substeps for the walker, 30 Hz in 6 for the seated guest: stretch, bending, tethers to the parts that ride the skin, max distances and backstops from the skinned places, the body's spheres, the ground and the bench, gravity, air drag and the garden's wind), its restarts after teleports and posture snaps, and its material (cotton sheen and a scanned weave at its real size with its mip chain, under the wetness, blood and grit maps; `--weave`); `RILL_CLOTH=0` or `--cloth 0` turns it off |
| `tools/blender/body.py`, `assets/models/body/` | Builds the body (MakeHuman's mesh through MPFB 2, CC0) in Blender and exports `body.glb`, and with `--guest` the guest's `guest.glb` (other proportions and face); sources and licenses in `docs/ASSETS.md` |
| `src/steps.rs` | Plays the walker's footsteps: a synthesized step for the surface underfoot, louder when brisk |
| `src/chime.rs` | The furin under the azumaya's eave: its mesh, wind-driven double pendulum, clapper strikes and rings |
| `src/petals.rs`, `assets/shaders/petals_wind.wgsl` | Falling, floating and resting petals on the GPU, shaken loose, carried and lifted by the gusts |
| `src/grass.rs` | Meadow grass in chunk meshes with a far LOD, bending in the wind without stretching |
| `src/scenery.rs` | Bridge, dry garden and its terrace, stepping stones, fence, pine, lanterns, camera 5 |
| `src/edging.rs` | The dry garden's edge: lays the cedar boards and stakes along its four sides and bends each board to the curve of its run |
| `src/backdrop.rs` | The rings of distant forested ridges, lit and then hazed (`assets/shaders/ridge.wesl`) |
| `src/clouds.rs` | Fair-weather cumulus, raymarched as a volume 1.5 to 2.4 km up over the curved Earth down to the horizon, and a thin layer of cirrus and cirrostratus at 7.5 km with an aureole and a faint 22 degree halo round the sun or moon, all lit by every directional light through the atmosphere (`assets/shaders/clouds_v2_clouds2_cost.wesl`); the far cumulus flatten into a hazy band, and the Rain slider draws the sky over to a gray deck with a sagging base and ragged scud under it; each light's cloud shadows are baked on the CPU from the same clouds and drift over the garden with them; a second dome writes the sky's motion vectors for TAA |
| `src/slab.rs` | The flat stones of the paths and the kneeling stone at the basin: a rounded slab with an irregular outline, laid to the slope, in a lichened stone texture |
| `assets/shaders/ground.wesl` | The ground's material: cushion moss on the terraces, the detail photo projected from the side on steep banks, and pebbles in the bare soil |
| `assets/shaders/flame.wesl` | The lanterns' candle flames: a procedural teardrop on a quad turned to the camera, flickering on the same noise as the candle's light |
| `assets/shaders/gravel_blood.wesl` | The raked gravel's shader as it now runs: `gravel_seasons_rain2.wesl` with the duel's blood map from `gravel::Blood` (each 1 cm point soaks 0.4 mL and passes the rest on; fresh red drying to brown on the chips) |
| `assets/shaders/gravel.wesl` | The raked gravel's material: the light each groove's sunlit wall bounces onto its shaded one, and the moss islands' shoots, hummocks and rounded edges |
| `src/fireflies.rs` | Fireflies at dusk: placement over the pond and river, drift and flashing; they give way to the wind and settle into the grass in strong gusts |
| `src/highlight.rs` | How bright the art-directed lights sit on screen: each emitter's level over middle gray, its exposure weight and a soft ceiling, so the candles, lenses, fireflies and lights never burn to white at night |
| `src/dragonflies.rs` | Dragonflies by day: four species, perches found on the scenery, steering, chases, egg-laying taps, wings beating at 14–31 Hz with blur copies |
| `src/moon.rs` | The full moon: its disc (maria and rayed craters drawn in code), and its light, a second sun with shadows that rises upstream through the Night slider |
| `src/stars.rs` | The stars: a generated sky to magnitude 4.6 with the real sky's counts and colors, dimmed and twinkling near the horizon |
| `src/solari.rs` | `--solari`, an experiment: Bevy Solari's ray-traced light on the solid things (ground, rocks, bridge, azumaya, lanterns, trunks) with emissive candles, the rest raster; `--restir`, `--no-taa`, and `--tour DIR`, which shoots cameras 1, 5, 6 and 10 by day, dusk and night in one run (`docs/research/2026-12-16-solari.md`; deferred shader copies `assets/shaders/ground_solari.wesl`, `rock_solari.wesl`) |
| `src/aa.rs` | Anti-aliasing: SMAA or TAA on the main camera (the panel's Surface section, or `--aa smaa\|taa`), DLSS in a `--features dlss` build (`--aa dlaa\|dlss\|dlss-balanced\|dlss-performance`), the TAA history dropped on a camera cut, and `--burst N,K`, N frames K apart saved before a `--shot` to judge motion |
| `src/river_cas.rs`, `assets/shaders/river_cas_rcas.wesl` | The sharpening after TAA: a copy of Bevy's robust CAS pass that reads the river's reactive motion vector as a mask and sharpens the river at 0.3 and the rest at 0.9; `--cas-river S` and `--cas S` set them, `--cas-mask` tints the mask red, `RILL_RIVER_CAS=0` runs Bevy's pass instead (`docs/research/2026-12-16-rcas.md`) |
| `src/river_mv.rs`, `assets/shaders/water_motion_aatune.wesl` | The river's motion vectors for TAA: a copy of the water grid that draws only in the prepass and makes the water reactive, so TAA shows each new frame of it whole; `RILL_RIVER_REACTIVE=0` writes the flow's motion instead and `RILL_RIVER_MV=0` the bed's, to compare (`docs/research/2026-12-16-river-taa.md`, `docs/research/2026-12-16-aa-tuning.md`) |
| `tools/dlss_dll.py` | Copies NVIDIA's `nvngx_dlss.dll` and the SDK license next to a DLSS build's exe |
| `assets/shaders/water_water_rivermv_dlss.wesl`, `pond_dlss.wesl`, `rain_wind_dlss.wesl` | The river, pond and rain shaders with their screen lookups taken through the main pass's own size, so they hold under DLSS's smaller frame (identical otherwise); `rain_wind_rain2.wesl` and `rain_drips.wesl` carry the same change, and `rain_wind_dlss.wesl` is no longer drawn |
| `src/photo.rs` | Photo mode (O): hides the interface, bokeh depth of field focused where the frame's center meets the ground, aperture and focal length keys |
| `src/mist.rs` | Low mist: fog volumes along the valley floor, their density texture and drift, the morning mist, and the thin haze over the whole garden that catches light shafts, with every stand's golden-hour haze baked into one box |
| `src/yozakura.rs` | Yozakura: low bronze uplights under four of the sakura that light their crowns warm white from dusk through the night |
| `src/seasons.rs` | The Season control (the panel's Season picker, or `--season` spring, autumn or winter): koyo atlases on the trees, straw grass, leaves for petals and quieter sounds in autumn; in winter snow on every upward face through snowy copies of the materials (`assets/shaders/snow.wesl`, `snow_std.wesl` and the `*_seasons.wesl` copies), bare trees, and no grass, lilies or insects |
| `src/fallen.rs` | Autumn's fallen leaves on the lawn, the moss, the gravel and the pond: one mesh of curled leaf cards |
| `src/snowfall.rs`, `assets/shaders/snowfall_fixes.wesl` | Winter's falling flakes, placed in the vertex shader in a box that follows the eye; each rides the garden's wind over its own fall, worked out in closed form, so gust fronts sweep through the snow (`docs/research/2026-12-16-small-fixes.md`) |
| `src/tour.rs` | `RILL_TOUR=stops.txt`: many screenshots (camera, season, dusk, night) in one run |
| `tools/seasons_atlases.py` | Draws the autumn leaf atlases (`assets/textures/koyo_*.png`) |
| `src/tsukimi.rs` | Moon viewing: the kogetsudai sand cone raised in the dry garden's gravel with rake rings round it, the susuki clumps' places by the pond, and the moon-viewing seat (`--cam 12`) |
| `src/susuki.rs` | Susuki (Japanese silver grass): last year's clumps built at startup, straw leaves, nodding stalks and silver plumes cut from a drawn feather texture, swaying in the trees' breeze |
| `src/pond.rs` | The koi pond (basin, water, silt, rim stones, where the lily pads float) and the tsukubai |
| `src/lily.rs` | The lily pads: their shape, painted veins, relief, droplets and purple undersides, and the ride on the pond's rings and wakes |
| `src/koi.rs` | The koi's behavior: a loose shoal, burst-and-coast swimming, the startle and scatter when a pebble drops, and the pebbles themselves |
| `src/koi_rig.rs` | Each koi's spine: eight joints the swimming bends, and the weights that tie the body to them |
| `src/koi_mesh.rs` | The koi's bodies, fins and eyes, and each fish's painted pattern (`assets/shaders/koi.wesl`, `koi_prepass.wesl`: scales, mucus sheen, fins the sun shines through) |
| `src/ripple.rs` | Rings on the pond from pebbles and kissing koi, their echoes off the rim, and the wakes of koi near the surface, handed to the water's shader |
| `src/reflect.rs` | The pond's reflection: a mirror camera and the water's material (`assets/shaders/pond.wesl`; now `pond_bloodriver.wesl`, which also reads the pond's blood grid) |
| `src/relief.rs` | Relief mapping on the near trees' bark and the azumaya's thatch, from measured height maps; the panel's Surface relief box and `--no-relief`, `--relief-gain` |
| `src/needles.rs` | The garden pine's needles and the karikomi's leaves and flowers: mip chains for their atlases that keep the alpha coverage and the normal maps' length, so tufts and leaf cards hold their body at a distance, and the light a backlit pad, leaf or petal lets through |
| `src/shishi.rs` | The shishi-odoshi: steps its simulation by the pond's clock, draws the pool in the bore, the jet, the pour and the splashes, rings the pond and plays the stream, dump, drip and knock sounds |
| `src/shishi_sim.rs` | The shishi-odoshi's physics: a rigid rocker with real mass and inertia, and the water in its tube as a 1D shallow-water model |
| `tools/blender/` | Headless Blender scripts for the sakura and maples, pine, bamboo, karikomi shrubs, bridge, lanterns, fence, tsukubai, shishi-odoshi, pavilion, dragonflies and the dry garden's board edge |
| `tools/blender/bake.py`, `stone.py` | Shared Cycles baking (color, roughness and normal maps from node materials) and the granite of the lanterns and basin |
| `tools/relief_maps.py` | Builds the relief depth maps (`assets/textures/relief_*.png`) from the bark scans' height maps and the thatch height that `tools/blender/azumaya.py` bakes |
| `tools/fetch_textures.py`, `tools/leaves.py` | Fetch the CC0 Poly Haven and ambientCG scans the bakes start from (into `assets/vendor/textures`, which git ignores), and composite a tiling leaf texture (`leaves.py`; the karikomi no longer use it, since `tools/blender/karikomi.py` renders its own leaf atlases) |
| `tools/karesansui.py`, `tools/ground_detail.py` | The raked-gravel textures, the meadow detail texture and the moss lawn's color and normal maps |
| `tools/koto.py` | Synthesizes the koto music into `assets/audio/sakura_koto.ogg` |
| `tools/trickle.py` | Synthesizes the tsukubai's trickle into `assets/audio/tsukubai_trickle.ogg` |
| `tools/frogs.py` | Synthesizes the evening frogs into `assets/audio/frogs_*.ogg` |
| `tools/rain.py` | Synthesizes the rain's bed and its drops on water (`assets/audio/rain_bed.ogg`, `rain_water.ogg`) |
| `tools/crickets.py` | Synthesizes the bell crickets' warm and cool chirps (`assets/audio/cricket_*.ogg`) and the far cricket chorus loop (`assets/audio/crickets_far.ogg`) |
| `tools/owl.py` | Synthesizes a far Ural owl's territorial phrase (`assets/audio/owl_*.ogg`) |
| `tools/uguisu.py` | Synthesizes the bush warbler's three song types from Momose's measurements (`assets/audio/uguisu_*.ogg`) |
| `tools/wild.py` | Shared by the three above: woodland reverb, air absorption, Vorbis output, EBU R128 loudness and spectrograms |
| `tools/night_sheet.py` | Draws the night sounds' check sheet: each clip's spectrogram against the real species' documented features |
| `tools/shishiodoshi.py` | Synthesizes the shishi-odoshi's four knocks (soft to hard) into `assets/audio/shishi_knock_*.ogg` |
| `tools/shishi_sounds.py` | Cuts the shishi-odoshi's stream, dump and drips from two CC0 recordings into `assets/audio/shishi_*.ogg` |
| `tools/bell.py` | Synthesizes the distant temple bell (`assets/audio/bell.ogg`) |
| `tools/footsteps.py` | Synthesizes footsteps on grass, gravel, stone and wood from a heel-and-ball force (`assets/audio/step_*.ogg`) |
| `tools/furin.py` | Synthesizes the furin's strike rings from measured iron-bell modes (`assets/audio/furin_*.ogg`) |
| `tools/rustle.py` | Synthesizes the old dry bamboo rustle, leaf option D (`assets/audio/rustle.ogg`) |
| `tools/canopy.py` | Synthesizes wind in a green canopy, leaf option C (`assets/audio/canopy.ogg`) |
| `tools/suikinkutsu.py` | Synthesizes the drips in the jar under the tsukubai (`assets/audio/suikinkutsu.ogg`) |
| `tools/make_loops.py` | Cuts the recordings into loops in `assets/audio/` whose end runs into their start; the stream and leaf options' loops get one fixed gain to about -26 LUFS |
| `tools/make_plinks.py` | Cuts short water plinks from a CC0 trickle (`assets/audio/plink_*.ogg`) for stream options B and D |
| `tools/make_bubbles.py` | Synthesizes stream option E's calm, lively and rushing bubble loops (`assets/audio/proc_*.ogg`) |
| `tools/mix.py` | Estimates, without listening, how loud each sound layer arrives at each camera (`--stream` and `--leaves` pick the options) |
| `docs/research/` | Prior art and decisions |

## License

The code is licensed under either of [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your option.

The assets have their own sources and licenses, listed in `assets/PROVENANCE.csv` and
[docs/ASSETS.md](docs/ASSETS.md). Everything from someone else is CC0, with one exception: `rapids.ogg` and
`stream_close.ogg` in `assets/audio/` are cut from
[kurt's "Stream Sounds"](https://opengameart.org/content/stream-sounds) (CC-BY 3.0) and need that credit wherever
they go. The game no longer plays them.
