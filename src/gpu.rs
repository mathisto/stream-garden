//! The shallow-water solver on the GPU.
//!
//! `assets/shaders/swe.wgsl` holds the passes; this module owns their buffers and runs them in the
//! render graph before the camera draws. The main world asks for substeps by adding to
//! [`GpuWater::steps`]; the render world takes them at extraction, so each substep runs exactly
//! once. After the substeps, the `pack` pass writes two textures the water material reads:
//! surface heights for the vertex shader and flow (u, w, foam, depth) for the fragment shader,
//! and a third, the blood fraction (`blood.rs`), which the solver carries as one more channel.
//! The walker's legs stand in the water as moving obstacles (`sim::Leg`, `wade.rs`), carried in
//! the parameters. The CPU solver in `sim.rs` stays as the reference; the host reads the state back a few times
//! a second for sound, the HUD and `--gpu-check`.

use std::num::NonZeroU64;

use bevy::{
    asset::RenderAssetUsages,
    core_pipeline::schedule::camera_driver,
    image::ImageSampler,
    prelude::*,
    render::{
        ExtractSchedule, MainWorld, Render, RenderApp, RenderStartup, RenderSystems,
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{
                storage_buffer_read_only_sized, storage_buffer_sized, texture_storage_2d,
                uniform_buffer,
            },
            *,
        },
        diagnostic::RecordDiagnostics,
        renderer::{RenderContext, RenderDevice, RenderGraph, RenderQueue},
        storage::{GpuShaderBuffer, ShaderBuffer},
        texture::GpuImage,
    },
    shader::ShaderCacheError,
};

use crate::sim::{Leg, Sim};

const SHADER: &str = "shaders/swe_wade.wgsl";
const PASSES: [&str; 10] = [
    "advect",
    "flux",
    "scale_outflow",
    "height",
    "velocity",
    "foam",
    "pack",
    "blood_face",
    "blood_low",
    "blood_apply",
];
const WORKGROUP: u32 = 8;
/// Most substeps run in one frame; more stay queued for the next.
const MAX_STEPS_PER_FRAME: u32 = 4096;

/// Sizes and offsets (in f32s) of the packed state and scratch buffers. Must match swe.wgsl.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub nx: usize,
    pub nz: usize,
}

impl Layout {
    fn ncell(&self) -> usize {
        self.nx * self.nz
    }
    fn nu(&self) -> usize {
        (self.nx + 1) * self.nz
    }
    fn nw(&self) -> usize {
        self.nx * (self.nz + 1)
    }
    pub fn o_u(&self) -> usize {
        self.ncell()
    }
    pub fn o_w(&self) -> usize {
        self.ncell() + self.nu()
    }
    pub fn o_f(&self) -> usize {
        self.ncell() + self.nu() + self.nw()
    }
    pub fn o_meta(&self) -> usize {
        2 * self.ncell() + self.nu() + self.nw()
    }
    /// The blood fraction, after the meta words so the older offsets stay put.
    pub fn o_c(&self) -> usize {
        self.o_meta() + 4
    }
    pub fn state_len(&self) -> usize {
        self.o_c() + self.ncell()
    }
    fn s_f(&self) -> usize {
        self.nu() + self.nw()
    }
    /// The water's scratch, then the blood's: two pairs of face fluxes and five values a cell.
    fn scratch_len(&self) -> usize {
        4 * self.nu() + 4 * self.nw() + 7 * self.ncell()
    }
}

#[derive(Clone, Copy, Debug, ShaderType)]
pub struct SweParams {
    grid: UVec4,
    a: Vec4,
    b: Vec4,
    c: Vec4,
    /// The legs: per leg, (x, z, radius, on) then (vx, vz, 0, 0).
    legs: [Vec4; 4],
}

impl SweParams {
    pub fn new(sim: &Sim, dt: f32) -> Self {
        let f = sim.foam_params;
        let decay = (-dt * std::f32::consts::LN_2 / f.half_life).exp();
        Self {
            grid: UVec4::new(sim.nx as u32, sim.nz as u32, 0, 0),
            a: Vec4::new(sim.dx, dt, sim.inflow.level, sim.inflow.speed),
            b: Vec4::new(decay, f.froude_start, f.froude_gain, f.converge_start),
            c: Vec4::new(
                f.converge_gain,
                sim.manning_n,
                if sim.open_sides { 1.0 } else { 0.0 },
                sim.blood_inflow,
            ),
            legs: leg_words(&sim.legs),
        }
    }

    /// Takes the legs' new places (each frame, from `wade.rs`).
    pub fn set_legs(&mut self, legs: &[Leg; 2]) {
        self.legs = leg_words(legs);
    }
}

fn leg_words(legs: &[Leg; 2]) -> [Vec4; 4] {
    let w = |l: &Leg| [Vec4::new(l.x, l.z, l.radius, l.on), Vec4::new(l.vx, l.vz, 0.0, 0.0)];
    let [a, b] = [w(&legs[0]), w(&legs[1])];
    [a[0], a[1], b[0], b[1]]
}

/// Handles to the solver's GPU data, and the substeps the main world wants run.
#[derive(Resource, Clone)]
pub struct GpuWater {
    pub layout: Layout,
    pub params: SweParams,
    pub state: Handle<ShaderBuffer>,
    pub scratch: Handle<ShaderBuffer>,
    pub bed: Handle<ShaderBuffer>,
    /// Spring inflow per cell (m/s of depth); replaced whenever the springs change.
    pub source: Handle<ShaderBuffer>,
    /// R32Float surface height per cell, for the vertex shader.
    pub surface: Handle<Image>,
    /// Rgba16Float u, w, foam, depth per cell, for the fragment shader and sound.
    pub flow: Handle<Image>,
    /// Whole blood added per cell (m/s of depth); replaced whenever the blood sources change
    /// (`blood.rs`).
    pub blood_source: Handle<ShaderBuffer>,
    /// Rgba16Float with the blood fraction times 1000 in r, per cell, for the water's shader.
    pub blood: Handle<Image>,
    /// Substeps requested since the last extraction.
    pub steps: u32,
}

fn buffer(label: &'static str, data: Vec<f32>) -> ShaderBuffer {
    let mut b = ShaderBuffer::new(data, RenderAssetUsages::RENDER_WORLD);
    b.label = label.into();
    b.buffer_usage = BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST;
    b
}

/// The bed with rocks, followed by the bare ground (which the `pack` pass needs to tell a rock
/// from the bank), as a buffer; replacing the asset with another from here rewrites it in place.
pub fn bed_buffer(bed: &[f32], ground: &[f32]) -> ShaderBuffer {
    buffer("swe bed", [bed, ground].concat())
}

/// The spring inflow field as a buffer, replaced the same way as the bed.
pub fn source_buffer(source: &[f32]) -> ShaderBuffer {
    buffer("swe source", source.to_vec())
}

/// The blood source field as a buffer, replaced the same way as the springs.
pub fn blood_source_buffer(source: &[f32]) -> ShaderBuffer {
    buffer("swe blood source", source.to_vec())
}

fn storage_image(nx: usize, nz: usize, format: TextureFormat) -> Image {
    let mut img = Image::new_uninit(
        Extent3d {
            width: nx as u32,
            height: nz as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_descriptor.usage |= TextureUsages::STORAGE_BINDING | TextureUsages::COPY_SRC;
    img
}

/// Packs the solver state in the layout swe.wgsl expects.
pub fn pack_state(sim: &Sim) -> Vec<f32> {
    let l = Layout {
        nx: sim.nx,
        nz: sim.nz,
    };
    let mut v = Vec::with_capacity(l.state_len());
    v.extend_from_slice(&sim.h);
    v.extend_from_slice(&sim.u);
    v.extend_from_slice(&sim.w);
    v.extend_from_slice(&sim.foam);
    v.extend_from_slice(&[0.0; 4]);
    v.extend_from_slice(&sim.blood);
    v
}

/// Copies read-back state into `sim`; returns the GPU's substep count.
pub fn unpack_state(sim: &mut Sim, data: &[f32]) -> u64 {
    let l = Layout {
        nx: sim.nx,
        nz: sim.nz,
    };
    if data.len() < l.state_len() {
        return 0;
    }
    sim.h.copy_from_slice(&data[..l.o_u()]);
    sim.u.copy_from_slice(&data[l.o_u()..l.o_w()]);
    sim.w.copy_from_slice(&data[l.o_w()..l.o_f()]);
    sim.foam.copy_from_slice(&data[l.o_f()..l.o_meta()]);
    sim.blood.copy_from_slice(&data[l.o_c()..l.state_len()]);
    data[l.o_meta()] as u64
}

impl GpuWater {
    pub fn new(
        sim: &Sim,
        ground: &[f32],
        dt: f32,
        buffers: &mut Assets<ShaderBuffer>,
        images: &mut Assets<Image>,
    ) -> Self {
        let layout = Layout {
            nx: sim.nx,
            nz: sim.nz,
        };
        let mut flow = storage_image(sim.nx, sim.nz, TextureFormat::Rgba16Float);
        flow.sampler = ImageSampler::linear();
        let mut blood = storage_image(sim.nx, sim.nz, TextureFormat::Rgba16Float);
        blood.sampler = ImageSampler::linear();
        Self {
            layout,
            params: SweParams::new(sim, dt),
            state: buffers.add(buffer("swe state", pack_state(sim))),
            scratch: buffers.add(buffer("swe scratch", vec![0.0; layout.scratch_len()])),
            bed: buffers.add(bed_buffer(&sim.bed, ground)),
            source: buffers.add(source_buffer(&sim.source)),
            surface: images.add(storage_image(sim.nx, sim.nz, TextureFormat::R32Float)),
            flow: images.add(flow),
            blood_source: buffers.add(blood_source_buffer(&sim.blood_source)),
            blood: images.add(blood),
            steps: 0,
        }
    }
}

/// The render-graph system that runs the solver; passes that read its textures go after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WaterPass;

pub struct GpuWaterPlugin;

impl Plugin for GpuWaterPlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<SweRun>()
            .add_systems(RenderStartup, init_pipelines)
            .add_systems(ExtractSchedule, extract)
            .add_systems(Render, prepare.in_set(RenderSystems::PrepareBindGroups))
            .add_systems(RenderGraph, run.in_set(WaterPass).before(camera_driver));
    }
}

#[derive(Resource)]
struct SwePipelines {
    layout: BindGroupLayoutDescriptor,
    passes: Vec<CachedComputePipelineId>,
}

#[derive(Resource, Default)]
struct SweRun {
    water: Option<GpuWater>,
    /// Substeps waiting for the pipelines.
    pending: u32,
    /// Substeps to encode this frame.
    now: u32,
    bind_group: Option<BindGroup>,
}

fn init_pipelines(mut commands: Commands, assets: Res<AssetServer>, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new(
        "swe",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<SweParams>(false),
                storage_buffer_read_only_sized(false, NonZeroU64::new(4)),
                storage_buffer_sized(false, NonZeroU64::new(4)),
                storage_buffer_sized(false, NonZeroU64::new(4)),
                texture_storage_2d(TextureFormat::R32Float, StorageTextureAccess::WriteOnly),
                texture_storage_2d(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly),
                storage_buffer_read_only_sized(false, NonZeroU64::new(4)),
                texture_storage_2d(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly),
                storage_buffer_read_only_sized(false, NonZeroU64::new(4)),
            ),
        ),
    );
    let shader = assets.load(SHADER);
    let passes = PASSES
        .iter()
        .map(|entry| {
            cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some(format!("swe {entry}").into()),
                layout: vec![layout.clone()],
                shader: shader.clone(),
                entry_point: Some((*entry).into()),
                ..default()
            })
        })
        .collect();
    commands.insert_resource(SwePipelines { layout, passes });
}

/// Takes the requested substeps from the main world, so each runs once.
fn extract(mut main: ResMut<MainWorld>, mut run: ResMut<SweRun>) {
    let Some(mut water) = main.get_resource_mut::<GpuWater>() else {
        return;
    };
    let steps = std::mem::take(&mut water.steps);
    run.water = Some(water.clone());
    run.pending = run.pending.saturating_add(steps);
}

#[allow(clippy::too_many_arguments)]
fn prepare(
    mut run: ResMut<SweRun>,
    pipelines: Res<SwePipelines>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    images: Res<RenderAssets<GpuImage>>,
) {
    run.bind_group = None;
    run.now = 0;
    let Some(water) = run.water.clone() else {
        return;
    };
    for id in &pipelines.passes {
        match cache.get_compute_pipeline_state(*id) {
            CachedPipelineState::Ok(_) => {}
            CachedPipelineState::Err(ShaderCacheError::ShaderNotLoaded(_)) => return,
            CachedPipelineState::Err(e) => {
                error!("water solver shader failed: {e}");
                return;
            }
            _ => return,
        }
    }
    let (Some(state), Some(scratch), Some(bed), Some(source), Some(surface), Some(flow)) = (
        buffers.get(&water.state),
        buffers.get(&water.scratch),
        buffers.get(&water.bed),
        buffers.get(&water.source),
        images.get(&water.surface),
        images.get(&water.flow),
    ) else {
        return;
    };
    let (Some(blood_source), Some(blood)) = (
        buffers.get(&water.blood_source),
        images.get(&water.blood),
    ) else {
        return;
    };
    let mut uniform = UniformBuffer::from(water.params);
    uniform.write_buffer(&device, &queue);
    run.bind_group = Some(device.create_bind_group(
        "swe",
        &cache.get_bind_group_layout(&pipelines.layout),
        &BindGroupEntries::sequential((
            &uniform,
            bed.buffer.as_entire_buffer_binding(),
            state.buffer.as_entire_buffer_binding(),
            scratch.buffer.as_entire_buffer_binding(),
            &surface.texture_view,
            &flow.texture_view,
            source.buffer.as_entire_buffer_binding(),
            &blood.texture_view,
            blood_source.buffer.as_entire_buffer_binding(),
        )),
    ));
    run.now = run.pending.min(MAX_STEPS_PER_FRAME);
    run.pending -= run.now;
}

fn run(
    mut ctx: RenderContext,
    run: Res<SweRun>,
    pipelines: Res<SwePipelines>,
    cache: Res<PipelineCache>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
) {
    let (Some(water), Some(bind_group)) = (&run.water, &run.bind_group) else {
        return;
    };
    let (Some(state), Some(scratch)) = (buffers.get(&water.state), buffers.get(&water.scratch))
    else {
        return;
    };
    let Some(pipes) = pipelines
        .passes
        .iter()
        .map(|id| cache.get_compute_pipeline(*id))
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    let l = water.layout;
    let groups = (
        (l.nx as u32 + 1).div_ceil(WORKGROUP),
        (l.nz as u32 + 1).div_ceil(WORKGROUP),
    );
    // GPU time spans for `--passes`: the whole solver, and the blood channel's three passes on
    // their own (one span a substep, so the figure printed is per substep).
    let diag = ctx.diagnostic_recorder();
    let enc = ctx.command_encoder();
    let solver = diag.as_deref().map(|d| d.time_span(enc, "swe"));
    let dispatch = |enc: &mut CommandEncoder, pass: usize| {
        let mut cp = enc.begin_compute_pass(&ComputePassDescriptor {
            label: Some(PASSES[pass]),
            ..default()
        });
        cp.set_pipeline(pipes[pass]);
        cp.set_bind_group(0, bind_group, &[]);
        cp.dispatch_workgroups(groups.0, groups.1, 1);
    };
    let (st, sc) = (&state.buffer, &scratch.buffer);
    let f = |n: usize| (n * 4) as u64;
    for _ in 0..run.now {
        dispatch(enc, 0); // advect u, w, foam into scratch
        enc.copy_buffer_to_buffer(sc, 0, st, f(l.o_u()), f(l.nu() + l.nw() + l.ncell()));
        dispatch(enc, 1); // fluxes
        dispatch(enc, 2); // outflow limits
        dispatch(enc, 3); // new depth into scratch
        let blood = diag.as_deref().map(|d| d.time_span(enc, "blood"));
        dispatch(enc, 7); // blood: face fluxes
        dispatch(enc, 8); // blood: low-order update and limits
        dispatch(enc, 9); // blood: new fraction into the state
        if let Some(span) = blood {
            span.end(enc);
        }
        enc.copy_buffer_to_buffer(sc, f(l.s_f()), st, 0, f(l.ncell()));
        dispatch(enc, 4); // new velocity into scratch
        enc.copy_buffer_to_buffer(sc, 0, st, f(l.o_u()), f(l.nu() + l.nw()));
        dispatch(enc, 5); // new foam into scratch
        enc.copy_buffer_to_buffer(sc, f(l.s_f()), st, f(l.o_f()), f(l.ncell()));
    }
    dispatch(enc, 6); // surface and flow textures
    if let Some(span) = solver {
        span.end(enc);
    }
}
