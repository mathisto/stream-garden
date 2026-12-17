"""Synthesize spring rain (haru-same) for the garden: a steady bed of rain on leaves, moss and
gravel, and the sound of drops landing on still water.

Every sound is synthesized. Rain is many small impacts (Farnell, "Designing Sound", 2010, the rain
chapter). Far off they merge into a hiss: noise shaped in the frequency domain over the whole
clip, so it loops without a seam, with a broad hump about 2.6 kHz and a slow swell as the
rain thickens and thins. Near drops stand out as clicks on leaves and stone: short noise bursts
through a resonance of 0.9 to 4.2 kHz, a few dozen a second, each placed at its own point in the
stereo field. A drop on water entrains a small air bubble, which rings at the Minnaert frequency
(about 3.3 kHz for a bubble 1 mm across, f = 3.26 / r, r in mm) and rises in pitch as the bubble
nears the surface (Prosperetti and Oguz, "The impact of drops on liquid surfaces and the
underwater noise of rain", Annual Review of Fluid Mechanics 25, 1993). Light rain's small drops
make the high, clear "plinks"; larger drops make lower "plonks".

Writes assets/audio/rain_bed.ogg and assets/audio/rain_water.ogg (48 kHz stereo, Vorbis q5
through ffmpeg, 40 s each), events placed on a circle of time so each loops cleanly, and prints
each clip's level, spectral centroid and loop seam.

    python -P -E tools/rain.py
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


def shaped_noise(rng: np.random.Generator, n: int, shape) -> np.ndarray:
    """Periodic noise of length n whose power spectrum follows shape(f)."""
    f = np.fft.rfftfreq(n, 1 / RATE)
    spec = (rng.normal(size=f.size) + 1j * rng.normal(size=f.size)) * np.sqrt(shape(f))
    spec[0] = 0
    x = np.fft.irfft(spec, n)
    return x / np.sqrt(np.mean(x**2))


def periodic_lfo(rng: np.random.Generator, n: int, cycles: list[int], depth: float) -> np.ndarray:
    """A slow swell that returns to its start at the loop point."""
    t = np.arange(n) / n
    out = np.zeros(n)
    for c in cycles:
        out += np.sin(2 * np.pi * (c * t + rng.uniform()))
    return 1 + depth * out / len(cycles)


def place(out: np.ndarray, start: int, x: np.ndarray, pan: float) -> None:
    """Adds a mono event at sample `start`, wrapping round the loop, panned by constant power."""
    n = out.shape[1]
    idx = (start + np.arange(x.size)) % n
    a = (pan + 1) * np.pi / 4
    out[0, idx] += x * np.cos(a)
    out[1, idx] += x * np.sin(a)


def resonance(x: np.ndarray, f0: float, q: float) -> np.ndarray:
    """A two-pole resonator at f0 with quality q, as a direct recursion."""
    w = 2 * np.pi * f0 / RATE
    r = np.exp(-w / (2 * q))
    a1, a2 = 2 * r * np.cos(w), -r * r
    y = np.zeros_like(x)
    for i in range(x.size):
        y[i] = x[i] + a1 * (y[i - 1] if i else 0) + a2 * (y[i - 2] if i > 1 else 0)
    return y * (1 - r)


def bed(seed: int) -> np.ndarray:
    rng = np.random.default_rng(seed)
    n = int(SECONDS * RATE)

    # The far rain: a hump from 2 to 6 kHz over a gentle pink floor, cut below 150 Hz.
    def shape(f):
        f = np.maximum(f, 1.0)
        hump = np.exp(-((np.log(f / 2600.0)) ** 2) / (2 * 0.7**2)) * np.exp(-((f / 12000.0) ** 2))
        pink = (1000.0 / f) * (1 - np.exp(-((f / 150.0) ** 2)))
        return 0.5 * hump + 0.35 * pink

    out = np.zeros((2, n))
    for ch in range(2):
        out[ch] = shaped_noise(rng, n, shape) * 0.16
    swell = periodic_lfo(rng, n, [2, 3, 5], 0.18)
    out *= swell

    # Near drops on leaves, moss and stone: clicks through a resonance, about 45 a second.
    t = 0.0
    while t < SECONDS:
        t += rng.exponential(1 / 45)
        m = int(rng.uniform(0.004, 0.018) * RATE)
        burst = rng.normal(size=m) * np.exp(-np.arange(m) / (m / 5))
        click = resonance(burst, rng.uniform(900, 4200), rng.uniform(2, 6))
        click /= np.abs(click).max() + 1e-9
        loud = rng.lognormal(-2.0, 0.6) * swell[int(t * RATE) % n]
        place(out, int(t * RATE), click * loud, rng.uniform(-0.9, 0.9))
    return out


def water(seed: int) -> np.ndarray:
    rng = np.random.default_rng(seed)
    n = int(SECONDS * RATE)

    # The splash of many drops: a soft high hiss.
    def shape(f):
        f = np.maximum(f, 1.0)
        return np.exp(-((np.log(f / 4500.0)) ** 2) / (2 * 0.5**2)) * (1 - np.exp(-((f / 800.0) ** 2)))

    out = np.zeros((2, n))
    for ch in range(2):
        out[ch] = shaped_noise(rng, n, shape) * 0.05

    # Drops that entrain a bubble: a ringing tone rising as the bubble rises, 70 a second, most
    # of them small and high, a few large and low.
    t = 0.0
    while t < SECONDS:
        t += rng.exponential(1 / 70)
        radius_mm = float(np.clip(rng.lognormal(np.log(0.45), 0.55), 0.12, 2.5))
        f0 = 3260.0 / radius_mm
        if f0 > 16000:
            continue
        decay = 0.004 + 0.006 * radius_mm
        m = int(decay * 6 * RATE)
        tt = np.arange(m) / RATE
        f = f0 * (1 + 0.15 * tt / decay)
        phase = 2 * np.pi * np.cumsum(f) / RATE
        ping = np.sin(phase) * np.exp(-tt / decay) * np.minimum(1, tt * RATE / 24)
        # The impact's own click under it.
        k = min(m, int(0.002 * RATE))
        ping[:k] += rng.normal(size=k) * np.exp(-np.arange(k) / (k / 4)) * 0.3
        loud = rng.lognormal(-1.9, 0.5) * (0.5 + 0.5 * min(radius_mm, 1.0))
        place(out, int(t * RATE), ping * loud, rng.uniform(-0.8, 0.8))
    return out


def report(name: str, x: np.ndarray) -> None:
    mono = x.mean(axis=0)
    spec = np.abs(np.fft.rfft(mono)) ** 2
    f = np.fft.rfftfreq(mono.size, 1 / RATE)
    centroid = float((f * spec).sum() / spec.sum())
    rms = 20 * np.log10(np.sqrt(np.mean(x**2)))
    seam = float(np.abs(x[:, -1] - x[:, 0]).max())
    inside = float(np.percentile(np.abs(np.diff(x, axis=1)), 99.9))
    print(f"{name}: {SECONDS:.0f} s, rms {rms:.1f} dBFS, centroid {centroid:.0f} Hz, "
          f"loop seam step {seam:.4f} (99.9th percentile step inside {inside:.4f})")


def main() -> None:
    for name, x in (("rain_bed", bed(11)), ("rain_water", water(23))):
        x = x / np.abs(x).max() * 0.7
        with tempfile.TemporaryDirectory() as tmp:
            wav = os.path.join(tmp, name + ".wav")
            write_wav(wav, x)
            subprocess.run(
                ["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libvorbis", "-q:a", "5", os.path.join(AUDIO, name + ".ogg")],
                check=True,
            )
        report(name, x)


if __name__ == "__main__":
    sys.exit(main())
