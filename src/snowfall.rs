//! Falling snow in winter (`--season winter`).
//!
//! One mesh of `FLAKES` quads at the origin; `assets/shaders/snowfall.wesl` places every flake
//! from its hash and the time in a box that follows the eye, so the CPU only hands the shader the
//! eye, the clock and the wind each frame. It is our own and self-contained: the rain lane's
//! drops live elsewhere.
//!
//! The flakes ride the garden's one wind (`wind.rs`): they drift on the breeze, speed up and
//! swirl as a gust front sweeps through, and turn aside in its spilling air. The shader works
//! out each flake's push in closed form over its own fall (see its notes), so the snow still
//! needs no buffer; `carry` below is the same sum on the CPU, for the tests.
//!
//! The flakes are the large, soft aggregates of a calm, near-freezing snowfall (botan-yuki, peony
//! snow), 1 to 3 cm across, falling at 0.4 to 1.2 m/s with a slow sway; the research note
//! (`docs/research/2026-12-16-seasons.md`) has the measurements.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    image::ImageSampler,
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat},
    shader::ShaderRef,
};

use crate::seasons::Season;

/// Flakes in the mesh.
const FLAKES: u32 = 14_000;
/// The box of falling snow round the eye, meters: wide and deep enough that the flakes thin
/// into the haze before its faces.
const SPAN: Vec3 = Vec3::new(26.0, 14.0, 26.0);
/// A flake's mean diameter (m) and mean fall speed (m/s).
const FLAKE_SIZE: f32 = 0.022;
const FALL: f32 = 0.85;
/// The share of the wind among the trees (`wind::SPEED`, at 2 to 4 m) that the flakes ride. Near
/// the ground of a sheltered garden the air moves at a few tenths of a meter a second, so the
/// mean drift is 0.4 m/s and a full gust adds about 1 m/s: the snow slants and swirls as a front
/// passes, then settles back to its drift.
const RIDE: f32 = 0.28;

pub type FlakeMaterial = ExtendedMaterial<StandardMaterial, FlakeExt>;

#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct FlakeUniform {
    /// xyz: the eye, w: seconds on the wind's clock.
    pub eye: Vec4,
    /// xz: the mean drift (m/s), y: fall speed (m/s), w: flakes in play.
    pub wind: Vec4,
    /// xyz: the box's size (m), w: a flake's diameter (m).
    pub span: Vec4,
    /// xz: the wind's direction, y: its mean speed (m/s), w: how far the air has carried the
    /// gust pattern (m).
    pub air: Vec4,
    /// x: meters between gust fronts, y: a full gust's gain, z: `RIDE`.
    pub field: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct FlakeExt {
    #[uniform(100)]
    pub flakes: FlakeUniform,
}

impl MaterialExtension for FlakeExt {
    fn vertex_shader() -> ShaderRef {
        "shaders/snowfall_fixes.wesl".into()
    }

    // Flakes cast no shadow and take no part in the depth prepass.
    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// The snowfall's mesh entity and material.
#[derive(Resource)]
struct Snowfall {
    entity: Entity,
    material: Handle<FlakeMaterial>,
}

pub struct SnowfallPlugin;

impl Plugin for SnowfallPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<FlakeMaterial>::default())
            .add_systems(Startup, spawn_snowfall)
            .add_systems(Update, fall);
    }
}

/// A soft round flake: an opaque core fading over its outer third, a little denser at its heart.
fn flake_image() -> Image {
    let n = 32usize;
    let mut px = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let x = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let y = (j as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let r = (x * x + y * y).sqrt();
            let a = (1.0 - crate::bed::smoothstep(0.35, 1.0, r)).powf(1.4);
            let k = (j * n + i) * 4;
            px[k] = 255;
            px[k + 1] = 255;
            px[k + 2] = 255;
            px[k + 3] = (a * 255.0) as u8;
        }
    }
    let mut img = Image::new(
        Extent3d {
            width: n as u32,
            height: n as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        px,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::linear();
    img
}

/// Four vertices per flake at the origin; the vertex shader places them.
fn flake_mesh() -> Mesh {
    let n = FLAKES as usize;
    let mut uvs = Vec::with_capacity(n * 4);
    let mut indices = Vec::with_capacity(n * 6);
    for p in 0..FLAKES {
        uvs.extend_from_slice(&[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]]);
        let b = p * 4;
        indices.extend_from_slice(&[b, b + 2, b + 1, b + 1, b + 2, b + 3]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; n * 4])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; n * 4])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    // The shader writes the fade into the vertex color's alpha.
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; n * 4])
    .with_inserted_indices(Indices::U32(indices))
}

fn spawn_snowfall(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<FlakeMaterial>>,
) {
    let material = materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::linear_rgb(0.9, 0.92, 0.95),
            base_color_texture: Some(images.add(flake_image())),
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            cull_mode: None,
            perceptual_roughness: 0.9,
            reflectance: 0.2,
            // A flake is a loose tangle of ice: light comes through it from behind.
            diffuse_transmission: 0.6,
            ..default()
        },
        extension: FlakeExt {
            flakes: FlakeUniform::default(),
        },
    });
    let entity = commands
        .spawn((
            Mesh3d(meshes.add(flake_mesh())),
            MeshMaterial3d(material.clone()),
            Transform::IDENTITY,
            Visibility::Hidden,
            NoFrustumCulling,
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
            Name::new("snowfall"),
        ))
        .id();
    commands.insert_resource(Snowfall { entity, material });
}

/// Shows the snowfall in winter and hands its shader the eye, the clock and the wind.
fn fall(
    wind: Res<crate::wind::Wind>,
    settings: Res<crate::panel::Settings>,
    snow: Option<Res<Snowfall>>,
    eye: Query<&GlobalTransform, With<crate::MainCamera>>,
    mut visibility: Query<&mut Visibility>,
    mut materials: ResMut<Assets<FlakeMaterial>>,
) {
    let Some(snow) = snow else { return };
    let on = settings.season == Season::Winter;
    if let Ok(mut v) = visibility.get_mut(snow.entity) {
        let want = if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *v != want {
            *v = want;
        }
    }
    if !on {
        return;
    }
    let Some(eye) = eye.iter().next() else { return };
    let Some(mut m) = materials.get_mut(&snow.material) else {
        return;
    };
    // The flakes run on the wind's clock, so a scripted shot steps both alike. It wraps hourly;
    // at the wrap every flake jumps once.
    let t = wind.time();
    let drift = mean_drift();
    m.extension.flakes = FlakeUniform {
        eye: eye.translation().extend(t),
        wind: Vec4::new(drift.x, FALL, drift.y, FLAKES as f32),
        span: SPAN.extend(FLAKE_SIZE),
        air: Vec4::new(
            crate::wind::DIRECTION.x,
            crate::wind::SPEED,
            crate::wind::DIRECTION.y,
            wind.drift(),
        ),
        field: Vec4::new(
            crate::wind::FRONT_SPACING,
            crate::wind::GUST_GAIN,
            RIDE,
            0.0,
        ),
    };
}

/// The flakes' drift on the mean breeze (0.6 of the mean speed, `wind::breeze`), m/s.
fn mean_drift() -> Vec2 {
    crate::wind::DIRECTION * (RIDE * crate::wind::SPEED * 0.6)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wind::{DIRECTION, FRONT_SPACING, GUST_GAIN, SPEED};

    // The shader's closed form (`snowfall_fixes.wesl`, `carry`), step for step.
    fn pcg(v: u32) -> u32 {
        let state = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
        (word >> 22) ^ word
    }

    fn unit(h: u32) -> f32 {
        (h & 0x00FF_FFFF) as f32 / 16_777_216.0
    }

    fn erf(x: f32) -> f32 {
        let (x2, a) = (x * x, 0.147);
        x.signum() * (1.0 - (-x2 * (1.273_239_5 + a * x2) / (1.0 + a * x2)).exp()).sqrt()
    }

    fn area(x: f32, tail: f32) -> f32 {
        if x > 0.0 {
            tail + 3.5 * 0.886_226_9 * erf(x / 3.5)
        } else {
            tail * (x / tail).exp()
        }
    }

    fn carry(p: Vec2, drift: f32, age: f32, own: f32) -> Vec2 {
        let across = Vec2::new(-DIRECTION.y, DIRECTION.x);
        let w = (SPEED - own).max(0.3 * SPEED);
        let (u, q) = (p.dot(DIRECTION) - drift, p.dot(across));
        let reach = w * age;
        let tau = std::f32::consts::TAU;
        let (a1, a2, b2) = (tau / 240.0, tau / 64.0, q * 0.09);
        let swell = 0.25 * ((a1 * u + 0.7).cos() - (a1 * (u + reach) + 0.7).cos()) / (a1 * w)
            + 0.15 * ((a2 * u + b2).cos() - (a2 * (u + reach) + b2).cos()) / (a2 * w);
        let k_lo = ((u - 28.0) / FRONT_SPACING).floor() as i32;
        let k_hi = (((u + reach + 86.0) / FRONT_SPACING).floor() as i32).min(k_lo + 14);
        let (mut gusted, mut spilled) = (0.0, 0.0);
        for k in k_lo..=k_hi {
            let n = k.rem_euclid(540) as u32;
            let h = pcg(n.wrapping_mul(4).wrapping_add(0x51ED));
            let r = |j: u32| unit(pcg(h.wrapping_add(j)));
            let spell = 0.75 + 0.25 * (n as f32 * tau / 20.0 + 1.0).sin();
            let strength = ((r(0) - 0.15) / 0.85).max(1e-6).sqrt() * spell;
            let center = (k as f32 + 0.25 + 0.5 * r(1)) * FRONT_SPACING;
            let middle = 2.0 + (r(2) - 0.5) * 36.0;
            let half = 12.0 + 14.0 * r(3);
            let tail = 6.0 + 9.0 * r(4);
            let dq = (q - middle) / half;
            let side = (-dq * dq).exp();
            let x = u - center + 3.0 * side;
            let met = strength * side * (area(x + reach, tail) - area(x, tail)) / w;
            gusted += met;
            spilled += 0.25 * dq * met;
        }
        RIDE * SPEED * (DIRECTION * (swell + GUST_GAIN * gusted) + across * spilled)
    }

    /// The closed form matches the wind integrated step by step along a flake's path. The wind
    /// adds overlapping fronts as 1 - (1 - a)(1 - b) and the closed form sums them, so it runs
    /// a little ahead in the strongest spells; within 8% of the push over a whole fall.
    #[test]
    fn the_closed_form_matches_the_wind() {
        let own = mean_drift().length();
        let mut worst = 0.0f32;
        for (n, t) in [40.0f32, 333.0, 900.0, 1820.0, 2900.0]
            .into_iter()
            .enumerate()
        {
            let p = Vec2::new(3.0 + n as f32 * 4.0, 10.0 - n as f32 * 2.0);
            let age = 16.0;
            let drift = crate::wind::drift_at(t);
            let steps = 4000;
            let dt = age / steps as f32;
            let mut sum = Vec2::ZERO;
            for i in 0..steps {
                let s = (i as f32 + 0.5) * dt;
                let at = p - DIRECTION * own * s;
                let v = crate::wind::velocity(at, drift - SPEED * s);
                sum += (Vec2::new(v.x, v.z) * RIDE - mean_drift()) * dt;
            }
            let closed = carry(p, drift, age, own);
            let err = (closed - sum).length() / sum.length().max(1.0);
            worst = worst.max(err);
        }
        assert!(worst < 0.08, "{worst}");
    }

    /// A flake's push grows at the wind's velocity where it is now: its speed is the air's.
    #[test]
    fn a_flake_moves_with_the_air() {
        let own = mean_drift().length();
        let (t, dt) = (1500.0f32, 0.05f32);
        let p = Vec2::new(8.0, 6.0);
        let before = carry(p, crate::wind::drift_at(t), 10.0, own);
        let p2 = p + DIRECTION * own * dt;
        let after = carry(p2, crate::wind::drift_at(t + dt), 10.0 + dt, own);
        let v = crate::wind::velocity(p, crate::wind::drift_at(t));
        let want = Vec2::new(v.x, v.z) * RIDE - mean_drift();
        let got = (after - before) / dt;
        assert!((got - want).length() < 0.1, "{got} {want}");
    }
}
