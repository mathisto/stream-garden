"""Shared pieces for the garden's wild voices (`tools/crickets.py`, `tools/owl.py`,
`tools/uguisu.py`): a synthesized forest reverb, air absorption over distance, Vorbis output,
loudness through ffmpeg's EBU R128 meter, and a labelled spectrogram for checking a render
without listening to it.

Nothing here reads a recording: every sound the tools write is synthesized.
"""

import os
import re
import subprocess
import tempfile

import numpy as np

from trickle import RATE, write_wav

AUDIO = os.path.join(os.path.dirname(__file__), "..", "assets", "audio")


def fft_convolve(x: np.ndarray, h: np.ndarray) -> np.ndarray:
    """Linear convolution through the FFT; the result is len(x) + len(h) - 1 long."""
    n = len(x) + len(h) - 1
    size = 1 << (n - 1).bit_length()
    return np.fft.irfft(np.fft.rfft(x, size) * np.fft.rfft(h, size), size)[:n]


def one_pole_lowpass(x: np.ndarray, cutoff: float, circular: bool = False) -> np.ndarray:
    """A gentle 6 dB per octave low-pass, run in the frequency domain (zero phase). Padded so
    the start does not wrap onto the end, unless `circular` (for loops)."""
    n = len(x) if circular else 2 * len(x)
    f = np.fft.rfftfreq(n, 1 / RATE)
    return np.fft.irfft(np.fft.rfft(x, n) / np.sqrt(1 + (f / cutoff) ** 2), n)[: len(x)]


def air(x: np.ndarray, meters: float, circular: bool = False) -> np.ndarray:
    """Air absorption over `meters`: about 0.005 dB/m at 1 kHz, rising a little slower than the
    square of the frequency (ISO 9613-1 at 20 C and 70% humidity, roughly), so a far sound loses
    its top first. Circular for loops, padded otherwise."""
    n = len(x) if circular else 2 * len(x)
    f = np.fft.rfftfreq(n, 1 / RATE)
    loss_db = meters * 0.005 * (f / 1000.0) ** 1.7
    return np.fft.irfft(np.fft.rfft(x, n) * 10 ** (-loss_db / 20), n)[: len(x)]


def forest_ir(rng: np.random.Generator, rt60: float, seconds: float, bright: float = 2500.0) -> np.ndarray:
    """A woodland impulse response: a few early reflections off trunks and ground, then a
    diffuse tail of noise that decays to -60 dB in `rt60` seconds and darkens as it goes (the
    leaves and air take the highs out of each later bounce)."""
    n = int(seconds * RATE)
    t = np.arange(n) / RATE
    tail = rng.standard_normal(n) * 10 ** (-3 * t / rt60)
    # Darken over time: crossfade from a bright to a dark copy of the tail.
    dark = one_pole_lowpass(tail, bright * 0.35)
    bright_tail = one_pole_lowpass(tail, bright)
    w = np.clip(t / (rt60 * 0.5), 0, 1)
    tail = (1 - w) * bright_tail + w * dark
    # The tail builds over the first 20 ms rather than starting at full strength.
    tail *= np.clip(t / 0.02, 0, 1)
    # The last 10% fades out, so nothing is cut off at the end.
    tail *= np.clip((seconds - t) / (0.1 * seconds), 0, 1)
    for _ in range(9):
        at = int(rng.uniform(0.006, 0.06) * RATE)
        tail[at] += rng.uniform(-1, 1) * 0.8
    return tail / np.sqrt(np.sum(tail**2))


def place_far(dry: np.ndarray, rng: np.random.Generator, meters: float, wet: float, rt60: float) -> np.ndarray:
    """A dry voice as heard `meters` off in woods: the air's loss, and a reverberant tail
    `wet` times as strong (by energy) as the direct sound."""
    direct = air(dry, meters)
    ir = forest_ir(rng, rt60, rt60 * 1.2)
    tail = fft_convolve(direct, ir)[: len(dry)]
    tail *= np.sqrt(wet * np.sum(direct**2) / max(np.sum(tail**2), 1e-12))
    return direct + tail


def write_ogg(name: str, stereo: np.ndarray, quality: int = 5) -> str:
    """Writes `assets/audio/<name>.ogg` from a (2, n) array; returns the path."""
    path = os.path.join(AUDIO, name + ".ogg")
    if os.path.exists(path) and not name.startswith(("cricket", "owl_", "uguisu_")):
        raise SystemExit(f"refusing to overwrite an existing asset: {path}")
    with tempfile.TemporaryDirectory() as tmp:
        wav = os.path.join(tmp, name + ".wav")
        write_wav(wav, stereo)
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libvorbis", "-q:a", str(quality), path],
            check=True,
        )
    return path


def loudness(path: str) -> dict[str, float]:
    """EBU R128 loudness of a file through ffmpeg: integrated (I, LUFS), the loudest momentary
    400 ms (M) and short-term 3 s (S) windows, and the true peak (dBTP)."""
    out = subprocess.run(
        ["ffmpeg", "-hide_banner", "-nostats", "-i", path, "-af", "ebur128=peak=true", "-f", "null", "-"],
        capture_output=True,
        text=True,
    ).stderr
    m = [float(v) for v in re.findall(r"\bM:\s*(-?[\d.]+)", out) if float(v) > -120]
    s = [float(v) for v in re.findall(r"\bS:\s*(-?[\d.]+)", out) if float(v) > -120]
    i = re.findall(r"I:\s*(-?[\d.]+) LUFS", out)
    peak = re.findall(r"Peak:\s*(-?[\d.]+) dBFS", out)
    return {
        "I": float(i[-1]) if i else float("nan"),
        "M": max(m) if m else float("nan"),
        "S": max(s) if s else float("nan"),
        "peak": float(peak[-1]) if peak else float("nan"),
    }


def stft_db(x: np.ndarray, win: int = 2048, hop: int = 256) -> np.ndarray:
    """Magnitude in dB, (frames, bins)."""
    if len(x) < win:
        x = np.pad(x, (0, win - len(x)))
    idx = np.arange(win)[None, :] + hop * np.arange((len(x) - win) // hop + 1)[:, None]
    return 20 * np.log10(np.abs(np.fft.rfft(x[idx] * np.hanning(win), axis=1)) + 1e-9)


def spectrogram_png(x: np.ndarray, path: str, top_hz: float, size=(1200, 400), floor_db: float = 70.0, win: int = 2048) -> None:
    """A spectrogram from 0 Hz to `top_hz`, time across, loudest 0 dB, `floor_db` below it black,
    with a faint grid line every kHz (every 100 Hz under 2 kHz) so features can be read off."""
    from PIL import Image

    mag = stft_db(x, win, max(win // 8, 64))
    bins = int(top_hz / (RATE / win))
    mag = mag[:, :bins]
    img = np.clip((mag - mag.max() + floor_db) / floor_db, 0, 1)[:, ::-1].T
    rgb = (np.stack([img**0.8, img**1.1, img**0.6], axis=-1) * 255).astype(np.uint8)
    im = Image.fromarray(rgb).resize(size)
    px = im.load()
    step = 100 if top_hz <= 2000 else 1000
    for f in np.arange(step, top_hz, step):
        y = int(size[1] * (1 - f / top_hz))
        for xx in range(0, size[0], 4):
            px[xx, y] = (90, 90, 120)
    im.save(path)


def centroid(x: np.ndarray) -> float:
    spec = np.abs(np.fft.rfft(x)) ** 2
    f = np.fft.rfftfreq(len(x), 1 / RATE)
    return float((f * spec).sum() / spec.sum())


def peak_hz(x: np.ndarray, lo: float = 0.0, hi: float = 24000.0) -> float:
    spec = np.abs(np.fft.rfft(x * np.hanning(len(x)))) ** 2
    f = np.fft.rfftfreq(len(x), 1 / RATE)
    band = (f >= lo) & (f < hi)
    return float(f[band][np.argmax(spec[band])])
