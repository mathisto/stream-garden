"""Cut seamless loops from the vendor recordings into assets/audio/ with ffmpeg.

A loop of length L takes L + X seconds of source. The last X seconds fade out over the first
X seconds as those fade in, so the end of the file runs straight into its start.
The older loops (`LOOPS`) are loudness-normalized by `loudnorm`. The stream-option loops
(`STREAM_LOOPS`, 2026-12-14) instead get one fixed gain, measured over the whole loop, to
`STREAM_LUFS` (or less, if that would push the true peak over `PEAK_CEILING`), a 40 Hz high-pass
at most, an equal-power crossfade and Vorbis q8; the printed table of loudness goes into
`CLIP_LUFS` in `src/audio.rs`. See docs/research/2026-12-14-stream-sound-options.md.
The leaf-option loops (`LEAF_LOOPS`) are made the same way as the stream-option loops.
Run after fetch_assets.py: python -I tools/make_loops.py [OUTPUT.ogg ...]
"""

import re
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VENDOR = ROOT / "assets" / "vendor" / "sounds"
OUT = ROOT / "assets" / "audio"

BROOK = VENDOR / "trp-brook" / "567730_97550-hq.ogg"
# Stream-option sources, all Freesound CC0 previews (tools/fetch_assets.py).
DOLOMITES = VENDOR / "bassimat-stream" / "869104_15636277-hq.ogg"
KERVIJEN = VENDOR / "bruno-auzet-creek" / "690325_11519060-hq.ogg"
ALPINE = VENDOR / "vollkornbrot-creek" / "423623_2661213-hq.ogg"

# (output, source, start s, loop length s, crossfade s, target LUFS, channel)
# A channel of None keeps the file stereo; 0 or 1 takes that one microphone as a mono loop.
LOOPS = [
    # Steadiest 45 s of the CC0 park river (lowest loudness variance, measured per second).
    ("river_bed.ogg", VENDOR / "thimras-park-river" / "park_ambience_river.wav", 104.0, 40.0, 4.0, -23.0, None),
    # Close, fast water for the step chutes (CC-BY 3.0, kurt).
    ("rapids.ogg", VENDOR / "kurt-stream" / "x" / "stream-waterfall" / "loudstream.ogg", 0.5, 12.0, 2.0, -20.0, None),
    ("stream_close.ogg", VENDOR / "kurt-stream" / "x" / "stream-waterfall" / "stream1.ogg", 1.0, 26.0, 3.0, -22.0, None),
    # The gentle brook (CC0, TRP) that the river plays now: two long mono loops, one per
    # microphone and from different minutes, so no two emitters ever play the same signal. The
    # recording is mono-summed nowhere: its spaced pair would comb-filter if L and R were added.
    # The high-pass takes out a faint rumble near 35 s (traffic on the road nearby).
    ("stream_a.ogg", BROOK, 3.0, 110.0, 4.0, -24.0, 0),
    ("stream_b.ogg", BROOK, 122.0, 110.0, 4.0, -24.0, 1),
]


# Stream options: (output, source, start s, loop length s, channel, extra filters). Crossfade 4 s.
# Start points are the steadiest stretch of each recording (lowest spread of 1 s levels).
STREAM_LOOPS = [
    # A: one stereo bed, non-spatial (bassimat, a Dolomites mountain stream, much body).
    ("stream_bed_869104.ogg", DOLOMITES, 113.0, 110.0, None, "highpass=f=30:p=2"),
    # B: the two microphones of a wide, near-uncorrelated pair (bruno.auzet, Kervijen creek),
    # from the same minutes, one mono loop each, played in step by two emitters.
    ("stream_l_690325.ogg", KERVIJEN, 168.0, 110.0, 0, "highpass=f=40:p=2"),
    ("stream_r_690325.ogg", KERVIJEN, 168.0, 110.0, 1, "highpass=f=40:p=2"),
    # D, body: the Dolomites stream from other minutes, below 1.2 kHz, stereo, non-spatial.
    ("layer_body_869104.ogg", DOLOMITES, 290.0, 110.0, None, "highpass=f=30:p=2,lowpass=f=1200:p=2"),
    # D, babble: vollkornbrot's alpine creek, 250 Hz to 3 kHz. The recording is 96 s, so this
    # loop is 90 s.
    ("layer_babble_423623.ogg", ALPINE, 1.0, 90.0, 0, "highpass=f=250:p=2,lowpass=f=3000:p=2"),
    # D, sparkle: the Kervijen creek above 3 kHz, from minutes B does not use.
    ("layer_sparkle_690325.ogg", KERVIJEN, 20.0, 110.0, 1, "highpass=f=3000:p=2"),
]
STREAM_XFADE = 4.0
STREAM_LUFS = -26.0
PEAK_CEILING = -1.0

# Leaf options (2026-12-14; docs/research/2026-12-14-leaf-sound-options.md), cut the same way as
# the stream loops, to the same loudness. Every leaf voice is a point in a tree's crown, so each
# recording gives two mono loops, one per microphone, which the trees take in turn: no two
# neighbors play one signal. The 120 Hz high-pass takes out wind buffeting the microphones.
SUMMER = VENDOR / "teadrinker-summer-trees" / "403051_338690-hq.ogg"
GUSTS = VENDOR / "anya-media-tree-gusts" / "523389_2010973-hq.ogg"
LEAF_LOOPS = [
    # A: summer trees. The recording is 81 s and was made to loop; we keep 76 s of it.
    ("leaf_a0_403051.ogg", SUMMER, 1.0, 76.0, 0, "highpass=f=120:p=2"),
    ("leaf_a1_403051.ogg", SUMMER, 1.0, 76.0, 1, "highpass=f=120:p=2"),
    # B: a close tree in gusts. The recording is 140 s; we keep 130 s. It was made quiet (about
    # -60 dBFS), so the 30 dB it needs lifts the microphones' hiss too: a 7 kHz low-pass takes
    # most of that out.
    ("leaf_b0_523389.ogg", GUSTS, 2.0, 130.0, 0, "highpass=f=120:p=2,lowpass=f=7000:p=2"),
    ("leaf_b1_523389.ogg", GUSTS, 2.0, 130.0, 1, "highpass=f=120:p=2,lowpass=f=7000:p=2"),
]


def loudness(path: Path) -> tuple[float, float]:
    """Integrated loudness (LUFS) and true peak (dBFS) of a file, from ffmpeg's ebur128."""
    err = subprocess.run(
        ["ffmpeg", "-hide_banner", "-nostats", "-i", str(path), "-af", "ebur128=peak=true", "-f", "null", "-"],
        capture_output=True, text=True, check=True,
    ).stderr
    summary = err[err.rindex("Summary:"):]
    lufs = float(re.search(r"I:\s+(-?[\d.]+) LUFS", summary)[1])
    peak = float(re.search(r"Peak:\s+(-?[\d.]+|-inf) dBFS", summary)[1])
    return lufs, peak


def loop_graph(start: float, length: float, xfade: float, layout: str, pick: str) -> str:
    """The seam: the last `xfade` seconds fade out (quarter sine) over the first fading in."""
    return (
        f"[0:a]atrim={start}:{start + length + xfade},asetpts=PTS-STARTPTS,{pick}"
        f"aformat=sample_fmts=flt:sample_rates=48000:channel_layouts={layout},asplit=3[a][b][c];"
        f"[a]atrim=0:{xfade},asetpts=PTS-STARTPTS,afade=t=in:d={xfade}:curve=qsin[head];"
        f"[b]atrim={length}:{length + xfade},asetpts=PTS-STARTPTS,afade=t=out:d={xfade}:curve=qsin[tail];"
        f"[c]atrim={xfade}:{length},asetpts=PTS-STARTPTS[rest];"
        f"[head][tail]amix=inputs=2:normalize=0[seam];"
        f"[seam][rest]concat=n=2:v=0:a=1[out]"
    )


def encode_fixed(raw: Path, out: Path, lufs: float = STREAM_LUFS) -> tuple[float, float, float]:
    """Encodes `raw` to Vorbis q8 at one fixed gain toward `lufs`, kept under the peak ceiling.
    Returns the gain applied and the loudness and true peak of the result."""
    have, peak = loudness(raw)
    gain = min(lufs - have, PEAK_CEILING - peak)
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-i", str(raw), "-af", f"volume={gain:.2f}dB",
         "-c:a", "libvorbis", "-q:a", "8", str(out)],
        check=True,
    )
    got, got_peak = loudness(out)
    return gain, got, got_peak


def make_stream(out: str, src: Path, start: float, length: float, channel: int | None, filters: str) -> None:
    layout = "stereo" if channel is None else "mono"
    pick = "" if channel is None else f"pan=mono|c0=c{channel},"
    graph = loop_graph(start, length, STREAM_XFADE, layout, f"{pick}{filters},")
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        raw = Path(tmp) / "loop.wav"
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-i", str(src), "-filter_complex", graph, "-map", "[out]",
             "-c:a", "pcm_f32le", str(raw)],
            check=True,
        )
        gain, lufs, peak = encode_fixed(raw, OUT / out)
    print(f"wrote {out}: gain {gain:+.2f} dB, {lufs:.1f} LUFS, true peak {peak:.1f} dBFS")


def make(
    out: str, src: Path, start: float, length: float, xfade: float, lufs: float, channel: int | None
) -> None:
    layout = "stereo" if channel is None else "mono"
    pick = "" if channel is None else f"pan=mono|c0=c{channel},highpass=f=70:p=2,"
    graph = (
        f"[0:a]atrim={start}:{start + length + xfade},asetpts=PTS-STARTPTS,{pick}"
        f"aformat=sample_rates=48000:channel_layouts={layout},asplit=3[a][b][c];"
        f"[a]atrim=0:{xfade},asetpts=PTS-STARTPTS,afade=t=in:d={xfade}[head];"
        f"[b]atrim={length}:{length + xfade},asetpts=PTS-STARTPTS,afade=t=out:d={xfade}[tail];"
        f"[c]atrim={xfade}:{length},asetpts=PTS-STARTPTS[rest];"
        f"[head][tail]amix=inputs=2:normalize=0[seam];"
        f"[seam][rest]concat=n=2:v=0:a=1,loudnorm=I={lufs}:TP=-2:LRA=11,aresample=48000[out]"
    )
    OUT.mkdir(parents=True, exist_ok=True)
    cmd = ["ffmpeg", "-v", "error", "-y", "-i", str(src), "-filter_complex", graph, "-map", "[out]",
           "-c:a", "libvorbis", "-q:a", "6", str(OUT / out)]
    subprocess.run(cmd, check=True)
    print("wrote", out)


def main() -> int:
    only = set(sys.argv[1:])
    kurt = VENDOR / "kurt-stream"
    if not (kurt / "x").exists():
        with zipfile.ZipFile(kurt / "stream-waterfall.zip") as z:
            z.extractall(kurt / "x")
    for loop in LOOPS:
        if not only or loop[0] in only:
            make(*loop)
    for loop in STREAM_LOOPS + LEAF_LOOPS:
        if not only or loop[0] in only:
            make_stream(*loop)
    return 0


if __name__ == "__main__":
    sys.exit(main())
