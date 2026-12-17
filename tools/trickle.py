"""Synthesize the tsukubai's trickle: a thread of water falling into a still stone bowl.

Every sound is synthesized. A thin stream landing in still water entrains small air bubbles,
and each bubble rings as it forms at its Minnaert frequency, f = 3.26 / r (r in meters), a sine
that decays in a few milliseconds and rises in pitch as the bubble nears the surface. The bowl
is small, so most bubbles are 0.8 mm to 2 mm across (1.6 kHz to 4 kHz), with now and then a
larger, lower one (3%, 1.4 mm to 2.4 mm). Under them runs the soft hiss of the stream itself, band-limited noise, and
the bowl adds a faint short resonance. Events are placed on a circle of time, so the clip loops
without a seam.

Writes assets/audio/tsukubai_trickle.ogg (48 kHz stereo, Vorbis through ffmpeg, 16 s) and, with
--png, a spectrogram for checking the render without listening to it.

    python tools/trickle.py [--png out.png]
"""

import argparse
import os
import subprocess
import sys
import tempfile
import wave

import numpy as np

RATE = 48_000
SECONDS = 16.0
OUT = os.path.join(os.path.dirname(__file__), "..", "assets", "audio", "tsukubai_trickle.ogg")


def bubbles(rng: np.random.Generator, n: int) -> np.ndarray:
    out = np.zeros(n)
    # About 55 bubbles a second, arriving in little clusters as the stream wavers.
    t = 0.0
    while t < SECONDS:
        t += rng.exponential(1 / 55) * (0.4 if rng.random() < 0.3 else 1.0)
        radius = 1e-3 * (rng.uniform(0.4, 1.0) if rng.random() < 0.97 else rng.uniform(1.4, 2.4))
        f0 = 3.26 / radius / 2  # Minnaert for a radius r: about 3.26 m/s / r, halved for diameter
        decay = 0.003 + 0.006 * (radius / 3e-3)
        dur = int(decay * 6 * RATE)
        k = np.arange(dur) / RATE
        # The pitch rises a little as the bubble rises.
        f = f0 * (1 + 0.35 * k / (decay * 6))
        phase = 2 * np.pi * np.cumsum(f) / RATE
        amp = rng.uniform(0.2, 1.0) * (0.6 if radius > 1.2e-3 else 1.0)
        tone = amp * np.sin(phase) * np.exp(-k / decay) * np.minimum(1, k / 0.0004)
        start = int(t * RATE) % n
        idx = (start + np.arange(dur)) % n
        np.add.at(out, idx, tone)
    return out


def hiss(rng: np.random.Generator, n: int) -> np.ndarray:
    """Band-limited noise, circular so it loops: shaped in the frequency domain."""
    spec = np.fft.rfft(rng.standard_normal(n))
    f = np.fft.rfftfreq(n, 1 / RATE)
    shape = np.exp(-((np.log(f + 1) - np.log(2500)) ** 2) / (2 * 0.7**2))
    # A slow flutter in level, as the stream wavers.
    noise = np.fft.irfft(spec * shape, n)
    wobble = 1 + 0.25 * np.sin(2 * np.pi * np.arange(n) / n * 7) + 0.15 * np.sin(2 * np.pi * np.arange(n) / n * 19)
    return noise / np.max(np.abs(noise)) * wobble


def bowl(x: np.ndarray) -> np.ndarray:
    """The stone bowl's faint ring: a short circular convolution with a few decaying modes."""
    k = np.arange(int(0.08 * RATE)) / RATE
    ir = np.zeros(len(x))
    ir[0] = 1.0
    for f, d, g in ((620, 0.015, 0.02), (1340, 0.01, 0.02), (2210, 0.008, 0.02)):
        ir[: len(k)] += g * np.sin(2 * np.pi * f * k) * np.exp(-k / d)
    return np.fft.irfft(np.fft.rfft(x) * np.fft.rfft(ir), len(x))


def render(seed: int = 11) -> np.ndarray:
    n = int(SECONDS * RATE)
    channels = []
    for c in range(2):
        rng = np.random.default_rng(seed + c)
        x = bowl(bubbles(rng, n) * 0.6 + hiss(rng, n) * 0.08)
        channels.append(x)
    mix = np.array(channels)
    return mix * (10 ** (-6.0 / 20) / np.max(np.abs(mix)))


def write_wav(path: str, audio: np.ndarray) -> None:
    pcm = (np.clip(audio.T, -1, 1) * 32767).astype("<i2")
    with wave.open(path, "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(pcm.tobytes())


def spectrogram(audio: np.ndarray, path: str) -> None:
    from PIL import Image

    x = audio.mean(axis=0)[: RATE * 4]
    win, hop = 2048, 256
    frames = np.array([x[i : i + win] * np.hanning(win) for i in range(0, len(x) - win, hop)])
    mag = 20 * np.log10(np.abs(np.fft.rfft(frames, axis=1)) + 1e-9)
    img = np.clip((mag - mag.max() + 80) / 80, 0, 1)[:, ::-1].T
    Image.fromarray((img * 255).astype(np.uint8)).resize((1200, 500)).save(path)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--png")
    args = ap.parse_args()
    audio = render()
    with tempfile.TemporaryDirectory() as tmp:
        wav = os.path.join(tmp, "trickle.wav")
        write_wav(wav, audio)
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libvorbis", "-q:a", "5", OUT], check=True)
    if args.png:
        spectrogram(audio, args.png)
    # A summary to check without listening: level, the loop seam and where the energy sits.
    mono = audio.mean(axis=0)
    spec = np.abs(np.fft.rfft(mono)) ** 2
    f = np.fft.rfftfreq(len(mono), 1 / RATE)
    centroid = float((f * spec).sum() / spec.sum())
    seam = float(np.abs(mono[-1] - mono[0]))
    rms = 20 * np.log10(np.sqrt(np.mean(mono**2)))
    bands = [(0, 800), (800, 1500), (1500, 4500), (4500, 24000)]
    share = [spec[(f >= lo) & (f < hi)].sum() / spec.sum() for lo, hi in bands]
    print("energy by band:", ", ".join(f"{lo}-{hi} Hz {s * 100:.0f}%" for (lo, hi), s in zip(bands, share)))
    print(f"trickle: {SECONDS:.0f} s, rms {rms:.1f} dBFS, spectral centroid {centroid:.0f} Hz, loop seam step {seam:.4f}")


if __name__ == "__main__":
    sys.exit(main())
