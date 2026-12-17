"""Synthesize the shishi-odoshi's sounds: four knocks as its tail strikes the stone, from a soft
tick to a hard strike, and the pour as its mouth tips into the pond.

Every sound is synthesized (modal synthesis from the tube's real dimensions).

- **Knock.** The tail's closed node hits a stone. The strike is a half-sine force pulse whose
  length falls slowly with impact speed (Hertz contact, T ~ v^-0.2, 0.9 ms at 0.7 m/s), so a soft
  strike excites few high modes and a hard one many: each mode's amplitude is the pulse's spectrum
  at its frequency. The modes:
  * the closed-open air column, 0.94 m long and 2.8 cm in radius, with the unflanged end correction
    0.61 a (Levine and Schwinger 1948): f = (2k - 1) c / (4 (L + 0.61 a)), so 89.6 Hz, 269 Hz, 448 Hz,
    628 Hz; the low ones radiate poorly from a 5.6 cm mouth, so their weights rise with frequency
    and the hollow "kon" sits at the third harmonic;
  * the tube's free-free bending modes, fundamental sqrt(EI / rho A) (beta L)^2 / (2 pi L^2) = 345 Hz
    for E = 10 GPa along the fibre, an 8 mm wall of 650 kg/m^3 bamboo, ratios 1 : 2.756 : 5.404 :
    8.933, short-lived because the tube lies on a pivot and a stone;
  * the wall's ovalling (n = 2 ring) mode near 1.2 kHz for a transverse modulus of 1 GPa;
  * a stone ping, 6 ms, and a 2 ms click of the contact itself.
  A faint, dark garden echo trails it. The game picks the variant and gain from the simulated
  impact speed and plays the softest one, quietly, for the rocker's small rebound.
- **Pour.** A cupful of water falling 30 cm into the pond: a dense rush of larger bubbles
  (Minnaert pitch, 1.5 mm to 5 mm radius, so 650 Hz to 2.2 kHz) over band-limited splash noise,
  swelling in 60 ms and tailing off over half a second.

Writes assets/audio/shishi_knock_0.ogg to _3.ogg (soft to hard) and assets/audio/shishi_pour.ogg
(48 kHz stereo, Vorbis through ffmpeg) and prints, for checking without listening, each sound's
length, peak, how long it takes to fall 40 dB, its spectral centroid and, for the knocks, the
strongest partials.

    python tools/shishiodoshi.py
"""

import os
import subprocess
import sys
import tempfile

import numpy as np

sys.path.insert(0, os.path.dirname(__file__))
from trickle import RATE, write_wav  # noqa: E402

AUDIO = os.path.join(os.path.dirname(__file__), "..", "assets", "audio")

SPEED_OF_SOUND = 343.0
AIR_LENGTH = 0.94
BORE_RADIUS = 0.028
F_AIR = SPEED_OF_SOUND / (4 * (AIR_LENGTH + 0.61 * BORE_RADIUS))
F_BEND = 345.0
# Impact speeds, m/s of the tail's end, each variant stands for.
STRIKES = (0.18, 0.45, 0.8, 1.3)


def pulse_spectrum(f: float, speed: float) -> float:
    """Magnitude of a half-sine force pulse's spectrum at f, for a strike at `speed`."""
    length = 0.0009 * (speed / 0.7) ** -0.2
    x = 2 * f * length
    return abs(np.cos(np.pi * f * length) / (1 - x * x)) if abs(x - 1) > 1e-6 else np.pi / 4


def modes() -> list[tuple[float, float, float]]:
    """(frequency Hz, weight, decay time s) for every ringing mode."""
    out = []
    for k in range(1, 5):
        f = (2 * k - 1) * F_AIR
        out.append((f, (0.35, 0.8, 0.65, 0.4)[k - 1], 0.14 / (1 + 0.45 * (k - 1))))
    for ratio, weight, tau in ((1.0, 0.7, 0.07), (2.756, 0.45, 0.04), (5.404, 0.28, 0.022), (8.933, 0.14, 0.012)):
        out.append((F_BEND * ratio, weight, tau))
    out.append((1195.0, 0.3, 0.03))
    return out


def strike(n: int, speed: float, rng: np.random.Generator) -> np.ndarray:
    t = np.arange(n) / RATE
    out = np.zeros(n)
    for f, weight, tau in modes():
        f *= rng.uniform(0.996, 1.004)
        amp = weight * pulse_spectrum(f, speed)
        out += amp * np.sin(2 * np.pi * f * t + rng.uniform(0, 0.4)) * np.exp(-t / tau) * (1 - np.exp(-t / 0.0015))
    # The stone's own short ping and the click of the contact, louder and brighter when harder.
    ping = 0.25 * np.sin(2 * np.pi * 1800.0 * t) * np.exp(-t / 0.006) * min(1.0, speed / 0.8)
    click = np.diff(rng.standard_normal(n) * np.exp(-t / 0.0007), prepend=0.0) * 0.35 * min(1.0, 0.3 + speed / 1.0)
    return out + ping + click


def knock(speed: float, rng: np.random.Generator) -> np.ndarray:
    n = int(1.2 * RATE)
    x = strike(n, speed, rng)
    # A faint garden echo: sparse, darkening reflections over 0.6 s.
    tail = np.zeros(int(0.6 * RATE))
    for _ in range(60):
        k = int(rng.uniform(0.02, 0.6) * RATE)
        tail[k] += rng.choice((-1, 1)) * np.exp(-k / RATE / 0.16)
    wet = np.convolve(x, tail)[:n] * 0.05
    # Darken the echo with a gentle one-pole low-pass.
    for i in range(1, n):
        wet[i] = wet[i - 1] + 0.25 * (wet[i] - wet[i - 1])
    y = x + wet
    return y / np.abs(y).max() * 0.8


def pour(rng: np.random.Generator) -> np.ndarray:
    n = int(1.2 * RATE)
    t = np.arange(n) / RATE
    env = (1 - np.exp(-t / 0.06)) * np.exp(-np.maximum(t - 0.25, 0) / 0.18)
    out = np.zeros(n)
    k = 0.0
    while k < 0.9:
        k += rng.exponential(1 / 260)
        r = rng.uniform(1.5e-3, 5e-3)
        f = 3.26 / r
        start = int(k * RATE)
        d = 0.004 + 0.01 * r / 5e-3
        m = min(n - start, int(d * 6 * RATE))
        tt = np.arange(m) / RATE
        # Pitch rises a little as the bubble nears the surface.
        out[start : start + m] += rng.uniform(0.3, 1.0) * np.sin(2 * np.pi * f * tt * (1 + 0.4 * tt / d / 6)) * np.exp(-tt / d)
    noise = rng.standard_normal(n)
    spec = np.fft.rfft(noise)
    f = np.fft.rfftfreq(n, 1 / RATE)
    spec *= np.exp(-(((np.log(f + 1) - np.log(1800)) / 0.9) ** 2))
    splash = np.fft.irfft(spec, n)
    splash /= np.abs(splash).max()
    y = (0.6 * out / max(np.abs(out).max(), 1e-9) + 0.5 * splash) * env
    return y / np.abs(y).max() * 0.6


def report(name: str, x: np.ndarray, partials: bool) -> None:
    peak = 20 * np.log10(np.abs(x).max())
    env = np.abs(x)
    top = env.max()
    last = np.nonzero(env > top * 0.01)[0][-1] / RATE
    spec = np.abs(np.fft.rfft(x)) ** 2
    f = np.fft.rfftfreq(len(x), 1 / RATE)
    centroid = float((f * spec).sum() / spec.sum())
    line = f"{name}: {len(x) / RATE:.2f} s, peak {peak:.1f} dBFS, falls 40 dB by {last:.2f} s, centroid {centroid:.0f} Hz"
    if partials:
        mag = np.sqrt(spec)
        peaks = [i for i in range(1, len(mag) - 1) if mag[i] > mag[i - 1] and mag[i] > mag[i + 1] and f[i] > 100]
        peaks = sorted(peaks, key=lambda i: -mag[i])[:5]
        line += ", strongest partials " + ", ".join(f"{f[i]:.0f} Hz" for i in sorted(peaks))
    print(line)


def main() -> None:
    rng = np.random.default_rng(7)
    print(f"air column {F_AIR:.1f} Hz (L {AIR_LENGTH} m, a {BORE_RADIUS} m), odd harmonics, bending {F_BEND:.0f} Hz")
    sounds = [(f"shishi_knock_{i}", knock(v, rng), True) for i, v in enumerate(STRIKES)]
    sounds.append(("shishi_pour", pour(rng), False))
    for name, x, partials in sounds:
        stereo = np.stack([x, x])
        with tempfile.TemporaryDirectory() as tmp:
            wav = os.path.join(tmp, name + ".wav")
            write_wav(wav, stereo)
            out = os.path.join(AUDIO, name + ".ogg")
            subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libvorbis", "-q:a", "5", out], check=True)
        report(name, x, partials)


if __name__ == "__main__":
    sys.exit(main())
