//! Light under the water, and the rain's wetness: caustics on the riverbed, the river's stones,
//! the koi pond's silt and its rim stones, and the darkening and gloss rain leaves on the ground
//! and the stones. The shading is `assets/shaders/water_light.wesl`, which the ground, rock and
//! silt shaders import.
//!
//! Everything that changes from frame to frame (the ripple settings, the pond's live rings, the
//! wetness) goes into one small storage buffer that every one of those materials binds. Writing
//! the buffer each frame updates it in place on the GPU, so the materials themselves never change
//! and their bind groups are never rebuilt.

use bevy::{
    asset::RenderAssetUsages,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{render_resource::AsBindGroup, storage::ShaderBuffer},
    shader::ShaderRef,
};

use crate::gpu::GpuWater;
use crate::panel::Settings;
use crate::reflect::PondMaterial;
use crate::ripple::{LiveRipples, MAX_RINGS, WAVES};

/// Vec4s in the shared block: three of parameters, the ring sources, the wave table, the count.
const BLOCK: usize = 3 + MAX_RINGS + WAVES + 1;
/// Seconds for the garden to wet through once rain starts, and to dry once it stops (the ground
/// drains and dries more slowly than it wets).
const WET_SECONDS: f32 = 25.0;
const DRY_SECONDS: f32 = 120.0;
/// How much brighter the caustics draw than the first-order area ratio gives. The ripple map is
/// sampled a mip or two down under the water (to keep the net from shimmering), which smooths away
/// the sharpest curvature, and it lacks the capillary ripples that focus most of a real stream's
/// light. At 2.5 the net glittered cyan in the shallows beside camera 3's rock; 1.75 keeps it
/// readable as a net of sunlight on the bed. `RILL_CAUSTICS` scales it.
const CAUSTIC_GAIN: f32 = 1.75;

/// The block every water-lit material binds, and the ripple map's curvature.
#[derive(Resource, Clone)]
pub struct WaterLight {
    pub state: Handle<ShaderBuffer>,
    pub curvature: Handle<Image>,
    /// The curvature map's full scale, per texel.
    scale: f32,
    /// The caustics' strength: `CAUSTIC_GAIN` times `RILL_CAUSTICS` (1 unless set; 0 turns them off
    /// to compare).
    gain: f32,
}

/// How wet the garden is (0 dry, 1 soaked). It follows the Rain setting, lagging it.
#[derive(Resource, Default, Clone, Copy)]
pub struct Wetness(pub f32);

/// The koi pond's silt, which `pond.rs` marks and `silt_caustics` moves onto [`SiltMaterial`].
#[derive(Component)]
pub struct PondSilt;

pub type SiltMaterial = ExtendedMaterial<StandardMaterial, SiltExt>;

/// The silt's caustics (`assets/shaders/silt_water.wesl`).
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct SiltExt {
    #[storage(110, read_only)]
    pub light: Handle<ShaderBuffer>,
    #[texture(111)]
    #[sampler(112)]
    pub curvature: Handle<Image>,
    #[texture(113, sample_type = "float", filterable = false)]
    pub level: Handle<Image>,
    #[texture(114)]
    #[sampler(115)]
    pub stream: Handle<Image>,
}

impl MaterialExtension for SiltExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/silt_water.wesl".into()
    }
}

pub struct CausticsPlugin;

impl Plugin for CausticsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<SiltMaterial>::default())
            .init_resource::<Wetness>()
            .add_systems(Startup, init)
            .add_systems(Update, silt_caustics)
            .add_systems(Last, feed);
    }
}

fn init(
    mut commands: Commands,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut images: ResMut<Assets<Image>>,
    settings: Res<Settings>,
) {
    let (image, scale) = crate::render::ripple_curvature_image();
    let mut buffer = ShaderBuffer::new(vec![[0.0f32; 4]; BLOCK], RenderAssetUsages::default());
    buffer.label = "water light".into();
    commands.insert_resource(WaterLight {
        state: buffers.add(buffer),
        curvature: images.add(image),
        scale,
        gain: CAUSTIC_GAIN * crate::render::env_gain("RILL_CAUSTICS"),
    });
    // A run that starts in the rain starts wet.
    commands.insert_resource(Wetness(crate::rain::falling(&settings)));
}

/// Moves the pond's silt onto its caustic material once the solver's textures exist.
fn silt_caustics(
    mut commands: Commands,
    gpu: Option<Res<GpuWater>>,
    light: Option<Res<WaterLight>>,
    std_mats: Res<Assets<StandardMaterial>>,
    mut silt_mats: ResMut<Assets<SiltMaterial>>,
    found: Query<(Entity, &MeshMaterial3d<StandardMaterial>), With<PondSilt>>,
) {
    let (Some(gpu), Some(light)) = (gpu, light) else {
        return;
    };
    for (e, mat) in &found {
        let Some(base) = std_mats.get(&mat.0) else {
            continue;
        };
        let silt = silt_mats.add(ExtendedMaterial {
            base: base.clone(),
            extension: SiltExt {
                light: light.state.clone(),
                curvature: light.curvature.clone(),
                level: gpu.surface.clone(),
                stream: gpu.flow.clone(),
            },
        });
        commands
            .entity(e)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(silt));
    }
}

/// The block's contents for this frame.
fn block(
    s: &Settings,
    wet: f32,
    scale: f32,
    gain: f32,
    pond_level: f32,
    breeze: f32,
    ripples: &crate::ripple::PondRipples,
) -> Vec<[f32; 4]> {
    let mut out = Vec::with_capacity(BLOCK);
    out.push([
        1.0 / s.ripple_size,
        s.ripple_strength,
        s.ripple_cycle,
        s.calm_ripples,
    ]);
    out.push([pond_level, wet, scale, s.foam_brightness]);
    out.push([
        crate::bed::NX as f32 * crate::bed::DX,
        crate::bed::NZ as f32 * crate::bed::DX,
        gain,
        breeze,
    ]);
    out.extend(ripples.events.iter().map(|e| e.to_array()));
    out.extend(ripples.waves.iter().map(|w| w.to_array()));
    out.push([ripples.counts.x as f32, 0.0, 0.0, 0.0]);
    out
}

/// Writes this frame's block, when it changed: the ripple settings, the pond's rings (the same
/// ones `ripple.rs` gave the pond's water this frame) and how wet the rain has made the garden.
#[allow(clippy::too_many_arguments)]
fn feed(
    time: Res<Time>,
    cli: Res<crate::Cli>,
    settings: Res<Settings>,
    light: Option<Res<WaterLight>>,
    live: Res<LiveRipples>,
    frame: Option<Res<crate::pond::PondFrame>>,
    ponds: Res<Assets<PondMaterial>>,
    mut wetness: ResMut<Wetness>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut last: Local<Vec<[f32; 4]>>,
) {
    let Some(light) = light else {
        return;
    };
    // A scripted shot holds the wetness at the setting, so `--rain` shows its own look.
    let target = crate::rain::falling(&settings);
    if cli.scripted() {
        wetness.0 = target;
    } else {
        let dt = time.delta_secs().min(0.1);
        let rate = if target > wetness.0 {
            WET_SECONDS
        } else {
            DRY_SECONDS
        };
        let step = dt / rate;
        wetness.0 += (target - wetness.0).clamp(-step, step);
    }
    let pond_level = frame.as_ref().map_or(-1e4, |f| f.water);
    let breeze = ponds
        .iter()
        .next()
        .map_or(0.0, |(_, m)| m.extension.optics.misc.z);
    let data = block(
        &settings,
        wetness.0,
        light.scale,
        light.gain,
        pond_level,
        breeze,
        &live.0,
    );
    if *last == data {
        return;
    }
    if let Some(mut buffer) = buffers.get_mut(&light.state) {
        buffer.clear();
        buffer.extend(data.iter().copied());
    }
    *last = data;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The block is exactly the size the shader's struct declares.
    #[test]
    fn block_matches_the_shader() {
        let data = block(
            &Settings::default(),
            0.0,
            1.0,
            1.0,
            0.0,
            0.0,
            &crate::ripple::PondRipples::default(),
        );
        assert_eq!(data.len(), BLOCK);
        assert_eq!(BLOCK, 3 + 48 + 6 + 1);
    }
}
