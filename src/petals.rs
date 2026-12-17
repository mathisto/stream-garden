//! Sakura petals that fall from the trees and float on the river and the koi pond.
//!
//! The petals live in a GPU buffer. `assets/shaders/petals_wind.wgsl` moves them once per frame,
//! after the water solver has packed its surface and flow textures: a petal leaves a tree crown,
//! flutters down on the breeze, then floats on the current or lies on the bank until it fades.
//! The petals ride the garden's one wind (`src/wind.rs`): a gust front shakes a flurry loose from
//! each crown it reaches, carries and lifts the falling petals, and skips resting ones along the
//! grass. The vertex shader `petal_vertex_seasons.wesl` draws each one as a small cupped quad
//! straight from that buffer, so the CPU never reads the petals back.

use std::num::NonZeroU64;

use bevy::{
    asset::RenderAssetUsages,
    core_pipeline::schedule::camera_driver,
    image::ImageSampler,
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{
        ExtractSchedule, MainWorld, Render, RenderApp, RenderStartup, RenderSystems,
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{
                storage_buffer_read_only_sized, storage_buffer_sized, texture_2d, uniform_buffer,
            },
            *,
        },
        renderer::{RenderContext, RenderDevice, RenderGraph, RenderQueue},
        storage::{GpuShaderBuffer, ShaderBuffer},
        texture::GpuImage,
    },
    shader::{ShaderCacheError, ShaderRef},
};

use crate::{bed::Bed, gpu::GpuWater};

const SHADER: &str = "shaders/petals_wind.wgsl";
/// Petals in the buffer.
pub const MAX_PETALS: usize = 16384;
/// Petals in play with the Petals setting at full. A petal's cycle (a wait of 25 s on average,
/// a fall of a few seconds, then 40 s resting on the bank or up to 150 s afloat) takes 70 to 90
/// s, so this many make about 6 fall a second across the eight crowns: a flurry. The default,
/// 0.2, makes 1 or 2 a second in all, one every five seconds or so from each tree. It was every
/// petal in the buffer at full and 0.6 by default, some 140 a second, which read as a blizzard
/// (owner, 2026-12-13).
const PETALS_AT_FULL: f32 = 512.0;
const WORKGROUP: u32 = 64;
/// Most crowns the shader takes.
const MAX_CROWNS: usize = 12;
/// Seconds of petal fall run before the first frame is shown, so the scene opens mid-bloom.
const PREWARM_SECONDS: f32 = 90.0;
const PREWARM_DT: f32 = 1.0 / 30.0;
/// Most petal steps in one frame.
const MAX_STEPS_PER_FRAME: u32 = 400;
/// Seconds a petal on the bank lies before it fades, on average.
const REST_SECONDS: f32 = 40.0;
/// Most seconds a petal waits before it falls again; sets how often petals fall.
const MAX_WAIT: f32 = 50.0;
/// Land map spacing (m), and how far past the strip it reaches.
const LAND_STEP: f32 = 0.125;
const LAND_MARGIN: f32 = 8.0;

#[derive(Clone, Copy, Debug, ShaderType)]
pub struct PetalParams {
    grid: UVec4,
    a: Vec4,
    wind: Vec4,
    air: Vec4,
    field: Vec4,
    land: Vec4,
    land_n: UVec4,
    crowns: [Vec4; MAX_CROWNS],
    toward: [Vec4; MAX_CROWNS],
    lean: [Vec4; MAX_CROWNS],
}

/// The petal buffers and the steps the main world wants run.
#[derive(Resource, Clone)]
pub struct Petals {
    pub params: PetalParams,
    pub buffer: Handle<ShaderBuffer>,
    land: Handle<ShaderBuffer>,
    clock: Handle<ShaderBuffer>,
    /// Steps of `params.a.y` seconds to run this frame.
    pub steps: u32,
    prewarm_left: u32,
    /// The petal clock as the GPU keeps it (seconds of steps run), mirrored here so the shader
    /// can carry the wind on through a frame of many steps.
    seconds: f32,
}

fn buffer(label: &'static str, data: Vec<f32>) -> ShaderBuffer {
    let mut b = ShaderBuffer::new(data, RenderAssetUsages::RENDER_WORLD);
    b.label = label.into();
    b.buffer_usage = BufferUsages::STORAGE | BufferUsages::COPY_DST;
    b
}

/// A small deterministic generator for the initial waits.
fn hash01(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x as f32 / u32::MAX as f32
}

impl Petals {
    pub fn new(bed: &Bed, buffers: &mut Assets<ShaderBuffer>) -> Self {
        let (len, wid) = (bed.length(), bed.width());
        let noise = crate::trees::land_noise();
        let (x0, z0) = (-LAND_MARGIN, -LAND_MARGIN);
        let lx = ((len + 2.0 * LAND_MARGIN) / LAND_STEP) as usize + 1;
        let lz = ((wid + 2.0 * LAND_MARGIN) / LAND_STEP) as usize + 1;
        let mut land = Vec::with_capacity(lx * lz);
        for k in 0..lz {
            for i in 0..lx {
                let (x, z) = (x0 + i as f32 * LAND_STEP, z0 + k as f32 * LAND_STEP);
                let g = crate::trees::ground_at(bed, &noise, x, z);
                // Petals that fall in the koi pond rest on its still water.
                land.push(crate::pond::still_water(bed, x, z, g).unwrap_or(g));
            }
        }
        let plantings = crate::trees::layout(bed);
        let mut crowns = [Vec4::ZERO; MAX_CROWNS];
        let mut toward = [Vec4::ZERO; MAX_CROWNS];
        let mut lean = [Vec4::W; MAX_CROWNS];
        for (k, tree) in plantings.iter().enumerate().take(MAX_CROWNS) {
            crowns[k] = tree.base.extend(tree.scale);
            // The crown's side over the river, and the tilt that carries it there.
            toward[k] = Vec4::new(tree.toward.x, 0.0, tree.toward.y, 0.0);
            lean[k] = Vec4::from(tree.tilt);
        }
        // Every petal starts waiting, with waits spread out so they do not all fall at once.
        let mut data = Vec::with_capacity(MAX_PETALS * 12);
        for i in 0..MAX_PETALS as u32 {
            data.extend_from_slice(&[0.0, -100.0, 0.0, 0.0]);
            data.extend_from_slice(&[0.0, 0.0, 0.0, -hash01(i) * MAX_WAIT]);
            data.extend_from_slice(&[0.0, 0.0, 0.0, hash01(i ^ 0xABCD)]);
        }
        let params = PetalParams {
            grid: UVec4::new(
                bed.nx as u32,
                bed.nz as u32,
                (MAX_PETALS as f32 * 0.6) as u32,
                0,
            ),
            a: Vec4::new(bed.dx, PREWARM_DT, 0.0, REST_SECONDS),
            // The garden's wind (`wind::Wind`). Under the crowns a falling petal feels a fifth of
            // the breeze, 0.29 m/s down the valley on average (as before), so petals from both
            // banks drift the same way; it takes a third of a gust's extra speed, up to 1.3 m/s
            // more, and a full gust lifts it at 0.9 m/s, past the 0.75 m/s it falls in still air.
            wind: Vec4::new(0.2, 0.35, 0.9, 0.75),
            air: Vec4::new(
                crate::wind::DIRECTION.x,
                crate::wind::SPEED,
                crate::wind::DIRECTION.y,
                0.0,
            ),
            field: Vec4::new(0.0, crate::wind::FRONT_SPACING, crate::wind::GUST_GAIN, 0.0),
            land: Vec4::new(x0, LAND_STEP, z0, MAX_WAIT),
            land_n: UVec4::new(
                lx as u32,
                lz as u32,
                plantings.len().min(MAX_CROWNS) as u32,
                0,
            ),
            crowns,
            toward,
            lean,
        };
        Self {
            params,
            buffer: buffers.add(buffer("petals", data)),
            land: buffers.add(buffer("petal land", land)),
            clock: buffers.add(buffer("petal clock", vec![0.0; 4])),
            steps: 0,
            prewarm_left: (PREWARM_SECONDS / PREWARM_DT) as u32,
            seconds: 0.0,
        }
    }

    /// Sets this frame's steps: the prewarm in large batches once the water has settled, then one
    /// step of the frame's time.
    pub fn plan(&mut self, water_ready: bool, dt: f32, density: f32) {
        self.params.grid.z = (PETALS_AT_FULL * density.clamp(0.0, 1.0)) as u32;
        if self.prewarm_left > 0 {
            if !water_ready {
                self.steps = 0;
                return;
            }
            self.steps = self.prewarm_left.min(MAX_STEPS_PER_FRAME);
            self.prewarm_left -= self.steps;
            self.params.a.y = PREWARM_DT;
            self.count_steps();
            return;
        }
        // A long frame (a hitch, a window drag) should not throw petals across the scene.
        self.params.a.y = dt.min(0.1);
        self.steps = u32::from(dt > 0.0);
        self.count_steps();
    }

    /// Notes where the petal clock starts this frame's steps, and moves it past them as the
    /// GPU's `tick` pass will.
    fn count_steps(&mut self) {
        self.params.field.w = self.seconds;
        for _ in 0..self.steps {
            self.seconds += self.params.a.y;
        }
    }
}

pub type PetalMaterial = ExtendedMaterial<StandardMaterial, PetalExt>;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct PetalExt {
    #[uniform(100)]
    pub look: PetalLook,
    #[storage(101, read_only, visibility(vertex))]
    pub petals: Handle<ShaderBuffer>,
}

#[derive(ShaderType, Debug, Clone)]
pub struct PetalLook {
    /// x: length (m), y: width (m), z: seconds a resting petal fades over, w: seconds a resting
    /// petal stays.
    pub size: Vec4,
    /// x: cells along each side of the texture (1 a single petal, 2 the autumn leaf atlas), y:
    /// the cup's depth as a share of the width (`seasons.rs` dresses the petals as leaves).
    pub atlas: Vec4,
}

impl MaterialExtension for PetalExt {
    fn vertex_shader() -> ShaderRef {
        "shaders/petal_vertex_seasons.wesl".into()
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialExtensionPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialExtensionKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        // Blended so they draw after the river's refraction has read the screen, but still
        // writing depth: the petals are one mesh, so nothing sorts them against each other,
        // and the pond's blended water must not draw over a petal floating on it.
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_write_enabled = Some(true);
        }
        Ok(())
    }
}

/// One petal's shape and color, white blushing pink toward the base, with a notch at the tip
/// and faint veins. v runs base (0) to tip (1).
fn petal_image() -> Image {
    let n = 64usize;
    let mut px = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let u = (i as f32 + 0.5) / n as f32 - 0.5;
            let v = (j as f32 + 0.5) / n as f32;
            // Half-width: narrow at the base, widest past the middle, rounded at the tip.
            let half = 0.47 * v.powf(0.55) * (1.0 - v.powi(6)).max(0.0).sqrt();
            let notch = v > 0.86 && u.abs() < (v - 0.86) * 0.9;
            let edge = half - u.abs();
            let inside = edge > 0.0 && !notch;
            let blush = (1.0 - v / 0.55).clamp(0.0, 1.0).powf(1.4);
            let vein = 0.035 * ((u / half.max(0.02) * 9.0).cos() * 0.5 + 0.5) * v;
            let white = Vec3::new(1.0, 0.955, 0.965);
            let pink = Vec3::new(0.97, 0.66, 0.76);
            let c = white.lerp(pink, 0.15 + 0.85 * blush) * (1.0 - vein);
            let k = (j * n + i) * 4;
            px[k] = (c.x.powf(1.0 / 2.2) * 255.0) as u8;
            px[k + 1] = (c.y.powf(1.0 / 2.2) * 255.0) as u8;
            px[k + 2] = (c.z.powf(1.0 / 2.2) * 255.0) as u8;
            px[k + 3] = if inside { 255 } else { 0 };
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

/// Four vertices per petal at the origin; the vertex shader places them.
fn petal_mesh() -> Mesh {
    let n = MAX_PETALS;
    let mut uvs = Vec::with_capacity(n * 4);
    let mut indices = Vec::with_capacity(n * 6);
    for p in 0..n as u32 {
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
    .with_inserted_indices(Indices::U32(indices))
}

pub fn spawn_petals(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<PetalMaterial>,
    petals: &Petals,
) {
    let material = materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color_texture: Some(images.add(petal_image())),
            // Blend, not Mask: a masked petal draws in the opaque pass, which the river's
            // refraction reads, so each floating petal showed a refracted ghost beside it.
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            cull_mode: None,
            perceptual_roughness: 0.55,
            reflectance: 0.3,
            // Thin petals glow when the sun is behind them.
            diffuse_transmission: 0.45,
            ..default()
        },
        extension: PetalExt {
            look: PetalLook {
                size: Vec4::new(0.065, 0.052, 4.0, REST_SECONDS),
                atlas: Vec4::new(1.0, 0.18, 0.0, 0.0),
            },
            petals: petals.buffer.clone(),
        },
    });
    commands.spawn((
        Mesh3d(meshes.add(petal_mesh())),
        MeshMaterial3d(material),
        // The mesh sits at the origin; the petals are wherever the buffer says.
        bevy::camera::visibility::NoFrustumCulling,
        bevy::light::NotShadowCaster,
        Name::new("petals"),
    ));
}

/// Gives the petals this frame's wind.
pub fn feel_wind(wind: Res<crate::wind::Wind>, petals: Option<ResMut<Petals>>) {
    let Some(mut petals) = petals else { return };
    petals.params.field.x = wind.drift();
}

pub struct PetalPlugin;

impl Plugin for PetalPlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<PetalRun>()
            .add_systems(RenderStartup, init_pipelines)
            .add_systems(ExtractSchedule, extract)
            .add_systems(Render, prepare.in_set(RenderSystems::PrepareBindGroups))
            .add_systems(
                RenderGraph,
                run.after(crate::gpu::WaterPass).before(camera_driver),
            );
    }
}

#[derive(Resource)]
struct PetalPipelines {
    layout: BindGroupLayoutDescriptor,
    update: CachedComputePipelineId,
    tick: CachedComputePipelineId,
}

#[derive(Resource, Default)]
struct PetalRun {
    petals: Option<Petals>,
    water: Option<GpuWater>,
    bind_group: Option<BindGroup>,
}

fn init_pipelines(mut commands: Commands, assets: Res<AssetServer>, cache: Res<PipelineCache>) {
    let unfilterable = TextureSampleType::Float { filterable: false };
    let layout = BindGroupLayoutDescriptor::new(
        "petals",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<PetalParams>(false),
                storage_buffer_sized(false, NonZeroU64::new(16)),
                storage_buffer_read_only_sized(false, NonZeroU64::new(4)),
                texture_2d(unfilterable),
                texture_2d(unfilterable),
                storage_buffer_read_only_sized(false, NonZeroU64::new(4)),
                storage_buffer_sized(false, NonZeroU64::new(16)),
            ),
        ),
    );
    let shader: Handle<Shader> = assets.load(SHADER);
    let pipeline = |entry: &'static str| {
        cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(format!("petals {entry}").into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some(entry.into()),
            ..default()
        })
    };
    let (update, tick) = (pipeline("update"), pipeline("tick"));
    commands.insert_resource(PetalPipelines {
        layout,
        update,
        tick,
    });
}

fn extract(mut main: ResMut<MainWorld>, mut run: ResMut<PetalRun>) {
    run.water = main.get_resource::<GpuWater>().cloned();
    let Some(mut petals) = main.get_resource_mut::<Petals>() else {
        return;
    };
    run.petals = Some(petals.clone());
    petals.steps = 0;
}

#[allow(clippy::too_many_arguments)]
fn prepare(
    mut run: ResMut<PetalRun>,
    pipelines: Res<PetalPipelines>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    images: Res<RenderAssets<GpuImage>>,
) {
    run.bind_group = None;
    let (Some(petals), Some(water)) = (run.petals.clone(), run.water.clone()) else {
        return;
    };
    for id in [pipelines.update, pipelines.tick] {
        match cache.get_compute_pipeline_state(id) {
            CachedPipelineState::Ok(_) => {}
            CachedPipelineState::Err(ShaderCacheError::ShaderNotLoaded(_)) => return,
            CachedPipelineState::Err(e) => {
                error!("petal shader failed: {e}");
                return;
            }
            _ => return,
        }
    }
    let (Some(buf), Some(bed), Some(land), Some(clock), Some(surface), Some(flow)) = (
        buffers.get(&petals.buffer),
        buffers.get(&water.bed),
        buffers.get(&petals.land),
        buffers.get(&petals.clock),
        images.get(&water.surface),
        images.get(&water.flow),
    ) else {
        return;
    };
    let mut uniform = UniformBuffer::from(petals.params);
    uniform.write_buffer(&device, &queue);
    run.bind_group = Some(device.create_bind_group(
        "petals",
        &cache.get_bind_group_layout(&pipelines.layout),
        &BindGroupEntries::sequential((
            &uniform,
            buf.buffer.as_entire_buffer_binding(),
            bed.buffer.as_entire_buffer_binding(),
            &surface.texture_view,
            &flow.texture_view,
            land.buffer.as_entire_buffer_binding(),
            clock.buffer.as_entire_buffer_binding(),
        )),
    ));
}

fn run(
    mut ctx: RenderContext,
    run: Res<PetalRun>,
    pipelines: Res<PetalPipelines>,
    cache: Res<PipelineCache>,
) {
    let (Some(petals), Some(bind_group)) = (&run.petals, &run.bind_group) else {
        return;
    };
    let (Some(update), Some(tick)) = (
        cache.get_compute_pipeline(pipelines.update),
        cache.get_compute_pipeline(pipelines.tick),
    ) else {
        return;
    };
    let groups = (MAX_PETALS as u32).div_ceil(WORKGROUP);
    let enc = ctx.command_encoder();
    for _ in 0..petals.steps {
        for (pipe, n, label) in [(update, groups, "petals update"), (tick, 1, "petals tick")] {
            let mut cp = enc.begin_compute_pass(&ComputePassDescriptor {
                label: Some(label),
                ..default()
            });
            cp.set_pipeline(pipe);
            cp.set_bind_group(0, bind_group, &[]);
            cp.dispatch_workgroups(n, 1, 1);
        }
    }
}

#[cfg(test)]
mod landing_tests {
    use super::*;

    /// One crown: trunk base, scale, direction to the water, tilt.
    type Crown = (Vec3, f32, Vec2, Quat);

    fn graded_bed() -> Bed {
        let mut bed = Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            crate::trees::ground_at(b, &noise, x, z)
        });
        for t in crate::pond::terraces() {
            bed.add_terrace(t, |b, x, z| crate::trees::ground_at(b, &noise, x, z));
        }
        bed
    }

    /// The old planting: five upright trees 2.4 m back, alternating banks.
    fn old_crowns(bed: &Bed) -> Vec<Crown> {
        let shape = Bed::shape();
        let noise = crate::trees::land_noise();
        [
            (0.5, 1.0, 0.46),
            (3.0, -1.0, 0.52),
            (8.0, 1.0, 0.48),
            (12.5, -1.0, 0.56),
            (17.0, 1.0, 0.5),
        ]
        .iter()
        .map(|&(x, side, scale)| {
            let z = shape.center_z(x) + side * (shape.half_width(x) + 2.4);
            let y = crate::trees::ground_at(bed, &noise, x, z);
            (
                Vec3::new(x, y, z),
                scale,
                Vec2::new(0.0, -side),
                Quat::IDENTITY,
            )
        })
        .collect()
    }

    /// Where the petals fall, as `petals_wind.wgsl` spawns and moves them, with the breeze at its
    /// average: the shares that land in the river channel, in the koi pond, and on the bank.
    fn shares(bed: &Bed, crowns: &[Crown]) -> (f32, f32, f32) {
        let noise = crate::trees::land_noise();
        let (mut river, mut pond, mut bank) = (0u32, 0u32, 0u32);
        let n = 20_000u32;
        // The mean carry under the crowns (`petals_wind.wgsl`): a fifth of the mean breeze (0.6 of
        // the wind speed) and a third of the mean gust's extra speed.
        let samples = 6000;
        let g_mean = (0..samples)
            .map(|i| crate::wind::gust_field(Vec2::new(8.0, 4.0), i as f32 * 0.1))
            .sum::<f32>()
            / samples as f32;
        let drift = crate::wind::DIRECTION
            * crate::wind::SPEED
            * (0.2 * 0.6 + 0.35 * crate::wind::GUST_GAIN * g_mean);
        let h = |i: u32, salt: u32| hash01(i.wrapping_mul(31).wrapping_add(salt * 7919));
        for i in 0..n {
            let k = ((h(i, 1) * crowns.len() as f32) as usize).min(crowns.len() - 1);
            let (base, s, toward, tilt) = crowns[k];
            let to_water = toward.y.atan2(toward.x);
            let phi = if h(i, 12) < 0.7 {
                to_water + (h(i, 2) - 0.5) * 2.2
            } else {
                h(i, 2) * std::f32::consts::TAU
            };
            let cos_t = -0.9 + 1.5 * h(i, 3);
            let sin_t = (1.0 - cos_t * cos_t).sqrt();
            let r = 0.65 + 0.35 * h(i, 4).sqrt();
            let local = Vec3::new(
                phi.cos() * sin_t * r * 4.6 * s,
                3.6 * s + cos_t * r * 1.9 * s,
                phi.sin() * sin_t * r * 4.6 * s,
            );
            let mut pos = base + tilt * local;
            let seed = h(i, 5);
            let mut ph = h(i, 9) * std::f32::consts::TAU;
            let dt = 0.05;
            for _ in 0..4000 {
                ph += dt * (2.2 + 1.6 * seed);
                let swing =
                    Vec2::new(ph.cos(), (ph * 0.73 + seed * 6.0).sin()) * (0.32 + 0.2 * seed);
                let fall = 0.75 * (0.85 + 0.35 * ph.sin().abs());
                pos += Vec3::new(drift.x + swing.x, -fall, drift.y + swing.y) * dt;
                let ground = crate::trees::ground_at(bed, &noise, pos.x, pos.z);
                if pos.y <= ground {
                    let strip =
                        (0.0..bed.length()).contains(&pos.x) && (0.0..bed.width()).contains(&pos.z);
                    let in_river = strip && {
                        let shape = Bed::shape();
                        (pos.z - shape.center_z(pos.x)).abs() < shape.half_width(pos.x)
                    };
                    if in_river {
                        river += 1;
                    } else if crate::pond::still_water(bed, pos.x, pos.z, ground).is_some() {
                        pond += 1;
                    } else {
                        bank += 1;
                    }
                    break;
                }
            }
        }
        let f = |c: u32| c as f32 / n as f32;
        (f(river), f(pond), f(bank))
    }

    /// The alley drops a larger share of its petals in the river than the old planting did.
    #[test]
    fn more_petals_land_on_the_river() {
        let bed = graded_bed();
        let old = shares(&bed, &old_crowns(&bed));
        let new_crowns: Vec<Crown> = crate::trees::layout(&bed)
            .iter()
            .map(|t| (t.base, t.scale, t.toward, t.tilt))
            .collect();
        let new = shares(&bed, &new_crowns);
        println!(
            "petals landing, old planting: river {:.0}%, pond {:.0}%, bank {:.0}%",
            old.0 * 100.0,
            old.1 * 100.0,
            old.2 * 100.0
        );
        println!(
            "petals landing, alley:        river {:.0}%, pond {:.0}%, bank {:.0}%",
            new.0 * 100.0,
            new.1 * 100.0,
            new.2 * 100.0
        );
        assert!(
            new.0 > old.0 * 1.3,
            "river share {:.2} vs {:.2}",
            new.0,
            old.0
        );
    }
}
