# Stream sound options (2026-12-14)

The owner still hears the stream as garbage after the move to plain panning and the TRP brook
(see [river water and sound](2026-12-12-river-water-and-sound.md), section "Plain panning and a
gentle brook"). This note asks how shipped games build small-stream sound, ranks the likely causes
of what we hear, measures more CC0 recordings, and proposes five options to switch between by ear.

Nothing here has been listened to. Every ranking comes from mechanism and measurement, so the first
job of the option panel is to confirm or overturn the ranking by ear.

## Recommendation

Build a settings-panel switch with five options, played one at a time, and let the owner A/B them
at the same camera:

| Option | Design | Tests which cause |
|---|---|---|
| A | One stereo bed, non-spatial, level from distance to the nearest water | Summing and mono collapse |
| B | One closest-point voice on the channel, a stereo recording split into two mono emitters across the water, plus plink one-shots | Point-source layout, plus detail |
| C | Current setup (8 mono emitters, two loops) | Baseline |
| D | Three layers: low body, mid babble, high sparkle, each with its own gain curve | Missing body and tin-can spectrum |
| E | Procedural bubble synthesis, rendered offline | Whether any recording is the problem |

Our bet is on A and D. The measurement that drives it: when we sum copies of our current loops at
different offsets, the event structure of the water collapses toward Gaussian noise (below). One
stereo recording played once keeps its splashes, and nothing in a game needs eight of them.

### Why C probably sounds the way it does, ranked

1. **Summing many emitters of the same material turns babble into hiss.** Water reads as water
   because it is sparse: independent bubble and splash events on top of a lower floor. Adding
   independent copies fills the gaps. We summed our own `stream_a` and `stream_b` loops at the
   emitter start offsets (`tools/sumtest.py` in the session scratchpad, equal gain) and measured the
   kurtosis of the 1 to 4 kHz energy envelope in 10 ms frames: 77 for one copy, 23 for two, 12.5 for
   four, 6.4 for eight (Gaussian noise is 3). Gain falls as 1/r, so close up the nearest emitter
   dominates and the effect is partial; from the overview cameras all eight are comparable and the
   result is nearly noise. This matches "white noisy" and "empty". McDermott and Simoncelli found
   that water is the one texture heard correctly from marginal statistics of independent band-pass
   events ([demo page](https://mcdermottlab.mit.edu/texture_examples/index.html)); take the events
   away and it stops sounding like water.
2. **Mono emitters from a spaced-pair recording lose the width.** Each emitter is one microphone
   channel, placed at a point. The ear hears real running water as an extended, decorrelated field
   (left and right differ at fine scale). Eight points, each a single mono voice, give eight
   pinpoints of hiss instead. The panner only moves each point left or right; it adds no
   decorrelation of its own. Splice's note applies: at distance "the stereo detail would fold to
   mono" anyway, so mono is acceptable far away and wrong close by
   ([Splice](https://splice.com/blog/audio-soundscape-for-video-games)).
3. **The spectrum is a narrow band.** TRP 567730 has 2% of its energy below 300 Hz and 10% above
   4 kHz; the loops add a 70 Hz high-pass, and seedling's distance muffle then removes the top of
   far emitters. What reaches the ear is 300 Hz to 3 kHz, which is what "tin canny" sounds like.
   The 70 Hz high-pass itself costs almost nothing (under 2% of energy lives there). Some
   candidates carry far more body: 264585 has 13% under 300 Hz, 869104 has 9%.
4. **Level pumping from the distance model.** Gain 1/r past 1 m at 6 m spacing, plus gain that
   follows simulated agitation, makes each emitter's level and its muffle move as the camera
   moves. Steady water should hold a steady level. A stream with a constant bed and a small
   agitation-driven layer on top would not pump.
5. **Processing of the loops.** `tools/make_loops.py` runs `loudnorm` (single pass, dynamic mode) on
   a near-stationary noise, which can ride gain slowly, normalizes quiet material up to -24 LUFS
   (raising the preview's encoder hiss with it), and re-encodes with Vorbis q6 a signal that was
   already a lossy Freesound preview. Noise-like signals are the hardest case for a Vorbis
   encoder; the result can sound swirly or stringy. Fix: a fixed, measured gain instead of `loudnorm`,
   and q8 or FLAC for the options test.
6. **The 70 Hz high-pass.** Negligible, see 3.

The earlier comb-filter explanation (identical copies in step) is fixed by the golden-ratio
offsets. It does not hurt to keep in mind that with a spaced-pair recording a mono sum also
comb-filters; the options below never sum the two channels.

## How shipped games do rivers and streams

What we could verify, and where we could not:

- **A long river is not a set of points. One emitter follows the listener.** An Audiokinetic
  answer says that for a very long river the most accurate and cheapest solution is a single
  emitter moved each frame to the point on the river closest to the player (perpendicular), with
  the spread curve on top ([Audiokinetic Q&A 11904](https://audiokinetic.com/qa/11904/howto-audio-ambience-in-arbitrarily-complex-area)).
  Audiokinetic's UE4 volumetric-emitter article does the same on a closed spline: find the
  closest point on the curve, put the emitter there
  ([blog](https://www.audiokinetic.com/en/volumetric_audio_emitter_for_custom_shapes_in_ue4/); we
  could not fetch it directly, so this is from search excerpts).
- **Wwise Multi-Position has two modes, and only one fits.** "Multi-source" is the sum of one
  emitter per position (a CPU optimization, with the volumes adding up). "Multi-directions"
  positions one sound at the position closest to the listener, and volumes do not add up
  ([Q&A 1177](https://audiokinetic.com/qa/1177/how-do-i-simulate-a-sound-that-is-not-a-point-sound-source)).
  Our current design is multi-source, the mode that sums. AkAmbient "Large Mode" is Unity only
  ([Q&A 12542](https://audiokinetic.com/qa/12542/there-akambient-large-mode-unreal-there-unity-integration)).
- **BeamNG's audio ribbon (FMOD)** keeps the closest-point rule and offers a Quad Emitter (four
  events: front, rear, left, right, projected from that point relative to the listener's
  orientation) that it recommends for rivers "where directionality matters". Level is
  speed times width times depth, and width drives an EQ parameter, so narrow stretches are
  brighter ([docs](https://documentation.beamng.com/world_editor/tools/audio_ribbon_editor/overview/)).
  This is the nearest published design to what we want.
- **Unreal** had `AmbientSoundSpline` in UE3, dropped in UE4. The community answers are a spline
  actor with one audio component moved to the closest point, or sound cues dropped at intervals
  ([forum](https://forums.unrealengine.com/t/audio-design-river-whither-ambientsoundspline/1553),
  [UE 5.3 tutorial](https://forums.unrealengine.com/t/community-tutorial-spline-based-sound-along-a-river-unreal-engine-5-3/2487383)).
- **Not found:** no talk or write-up we could open describes the water audio of Ghost of Tsushima,
  Red Dead Redemption 2, The Last of Us Part II, Horizon or Firewatch. The one lead is Sucker
  Punch's GDC session
  ["Big World, Small Team: Designing a Scalable Ambience System"](https://www.gdcvault.com/play/1026976/contactUs),
  a listing with no slides or video that we could read. A search for Firewatch and Horizon found
  interviews on music and 3D audio but nothing on streams. We will not claim a technique for those
  games.
- **Layering and one-shots are the sound designers' common practice, not a verified citation.** The
  pattern we know: a continuous bed (low body plus mid babble), a high "sparkle" layer, and
  randomized one-shots (drips, plinks, gurgles) scattered over the lifetime of the ambience
  ([Splice](https://splice.com/blog/audio-soundscape-for-video-games) says one-shot textures
  should be sporadic). Treat the layer split in option D as our hypothesis.
- **Stereo against mono:** forum advice favors mono sources for loopability and for placing in 3D,
  and stereo or quad beds for the wide ambience around the listener (same Splice and Freesound
  forum threads). Our case is the middle: a stereo bed near the water, a point voice far away.

## Procedural options, honestly

- **Farnell, "Designing Sound" (MIT Press, 2010),** Pure Data practicals for
  [bubbles](https://mitp-content-server.mit.edu/books/content/sectbyfn/books_pres_0/8375/designing_sound.zip/practical12.html)
  and [running water](https://mitp-content-server.mit.edu/books/content/sectbyfn/books_pres_0/8375/designing_sound.zip/practical13.html):
  a rising sine sweep per bubble, many bubbles at random times, depth and speed setting the
  sweeps. Dan Stowell ported them to SuperCollider.
- **van den Doel, [2005](https://www.cs.ubc.ca/~kevinlb/LCI/03/vandendoel-040312.html):** a
  stochastic stream of single-bubble sounds whose size and rate follow the flow; the fundamental
  claim is that bubbles carry the sound. Moss et al.
  ([Sounding Liquids](https://gamma.cs.unc.edu/SoundingLiquids/soundingliquids.pdf)) drove it from
  a shallow-water simulation, which is our situation.
- **Texture resynthesis:** McDermott and Simoncelli's statistics-based synthesis is judged
  realistic for water above all textures, and water was the only class that preferred the true
  cochlear filter bandwidths ([2011 paper](https://mcdermottlab.mit.edu/papers/McDermott_Simoncelli_2011_sound_texture_synthesis.pdf)).
  That favors statistical or granular resynthesis of a good recording (long grains, random
  positions, 50% overlap), which makes decorrelated copies without repeating.
- **How good:** we have not rendered or heard any of these. Our expectation, from the literature
  and general experience: a pure bubble model gives a convincing small-brook trickle and a recognizable
  but thin, "synthetic" result for a body of water; it needs the lower-frequency body from filtered
  noise to avoid the same missing-body complaint; it is not as good as a recording of real
  water. It earns its place because it follows agitation continuously and never loops. Option E
  tests that claim by ear instead of arguing it.

## Options, with files and processing

All sources are Freesound CC0 previews (Vorbis, 44.1 or 48 kHz, stereo). Loops: cut 110 s, 4 s
equal-power crossfade (`acrossfade=curve1=qsin:curve2=qsin`), no `loudnorm` dynamic mode; use a
measured fixed gain to about -26 LUFS integrated, then encode Vorbis q8 (or FLAC for the test).
Keep the high-pass at 40 Hz at most.

**A. Stereo bed, non-spatial.** One `SamplePlayer` on the main bus (not spatial), looping a stereo
loop of **869104** (Dolomites stream, 47% in 300 Hz to 1 kHz, 9% under 300 Hz, level range 3.7 dB
over 10 s windows) or **658614** (warmer, 2% above 4 kHz, possible birds). Gain =
`base * smoothstep` of distance to the nearest wet cell (full within 1 m, falling to a floor of
about 0.15 by 10 m) times the agitation factor now used. Files: `stream_bed_869104.ogg`,
`stream_bed_658614.ogg`. Cost: one voice. Risk: no direction at all; that is the point of the test.

**B. Closest-point voice with plinks.** Find the closest point on the channel centerline to the
listener each frame. Play the two channels of **690325** (Kervijen babbling creek, 96 kHz, near
zero L/R correlation, bright with 31% above 4 kHz) as two mono emitters placed 0.75 m to either
side of that point, across the flow, so each ear gets its own signal. Add 20 to 40 one-shot
plinks cut from **465619** (Nox_Sound, the sparsest detail at envelope variation 1.41) by an
isolated-peak detector, 80 to 300 ms with 5 ms fades, fired at random intervals of 0.4 to 3 s
at random points within 4 m of the closest point, gain by agitation. Files:
`stream_l_690325.ogg`, `stream_r_690325.ogg`, `plink_00..39.ogg`. Because the two emitters trace
the same point, the pair moves smoothly, with no emitter-to-emitter handover.

**C. Current setup.** `stream_a.ogg` and `stream_b.ogg`, unchanged, as the baseline.

**D. Layered body, babble, sparkle.** Body: **264585** (Micstand433, deep gurgle, 13% under
300 Hz, 50% in 300 Hz to 1 kHz) low-passed at 1.2 kHz, stereo, non-spatial, constant level
(flow only). Babble: **423623** (vollkornbrot, alpine creek, smooth with 49% in 300 Hz to 1 kHz,
LR correlation 0.78) band-passed 250 Hz to 3 kHz, one or two spatial emitters at the nearest
chutes, gain by agitation to the 0.6 power. Sparkle: **690325** high-passed at 3 kHz plus the B
plinks, spatial, gain by agitation to the power 1.0 so it grows fastest where the water breaks.
Files: `layer_body_264585.ogg`, `layer_babble_423623.ogg`, `layer_sparkle_690325.ogg`, plinks.
All three layers use different recordings, so they never sum into a comb.

**E. Procedural.** An offline script (`tools/make_bubbles.py`, to write) renders three stereo
loops (low, mid, high activity) of 110 s each: Poisson bubbles with van den Doel's size
distribution (radius about 0.5 to 5 mm; rate 20 to 400 per second), each a decaying chirped sine
(Minnaert frequency, f = 3.26 / r Hz with r in meters, rising about 0.1 f per ms), summed with a
very low-passed noise floor for body. The game crossfades between the three by agitation.
Files: `proc_low.ogg`, `proc_mid.ogg`, `proc_high.ogg`. A real-time Firewheel node is the later
step if the owner prefers it.

Processing summary: crossfade 4 s qsin; fixed gain to about -26 LUFS (-24 for C as it is now); a
40 Hz high-pass; no dynamic loudnorm; q8 Vorbis. At the options panel, match the level of A to E
within 1 LU of C at camera 3 so the owner is comparing sound, not loudness.

## Measured candidates

The 8 files marked "downloaded" are in `.scratch/stream_dl2/`, named `<id>_<user id>-hq.ogg`.
Durations and sample rates are from Freesound's page (the source file) and match the decoded
preview. All are CC0. Spectral bands are shares of mean power from 20 Hz. Crest is peak over RMS.
Std is the standard deviation of 1 s RMS, in dB, a measure of how stationary it is. Birds is the
share of 46 ms frames with a narrow 1.8 to 7.5 kHz peak more than 28 dB above the frame median;
under 1% means likely clean, above 3% needs a listen. This detector is crude (our old Hano van
Dalen creek, which had birds by ear, scored 0.3%), so treat it as a hint only.

| Freesound id | Author | Dur | Ch / rate | < 300 Hz | 300 Hz to 1 kHz | 1 to 4 kHz | > 4 kHz | Crest | Std 1 s | Birds | Character | Status |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| [869104](https://freesound.org/people/bassimat/sounds/869104/) | bassimat | 419 s | 2 / 48k | 9% | 47% | 39% | 5% | 25.8 | 0.93 | 0.1% | full, dark mountain stream, much body | downloaded |
| [658614](https://freesound.org/people/frenkfurth/sounds/658614/) | frenkfurth | 307 s | 2 / 44.1k | 8% | 42% | 48% | 2% | 30.0 | 1.18 | 4.9% | warm soft babble, little air; check for birds | downloaded |
| [264585](https://freesound.org/people/Micstand433/sounds/264585/) | Micstand433 | 63 s | 2 / 44.1k | 13% | 50% | 34% | 3% | 22.5 | 2.02 | 0.7% | deep gurgle, slow level drift (5.8 dB in 10 s) | downloaded |
| [423623](https://freesound.org/people/vollkornbrot/sounds/423623/) | vollkornbrot | 96 s | 2 / 48k | 5% | 49% | 42% | 4% | 16.4 | 0.35 | 0.4% | smooth mid babble, very steady | downloaded |
| [690325](https://freesound.org/people/bruno.auzet/sounds/690325/) | bruno.auzet | 295 s | 2 / 96k | 4% | 27% | 38% | 31% | 35.0 | 1.49 | 0.1% | bright, wide, detailed trickle | downloaded |
| [465619](https://freesound.org/people/Nox_Sound/sounds/465619/) | Nox_Sound | 70 s | 2 / 48k | 1% | 32% | 53% | 15% | 25.2 | 0.71 | 0.0% | calm bright trickle, sparse plinks, quiet (-42 dB) | downloaded |
| [527816](https://freesound.org/people/floft/sounds/527816/) | floft | 109 s | 2 / 48k | 5% | 43% | 34% | 18% | 24.9 | 0.43 | 0.0% | steady small creek, almost mono (L/R 0.95) | downloaded |
| [822631](https://freesound.org/people/hz37/sounds/822631/) | hz37 | 64 s | 2 / 48k | 0% | 20% | 69% | 11% | 21.9 | 0.65 | 1.0% | bright close creek, little body | downloaded |
| [628632](https://freesound.org/people/el_boss/sounds/628632/) | el_boss | 114 s | 2 / 44.1k | 3% | 42% | 48% | 7% | 20.1 | 3.28 | 0.0% | creek under a bridge, smooth, very low sparsity; likely reverberant | measured only |
| [220528](https://freesound.org/people/turbostream/sounds/220528/) | turbostream | 390 s | 2 / 44.1k | 6% | 49% | 41% | 4% | 30.1 | 2.31 | n/a | body-rich forest stream, level swings 8.8 dB | measured only |
| [527811](https://freesound.org/people/floft/sounds/527811/) | floft | 125 s | 2 / 48k | 12% | 40% | 24% | 24% | 27.8 | 0.37 | n/a | small creek, near mono | measured only |
| [527809](https://freesound.org/people/floft/sounds/527809/) | floft | 78 s | 2 / 48k | 2% | 34% | 47% | 17% | 24.7 | 0.27 | n/a | small creek, near mono | measured only |
| [510232](https://freesound.org/people/Singular_Estudio/sounds/510232/) | Singular_Estudio | 75 s | 2 / 96k | 12% | 41% | 41% | 6% | 21.3 | 0.31 | n/a | glacier-lake stream, smooth, low sparsity | measured only |
| [537759](https://freesound.org/people/steeltowngaming/sounds/537759/) | steeltowngaming | 77 s | 2 / 48k | 68% | 19% | 10% | 3% | 17.5 | 0.38 | n/a | rumble, a large river; rejected | measured only |
| [690326](https://freesound.org/people/bruno.auzet/sounds/690326/) | bruno.auzet | 186 s | 2 / 96k | 2% | 28% | 45% | 26% | 43.6 | 4.30 | n/a | same creek, moving recorder; level unsteady | measured only |
| [567730](https://freesound.org/people/TRP/sounds/567730/) (current) | TRP | 241 s | 2 / 48k | 2% | 41% | 47% | 10% | 23.7 | 0.55 | 0.0% | steady, close-miked forest brook | in game |
| 815124 (old) | AudioPapkin | 46 s | 2 / 96k | 6% | 52% | 36% | 7% | 18.7 | 0.41 | n/a | "Little river", most body of the old set; short | measured earlier |
| [767320](https://freesound.org/people/Hano_van_Dalen/sounds/767320/) (old) | Hano van Dalen | 139 s | 2 / 44.1k | 43% | 26% | 29% | 2% | 25.0 | 1.48 | 0.3% | rumble-heavy, birds by ear | rejected earlier |
| [241095](https://freesound.org/people/deleted_user_2906614/sounds/241095/) (old) | deleted user | 446 s | 2 / 48k | 0% | 8% | 42% | 50% | 31.0 | 1.43 | 1.1% | hiss above 1 kHz, birds by ear | rejected earlier |
| [446019](https://freesound.org/people/BurghRecords/sounds/446019/) (old) | BurghRecords | 64 s | 2 / 96k | 1% | 23% | 67% | 9% | 27.0 | 1.32 | n/a | thin mid-high trickle | measured earlier |
| [690075](https://freesound.org/people/nickjb/sounds/690075/) (old) | nickjb | 75 s | 2 / 44.1k | 1% | 20% | 55% | 25% | 31.2 | 0.30 | n/a | thin bright | measured earlier |
| [819768](https://freesound.org/people/pepasystem/sounds/819768/) (old) | pepasystem | 87 s | 2 / 48k | 7% | 21% | 57% | 15% | 19.6 | 0.59 | n/a | mono source stored as stereo (L/R 1.00) | measured earlier |
| 728092 (old) | author not recorded | 22 s | 2 / 44.1k | 13% | 38% | 41% | 8% | 23.0 | 0.18 | n/a | too short | rejected earlier |

Notes on the table:

- 815124's page URL was not re-checked; the id and author come from the earlier note.
- Stereo previews of mono sources have L/R correlation 1.00 (819768) and several are near mono
  (527809, 527811, 527816 at 0.93 to 0.95). Wide recordings are 690325 (0.00), 220528 (-0.22) and
  264585 (-0.23). Wide recordings are what options B and D want; near-mono ones are fine for
  non-spatial beds.
- Our own loops, `stream_a.ogg`: 36% in 300 Hz to 1 kHz, 50% in 1 to 4 kHz, 13% above 4 kHz,
  1% under 300 Hz. The processing took body away (TRP's original is 2% under 300 Hz, the loop 1%).
- Search source: Freesound pages for "gentle stream brook", "babbling creek" and "river stream
  ambience stereo", CC0 only, 60 s or longer filter. Two further queries returned HTTP 429 and
  were not repeated; a second sweep with a Freesound API token would find more.

## Built: the five options in the panel (2026-12-14)

The panel's Sound section now has a "Stream" box with the five options, each with a hover note,
and `--stream a|b|c|d|e` picks one at start. Switching despawns the old voices and spawns the new
option in the same frame. The code is `audio::StreamStyle` and `audio::Stream` in `src/audio.rs`.
Option A is the default: it plays one good recording unprocessed apart from gain, so it addresses
causes 1, 2 and 4 above (summing, mono pinpoints, pumping) at once, and it uses the recording with
the most body and no birds we could detect.

What each option plays:

- **A.** `stream_bed_869104.ogg`: bassimat's Dolomites stream, stereo, 113 s to 227 s of the
  recording (the steadiest stretch, 1 s levels within 1.8 dB). One voice through a volume node,
  not a panner. Gain is `0.6 * proximity * flow`: proximity is 1 within 1 m of the nearest wet
  cell and eases down to 0.15 by 10 m; flow is option C's curve, the river's mean agitation over
  its value at spawn, clamped to 1.6, to the power 0.6. We took 869104 over 658614 because
  658614 scored 4.9% on the birdsong hint.
- **B.** `stream_l_690325.ogg` and `stream_r_690325.ogg`: the two microphones of bruno.auzet's
  Kervijen creek (L/R correlation 0.00), 168 s to 282 s, as two mono emitters started at the
  same moment so the pair keeps its stereo image. Each frame they move to the river's centerline
  point nearest the listener (a line of points every 0.25 m, from the simulated depth) and sit either side
  of it **along** the flow, 0.4 times the listener's distance (0.75 m to 3 m) each way. The note
  proposed across the flow; from the bank that puts both in one direction, at two distances, so
  each ear would hear the same mix. Along the flow they land left and right of a listener on the
  bank. Plinks: 32 one-shots cut from Nox_Sound's trickle 465619 (`tools/make_plinks.py`, an
  isolated-peak detector, 96 to 116 ms each, peak -12 dBFS), fired every 0.4 to 3 s (shorter
  where the water is busier) at the busiest of 8 random wet points within 4 m of the closest
  point.
- **C.** Unchanged: `stream_a` and `stream_b`, eight emitters at camera 3.
- **D.** Body: `layer_body_869104.ogg`, the Dolomites stream from 290 s, low-passed at 1.2 kHz,
  stereo and not positioned, with A's proximity and flow. The note named Micstand433's 264585
  for the body, but that recording is 63 s, too short for a 110 s loop. Babble:
  `layer_babble_423623.ogg`, vollkornbrot's alpine creek band-passed 250 Hz to 3 kHz, one
  microphone, 90 s (the recording is 96 s). Sparkle: `layer_sparkle_690325.ogg`, the Kervijen
  creek from 20 s, high-passed at 3 kHz. One babble and one sparkle emitter at each of the two
  busiest chutes, started half a loop apart; babble follows the local agitation to the power 0.6,
  sparkle to the power 1.0, and B's plinks play as well.
- **E.** `proc_low`, `proc_mid`, `proc_high.ogg` from `tools/make_bubbles.py`: Poisson bubbles
  after van den Doel (Minnaert pitch 3.26 / r, damping 0.13 / r + 0.0072 r^-1.5, a rising chirp),
  radii on a power law (1.2 to 6 mm calm, 0.45 to 4 mm rushing), 25, 80 and 200 bubbles a second,
  loudness spread over 30 dB, plus low-passed noise for body. The first render, at 140 and 420
  bubbles a second with a narrow loudness spread, measured an envelope kurtosis of 4 (Gaussian
  noise is 3); the sparser one measures 21, 13 and 11, against 17 for the Dolomites bed. Three
  voices, not positioned, blended at equal power by the agitation within 1.5 m of the nearest
  water over the river's mean.

All new loops: 110 s (babble 90 s), a 4 s quarter-sine crossfade, a high-pass at 40 Hz or below,
one gain measured over the whole loop toward -26 LUFS, and Vorbis q8 (`tools/make_loops.py`,
`STREAM_LOOPS`). The gain is capped so the true peak stays under -1 dBFS; that cap held the
Kervijen loops at -28.3, -27.9 and -34.5 LUFS (sparkle), and the game gains make up the rest.
The sources are in `tools/fetch_assets.py` and `assets/PROVENANCE.csv`; copies sit under
`assets/vendor/sounds/` (`bassimat-stream`, `bruno-auzet-creek`, `vollkornbrot-creek`,
`nox-sound-trickle`).

### Measured levels

`--audio-check` now lists every stream voice with its clip and prints the stream's level with
each clip's measured loudness added (`audio::CLIPS`), so options that play different files can be
compared. A mono clip through the panner keeps its loudness (equal-power panning, 0.707 to each
ear), and a stereo bed plays as it is, so the clip's LUFS adds directly. The estimate leaves out
the panner's distance muffle (about 16 kHz cutoff at 10 m, negligible here) and the plinks.
Plinks do fire: `--audio-check` counted 2 in the first 2 s of option B at camera 3.

| Option | Camera 3 | Camera 4 (overview) |
|---|---|---|
| A | -30.4 LUFS | -45.2 LUFS |
| B | -30.7 to -30.8 LUFS | -43.8 LUFS |
| C | -30.7 LUFS | -45.0 LUFS |
| D | -30.6 LUFS | -46.0 LUFS |
| E | -30.5 LUFS | -45.5 LUFS |

All five are within 0.3 LU of option C at camera 3, and within 1.2 LU of it at the overview,
where the beds sit near their 0.15 floor and B's pair is about 7 m off. B and D get louder than
the beds as you walk right up to the water, since positioned voices fall as 1/r and the beds
stop rising within 1 m.

`tools/mix.py` parses the new voice lines (and takes `--stream`), and counts a bed that plays
everywhere as the sum of its channels rather than a mono mix.

### Not verified

Nobody has listened to any option. The levels above are estimates from gains and file loudness,
not a capture of the output. We did not click the panel box; the switch runs the same restart
code that `--stream` runs at start, which `--audio-check` exercised for every option. Whether 690325's
brightness (31% above 4 kHz) reads as detail or as hiss, and whether the synthesized bubbles
sound like water at all, are for the owner's ears.
