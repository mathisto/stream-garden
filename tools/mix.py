"""Estimate how loud each sound layer arrives at each preset camera, without listening.

For each clip, its loudness: the mean level for loops, and the loudest second for one-shots
(bell, knock, pour). A positioned clip counts as the mono mix its panner makes; a clip that
plays everywhere (the stream's beds) as the sum of its channels. For each camera,
`stream-garden --audio-check` (muted) lists every positioned sound with its gain times the panner's
distance attenuation, in dB. A layer's level at the listener is
then about clip level + that figure, summed by energy over the layer's sources. This leaves out
the panner's muffling and masking, so treat differences under 3 dB as noise; it is for catching
a layer that drowns the rest or vanishes. The river is summed over the stream's voices, whichever
option plays (`--stream a|b|c|d|e`, passed through to Stream Garden), and the leaves over the trees, with
the clip the leaf option plays (`--leaves a|b|c|d`, passed through too).

    python tools/mix.py [--cams 9,7,6,4] [--dusk 0,1] [--stream a] [--leaves a]
"""

import os
import re
import subprocess
import sys

import numpy as np

ROOT = os.path.join(os.path.dirname(__file__), "..")
EXE = os.path.join(ROOT, "target", "release", "stream-garden.exe")
ONE_SHOTS = {"bell", "shishi_knock_2", "shishi_dump"}
# The clip each leaf option plays (`audio::LeafStyle::clips`); for two-microphone options, the
# first, as the two are cut to the same loudness.
LEAF_CLIPS = {"a": "leaf_a0_403051", "b": "leaf_b0_523389", "c": "canopy", "d": "rustle"}


def clip_db(name: str, everywhere: bool = False) -> float:
    channels = "2" if everywhere else "1"
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", os.path.join(ROOT, "assets", "audio", name + ".ogg"), "-f", "f32le", "-ac", channels, "-ar", "48000", "-"],
        capture_output=True,
        check=True,
    ).stdout
    x = np.frombuffer(raw, dtype="<f4").astype(np.float64)
    if everywhere:
        return 10 * np.log10(2 * np.mean(x**2))
    if name in ONE_SHOTS:
        c = np.concatenate([[0.0], np.cumsum(x**2)])
        w = 48000
        e = (c[w:] - c[:-w]) / w if len(x) > w else np.array([np.mean(x**2)])
        return 10 * np.log10(e.max())
    return 10 * np.log10(np.mean(x**2))


def db(x: float) -> float:
    return 20 * np.log10(max(x, 1e-6))


def esum(levels: list[float]) -> float:
    return 10 * np.log10(sum(10 ** (v / 10) for v in levels)) if levels else -120.0


def layers(
    cam: int, dusk: float, clips: dict[str, float], stream: str | None = None, leaves: str | None = None
) -> dict[str, float]:
    cmd = [EXE, "--audio-check", "--cam", str(cam), "--dusk", str(dusk)] + (["--stream", stream] if stream else [])
    cmd += ["--leaves", leaves] if leaves else []
    out = subprocess.run(cmd, capture_output=True, text=True, cwd=ROOT).stdout
    got: dict[str, list[float]] = {}

    def add(layer: str, level: float) -> None:
        got.setdefault(layer, []).append(level)

    # Looping sources and the clip each plays; one-shots caught mid-ring are left out.
    loops = {
        "tsukubai trickle": ("trickle", "tsukubai_trickle"),
        "suikinkutsu": ("suikinkutsu", "suikinkutsu"),
        "leaves": ("leaves", LEAF_CLIPS[(leaves or "a").lower()]),
        "frogs": ("frogs", "frogs_0"),
        "shishi-odoshi stream": ("shishi stream", "shishi_fill"),
    }
    for line in out.splitlines():
        if m := re.search(r"^\s+voice .+?\s+playing\s+(at\s+[\d.]+ m|everywhere), clip (\S+)\.ogg, gain ([\d.]+), at the ears\s+([-\d.]+) dB", line):
            if float(m[3]) > 0:
                level = clip_db(m[2], everywhere=True) if m[1] == "everywhere" else clips[m[2]]
                add("river", level + float(m[4]))
        elif m := re.search(r"^\s+(.+?)\s+playing\s+at\s+[\d.]+ m, gain ([\d.]+), at the ears\s+([-\d.]+) dB", line):
            if m[1] in loops and float(m[2]) > 0:
                layer, clip = loops[m[1]]
                add(layer, clips[clip] + float(m[3]))
        elif m := re.search(r"temple bell gain ([\d.]+)", line):
            if float(m[1]) > 0:
                add("bell (toll)", clips["bell"] + db(float(m[1])))
        elif m := re.search(r"shishi-odoshi ([\d.]+) m away", line):
            d = max(float(m[1]), 1.0)
            add("shishi knock", clips["shishi_knock_2"] + db(0.7 / d))
            add("shishi dump", clips["shishi_dump"] + db(0.45 / d))
        elif "music playing" in line:
            add("koto music", clips["sakura_koto"] + db(0.35))
    return {k: esum(v) for k, v in got.items()}


def main() -> None:
    cams, dusks, stream, leaves = [9, 7, 6, 4, 1, 5], [0.0, 1.0], None, None
    args = sys.argv[1:]
    for flag, val in zip(args[::2], args[1::2]):
        if flag == "--cams":
            cams = [int(c) for c in val.split(",")]
        elif flag == "--dusk":
            dusks = [float(d) for d in val.split(",")]
        elif flag == "--stream":
            stream = val
        elif flag == "--leaves":
            leaves = val
    names = [f[:-4] for f in os.listdir(os.path.join(ROOT, "assets", "audio")) if f.endswith(".ogg")]
    clips = {n: clip_db(n) for n in names}
    print("clip levels (dBFS):", ", ".join(f"{n} {v:.1f}" for n, v in sorted(clips.items())))
    for dusk in dusks:
        for cam in cams:
            levels = layers(cam, dusk, clips, stream, leaves)
            top = max(levels.values())
            row = ", ".join(f"{k} {v - top:+.0f}" for k, v in sorted(levels.items(), key=lambda kv: -kv[1]))
            print(f"cam {cam} dusk {dusk:g}: loudest {top:.1f} dB; relative: {row}")


if __name__ == "__main__":
    main()
