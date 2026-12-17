//! Spring rain (haru-same), set by the panel's Rain slider (`Settings::rain`, `--rain N`).
//!
//! * Streaks: one mesh of quads drawn by `assets/shaders/rain_wind_rain2.wesl`, which places and moves
//!   every drop from its index and the clock, in a box that follows the camera, drifting on the
//!   garden's breeze and leaning in a gust (`lean_rain`). Nothing runs on the CPU per drop and
//!   there is no compute pass.
//! * Rings on the water: the river's shader draws its own (`water_water.wesl`, from the Rain
//!   setting in the water material); the koi pond takes each drop as a small disturbance through
//!   `ripple.rs`, like a koi's kiss, so its rings bend the mirror and the refraction alike.
//! * Cover: the pavilion's roof, the bridge, the lanterns' caps, the fence and the trees' crowns
//!   keep rain off what is under them. [`draw_cover`] rasterizes their meshes once, top-down on the
//!   CPU, into a height map (the top of anything solid, the top of the leaves, and how much of the
//!   rain the leaves catch), as Remember Me's top-down rain occlusion map did; the streaks and
//!   every wet surface look it up (`assets/shaders/rain_cover.wesl`).
//! * Wet ground and stones: `caustics.rs` lets the wetness follow the setting, and the ground and
//!   rock shaders darken and gloss with it where the rain reaches. The raked gravel darkens and its
//!   chips glint, the grass blades take a sheen, and the level tops of the stepping stones and
//!   other flat stones hold puddles in their hollows, rung by the drops.
//! * Sound: a bed of rain on leaves and stone everywhere, and drops on water at the pond
//!   (`tools/rain.py`), through the main bus, so the panel's mute silences them.
//! * Clouds: `clouds.rs` has no public way to thicken the sky yet. The hook is `Settings::rain`,
//!   which a cloud lane can read to close the sky as the rain sets in.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use bevy_seedling::prelude::*;

use crate::audio::{Gain, spatial};
use crate::caustics::Wetness;
use crate::gravel::GravelMaterial;
use crate::render::{GroundMaterial, RockMaterial};
use crate::trees::SwayMaterial;
use crate::bed::Rng;
use crate::panel::Settings;
use crate::ripple::{PondClock, PondEvent, PondEventKind, PondEvents};

/// The rain that falls: the Rain setting, except in winter, when `snowfall.rs` falls instead
/// and the slider rests (the two are never drawn together).
pub fn falling(settings: &Settings) -> f32 {
    if settings.season == crate::seasons::Season::Winter {
        0.0
    } else {
        settings.rain
    }
}

/// Streaks in the mesh; the Rain setting draws this share of them.
const STREAKS: u32 = 24_000;
/// The box the streaks fall through, centered on the camera: width and depth, and height (m).
const BOX_WIDTH: f32 = 24.0;
const BOX_HEIGHT: f32 = 12.0;
/// A 2 mm raindrop's terminal speed (m/s; Gunn and Kinzer, 1949).
const FALL_SPEED: f32 = 6.5;
/// A streak's length (m): the fall in 1/25 s, a film camera's motion blur, and its width.
const STREAK_LENGTH: f32 = 0.26;
const STREAK_WIDTH: f32 = 0.0015;
/// The breeze the rain drifts on under the trees (m/s), along the garden's wind (`wind.rs`).
const BREEZE: f32 = 0.65;
/// The extra wind a full gust at the eye leans the streaks by (m/s): about 22 degrees from
/// upright in place of 6.
const GUST_LEAN: f32 = 2.0;
/// Drops ringing the koi pond each second in the heaviest rain. Each takes a slot in the pond's
/// ring list (`ripple::MAX_EVENTS`), so this many keep about four seconds of rings in play.
const POND_DROPS: f32 = 8.0;
/// The sound's gains at full rain: the bed everywhere, and the drops on water by the pond.
const BED_GAIN: f32 = 0.5;
const WATER_GAIN: f32 = 0.9;

#[derive(ShaderType, Debug, Clone, Copy)]
pub struct RainParams {
    /// x: share of the streaks drawn; y: box width (m); z: box height (m); w: fall speed (m/s).
    a: Vec4,
    /// x, z: wind (m/s); y: streak length (m); w: streak width (m).
    b: Vec4,
    /// x, z: the extra wind a gust at the eye adds (m/s); it leans the streaks.
    c: Vec4,
}

impl RainParams {
    fn new(rain: f32) -> Self {
        Self {
            a: Vec4::new(rain, BOX_WIDTH, BOX_HEIGHT, FALL_SPEED),
            b: Vec4::new(
                crate::wind::DIRECTION.x * BREEZE,
                STREAK_LENGTH,
                crate::wind::DIRECTION.y * BREEZE,
                STREAK_WIDTH,
            ),
            c: Vec4::ZERO,
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct RainMaterial {
    #[uniform(0)]
    params: RainParams,
    /// The cover map, as every wet material binds it (`rain_cover.wesl`).
    #[uniform(116)]
    rain_area: Vec4,
    #[uniform(116)]
    rain_state: Vec4,
    #[texture(117)]
    #[sampler(118)]
    cover: Option<Handle<Image>>,
}

impl Material for RainMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/rain_wind_rain2.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/rain_wind_rain2.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
struct Streaks(Handle<RainMaterial>);

#[derive(Component)]
enum RainVoice {
    Bed,
    Water,
}

pub struct RainPlugin;

impl Plugin for RainPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<RainMaterial>::default())
            .add_plugins(MaterialPlugin::<DripMaterial>::default())
            .init_resource::<RainCover>()
            .init_resource::<FoundCover>()
            .add_systems(Startup, spawn_rain)
            .add_systems(
                Update,
                (
                    show_rain,
                    lean_rain.after(show_rain),
                    drop_on_pond,
                    rain_sound,
                    (find_cover, draw_cover, lend_cover, feed_drips).chain(),
                ),
            );
    }
}

/// The streaks' mesh: quad n has its four corners at x = n, y = -1 or 1 across, z = 0 or 1 along.
fn streak_mesh() -> Mesh {
    let mut positions = Vec::with_capacity(STREAKS as usize * 4);
    let mut indices = Vec::with_capacity(STREAKS as usize * 6);
    for n in 0..STREAKS {
        let i = n as f32;
        positions.extend_from_slice(&[[i, -1.0, 0.0], [i, 1.0, 0.0], [i, -1.0, 1.0], [i, 1.0, 1.0]]);
        let b = n * 4;
        indices.extend_from_slice(&[b, b + 1, b + 2, b + 1, b + 3, b + 2]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices))
}

fn spawn_rain(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RainMaterial>>,
    settings: Res<Settings>,
    river: Res<crate::River>,
) {
    let material = materials.add(RainMaterial {
        params: RainParams::new(falling(&settings)),
        rain_area: Vec4::ZERO,
        rain_state: Vec4::ZERO,
        cover: None,
    });
    commands.spawn((
        Mesh3d(meshes.add(streak_mesh())),
        MeshMaterial3d(material.clone()),
        Streaks(material),
        // The vertex shader places every drop; the mesh's own bounds mean nothing.
        bevy::camera::visibility::NoFrustumCulling,
        bevy::light::NotShadowCaster,
        if falling(&settings) > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        },
        Name::new("rain"),
    ));

    commands.spawn((
        RainVoice::Bed,
        SamplePlayer::new(assets.load("audio/rain_bed.ogg")).looping(),
        Gain(0.0),
        sample_effects![VolumeNode {
            volume: Volume::SILENT,
            ..default()
        }],
        Name::new("rain bed"),
    ));
    if let Some((center, _)) = crate::pond::pond_center(&river.bed) {
        commands.spawn((
            RainVoice::Water,
            SamplePlayer::new(assets.load("audio/rain_water.ogg")).looping(),
            spatial(0.0),
            Transform::from_translation(center + Vec3::Y * 0.1),
            Name::new("rain on the pond"),
        ));
    }
}

/// Shows the streaks only while it rains, and passes the setting to their shader.
fn show_rain(
    settings: Res<Settings>,
    mut streaks: Query<(&Streaks, &mut Visibility)>,
    mut materials: ResMut<Assets<RainMaterial>>,
) {
    if !settings.is_changed() {
        return;
    }
    for (s, mut vis) in &mut streaks {
        let want = if falling(&settings) > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != want {
            *vis = want;
        }
        if let Some(mut m) = materials.get_mut(&s.0)
            && m.params.a.x != falling(&settings)
        {
            m.params = RainParams::new(falling(&settings));
        }
    }
}

/// Leans the streaks with the gust at the eye, while it rains.
fn lean_rain(
    settings: Res<Settings>,
    wind: Res<crate::wind::Wind>,
    eye: Query<&GlobalTransform, With<crate::MainCamera>>,
    streaks: Query<&Streaks>,
    mut materials: ResMut<Assets<RainMaterial>>,
) {
    let Some(eye) = eye.iter().next() else { return };
    if falling(&settings) <= 0.0 {
        return;
    }
    let lean = crate::wind::DIRECTION * GUST_LEAN * wind.gust_at(eye.translation());
    for s in &streaks {
        let stale = materials
            .get(&s.0)
            .is_some_and(|m| (m.params.c.xz() - lean).length() > 0.02);
        if stale && let Some(mut m) = materials.get_mut(&s.0) {
            m.params.c = Vec4::new(lean.x, 0.0, lean.y, 0.0);
        }
    }
}

/// Drops ring the koi pond, at random over its water, on the pond's own clock.
fn drop_on_pond(
    settings: Res<Settings>,
    clock: Res<PondClock>,
    frame: Option<Res<crate::pond::PondFrame>>,
    mut events: ResMut<PondEvents>,
    mut state: Local<Option<(f32, f32, Rng)>>,
) {
    let Some(frame) = frame else { return };
    let (last, owed, rng) = state.get_or_insert_with(|| (clock.0, 0.0, Rng::new(0x4A1)));
    let dt = (clock.0 - *last).max(0.0);
    *last = clock.0;
    *owed += falling(&settings) * POND_DROPS * dt;
    while *owed >= 1.0 {
        *owed -= 1.0;
        let b = &frame.basin;
        let rim = b.margin * 0.4;
        let u = rng.range(-rim, b.len + rim);
        let v = rng.range(-rim, b.depth + rim);
        let p = crate::pond::world(b, u, v, frame.water);
        events.push(PondEvent {
            at: Vec2::new(p.x, p.z),
            // Spread over the last frame, so drops in one frame do not ring in step.
            time: clock.0 - rng.range(0.0, dt),
            // A koi's kiss is 0.1; a drop's ring reads at the pond's distance from about the same.
            strength: rng.range(0.08, 0.24),
            kind: PondEventKind::Kiss,
        });
    }
}

/// The rain's sound follows the setting: the bed rises a little faster than the rain, as the
/// patter on near leaves fills in.
fn rain_sound(settings: Res<Settings>, mut voices: Query<(&RainVoice, &mut Gain)>) {
    let r = falling(&settings);
    for (voice, mut gain) in &mut voices {
        let want = match voice {
            RainVoice::Bed => BED_GAIN * r.powf(0.7),
            RainVoice::Water => WATER_GAIN * r,
        };
        if (gain.0 - want).abs() > 1e-4 {
            gain.0 = want;
        }
    }
}

// ---- Cover: what keeps the rain off. ----

/// Texels along each side of the cover map: over the garden's 40 m or so, about 4 cm each.
const COVER_TEXELS: usize = 1024;
/// Frames the covering meshes must hold still (none newly loaded) before the map is drawn.
const COVER_SETTLE: u32 = 20;
/// Height (m) the map holds where nothing covers the ground.
const OPEN: f32 = -100.0;
/// Meshes that shed rain, by the name of the entity they hang from.
const ROOFS: [&str; 6] = [
    "bridge",
    "azumaya",
    "stone lantern",
    "fence bay",
    "fence post",
    "shishi-odoshi frame",
];
/// Crowns that catch part of it, by the start of that name.
const CROWNS: [&str; 5] = ["sakura", "maple", "garden pine", "bamboo", "karikomi"];
/// Parts under those that keep no rain off (glow, water, flames).
const NOT_COVER: [&str; 7] = [
    "halo",
    "reflection",
    "flame",
    "candle",
    "water",
    "stream",
    "droplet",
];
/// The share of the rain a crown catches where its leaves close over the sky. A crown of leaf
/// cards drawn solid from above lets through what the cards' cutouts and the gaps between
/// them do, and its leaves drip, so even a closed crown lets some rain through.
const CROWN_CATCH: f32 = 0.8;
/// Texels a crown's cover is softened over, either side: about 9 cm.
const CROWN_SOFTEN: usize = 2;

/// The cover map, once drawn, and the garden area it spans: x0, z0, then 1 / size along x and z.
#[derive(Resource, Default)]
pub struct RainCover {
    pub image: Option<Handle<Image>>,
    pub area: Vec4,
}

/// How a mesh covers the ground: shedding the rain, or catching part of it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Covers {
    Roof,
    Crown,
}

/// How the drawing of the map waits: meshes with their asset loaded last frame, frames that
/// count has held, and the count the map was drawn from.
#[derive(Default)]
struct Settling {
    loaded: usize,
    still: u32,
    drawn: usize,
}

fn cover_class(names: &[&str]) -> Option<Covers> {
    if names
        .iter()
        .any(|n| NOT_COVER.iter().any(|w| n.contains(w)))
    {
        return None;
    }
    names.iter().find_map(|n| {
        if ROOFS.contains(n) {
            Some(Covers::Roof)
        } else if CROWNS.iter().any(|c| n.starts_with(c)) {
            Some(Covers::Crown)
        } else {
            None
        }
    })
}

/// Sorts each new mesh by what it hangs from: a roof, a crown, or nothing that covers.
fn find_cover(
    added: Query<Entity, Added<Mesh3d>>,
    up: Query<(Option<&Name>, Option<&ChildOf>)>,
    mut found: ResMut<FoundCover>,
) {
    for e in &added {
        let mut names = Vec::new();
        let mut at = Some(e);
        while let Some(x) = at {
            let Ok((name, parent)) = up.get(x) else { break };
            if let Some(n) = name {
                names.push(n.as_str());
            }
            at = parent.map(ChildOf::parent);
        }
        if let Some(c) = cover_class(&names) {
            found.0.push((e, c));
        }
    }
}

/// The covering meshes `find_cover` found.
#[derive(Resource, Default)]
struct FoundCover(Vec<(Entity, Covers)>);

/// Draws the cover map once the covering meshes have loaded and held still, and again if more
/// load later, and sets drip points along the roofs' edges.
#[allow(clippy::too_many_arguments)]
fn draw_cover(
    mut commands: Commands,
    river: Res<crate::River>,
    mut drips: Query<&mut Mesh3d, With<Drips>>,
    mut drip_mats: ResMut<Assets<DripMaterial>>,
    mut all_meshes: ResMut<Assets<Mesh>>,
    found: Res<FoundCover>,
    placed: Query<(&Mesh3d, &GlobalTransform), Without<Drips>>,
    mut state: Local<Settling>,
    mut images: ResMut<Assets<Image>>,
    mut cover: ResMut<RainCover>,
) {
    let meshes = &*all_meshes;
    let loaded = found
        .0
        .iter()
        .filter(|(e, _)| {
            placed
                .get(*e)
                .is_ok_and(|(m, _)| meshes.get(&m.0).is_some())
        })
        .count();
    if loaded != state.loaded {
        state.loaded = loaded;
        state.still = 0;
        return;
    }
    state.still += 1;
    if loaded == 0 || state.still < COVER_SETTLE || loaded == state.drawn {
        return;
    }
    state.drawn = loaded;
    let start = std::time::Instant::now();
    let (mut roofs, mut crowns) = (Vec::new(), Vec::new());
    for (e, class) in &found.0 {
        let Ok((m, at)) = placed.get(*e) else {
            continue;
        };
        let Some(mesh) = meshes.get(&m.0) else {
            continue;
        };
        let out = if *class == Covers::Roof {
            &mut roofs
        } else {
            &mut crowns
        };
        triangles(mesh, &at.affine(), out);
    }
    let Some((texels, area)) = cover_map(&roofs, &crowns, COVER_TEXELS) else {
        return;
    };
    let mut bytes = Vec::with_capacity(texels.len() * 8);
    for t in &texels {
        for v in t {
            bytes.extend_from_slice(&f16_bits(*v).to_le_bytes());
        }
    }
    let size = bevy::render::render_resource::Extent3d {
        width: COVER_TEXELS as u32,
        height: COVER_TEXELS as u32,
        depth_or_array_layers: 1,
    };
    if let Some(h) = &cover.image
        && let Some(mut img) = images.get_mut(h)
    {
        img.data = Some(bytes);
    } else {
        let mut img = Image::new(
            size,
            bevy::render::render_resource::TextureDimension::D2,
            bytes,
            bevy::render::render_resource::TextureFormat::Rgba16Float,
            RenderAssetUsages::default(),
        );
        img.sampler = bevy::image::ImageSampler::Descriptor(
            bevy::image::ImageSamplerDescriptor::linear(),
        );
        cover.image = Some(images.add(img));
    }
    cover.area = area;

    // Drips, where a roof's edge falls away; each lands on what is under it.
    let noise = crate::trees::land_noise();
    let bed = &river.bed;
    let sim = &river.sim;
    let land = |x: f32, z: f32| {
        let mut y = crate::trees::ground_at(bed, &noise, x, z);
        let (i, k) = ((x / sim.dx).floor(), (z / sim.dx).floor());
        if i >= 0.0 && k >= 0.0 && (i as usize) < sim.nx && (k as usize) < sim.nz {
            y = y.max(sim.surface(i as usize, k as usize));
        }
        y
    };
    let sites = eave_sites(&texels, area, COVER_TEXELS, land);
    let drip_mesh = all_meshes.add(drip_mesh(&sites));
    if let Some(mut m) = drips.iter_mut().next() {
        m.0 = drip_mesh;
    } else {
        commands.spawn((
            Mesh3d(drip_mesh),
            MeshMaterial3d(drip_mats.add(DripMaterial { a: Vec4::new(0.0, 9.81, 0.0, 0.0) })),
            Drips,
            bevy::camera::visibility::NoFrustumCulling,
            bevy::light::NotShadowCaster,
            Name::new("rain drips"),
        ));
    }
    info!("rain drips: {} points along the roofs' edges", sites.len());
    info!(
        "rain cover: {} roof and {} crown triangles from {loaded} meshes, {:.1} by {:.1} m, in {:.0} ms",
        roofs.len(),
        crowns.len(),
        1.0 / area.z,
        1.0 / area.w,
        start.elapsed().as_secs_f32() * 1000.0
    );
}

/// The triangles of a triangle-list mesh, placed in the world.
fn triangles(mesh: &Mesh, at: &bevy::math::Affine3A, out: &mut Vec<[Vec3; 3]>) {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return;
    }
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let p: Vec<Vec3> = p
        .iter()
        .map(|v| at.transform_point3(Vec3::from_array(*v)))
        .collect();
    let index: Vec<usize> = match mesh.indices() {
        Some(i) => i.iter().collect(),
        None => (0..p.len()).collect(),
    };
    for t in index.chunks_exact(3) {
        if let (Some(a), Some(b), Some(c)) = (p.get(t[0]), p.get(t[1]), p.get(t[2])) {
            out.push([*a, *b, *c]);
        }
    }
}

/// Calls `hit(i, k, y)` for each cell of an `n` by `n` grid (origin `lo`, cells `cell` wide)
/// whose center a triangle covers seen from above, with the triangle's height there. A triangle
/// smaller than a cell marks the cell under its middle, so fine leaves are not lost.
fn raster(
    tris: &[[Vec3; 3]],
    lo: Vec2,
    cell: Vec2,
    n: usize,
    mut hit: impl FnMut(usize, usize, f32),
) {
    let to_grid = |v: Vec3| (v.xz() - lo) / cell;
    let mark = |g: Vec2, y: f32, hit: &mut dyn FnMut(usize, usize, f32)| {
        if g.x >= 0.0 && g.y >= 0.0 && (g.x as usize) < n && (g.y as usize) < n {
            hit(g.x as usize, g.y as usize, y);
        }
    };
    for t in tris {
        let g = t.map(to_grid);
        let edge = |a: Vec2, b: Vec2, p: Vec2| (b - a).perp_dot(p - a);
        let area = edge(g[0], g[1], g[2]);
        let top = t[0].y.max(t[1].y).max(t[2].y);
        if area.abs() < 1e-6 {
            // Edge-on from above (a wall, a post): its top is what covers.
            for (v, p) in g.iter().zip(t) {
                mark(*v, p.y, &mut hit);
            }
            continue;
        }
        let min = g[0].min(g[1]).min(g[2]);
        let max = g[0].max(g[1]).max(g[2]);
        let (i0, k0) = (
            (min.x - 0.5).ceil().max(0.0) as usize,
            (min.y - 0.5).ceil().max(0.0) as usize,
        );
        let (i1, k1) = (
            ((max.x - 0.5).floor() as isize).min(n as isize - 1),
            ((max.y - 0.5).floor() as isize).min(n as isize - 1),
        );
        let mut any = false;
        for k in k0 as isize..=k1 {
            for i in i0 as isize..=i1 {
                let c = Vec2::new(i as f32 + 0.5, k as f32 + 0.5);
                let w0 = edge(g[1], g[2], c) / area;
                let w1 = edge(g[2], g[0], c) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                    hit(i as usize, k as usize, w0 * t[0].y + w1 * t[1].y + w2 * t[2].y);
                    any = true;
                }
            }
        }
        if !any {
            mark((g[0] + g[1] + g[2]) / 3.0, top, &mut hit);
        }
    }
}

/// The cover map of these roofs and crowns, `n` texels a side over their footprint and a meter
/// round it: per texel, the top of the roofs (m), the top of the crowns (m) and the share of the
/// rain the crowns catch; and the area it spans (x0, z0, 1 / size x, 1 / size z). None when
/// nothing covers.
pub fn cover_map(
    roofs: &[[Vec3; 3]],
    crowns: &[[Vec3; 3]],
    n: usize,
) -> Option<(Vec<[f32; 4]>, Vec4)> {
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for v in roofs.iter().chain(crowns).flatten() {
        lo = lo.min(v.xz());
        hi = hi.max(v.xz());
    }
    if lo.x > hi.x {
        return None;
    }
    lo -= 1.0;
    hi += 1.0;
    let size = hi - lo;
    let cell = size / n as f32;
    let mut roof = vec![OPEN; n * n];
    raster(roofs, lo, cell, n, |i, k, y| {
        let r = &mut roof[k * n + i];
        *r = r.max(y);
    });
    // The crowns on a grid twice as fine, for how much of each texel the leaves cover.
    let m = 2 * n;
    let mut leaf = vec![false; m * m];
    let mut crown = vec![OPEN; n * n];
    raster(crowns, lo, cell * 0.5, m, |i, k, y| {
        leaf[k * m + i] = true;
        let c = &mut crown[(k / 2) * n + i / 2];
        *c = c.max(y);
    });
    let mut catch = vec![0.0f32; n * n];
    for k in 0..n {
        for i in 0..n {
            let at = |di: usize, dk: usize| leaf[(2 * k + dk) * m + 2 * i + di] as u8 as f32;
            catch[k * n + i] = 0.25 * (at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1));
        }
    }
    // Soften the crowns' cover, and spread their top over what it softens onto.
    let catch = blur(&catch, n, CROWN_SOFTEN, |a, b| a + b, 0.0, true);
    let crown = blur(&crown, n, CROWN_SOFTEN, f32::max, OPEN, false);
    let texels = (0..n * n)
        .map(|j| [roof[j], crown[j], catch[j] * CROWN_CATCH, 0.0])
        .collect();
    Some((texels, Vec4::new(lo.x, lo.y, 1.0 / size.x, 1.0 / size.y)))
}

/// A separable box filter of radius `r` over an `n` by `n` grid, folding with `fold` from
/// `start`; `mean` divides by the box's size (a blur), otherwise it is a running fold (a max).
fn blur(
    src: &[f32],
    n: usize,
    r: usize,
    fold: impl Fn(f32, f32) -> f32,
    start: f32,
    mean: bool,
) -> Vec<f32> {
    let pass = |src: &[f32], step: usize, across: usize| -> Vec<f32> {
        let mut out = vec![0.0; n * n];
        for line in 0..n {
            for j in 0..n {
                let mut acc = start;
                let mut count = 0.0;
                for d in j.saturating_sub(r)..=(j + r).min(n - 1) {
                    acc = fold(acc, src[line * across + d * step]);
                    count += 1.0;
                }
                out[line * across + j * step] = if mean { acc / count } else { acc };
            }
        }
        out
    };
    let rows = pass(src, 1, n);
    pass(&rows, n, 1)
}

/// An f32 as the bits of an f16 (truncated; the map's heights need a few millimeters).
fn f16_bits(v: f32) -> u16 {
    let x = v.to_bits();
    let sign = ((x >> 16) & 0x8000) as u16;
    let exp = ((x >> 23) & 0xff) as i32 - 127 + 15;
    let mantissa = ((x & 0x007f_ffff) >> 13) as u16;
    if exp <= 0 {
        sign
    } else if exp >= 31 {
        sign | 0x7bff
    } else {
        sign | ((exp as u16) << 10) | mantissa
    }
}

/// The rain's drift as it falls on the breeze: meters across per meter of fall.
fn drift() -> Vec2 {
    crate::wind::DIRECTION * BREEZE / FALL_SPEED
}

/// The uniforms every wet material binds: the map's area and (wetness, drift, rain falling).
fn cover_uniforms(cover: &RainCover, wet: f32, rain: f32) -> (Vec4, Vec4) {
    let d = drift();
    // The wetness in steps of 1/64, so a material changes about once a second while the
    // garden wets or dries.
    let wet = (wet * 64.0).round() / 64.0;
    (cover.area, Vec4::new(wet, d.x, d.y, rain))
}

/// Lends the cover map, the wetness and the falling rain to every material that wets, when they
/// change: the ground, the stones, the gravel, the grass and the streaks.
#[allow(clippy::too_many_arguments)]
fn lend_cover(
    cover: Res<RainCover>,
    settings: Res<Settings>,
    wetness: Res<Wetness>,
    mut ground: ResMut<Assets<GroundMaterial>>,
    mut rocks: ResMut<Assets<RockMaterial>>,
    mut gravel: ResMut<Assets<GravelMaterial>>,
    mut sway: ResMut<Assets<SwayMaterial>>,
    mut streaks: ResMut<Assets<RainMaterial>>,
) {
    let (area, state) = cover_uniforms(&cover, wetness.0, falling(&settings));
    let image = cover.image.clone();
    macro_rules! lend {
        ($assets:expr, $state:expr) => {{
            let stale: Vec<_> = $assets
                .iter()
                .filter_map(|(id, m)| {
                    let want: Option<Vec4> = $state(m);
                    want.filter(|w| {
                        m.extension.rain_area != area
                            || m.extension.rain_state != *w
                            || m.extension.cover != image
                    })
                    .map(|w| (id, w))
                })
                .collect();
            for (id, w) in stale {
                if let Some(mut m) = $assets.get_mut(id) {
                    m.extension.rain_area = area;
                    m.extension.rain_state = w;
                    m.extension.cover = image.clone();
                }
            }
        }};
    }
    lend!(ground, |_| Some(state));
    lend!(rocks, |_| Some(state));
    lend!(gravel, |_| Some(state));
    // Only the grass of the swaying plants wets; the rest keep the standard look.
    lend!(sway, |m: &SwayMaterial| {
        (m.extension.plant.z == crate::wind::PlantKind::Grass as u32 as f32).then_some(state)
    });
    let stale: Vec<_> = streaks
        .iter()
        .filter(|(_, m)| m.rain_area != area || m.cover != image)
        .map(|(id, _)| id)
        .collect();
    for id in stale {
        if let Some(mut m) = streaks.get_mut(id) {
            m.rain_area = area;
            m.rain_state = state;
            m.cover = image.clone();
        }
    }
}

// ---- Drips from the eaves. ----

/// Drip points along the roofs' edges, at most.
const DRIPS: usize = 900;
/// How far a roof's edge must fall away (m) to drip.
const EDGE_FALL: f32 = 0.25;

/// The drips' material (`assets/shaders/rain_drips.wesl`): x the rain falling, y gravity.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct DripMaterial {
    #[uniform(0)]
    a: Vec4,
}

impl Material for DripMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/rain_drips.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/rain_drips.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
struct Drips;

/// Drip points: for each roof texel whose neighbor two texels out falls away by `EDGE_FALL`,
/// the lip half a texel out from it and the height a drop from there lands at (a lower roof, or
/// `land`), thinned evenly to `DRIPS`.
fn eave_sites(
    texels: &[[f32; 4]],
    area: Vec4,
    n: usize,
    land: impl Fn(f32, f32) -> f32,
) -> Vec<(Vec3, f32)> {
    let cell = Vec2::new(1.0 / area.z, 1.0 / area.w) / n as f32;
    let roof = |i: usize, k: usize| texels[k * n + i][0];
    let mut edges = Vec::new();
    for k in 2..n.saturating_sub(2) {
        for i in 2..n - 2 {
            let h = roof(i, k);
            if h <= OPEN + 1.0 {
                continue;
            }
            for (di, dk) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let below = roof((i as i32 + 2 * di) as usize, (k as i32 + 2 * dk) as usize);
                if below < h - EDGE_FALL {
                    edges.push((i, k, Vec2::new(di as f32, dk as f32), h, below));
                    break;
                }
            }
        }
    }
    let stride = (edges.len() as f32 / DRIPS as f32).max(1.0);
    let mut rng = crate::bed::Rng::new(0xD819);
    let mut out = Vec::new();
    let mut j = 0.0f32;
    while (j as usize) < edges.len() && out.len() < DRIPS {
        let (i, k, out_dir, h, below) = edges[j as usize];
        let at = Vec2::new(area.x, area.y)
            + (Vec2::new(i as f32, k as f32) + 0.5 + out_dir * 0.5) * cell;
        let ground = land(at.x, at.y);
        let lands = if below > OPEN + 1.0 {
            below.max(ground)
        } else {
            ground
        };
        out.push((Vec3::new(at.x, h - 0.01, at.y), lands));
        j += stride * rng.range(0.6, 1.4);
    }
    out
}

/// The drips' mesh: a quad per point, every corner holding the point, where it lands and a seed.
fn drip_mesh(sites: &[(Vec3, f32)]) -> Mesh {
    let mut positions = Vec::with_capacity(sites.len() * 4);
    let mut normals = Vec::with_capacity(sites.len() * 4);
    let mut uvs = Vec::with_capacity(sites.len() * 4);
    let mut indices = Vec::with_capacity(sites.len() * 6);
    let mut rng = crate::bed::Rng::new(0x51DE);
    for (n, (lip, lands)) in sites.iter().enumerate() {
        let seed = rng.range(0.0, 1.0);
        for corner in [[-1.0, 0.0], [1.0, 0.0], [-1.0, 1.0], [1.0, 1.0]] {
            positions.push(lip.to_array());
            normals.push([*lands, seed, 0.0]);
            uvs.push(corner);
        }
        let b = n as u32 * 4;
        indices.extend_from_slice(&[b, b + 1, b + 2, b + 1, b + 3, b + 2]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

/// Passes the falling rain to the drips, and hides them while it is dry.
fn feed_drips(
    settings: Res<Settings>,
    mut drips: Query<(&MeshMaterial3d<DripMaterial>, &mut Visibility), With<Drips>>,
    mut materials: ResMut<Assets<DripMaterial>>,
) {
    let r = falling(&settings);
    for (m, mut vis) in &mut drips {
        let want = if r > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != want {
            *vis = want;
        }
        if materials.get(&m.0).is_some_and(|d| d.a.x != r)
            && let Some(mut d) = materials.get_mut(&m.0)
        {
            d.a.x = r;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every streak index fits a 32-bit float exactly, so the shader reads back the index the
    /// mesh holds.
    #[test]
    fn streak_indices_are_exact() {
        const { assert!(STREAKS < 1 << 24) };
        let mesh = streak_mesh();
        assert_eq!(mesh.count_vertices(), STREAKS as usize * 4);
    }

    /// A 2 m square roof 3 m up covers the texels under it and no others; a crown catches its
    /// share; an empty scene draws no map.
    #[test]
    fn the_cover_map_covers_what_is_over_it() {
        assert!(cover_map(&[], &[], 64).is_none());
        let (a, b, c, d) = (
            Vec3::new(-1.0, 3.0, -1.0),
            Vec3::new(1.0, 3.0, -1.0),
            Vec3::new(1.0, 3.0, 1.0),
            Vec3::new(-1.0, 3.0, 1.0),
        );
        let (map, area) = cover_map(&[[a, b, c], [a, c, d]], &[], 64).unwrap();
        // The map spans the roof and a meter round it: 4 m.
        assert!((1.0 / area.z - 4.0).abs() < 1e-4);
        let at = |x: f32, z: f32| {
            let i = ((x - area.x) * area.z * 64.0) as usize;
            let k = ((z - area.y) * area.w * 64.0) as usize;
            map[k * 64 + i]
        };
        assert!((at(0.0, 0.0)[0] - 3.0).abs() < 1e-4);
        assert_eq!(at(1.5, 0.0)[0], OPEN);
        assert_eq!(at(0.0, 0.0)[2], 0.0);
        let leaves = [[a, b, c], [a, c, d]].map(|t| t.map(|v| v + Vec3::Y));
        let (map, _) = cover_map(&[], &leaves, 64).unwrap();
        let mid = map[32 * 64 + 32];
        assert!((mid[1] - 4.0).abs() < 1e-4);
        assert!((mid[2] - CROWN_CATCH).abs() < 1e-4);
    }

    #[test]
    fn half_floats_round_trip_the_map() {
        assert_eq!(f16_bits(0.0), 0);
        assert_eq!(f16_bits(1.0), 0x3c00);
        assert_eq!(f16_bits(-2.0), 0xc000);
        assert_eq!(f16_bits(OPEN), 0xd640);
    }
}
