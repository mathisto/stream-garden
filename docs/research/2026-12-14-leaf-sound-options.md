# Leaf sound options (2026-12-14)

The owner heard the wind in the leaves as "empty and dry, like dead leaves". The measurements agree:
the old sound, `tools/rustle.py`, put none of its energy below 1 kHz and about 600 ticks a second
on top, while recordings of green trees in wind carry about half their energy between 300 Hz and
1 kHz, with a spectral centroid near 1.5 kHz and almost no clicks. We replaced it with four options,
switched live in the panel (Sound, Leaves) or with `--leaves a|b|c|d`, played from all 19 trees and
bamboo stands at one loudness.

## Why the old rustle sounded dead

`tools/rustle.py` was written for bamboo as "a dry, airy hiss full of tiny ticks": noise shaped to
a hump at 2.5 kHz, rolled off below 500 Hz, plus 1 ms to 4 ms ticks at 2 kHz to 5.5 kHz. Measured
above 150 Hz (method under Candidates), it has 0% of its energy at 150 Hz to 300 Hz, 1% at 300 Hz to
1 kHz, 76% at 1 kHz to 4 kHz and 23% above 4 kHz, with a centroid of 3.1 kHz. Dry leaves sound like
that, stiff and bright, each touch a click. It also played only at the two bamboo groves and three bamboo
stands, so the sakura, maples and pine were silent.

## What green leaves in wind sound like

- An Institute of Acoustics field study measured the noise of deciduous trees blown by the wind and
  found a reasonably smooth spectral peak between 1 kHz and 2 kHz
  ([IOA, noise emitted by deciduous trees](https://www.ioa.org.uk/system/files/publications/CM%20READING%20NOISE%20EMITTED%20BY%20DECIDUOUS%20TREES%20BLOWN%20BY%20THE%20WIND.pdf)).
  It notes that the literature is thin: three pertinent references.
- Leaf rustle is broadband turbulence from many small impacts, and its spectrum rises with wind
  speed ([Science Insights](https://scienceinsights.org/what-noise-does-wind-make-and-how-is-it-created/),
  a secondary source). Our chosen recording shows the same thing: its centroid moves from 1.1 kHz
  in the lulls to 1.8 kHz at the crests.
- Games attach a wind-through-leaves sound to each tree and play it from the tree, over a general
  wind bed ([Yonder's audio journal](https://www.audiokinetic.com/en/blog/yonder-the-cloud-catcher-chronicles-an-episodic-audio-journal-episode-two-40-species-of-noise)).
  With many layers playing at once, each should stay subtle, and gusts can drive local foliage
  ([Audiokinetic, designing ambience systems](https://blog.audiokinetic.com/en/designing-ambience-systems-in-wwise/)).

We found no controlled comparison of green and dry leaves; the difference above comes from the
recordings themselves.

## Candidates

All twelve are Freesound CC0, found by searching CC0 sounds for wind, trees, leaves, foliage,
canopy and bamboo, and taken as high-quality Vorbis previews. Measured with a scratch script over
the whole file, above 150 Hz, after decoding to 48 kHz stereo:

- **Bands:** share of energy in each band.
- **Centroid:** spectral centroid, Hz.
- **Clicks:** the 99th percentile of the 2 kHz to 8 kHz envelope (5 ms) over its own 200 ms
  average, dB. Gust swells do not count; separate ticks do.
- **Spread:** 1 s levels, 5th to 95th percentile, dB.
- **L/R:** correlation of the two channels (1.00 means mono).
- **Tonal:** share of 43 ms frames with a peak 25 dB over the median at 2 kHz to 8 kHz (birds,
  cicadas).

| Freesound id | Author | Dur | Ch / rate | 150-300 | 0.3-1k | 1-4k | > 4k | Centroid | Clicks | Spread | L/R | Tonal | Verdict |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| [403051](https://freesound.org/people/teadrinker/sounds/403051/) | teadrinker | 81 s | 2 / 44.1k | 15% | 50% | 22% | 13% | 1698 | 2.1 | 12.9 | 0.48 | 0.0% | **A**: most body, fewest clicks |
| [523389](https://freesound.org/people/Anya_Media/sounds/523389/) | Anya_Media | 140 s | 2 / 48k | 13% | 41% | 29% | 17% | 2005 | 3.7 | 11.5 | 0.53 | 0.1% | **B**: close tree, far treetop roar |
| [699666](https://freesound.org/people/kvgarlic/sounds/699666/) | kvgarlic | 711 s | 2 / 44.1k | 25% | 14% | 35% | 25% | 2600 | 2.3 | 17.6 | -0.04 | 0.0% | rejected: thin body, odd events at 100, 130, 510 s |
| [869861](https://freesound.org/people/kvgarlic/sounds/869861/) | kvgarlic | 231 s | 2 / 96k | 62% | 4% | 17% | 17% | 1741 | 7.5 | 25.2 | 0.00 | 0.0% | rejected: wind on the mics, clicky, 25 dB swings |
| [435206](https://freesound.org/people/kvgarlic/sounds/435206/) | kvgarlic | 237 s | 2 / 44.1k | 13% | 30% | 28% | 28% | 2700 | 2.0 | 10.8 | 1.00 | 0.2% | rejected: mono, bright |
| [751473](https://freesound.org/people/Borgory/sounds/751473/) | Borgory | 147 s | 2 / 48k | 12% | 28% | 26% | 34% | 3336 | 4.0 | 12.2 | 1.00 | 0.0% | rejected: bright, dry |
| [547472](https://freesound.org/people/SamuelGremaud/sounds/547472/) | SamuelGremaud | 23 s | 2 / 48k | 7% | 79% | 12% | 2% | 843 | 3.0 | 13.2 | 0.79 | 0.0% | rejected: 23 s; a far-canopy bed later, perhaps |
| [575645](https://freesound.org/people/Garuda1982/sounds/575645/) | Garuda1982 | 57 s | 2 / 192k | 29% | 41% | 18% | 12% | 1515 | 5.1 | 10.1 | 0.29 | 0.0% | rejected: short, clickier than A and B |
| [81792](https://freesound.org/people/silencyo/sounds/81792/) | silencyo | 174 s | 2 / 48k | 11% | 36% | 52% | 1% | 1115 | 3.6 | 5.9 | 0.09 | 13.3% | rejected: pines, but birds or cicadas throughout |
| [615748](https://freesound.org/people/nyoz/sounds/615748/) | nyoz | 253 s | 2 / 48k | 19% | 29% | 39% | 14% | 2129 | 5.9 | 12.0 | 0.80 | 6.7% | rejected: bamboo, but birds, ocean, creaks |
| [808163](https://freesound.org/people/DreamSweetInSeaMajor/sounds/808163/) | DreamSweetInSeaMajor | 55 s | 1 / 48k | 5% | 6% | 16% | 73% | 6569 | 4.0 | 6.1 | 1.00 | 0.0% | rejected: bamboo creaking, no leaves |
| [815808](https://freesound.org/people/p1nh0/sounds/815808/) | p1nh0 | 54 s | 1 / 44.1k | 2% | 51% | 38% | 9% | 1460 | 9.1 | 26.2 | 1.00 | 0.4% | rejected: bamboo shaken by hand, clicky |
| old `rustle.ogg` | rill | 30 s | 2 / 48k | 0% | 1% | 76% | 23% | 3144 | 2.4 | 3.5 | 0.25 | 0.0% | kept as D, for comparison |
| new `canopy.ogg` | rill | 40 s | 2 / 48k | 4% | 55% | 33% | 7% | 1404 | 3.0 | 10.4 | 0.15 | 0.1% | **C** |

Three of the recordings carry more than half their energy below 80 Hz: wind buffeting the
microphones. Every loop we cut is high-passed at 120 Hz.

No bamboo recording was clean, so the bamboo stands play their option's canopy clip like the trees.

## What we built

- **Placement.** One mono voice in each tree's crown, for 9 sakura, 2 maples and the pine, and
  7 in the bamboo (the two groves and five stands): 19 voices in all (`scenery::leaf_spots`). Neighbors take an option's two
  microphones in turn, and each tree starts at its own point in the loop (spread by the golden
  ratio, never under 1.5 s apart on one clip), so no two trees sum to a comb filter.
- **Gusts.** Each tree's gain follows the gust front that sways the grass and trees
  (`trees::gust`). The recordings swell on their own, so the game moves them between 0.6 and 1.2
  of their base gain; the synthesized options move more (C 0.45 to 1.25, D 0.3 to 1.3).
- **Options.** A: summer trees, two 76 s mono loops from 403051. B: the close tree in gusts, two
  130 s mono loops from 523389, low-passed at 7 kHz because the 30 dB it needs lifts its
  microphones' hiss too (without it the loops measured 25% above 4 kHz). C: `tools/canopy.py`, three
  leaf bands (250 Hz to 900 Hz, 700 Hz to 2.5 kHz, 2.5 kHz to 8 kHz), each fluttering a few dB at
  3 Hz to 8 Hz, a slow swell that lifts the upper bands faster so the canopy brightens at a crest,
  and about 30 soft touches a second at the crests. D: the old rustle.
- **Levels.** Each option's base gain brings its clip to one loudness, `LEAF_LUFS` -30 at the
  reference distance (`audio::LeafStyle::base_gain`, tested). With option A, `tools/mix.py` puts
  the leaves 3 dB under the river at camera 3, 2 dB under at camera 9, 9 dB under at camera 1 and
  level with it at camera 4, the long view where the river is far. By raw power the brighter
  options read lower (D 7 dB under A at camera 3), but they are matched in LUFS, which weighs highs
  the way the ear does, as the stream options are.

## Open

- Nobody has listened to any option yet.
- A far-canopy bed (the roar of the wooded hills, not placed) would suit the far groves; 547472 or
  a quiet stretch of 523389 could serve.
- A clean recording of bamboo leaves in wind would give the bamboo its own voice.
- The panel switch runs the same respawn as the startup path, which a 40 s run with `--leaves c`
  exercised; nobody has clicked it yet.
