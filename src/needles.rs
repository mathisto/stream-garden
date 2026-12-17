//! Alpha-cut foliage from the Blender scripts: the garden pine's needles (`tools/blender/pine.py`)
//! and the karikomi's leaves and flowers (`tools/blender/karikomi.py`), and what their glTF files
//! cannot carry. Each atlas gets a mip chain that keeps its alpha coverage, so a tuft or a leaf
//! cluster keeps its body at 5 to 10 m instead of thinning to nothing (MSAA is off, so
//! alpha-to-coverage is not an option); a leaf normal map gets mips that stay unit length; and
//! each material lets some light through from behind, the yellow-green glow of backlit needles,
//! leaves and petals. `docs/research/2026-12-15-pine.md` and `docs/research/2026-12-15-shrubs.md`
//! have the reasoning.

use bevy::{
    gltf::GltfMaterialName,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    platform::collections::HashSet,
    prelude::*,
    render::render_resource::TextureFormat,
};

use crate::trees::SwayMaterial;

/// A material to tune: its glTF name, a piece of its model's path, and the share of its light
/// that comes through from its back (Bevy's diffuse transmission, tinted by its own color).
struct Tuned {
    material: &'static str,
    model: &'static str,
    transmission: f32,
}

const TUNED: [Tuned; 3] = [
    Tuned {
        material: "PineNeedles",
        model: "pine/",
        transmission: 0.35,
    },
    // Thin broad leaves let through more than needles do; petals more again.
    Tuned {
        material: "ShrubLeaves",
        model: "karikomi/",
        transmission: 0.3,
    },
    Tuned {
        material: "ShrubFlowers",
        model: "karikomi/",
        transmission: 0.45,
    },
];
/// The glTF alpha cutoff whose coverage the mips keep.
const CUTOFF: f32 = 0.5;

/// What a texture holds, which decides how its mips are made.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// sRGB color with an alpha cut at CUTOFF.
    Cut,
    /// A tangent-space normal map.
    Normal,
}

/// The materials already tuned, and their textures: waiting to load, then mipped.
#[derive(Resource, Default)]
pub struct Needles {
    seen: HashSet<AssetId<StandardMaterial>>,
    pending: Vec<(Handle<Image>, Kind)>,
    queued: HashSet<AssetId<Image>>,
}

/// Gives each tuned material its transmission when its scene spawns (for the pine, before
/// `trees::sway_trees` copies it into a swaying material); and once a texture has loaded,
/// replaces it with a mipped copy and touches every material that draws it.
pub fn tune_needles(
    assets: Res<AssetServer>,
    mut state: ResMut<Needles>,
    found: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
    mut sway_mats: ResMut<Assets<SwayMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    for (name, mat) in &found {
        let id = mat.0.id();
        if state.seen.contains(&id) {
            continue;
        }
        let Some(tuned) = TUNED.iter().find(|t| t.material == name.0) else {
            continue;
        };
        let Some(path) = assets.get_path(id) else {
            continue;
        };
        if !path.to_string().replace('\\', "/").contains(tuned.model) {
            state.seen.insert(id);
            continue;
        }
        let Some(mut m) = std_mats.get_mut(id) else {
            continue;
        };
        state.seen.insert(id);
        m.diffuse_transmission = tuned.transmission;
        let textures = [
            (m.base_color_texture.clone(), Kind::Cut),
            (m.normal_map_texture.clone(), Kind::Normal),
        ];
        for (tex, kind) in textures {
            if let Some(tex) = tex
                && state.queued.insert(tex.id())
            {
                state.pending.push((tex, kind));
            }
        }
    }
    let mut ready = Vec::new();
    state.pending.retain(|(h, kind)| {
        let loaded = images.get(h).is_some_and(|img| img.data.is_some());
        if loaded {
            ready.push((h.clone(), *kind));
        }
        !loaded
    });
    for (h, kind) in ready {
        let Some(mut img) = images.get_mut(&h) else {
            continue;
        };
        let want = match kind {
            Kind::Cut => TextureFormat::Rgba8UnormSrgb,
            Kind::Normal => TextureFormat::Rgba8Unorm,
        };
        if img.texture_descriptor.format != want || img.texture_descriptor.mip_level_count > 1 {
            warn!(
                "needles: {kind:?} texture is {:?} with {} mips; left as it is",
                img.texture_descriptor.format, img.texture_descriptor.mip_level_count
            );
            continue;
        }
        let (w, hgt) = (img.width(), img.height());
        let Some(base) = img.data.as_deref() else {
            continue;
        };
        let (data, levels) = match kind {
            Kind::Cut => {
                let (data, levels, coverage) = coverage_mips(w, hgt, base, CUTOFF);
                info!(
                    "needles: {w}x{hgt} atlas, {levels} mips holding {:.1}% coverage",
                    coverage * 100.0
                );
                (data, levels)
            }
            Kind::Normal => normal_mips(w, hgt, base),
        };
        img.data = Some(data);
        img.texture_descriptor.mip_level_count = levels;
        img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::ClampToEdge,
            address_mode_v: ImageAddressMode::ClampToEdge,
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            mipmap_filter: ImageFilterMode::Linear,
            ..default()
        });
        // Materials keep the texture they were prepared with until they change.
        let tex = h.id();
        let uses = |m: &StandardMaterial| {
            [&m.base_color_texture, &m.normal_map_texture]
                .iter()
                .any(|t| t.as_ref().map(|t| t.id()) == Some(tex))
        };
        let std_ids: Vec<_> = std_mats
            .iter()
            .filter(|(_, m)| uses(m))
            .map(|(id, _)| id)
            .collect();
        for id in std_ids {
            std_mats.get_mut(id);
        }
        let sway_ids: Vec<_> = sway_mats
            .iter()
            .filter(|(_, m)| uses(&m.base))
            .map(|(id, _)| id)
            .collect();
        for id in sway_ids {
            sway_mats.get_mut(id);
        }
    }
}

fn to_linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(l: f32) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let c = if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (c * 255.0 + 0.5) as u8
}

/// The share of texels whose alpha, times `scale`, passes `cutoff`.
fn coverage(alpha: &[f32], scale: f32, cutoff: f32) -> f32 {
    let pass = alpha.iter().filter(|&&a| a * scale >= cutoff).count();
    pass as f32 / alpha.len().max(1) as f32
}

/// A full mip chain for an sRGB RGBA8 image cut at `cutoff`, returned as the bytes of every
/// level in order, the level count and the full-size coverage. Color is averaged by alpha in
/// linear light, so the clear texels around the needles do not darken them. Each level's alpha
/// is the plain box average of the full-size alpha, scaled until the share of texels that pass
/// the cutoff matches the full-size share (I. Castaño, "Computing Alpha Mipmaps"); without that,
/// needles a few texels wide fall under the cutoff a few levels down and the tufts thin out.
pub fn coverage_mips(width: u32, height: u32, base: &[u8], cutoff: f32) -> (Vec<u8>, u32, f32) {
    let (mut w, mut h) = (width as usize, height as usize);
    let levels = 32 - width.max(height).leading_zeros();
    let mut rgb: Vec<[f32; 3]> = base
        .chunks_exact(4)
        .map(|p| [to_linear(p[0]), to_linear(p[1]), to_linear(p[2])])
        .collect();
    let mut alpha: Vec<f32> = base.chunks_exact(4).map(|p| p[3] as f32 / 255.0).collect();
    let target = coverage(&alpha, 1.0, cutoff);
    let mut out = base.to_vec();
    for _ in 1..levels {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut nrgb = vec![[0.0f32; 3]; nw * nh];
        let mut nalpha = vec![0.0f32; nw * nh];
        for y in 0..nh {
            for x in 0..nw {
                let (mut sum, mut wsum, mut plain, mut a) =
                    ([0.0f32; 3], 0.0f32, [0.0f32; 3], 0.0f32);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let i = (2 * y + dy).min(h - 1) * w + (2 * x + dx).min(w - 1);
                    let wa = alpha[i];
                    for c in 0..3 {
                        sum[c] += rgb[i][c] * wa;
                        plain[c] += rgb[i][c] * 0.25;
                    }
                    wsum += wa;
                    a += wa * 0.25;
                }
                let o = y * nw + x;
                nrgb[o] = if wsum > 1e-4 {
                    [sum[0] / wsum, sum[1] / wsum, sum[2] / wsum]
                } else {
                    plain
                };
                nalpha[o] = a;
            }
        }
        // Scale the alpha until it covers what the full-size image covers.
        let (mut lo, mut hi) = (0.0f32, 64.0f32);
        for _ in 0..20 {
            let mid = 0.5 * (lo + hi);
            if coverage(&nalpha, mid, cutoff) < target {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let scale = hi;
        for (c, a) in nrgb.iter().zip(&nalpha) {
            out.extend_from_slice(&[
                to_srgb(c[0]),
                to_srgb(c[1]),
                to_srgb(c[2]),
                ((a * scale).clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
            ]);
        }
        (w, h, rgb, alpha) = (nw, nh, nrgb, nalpha);
    }
    (out, levels, target)
}

/// A full mip chain for a linear RGBA8 tangent-space normal map: each level averages the
/// decoded normals of the one above and stores them at unit length again, so a distant leaf
/// cluster shades by the mean tilt of its leaves instead of by whichever texel the sampler
/// happens to hit.
pub fn normal_mips(width: u32, height: u32, base: &[u8]) -> (Vec<u8>, u32) {
    let (mut w, mut h) = (width as usize, height as usize);
    let levels = 32 - width.max(height).leading_zeros();
    let mut n: Vec<[f32; 3]> = base
        .chunks_exact(4)
        .map(|p| [0, 1, 2].map(|c| p[c] as f32 / 255.0 * 2.0 - 1.0))
        .collect();
    let mut out = base.to_vec();
    for _ in 1..levels {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = vec![[0.0f32; 3]; nw * nh];
        for y in 0..nh {
            for x in 0..nw {
                let mut sum = Vec3::ZERO;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let i = (2 * y + dy).min(h - 1) * w + (2 * x + dx).min(w - 1);
                    sum += Vec3::from_array(n[i]);
                }
                let v = sum.try_normalize().unwrap_or(Vec3::Z);
                next[y * nw + x] = v.to_array();
                let byte = |c: f32| ((c * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                out.extend_from_slice(&[byte(v.x), byte(v.y), byte(v.z), 255]);
            }
        }
        (w, h, n) = (nw, nh, next);
    }
    (out, levels)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sparse speckle, 30% of texels opaque, like needles a texel or two wide: a plain box
    /// filter leaves nothing over the cutoff by the fourth level, while this chain keeps the
    /// share of texels that pass near the full-size share (as near as the level's texel count
    /// allows) and never darkens the color with the clear texels.
    #[test]
    fn mips_keep_coverage() {
        let (w, h) = (128u32, 128u32);
        let mut base = vec![0u8; (w * h * 4) as usize];
        let mut seed = 12345u32;
        for p in base.chunks_exact_mut(4) {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            p[..3].copy_from_slice(&[40, 90, 30]);
            p[3] = if (seed >> 8) % 100 < 30 { 255 } else { 0 };
        }
        let (data, levels, target) = coverage_mips(w, h, &base, 0.5);
        assert_eq!(levels, 8);
        assert!((target - 0.3).abs() < 0.02, "{target}");
        let (mut off, mut lw, mut lh) = (0usize, w as usize, h as usize);
        for level in 0..levels {
            let n = lw * lh;
            let texels = &data[off..off + n * 4];
            let pass = texels.chunks_exact(4).filter(|p| p[3] >= 128).count() as f32 / n as f32;
            if n >= 64 {
                assert!((pass - target).abs() < 0.1, "level {level}: {pass}");
            }
            assert!(pass > 0.0, "level {level} is empty");
            assert!(
                texels
                    .chunks_exact(4)
                    .all(|p| (p[1] as i32 - 90).abs() <= 2),
                "level {level} changed the color"
            );
            off += n * 4;
            lw = (lw / 2).max(1);
            lh = (lh / 2).max(1);
        }
        assert_eq!(off, data.len());
        // The plain box average of 8 by 8 texels (the fourth level) almost never passes.
        let mut box_pass = 0;
        for by in 0..16 {
            for bx in 0..16 {
                let mut a = 0.0;
                for y in 0..8 {
                    for x in 0..8 {
                        a += base[(((by * 8 + y) * 128 + bx * 8 + x) * 4 + 3) as usize] as f32
                            / 255.0;
                    }
                }
                if a / 64.0 >= 0.5 {
                    box_pass += 1;
                }
            }
        }
        assert!(box_pass < 5, "{box_pass} of 256 box texels pass");
    }

    /// Normals tilted alternately left and right average to straight out, at unit length, and
    /// a non-square map gets the full chain down to one texel.
    #[test]
    fn normal_mips_average_and_renormalize() {
        let (w, h) = (8u32, 4u32);
        let tilt = |sign: f32| {
            let v = Vec3::new(sign * 0.6, 0.0, 0.8);
            [v.x, v.y, v.z].map(|c| ((c * 0.5 + 0.5) * 255.0).round() as u8)
        };
        let mut base = Vec::new();
        for _ in 0..h {
            for x in 0..w {
                let [r, g, b] = tilt(if x % 2 == 0 { 1.0 } else { -1.0 });
                base.extend_from_slice(&[r, g, b, 255]);
            }
        }
        let (data, levels) = normal_mips(w, h, &base);
        assert_eq!(levels, 4);
        assert_eq!(data.len(), (32 + 8 + 2 + 1) * 4);
        let first = &data[32 * 4..33 * 4];
        let v =
            Vec3::new(first[0] as f32, first[1] as f32, first[2] as f32) / 255.0 * 2.0 - Vec3::ONE;
        assert!(v.x.abs() < 0.02 && v.y.abs() < 0.02, "{v}");
        assert!((v.length() - 1.0).abs() < 0.02, "{v}");
    }
}
