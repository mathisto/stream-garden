//! Meshes and materials: the ground, the rocks and the water surface.

use bevy::{
    asset::RenderAssetUsages,
    gltf::GltfAssetLabel,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
        TextureDimension, TextureFormat,
    },
    shader::{ShaderDefVal, ShaderRef},
};

use crate::bed::{Bed, Rng, ValueNoise};
use crate::gpu::GpuWater;
use crate::rocks::{Rock, RockLibrary};

pub type WaterMaterial = ExtendedMaterial<StandardMaterial, WaterExt>;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
#[bind_group_data(WaterKey)]
pub struct WaterExt {
    #[texture(100)]
    #[sampler(101)]
    pub flow: Handle<Image>,
    #[texture(102)]
    #[sampler(103)]
    pub detail: Handle<Image>,
    #[uniform(104)]
    pub params: WaterParams,
    /// Surface height per cell, written by the GPU solver; read with textureLoad in the vertex shader.
    #[texture(105, sample_type = "float", filterable = false, visibility(vertex))]
    pub surface: Handle<Image>,
    /// The blood fraction times 1000 per cell, written by the GPU solver (`blood.rs`).
    #[texture(106)]
    #[sampler(107)]
    pub blood: Handle<Image>,
    /// Whether the river is drawn steady: without the camera's TAA jitter, and with Bevy's
    /// transmission blur turned the same way every frame. `river_mv.rs` sets it while the river
    /// is reactive under TAA, where TAA shows each new frame of the water whole and averages
    /// neither (`docs/research/2026-12-16-margin.md`).
    pub steady: bool,
}

/// The water's pipeline key: `WaterExt::steady`.
#[repr(C)]
#[derive(Copy, Clone, Hash, Eq, PartialEq, Debug)]
pub struct WaterKey {
    steady: bool,
}

impl From<&WaterExt> for WaterKey {
    fn from(w: &WaterExt) -> Self {
        WaterKey { steady: w.steady }
    }
}

#[derive(ShaderType, Debug, Clone)]
pub struct WaterParams {
    /// x: detail tiling per meter, y: ripple strength, z: seconds per flow cycle, w: foam gain.
    pub detail: Vec4,
    /// x: grid length, y: grid width, z: clear-water transmission, w: share of the ripples still
    /// water keeps.
    pub extent: Vec4,
    /// x: whitewater on steep drops (0 off, 1 full); y: rain (0 dry, 1 a soaking rain), which
    /// rings the surface with drops; z: screen-space reflections (0 off, 1 on); w unused.
    pub white: Vec4,
}

impl MaterialExtension for WaterExt {
    fn vertex_shader() -> ShaderRef {
        "shaders/water_vertex_margin.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/water_bloodriver.wesl".into()
    }

    /// A steady river projects without the jitter (`RIVER_STEADY` in the vertex shader) and
    /// drops `TEMPORAL_JITTER`, Bevy's switch that turns the transmission blur's taps and its
    /// checkerboard every frame for TAA to average: on reactive water nothing averages them.
    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.steady {
            descriptor.vertex.shader_defs.push("RIVER_STEADY".into());
            if let Some(fragment) = descriptor.fragment.as_mut() {
                fragment
                    .shader_defs
                    .retain(|d| !matches!(d, ShaderDefVal::Bool(n, _) if n == "TEMPORAL_JITTER"));
            }
        }
        Ok(())
    }
}

#[derive(Component)]
pub struct RockEntity;

pub type RockMaterial = ExtendedMaterial<StandardMaterial, RockExt>;

/// River rocks, darkened and glossy where the river wets them (`assets/shaders/rock.wesl`). Reads
/// the solver's surface and flow textures.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct RockExt {
    #[texture(100, sample_type = "float", filterable = false)]
    pub surface: Handle<Image>,
    #[texture(101)]
    #[sampler(102)]
    pub flow: Handle<Image>,
    /// x: grid length (m), y: grid width (m), z: 1 to wet by the river, 2 to wet by still water
    /// standing at height w (m), 0 to stay dry.
    #[uniform(103)]
    pub extent: Vec4,
    /// x: how much moss grows on the stone's upward faces (0 none, 1 full); yzw unused.
    #[uniform(104)]
    pub moss: Vec4,
    /// The season (`seasons.rs`): snow on the dry tops in winter.
    #[uniform(105)]
    pub season: crate::seasons::SeasonUniform,
    /// Caustics and rain (`caustics.rs`, `assets/shaders/water_light.wesl`).
    #[storage(110, read_only)]
    pub light: Handle<bevy::render::storage::ShaderBuffer>,
    #[texture(111)]
    #[sampler(112)]
    pub curvature: Handle<Image>,
    #[texture(113, sample_type = "float", filterable = false)]
    pub level: Handle<Image>,
    #[texture(114)]
    #[sampler(115)]
    pub stream: Handle<Image>,
    /// The rain's cover map and wetness (`rain.rs`, `assets/shaders/rain_cover.wesl`), filled
    /// in by `rain::lend_cover`.
    #[uniform(116)]
    pub rain_area: Vec4,
    #[uniform(116)]
    pub rain_state: Vec4,
    #[texture(117)]
    #[sampler(118)]
    pub cover: Option<Handle<Image>>,
}

impl MaterialExtension for RockExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/rock_seasons_water_rain2.wesl".into()
    }
    /// Only under `--solari`, which moves the rocks to the deferred path (`solari.rs`).
    fn deferred_fragment_shader() -> ShaderRef {
        "shaders/rock_solari.wesl".into()
    }
}

/// A stone standing in still water whose surface is at this height (m): wetted to it.
#[derive(Component)]
pub struct StillWater(pub f32);

/// A garden stone grown with moss on its upward faces, this much (0 to 1).
#[derive(Component)]
pub struct Mossy(pub f32);

/// Gives each river rock (the ones still editable, `RockEntity`) and each stone in still water a
/// wet copy of its material, shared by every stone of its model and water, once the solver's
/// textures exist. Rocks placed later with the brush are picked up the frame after.
type WettableRock<'a> = (
    Entity,
    &'a MeshMaterial3d<StandardMaterial>,
    Option<&'a StillWater>,
    Option<&'a Mossy>,
    Has<RockEntity>,
);
/// Rocks, and stones that stand in still water or grow moss.
type Wettable = Or<(With<RockEntity>, With<StillWater>, With<Mossy>)>;
/// Wet materials made so far, by base material, water mode and level, and moss.
type WetCache =
    std::collections::HashMap<(AssetId<StandardMaterial>, u32, u32), Handle<RockMaterial>>;

pub fn wet_rocks(
    mut commands: Commands,
    gpu: Option<Res<GpuWater>>,
    light: Option<Res<crate::caustics::WaterLight>>,
    std_mats: Res<Assets<StandardMaterial>>,
    mut rock_mats: ResMut<Assets<RockMaterial>>,
    found: Query<WettableRock, Wettable>,
    mut cache: Local<WetCache>,
) {
    let (Some(gpu), Some(light)) = (gpu, light) else {
        return;
    };
    for (e, mat, still, mossy, river) in &found {
        let Some(base) = std_mats.get(&mat.0) else {
            continue;
        };
        let (mode, level) = match (still, river) {
            (Some(s), _) => (2.0, s.0),
            (None, true) => (1.0, 0.0),
            (None, false) => (0.0, 0.0),
        };
        let moss = mossy.map_or(0.0, |m| m.0);
        let wet = cache
            .entry((mat.0.id(), level.to_bits() ^ (mode as u32), moss.to_bits()))
            .or_insert_with(|| {
                rock_mats.add(ExtendedMaterial {
                    base: base.clone(),
                    extension: RockExt {
                        surface: gpu.surface.clone(),
                        flow: gpu.flow.clone(),
                        extent: Vec4::new(
                            crate::bed::NX as f32 * crate::bed::DX,
                            crate::bed::NZ as f32 * crate::bed::DX,
                            mode,
                            level,
                        ),
                        moss: Vec4::new(moss, 0.0, 0.0, 0.0),
                        season: default(),
                        light: light.state.clone(),
                        curvature: light.curvature.clone(),
                        level: gpu.surface.clone(),
                        stream: gpu.flow.clone(),
                        rain_area: Vec4::ZERO,
                        rain_state: Vec4::ZERO,
                        cover: None,
                    },
                })
            })
            .clone();
        commands
            .entity(e)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(wet));
    }
}

/// A row-major grid mesh with one vertex per cell center.
fn grid_mesh(bed: &Bed, heights: &[f32], colors: Option<Vec<[f32; 4]>>) -> Mesh {
    let (nx, nz, dx) = (bed.nx, bed.nz, bed.dx);
    let mut positions = Vec::with_capacity(nx * nz);
    let mut uvs = Vec::with_capacity(nx * nz);
    for k in 0..nz {
        for i in 0..nx {
            positions.push([
                (i as f32 + 0.5) * dx,
                heights[k * nx + i],
                (k as f32 + 0.5) * dx,
            ]);
            uvs.push([(i as f32 + 0.5) / nx as f32, (k as f32 + 0.5) / nz as f32]);
        }
    }
    let world_uvs = positions
        .iter()
        .map(|p| [p[0] / GROUND_TILE, p[2] / GROUND_TILE])
        .collect::<Vec<_>>();
    let normals = grid_normals(nx, nz, dx, heights);
    let mut indices = Vec::with_capacity((nx - 1) * (nz - 1) * 6);
    for k in 0..nz - 1 {
        for i in 0..nx - 1 {
            let a = (k * nx + i) as u32;
            let b = a + 1;
            let c = a + nx as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    // The ground's detail texture tiles in meters; the water keeps UV_0 to find its cell.
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, world_uvs);
    if let Some(c) = colors {
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, c);
    }
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// How far the ground's skirt hangs below its border, meters.
const SKIRT: f32 = 0.5;

/// Closes the crack between the strip's ground and the land around it. The grid's border
/// vertices sit half a cell inside the strip, and the surroundings are sunk 0.4 m under the
/// strip with only their vertices on its edge at full height, so a thin trough ran along the
/// edge. By the pond it dipped below the water, and the pond's mirror showed through it as a
/// broken bright line across the meadow from the shishi-odoshi to the cherry beside it. The
/// border vertices move out onto the strip's edge, where the surroundings' own edge vertices
/// meet them, and a skirt hangs `SKIRT` down from the border, faced both ways, over whatever
/// crack the coarser land still leaves between its vertices.
fn seal_edges(mesh: &mut Mesh, bed: &Bed) {
    use bevy::mesh::VertexAttributeValues as V;
    let (nx, nz) = (bed.nx, bed.nz);
    let (len, wid) = (bed.length(), bed.width());
    let (
        Some(V::Float32x3(mut pos)),
        Some(V::Float32x3(mut nor)),
        Some(V::Float32x2(mut uv0)),
        Some(V::Float32x2(mut uv1)),
        Some(V::Float32x4(mut col)),
        Some(Indices::U32(mut idx)),
    ) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION).cloned(),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL).cloned(),
        mesh.attribute(Mesh::ATTRIBUTE_UV_0).cloned(),
        mesh.attribute(Mesh::ATTRIBUTE_UV_1).cloned(),
        mesh.attribute(Mesh::ATTRIBUTE_COLOR).cloned(),
        mesh.indices().cloned(),
    )
    else {
        warn!("ground: unexpected mesh layout, edges left open");
        return;
    };
    // The border, once around: along z = 0, up x = len, back along z = wid, down x = 0.
    let mut ring: Vec<usize> = (0..nx).collect();
    ring.extend((1..nz).map(|k| k * nx + nx - 1));
    ring.extend((0..nx - 1).rev().map(|i| (nz - 1) * nx + i));
    ring.extend((0..nz - 1).rev().map(|k| k * nx));
    for &v in &ring {
        let (i, k) = (v % nx, v / nx);
        let p = &mut pos[v];
        if i == 0 {
            p[0] = 0.0;
        } else if i == nx - 1 {
            p[0] = len;
        }
        if k == 0 {
            p[2] = 0.0;
        } else if k == nz - 1 {
            p[2] = wid;
        }
        p[1] = bed.sample(p[0].clamp(0.0, len - 0.01), p[2].clamp(0.0, wid - 0.01));
        uv1[v] = [p[0] / GROUND_TILE, p[2] / GROUND_TILE];
    }
    let base = pos.len() as u32;
    for &v in &ring {
        let [x, y, z] = pos[v];
        pos.push([x, y - SKIRT, z]);
        nor.push(nor[v]);
        uv0.push(uv0[v]);
        uv1.push(uv1[v]);
        col.push(col[v]);
    }
    for n in 0..ring.len() {
        let m = (n + 1) % ring.len();
        let (a, b) = (ring[n] as u32, ring[m] as u32);
        let (a2, b2) = (base + n as u32, base + m as u32);
        idx.extend_from_slice(&[a, a2, b, b, a2, b2, a, b, a2, b, b2, a2]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nor);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv0);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv1);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    mesh.insert_indices(Indices::U32(idx));
}

fn grid_normals(nx: usize, nz: usize, dx: f32, h: &[f32]) -> Vec<[f32; 3]> {
    let mut n = Vec::with_capacity(nx * nz);
    for k in 0..nz {
        for i in 0..nx {
            let l = h[k * nx + i.saturating_sub(1)];
            let r = h[k * nx + (i + 1).min(nx - 1)];
            let b = h[k.saturating_sub(1) * nx + i];
            let f = h[(k + 1).min(nz - 1) * nx + i];
            let v = Vec3::new(l - r, 2.0 * dx, b - f).normalize();
            n.push(v.to_array());
        }
    }
    n
}

/// Meters per repeat of the ground's detail texture.
const GROUND_TILE: f32 = 3.0;
/// The detail texture averages 0.5 in linear light (see `tools/ground_detail.py`); the tints
/// carry the color, doubled to cancel it.
const DETAIL_GAIN: f32 = 2.0;

/// World xz over the tile size, as UVs.
fn positions_uv(mesh: &Mesh) -> Vec<[f32; 2]> {
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return Vec::new();
    };
    p.iter()
        .map(|p| [p[0] / GROUND_TILE, p[2] / GROUND_TILE])
        .collect()
}

/// Ground that takes its color from vertex tints and its detail from a photo of mossy ground
/// (Poly Haven's CC0 aerial_grass_rock), tiled in meters through UV_1.
fn ground_material(assets: &AssetServer, roughness: f32) -> StandardMaterial {
    let repeat = |s: &mut bevy::image::ImageLoaderSettings| {
        s.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
            address_mode_u: bevy::image::ImageAddressMode::Repeat,
            address_mode_v: bevy::image::ImageAddressMode::Repeat,
            ..bevy::image::ImageSamplerDescriptor::linear()
        });
    };
    let detail = assets
        .load_builder()
        .with_settings(repeat)
        .load::<Image>("textures/ground_detail.jpg");
    let normal = assets
        .load_builder()
        .with_settings(move |s: &mut bevy::image::ImageLoaderSettings| {
            repeat(s);
            s.is_srgb = false;
        })
        .load::<Image>("vendor/textures/aerial_grass_rock/aerial_grass_rock_nor_gl_2k.jpg");
    StandardMaterial {
        base_color_texture: Some(detail),
        base_color_channel: bevy::mesh::UvChannel::Uv1,
        normal_map_texture: Some(normal),
        normal_map_channel: bevy::mesh::UvChannel::Uv1,
        perceptual_roughness: roughness,
        reflectance: 0.3,
        ..default()
    }
}

/// Bare soil on the banks and worn spots, from damp and dark to drier, linear albedo.
const SOIL: (Vec3, Vec3) = (Vec3::new(0.12, 0.095, 0.07), Vec3::new(0.2, 0.16, 0.11));

/// The ground's material: the standard one, with moss drawn where the vertex alpha says
/// (`assets/shaders/ground.wesl`).
pub type GroundMaterial = ExtendedMaterial<StandardMaterial, GroundExt>;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct GroundExt {
    /// Cushion moss, as linear albedo, and its OpenGL normal map (`tools/ground_detail.py`).
    #[texture(100)]
    #[sampler(101)]
    pub moss: Handle<Image>,
    #[texture(102)]
    pub moss_normal: Handle<Image>,
    /// The koi pond, for dimming the daylight that reaches its floor through the water: x its
    /// water level (m), y the deepest ground (m below it) taken as pond floor.
    #[uniform(103)]
    pub pond: Vec4,
    /// World x0, z0, x1, z1 of a box around the pond's rim line; ground outside it is dry.
    #[uniform(104)]
    pub pond_box: Vec4,
    /// Where snow may lie, and the season (`seasons.rs`, which fills both in).
    #[texture(105)]
    #[sampler(106)]
    pub snow_mask: Option<Handle<Image>>,
    #[uniform(107)]
    pub season: crate::seasons::SeasonUniform,
    /// Caustics and rain (`caustics.rs`, `assets/shaders/water_light.wesl`).
    #[storage(110, read_only)]
    pub light: Handle<bevy::render::storage::ShaderBuffer>,
    #[texture(111)]
    #[sampler(112)]
    pub curvature: Handle<Image>,
    #[texture(113, sample_type = "float", filterable = false)]
    pub level: Handle<Image>,
    #[texture(114)]
    #[sampler(115)]
    pub stream: Handle<Image>,
    /// The rain's cover map and wetness (`rain.rs`, `assets/shaders/rain_cover.wesl`), filled
    /// in by `rain::lend_cover`.
    #[uniform(116)]
    pub rain_area: Vec4,
    #[uniform(116)]
    pub rain_state: Vec4,
    #[texture(117)]
    #[sampler(118)]
    pub cover: Option<Handle<Image>>,
}

/// The koi pond's water level and a box around its rim line, for `GroundExt`; far below the
/// world when there is no pond.
fn pond_bounds(frame: Option<&crate::pond::PondFrame>) -> (Vec4, Vec4) {
    let Some(f) = frame else {
        return (Vec4::new(-1e4, 0.0, 0.0, 0.0), Vec4::ZERO);
    };
    let b = &f.basin;
    let rim = b.margin * 0.55;
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for i in 0..=16 {
        for j in 0..=8 {
            let u = -rim + (b.len + 2.0 * rim) * i as f32 / 16.0;
            let v = -rim + (b.depth + 2.0 * rim) * j as f32 / 8.0;
            let (x, _, z) = b.point(u, v, 0.0);
            lo = lo.min(Vec2::new(x, z));
            hi = hi.max(Vec2::new(x, z));
        }
    }
    (
        Vec4::new(f.water, 0.6, 0.0, 0.0),
        Vec4::new(lo.x, lo.y, hi.x, hi.y),
    )
}

impl MaterialExtension for GroundExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/ground_seasons_water_rain2.wesl".into()
    }
    /// Only under `--solari`, which moves the ground to the deferred path (`solari.rs`).
    fn deferred_fragment_shader() -> ShaderRef {
        "shaders/ground_solari.wesl".into()
    }
}

/// Marks the ground meshes, which `moss_ground` moves onto the ground material.
#[derive(Component)]
pub struct GroundSurface;

/// Moves the ground onto its mossy material once, keeping everything the plain one set.
#[allow(clippy::too_many_arguments)]
pub fn moss_ground(
    mut commands: Commands,
    assets: Res<AssetServer>,
    std_mats: Res<Assets<StandardMaterial>>,
    mut ground_mats: ResMut<Assets<GroundMaterial>>,
    found: Query<(Entity, &MeshMaterial3d<StandardMaterial>), With<GroundSurface>>,
    frame: Option<Res<crate::pond::PondFrame>>,
    gpu: Option<Res<GpuWater>>,
    light: Option<Res<crate::caustics::WaterLight>>,
) {
    let (Some(gpu), Some(light)) = (gpu, light) else {
        return;
    };
    let (pond, pond_box) = pond_bounds(frame.as_deref());
    let load = |path: &'static str, srgb: bool| {
        assets
            .load_builder()
            .with_settings(move |s: &mut bevy::image::ImageLoaderSettings| {
                s.is_srgb = srgb;
                s.sampler =
                    bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
                        address_mode_u: bevy::image::ImageAddressMode::Repeat,
                        address_mode_v: bevy::image::ImageAddressMode::Repeat,
                        ..bevy::image::ImageSamplerDescriptor::linear()
                    });
            })
            .load::<Image>(path)
    };
    for (e, mat) in &found {
        let Some(base) = std_mats.get(&mat.0) else {
            continue;
        };
        let ground = ground_mats.add(ExtendedMaterial {
            base: base.clone(),
            extension: GroundExt {
                moss: load("textures/moss_detail.jpg", true),
                moss_normal: load("textures/moss_normal.jpg", false),
                pond,
                pond_box,
                snow_mask: None,
                season: default(),
                light: light.state.clone(),
                curvature: light.curvature.clone(),
                level: gpu.surface.clone(),
                stream: gpu.flow.clone(),
                rain_area: Vec4::ZERO,
                rain_state: Vec4::ZERO,
                cover: None,
            },
        });
        commands
            .entity(e)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(ground));
    }
}

/// Ground colors: wet cobbles in the channel, darker damp soil at the edge, then bare soil where
/// the bank is too steep or worn for grass, and the grass's own shade under it
/// (`grass::Meadow::ground`).
fn ground_colors(bed: &Bed) -> Vec<[f32; 4]> {
    let noise = ValueNoise::new(7);
    let meadow = crate::grass::Meadow::new(bed);
    let mut out = Vec::with_capacity(bed.nx * bed.nz);
    for k in 0..bed.nz {
        for i in 0..bed.nx {
            let c = k * bed.nx + i;
            let (x, z) = ((i as f32 + 0.5) * bed.dx, (k as f32 + 0.5) * bed.dx);
            let a = bed.across[c];
            let n1 = noise.fbm(x * 4.0, z * 4.0, 3) * 0.5 + 0.5;
            let n2 = noise.fbm(x * 0.8 + 40.0, z * 0.8, 3) * 0.5 + 0.5;
            let cobble = Vec3::new(0.30, 0.27, 0.22).lerp(Vec3::new(0.46, 0.43, 0.38), n1);
            // Wet earth at the waterline, Munsell 10YR 3/2 to 3/3 (very dark grayish brown to
            // dark brown, the moist color of brown loams) in linear light. It was (0.16, 0.13,
            // 0.10), twice as bright and half as saturated, and in shade the channel walls read
            // as blue-gray asphalt.
            let damp = Vec3::new(0.08, 0.056, 0.035);
            let (grass, cover, moss) = meadow.ground(bed, x, z);
            let soil = SOIL.0.lerp(SOIL.1, n2);
            let bank = soil.lerp(grass, cover);
            let t_edge = crate::bed::smoothstep(0.8, 1.15, a);
            let t_bank = crate::bed::smoothstep(1.15, 1.7, a);
            let moss = moss * cover * t_bank;
            let col = cobble.lerp(damp, t_edge).lerp(bank, t_bank);
            let col = col * DETAIL_GAIN;
            out.push([col.x, col.y, col.z, moss]);
        }
    }
    out
}

pub fn spawn_ground(
    commands: &mut Commands,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    bed: &Bed,
) {
    let mut mesh = grid_mesh(bed, &bed.ground, Some(ground_colors(bed)));
    seal_edges(&mut mesh, bed);
    if let Err(e) = mesh.generate_tangents() {
        warn!("ground tangents: {e}");
    }
    commands.spawn((
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(ground_material(assets, 0.9))),
        GroundSurface,
        Name::new("ground"),
    ));
}

/// Height of the land around the simulated strip at (x, z). It continues the strip's edge
/// outward, closes the channel off within a few meters, and rolls up into low hills; inside the
/// strip it sits 0.4 m under the real ground. Shared by the rendered and the acoustic terrain.
pub fn surroundings_height(bed: &Bed, noise: &ValueNoise, x: f32, z: f32) -> f32 {
    let (len, wid) = (bed.length(), bed.width());
    let (cx, cz) = (x.clamp(0.0, len - 0.01), z.clamp(0.0, wid - 0.01));
    let dist = ((x - cx).powi(2) + (z - cz).powi(2)).sqrt();
    let edge = bed.sample(cx, cz);
    // Strictly inside the strip, out of sight under the real ground. A vertex on the strip's
    // edge itself stays at the edge's height: sunk with the inside, it pulled the half-meter
    // strip of land outside it into a ditch along the whole edge, whose sunlit side drew a dark
    // line across the meadow.
    if x > 0.0 && z > 0.0 && x < len && z < wid {
        return edge - 0.4;
    }
    // Ground height at the strip's side edges near x: the meadow level to close the trench to.
    let edge_bank = bed.sample(cx, 0.01).min(bed.sample(cx, wid - 0.01));
    let closed = edge + (edge_bank - edge).max(0.0) * crate::bed::smoothstep(0.0, 4.0, dist);
    let hills = 2.5
        * (noise.fbm(x * 0.03, z * 0.03, 4) * 0.5 + 0.5)
        * crate::bed::smoothstep(2.0, 40.0, dist);
    // A wandering ring of hills around the meadow. Past its crest the land falls away, so the
    // horizon is the crest's soft curve rather than the straight edge of this mesh.
    let crest = 40.0 + 6.0 * noise.fbm(x * 0.02 + 3.0, z * 0.02, 2);
    let rise = (1.2 + 2.2 * (noise.fbm(x * 0.04 + 9.0, z * 0.04, 3) * 0.5 + 0.5))
        * (crate::bed::smoothstep(crest - 20.0, crest, dist)
            - 1.6 * crate::bed::smoothstep(crest + 2.0, 60.0, dist));
    // The rise the stream comes down from: upstream of the strip, about the channel's line, so
    // its source stones sit at the foot of a slope rather than on flat ground.
    let source = if x < 0.0 {
        let across = (z - Bed::shape().center_z(0.0)) / 4.5;
        1.4 * crate::bed::smoothstep(0.0, 4.0, -x) * (-across * across).exp()
    } else {
        0.0
    };
    let h = closed
        + 0.06 * dist
        + hills
        + rise
        + source
        + 0.15 * noise.fbm(x * 0.4, z * 0.4, 2) * crate::bed::smoothstep(0.0, 3.0, dist);
    bed.terraces.iter().fold(h, |h, t| t.apply(x, z, h))
}

/// Land around the simulated strip so the world does not end at the grid edge. It continues the
/// edge heights outward, closes the channel off within a few meters, and rolls up into low hills.
/// Inside the strip it sits under the real ground.
pub fn spawn_surroundings(
    commands: &mut Commands,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    bed: &Bed,
) {
    let (len, wid) = (bed.length(), bed.width());
    let margin = 60.0;
    let step = 0.5;
    let (x0, z0) = (-margin, -margin);
    let nx = ((len + 2.0 * margin) / step) as usize + 1;
    let nz = ((wid + 2.0 * margin) / step) as usize + 1;
    let noise = ValueNoise::new(99);
    let meadow = crate::grass::Meadow::new(bed);
    let mut heights = vec![0.0f32; nx * nz];
    let mut colors = Vec::with_capacity(nx * nz);
    for k in 0..nz {
        for i in 0..nx {
            let (x, z) = (x0 + i as f32 * step, z0 + k as f32 * step);
            let h = surroundings_height(bed, &noise, x, z);
            heights[k * nx + i] = h;
            let n = noise.fbm(x * 0.4 + 7.0, z * 0.4, 3) * 0.5 + 0.5;
            let (grass, cover, moss) = meadow.ground(bed, x, z);
            let c = SOIL.0.lerp(SOIL.1, n).lerp(grass, cover) * DETAIL_GAIN;
            colors.push([c.x, c.y, c.z, moss * cover]);
        }
    }
    let mut positions = Vec::with_capacity(nx * nz);
    for k in 0..nz {
        for i in 0..nx {
            positions.push([
                x0 + i as f32 * step,
                heights[k * nx + i],
                z0 + k as f32 * step,
            ]);
        }
    }
    let normals = grid_normals(nx, nz, step, &heights);
    let mut indices = Vec::with_capacity((nx - 1) * (nz - 1) * 6);
    for k in 0..nz - 1 {
        for i in 0..nx - 1 {
            let a = (k * nx + i) as u32;
            let (b, c) = (a + 1, a + nx as u32);
            indices.extend_from_slice(&[a, c, b, b, c, c + 1]);
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    let world_uvs = positions_uv(&mesh);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, world_uvs.clone());
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, world_uvs);
    mesh.insert_indices(Indices::U32(indices));
    if let Err(e) = mesh.generate_tangents() {
        warn!("surroundings tangents: {e}");
    }
    commands.spawn((
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(ground_material(assets, 0.95))),
        GroundSurface,
        Name::new("surroundings"),
    ));
}

pub fn rock_transform(lib: &RockLibrary, rock: &Rock) -> Transform {
    let k = &lib.kinds[rock.kind];
    let s = rock.scale * k.node_scale;
    let rot = Quat::from_rotation_y(rock.yaw);
    let center = Vec3::new(k.center[0], 0.0, k.center[1]) * s;
    Transform {
        translation: Vec3::from_array(rock.pos) - rot * center,
        rotation: rot,
        scale: Vec3::splat(s),
    }
}

/// One StandardMaterial per Poly Haven rock set, built from its diffuse, OpenGL-style normal and
/// roughness maps (`textures/<id>_{diff,nor_gl,rough}_1k.jpg` beside the glTF).
#[derive(Resource, Default)]
pub struct RockMaterials(pub std::collections::HashMap<String, Handle<StandardMaterial>>);

fn rock_material(
    assets: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
    gltf: &str,
) -> Handle<StandardMaterial> {
    let (dir, id) = rock_set(gltf);
    let linear = |path: String| {
        assets
            .load_builder()
            .with_settings(|s: &mut bevy::image::ImageLoaderSettings| s.is_srgb = false)
            .load::<Image>(path)
    };
    let diff = assets.load(format!("{dir}/textures/{id}_diff_1k.jpg"));
    let normal = linear(format!("{dir}/textures/{id}_nor_gl_1k.jpg"));
    let arm_path = format!("{dir}/textures/{id}_arm_1k.jpg");
    if crate::assets_dir().join(&arm_path).exists() {
        // Packed AO (red), roughness (green), metallic (blue): Bevy's own channel layout.
        let arm = linear(arm_path.clone());
        materials.add(StandardMaterial {
            base_color_texture: Some(diff),
            normal_map_texture: Some(normal),
            metallic_roughness_texture: Some(arm.clone()),
            occlusion_texture: Some(arm),
            metallic: 1.0,
            perceptual_roughness: dry_roughness(&arm_path, 1),
            reflectance: 0.35,
            ..default()
        })
    } else {
        // A grayscale roughness map would also feed metallic (blue), so zero metallic.
        materials.add(StandardMaterial {
            base_color_texture: Some(diff),
            normal_map_texture: Some(normal),
            metallic_roughness_texture: Some(linear(format!("{dir}/textures/{id}_rough_1k.jpg"))),
            metallic: 0.0,
            perceptual_roughness: dry_roughness(&format!("{dir}/textures/{id}_rough_1k.jpg"), 1),
            reflectance: 0.35,
            ..default()
        })
    }
}

pub fn spawn_rock(
    commands: &mut Commands,
    assets: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
    cache: &mut RockMaterials,
    lib: &RockLibrary,
    rock: &Rock,
) -> Entity {
    let k = &lib.kinds[rock.kind];
    let mesh = assets.load(
        GltfAssetLabel::Primitive {
            mesh: k.mesh,
            primitive: 0,
        }
        .from_asset(k.gltf.clone()),
    );
    let mat = cache
        .0
        .entry(k.gltf.clone())
        .or_insert_with(|| rock_material(assets, materials, &k.gltf))
        .clone();
    commands
        .spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            rock_transform(lib, rock),
            RockEntity,
            Name::new(k.name.clone()),
        ))
        .id()
}

/// The garden's stones are the river's rocks turned gray: every vendored rock texture is a warm
/// brown, which reads orange in the low sun beside the raked gravel and the gray basin. Each
/// texture's own mean color is divided out, keeping its luminance and a fifth of its warmth, so
/// the stone stays as light as its scan. A fixed blue multiply (sRGB 0.72, 0.85, 1.0) did this
/// before; it took a third off every stone's luminance, down to an albedo of 0.035 to 0.11 where
/// garden granite and chert run 0.15 to 0.3, and it turned the grayer scans blue.
/// Swaps a spawned rock's material for the grayed one, cached per rock model.
pub fn cool_rock(
    commands: &mut Commands,
    assets: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
    cache: &mut RockMaterials,
    lib: &RockLibrary,
    kind: usize,
    entity: Entity,
) {
    let gltf = &lib.kinds[kind].gltf;
    let mat = cache
        .0
        .entry(format!("cool:{gltf}"))
        .or_insert_with(|| {
            let h = rock_material(assets, materials, gltf);
            let mut m = materials.get(&h).cloned().unwrap_or_default();
            m.base_color = gray_tint(gltf).unwrap_or(Color::linear_rgb(0.48, 0.69, 1.0));
            materials.add(m)
        })
        .clone();
    commands.entity(entity).insert(MeshMaterial3d(mat));
}

/// A texture file's mean color, linear if `srgb`; None if it cannot be read.
fn texture_mean(path: &str, srgb: bool) -> Option<Vec3> {
    let bytes = std::fs::read(crate::assets_dir().join(path)).ok()?;
    let image = Image::from_buffer(
        &bytes,
        bevy::image::ImageType::Extension("jpg"),
        bevy::image::CompressedImageFormats::NONE,
        srgb,
        bevy::image::ImageSampler::Default,
        bevy::asset::RenderAssetUsages::default(),
    )
    .ok()?;
    let data = image.data.as_ref()?;
    let decode = |c: u8| {
        let c = c as f32 / 255.0;
        if !srgb {
            c
        } else if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let mut sum = Vec3::ZERO;
    let mut n = 0.0;
    for px in data.chunks_exact(4).step_by(7) {
        sum += Vec3::new(decode(px[0]), decode(px[1]), decode(px[2]));
        n += 1.0;
    }
    Some(sum / n)
}

/// A rock set's texture directory and id from its glTF path.
fn rock_set(gltf: &str) -> (&str, &str) {
    let dir = gltf.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    (dir, dir.rsplit('/').next().unwrap_or(""))
}

/// The multiply that turns a rock texture gray: the texture's mean linear color divided into its
/// luminance, with a fifth of the color left. None if the texture cannot be read.
fn gray_tint(gltf: &str) -> Option<Color> {
    let (dir, id) = rock_set(gltf);
    let mean = texture_mean(&format!("{dir}/textures/{id}_diff_1k.jpg"), true)?;
    let luma = mean.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    let gray = Vec3::splat(luma) / mean.max(Vec3::splat(1e-4));
    let tint = gray.lerp(Vec3::ONE, 0.2);
    Some(Color::linear_rgb(tint.x, tint.y, tint.z))
}

/// Dry stone's least mean roughness. Two of the scans are glossy for dry rock (rock_07 averages
/// 0.3, rock_09 0.51, where weathered granite and sandstone run 0.7 to 0.95), and a flat one in
/// shade mirrored the blue sky as a navy slab. The wet stones' shader still makes them glossy.
const DRY_ROUGHNESS: f32 = 0.7;

/// The factor that lifts a roughness map's mean to `DRY_ROUGHNESS`, keeping its variation; 1 if
/// it is rough enough or cannot be read.
fn dry_roughness(path: &str, channel: usize) -> f32 {
    texture_mean(path, false)
        .map(|m| m[channel])
        .filter(|&r| r > 0.01)
        .map_or(1.0, |r| (DRY_ROUGHNESS / r).max(1.0))
}

/// Tileable gradient noise: `period` lattice cells across one tile, roughly in [-1, 1].
struct TileNoise {
    period: usize,
    grads: Vec<[f32; 2]>,
}

impl TileNoise {
    fn new(period: usize, rng: &mut Rng) -> Self {
        let grads = (0..period * period)
            .map(|_| {
                let a = rng.range(0.0, std::f32::consts::TAU);
                [a.cos(), a.sin()]
            })
            .collect();
        Self { period, grads }
    }

    /// Sample at tile coordinates (u, v) in [0, 1).
    fn at(&self, u: f32, v: f32) -> f32 {
        let n = self.period as i32;
        let (x, y) = (u * n as f32, v * n as f32);
        let (xi, yi) = (x.floor() as i32, y.floor() as i32);
        let (fx, fy) = (x - xi as f32, y - yi as f32);
        let g = |i: i32, j: i32, dx: f32, dy: f32| {
            let c = self.grads[(j.rem_euclid(n) * n + i.rem_euclid(n)) as usize];
            c[0] * dx + c[1] * dy
        };
        let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let (sx, sy) = (fade(fx), fade(fy));
        let a = g(xi, yi, fx, fy) + (g(xi + 1, yi, fx - 1.0, fy) - g(xi, yi, fx, fy)) * sx;
        let b = g(xi, yi + 1, fx, fy - 1.0)
            + (g(xi + 1, yi + 1, fx - 1.0, fy - 1.0) - g(xi, yi + 1, fx, fy - 1.0)) * sx;
        (a + (b - a) * sy) * 1.4
    }
}

/// Tileable cell edges (Worley F2 - F1 on a `cells` x `cells` jittered grid), 1 on an edge and
/// falling to 0 inside a cell: the lacy network foam forms on fast water.
fn lace(cells: usize, points: &[[f32; 2]], u: f32, v: f32) -> f32 {
    let n = cells as i32;
    let (x, y) = (u * n as f32, v * n as f32);
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (mut f1, mut f2) = (f32::MAX, f32::MAX);
    for j in -1..=1 {
        for i in -1..=1 {
            let (ci, cj) = (xi + i, yi + j);
            let p = points[(cj.rem_euclid(n) * n + ci.rem_euclid(n)) as usize];
            let d = (ci as f32 + p[0] - x).hypot(cj as f32 + p[1] - y);
            if d < f1 {
                f2 = f1;
                f1 = d;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    1.0 - crate::bed::smoothstep(0.0, 0.45, f2 - f1)
}

/// The ripple and foam map the water shader moves with the flow. One tile, with a full mip chain
/// so it fades to its average instead of shimmering in the distance:
/// * rg: slope of a ripple height field (layered gradient noise, warped so no direction or
///   spacing repeats), packed to 0..1;
/// * b: foam lace, cell edges broken up by noise;
/// * a: slow noise the shader uses to stagger the flow cycle from place to place.
///
/// It replaces a sum of 24 sine waves. Those made even, fingerprint-like rings that the flow then
/// dragged into marbled swirls: the oil-sheen look.
pub fn detail_image() -> Image {
    const N: usize = 512;
    let mut rng = Rng::new(0xD37A11);
    let octaves: Vec<(TileNoise, f32)> = [3usize, 6, 12, 24, 48]
        .iter()
        .map(|&p| (TileNoise::new(p, &mut rng), (p as f32).powf(-0.9)))
        .collect();
    let warp = (TileNoise::new(4, &mut rng), TileNoise::new(4, &mut rng));
    let breakup = TileNoise::new(8, &mut rng);
    let slow = TileNoise::new(2, &mut rng);
    const CELLS: usize = 10;
    let points: Vec<[f32; 2]> = (0..CELLS * CELLS)
        .map(|_| [rng.range(0.1, 0.9), rng.range(0.1, 0.9)])
        .collect();

    let mut height = vec![0.0f32; N * N];
    for y in 0..N {
        for x in 0..N {
            let (u, v) = (x as f32 / N as f32, y as f32 / N as f32);
            let (wu, wv) = (u + 0.06 * warp.0.at(u, v), v + 0.06 * warp.1.at(u, v));
            let (wu, wv) = (wu.rem_euclid(1.0), wv.rem_euclid(1.0));
            height[y * N + x] = octaves.iter().map(|(n, amp)| amp * n.at(wu, wv)).sum();
        }
    }
    let mut grad = vec![[0.0f32; 2]; N * N];
    let mut mags = Vec::with_capacity(N * N);
    for y in 0..N {
        for x in 0..N {
            let h = |i: usize, j: usize| height[(j % N) * N + (i % N)];
            let g = [h(x + 1, y) - h(x + N - 1, y), h(x, y + 1) - h(x, y + N - 1)];
            mags.push(g[0].abs().max(g[1].abs()));
            grad[y * N + x] = g;
        }
    }
    mags.sort_by(f32::total_cmp);
    let scale = 1.0 / mags[mags.len() * 99 / 100].max(1e-6);

    let mut level = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let (u, v) = (x as f32 / N as f32, y as f32 / N as f32);
            let g = grad[y * N + x];
            let pack = |a: f32| ((a * scale).clamp(-1.0, 1.0) * 127.5 + 127.5) as u8;
            // Lace broken up by noise, plus soft patches, so it never reads as a regular net.
            let patches = crate::bed::smoothstep(-0.2, 0.6, breakup.at(u, v));
            let foam =
                (lace(CELLS, &points, u, v) * (0.35 + 0.65 * patches)).max(0.6 * patches * patches);
            level.push(pack(g[0]));
            level.push(pack(g[1]));
            level.push((foam * 255.0) as u8);
            level.push(((slow.at(u, v) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8);
        }
    }

    // Mip chain by 2x2 averages: far away, ripples average out to a flat normal.
    let mut data = level.clone();
    let (mut size, mut levels) = (N, 1u32);
    while size > 1 {
        let half = size / 2;
        let mut next = Vec::with_capacity(half * half * 4);
        for y in 0..half {
            for x in 0..half {
                for c in 0..4 {
                    let at = |i: usize, j: usize| level[(j * size + i) * 4 + c] as u32;
                    let sum = at(2 * x, 2 * y)
                        + at(2 * x + 1, 2 * y)
                        + at(2 * x, 2 * y + 1)
                        + at(2 * x + 1, 2 * y + 1);
                    next.push(((sum + 2) / 4) as u8);
                }
            }
        }
        data.extend_from_slice(&next);
        level = next;
        size = half;
        levels += 1;
    }

    let mut img = Image::new(
        Extent3d {
            width: N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data[..N * N * 4].to_vec(),
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.data = Some(data);
    img.texture_descriptor.mip_level_count = levels;
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    img
}

/// The curvature of the ripple map `detail_image` draws, for the caustics under the water
/// (`assets/shaders/water_light.wesl`), and the full scale it is packed to (per texel). One tile
/// of the same size, built from the same noise draws, with a full mip chain:
/// * r: the divergence of the map's slopes (the Laplacian of its height), packed around 0.5;
/// * g: the map's slow noise (its alpha), so the caustics stagger their flow cycle in step with
///   the surface.
pub fn ripple_curvature_image() -> (Image, f32) {
    const N: usize = 512;
    // The same draws, in the same order, as `detail_image` makes before its foam.
    let mut rng = Rng::new(0xD37A11);
    let octaves: Vec<(TileNoise, f32)> = [3usize, 6, 12, 24, 48]
        .iter()
        .map(|&p| (TileNoise::new(p, &mut rng), (p as f32).powf(-0.9)))
        .collect();
    let warp = (TileNoise::new(4, &mut rng), TileNoise::new(4, &mut rng));
    let _breakup = TileNoise::new(8, &mut rng);
    let slow = TileNoise::new(2, &mut rng);

    let mut height = vec![0.0f32; N * N];
    for y in 0..N {
        for x in 0..N {
            let (u, v) = (x as f32 / N as f32, y as f32 / N as f32);
            let (wu, wv) = (u + 0.06 * warp.0.at(u, v), v + 0.06 * warp.1.at(u, v));
            let (wu, wv) = (wu.rem_euclid(1.0), wv.rem_euclid(1.0));
            height[y * N + x] = octaves.iter().map(|(n, amp)| amp * n.at(wu, wv)).sum();
        }
    }
    let at = |i: usize, j: usize| height[(j % N) * N + (i % N)];
    let mut mags = Vec::with_capacity(N * N);
    let mut grad = vec![[0.0f32; 2]; N * N];
    for y in 0..N {
        for x in 0..N {
            let g = [at(x + 1, y) - at(x + N - 1, y), at(x, y + 1) - at(x, y + N - 1)];
            mags.push(g[0].abs().max(g[1].abs()));
            grad[y * N + x] = g;
        }
    }
    mags.sort_by(f32::total_cmp);
    let scale = 1.0 / mags[mags.len() * 99 / 100].max(1e-6);
    // The slopes as the water shader reads them, clamped where the packing clamps them.
    let slope: Vec<[f32; 2]> = grad
        .iter()
        .map(|g| [(g[0] * scale).clamp(-1.0, 1.0), (g[1] * scale).clamp(-1.0, 1.0)])
        .collect();
    let sl = |i: usize, j: usize| slope[(j % N) * N + (i % N)];
    let mut curv = Vec::with_capacity(N * N);
    for y in 0..N {
        for x in 0..N {
            let c = 0.5 * (sl(x + 1, y)[0] - sl(x + N - 1, y)[0])
                + 0.5 * (sl(x, y + 1)[1] - sl(x, y + N - 1)[1]);
            curv.push(c);
        }
    }
    let mut sorted: Vec<f32> = curv.iter().map(|c| c.abs()).collect();
    sorted.sort_by(f32::total_cmp);
    let full = sorted[sorted.len() * 998 / 1000].max(1e-6);

    let mut level = Vec::with_capacity(N * N * 2);
    for y in 0..N {
        for x in 0..N {
            let (u, v) = (x as f32 / N as f32, y as f32 / N as f32);
            let c = (curv[y * N + x] / full).clamp(-1.0, 1.0);
            level.push((c * 127.5 + 127.5) as u8);
            level.push(((slow.at(u, v) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8);
        }
    }
    let mut data = level.clone();
    let (mut size, mut levels) = (N, 1u32);
    while size > 1 {
        let half = size / 2;
        let mut next = Vec::with_capacity(half * half * 2);
        for y in 0..half {
            for x in 0..half {
                for c in 0..2 {
                    let at = |i: usize, j: usize| level[(j * size + i) * 2 + c] as u32;
                    let sum = at(2 * x, 2 * y)
                        + at(2 * x + 1, 2 * y)
                        + at(2 * x, 2 * y + 1)
                        + at(2 * x + 1, 2 * y + 1);
                    next.push(((sum + 2) / 4) as u8);
                }
            }
        }
        data.extend_from_slice(&next);
        level = next;
        size = half;
        levels += 1;
    }
    let mut img = Image::new(
        Extent3d {
            width: N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data[..N * N * 2].to_vec(),
        TextureFormat::Rg8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.data = Some(data);
    img.texture_descriptor.mip_level_count = levels;
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });
    (img, full)
}

/// A gain from the environment for comparisons, `RILL_SSR=0` and the like: 1 if unset.
pub fn env_gain(name: &str) -> f32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0)
}

/// The water surface: a flat grid the vertex shader lifts to the simulated surface.
pub fn spawn_water(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<WaterMaterial>,
    bed: &Bed,
    gpu: &GpuWater,
) {
    let mesh = meshes.add(grid_mesh(bed, &vec![0.0; bed.nx * bed.nz], None));
    let detail = images.add(detail_image());
    let material = materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::srgb(0.55, 0.68, 0.62),
            perceptual_roughness: 0.04,
            reflectance: 0.5,
            specular_transmission: 0.92,
            diffuse_transmission: 0.0,
            thickness: 0.25,
            ior: 1.33,
            attenuation_distance: 0.9,
            attenuation_color: Color::srgb(0.42, 0.55, 0.42),
            ..default()
        },
        extension: WaterExt {
            flow: gpu.flow.clone(),
            surface: gpu.surface.clone(),
            blood: gpu.blood.clone(),
            detail,
            steady: false,
            params: WaterParams {
                // Settings::default() and apply_settings set these at the first frame.
                detail: Vec4::new(1.0 / 1.2, 0.35, 0.8, 1.0),
                extent: Vec4::new(bed.length(), bed.width(), 0.92, 0.2),
                // z: the river's screen-space reflections, on unless `RILL_SSR=0` turns them
                // off to compare.
                white: Vec4::new(1.0, 0.0, env_gain("RILL_SSR"), 0.0),
            },
        },
    });
    commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        // The mesh's own bounds are flat; the surface comes from the solver.
        bevy::camera::visibility::NoFrustumCulling,
        // Clear water casts almost no shadow, and the shadow pass would not see the lifted surface.
        bevy::light::NotShadowCaster,
        Name::new("water"),
    ));
}

#[cfg(test)]
mod edge_tests {
    use super::*;

    /// The land around the strip meets the strip's edge at its own height: no ditch along the
    /// edge, where a row of vertices exactly on it once sank with the inside and drew a dark line
    /// across the meadow.
    #[test]
    fn no_ditch_at_the_strip_edge() {
        let bed = Bed::step_pool(crate::SEED);
        let noise = ValueNoise::new(99);
        let (len, wid) = (bed.length(), bed.width());
        let mut worst: f32 = 0.0;
        let mut x = 0.25;
        while x < len {
            for (on, out) in [((x, 0.0), (x, -0.5)), ((x, wid), (x, wid + 0.5))] {
                let a = surroundings_height(&bed, &noise, on.0, on.1);
                let b = surroundings_height(&bed, &noise, out.0, out.1);
                worst = worst.max(b - a);
            }
            x += 0.5;
        }
        let mut z = 0.25;
        while z < wid {
            for (on, out) in [((0.0, z), (-0.5, z)), ((len, z), (len + 0.5, z))] {
                worst = worst.max(
                    surroundings_height(&bed, &noise, out.0, out.1)
                        - surroundings_height(&bed, &noise, on.0, on.1),
                );
            }
            z += 0.5;
        }
        assert!(
            worst < 0.15,
            "the land drops {worst:.2} m onto the strip's edge"
        );
    }
}
