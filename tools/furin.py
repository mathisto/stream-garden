"""Synthesize the strikes of a Nambu cast-iron furin (wind bell) for the azumaya.

Every sound is synthesized.

An iron furin is a small cast dome with an iron clapper (zetsu) on a thread. A strike rings the shell
in a few modes of vibration, each a pair of nearly equal frequencies because the casting is never
quite round, so the pair beats. The numbers come from the measured modes of a cast-iron wind bell in
Nakazawa, Shiokawa et al. (Nihon University, 2024; see docs/research/2026-12-14-furin.md):

- **Modes.** 3209 and 3228 Hz, 8170 and 8214 Hz, 22489 and 22523 Hz: ratios 1 : 2.55 : 7.0, each pair
  split by 19, 45 and 34 Hz. The decay times are our choice (60 dB in about 3 s, 1.8 s and 0.5 s),
  since no measured decay was found; listeners rate metal furin for a long decay.
- **Strike.** The clapper is a small iron ball on a thread, so contact lasts a fraction of a
  millisecond: a bright click of a few thousand hertz and a very short shell knock. A harder strike
  is louder and brighter (the upper mode gains more than the first); the strike position moves how
  the energy is shared between the two partners of each pair, so the beat is deeper or shallower.
- **Variants.** Six strikes, soft to hard, each with its own phases and a pitch within 0.3 percent.
- **Air.** A faint, quick garden echo, sparse reflections over 0.3 s.

Writes assets/audio/furin_0.ogg to furin_5.ogg (48 kHz stereo, Vorbis through ffmpeg) and prints, for
checking without listening, each strike's length, peak, time to fall 40 dB, centroid and beat rates.

    python tools/furin.py
"""

import os
import subprocess
import sys
import tempfile

import numpy as np

sys.path.insert(0, os.path.dirname(__file__))
from trickle import RATE, write_wav  # noqa: E402

AUDIO = os.path.join(os.path.dirname(__file__), "..", "assets", "audio")
LENGTH = 4.5
# (low partner Hz, high partner Hz, amplitude, seconds for the pair to fall 60 dB)
MODES = [
    (3209.1, 3228.4, 1.0, 3.0),
    (8169.6, 8214.2, 0.55, 1.8),
    (22489.0, 22523.0, 0.05, 0.5),
]
# (strength 0 to 1, how unevenly the pair shares the strike, -1 to 1)
VARIANTS = [(0.30, 0.2), (0.45, -0.4), (0.60, 0.5), (0.75, -0.1), (0.90, 0.3), (1.00, -0.5)]


def echo(x: np.ndarray, rng: np.random.Generator) -> np.ndarray:
    out = x.copy()
    for _ in range(14):
        k = int(rng.uniform(0.012, 0.3) * RATE)
        out[k:] += rng.choice((-1, 1)) * 0.05 * np.exp(-k / RATE / 0.12) * x[: len(x) - k]
    return out


def strike(strength: float, skew: float, rng: np.random.Generator) -> np.ndarray:
    n = int(LENGTH * RATE)
    t = np.arange(n) / RATE
    out = np.zeros(n)
    pitch = rng.uniform(0.997, 1.003)
    for m, (lo, hi, amp, t60) in enumerate(MODES):
        # Higher modes gain with the strength of the blow.
        gain = amp * (1.0 if m == 0 else (0.25 + 0.75 * strength) ** 1.3)
        share = 0.5 + 0.35 * skew * (1 if m % 2 == 0 else -1)
        for f, s, t60k in ((lo, 1 - share, t60 * 1.08), (hi, share, t60 * 0.93)):
            tau = t60k / 6.908
            env = np.exp(-t / tau) * (1 - np.exp(-t / 0.0006))
            out += gain * s * 2 * np.sin(2 * np.pi * f * pitch * t + rng.uniform(0, 6.283)) * env
    # The contact: the ball's click, sub-millisecond, and a short dull knock of the shell.
    click = np.diff(rng.standard_normal(n) * np.exp(-t / 0.00045), prepend=0.0)
    knock = np.sin(2 * np.pi * 1450 * t) * np.exp(-t / 0.004) * (1 - np.exp(-t / 0.0004))
    out += (0.18 + 0.35 * strength) * click + 0.12 * knock
    out = echo(out, rng)
    return out * (0.25 + 0.75 * strength) ** 0.6


def report(n: int, x: np.ndarray) -> None:
    mono = x.mean(axis=1)
    peak = np.abs(mono).max()
    env = np.sqrt(np.convolve(mono**2, np.ones(480) / 480, mode="same"))
    top = env.argmax()
    below = np.nonzero(env[top:] < env[top] * 0.01)[0]
    fall = below[0] / RATE if len(below) else float("nan")
    spec = np.abs(np.fft.rfft(mono * np.hanning(len(mono))))
    freqs = np.fft.rfftfreq(len(mono), 1 / RATE)
    centroid = (spec * freqs).sum() / spec.sum()
    print(
        f"furin_{n}: {len(mono) / RATE:.1f} s, peak {20 * np.log10(peak):.1f} dBFS, "
        f"falls 40 dB in {fall:.2f} s, centroid {centroid:.0f} Hz"
    )


def main() -> None:
    print("beats: " + ", ".join(f"{hi - lo:.1f} Hz" for lo, hi, _, _ in MODES))
    for n, (strength, skew) in enumerate(VARIANTS):
        rng = np.random.default_rng(1203 + n)
        x = strike(strength, skew, rng)
        right = np.roll(x, int(0.0004 * RATE))
        st = np.stack([x, right], axis=1)
        # Peaks scale with strength (the engine's gain does the rest): the hardest strike peaks at -4 dBFS.
        st *= 0.63 * (0.25 + 0.75 * strength) ** 0.6 / np.abs(st).max()
        fade = np.minimum(1.0, (len(st) - np.arange(len(st))) / (0.5 * RATE))
        st *= fade[:, None]
        report(n, st)
        with tempfile.TemporaryDirectory() as tmp:
            wav = os.path.join(tmp, "f.wav")
            write_wav(wav, st.T)
            subprocess.run(
                ["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libvorbis", "-q:a", "5",
                 os.path.join(AUDIO, f"furin_{n}.ogg")],
                check=True,
            )


if __name__ == "__main__":
    main()
