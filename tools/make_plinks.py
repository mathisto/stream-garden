"""Cut short water plinks from a calm CC0 trickle into assets/audio/plink_NN.ogg.

The stream options B and D scatter these one-shots near agitated water, a few per second at
most, so the stream keeps sparse events on top of its bed (see
docs/research/2026-12-14-stream-sound-options.md). The source is Nox_Sound's calm trickle
(Freesound 465619, CC0), the sparsest detail of the candidates we measured.

An isolated-peak detector finds them: a 2 ms envelope that rises at least `RISE_DB` above the
median of the half second around it, with the 40 ms before the onset quiet. Each cut runs from
15 ms before the peak until the envelope settles back near the floor (80 to 300 ms), gets 5 ms
quarter-sine fades, a 150 Hz high-pass that thins the bed under it, and one peak level. ffmpeg
decodes and encodes; numpy only sees PCM.

Run after fetch_assets.py: python -I tools/make_plinks.py
"""

import site
import subprocess
import sys
from pathlib import Path

# `python -I` leaves the user site out; numpy lives there on this machine.
sys.path.append(site.getusersitepackages())
import numpy as np  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "assets" / "vendor" / "sounds" / "nox-sound-trickle" / "465619_9250976-hq.ogg"
OUT = ROOT / "assets" / "audio"
SR = 48000
COUNT = 32
RISE_DB = 11.0
PEAK_DBFS = -12.0
MIN_S, MAX_S, FADE_S = 0.08, 0.30, 0.005


def decode(path: Path) -> np.ndarray:
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", str(path), "-af", "highpass=f=150:p=2", "-f", "f32le", "-ac", "2", "-ar", str(SR), "-"],
        capture_output=True,
        check=True,
    ).stdout
    return np.frombuffer(raw, dtype="<f4").reshape(-1, 2).astype(np.float64)


def envelope(x: np.ndarray, frame: int) -> np.ndarray:
    n = len(x) // frame
    return np.sqrt(np.mean(x[: n * frame].reshape(n, frame) ** 2, axis=1))


def find(x: np.ndarray) -> list[tuple[float, int, int]]:
    """(score in dB, start sample, end sample) of each isolated plink, best first."""
    frame = SR // 500  # 2 ms
    env = envelope(x, frame)
    half = 125  # 250 ms either side
    floor = np.array([np.median(env[max(0, i - half) : i + half]) for i in range(len(env))])
    found = []
    i = 100  # skip the recording's first 200 ms
    while i < len(env) - 150:
        rise = 20 * np.log10(env[i] / max(floor[i], 1e-9))
        peak_here = env[i] == env[max(0, i - 10) : i + 10].max()
        quiet_before = env[i - 20 : i - 8].max() < floor[i] * 2.0
        if rise > RISE_DB and peak_here and quiet_before:
            end = i + int(MIN_S * 500)
            while end < i + int(MAX_S * 500) and env[end] > floor[i] * 1.4:
                end += 1
            found.append((rise, (i - 8) * frame, end * frame))
            i = end + 50
        else:
            i += 1
    found.sort(key=lambda f: -f[0])
    return found


def fade(cut: np.ndarray) -> np.ndarray:
    n = int(FADE_S * SR)
    ramp = np.sin(np.linspace(0, np.pi / 2, n))
    cut = cut.copy()
    cut[:n] *= ramp
    cut[-n:] *= ramp[::-1]
    return cut


def encode(cut: np.ndarray, out: Path) -> None:
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", "1", "-i", "-",
         "-c:a", "libvorbis", "-q:a", "8", str(out)],
        input=cut.astype("<f4").tobytes(),
        check=True,
    )


def main() -> int:
    x = decode(SRC)
    # One microphone: the pair is spaced, and a sum would comb-filter.
    mono = x[:, 0]
    plinks = find(mono)[:COUNT]
    plinks.sort(key=lambda f: f[1])
    OUT.mkdir(parents=True, exist_ok=True)
    for n, (score, a, b) in enumerate(plinks):
        cut = fade(mono[a:b])
        cut *= 10 ** (PEAK_DBFS / 20) / np.abs(cut).max()
        encode(cut, OUT / f"plink_{n:02}.ogg")
        print(f"plink_{n:02}.ogg: at {a / SR:6.2f} s, {1000 * (b - a) / SR:3.0f} ms, {score:4.1f} dB over the floor")
    if len(plinks) < 20:
        print(f"only {len(plinks)} plinks found; lower RISE_DB", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
