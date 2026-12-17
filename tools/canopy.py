"""Synthesize wind in a green canopy: the leaf sound of option C (`audio::LeafStyle::C`).

Every sound is synthesized. Live leaves are soft and wet: in a breeze thousands of them move at
once, and what reaches the ear is a dense, smooth rush with its energy around 1 to 2 kHz (the
Institute of Acoustics measurement of deciduous trees in wind; see
docs/research/2026-12-14-leaf-sound-options.md), plenty of body down to about 250 Hz, and almost
no separate ticks. Dry leaves are the opposite: sparse, bright, clicky. `tools/rustle.py`, the
old bamboo rustle (option D), has no energy below 1 kHz at all, which is why it sounded dead.
Here:

- **Three leaf bands.** Noise shaped to a low body (250 Hz to 900 Hz), a mid rush (700 Hz to
  2.5 kHz) and a high sheen (2.5 kHz to 8 kHz). Each band shimmers on its own, a few dB at 3 Hz to
  8 Hz, the flutter of leaves on their stems.
- **Gusts.** A slow, uneven swell, periodic over the clip. As it rises the mid and high bands
  rise faster than the body, so the canopy brightens at a gust's crest, as recorded trees do
  (stronger wind, higher spectrum).
- **Soft touches.** Fifty or so a second at the crests and a few at the lulls: 6 ms to 15 ms
  bursts through a damped resonance between 700 Hz and 2.2 kHz, far under the rush.

Everything is placed on a circle of time, so the clip loops without a seam. The game adds its
own gust per tree (`audio::drive_rustle`).

Writes assets/audio/canopy.ogg (48 kHz stereo, Vorbis q8 through ffmpeg, 40 s) and prints its
level, band shares, centroid, swell, loop seam and L/R correlation, for checking without
listening.

    python -P tools/canopy.py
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

# (low Hz, high Hz, gust exponent): how fast each band follows the swell.
BANDS = [(250.0, 900.0, 0.8), (700.0, 2500.0, 1.4), (2500.0, 8000.0, 2.2)]
# Band levels relative to one another, linear.
BAND_GAIN = [1.0, 1.05, 0.75]


def band_noise(rng: np.random.Generator, n: int, lo: float, hi: float) -> np.ndarray:
    """Circular noise between `lo` and `hi`, with soft (fourth-order) edges."""
    spec = np.fft.rfft(rng.standard_normal(n))
    f = np.fft.rfftfreq(n, 1 / RATE) + 1.0
    shape = 1 / (1 + (lo / f) ** 4) / (1 + (f / hi) ** 4)
    x = np.fft.irfft(spec * shape, n)
    return x / np.sqrt((x**2).mean())


def periodic(n: int, rng: np.random.Generator, parts: list[tuple[int, float]]) -> np.ndarray:
    """A sum of sines with whole cycles over the clip, scaled to 0..1."""
    k = np.arange(n) / n
    w = np.zeros(n)
    for cycles, amp in parts:
        w += amp * np.sin(2 * np.pi * cycles * k + rng.uniform(0, 2 * np.pi))
    return (w - w.min()) / (w.max() - w.min())


def swell(n: int, rng: np.random.Generator) -> np.ndarray:
    """The gust: between about 0.25 and 1, a few slow crests over the clip."""
    w = periodic(n, rng, [(2, 0.6), (3, 0.4), (5, 0.3), (9, 0.15)])
    return 0.25 + 0.75 * w**1.5


def shimmer(n: int, rng: np.random.Generator) -> np.ndarray:
    """Leaf flutter: whole cycles from 3 Hz to 8 Hz over the clip, about +-2.5 dB."""
    parts = [(int(SECONDS * hz), rng.uniform(0.5, 1.0)) for hz in rng.uniform(3.0, 8.0, 7)]
    w = periodic(n, rng, parts)
    return 10 ** ((w - 0.5) * 5.0 / 20)


def touches(rng: np.random.Generator, n: int, gust: np.ndarray) -> np.ndarray:
    """Soft leaf-on-leaf touches, busier at the crests."""
    out = np.zeros(n)
    count = int(SECONDS * 30)
    starts = rng.integers(0, n, count * 3)
    starts = starts[rng.random(len(starts)) < gust[starts] ** 2][:count]
    m = len(starts)
    span = int(0.015 * RATE)
    t = np.arange(span)[None, :] / RATE
    dur = rng.uniform(0.006, 0.015, (m, 1))
    f = rng.uniform(700, 2200, (m, 1))
    env = np.sin(np.pi * np.clip(t / dur, 0, 1)) ** 2
    burst = rng.standard_normal((m, span)) * env
    ring = np.sin(2 * np.pi * f * t) * np.exp(-t / 0.004) * env
    tick = (0.5 * burst + ring) * rng.uniform(0.3, 1.0, (m, 1))
    idx = (starts[:, None] + np.arange(span)[None, :]) % n
    np.add.at(out, idx.ravel(), tick.ravel())
    fr = np.fft.rfftfreq(n, 1 / RATE)
    out = np.fft.irfft(np.fft.rfft(out) / (1 + (fr / 3000) ** 4), n)
    return out / (np.sqrt((out**2).mean()) + 1e-12)


def channel(rng: np.random.Generator, n: int, gust: np.ndarray) -> np.ndarray:
    x = np.zeros(n)
    for (lo, hi, power), g in zip(BANDS, BAND_GAIN):
        x += g * band_noise(rng, n, lo, hi) * shimmer(n, rng) * gust**power
    # Touches sit about 24 dB under the rush.
    x += 0.06 * touches(rng, n, gust)
    return x


def report(st: np.ndarray) -> None:
    mono = st.mean(axis=1)
    rms = np.sqrt((mono**2).mean())
    p = np.abs(np.fft.rfft(mono)) ** 2
    f = np.fft.rfftfreq(len(mono), 1 / RATE)
    tot = p[f >= 150].sum()
    share = [p[(f >= lo) & (f < hi)].sum() / tot * 100 for lo, hi in ((150, 300), (300, 1000), (1000, 4000), (4000, 24000))]
    cen = (p * f)[f >= 150].sum() / tot
    w = RATE // 4
    c = np.concatenate([[0.0], np.cumsum(mono**2)])
    env = np.sqrt((c[w:] - c[:-w]) / w)
    sw = 20 * np.log10(np.percentile(env, 95) / np.percentile(env, 5))
    seam = abs(mono[0] - mono[-1]) / (np.abs(np.diff(mono)).mean() + 1e-12)
    corr = np.corrcoef(st[:, 0], st[:, 1])[0, 1]
    print(
        f"canopy: {len(mono) / RATE:.0f} s, rms {20 * np.log10(rms):.1f} dBFS, bands 150-300 {share[0]:.0f}% "
        f"0.3-1k {share[1]:.0f}% 1-4k {share[2]:.0f}% >4k {share[3]:.0f}%, centroid {cen:.0f} Hz, "
        f"swell {sw:.1f} dB, loop seam {seam:.2f} of a typical step, L/R correlation {corr:.2f}"
    )


def main() -> None:
    rng = np.random.default_rng(2026)
    n = int(SECONDS * RATE)
    gust = swell(n, rng)
    # One gust for the whole tree; the leaves on each side are their own.
    left, right, common = channel(rng, n, gust), channel(rng, n, gust), channel(rng, n, gust)
    st = np.stack([0.7 * left + 0.3 * common, 0.7 * right + 0.3 * common], axis=1)
    st *= 0.5 / np.abs(st).max()
    report(st)
    with tempfile.TemporaryDirectory() as tmp:
        wav = os.path.join(tmp, "canopy.wav")
        write_wav(wav, st.T)
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libvorbis", "-q:a", "8", os.path.join(AUDIO, "canopy.ogg")],
            check=True,
        )


if __name__ == "__main__":
    main()
