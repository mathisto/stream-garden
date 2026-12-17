//! Distant mountains: four rings of forested ridges around the scene, each hazier than the one in
//! front, with their feet lost in valley mist, the way far hills layer in spring haze.
//!
//! The rings stand for hills a few kilometers off, set closer and smaller. They are lit like the
//! rest of the scene, a canopy of tree crowns drawn by `assets/shaders/ridge.wesl`, and then veiled
//! by aerial perspective as the eye would see them at their real distance: the shader mixes the
//! lit color toward the haze by each vertex's share of haze (its alpha), set per ring, from about
//! half on the nearest to nearly all on the farthest. They skip the distance fog, which is tuned
//! for the garden's tens of meters.

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

use crate::bed::ValueNoise;

/// (radius m, base height m, ridge amplitude m, share of haze, noise seed), far to near. The
/// share follows Koschmieder's law for spring haze of about 10 km visibility (extinction 0.39 per
/// km) at the distances the rings stand for, about 4.4, 2.9, 1.9 and 1.2 km: 1 - exp(-0.39 d).
const RINGS: [(f32, f32, f32, f32, u32); 4] = [
    (380.0, 22.0, 34.0, 0.82, 5),
    (280.0, 14.0, 24.0, 0.68, 6),
    (205.0, 8.0, 15.0, 0.52, 7),
    (150.0, 3.0, 9.0, 0.38, 8),
];
/// The haze: the sky's color just above the horizon, as camera 4 shows it (sRGB 177, 216, 237),
/// a little whiter, as the sky is at the horizon itself.
const MIST: [u8; 3] = [186, 210, 222];
/// The forest's albedo under the crowns' own variation, linear: mixed evergreen and fresh
/// broadleaf canopy in spring.
const FOREST: Vec3 = Vec3::new(0.05, 0.08, 0.035);
const SEGMENTS: usize = 1440;
/// Rows from the mist below the horizon up to the crest, as fractions of the crest's height.
const ROWS: [f32; 9] = [-1.0, 0.08, 0.2, 0.35, 0.5, 0.65, 0.8, 0.92, 1.0];
/// A five-story pagoda on the second ring's crest, a temple's borrowed scenery (shakkei): the
/// direction from the scene's center, its height in meters, and its weathered wood's albedo.
const PAGODA_DIR: Vec2 = Vec2::new(-0.99, -0.13);
const PAGODA_HEIGHT: f32 = 16.0;
const PAGODA_ALBEDO: Vec3 = Vec3::new(0.06, 0.045, 0.035);

pub type RidgeMaterial = ExtendedMaterial<StandardMaterial, RidgeExt>;

/// The ridges' shader: the canopy, lit, then hazed.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct RidgeExt {
    /// rgb: the haze's color in linear light, as the screen shows it before tonemapping.
    #[uniform(100)]
    pub haze: Vec4,
    /// The season (`seasons.rs`): koyo crowns in autumn, bare ones and a dusting of snow in winter.
    #[uniform(101)]
    pub season: crate::seasons::SeasonUniform,
}

impl MaterialExtension for RidgeExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/ridge_seasons.wesl".into()
    }
}

/// The ridges' shared material, so the Dusk slider can tint their haze (`tint_for_dusk`).
#[derive(Resource)]
pub struct Ridges(Handle<RidgeMaterial>);

/// The haze darkens toward a dusky violet as the evening goes; the forest under it is lit by the
/// sinking sun on its own. Under a rain overcast it grays toward the deck (`overcast`, 0 to 1).
pub fn tint_for_dusk(
    dusk: f32,
    night: f32,
    overcast: f32,
    ridges: &Ridges,
    materials: &mut Assets<RidgeMaterial>,
) {
    if let Some(mut m) = materials.get_mut(&ridges.0) {
        // Through the night the far ridges dim to moonlit slate with the haze in front of them.
        let c = linear(MIST)
            * Vec3::ONE
                .lerp(Vec3::new(0.42, 0.36, 0.44), dusk)
                .lerp(Vec3::new(0.075, 0.09, 0.14), crate::bed::smoothstep(0.0, 0.6, night));
        m.extension.haze = under_overcast(c, overcast).extend(1.0);
    }
}

/// A haze color (linear) under a rain overcast. The clouds' shader grays the sky's light on the
/// deck to a fifth of its color and dims it to about 0.45 * 1.3 (`RAIN_GLOOM`, `RAIN_HAZE` in
/// `clouds_v2.wesl`); the haze in front of the hills takes the same light, or they glowed pale
/// blue under a slate sky.
pub fn under_overcast(c: Vec3, overcast: f32) -> Vec3 {
    let gray = Vec3::splat(c.dot(Vec3::new(0.2126, 0.7152, 0.0722)));
    c.lerp(c.lerp(gray, 0.8) * OVERCAST_HAZE, overcast)
}

/// How bright the haze is under a full overcast, against the clear sky's.
const OVERCAST_HAZE: f32 = 0.58;

fn linear(c: [u8; 3]) -> Vec3 {
    let l = Color::srgb_u8(c[0], c[1], c[2]).to_linear();
    Vec3::new(l.red, l.green, l.blue)
}

pub fn spawn_backdrop(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RidgeMaterial>>,
    river: Res<crate::River>,
) {
    let bed = &river.bed;
    let center = Vec2::new(bed.length() * 0.5, bed.width() * 0.5);
    let material = materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.9,
            reflectance: 0.3,
            fog_enabled: false,
            double_sided: true,
            cull_mode: None,
            ..default()
        },
        extension: RidgeExt {
            haze: linear(MIST).extend(1.0),
            season: default(),
        },
    });
    commands.insert_resource(Ridges(material.clone()));
    for (radius, base, amp, haze, seed) in RINGS {
        let noise = ValueNoise::new(seed);
        let crest_at = |dir: Vec2| {
            // Sampling the noise on a circle makes the ring seamless.
            let p = dir * 3.0 + Vec2::splat(seed as f32 * 11.0);
            let n = noise.fbm(p.x, p.y, 5) * 0.5 + 0.5;
            // Sharpen the crests a little: peaks, not rolling dunes.
            base + amp * n.powf(1.6)
        };
        // Spurs and gullies running down the slopes, so its faces turn toward and away from
        // the sun.
        let gully_at = |dir: Vec2| {
            let p = dir * 40.0 + Vec2::splat(seed as f32 * 5.0);
            noise.fbm(p.x, p.y, 3)
        };
        let r = ROWS.len();
        let mut positions = Vec::with_capacity((SEGMENTS + 1) * r);
        let mut colors = Vec::with_capacity(positions.capacity());
        for s in 0..=SEGMENTS {
            let a = s as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            let dir = Vec2::new(a.cos(), a.sin());
            let crest = crest_at(dir);
            let gully = gully_at(dir);
            for f in ROWS {
                let y = if f < 0.0 { -40.0 } else { crest * f };
                // The slope leans toward the scene and rounds over at the crest; the spurs
                // stand out from it, most at mid-height.
                let inset = if f < 0.0 {
                    0.0
                } else {
                    amp * 0.6 * (f + f * f * f) + amp * 0.5 * gully * f * (1.0 - f) * 4.0
                };
                let xz = center + dir * (radius - inset);
                positions.push([xz.x, y, xz.y]);
                // The feet are all mist; the haze thins to the ring's share up the slope.
                let share = crate::bed::smoothstep(-0.2, 0.6, f);
                let h = 1.0 + (haze - 1.0) * share;
                colors.push([FOREST.x, FOREST.y, FOREST.z, h]);
            }
        }
        let mut indices = Vec::with_capacity(SEGMENTS * (r - 1) * 6);
        for s in 0..SEGMENTS as u32 {
            for k in 0..r as u32 - 1 {
                let a = s * r as u32 + k;
                let b = a + r as u32;
                indices.extend_from_slice(&[a, a + 1, b, b, a + 1, b + 1]);
            }
        }
        let normals = ridge_normals(&positions, center, r);
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices));
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            NotShadowCaster,
            NotShadowReceiver,
            Name::new("distant ridge"),
        ));
        if seed == RINGS[1].4 {
            // The pagoda stands on this ring's crest, its foot sunk a little into the ridge.
            let dir = PAGODA_DIR.normalize();
            let at = center + dir * (radius - amp * 0.6 * 2.0);
            let foot = crest_at(dir) - 1.5;
            commands.spawn((
                Mesh3d(meshes.add(pagoda(PAGODA_HEIGHT, PAGODA_ALBEDO, haze))),
                MeshMaterial3d(material.clone()),
                Transform::from_xyz(at.x, foot, at.y).with_rotation(Quat::from_rotation_y(0.3)),
                NotShadowCaster,
                NotShadowReceiver,
                Name::new("distant pagoda"),
            ));
        }
    }
}

/// Smooth normals for a ring laid out `rows` vertices per segment, facing the scene's center.
fn ridge_normals(positions: &[[f32; 3]], center: Vec2, rows: usize) -> Vec<[f32; 3]> {
    let segs = positions.len() / rows;
    let at = |s: usize, k: usize| Vec3::from_array(positions[s * rows + k]);
    let mut out = Vec::with_capacity(positions.len());
    for s in 0..segs {
        // The ring closes on itself: its last segment repeats its first.
        let prev = if s == 0 { segs - 2 } else { s - 1 };
        let next = if s + 1 == segs { 1 } else { s + 1 };
        for k in 0..rows {
            let along = at(next, k) - at(prev, k);
            let up = at(s, (k + 1).min(rows - 1)) - at(s, k.saturating_sub(1));
            let mut n = along.cross(up).normalize_or(Vec3::Y);
            let toward = (center - at(s, k).xz()).normalize_or(Vec2::X);
            if n.xz().dot(toward) < 0.0 {
                n = -n;
            }
            out.push(n.to_array());
        }
    }
    out
}

/// A five-story pagoda, `height` tall, of one `albedo` under the ring's share of `haze`: five
/// stories, each narrower than the one below under a broad, shallow roof whose eaves flare out,
/// and the tall finial (sorin) with its rings on top. Seen from 280 m, only the outline matters,
/// so it is lit from above alone.
fn pagoda(height: f32, albedo: Vec3, haze: f32) -> Mesh {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    // A square frustum from half-width `w0` at `y0` to `w1` at `y1`, sides and top.
    let mut frustum = |w0: f32, y0: f32, w1: f32, y1: f32| {
        let i = positions.len() as u32;
        for (w, y) in [(w0, y0), (w1, y1)] {
            for (x, z) in [(-w, -w), (w, -w), (w, w), (-w, w)] {
                positions.push([x, y, z]);
            }
        }
        for k in 0..4 {
            let (a, b) = (i + k, i + (k + 1) % 4);
            indices.extend_from_slice(&[a, b, b + 4, a, b + 4, a + 4]);
        }
        indices.extend_from_slice(&[i + 4, i + 5, i + 6, i + 4, i + 6, i + 7]);
    };
    let unit = height / 26.0;
    let mut y = 0.0;
    // A stone plinth.
    frustum(3.4 * unit, y, 3.2 * unit, y + 1.0 * unit);
    y += 1.0 * unit;
    for story in 0..5 {
        let w = (2.6 - 0.28 * story as f32) * unit;
        let body = if story == 0 { 2.6 } else { 1.9 } * unit;
        frustum(w, y, w * 0.97, y + body);
        y += body;
        // The roof: eaves flaring well out, a thin edge, then a shallow slope up to the next story.
        let eave = w * 1.75;
        frustum(eave, y, eave * 1.02, y + 0.25 * unit);
        frustum(eave * 1.02, y + 0.25 * unit, w * 0.85, y + 1.05 * unit);
        y += 1.05 * unit;
    }
    // The finial: a slim mast with nine rings.
    let mast = 0.18 * unit;
    let top = y + 5.5 * unit;
    frustum(mast, y, mast, top);
    for ring in 0..9 {
        let ry = y + (0.6 + ring as f32 * 0.42) * unit;
        frustum(0.45 * unit, ry, 0.45 * unit, ry + 0.16 * unit);
    }
    let colors = vec![[albedo.x, albedo.y, albedo.z, haze]; positions.len()];
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}
