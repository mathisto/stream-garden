//! The river's motion vectors, for TAA (`aa.rs`).
//!
//! The river is transmissive, and Bevy's prepass skips transmissive meshes, so the water wrote no
//! motion vectors: TAA reprojected it with the still riverbed's, kept 98.5% of the history at a
//! pixel that had not moved, and the ripples carried down by the flow softened like a long
//! exposure. This module draws a second copy of the water grid that takes part in the prepass
//! only, and writes there the motion the ripples really have: the flow velocity the solver
//! reports, which is the speed `water_water.wesl` drifts its ripple maps at. TAA then follows the
//! pattern downstream, and since the pixel moves, it blends 10% of each new frame in, as it does
//! for anything in motion, in place of 1.5%.
//!
//! The copy changes nothing else: it writes no depth (the riverbed's stays, for the river's
//! refraction and reflection march, the ambient occlusion and the main pass), no normals, and its
//! main pass vertices fall outside the view, so it never draws a pixel. It sits in the alpha-mask
//! phase, which the prepass draws after every opaque mesh, so the bed beneath it cannot write its
//! own zero motion over the water's; what stands in front of the water still wins the depth test.
//! It shows only under TAA, and not under `--solari`, whose deferred prepass it does not serve.
//!
//! Following the flow still left the ripples soft: TAA blends at most 10% of each new frame into
//! a moving pixel, and the ripple maps cross-fade as they drift, so the history is always a little
//! behind. By default the copy therefore makes the water reactive (`REACTIVE`): it writes a motion
//! that points off the screen, and Bevy's TAA shows each new frame of the water whole. Everything
//! else in the frame keeps TAA's blend.
//!
//! A reactive river is also drawn steady (`WaterExt::steady` in `render.rs`): without the
//! camera's jitter and with the transmission blur's noise held still, since TAA averages neither
//! there. `RILL_RIVER_STEADY=0` draws it jittered again, to compare.
//!
//! `RILL_RIVER_REACTIVE=0` writes the flow's motion instead; `RILL_RIVER_MV=0` writes the bed's
//! motion again, to compare; `RILL_RIVER_MIN_PX` sets the least motion a water pixel reports, in
//! pixels (0.02 by default; see `MIN_PIXELS`).
//!
//! See `docs/research/2026-12-16-river-taa.md`, `docs/research/2026-12-16-aa-tuning.md` and
//! `docs/research/2026-12-16-margin.md`.

use bevy::{
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, ColorWrites, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::{ShaderDefVal, ShaderRef},
};

use crate::{
    aa::AntiAlias,
    gpu::GpuWater,
    panel::Settings,
    render::{WaterMaterial, env_gain},
    solari,
};

/// The least motion a wet pixel reports, in pixels. TAA counts a pixel that moved less than 0.01
/// of a pixel as still and raises its trust in the history toward 98.5%; still pools, where the
/// flow is near zero, would soften again as the ripple maps cross-fade. A fiftieth of a pixel
/// misplaces the history by nothing we can see, and keeps the blend at 10%, which is what a
/// reactive mask does in AMD's FSR 2.
const MIN_PIXELS: f32 = 0.02;

/// Whether the water is reactive under TAA: it then writes a motion that points off the screen,
/// Bevy's TAA drops the history there and shows each new frame whole (its own rule for history
/// that would come from off the screen), so the ripples keep the detail SMAA shows. With the
/// flow's motion instead, TAA blends 10% of each frame in, its most for anything that moves, and
/// camera 1's river keeps 16% of SMAA's sharpness, 28% after TAA's CAS 0.6. Reactive, it keeps
/// 83% before sharpening, at SMAA's flicker, and 158% after
/// (`docs/research/2026-12-16-aa-tuning.md`). What stands in front of the water keeps TAA's
/// blend, since TAA takes the motion of the nearest depth around each pixel.
/// `RILL_RIVER_REACTIVE=0|1` overrides it.
const REACTIVE: bool = true;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct RiverMotionMaterial {
    /// The solver's flow: rg velocity (m/s), a depth (m).
    #[texture(0, visibility(vertex, fragment))]
    #[sampler(1, visibility(vertex, fragment))]
    pub flow: Handle<Image>,
    /// The solver's surface height per cell, as the water's own vertex shader reads it.
    #[texture(2, sample_type = "float", filterable = false, visibility(vertex))]
    pub surface: Handle<Image>,
    /// x: grid length (m), y: grid width (m), z: least motion (pixels), w: share of the flow
    /// written (1 by default, 0 for the bed's motion).
    #[uniform(3, visibility(vertex, fragment))]
    pub params: Vec4,
    /// x: 1 when the water is reactive (see `REACTIVE`), else 0.
    #[uniform(4, visibility(fragment))]
    pub tune: Vec4,
}

impl Material for RiverMotionMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/water_motion_aatune.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/water_motion_aatune.wesl".into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        "shaders/water_motion_aatune.wesl".into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        "shaders/water_motion_aatune.wesl".into()
    }

    // Drawn after the opaque meshes in the prepass, and cut at the shoreline.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(0.5)
    }

    fn enable_shadows() -> bool {
        false
    }

    /// In the prepass the copy writes motion vectors only: no depth, no normals.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let prepass = descriptor
            .vertex
            .shader_defs
            .iter()
            .any(|d| matches!(d, ShaderDefVal::Bool(n, true) if n == "PREPASS_PIPELINE"));
        if !prepass {
            return Ok(());
        }
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_write_enabled = Some(false);
        }
        // Slot 0 is the normal prepass's target; the water's normal would mislead the ambient
        // occlusion of the bed, whose depth is the one that stays.
        if let Some(fragment) = descriptor.fragment.as_mut()
            && let Some(Some(normal)) = fragment.targets.get_mut(0)
        {
            normal.write_mask = ColorWrites::empty();
        }
        Ok(())
    }
}

pub struct RiverMotionPlugin;

impl Plugin for RiverMotionPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<RiverMotionMaterial>::default())
            .add_systems(Update, (spawn_copy, show_under_taa));
    }
}

/// Marks the copy of the water grid that writes the river's motion vectors.
#[derive(Component)]
struct RiverMotion;

/// Spawns the copy once the water exists, sharing its mesh and the solver's textures.
fn spawn_copy(
    mut commands: Commands,
    mut materials: ResMut<Assets<RiverMotionMaterial>>,
    gpu: Option<Res<GpuWater>>,
    water: Query<(&Mesh3d, &MeshMaterial3d<WaterMaterial>)>,
    water_mats: Res<Assets<WaterMaterial>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let (Some(gpu), Ok((mesh, mat))) = (gpu, water.single()) else {
        return;
    };
    let Some(m) = water_mats.get(&mat.0) else {
        return;
    };
    *done = true;
    let extent = m.extension.params.extent;
    let material = materials.add(RiverMotionMaterial {
        flow: gpu.flow.clone(),
        surface: gpu.surface.clone(),
        params: Vec4::new(
            extent.x,
            extent.y,
            std::env::var("RILL_RIVER_MIN_PX")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(MIN_PIXELS),
            env_gain("RILL_RIVER_MV"),
        ),
        tune: Vec4::ZERO,
    });
    commands.spawn((
        Mesh3d(mesh.0.clone()),
        MeshMaterial3d(material),
        NoFrustumCulling,
        NotShadowCaster,
        Visibility::Hidden,
        RiverMotion,
        Name::new("water motion"),
    ));
}

/// Shows the copy under TAA only, and sets its reactive switch: under SMAA nothing reads motion
/// vectors, and Solari's deferred prepass would take it for a surface. DLSS does read them, but
/// the flow's motion left DLAA's river no sharper (`docs/research/2026-12-16-aa-tuning.md`), so
/// it keeps the bed's and spares the extra draw. A reactive river is drawn steady as well.
fn show_under_taa(
    settings: Res<Settings>,
    mut materials: ResMut<Assets<RiverMotionMaterial>>,
    mut water_mats: ResMut<Assets<WaterMaterial>>,
    water: Query<&MeshMaterial3d<WaterMaterial>>,
    mut copy: Query<(&mut Visibility, &MeshMaterial3d<RiverMotionMaterial>), With<RiverMotion>>,
    mut reactive: Local<Option<bool>>,
    mut steady_env: Local<Option<bool>>,
) {
    let want = if settings.aa == AntiAlias::Taa && !solari::on() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let on = *reactive.get_or_insert_with(|| {
        std::env::var("RILL_RIVER_REACTIVE")
            .ok()
            .map_or(REACTIVE, |v| v.trim() == "1")
    }) && settings.aa == AntiAlias::Taa;
    let steady = on
        && want == Visibility::Inherited
        && *steady_env.get_or_insert_with(|| {
            std::env::var("RILL_RIVER_STEADY").map_or(true, |v| v.trim() != "0")
        });
    for mat in &water {
        if water_mats
            .get(&mat.0)
            .is_some_and(|m| m.extension.steady != steady)
            && let Some(mut m) = water_mats.get_mut(&mat.0)
        {
            m.extension.steady = steady;
        }
    }
    for (mut v, mat) in &mut copy {
        if *v != want {
            *v = want;
        }
        let x = if on { 1.0 } else { 0.0 };
        if materials.get(&mat.0).is_some_and(|m| m.tune.x != x)
            && let Some(mut m) = materials.get_mut(&mat.0)
        {
            m.tune.x = x;
        }
    }
}
