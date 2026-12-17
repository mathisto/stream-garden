"""Synthesize bamboo leaves rustling in the breeze, for the two bamboo groves.

Every sound is synthesized. Bamboo leaves are long, thin and papery, and in a breeze they make
a dry, airy hiss full of tiny ticks where leaves touch. Here:

- **Hiss.** Noise shaped in the frequency domain to a broad hump around 2.5 kHz, rolled off below
  500 Hz and above 7 kHz, with a slow, uneven flutter in level as the leaves lift and settle.
- **Ticks.** About 900 a second at the busiest and a few hundred at the quietest: each a 1 ms to
  4 ms burst of noise through a resonance between 2 kHz and 5.5 kHz, its rate following the
  flutter, so the texture thickens when the hiss swells.

Everything is placed on a circle of time, so the clip loops without a seam. The game sets the
level: a low murmur, rising as each gust crest passes the grove (`audio::drive_rustle`).

Writes assets/audio/rustle.ogg (48 kHz stereo, Vorbis through ffmpeg, 30 s) and prints, for
checking without listening, its level, spectral centroid, how much the level swells and the
loop seam.

    python tools/rustle.py
"""

import os
import subprocess
import sys
import tempfile

import numpy as np

sys.path.insert(0, os.path.dirname(__file__))
from trickle import RATE, write_wav  # noqa: E402

SECONDS = 30.0
AUDIO = os.path.join(os.path.dirname(__file__), "..", "assets", "audio")


def shaped(rng: np.random.Generator, n: int) -> np.ndarray:
    """Circular noise with a broad hump around 2.5 kHz."""
    spec = np.fft.rfft(rng.standard_normal(n))
    f = np.fft.rfftfreq(n, 1 / RATE)
    hump = np.exp(-((np.log(f + 1) - np.log(2500)) ** 2) / (2 * 0.7**2))
    hump *= 1 / (1 + (500 / (f + 1)) ** 4) / (1 + (f / 7000) ** 6)
    x = np.fft.irfft(spec * hump, n)
    return x / np.abs(x).max()


def flutter(n: int, rng: np.random.Generator) -> np.ndarray:
    """A slow, uneven swell between about 0.45 and 1, periodic over the clip."""
    k = np.arange(n) / n
    w = np.zeros(n)
    for cycles, amp in ((3, 0.5), (7, 0.3), (13, 0.2), (29, 0.12)):
        w += amp * np.sin(2 * np.pi * cycles * k + rng.uniform(0, 6.28))
    w = (w - w.min()) / (w.max() - w.min())
    return 0.45 + 0.55 * w


def ticks(rng: np.random.Generator, n: int, level: np.ndarray) -> np.ndarray:
    out = np.zeros(n)
    count = int(SECONDS * 600)
    # Thinned by the flutter: busier when the leaves lift.
    starts = rng.integers(0, n, count * 2)
    starts = starts[rng.random(len(starts)) < level[starts] ** 2][:count]
    # All ticks at once: rows of one length, each shaped by its own duration and pitch.
    m = len(starts)
    span = int(0.004 * RATE)
    t = np.arange(span)[None, :] / RATE
    dur = rng.uniform(0.001, 0.004, (m, 1))
    f = rng.uniform(2000, 5500, (m, 1))
    burst = rng.standard_normal((m, span)) * np.exp(-t / (dur / 3)) * (t < dur)
    # A quick resonance: the leaf's own ring, damped hard.
    ring = np.sin(2 * np.pi * f * t) * np.exp(-t / 0.0012)
    tick = (0.6 * burst + ring) * rng.uniform(0.2, 1.0, (m, 1))
    idx = (starts[:, None] + np.arange(span)[None, :]) % n
    np.add.at(out, idx.ravel(), tick.ravel())
    # The bursts are white; leaves are not. Roll off above 6 kHz, circularly.
    fr = np.fft.rfftfreq(n, 1 / RATE)
    out = np.fft.irfft(np.fft.rfft(out) / (1 + (fr / 6000) ** 4), n)
    return out / np.abs(out).max()


def channel(rng: np.random.Generator, n: int) -> np.ndarray:
    level = flutter(n, rng)
    x = shaped(rng, n) * level + 0.3 * ticks(rng, n, level)
    return x


def report(st: np.ndarray) -> None:
    mono = st.mean(axis=1)
    rms = np.sqrt((mono**2).mean())
    spec = np.abs(np.fft.rfft(mono))
    freqs = np.fft.rfftfreq(len(mono), 1 / RATE)
    centroid = (spec * freqs).sum() / spec.sum()
    # Quarter-second level, from a running sum (a direct convolution takes minutes).
    w = RATE // 4
    c = np.concatenate([[0.0], np.cumsum(mono**2)])
    env = np.sqrt((c[w:] - c[:-w]) / w)
    swell = 20 * np.log10(np.percentile(env, 95) / np.percentile(env, 5))
    seam = abs(mono[0] - mono[-1]) / (np.abs(np.diff(mono)).mean() + 1e-12)
    corr = np.corrcoef(st[:, 0], st[:, 1])[0, 1]
    print(
        f"rustle: {len(mono) / RATE:.0f} s, rms {20 * np.log10(rms):.1f} dBFS, centroid {centroid:.0f} Hz, "
        f"swell {swell:.1f} dB (5th to 95th percentile), loop seam {seam:.2f} of a typical step, L/R correlation {corr:.2f}"
    )


def main() -> None:
    rng = np.random.default_rng(1919)
    n = int(SECONDS * RATE)
    # Two leaf masses, one for each ear: the grove is wide, so its sides differ.
    left, right = channel(rng, n), channel(rng, n)
    common = channel(rng, n)
    st = np.stack([0.6 * left + 0.4 * common, 0.6 * right + 0.4 * common], axis=1)
    st *= 0.5 / np.abs(st).max()
    report(st)
    with tempfile.TemporaryDirectory() as tmp:
        wav = os.path.join(tmp, "rustle.wav")
        write_wav(wav, st.T)
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libvorbis", "-q:a", "5", os.path.join(AUDIO, "rustle.ogg")],
            check=True,
        )


if __name__ == "__main__":
    main()
