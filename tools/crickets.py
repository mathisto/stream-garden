"""Synthesize the bell cricket (suzumushi, Meloimorpha japonica) for the garden's night.

Every sound is synthesized; `docs/research/2026-12-16-night-sounds.md` has the sources.

The song is the "riin, riin" of late summer and autumn nights. What we model:

- **Carrier.** A near-pure tone near 4.6 kHz (Hozumi et al. 2008 put its fundamental at
  5 kHz with harmonics at 10 and 15 kHz; a 2026 study of the wing found the stroke rate tuned
  to the forewing's resonance at about 4.6 kHz). The second harmonic sits about 14 dB under the
  carrier, the third about 26 dB under.
- **Syllables.** Each closing stroke of the wings drags the scraper along the file and rings
  the wing for a few tens of milliseconds; the tooth spacing narrows along the file, so each
  syllable glides a little down in pitch. A chirp ("riin") strings 8 to 13 of these, nearly
  touching, about 40 to 60 ms each.
- **Chirp envelope.** Sharp and loud at the start (the "ri", often a short stutter of two or
  three strokes), then a long fading ring (the "iin"), as in the waveform of Hozumi's Fig. 1A.
  A chirp lasts 0.5 to 0.9 s.
- **Warm and cool.** A cricket's wing strokes slow as the night cools: the cool chirps have
  fewer, longer syllables with wider gaps. The game picks warm or cool chirps by how far the
  night has gone, and spaces them further apart (`audio::Crickets`).

Writes, into assets/audio (48 kHz stereo, both channels the same, Vorbis through ffmpeg):

- `cricket_warm_<n>.ogg` and `cricket_cool_<n>.ogg`, 12 chirps each, for the positioned
  crickets in the grass and along the banks. The game plays each cricket at its own speed
  (its own carrier, within 4%), so the shared chirps do not make one voice of the chorus.
- `crickets_far.ogg`, 61 s: the chorus from the dark beyond the garden, 26 crickets at their
  own pitches and paces, heard through air and trees, the two channels from different
  crickets so it is wide. Chirps are placed on a circle of time, so it loops without a seam.

and prints each file's loudness (EBU R128), carrier, chirp length and syllable count, and the
loop seam of the far chorus. With --png DIR it writes spectrograms of one chirp of each kind
and of 8 s of the far chorus.

    python -P -E tools/crickets.py [--png DIR]
"""

import argparse
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(__file__))
from trickle import RATE  # noqa: E402
from wild import air, centroid, forest_ir, fft_convolve, loudness, peak_hz, spectrogram_png, write_ogg  # noqa: E402

CARRIER = 4600.0
CHIRPS = 12
FAR_SECONDS = 61.0
FAR_CRICKETS = 26
# (syllables, syllable length s, gap s) ranges for warm and cool chirps.
WARM = ((13, 17), (0.036, 0.046), (0.005, 0.010))
COOL = ((11, 14), (0.048, 0.060), (0.010, 0.017))


def syllable(n: int, f0: float, rng: np.random.Generator) -> np.ndarray:
    """One wing stroke: a ringing tone that glides about 2.5% down as the scraper runs along the
    narrowing teeth, opening in 3 ms and ringing out over about 4 ms after the stroke ends."""
    ring = int(0.012 * RATE)
    t = np.arange(n + ring) / RATE
    dur = n / RATE
    glide = 1 - 0.025 * np.clip(t / dur, 0, 1) ** 0.8
    f = f0 * glide * (1 + 0.002 * rng.standard_normal())
    phase = 2 * np.pi * np.cumsum(f) / RATE + rng.uniform(0, 2 * np.pi)
    env = np.clip(t / 0.004, 0, 1) * np.where(t < dur, 1.0, np.exp(-(t - dur) / 0.004))
    # A slight swell inside the stroke, as the scraper's speed peaks mid-file.
    env *= 0.8 + 0.2 * np.sin(np.pi * np.clip(t / dur, 0, 1))
    tone = np.sin(phase) + 0.2 * np.sin(2 * phase + 0.7) + 0.05 * np.sin(3 * phase + 1.9)
    # The scrape itself: a little noise in a band about the carrier, some 30 dB down.
    spec = np.fft.rfft(rng.standard_normal(len(t)))
    fr = np.fft.rfftfreq(len(t), 1 / RATE)
    hiss = np.fft.irfft(spec * np.exp(-(((fr - f0) / 700) ** 2)), len(t))
    hiss *= 0.03 / max(np.std(hiss), 1e-9)
    return env * (tone + hiss)


def chirp(rng: np.random.Generator, kind: tuple, f0: float) -> tuple[np.ndarray, int]:
    (n_lo, n_hi), (d_lo, d_hi), (g_lo, g_hi) = kind
    count = int(rng.integers(n_lo, n_hi))
    stutter = rng.random() < 0.55
    out = np.zeros(int(1.2 * RATE))
    at = 0.0
    for k in range(count):
        d = rng.uniform(d_lo, d_hi)
        g = rng.uniform(g_lo, g_hi)
        if stutter and k < 2:
            # The "ri": two short, loud strokes with a wider gap before the ring.
            d *= 0.55
            g += 0.018
        # Loudest at the second or third stroke, then fading by about 18 dB to the last.
        level = min(1.0, 0.55 + 0.25 * k) * 10 ** (-18 / 20 * (k / (count - 1)) ** 1.3)
        s = syllable(int(d * RATE), f0, rng) * level * rng.uniform(0.9, 1.0)
        i = int(at * RATE)
        out[i : i + len(s)] += s
        at += d + g
    end = int((at + 0.02) * RATE)
    return out[:end], count


def far_chorus(rng: np.random.Generator) -> np.ndarray:
    """Many crickets beyond the garden, each its own pitch, pace and bouts of song."""
    n = int(FAR_SECONDS * RATE)
    sides = np.zeros((2, n))
    for c in range(FAR_CRICKETS):
        f0 = CARRIER * rng.uniform(0.93, 1.06)
        period = rng.uniform(0.85, 1.25)
        level = 10 ** (-rng.uniform(0, 16) / 20)
        meters = rng.uniform(12, 45)
        pan = rng.uniform(0.0, 1.0)
        voice = np.zeros(n)
        t = rng.uniform(0, period)
        singing_until = t + rng.uniform(15, 50)
        while t < FAR_SECONDS:
            if t > singing_until:
                # A rest between bouts, as real crickets have.
                t += rng.uniform(2, 9)
                singing_until = t + rng.uniform(15, 50)
                continue
            x, _ = chirp(rng, WARM if rng.random() < 0.6 else COOL, f0)
            idx = (int(t * RATE) + np.arange(len(x))) % n
            np.add.at(voice, idx, x * level * rng.uniform(0.85, 1.0))
            t += period * rng.uniform(0.97, 1.03)
        voice = air(voice, meters, circular=True)
        # Each cricket leans to one ear; equal-power pan.
        sides[0] += voice * np.cos(pan * np.pi / 2)
        sides[1] += voice * np.sin(pan * np.pi / 2)
    # The trees between: a short, dark woodland tail on each side, from different noise so the
    # two ears stay decorrelated.
    for ch in range(2):
        ir = forest_ir(rng, 0.9, 1.0, bright=6000.0)
        wet = fft_convolve(sides[ch], ir)
        # Wrap the tail round so the loop stays seamless.
        tail = np.zeros(n)
        np.add.at(tail, np.arange(len(wet)) % n, wet)
        sides[ch] = 0.7 * sides[ch] + 0.7 * tail * np.sqrt(np.sum(sides[ch] ** 2) / np.sum(tail**2))
    return sides


def stats_line(name: str, x: np.ndarray, syllables: int | None = None) -> str:
    lu = loudness(os.path.join(os.path.dirname(__file__), "..", "assets", "audio", name + ".ogg"))
    extra = f", {syllables} strokes" if syllables else ""
    return (
        f"{name}: {len(x) / RATE:.2f} s{extra}, carrier {peak_hz(x, 3000, 7000):.0f} Hz, "
        f"centroid {centroid(x):.0f} Hz, {lu['I']:.1f} LUFS integrated, loudest 400 ms {lu['M']:.1f} LUFS, "
        f"peak {lu['peak']:.1f} dBFS"
    )


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--png")
    args = ap.parse_args()
    rng = np.random.default_rng(2026_12_16)
    shown = {}
    for kind_name, kind in (("warm", WARM), ("cool", COOL)):
        for i in range(CHIRPS):
            x, count = chirp(rng, kind, CARRIER * rng.uniform(0.985, 1.015))
            x = x / np.abs(x).max() * 0.5
            name = f"cricket_{kind_name}_{i:02d}"
            write_ogg(name, np.stack([x, x]))
            if i < 2:
                print(stats_line(name, x, count))
            shown.setdefault(kind_name, x)
    far = far_chorus(rng)
    far = far / np.abs(far).max() * 0.5
    write_ogg("crickets_far", far)
    mono = far.mean(axis=0)
    seam = float(np.abs(far[:, -1] - far[:, 0]).max())
    inside = float(np.abs(np.diff(far, axis=1)).max())
    corr = float(np.corrcoef(far[0], far[1])[0, 1])
    print(stats_line("crickets_far", mono) + f", loop seam step {seam:.4f} (largest inside {inside:.4f}), L-R correlation {corr:.2f}")
    if args.png:
        os.makedirs(args.png, exist_ok=True)
        for kind_name, x in shown.items():
            spectrogram_png(np.pad(x, (2400, 2400)), os.path.join(args.png, f"cricket_{kind_name}.png"), 16000, win=512)
        spectrogram_png(mono[: 8 * RATE], os.path.join(args.png, "crickets_far.png"), 16000, win=1024)


if __name__ == "__main__":
    sys.exit(main())
