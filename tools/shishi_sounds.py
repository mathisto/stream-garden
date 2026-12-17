"""Cuts the shishi-odoshi's water sounds from two CC0 recordings (see assets/PROVENANCE.csv).

    python -P tools/shishi_sounds.py

Inputs (fetched by tools/fetch_assets.py into the gitignored assets/vendor/sounds/):
- levi_cunha-filling-bucket/657175_14124622-hq.ogg: a tap filling a bucket, then single drips.
- breviceps-bucket-pour/508178_9159316-hq.ogg: a bucket poured out.

Outputs in assets/audio/:
- shishi_fill.ogg: 14 s of the steady stream into water, looped with a 1.5 s equal-power
  crossfade. The game plays it where the spout's jet lands and adds the tube's own resonance
  (a bell filter that rises as the air column above the water shortens), so the recording's
  bucket must not carry a pitch of its own: this one does not (research note 2026-12-14).
- shishi_dump.ogg: the first gush of the bucket pour, 2.1 s with a short fade, for the tube
  emptying over its lip.
- shishi_drip_0..5.ogg: single drips, 0.35 s each, for droplets falling back into the pond.

Every file is mono 48 kHz Vorbis at quality 8, high-passed at 40 Hz, set to a fixed gain
measured here (no dynamic loudness normalization, which raises the hiss of quiet material).
"""

import os
import subprocess
import wave

import numpy as np

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VENDOR = os.path.join(ROOT, "assets", "vendor", "sounds")
OUT = os.path.join(ROOT, "assets", "audio")
SR = 48000
FILL = os.path.join(VENDOR, "levi_cunha-filling-bucket", "657175_14124622-hq.ogg")
POUR = os.path.join(VENDOR, "breviceps-bucket-pour", "508178_9159316-hq.ogg")
# Drips in 657175, seconds: the clearest of the evenly spaced ones near the end.
DRIPS = [42.91, 43.43, 43.95, 44.99, 45.51, 46.55]


def decode(path):
    raw = subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-i", path, "-ac", "1", "-ar", str(SR), "-f", "s16le", "-"],
        check=True,
        capture_output=True,
    ).stdout
    return np.frombuffer(raw, dtype=np.int16).astype(np.float64) / 32768.0


def highpass(x, hz=40.0):
    """A one-pole high-pass, run twice: removes rumble below `hz` and nothing audible above."""
    a = np.exp(-2.0 * np.pi * hz / SR)
    for _ in range(2):
        y = np.empty_like(x)
        prev_x = prev_y = 0.0
        for i, v in enumerate(x):
            prev_y = a * (prev_y + v - prev_x)
            prev_x = v
            y[i] = prev_y
        x = y
    return x


def rms_db(x):
    return 20.0 * np.log10(np.sqrt(np.mean(x * x)) + 1e-12)


def write(name, x, target_db):
    """Writes `x` scaled so its RMS is `target_db` dBFS, peaks kept under -1 dBFS."""
    x = x * 10.0 ** ((target_db - rms_db(x)) / 20.0)
    peak = np.max(np.abs(x))
    if peak > 0.89:
        x *= 0.89 / peak
    pcm = (np.clip(x, -1.0, 1.0) * 32767.0).astype(np.int16)
    tmp = os.path.join(OUT, name + ".wav")
    with wave.open(tmp, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(pcm.tobytes())
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", "-i", tmp, "-c:a", "libvorbis", "-q:a", "8",
         os.path.join(OUT, name + ".ogg")],
        check=True,
    )
    os.remove(tmp)
    print(f"{name}.ogg: {len(x) / SR:.2f} s, {rms_db(x):.1f} dBFS RMS")


def loop(x, start, length, fade):
    """`length` seconds from `start`, its tail crossfaded (equal power) into its head."""
    a, n, f = int(start * SR), int(length * SR), int(fade * SR)
    body = x[a : a + n].copy()
    tail = x[a + n : a + n + f]
    t = np.linspace(0.0, 1.0, f)
    body[:f] = body[:f] * np.sin(0.5 * np.pi * t) + tail * np.cos(0.5 * np.pi * t)
    return body


def faded(x, start, length, fade_in, fade_out):
    a, n = int(start * SR), int(length * SR)
    y = x[a : a + n].copy()
    fi, fo = int(fade_in * SR), int(fade_out * SR)
    y[:fi] *= np.linspace(0.0, 1.0, fi)
    y[n - fo :] *= np.linspace(1.0, 0.0, fo) ** 2
    return y


def main():
    fill = highpass(decode(FILL))
    write("shishi_fill", loop(fill, 2.0, 14.0, 1.5), -26.0)
    for i, at in enumerate(DRIPS):
        write(f"shishi_drip_{i}", faded(fill, at - 0.03, 0.35, 0.004, 0.2), -30.0)
    pour = highpass(decode(POUR))
    write("shishi_dump", faded(pour, 0.2, 2.1, 0.01, 0.6), -20.0)


if __name__ == "__main__":
    main()
