# The garden's sounds through the day and night (2026-12-16)

Item 13 of `2026-12-15-night-and-next.md`: bell crickets, a far owl and a day bird, with one mixer that moves
every layer with the Dusk and Night sliders. Every new voice is synthesized offline in Python with numpy; we
downloaded no recordings, and we read the sources below on the web without saving any audio.

## Bell cricket (suzumushi, Meloimorpha japonica)

What the sources give:

- Hozumi, Inagaki and Fukuda, "Acoustical Analysis and Evaluation of Psychological Effect of Cricket
  Songs", Trans. MRS Japan 33(2), 2008
  ([PDF](https://www.mrs-j.org/pub/tmrsj/vol33_no2/vol33_no2_505.pdf)), recorded one caged male of
  Homoeogryllus japonicus (a synonym of M. japonica) for 75 minutes. Their first table gives the fundamental at
  5 kHz with harmonics at 10 kHz and 15 kHz. Their Fig. 1A shows about one chirp a second over 6 s, each with
  a sharp, spiky onset and a long fading ring, over a steady band from other crickets.
- A 2026 study of the wing, summarized on a news aggregator (we could not reach the preprint), reports the
  stroke rate matched to a forewing resonance at about 4.6 kHz, with the file's tooth spacing narrowing
  along its length, which gives each stroke a small pitch gradient.
- An IEICE abstract (2020, [page](https://www.ieice.org/ken/paper/20200303D1Xm/)) describes the song as
  built of base units on a scale of about 50 ms, joined with changing amplitude and spacing.
- Japanese Wikipedia ([スズムシ](https://ja.wikipedia.org/wiki/スズムシ)) gives the call as "riin, riin",
  heard at night from late July through September, and notes that it is too high for an old telephone line.
- Crickets in general slow their pulse and chirp rates as the air cools (the long-known temperature rule for
  Oecanthus and Gryllus; see the review cited in
  [Effects of Increasing Temperature on Acoustic Advertisement in the Tettigoniidae](https://bioone.org/journals/journal-of-orthoptera-research/volume-25/issue-1/034.025.0101/Effects-of-Increasing-Temperature-on-Acoustic-Advertisement-in-the-Tettigoniidae/10.1665/034.025.0101.full)).
  We found no measured temperature curve for this species.

What we built (`tools/crickets.py`):

- Each chirp strings 13 to 16 wing strokes (warm) or 11 to 13 (cool), 36 ms to 46 ms each warm and 48 ms
  to 60 ms cool, with gaps of 5 ms to 17 ms. Each stroke is a 4.6 kHz tone gliding 2.5% down, with the
  second harmonic 14 dB under and the third 26 dB under, and a little band noise 30 dB down for the scrape.
  Half the chirps open with a stutter of two short strokes (the "ri"); every chirp fades 18 dB from its
  loudest stroke to its last (the "iin"). A warm chirp lasts about 0.65 s, a cool one about 0.8 s.
- 12 warm and 12 cool chirps (`cricket_warm_NN.ogg`, `cricket_cool_NN.ogg`).
- A 61 s far chorus (`crickets_far.ogg`): 26 crickets 12 m to 45 m off, each at its own pitch (within 7%),
  pace (0.85 s to 1.25 s) and bouts, through air absorption and a short woodland tail, with each cricket
  leaning to one ear so the two channels correlate at only 0.33. Chirps sit on a circle of time, so the loop
  has no seam (its end-to-start step is 0.043 against 0.31 inside the clip).

In the game (`audio::sing_crickets`), eight crickets sit in the grass along both banks and beside the pond.
Each plays the shared chirps at its own speed (its own carrier, within 4%), pace and loudness, in bouts of
25 s to 90 s with rests of 2 s to 12 s between them (rests twice as long at full night). Because each chirp
is scheduled live, the chorus never loops. As the night cools, a cricket picks cool chirps more often,
spaces them further apart (0.95 s at dusk to 1.45 s at full night), plays them 2% slower, and the layer
drops by 30%.

Adopted: a pure tone near 4.6 kHz rather than Hozumi's 5 kHz, as the wing study measured the resonance
directly; the 10 kHz and 15 kHz harmonics. Rejected: one long looping chorus per position, which would
have needed a warm and a cool copy of each loop playing at once to cross between them, and would have
repeated.

## Ural owl (fukurou, Strix uralensis)

- [Wikipedia](https://en.wikipedia.org/wiki/Ural_owl): the male's territorial song is "a deep rhythmic
  series of notes with a short pause after the first two notes", phrases repeated every several seconds;
  singing peaks late in the evening; the species is quiet for a large owl and can stay silent for nearly
  two days. Two subspecies cover Japan's four main islands.
- A xeno-canto recordist in Hokkaido gave a male at about 450 Hz and a female at 470 Hz and 580 Hz; a forum
  post quotes Scherzinger (1980) for pulsed hooting with a peak just under 500 Hz; Sound Approach notes that
  Japanese birds sound like European ones, a little higher (all via the search results for
  [xeno-canto's Ural owl pages](https://xeno-canto.org/species/Strix-uralensis); the forum itself refused
  our fetch).
- Zhou et al., "Individual Identification of Male Ural Owls Based on Territorial Calls", J. Raptor Research
  54(1), 2020 ([abstract](https://bioone.org/journals/Journal-of-Raptor-Research/volume-54/issue-1/0892-1016-54.1.57/Individual-Identification-of-Male-Ural-Owls-Based-on-Territorial-Calls/10.3356/0892-1016-54.1.57.short)),
  measured note lengths, gaps and the "humps" in each note; the values were behind a paywall.
- Canon's bird gallery ([アオバズク](https://global.canon/ja/bird-branch/photo-gallery/aobazuku/)) gives the
  Japanese rendering "goro-suke, hoh-hoh", much lower than the brown hawk-owl's "hoh-hoh".

What we built (`tools/owl.py`): one male at 452 Hz, three renditions. Each phrase is "wo-hu" (0.25 s and
0.3 s), a pause of 2.6 s to 3.4 s, then "huw, hu-hu, WO-ho", with the quick pair fluttered at 22 Hz for the
"goro". Each hoot rises a few percent at its onset and sags 6% at its end, with the second harmonic 10 dB
under and the third 22 dB under. The clip is placed 40 m off in woods: air loss and a woodland tail that
falls 60 dB in 1.8 s and carries as much energy as the direct sound. In the game it calls from a far grove
west of the garden, 36 m to 40 m from the cameras, in a first bout 20 s to 45 s into the night, two to four
phrases about half a minute apart, then three to five minutes of silence.

The note timing inside the second phrase is our reading of the field-guide renderings; we could not read
Zhou's measurements.

## Japanese bush warbler (uguisu, Horornis diphone)

Momose, "Structure of Territorial Songs in the Japanese Bush Warbler (Cettia diphone)", Mem. Fac. Sci. Kyoto
Univ. 16, 1999 ([PDF](https://repository.kulib.kyoto-u.ac.jp/dspace/bitstream/2433/258927/1/mfsku-bn_16_2_55.pdf)),
measured 12,384 songs from 149 males. We followed it closely:

- Every song is a constant-frequency whistle (the "hoo") and then a frequency-modulated part (the
  "hokekyo").
- Type-H songs have one continuous whistle, mean 1.52 kHz (0.88 kHz to 2.35 kHz), and an FM part of
  0.37 s from 1.14 kHz to 4.25 kHz on average, with about three notes and eight turns of pitch. Type-L songs
  break the whistle into several short notes, mean 0.91 kHz, with a shorter, lower FM part (0.19 s, to
  3.05 kHz).
- Each male sings two to five song types and rarely repeats one twice running (Fig. 8: 7% to 31%).
- From one rendition to the next the whistle's pitch shifts within its own band, but the FM part repeats
  almost exactly.
- Songs come 7 s to 16 s apart, end to end, most often near 10 s (Fig. 9).
- The whistle swells from quiet to full (Fig. 11), and the FM notes are louder than the first whistle note
  (Fig. 10).

[Boesman's note in Birds of the World](https://birdsoftheworld.org/bow/ornith-notes/JN100254) confirms the
mainland races open with a whistle near 2 kHz or lower and reach 3 kHz to 5 kHz in the second part.

What we built (`tools/uguisu.py`): three song types for one male (h1 at 1.48 kHz to 1.72 kHz, h2 at
1.18 kHz to 1.36 kHz, l1 at 0.86 kHz to 0.97 kHz, in four notes), three renditions each with the whistle at a
different pitch and the same FM part. The FM contours trace Momose's Fig. 6: a small hump, then sweeps to
3.35 kHz and 4.55 kHz for h1. Tones are pure with a second harmonic 24 dB down; the whistle swells 18 dB;
the FM notes peak 4 dB above the whistle's end. Placed 35 m off with a 1.3 s woodland tail. In the game the
bird sings from a thicket in a far grove north of the garden, in bouts of 4 to 10 songs spaced as Momose
measured, then 45 s to 150 s of quiet, avoiding the last song type 85% of the time.

Is it convincing? The spectrograms match the documented structure and ranges (see the check sheet). The
whistles are pure tones, which is what the real bird sings, so this is the kind of birdsong that
synthesizes best. A listener should still judge it; if it sounds artificial, `WARBLER_GAIN` set to 0
removes it without touching anything else.

## The mixer

`audio::layers(dusk, night)` sets every layer in one place, and `audio::mix_soundscape` eases the live
levels toward it with a 2 s time constant, so a slider drag crossfades. Factors on each layer's own gain:

| Layer | Afternoon | Dusk | Blue hour (Night 0) | Full night (Night 1) |
|---|---|---|---|---|
| Bush warbler | 1 | 0 (gone by Dusk 0.75) | 0 | 0 |
| Frogs | 0 | 1 | 1 | 0.4 (about -8 dB) |
| Crickets | 0 | 1 (from Dusk 0.65) | 1 | 0.7, slower and cooler |
| Owl | 0 | 0 | 0 | 1 (from Night 0.15) |
| Wind in the leaves | 1 | 1 | 1 | 0.55 (about -5 dB) |

The temple bell keeps its own rule (`audio::bell_gain`).

## Loudness

We matched levels the way `tools/mix.py` does: each clip's EBU R128 loudness (measured by the tools above
and kept in `audio.rs` as `CHIRP_LUFS`, `FAR_CRICKETS_LUFS`, `OWL_LUFS` and `WARBLER_LUFS`), plus the panner's
gain and 1/r loss at each camera from `--audio-check`. For the crickets the check sums every cricket by
energy, weighted by the share of time it chirps (0.7 s chirps), and adds the far chorus. For the birds it
gives the loudest moment of a call (400 ms for the warbler, 3 s for the owl), so those figures sit higher
than an average would. The stream's figure is the existing `--audio-check` estimate.

Relative to the stream at the same camera, in LU (stream A, leaves A):

| Camera, time | Stream | Frogs | Leaves | Crickets (grass, far) | Warbler peak | Owl peak |
|---|---|---|---|---|---|---|
| 3 (bank), afternoon | -30.5 LUFS | | -2.9 | | -8.5 | |
| 3, dusk | -30.4 LUFS | -3.4 | -4.8 | -5.5 (-7.0, -10.8) | | |
| 3, full night | -30.6 LUFS | -11.2 | -9.9 | -9.6 (-11.7, -13.7) | | -12.0 |
| 6 (pond), afternoon | -37.1 LUFS | | -0.6 | | +0.9 | |
| 6, dusk | -37.0 LUFS | +2.9 | -1.4 | -1.3 (-4.5, -4.2) | | |
| 6, full night | -37.2 LUFS | -4.8 | -5.9 | -5.0 (-9.2, -7.1) | | -4.7 |

The first pass had the warbler's peaks as loud as the river on the bank and the owl 4 LU under it; we cut
the warbler by 9 dB and the owl by 8 dB so both read as far off. The crickets came down 2 dB, and the frogs
now ease off further at night, so by full night the crickets lead the frogs and the whole night sits 5 LU
to 10 LU under the water.

Gains: `CRICKET_GAIN` 0.1 per chirp, `FAR_CRICKET_GAIN` 0.05, `WARBLER_GAIN` 1.4 and `OWL_GAIN` 2.4 (the birds
sit 29 m and 40 m from camera 3, so the panner takes 29 dB to 32 dB from them).

## Verification

- `tools/night_sheet.py` draws `.scratch/lanes/audio/compare.png`: each shipped clip's spectrogram with the
  documented frequencies dashed on it and the sources beside it.
- `--audio-check` prints the layers, the crickets (count, nearest, chirp period, chirps so far, loudness at
  the ears from the grass and from the far chorus), and the warbler's and owl's distance, gain, loudness at
  the ears, calls so far and next call.
- We cannot listen. A person should check by ear that the warbler and the owl sound alive and that the
  crickets sit under the water.

## Weak points

- The garden is in spring (sakura in bloom, frogs), and the bell cricket sings from late July to
  September. The brief asked for it; a stricter season would swap it for a spring night insect, of which
  Japan has few loud ones.
- The cricket's temperature response is the general cricket rule, not measured for this species.
- The owl's inner timing is our reading of transcriptions.
