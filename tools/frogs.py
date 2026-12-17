"""Synthesize the spring evening's frogs: slow, whistled trills from a few voices, for the pond
and the river banks once the sun is down.

Every sound is synthesized. The call is modeled loosely on a Japanese stream frog's song: a
few clear whistles that start apart and run together into a trill, each note a near-pure tone
that slides up a little (about 2 kHz to 2.6 kHz), with a faint second harmonic. A phrase holds
4 to 11 notes, the gaps between them shrinking from 0.4 s to 0.09 s, and each voice sings one
every 4 s to 11 s, so the chorus is mostly rest. Every clip holds three voices at slightly
different pitches. Phrases are placed on a circle of time, so the clip loops without a seam.

Writes assets/audio/frogs_<n>.ogg (48 kHz stereo, Vorbis through ffmpeg, 40 s each), one per
seed, and prints for each clip its level, the share of time a voice is singing, its spectral
centroid and the loop seam.

    python tools/frogs.py
"""

import os
import subprocess
import sys
import tempfile

import numpy as np

sys.path.insert(0, os.path.dirname(__file__))
from trickle import RATE, write_wav  # noqa: E402

SECONDS = 40.0
AUDIO = os.path.join(os.path.dirname(__file__), "..", "assets", "audio")
SEEDS = (3, 17, 29)


def note(n: int, f0: float, rng: np.random.Generator) -> np.ndarray:
    t = np.arange(n) / RATE
    dur = n / RATE
    # A small upward slide, with a touch of vibrato.
    f = f0 * (1 + 0.22 * (t / dur) ** 0.7) * (1 + 0.006 * np.sin(2 * np.pi * 28 * t))
    phase = 2 * np.pi * np.cumsum(f) / RATE
    env = np.sin(np.pi * np.clip(t / dur, 0, 1)) ** 1.5
    return env * (np.sin(phase) + 0.08 * np.sin(2 * phase + rng.uniform(0, 6.28)))


def voice(rng: np.random.Generator, n: int, pitch: float, loud: float) -> tuple[np.ndarray, int]:
    out = np.zeros(n)
    singing = 0
    t = rng.uniform(0, 8)
    while t < SECONDS:
        notes = int(rng.integers(4, 12))
        gap = 0.4
        at = t
        for k in range(notes):
            length = rng.uniform(0.08, 0.15) if k < notes - 3 else rng.uniform(0.05, 0.08)
            m = int(length * RATE)
            x = note(m, pitch * rng.uniform(0.97, 1.03), rng) * loud * (0.6 + 0.4 * k / notes)
            start = int(at * RATE)
            idx = (start + np.arange(m)) % n
            out[idx] += x
            singing += m
            at += length + gap
            gap = max(0.09, gap * rng.uniform(0.62, 0.8))
        t = at + rng.uniform(4, 11)
    return out, singing


def chorus(seed: int) -> tuple[np.ndarray, float]:
    rng = np.random.default_rng(seed)
    n = int(SECONDS * RATE)
    total = np.zeros(n)
    sung = 0
    for v in range(3):
        x, s = voice(rng, n, rng.uniform(1900, 2300), (1.0, 0.6, 0.35)[v])
        total += x
        sung += s
    total /= np.abs(total).max()
    return total * 0.7, sung / (3 * n)


def main() -> None:
    for i, seed in enumerate(SEEDS):
        x, duty = chorus(seed)
        name = f"frogs_{i}"
        with tempfile.TemporaryDirectory() as tmp:
            wav = os.path.join(tmp, name + ".wav")
            write_wav(wav, np.stack([x, x]))
            subprocess.run(
                ["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libvorbis", "-q:a", "5", os.path.join(AUDIO, name + ".ogg")],
                check=True,
            )
        spec = np.abs(np.fft.rfft(x)) ** 2
        f = np.fft.rfftfreq(len(x), 1 / RATE)
        centroid = float((f * spec).sum() / spec.sum())
        rms = 20 * np.log10(np.sqrt(np.mean(x**2)))
        # A note can run across the loop point; the seam is clean if its step is no bigger than
        # the steps inside the clip.
        seam = float(abs(x[-1] - x[0]))
        inside = float(np.abs(np.diff(x)).max())
        print(
            f"{name}: {SECONDS:.0f} s, rms {rms:.1f} dBFS, voices singing {duty * 100:.0f}% of the time, "
            f"centroid {centroid:.0f} Hz, loop seam step {seam:.4f} (largest step inside {inside:.4f})"
        )


if __name__ == "__main__":
    sys.exit(main())
