"""Synthesize the walker's footsteps on the garden's four surfaces: grass, gravel, stone and wood.

Every sound is synthesized. The model follows the footstep engine of Turchet, Serafin, Nordahl and
Dimitrov (DAFx 2010, IEEE VR 2010; see docs/research/2026-12-14-walking.md): a step is a ground
reaction force (GRF) that drives the surface, and surfaces split into two families.

- **GRF.** A walking step lands on the heel, then rolls onto the ball of the foot 70 to 120 ms
  later. We draw it as two half-sine pulses (heel 28 ms and stronger, ball 40 ms and weaker) over a
  slower load that rises and eases off through the roll.
- **Solid surfaces** (the stepping stones, the bridge deck and the azumaya floor) ring as modal
  resonators struck by each pulse. The sole is rubber or leather, so the contact is a few
  milliseconds wide and cuts the highs. Stone is massive and barely rings: the click is the sole,
  with a short thud and a scuff of grit as the foot rolls. Wood planks on beams ring at a few hundred
  hertz and the deck booms faintly.
- **Aggregate surfaces** follow Cook's PhISEM (Physically Informed Stochastic Event Modeling,
  "Modeling Bill's Gait", Cook 2002): many small collisions at random times, their rate following
  the load and how fast it changes, each a short decaying resonance. Gravel grains crack at 1 to
  6 kHz; grass blades and damp soil give soft, dense, brief ticks at 1.2 to 5 kHz over a swish and a
  muffled thud.
- **Variants.** Five per surface, each with its own timing, pitch and grains, so a walk never
  repeats a step.

Writes assets/audio/step_<surface>_<n>.ogg (48 kHz stereo, Vorbis through ffmpeg) and prints each
step's peak, length and spectral centroid, for checking without listening.

    python tools/footsteps.py
"""

import os
import subprocess
import sys
import tempfile

import numpy as np

sys.path.insert(0, os.path.dirname(__file__))
from trickle import RATE, write_wav  # noqa: E402

AUDIO = os.path.join(os.path.dirname(__file__), "..", "assets", "audio")
LENGTH = 0.7
VARIANTS = 5
SURFACES = ("grass", "gravel", "stone", "wood")


def half_sine(t: np.ndarray, at: float, width: float) -> np.ndarray:
    x = (t - at) / width
    return np.where((x >= 0) & (x <= 1), np.sin(np.pi * np.clip(x, 0, 1)), 0.0)


def grf(t: np.ndarray, rng: np.random.Generator) -> tuple[np.ndarray, float, float]:
    """The load through one step, and the heel and ball landing times."""
    heel = 0.012 + rng.uniform(0.0, 0.006)
    ball = heel + rng.uniform(0.07, 0.12)
    load = 1.0 * half_sine(t, heel, 0.028) + rng.uniform(0.5, 0.7) * half_sine(t, ball, 0.04)
    # The weight comes on through the roll and eases as the other foot takes it.
    load += 0.35 * half_sine(t, heel, ball - heel + 0.22)
    return load, heel, ball


def band(x: np.ndarray, lo: float, hi: float) -> np.ndarray:
    """Band-pass by FFT with soft (Gaussian in log frequency) skirts."""
    spec = np.fft.rfft(x)
    f = np.fft.rfftfreq(len(x), 1 / RATE)
    lf = np.log(np.maximum(f, 1.0))
    mid, half = 0.5 * (np.log(lo) + np.log(hi)), 0.5 * (np.log(hi) - np.log(lo))
    gain = np.exp(-0.5 * ((lf - mid) / max(half, 1e-3)) ** 4)
    return np.fft.irfft(spec * gain, len(x))


def modal(exciter: np.ndarray, modes: list[tuple[float, float, float]]) -> np.ndarray:
    """Exciter convolved with a bank of (Hz, amplitude, seconds to fall 60 dB) modes."""
    n = len(exciter)
    t = np.arange(n) / RATE
    ir = np.zeros(n)
    for hz, amp, t60 in modes:
        ir += amp * np.exp(-6.91 * t / t60) * np.sin(2 * np.pi * hz * t)
    size = 1 << int(np.ceil(np.log2(2 * n)))
    return np.fft.irfft(np.fft.rfft(exciter, size) * np.fft.rfft(ir, size), size)[:n]


def contact(t: np.ndarray, at: float, width: float, strength: float) -> np.ndarray:
    """A sole landing: a raised-cosine force pulse a few milliseconds wide, as a derivative so it
    carries no steady offset into the resonators."""
    pulse = half_sine(t, at, width) ** 2
    return strength * np.gradient(pulse) * RATE * width / 4.0


def grains(t, rate, rng, lo, hi, t60, amp_tail):
    """PhISEM: collisions at random times (Poisson, rate per second following `rate`), each a short
    decaying resonance at a random frequency between `lo` and `hi`."""
    out = np.zeros(len(t))
    dt = 1.0 / RATE
    hits = np.nonzero(rng.random(len(t)) < rate * dt)[0]
    span = int(6 * t60 * RATE) + 1
    tt = np.arange(span) / RATE
    for k in hits:
        hz = np.exp(rng.uniform(np.log(lo), np.log(hi)))
        # Most grains are small; a few are loud (a Pareto tail).
        a = rng.pareto(amp_tail) + 0.2
        tau = t60 * rng.uniform(0.6, 1.4)
        g = a * np.exp(-6.91 * tt / tau) * np.sin(2 * np.pi * hz * tt + rng.uniform(0, 6.28))
        end = min(len(out), k + span)
        out[k:end] += g[: end - k]
    return out


def step(surface: str, rng: np.random.Generator) -> np.ndarray:
    n = int(LENGTH * RATE)
    t = np.arange(n) / RATE
    load, heel, ball = grf(t, rng)
    change = np.abs(np.gradient(load)) * RATE
    pitch = rng.uniform(0.94, 1.06)
    if surface == "stone":
        hit = contact(t, heel, 0.003, 1.0) + contact(t, ball, 0.005, 0.45)
        x = modal(hit, [
            (1900 * pitch, 0.6, 0.012), (3100 * pitch, 0.4, 0.008), (900 * pitch, 0.5, 0.02),
            (140 * pitch, 0.35, 0.03),
        ])
        # Grit under the sole as the foot rolls.
        grit = band(rng.standard_normal(n), 2500, 8000) * (0.06 * half_sine(t, heel + 0.01, ball - heel + 0.08))
        x += grit + 0.5 * grains(t, 30 * change / change.max(), rng, 3000, 9000, 0.0015, 3.0) * 0.02
    elif surface == "wood":
        hit = contact(t, heel, 0.004, 1.0) + contact(t, ball, 0.006, 0.55)
        x = modal(hit, [
            (112 * pitch, 1.0, 0.16), (236 * pitch, 0.8, 0.12), (418 * pitch, 0.6, 0.09),
            (690 * pitch, 0.45, 0.06), (1150 * pitch, 0.3, 0.035), (2050 * pitch, 0.15, 0.02),
        ])
        # The plank shifts on its nails as the weight rolls over it: a faint creak late in the roll.
        if rng.random() < 0.4:
            creak_t = ball + rng.uniform(0.02, 0.08)
            env = half_sine(t, creak_t, rng.uniform(0.05, 0.09))
            f0 = rng.uniform(380, 620)
            phase = np.cumsum(2 * np.pi * f0 * (1 + 0.04 * np.sin(2 * np.pi * 23 * t)) / RATE)
            x += 0.03 * env * np.sign(np.sin(phase)) * np.abs(np.sin(phase)) ** 0.3
    elif surface == "gravel":
        rate = 2500 * load / load.max() + 900 * change / change.max()
        x = grains(t, rate, rng, 1000 * pitch, 6000 * pitch, 0.003, 2.2)
        # The bed settling under the load: a low crunch.
        body = band(rng.standard_normal(n), 150, 900) * load / load.max()
        x = x / np.abs(x).max() + 0.35 * body / np.abs(body).max()
    else:  # grass on damp soil
        rate = 4000 * load / load.max() + 1500 * change / change.max()
        x = 0.4 * grains(t, rate, rng, 1200 * pitch, 5000 * pitch, 0.0008, 3.0)
        x /= np.abs(x).max()
        swish = band(rng.standard_normal(n), 500, 2800) * half_sine(t, heel - 0.01, ball - heel + 0.12)
        thud = modal(contact(t, heel, 0.012, 1.0) + contact(t, ball, 0.016, 0.5), [(70 * pitch, 1.0, 0.05), (160 * pitch, 0.5, 0.03)])
        x = 0.3 * x + 0.5 * swish / np.abs(swish).max() + 0.9 * thud / np.abs(thud).max()
    x = x / np.abs(x).max()
    fade = np.minimum(1.0, (n - np.arange(n)) / (0.08 * RATE))
    return x * fade


# Peak level per surface, dBFS: wood and stone ring louder than grass, as underfoot.
LEVEL = {"grass": -14.0, "gravel": -9.0, "stone": -11.0, "wood": -8.0}


def report(name: str, x: np.ndarray) -> None:
    mono = x.mean(axis=1)
    spec = np.abs(np.fft.rfft(mono * np.hanning(len(mono))))
    freqs = np.fft.rfftfreq(len(mono), 1 / RATE)
    centroid = (spec * freqs).sum() / spec.sum()
    env = np.abs(mono)
    last = np.nonzero(env > env.max() * 0.01)[0][-1] / RATE
    print(f"{name}: peak {20 * np.log10(np.abs(mono).max()):.1f} dBFS, sounds for {last:.2f} s, centroid {centroid:.0f} Hz")


def main() -> None:
    for s, surface in enumerate(SURFACES):
        for v in range(VARIANTS):
            rng = np.random.default_rng(4100 + 17 * s + v)
            x = step(surface, rng) * 10 ** (LEVEL[surface] / 20)
            right = np.roll(x, int(0.0003 * RATE))
            st = np.stack([x, right], axis=1)
            name = f"step_{surface}_{v}"
            report(name, st)
            with tempfile.TemporaryDirectory() as tmp:
                wav = os.path.join(tmp, "s.wav")
                write_wav(wav, st.T)
                subprocess.run(
                    ["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libvorbis", "-q:a", "5",
                     os.path.join(AUDIO, f"{name}.ogg")],
                    check=True,
                )


if __name__ == "__main__":
    main()
