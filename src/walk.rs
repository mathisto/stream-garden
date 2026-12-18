//! Walking through the garden as a person: first-person eyes at 1.62 m, a gait with head bob, and
//! the postures of a visitor: sitting on a bench and kneeling at the pond's rim.
//!
//! Walking is the default way to move. WASD walks (Shift is brisk), the right mouse button turns
//! the head, F swaps to the free fly camera and back, and a number key jumps to a reference
//! camera in fly mode. E sits on a bench you stand near (and stands you up again), C kneels
//! anywhere, and C or W rises. There is no physics engine: the feet follow the ground height with
//! a critically damped spring, water slows you with its depth and stops you at mid-thigh or in a
//! current too strong to stand in (`wade.rs`), and tree trunks, lanterns, the pavilion's posts and benches and the bamboo
//! are circles and capsules that push you aside, so you slide along them.
//!
//! The pure parts (gait curve, ground spring, collider slide, the sit curves) sit at the top and
//! are unit-tested; the systems and the world they read are below. Every footfall is sent as a
//! [`Footfall`] message, which `steps.rs` plays as a footstep sound. [`Walker`] is the state other
//! systems read: the posture and the feet.
//!
//! Scripted runs leave the camera to `--cam` and `--view` unless they ask for the walker:
//! `--walk X0,Z0,X1,Z1` walks that line at 1.3 m/s from the first frame (at a fixed 60 steps a
//! second, so `--after N` always lands on the same pose); more points walk on through each, and
//! `--walk-pause S` stands S seconds at each point between the first and the last,
//! `--walk-look DEG` looks DEG below level along the way, and `--pose stand|sit|kneel` starts in
//! that posture at `--view` (or at a default spot for the posture); `--pose bow` stands and
//! bows (`body.rs`).

use bevy::{
    camera_controller::free_camera::FreeCameraState,
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use crate::bed::{Bed, ValueNoise, smoothstep};
use crate::panel::UiState;
use crate::pond::PondWater;
use crate::{Cli, MainCamera, River, trees};

/// Eye height standing, meters: a 1.75 m adult's eyes are about 93% of stature.
pub const EYE_STAND: f32 = 1.62;
/// Eye height kneeling, sitting back on the heels or upright on the knees.
pub const EYE_KNEEL: f32 = 0.9;
/// Eye height above the seat when sitting upright (sitting eye height of a 1.75 m adult).
pub const EYE_SEATED: f32 = 0.78;
/// Walking and brisk speeds, m/s.
const WALK_SPEED: f32 = 1.3;
const BRISK_SPEED: f32 = 2.0;
/// Seconds to sit down, to stand up from a bench, to kneel, and to rise from kneeling.
const SIT_SECONDS: f32 = 1.2;
const RISE_SECONDS: f32 = 1.1;
const KNEEL_SECONDS: f32 = 0.8;
const KNEEL_RISE_SECONDS: f32 = 0.7;
/// Radius of the body for collisions, meters.
const BODY: f32 = 0.18;
/// Mouse look, radians per dot: the same as the free camera's.
const LOOK: f32 = 0.2 / 180.0;
/// How far the head leans out when kneeling, meters.
const KNEEL_LEAN: f32 = 0.2;
/// Comfortable turn of the head from the seat's facing, radians (80 degrees).
const SEAT_YAW: f32 = 1.4;
/// Distance at which the eye is taken to fixate the ground ahead, which sets how far the head
/// pitches to cancel its vertical motion, meters.
const FIXATE: f32 = 3.0;

// ---------------------------------------------------------------------------------------------
// Pure parts
// ---------------------------------------------------------------------------------------------

/// Steps per second at a walking speed: 1.4 Hz at 0.6 m/s to 2.4 Hz at 2.2 m/s, 2.0 Hz at
/// 1.3 m/s (Hirasaki et al. 1999 and the preferred cadence of about 120 steps a minute).
pub fn cadence(speed: f32) -> f32 {
    1.4 + 0.45 * speed
}

/// Meters per step: speed over cadence (0.65 m at 1.3 m/s, 0.87 m at 2 m/s), shortened uphill
/// (`uphill` is the rise over the run, 0 to 0.5): people climb by taking shorter steps.
pub fn step_length(speed: f32, uphill: f32) -> f32 {
    let v = speed.max(0.3);
    v / cadence(v) * (1.0 - 0.8 * uphill.clamp(0.0, 0.5))
}

/// The head's motion over a gait cycle, as offsets from the steady pose.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bob {
    /// Up, meters.
    pub dy: f32,
    /// To the right, meters.
    pub dx: f32,
    /// Roll toward the right shoulder, radians.
    pub roll: f32,
    /// Pitch up, radians: cancels the vertical motion so the gaze stays on the ground ahead.
    pub dpitch: f32,
    /// Yaw left, radians: cancels the sideways motion likewise.
    pub dyaw: f32,
}

/// Vertical amplitude of the head at 1.3 m/s and a full "Head bob" setting, meters (4.4 cm
/// peak to peak: the 4 to 5 cm the center of mass moves at a walk).
const BOB_Y: f32 = 0.022;
/// Sideways amplitude: the head sways about 3.6 cm peak to peak over a stride.
const BOB_X: f32 = 0.018;
/// Roll amplitude, radians (0.4 degrees).
const BOB_ROLL: f32 = 0.007;

/// The head bob at `phase` steps (one step per unit: the left heel strikes at 0, the right at 1)
/// walking at `speed`, scaled by the comfort `amount` (0 off, 1 as measured). Vertical at the
/// step rate, lowest at heel strike and highest at midstance; sideways and roll at the stride
/// rate (half the step rate), toward the stance leg.
pub fn bob(phase: f32, speed: f32, amount: f32) -> Bob {
    let k = (speed / WALK_SPEED).clamp(0.0, 1.6) * amount.clamp(0.0, 1.0);
    let a = std::f32::consts::TAU * phase;
    // A little second harmonic: the rise over the stance leg is rounder than the dip at heel strike.
    let dy = BOB_Y * k * (-a.cos() + 0.12 * (2.0 * a).cos());
    let sway = (0.5 * a).sin();
    let dx = BOB_X * k * sway;
    Bob {
        dy,
        dx,
        roll: -BOB_ROLL * k * sway,
        dpitch: -dy / FIXATE,
        dyaw: -dx / FIXATE,
    }
}

/// One step of a critically damped spring toward `target`, exact for any `dt`: returns the new
/// position and velocity. It reaches the target without overshooting.
pub fn spring(x: f32, v: f32, target: f32, omega: f32, dt: f32) -> (f32, f32) {
    let d = x - target;
    let e = (-omega * dt).exp();
    let t = v + omega * d;
    (target + (d + t * dt) * e, (v - omega * t * dt) * e)
}

/// Something solid in the plan: a capsule from `a` to `b` of radius `r` (a disc when `a == b`).
#[derive(Clone, Copy, Debug)]
pub struct Solid {
    pub a: Vec2,
    pub b: Vec2,
    pub r: f32,
}

impl Solid {
    pub fn disc(c: Vec2, r: f32) -> Self {
        Self { a: c, b: c, r }
    }

    pub fn capsule(a: Vec2, b: Vec2, r: f32) -> Self {
        Self { a, b, r }
    }

    /// The point on the core segment nearest `p`.
    fn nearest(&self, p: Vec2) -> Vec2 {
        let ab = self.b - self.a;
        let len2 = ab.length_squared();
        if len2 < 1e-9 {
            return self.a;
        }
        self.a + ab * ((p - self.a).dot(ab) / len2).clamp(0.0, 1.0)
    }

    /// Where `p` ends up if a body of radius `body` is pushed out of this solid (`p` itself when
    /// clear).
    fn push_out(&self, p: Vec2, body: f32) -> Vec2 {
        let q = self.nearest(p);
        let d = p - q;
        let reach = self.r + body;
        let len = d.length();
        if len >= reach {
            return p;
        }
        let dir = if len > 1e-5 {
            d / len
        } else {
            // Dead center: leave sideways to the segment, or any way for a disc.
            let ab = self.b - self.a;
            if ab.length_squared() > 1e-9 {
                Vec2::new(-ab.y, ab.x).normalize()
            } else {
                Vec2::X
            }
        };
        q + dir * reach
    }
}

/// `p` pushed out of every solid, a few passes so a corner between two settles.
pub fn resolve(p: Vec2, solids: &[Solid], body: f32) -> Vec2 {
    let mut p = p;
    for _ in 0..3 {
        let before = p;
        for s in solids {
            p = s.push_out(p, body);
        }
        if p == before {
            break;
        }
    }
    p
}

/// Moves from `from` by `delta` unless `blocked` says the end is no place to stand; then tries
/// each axis alone, so a wall or a water's edge is slid along rather than stuck to.
pub fn slide(from: Vec2, delta: Vec2, blocked: impl Fn(Vec2) -> bool) -> Vec2 {
    let full = from + delta;
    if !blocked(full) {
        return full;
    }
    let dx = from + Vec2::new(delta.x, 0.0);
    let dz = from + Vec2::new(0.0, delta.y);
    // Try the larger part of the move first.
    let order = if delta.x.abs() >= delta.y.abs() {
        [dx, dz]
    } else {
        [dz, dx]
    };
    order.into_iter().find(|q| !blocked(*q)).unwrap_or(from)
}

/// How far into the sit or the rise a body is: where it is between the standing spot and the
/// seat, how far it has lowered, how far the trunk leans forward, and the head's pitch from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeatBlend {
    /// 0 at the standing spot, 1 over the seat.
    pub travel: f32,
    /// 0 standing, 1 seated.
    pub drop: f32,
    /// Forward lean of the head, meters.
    pub lean: f32,
    /// Pitch of the head from the trunk's lean, radians (negative is down).
    pub pitch: f32,
}

fn bump(x: f32) -> f32 {
    (std::f32::consts::PI * x.clamp(0.0, 1.0)).sin()
}

/// The curve of `p` (0 to 1) through a sit-down or a rise. Sitting: the trunk flexes forward, the
/// body lowers while it moves back over the seat, then settles back against it. Rising: the
/// trunk flexes forward first to carry the weight over the feet, then the body rises and the
/// trunk comes upright (the flexion-momentum and extension phases of sit-to-stand).
pub fn seat_blend(p: f32, rising: bool) -> SeatBlend {
    let p = p.clamp(0.0, 1.0);
    if rising {
        let lean = 0.2 * bump(p / 0.7);
        SeatBlend {
            travel: 1.0 - smoothstep(0.35, 0.95, p),
            drop: 1.0 - smoothstep(0.3, 1.0, p),
            lean,
            pitch: -lean,
        }
    } else {
        let lean = 0.12 * bump(p / 0.55) - 0.03 * bump((p - 0.8) / 0.2);
        SeatBlend {
            travel: smoothstep(0.1, 0.8, p),
            drop: smoothstep(0.25, 0.92, p),
            lean,
            pitch: -1.1 * lean,
        }
    }
}

/// Shortest signed angle from `a` to `b`, radians.
fn angle_diff(a: f32, b: f32) -> f32 {
    let d = (b - a).rem_euclid(std::f32::consts::TAU);
    if d > std::f32::consts::PI {
        d - std::f32::consts::TAU
    } else {
        d
    }
}

/// The yaw (about Y, as the camera uses it) that looks along the plan direction `d`.
fn yaw_of(d: Vec2) -> f32 {
    (-d.x).atan2(-d.y)
}

/// The plan direction a yaw looks along.
fn heading(yaw: f32) -> Vec2 {
    Vec2::new(-yaw.sin(), -yaw.cos())
}

/// The plan direction to the right of a yaw.
fn right_of(yaw: f32) -> Vec2 {
    Vec2::new(yaw.cos(), -yaw.sin())
}

// ---------------------------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Posture {
    /// Moving on foot.
    Walking,
    /// Standing still.
    #[default]
    Standing,
    /// On a bench, or on the way to or from one.
    Sitting,
    /// Kneeling, or on the way down to or up from it.
    Kneeling,
}

/// What the ground is, for footstep sounds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Surface {
    Grass,
    Gravel,
    Stone,
    Wood,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Foot {
    Left,
    Right,
}

/// A foot came down. Nothing plays it yet: footstep sounds can listen for it.
#[allow(dead_code)]
#[derive(Message, Clone, Copy, Debug)]
pub struct Footfall {
    pub pos: Vec3,
    pub surface: Surface,
    pub foot: Foot,
    /// Walking speed at the step, m/s: how hard to play it.
    pub speed: f32,
    /// The way the walker was going, a unit vector in the ground plane (world x, z).
    pub heading: Vec2,
}

/// The "Head bob" slider.
#[derive(Resource, Clone, Copy, PartialEq)]
pub struct WalkSettings {
    /// 0 none, 1 as a person's head moves. The default is half: a flat screen shows the whole
    /// bob without the body's balance to cancel it.
    pub head_bob: f32,
}

impl Default for WalkSettings {
    fn default() -> Self {
        Self { head_bob: 0.5 }
    }
}

/// The walker: read by anything that reacts to a visitor (the koi come to a kneeling one).
#[derive(Resource)]
pub struct Walker {
    /// On foot, not flying.
    pub walking: bool,
    pub posture: Posture,
    /// Where the feet are on the ground. Sitting, the floor under the hips.
    pub feet: Vec3,
    /// The eye, as the camera has it (bob included).
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    /// A line for the HUD: what the next key does.
    pub hint: &'static str,
    ready: bool,
    vel: Vec2,
    speed: f32,
    ground_v: f32,
    phase: f32,
    moving: bool,
    /// 0 standing, 1 kneeling.
    crouch: f32,
    want_kneel: bool,
    settle: (f32, f32),
    seat: Option<Seat>,
    script: Option<(Vec2, Vec2)>,
    /// Points still to walk to after the script's current one, and seconds left standing at it.
    script_next: Vec<Vec2>,
    script_wait: f32,
}

impl Walker {
    /// Walking speed over the ground, m/s, smoothed.
    pub fn speed(&self) -> f32 {
        self.speed
    }

    /// On foot and placed in the world: false while flying, and in scripted runs that did not
    /// ask for the walker.
    pub fn active(&self) -> bool {
        self.walking && self.ready
    }

    /// The gait's phase in steps: the right heel strikes at even values, the left at odd ones.
    pub fn phase(&self) -> f32 {
        self.phase
    }

    /// Velocity over the ground (world x, z), m/s.
    pub fn velocity(&self) -> Vec2 {
        self.vel
    }

    /// 0 standing, 1 kneeling.
    pub fn crouch(&self) -> f32 {
        self.crouch
    }

    /// Where a sit is, and how far into it the body is, for the body's posture (`body.rs`).
    pub fn seat_pose(&self) -> Option<SeatPose> {
        let seat = self.seat.as_ref()?;
        let b = seat_blend(seat.p, seat.rising);
        let yaw = if seat.rising {
            seat.yaw_out
        } else {
            let turn = smoothstep(0.0, 0.45, seat.p);
            seat.start_yaw + angle_diff(seat.start_yaw, seat.yaw_out) * turn
        };
        Some(SeatPose {
            floor: seat.floor,
            drop: b.drop,
            yaw,
        })
    }
}

/// A sit as the body sees it: the floor under the feet (world y), how far down the body is (0
/// standing, 1 seated), and the yaw the trunk faces (the head turns on top of it).
#[derive(Clone, Copy, Debug)]
pub struct SeatPose {
    pub floor: f32,
    pub drop: f32,
    pub yaw: f32,
}

impl Default for Walker {
    fn default() -> Self {
        Self {
            walking: true,
            posture: Posture::Standing,
            feet: Vec3::ZERO,
            eye: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            hint: "",
            ready: false,
            vel: Vec2::ZERO,
            speed: 0.0,
            ground_v: 0.0,
            phase: 0.0,
            moving: false,
            crouch: 0.0,
            want_kneel: false,
            settle: (0.0, 0.0),
            seat: None,
            script: None,
            script_next: Vec::new(),
            script_wait: 0.0,
        }
    }
}

/// A sit in progress, finished, or being undone.
struct Seat {
    /// The hips' spot on the seat, plan.
    sit: Vec2,
    /// The way the person faces, plan unit vector.
    out: Vec2,
    yaw_out: f32,
    /// Seat top, world y.
    top: f32,
    /// Floor under the standing spot.
    floor: f32,
    start_xz: Vec2,
    start_yaw: f32,
    stand_xz: Vec2,
    p: f32,
    rising: bool,
    /// The head's turn from facing out, once seated.
    yaw_off: f32,
}

impl Seat {
    fn done(&self) -> bool {
        self.p >= 1.0
    }
}

/// Scripted posture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pose {
    Stand,
    Sit,
    Kneel,
}

/// `--walk` and `--pose`, read from the command line here so `main.rs` stays small.
#[derive(Resource, Default, Clone)]
struct WalkArgs {
    /// The scripted walk's points, two or more.
    walk: Option<Vec<Vec2>>,
    /// Seconds to stand at each point between the first and the last.
    pause: f32,
    /// The scripted walk's look, degrees below level (`--walk-look`).
    look: Option<f32>,
    pose: Option<Pose>,
}

impl WalkArgs {
    fn from_env() -> Self {
        let mut out = Self::default();
        let mut args = std::env::args().skip(1);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--walk" => {
                    let p: Vec<f32> = args
                        .next()
                        .unwrap_or_default()
                        .split(',')
                        .filter_map(|x| x.parse().ok())
                        .collect();
                    if p.len() >= 4 && p.len().is_multiple_of(2) {
                        out.walk = Some(p.chunks(2).map(|c| Vec2::new(c[0], c[1])).collect());
                    } else {
                        eprintln!("--walk wants pairs of numbers: X0,Z0,X1,Z1[,X2,Z2...]");
                    }
                }
                "--walk-pause" => {
                    out.pause = args.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                }
                "--walk-look" => {
                    out.look = args.next().and_then(|v| v.parse().ok());
                }
                "--pose" => {
                    out.pose = match args.next().as_deref() {
                        Some("stand") => Some(Pose::Stand),
                        Some("sit") => Some(Pose::Sit),
                        Some("kneel") => Some(Pose::Kneel),
                        // A standing bow: the body (`body.rs`) reads the bow itself.
                        Some("bow") => Some(Pose::Stand),
                        _ => {
                            eprintln!("--pose wants stand, sit, kneel or bow");
                            None
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------
// The world the walker reads
// ---------------------------------------------------------------------------------------------

struct Stone {
    c: Vec2,
    r: f32,
    top: f32,
}

struct Bridge {
    center: Vec2,
    across: Vec2,
    along: Vec2,
    /// Height of the deck's ends.
    base: f32,
}

/// Half the bridge's span and the width walkable on its deck (see `tools/blender/bridge.py`:
/// span 5.6 m, rise 0.62 m, deck 1.35 m wide).
const BRIDGE_HALF_SPAN: f32 = 2.8;
const BRIDGE_RISE: f32 = 0.62;
const DECK_HALF: f32 = 0.68;

impl Bridge {
    /// Position along the span and across it.
    fn local(&self, p: Vec2) -> (f32, f32) {
        let d = p - self.center;
        (d.dot(self.across), d.dot(self.along))
    }

    /// Deck height at the arch, which is a half sine over the span.
    pub fn deck_at(&self, s: f32) -> f32 {
        self.base + BRIDGE_RISE * (std::f32::consts::PI * s / (2.0 * BRIDGE_HALF_SPAN)).cos()
    }

    fn on_deck(&self, p: Vec2, margin: f32) -> Option<f32> {
        let (s, w) = self.local(p);
        (s.abs() <= BRIDGE_HALF_SPAN && w.abs() <= DECK_HALF + margin).then(|| self.deck_at(s))
    }
}

struct Pavilion {
    at: Vec2,
    rgt: Vec2,
    fwd: Vec2,
    /// The floor line: the model sits 8 cm under the spot `azumaya_spot` gives.
    floor: f32,
}

impl Pavilion {
    /// Plan point at model (x to the right, z toward the open front).
    fn at_model(&self, mx: f32, mz: f32) -> Vec2 {
        self.at + self.rgt * mx + self.fwd * mz
    }

    fn inside(&self, p: Vec2) -> bool {
        let d = p - self.at;
        d.dot(self.rgt).abs() < crate::pond::AZUMAYA_HALF
            && d.dot(self.fwd).abs() < crate::pond::AZUMAYA_HALF
    }
}

/// A bench: the line along which the hips may sit, which way the sitter faces, and the seat top.
struct Bench {
    a: Vec2,
    b: Vec2,
    out: Vec2,
    top: f32,
    floor: f32,
}

impl Bench {
    fn nearest(&self, p: Vec2) -> Vec2 {
        Solid::capsule(self.a, self.b, 0.0).nearest(p)
    }
}

/// A bench's seat as a solid for cloth to rest on: a capsule round `a`-`b` in the ground's
/// plane, `radius` deep, its top at `top`.
#[derive(Clone, Copy, Debug)]
pub struct SeatSlab {
    pub a: Vec2,
    pub b: Vec2,
    pub radius: f32,
    pub top: f32,
}

#[derive(Resource)]
pub struct WalkWorld {
    solids: Vec<Solid>,
    stones: Vec<Stone>,
    pond: Option<PondWater>,
    bridge: Option<Bridge>,
    pavilion: Option<Pavilion>,
    benches: Vec<Bench>,
    seats: Vec<SeatSlab>,
    noise: ValueNoise,
}

/// Seat top above the pavilion's floor line (`seat_z` 0.42 plus half the 4 cm plank).
const SEAT_TOP: f32 = 0.44;
/// Stepping stones stand this proud of the ground (`scenery::spawn_stepping_stones`).
const STONE_PROUD: f32 = 0.05;

impl WalkWorld {
    fn build(bed: &Bed) -> Self {
        let noise = trees::land_noise();
        let ground = |p: Vec2| trees::ground_at(bed, &noise, p.x, p.y);
        let mut solids = Vec::new();
        // Tree trunks: sakura at scale 0.5 have a 12 cm trunk with the root flare.
        for (base, _, _, scale) in trees::plantings(bed) {
            solids.push(Solid::disc(base.xz(), 0.3 * scale + 0.06));
        }
        for (at, _, _, _) in crate::scenery::maple_spots(bed) {
            solids.push(Solid::disc(at.xz(), 0.16));
        }
        // Lanterns: the kasuga pair by the river, then the snow-viewing one by the pond.
        let flames = crate::scenery::lantern_flames(bed);
        let yukimi = crate::pond::yukimi_spot(bed).is_some();
        for (n, f) in flames.iter().enumerate() {
            let last = yukimi && n + 1 == flames.len();
            solids.push(Solid::disc(f.xz(), if last { 0.3 } else { 0.22 }));
        }
        // The garden pine, and the fence along the garden's back edge.
        solids.push(Solid::disc(
            crate::scenery::garden_xz(-0.9, crate::scenery::GARDEN_V + 0.95),
            0.3,
        ));
        let fence_v = crate::scenery::GARDEN_V + 0.3;
        let fence: Vec<Vec2> = (0..=8)
            .map(|i| {
                let u = -0.35 + (crate::scenery::GARDEN_U + 0.7) * i as f32 / 8.0;
                crate::scenery::garden_xz(u, fence_v)
            })
            .collect();
        for w in fence.windows(2) {
            solids.push(Solid::capsule(w[0], w[1], 0.08));
        }
        // Bamboo: each clump is about 2.6 m long and 1.1 m deep along its model's X.
        for (_, at, yaw, scale) in crate::scenery::bamboo_groves(bed) {
            let along = Vec2::new(yaw.cos(), -yaw.sin());
            solids.push(Solid::capsule(
                at.xz() - along * scale,
                at.xz() + along * scale,
                0.5 * scale,
            ));
        }
        // Clipped shrubs: dense twigs to the ground, so they stop you a little inside their edge.
        for (at, _, r, _) in crate::scenery::karikomi_spots(bed) {
            solids.push(Solid::disc(at.xz(), 0.85 * r));
        }
        // The tsukubai's basin and the shishi-odoshi's stand.
        if let Some(frame) = crate::pond::tsukubai_frame(bed) {
            solids.push(Solid::disc(frame.translation.xz(), 0.32));
        }
        if let Some((frame, _)) = crate::pond::shishi_frame(bed) {
            solids.push(Solid::disc(frame.translation.xz(), 0.3));
        }

        // Stepping stones, and the mae-ishi at the tsukubai.
        let mut stones: Vec<Stone> = crate::scenery::stepping_stones(bed)
            .into_iter()
            .map(|(c, r)| Stone {
                c,
                r,
                top: ground(c) + STONE_PROUD,
            })
            .collect();
        if let Some(frame) = crate::pond::tsukubai_frame(bed) {
            let c = frame.transform_point(Vec3::new(0.56, 0.0, 0.04)).xz();
            stones.push(Stone {
                c,
                r: 0.3,
                top: ground(c) + STONE_PROUD,
            });
        }

        // The bridge: its deck is walkable, its rails are not.
        let bridge = match (
            crate::scenery::bridge_foot(bed, -1.0),
            crate::scenery::bridge_foot(bed, 1.0),
        ) {
            (Some(near), Some(far)) => {
                let center = crate::scenery::bridge_center();
                let across = (far - near).normalize();
                let along = Vec2::new(-across.y, across.x);
                let base = ground(near).max(ground(far));
                for side in [-1.0, 1.0] {
                    let rail = along * (DECK_HALF - 0.02) * side;
                    solids.push(Solid::capsule(
                        center + rail - across * BRIDGE_HALF_SPAN,
                        center + rail + across * BRIDGE_HALF_SPAN,
                        0.05,
                    ));
                }
                Some(Bridge {
                    center,
                    across,
                    along,
                    base,
                })
            }
            _ => None,
        };

        // The pavilion: four posts and three benches.
        let mut benches = Vec::new();
        let mut seats = Vec::new();
        let pavilion = crate::pond::azumaya_spot(bed).map(|(at, yaw)| {
            let p = Pavilion {
                at: at.xz(),
                rgt: Vec2::new(yaw.cos(), -yaw.sin()),
                fwd: Vec2::new(yaw.sin(), yaw.cos()),
                floor: at.y - 0.08,
            };
            let h = crate::pond::AZUMAYA_HALF;
            for (mx, mz) in [(-h, -h), (-h, h), (h, -h), (h, h)] {
                solids.push(Solid::disc(p.at_model(mx, mz), 0.17));
            }
            // Bench seats, 38 cm deep: the back one against the back posts, one on each side.
            let top = p.floor + SEAT_TOP;
            let bench = |a: Vec2, b: Vec2, out: Vec2| Bench {
                a,
                b,
                out,
                top,
                floor: p.floor,
            };
            solids.push(Solid::capsule(
                p.at_model(-1.0, -0.83),
                p.at_model(1.0, -0.83),
                0.19,
            ));
            seats.push(SeatSlab {
                a: p.at_model(-1.0, -0.83),
                b: p.at_model(1.0, -0.83),
                radius: 0.19,
                top,
            });
            benches.push(bench(
                p.at_model(-0.6, -0.83),
                p.at_model(0.6, -0.83),
                p.fwd,
            ));
            for s in [-1.0f32, 1.0] {
                solids.push(Solid::capsule(
                    p.at_model(s * 0.83, -0.63),
                    p.at_model(s * 0.83, 0.9),
                    0.19,
                ));
                seats.push(SeatSlab {
                    a: p.at_model(s * 0.83, -0.63),
                    b: p.at_model(s * 0.83, 0.9),
                    radius: 0.19,
                    top,
                });
                benches.push(bench(
                    p.at_model(s * 0.83, -0.3),
                    p.at_model(s * 0.83, 0.6),
                    -p.rgt * s,
                ));
            }
            p
        });

        Self {
            solids,
            stones,
            pond: crate::pond::pond_water(bed),
            bridge,
            pavilion,
            benches,
            seats,
            noise,
        }
    }

    /// The bench seats, for cloth to rest on.
    pub fn seats(&self) -> &[SeatSlab] {
        &self.seats
    }

    /// Makes room for someone seated at `hips` with their feet at `feet` (the pavilion's guest,
    /// `guest.rs`): a solid `r` round them that the walker walks round, and no place to sit on
    /// a bench within `r` of their hips. A bench cut in two keeps its longer part.
    pub fn seat_guest(&mut self, hips: Vec2, feet: Vec2, r: f32) {
        self.solids.push(Solid::capsule(hips, feet, r));
        for bench in &mut self.benches {
            let ab = bench.b - bench.a;
            let len = ab.length();
            if len < 1e-4 || bench.nearest(hips).distance(hips) > r {
                continue;
            }
            let t = (hips - bench.a).dot(ab) / len;
            let (cut0, cut1) = (t - r, t + r);
            let a = bench.a;
            let dir = ab / len;
            if cut0 >= len - cut1 {
                bench.b = a + dir * cut0.max(0.0);
            } else {
                bench.a = a + dir * cut1.min(len);
            }
        }
    }

    /// The height the feet stand at, at `p`: the bridge's deck, the pavilion's floor, a stepping
    /// stone, or the ground.
    pub fn ground(&self, bed: &Bed, p: Vec2) -> f32 {
        self.floor(bed, p).0
    }

    /// Ground height with the rocks pressed into the river's bed.
    fn terrain(&self, bed: &Bed, p: Vec2) -> f32 {
        let inside = (0.0..bed.length()).contains(&p.x) && (0.0..bed.width()).contains(&p.y);
        if inside {
            bed.sample_top(p.x, p.y)
        } else {
            trees::ground_at(bed, &self.noise, p.x, p.y)
        }
    }

    /// Where the feet stand at `p`: the height and what the ground is.
    fn floor(&self, bed: &Bed, p: Vec2) -> (f32, Surface) {
        if let Some(h) = self.bridge.as_ref().and_then(|b| b.on_deck(p, 0.0)) {
            return (h, Surface::Wood);
        }
        let t = self.terrain(bed, p);
        if let Some(pv) = &self.pavilion
            && pv.inside(p)
        {
            return (t.max(pv.floor), Surface::Wood);
        }
        if let Some(s) = self.stones.iter().find(|s| s.c.distance(p) < s.r) {
            return (t.max(s.top), Surface::Stone);
        }
        let gu = crate::scenery::garden_uv(p.x, p.y);
        let in_garden = (0.0..crate::scenery::GARDEN_U).contains(&gu.x)
            && (0.0..crate::scenery::GARDEN_V).contains(&gu.y);
        let in_channel = {
            let shape = Bed::shape();
            p.x > 0.0
                && p.x < bed.length()
                && (p.y - shape.center_z(p.x)).abs() < shape.half_width(p.x)
        };
        let s = if in_garden || in_channel {
            Surface::Gravel
        } else {
            Surface::Grass
        };
        (t, s)
    }

    /// Whether `p` is water too deep or too fast to wade into (`wade::too_deep`). The bridge's
    /// deck and the stepping stones are dry.
    fn water_blocked(&self, river: &River, p: Vec2) -> bool {
        if self
            .bridge
            .as_ref()
            .is_some_and(|b| b.on_deck(p, 0.15).is_some())
            || self.stones.iter().any(|s| s.c.distance(p) < s.r + 0.1)
        {
            return false;
        }
        let (depth, speed) = self.wading(river, p);
        crate::wade::too_deep(depth, speed)
    }

    /// The water at `p`: its depth over the ground the feet stand on and the current's speed.
    /// Dry ground, the bridge and the stepping stones are (0, 0).
    pub fn wading(&self, river: &River, p: Vec2) -> (f32, f32) {
        if let Some(w) = self.pond.as_ref()
            && w.covers(p.x, p.y, 0.0)
        {
            return ((w.level - self.terrain(&river.bed, p)).max(0.0), 0.0);
        }
        let sim = &river.sim;
        let (i, k) = ((p.x / sim.dx).floor(), (p.y / sim.dx).floor());
        if i < 0.0 || k < 0.0 || i >= sim.nx as f32 || k >= sim.nz as f32 {
            return (0.0, 0.0);
        }
        let (i, k) = (i as usize, k as usize);
        let h = sim.h[k * sim.nx + i];
        if h <= 0.005 {
            return (0.0, 0.0);
        }
        let (u, w) = sim.cell_velocity(i, k);
        (h, (u * u + w * w).sqrt())
    }

    /// Whether the world ends here: the ring of hills 40 m out.
    fn out_of_bounds(p: Vec2) -> bool {
        !(-30.0..54.0).contains(&p.x) || !(-30.0..40.0).contains(&p.y)
    }

    /// Whether a body could stand at `p`: dry and clear of every solid.
    fn is_free(&self, river: &River, p: Vec2, rocks: &[Solid]) -> bool {
        !Self::out_of_bounds(p)
            && !self.water_blocked(river, p)
            && self
                .solids
                .iter()
                .chain(rocks)
                .all(|s| s.nearest(p).distance(p) >= s.r + BODY - 0.01)
    }

    /// The nearest free spot to `p`, searching outward in rings (up to 8 m).
    fn nearest_free(&self, river: &River, p: Vec2) -> Vec2 {
        let rocks = rock_solids(river, p, 9.0);
        if self.is_free(river, p, &rocks) {
            return p;
        }
        for ring in 1..=32 {
            let r = ring as f32 * 0.25;
            for k in 0..16 {
                let a = k as f32 * std::f32::consts::TAU / 16.0;
                let q = p + Vec2::new(a.cos(), a.sin()) * r;
                if self.is_free(river, q, &rocks) {
                    return q;
                }
            }
        }
        p
    }

    /// The bench whose seat line is nearest `p`, and how far.
    fn nearest_bench(&self, p: Vec2) -> Option<(&Bench, f32)> {
        self.benches
            .iter()
            .map(|b| (b, b.nearest(p).distance(p)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// River rocks tall enough to be in the way (30 cm or more), near `p`, as discs three quarters
/// of their footprint.
fn rock_solids(river: &River, p: Vec2, within: f32) -> Vec<Solid> {
    river
        .rocks
        .iter()
        .filter(|r| (r.pos[0] - p.x).abs() < within && (r.pos[2] - p.y).abs() < within)
        .filter_map(|r| {
            let k = &river.lib.kinds[r.kind];
            let height = (k.y_max - k.y_min) * r.scale;
            let radius = k.radius * r.scale * 0.75;
            (height >= 0.3 && radius > 0.1)
                .then(|| Solid::disc(Vec2::new(r.pos[0], r.pos[2]), radius))
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------------------------

pub struct WalkPlugin;

/// The walker's step, for systems that pose things after it (`body.rs`).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WalkSystems;

impl Plugin for WalkPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WalkSettings>()
            .init_resource::<Walker>()
            .insert_resource(WalkArgs::from_env())
            .add_message::<Footfall>()
            .init_resource::<crate::steps::StepRng>()
            .init_resource::<crate::steps::StepCount>()
            .add_systems(Startup, build_world)
            .add_systems(
                Update,
                (
                    walk.after(crate::keys).in_set(WalkSystems),
                    show_hint.after(crate::hud).after(walk),
                    crate::steps::play.after(walk),
                ),
            );
    }
}

fn build_world(mut commands: Commands, river: Res<River>) {
    commands.insert_resource(WalkWorld::build(&river.bed));
}

/// The camera's yaw and pitch toward a target.
fn look_angles(eye: Vec3, target: Vec3) -> (f32, f32) {
    let d = target - eye;
    (
        yaw_of(d.xz()),
        (d.y / d.length().max(1e-4)).clamp(-1.0, 1.0).asin(),
    )
}

/// Where a scripted pose starts when `--view` is not given: (feet plan, yaw, pitch).
fn default_pose(bed: &Bed, world: &WalkWorld, pose: Pose) -> (Vec2, f32, f32) {
    let view = |(eye, target): (Vec3, Vec3)| {
        let (yaw, pitch) = look_angles(eye, target);
        (eye.xz(), yaw, pitch)
    };
    match pose {
        Pose::Stand => view(crate::pond::pond_view(bed)),
        Pose::Sit => {
            view(crate::pond::azumaya_view(bed).unwrap_or_else(|| crate::pond::pond_view(bed)))
        }
        Pose::Kneel => {
            let Some((basin, water)) = crate::pond::basin(bed) else {
                return view(crate::pond::pond_view(bed));
            };
            // The pond's near side, just outside the rim stones, facing the water.
            let rim = basin.margin * 0.55;
            let feet = crate::pond::world(&basin, basin.len * 0.3, -(rim + BODY + 0.1), 0.0);
            let target =
                crate::pond::world(&basin, basin.len * 0.45, basin.depth * 0.5, water - 0.1);
            let eye = feet.with_y(world.terrain(bed, feet.xz()) + EYE_KNEEL);
            let (yaw, pitch) = look_angles(eye, target);
            (feet.xz(), yaw, pitch)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn walk(
    time: Res<Time<Real>>,
    kb: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    ui: Res<UiState>,
    cli: Res<Cli>,
    args: Res<WalkArgs>,
    settings: Res<WalkSettings>,
    river: Res<River>,
    world: Option<Res<WalkWorld>>,
    mut walker: ResMut<Walker>,
    cam: Single<(&mut Transform, &mut FreeCameraState), With<MainCamera>>,
    window: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut footfalls: MessageWriter<Footfall>,
    mut frames: Local<u32>,
) {
    let scripted = cli.scripted();
    let driven = args.walk.is_some() || args.pose.is_some();
    if scripted && !driven {
        return;
    }
    let Some(world) = world else { return };
    let (mut tf, mut fly) = cam.into_inner();
    let (win, mut cursor) = window.into_inner();
    let bed = &river.bed;

    // A scripted run waits for the river's first read-back, as its shot does, then steps at a
    // fixed 60 Hz so `--after` lands on the same frame every time.
    let dt = if scripted {
        if river.gpu_steps == 0 {
            return;
        }
        *frames += 1;
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(1e-4, 0.05)
    };

    if !walker.ready {
        walker.ready = true;
        fly.enabled = false;
        let (feet_xz, yaw, pitch) = if let Some(w) = args.walk.as_ref() {
            let (from, to) = (w[0], w[1]);
            walker.script = Some((from, to));
            walker.script_next = w[2..].to_vec();
            let pitch = args.look.map_or(-0.03, |d: f32| -d.to_radians());
            (from, yaw_of(to - from), pitch)
        } else if let Some(pose) = args.pose {
            match cli.view {
                Some(v) => {
                    let eye = Vec3::new(v[0], v[1], v[2]);
                    let (yaw, pitch) = look_angles(eye, Vec3::new(v[3], v[4], v[5]));
                    (eye.xz(), yaw, pitch)
                }
                None => default_pose(bed, &world, pose),
            }
        } else {
            let (yaw, pitch, _) = tf.rotation.to_euler(EulerRot::YXZ);
            (tf.translation.xz(), yaw, pitch)
        };
        let mut at = feet_xz;
        // A scripted line keeps its own start; everything else steps to dry, clear ground.
        if walker.script.is_none() && args.pose != Some(Pose::Sit) {
            at = world.nearest_free(&river, at);
        }
        walker.feet = Vec3::new(at.x, world.floor(bed, at).0, at.y);
        walker.yaw = yaw;
        walker.pitch = pitch.clamp(-1.5, 1.5);
        match args.pose {
            Some(Pose::Kneel) => {
                walker.crouch = 1.0;
                walker.want_kneel = true;
            }
            Some(Pose::Sit) => {
                if let Some((bench, _)) = world.nearest_bench(at) {
                    let sit = bench.nearest(at);
                    let yaw_out = yaw_of(bench.out);
                    walker.seat = Some(Seat {
                        sit,
                        out: bench.out,
                        yaw_out,
                        top: bench.top,
                        floor: bench.floor,
                        start_xz: sit,
                        start_yaw: yaw_out,
                        stand_xz: sit + bench.out * 0.5,
                        p: 1.0,
                        rising: false,
                        yaw_off: angle_diff(yaw_out, yaw).clamp(-SEAT_YAW, SEAT_YAW),
                    });
                }
            }
            _ => {}
        }
    }

    let typing = ui.typing || scripted;

    // F swaps between walking and the free camera; a number key jumps to a reference camera
    // (`keys` has already moved the camera) and flies from there.
    let preset = !typing
        && [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
            KeyCode::Digit0,
        ]
        .into_iter()
        .any(|k| kb.just_pressed(k));
    if walker.walking && (preset || (!typing && kb.just_pressed(KeyCode::KeyF))) {
        walker.walking = false;
        walker.seat = None;
        walker.crouch = 0.0;
        walker.want_kneel = false;
        walker.vel = Vec2::ZERO;
        walker.posture = Posture::Standing;
        walker.hint = "";
        let (yaw, pitch, _) = tf.rotation.to_euler(EulerRot::YXZ);
        tf.rotation = Quat::from_euler(EulerRot::ZYX, 0.0, yaw, pitch);
        fly.enabled = true;
        fly.yaw = yaw;
        fly.pitch = pitch;
        fly.velocity = Vec3::ZERO;
        return;
    }
    if !walker.walking {
        if !typing && kb.just_pressed(KeyCode::KeyF) {
            // Drop to the ground under the camera.
            walker.walking = true;
            fly.enabled = false;
            let (yaw, pitch, _) = tf.rotation.to_euler(EulerRot::YXZ);
            walker.yaw = yaw;
            walker.pitch = pitch.clamp(-1.5, 1.5);
            let at = world.nearest_free(&river, tf.translation.xz());
            walker.feet = Vec3::new(at.x, world.floor(bed, at).0, at.y);
            walker.ground_v = 0.0;
            walker.eye = tf.translation;
        } else {
            walker.eye = tf.translation;
            walker.feet = tf.translation;
            return;
        }
    }

    // Look: the head turns while the right mouse button is held, with the cursor locked.
    let grab = !scripted && mouse.pressed(MouseButton::Right) && win.focused;
    if grab && cursor.grab_mode != CursorGrabMode::Locked {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    } else if !grab && cursor.grab_mode == CursorGrabMode::Locked {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
    let look = if grab { motion.delta } else { Vec2::ZERO };
    let seated = walker.seat.as_ref().is_some_and(|s| s.done() && !s.rising);

    // E sits and stands; C kneels and rises.
    if !typing && kb.just_pressed(KeyCode::KeyE) {
        if let Some(seat) = walker.seat.as_mut() {
            if seat.done() {
                seat.rising = true;
                seat.p = 0.0;
                seat.yaw_off = seat.yaw_off.clamp(-SEAT_YAW, SEAT_YAW);
            }
        } else if walker.crouch < 0.05 {
            let at = walker.feet.xz();
            if let Some((bench, d)) = world.nearest_bench(at)
                && d < 1.15
            {
                let sit = bench.nearest(at);
                let yaw_out = yaw_of(bench.out);
                let facing = at - sit;
                // Stand up where we came from if that is in front of the seat, else just in front.
                let stand_xz = if facing.dot(bench.out) > 0.25 {
                    at
                } else {
                    sit + bench.out * 0.5
                };
                walker.seat = Some(Seat {
                    sit,
                    out: bench.out,
                    yaw_out,
                    top: bench.top,
                    floor: walker.feet.y,
                    start_xz: at,
                    start_yaw: walker.yaw,
                    stand_xz,
                    p: 0.0,
                    rising: false,
                    yaw_off: 0.0,
                });
                walker.vel = Vec2::ZERO;
                walker.want_kneel = false;
            }
        }
    }
    if !typing && kb.just_pressed(KeyCode::KeyC) && walker.seat.is_none() {
        walker.want_kneel = !walker.want_kneel;
    }
    if !typing && kb.pressed(KeyCode::KeyW) {
        walker.want_kneel = false;
    }

    if walker.seat.is_some() {
        seat_step(&mut walker, &mut tf, look, dt);
        return;
    }
    let _ = seated;

    walker.yaw -= look.x * LOOK;
    walker.pitch = (walker.pitch - look.y * LOOK).clamp(-1.5, 1.5);

    // Kneeling: down in 0.8 s, up in 0.7.
    let rate = if walker.want_kneel {
        1.0 / KNEEL_SECONDS
    } else {
        -1.0 / KNEEL_RISE_SECONDS
    };
    walker.crouch = (walker.crouch + rate * dt).clamp(0.0, 1.0);

    // Where the person wants to go.
    let yaw = walker.yaw;
    let pos = walker.feet.xz();
    let (dir, brisk) = if let Some((_, to)) = walker.script {
        let d = to - pos;
        (
            if d.length() > 0.05 && walker.script_wait <= 0.0 {
                d.normalize()
            } else {
                Vec2::ZERO
            },
            false,
        )
    } else if typing || walker.crouch > 0.02 {
        (Vec2::ZERO, false)
    } else {
        let axis = |k: KeyCode| kb.pressed(k) as i32 as f32;
        let f = axis(KeyCode::KeyW) - axis(KeyCode::KeyS);
        let r = axis(KeyCode::KeyD) - axis(KeyCode::KeyA);
        let d = heading(yaw) * f + right_of(yaw) * r;
        (
            d.normalize_or_zero() * if f < 0.0 { 0.6 } else { 1.0 },
            kb.pressed(KeyCode::ShiftLeft) || kb.pressed(KeyCode::ShiftRight),
        )
    };

    // A scripted walk turns to face where it goes next.
    if walker.script.is_some() && dir != Vec2::ZERO {
        let turn = angle_diff(walker.yaw, yaw_of(dir));
        walker.yaw += turn * (1.0 - (-5.0 * dt).exp());
    }
    let yaw = walker.yaw;

    // Slope ahead: uphill slows the walker and shortens the step.
    let ahead = if walker.vel.length() > 0.1 {
        walker.vel.normalize()
    } else {
        heading(yaw)
    };
    let here = world.floor(bed, pos).0;
    let slope = (world.floor(bed, pos + ahead * 0.4).0 - here) / 0.4;
    let uphill = slope.clamp(0.0, 0.5);
    let top = if brisk { BRISK_SPEED } else { WALK_SPEED };
    let (depth, _) = world.wading(&river, pos);
    let target = dir * top / (1.0 + 1.2 * uphill) * crate::wade::pace(depth);
    let k = 1.0 - (-8.0 * dt).exp();
    let vel = walker.vel + (target - walker.vel) * k;

    // Move, sliding along water's edges, then out of whatever is solid.
    let rocks = rock_solids(&river, pos, 3.0);
    let moved_to = slide(pos, vel * dt, |q| {
        WalkWorld::out_of_bounds(q) || world.water_blocked(&river, q)
    });
    let mut next = resolve(moved_to, &world.solids, BODY);
    next = resolve(next, &rocks, BODY);
    if world.water_blocked(&river, next) {
        next = pos;
    }
    let moved = next.distance(pos);
    walker.vel = if moved < 0.5 * vel.length() * dt {
        (next - pos) / dt
    } else {
        vel
    };
    let actual = moved / dt;
    let sk = 1.0 - (-10.0 * dt).exp();
    walker.speed += (actual - walker.speed) * sk;

    // The feet follow the ground with a critically damped spring.
    let (ground, surface) = world.floor(bed, next);
    let (fy, fv) = spring(walker.feet.y, walker.ground_v, ground, 16.0, dt);
    walker.feet = Vec3::new(next.x, fy, next.y);
    walker.ground_v = fv;

    // Gait.
    let moving = walker.speed > 0.3 && walker.crouch < 0.02;
    if moving {
        let old = walker.phase;
        walker.phase += moved / step_length(walker.speed, uphill);
        if walker.phase.floor() > old.floor() {
            let foot = if walker.phase.floor() as i64 % 2 == 0 {
                Foot::Right
            } else {
                Foot::Left
            };
            let side = if foot == Foot::Left { -1.0 } else { 1.0 };
            let at = walker.feet.xz() + right_of(yaw) * 0.09 * side;
            let ahead = Vec2::new(-yaw.sin(), -yaw.cos());
            footfalls.write(Footfall {
                pos: Vec3::new(at.x, ground, at.y),
                surface,
                foot,
                speed: walker.speed,
                heading: walker.vel.normalize_or(ahead),
            });
        }
    }
    // A small settle when a walk ends: the head dips and comes back.
    let amount = settings.head_bob;
    if walker.moving && !moving {
        walker.settle.1 = -0.35 * amount;
    }
    walker.moving = moving;
    {
        let (x, v) = walker.settle;
        let omega = 14.0;
        let acc = -omega * omega * x - 2.0 * 0.6 * omega * v;
        let v = v + acc * dt;
        walker.settle = (x + v * dt, v);
    }

    walker.posture = if walker.crouch > 0.02 || walker.want_kneel {
        Posture::Kneeling
    } else if moving {
        Posture::Walking
    } else {
        Posture::Standing
    };

    // Hint.
    walker.hint = if walker.posture == Posture::Kneeling {
        "C or W: stand up"
    } else if walker.crouch < 0.02
        && world
            .nearest_bench(walker.feet.xz())
            .is_some_and(|(_, d)| d < 1.15)
    {
        "E: sit down"
    } else {
        ""
    };

    // The camera: the eyes over the feet, with the gait's bob and the kneel's lean.
    let b = bob(walker.phase, walker.speed, amount);
    let ease = smoothstep(0.0, 1.0, walker.crouch);
    let eye_h = EYE_STAND + (EYE_KNEEL - EYE_STAND) * ease;
    let head = heading(yaw) * KNEEL_LEAN * ease + right_of(yaw) * b.dx;
    let eye = Vec3::new(
        walker.feet.x + head.x,
        walker.feet.y + eye_h + b.dy + walker.settle.0,
        walker.feet.z + head.y,
    );
    walker.eye = eye;
    tf.translation = eye;
    tf.rotation = Quat::from_euler(EulerRot::ZYX, b.roll, yaw + b.dyaw, walker.pitch + b.dpitch);
    if walker.script_wait > 0.0 {
        walker.script_wait -= dt;
    } else if let Some((_, to)) = walker.script
        && walker.feet.xz().distance(to) < 0.08
    {
        // On to the next point, after the pause; or done.
        walker.script = if walker.script_next.is_empty() {
            None
        } else {
            walker.script_wait = args.pause;
            let next = walker.script_next.remove(0);
            Some((to, next))
        };
    }
}

/// One frame of a sit, a rise, or the seated look-around.
fn seat_step(walker: &mut Walker, tf: &mut Transform, look: Vec2, dt: f32) {
    let Some(seat) = walker.seat.as_mut() else {
        return;
    };
    if !seat.done() {
        let secs = if seat.rising {
            RISE_SECONDS
        } else {
            SIT_SECONDS
        };
        seat.p = (seat.p + dt / secs).min(1.0);
    } else if !seat.rising {
        seat.yaw_off = (seat.yaw_off - look.x * LOOK).clamp(-SEAT_YAW, SEAT_YAW);
    }
    walker.pitch = (walker.pitch - look.y * LOOK).clamp(-1.2, 1.2);

    let b = seat_blend(seat.p, seat.rising);
    // The turn to face out happens in the first half of a sit; a rise keeps the head's heading.
    let yaw = if seat.rising {
        seat.yaw_out + seat.yaw_off
    } else {
        let turn = smoothstep(0.0, 0.45, seat.p);
        seat.start_yaw + angle_diff(seat.start_yaw, seat.yaw_out) * turn + seat.yaw_off * turn
    };
    let seated_xz = seat.sit + seat.out * 0.05;
    let from = if seat.rising {
        seat.stand_xz
    } else {
        seat.start_xz
    };
    let xz = from.lerp(seated_xz, b.travel) + heading(yaw) * b.lean;
    let standing_eye = seat.floor + EYE_STAND;
    let seated_eye = seat.top + EYE_SEATED;
    let y = standing_eye + (seated_eye - standing_eye) * b.drop - 0.5 * b.lean;
    let eye = Vec3::new(xz.x, y, xz.y);
    walker.eye = eye;
    walker.feet = Vec3::new(seat.sit.x, seat.floor, seat.sit.y);
    walker.posture = Posture::Sitting;
    walker.hint = if seat.done() && !seat.rising {
        "E: stand up   right mouse: look around"
    } else {
        ""
    };
    tf.translation = eye;
    tf.rotation = Quat::from_euler(EulerRot::ZYX, 0.0, yaw, walker.pitch + b.pitch);
    if seat.rising && seat.done() {
        walker.yaw = yaw;
        walker.feet = Vec3::new(seat.stand_xz.x, seat.floor, seat.stand_xz.y);
        walker.seat = None;
        walker.vel = Vec2::ZERO;
        walker.speed = 0.0;
        walker.ground_v = 0.0;
        walker.posture = Posture::Standing;
    }
}

/// Adds the walker's line to the HUD text after `hud` has written it.
fn show_hint(walker: Res<Walker>, cli: Res<Cli>, mut text: Single<&mut Text, With<crate::Hud>>) {
    if cli.scripted() {
        return;
    }
    let mode = if walker.walking {
        "walking (F: fly)"
    } else {
        "flying (F: walk)"
    };
    let line = if walker.hint.is_empty() {
        mode.to_string()
    } else {
        format!("{mode}   {}", walker.hint)
    };
    text.0.push('\n');
    text.0.push_str(&line);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cadence_and_step_length_match_the_literature() {
        // 2 Hz at 1.3 m/s, 1.4 Hz at 0.6, 2.4 at 2.2 (Hirasaki 1999).
        assert!((cadence(1.3) - 1.985).abs() < 0.02);
        assert!((cadence(0.6) - 1.67).abs() < 0.3);
        assert!((cadence(2.2) - 2.39).abs() < 0.02);
        let (a, b) = (step_length(1.3, 0.0), step_length(2.0, 0.0));
        assert!((0.6..0.7).contains(&a), "step {a}");
        assert!(b > a, "faster walkers take longer steps");
        assert!(step_length(1.3, 0.3) < a * 0.85, "uphill steps are shorter");
    }

    #[test]
    fn bob_repeats_each_step_and_stays_small() {
        let (mut lo, mut hi, mut lat) = (f32::MAX, f32::MIN, 0.0f32);
        for i in 0..400 {
            let p = i as f32 * 0.005;
            let b = bob(p, 1.3, 1.0);
            // The vertical bob has the step's period; the sway has the stride's.
            assert!((b.dy - bob(p + 1.0, 1.3, 1.0).dy).abs() < 1e-5);
            assert!((b.dx + bob(p + 1.0, 1.3, 1.0).dx).abs() < 1e-5);
            lo = lo.min(b.dy);
            hi = hi.max(b.dy);
            lat = lat.max(b.dx.abs());
            assert!(b.dpitch.abs() < 0.01 && b.roll.abs() < 0.01);
        }
        let pp = hi - lo;
        assert!((0.04..0.055).contains(&pp), "peak to peak {pp}");
        assert!((lat - BOB_X).abs() < 1e-3);
        // Lowest at heel strike, highest at midstance.
        assert!(bob(0.0, 1.3, 1.0).dy < bob(0.5, 1.3, 1.0).dy);
        // Standing still and the slider at zero give no bob at all.
        assert_eq!(bob(0.3, 0.0, 1.0), Bob::default());
        assert_eq!(bob(0.3, 1.3, 0.0), Bob::default());
    }

    #[test]
    fn bob_keeps_the_gaze_on_a_fixed_point() {
        // Head up by dy and pitched down by dy/D keeps a point D ahead on the line of sight.
        let b = bob(0.5, 1.3, 1.0);
        let hit = b.dy + FIXATE * b.dpitch.tan();
        assert!(hit.abs() < 1e-4, "gaze drifts {hit} m");
    }

    #[test]
    fn spring_settles_without_overshoot() {
        let (mut x, mut v) = (0.0, 0.0);
        let mut top = 0.0f32;
        for _ in 0..120 {
            (x, v) = spring(x, v, 0.3, 16.0, 1.0 / 60.0);
            top = top.max(x);
        }
        assert!(top <= 0.3 + 1e-4, "overshot to {top}");
        assert!((x - 0.3).abs() < 1e-3);
        // A big frame lands the same place as small ones.
        let (a, _) = spring(0.0, 0.0, 1.0, 16.0, 0.5);
        let (mut b, mut bv) = (0.0, 0.0);
        for _ in 0..30 {
            (b, bv) = spring(b, bv, 1.0, 16.0, 0.5 / 30.0);
        }
        assert!((a - b).abs() < 1e-4);
    }

    #[test]
    fn a_wall_is_slid_along_not_stuck_to() {
        let wall = Solid::capsule(Vec2::new(0.0, -5.0), Vec2::new(0.0, 5.0), 0.1);
        let p = resolve(Vec2::new(0.05, 0.0), &[wall], BODY);
        assert!((p.x - (0.1 + BODY)).abs() < 1e-4 && p.y.abs() < 1e-4);
        // Walking diagonally into it leaves the along-wall part of the move.
        let from = Vec2::new(0.4, 0.0);
        let to = resolve(from + Vec2::new(-0.2, 0.2), &[wall], BODY);
        assert!((to.y - 0.2).abs() < 1e-4 && to.x >= 0.1 + BODY - 1e-4);
        // Inside a disc's center the push still picks a way out.
        let disc = Solid::disc(Vec2::ZERO, 0.2);
        assert!(resolve(Vec2::ZERO, &[disc], BODY).length() > 0.37);
        // Open ground is untouched.
        assert_eq!(
            resolve(Vec2::new(3.0, 0.0), &[wall, disc], BODY),
            Vec2::new(3.0, 0.0)
        );
    }

    #[test]
    fn water_is_slid_along() {
        // Water south of z = 0.
        let water = |q: Vec2| q.y < 0.0;
        let p = slide(Vec2::new(0.0, 0.01), Vec2::new(0.1, -0.05), water);
        assert_eq!(p, Vec2::new(0.1, 0.01));
        // Straight into it: stays put.
        assert_eq!(
            slide(Vec2::new(0.0, 0.01), Vec2::new(0.0, -0.05), water),
            Vec2::new(0.0, 0.01)
        );
    }

    #[test]
    fn sitting_lowers_leans_and_settles() {
        let start = seat_blend(0.0, false);
        let end = seat_blend(1.0, false);
        assert_eq!((start.travel, start.drop, start.lean), (0.0, 0.0, 0.0));
        assert_eq!((end.travel, end.drop), (1.0, 1.0));
        assert!(end.lean.abs() < 1e-5);
        let mut last = 0.0;
        let mut lean_max = 0.0f32;
        for i in 0..=100 {
            let b = seat_blend(i as f32 / 100.0, false);
            assert!(b.drop >= last - 1e-6, "the body only goes down");
            last = b.drop;
            lean_max = lean_max.max(b.lean);
        }
        // The lean comes before most of the drop.
        assert!(seat_blend(0.3, false).lean > 0.1 && seat_blend(0.3, false).drop < 0.15);
        assert!((0.1..0.14).contains(&lean_max));
        // Settling back: the head ends a little behind where the lean left it.
        assert!(seat_blend(0.9, false).lean < 0.0);
    }

    #[test]
    fn rising_leans_first_then_stands() {
        assert_eq!(seat_blend(0.0, true).drop, 1.0);
        let end = seat_blend(1.0, true);
        assert_eq!((end.travel, end.drop), (0.0, 0.0));
        assert!(end.lean.abs() < 1e-5);
        let early = seat_blend(0.25, true);
        assert!(
            early.lean > 0.15 && early.drop > 0.9,
            "flexion before the rise"
        );
        assert!(seat_blend(0.7, true).drop < 0.4);
    }

    #[test]
    fn yaw_and_heading_agree() {
        for yaw in [0.0f32, 1.0, -2.5, 3.0] {
            assert!(
                (yaw_of(heading(yaw)) - yaw).abs() < 1e-5
                    || (angle_diff(yaw_of(heading(yaw)), yaw)).abs() < 1e-5
            );
            assert!(heading(yaw).dot(right_of(yaw)).abs() < 1e-5);
        }
        // The camera looks down -Z at yaw 0; its right is +X.
        let q = Quat::from_euler(EulerRot::ZYX, 0.0, 0.7, 0.0);
        let f = q * Vec3::NEG_Z;
        assert!((Vec2::new(f.x, f.z) - heading(0.7)).length() < 1e-5);
        let r = q * Vec3::X;
        assert!((Vec2::new(r.x, r.z) - right_of(0.7)).length() < 1e-5);
    }

    #[test]
    fn the_bridge_arches_from_the_banks() {
        let b = Bridge {
            center: Vec2::ZERO,
            across: Vec2::Y,
            along: Vec2::new(-1.0, 0.0),
            base: 2.0,
        };
        assert!((b.deck_at(BRIDGE_HALF_SPAN) - 2.0).abs() < 1e-5);
        assert!((b.deck_at(0.0) - 2.62).abs() < 1e-5);
        assert!(b.on_deck(Vec2::new(0.3, 1.0), 0.0).is_some());
        assert!(b.on_deck(Vec2::new(1.0, 1.0), 0.0).is_none());
        assert!(b.on_deck(Vec2::new(0.0, 3.0), 0.0).is_none());
    }

    #[test]
    fn a_sit_and_a_rise_run_start_to_finish() {
        let mut w = Walker::default();
        let mut tf = Transform::default();
        let out = Vec2::new(0.0, 1.0);
        w.feet = Vec3::new(0.0, 2.0, 1.0);
        w.yaw = yaw_of(-out);
        w.seat = Some(Seat {
            sit: Vec2::ZERO,
            out,
            yaw_out: yaw_of(out),
            top: 2.44,
            floor: 2.0,
            start_xz: Vec2::new(0.0, 0.5),
            start_yaw: yaw_of(-out),
            stand_xz: Vec2::new(0.0, 0.5),
            p: 0.0,
            rising: false,
            yaw_off: 0.0,
        });
        let mut t = 0.0;
        while !w.seat.as_ref().unwrap().done() {
            seat_step(&mut w, &mut tf, Vec2::ZERO, 1.0 / 60.0);
            t += 1.0 / 60.0;
        }
        assert!((t - SIT_SECONDS).abs() < 0.05, "took {t} s");
        // Seated: the eye 0.78 m over the seat, over the hips, facing out.
        assert!((tf.translation.y - (2.44 + EYE_SEATED)).abs() < 1e-3);
        assert!(tf.translation.xz().distance(Vec2::new(0.0, 0.05)) < 1e-3);
        let f = tf.rotation * Vec3::NEG_Z;
        assert!(f.z > 0.99, "faces out, not {f:?}");
        assert_eq!(w.posture, Posture::Sitting);
        // Rise.
        {
            let seat = w.seat.as_mut().unwrap();
            seat.rising = true;
            seat.p = 0.0;
        }
        for _ in 0..80 {
            seat_step(&mut w, &mut tf, Vec2::ZERO, 1.0 / 60.0);
        }
        assert!(w.seat.is_none(), "up after {RISE_SECONDS} s");
        assert_eq!(w.posture, Posture::Standing);
        assert!((w.feet.z - 0.5).abs() < 1e-3 && (w.feet.y - 2.0).abs() < 1e-3);
    }

    /// Prints the walker's floor along a line, to place the walk shots:
    /// `cargo test walk_probe --release -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn walk_probe() {
        let mut bed = Bed::step_pool(crate::SEED);
        let noise = trees::land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            trees::ground_at(b, &noise, x, z)
        });
        for t in crate::pond::terraces() {
            bed.add_terrace(t, |b, x, z| trees::ground_at(b, &noise, x, z));
        }
        let world = WalkWorld::build(&bed);
        let b = world.bridge.as_ref().unwrap();
        println!(
            "bridge center {:?} across {:?} base {:.2}",
            b.center, b.across, b.base
        );
        for i in 0..=20 {
            let z = 0.4 + i as f32 * 0.4;
            let p = Vec2::new(14.6, z);
            let (y, s) = world.floor(&bed, p);
            println!(
                "z {z:.1}: floor {y:.2} {s:?} terrain {:.2}",
                world.terrain(&bed, p)
            );
        }
    }
}
