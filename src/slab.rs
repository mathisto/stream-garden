//! Flat stones for the paths and the kneeling stone at the tsukubai: tobi-ishi and the mae-ishi.
//!
//! A stepping stone is chosen flat on top, set a few centimeters proud of the soil with most of
//! its thickness buried. None of the vendored rock scans is a slab: squashed flat they kept a
//! boulder's dome and ragged outline and read as chips lying on the grass, and the warmer scans
//! showed red-brown patches. So the slab is built here: an irregular rounded outline from a few
//! low harmonics, a top that domes a centimeter with millimeters of grain, an edge rounded over
//! 3 cm, and a wall down into the soil. It wears Poly Haven's CC0 `mossy_rock`, gray stone with
//! lichen, as old garden stones are.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::bed::{Rng, ValueNoise};

/// Points round the outline, and rings across the top.
const SECTORS: usize = 48;
const TOP_RINGS: usize = 6;
/// The edge's rounding radius, and how far the top domes above its rim, meters.
const EDGE: f32 = 0.03;
const DOME: f32 = 0.012;
/// Meters of stone per repeat of the texture.
const TEXTURE_SIZE: f32 = 1.0;

/// A slab of mean radius `radius`, its top rim `proud` above the local origin and its foot at
/// `foot` (negative, below the origin). Seeded, so each stone has its own outline.
pub fn slab_mesh(seed: u64, radius: f32, proud: f32, foot: f32) -> Mesh {
    let mut rng = Rng::new(seed);
    let grain = ValueNoise::new(seed as u32 ^ 0x5eed);
    // Harmonics 2 to 5 of the outline, weaker as they rise, and a stretch along one axis: a
    // stone is seldom round.
    let harmonics: Vec<(f32, f32)> = (2..=5)
        .map(|k| {
            (
                rng.range(0.03, 0.09) / k as f32 * 2.0,
                rng.range(0.0, std::f32::consts::TAU),
            )
        })
        .collect();
    let aspect = rng.range(0.72, 0.92);
    let offset = Vec2::new(rng.range(0.0, 1.0), rng.range(0.0, 1.0));
    let outline = |theta: f32| -> Vec2 {
        let r = 1.0
            + harmonics
                .iter()
                .enumerate()
                .map(|(i, (a, phase))| a * ((i + 2) as f32 * theta + phase).cos())
                .sum::<f32>();
        Vec2::new(theta.cos(), theta.sin() * aspect) * r * radius / aspect.sqrt()
    };
    // Millimeters of grain on the top, fading at the rim so the edge stays a clean curve.
    let rough = |p: Vec2| 0.004 * grain.fbm(p.x * 9.0, p.y * 9.0, 3);

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    // UVs are the top's plan, with the edge and the wall unrolled outward by their depth below
    // the rim: projected straight down, the wall smeared the texture into vertical stripes.
    let mut push = |p: Vec3| {
        positions.push(p.to_array());
        let plan = Vec2::new(p.x, p.z);
        let unrolled = plan + plan.normalize_or_zero() * (proud - p.y).max(0.0);
        uvs.push((unrolled / TEXTURE_SIZE + offset).to_array());
    };
    // The center, then the rings outward: the top, the rounded edge, the foot of the wall.
    push(Vec3::new(0.0, proud + DOME + rough(Vec2::ZERO), 0.0));
    let mut profile: Vec<(f32, f32, f32)> = Vec::new(); // (inset from rim, height, grain share)
    for i in 1..=TOP_RINGS {
        let f = i as f32 / TOP_RINGS as f32;
        // f runs over the flat part, out to where the edge begins rounding.
        profile.push((f, proud + DOME * (1.0 - f * f), 1.0 - f * f));
    }
    for i in 1..=4 {
        let phi = i as f32 / 4.0 * std::f32::consts::FRAC_PI_2;
        profile.push((1.0 + phi.sin(), proud - EDGE + EDGE * phi.cos(), 0.0));
    }
    profile.push((2.0, foot, 0.0));
    for &(f, y, g) in &profile {
        for s in 0..SECTORS {
            let theta = s as f32 / SECTORS as f32 * std::f32::consts::TAU;
            let rim = outline(theta);
            let dir = rim.normalize();
            // Up to the rim less the edge radius, then out across the edge.
            let h = if f <= 1.0 {
                (rim.length() - EDGE) * f
            } else {
                rim.length() - EDGE + EDGE * (f - 1.0).min(1.0)
            };
            let p = dir * h;
            push(Vec3::new(p.x, y + rough(p) * g, p.y));
        }
    }

    let mut indices: Vec<u32> = Vec::new();
    let n = SECTORS as u32;
    for s in 0..n {
        indices.extend_from_slice(&[0, 1 + (s + 1) % n, 1 + s]);
    }
    for ring in 0..profile.len() as u32 - 1 {
        let a0 = 1 + ring * n;
        let b0 = a0 + n;
        for s in 0..n {
            let (a, a1) = (a0 + s, a0 + (s + 1) % n);
            let (b, b1) = (b0 + s, b0 + (s + 1) % n);
            indices.extend_from_slice(&[a, a1, b, a1, b1, b]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices));
    mesh.compute_smooth_normals();
    if let Err(e) = mesh.generate_tangents() {
        warn!("slab tangents: {e}");
    }
    mesh
}

/// The slabs' material: `mossy_rock`'s color, normal and roughness maps, tiled.
pub fn slab_material(assets: &AssetServer) -> StandardMaterial {
    let repeat = |s: &mut bevy::image::ImageLoaderSettings| {
        s.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
            address_mode_u: bevy::image::ImageAddressMode::Repeat,
            address_mode_v: bevy::image::ImageAddressMode::Repeat,
            ..bevy::image::ImageSamplerDescriptor::linear()
        });
    };
    let linear = |path: &str| {
        assets
            .load_builder()
            .with_settings(move |s: &mut bevy::image::ImageLoaderSettings| {
                repeat(s);
                s.is_srgb = false;
            })
            .load::<Image>(path.to_string())
    };
    let dir = "vendor/textures/mossy_rock";
    StandardMaterial {
        base_color_texture: Some(
            assets
                .load_builder()
                .with_settings(repeat)
                .load::<Image>(format!("{dir}/mossy_rock_diff_2k.jpg")),
        ),
        normal_map_texture: Some(linear(&format!("{dir}/mossy_rock_nor_gl_2k.jpg"))),
        // A grayscale roughness map also feeds metallic (blue), so metallic is zeroed.
        metallic_roughness_texture: Some(linear(&format!("{dir}/mossy_rock_rough_2k.jpg"))),
        metallic: 0.0,
        perceptual_roughness: 1.0,
        reflectance: 0.35,
        ..default()
    }
}

/// Where a stone of `radius` at `c` sits: the ground's plane under it, fitted to eight points
/// round its rim and its center, as the plane's height at the center, its normal, and how far
/// the ground strays from it.
pub struct Seat {
    pub height: f32,
    pub normal: Vec3,
    pub stray: f32,
}

pub fn seat(ground: impl Fn(f32, f32) -> f32, c: Vec2, radius: f32) -> Seat {
    let height = ground(c.x, c.y);
    let ring: Vec<(Vec2, f32)> = (0..8)
        .map(|k| {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let d = Vec2::new(a.cos(), a.sin()) * radius;
            (d, ground(c.x + d.x, c.y + d.y) - height)
        })
        .collect();
    // Least squares for the slope: the eight directions are evenly spaced, so the sums decouple.
    let sxx: f32 = ring.iter().map(|(d, _)| d.x * d.x).sum();
    let gx = ring.iter().map(|(d, y)| d.x * y).sum::<f32>() / sxx;
    let gz = ring.iter().map(|(d, y)| d.y * y).sum::<f32>() / sxx;
    let stray = ring
        .iter()
        .map(|(d, y)| (y - (gx * d.x + gz * d.y)).abs())
        .fold(0.0, f32::max);
    Seat {
        height,
        normal: Vec3::new(-gx, 1.0, -gz).normalize(),
        stray,
    }
}
