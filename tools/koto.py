"""Synthesize a quiet koto rendition of "Sakura Sakura" for the garden.

The melody is the traditional Japanese folk song, in the public domain. Every sound here is
synthesized: each koto note is a sum of decaying string partials (slightly stretched, the way a
stiff silk or nylon string is), plucked near the bridge so the upper partials ring, with a soft
pick transient, a small wooden body resonance and a gentle vibrato (oshi) on long notes. A
synthesized room adds a short, dark reverb. The arrangement plays the song twice, the second time
an octave lower and slower, then leaves a long silence so the loop breathes.

Writes assets/audio/sakura_koto.ogg (48 kHz stereo, Vorbis through ffmpeg) and, with --png, a
spectrogram for checking the render without listening to it.

    python tools/koto.py [--png out.png]
"""

import argparse
import os
import subprocess
import sys
import tempfile
import wave

import numpy as np

RATE = 48_000
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "assets", "audio", "sakura_koto.ogg")

NOTE_INDEX = {"C": -9, "D": -7, "E": -5, "F": -4, "G": -2, "A": 0, "B": 2}


def freq(name: str) -> float:
    """Equal-tempered frequency of a note like 'A4' or 'B3'."""
    letter, octave = name[0], int(name[1:])
    semis = NOTE_INDEX[letter] + 12 * (octave - 4)
    return 440.0 * 2.0 ** (semis / 12.0)


# The song, bar by bar: (note, beats). Four beats a bar.
SONG = [
    [("A4", 1), ("A4", 1), ("B4", 2)],
    [("A4", 1), ("A4", 1), ("B4", 2)],
    [("A4", 1), ("B4", 1), ("C5", 1), ("B4", 1)],
    [("A4", 1), ("B4", 0.5), ("A4", 0.5), ("F4", 2)],
    [("E4", 1), ("C4", 1), ("E4", 1), ("F4", 1)],
    [("E4", 1), ("E4", 0.5), ("C4", 0.5), ("B3", 2)],
    [("A4", 1), ("B4", 1), ("C5", 1), ("B4", 1)],
    [("A4", 1), ("B4", 0.5), ("A4", 0.5), ("F4", 2)],
    [("E4", 1), ("C4", 1), ("E4", 1), ("F4", 1)],
    [("E4", 1), ("E4", 0.5), ("C4", 0.5), ("B3", 2)],
    [("A4", 1), ("A4", 1), ("B4", 2)],
    [("A4", 1), ("A4", 1), ("B4", 2)],
    [("E4", 1), ("F4", 1), ("B4", 0.5), ("A4", 0.5), ("F4", 1)],
    [("E4", 4)],
]
# A low note on each bar's first beat and a softer fifth on its third.
BASS = ["A", "A", "A", "F", "E", "E", "A", "F", "E", "E", "A", "A", "E", "E"]
FIFTH = {"A": "E3", "F": "C3", "E": "B2"}
LOW = {"A": "A2", "F": "F2", "E": "E2"}


def octave_down(name: str) -> str:
    return name[0] + str(int(name[1:]) - 1)


def pluck(f0: float, velocity: float, length: float, rng: np.random.Generator, vibrato: bool) -> np.ndarray:
    """One koto note: decaying partials, a pick transient and an optional late vibrato."""
    n = int(length * RATE)
    t = np.arange(n) / RATE
    # Pitch: a slow vibrato of about 12 cents, eased in half a second after the pluck.
    cents = np.zeros(n)
    if vibrato:
        ease = np.clip((t - 0.5) / 0.6, 0.0, 1.0)
        cents = 12.0 * ease * np.sin(2 * np.pi * 4.6 * t + rng.uniform(0, np.pi))
    ratio = 2.0 ** (cents / 1200.0)
    phase = 2 * np.pi * np.cumsum(f0 * ratio) / RATE
    out = np.zeros(n)
    stiffness = 0.00012
    position = 0.18  # pluck point as a fraction of the string, near the bridge
    base_decay = 3.6 * (220.0 / f0) ** 0.35
    for k in range(1, 19):
        fk = k * np.sqrt(1.0 + stiffness * k * k)
        if fk * f0 > RATE * 0.45:
            break
        amp = abs(np.sin(np.pi * k * position)) / k ** 0.9
        decay = base_decay / (1.0 + 0.45 * (k - 1)) ** 1.15
        out += amp * np.exp(-t / decay) * np.sin(fk * phase + rng.uniform(0, 2 * np.pi))
    # Pick transient: a few milliseconds of bright noise.
    click_n = int(0.006 * RATE)
    click = rng.standard_normal(click_n) * np.exp(-np.arange(click_n) / (0.0012 * RATE))
    click = np.diff(click, prepend=0.0)
    out[:click_n] += 0.25 * click
    # A two-millisecond attack ramp so the onset does not tick.
    ramp = int(0.002 * RATE)
    out[:ramp] *= np.linspace(0.0, 1.0, ramp)
    # Softer notes are darker: a one-pole low-pass whose cutoff follows velocity.
    cutoff = 1800.0 + 5200.0 * velocity
    a = np.exp(-2 * np.pi * cutoff / RATE)
    out = one_pole(out, a)
    return velocity * out


def one_pole(x: np.ndarray, a: float) -> np.ndarray:
    """y[n] = (1 - a) x[n] + a y[n-1], computed by FFT-free recursion in chunks."""
    y = np.empty_like(x)
    prev = 0.0
    b = 1.0 - a
    for i in range(len(x)):
        prev = b * x[i] + a * prev
        y[i] = prev
    return y


def body_ir() -> np.ndarray:
    """The paulownia body: a few short wooden resonances."""
    n = int(0.08 * RATE)
    t = np.arange(n) / RATE
    ir = np.zeros(n)
    ir[0] = 1.0
    for f, q, g in [(185.0, 0.018, 0.5), (340.0, 0.014, 0.35), (560.0, 0.01, 0.22), (920.0, 0.006, 0.12)]:
        ir += g * np.exp(-t / q) * np.sin(2 * np.pi * f * t) * 0.0025
    return ir


def room_ir(rng: np.random.Generator, seconds: float = 2.4) -> np.ndarray:
    """A small wooden pavilion: stereo exponential noise tail, darkened as it decays."""
    n = int(seconds * RATE)
    t = np.arange(n) / RATE
    channels = []
    for _ in range(2):
        noise = rng.standard_normal(n) * np.exp(-t / 0.55)
        spec = np.fft.rfft(noise)
        f = np.fft.rfftfreq(n, 1 / RATE)
        spec *= 1.0 / (1.0 + (f / 3200.0) ** 2)
        tail = np.fft.irfft(spec, n)
        tail[: int(0.012 * RATE)] = 0.0  # pre-delay
        channels.append(tail / np.sqrt(np.sum(tail**2)))
    return np.stack(channels)


def convolve(x: np.ndarray, h: np.ndarray) -> np.ndarray:
    size = len(x) + len(h) - 1
    nfft = 1 << (size - 1).bit_length()
    return np.fft.irfft(np.fft.rfft(x, nfft) * np.fft.rfft(h, nfft), nfft)[:size]


def render() -> np.ndarray:
    rng = np.random.default_rng(1955)
    events = []  # (start seconds, note, velocity, pan, vibrato)

    def play_song(start: float, beat: float, shift_down: bool, level: float) -> float:
        now = start
        for bar, notes in enumerate(SONG):
            bar_start = now
            for i, (note, beats) in enumerate(notes):
                name = octave_down(note) if shift_down else note
                # A little breath at the end of each two-bar phrase.
                stretch = 1.1 if (bar % 2 == 1 and i == len(notes) - 1) else 1.0
                jitter = rng.normal(0.0, 0.012)
                vel = level * rng.uniform(0.82, 1.0) * (1.08 if i == 0 else 1.0)
                events.append((now + jitter, name, vel, -0.25, beats >= 2))
                now += beats * beat * stretch
            root = BASS[bar]
            low = LOW[root]
            events.append((bar_start + rng.normal(0.0, 0.01), low, level * 0.36, 0.3, False))
            events.append((bar_start + 2 * beat + rng.normal(0.0, 0.01), FIFTH[root], level * 0.2, 0.35, False))
        return now

    # A slow opening roll, the song, a pause, the song again an octave down, and a closing roll.
    t = 0.5
    for i, name in enumerate(["A2", "E3", "A3", "B3", "C4"]):
        events.append((t + i * 0.42, name, 0.42 - 0.03 * i, 0.15, i == 4))
    t += 5.0
    t = play_song(t, 1.15, False, 0.62)
    t += 4.0
    t = play_song(t, 1.3, True, 0.5)
    t += 1.0
    for i, name in enumerate(["E2", "A2", "E3", "A3"]):
        events.append((t + i * 0.5, name, 0.4, 0.1, i == 3))
    t += 9.0
    total = t + 16.0  # silence before the loop comes round

    n = int(total * RATE)
    dry = np.zeros((2, n))
    for start, name, vel, pan, vib in events:
        f0 = freq(name)
        note = pluck(f0, vel, 4.5 if f0 < 200 else 3.6, rng, vib)
        s = max(0, int(start * RATE))
        e = min(n, s + len(note))
        left = np.cos((pan + 1) * np.pi / 4)
        right = np.sin((pan + 1) * np.pi / 4)
        dry[0, s:e] += left * note[: e - s]
        dry[1, s:e] += right * note[: e - s]
    body = body_ir()
    dry = np.stack([convolve(ch, body)[:n] for ch in dry])
    room = room_ir(rng)
    wet = np.stack([convolve(dry[c], room[c])[:n] for c in range(2)])
    mix = dry + 0.32 * wet
    # A gentle fade at the very end, so the loop seam is silent.
    fade = int(2.0 * RATE)
    mix[:, -fade:] *= np.linspace(1.0, 0.0, fade)
    peak = np.max(np.abs(mix))
    return mix * (10 ** (-4.0 / 20) / peak)


def write_wav(path: str, audio: np.ndarray) -> None:
    pcm = (np.clip(audio.T, -1, 1) * 32767).astype("<i2")
    with wave.open(path, "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(pcm.tobytes())


def spectrogram(audio: np.ndarray, path: str) -> None:
    from PIL import Image

    mono = audio.mean(axis=0)
    hop, size = 1024, 4096
    frames = range(0, len(mono) - size, hop)
    win = np.hanning(size)
    cols = [np.abs(np.fft.rfft(mono[i : i + size] * win))[: size // 4] for i in frames]
    db = 20 * np.log10(np.array(cols).T + 1e-9)
    db = np.clip((db - db.max() + 80) / 80, 0, 1)
    img = Image.fromarray((db[::-1] * 255).astype(np.uint8)).resize((1600, 500))
    img.save(path)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--png", help="also write a spectrogram here")
    args = ap.parse_args()
    audio = render()
    rms = np.sqrt(np.mean(audio**2))
    print(f"{audio.shape[1] / RATE:.1f} s, peak {20 * np.log10(np.max(np.abs(audio))):.1f} dBFS, "
          f"rms {20 * np.log10(rms):.1f} dBFS, finite {np.isfinite(audio).all()}")
    with tempfile.TemporaryDirectory() as tmp:
        wav = os.path.join(tmp, "koto.wav")
        write_wav(wav, audio)
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", wav, "-c:a", "libvorbis", "-q:a", "5", OUT], check=True)
    print(f"wrote {OUT} ({os.path.getsize(OUT) // 1024} KiB)")
    if args.png:
        spectrogram(audio, args.png)
    return 0


if __name__ == "__main__":
    sys.exit(main())
