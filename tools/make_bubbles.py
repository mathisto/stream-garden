"""Synthesize the procedural stream loops of option E: assets/audio/proc_{low,mid,high}.ogg.

No recording: each loop is thousands of single air bubbles ringing in water, after van den Doel,
"Physically based models for liquid sounds" (ACM TAP 2005). A bubble of radius r rings at its
Minnaert frequency f0 = 3.26 / r Hz (r in meters) and decays at d = 0.13 / r + 0.0072 r^-1.5 per
second, its pitch rising as f0 (1 + 0.1 d t) while it rises toward the surface. Radii follow a
power law between a smallest and a largest bubble; bubbles arrive as a Poisson stream whose rate
drifts slowly, so the water surges and eases, and their loudness spreads over 30 dB, so a few
loud bubbles stand out from many quiet ones (water reads as water because it is sparse). Each bubble gets its own place between the ears
and a fraction of a millisecond between them, so the two channels stay decorrelated. A very
low-passed noise under the bubbles gives the body that bubbles alone lack.

The three loops are calm, lively and rushing water; the game crossfades them by how agitated the
simulated water near the listener is. The rendered 114 s goes through the same loop cut and
fixed gain as the recordings (`tools/make_loops.py`: 110 s, 4 s crossfade, about -26 LUFS).

Run: python -P tools/make_bubbles.py
"""

import sys
import tempfile
import wave
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_loops  # noqa: E402

SR = 48000
SECONDS = 114.0
OUT = Path(__file__).resolve().parent.parent / "assets" / "audio"

# (output, seed, bubbles per second, smallest and largest radius mm, power-law exponent,
#  body noise level relative to the bubbles dB)
LAYERS = [
    ("proc_low.ogg", 11, 25.0, 1.2, 6.0, 1.5, -4.0),
    ("proc_mid.ogg", 12, 80.0, 0.7, 5.0, 2.0, -7.0),
    ("proc_high.ogg", 13, 200.0, 0.45, 4.0, 2.4, -9.0),
]


def radii(rng: np.random.Generator, n: int, lo: float, hi: float, gamma: float) -> np.ndarray:
    """Radii in meters drawn from p(r) ~ r^-gamma on [lo, hi] mm (inverse transform)."""
    u = rng.random(n)
    a, b = lo ** (1 - gamma), hi ** (1 - gamma)
    return (a + u * (b - a)) ** (1 / (1 - gamma)) * 1e-3


def onsets(rng: np.random.Generator, rate: float) -> np.ndarray:
    """Poisson arrivals whose rate drifts between half and one and a half times `rate`."""
    knots = rng.random(int(SECONDS / 2) + 2)
    t = np.arange(len(knots)) * 2.0
    out, now = [], 0.0
    peak = rate * 1.5
    while now < SECONDS:
        now += rng.exponential(1 / peak)
        drift = 0.5 + np.interp(now, t, knots)
        if rng.random() < drift / 1.5:
            out.append(now)
    return np.array(out)


def bubble(r: float, rng: np.random.Generator) -> np.ndarray:
    f0 = 3.26 / r
    d = 0.13 / r + 0.0072 * r**-1.5
    n = int(min(6.0 / d, 0.25) * SR)
    t = np.arange(n) / SR
    phase = 2 * np.pi * f0 * (t + 0.05 * d * t * t)
    attack = np.minimum(t * f0 * 2, 1.0)
    return np.sin(phase) * np.exp(-d * t) * attack * r**0.6 * 10 ** rng.uniform(-1.5, 0.0)


def body(rng: np.random.Generator, n: int) -> np.ndarray:
    """Noise low-passed at 250 Hz (12 dB per octave, applied in the frequency domain), slowly
    swelling, independent per channel."""
    spectrum = np.fft.rfft(rng.standard_normal((n, 2)), axis=0)
    f = np.fft.rfftfreq(n, 1 / SR)
    x = np.fft.irfft(spectrum / (1 + (f / 250.0) ** 2)[:, None], n=n, axis=0)
    swell = 1 + 0.3 * np.interp(np.arange(n), np.linspace(0, n, 30), rng.standard_normal(30))
    return x * np.clip(swell, 0.4, 1.6)[:, None]


def render(seed: int, rate: float, lo: float, hi: float, gamma: float, body_db: float) -> np.ndarray:
    rng = np.random.default_rng(seed)
    n = int(SECONDS * SR)
    out = np.zeros((n + SR, 2))
    times = onsets(rng, rate)
    for t0, r in zip(times, radii(rng, len(times), lo, hi, gamma)):
        b = bubble(r, rng)
        pan = rng.uniform(-0.8, 0.8)
        gains = np.cos((pan + 1) * np.pi / 4), np.sin((pan + 1) * np.pi / 4)
        lag = int(rng.uniform(0, 0.0004) * SR)
        i = int(t0 * SR)
        first = rng.integers(2)
        for ch in (0, 1):
            j = i + (lag if ch != first else 0)
            out[j : j + len(b), ch] += b * gains[ch]
    out = out[:n]
    bubbles_rms = np.sqrt(np.mean(out**2))
    floor = body(rng, n)
    floor *= bubbles_rms * 10 ** (body_db / 20) / np.sqrt(np.mean(floor**2))
    return out + floor


def write_wav(path: Path, x: np.ndarray) -> None:
    pcm = np.clip(x / np.abs(x).max() * 0.5, -1, 1)
    with wave.open(str(path), "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes((pcm * 32767).astype("<i2").tobytes())


def main() -> int:
    only = set(sys.argv[1:])
    for name, *params in LAYERS:
        if only and name not in only:
            continue
        x = render(*params)
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / "bubbles.wav"
            write_wav(src, x)
            make_loops.OUT = OUT
            make_loops.make_stream(name, src, 0.0, 110.0, None, "highpass=f=30:p=2")
    return 0


if __name__ == "__main__":
    sys.exit(main())
