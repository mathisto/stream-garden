"""Synthesize a temple bell (bonsho) heard from far away, for the garden's evening.

Every sound is synthesized.

A bonsho is a large bronze bell with no clapper, struck from outside by a swung wooden beam
(the shumoku). Its sound is a low, round hum that lasts most of a minute, with a slow
throbbing (the "unari") because the bell is not perfectly round: each mode of vibration is
split into a pair a fraction of a hertz apart, and the pair beats. Here:

- **Modes.** Six partials over a 110 Hz fundamental (A2), at inharmonic ratios typical of large
  bells, each a pair detuned by 0.3 Hz to 1.6 Hz, so it throbs slowly. Higher partials are
  quieter and die sooner: the fundamental rings for about 20 s (time to fall 60 dB is longer),
  the top partial for under 2 s.
- **Strike.** The beam is wood on bronze: a soft, dull thump, a few tens of milliseconds of
  low noise, with no bright click.
- **Distance.** Heard from beyond the hills, so the air has taken the highs (a gentle low-pass
  that falls more steeply above 1 kHz) and the land returns a faint, slow, darkening echo.

Writes assets/audio/bell.ogg (48 kHz stereo, Vorbis through ffmpeg, 30 s) and prints, for
checking without listening, its length, peak, time to fall 40 dB, centroid, the strongest
partials, and the depth and rate of the throb in the first 10 seconds.

    python tools/bell.py
"""

import os
import subprocess
import sys
import tempfile

import numpy as np

sys.path.insert(0, os.path.dirname(__file__))
from trickle import RATE, write_wav  # noqa: E402

AUDIO = os.path.join(os.path.dirname(__file__), "..", "assets", "audio")
LENGTH = 30.0
# A2, the koto's tonic two octaves down (`tools/koto.py` plays "Sakura Sakura" around A), so a
# toll that overlaps the music sits with it rather than a whole step off.
F1 = 110.0
# (ratio to the fundamental, amplitude, seconds to fall by 1/e, split between the pair in Hz)
MODES = [
    (1.0, 1.0, 7.0, 0.35),
    (1.98, 0.55, 4.5, 0.6),
    (2.62, 0.35, 3.2, 0.9),
    (3.47, 0.22, 2.2, 1.1),
    (4.63, 0.12, 1.2, 1.3),
    (6.12, 0.06, 0.6, 1.6),
]


def lowpass(x: np.ndarray, cutoff: float) -> np.ndarray:
    """One-pole low-pass, run twice: a gentle slope that steepens, like air over a distance."""
    a = np.exp(-2 * np.pi * cutoff / RATE)
    for _ in range(2):
        y = np.empty_like(x)
        acc = 0.0
        for i, v in enumerate(x):
            acc = (1 - a) * v + a * acc
            y[i] = acc
        x = y
    return x


def bell(rng: np.random.Generator) -> np.ndarray:
    n = int(LENGTH * RATE)
    t = np.arange(n) / RATE
    out = np.zeros(n)
    for ratio, amp, decay, split in MODES:
        f = F1 * ratio
        env = np.exp(-t / decay) * (1 - np.exp(-t / 0.004))
        # The pair is unequal, so the throb swells and eases rather than cutting out.
        for df, share in ((-split / 2, 0.8), (split / 2, 0.2)):
            out += amp * share * np.sin(2 * np.pi * (f + df) * t + rng.uniform(0, 6.28)) * env
    # The beam's thump: low noise over 40 ms.
    thump = rng.standard_normal(n) * np.exp(-t / 0.018) * 0.25
    out += lowpass(thump, 220.0)
    return out


def distant(x: np.ndarray, rng: np.random.Generator) -> np.ndarray:
    far = lowpass(x, 900.0)
    # A faint, slow echo off the hills: sparse reflections over 4 s, each a little darker.
    echo = np.zeros(len(far) + int(4.5 * RATE))
    for _ in range(40):
        lag = rng.uniform(0.25, 4.0)
        k = int(lag * RATE)
        echo[k : k + len(far)] += rng.choice((-1, 1)) * 0.18 * np.exp(-lag / 1.3) * far
    echo = lowpass(echo[: len(far)], 600.0)
    return far + echo


def report(x: np.ndarray) -> None:
    mono = x.mean(axis=1)
    peak = np.abs(mono).max()
    env = np.sqrt(np.convolve(mono**2, np.ones(4800) / 4800, mode="same"))
    top = env.argmax()
    below = np.nonzero(env[top:] < env[top] * 0.01)[0]
    fall = (below[0] / RATE) if len(below) else float("nan")
    spec = np.abs(np.fft.rfft(mono * np.hanning(len(mono))))
    freqs = np.fft.rfftfreq(len(mono), 1 / RATE)
    centroid = (spec * freqs).sum() / spec.sum()
    picks = []
    s = spec.copy()
    for _ in range(4):
        k = s.argmax()
        picks.append(round(freqs[k], 1))
        s[max(0, k - 400) : k + 400] = 0
    # The throb: how far the 100 ms envelope swings, seconds 1 to 10, once the decay is divided out.
    e = np.sqrt(np.convolve(mono**2, np.ones(4800) / 4800, mode="valid"))[RATE : 10 * RATE : 480]
    trend = np.exp(np.polyval(np.polyfit(np.arange(len(e)), np.log(e + 1e-9), 1), np.arange(len(e))))
    wobble = e / trend
    depth = (wobble.max() - wobble.min()) / 2
    crossings = np.nonzero(np.diff(np.sign(wobble - wobble.mean())))[0]
    rate = len(crossings) / 2 / 9.0
    print(
        f"bell: {len(mono) / RATE:.1f} s, peak {20 * np.log10(peak):.1f} dBFS, falls 40 dB in {fall:.1f} s, "
        f"centroid {centroid:.0f} Hz, strongest {picks} Hz, throb +/-{depth * 100:.0f}% at {rate:.2f} Hz"
    )


def main() -> None:
    rng = np.random.default_rng(1186)
    x = distant(bell(rng), rng)
    # Stereo from a small decorrelation: the two ears hear the echo arrive a little differently.
    right = np.roll(x, int(0.0007 * RATE))
    st = np.stack([x, right], axis=1)
    st *= 0.7 / np.abs(st).max()
    fade = np.minimum(1.0, (len(st) - np.arange(len(st))) / (2.0 * RATE))
    st *= fade[:, None]
    report(st)
    with tempfile.TemporaryDirectory() as tmp:
        wav = os.path.join(tmp, "bell.wav")
        write_wav(wav, st.T)
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libvorbis", "-q:a", "5", os.path.join(AUDIO, "bell.ogg")],
            check=True,
        )


if __name__ == "__main__":
    main()
