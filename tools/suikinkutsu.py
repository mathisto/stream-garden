"""Synthesize a suikinkutsu: drips falling into an upturned jar buried beneath the tsukubai.

Every sound is synthesized. A suikinkutsu ("water koto cave") is a jar buried upside down
under the gravel in front of a stone basin, with a little water standing in its bottom. Water
spilling from the basin seeps down and drips through a hole in the jar's top, and each drop
rings the hollow jar like a small, echoing bell or koto note, heard faintly through the ground
or a bamboo pipe. Here:

- **Drop.** A drop hitting the water inside makes a small bubble whose pitch rises as it
  shrinks to the surface (the Minnaert tone, 0.9 kHz to 2.2 kHz here, gliding up 30% over
  30 ms).
- **Jar.** The drop rings the jar's air-and-clay modes: five partials tuned around A (880 Hz,
  the koto's tonic three octaves up, and its inharmonic overtones), each lasting 0.4 s to
  1.6 s. A drop excites most strongly the modes near its own bubble pitch, so one drip sounds
  higher and the next lower, like stray notes.
- **Drips.** Irregular, as water seeping through gravel drips: 0.7 s to 5 s apart, now and
  then two in quick succession, about 25 in the 40 s loop, doubles included, placed on a circle of time so the
  clip loops without a seam.
- **Underground.** Heard through earth and a pipe: rolled off above 4 kHz, with a short,
  dark echo inside the jar.

Writes assets/audio/suikinkutsu.ogg (48 kHz stereo, Vorbis through ffmpeg, 40 s) and prints,
for checking without listening, the number of drips, the spacing between them, the level, the
centroid, the strongest partials and the loop seam.

    python tools/suikinkutsu.py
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
# (frequency Hz, seconds to fall by 1/e): the jar's modes.
MODES = [(880.0, 1.6), (1318.0, 1.1), (1760.0, 0.9), (2410.0, 0.6), (3050.0, 0.4)]


def drip(rng: np.random.Generator) -> np.ndarray:
    n = int(2.2 * RATE)
    t = np.arange(n) / RATE
    fb = np.exp(rng.uniform(np.log(900), np.log(2200)))
    # The bubble: a short, rising tone.
    glide = fb * (1 + 0.3 * np.minimum(t / 0.03, 1))
    bubble = np.sin(2 * np.pi * np.cumsum(glide) / RATE) * np.exp(-t / 0.025)
    out = 0.35 * bubble
    for f, decay in MODES:
        # Strongest where the bubble's pitch lies near the mode.
        near = np.exp(-((np.log(f) - np.log(fb)) ** 2) / (2 * 0.3**2))
        amp = (0.15 + near) * rng.uniform(0.8, 1.2)
        f = f * rng.uniform(0.997, 1.003)
        env = np.exp(-t / decay) * (1 - np.exp(-t / 0.003))
        out += amp * np.sin(2 * np.pi * f * t + rng.uniform(0, 6.28)) * env
    return out * rng.uniform(0.5, 1.0)


def times(rng: np.random.Generator) -> list[float]:
    out, t = [], rng.uniform(0, 1)
    while t < SECONDS:
        out.append(t)
        if rng.random() < 0.15:
            # Two drops in quick succession.
            out.append(t + rng.uniform(0.12, 0.3))
        t += float(np.clip(rng.lognormal(np.log(2.1), 0.5), 0.7, 5.0))
    return [x for x in out if x < SECONDS]


def lowpass_circular(x: np.ndarray, cutoff: float) -> np.ndarray:
    f = np.fft.rfftfreq(len(x), 1 / RATE)
    return np.fft.irfft(np.fft.rfft(x) / (1 + (f / cutoff) ** 4), len(x))


def render(rng: np.random.Generator) -> tuple[np.ndarray, list[float]]:
    n = int(SECONDS * RATE)
    out = np.zeros(n)
    when = times(rng)
    for t0 in when:
        d = drip(rng)
        idx = (int(t0 * RATE) + np.arange(len(d))) % n
        np.add.at(out, idx, d)
    # A short, dark echo inside the jar: a few reflections in the first 60 ms.
    echo = out.copy()
    for lag, g in ((0.011, 0.35), (0.023, 0.22), (0.041, 0.14), (0.058, 0.08)):
        echo += g * np.roll(out, int(lag * RATE))
    return lowpass_circular(echo, 4000.0), when


def report(st: np.ndarray, when: list[float]) -> None:
    mono = st.mean(axis=1)
    rms = np.sqrt((mono**2).mean())
    spec = np.abs(np.fft.rfft(mono)) ** 2
    freqs = np.fft.rfftfreq(len(mono), 1 / RATE)
    centroid = (spec * freqs).sum() / spec.sum()
    picks, s = [], spec.copy()
    for _ in range(4):
        k = s.argmax()
        picks.append(round(float(freqs[k])))
        s[max(0, k - 2000) : k + 2000] = 0
    gaps = np.diff(sorted(when))
    seam = abs(mono[0] - mono[-1]) / (np.abs(np.diff(mono)).mean() + 1e-12)
    print(
        f"suikinkutsu: {len(when)} drips in {SECONDS:.0f} s, gaps {gaps.min():.2f} to {gaps.max():.2f} s "
        f"(median {np.median(gaps):.2f}), rms {20 * np.log10(rms):.1f} dBFS, power centroid {centroid:.0f} Hz, "
        f"strongest {picks} Hz, loop seam {seam:.2f} of a typical step"
    )


def main() -> None:
    rng = np.random.default_rng(2112)
    x, when = render(rng)
    # The pipe is one point, but the ground smears it a little between the ears.
    st = np.stack([x, np.roll(x, int(0.0004 * RATE))], axis=1)
    st *= 0.6 / np.abs(st).max()
    report(st, when)
    with tempfile.TemporaryDirectory() as tmp:
        wav = os.path.join(tmp, "suikinkutsu.wav")
        write_wav(wav, st.T)
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libvorbis", "-q:a", "5", os.path.join(AUDIO, "suikinkutsu.ogg")],
            check=True,
        )


if __name__ == "__main__":
    main()
