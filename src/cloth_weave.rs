//! The kimono's weave: a woven-cotton surface under the robe's own color (a child module of
//! `cloth.rs`, one `mod` line there).
//!
//! Each weave is one tiling RGBA8 map made by `tools/weave_maps.py` from a fabric scan: the
//! tangent-space normal's x and y, the weave's brightness over its mean, and its roughness less
//! its mean. `kimono_cloth.wesl` repeats it at the scan's real size over the pattern's UV atlas,
//! whose texels are `kimono::TEXEL` (4 mm) of cloth, so a thread is as wide on the robe as in the
//! scan. Bevy builds no mips for a PNG, and a weave of 0.6 mm threads on a robe seen from 4 m
//! would shimmer without them, so the map's mip chain is built here when it loads: 2 x 2 box
//! averages, which also shorten the normal's x and y as the threads blur, so the relief fades to
//! flat cloth with distance instead of aliasing.
//!
//! `--weave linen|fabric036|fabric122|none` picks one. `fabric122` is made from a texture whose
//! terms forbid redistribution, so its map lives in the gitignored `assets/vendor/cloth/`; when a
//! map is missing the robe falls back to plain cloth with a warning.

use bevy::{
    asset::RenderAssetUsages,
    image::{
        CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageSampler,
        ImageSamplerDescriptor, ImageType,
    },
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::kimono::TEXEL;

/// The weaves to choose from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WeaveKind {
    /// Plain cloth: the robe's flat color, as before the weave.
    None,
    /// Poly Haven's "Rough Linen" (CC0), a 27 cm tile.
    Linen,
    /// ambientCG's Fabric 036 (CC0), a coarser, heavier weave, about 10 cm a tile.
    Fabric036,
    /// Texturelabs' "Fabric 122", raw cotton; not redistributable, so never committed.
    Fabric122,
}

/// The weave without `--weave`: the one the comparison picked
/// (`docs/research/2026-12-17-cloth-water-blood.md`).
pub const DEFAULT: WeaveKind = WeaveKind::Linen;

/// A weave's map and how strongly each of its parts shows.
struct Spec {
    /// Under `assets/`.
    file: &'static str,
    /// Meters of cloth one repeat of the map covers.
    tile: f32,
    /// Scale on the map's normal tilt (1: as scanned).
    normal: f32,
    /// Scale on the brightness variation (1: as scanned).
    detail: f32,
    /// Scale on the roughness variation.
    rough: f32,
}

impl WeaveKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "none" | "flat" | "0" => Some(Self::None),
            "linen" => Some(Self::Linen),
            "fabric036" | "036" => Some(Self::Fabric036),
            "fabric122" | "122" => Some(Self::Fabric122),
            _ => None,
        }
    }

    /// `--weave NAME`, or the default.
    fn from_args() -> Self {
        let args: Vec<String> = std::env::args().collect();
        let Some(at) = args.iter().position(|a| a == "--weave") else {
            return DEFAULT;
        };
        let v = args.get(at + 1).map(String::as_str).unwrap_or_default();
        Self::parse(v).unwrap_or_else(|| {
            warn!("--weave wants linen, fabric036, fabric122 or none, not {v:?}; using {DEFAULT:?}");
            DEFAULT
        })
    }

    fn spec(self) -> Option<Spec> {
        // Each brightness scale brings its scan to a standard deviation of about 0.11 (white
        // cotton shows its weave mostly as relief, not as color); the measured spreads are in
        // `tools/weave_maps.py`'s output: linen 0.14, fabric036 0.11, fabric122 0.44.
        match self {
            Self::None => None,
            Self::Linen => Some(Spec {
                file: "textures/cloth/weave_linen.png",
                tile: 0.27,
                normal: 1.0,
                detail: 0.8,
                rough: 1.0,
            }),
            Self::Fabric036 => Some(Spec {
                file: "textures/cloth/weave_fabric036.png",
                tile: 0.10,
                normal: 1.0,
                detail: 1.0,
                rough: 1.0,
            }),
            Self::Fabric122 => Some(Spec {
                file: "vendor/cloth/weave_fabric122.png",
                tile: 0.205,
                normal: 1.0,
                detail: 0.25,
                rough: 1.0,
            }),
        }
    }
}

/// The weave the kimono's material draws.
#[derive(Resource)]
pub struct Weave {
    pub kind: WeaveKind,
    pub image: Handle<Image>,
    /// Meters a repeat (0 when plain).
    tile: f32,
    /// x: normal, y: brightness, z: roughness scale; w: how much of its relief soaked cloth keeps.
    strength: Vec4,
}

/// How much of the weave's relief survives when the cloth is soaked: water fills the gaps
/// between the threads and swells them, so the relief flattens (an estimate, judged in shots).
const WET_RELIEF: f32 = 0.6;

impl Weave {
    /// The material's two weave uniforms for an atlas of `atlas` texels: repeats of the map per
    /// UV unit in x and y, the normal and brightness scales; then the roughness scale and the
    /// relief kept when wet.
    pub fn uniforms(&self, atlas: UVec2) -> (Vec4, Vec4) {
        if self.tile <= 0.0 {
            return (Vec4::new(1.0, 1.0, 0.0, 0.0), Vec4::new(0.0, 1.0, 0.0, 0.0));
        }
        let rep = atlas.as_vec2() * TEXEL / self.tile;
        (
            Vec4::new(rep.x, rep.y, self.strength.x, self.strength.y),
            Vec4::new(self.strength.z, self.strength.w, 0.0, 0.0),
        )
    }
}

/// A flat map: no tilt, the robe's own brightness and roughness.
fn neutral() -> Image {
    Image::new(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![128u8; 4],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// Reads a weave map, builds its mips and gives it a repeating, trilinear, anisotropic sampler.
fn read_map(path: &std::path::Path) -> Result<Image, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut img = Image::from_buffer(
        &bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        false,
        ImageSampler::Default,
        RenderAssetUsages::RENDER_WORLD,
    )
    .map_err(|e| format!("{}: {e}", path.display()))?;
    if img.texture_descriptor.format != TextureFormat::Rgba8Unorm {
        return Err(format!(
            "{}: {:?}, not linear RGBA8",
            path.display(),
            img.texture_descriptor.format
        ));
    }
    let (w, h) = (img.width(), img.height());
    let base = img.data.take().ok_or("no pixels")?;
    // `RILL_WEAVE_MIPS=0` leaves the chain out: the shimmer check's control.
    let (data, levels) = if std::env::var("RILL_WEAVE_MIPS").is_ok_and(|v| v == "0") {
        (base, 1)
    } else {
        box_mips(w, h, &base)
    };
    img.data = Some(data);
    img.texture_descriptor.mip_level_count = levels;
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..default()
    });
    Ok(img)
}

/// A full mip chain of an RGBA8 image by 2 x 2 box averages (odd sizes round down, taking the
/// last row or column once more), returned as every level's bytes in order and the level count.
pub fn box_mips(width: u32, height: u32, base: &[u8]) -> (Vec<u8>, u32) {
    let mut out = base.to_vec();
    let (mut w, mut h) = (width as usize, height as usize);
    let mut prev = base.to_vec();
    let mut levels = 1;
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            let (y0, y1) = ((2 * y).min(h - 1), (2 * y + 1).min(h - 1));
            for x in 0..nw {
                let (x0, x1) = ((2 * x).min(w - 1), (2 * x + 1).min(w - 1));
                for c in 0..4 {
                    let s = prev[(y0 * w + x0) * 4 + c] as u32
                        + prev[(y0 * w + x1) * 4 + c] as u32
                        + prev[(y1 * w + x0) * 4 + c] as u32
                        + prev[(y1 * w + x1) * 4 + c] as u32;
                    next[(y * nw + x) * 4 + c] = ((s + 2) / 4) as u8;
                }
            }
        }
        out.extend_from_slice(&next);
        prev = next;
        (w, h) = (nw, nh);
        levels += 1;
    }
    (out, levels)
}

/// The weave `kind` with its map read from `assets`, or plain cloth (with the reason) when the
/// map cannot be read.
fn weave_from(kind: WeaveKind, assets: &std::path::Path) -> (WeaveKind, Image, f32, Vec4, Option<String>) {
    let plain = |why: Option<String>| (WeaveKind::None, neutral(), 0.0, Vec4::ZERO, why);
    let Some(spec) = kind.spec() else {
        return plain(None);
    };
    match read_map(&assets.join(spec.file)) {
        Ok(img) => (
            kind,
            img,
            spec.tile,
            Vec4::new(spec.normal, spec.detail, spec.rough, WET_RELIEF),
            None,
        ),
        Err(e) => plain(Some(e)),
    }
}

/// Reads the weave `--weave` names (Startup).
pub fn load_weave(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let t0 = std::time::Instant::now();
    let want = WeaveKind::from_args();
    let (kind, img, tile, strength, why) = weave_from(want, &crate::assets_dir());
    if let Some(why) = why {
        warn!("cloth: no {want:?} weave ({why}); the robe is plain cloth");
    } else if kind != WeaveKind::None {
        info!(
            "cloth: {kind:?} weave, {}x{} with {} mips, {tile} m a repeat; read in {:.1} ms",
            img.width(),
            img.height(),
            img.texture_descriptor.mip_level_count,
            t0.elapsed().as_secs_f64() * 1e3
        );
    } else {
        info!("cloth: plain weave (--weave none)");
    }
    commands.insert_resource(Weave {
        kind,
        image: images.add(img),
        tile,
        strength,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mips_average_and_count() {
        // A 4x2 image: levels 4x2, 2x1, 1x1.
        let mut base = vec![0u8; 4 * 2 * 4];
        for (i, px) in base.chunks_mut(4).enumerate() {
            px.copy_from_slice(&[(i * 10) as u8, 128, 255, 0]);
        }
        let (data, levels) = box_mips(4, 2, &base);
        assert_eq!(levels, 3);
        assert_eq!(data.len(), (8 + 2 + 1) * 4);
        // The first texel of level 1 averages texels 0, 1, 4 and 5: (0 + 10 + 40 + 50) / 4.
        assert_eq!(&data[32..36], &[25, 128, 255, 0]);
        // The last level is the mean of all eight: 35.
        assert_eq!(data[40], 35);
    }

    #[test]
    fn flags_parse() {
        assert_eq!(WeaveKind::parse("linen"), Some(WeaveKind::Linen));
        assert_eq!(WeaveKind::parse("none"), Some(WeaveKind::None));
        assert_eq!(WeaveKind::parse("fabric122"), Some(WeaveKind::Fabric122));
        assert_eq!(WeaveKind::parse("silk"), None);
    }

    #[test]
    fn a_missing_map_falls_back_to_plain() {
        let nowhere = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("no-such-assets");
        let (kind, img, tile, strength, why) = weave_from(WeaveKind::Fabric122, &nowhere);
        assert_eq!(kind, WeaveKind::None);
        assert!(why.is_some());
        assert_eq!((img.width(), tile, strength), (1, 0.0, Vec4::ZERO));
    }

    #[test]
    fn linen_repeats_at_its_real_size() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let (kind, img, tile, strength, why) = weave_from(WeaveKind::Linen, &assets);
        assert_eq!((kind, why), (WeaveKind::Linen, None));
        assert_eq!((img.width(), img.height()), (1024, 1024));
        assert_eq!(img.texture_descriptor.mip_level_count, 11);
        let weave = Weave {
            kind,
            image: Handle::default(),
            tile,
            strength,
        };
        // 270 cm of atlas (675 texels of 4 mm) is ten repeats of the 27 cm tile.
        let (a, _) = weave.uniforms(UVec2::new(675, 675));
        assert!((a.x - 10.0).abs() < 1e-4 && (a.y - 10.0).abs() < 1e-4);
    }
}
