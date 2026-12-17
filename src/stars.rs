//! The stars: the night sky's few hundred brightest, which come out as the twilight goes and
//! twinkle, more near the horizon.
//!
//! A full moon brightens the sky enough to drown all but the stars to about magnitude 4, a few
//! hundred above the horizon, so that is what we draw: a generated sky with the real sky's
//! counts by magnitude (about 15 stars brighter than magnitude 1, 50 than 2, 170 than 3, 500
//! than 4, over the whole sphere), thicker toward a Milky Way band, with the color spread of real
//! stars from blue-white to orange. We have no star catalog with clear terms on this machine,
//! and a made-up sky reads as a sky as long as the counts and colors are right; nobody in the
//! garden is looking for Orion.
//!
//! Each star is a small quad with a soft dot on a dome kept centered on the camera, beyond the
//! farthest ridges (380 m) and the moon (500 m) and inside the far plane (1000 m), so the hills
//! hide the low stars and the clouds pass in front. The material is unlit and additive, so a
//! star's brightness is in display units: the brightest bloom a little, and the faintest sink
//! under the moonlit sky the way faint stars do. Starlight crosses more air near the horizon,
//! which dims it (about a quarter of a magnitude per air mass) and makes it twinkle harder.

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::bed::{Rng, smoothstep};

/// How many stars over the whole sphere, and the faintest magnitude drawn.
const COUNT: usize = 900;
const FAINTEST: f32 = 4.6;
/// The dome's radius, m, and each star's apparent size, degrees.
const DOME: f32 = 800.0;
const SIZE_DEG: f32 = 0.085;
/// A magnitude 0 star's brightness in display units.
const ZERO_MAG: f32 = 2.6;
/// Extinction per air mass, magnitudes.
const EXTINCTION: f32 = 0.25;

#[derive(Component)]
pub struct Stars;

/// The stars' base colors (with brightness) and twinkle rates, for `twinkle`.
#[derive(Resource)]
pub struct StarField {
    material: Handle<StandardMaterial>,
    mesh: Handle<Mesh>,
    base: Vec<Vec4>,
    /// Per star: twinkle rate (Hz), phase, and strength (stronger low in the sky).
    shimmer: Vec<Vec3>,
}

/// How many stars over the whole sky are brighter than magnitude `m`: a fit to the real sky's
/// counts (Allen's Astrophysical Quantities), 15 at magnitude 1 rising about 3.3 times a
/// magnitude.
fn brighter_than(m: f32) -> f32 {
    15.0 * 10f32.powf(0.52 * (m - 1.0))
}

/// A star's color from its B-V index: blue-white hot stars to orange cool ones.
fn star_color(bv: f32) -> Vec3 {
    let blue = Vec3::new(0.72, 0.82, 1.0);
    let white = Vec3::new(1.0, 0.98, 0.95);
    let orange = Vec3::new(1.0, 0.78, 0.52);
    if bv < 0.4 {
        blue.lerp(white, smoothstep(-0.2, 0.4, bv))
    } else {
        white.lerp(orange, smoothstep(0.4, 1.6, bv))
    }
}

/// A soft dot: the star's core and a faint halo, which bloom spreads further.
fn dot() -> Image {
    const N: usize = 32;
    let mut data = Vec::with_capacity(N * N * 4);
    for j in 0..N {
        for i in 0..N {
            let p = (Vec2::new(i as f32, j as f32) + 0.5) / N as f32 * 2.0 - Vec2::ONE;
            let r2 = p.length_squared();
            let v = (-r2 * 9.0).exp() + 0.08 * (-r2 * 2.5).exp();
            let b = (v.min(1.0) * 255.0) as u8;
            data.extend_from_slice(&[b, b, b, 255]);
        }
    }
    Image::new(
        Extent3d {
            width: N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// The sky's stars as (direction, magnitude, B-V), above the horizon only.
fn sky(seed: u64) -> Vec<(Vec3, f32, f32)> {
    let mut rng = Rng::new(seed);
    let total = brighter_than(FAINTEST);
    // The Milky Way's plane, tilted across the sky.
    let galactic = Vec3::new(0.35, 0.55, -0.76).normalize();
    let mut stars = Vec::new();
    let mut tries = 0;
    while stars.len() < COUNT && tries < COUNT * 20 {
        tries += 1;
        // Magnitude by inverting the cumulative count.
        let m = 1.0 + (rng.range(1.0 / total, 1.0) * total / 15.0).log10() / 0.52;
        let z = rng.range(-1.0, 1.0);
        let a = rng.range(0.0, std::f32::consts::TAU);
        let s = (1.0 - z * z).sqrt();
        let dir = Vec3::new(s * a.cos(), z, s * a.sin());
        // Faint stars crowd toward the galactic plane; bright ones barely do.
        let b = dir.dot(galactic).abs();
        let crowd = 1.0 + 1.6 * smoothstep(2.0, 4.5, m) * (-b * b * 18.0).exp();
        if rng.range(0.0, 2.6) > crowd {
            continue;
        }
        if dir.y < -0.02 {
            continue;
        }
        let bv = (rng.range(-0.2, 1.0) + rng.range(-0.1, 0.7)).clamp(-0.25, 1.8);
        stars.push((dir, m, bv));
    }
    stars
}

pub fn spawn_stars(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
) {
    let stars = sky(1611);
    let half = DOME * (SIZE_DEG.to_radians() * 0.5).tan();
    let mut positions = Vec::with_capacity(stars.len() * 4);
    let mut uvs = Vec::with_capacity(stars.len() * 4);
    let mut normals = Vec::with_capacity(stars.len() * 4);
    let mut indices = Vec::with_capacity(stars.len() * 6);
    let mut base = Vec::with_capacity(stars.len());
    let mut shimmer = Vec::with_capacity(stars.len());
    let mut rng = Rng::new(77);
    for (n, (dir, m, bv)) in stars.iter().enumerate() {
        let alt = dir.y.max(0.02);
        let airmass = (1.0 / alt).min(30.0);
        let shown = m + EXTINCTION * (airmass - 1.0);
        let flux = ZERO_MAG * 10f32.powf(-0.4 * shown);
        // Bright stars look a little larger: bloom does most of it, this keeps them round.
        let size = half * (1.0 + 0.35 * smoothstep(3.0, -0.5, *m));
        let side = dir.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = side.cross(*dir);
        let c = *dir * DOME;
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let p = c + side * (u * 2.0 - 1.0) * size + up * (v * 2.0 - 1.0) * size;
            positions.push(p.to_array());
            uvs.push([u, v]);
            normals.push((-*dir).to_array());
        }
        let i = (n * 4) as u32;
        indices.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
        base.push(star_color(*bv).extend(flux));
        let rate = rng.range(2.0, 7.0);
        let strength = 0.12 + 0.45 * smoothstep(0.5, 0.05, alt);
        shimmer.push(Vec3::new(rate, rng.range(0.0, 100.0), strength));
    }
    let colors: Vec<[f32; 4]> = base
        .iter()
        .map(|c| [c.x * c.w, c.y * c.w, c.z * c.w, 1.0])
        .collect();
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices));
    let mesh = meshes.add(mesh);
    let material = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        base_color_texture: Some(images.add(dot())),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        double_sided: true,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        Name::new("stars"),
        Stars,
    ));
    commands.insert_resource(StarField {
        material,
        mesh,
        base,
        shimmer,
    });
}

/// Keeps the dome on the camera, brings the stars out as the twilight goes, and makes them
/// twinkle: each flickers at its own few hertz, the low ones most.
#[allow(clippy::too_many_arguments)]
pub fn twinkle(
    time: Res<Time>,
    settings: Res<crate::panel::Settings>,
    field: Option<Res<StarField>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera: Query<&GlobalTransform, With<crate::MainCamera>>,
    mut dome: Query<(&mut Transform, &mut Visibility), With<Stars>>,
    mut last_level: Local<f32>,
) {
    let Some(field) = field else { return };
    // The first stars show at the end of civil twilight; all of them once it is fully dark.
    let level = smoothstep(0.15, 0.6, settings.night);
    let Ok(cam) = camera.single() else { return };
    for (mut tf, mut vis) in &mut dome {
        tf.translation = cam.translation();
        let want = if level > 0.0 {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *vis != want {
            *vis = want;
        }
    }
    if level <= 0.0 {
        return;
    }
    if (*last_level - level).abs() > 1e-4 {
        *last_level = level;
        if let Some(mut m) = materials.get_mut(&field.material) {
            m.base_color = Color::linear_rgb(level, level, level);
        }
    }
    let t = time.elapsed_secs();
    if let Some(mut mesh) = meshes.get_mut(&field.mesh) {
        let colors: Vec<[f32; 4]> = field
            .base
            .iter()
            .zip(&field.shimmer)
            .flat_map(|(c, s)| {
                let w = (t * s.x + s.y).sin() * 0.6 + (t * s.x * 2.3 + s.y * 1.7).sin() * 0.4;
                let f = c.w * (1.0 + s.z * w).max(0.0);
                [[c.x * f, c.y * f, c.z * f, 1.0]; 4]
            })
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The generated sky holds the real sky's share of bright stars and none below the horizon.
    #[test]
    fn the_sky_has_real_counts() {
        let stars = sky(1611);
        assert!(stars.iter().all(|s| s.0.y >= -0.02));
        let bright = stars.iter().filter(|s| s.1 < 2.0).count();
        let faint = stars.iter().filter(|s| s.1 >= 4.0).count();
        // Half the sphere: about 24 stars brighter than magnitude 2, far more faint ones.
        assert!((8..60).contains(&bright), "{bright}");
        assert!(faint > bright * 4, "{faint} {bright}");
    }
}
