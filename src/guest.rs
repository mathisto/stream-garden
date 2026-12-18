//! The guest in the pavilion (phase 7): a second body from the walker's generator, seated on
//! the pavilion's back bench in a pale kimono and a dark obi, a katana on the floor at their
//! right side, edge toward them, the hilt forward.
//!
//! The guest is the walker's body with another driver. `tools/blender/body.py --guest` makes
//! `assets/models/body/guest.glb` (a man of about 55, 1.70 m, broader in the face); `body.rs`
//! poses it as it poses the walker, from a [`BodyDrive`] this module fills each frame, and
//! `cloth.rs` dresses it from its [`Outfit`] and steps its kimono at 30 Hz in 6 substeps
//! against the walker's 60 Hz in 12, since a seated body barely moves.
//!
//! What the guest does, all from [`Mind`]:
//!
//! * Breathes, about 13 breaths a minute, each a little longer or shorter than the last: the
//!   chest opens and the shoulders rise, the head held level.
//! * Shifts their weight now and then, leaning a few degrees to one side or back to upright.
//! * Turns their head toward the walker once the walker is within 12 m and in front of them:
//!   up to 60 degrees of yaw either way and a little pitch, eased, the neck and head taking it
//!   with a fifth from the trunk. Past 60 degrees the head holds at the limit.
//! * Returns the walker's bow: when the walker bows within 4 m, facing them, the guest bows
//!   from the bench a beat after the walker is halfway down, and not again until the walker
//!   has straightened.
//!
//! `--npc 0` leaves the pavilion empty, so shots stay comparable with older ones. Every clock
//! here runs on the fixed 1/60 s step in scripted runs, so `--fixed-step` shots repeat.

use std::sync::Arc;

use bevy::{gltf::GltfAssetLabel, prelude::*};

use crate::body::{
    BOW_SECONDS, Body, BodyColliders, BodyDrive, BodySystems, Skeleton, WalkerBody, Weights,
    bow_curve,
};
use crate::cloth::Outfit;
use crate::kimono::KimonoSpec;
use crate::walk::{self, WalkWorld, Walker};
use crate::{Cli, River};

/// The guest's model, under `assets/`.
pub const GUEST_GLB: &str = "models/body/guest.glb";

/// Where the guest sits on the back bench: this far along it from its middle, toward the
/// pavilion's model +x (the sitter's left), meters. The bench's line is 0.83 m behind the
/// pavilion's center.
const BENCH_X: f32 = -0.1;
const BENCH_Z: f32 = -0.83;
/// The pavilion's floor below `pond::azumaya_spot`, as `walk.rs` has it.
const FLOOR_DROP: f32 = 0.08;
/// The katana's tsuba on the floor: this far to the guest's right of their hips, and ahead of
/// them.
const KATANA_SIDE: f32 = 0.3;
const KATANA_AHEAD: f32 = 0.62;
/// The seated head's height over the floor, m (the 1.70 m guest on a 0.44 m seat).
const HEAD_UP: f32 = 1.2;
/// The room the walker keeps from the guest, and the bench on either side of them nobody else
/// sits on, m.
const ROOM: f32 = 0.45;

/// The seated guest's cloth steps at 30 Hz in 6 substeps (the walker's at 60 Hz in 12): a
/// seated body hardly moves, and the cloth's cost falls with the work.
pub const HZ: f32 = 30.0;
pub const SUBSTEPS: usize = 6;

/// How far either way the head turns toward the walker, and how far it pitches, radians.
pub const YAW_LIMIT: f32 = 60.0 * std::f32::consts::PI / 180.0;
const PITCH_DOWN: f32 = 0.3;
const PITCH_UP: f32 = 0.2;
/// The resting gaze: ahead and a little down.
const REST_PITCH: f32 = -0.1;
/// The walker is noticed within this distance and this far round from the guest's front.
const NOTICE: f32 = 12.0;
const NOTICE_ARC: f32 = 110.0 * std::f32::consts::PI / 180.0;
/// The head eases toward its target at this rate (1/s), never faster than this (rad/s).
const TURN_RATE: f32 = 3.0;
const TURN_MAX: f32 = 1.6;
/// The bow: returned when the walker bows within this distance, their trunk within this angle
/// of facing the guest, a beat after the walker is halfway down.
pub const BOW_RANGE: f32 = 4.0;
const BOW_FACING: f32 = 45.0 * std::f32::consts::PI / 180.0;
pub const BOW_BEAT: f32 = 0.7;
const BOW_HALF: f32 = 0.5;
const BOW_REARM: f32 = 0.2;
/// Breaths: a period of 4.2 to 5.2 s (12 to 14 a minute, a calm adult's).
const BREATH_PERIOD: (f32, f32) = (4.2, 5.2);
/// Weight shifts: every 15 to 35 s, to one of these leans (radians, + to the guest's left),
/// over this many seconds.
const SHIFT_EVERY: (f32, f32) = (15.0, 35.0);
const LEANS: [f32; 4] = [0.0, 0.035, -0.03, 0.015];
const SHIFT_SECONDS: f32 = 1.6;

// ---------------------------------------------------------------------------------------------
// The mind: a pure state machine, tested without the game
// ---------------------------------------------------------------------------------------------

/// What the guest sees of the walker this frame.
#[derive(Clone, Copy, Debug)]
pub struct WalkerSeen {
    pub eye: Vec3,
    pub feet: Vec3,
    /// The walker's trunk yaw (`walk.rs`'s convention: 0 looks down -Z).
    pub yaw: f32,
    /// How far into a bow the walker is, 0 to 1.
    pub bow: f32,
}

/// What the guest does this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Act {
    /// The head's yaw from the trunk's (+ to the guest's left), and its pitch, radians.
    pub look: f32,
    pub pitch: f32,
    pub bow: f32,
    pub breath: f32,
    pub lean: f32,
}

/// The guest's state: the head's turn, the bow, the breath and the weight.
#[derive(Clone, Debug)]
pub struct Mind {
    clock: f32,
    look: f32,
    pitch: f32,
    /// When the guest's bow starts (or started), on `clock`.
    bow_at: Option<f32>,
    /// Ready to return a bow: false from a bow's start until the walker has straightened.
    armed: bool,
    breath: f32,
    period: f32,
    lean: f32,
    lean_from: f32,
    lean_to: f32,
    shift_at: f32,
    next_shift: f32,
    rng: u32,
}

impl Default for Mind {
    fn default() -> Self {
        let mut m = Self {
            clock: 0.0,
            look: 0.0,
            pitch: REST_PITCH,
            bow_at: None,
            armed: true,
            breath: 0.0,
            period: 4.6,
            lean: 0.0,
            lean_from: 0.0,
            lean_to: 0.0,
            shift_at: -10.0,
            next_shift: 0.0,
            rng: 0x2545_f491,
        };
        m.next_shift = m.uniform(SHIFT_EVERY);
        m
    }
}

/// The signed angle from yaw `a` to yaw `b`, in (-pi, pi].
pub fn angle_diff(a: f32, b: f32) -> f32 {
    let d = (b - a).rem_euclid(std::f32::consts::TAU);
    if d > std::f32::consts::PI {
        d - std::f32::consts::TAU
    } else {
        d
    }
}

/// The yaw (`walk.rs`'s convention) of a direction in the plan.
fn yaw_of(d: Vec2) -> f32 {
    (-d.x).atan2(-d.y)
}

impl Mind {
    /// A deterministic draw in `range` (xorshift).
    fn uniform(&mut self, range: (f32, f32)) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        range.0 + (range.1 - range.0) * (x as f32 / u32::MAX as f32)
    }

    /// One frame of `dt` seconds. `head` is the guest's head and `yaw` their trunk's facing.
    pub fn tick(&mut self, dt: f32, head: Vec3, yaw: f32, walker: Option<WalkerSeen>) -> Act {
        self.clock += dt;
        let now = self.clock;

        // The head: toward the walker when noticed, else at rest.
        let (mut look_to, mut pitch_to) = (0.0, REST_PITCH);
        if let Some(w) = walker {
            let d = w.eye - head;
            let flat = d.xz().length();
            let rel = angle_diff(yaw, yaw_of(d.xz()));
            if flat < NOTICE && flat > 0.2 && rel.abs() < NOTICE_ARC {
                look_to = rel.clamp(-YAW_LIMIT, YAW_LIMIT);
                pitch_to = d.y.atan2(flat).clamp(-PITCH_DOWN, PITCH_UP);
            }
        }
        let ease = |from: f32, to: f32| {
            let step = (to - from) * (1.0 - (-TURN_RATE * dt).exp());
            from + step.clamp(-TURN_MAX * dt, TURN_MAX * dt)
        };
        self.look = ease(self.look, look_to).clamp(-YAW_LIMIT, YAW_LIMIT);
        self.pitch = ease(self.pitch, pitch_to);

        // The bow.
        if let Some(w) = walker {
            let to_guest = head.xz() - w.feet.xz();
            let close = to_guest.length() < BOW_RANGE;
            let facing = angle_diff(w.yaw, yaw_of(to_guest)).abs() < BOW_FACING;
            if self.armed && self.bow_at.is_none() && w.bow >= BOW_HALF && close && facing {
                self.bow_at = Some(now + BOW_BEAT);
                self.armed = false;
                info!(
                    "guest: the walker bows {:.2} m away at {now:.2} s; bowing back in {BOW_BEAT} s",
                    to_guest.length()
                );
            }
            if w.bow < BOW_REARM && self.bow_at.is_none() {
                self.armed = true;
            }
        } else if self.bow_at.is_none() {
            self.armed = true;
        }
        let bow = match self.bow_at {
            Some(t0) if now >= t0 => {
                let t = now - t0;
                if t >= BOW_SECONDS {
                    self.bow_at = None;
                    0.0
                } else {
                    bow_curve(t)
                }
            }
            _ => 0.0,
        };

        // The breath: a sine whose period changes a little from one breath to the next.
        let before = self.breath;
        self.breath = (self.breath + dt / self.period).fract();
        if self.breath < before {
            self.period = self.uniform(BREATH_PERIOD);
        }
        let breath = (std::f32::consts::TAU * self.breath).sin();

        // The weight: now and then to another lean.
        if now >= self.shift_at + self.next_shift {
            self.lean_from = self.lean;
            let pick = (self.uniform((0.0, LEANS.len() as f32)) as usize).min(LEANS.len() - 1);
            self.lean_to = if LEANS[pick] == self.lean_to {
                LEANS[(pick + 1) % LEANS.len()]
            } else {
                LEANS[pick]
            };
            self.shift_at = now;
            self.next_shift = self.uniform(SHIFT_EVERY);
        }
        let s = crate::bed::smoothstep(0.0, SHIFT_SECONDS, now - self.shift_at);
        self.lean = self.lean_from + (self.lean_to - self.lean_from) * s;

        Act {
            look: self.look,
            pitch: self.pitch,
            bow,
            breath,
            lean: self.lean,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The seat
// ---------------------------------------------------------------------------------------------

/// Where the guest sits and the katana lies.
#[derive(Clone, Copy, Debug)]
pub struct GuestSeat {
    /// The hips' spot on the bench's line, at floor height.
    pub hips: Vec3,
    /// The trunk's yaw (`walk.rs`'s convention), facing the pavilion's open front.
    pub yaw: f32,
    /// The floor under the feet.
    pub floor: f32,
    /// Level unit vectors: the way the guest faces and their right.
    pub ahead: Vec3,
    pub right: Vec3,
}

/// The guest's seat in a pavilion at `at` facing `yaw` (`pond::azumaya_spot`): the back
/// bench, a little to the sitter's right of its middle.
pub fn seat_at(at: Vec3, yaw: f32) -> GuestSeat {
    let rgt = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
    let fwd = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let floor = at.y - FLOOR_DROP;
    let hips = (at + rgt * BENCH_X + fwd * BENCH_Z).with_y(floor);
    GuestSeat {
        hips,
        yaw: yaw + std::f32::consts::PI,
        floor,
        ahead: fwd,
        // Facing `fwd`, the sitter's right is the pavilion's -x.
        right: -rgt,
    }
}

impl GuestSeat {
    /// The katana's place: on the floor at the guest's right, the hilt forward by the feet,
    /// the scabbard back under the bench, the edge toward the guest.
    pub fn katana(&self, spec: &crate::katana::KatanaSpec) -> Transform {
        let tsuba = self.hips + self.right * KATANA_SIDE + self.ahead * KATANA_AHEAD;
        spec.lying(tsuba.with_y(self.floor), -self.ahead, -self.right)
    }

    /// The seated guest's head, upright, for aiming the look.
    pub fn head(&self) -> Vec3 {
        self.hips + Vec3::Y * HEAD_UP + self.ahead * 0.05
    }

    /// A seated guest's wishes before the mind adds to them.
    pub fn drive(&self) -> BodyDrive {
        BodyDrive {
            root: self.hips,
            yaw: self.yaw,
            eye: None,
            look_yaw: self.yaw,
            look_pitch: REST_PITCH,
            weights: Weights {
                sit: 1.0,
                ..default()
            },
            floor: self.floor,
            ..default()
        }
    }
}

// ---------------------------------------------------------------------------------------------
// In the world
// ---------------------------------------------------------------------------------------------

/// `--npc N`: how many guests (0 or 1; default 1).
#[derive(Resource, Clone, Debug)]
pub struct GuestArgs {
    pub count: usize,
}

impl GuestArgs {
    pub fn parse(args: impl Iterator<Item = String>) -> Self {
        let mut out = Self { count: 1 };
        let mut args = args.skip(1);
        while let Some(a) = args.next() {
            if a == "--npc" {
                out.count = args.next().and_then(|v| v.parse().ok()).unwrap_or(1);
            }
        }
        out
    }
}

/// The guest's state on its body.
#[derive(Component)]
pub struct Guest {
    pub mind: Mind,
    pub seat: GuestSeat,
}

pub struct GuestPlugin;

impl Plugin for GuestPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(GuestArgs::parse(std::env::args()))
            .add_systems(
                Update,
                (
                    spawn_guest.before(walk::WalkSystems),
                    drive_guest.after(walk::WalkSystems).before(BodySystems),
                ),
            );
    }
}

/// Seats the guest once the walker's world is built, with their katana beside them.
#[allow(clippy::too_many_arguments)]
fn spawn_guest(
    mut commands: Commands,
    args: Res<GuestArgs>,
    river: Option<Res<River>>,
    world: Option<ResMut<WalkWorld>>,
    assets: Option<Res<AssetServer>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    mats: Option<ResMut<Assets<StandardMaterial>>>,
    images: Option<ResMut<Assets<Image>>>,
    duel: Option<Res<crate::duel::DuelArgs>>,
    mut done: Local<bool>,
) {
    if *done || args.count == 0 {
        return;
    }
    let (Some(river), Some(mut world), Some(assets), Some(mut meshes), Some(mut mats), Some(mut images)) =
        (river, world, assets, meshes, mats, images)
    else {
        return;
    };
    *done = true;
    let Some((at, yaw)) = crate::pond::azumaya_spot(&river.bed) else {
        warn!("guest: no pavilion; the guest stays away");
        return;
    };
    let mut seat = seat_at(at, yaw);
    // The duel (`duel.rs`): the guest kneels in seiza on the dry garden's gravel instead, facing
    // the walker, the sword at his obi.
    let dueling = duel.is_some_and(|d| d.active());
    if dueling {
        let [w, g] = crate::duel::arena();
        let d = w - g;
        let face = (-d.x).atan2(-d.y);
        seat.hips = g.extend(0.0).xzy();
        seat.yaw = face;
        seat.ahead = Vec3::new(-face.sin(), 0.0, -face.cos());
        seat.right = Vec3::new(face.cos(), 0.0, -face.sin());
    }
    // The floor as the walker and the body read it.
    seat.floor = world.ground(&river.bed, seat.hips.xz());
    seat.hips.y = seat.floor;
    let path = crate::assets_dir().join(GUEST_GLB);
    let skeleton = match Skeleton::load(&path) {
        Ok(s) => s,
        Err(e) => {
            error!("guest: {e}; the pavilion stays empty");
            return;
        }
    };
    if !dueling {
        world.seat_guest(
            seat.hips.xz(),
            (seat.hips + seat.ahead * 0.75).xz(),
            ROOM,
        );
    }
    let spec = crate::katana::KatanaSpec::default();
    let katana_at = if dueling {
        Transform::from_translation(seat.hips)
    } else {
        seat.katana(&spec)
    };
    crate::katana::spawn(&mut commands, &mut meshes, &mut mats, &mut images, spec, katana_at);
    let body = Body::new(Arc::new(skeleton));
    info!(
        "guest: seated at {:.2}, {:.2}, {:.2} facing yaw {:.2}; {} joints; katana at {:.2}, {:.2}, {:.2}",
        seat.hips.x,
        seat.hips.y,
        seat.hips.z,
        seat.yaw,
        body.skeleton.joints(),
        katana_at.translation.x,
        katana_at.translation.y,
        katana_at.translation.z
    );
    let mut drive = seat.drive();
    if dueling {
        drive.weights = Weights {
            kneel: 1.0,
            ..default()
        };
    }
    commands.spawn((
        WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(GUEST_GLB))),
        Transform::from_translation(seat.hips),
        Visibility::Hidden,
        body,
        drive,
        BodyColliders::default(),
        Guest {
            mind: Mind::default(),
            seat,
        },
        Outfit {
            spec: KimonoSpec::guest(),
            glb: GUEST_GLB,
            name: "guest kimono",
            hz: HZ,
            substeps: SUBSTEPS,
            // Seated, the skirt lies over the knees and most of the shins, down to 19 cm. In a
            // fighting stance the bent front knee pushes the skin through the skirt, so the duel
            // hides as much under the knee as `duel::KNEES`.
            below_knee: if dueling { crate::duel::KNEES } else { 0.3 },
            // The bent elbows push the forearm's top through the sleeve's inner layer.
            past_elbow: if dueling { 0.0 } else { 0.12 },
        },
        Name::new("guest body"),
    ));
}

/// Fills the guest's wishes from their mind and what they see of the walker.
#[allow(clippy::too_many_arguments)]
fn drive_guest(
    cli: Res<Cli>,
    time: Res<Time<Real>>,
    frame: Res<bevy::diagnostic::FrameCount>,
    river: Res<River>,
    walker: Res<Walker>,
    walkers: Query<&BodyDrive, (With<WalkerBody>, Without<Guest>)>,
    mut guests: Query<(&mut Guest, &mut BodyDrive, &mut Visibility, &Body)>,
    duel: Option<Res<crate::duel::DuelArgs>>,
) {
    // In the duel, `duel.rs` drives the guest.
    if duel.is_some_and(|d| d.active()) {
        return;
    }
    // A scripted run's clocks start at the river's first readback, as its shot's frames and
    // its walker do, so a shot at a given frame catches the guest at the same moment.
    if cli.scripted() && river.gpu_steps == 0 {
        return;
    }
    let dt = if cli.scripted() {
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(1e-4, 0.05)
    };
    let seen = walker.active().then(|| {
        let (yaw, bow) = walkers
            .iter()
            .next()
            .map_or((walker.yaw, 0.0), |d| (d.yaw, d.weights.bow));
        WalkerSeen {
            eye: walker.eye,
            feet: walker.feet,
            yaw,
            bow,
        }
    });
    for (mut guest, mut drive, mut vis, body) in &mut guests {
        if !body.joints.is_empty() && *vis == Visibility::Hidden {
            *vis = Visibility::Inherited;
        }
        // The head where it sits upright: a fixed point, so the mind's clock and turns do not
        // depend on when the model finished loading.
        let seat = guest.seat;
        let head = seat.head();
        let was = drive.weights.bow;
        let act = guest.mind.tick(dt, head, seat.yaw, seen);
        if (was == 0.0) != (act.bow == 0.0) || (was < 1.0 && act.bow >= 1.0) {
            let what = match (was == 0.0, act.bow >= 1.0) {
                (true, _) => "starts",
                (false, true) => "is down",
                _ => "ends",
            };
            info!("guest: the bow {what} at frame {}", frame.0);
        }
        *drive = seat.drive();
        drive.look_yaw = seat.yaw + act.look;
        drive.look_pitch = act.pitch;
        drive.weights.bow = act.bow;
        drive.breath = act.breath;
        drive.lean = act.lean;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{self, BodyState, locals, sphere_layout, spheres};
    use crate::cloth::{Cloth, Floor, Frame, Player, STEP};
    use crate::walk::SeatSlab;

    fn guest_skeleton() -> Arc<Skeleton> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(GUEST_GLB);
        Arc::new(Skeleton::load(&path).expect("guest.glb"))
    }

    /// A seat at the origin facing +Z (pavilion yaw 0), floor at 0.
    fn seat() -> GuestSeat {
        seat_at(Vec3::new(0.0, FLOOR_DROP, 0.0), 0.0)
    }

    const SEAT_TOP: f32 = 0.44;

    fn bench(s: &GuestSeat) -> [SeatSlab; 1] {
        let side = s.right.xz();
        [SeatSlab {
            a: s.hips.xz() - side * 0.6,
            b: s.hips.xz() + side * 0.6,
            radius: 0.19,
            top: s.floor + SEAT_TOP,
        }]
    }

    #[test]
    fn the_guest_sits_on_the_bench_with_feet_on_the_floor() {
        let sk = guest_skeleton();
        let layout = sphere_layout(&sk);
        let s = seat();
        let mut st = BodyState::default();
        let mut mind = Mind::default();
        let flat = |_: Vec2| s.floor;
        for f in 0..1800 {
            let act = mind.tick(STEP, s.hips + Vec3::Y * 1.2, s.yaw, None);
            let mut d = s.drive();
            d.breath = act.breath;
            d.lean = act.lean;
            let pose = st.solve(&sk, &d, &flat, STEP);
            if f % 60 != 59 {
                continue;
            }
            let sph = spheres(&sk, &layout, &pose);
            let b = &sk.b;
            // The seat: the lowest flesh of the pelvis and thighs over the bench's depth.
            let fwd = s.ahead;
            let on_seat = sph
                .iter()
                .filter(|x| {
                    let bone = x.bone as usize;
                    (bone == b.pelvis || b.thigh.contains(&bone) || bone == b.spine)
                        && (x.center - s.hips).dot(fwd).abs() < 0.19
                })
                .map(|x| x.center.y - x.radius)
                .fold(f32::MAX, f32::min);
            let gap = on_seat - (s.floor + SEAT_TOP);
            assert!(gap.abs() < 0.03, "frame {f}: the hips sit {gap:+.3} m off the seat");
            // The feet flat on the floor: the ankle and the ball of the foot at their heights
            // over the floor at rest.
            for side in 0..2 {
                let ankle = pose.world.point(pose.model[b.foot[side]].p).y - s.floor;
                let ball = pose.world.point(pose.model[b.toes[side]].p).y - s.floor;
                assert!(
                    (ankle - sk.ankle_h).abs() < 0.01 && (ball - sk.ball_h).abs() < 0.015,
                    "frame {f}: foot {side}: ankle {ankle:.3} (rest {:.3}), ball {ball:.3}                      (rest {:.3})",
                    sk.ankle_h,
                    sk.ball_h
                );
            }
            assert!(pose.model.iter().all(|x| x.p.is_finite()));
            let _ = locals(&sk, &pose.model);
        }
    }

    /// Where the solved head looks, as a yaw from the trunk.
    fn head_yaw(sk: &Skeleton, st: &mut BodyState, d: &BodyDrive) -> f32 {
        let pose = st.solve(sk, d, &|_| 0.0, STEP);
        let rest = sk.model[sk.b.head].q;
        let q = pose.world.q * pose.model[sk.b.head].q * rest.inverse();
        let fwd = q * Vec3::Z;
        let trunk = pose.world.q * Vec3::Z;
        trunk.xz().angle_to(fwd.xz())
    }

    #[test]
    fn the_head_turns_toward_the_walker_within_its_limits() {
        let sk = guest_skeleton();
        let s = seat();
        let head = s.hips + Vec3::Y * 1.2;
        for deg in [-170.0f32, -120.0, -80.0, -61.0, -40.0, 0.0, 25.0, 59.0, 75.0, 100.0, 150.0] {
            let mut mind = Mind::default();
            let mut st = BodyState::default();
            // The walker 3 m off, `deg` round from the guest's front toward their left.
            let dir = Quat::from_rotation_y(deg.to_radians()) * s.ahead;
            let w = WalkerSeen {
                eye: head + dir * 3.0 + Vec3::Y * 0.4,
                feet: (head + dir * 3.0).with_y(0.0),
                yaw: 0.0,
                bow: 0.0,
            };
            let mut act = Act::default();
            let mut fastest = 0.0f32;
            for _ in 0..240 {
                let before = act.look;
                act = mind.tick(STEP, head, s.yaw, Some(w));
                fastest = fastest.max((act.look - before).abs() / STEP);
                assert!(act.look.abs() <= YAW_LIMIT + 1e-5, "{deg}: {}", act.look);
                assert!((-PITCH_DOWN..=PITCH_UP).contains(&act.pitch));
            }
            assert!(fastest <= TURN_MAX + 1e-3, "{deg}: {fastest} rad/s");
            let want = if deg.abs() < NOTICE_ARC.to_degrees() {
                deg.to_radians().clamp(-YAW_LIMIT, YAW_LIMIT)
            } else {
                0.0
            };
            assert!(
                (act.look - want).abs() < 0.02,
                "{deg}: looks {:.1} deg, want {:.1}",
                act.look.to_degrees(),
                want.to_degrees()
            );
            // The solved head follows to within a few degrees, and never past the limit.
            let mut d = s.drive();
            d.look_yaw = s.yaw + act.look;
            d.look_pitch = act.pitch;
            let got = head_yaw(&sk, &mut st, &d);
            assert!(
                got.abs() <= YAW_LIMIT + 0.05 && (got.abs() - act.look.abs()).abs() < 0.12,
                "{deg}: head at {:.1} deg for a look of {:.1}",
                got.to_degrees(),
                act.look.to_degrees()
            );
            assert!(act.pitch > 0.0 || want == 0.0, "{deg}: looks up at a standing walker");
        }
    }

    /// Runs the guest's mind against a walker bowing from second 1 at `dist` m in front,
    /// turned `away` radians from facing the guest; returns the guest's bow per frame.
    fn bows(dist: f32, away: f32) -> (Vec<f32>, Vec<f32>) {
        let s = seat();
        let head = s.hips + Vec3::Y * 1.2;
        let mut mind = Mind::default();
        let feet = (head + s.ahead * dist).with_y(0.0);
        let facing = yaw_of(head.xz() - feet.xz()) + away;
        let (mut walker, mut guest) = (Vec::new(), Vec::new());
        for f in 0..600 {
            let t = f as f32 * STEP;
            let wb = if t >= 1.0 { bow_curve(t - 1.0) } else { 0.0 };
            let w = WalkerSeen {
                eye: feet + Vec3::Y * 1.6,
                feet,
                yaw: facing,
                bow: wb,
            };
            walker.push(wb);
            guest.push(mind.tick(STEP, head, s.yaw, Some(w)).bow);
        }
        (walker, guest)
    }

    #[test]
    fn the_bow_is_returned_after_a_beat() {
        let (walker, guest) = bows(2.5, 0.0);
        let half = walker.iter().position(|&b| b >= BOW_HALF).unwrap();
        let start = guest.iter().position(|&b| b > 0.0).expect("no bow returned");
        let beat = (start - half) as f32 * STEP;
        assert!(
            (beat - BOW_BEAT).abs() <= 1.5 * STEP,
            "the guest bowed {beat:.3} s after the walker was halfway down"
        );
        // Down within a second, held, and up again within the bow's length.
        let deep = guest.iter().position(|&b| b > 0.999).unwrap();
        assert!((deep - start) as f32 * STEP <= 1.05);
        let up = guest[start..].iter().position(|&b| b == 0.0).unwrap();
        assert!(((up as f32) * STEP - BOW_SECONDS).abs() <= 2.0 * STEP, "{up}");
        // Once only, though the walker's bow is still in view.
        assert!(guest[start + up..].iter().all(|&b| b == 0.0));
        // Too far, or the walker turned away: no bow.
        assert!(bows(6.0, 0.0).1.iter().all(|&b| b == 0.0));
        assert!(bows(2.5, 1.2).1.iter().all(|&b| b == 0.0));
    }

    #[test]
    fn npc_zero_spawns_nothing() {
        let args = |v: &[&str]| GuestArgs::parse(v.iter().map(|s| s.to_string()));
        assert_eq!(args(&["stream-garden"]).count, 1);
        assert_eq!(args(&["stream-garden", "--npc", "0"]).count, 0);
        assert_eq!(args(&["stream-garden", "--cam", "3", "--npc", "1"]).count, 1);
        for (count, want) in [(0usize, 0usize), (1, 0)] {
            // With no world to sit in, even a guest that is asked for does not appear; with
            // `--npc 0` the system does nothing at all.
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(GuestArgs { count })
                .add_systems(Update, spawn_guest);
            app.update();
            app.update();
            let n = app
                .world_mut()
                .query::<&Guest>()
                .iter(app.world())
                .count();
            assert_eq!(n, want);
        }
    }

    /// The seated guest's kimono, `secs` seconds of breathing, shifting, head turns toward a
    /// walker circling at 2.5 m and a bow every 40 s.
    fn seated_cloth(secs: f32) -> (Cloth, f32, f32, f64) {
        let sk = guest_skeleton();
        let layout = Arc::new(sphere_layout(&sk));
        let garment = Arc::new(crate::kimono::build_for(&KimonoSpec::guest(), &sk, GUEST_GLB));
        let mut cloth = Cloth::new(garment, sk.clone(), layout);
        cloth.set_rate(HZ, SUBSTEPS);
        let s = seat();
        let seats = bench(&s);
        let floor = Floor::flat(s.floor);
        let mut st = BodyState::default();
        let mut mind = Mind::default();
        let mut player = Player::default();
        let mut steps = 0usize;
        let (mut deepest, mut farthest) = (0.0f32, 0.0f32);
        let mut busy = 0.0f64;
        let frames = (secs / STEP) as usize;
        for f in 0..frames {
            let t = f as f32 * STEP;
            let a = t * 0.15;
            let feet = s.hips + Quat::from_rotation_y(a.sin() * 1.3) * s.ahead * 2.5;
            let tb = t % 40.0;
            let w = WalkerSeen {
                eye: feet + Vec3::Y * 1.62,
                feet,
                yaw: yaw_of(s.hips.xz() - feet.xz()),
                bow: if tb > 20.0 { bow_curve(tb - 20.0) } else { 0.0 },
            };
            let head = s.hips + Vec3::Y * 1.2;
            let act = mind.tick(STEP, head, s.yaw, Some(w));
            let mut d = s.drive();
            d.look_yaw = s.yaw + act.look;
            d.look_pitch = act.pitch;
            d.weights.bow = act.bow;
            d.breath = act.breath;
            d.lean = act.lean;
            let pose = st.solve(&sk, &d, &|_| s.floor, STEP);
            let frame = Frame {
                model: &pose.model,
                world: pose.world,
                kneel: 0.0,
                wind: Vec3::new(0.6, 0.0, 0.3) * (0.5 + 0.5 * (t * 0.3).sin()),
                floor: &floor,
                seats: &seats,
            };
            let t0 = std::time::Instant::now();
            if f == 0 {
                player.restart(&mut cloth, &frame);
            } else {
                steps += player.frame(&mut cloth, &frame, STEP);
            }
            busy += t0.elapsed().as_secs_f64();
            if f > 120 && f % 30 == 0 {
                for q in 0..cloth.particles() {
                    if cloth.pinned(q) {
                        continue;
                    }
                    let d = cloth.depth(q);
                    deepest = deepest.max(d);
                    farthest = farthest.max(-d);
                }
            }
        }
        (cloth, deepest, farthest, busy * 1e3 / steps.max(1) as f64)
    }

    #[test]
    fn the_guest_kimono_stays_on_the_seated_guest() {
        let (cloth, deepest, farthest, ms) = seated_cloth(180.0);
        println!(
            "guest kimono over 3 minutes seated: deepest {deepest:.3} m into a sphere, farthest \
             {farthest:.3} m off the body, {ms:.3} ms a step at {HZ} Hz in {SUBSTEPS} substeps, restarts {:?}",
            cloth.restarts
        );
        assert!(cloth.positions().all(|p| p.is_finite()));
        // Started once on the body by the player, and never again.
        assert_eq!(cloth.restarts, [0; 4], "restarts {:?}", cloth.restarts);
        assert!(deepest < 0.065, "{deepest} m into the body");
        assert!(farthest < 0.35, "cloth {farthest} m off the body");
        for p in cloth.positions() {
            assert!(p.y > -0.01, "cloth under the floor at {p}");
        }
    }

    #[test]
    fn the_walker_kimono_runs_the_same_beside_a_guest() {
        // The walker's kimono stepped alone, and again with the guest's built and stepped
        // between its steps: the guest shares nothing with it, so the two runs agree exactly.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(body::BODY_GLB);
        let sk = Arc::new(Skeleton::load(&path).expect("body.glb"));
        let walker = Outfit::walker();
        assert_eq!(walker.substeps, crate::cloth::SUBSTEPS);
        let run = |with_guest: bool| -> Vec<Vec3> {
            let layout = Arc::new(sphere_layout(&sk));
            let mut guest = with_guest.then(|| {
                let gsk = guest_skeleton();
                let g = Arc::new(crate::kimono::build_for(&KimonoSpec::guest(), &gsk, GUEST_GLB));
                let mut c = Cloth::new(g, gsk.clone(), Arc::new(sphere_layout(&gsk)));
                c.set_rate(HZ, SUBSTEPS);
                (c, gsk, BodyState::default())
            });
            let garment = Arc::new(crate::kimono::build(&walker.spec, &sk));
            let mut cloth = Cloth::new(garment, sk.clone(), layout);
            let mut st = BodyState::default();
            let floor = Floor::flat(0.0);
            let s = seat();
            let gfloor = Floor::flat(s.floor);
            let seats = bench(&s);
            for f in 0..180 {
                let t = f as f32 * STEP;
                let vel = Vec2::new(0.0, -0.8 * (t / 1.5).min(1.0));
                let d = BodyDrive {
                    root: Vec3::new(0.0, 0.0, vel.y * t * 0.5),
                    phase: t * 1.2,
                    speed: vel.length(),
                    velocity: vel,
                    ..default()
                };
                let pose = st.solve(&sk, &d, &|_| 0.0, STEP);
                cloth.step(&Frame {
                    model: &pose.model,
                    world: pose.world,
                    kneel: 0.0,
                    wind: Vec3::new(1.0, 0.0, 0.0),
                    floor: &floor,
                    seats: &[],
                });
                if let Some((gc, gsk, gst)) = guest.as_mut() {
                    let gp = gst.solve(gsk, &s.drive(), &|_| s.floor, STEP);
                    gc.step(&Frame {
                        model: &gp.model,
                        world: gp.world,
                        kneel: 0.0,
                        wind: Vec3::ZERO,
                        floor: &gfloor,
                        seats: &seats,
                    });
                }
            }
            cloth.positions().collect()
        };
        let alone = run(false);
        let beside = run(true);
        assert_eq!(alone.len(), beside.len());
        let worst = alone
            .iter()
            .zip(&beside)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0f32, f32::max);
        assert!(worst < 1e-6, "the walker's kimono moved {worst} m with a guest beside it");
    }
}
