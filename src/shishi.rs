//! The shishi-odoshi at the koi pond: a bamboo rocker fed by a thin stream from the kakehi's
//! spout. Water runs down the closed tube, the shifting weight tips it, it pours into the pond,
//! and the empty tube swings back and knocks its tail on a stone, about every twelve seconds.
//!
//! Nothing here is scripted: the rocker's angle, the water in the tube and the outflow come out
//! of `shishi_sim.rs` (a rigid rocker and a 1D shallow-water model along the tube, stepped at a
//! fixed 1 ms). This file steps it by the pond's clock (`ripple::PondClock`, which is a fixed
//! step in scripted runs), draws the rocker, the spout's jet, the water in the mouth and the
//! pour, pushes ring events into the pond where the water lands, and plays the sounds.
//!
//! The models come from `tools/blender/shishiodoshi.py`, the sounds from
//! `tools/shishiodoshi.py`. Knocks and the pour are one-shot positioned sounds at the rocker,
//! spawned at their moment and gone when they finish; a knock's loudness and variant follow the
//! tail's impact speed.

use bevy::{light::NotShadowCaster, prelude::*};
use bevy_seedling::prelude::*;

use crate::{
    audio,
    bed::Bed,
    ripple::{PondClock, PondEvent, PondEventKind, PondEvents},
};

#[path = "shishi_sim.rs"]
mod sim;
use sim::{G, Hit, Landing, Sim};

const KNOCK_GAIN: f32 = 0.7;
const POUR_GAIN: f32 = 0.45;
/// The spout's stream where it lands: in the tube, and on the pond while the tube is tipped.
const FILL_GAIN: f32 = 0.35;
const JET_POND_GAIN: f32 = 0.3;
/// A drip from a droplet falling back into the pond.
const DRIP_GAIN: f32 = 0.12;
/// The air above the water in the closed part of the bore rings as a pipe closed at the water
/// and open at the scoop, `f = c / 4 (L + 0.61 r)`: a bell filter on the stream's sound stands
/// for it, lifting the band by this much with this Q. The pitch climbs as the tube fills.
const RESONANCE_DB: f32 = 9.0;
const RESONANCE_Q: f32 = 5.0;
const SPEED_OF_SOUND: f64 = 343.0;
/// The pond's clock step caps at this, so a stalled frame does not run the sim for seconds.
const MAX_FRAME: f32 = 0.1;
/// Seconds of simulation run before the garden opens, so the first pour comes soon after.
const PREROLL: f64 = 10.0;
/// The knock sounds, softest to hardest, and the impact speeds (m/s of the tail's end) between them.
const KNOCKS: [&str; 4] = [
    "audio/shishi_knock_0.ogg",
    "audio/shishi_knock_1.ogg",
    "audio/shishi_knock_2.ogg",
    "audio/shishi_knock_3.ogg",
];
const KNOCK_EDGES: [f64; 3] = [0.3, 0.65, 1.0];
/// A strike at least this fast (m/s of the tail's end) is a knock; slower ones, such as the
/// rebound a quarter as fast that follows each knock, are ticks.
pub const KNOCK_MIN: f64 = 0.5;
/// Rings along each drawn stream and vertices around each ring.
const JET_RINGS: usize = 16;
const POUR_RINGS: usize = 20;
const SIDES: usize = 12;
/// The droplets in flight at most.
const MAX_DROPS: usize = 64;

#[derive(Component)]
pub struct Rocker {
    frame: Transform,
    /// The pond's surface in the frame, meters above its origin.
    water: f64,
    sim: Sim,
    /// `PondClock` at the last frame, and the sim time owed.
    last: Option<f32>,
    owed: f64,
    pouring: bool,
    /// Seconds to the next ring from the pour and from a jet that misses the tube.
    pour_ring: f32,
    jet_ring: f32,
    hits: u32,
}

/// The water that is drawn: the surface inside the bore (a child of the rocker, in its own
/// frame, so the bamboo hides it except through the scoop), the spout's jet and the pour, each a
/// mesh rebuilt every frame from the sim, and the droplets thrown up where water lands.
#[derive(Resource)]
pub struct ShishiWater {
    bore: Handle<Mesh>,
    jet: Handle<Mesh>,
    pour: Handle<Mesh>,
    drop_mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    drops: Vec<Drop>,
    /// Droplets owed to each source, carried between frames.
    owed: [f32; 3],
    /// Seconds until another drip may play.
    drip_cool: f32,
    seed: u32,
}

/// Which mesh an entity draws.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Water {
    Bore,
    Jet,
    Pour,
}

/// A droplet's entity.
#[derive(Component)]
pub struct Droplet;

struct Drop {
    entity: Entity,
    pos: Vec3,
    vel: Vec3,
    radius: f32,
    /// Seconds left; a droplet also ends where it meets `floor`.
    life: f32,
    floor: f32,
    /// Whether it rings the pond where it lands.
    rings: bool,
}

/// The spout's stream, heard where it lands.
#[derive(Component)]
pub struct ShishiFill;

/// Where the stream's voice is, how loud, and its filter.
type FillVoice = (
    &'static mut Transform,
    &'static mut audio::Gain,
    &'static SampleEffects,
);
type FillOnly = (With<ShishiFill>, Without<Rocker>, Without<Droplet>);

/// A pour or knock that is playing, for `--audio-check`.
#[derive(Component)]
pub struct ShishiSound;

/// How many pours and knocks have played (`ticks` are the soft rebounds).
#[derive(Resource, Default)]
pub struct ShishiCount {
    pub pours: u32,
    pub knocks: u32,
    pub ticks: u32,
}

fn rocker_transform(frame: &Transform, a: f64) -> Transform {
    *frame
        * Transform::from_xyz(0.0, sim::PIVOT_Y as f32, 0.0)
            .with_rotation(Quat::from_rotation_z(a as f32))
}

/// The stone the tail knocks on: one of the scanned garden stones the pond's rim is built from,
/// the most upright of them, set on end under the resting tail with its foot sunk. It was a
/// flattened icosphere colored per vertex, smooth and gray beside the scanned rim stones.
fn spawn_striking_stone(
    commands: &mut Commands,
    assets: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
    rock_mats: &mut crate::render::RockMaterials,
    lib: &crate::rocks::RockLibrary,
    frame: &Transform,
) {
    let upright = |k: usize| {
        let r = &lib.kinds[k];
        (r.y_max - r.y_min) / r.radius
    };
    let Some(kind) = crate::scenery::garden_kinds(lib)
        .into_iter()
        .max_by(|a, b| upright(*a).total_cmp(&upright(*b)))
    else {
        return;
    };
    let k = &lib.kinds[kind];
    let at = frame.transform_point(STONE_AT.with_y(0.0));
    let scale = STONE_RADIUS / k.radius;
    let rock = crate::rocks::Rock {
        kind,
        pos: [at.x, 0.0, at.z],
        yaw: 1.3,
        scale,
    };
    let e = crate::render::spawn_rock(commands, assets, materials, rock_mats, lib, &rock);
    crate::render::cool_rock(commands, assets, materials, rock_mats, lib, kind, e);
    let mut t = crate::render::rock_transform(lib, &rock);
    // Stretched or squashed upright to reach from its sunk foot to just under the tail.
    let tall = (STONE_AT.y + STONE_SINK) / ((k.y_max - k.y_min) * scale);
    t.scale.y *= tall;
    t.translation.y = frame.translation.y + STONE_AT.y - k.y_max * scale * tall;
    commands
        .entity(e)
        .insert(t)
        .remove::<crate::render::RockEntity>()
        .insert((Name::new("shishi-odoshi stone"), crate::render::Mossy(0.35)));
}

/// The point at `s` along the axis and `n` across it, in the frame, at angle `a`.
fn tube_point(a: f64, s: f64, n: f64) -> (f64, f64) {
    let (sa, ca) = a.sin_cos();
    (s * ca - n * sa, sim::PIVOT_Y + s * sa + n * ca)
}

/// The stone the tail strikes, in the frame (glTF axes, meters): its center under the resting
/// tail, its top just below the tail (`tools/blender/shishiodoshi.py`: the tail's end at rest
/// is 0.334 m up and 0.32 m behind the pivot, and the tube is 4.5 cm in radius).
const STONE_AT: Vec3 = Vec3::new(-0.30, 0.289, 0.0);
/// Half the striking stone's width, meters.
const STONE_RADIUS: f32 = 0.14;
/// How deep the striking stone's foot is sunk, meters.
const STONE_SINK: f32 = 0.07;

#[allow(clippy::too_many_arguments)]
pub fn spawn_shishi(
    commands: &mut Commands,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    rock_mats: &mut crate::render::RockMaterials,
    lib: &crate::rocks::RockLibrary,
    bed: &Bed,
) {
    let Some((frame, water)) = crate::pond::shishi_frame(bed) else {
        return;
    };
    commands.init_resource::<ShishiCount>();
    commands.spawn((
        WorldAssetRoot(
            assets.load(GltfAssetLabel::Scene(0).from_asset("models/shishiodoshi/frame.glb")),
        ),
        frame,
        Name::new("shishi-odoshi frame"),
    ));
    spawn_striking_stone(commands, assets, materials, rock_mats, lib, &frame);
    // The sim starts filled for a while, so the garden opens a few seconds before a pour.
    let mut simulation = Sim::new();
    for _ in 0..(PREROLL / sim::DT) as usize {
        simulation.tick();
    }
    let rocker = commands
        .spawn((
            WorldAssetRoot(
                assets.load(GltfAssetLabel::Scene(0).from_asset("models/shishiodoshi/rocker.glb")),
            ),
            rocker_transform(&frame, simulation.a),
            Rocker {
                frame,
                water: (water - frame.translation.y) as f64,
                sim: simulation,
                last: None,
                owed: 0.0,
                pouring: false,
                pour_ring: 0.0,
                jet_ring: 0.0,
                hits: 0,
            },
            Name::new("shishi-odoshi rocker"),
        ))
        .id();
    // Clear water: the transmissive pass refracts what is behind it, as the pond's surface does.
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.04,
        // Water's F0 of 2%.
        reflectance: 0.35,
        specular_transmission: 0.92,
        diffuse_transmission: 0.0,
        thickness: 0.01,
        ior: 1.33,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    // The pool in the bore is seen from above against pale bamboo a few centimeters below: a
    // tint and the sky's reflection read as water there, where the transmission pass's sampling
    // turned the thin sheet to a white mottle.
    let pool = materials.add(StandardMaterial {
        base_color: Color::srgba(0.09, 0.15, 0.13, 0.62),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.03,
        reflectance: 0.5,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let bore = meshes.add(bore_mesh());
    let jet = meshes.add(rope_mesh(JET_RINGS));
    let pour = meshes.add(rope_mesh(POUR_RINGS));
    commands.entity(rocker).with_child((
        Mesh3d(bore.clone()),
        MeshMaterial3d(pool),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        bevy::camera::visibility::NoFrustumCulling,
        Water::Bore,
        Name::new("shishi-odoshi water in the bore"),
    ));
    for (mesh, which, name) in [
        (jet.clone(), Water::Jet, "shishi-odoshi spout jet"),
        (pour.clone(), Water::Pour, "shishi-odoshi pour"),
    ] {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material.clone()),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
            bevy::camera::visibility::NoFrustumCulling,
            which,
            Name::new(name),
        ));
    }
    commands.spawn((
        ShishiFill,
        SamplePlayer::new(assets.load("audio/shishi_fill.ogg")).looping(),
        audio::Gain(0.0),
        sample_effects![
            SvfNode::<2>::from_bell(320.0, Volume::Decibels(0.0), RESONANCE_Q),
            audio::panner(0.0)
        ],
        Transform::from_translation(frame.transform_point(Vec3::new(
            sim::SPOUT[0] as f32,
            sim::PIVOT_Y as f32,
            0.0,
        ))),
        Name::new("shishi-odoshi stream"),
    ));
    commands.insert_resource(ShishiWater {
        bore,
        jet,
        pour,
        drop_mesh: meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap()),
        material,
        drops: Vec::new(),
        owed: [0.0; 3],
        drip_cool: 0.0,
        seed: 0x5150_0d05,
    });
}

/// A tube of `rings` rings of `SIDES` vertices, its positions set each frame by `set_rope`. The
/// first and last rings are closed by a point, so the stream has round ends.
fn rope_mesh(rings: usize) -> Mesh {
    let n = rings * SIDES + 2;
    let mut idx: Vec<u32> = Vec::new();
    for r in 0..rings - 1 {
        for k in 0..SIDES {
            let (a, b) = ((r * SIDES + k) as u32, (r * SIDES + (k + 1) % SIDES) as u32);
            let (c, d) = (a + SIDES as u32, b + SIDES as u32);
            idx.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    let (start, end) = ((n - 2) as u32, (n - 1) as u32);
    let last = ((rings - 1) * SIDES) as u32;
    for k in 0..SIDES as u32 {
        let k1 = (k + 1) % SIDES as u32;
        idx.extend_from_slice(&[start, k1, k, end, last + k, last + k1]);
    }
    Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; n])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; n])
    .with_inserted_indices(bevy::mesh::Indices::U32(idx))
}

/// One ring of a stream: its center, the unit axes of its cross-section, and its two radii.
struct Ring {
    c: Vec3,
    u: Vec3,
    v: Vec3,
    ru: f32,
    rv: f32,
}

fn set_rope(mesh: &mut Mesh, rings: &[Ring], along: Vec3) {
    let mut pos = Vec::with_capacity(rings.len() * SIDES + 2);
    let mut nor = Vec::with_capacity(rings.len() * SIDES + 2);
    for r in rings {
        for k in 0..SIDES {
            let t = std::f32::consts::TAU * k as f32 / SIDES as f32;
            let (s, c) = t.sin_cos();
            pos.push((r.c + r.u * (c * r.ru) + r.v * (s * r.rv)).to_array());
            nor.push(
                (r.u * (c / r.ru.max(1e-4)) + r.v * (s / r.rv.max(1e-4)))
                    .normalize_or_zero()
                    .to_array(),
            );
        }
    }
    let (first, last) = (&rings[0], &rings[rings.len() - 1]);
    pos.push(first.c.to_array());
    nor.push((-along).to_array());
    pos.push(last.c.to_array());
    nor.push(along.to_array());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nor);
}

/// The water's surface in the bore: two vertices across it at each cell, set by `set_bore`.
fn bore_mesh() -> Mesh {
    let n = sim::N * 2;
    let mut idx: Vec<u32> = Vec::new();
    for i in 0..sim::N as u32 - 1 {
        let (a, b, c, d) = (2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 3);
        idx.extend_from_slice(&[a, c, b, b, c, d]);
    }
    Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; n])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; n])
    .with_inserted_indices(bevy::mesh::Indices::U32(idx))
}

/// Lays the bore's surface on the sim's water, in the rocker's frame (x along the tube from the
/// pivot, y across it, up at rest): at each cell, a chord across the round bore at the water's
/// depth. A dry cell folds onto the floor; a full one onto the roof. Returns whether any is wet.
fn set_bore(mesh: &mut Mesh, s: &Sim) -> bool {
    let up = Vec3::new(s.a.sin() as f32, s.a.cos() as f32, 0.0);
    let mut wet = false;
    let mut pos = Vec::with_capacity(sim::N * 2);
    for i in 0..sim::N {
        let x = sim::cell_s(i) as f32;
        let h = s.depth(i).min(2.0 * sim::RI - 0.002);
        let (y, half) = if h < 0.0015 {
            (-sim::RI as f32 + 0.001, 0.0)
        } else {
            wet = true;
            (
                (-sim::RI + h) as f32,
                (Sim::surface_width(h) * 0.5) as f32 * 0.97,
            )
        };
        pos.push([x, y, -half]);
        pos.push([x, y, half]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![up.to_array(); sim::N * 2]);
    wet
}

fn one_shot(
    commands: &mut Commands,
    assets: &AssetServer,
    path: &'static str,
    gain: f32,
    at: Vec3,
    speed: f64,
) {
    commands.spawn((
        SamplePlayer::new(assets.load(path)),
        PlaybackSettings { speed, ..default() },
        audio::spatial(gain),
        Transform::from_translation(at),
        ShishiSound,
        Name::new(path),
    ));
}

/// The knock for an impact at `speed` m/s: which sound and how loud.
fn knock_for(speed: f64) -> (&'static str, f32) {
    let k = KNOCK_EDGES.iter().filter(|&&e| speed >= e).count();
    let gain = 0.35 + 0.65 * (speed / 1.2).min(1.0).sqrt();
    (KNOCKS[k], KNOCK_GAIN * gain as f32)
}

/// Where a ballistic path from `p0` with velocity `v` (frame meters, y up) meets height `y_end`:
/// the time, or none if it never gets there.
fn fall_time(p0y: f64, vy: f64, y_end: f64) -> Option<f64> {
    let disc = vy * vy + 2.0 * G * (p0y - y_end);
    (disc >= 0.0).then(|| (vy + disc.sqrt()) / G)
}

/// A stream's radius from continuity: `q` m^3/s through a jet moving at `speed`.
fn stream_radius(q: f64, speed: f64) -> f32 {
    ((q / (std::f64::consts::PI * speed.max(0.3))).sqrt() as f32).clamp(0.002, 0.03)
}

/// Step the rocker and its water, draw them, and play what they do.
#[allow(clippy::too_many_arguments)]
pub fn rock(
    mut commands: Commands,
    clock: Res<PondClock>,
    assets: Res<AssetServer>,
    mut events: ResMut<PondEvents>,
    mut rockers: Query<(&mut Rocker, &mut Transform)>,
    mut pieces: Query<(&Water, &mut Visibility)>,
    mut drop_tfs: Query<&mut Transform, (With<Droplet>, Without<Rocker>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    water: Option<ResMut<ShishiWater>>,
    mut fill: Query<FillVoice, FillOnly>,
    mut bells: Query<&mut SvfNode>,
    mut count: ResMut<ShishiCount>,
) {
    let Ok((mut r, mut tf)) = rockers.single_mut() else {
        return;
    };
    let now = clock.0;
    let dt = (now - r.last.unwrap_or(now)).clamp(0.0, MAX_FRAME);
    r.last = Some(now);
    r.owed += dt as f64;
    let mut hits = Vec::new();
    let mut peak_out = 0.0f64;
    while r.owed >= sim::DT {
        r.owed -= sim::DT;
        if let Some(h) = r.sim.tick() {
            hits.push(h);
        }
        peak_out = peak_out.max(r.sim.q_out);
    }
    let a = r.sim.a;
    *tf = rocker_transform(&r.frame, a);
    let frame = r.frame;
    let q_out = r.sim.q_out;

    // Sounds: the pour as the lip starts to run, a knock for each strike of the stone.
    let pivot = frame.transform_point(Vec3::new(-0.3, sim::PIVOT_Y as f32 - 0.1, 0.0));
    let mouth = frame.transform_point(Vec3::new(sim::MOUTH as f32, sim::PIVOT_Y as f32, 0.0));
    if !r.pouring && peak_out > 5.0e-4 {
        r.pouring = true;
        count.pours += 1;
        debug!("shishi-odoshi pours at pond clock {now:.2} s");
        let gain = POUR_GAIN * ((peak_out / 2.0e-3).sqrt().min(1.2) as f32).max(0.5);
        one_shot(
            &mut commands,
            &assets,
            "audio/shishi_dump.ogg",
            gain,
            mouth,
            1.0,
        );
    } else if r.pouring && q_out < 5.0e-5 {
        r.pouring = false;
    }
    for hit in hits {
        let Hit::Stone(v) = hit else { continue };
        if v < 0.04 {
            continue;
        }
        r.hits += 1;
        // A little unevenness in pitch, steady from hit to hit.
        let jitter =
            0.97 + 0.06 * (r.hits.wrapping_mul(2_654_435_761) >> 20 & 0x3ff) as f64 / 1023.0;
        let (path, gain) = knock_for(v);
        if v >= KNOCK_MIN {
            count.knocks += 1;
            debug!("shishi-odoshi knocks at pond clock {now:.2} s, {v:.2} m/s");
        } else {
            count.ticks += 1;
        }
        one_shot(&mut commands, &assets, path, gain, pivot, jitter);
    }

    // Where the pour leaves the lip and lands, and the rings it makes.
    let (sa, ca) = a.sin_cos();
    let (h_last, wet_last, w_now, t_now) = {
        let s = &r.sim;
        (s.depth(sim::N - 1), s.wet_area(sim::N - 1), s.w, s.t)
    };
    let (lx, ly) = tube_point(a, sim::S1, -sim::RI + 0.5 * h_last);
    let exit = (q_out / wet_last.max(1e-5)).clamp(0.4, 6.0);
    let (vx, vy) = (
        exit * ca - w_now * sim::S1 * sa,
        exit * sa + w_now * sim::S1 * ca,
    );
    let pour_t = fall_time(ly, vy, r.water);
    let pouring = q_out > 5.0e-5;
    let mut pour_land = None;
    if let (true, Some(t_end)) = (pouring, pour_t) {
        pour_land =
            Some(frame.transform_point(Vec3::new((lx + vx * t_end) as f32, r.water as f32, 0.0)));
    }
    let (jet_land, jet_end) = sim::jet_path(a, r.water);
    let q_jet = sim::inflow(t_now);
    r.pour_ring -= dt;
    r.jet_ring -= dt;
    if let Some(at) = pour_land
        && q_out > 2.0e-4
        && r.pour_ring <= 0.0
    {
        r.pour_ring = 0.22;
        events.push(PondEvent {
            at: Vec2::new(at.x, at.z),
            time: now,
            strength: (0.1 + 60.0 * q_out as f32).min(0.45),
            kind: PondEventKind::Plop,
        });
    }
    let mut jet_pond = None;
    if let Landing::Pond(x, z) = jet_land {
        let at = frame.transform_point(Vec3::new(x as f32, r.water as f32, z as f32));
        jet_pond = Some(at);
        if r.jet_ring <= 0.0 {
            r.jet_ring = 0.7;
            events.push(PondEvent {
                at: Vec2::new(at.x, at.z),
                time: now,
                strength: 0.05,
                kind: PondEventKind::Plop,
            });
        }
    }

    let Some(mut water) = water else { return };
    let water = &mut *water;

    // The jet, in the frame: from the spout down to the pond, or into the scoop, where it carries
    // on below the tube's top until it meets the water or the bore's floor.
    let jet_at = |t: f64| {
        Vec3::new(
            (sim::SPOUT[0] + sim::JET_V[0] * t) as f32,
            (sim::SPOUT[1] + sim::JET_V[1] * t - 0.5 * G * t * t) as f32,
            (sim::SPOUT[2] + sim::JET_V[2] * t) as f32,
        )
    };
    let jet_vel = |t: f64| {
        Vec3::new(
            sim::JET_V[0] as f32,
            (sim::JET_V[1] - G * t) as f32,
            sim::JET_V[2] as f32,
        )
    };
    let mut jet_t = jet_end;
    let mut jet_tube = None;
    if let Landing::Tube(..) = jet_land {
        for _ in 0..60 {
            let p = jet_at(jet_t);
            let (px, py) = (p.x as f64, p.y as f64 - sim::PIVOT_Y);
            let along = px * ca + py * sa;
            let across = -px * sa + py * ca;
            let i = (((along - sim::S0) / sim::DX).max(0.0) as usize).min(sim::N - 1);
            if across <= -sim::RI + r.sim.depth(i).min(2.0 * sim::RI) {
                break;
            }
            jet_t += 0.002;
        }
        jet_tube = Some(frame.transform_point(jet_at(jet_t)));
    }
    // The stream's sound where it lands, ringing with the air column while it fills the tube.
    if let Ok((mut at, mut gain, effects)) = fill.single_mut() {
        let (place, level) = match (jet_tube, jet_pond) {
            (Some(p), _) => (p, FILL_GAIN),
            (None, Some(p)) => (p, JET_POND_GAIN),
            _ => (at.translation, 0.0),
        };
        at.translation = place;
        audio::set_gain(&mut gain, level * (q_jet / sim::Q_IN) as f32);
        // The closed part of the bore holds air from the water's full section up to the scoop.
        let full = (0..sim::N)
            .filter(|&i| r.sim.depth(i) >= 2.0 * sim::RI - 0.003)
            .map(|i| sim::cell_s(i) + 0.5 * sim::DX)
            .fold(sim::S0, f64::max);
        let air = sim::S_OPEN - full;
        let (hz, lift) = if jet_tube.is_some() && air > 0.01 {
            (
                (SPEED_OF_SOUND / (4.0 * (air + 0.61 * sim::RI))) as f32,
                RESONANCE_DB,
            )
        } else {
            (800.0, 0.0)
        };
        if let Ok(mut bell) = bells.get_effect_mut(effects) {
            if (bell.cutoff_hz - hz).abs() > 1.0 {
                bell.cutoff_hz = hz;
            }
            let want = Volume::Decibels(lift);
            if bell.gain != want {
                bell.gain = want;
            }
        }
    }

    let lateral = frame.rotation * Vec3::Z;
    let rings: Vec<Ring> = (0..JET_RINGS)
        .map(|k| {
            let t = jet_t * k as f64 / (JET_RINGS - 1) as f64;
            let vel = frame.rotation * jet_vel(t);
            let speed = vel.length().max(0.05);
            let along = vel / speed;
            let u = along.cross(Vec3::Y).normalize_or(lateral);
            // Varicose waves ride down a falling stream before it breaks into drops.
            let wave =
                1.0 + 0.09 * (14.0 * now - 90.0 * t as f32).sin() * (t as f32 / 0.12).min(1.0);
            let radius = stream_radius(q_jet, speed as f64) * wave;
            Ring {
                c: frame.transform_point(jet_at(t)),
                u,
                v: along.cross(u),
                ru: radius,
                rv: radius,
            }
        })
        .collect();
    if let Some(mut mesh) = meshes.get_mut(&water.jet) {
        set_rope(
            &mut mesh,
            &rings,
            (frame.rotation * jet_vel(jet_t)).normalize_or(Vec3::NEG_Y),
        );
    }

    // The pour: a sheet as wide as the water over the lip, drawn in by surface tension to a round
    // stream within a few centimeters of the fall.
    let mut pour_shown = false;
    if let (true, Some(t_end)) = (pouring, pour_t) {
        let half = (Sim::surface_width(h_last.max(0.002)) * 0.5) as f32;
        let p0 = Vec3::new(lx as f32, ly as f32, 0.0);
        let rings: Vec<Ring> = (0..POUR_RINGS)
            .map(|k| {
                let t = t_end * k as f64 / (POUR_RINGS - 1) as f64;
                let p = Vec3::new(
                    (lx + vx * t) as f32,
                    (ly + vy * t - 0.5 * G * t * t) as f32,
                    0.0,
                );
                let vel = frame.rotation * Vec3::new(vx as f32, (vy - G * t) as f32, 0.0);
                let speed = vel.length().max(0.05);
                let along = vel / speed;
                let area = (q_out / speed as f64) as f32;
                let round = (area / std::f32::consts::PI).sqrt();
                let fell = p.distance(p0);
                let ru = (round + (half - round).max(0.0) * (-fell / 0.05).exp()).max(round * 0.7);
                let rv = (area / (std::f32::consts::PI * ru)).max(0.0015);
                Ring {
                    c: frame.transform_point(p),
                    u: lateral,
                    v: along.cross(lateral).normalize_or(Vec3::Y),
                    ru: ru.max(0.002),
                    rv,
                }
            })
            .collect();
        if let Some(mut mesh) = meshes.get_mut(&water.pour) {
            let end = rings[rings.len() - 1].c - rings[rings.len() - 2].c;
            set_rope(&mut mesh, &rings, end.normalize_or(Vec3::NEG_Y));
            pour_shown = true;
        }
    }
    let bore_wet = meshes
        .get_mut(&water.bore)
        .is_some_and(|mut mesh| set_bore(&mut mesh, &r.sim));
    for (which, mut vis) in &mut pieces {
        let shown = match which {
            Water::Bore => bore_wet,
            Water::Jet => true,
            Water::Pour => pour_shown,
        };
        let want = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != want {
            *vis = want;
        }
    }

    // Droplets: thrown up by the jet where it lands in the scoop or on the pond, and by the pour.
    let pond_y = frame.translation.y + r.water as f32;
    let up = Vec3::Y;
    let sources = [
        (jet_tube, 10.0, (0.2, 0.5), 0.12, false),
        (jet_pond, 14.0, (0.3, 0.7), 0.25, true),
        (
            pour_land,
            70.0 * (q_out as f32 / 1.5e-3).min(1.5),
            (0.4, 1.1),
            0.5,
            true,
        ),
    ];
    for (k, (at, rate, (lo, hi), spread, rings)) in sources.into_iter().enumerate() {
        let Some(at) = at else {
            water.owed[k] = 0.0;
            continue;
        };
        water.owed[k] += rate * dt;
        while water.owed[k] >= 1.0 {
            water.owed[k] -= 1.0;
            if water.drops.len() >= MAX_DROPS {
                continue;
            }
            let mut rnd = || {
                water.seed ^= water.seed << 13;
                water.seed ^= water.seed >> 17;
                water.seed ^= water.seed << 5;
                (water.seed & 0xffff) as f32 / 65535.0
            };
            let (ang, speed, side, size) = (
                rnd() * std::f32::consts::TAU,
                lo + (hi - lo) * rnd(),
                rnd(),
                rnd(),
            );
            let out = Vec3::new(ang.cos(), 0.0, ang.sin()) * spread * side;
            let vel = up * speed + out;
            let radius = 0.0015 + 0.003 * size * size;
            let floor = if rings { pond_y } else { at.y - 0.02 };
            let entity = commands
                .spawn((
                    Mesh3d(water.drop_mesh.clone()),
                    MeshMaterial3d(water.material.clone()),
                    Transform::from_translation(at).with_scale(Vec3::splat(radius)),
                    NotShadowCaster,
                    Droplet,
                    // Short-lived: keep the wind scan off it, or its insert can land after the despawn.
                    crate::trees::Swept,
                    Name::new("shishi-odoshi droplet"),
                ))
                .id();
            water.drops.push(Drop {
                entity,
                pos: at + up * 0.004,
                vel,
                radius,
                life: 0.8,
                floor,
                rings,
            });
        }
    }
    let mut landed = 0;
    let mut drips: Vec<Vec3> = Vec::new();
    water.drip_cool -= dt;
    let mut cool = water.drip_cool;
    water.drops.retain_mut(|d| {
        d.vel.y -= G as f32 * dt;
        d.pos += d.vel * dt;
        d.life -= dt;
        if d.pos.y <= d.floor || d.life <= 0.0 {
            if d.rings && d.pos.y <= d.floor && landed < 2 && d.radius > 0.003 {
                landed += 1;
                events.push(PondEvent {
                    at: Vec2::new(d.pos.x, d.pos.z),
                    time: now,
                    strength: 0.015,
                    kind: PondEventKind::Plop,
                });
                if cool <= 0.0 {
                    cool = 0.18;
                    drips.push(d.pos);
                }
            }
            commands.entity(d.entity).despawn();
            return false;
        }
        if let Ok(mut t) = drop_tfs.get_mut(d.entity) {
            t.translation = d.pos;
        }
        true
    });
    water.drip_cool = cool;
    for at in drips {
        water.seed = water
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let which = DRIPS[(water.seed >> 24) as usize % DRIPS.len()];
        one_shot(&mut commands, &assets, which, DRIP_GAIN, at, 1.0);
    }
}

/// Single drips (`tools/shishi_sounds.py`).
const DRIPS: [&str; 6] = [
    "audio/shishi_drip_0.ogg",
    "audio/shishi_drip_1.ogg",
    "audio/shishi_drip_2.ogg",
    "audio/shishi_drip_3.ogg",
    "audio/shishi_drip_4.ogg",
    "audio/shishi_drip_5.ogg",
];

/// The rocker's mouth, for the camera that watches it.
pub fn shishi_view(bed: &Bed) -> Option<(Vec3, Vec3)> {
    let (frame, _) = crate::pond::shishi_frame(bed)?;
    let eye = frame.transform_point(Vec3::new(1.0, 1.15, 1.55));
    let target = frame.transform_point(Vec3::new(0.15, 0.35, 0.0));
    Some((eye, target))
}
