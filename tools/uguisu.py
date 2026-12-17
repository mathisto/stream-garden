"""Synthesize the Japanese bush warbler (uguisu, Horornis diphone) singing "hoo-hokekyo" far off
in the spring garden by day.

Every sound is synthesized; `docs/research/2026-12-16-night-sounds.md` has the sources. The model
follows Momose (1999), who measured 12,384 songs from 149 males in Kyoto and Nagano:

- **Two parts.** Each song opens with a constant-frequency whistle (the CF part, the "hoo")
  and ends in a fast frequency-modulated flourish (the FM part, "hokekyo").
- **Two kinds of song.** In type-H songs the whistle is one continuous note, mean 1.5 kHz
  (0.9 to 2.3 kHz), and the flourish lasts 0.37 s on average, sweeping from 1.1 kHz to 4.3 kHz
  over about three notes and eight turns of pitch. In type-L songs the whistle is broken into
  several short notes, mean 0.9 kHz, and the flourish is shorter (0.19 s) and lower (to 3 kHz).
  A male sings two to five song types, at least one of each kind.
- **Stereotyped flourish, wandering whistle.** From one rendition of a song type to the next the
  whistle's pitch shifts within a band of its own, but the flourish repeats almost exactly. So
  each song type here has one fixed flourish and several whistle pitches.
- **Loudness.** The whistle swells from quiet to full, as in Momose's Fig. 11; the flourish notes
  are louder still (his Fig. 10 puts them 3 dB to 10 dB above the first whistle note).
- **Tone.** Near-pure whistles: a faint second harmonic 24 dB down and nothing else.
- **Distance.** The bird sits in a far thicket, about 35 m off: the air takes a little of the
  flourish's top, and woodland reverberation (1.3 s to fall 60 dB) adds a tail.

The game sings these in bouts, a song every 7 s to 16 s (Momose's Fig. 9 peaks near 10 s),
avoiding the same song type twice running as real males do (`audio::Warbler`).

Writes assets/audio/uguisu_<type>_<n>.ogg for song types h1, h2 and l1, three renditions each
(48 kHz stereo, both channels the same, Vorbis through ffmpeg), and prints each song's whistle
pitch and length, its flourish range and length, and its loudness. With --png DIR it writes a
spectrogram of one song of each type.

    python -P -E tools/uguisu.py [--png DIR]
"""

import argparse
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(__file__))
from trickle import RATE  # noqa: E402
from wild import loudness, place_far, spectrogram_png, write_ogg  # noqa: E402

# Song types: whistle pitch band (Hz), whistle notes as (length, gap) s, and the flourish as
# segments of (time s, Hz) knots, each with a level; times run from the flourish's start.
TYPES = {
    "h1": {
        "cf": (1480.0, 1720.0),
        "whistle": [(1.05, 0.0)],
        "fm": [
            (0.55, [(0.000, 1480), (0.018, 1760), (0.042, 1430)]),
            (1.00, [(0.072, 1260), (0.098, 1130), (0.134, 3350), (0.156, 1700)]),
            (0.95, [(0.172, 1520), (0.214, 4550), (0.236, 2650), (0.252, 3850), (0.300, 2050)]),
        ],
    },
    "h2": {
        "cf": (1180.0, 1360.0),
        "whistle": [(0.95, 0.0)],
        "fm": [
            (0.5, [(0.000, 1250), (0.022, 1500), (0.046, 1230)]),
            (1.0, [(0.078, 1150), (0.116, 3050), (0.140, 1550)]),
            (0.9, [(0.160, 1420), (0.200, 3950), (0.228, 2300), (0.262, 1800)]),
        ],
    },
    "l1": {
        "cf": (860.0, 970.0),
        "whistle": [(0.17, 0.07), (0.19, 0.07), (0.20, 0.07), (0.24, 0.0)],
        "fm": [
            (0.6, [(0.000, 980), (0.020, 1150), (0.040, 960)]),
            (1.0, [(0.068, 1120), (0.104, 3050), (0.128, 1620), (0.148, 2550), (0.185, 1500)]),
        ],
    },
}
RENDITIONS = 3
GAP = 0.055  # between the whistle and the flourish, s


def smooth(x: np.ndarray, seconds: float) -> np.ndarray:
    k = max(int(seconds * RATE), 1)
    pad = np.pad(x, (k, k), mode="edge")
    return np.convolve(pad, np.ones(k) / k, mode="same")[k:-k]


def song(rng: np.random.Generator, kind: dict, cf: float) -> tuple[np.ndarray, float, float, float]:
    """One song, dry. Returns it with the whistle's length, the flourish's length and its top
    pitch."""
    whistle_len = sum(n + g for n, g in kind["whistle"])
    fm_len = max(seg[1][-1][0] for seg in kind["fm"])
    total = 0.1 + whistle_len + GAP + fm_len + 0.1
    n = int(total * RATE)
    t = np.arange(n) / RATE
    freq = np.full(n, cf)
    amp = np.zeros(n)
    # The whistle: steady pitch with a small rise into each note, swelling from about -18 dB
    # to full over the whole whistle.
    at = 0.1
    for k, (length, gap) in enumerate(kind["whistle"]):
        i0, i1 = int(at * RATE), int((at + length) * RATE)
        u = (t[i0:i1] - at) / length
        freq[i0:i1] = cf * (0.94 + 0.06 * np.clip((t[i0:i1] - at) / 0.035, 0, 1)) * (1 + 0.001 * np.sin(2 * np.pi * 6 * t[i0:i1]))
        swell_from = (at - 0.1) / whistle_len
        swell_to = (at + length - 0.1) / whistle_len
        swell = 10 ** (-18 / 20 * (1 - (swell_from + (swell_to - swell_from) * u) ** 0.7))
        amp[i0:i1] = swell * np.clip(u * length / 0.03, 0, 1) * np.clip((1 - u) * length / 0.02, 0, 1)
        at += length + gap
    # The flourish: each segment a continuous sweep through its knots, corners rounded.
    start = at + GAP
    top = 0.0
    for level, knots in kind["fm"]:
        ts = np.array([start + k[0] for k in knots])
        fs = np.array([k[1] for k in knots], dtype=float) * rng.uniform(0.995, 1.005)
        i0, i1 = int(ts[0] * RATE), int(ts[-1] * RATE)
        seg_t = t[i0:i1]
        freq[i0:i1] = np.interp(seg_t, ts, fs)
        length = ts[-1] - ts[0]
        u = (seg_t - ts[0]) / length
        # Louder where the note sweeps high, as a whistle carries most at its peak.
        lift = 0.75 + 0.25 * (freq[i0:i1] - fs.min()) / max(np.ptp(fs), 1.0)
        amp[i0:i1] = 1.6 * level * lift * np.clip(u * length / 0.006, 0, 1) * np.clip((1 - u) * length / 0.008, 0, 1)
        top = max(top, fs.max())
    freq = smooth(freq, 0.004)
    amp = smooth(amp, 0.002)
    phase = 2 * np.pi * np.cumsum(freq) / RATE
    x = amp * (np.sin(phase) + 0.063 * np.sin(2 * phase + 0.5))
    return x, whistle_len, fm_len, top


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--png")
    args = ap.parse_args()
    rng = np.random.default_rng(7_1999)
    for name, kind in TYPES.items():
        lo, hi = kind["cf"]
        for k in range(RENDITIONS):
            cf = lo + (hi - lo) * (k + rng.uniform(0.1, 0.9)) / RENDITIONS
            dry, whistle_len, fm_len, top = song(rng, kind, cf)
            # Room for the woodland tail.
            dry = np.pad(dry, (0, int(1.4 * RATE)))
            x = place_far(dry, rng, meters=35.0, wet=0.4, rt60=1.3)
            x = x / np.abs(x).max() * 0.5
            x[-int(0.15 * RATE) :] *= np.linspace(1, 0, int(0.15 * RATE))
            out = f"uguisu_{name}_{k}"
            lu = loudness(write_ogg(out, np.stack([x, x])))
            print(
                f"{out}: whistle {cf:.0f} Hz for {whistle_len:.2f} s in {len(kind['whistle'])} note(s), "
                f"flourish {fm_len:.2f} s up to {top:.0f} Hz, loudest 3 s {lu['S']:.1f} LUFS, "
                f"loudest 400 ms {lu['M']:.1f} LUFS"
            )
            if args.png and k == 0:
                os.makedirs(args.png, exist_ok=True)
                spectrogram_png(x, os.path.join(args.png, f"uguisu_{name}.png"), 6000, win=1024)


if __name__ == "__main__":
    sys.exit(main())
