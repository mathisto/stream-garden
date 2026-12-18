//! A human body for the walker, seen from the eyes and from outside.
//!
//! The mesh is `assets/models/body/body.glb` (`tools/blender/body.py`: MakeHuman's base mesh
//! through MPFB 2, an adult man of 1.75 m, CC0). Its skeleton is driven from code every frame,
//! with no recorded motion:
//!
//! * The pelvis hangs under the walker's eyes: the upper body is posed first, and the pelvis goes
//!   where it puts the body's eyes at the camera. It drops when the legs cannot reach the ground.
//! * The legs reach the ground by two-bone IK. Standing and walking, the feet are planted where
//!   they land and swing between footholds in step with the walker's gait phase, with the heel
//!   peeling off before toe-off and the toes up at heel strike. Standing still, a foot that is
//!   out of place takes a step.
//! * Postures blend from tables written here: standing, sitting on a bench, kneeling in seiza
//!   (sitting back on the heels), and a bow from each of them. The arms swing against the legs,
//!   the pelvis turns with the leading leg and the chest against it, and the head turns and
//!   pitches with the look, the neck taking part of it.
//!
//! The first-person view keeps the camera where `walk.rs` puts it. The head is its own mesh,
//! drawn into shadows only (`HEAD_LAYER`: the sun and moon draw it into their shadow maps, the
//! main camera does not), and into the pond's mirror. The camera's near plane is 4 cm
//! (`main.rs`), so the chest never clips when looking down. `--third-person DEG` (and the V
//! key) puts the camera 3 m from the walker to judge the body from outside, DEG round from
//! behind (90 is the walker's left side). B bows; `--pose bow` stands bowing.
//!
//! `RILL_BODY=0` leaves the walker without a body, to compare costs.
//!
//! Everything a second body needs is on the entity: [`Body`] holds the solver's state and
//! [`BodyDrive`] its wishes, so an NPC is the same body with another driver. [`BodyColliders`]
//! lists spheres along the bones in world space each frame, for the kimono's cloth.

use std::sync::Arc;

use bevy::{camera::visibility::RenderLayers, gltf::GltfAssetLabel, prelude::*};

use crate::bed::smoothstep;
use crate::walk::{self, Walker};
use crate::{Cli, MainCamera, River};

/// The body's model, under `assets/`.
pub const BODY_GLB: &str = "models/body/body.glb";
/// The render layer the walker's head is drawn in: the shadow-casting lights include it, the
/// main camera does not.
pub const HEAD_LAYER: usize = 3;

// ---------------------------------------------------------------------------------------------
// Pure parts: transforms, IK
// ---------------------------------------------------------------------------------------------

/// A rigid transform: rotate, then translate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Xf {
    pub p: Vec3,
    pub q: Quat,
}

impl Xf {
    pub fn mul(&self, o: &Xf) -> Xf {
        Xf {
            p: self.p + self.q * o.p,
            q: (self.q * o.q).normalize(),
        }
    }

    pub fn point(&self, v: Vec3) -> Vec3 {
        self.p + self.q * v
    }

    pub fn inverse(&self) -> Xf {
        let qi = self.q.inverse();
        Xf {
            p: -(qi * self.p),
            q: qi,
        }
    }
}

/// Two-bone IK: a chain from `root` of lengths `l1` and `l2` reaching for `target`, bending
/// toward `pole`. Returns the middle joint and the end. A reachable target is met exactly; one
/// out of reach (or too near) leaves the end on the line toward it, the chain straight (or
/// folded).
pub fn two_bone(root: Vec3, l1: f32, l2: f32, target: Vec3, pole: Vec3) -> (Vec3, Vec3) {
    let d = target - root;
    let len = d.length();
    let dir = if len > 1e-6 { d / len } else { Vec3::NEG_Y };
    let reach = len.clamp((l1 - l2).abs() + 1e-4, l1 + l2);
    let end = root + dir * reach;
    // The middle joint lies on a circle round the line: `x` along it, `r` out from it.
    let x = (l1 * l1 - l2 * l2 + reach * reach) / (2.0 * reach);
    let r = (l1 * l1 - x * x).max(0.0).sqrt();
    let mut side = pole - dir * pole.dot(dir);
    if side.length_squared() < 1e-10 {
        side = dir.any_orthonormal_vector();
    }
    (root + dir * x + side.normalize() * r, end)
}

/// The rotation taking local Y to `dir` and local X to `side` (made perpendicular to `dir`).
pub(crate) fn frame(dir: Vec3, side: Vec3) -> Quat {
    let d = dir.normalize_or(Vec3::Y);
    let mut s = side - d * side.dot(d);
    if s.length_squared() < 1e-8 {
        s = d.any_orthonormal_vector();
    }
    let s = s.normalize();
    Quat::from_mat3(&Mat3::from_cols(s, d, s.cross(d)))
}

/// The rotation taking local Z to `fwd` and local Y to `up` (made perpendicular to `fwd`).
fn basis(fwd: Vec3, up: Vec3) -> Quat {
    let f = fwd.normalize_or(Vec3::Z);
    let mut u = up - f * up.dot(f);
    if u.length_squared() < 1e-8 {
        u = f.any_orthonormal_vector();
    }
    let u = u.normalize();
    Quat::from_mat3(&Mat3::from_cols(u.cross(f), u, f))
}

/// The rotation that faces the model (forward +Z) along the yaw `walk.rs` uses (yaw 0 looks
/// down -Z).
pub fn facing(yaw: f32) -> Quat {
    Quat::from_rotation_y(yaw + std::f32::consts::PI)
}

fn angle_diff(a: f32, b: f32) -> f32 {
    let d = (b - a).rem_euclid(std::f32::consts::TAU);
    if d > std::f32::consts::PI {
        d - std::f32::consts::TAU
    } else {
        d
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

// ---------------------------------------------------------------------------------------------
// The skeleton
// ---------------------------------------------------------------------------------------------

/// Left (+X in the model, which faces +Z) and right.
const SIDES: [f32; 2] = [1.0, -1.0];

/// Indices of the bones the solver drives, by side where there are two (left first).
#[derive(Clone, Debug)]
pub struct Bones {
    pub root: usize,
    pub pelvis: usize,
    pub spine: usize,
    pub spine_upper: usize,
    pub chest: usize,
    pub neck: usize,
    pub head: usize,
    pub clavicle: [usize; 2],
    pub upperarm: [usize; 2],
    pub forearm: [usize; 2],
    pub hand: [usize; 2],
    pub thigh: [usize; 2],
    pub shin: [usize; 2],
    pub foot: [usize; 2],
    pub toes: [usize; 2],
}

/// The skeleton at rest, read from the glTF file: joints in an order with every parent before
/// its children.
#[derive(Clone, Debug)]
pub struct Skeleton {
    pub names: Vec<String>,
    pub parent: Vec<Option<usize>>,
    /// Local rest transforms.
    pub rest: Vec<Xf>,
    /// Rest transforms in the model (the scene's root: +Y up, +Z forward, +X the body's left).
    pub model: Vec<Xf>,
    /// The midpoint of the eyes in the head bone's frame.
    pub eyes: Vec3,
    pub b: Bones,
    /// Thigh and shin, upper arm and forearm lengths, joint to joint.
    pub leg: (f32, f32),
    pub arm: (f32, f32),
    /// The ankle and the ball of the foot above the floor at rest, and the ball's reach ahead of
    /// the ankle.
    pub ankle_h: f32,
    pub ball_h: f32,
    pub foot_len: f32,
    /// The elbow's hinge in the model at rest (per side), and its bend there.
    pub elbow_axis: [Vec3; 2],
    pub elbow_rest: f32,
    /// Finger joints, for a relaxed curl.
    pub fingers: Vec<usize>,
    /// At rest, per side: the way the fingers point from the wrist (to the middle finger's
    /// knuckle) and the way the thumb sits from it.
    pub hand_dir: [Vec3; 2],
    pub hand_thumb: [Vec3; 2],
}

impl Skeleton {
    /// Reads the skin's joints and the eye marker from a glTF file.
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let doc = gltf::Gltf::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let skin = doc
            .skins()
            .next()
            .ok_or_else(|| format!("{}: no skin", path.display()))?;
        let n = doc.nodes().count();
        let mut parent_of = vec![None; n];
        for node in doc.nodes() {
            for c in node.children() {
                parent_of[c.index()] = Some(node.index());
            }
        }
        let xf = |node: &gltf::Node| {
            let (t, r, _) = node.transform().decomposed();
            Xf {
                p: Vec3::from(t),
                q: Quat::from_array(r).normalize(),
            }
        };
        let joints: Vec<usize> = skin.joints().map(|j| j.index()).collect();
        let is_joint = |i: usize| joints.contains(&i);
        // Depth first from each joint whose parent is not a joint.
        let nodes: Vec<gltf::Node> = doc.nodes().collect();
        let mut order = Vec::new();
        let mut stack: Vec<usize> = joints
            .iter()
            .copied()
            .filter(|&j| parent_of[j].is_none_or(|p| !is_joint(p)))
            .collect();
        stack.reverse();
        while let Some(j) = stack.pop() {
            order.push(j);
            let kids: Vec<usize> = nodes[j]
                .children()
                .map(|c| c.index())
                .filter(|&c| is_joint(c))
                .collect();
            stack.extend(kids.into_iter().rev());
        }
        let slot = |node: usize| order.iter().position(|&o| o == node);
        let names: Vec<String> = order
            .iter()
            .map(|&j| nodes[j].name().unwrap_or("").to_string())
            .collect();
        let parent: Vec<Option<usize>> =
            order.iter().map(|&j| parent_of[j].and_then(slot)).collect();
        let rest: Vec<Xf> = order.iter().map(|&j| xf(&nodes[j])).collect();
        // Model space: the ancestors of the top joint (the armature node) count too.
        let mut model = Vec::with_capacity(order.len());
        for (i, &j) in order.iter().enumerate() {
            let m = match parent[i] {
                Some(p) => {
                    let pm: Xf = model[p];
                    pm.mul(&rest[i])
                }
                None => {
                    let mut m = rest[i];
                    let mut a = parent_of[j];
                    while let Some(k) = a {
                        m = xf(&nodes[k]).mul(&m);
                        a = parent_of[k];
                    }
                    m
                }
            };
            model.push(m);
        }
        let find = |name: &str| {
            names
                .iter()
                .position(|n| n == name)
                .ok_or_else(|| format!("{}: no bone {name}", path.display()))
        };
        let pair = |stem: &str| -> Result<[usize; 2], String> {
            Ok([find(&format!("{stem}_l"))?, find(&format!("{stem}_r"))?])
        };
        let b = Bones {
            root: find("root")?,
            pelvis: find("pelvis")?,
            spine: find("spine")?,
            spine_upper: find("spine_upper")?,
            chest: find("chest")?,
            neck: find("neck")?,
            head: find("head")?,
            clavicle: pair("clavicle")?,
            upperarm: pair("upperarm")?,
            forearm: pair("forearm")?,
            hand: pair("hand")?,
            thigh: pair("thigh")?,
            shin: pair("shin")?,
            foot: pair("foot")?,
            toes: pair("toes")?,
        };
        let head_node = order[b.head];
        let eyes = nodes
            .iter()
            .find(|nd| nd.name() == Some("eyes") && parent_of[nd.index()] == Some(head_node))
            .map(|nd| xf(nd).p)
            .ok_or_else(|| format!("{}: no eyes marker on the head", path.display()))?;
        let at = |i: usize| model[i].p;
        let leg = (
            at(b.shin[0]).distance(at(b.thigh[0])),
            at(b.foot[0]).distance(at(b.shin[0])),
        );
        let arm = (
            at(b.forearm[0]).distance(at(b.upperarm[0])),
            at(b.hand[0]).distance(at(b.forearm[0])),
        );
        let mut elbow_axis = [Vec3::X; 2];
        let mut elbow_rest = 0.0;
        for s in 0..2 {
            let u = (at(b.forearm[s]) - at(b.upperarm[s])).normalize();
            let f = (at(b.hand[s]) - at(b.forearm[s])).normalize();
            elbow_axis[s] = u.cross(f).normalize_or(Vec3::X * SIDES[s]);
            elbow_rest = u.angle_between(f);
        }
        let fingers = names
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                ["index_", "middle_", "ring_", "pinky_", "thumb_"]
                    .iter()
                    .any(|f| n.starts_with(f))
            })
            .map(|(i, _)| i)
            .collect();
        let mut hand_dir = [Vec3::NEG_Y; 2];
        let mut hand_thumb = [Vec3::Z; 2];
        for (s, sfx) in ["_l", "_r"].iter().enumerate() {
            let wrist = at(b.hand[s]);
            if let (Ok(m), Ok(t)) = (
                find(&format!("middle_01{sfx}")),
                find(&format!("thumb_01{sfx}")),
            ) {
                hand_dir[s] = (at(m) - wrist).normalize_or(Vec3::NEG_Y);
                hand_thumb[s] = at(t) - wrist;
            }
        }
        let ankle = at(b.foot[0]);
        let ball = at(b.toes[0]);
        Ok(Self {
            names,
            parent,
            rest,
            model,
            eyes,
            leg,
            arm,
            ankle_h: ankle.y,
            ball_h: ball.y,
            foot_len: (ball - ankle).with_y(0.0).length(),
            elbow_axis,
            elbow_rest,
            fingers,
            hand_dir,
            hand_thumb,
            b,
        })
    }

    /// The number of joints.
    pub fn joints(&self) -> usize {
        self.names.len()
    }
}

// ---------------------------------------------------------------------------------------------
// Postures
// ---------------------------------------------------------------------------------------------

/// One posture's numbers. Angles are radians; flexion is forward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    /// Pelvis joint above the floor, meters, when nothing anchors it to the eyes.
    pub pelvis_h: f32,
    /// The pelvis tipped forward.
    pub hip_tilt: f32,
    /// Spine, upper spine and chest flexion.
    pub flex: [f32; 3],
    /// Arms hanging: out from the body, forward, elbow bend (added to the walk's swing).
    pub arm_out: f32,
    pub arm_fwd: f32,
    pub elbow: f32,
    /// How far the hands rest on the thighs, and on the floor before the knees.
    pub hands_thigh: f32,
    pub hands_floor: f32,
}

impl Key {
    fn mix(&self, o: &Key, t: f32) -> Key {
        let m = |a: f32, b: f32| lerp(a, b, t);
        Key {
            pelvis_h: m(self.pelvis_h, o.pelvis_h),
            hip_tilt: m(self.hip_tilt, o.hip_tilt),
            flex: [
                m(self.flex[0], o.flex[0]),
                m(self.flex[1], o.flex[1]),
                m(self.flex[2], o.flex[2]),
            ],
            arm_out: m(self.arm_out, o.arm_out),
            arm_fwd: m(self.arm_fwd, o.arm_fwd),
            elbow: m(self.elbow, o.elbow),
            hands_thigh: m(self.hands_thigh, o.hands_thigh),
            hands_floor: m(self.hands_floor, o.hands_floor),
        }
    }

    fn scaled_sum(parts: &[(Key, f32)]) -> Key {
        let mut out = Key {
            pelvis_h: 0.0,
            hip_tilt: 0.0,
            flex: [0.0; 3],
            arm_out: 0.0,
            arm_fwd: 0.0,
            elbow: 0.0,
            hands_thigh: 0.0,
            hands_floor: 0.0,
        };
        let total: f32 = parts.iter().map(|p| p.1).sum::<f32>().max(1e-6);
        for (k, w) in parts {
            let w = w / total;
            out.pelvis_h += k.pelvis_h * w;
            out.hip_tilt += k.hip_tilt * w;
            for i in 0..3 {
                out.flex[i] += k.flex[i] * w;
            }
            out.arm_out += k.arm_out * w;
            out.arm_fwd += k.arm_fwd * w;
            out.elbow += k.elbow * w;
            out.hands_thigh += k.hands_thigh * w;
            out.hands_floor += k.hands_floor * w;
        }
        out
    }
}

/// Standing: upright, arms hanging with a soft elbow.
pub const STAND: Key = Key {
    pelvis_h: 0.92,
    hip_tilt: 0.0,
    flex: [0.0, 0.0, 0.0],
    arm_out: 0.1,
    arm_fwd: 0.04,
    elbow: 0.22,
    hands_thigh: 0.0,
    hands_floor: 0.0,
};
/// A standing bow (keirei), about 30 degrees from the hips, hands sliding down the thighs.
pub const STAND_BOW: Key = Key {
    pelvis_h: 0.91,
    hip_tilt: 0.36,
    flex: [0.06, 0.05, 0.05],
    arm_out: 0.03,
    arm_fwd: 0.12,
    elbow: 0.1,
    hands_thigh: 0.0,
    hands_floor: 0.0,
};
/// Sitting upright on a bench, hands on the thighs; the pelvis rolls back a little.
pub const SIT: Key = Key {
    pelvis_h: 0.52,
    hip_tilt: -0.12,
    flex: [0.06, 0.05, 0.03],
    arm_out: 0.1,
    arm_fwd: 0.3,
    elbow: 0.9,
    hands_thigh: 1.0,
    hands_floor: 0.0,
};
/// A seated bow on the bench, about 20 degrees.
pub const SIT_BOW: Key = Key {
    pelvis_h: 0.52,
    hip_tilt: 0.16,
    flex: [0.08, 0.07, 0.05],
    arm_out: 0.1,
    arm_fwd: 0.3,
    elbow: 0.9,
    hands_thigh: 1.0,
    hands_floor: 0.0,
};
/// Seiza: kneeling, sitting back on the heels, trunk upright, hands on the thighs.
pub const SEIZA: Key = Key {
    pelvis_h: 0.24,
    hip_tilt: 0.12,
    flex: [-0.04, 0.0, 0.0],
    arm_out: 0.1,
    arm_fwd: 0.3,
    elbow: 0.9,
    hands_thigh: 1.0,
    hands_floor: 0.0,
};
/// The seated bow from seiza (zarei): the trunk well forward, the hands on the floor before
/// the knees.
pub const SEIZA_BOW: Key = Key {
    pelvis_h: 0.25,
    hip_tilt: 0.62,
    flex: [0.12, 0.1, 0.08],
    arm_out: 0.1,
    arm_fwd: 0.6,
    elbow: 0.4,
    hands_thigh: 0.0,
    hands_floor: 1.0,
};

/// Posture weights: standing (walking included), on a bench, in seiza, and the bow over them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weights {
    pub sit: f32,
    pub kneel: f32,
    pub bow: f32,
}

impl Weights {
    pub fn stand(&self) -> f32 {
        (1.0 - self.sit - self.kneel).clamp(0.0, 1.0)
    }

    /// The blended key.
    pub fn key(&self) -> Key {
        let b = self.bow.clamp(0.0, 1.0);
        Key::scaled_sum(&[
            (STAND.mix(&STAND_BOW, b), self.stand()),
            (SIT.mix(&SIT_BOW, b), self.sit.clamp(0.0, 1.0)),
            (SEIZA.mix(&SEIZA_BOW, b), self.kneel.clamp(0.0, 1.0)),
        ])
    }
}

/// How far into a bow `t` seconds after it starts: down in 1 s, held 1.2 s, up in 1.1 s.
pub fn bow_curve(t: f32) -> f32 {
    if t < 1.0 {
        smoothstep(0.0, 1.0, t)
    } else if t < 2.2 {
        1.0
    } else {
        1.0 - smoothstep(2.2, 3.3, t)
    }
}

/// Seconds a bow takes, down and back up.
pub const BOW_SECONDS: f32 = 3.3;

/// A full breath in extends the chest by this much (radians) and lifts each clavicle by this
/// much: a calm breath moves the sternum a few millimeters, which reads at a few meters only as
/// the shoulders' rise.
const BREATH_EXTEND: f32 = 0.03;
const BREATH_LIFT: f32 = 0.025;

// ---------------------------------------------------------------------------------------------
// The solver
// ---------------------------------------------------------------------------------------------

/// What a body wants this frame, set by whatever drives it (the walker, or later a guest).
#[derive(Component, Clone, Debug, Default)]
pub struct BodyDrive {
    /// The point on the floor the body is placed from, world.
    pub root: Vec3,
    /// The way the trunk faces (yaw as `walk.rs` has it).
    pub yaw: f32,
    /// The eyes' world position, if the body hangs under them (the walker); else the posture's
    /// pelvis height sets it.
    pub eye: Option<Vec3>,
    /// The look: yaw and pitch, world, as the camera has them.
    pub look_yaw: f32,
    pub look_pitch: f32,
    pub weights: Weights,
    /// The gait phase in steps (right heel strike at even values), speed and velocity.
    pub phase: f32,
    pub speed: f32,
    pub velocity: Vec2,
    /// The floor under a bench sitter's feet, or under a kneeler.
    pub floor: f32,
    /// Breathing, -1 (breathed out) to 1 (in): the chest opens and the shoulders lift a little,
    /// the head held level. 0 for the walker, whose camera would bob with it.
    pub breath: f32,
    /// A shift of weight: the trunk leaning toward its left (positive) or right, radians, the
    /// neck taking half of it back so the head stays near level.
    pub lean: f32,
    /// The duel (phase 8): the hands on a sword's grip, the feet's places in a stance, the
    /// pelvis lowered (m) and tipped forward (rad) by bent knees, and the trunk turned toward
    /// its left (rad) through a cut. All zero or `None` for the walker and the seated guest.
    pub hands: Option<Hands>,
    pub feet: Option<[Vec2; 2]>,
    pub drop: f32,
    pub tilt: f32,
    pub twist: f32,
}

/// Where the hands go, in the model's frame (+Z forward, +X the body's left, the root on the
/// floor): each wrist's target, the way its elbow points, and the hand's frame (the fingers'
/// way and the thumb's), each blended in by its weight over the posture's own arm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hands {
    pub wrist: [Vec3; 2],
    pub pole: [Vec3; 2],
    pub dir: [Vec3; 2],
    pub thumb: [Vec3; 2],
    pub weight: [f32; 2],
}

/// One foot's plan: where it is planted, or the swing it is in.
#[derive(Clone, Copy, Debug)]
struct Foot {
    /// The ground point under the ankle when the foot lies flat, world.
    at: Vec3,
    /// The way the foot points (yaw).
    yaw: f32,
    swing: Option<Swing>,
    /// The heel's lift (positive, rolling over the ball) or the toes' (negative), radians.
    pitch: f32,
    /// Raised off the ground in a swing, meters.
    lift: f32,
    /// Where the foot is over the ground this frame, and its yaw: the foothold, or a point
    /// along a swing.
    now: Vec3,
    now_yaw: f32,
}

#[derive(Clone, Copy, Debug)]
struct Swing {
    from: Vec3,
    from_yaw: f32,
    to: Vec3,
    to_yaw: f32,
    /// 0 to 1.
    t: f32,
    /// Seconds, for a step taken standing; a gait step follows the phase instead.
    secs: f32,
    gait: bool,
}

/// A solved pose.
#[derive(Clone, Debug, Default)]
pub struct Pose {
    /// Every joint in the model.
    pub model: Vec<Xf>,
    /// The model's placement in the world.
    pub world: Xf,
    /// How far the bow moves the eyes, and how it turns the head, world (applied to the camera
    /// when the walker bows).
    pub bow_eye: Vec3,
    pub bow_turn: Quat,
    /// Each foot is planted (not swinging): for footprints, and the tests.
    #[allow(dead_code)]
    pub planted: [bool; 2],
}

/// Stance part of a gait cycle (heel strike to toe-off), out of a stride of two steps.
const STANCE: f32 = 0.6;
/// The heel's greatest lift at toe-off, radians.
const HEEL_OFF: f32 = 0.6;
/// The toes up at heel strike, radians.
const HEEL_STRIKE: f32 = 0.22;
/// The back of the heel behind the ankle, meters.
const HEEL_BACK: f32 = 0.06;
/// Feet apart walking and standing, from the body's midline, meters.
const WALK_TRACK: f32 = 0.085;
const STAND_TRACK: f32 = 0.11;
/// Toes turned out standing, radians.
const TOE_OUT: f32 = 0.12;
/// How far ahead of the pelvis a foot lands, as a fraction of the step.
const LAND_AHEAD: f32 = 0.42;
/// A standing foot steps once it is this far from its place, meters, or turned this far.
const STEP_SLACK: f32 = 0.07;
const TURN_SLACK: f32 = 0.5;
/// Seconds a standing step takes.
const STEP_SECONDS: f32 = 0.38;
/// Knees and heels above the floor in seiza: the knee joint over the kneecap, the ankle over
/// the top of the foot.
const SEIZA_KNEE_H: f32 = 0.06;
const SEIZA_ANKLE_H: f32 = 0.065;

/// A body's moving state.
#[derive(Clone, Debug)]
pub struct BodyState {
    feet: [Foot; 2],
    ready: bool,
    /// The pelvis in the world last frame.
    pelvis: Vec3,
    /// Walking amplitude, 0 still to about 1.5 brisk, smoothed.
    walk: f32,
}

impl Default for BodyState {
    fn default() -> Self {
        let foot = Foot {
            at: Vec3::ZERO,
            yaw: 0.0,
            swing: None,
            pitch: 0.0,
            lift: 0.0,
            now: Vec3::ZERO,
            now_yaw: 0.0,
        };
        Self {
            feet: [foot; 2],
            ready: false,
            pelvis: Vec3::ZERO,
            walk: 0.0,
        }
    }
}

/// The upper body's rotations, as changes from rest in the model's axes.
struct Upper {
    c: Vec<Quat>,
}

impl BodyState {
    /// Poses the body for one frame of `dt` seconds. `ground` gives the floor's height at a
    /// world point.
    pub fn solve(
        &mut self,
        sk: &Skeleton,
        drive: &BodyDrive,
        ground: &dyn Fn(Vec2) -> f32,
        dt: f32,
    ) -> Pose {
        let b = &sk.b;
        let w = drive.weights;
        let rot = facing(drive.yaw);
        let to_model = |p: Vec3| rot.inverse() * (p - drive.root);
        let to_world = |p: Vec3| drive.root + rot * p;
        let heading = Vec2::new(-drive.yaw.sin(), -drive.yaw.cos());
        let right = Vec2::new(drive.yaw.cos(), -drive.yaw.sin());

        // Walking amplitude follows speed, but only standing up.
        let target = (drive.speed / 1.3).clamp(0.0, 1.5) * w.stand() * (1.0 - w.bow);
        self.walk += (target - self.walk) * (1.0 - (-8.0 * dt).exp());
        let walk = self.walk;
        let gait = (std::f32::consts::PI * drive.phase).cos();

        // ----- The upper body, with the pelvis at the model's origin for now.
        let mut key = w.key();
        let mut key_nobow = Weights { bow: 0.0, ..w }.key();
        key.hip_tilt += drive.tilt;
        key_nobow.hip_tilt += drive.tilt;
        key.pelvis_h -= drive.drop;
        let rel_yaw = angle_diff(drive.yaw, drive.look_yaw).clamp(-1.5, 1.5);
        // `look` scales how far the neck and head follow the look: a bow keeps the neck in line
        // with the back, so the look fades as the bow deepens.
        let upper = |k: &Key, look_flex: f32, look: f32| -> Upper {
            let look_flex = look_flex * look;
            let rel_yaw = rel_yaw * look;
            let mut c = vec![Quat::IDENTITY; sk.joints()];
            // The pelvis turns with the leading leg (the right at even phase), the chest against.
            let pelvis_yaw = 0.07 * walk * gait;
            let lean = 0.05 * walk;
            c[b.pelvis] = Quat::from_rotation_y(pelvis_yaw) * Quat::from_rotation_x(k.hip_tilt);
            c[b.spine] = c[b.pelvis]
                * Quat::from_rotation_y(-0.6 * pelvis_yaw)
                * Quat::from_rotation_x(k.flex[0] + lean);
            if drive.twist != 0.0 {
                // A cut turns the trunk from the hips up, a third at each of the three joints.
                c[b.spine] *= Quat::from_rotation_y(drive.twist / 3.0);
            }
            if drive.lean != 0.0 {
                // A side bend from the lower spine (model +Z is forward; turning about it by a
                // negative angle tips the trunk toward the body's left).
                c[b.spine] *= Quat::from_rotation_z(-drive.lean);
            }
            c[b.spine_upper] = c[b.spine]
                * Quat::from_rotation_y(-0.6 * pelvis_yaw + 0.08 * rel_yaw + drive.twist / 3.0)
                * Quat::from_rotation_x(k.flex[1]);
            // Looking far down bends the chest too, up to 0.3 rad.
            let chest_extra = (look_flex - 1.1).clamp(0.0, 0.3);
            c[b.chest] = c[b.spine_upper]
                * Quat::from_rotation_y(-0.5 * pelvis_yaw + 0.12 * rel_yaw + drive.twist / 3.0)
                * Quat::from_rotation_x(k.flex[2] + chest_extra);
            if drive.breath != 0.0 {
                // Breathing in straightens the upper back a little.
                c[b.spine_upper] *= Quat::from_rotation_x(-BREATH_EXTEND * 0.5 * drive.breath);
                c[b.chest] *= Quat::from_rotation_x(-BREATH_EXTEND * drive.breath);
            }
            for s in 0..2 {
                c[b.clavicle[s]] = c[b.chest];
                if drive.breath != 0.0 {
                    // The shoulders rise: the clavicle's outer end lifts about the forward axis.
                    c[b.clavicle[s]] =
                        Quat::from_rotation_z(SIDES[s] * BREATH_LIFT * drive.breath) * c[b.chest];
                }
            }
            let head_flex = (look_flex - chest_extra).clamp(-0.9, 1.1);
            // The trunk has already turned 0.2 of the look.
            let yaw_left = rel_yaw * 0.8;
            // Bowing, the neck straightens a little out of its forward rest, so the head stays
            // in line with the back.
            c[b.neck] = c[b.chest]
                * Quat::from_rotation_y(yaw_left * 0.4)
                * Quat::from_rotation_x(head_flex * 0.4 - 0.2 * (1.0 - look));
            if drive.breath != 0.0 || drive.lean != 0.0 {
                // The neck gives back the breath's extension and half the lean, so the head
                // stays near level.
                c[b.neck] *= Quat::from_rotation_x(BREATH_EXTEND * 1.5 * drive.breath)
                    * Quat::from_rotation_z(0.5 * drive.lean);
            }
            c[b.head] = c[b.neck]
                * Quat::from_rotation_y(yaw_left * 0.6)
                * Quat::from_rotation_x(head_flex * 0.6);
            Upper { c }
        };
        // The look's pitch less what the trunk already gives (bow excluded: a bow carries the
        // head down with it).
        let trunk = key_nobow.hip_tilt + key_nobow.flex.iter().sum::<f32>() + 0.05 * walk;
        let look_flex = -drive.look_pitch - trunk;
        let up_bow = upper(&key, look_flex, 1.0 - w.bow.clamp(0.0, 1.0));
        let up_still = upper(&key_nobow, look_flex, 1.0);

        let mut mp = vec![Vec3::ZERO; sk.joints()];
        let mut mq = vec![Quat::IDENTITY; sk.joints()];
        let mut c = up_bow.c.clone();
        // Forward kinematics of one bone from its parent.
        let fk = |i: usize, c: &[Quat], mp: &mut [Vec3], mq: &mut [Quat]| {
            mq[i] = (c[i] * sk.model[i].q).normalize();
            if let Some(p) = sk.parent[i] {
                mp[i] = mp[p] + mq[p] * sk.rest[i].p;
            }
        };
        let eye_of = |c: &[Quat]| -> (Vec3, Quat) {
            // From the pelvis at the origin up to the head.
            let chain = [b.pelvis, b.spine, b.spine_upper, b.chest, b.neck, b.head];
            let mut p = Vec3::ZERO;
            let mut q = (c[b.pelvis] * sk.model[b.pelvis].q).normalize();
            for w in chain.windows(2) {
                p += q * sk.rest[w[1]].p;
                q = (c[w[1]] * sk.model[w[1]].q).normalize();
            }
            (p + q * sk.eyes, q)
        };
        let (eye_bow, head_bow) = eye_of(&up_bow.c);
        let (eye_still, head_still) = eye_of(&up_still.c);

        // ----- The pelvis: under the eyes, or at the posture's height.
        let floor0 = ground(drive.root.xz());
        let mut pelvis = match drive.eye {
            Some(e) => to_model(e) - eye_still,
            None => Vec3::new(0.0, floor0 - drive.root.y + key.pelvis_h, 0.0),
        };
        let pelvis_world = to_world(pelvis);
        if !self.ready {
            self.ready = true;
            self.pelvis = pelvis_world;
            for (s, foot) in self.feet.iter_mut().enumerate() {
                let xz = pelvis_world.xz() + right * (-SIDES[s] * STAND_TRACK);
                foot.at = xz.extend(ground(xz)).xzy();
                foot.yaw = drive.yaw - SIDES[s] * -TOE_OUT;
                foot.swing = None;
            }
        }

        // ----- The feet's plan (world): gait steps, or standing steps to their places.
        let moving = drive.speed > 0.25 && w.stand() > 0.5 && w.bow < 0.5;
        let cadence = walk::cadence(drive.speed.max(0.3));
        let step = walk::step_length(drive.speed.max(0.3), 0.0);
        let dir = drive.velocity.normalize_or(heading);
        let mut planted = [true; 2];
        let place_of = |s: usize| match drive.feet {
            // A stance: the feet's places in the model's frame, from the root.
            Some(f) => to_world(Vec3::new(f[s].x, 0.0, f[s].y)).xz(),
            None => self.pelvis.xz() + right * (-SIDES[s] * STAND_TRACK),
        };
        let offs = [0, 1].map(|s| self.feet[s].at.xz().distance(place_of(s)));
        for s in 0..2 {
            // The left foot's cycle is a step behind the right's.
            let side = -SIDES[s]; // +1 to the body's right
            let foot_yaw_stand = drive.yaw + SIDES[s] * TOE_OUT;
            if moving {
                let c = ((drive.phase - if s == 0 { 1.0 } else { 0.0 }) * 0.5).rem_euclid(1.0);
                if c >= STANCE {
                    let u = (c - STANCE) / (1.0 - STANCE);
                    let left = (1.0 - c) * 2.0 / cadence;
                    let land = self.pelvis.xz()
                        + drive.velocity * left
                        + dir * (LAND_AHEAD * step)
                        + Vec2::new(dir.y, -dir.x) * (-side * WALK_TRACK);
                    let land3 = land.extend(ground(land)).xzy();
                    let land_yaw = drive.yaw + SIDES[s] * TOE_OUT * 0.5;
                    let foot = &mut self.feet[s];
                    let sw = foot.swing.get_or_insert(Swing {
                        from: foot.at,
                        from_yaw: foot.yaw,
                        to: land3,
                        to_yaw: land_yaw,
                        t: 0.0,
                        secs: 0.0,
                        gait: true,
                    });
                    sw.gait = true;
                    sw.to = land3;
                    sw.to_yaw = land_yaw;
                    sw.t = sw.t.max(u);
                    planted[s] = false;
                } else {
                    let foot = &mut self.feet[s];
                    if let Some(sw) = foot.swing.take() {
                        foot.at = sw.to;
                        foot.yaw = sw.to_yaw;
                    }
                    // The heel peels off over the ball late in stance; the toes come down
                    // after heel strike.
                    foot.pitch = HEEL_OFF * smoothstep(0.32, STANCE, c) * walk.min(1.0)
                        - HEEL_STRIKE * (1.0 - smoothstep(0.0, 0.1, c)) * walk.min(1.0);
                    foot.lift = 0.0;
                }
            } else {
                // Standing: finish a swing as a quick step to the foot's place, or step when
                // the foot is out of place.
                let place = place_of(s);
                let place3 = place.extend(ground(place)).xzy();
                let busy = self.feet[1 - s].swing.is_some();
                let foot = &mut self.feet[s];
                let off = foot.at.xz().distance(place);
                let turned = angle_diff(foot.yaw, foot_yaw_stand).abs();
                if let Some(sw) = foot.swing.as_mut() {
                    if sw.gait {
                        sw.gait = false;
                        sw.secs = STEP_SECONDS * (1.0 - sw.t).max(0.4);
                        sw.from = sw.from.lerp(sw.to, sw.t);
                        sw.t = 0.0;
                    }
                    sw.to = place3;
                    sw.to_yaw = foot_yaw_stand;
                } else if !busy
                    && w.stand() > 0.5
                    && (off > STEP_SLACK || turned > TURN_SLACK)
                    && off >= offs[1 - s] - 1e-4
                {
                    foot.swing = Some(Swing {
                        from: foot.at,
                        from_yaw: foot.yaw,
                        to: place3,
                        to_yaw: foot_yaw_stand,
                        t: 0.0,
                        secs: STEP_SECONDS,
                        gait: false,
                    });
                }
                let foot = &mut self.feet[s];
                if let Some(sw) = foot.swing.as_mut() {
                    sw.t = (sw.t + dt / sw.secs.max(0.05)).min(1.0);
                    planted[s] = false;
                    if sw.t >= 1.0 {
                        foot.at = sw.to;
                        foot.yaw = sw.to_yaw;
                        foot.swing = None;
                        planted[s] = true;
                    }
                }
                let foot = &mut self.feet[s];
                if foot.swing.is_none() {
                    foot.pitch *= (-12.0 * dt).exp();
                    foot.lift = 0.0;
                }
            }
            // Where a swinging foot is now: along the ground, lifted in an arc, the heel up
            // early and the toes up for the landing.
            let foot = &mut self.feet[s];
            match foot.swing {
                Some(sw) => {
                    let e = smoothstep(0.0, 1.0, sw.t);
                    let xz = sw.from.xz().lerp(sw.to.xz(), e);
                    let arc = (std::f32::consts::PI * sw.t).sin();
                    foot.lift = if sw.gait { 0.06 } else { 0.035 } * arc;
                    foot.pitch = if sw.gait {
                        lerp(HEEL_OFF * walk.min(1.0), -HEEL_STRIKE * walk.min(1.0), e)
                    } else {
                        0.15 * arc
                    };
                    foot.now = xz.extend(ground(xz)).xzy();
                    foot.now_yaw = sw.from_yaw + angle_diff(sw.from_yaw, sw.to_yaw) * e;
                }
                None => {
                    foot.now = foot.at;
                    foot.now_yaw = foot.yaw;
                }
            }
        }

        // ----- The legs.
        let floor_m = to_model(Vec3::new(0.0, drive.floor, 0.0) + drive.root.with_y(0.0)).y;
        let ground_m = floor0 - drive.root.y;
        // Hip joints for a pelvis at `pelvis`.
        let pelvis_q = (c[b.pelvis] * sk.model[b.pelvis].q).normalize();
        let hip_at = |pelvis: Vec3, s: usize| pelvis + pelvis_q * sk.rest[b.thigh[s]].p;
        let (l1, l2) = sk.leg;
        let mut targets = [(Vec3::ZERO, Vec3::Z); 2];
        let mut foot_rot = [Quat::IDENTITY; 2];
        for (s, target) in targets.iter_mut().enumerate() {
            let side = SIDES[s];
            // Standing: from the plan. The ankle sits over the foot's ground point, pivoting
            // over the ball (heel off) or the heel (toes up), and lifted in a swing.
            let foot = &self.feet[s];
            let (g, yaw) = (foot.now, foot.now_yaw);
            let fq = facing(yaw);
            let normal = {
                let d = 0.08;
                let h = |dx: f32, dz: f32| ground(g.xz() + Vec2::new(dx, dz));
                Vec3::new(h(-d, 0.0) - h(d, 0.0), 2.0 * d, h(0.0, -d) - h(0.0, d)).normalize()
            };
            let tilt = Quat::from_rotation_arc(Vec3::Y, normal).slerp(Quat::IDENTITY, 0.4);
            let pitch = Quat::from_rotation_x(foot.pitch);
            let local_ankle = Vec3::new(0.0, sk.ankle_h, 0.0);
            let ankle_local = if foot.pitch >= 0.0 {
                let ball = Vec3::new(0.0, sk.ball_h, sk.foot_len);
                ball + pitch * (local_ankle - ball)
            } else {
                let heel = Vec3::new(0.0, 0.0, -HEEL_BACK);
                heel + pitch * (local_ankle - heel)
            };
            let stand_ankle = to_model(g + tilt * (fq * ankle_local) + Vec3::Y * foot.lift);
            let stand_rot = rot.inverse() * tilt * fq * pitch;
            let stand_pole = rot.inverse() * (fq * Vec3::new(side * 0.15, 0.0, 1.0));
            // On a bench: feet flat before the knees, a little apart.
            let hip = hip_at(pelvis, s);
            let sit_ankle = Vec3::new(hip.x + side * 0.03, floor_m + sk.ankle_h, hip.z + 0.44);
            let sit_rot = Quat::from_rotation_y(side * TOE_OUT);
            let sit_pole = Vec3::new(side * 0.1, 0.4, 1.0);
            // Seiza: knee on the floor ahead, shin flat back to the ankle under the seat,
            // the top of the foot on the floor.
            // Knee and foot rest on the ground where they are, which slopes at the pond's rim.
            // (The hip's height over the knee is capped, so the knee does not race back under
            // the hip as the hip rises out of the posture.)
            let ground_at = |p: Vec3| ground(to_world(p).xz()) - drive.root.y;
            let knee_at = |knee_y: f32| {
                let rise = (hip.y - knee_y).clamp(0.0, 0.85 * l1);
                Vec3::new(hip.x * 0.9, knee_y, hip.z + (l1 * l1 - rise * rise).sqrt())
            };
            let knee_y = ground_at(knee_at(ground_m + SEIZA_KNEE_H)) + SEIZA_KNEE_H;
            let knee = knee_at(knee_y);
            let ankle_y = ground_at(Vec3::new(hip.x * 0.75, 0.0, hip.z)) + SEIZA_ANKLE_H;
            let back = (l2 * l2 - (knee_y - ankle_y).powi(2)).max(0.0).sqrt();
            let seiza_ankle = Vec3::new(hip.x * 0.75, ankle_y, knee.z - back);
            let seiza_rot = basis(Vec3::new(0.0, -0.17, -1.0), Vec3::new(0.0, -1.0, 0.17));
            let seiza_pole = Vec3::new(side * 0.1, 0.0, 1.0);

            let (ws, wsit, wk) = (w.stand(), w.sit.clamp(0.0, 1.0), w.kneel.clamp(0.0, 1.0));
            let total = (ws + wsit + wk).max(1e-6);
            let ankle = (stand_ankle * ws + sit_ankle * wsit + seiza_ankle * wk) / total;
            let pole = (stand_pole * ws + sit_pole * wsit + seiza_pole * wk).normalize_or(Vec3::Z);
            *target = (ankle, pole);
            let mut q = stand_rot;
            if wsit > 0.0 {
                q = q.slerp(sit_rot, wsit / (ws + wsit).max(1e-6));
            }
            if wk > 0.0 {
                q = q.slerp(seiza_rot, wk / total);
            }
            foot_rot[s] = q;
        }
        // Drop the pelvis if a leg cannot reach (a straight leg stays 2 mm short of full).
        let reach = l1 + l2 - 0.002;
        let mut drop = 0.0f32;
        for (s, (ankle, _)) in targets.iter().enumerate() {
            let hip = hip_at(pelvis, s);
            let flat = (hip - *ankle).with_y(0.0).length_squared();
            let need = hip.y - ankle.y - (reach * reach - flat).max(0.0).sqrt();
            drop = drop.max(need);
        }
        pelvis.y -= drop.max(0.0);

        // ----- Forward kinematics: the trunk and head.
        mp[b.pelvis] = pelvis;
        for i in 0..sk.joints() {
            if i == b.root {
                mq[i] = sk.model[i].q;
                mp[i] = sk.model[i].p;
            }
        }
        let trunk_chain = [
            b.pelvis,
            b.spine,
            b.spine_upper,
            b.chest,
            b.neck,
            b.head,
            b.clavicle[0],
            b.clavicle[1],
        ];
        for &i in &trunk_chain {
            if i == b.pelvis {
                mq[i] = (c[i] * sk.model[i].q).normalize();
            } else {
                fk(i, &c, &mut mp, &mut mq);
            }
        }

        // ----- The legs by IK, then the feet.
        for s in 0..2 {
            let (t, i_s, f) = (b.thigh[s], b.shin[s], b.foot[s]);
            fk(t, &c, &mut mp, &mut mq);
            let hip = mp[t];
            let (ankle, pole) = targets[s];
            let (knee, ankle) = two_bone(hip, l1, l2, ankle, pole);
            let side = pole.cross(ankle - hip).normalize_or(Vec3::X);
            let rest_thigh = (sk.model[i_s].p - sk.model[t].p).normalize();
            let rest_shin = (sk.model[f].p - sk.model[i_s].p).normalize();
            c[t] = frame(knee - hip, side) * frame(rest_thigh, Vec3::X).inverse();
            fk(t, &c, &mut mp, &mut mq);
            c[i_s] = frame(ankle - knee, side) * frame(rest_shin, Vec3::X).inverse();
            fk(i_s, &c, &mut mp, &mut mq);
            c[f] = foot_rot[s];
            fk(f, &c, &mut mp, &mut mq);
            // The toes stay flat as the heel lifts.
            let lift = self.feet[s].pitch.max(0.0) * w.stand();
            c[b.toes[s]] = c[f] * Quat::from_rotation_x(-lift);
            fk(b.toes[s], &c, &mut mp, &mut mq);
        }

        // ----- The arms: hanging and swinging, or reaching for the thighs or the floor.
        for s in 0..2 {
            let side = SIDES[s];
            let (u, fa, h) = (b.upperarm[s], b.forearm[s], b.hand[s]);
            fk(u, &c, &mut mp, &mut mq);
            let rest_u = (sk.model[fa].p - sk.model[u].p).normalize();
            let rest_f = (sk.model[h].p - sk.model[fa].p).normalize();
            let axis0 = sk.elbow_axis[s];
            // Hanging, relative to the chest: down and a little out, swung forward with the
            // other side's leg.
            let swing = 0.28 * walk.min(1.3) * gait * side;
            let hang = Vec3::new(side * key.arm_out.sin(), -1.0, 0.0).normalize();
            let fwd = key.arm_fwd + swing;
            let c_hang =
                c[b.chest] * Quat::from_rotation_x(-fwd) * Quat::from_rotation_arc(rest_u, hang);
            let elbow = key.elbow + 0.25 * walk * (0.5 + 0.5 * (swing / 0.28).clamp(-1.0, 1.0));
            let hinge = c_hang * axis0;
            let c_fore = Quat::from_axis_angle(hinge, elbow - sk.elbow_rest) * c_hang;
            // Where that hanging arm puts the wrist, and the way its elbow points.
            let shoulder = mp[u];
            let elbow_at = shoulder + c_hang * (sk.model[fa].p - sk.model[u].p);
            let wrist_hang = elbow_at + c_fore * (sk.model[h].p - sk.model[fa].p);
            let pole_hang = (wrist_hang - shoulder).cross(hinge);
            // Reaching: the hands on the thighs (a hand's length above the bone, toward the
            // knee) or on the floor before the knees. The wrist and the pole blend between
            // hanging and reaching, and the arm always comes from IK, so the blend is smooth.
            let reach = (key.hands_thigh + key.hands_floor).clamp(0.0, 1.0);
            // Resting, the hand lies palm down, the fingers along the thigh (or forward on the
            // floor) and the thumb toward the body's midline.
            let mut palm = (Vec3::Z, Vec3::X * -side);
            let (goal, pole) = if reach > 1e-3 {
                let hip = mp[b.thigh[s]];
                let knee = mp[b.shin[s]];
                let on_thigh = hip.lerp(knee, 0.72) + Vec3::new(-side * 0.02, 0.1, 0.0);
                let on_floor = Vec3::new(side * 0.16, ground_m + 0.04, knee.z + 0.12);
                let goal = (on_thigh * key.hands_thigh + on_floor * key.hands_floor)
                    / (key.hands_thigh + key.hands_floor);
                let along = (knee - hip).normalize_or(Vec3::Z);
                palm.0 = (along * key.hands_thigh + Vec3::new(0.0, -0.15, 1.0) * key.hands_floor)
                    .normalize_or(Vec3::Z);
                // The wrist stops a hand's breadth short of where the palm rests.
                let goal = goal - (goal - shoulder).normalize_or(Vec3::NEG_Y) * 0.06;
                let pole_reach = Vec3::new(side * 0.7, -0.3, -1.0).normalize();
                (
                    wrist_hang.lerp(goal, reach),
                    pole_hang.normalize_or(pole_reach).lerp(pole_reach, reach),
                )
            } else {
                (wrist_hang, pole_hang)
            };
            // The duel's grip: the wrist, elbow and hand blend toward the sword's.
            let held = drive.hands.map_or(0.0, |h| h.weight[s].clamp(0.0, 1.0));
            let (goal, pole) = match drive.hands {
                Some(h) if held > 0.0 => (
                    goal.lerp(h.wrist[s], held),
                    pole.normalize_or(Vec3::NEG_Y)
                        .lerp(h.pole[s].normalize_or(Vec3::NEG_Y), held),
                ),
                _ => (goal, pole),
            };
            let (elb, wrist) = two_bone(shoulder, sk.arm.0, sk.arm.1, goal, pole);
            // The hinge from the pole, which stays put as the arm straightens.
            let hinge = pole.cross(wrist - shoulder).normalize_or(hinge);
            let cu = frame(elb - shoulder, hinge) * frame(rest_u, axis0).inverse();
            let cf = frame(wrist - elb, hinge) * frame(rest_f, axis0).inverse();
            c[u] = cu;
            fk(u, &c, &mut mp, &mut mq);
            c[fa] = cf;
            fk(fa, &c, &mut mp, &mut mq);
            c[h] = if reach > 1e-3 {
                let rest = frame(sk.hand_dir[s], sk.hand_thumb[s]);
                cf.slerp(frame(palm.0, palm.1) * rest.inverse(), reach)
            } else {
                cf
            };
            if let Some(hd) = drive.hands
                && held > 0.0
            {
                let rest = frame(sk.hand_dir[s], sk.hand_thumb[s]);
                c[h] = c[h].slerp(frame(hd.dir[s], hd.thumb[s]) * rest.inverse(), held);
            }
            fk(h, &c, &mut mp, &mut mq);
        }

        // ----- Everything else follows its parent; the fingers curl a little.
        let mut done = vec![false; sk.joints()];
        for &i in trunk_chain.iter().chain(&[b.root]) {
            done[i] = true;
        }
        for s in 0..2 {
            for i in [
                b.thigh[s],
                b.shin[s],
                b.foot[s],
                b.toes[s],
                b.upperarm[s],
                b.forearm[s],
                b.hand[s],
            ] {
                done[i] = true;
            }
        }
        for i in 0..sk.joints() {
            if done[i] {
                continue;
            }
            let Some(p) = sk.parent[i] else { continue };
            let curl = if sk.fingers.contains(&i) {
                let n = &sk.names[i];
                // A hand on a sword's grip closes round it.
                let side = usize::from(n.ends_with("_r"));
                let held = drive.hands.map_or(0.0, |h| h.weight[side].clamp(0.0, 1.0));
                if n.starts_with("thumb_") {
                    0.1 + 0.25 * held
                } else {
                    0.28 + 0.5 * held
                }
            } else {
                0.0
            };
            // A finger bends about its own sideways axis (local X).
            let parent_change = c[p];
            let rest_x = sk.model[i].q * Vec3::X;
            c[i] = Quat::from_axis_angle(parent_change * rest_x, curl) * parent_change;
            fk(i, &c, &mut mp, &mut mq);
        }

        let model: Vec<Xf> = mp.iter().zip(&mq).map(|(&p, &q)| Xf { p, q }).collect();
        let world = Xf {
            p: drive.root,
            q: rot,
        };
        let bow_eye = rot * (eye_bow - eye_still);
        let bow_turn = rot * (head_bow * head_still.inverse()) * rot.inverse();
        self.pelvis = to_world(pelvis);
        Pose {
            model,
            world,
            bow_eye,
            bow_turn,
            planted,
        }
    }
}

/// Local transforms for every joint of a solved pose (the root keeps its rest).
pub fn locals(sk: &Skeleton, model: &[Xf]) -> Vec<Xf> {
    (0..sk.joints())
        .map(|i| match sk.parent[i] {
            Some(p) => model[p].inverse().mul(&model[i]),
            None => sk.rest[i],
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Colliders
// ---------------------------------------------------------------------------------------------

/// A sphere on the body, world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodySphere {
    pub center: Vec3,
    pub radius: f32,
    /// The bone it rides on (an index into the skeleton's joints).
    pub bone: u16,
}

/// The body's collision spheres, refreshed every frame after the pose: chains along each limb,
/// pairs across the trunk. For the kimono's cloth (phase 2).
#[derive(Component, Clone, Debug, Default)]
pub struct BodyColliders(pub Vec<BodySphere>);

/// A run of spheres along a bone from its joint toward the next joint, `n` of them from
/// fraction `from` to `to`, radii from `r0` to `r1`, set off sideways by `x` (model x, mirrored
/// on the right) and forward by `z`. Sizes measured off the mesh by `tools/blender/body.py`.
struct Run {
    bone: &'static str,
    next: &'static str,
    n: usize,
    from: f32,
    to: f32,
    r0: f32,
    r1: f32,
    x: f32,
    z: f32,
}

const RUNS: &[Run] = &[
    // The hips and belly: two columns either side of the spine, set a little forward.
    run("pelvis", "spine", 1, 0.3, 0.3, 0.115, 0.115, 0.055, 0.0),
    run(
        "spine",
        "spine_upper",
        2,
        0.0,
        1.0,
        0.115,
        0.11,
        0.05,
        0.015,
    ),
    run("spine_upper", "chest", 1, 0.5, 0.5, 0.11, 0.11, 0.055, 0.01),
    run("chest", "neck", 3, 0.0, 0.8, 0.115, 0.1, 0.065, 0.0),
    run("neck", "head", 2, 0.0, 1.0, 0.055, 0.05, 0.0, 0.01),
    run("head", "eyes", 1, 0.55, 0.55, 0.1, 0.1, 0.0, -0.03),
    // Limbs (per side).
    run("upperarm", "forearm", 3, 0.1, 0.9, 0.052, 0.042, 0.0, 0.0),
    run("forearm", "hand", 3, 0.05, 0.95, 0.038, 0.028, 0.0, 0.0),
    run("hand", "middle_01", 1, 0.6, 0.6, 0.038, 0.038, 0.0, 0.0),
    run("thigh", "shin", 4, 0.1, 0.95, 0.085, 0.058, 0.0, 0.0),
    run("shin", "foot", 4, 0.05, 0.95, 0.055, 0.04, 0.0, 0.0),
    run("foot", "toes", 2, 0.0, 1.0, 0.045, 0.04, 0.0, 0.0),
];

#[allow(clippy::too_many_arguments)]
const fn run(
    bone: &'static str,
    next: &'static str,
    n: usize,
    from: f32,
    to: f32,
    r0: f32,
    r1: f32,
    x: f32,
    z: f32,
) -> Run {
    Run {
        bone,
        next,
        n,
        from,
        to,
        r0,
        r1,
        x,
        z,
    }
}

/// One sphere of the layout, in the model: bone, the point between the joints, the offset.
#[derive(Clone, Copy, Debug)]
pub struct SphereSpec {
    pub bone: usize,
    pub next: Option<usize>,
    pub t: f32,
    pub radius: f32,
    /// Offset in the model's rest axes (rotated with the bone).
    pub offset: Vec3,
}

/// The sphere layout for a skeleton.
pub fn sphere_layout(sk: &Skeleton) -> Vec<SphereSpec> {
    let find = |n: &str| sk.names.iter().position(|x| x == n);
    let mut out = Vec::new();
    for r in RUNS {
        let sided = find(r.bone).is_none();
        let sides: &[(f32, &str)] = if sided {
            &[(1.0, "_l"), (-1.0, "_r")]
        } else if r.x != 0.0 {
            &[(1.0, ""), (-1.0, "")]
        } else {
            &[(1.0, "")]
        };
        for &(sign, suffix) in sides {
            let Some(bone) = find(&format!("{}{suffix}", r.bone)) else {
                continue;
            };
            let next = if r.next == "eyes" {
                None
            } else {
                find(&format!("{}{suffix}", r.next))
            };
            for k in 0..r.n {
                let u = if r.n == 1 {
                    0.0
                } else {
                    k as f32 / (r.n - 1) as f32
                };
                out.push(SphereSpec {
                    bone,
                    next,
                    t: lerp(r.from, r.to, u),
                    radius: lerp(r.r0, r.r1, u),
                    offset: Vec3::new(sign * r.x, 0.0, r.z),
                });
            }
        }
    }
    out
}

/// The spheres for a pose, world space.
pub fn spheres(sk: &Skeleton, layout: &[SphereSpec], pose: &Pose) -> Vec<BodySphere> {
    layout
        .iter()
        .map(|s| {
            let m = pose.model[s.bone];
            let end = match s.next {
                Some(n) => pose.model[n].p,
                // The head's run ends at the eyes.
                None => m.point(sk.eyes),
            };
            let change = m.q * sk.model[s.bone].q.inverse();
            let c = m.p.lerp(end, s.t) + change * s.offset;
            BodySphere {
                center: pose.world.point(c),
                radius: s.radius,
                bone: s.bone as u16,
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The body in the world
// ---------------------------------------------------------------------------------------------

/// A body: its skeleton (shared between bodies of one model), its joints once the model has
/// spawned, the solver's state and the last pose.
#[derive(Component)]
pub struct Body {
    pub skeleton: Arc<Skeleton>,
    pub layout: Arc<Vec<SphereSpec>>,
    pub state: BodyState,
    /// Joint entities in the skeleton's order, once found.
    pub joints: Vec<Entity>,
    /// Mesh entities of the head.
    pub head: Vec<Entity>,
    pub pose: Option<Pose>,
}

impl Body {
    pub fn new(skeleton: Arc<Skeleton>) -> Self {
        let layout = Arc::new(sphere_layout(&skeleton));
        Self {
            skeleton,
            layout,
            state: BodyState::default(),
            joints: Vec::new(),
            head: Vec::new(),
            pose: None,
        }
    }
}

/// The walker's own body: first person, the camera's bow, the outside view.
#[derive(Component, Default)]
pub struct WalkerBody {
    /// Seconds into a bow, if bowing.
    bow: Option<f32>,
    /// Held bowing (`--pose bow`).
    hold_bow: bool,
    /// The trunk's yaw, smoothed.
    yaw: f32,
    yaw_ready: bool,
    /// The outside camera's angle round from behind, degrees, when it is on.
    third: Option<f32>,
    /// The head's layers as last set (true: drawn).
    head_drawn: Option<bool>,
    /// Seen from a camera of its own (the duel's shots): the head is drawn and the camera is
    /// left alone.
    pub outside: bool,
}

/// `--third-person DEG` and `--pose bow`, read here so `main.rs` stays small.
#[derive(Resource, Default, Clone)]
pub(crate) struct BodyArgs {
    third: Option<f32>,
    bow: bool,
}

impl BodyArgs {
    fn from_env() -> Self {
        let mut out = Self::default();
        let mut args = std::env::args().skip(1);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--third-person" => {
                    out.third = Some(args.next().and_then(|v| v.parse().ok()).unwrap_or(0.0));
                }
                "--pose" => out.bow = args.next().as_deref() == Some("bow"),
                _ => {}
            }
        }
        out
    }
}

/// Time spent posing bodies, logged every 600 frames at `RUST_LOG=stream_garden=debug`.
#[derive(Resource, Default)]
pub(crate) struct BodyTiming {
    total: f64,
    frames: u32,
}

/// The body systems' set, after the walker and before transforms propagate.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct BodySystems;

pub struct BodyPlugin;

impl Plugin for BodyPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(BodyArgs::from_env())
            .init_resource::<BodyTiming>()
            .add_systems(Startup, spawn_walker_body)
            .add_systems(
                Update,
                (
                    bind_joints,
                    light_heads,
                    drive_walker,
                    pose_bodies,
                    walker_camera,
                )
                    .chain()
                    .in_set(BodySystems)
                    .after(walk::WalkSystems),
            );
    }
}

fn spawn_walker_body(mut commands: Commands, assets: Res<AssetServer>) {
    // `RILL_BODY=0` leaves the walker without a body, to compare costs.
    if std::env::var("RILL_BODY").is_ok_and(|v| v == "0") {
        return;
    }
    let path = crate::assets_dir().join(BODY_GLB);
    let skeleton = match Skeleton::load(&path) {
        Ok(s) => s,
        Err(e) => {
            error!("body: {e}; the walker has no body");
            return;
        }
    };
    let body = Body::new(Arc::new(skeleton));
    info!(
        "body: {} joints, {} collision spheres",
        body.skeleton.joints(),
        body.layout.len()
    );
    commands.spawn((
        WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(BODY_GLB))),
        Transform::default(),
        Visibility::Hidden,
        body,
        BodyDrive::default(),
        BodyColliders::default(),
        WalkerBody::default(),
        Name::new("walker body"),
    ));
}

/// Finds each body's joint and head entities by name once its model has spawned.
fn bind_joints(
    mut bodies: Query<(Entity, &mut Body)>,
    children: Query<&Children>,
    names: Query<&Name>,
    meshes: Query<(), With<Mesh3d>>,
) {
    for (root, mut body) in &mut bodies {
        if !body.joints.is_empty() {
            continue;
        }
        let sk = body.skeleton.clone();
        let mut joints = vec![Entity::PLACEHOLDER; sk.joints()];
        let mut head_node = None;
        for e in children.iter_descendants(root) {
            let Ok(name) = names.get(e) else { continue };
            if let Some(i) = sk.names.iter().position(|n| n == name.as_str()) {
                joints[i] = e;
            } else if name.as_str() == "body_head" {
                head_node = Some(e);
            }
        }
        let Some(head_node) = head_node else { continue };
        if joints.contains(&Entity::PLACEHOLDER) {
            continue;
        }
        let mut head: Vec<Entity> = children
            .iter_descendants(head_node)
            .filter(|e| meshes.contains(*e))
            .collect();
        if meshes.contains(head_node) {
            head.push(head_node);
        }
        body.joints = joints;
        body.head = head;
    }
}

/// Puts the head's layer into every shadow-casting directional light (the sun, the moon), so
/// a head the camera does not draw still casts its shadow.
type UnlitLights<'w, 's> = Query<
    'w,
    's,
    (Entity, Option<&'static RenderLayers>),
    (With<DirectionalLight>, Without<HeadLit>),
>;

fn light_heads(mut commands: Commands, lights: UnlitLights) {
    for (e, layers) in &lights {
        let layers = layers.cloned().unwrap_or_default().with(HEAD_LAYER);
        commands.entity(e).insert((layers, HeadLit));
    }
}

#[derive(Component)]
struct HeadLit;

/// Fills the walker's body's wishes from the walker.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_walker(
    time: Res<Time<Real>>,
    kb: Res<ButtonInput<KeyCode>>,
    ui: Res<crate::panel::UiState>,
    cli: Res<Cli>,
    args: Res<BodyArgs>,
    walker: Res<Walker>,
    camera: Single<&Transform, With<MainCamera>>,
    mut bodies: Query<(&mut BodyDrive, &mut WalkerBody, &mut Visibility, &Body)>,
) {
    let scripted = cli.scripted();
    let dt = if scripted {
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(1e-4, 0.05)
    };
    for (mut drive, mut wb, mut vis, body) in &mut bodies {
        let show = walker.active() && !body.joints.is_empty();
        let want = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != want {
            *vis = want;
        }
        if !walker.active() {
            wb.yaw_ready = false;
            continue;
        }
        let first = !wb.yaw_ready;
        if first {
            if args.third.is_some() && wb.third.is_none() {
                wb.third = args.third;
            }
            if args.bow {
                wb.hold_bow = true;
            }
        }
        let typing = ui.typing || scripted;
        if !typing && kb.just_pressed(KeyCode::KeyV) {
            wb.third = match wb.third {
                Some(_) => None,
                None => Some(0.0),
            };
        }
        let (look_yaw, look_pitch, _) = camera.rotation.to_euler(EulerRot::YXZ);
        let seat = walker.seat_pose();
        let still = walker.speed() < 0.3;
        // B bows, standing still, sitting or kneeling.
        if !typing && kb.just_pressed(KeyCode::KeyB) && still && wb.bow.is_none() {
            wb.bow = Some(0.0);
        }
        let bow = if wb.hold_bow {
            // Held: down over the first second, then stays.
            let t = wb.bow.get_or_insert(0.0);
            *t = (*t + dt).min(1.0);
            bow_curve(*t)
        } else if let Some(t) = wb.bow.as_mut() {
            *t += dt;
            let b = bow_curve(*t);
            if *t >= BOW_SECONDS {
                wb.bow = None;
            }
            b
        } else {
            0.0
        };

        // The trunk's facing: the seat's while sitting, the way of walking while walking;
        // standing or kneeling it turns after the head once the head is turned far.
        let vel = walker.velocity();
        if first {
            wb.yaw_ready = true;
            wb.yaw = look_yaw;
            info!(
                "body: the walker stands at {:.2}, {:.2}, {:.2}, facing yaw {:.2}",
                walker.feet.x, walker.feet.y, walker.feet.z, look_yaw
            );
        }
        let k = 1.0 - (-6.0 * dt).exp();
        if let Some(s) = seat {
            wb.yaw = s.yaw;
        } else if !still && vel.length() > 0.2 {
            let travel = (-vel.x).atan2(-vel.y);
            wb.yaw += angle_diff(wb.yaw, travel) * k;
        } else {
            let d = angle_diff(wb.yaw, look_yaw);
            let slack = if walker.crouch() > 0.5 { 1.2 } else { 0.8 };
            if d.abs() > slack {
                wb.yaw += (d - slack * d.signum()) * k;
            }
        }
        drive.root = walker.feet;
        drive.yaw = wb.yaw;
        drive.eye = Some(walker.eye);
        drive.look_yaw = look_yaw;
        drive.look_pitch = look_pitch;
        drive.weights = Weights {
            sit: seat.map_or(0.0, |s| s.drop),
            kneel: smoothstep(0.0, 1.0, walker.crouch()),
            bow,
        };
        drive.phase = walker.phase();
        drive.speed = walker.speed();
        drive.velocity = vel;
        drive.floor = seat.map_or(walker.feet.y, |s| s.floor);
    }
}

/// What `pose_bodies` reads and writes of each body.
type PosedBody = (
    &'static mut Body,
    &'static BodyDrive,
    &'static mut Transform,
    &'static mut BodyColliders,
    &'static Visibility,
    Option<&'static mut crate::ragdoll::Fall>,
);

/// Solves every body and writes its joints and its colliders.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pose_bodies(
    cli: Res<Cli>,
    time: Res<Time<Real>>,
    river: Res<River>,
    world: Option<Res<walk::WalkWorld>>,
    gravel: Option<Res<crate::gravel::Gravel>>,
    mut timing: ResMut<BodyTiming>,
    mut bodies: Query<PosedBody>,
    mut joints: Query<&mut Transform, Without<Body>>,
) {
    let Some(world) = world else { return };
    let t0 = std::time::Instant::now();
    let dt = if cli.scripted() {
        1.0 / 60.0
    } else {
        time.delta_secs().clamp(1e-4, 0.05)
    };
    let bed = &river.bed;
    let ground = |p: Vec2| -> f32 {
        let floor = world.ground(bed, p);
        let Some(g) = gravel.as_deref() else {
            return floor;
        };
        let uv = crate::scenery::garden_uv(p.x, p.y);
        if (0.0..crate::scenery::GARDEN_U).contains(&uv.x)
            && (0.0..crate::scenery::GARDEN_V).contains(&uv.y)
        {
            // Bare feet settle a few millimeters into the sand.
            floor.max(g.height_at(uv) - 0.004)
        } else {
            floor
        }
    };
    let mut n = 0;
    for (mut body, drive, mut tf, mut colliders, vis, fall) in &mut bodies {
        if body.joints.is_empty() || *vis == Visibility::Hidden {
            continue;
        }
        let sk = body.skeleton.clone();
        // A fallen body (the duel) is posed by its ragdoll from its last pose.
        let pose = match (fall, body.pose.as_ref()) {
            (Some(mut fall), Some(last)) => {
                let last = last.clone();
                fall.pose(&sk, &last, &ground, dt)
            }
            _ => body.state.solve(&sk, drive, &ground, dt),
        };
        *tf = Transform {
            translation: pose.world.p,
            rotation: pose.world.q,
            scale: Vec3::ONE,
        };
        for (i, l) in locals(&sk, &pose.model).iter().enumerate() {
            if i == sk.b.root {
                continue;
            }
            if let Ok(mut jt) = joints.get_mut(body.joints[i]) {
                jt.translation = l.p;
                jt.rotation = l.q;
            }
        }
        colliders.0 = spheres(&sk, &body.layout, &pose);
        body.pose = Some(pose);
        n += 1;
    }
    if n > 0 {
        timing.total += t0.elapsed().as_secs_f64();
        timing.frames += 1;
        if timing.frames.is_multiple_of(600) {
            debug!(
                "body: {:.3} ms a frame for {n} bodies (mean of 600)",
                timing.total * 1e3 / 600.0
            );
            timing.total = 0.0;
        }
    }
}

/// `--third-frame DIST,ELEV,AIM`, read once.
fn third_frame() -> Option<[f32; 3]> {
    static FRAME: std::sync::OnceLock<Option<[f32; 3]>> = std::sync::OnceLock::new();
    *FRAME.get_or_init(|| {
        let args: Vec<String> = std::env::args().collect();
        let at = args.iter().position(|a| a == "--third-frame")?;
        let v: Vec<f32> = args
            .get(at + 1)?
            .split(',')
            .filter_map(|x| x.parse().ok())
            .collect();
        (v.len() == 3).then(|| [v[0], v[1], v[2]])
    })
}

/// The bow carries the camera down with the head; the outside view puts the camera 3 m off;
/// the head is drawn only when seen from outside.
pub(crate) fn walker_camera(
    mut commands: Commands,
    mut bodies: Query<(&Body, &mut WalkerBody, &Visibility, &BodyDrive)>,
    mut camera: Single<&mut Transform, (With<MainCamera>, Without<Body>)>,
) {
    for (body, mut wb, vis, drive) in &mut bodies {
        if *vis == Visibility::Hidden {
            continue;
        }
        let Some(pose) = body.pose.as_ref() else {
            continue;
        };
        if drive.weights.bow > 1e-3 && !wb.outside {
            camera.translation += pose.bow_eye;
            camera.rotation = (pose.bow_turn * camera.rotation).normalize();
        }
        let drawn = wb.third.is_some() || wb.outside;
        if wb.head_drawn != Some(drawn) {
            wb.head_drawn = Some(drawn);
            let layers = if drawn {
                RenderLayers::layer(0)
            } else {
                crate::reflect::mirror_only().with(HEAD_LAYER)
            };
            for &e in &body.head {
                commands.entity(e).insert(layers.clone());
            }
        }
        if let Some(az) = wb.third {
            // 3 m off and 12 degrees up, looking at the chest; `az` round from behind toward
            // the walker's left. `--third-frame DIST,ELEV,AIM` moves it: DIST meters off, ELEV
            // degrees up, looking at a point AIM meters over the floor (a close look at a hem).
            let chest = pose.world.point(pose.model[body.skeleton.b.chest].p);
            let (dist, el, aim) = match third_frame() {
                Some([d, e, a]) => (d, e, Vec3::new(chest.x, drive.root.y + a, chest.z)),
                None => (3.0, 12.0, chest),
            };
            let back = Vec2::new(drive.yaw.sin(), drive.yaw.cos());
            let (s, c) = az.to_radians().sin_cos();
            let dir = Vec2::new(back.x * c - back.y * s, back.x * s + back.y * c);
            let el = el.to_radians();
            let eye = aim + Vec3::new(dir.x * el.cos(), el.sin(), dir.y * el.cos()) * dist;
            **camera = Transform::from_translation(eye).looking_at(aim, Vec3::Y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skeleton() -> Skeleton {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(BODY_GLB);
        Skeleton::load(&path).expect("body.glb")
    }

    #[test]
    fn two_bone_ik_reaches_and_clamps() {
        let root = Vec3::new(0.1, 0.9, 0.0);
        let (l1, l2) = (0.44, 0.42);
        // Reachable targets are met exactly, with the bones at their lengths.
        for t in [
            Vec3::new(0.1, 0.1, 0.2),
            Vec3::new(0.3, 0.3, -0.1),
            Vec3::new(0.1, 0.85, 0.05),
            Vec3::new(0.12, 0.05, 0.0),
        ] {
            let (mid, end) = two_bone(root, l1, l2, t, Vec3::Z);
            assert!(
                end.distance(t) < 1e-5,
                "missed {t:?} by {}",
                end.distance(t)
            );
            assert!((mid.distance(root) - l1).abs() < 1e-4);
            assert!((end.distance(mid) - l2).abs() < 1e-4);
            // The knee bends toward the pole.
            let line = (t - root).normalize();
            let off = mid - root - line * (mid - root).dot(line);
            assert!(off.dot(Vec3::Z) >= -1e-4, "bent away from the pole");
        }
        // Out of reach: straight, toward the target, at full length.
        let far = Vec3::new(0.1, -1.5, 0.3);
        let (mid, end) = two_bone(root, l1, l2, far, Vec3::Z);
        assert!((end.distance(root) - (l1 + l2)).abs() < 1e-4);
        let a = (mid - root).normalize();
        let b = (end - mid).normalize();
        assert!(a.dot(b) > 0.9999, "not straight");
        assert!(
            (far - root).normalize().dot(a) > 0.9999,
            "not toward the target"
        );
        // Too near: folded as far as the lengths allow, still finite.
        let (mid, end) = two_bone(root, l1, l2, root + Vec3::new(0.0, -0.001, 0.0), Vec3::Z);
        assert!(mid.is_finite() && end.is_finite());
        assert!((end.distance(root) - (l1 - l2)).abs() < 1e-3);
    }

    #[test]
    fn the_skeleton_is_an_adult_of_175() {
        let sk = skeleton();
        let b = &sk.b;
        let eye = sk.model[b.head].point(sk.eyes);
        assert!((1.6..1.67).contains(&eye.y), "eyes at {}", eye.y);
        assert!(eye.z > 0.08, "eyes face +Z, at z {}", eye.z);
        assert!(sk.model[b.upperarm[0]].p.x > 0.1, "the left arm is at +X");
        assert!((0.8..0.9).contains(&(sk.leg.0 + sk.leg.1)));
        assert!((0.05..0.09).contains(&sk.ankle_h));
        // At rest, solving nothing gives the rest pose back.
        let locals = locals(&sk, &sk.model);
        for (i, l) in locals.iter().enumerate() {
            assert!(l.p.distance(sk.rest[i].p) < 1e-4, "{}", sk.names[i]);
        }
    }

    /// A ground of soft bumps and a slope, up to 10 cm over a couple of meters.
    fn bumpy(p: Vec2) -> f32 {
        0.05 * (p.x * 1.7).sin() * (p.y * 1.3).cos() + 0.04 * (p.x * 0.6 + 0.3).sin() + 0.03 * p.y
    }

    /// Walks a scripted line as `walk.rs` would and returns, frame by frame, the worst
    /// distance of a planted foot from the ground and the worst sink of any foot.
    fn walk_and_measure(
        sk: &Skeleton,
        frames: usize,
        mut speed_at: impl FnMut(usize) -> Vec2,
    ) -> (f32, f32) {
        let mut st = BodyState::default();
        let dt = 1.0f32 / 60.0;
        let mut pos = Vec2::new(0.0, 0.0);
        let (mut fy, mut fv) = (bumpy(pos), 0.0);
        let mut phase = 0.0f32;
        let mut speed = 0.0f32;
        let mut vel = Vec2::ZERO;
        let mut yaw = 0.0f32;
        let (mut worst_planted, mut worst_sink) = (0.0f32, 0.0f32);
        for f in 0..frames {
            let want = speed_at(f);
            vel += (want - vel) * (1.0 - (-8.0 * dt).exp());
            let moved = vel * dt;
            pos += moved;
            speed += (moved.length() / dt - speed) * (1.0 - (-10.0 * dt).exp());
            if vel.length() > 0.2 {
                yaw = (-vel.x).atan2(-vel.y);
            }
            (fy, fv) = walk::spring(fy, fv, bumpy(pos), 16.0, dt);
            if speed > 0.3 {
                phase += moved.length() / walk::step_length(speed, 0.0);
            }
            let bob = walk::bob(phase, speed, 0.5);
            let eye = Vec3::new(pos.x, fy + walk::EYE_STAND + bob.dy, pos.y)
                + Vec3::new(yaw.cos(), 0.0, -yaw.sin()) * bob.dx;
            let drive = BodyDrive {
                root: Vec3::new(pos.x, fy, pos.y),
                yaw,
                eye: Some(eye),
                look_yaw: yaw,
                look_pitch: -0.1,
                weights: Weights::default(),
                phase,
                speed,
                velocity: vel,
                floor: fy,
                ..default()
            };
            let pose = st.solve(sk, &drive, &bumpy, dt);
            assert!(
                pose.model
                    .iter()
                    .all(|x| x.p.is_finite() && x.q.is_finite())
            );
            for s in 0..2 {
                // The ball of the foot and the back of the heel, in the world.
                let (fb, tb) = (sk.b.foot[s], sk.b.toes[s]);
                let turn = pose.model[fb].q * sk.model[fb].q.inverse();
                let ankle = pose.model[fb].p;
                let heel_rest = Vec3::new(0.0, -sk.ankle_h, -HEEL_BACK);
                let heel = pose.world.point(ankle + turn * heel_rest);
                let ball = pose.world.point(pose.model[tb].p) - Vec3::Y * sk.ball_h;
                let heel_gap = heel.y - bumpy(heel.xz());
                let ball_gap = ball.y - bumpy(ball.xz());
                worst_sink = worst_sink.max(-heel_gap).max(-ball_gap);
                if pose.planted[s] && f > 30 {
                    // A planted foot touches the ground at the heel or the ball.
                    worst_planted = worst_planted.max(heel_gap.min(ball_gap).abs());
                }
            }
        }
        (worst_planted, worst_sink)
    }

    #[test]
    fn feet_stay_on_the_ground_along_a_scripted_walk() {
        let sk = skeleton();
        // Walk 8 s at 1.3 m/s, turn, walk briskly 4 s, stop for 3 s.
        let (planted, sink) = walk_and_measure(&sk, 60 * 15, |f| {
            let t = f as f32 / 60.0;
            if t < 8.0 {
                Vec2::new(0.0, -1.3)
            } else if t < 12.0 {
                Vec2::new(-1.4, -1.4)
            } else {
                Vec2::ZERO
            }
        });
        println!("planted feet within {planted:.4} m of the ground; worst sink {sink:.4} m");
        assert!(
            planted < 0.02,
            "a planted foot is {planted} m off the ground"
        );
        assert!(sink < 0.02, "a foot sank {sink} m into the ground");
    }

    #[test]
    fn posture_blending_is_continuous() {
        let sk = skeleton();
        let flat = |_: Vec2| 0.0;
        // Stand to sit to seiza to a seated bow and back to standing, in small steps of the
        // weights: no joint may jump.
        let path: Vec<Weights> = (0..=400)
            .map(|i| {
                let t = i as f32 / 100.0;
                match i {
                    0..=100 => Weights {
                        sit: t,
                        ..default()
                    },
                    101..=200 => Weights {
                        sit: 2.0 - t,
                        kneel: t - 1.0,
                        bow: 0.0,
                    },
                    201..=300 => Weights {
                        sit: 0.0,
                        kneel: 1.0,
                        bow: t - 2.0,
                    },
                    _ => Weights {
                        sit: 0.0,
                        kneel: 4.0 - t,
                        bow: 4.0 - t,
                    },
                }
            })
            .collect();
        let mut st = BodyState::default();
        let mut last: Option<Pose> = None;
        let mut worst = 0.0f32;
        for w in path {
            let drive = BodyDrive {
                root: Vec3::ZERO,
                yaw: 0.3,
                eye: None,
                look_yaw: 0.3,
                look_pitch: -0.2,
                weights: w,
                floor: 0.0,
                ..default()
            };
            // Each step is a single small frame, so the foot planner does not move the feet.
            let pose = st.solve(&sk, &drive, &flat, 1e-4);
            assert!(
                pose.model
                    .iter()
                    .all(|x| x.p.is_finite() && x.q.is_finite())
            );
            if let Some(l) = &last {
                for (a, b) in l.model.iter().zip(&pose.model) {
                    worst = worst.max(a.p.distance(b.p));
                }
            }
            last = Some(pose);
        }
        println!("largest joint move per 1% of a blend: {worst:.4} m");
        assert!(
            worst < 0.03,
            "a joint jumped {worst} m in one step of the blend"
        );
    }

    #[test]
    fn colliders_ride_the_bones() {
        let sk = skeleton();
        let layout = sphere_layout(&sk);
        assert!(layout.len() > 40, "{} spheres", layout.len());
        let mut st = BodyState::default();
        let drive = BodyDrive {
            weights: Weights {
                kneel: 1.0,
                ..default()
            },
            yaw: 1.0,
            ..default()
        };
        let pose = st.solve(&sk, &drive, &|_| 0.0, 1.0 / 60.0);
        let s = spheres(&sk, &layout, &pose);
        // Kneeling, the shins lie on the floor: their spheres touch it but do not sink far.
        let shin_low = s
            .iter()
            .filter(|x| sk.names[x.bone as usize].starts_with("shin"))
            .map(|x| x.center.y - x.radius)
            .fold(f32::MAX, f32::min);
        assert!((-0.04..0.04).contains(&shin_low), "shins at {shin_low}");
        assert!(s.iter().all(|x| x.center.is_finite() && x.radius > 0.0));
    }
}
