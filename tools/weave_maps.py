"""Builds the kimono's weave maps from the fabric scans in downloads/.

    python -P -E tools/weave_maps.py [linen] [fabric036] [fabric122]

Each map is one 1024 x 1024 RGBA8 PNG, linear (not sRGB), that tiles:

- R, G: the tangent-space normal's x and y (OpenGL convention, +y toward the image's top), 0.5 flat.
- B: the weave's brightness relative to its mean, halved: 0.5 is the robe's own color, 0.25 half
  as bright, 0.75 half as bright again. `kimono_cloth.wesl` multiplies it into the robe's color,
  so the robe keeps its own white or dye and takes only the weave's light and shade.
- A: roughness relative to its mean, plus 0.5.

`src/cloth_weave.rs` reads the PNG, builds its mip chain and repeats it at the cloth's real size.

Sources (see docs/ASSETS.md):

- linen: Poly Haven "Rough Linen" (CC0), a 27 cm tile. Its color, OpenGL normal and roughness maps
  are averaged 2 x 2 down to 1K.
- fabric036: ambientCG Fabric 036 (CC0), the same three maps. Its size is not published; we put it
  at 10 cm from its thread count (about 90 yarns across, against about 430 across rough_linen's
  27 cm, read as a heavy cotton of 9 yarns a centimeter).
- fabric122: Texturelabs "Fabric 122" (raw cotton), a photo with no other maps and no tiling. Its
  terms forbid redistribution and any AI processing, so the output goes to the gitignored
  assets/vendor/cloth/ and is made with plain filters only: a 2048 px square from the photo's
  middle, made to tile by offsetting it half a tile and cross-fading the seams (the blend keeps
  the variance, so the seams do not wash out), a height from its luminance high-passed at about
  three threads, a Sobel normal from that height scaled to rough_linen's RMS slope, and a
  roughness a little lower on the thread crowns than in the gaps.

The brightness channel of every set is high-passed at about 3 cm, so the shade of the whole tile
does not repeat across the robe as a pattern; the slubs and the threads stay.
"""

import sys
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
DL = ROOT / "downloads"
OUT = ROOT / "assets" / "textures" / "cloth"
VENDOR = ROOT / "assets" / "vendor" / "cloth"
SIZE = 1024


def srgb_to_linear(c: np.ndarray) -> np.ndarray:
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def luminance(path: Path) -> np.ndarray:
    """Linear luminance of an sRGB image, 0 to 1."""
    a = np.asarray(Image.open(path).convert("RGB"), dtype=np.float64) / 255.0
    a = srgb_to_linear(a)
    return a @ np.array([0.2126, 0.7152, 0.0722])


def gray(path: Path) -> np.ndarray:
    return np.asarray(Image.open(path).convert("L"), dtype=np.float64) / 255.0


def square(a: np.ndarray, n: int = 2048) -> np.ndarray:
    """The top-left n x n of a scan (the 2K scans are 2048 or a few pixels more)."""
    return a[:n, :n]


def blur(a: np.ndarray, sigma: float) -> np.ndarray:
    """A Gaussian blur that wraps round the tile (by FFT)."""
    h, w = a.shape
    fy = np.fft.fftfreq(h)[:, None]
    fx = np.fft.fftfreq(w)[None, :]
    g = np.exp(-2.0 * (np.pi * sigma) ** 2 * (fx * fx + fy * fy))
    return np.real(np.fft.ifft2(np.fft.fft2(a) * g))


def half(a: np.ndarray) -> np.ndarray:
    """2 x 2 box average: the same filter as the mip chain built at load."""
    h, w = a.shape[:2]
    return a.reshape(h // 2, 2, w // 2, 2, *a.shape[2:]).mean(axis=(1, 3))


def to_size(a: np.ndarray) -> np.ndarray:
    while a.shape[0] > SIZE:
        a = half(a)
    return a


def detail(lum: np.ndarray, sigma: float) -> np.ndarray:
    """Brightness over its local mean (high-passed at `sigma` pixels), 1 on average."""
    return lum / np.maximum(blur(lum, sigma), 1e-4)


def normal_from_map(path: Path) -> np.ndarray:
    """An OpenGL normal map's unit vectors."""
    n = np.asarray(Image.open(path).convert("RGB"), dtype=np.float64) / 255.0 * 2.0 - 1.0
    return n / np.linalg.norm(n, axis=2, keepdims=True)


def normal_from_height(h: np.ndarray, k: float) -> np.ndarray:
    """A Sobel normal of a wrapping height, slopes times k; +y toward the image's top."""
    r = lambda dy, dx: np.roll(h, (dy, dx), axis=(0, 1))  # noqa: E731
    gx = (r(-1, -1) + 2 * r(0, -1) + r(1, -1) - r(-1, 1) - 2 * r(0, 1) - r(1, 1)) / 8.0
    # Rows run down the image; +y is up, so the y slope takes the opposite sign.
    gy = (r(1, -1) + 2 * r(1, 0) + r(1, 1) - r(-1, -1) - 2 * r(-1, 0) - r(-1, 1)) / 8.0
    n = np.dstack([gx * k, -gy * k, np.ones_like(h)])
    return n / np.linalg.norm(n, axis=2, keepdims=True)


def rms_slope(n: np.ndarray) -> float:
    return float(np.sqrt(np.mean(n[..., 0] ** 2 + n[..., 1] ** 2)))


def make_tile(a: np.ndarray, band: int) -> np.ndarray:
    """Offset by half a tile and cross-fade the seams over `band` pixels, keeping the variance."""
    h, w = a.shape
    s = np.roll(a, (h // 2, w // 2), axis=(0, 1))
    def ramp(n: int) -> np.ndarray:
        d = np.minimum(np.arange(n), n - 1 - np.arange(n)).astype(np.float64)
        return np.clip(d / band, 0.0, 1.0)
    # wt is 1 inside the original crop and falls to 0 at its edges, where the shifted copy, whose
    # wrap is continuous there, takes over. The crop's own seam lies in the shifted copy's middle.
    wt = np.minimum.outer(ramp(h), ramp(w))
    wt = wt * wt * (3 - 2 * wt)
    m = a.mean()
    mixed = wt * (a - m) + (1 - wt) * (s - m)
    return mixed / np.sqrt(wt * wt + (1 - wt) ** 2) + m


def pack(n: np.ndarray, det: np.ndarray, rough_dev: np.ndarray) -> Image.Image:
    rgba = np.dstack([
        n[..., 0] * 0.5 + 0.5,
        n[..., 1] * 0.5 + 0.5,
        det * 0.5,
        rough_dev + 0.5,
    ])
    return Image.fromarray((np.clip(rgba, 0, 1) * 255 + 0.5).astype(np.uint8), "RGBA")


def report(name: str, n: np.ndarray, det: np.ndarray, rough_dev: np.ndarray) -> None:
    print(
        f"{name}: rms slope {rms_slope(n):.3f}, brightness sd {det.std():.3f} "
        f"(1st-99th pct {np.percentile(det, 1):.2f}-{np.percentile(det, 99):.2f}), "
        f"roughness sd {rough_dev.std():.3f}"
    )


def scanned(name: str, color: Path, normal: Path, rough: Path, tile_px: float) -> tuple:
    """A CC0 set with its own normal and roughness maps; `tile_px` is 3 cm in its pixels."""
    lum = square(luminance(color))
    det = detail(lum, tile_px)
    n = square(normal_from_map(normal))
    r = square(gray(rough))
    det, r = to_size(det), to_size(r)
    n = to_size(n)
    n = n / np.linalg.norm(n, axis=2, keepdims=True)
    rdev = r - r.mean()
    report(name, n, det, rdev)
    return n, det, rdev


def linen() -> Image.Image:
    d = DL / "polyhaven-rough_linen"
    n, det, rdev = scanned(
        "linen",
        d / "rough_linen_diff_2k.jpg",
        d / "rough_linen_nor_gl_2k.jpg",
        d / "rough_linen_rough_2k.jpg",
        2048 * 0.03 / 0.27,
    )
    return pack(n, det, rdev)


def fabric036() -> Image.Image:
    d = DL / "ambientcg-Fabric036"
    n, det, rdev = scanned(
        "fabric036",
        d / "Fabric036_2K-JPG_Color.jpg",
        d / "Fabric036_2K-JPG_NormalGL.jpg",
        d / "Fabric036_2K-JPG_Roughness.jpg",
        2048 * 0.03 / 0.10,
    )
    return pack(n, det, rdev)


def fabric122(target_slope: float) -> Image.Image:
    src = DL / "texturelabs-fabric_122" / "Texturelabs_Fabric_122L.jpg"
    lum = luminance(src)
    h, w = lum.shape
    y0, x0 = (h - 2048) // 2, (w - 2048) // 2
    lum = make_tile(lum[y0:y0 + 2048, x0:x0 + 2048], 96)
    # About 4.2 px a thread across, 5.2 down: a high-pass at 12 px keeps the threads and their
    # crowns and drops the photo's light falloff and the yarn's slow shade changes.
    height = lum - blur(lum, 12.0)
    height /= height.std()
    det = detail(lum, 2048 * 0.03 / 0.205)
    height, det = to_size(height), to_size(det)
    # Scale the slope so its RMS matches rough_linen's measured map at the same size.
    k, n = 1.0, None
    for _ in range(30):
        n = normal_from_height(height, k)
        s = rms_slope(n)
        if abs(s - target_slope) < 1e-4:
            break
        k *= target_slope / max(s, 1e-6)
    rdev = -0.08 * np.clip(height, -2.5, 2.5)
    report("fabric122", n, det, rdev)
    return pack(n, det, rdev)


def main() -> None:
    want = set(sys.argv[1:]) or {"linen", "fabric036", "fabric122"}
    OUT.mkdir(parents=True, exist_ok=True)
    if "linen" in want:
        linen().save(OUT / "weave_linen.png", optimize=True)
    if "fabric036" in want:
        fabric036().save(OUT / "weave_fabric036.png", optimize=True)
    if "fabric122" in want:
        ref = to_size(square(normal_from_map(DL / "polyhaven-rough_linen" / "rough_linen_nor_gl_2k.jpg")))
        target = rms_slope(ref / np.linalg.norm(ref, axis=2, keepdims=True))
        VENDOR.mkdir(parents=True, exist_ok=True)
        fabric122(target).save(VENDOR / "weave_fabric122.png", optimize=True)
    for p in sorted(OUT.glob("weave_*.png")) + sorted(VENDOR.glob("weave_*.png")):
        print(f"{p.relative_to(ROOT)}: {p.stat().st_size / 1e6:.2f} MB")


if __name__ == "__main__":
    main()
