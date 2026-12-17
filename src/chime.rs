//! A Nambu cast-iron furin (wind bell) under the front eave of the azumaya, facing the pond.
//!
//! The bell hangs on a hemp cord from the beam. Inside it a small iron clapper (zetsu) hangs on a
//! thread from the apex, and below the mouth the thread carries a washi strip (tanzaku) that
//! catches the wind. The motion is a chain of four point masses on string constraints (cord, bell,
//! clapper, strip top, strip bottom), integrated by Verlet at a fixed 600 Hz substep: the wind
//! pushes the strip, the strip pulls the clapper through the thread, and when the clapper reaches
//! the inside wall of the bell it strikes. The strike's speed sets the gain of one of six
//! synthesized rings (`tools/furin.py`), which plays as a one-shot Steam Audio source at the bell.
//!
//! The wind is the garden's one wind (`src/wind.rs`, the field that sways the grass, trees and
//! bamboo), so the bell rings as each gust front reaches the pavilion, plus a little turbulence. Dimensions, partials and the reasons for the choices are in
//! `docs/research/2026-12-14-furin.md`.

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use bevy_seedling::prelude::*;

use crate::{audio, bed::Bed, bed::Rng};

/// Where the cord hangs, in the azumaya's frame: under the front beam, a little off the middle so
/// it does not hide the view down the pond. The beam's underside is 1.885 m above the floor.
const HOOK: Vec3 = Vec3::new(0.38, 1.885 - 0.012, 1.10);
/// The floor of the azumaya sits this far below the spot `pond::azumaya_spot` returns.
const FLOOR_SINK: f32 = 0.08;

const CORD: f32 = 0.55;
/// Bell shape: (depth below the apex, outer radius) in meters, and the wall thickness.
const PROFILE: [(f32, f32); 10] = [
    (0.0, 0.0),
    (0.002, 0.011),
    (0.006, 0.0185),
    (0.012, 0.0245),
    (0.020, 0.0290),
    (0.030, 0.0315),
    (0.040, 0.0325),
    (0.047, 0.0330),
    (0.0505, 0.0338),
    (0.052, 0.0345),
];
const WALL: f32 = 0.0028;
const HEIGHT: f32 = 0.052;
/// The clapper (zetsu): a thin iron disk, its radius, and how far below the apex it hangs. A
/// Nambu zetsu hangs near the lip and nearly fills the mouth, so a swing of about 20 degrees
/// rings it; a 5 mm bead 38 mm down needed 39 degrees and rang only in strong gusts.
const BALL: f32 = 0.011;
const DISK: f32 = 0.003;
const CLAPPER_DEPTH: f32 = 0.044;
/// Thread from the clapper to the strip's top, and the strip's length and width.
const THREAD: f32 = 0.05;
const STRIP: f32 = 0.20;
const STRIP_W: f32 = 0.05;

const BELL_MASS: f32 = 0.12;
/// An iron disk 22 mm across and 3 mm thick: about 9 g.
const CLAPPER_MASS: f32 = 0.009;
const STRIP_MASS: f32 = 0.0012;
/// How much of the clapper's speed into the wall comes back (cast iron ball on a thread).
const RESTITUTION: f32 = 0.45;
/// The sideways flutter's strength against the strip's drag.
const SHED: f32 = 1.0;
const GRAVITY: f32 = 9.81;
const AIR: f32 = 1.2;
/// Fixed physics step, and the most steps in one frame.
const STEP: f32 = 1.0 / 600.0;
const MAX_STEPS: u32 = 40;
/// Impacts slower than this do not sound; a strike cannot repeat sooner than the gap.
const MIN_STRIKE: f32 = 0.05;
const MIN_GAP: f32 = 0.015;
const MAX_LIVE: usize = 6;
const GAIN: f32 = 0.6;
const VARIANTS: usize = 6;

/// Share of the open wind that reaches the bell under the eave.
const SHELTER: f32 = 0.8;

/// The wind at `p` and `t` seconds on the wind's clock, m/s: the garden's breeze and gust fronts
/// (`wind::velocity`), and some turbulence.
pub fn wind(p: Vec3, t: f32) -> Vec3 {
    let field = crate::wind::velocity(p.xz(), crate::wind::drift_at(t));
    let swirl = (t * 0.83 + p.x).sin() * 0.5 + (t * 0.37 + 1.7).sin() * 0.3 + (t * 1.9).sin() * 0.2;
    let open = (field.length() * (1.0 + 0.25 * swirl)).max(0.0);
    // Under the eave, behind the posts and between the bamboo stands, the bell hangs in the
    // roof's lee: the wind there is a fraction of the open meadow's (our estimate).
    let speed = SHELTER * open;
    let yaw = 0.45 * ((t * 0.71).sin() * 0.6 + (t * 0.29 + 2.0).sin() * 0.4);
    let dir = Vec2::from_angle(yaw).rotate(field.xz().normalize_or(crate::wind::DIRECTION));
    Vec3::new(dir.x * speed, 0.15 * swirl * speed, dir.y * speed)
}

/// Radius of the bell's inside at `z` below its apex, or none outside the shell.
fn inner_radius(z: f32) -> Option<f32> {
    if !(WALL..=HEIGHT).contains(&z) {
        return None;
    }
    let k = PROFILE
        .partition_point(|p| p.0 < z)
        .clamp(1, PROFILE.len() - 1);
    let (a, b) = (PROFILE[k - 1], PROFILE[k]);
    let r = a.1 + (b.1 - a.1) * ((z - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    Some(r - WALL)
}

struct Body {
    p: Vec3,
    q: Vec3,
    m: f32,
}

impl Body {
    fn at(p: Vec3, m: f32) -> Self {
        Self { p, q: p, m }
    }
    fn v(&self) -> Vec3 {
        (self.p - self.q) / STEP
    }
}

/// One hit of the clapper on the bell.
#[derive(Clone, Copy)]
pub struct Strike {
    pub speed: f32,
    pub at: Vec3,
}

/// The chime's physics: anchor, bell, clapper, strip top and bottom.
#[derive(Resource)]
pub struct Chime {
    anchor: Vec3,
    bell: Body,
    clapper: Body,
    top: Body,
    bottom: Body,
    t: f32,
    /// Seconds from the chime's clock to the wind's, so the bell feels the gust the grass and
    /// trees show (`swing` sets it each frame).
    air_shift: f32,
    acc: f32,
    last_strike: f32,
    face: Vec3,
    /// Phase of the strip's vortex shedding.
    shed: f32,
    strikes: Vec<Strike>,
}

impl Chime {
    pub fn new(anchor: Vec3) -> Self {
        let bell = anchor - Vec3::Y * CORD;
        let clapper = bell - Vec3::Y * CLAPPER_DEPTH;
        let top = clapper - Vec3::Y * THREAD;
        Self {
            anchor,
            bell: Body::at(bell, BELL_MASS),
            clapper: Body::at(clapper, CLAPPER_MASS),
            top: Body::at(top, STRIP_MASS * 0.5),
            bottom: Body::at(top - Vec3::Y * STRIP, STRIP_MASS * 0.5),
            t: 0.0,
            air_shift: 0.0,
            acc: 0.0,
            last_strike: -1.0,
            face: Vec3::X,
            shed: 0.0,
            strikes: Vec::new(),
        }
    }

    /// Bell axis, pointing down along the cord.
    fn axis(&self) -> Vec3 {
        (self.bell.p - self.anchor).normalize_or(Vec3::NEG_Y)
    }

    /// Advances one fixed step.
    fn step(&mut self) {
        let w = wind(self.anchor, self.t + self.air_shift);
        let g = Vec3::NEG_Y * GRAVITY;
        // Drag: force = 1/2 rho (Cd A) |vr| vr, with vr the wind relative to the body.
        let drag = |b: &Body, cda: f32| {
            let vr = w - b.v();
            0.5 * AIR * cda * vr.length() * vr
        };
        // The strip is flat to the wind but flutters, so its effective area wavers. It is light
        // (1.2 g) next to the drag a 2 m/s breeze puts on it (0.03 N), so in a gust it streams
        // out nearly flat, as a flag does; what rings the bell is the unsteady pull of its flutter
        // and shed vortices on the clapper.
        let flutter = 0.75 + 0.25 * (self.t * 7.3).sin() * (self.t * 3.1).cos();
        let strip_cda = 1.5 * STRIP * STRIP_W * flutter;
        // A flat strip in a stream sheds vortices from its edges, alternately, at a Strouhal
        // number of about 0.17 on its width: a sideways flutter of a few hertz that grows with the
        // wind and shakes the clapper through the thread.
        let rel = w - self.bottom.v();
        let speed = rel.length();
        self.shed += std::f32::consts::TAU * 0.17 * speed / STRIP_W * STEP;
        let side = rel.cross(Vec3::Y).normalize_or(Vec3::X);
        let shake = side * (0.5 * AIR * strip_cda * speed * speed * SHED * self.shed.sin());
        let forces = [
            (drag(&self.bell, 1.0 * 0.0035), 0.8f32),
            (drag(&self.clapper, 0.0002), 1.2),
            (drag(&self.top, strip_cda * 0.5), 0.5),
            (drag(&self.bottom, strip_cda * 0.5) + shake, 0.5),
        ];
        for (b, (f, k)) in [
            &mut self.bell,
            &mut self.clapper,
            &mut self.top,
            &mut self.bottom,
        ]
        .into_iter()
        .zip(forces)
        {
            let a = g + f / b.m;
            let next = b.p + (b.p - b.q) * (-k * STEP).exp() + a * STEP * STEP;
            b.q = b.p;
            b.p = next;
        }
        for _ in 0..8 {
            // Cord: from the fixed hook to the bell.
            pull(&mut self.bell, self.anchor, CORD);
            pull_pair(&mut self.bell, &mut self.clapper, CLAPPER_DEPTH, true);
            pull_pair(&mut self.clapper, &mut self.top, THREAD, true);
            pull_pair(&mut self.top, &mut self.bottom, STRIP, false);
        }
        self.contact();
        self.t += STEP;
    }

    /// The clapper against the inside of the bell.
    fn contact(&mut self) {
        let d = self.axis();
        let rel = self.clapper.p - self.bell.p;
        let z = rel.dot(d);
        let lat = rel - d * z;
        let r = lat.length();
        let Some(inner) = inner_radius(z) else {
            return;
        };
        let wall = inner - BALL;
        if r <= wall || r < 1e-6 {
            return;
        }
        let n = lat / r;
        let vrel = self.clapper.v() - self.bell.v();
        let vn = vrel.dot(n);
        self.clapper.p = self.bell.p + d * z + n * wall;
        if vn <= 0.0 {
            return;
        }
        let (mb, mc) = (self.bell.m, self.clapper.m);
        let dv = (1.0 + RESTITUTION) * vn;
        let vc = self.clapper.v() - n * dv * mb / (mb + mc);
        let vb = self.bell.v() + n * dv * mc / (mb + mc);
        self.clapper.q = self.clapper.p - vc * STEP;
        self.bell.q = self.bell.p - vb * STEP;
        if vn > MIN_STRIKE && self.t - self.last_strike > MIN_GAP {
            self.last_strike = self.t;
            self.strikes.push(Strike {
                speed: vn,
                at: self.bell.p + d * (HEIGHT - 0.01),
            });
        }
    }

    /// Runs the fixed steps owed for `dt` seconds.
    pub fn advance(&mut self, dt: f32) {
        self.acc += dt.min(MAX_STEPS as f32 * STEP);
        while self.acc >= STEP {
            self.acc -= STEP;
            self.step();
        }
    }
}

/// Keeps `b` within `len` of the fixed `anchor` (a string pulls, never pushes).
fn pull(b: &mut Body, a: Vec3, len: f32) {
    let d = b.p - a;
    let l = d.length();
    if l > len {
        b.p = a + d / l * len;
    }
}

/// Holds two bodies `len` apart by moving each in proportion to its lightness.
fn pull_pair(a: &mut Body, b: &mut Body, len: f32, string: bool) {
    let d = b.p - a.p;
    let l = d.length();
    if l < 1e-9 || (string && l <= len) {
        return;
    }
    let (wa, wb) = (1.0 / a.m, 1.0 / b.m);
    let corr = d / l * (l - len) / (wa + wb);
    a.p += corr * wa;
    b.p -= corr * wb;
}

#[derive(Component, Clone, Copy, PartialEq)]
pub enum ChimePart {
    Cord,
    Bell,
    Clapper,
    Thread,
    Strip,
}

/// A ring that is playing, for `--audio-check`.
#[derive(Component)]
pub struct ChimeSound;

/// How many strikes the clapper has made and how many rings were played.
#[derive(Resource, Default)]
pub struct ChimeCount {
    pub strikes: u32,
    pub played: u32,
}

#[derive(Resource)]
pub struct ChimeRng(Rng);

/// The hook's place in the world.
pub fn hook_world(bed: &Bed) -> Option<Vec3> {
    let (at, yaw) = crate::pond::azumaya_spot(bed)?;
    Some(at - Vec3::Y * FLOOR_SINK + Quat::from_rotation_y(yaw) * HOOK)
}

/// A camera for the chime itself: (eye, target), from the pond side a little below it.
pub fn chime_view(bed: &Bed) -> Option<(Vec3, Vec3)> {
    let (_, yaw) = crate::pond::azumaya_spot(bed)?;
    let hook = hook_world(bed)?;
    let fwd = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let target = hook - Vec3::Y * (CORD + 0.1);
    Some((target + fwd * 0.9 + Vec3::Y * 0.05, target))
}

fn lathe(segments: usize) -> Mesh {
    // Outer face from the apex down, then the inner face back up.
    let mut prof: Vec<(f32, f32)> = PROFILE.iter().map(|&(z, r)| (r, -z)).collect();
    for &(z, r) in PROFILE.iter().rev() {
        prof.push(((r - WALL).max(0.0), -(z.max(WALL))));
    }
    let n = prof.len();
    let mut pos = Vec::new();
    let mut nor = Vec::new();
    let mut uv = Vec::new();
    for s in 0..=segments {
        let a = s as f32 / segments as f32 * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        for (i, &(r, y)) in prof.iter().enumerate() {
            let prev = prof[i.saturating_sub(1)];
            let next = prof[(i + 1).min(n - 1)];
            let (dr, dy) = (next.0 - prev.0, next.1 - prev.1);
            let l = (dr * dr + dy * dy).sqrt().max(1e-9);
            let (nr, ny) = (-dy / l, dr / l);
            pos.push([r * ca, y, r * sa]);
            nor.push([nr * ca, ny, nr * sa]);
            uv.push([s as f32 / segments as f32, i as f32 / (n - 1) as f32]);
        }
    }
    let mut idx = Vec::new();
    for s in 0..segments {
        for i in 0..n - 1 {
            let a = (s * n + i) as u32;
            let b = a + n as u32;
            idx.extend_from_slice(&[a, a + 1, b, b, a + 1, b + 1]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(idx))
}

/// The tanzaku: a strip hanging from its top edge (local +Y at the top, -Y down the strip), bowed
/// across its width and curling a little toward its tip, vermilion at the top fading to ivory with
/// a touch of celadon at the end.
fn strip_mesh() -> Mesh {
    let (cols, rows) = (5usize, 14usize);
    let vermilion = Color::srgb(0.80, 0.30, 0.20).to_linear();
    let ivory = Color::srgb(0.95, 0.92, 0.84).to_linear();
    let celadon = Color::srgb(0.66, 0.78, 0.66).to_linear();
    let mut pos = Vec::new();
    let mut uv = Vec::new();
    let mut col = Vec::new();
    for j in 0..=rows {
        let s = j as f32 / rows as f32;
        let color = if s < 0.3 {
            vermilion.mix(&ivory, (s / 0.3).powf(0.7))
        } else if s > 0.86 {
            ivory.mix(&celadon, (s - 0.86) / 0.14)
        } else {
            ivory
        };
        for i in 0..=cols {
            let u = i as f32 / cols as f32;
            let x = (u - 0.5) * STRIP_W;
            let bow = 0.006 * (2.0 * u - 1.0).powi(2);
            let curl = 0.012 * s.powi(3);
            pos.push([x, -s * STRIP, bow + curl]);
            uv.push([u, s]);
            col.push(color.to_f32_array());
        }
    }
    let row = cols + 1;
    let mut nor = vec![[0.0f32; 3]; pos.len()];
    let mut idx = Vec::new();
    for j in 0..rows {
        for i in 0..cols {
            let a = (j * row + i) as u32;
            let r = row as u32;
            idx.extend_from_slice(&[a, a + r, a + 1, a + 1, a + r, a + r + 1]);
        }
    }
    for t in idx.chunks(3) {
        let p = |k: u32| Vec3::from(pos[k as usize]);
        let n = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]));
        for &k in t {
            let v = &mut nor[k as usize];
            *v = (Vec3::from(*v) + n).to_array();
        }
    }
    for n in &mut nor {
        *n = Vec3::from(*n).normalize_or(Vec3::Z).to_array();
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
    .with_inserted_indices(Indices::U32(idx))
}

pub fn spawn_chime(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    bed: &Bed,
) {
    let Some(anchor) = hook_world(bed) else {
        return;
    };
    commands.insert_resource(Chime::new(anchor));
    commands.insert_resource(ChimeRng(Rng::new(1214)));
    commands.init_resource::<ChimeCount>();
    // Nambu tekki: cast iron, dark and slightly warm, a little rough.
    let iron = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.205, 0.18),
        metallic: 0.9,
        perceptual_roughness: 0.5,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let hemp = materials.add(StandardMaterial {
        base_color: Color::srgb(0.58, 0.47, 0.31),
        perceptual_roughness: 0.95,
        ..default()
    });
    // Washi: ivory, rough, light passing through it, visible from both sides.
    let washi = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.9,
        reflectance: 0.2,
        diffuse_transmission: 0.45,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let stick = meshes.add(Cylinder::new(1.0, 1.0).mesh().resolution(6));
    let part = |mesh: Handle<Mesh>, mat: Handle<StandardMaterial>, kind: ChimePart, name: &str| {
        (
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            Transform::from_translation(anchor),
            kind,
            Name::new(name.to_string()),
        )
    };
    commands.spawn(part(
        stick.clone(),
        hemp.clone(),
        ChimePart::Cord,
        "furin cord",
    ));
    commands.spawn((
        part(stick, hemp, ChimePart::Thread, "furin thread"),
        NotShadowCaster,
    ));
    commands.spawn(part(
        meshes.add(lathe(28)),
        iron.clone(),
        ChimePart::Bell,
        "furin bell",
    ));
    commands.spawn((
        part(
            meshes.add(Cylinder::new(BALL, DISK).mesh().resolution(20)),
            iron,
            ChimePart::Clapper,
            "furin clapper",
        ),
        NotShadowCaster,
    ));
    commands.spawn((
        part(
            meshes.add(strip_mesh()),
            washi,
            ChimePart::Strip,
            "furin tanzaku",
        ),
        NotShadowCaster,
    ));
}

/// A thin rod from `a` to `b`, of a unit cylinder, `radius` thick.
fn rod(a: Vec3, b: Vec3, radius: f32) -> Transform {
    let d = b - a;
    Transform::from_translation((a + b) * 0.5)
        .with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y)))
        .with_scale(Vec3::new(radius, d.length().max(1e-4), radius))
}

fn one_shot(
    commands: &mut Commands,
    assets: &AssetServer,
    variant: usize,
    gain: f32,
    at: Vec3,
    speed: f64,
) {
    commands.spawn((
        SamplePlayer::new(assets.load(format!("audio/furin_{variant}.ogg"))),
        PlaybackSettings { speed, ..default() },
        audio::spatial(gain),
        Transform::from_translation(at),
        ChimeSound,
        Name::new("furin ring"),
    ));
}

/// Moves the chime in the wind, poses its parts, and rings each strike.
#[allow(clippy::too_many_arguments)]
pub fn swing(
    mut commands: Commands,
    time: Res<Time>,
    air: Res<crate::wind::Wind>,
    assets: Res<AssetServer>,
    mut chime: ResMut<Chime>,
    mut rng: ResMut<ChimeRng>,
    mut count: ResMut<ChimeCount>,
    live: Query<(), With<ChimeSound>>,
    mut parts: Query<(&ChimePart, &mut Transform)>,
) {
    let dt = time.delta_secs();
    chime.air_shift = air.seconds() - dt - chime.t;
    chime.advance(dt);
    let mut live_now = live.iter().count();
    let strikes = std::mem::take(&mut chime.strikes);
    for s in strikes {
        count.strikes += 1;
        if live_now >= MAX_LIVE {
            continue;
        }
        let hardness = (s.speed / 0.2).clamp(0.0, 1.0);
        let pick = (hardness * (VARIANTS - 1) as f32 + rng.0.range(-0.8, 0.8)).round();
        let variant = pick.clamp(0.0, (VARIANTS - 1) as f32) as usize;
        let gain = GAIN * (0.18 + 0.82 * hardness.sqrt());
        let speed = 1.0 + rng.0.range(-0.01, 0.01) as f64;
        one_shot(&mut commands, &assets, variant, gain, s.at, speed);
        count.played += 1;
        live_now += 1;
    }
    // The strip turns broadside to the wind it meets, and wavers a little.
    let wind_now = wind(chime.bottom.p, chime.t + chime.air_shift) - chime.bottom.v();
    let dir = (chime.bottom.p - chime.top.p).normalize_or(Vec3::NEG_Y);
    let flat = wind_now - dir * wind_now.dot(dir);
    if flat.length() > 0.05 {
        let target = flat.normalize();
        let k = 1.0 - (-4.0 * dt).exp();
        chime.face = chime.face.lerp(target, k).normalize_or(target);
    }
    let up = -dir;
    let z = (chime.face - up * chime.face.dot(up)).normalize_or(Vec3::Z);
    let twist = Quat::from_axis_angle(up, 0.2 * (chime.t * 2.3).sin());
    let z = twist * z;
    let x = up.cross(z);
    let strip_rot = Quat::from_mat3(&Mat3::from_cols(x, up, z));
    let axis = chime.axis();
    for (kind, mut tf) in &mut parts {
        match kind {
            ChimePart::Cord => *tf = rod(chime.anchor, chime.bell.p, 0.0012),
            ChimePart::Bell => {
                *tf = Transform::from_translation(chime.bell.p)
                    .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Y, axis))
            }
            ChimePart::Clapper => *tf = Transform::from_translation(chime.clapper.p),
            ChimePart::Thread => *tf = rod(chime.clapper.p, chime.top.p, 0.0005),
            ChimePart::Strip => {
                *tf = Transform::from_translation(chime.top.p).with_rotation(strip_rot)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(minutes: f32, anchor: Vec3) -> (u32, f32, Vec<f32>, u32) {
        let mut c = Chime::new(anchor);
        let (mut n, mut peak, mut speeds, mut in_gust) = (0, 0.0f32, Vec::new(), 0);
        let steps = (minutes * 60.0 / STEP) as u32;
        for i in 0..steps {
            c.step();
            if i % 100 == 0 {
                peak = peak.max((c.bell.p - anchor).xz().length());
            }
            let gusting = crate::wind::gust_field(anchor.xz(), c.t) > 0.25;
            for s in c.strikes.drain(..) {
                n += 1;
                in_gust += u32::from(gusting);
                speeds.push(s.speed);
            }
        }
        (n, peak, speeds, in_gust)
    }

    #[test]
    fn strikes_come_in_gusts_at_a_plausible_rate() {
        let (n, swing, speeds, in_gust) = run(20.0, Vec3::new(10.0, 2.0, 8.0));
        let calm_share = (0..12_000)
            .filter(|i| crate::wind::gust_field(Vec2::new(10.0, 8.0), *i as f32 * 0.1) <= 0.25)
            .count() as f32
            / 12_000.0;
        println!(
            "strikes in a gust: {in_gust} of {n}; the air is gusting {:.0}% of the time",
            (1.0 - calm_share) * 100.0
        );
        let rate = n as f32 / 20.0;
        let mean = speeds.iter().sum::<f32>() / speeds.len().max(1) as f32;
        let max = speeds.iter().cloned().fold(0.0, f32::max);
        let mut winds: Vec<f32> = (0..6000)
            .map(|i| wind(Vec3::new(10.0, 2.0, 8.0), i as f32 * 0.1).length())
            .collect();
        winds.sort_by(|a, b| a.total_cmp(b));
        println!(
            "wind m/s: median {:.2}, p90 {:.2}, p99 {:.2}, max {:.2}",
            winds[3000], winds[5400], winds[5940], winds[5999]
        );
        let loud = speeds.iter().filter(|s| **s > 0.3).count();
        println!("strikes over 0.3 m/s: {loud} of {}", speeds.len());
        println!(
            "furin: {rate:.1} strikes a minute, mean impact {mean:.2} m/s, max {max:.2}, bell swings {swing:.2} m"
        );
        assert!((2.0..120.0).contains(&rate), "{rate} strikes a minute");
        assert!(swing < 0.25, "bell swings {swing} m");
    }

    #[test]
    fn hangs_still_in_still_air_and_stays_inside() {
        let c = Chime::new(Vec3::new(0.0, 2.0, 0.0));
        let d = c.axis();
        let rel = c.clapper.p - c.bell.p;
        let r = (rel - d * rel.dot(d)).length();
        assert!(r < 1e-6);
        let gap = inner_radius(CLAPPER_DEPTH).unwrap() - BALL;
        assert!((0.015..0.035).contains(&gap), "gap {gap}");
    }
}
