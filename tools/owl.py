"""Synthesize a Ural owl (fukurou, Strix uralensis) hooting far off in the trees at night.

Every sound is synthesized; `docs/research/2026-12-16-night-sounds.md` has the sources.

The Ural owl is Japan's common owl, on all four main islands. The male's territorial song is a
deep, rhythmic series with a short pause after the first two notes, written "wohu ...
huw-huhuwo" in English field guides and "hoh-ho, goro-hoh, hoo-hoo" (or "goro-suke hoh-hoh") in
Japanese. A recordist in Hokkaido put a male's hoots at about 450 Hz; Scherzinger (1980) put the
peak of the pulsed hooting just under 500 Hz. Japanese birds are a little higher than European
ones. What we model:

- **Notes.** Each hoot is a soft, nearly pure tone near 450 Hz with a few quiet harmonics (the
  second about 10 dB under, the third about 22 dB under) and a breath of noise. It starts with
  a quick rise of a few percent (the "w"), holds, and sags about 6% as it ends.
- **Phrase.** "wo-hu" (two notes, 0.25 s and 0.3 s), a pause of 2.6 s to 3.4 s, then
  "huw, hu-hu, WO-ho": a first note, a quick rolling pair (the "goro"), and a long, loudest
  last note that falls away. About 6 s from the first note to the last.
- **Distance.** Heard from about 40 m off through woods: the air takes a little of the top, and a
  long, dark woodland tail (1.8 s to fall 60 dB) carries as much energy as the direct sound.

The game plays these rarely, from a far grove, a few phrases at a time (`audio::Owl`).

Writes assets/audio/owl_<n>.ogg (48 kHz stereo, both channels the same, Vorbis through ffmpeg,
three renditions by one bird, each 9 s) and prints each file's loudness, fundamental, the note
timing, and the share of energy below 1.5 kHz. With --png DIR it writes a spectrogram.

    python -P -E tools/owl.py [--png DIR]
"""

import argparse
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(__file__))
from trickle import RATE  # noqa: E402
from wild import loudness, peak_hz, place_far, spectrogram_png, write_ogg  # noqa: E402

F0 = 452.0
LENGTH = 9.0
RENDITIONS = 3


def hoot(rng: np.random.Generator, dur: float, f0: float, roll: bool = False) -> np.ndarray:
    """One hoot: a soft tone with a short rising onset and a falling end."""
    tail = 0.12
    n = int((dur + tail) * RATE)
    t = np.arange(n) / RATE
    u = np.clip(t / dur, 0, 1)
    # Onset rise (the "w"), a held middle, a sag at the end.
    f = f0 * (0.95 + 0.05 * np.clip(t / 0.06, 0, 1)) * (1 - 0.06 * u**2)
    f *= 1 + 0.004 * np.sin(2 * np.pi * 5.5 * t + rng.uniform(0, 6.3))
    phase = 2 * np.pi * np.cumsum(f) / RATE
    attack = np.clip(t / 0.05, 0, 1) ** 1.5
    release = np.where(t < dur, 1.0, np.exp(-(t - dur) / 0.035))
    swell = 0.85 + 0.15 * np.sin(np.pi * u)
    env = attack * release * swell
    if roll:
        # The "goro": a throaty flutter of the level at about 22 Hz.
        env *= 1 - 0.45 * (0.5 + 0.5 * np.sin(2 * np.pi * 22 * t))
    tone = np.sin(phase) + 0.32 * np.sin(2 * phase + 0.4) + 0.08 * np.sin(3 * phase + 1.1) + 0.03 * np.sin(4 * phase)
    # Breath: noise shaped around the tone, about 25 dB down.
    spec = np.fft.rfft(rng.standard_normal(n))
    fr = np.fft.rfftfreq(n, 1 / RATE)
    breath = np.fft.irfft(spec * np.exp(-(((fr - f0 * 1.5) / 500) ** 2)), n)
    breath *= 0.055 / max(np.std(breath), 1e-9)
    return env * (tone + breath)


def phrase(rng: np.random.Generator, f0: float) -> tuple[np.ndarray, list[tuple[float, float]]]:
    out = np.zeros(int(LENGTH * RATE))
    notes = []
    j = lambda a, b: rng.uniform(a, b)  # noqa: E731
    at = 0.4
    # "wo-hu"
    plan = [(at, j(0.23, 0.27), 1.0, 0.85, False)]
    at += plan[-1][1] + j(0.10, 0.14)
    plan.append((at, j(0.28, 0.33), 0.97, 0.75, False))
    at += plan[-1][1] + j(2.6, 3.4)
    # "huw, hu-hu, WO-ho"
    plan.append((at, j(0.28, 0.32), 1.0, 0.8, False))
    at += plan[-1][1] + j(0.16, 0.2)
    for _ in range(2):
        plan.append((at, j(0.11, 0.13), 0.98, 0.7, True))
        at += plan[-1][1] + j(0.05, 0.07)
    at += 0.05
    plan.append((at, j(0.42, 0.5), 1.02, 1.0, False))
    for start, dur, pitch, level, roll in plan:
        x = hoot(rng, dur, f0 * pitch, roll) * level
        i = int(start * RATE)
        out[i : i + len(x)] += x[: len(out) - i]
        notes.append((start, dur))
    return out, notes


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--png")
    args = ap.parse_args()
    rng = np.random.default_rng(1186_2)
    for k in range(RENDITIONS):
        dry, notes = phrase(rng, F0 * rng.uniform(0.985, 1.015))
        x = place_far(dry, rng, meters=40.0, wet=1.0, rt60=1.8)
        x = x / np.abs(x).max() * 0.5
        # The last few milliseconds fade to silence, whatever the tail is doing.
        x[-int(0.2 * RATE) :] *= np.linspace(1, 0, int(0.2 * RATE))
        name = f"owl_{k}"
        path = write_ogg(name, np.stack([x, x]))
        lu = loudness(path)
        spec = np.abs(np.fft.rfft(x)) ** 2
        f = np.fft.rfftfreq(len(x), 1 / RATE)
        low = spec[f < 1500].sum() / spec.sum()
        timing = ", ".join(f"{s:.2f}+{d:.2f}" for s, d in notes)
        print(
            f"{name}: fundamental {peak_hz(x, 200, 800):.0f} Hz, notes at {timing} s, "
            f"{low * 100:.0f}% of energy under 1.5 kHz, loudest 3 s {lu['S']:.1f} LUFS, loudest 400 ms {lu['M']:.1f} LUFS, "
            f"integrated {lu['I']:.1f} LUFS"
        )
        if args.png and k == 0:
            os.makedirs(args.png, exist_ok=True)
            spectrogram_png(x, os.path.join(args.png, "owl.png"), 2000, win=4096)


if __name__ == "__main__":
    sys.exit(main())
