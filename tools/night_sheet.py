"""Draw the night sounds' check sheet: a labelled spectrogram of each new voice as the game
ships it (decoded from assets/audio), with the documented features of the real species marked
on it and listed beside it, so the synthesis can be judged against the literature without
listening.

Rows: one warm and one cool bell-cricket chirp; the cricket chorus as the game schedules it at
the blue hour and at full night (an offline mix of the same clips, speeds and chirp periods as
`audio::sing_crickets`, plus the far chorus); the Ural owl's phrase; and the bush warbler's
three song types. Dashed lines mark documented frequencies; the text gives the source.

    python -P -E tools/night_sheet.py OUT.png
"""

import os
import subprocess
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

sys.path.insert(0, os.path.dirname(__file__))
from trickle import RATE  # noqa: E402
from wild import AUDIO, stft_db  # noqa: E402

LABEL_W, PLOT_W, ROW_H, AXIS_H = 560, 1100, 230, 26
BG, FG, MARK, DIM = (14, 14, 20), (230, 230, 235), (255, 196, 60), (130, 130, 150)


def font(size: int) -> ImageFont.ImageFont:
    for name in ("segoeui.ttf", "arial.ttf", "DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            continue
    return ImageFont.load_default()


def decode(name: str) -> np.ndarray:
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", os.path.join(AUDIO, name + ".ogg"), "-f", "f32le", "-ac", "1", "-ar", str(RATE), "-"],
        capture_output=True,
        check=True,
    ).stdout
    return np.frombuffer(raw, dtype="<f4").astype(np.float64)


def resample(x: np.ndarray, speed: float) -> np.ndarray:
    """Plays `x` at `speed`, as the sampler does (linear interpolation)."""
    pos = np.arange(0, len(x) - 1, speed)
    return np.interp(pos, np.arange(len(x)), x)


def chorus(cool: float, seconds: float = 10.0, seed: int = 9_413) -> tuple[np.ndarray, list[float]]:
    """Eight crickets at 2 m to 9 m, as `audio::sing_crickets` schedules them, plus the far
    chorus; returns the mix and the chirp onsets of the nearest cricket."""
    rng = np.random.default_rng(seed)
    n = int(seconds * RATE)
    out = np.zeros(n)
    near_onsets: list[float] = []
    clips = {k: [decode(f"cricket_{k}_{i:02d}") for i in range(12)] for k in ("warm", "cool")}
    level = 1.0 - 0.3 * np.clip((cool - 0.2) / 0.8, 0, 1) ** 2 * (3 - 2 * np.clip((cool - 0.2) / 0.8, 0, 1))
    for c in range(8):
        speed = rng.uniform(0.96, 1.04) * (1 - 0.02 * cool)
        tempo = rng.uniform(0.92, 1.08)
        dist = 2.0 + 1.0 * c
        loud = rng.uniform(0.6, 1.0) / dist
        period = (0.95 + 0.5 * cool) * tempo
        t = rng.uniform(0, period)
        while t < seconds:
            kind = "cool" if rng.random() < cool else "warm"
            x = resample(clips[kind][rng.integers(12)], speed) * loud * rng.uniform(0.85, 1.0)
            i = int(t * RATE)
            out[i : i + len(x)] += x[: n - i]
            if c == 0:
                near_onsets.append(t)
            t += period * rng.uniform(0.97, 1.03)
    far = decode("crickets_far")[:n]
    out = out * level + 0.25 * far * level
    return out, near_onsets


def plot(x: np.ndarray, top_hz: float, seconds: float, marks: list[tuple[float, str]], win: int) -> Image.Image:
    x = np.pad(x[: int(seconds * RATE)], (0, max(0, int(seconds * RATE) - len(x))))
    mag = stft_db(x, win, max(win // 8, 64))
    bins = int(top_hz / (RATE / win))
    mag = mag[:, :bins]
    img = np.clip((mag - mag.max() + 65) / 65, 0, 1)[:, ::-1].T
    rgb = (np.stack([img**0.9, img**1.2, img**0.55], axis=-1) * 255).astype(np.uint8)
    im = Image.fromarray(rgb).resize((PLOT_W, ROW_H - AXIS_H))
    canvas = Image.new("RGB", (PLOT_W, ROW_H), BG)
    canvas.paste(im, (0, 0))
    d = ImageDraw.Draw(canvas)
    small = font(13)
    h = ROW_H - AXIS_H
    for f, label in marks:
        y = int(h * (1 - f / top_hz))
        for xx in range(0, PLOT_W, 12):
            d.line([(xx, y), (xx + 6, y)], fill=MARK, width=1)
        d.text((PLOT_W - 6, y - 15), label, fill=MARK, font=small, anchor="ra")
    # Frequency ticks on the left edge, time ticks below.
    step = 500 if top_hz <= 2000 else (1000 if top_hz <= 6000 else 5000)
    for f in np.arange(step, top_hz, step):
        y = int(h * (1 - f / top_hz))
        d.line([(0, y), (6, y)], fill=FG)
        d.text((9, y - 7), f"{f / 1000:g} kHz", fill=DIM, font=small)
    tstep = 0.1 if seconds <= 1.5 else (0.5 if seconds <= 4 else 1.0)
    for t in np.arange(0, seconds + 1e-9, tstep):
        xx = int(PLOT_W * t / seconds)
        d.line([(xx, h), (xx, h + 5)], fill=FG)
        d.text((min(xx + 2, PLOT_W - 40), h + 6), f"{t:g} s", fill=DIM, font=small)
    return canvas


def row(title: str, notes: list[str], plot_im: Image.Image) -> Image.Image:
    im = Image.new("RGB", (LABEL_W + PLOT_W, ROW_H), BG)
    d = ImageDraw.Draw(im)
    d.text((14, 10), title, fill=FG, font=font(19))
    y = 40
    for line in notes:
        d.text((14, y), line, fill=DIM if line.startswith("  ") else FG, font=font(14))
        y += 19
    im.paste(plot_im, (LABEL_W, 0))
    d.line([(0, ROW_H - 1), (LABEL_W + PLOT_W, ROW_H - 1)], fill=(50, 50, 60))
    return im


def main() -> None:
    out = sys.argv[1] if len(sys.argv) > 1 else "night_sounds.png"
    rows = []
    cricket_marks = [(4600, "4.6 kHz wing resonance"), (10000, "harmonics at 10 and 15 kHz (Hozumi)"), (15000, "")]
    rows.append(row(
        "Bell cricket, one warm chirp (dusk)",
        ["Shipped: cricket_warm_00 (positioned, in the grass).",
         "Real song (sources in the research note):",
         "  carrier ~4.6 kHz, near-pure tone (wing resonance);",
         "  Hozumi 2008: fundamental 5 kHz, harmonics 10, 15 kHz;",
         "  'riin': sharp onset, long fading ring, ~0.5-1 s,",
         "  built of ~50 ms units of changing level (IEICE 2020).",
         "Ours: 13 strokes of ~40 ms, each gliding 2.5% down."],
        plot(decode("cricket_warm_00"), 16000, 1.0, cricket_marks, 512),
    ))
    rows.append(row(
        "Bell cricket, one cool chirp (full night)",
        ["Shipped: cricket_cool_00, chosen more often as it cools.",
         "Real: crickets' wing strokes slow as the air cools",
         "  (chirp and pulse rates fall with temperature).",
         "Ours: fewer, longer strokes (~54 ms) with wider gaps;",
         "  the game also plays it 2% slower at full night."],
        plot(decode("cricket_cool_00"), 16000, 1.0, cricket_marks, 512),
    ))
    for cool, label in ((0.0, "blue hour (Night 0)"), (1.0, "full night (Night 1)")):
        x, onsets = chorus(cool)
        gaps = np.diff(onsets)
        rows.append(row(
            f"Cricket chorus, {label}",
            ["Offline mix of the shipped clips as sing_crickets",
             "  schedules them: 8 crickets 2-9 m off, own pitch",
             "  (+-4%) and pace, plus the far chorus loop.",
             f"Nearest cricket: a chirp every {gaps.mean():.2f} s here.",
             "Real (Hozumi Fig. 1A): ~1 chirp a second over a",
             "  steady band from the crickets behind."],
            plot(x, 16000, 10.0, [(4600, "4.6 kHz")], 1024),
        ))
    rows.append(row(
        "Ural owl (fukurou), far, at night",
        ["Shipped: owl_0, from a far grove ~40 m off.",
         "Real male song: deep rhythmic hoots with a short",
         "  pause after the first two ('wohu ... huw-huhuwo';",
         "  Japanese 'goro-suke hoh-hoh').",
         "  Hokkaido male ~450 Hz (xeno-canto recordist);",
         "  pulsed hooting peaks just under 500 Hz (Scherzinger 1980).",
         "Ours: 452 Hz hoots, harmonics -10/-22 dB, woodland tail."],
        plot(decode("owl_0"), 2000, 9.0, [(450, "~450 Hz male"), (500, "")], 4096),
    ))
    for kind, title, marks, notes in (
        ("h1", "Bush warbler (uguisu), type-H song",
         [(1515, "CF mean 1.52 kHz"), (4251, "FM max mean 4.25 kHz"), (1136, "FM min mean 1.14 kHz")],
         ["Shipped: uguisu_h1_0, from a far thicket ~30 m off.",
          "Real (Momose 1999, 12,384 songs, Table 1):",
          "  'hoo' CF whistle mean 1.52 kHz (0.88-2.35);",
          "  'hokekyo' FM part 0.37 s, 1.14 to 4.25 kHz,",
          "  ~3 notes, ~8 turns; FM notes louder than the CF.",
          "Ours: CF 1.55 kHz swelling 18 dB; FM 0.30 s to 4.5 kHz."]),
        ("h2", "Bush warbler, second type-H song",
         [(1515, "CF mean 1.52 kHz"), (4251, "FM max mean 4.25 kHz")],
         ["Shipped: uguisu_h2_0.",
          "Real: males sing 2-5 song types and rarely repeat",
          "  one twice running (Momose Fig. 8).",
          "  CF pitch wanders per rendition; FM stays fixed.",
          "Ours: CF 1.22 kHz, FM 0.26 s to 4.0 kHz."]),
        ("l1", "Bush warbler, type-L song",
         [(909, "CF mean 0.91 kHz"), (3052, "FM max mean 3.05 kHz")],
         ["Shipped: uguisu_l1_0.",
          "Real (Momose Table 1): whistle broken into short",
          "  notes, mean 0.91 kHz (0.71-1.30);",
          "  FM part 0.19 s, max 3.05 kHz, 1-3 notes.",
          "Ours: 4 notes at 0.87 kHz, FM 0.18 s to 3.06 kHz."]),
    ):
        rows.append(row(title, notes, plot(decode(f"uguisu_{kind}_0"), 6000, 3.0, marks, 1024)))
    sheet = Image.new("RGB", (LABEL_W + PLOT_W, ROW_H * len(rows) + 50), BG)
    d = ImageDraw.Draw(sheet)
    d.text(
        (14, 12),
        "Stream Garden night sounds: shipped clips (spectrograms, 65 dB range) against documented features of the real species (dashed)",
        fill=FG,
        font=font(20),
    )
    for k, r in enumerate(rows):
        sheet.paste(r, (0, 50 + k * ROW_H))
    sheet.save(out)
    print(f"wrote {out}: {len(rows)} rows")


if __name__ == "__main__":
    sys.exit(main())
