//! The duel (phase 8, the stretch goal): the guest and the walker draw, take their stances and
//! cross swords on the dry garden's gravel, and the cuts that land open wounds that bleed
//! through both kimonos and onto the gravel. `--duel-script` plays a scripted bout; `--duel-script
//! FILE` plays one written in the same form.
//!
//! The guest kneels in seiza on the gravel, the sword thrust through his obi on the left, edge up,
//! as an iaido form begins; the walker stands facing him with a sword worn the same way. Then, as
//! the script says: the guest rises, both bow, both draw (the right hand takes the hilt, the left
//! holds the scabbard's mouth and pulls it back 18 cm as the blade slides out along it; at about
//! 70% out the sword leaves the slide and is blended onto the right hand over 4 frames as it
//! swings up, and the scabbard stays at the obi), both take stances, and they trade cuts.
//!
//! * **The sword in the hands.** Each stance and each stage of a cut is a pose of the sword in the
//!   body's frame: where the right hand grips the hilt, the way the blade points and the way its
//!   edge faces. The hands reach for the hilt by the body's arm IK (`body::Hands`): the right hand
//!   just behind the guard, the left at the pommel, the fingers wrapped toward the edge. The sword
//!   itself rides the right hand: where the arm falls short of its target, the sword goes with the
//!   hand. Stances blend in a little over half a second; a cut runs through its stages with a
//!   smooth step each, faster for a fresh arm and slower for a cut one.
//! * **Hits.** While a cut's edge is live, the blade (`KatanaSpec::blade_segment`, a capsule
//!   of half the blade's width from the guard to the tip) is swept from last frame's place to
//!   this frame's in steps of 2 cm at the tip, against the other body's collision spheres and
//!   the other sword. A blade that meets the other sword while that fighter is guarding is
//!   stopped there and springs back; a sword held in a stance or coming back from a cut does not
//!   stop one (the script decides who guards). A blade that meets the body records how deep it went into each sphere and how fast its
//!   edge was moving; when the edge goes dead, the deepest contact becomes a wound
//!   (`stain::WoundSpec`) on the skin there, in the body's rest frame, bleeding at a rate that
//!   grows with the cut's depth and speed. A cut arm weakens: its cuts slow and its guard sinks. A
//!   deep cut to the trunk or the neck ends the bout: that body falls as a ragdoll (`ragdoll.rs`),
//!   and the other stands in zanshin.
//! * **Determinism.** Every clock here runs on the fixed 1/60 s step from the river's first
//!   read-back in scripted runs, as the guest's and the walker's do, and nothing reads the wall
//!   clock, so two runs of a script give the same bout.
//!
//! The script is a list of lines `TIME WHO ACTION [ARGS]` (seconds, `walker`, `guest` or `both`):
//! `seiza`, `rise [SECS]`, `bow [SECS]`, `draw`, `stance chudan|jodan|hasso|gedan`, `advance M
//! [SECS]` (toward the other; negative steps back), `cut shomen|kesa|kote`, `guard high|left`,
//! `zanshin`, `lower`. A `#` starts a comment. Lines for a fallen fighter are skipped.

#[cfg(test)]
use std::sync::Arc;

use bevy::prelude::*;

use crate::body::{Body, BodyDrive, BodySphere, BodySystems, Hands, Pose, Skeleton, WalkerBody, Weights, Xf};
use crate::cloth::Kimono;
use crate::katana::{Katana, KatanaSpec};
use crate::ragdoll::Fall;
use crate::stain::{WoundSpec, Wounds};
use crate::{Cli, River};

/// The fighters' indices.
pub const WALKER: usize = 0;
pub const GUEST: usize = 1;
/// The body's sides: 0 is the left (+X in the model), 1 the right.
const SIDES: [f32; 2] = [1.0, -1.0];

/// Where each hand grips the hilt, m along the sword from the machi (negative: back along the
/// hilt): the right hand just behind the tsuba and fuchi, the left at the kashira.
const GRIP: [f32; 2] = [-0.215, -0.05];
/// From the wrist to the middle of the palm that closes round the hilt, m.
const PALM: f32 = 0.075;
/// The blade's capsule radius for hits (half its width at the machi), and the gap at which two
/// blades meet.
const BLADE_R: f32 = 0.0155;
const CROSS: f32 = 0.045;
/// The sweep's step at the tip, m.
const SWEEP: f32 = 0.02;
/// How far a sword slides out along its scabbard's axis before the hand takes it, m: about 70%
/// of the 70 cm blade. The arm cannot reach a full draw, so (as games do) the blade slides
/// kinematically along the scabbard while the hands' IK falls short of the hilt as it must, and
/// at this point the sword leaves the slide and is blended onto the hand's grip over
/// [`TAKE_FRAMES`] in a fast upward arc.
const DRAW_OUT: f32 = 0.5;
/// How far the left hand pulls the scabbard back along the obi as the blade comes out (iaido's
/// saya-biki), m, shortening the reach the right arm needs.
const SAYA_BACK: f32 = 0.18;
/// Frames over which a sword leaving the slide is blended onto the hand's grip.
const TAKE_FRAMES: u8 = 4;
/// The scabbard's mouth in the pelvis's rest frame, per meter of the body's height scale: at the
/// obi on the left, a hand's breadth in front of the hip joint.
const OBI_AT: Vec3 = Vec3::new(0.12, 0.08, 0.15);
/// The way a worn sword points from the mouth (back, down and out to the left), and its edge.
const OBI_DIR: Vec3 = Vec3::new(0.22, -0.3, -1.0);
/// Rates of bleeding, mL/s, and how long a cut bleeds, s.
const BLEED_SECS: f32 = 120.0;
/// How long a deep cut pours, s: at its 30 mL/s at most, 1.8 L, about a third of the blood.
const DEEP_SECS: f32 = 60.0;
/// How long after falling the loser's kimono goes back to the seated cloth rate, s, once the
/// ragdoll has come to rest.
const LYING_SECS: f32 = 5.0;
/// How long after falling the hand lets go of the sword, s, and the height of the sword's axis
/// lying flat on the floor, m (on the tsuba's rim).
const LET_GO: f32 = 0.4;
const LYING_H: f32 = 0.038;
/// A wound's depth score that ends the bout when it lands on the trunk or the neck.
const DEEP: f32 = 0.55;

// ---------------------------------------------------------------------------------------------
// The sword's poses
// ---------------------------------------------------------------------------------------------

/// A sword's pose in a body's frame (+Z forward, +X the body's left, the root on the floor): the
/// point on the hilt under the right hand, and its rotation (sword +Z toward the tip, +Y the
/// edge).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sword {
    pub grip: Vec3,
    pub rot: Quat,
}

/// The rotation taking the sword's +Z to `dir` and +Y to `edge` (made perpendicular).
fn sword_rot(dir: Vec3, edge: Vec3) -> Quat {
    let z = dir.normalize_or(Vec3::Z);
    let mut y = edge - z * edge.dot(z);
    if y.length_squared() < 1e-8 {
        y = z.any_orthonormal_vector();
    }
    let y = y.normalize();
    Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z))
}

impl Sword {
    pub fn new(grip: Vec3, dir: Vec3, edge: Vec3) -> Self {
        Self {
            grip,
            rot: sword_rot(dir, edge),
        }
    }

    /// The machi (the sword frame's origin).
    pub fn origin(&self) -> Vec3 {
        self.grip - self.rot * Vec3::Z * GRIP[1]
    }

    pub fn xf(&self) -> Xf {
        Xf {
            p: self.origin(),
            q: self.rot,
        }
    }

    fn from_xf(x: Xf) -> Self {
        Self {
            grip: x.point(Vec3::Z * GRIP[1]),
            rot: x.q,
        }
    }

    fn lerp(&self, o: &Sword, t: f32) -> Sword {
        Sword {
            grip: self.grip.lerp(o.grip, t),
            rot: self.rot.slerp(o.rot, t).normalize(),
        }
    }

    fn scaled(&self, h: f32) -> Sword {
        Sword {
            grip: self.grip * h,
            rot: self.rot,
        }
    }

    /// The hands on this sword: wrists, elbows down and out, fingers wrapped toward the edge,
    /// thumbs along the blade.
    fn hands(&self, weight: [f32; 2]) -> Hands {
        let z = self.rot * Vec3::Z;
        let y = self.rot * Vec3::Y;
        let fingers = (z * 0.55 + y * 0.85).normalize();
        let mut h = Hands {
            weight,
            ..default()
        };
        for s in 0..2 {
            let palm = self.origin() + z * GRIP[s];
            h.wrist[s] = palm - fingers * PALM;
            h.pole[s] = Vec3::new(SIDES[s] * 0.6, -1.0, -0.3);
            h.dir[s] = fingers;
            h.thumb[s] = z;
        }
        h
    }
}

/// The stances, for a body 1.62 m to the eyes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kamae {
    /// The middle stance: the hilt before the navel, the tip at the other's throat.
    Chudan,
    /// Overhead, the tip back and up.
    Jodan,
    /// The hilt by the right shoulder, the blade upright and leaning back.
    Hasso,
    /// The tip low, before the other's knees.
    Gedan,
}

impl Kamae {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "chudan" => Self::Chudan,
            "jodan" => Self::Jodan,
            "hasso" => Self::Hasso,
            "gedan" => Self::Gedan,
            _ => return None,
        })
    }

    fn sword(self) -> Sword {
        match self {
            Self::Chudan => Sword::new(Vec3::new(0.0, 1.0, 0.4), Vec3::new(0.0, 0.42, 1.0), Vec3::NEG_Y),
            Self::Jodan => Sword::new(
                Vec3::new(0.0, 1.8, 0.2),
                Vec3::new(0.0, 0.9, -1.0),
                Vec3::new(0.0, 1.0, 1.0),
            ),
            Self::Hasso => Sword::new(Vec3::new(-0.16, 1.42, 0.17), Vec3::new(-0.08, 1.0, -0.45), Vec3::Z),
            Self::Gedan => Sword::new(Vec3::new(0.0, 0.82, 0.36), Vec3::new(0.0, -0.5, 1.0), Vec3::NEG_Y),
        }
    }

    fn twist(self) -> f32 {
        match self {
            Self::Hasso => -0.25,
            _ => 0.0,
        }
    }
}

/// A body's whole pose, as the duel shapes it; blended between acts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// The sword in the hands (when `slide` is `None`).
    pub sword: Sword,
    /// The sword still on the scabbard's line, this far out of it (m).
    pub slide: Option<f32>,
    /// The scabbard pulled back through the obi, m.
    pub back: f32,
    /// Each hand on the hilt; the left hand on the scabbard's mouth instead by `left_on`.
    pub grip: [f32; 2],
    pub left_on: f32,
    pub kneel: f32,
    pub bow: f32,
    pub drop: f32,
    pub tilt: f32,
    pub twist: f32,
    /// From the feet's natural places (0) to a stance's, right foot forward (1).
    pub feet: f32,
}

impl Shape {
    fn standing() -> Self {
        Self {
            sword: Kamae::Chudan.sword(),
            slide: Some(0.0),
            back: 0.0,
            grip: [0.0; 2],
            left_on: 0.0,
            kneel: 0.0,
            bow: 0.0,
            drop: 0.0,
            tilt: 0.0,
            twist: 0.0,
            feet: 0.0,
        }
    }

    fn lerp(&self, o: &Shape, t: f32) -> Shape {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Shape {
            sword: self.sword.lerp(&o.sword, t),
            slide: o.slide,
            back: m(self.back, o.back),
            grip: [m(self.grip[0], o.grip[0]), m(self.grip[1], o.grip[1])],
            left_on: m(self.left_on, o.left_on),
            kneel: m(self.kneel, o.kneel),
            bow: m(self.bow, o.bow),
            drop: m(self.drop, o.drop),
            tilt: m(self.tilt, o.tilt),
            twist: m(self.twist, o.twist),
            feet: m(self.feet, o.feet),
        }
    }

    /// Holding `kamae`, at the body's height scale `h`, weakened by `weak`.
    fn kamae(k: Kamae, h: f32, weak: f32) -> Shape {
        let mut sword = k.sword().scaled(h);
        // A cut arm holds the guard lower.
        sword.grip.y -= 0.12 * weak.min(1.0);
        Shape {
            sword,
            slide: None,
            back: 0.0,
            grip: [1.0; 2],
            left_on: 0.0,
            kneel: 0.0,
            bow: 0.0,
            drop: 0.05,
            tilt: 0.06,
            twist: k.twist(),
            feet: 1.0,
        }
    }
}

fn ease(t: f32) -> f32 {
    crate::bed::smoothstep(0.0, 1.0, t)
}

/// The feet's places in the model, natural and in a stance (right foot forward).
fn feet(t: f32, h: f32) -> [Vec2; 2] {
    let natural = [Vec2::new(0.11, 0.0), Vec2::new(-0.11, 0.0)];
    let stance = [Vec2::new(0.11, -0.24), Vec2::new(-0.1, 0.2)];
    [natural[0].lerp(stance[0], t) * h, natural[1].lerp(stance[1], t) * h]
}

// ---------------------------------------------------------------------------------------------
// Cuts and guards
// ---------------------------------------------------------------------------------------------

/// The cuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutKind {
    /// Straight down on the head, from overhead.
    Shomen,
    /// Down across the other's left shoulder and chest, from the right shoulder.
    Kesa,
    /// A small cut down onto the forearms.
    Kote,
}

/// A stage of a cut: seconds to reach it, the sword, the trunk's turn, and whether the edge is
/// live on the way to it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stage {
    secs: f32,
    sword: Sword,
    twist: f32,
    lunge: f32,
    live: bool,
}

impl CutKind {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "shomen" => Self::Shomen,
            "kesa" => Self::Kesa,
            "kote" => Self::Kote,
            _ => return None,
        })
    }

    fn stages(self) -> Vec<Stage> {
        let st = |secs: f32, sword: Sword, twist: f32, lunge: f32, live: bool| Stage {
            secs,
            sword,
            twist,
            lunge,
            live,
        };
        match self {
            Self::Shomen => vec![
                st(0.3, Kamae::Jodan.sword(), 0.0, 0.0, false),
                st(
                    0.2,
                    Sword::new(Vec3::new(0.0, 1.32, 0.56), Vec3::new(0.0, 0.05, 1.0), Vec3::NEG_Y),
                    0.0,
                    0.1,
                    true,
                ),
            ],
            Self::Kesa => vec![
                st(
                    0.3,
                    Sword::new(Vec3::new(-0.2, 1.55, 0.2), Vec3::new(-0.3, 0.85, -0.45), Vec3::new(0.3, 0.3, 1.0)),
                    -0.35,
                    0.0,
                    false,
                ),
                st(
                    0.12,
                    Sword::new(Vec3::new(-0.16, 1.36, 0.52), Vec3::new(-0.03, 0.05, 1.0), Vec3::new(0.5, -0.85, 0.0)),
                    -0.05,
                    0.1,
                    true,
                ),
                st(
                    0.14,
                    Sword::new(Vec3::new(0.2, 0.98, 0.56), Vec3::new(0.65, -0.45, 0.65), Vec3::new(0.6, -0.8, -0.3)),
                    0.3,
                    0.12,
                    true,
                ),
            ],
            Self::Kote => vec![
                st(
                    0.2,
                    Sword::new(Vec3::new(0.0, 1.42, 0.32), Vec3::new(0.0, 1.0, 0.7), Vec3::new(0.0, 0.7, -1.0)),
                    0.0,
                    0.0,
                    false,
                ),
                st(
                    0.16,
                    Sword::new(Vec3::new(0.0, 1.06, 0.56), Vec3::new(0.0, -0.08, 1.0), Vec3::NEG_Y),
                    0.0,
                    0.08,
                    true,
                ),
            ],
        }
    }
}

/// Guards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardKind {
    /// The blade level over the head, edge up, against a cut from above.
    High,
    /// The blade upright before the left shoulder, against a cut from the other's right.
    Left,
}

impl GuardKind {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "high" => Self::High,
            "left" => Self::Left,
            _ => return None,
        })
    }

    fn sword(self) -> Sword {
        match self {
            Self::High => Sword::new(Vec3::new(-0.2, 1.64, 0.36), Vec3::new(1.0, 0.18, 0.12), Vec3::Y),
            Self::Left => Sword::new(Vec3::new(0.12, 1.05, 0.4), Vec3::new(0.25, 1.0, 0.3), Vec3::new(-0.3, 0.0, 1.0)),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The script
// ---------------------------------------------------------------------------------------------

/// One thing a fighter does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Seiza,
    Rise(f32),
    Bow(f32),
    Draw,
    Stance(Kamae),
    Advance(f32, f32),
    Cut(CutKind),
    Guard(GuardKind),
    Zanshin,
    Lower,
}

/// A line of the script.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    pub t: f32,
    pub who: [bool; 2],
    pub cmd: Cmd,
}

/// The built-in bout: the guest rises from seiza, both bow and draw, and three exchanges end in
/// the guest's fall.
pub const BUILT_IN: &str = "\
# time  who     action
0.0     guest   seiza
0.6     guest   rise 1.6
2.6     both    bow 2.2
5.1     both    draw
6.7     guest   stance hasso
7.2     guest   advance 0.35 0.7
7.4     walker  advance 0.35 0.7
# The walker steps in and cuts at the head; the guest guards it.
8.4     walker  cut shomen
8.55    walker  advance 0.3 0.3
8.45    guest   guard high
9.2     walker  advance -0.3 0.5
# The guest cuts back from the shoulder down; the walker gives ground and takes it on the arm.
9.6     guest   cut kesa
9.75    guest   advance 0.4 0.3
9.8     walker  advance -0.1 0.3
10.5    guest   advance -0.3 0.5
# The walker cuts down onto the guest's arms and catches the left upper arm.
11.0    walker  cut kote
11.05   walker  advance 0.3 0.3
11.6    walker  advance -0.3 0.4
# The guest cuts at the head, slower with a cut arm; the walker guards it and cuts him down
# from the shoulder across the chest.
12.4    guest   cut shomen
12.55   guest   advance 0.2 0.3
12.5    walker  guard high
13.25   walker  cut kesa
13.25   walker  advance 0.3 0.3
15.5    walker  zanshin
17.5    walker  lower
";

/// Parses a script; returns the beats sorted by time, or the first bad line.
pub fn parse_script(text: &str) -> Result<Vec<Beat>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let w: Vec<&str> = line.split_whitespace().collect();
        let bad = || format!("line {}: cannot read '{line}'", n + 1);
        if w.len() < 3 {
            return Err(bad());
        }
        let t: f32 = w[0].parse().map_err(|_| bad())?;
        let who = match w[1] {
            "walker" => [true, false],
            "guest" => [false, true],
            "both" => [true, true],
            _ => return Err(bad()),
        };
        let num = |i: usize, d: f32| w.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
        let cmd = match w[2] {
            "seiza" => Cmd::Seiza,
            "rise" => Cmd::Rise(num(3, 1.6)),
            "bow" => Cmd::Bow(num(3, 2.2)),
            "draw" => Cmd::Draw,
            "stance" => Cmd::Stance(w.get(3).and_then(|s| Kamae::parse(s)).ok_or_else(bad)?),
            "advance" => Cmd::Advance(num(3, 0.3), num(4, 0.5)),
            "cut" => Cmd::Cut(w.get(3).and_then(|s| CutKind::parse(s)).ok_or_else(bad)?),
            "guard" => Cmd::Guard(w.get(3).and_then(|s| GuardKind::parse(s)).ok_or_else(bad)?),
            "zanshin" => Cmd::Zanshin,
            "lower" => Cmd::Lower,
            _ => return Err(bad()),
        };
        out.push(Beat { t, who, cmd });
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// The fighters
// ---------------------------------------------------------------------------------------------

/// What a fighter is doing.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Seiza,
    Still,
    Rise(f32),
    Bow(f32),
    Draw,
    /// To a stance over `secs`, then held.
    To(Shape, f32),
    Cut(CutKind, Vec<Stage>),
    Guard(GuardKind),
    /// Sprung back from the other's sword.
    Recoil,
    Fallen,
}

/// A blade's contact with a body sphere during a cut.
#[derive(Clone, Copy, Debug)]
struct Contact {
    sphere: usize,
    bone: usize,
    /// Deepest the blade went into the sphere, m, and where the skin was cut then, world.
    depth: f32,
    at: Vec3,
    /// The edge's speed through the flesh at that moment, m/s.
    speed: f32,
}

/// One fighter.
#[derive(Clone, Debug)]
pub struct Fighter {
    pub root: Vec3,
    pub yaw: f32,
    /// Height scale: eyes over 1.62 m.
    h: f32,
    act: Act,
    t0: f32,
    from: Shape,
    pub shape: Shape,
    kamae: Kamae,
    /// The root's step: from, to, start, seconds.
    step: Option<(Vec3, Vec3, f32, f32)>,
    pub weak: [f32; 2],
    pub fallen: bool,
    /// The scabbard's mouth in the model's frame, from the last pose.
    obi: Xf,
    /// World: the sword's frame and the scabbard's this frame, the blade's segment last frame
    /// and this frame, and the sword in the right hand's frame.
    pub sword_world: Xf,
    pub saya_world: Xf,
    blade: Option<[Vec3; 2]>,
    blade_prev: Option<[Vec3; 2]>,
    in_hand: Option<Xf>,
    /// Frames left to blend the sword from the slide onto the hand's grip.
    take: u8,
    /// The floor under the sword last frame, m, and the sword as the fallen hand let go of it.
    floor: f32,
    dropped: Option<Xf>,
    contacts: Vec<Contact>,
    /// The edge was live last frame.
    live: bool,
}

impl Fighter {
    fn new(root: Vec3, h: f32) -> Self {
        let obi = obi_rest(h);
        Self {
            root,
            yaw: 0.0,
            h,
            act: Act::Still,
            t0: 0.0,
            from: Shape::standing(),
            shape: Shape::standing(),
            kamae: Kamae::Chudan,
            step: None,
            weak: [0.0; 2],
            fallen: false,
            obi,
            sword_world: obi,
            saya_world: obi,
            blade: None,
            blade_prev: None,
            in_hand: None,
            take: 0,
            floor: 0.0,
            dropped: None,
            contacts: Vec::new(),
            live: false,
        }
    }

    fn start(&mut self, act: Act, now: f32) {
        self.from = self.shape;
        self.act = act;
        self.t0 = now;
    }

    /// The pace of a cut: slower by a third for a fully cut arm.
    fn pace(&self) -> f32 {
        1.0 / (1.0 + 0.6 * (self.weak[0] + self.weak[1]).min(1.5))
    }

    fn weakness(&self) -> f32 {
        self.weak[0].max(self.weak[1])
    }

    /// This frame's shape; true while a cut's edge is live.
    fn shape_at(&mut self, now: f32) -> bool {
        let u = now - self.t0;
        let held = Shape::kamae(self.kamae, self.h, self.weakness());
        let mut live = false;
        let shape = match &self.act {
            Act::Still | Act::Fallen => self.from,
            Act::Seiza => Shape {
                kneel: 1.0,
                ..self.from
            },
            Act::Rise(secs) => Shape {
                kneel: 1.0 - ease(u / secs),
                ..self.from
            },
            Act::Bow(secs) => {
                // Down in a third, held a fifth, up in the rest.
                let (d, hold) = (secs * 0.35, secs * 0.2);
                let b = if u < d {
                    ease(u / d)
                } else if u < d + hold {
                    1.0
                } else {
                    1.0 - ease((u - d - hold) / (secs - d - hold))
                };
                Shape { bow: b, ..self.from }
            }
            Act::Draw => self.draw_shape(u, &held),
            Act::To(target, secs) => self.from.lerp(target, ease(u / secs)),
            Act::Cut(_, stages) => {
                let pace = self.pace();
                let mut t = u * pace;
                let mut prev = self.from;
                let mut out = None;
                for s in stages {
                    let to = Shape {
                        sword: s.sword.scaled(self.h),
                        twist: s.twist,
                        tilt: 0.06 + s.lunge,
                        drop: 0.05 + 0.5 * s.lunge,
                        ..held
                    };
                    if t < s.secs {
                        out = Some(prev.lerp(&to, ease(t / s.secs)));
                        live = s.live;
                        break;
                    }
                    t -= s.secs;
                    prev = to;
                }
                match out {
                    Some(s) => s,
                    None => {
                        // Back to the stance.
                        let back = 0.45;
                        if t < back {
                            prev.lerp(&held, ease(t / back))
                        } else {
                            held
                        }
                    }
                }
            }
            Act::Guard(kind) => {
                let guard = Shape {
                    sword: kind.sword().scaled(self.h),
                    ..held
                };
                let (to, hold, back) = (0.16, 0.55, 0.4);
                if u < to {
                    self.from.lerp(&guard, ease(u / to))
                } else if u < to + hold {
                    guard
                } else {
                    guard.lerp(&held, ease((u - to - hold) / back))
                }
            }
            Act::Recoil => self.from.lerp(&held, ease(u / 0.4)),
        };
        self.shape = shape;
        live
    }

    /// The draw: the hands to the hilt and the scabbard's mouth, the blade out along the
    /// scabbard's line as the left hand pulls the scabbard back, then up into the middle stance.
    fn draw_shape(&self, u: f32, held: &Shape) -> Shape {
        let (reach, out, up) = (0.4, 0.55, 0.5);
        let on_line = |slide: f32, back: f32| {
            let x = self.obi.mul(&Xf {
                p: Vec3::Z * (back - slide),
                q: Quat::IDENTITY,
            });
            Sword::from_xf(x)
        };
        let base = Shape {
            slide: Some(0.0),
            left_on: 1.0,
            ..self.from
        };
        if u < reach {
            let k = ease(u / reach);
            Shape {
                sword: on_line(0.0, 0.0),
                grip: [k, k],
                twist: 0.15 * k,
                ..base
            }
        } else if u < reach + out {
            let k = ease((u - reach) / out);
            let back = SAYA_BACK * k;
            Shape {
                sword: on_line(DRAW_OUT * k, back),
                slide: Some(DRAW_OUT * k),
                back,
                grip: [1.0, 1.0],
                twist: 0.15 - 0.3 * k,
                tilt: 0.04 * k,
                ..base
            }
        } else {
            let k = ease(((u - reach - out) / up).min(1.0));
            let from = Shape {
                sword: on_line(DRAW_OUT, SAYA_BACK),
                slide: None,
                back: SAYA_BACK,
                grip: [1.0, 1.0],
                left_on: 1.0,
                twist: -0.15,
                tilt: 0.04,
                ..self.from
            };
            from.lerp(held, k)
        }
    }

    /// The body's wishes for `shape`, facing `face` (world), with the floor `floor` under the root.
    fn drive(&self, face: Vec3, floor: f32) -> BodyDrive {
        let s = &self.shape;
        let mut hands = s.sword.hands(s.grip);
        // The left hand on the scabbard's mouth.
        if s.left_on > 0.0 {
            let mouth = self.obi.mul(&Xf {
                p: Vec3::Z * s.back,
                q: Quat::IDENTITY,
            });
            let z = mouth.q * Vec3::Z;
            let y = mouth.q * Vec3::Y;
            let wrist = mouth.p + z * 0.03 - (y * 0.6 - z * 0.3).normalize() * PALM + mouth.q * Vec3::X * 0.02;
            hands.wrist[0] = hands.wrist[0].lerp(wrist, s.left_on);
            hands.dir[0] = hands.dir[0].lerp((y * 0.7 + z * 0.3).normalize(), s.left_on).normalize();
            hands.thumb[0] = hands.thumb[0].lerp(-z, s.left_on).normalize_or(-z);
        }
        let eye = self.root + Vec3::Y * 1.62 * self.h;
        let d = face - eye;
        BodyDrive {
            root: self.root.with_y(floor),
            yaw: self.yaw,
            eye: None,
            look_yaw: (-d.x).atan2(-d.z),
            look_pitch: d.y.atan2(d.xz().length().max(0.1)).clamp(-0.6, 0.4),
            weights: Weights {
                sit: 0.0,
                kneel: s.kneel,
                bow: s.bow,
            },
            floor,
            hands: (s.grip[0] > 0.0 || s.grip[1] > 0.0).then_some(hands),
            feet: Some(feet(s.feet, self.h)),
            drop: s.drop,
            tilt: s.tilt,
            twist: s.twist,
            ..default()
        }
    }
}

/// The scabbard's mouth in the rest model (the pelvis unturned): before the left hip, pointing
/// back, down and out.
fn obi_rest(h: f32) -> Xf {
    Xf {
        p: Vec3::new(0.0, 0.92 * h, 0.0) + OBI_AT * h,
        q: sword_rot(OBI_DIR, Vec3::Y),
    }
}

/// The scabbard's mouth in the model for a pose: riding the pelvis.
fn obi_of(sk: &Skeleton, pose: &Pose, h: f32) -> Xf {
    let b = sk.b.pelvis;
    let m = pose.model[b];
    let change = (m.q * sk.model[b].q.inverse()).normalize();
    Xf {
        p: m.p + change * (OBI_AT * h),
        q: (change * sword_rot(OBI_DIR, Vec3::Y)).normalize(),
    }
}

/// Height scale of a skeleton: its standing eyes over 1.62 m.
pub fn height_of(sk: &Skeleton) -> f32 {
    sk.model[sk.b.head].point(sk.eyes).y / 1.62
}

// ---------------------------------------------------------------------------------------------
// The bout
// ---------------------------------------------------------------------------------------------

/// Something that happened.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A blade met the other sword at `at` (world).
    Guard { by: usize, at: Vec3 },
    /// A cut landed on `victim`: the wound (rest frame), the bone, its score and whether deep.
    Hit {
        victim: usize,
        wound: WoundSpec,
        bone: usize,
        score: f32,
        speed: f32,
        depth: f32,
        deep: bool,
        at: Vec3,
    },
    /// `who` falls, pushed at `push` (m/s), the upper body at `lean` more.
    Falls { who: usize, push: Vec3, lean: Vec3 },
}

/// The bout: the script, the two fighters, and the clock.
#[derive(Clone, Debug)]
pub struct Bout {
    pub clock: f32,
    pub f: [Fighter; 2],
    script: Vec<Beat>,
    next: usize,
    pub over: bool,
    pub spec: KatanaSpec,
    /// Every event so far, with its time.
    pub log: Vec<(f32, Event)>,
}

impl Bout {
    pub fn new(script: Vec<Beat>, roots: [Vec3; 2], heights: [f32; 2]) -> Self {
        let mut f = [Fighter::new(roots[0], heights[0]), Fighter::new(roots[1], heights[1])];
        for i in 0..2 {
            let d = roots[1 - i] - roots[i];
            f[i].yaw = (-d.x).atan2(-d.z);
        }
        Self {
            clock: 0.0,
            f,
            script,
            next: 0,
            over: false,
            spec: KatanaSpec::default(),
            log: Vec::new(),
        }
    }

    /// Advances the clock by `dt` (0 holds), starts the script's due lines, and returns the
    /// fighters' wishes; `ground` gives the floor under a root.
    #[allow(clippy::needless_range_loop)]
    pub fn tick(&mut self, dt: f32, ground: &dyn Fn(Vec2) -> f32) -> [BodyDrive; 2] {
        self.clock += dt;
        let now = self.clock;
        while self.next < self.script.len() && self.script[self.next].t <= now {
            let beat = self.script[self.next];
            self.next += 1;
            for i in 0..2 {
                if beat.who[i] && !self.f[i].fallen {
                    self.begin(i, beat.cmd, now);
                }
            }
        }
        let mut out: [BodyDrive; 2] = default();
        for i in 0..2 {
            let other = self.f[1 - i].root;
            let fi = &mut self.f[i];
            fi.floor = ground(fi.sword_world.p.xz());
            if fi.fallen {
                continue;
            }
            if let Some((a, b, t0, secs)) = fi.step {
                let k = ease((now - t0) / secs);
                fi.root = a.lerp(b, k);
                if now - t0 >= secs {
                    fi.step = None;
                }
            }
            let d = other - fi.root;
            fi.yaw = (-d.x).atan2(-d.z);
            fi.live = fi.shape_at(now);
            let floor = ground(fi.root.xz());
            let face = other.with_y(floor) + Vec3::Y * 1.5;
            out[i] = fi.drive(face, floor);
        }
        out
    }

    fn begin(&mut self, i: usize, cmd: Cmd, now: f32) {
        let other = self.f[1 - i].root;
        let f = &mut self.f[i];
        let h = f.h;
        let held = |f: &Fighter, k: Kamae| Shape::kamae(k, h, f.weakness());
        match cmd {
            Cmd::Seiza => {
                f.start(Act::Seiza, now);
                f.shape.kneel = 1.0;
                f.from.kneel = 1.0;
            }
            Cmd::Rise(secs) => f.start(Act::Rise(secs), now),
            Cmd::Bow(secs) => f.start(Act::Bow(secs), now),
            Cmd::Draw => {
                f.kamae = Kamae::Chudan;
                f.start(Act::Draw, now);
            }
            Cmd::Stance(k) => {
                f.kamae = k;
                let target = held(f, k);
                f.start(Act::To(target, 0.6), now);
            }
            Cmd::Advance(m, secs) => {
                let dir = (other - f.root).with_y(0.0).normalize_or(Vec3::X);
                f.step = Some((f.root, f.root + dir * m, now, secs.max(0.05)));
            }
            Cmd::Cut(kind) => {
                f.contacts.clear();
                f.start(Act::Cut(kind, kind.stages()), now);
            }
            Cmd::Guard(kind) => f.start(Act::Guard(kind), now),
            Cmd::Zanshin => {
                f.kamae = Kamae::Chudan;
                let target = held(f, Kamae::Chudan);
                f.start(Act::To(target, 0.8), now);
            }
            Cmd::Lower => {
                f.kamae = Kamae::Gedan;
                let mut target = held(f, Kamae::Gedan);
                target.drop = 0.02;
                target.tilt = 0.02;
                f.start(Act::To(target, 1.6), now);
            }
        }
    }

    /// After the bodies are posed (`poses`, with their collision `spheres`): places each sword
    /// and scabbard, sweeps the live blades against the other body and sword, and returns what
    /// happened.
    pub fn after(
        &mut self,
        dt: f32,
        sks: [&Skeleton; 2],
        poses: [&Pose; 2],
        spheres: [&[BodySphere]; 2],
    ) -> Vec<Event> {
        let (blade_a, blade_b, _) = self.spec.blade_segment();
        for i in 0..2 {
            let (sk, pose) = (sks[i], poses[i]);
            let f = &mut self.f[i];
            f.obi = obi_of(sk, pose, f.h);
            let hand = pose.world.mul(&pose.model[sk.b.hand[1]]);
            let s = &f.shape;
            let sword_model = if f.fallen {
                None
            } else if let Some(slide) = s.slide {
                Some(f.obi.mul(&Xf {
                    p: Vec3::Z * (s.back - slide),
                    q: Quat::IDENTITY,
                }))
            } else {
                // Held: the sword where the shape puts it, carried by where the right wrist
                // really is.
                let want = s.sword.hands(s.grip).wrist[1];
                let got = pose.model[sk.b.hand[1]].p;
                let mut x = s.sword.xf();
                x.p += (got - want) * s.grip[1];
                Some(x)
            };
            let was = f.sword_world;
            f.sword_world = match (sword_model, f.in_hand) {
                (Some(m), _) => pose.world.mul(&m),
                (None, Some(rel)) => hand.mul(&rel),
                (None, None) => f.sword_world,
            };
            // Leaving the slide, the sword goes onto the grip over a few frames, not in one.
            if s.slide.is_some() {
                f.take = TAKE_FRAMES;
            } else if f.take > 0 && !f.fallen {
                let k = 1.0 / f32::from(f.take);
                f.sword_world = Xf {
                    p: was.p.lerp(f.sword_world.p, k),
                    q: was.q.slerp(f.sword_world.q, k),
                };
                f.take -= 1;
            }
            // A fallen hand lets go: the sword drops flat onto the floor where it was.
            if f.fallen && self.clock - f.t0 > LET_GO {
                let from = *f.dropped.get_or_insert(f.sword_world);
                let dir = (from.q * Vec3::Z).with_y(0.0).normalize_or(Vec3::X);
                let lying = Xf {
                    p: from.p.with_y(f.floor + LYING_H),
                    q: sword_rot(dir, Vec3::Y.cross(dir)),
                };
                // Falling from rest under gravity, then lying.
                let t = (self.clock - f.t0 - LET_GO).max(0.0);
                let drop = (from.p.y - lying.p.y).max(1e-3);
                let k = (0.5 * 9.81 * t * t / drop).min(1.0);
                f.sword_world = Xf {
                    p: from.p.lerp(lying.p, k),
                    q: from.q.slerp(lying.q, k),
                };
            }
            if s.slide.is_none() && !f.fallen {
                f.in_hand = Some(hand.inverse().mul(&f.sword_world));
            }
            f.saya_world = pose.world.mul(&f.obi.mul(&Xf {
                p: Vec3::Z * s.back,
                q: Quat::IDENTITY,
            }));
            f.blade_prev = f.blade;
            let out = s.slide.is_none_or(|x| x > 0.4) || f.fallen;
            f.blade = out.then(|| {
                [
                    f.sword_world.point(blade_a),
                    f.sword_world.point(blade_b),
                ]
            });
        }
        let mut events = Vec::new();
        for i in 0..2 {
            let j = 1 - i;
            let was_live = matches!(self.f[i].act, Act::Cut(..)) && self.f[i].live;
            if was_live
                && !self.f[j].fallen
                && !self.over
                && let Some(e) = self.sweep(i, dt, sks[j], poses[j], spheres[j])
            {
                events.push(e);
            }
            // The edge goes dead: the deepest contact becomes a wound.
            let dead = !self.f[i].live || !matches!(self.f[i].act, Act::Cut(..));
            if dead && !self.f[i].contacts.is_empty() {
                events.extend(self.wound(i, sks[j], poses[j]));
            }
        }
        for e in &events {
            self.log.push((self.clock, *e));
        }
        events
    }

    /// Sweeps fighter `i`'s blade from last frame's place to this one's: the other sword
    /// first, then the other body.
    fn sweep(
        &mut self,
        i: usize,
        dt: f32,
        sk: &Skeleton,
        pose: &Pose,
        spheres: &[BodySphere],
    ) -> Option<Event> {
        let j = 1 - i;
        let (Some([a1, b1]), Some([a0, b0])) = (self.f[i].blade, self.f[i].blade_prev) else {
            return None;
        };
        let guarding = matches!(self.f[j].act, Act::Guard(_));
        let other = self.f[j].blade.zip(self.f[j].blade_prev.or(self.f[j].blade)).filter(|_| guarding);
        let n = ((b1 - b0).length().max((a1 - a0).length()) / SWEEP).ceil().clamp(1.0, 64.0) as usize;
        let edge = self.f[i].sword_world.q * Vec3::Y;
        for k in 1..=n {
            let t = k as f32 / n as f32;
            let (a, b) = (a0.lerp(a1, t), b0.lerp(b1, t));
            if let Some(([c1, d1], [c0, d0])) = other {
                let (c, d) = (c0.lerp(c1, t), d0.lerp(d1, t));
                let (p, q) = closest_between(a, b, c, d);
                if p.distance(q) < CROSS {
                    let at = (p + q) * 0.5;
                    let now = self.clock;
                    let fi = &mut self.f[i];
                    fi.start(Act::Recoil, now);
                    fi.live = false;
                    return Some(Event::Guard { by: j, at });
                }
            }
            for (si, s) in spheres.iter().enumerate() {
                let (q, u) = closest_on(a, b, s.center);
                let gap = q.distance(s.center) - s.radius - BLADE_R;
                if gap >= 0.0 {
                    continue;
                }
                let depth = -gap;
                let v = ((a1 - a0).lerp(b1 - b0, u)) / dt.max(1e-4);
                let speed = v.dot(edge).max(0.0);
                let skin = s.center + (q - s.center).normalize_or(Vec3::Y) * s.radius;
                let f = &mut self.f[i];
                match f.contacts.iter_mut().find(|c| c.sphere == si) {
                    Some(c) if depth > c.depth => {
                        c.depth = depth;
                        c.at = skin;
                        c.speed = c.speed.max(speed);
                    }
                    Some(_) => {}
                    None => f.contacts.push(Contact {
                        sphere: si,
                        bone: s.bone as usize,
                        depth,
                        at: skin,
                        speed,
                    }),
                }
            }
        }
        let _ = (sk, pose);
        None
    }

    /// The wound from fighter `i`'s deepest contact on the other.
    fn wound(&mut self, i: usize, sk: &Skeleton, pose: &Pose) -> Vec<Event> {
        let j = 1 - i;
        let contacts = std::mem::take(&mut self.f[i].contacts);
        let b = &sk.b;
        let region = |bone: usize| -> u8 {
            if [b.pelvis, b.spine, b.spine_upper, b.chest].contains(&bone) {
                0
            } else if [b.neck, b.head].contains(&bone) {
                1
            } else if (0..2).any(|s| [b.clavicle[s], b.upperarm[s], b.forearm[s], b.hand[s]].contains(&bone)) {
                2
            } else {
                3
            }
        };
        let score = |c: &Contact| {
            let r = 0.11;
            (c.depth / (0.7 * r)).clamp(0.0, 1.0) * (c.speed / 5.0).clamp(0.0, 1.0)
        };
        let Some(best) = contacts.iter().max_by(|x, y| score(x).total_cmp(&score(y))).copied() else {
            return Vec::new();
        };
        let sc = score(&best);
        let reg = region(best.bone);
        let deep = reg <= 1 && sc >= DEEP;
        // The bleeding: deep cuts to the trunk and the neck pour; others seep.
        let rate = match (reg, deep) {
            (0, true) => 8.0 + 22.0 * sc,
            (1, true) => 30.0,
            (0 | 1, false) => 0.8 + 6.0 * sc,
            _ => 0.4 + 4.0 * sc,
        };
        // The skin point in the bone's rest frame.
        let m = pose.model[best.bone];
        let rest = sk.model[best.bone];
        let pm = pose.world.inverse().point(best.at);
        let at = rest.p + (rest.q * m.q.inverse()) * (pm - m.p);
        let wound = WoundSpec {
            at,
            rate: rate * if sc > 0.0 { 1.0 } else { 0.0 },
            start: 0.0,
            stop: if deep { DEEP_SECS } else { BLEED_SECS },
        };
        let mut out = Vec::new();
        if sc > 0.02 {
            out.push(Event::Hit {
                victim: j,
                wound,
                bone: best.bone,
                score: sc,
                speed: best.speed,
                depth: best.depth,
                deep,
                at: best.at,
            });
        }
        if reg == 2 && sc > 0.02 {
            // A cut arm weakens.
            let side = usize::from(
                [b.clavicle[1], b.upperarm[1], b.forearm[1], b.hand[1]].contains(&best.bone),
            );
            self.f[j].weak[side] = (self.f[j].weak[side] + sc * 2.0).min(1.5);
        }
        if deep {
            self.over = true;
            let now = self.clock;
            let away = (self.f[j].root - self.f[i].root).with_y(0.0).normalize_or(Vec3::X);
            let side = Vec3::Y.cross(away);
            self.f[j].fallen = true;
            self.f[j].start(Act::Fallen, now);
            let push = away * 0.25;
            let lean = away * 1.1 + side * 0.35;
            out.push(Event::Falls { who: j, push, lean });
        }
        out
    }
}

/// The point on segment `ab` nearest `p`, and its parameter.
fn closest_on(a: Vec3, b: Vec3, p: Vec3) -> (Vec3, f32) {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
    (a + d * t, t)
}

/// The nearest points between segments `ab` and `cd`.
fn closest_between(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> (Vec3, Vec3) {
    let (d1, d2, r) = (b - a, d - c, a - c);
    let (aa, ee, ff) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let (s, t);
    if aa < 1e-12 && ee < 1e-12 {
        return (a, c);
    }
    if aa < 1e-12 {
        s = 0.0;
        t = (ff / ee).clamp(0.0, 1.0);
    } else {
        let cc = d1.dot(r);
        if ee < 1e-12 {
            t = 0.0;
            s = (-cc / aa).clamp(0.0, 1.0);
        } else {
            let bb = d1.dot(d2);
            let den = aa * ee - bb * bb;
            let mut s0 = if den > 1e-12 {
                ((bb * ff - cc * ee) / den).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t0 = (bb * s0 + ff) / ee;
            if t0 < 0.0 {
                t0 = 0.0;
                s0 = (-cc / aa).clamp(0.0, 1.0);
            } else if t0 > 1.0 {
                t0 = 1.0;
                s0 = ((bb - cc) / aa).clamp(0.0, 1.0);
            }
            s = s0;
            t = t0;
        }
    }
    (a + d1 * s, c + d2 * t)
}

// ---------------------------------------------------------------------------------------------
// In the world
// ---------------------------------------------------------------------------------------------

/// `--duel-script [FILE]`.
#[derive(Resource, Clone, Debug, Default)]
pub struct DuelArgs {
    pub script: Option<Vec<Beat>>,
}

impl DuelArgs {
    pub fn parse(args: impl Iterator<Item = String>) -> Self {
        let mut args = args.skip(1).peekable();
        let mut out = Self::default();
        while let Some(a) = args.next() {
            if a != "--duel-script" {
                continue;
            }
            let text = match args.next_if(|v| !v.starts_with("--")) {
                Some(path) => match std::fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(e) => {
                        error!("duel: cannot read {path}: {e}; playing the built-in bout");
                        BUILT_IN.to_string()
                    }
                },
                None => BUILT_IN.to_string(),
            };
            match parse_script(&text) {
                Ok(s) => out.script = Some(s),
                Err(e) => error!("duel: {e}; no bout"),
            }
        }
        out
    }

    pub fn active(&self) -> bool {
        self.script.is_some()
    }
}

/// Where the bout is fought: a lane along the dry garden's river side, clear of its stones, moss
/// and the moon-viewing cone. Returns the walker's root and the guest's (plan).
pub fn arena() -> [Vec2; 2] {
    // The guest 2.4 m from the walker toward the garden's far end, as in the tests.
    let a = crate::scenery::garden_xz(1.15, 0.45);
    let b = crate::scenery::garden_xz(3.55, 0.45);
    [a, a + (b - a).normalize() * 2.4]
}

/// The bout in the game, with its bodies and swords.
#[derive(Resource)]
pub struct Duel {
    pub bout: Bout,
    bodies: [Entity; 2],
    katanas: [Entity; 2],
    blades: [Vec<Entity>; 2],
    sayas: [Vec<Entity>; 2],
    running: bool,
    busy: f64,
    frames: u32,
}

pub struct DuelPlugin;

/// How far under the knee the skin is hidden beneath both robes in the duel, m: the stances'
/// bent knees pushed the kneecap and the shin's top through the skirt at the walker's 3 cm.
pub const KNEES: f32 = 0.25;

/// Dresses the walker for the duel: the walker's outfit with more of the shin hidden.
fn outfit_walker(mut commands: Commands, walkers: Query<Entity, (With<WalkerBody>, Without<crate::cloth::Outfit>)>) {
    for e in &walkers {
        commands.entity(e).insert(crate::cloth::Outfit {
            below_knee: KNEES,
            ..crate::cloth::Outfit::walker()
        });
    }
}

impl Plugin for DuelPlugin {
    fn build(&self, app: &mut App) {
        let args = DuelArgs::parse(std::env::args());
        let on = args.active();
        app.insert_resource(args);
        if !on {
            return;
        }
        app.add_systems(
            Update,
            (
                outfit_walker,
                set_up,
                drive.after(crate::body::drive_walker).before(crate::body::pose_bodies),
                strike.after(crate::body::pose_bodies).before(crate::body::walker_camera),
            )
                .in_set(BodySystems),
        );
    }
}

/// The ground as the bodies stand on it: the walker's world, and the gravel's surface in the
/// dry garden.
fn ground_fn<'a>(
    river: &'a River,
    world: &'a crate::walk::WalkWorld,
    gravel: Option<&'a crate::gravel::Gravel>,
) -> impl Fn(Vec2) -> f32 + 'a {
    move |p: Vec2| {
        let floor = world.ground(&river.bed, p);
        let Some(g) = gravel else { return floor };
        let uv = crate::scenery::garden_uv(p.x, p.y);
        if (0.0..crate::scenery::GARDEN_U).contains(&uv.x)
            && (0.0..crate::scenery::GARDEN_V).contains(&uv.y)
        {
            floor.max(g.height_at(uv) - 0.004)
        } else {
            floor
        }
    }
}

/// Starts the bout once both bodies have their joints: the walker's sword spawned at the obi,
/// both scabbards taken off their swords so a draw leaves them at the obi.
#[allow(clippy::too_many_arguments)]
fn set_up(
    mut commands: Commands,
    args: Res<DuelArgs>,
    duel: Option<Res<Duel>>,
    walkers: Query<(Entity, &Body), With<WalkerBody>>,
    guests: Query<(Entity, &Body), With<crate::guest::Guest>>,
    katanas: Query<(Entity, &Katana)>,
    mut wbs: Query<&mut WalkerBody>,
    river: Res<River>,
    world: Option<Res<crate::walk::WalkWorld>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if duel.is_some() {
        return;
    }
    let (Some(script), Some(world)) = (args.script.clone(), world) else {
        return;
    };
    let (Some((we, wbody)), Some((ge, gbody))) = (walkers.iter().next(), guests.iter().next()) else {
        return;
    };
    if wbody.joints.is_empty() || gbody.joints.is_empty() {
        return;
    }
    let Some((gk, gkat)) = katanas.iter().next() else {
        return;
    };
    let ground = |p: Vec2| world.ground(&river.bed, p);
    let [a, b] = arena();
    let roots = [a.extend(ground(a)).xzy(), b.extend(ground(b)).xzy()];
    let heights = [height_of(&wbody.skeleton), height_of(&gbody.skeleton)];
    let bout = Bout::new(script, roots, heights);
    let wk = crate::katana::spawn(
        &mut commands,
        &mut meshes,
        &mut mats,
        &mut images,
        KatanaSpec::default(),
        Transform::from_translation(roots[0]),
    );
    // The walker's sword's parts are not spawned yet; its scabbard is found next frame.
    for &e in &gkat.saya {
        commands.entity(e).remove::<ChildOf>();
    }
    if let Ok(mut wb) = wbs.get_mut(we) {
        wb.outside = true;
    }
    info!(
        "duel: the walker at {:.2}, {:.2}, {:.2} and the guest at {:.2}, {:.2}, {:.2}, {:.2} m apart; heights {:.3} and {:.3}; {} lines",
        roots[0].x,
        roots[0].y,
        roots[0].z,
        roots[1].x,
        roots[1].y,
        roots[1].z,
        roots[0].distance(roots[1]),
        heights[0],
        heights[1],
        bout.script.len()
    );
    commands.insert_resource(Duel {
        bout,
        bodies: [we, ge],
        katanas: [wk, gk],
        blades: [Vec::new(), gkat.blade.clone()],
        sayas: [Vec::new(), gkat.saya.clone()],
        running: false,
        busy: 0.0,
        frames: 0,
    });
}

/// Fills both bodies' wishes from the bout.
#[allow(clippy::too_many_arguments)]
fn drive(
    cli: Res<Cli>,
    time: Res<Time<Real>>,
    river: Res<River>,
    world: Option<Res<crate::walk::WalkWorld>>,
    gravel: Option<Res<crate::gravel::Gravel>>,
    duel: Option<ResMut<Duel>>,
    mut bodies: Query<(&mut BodyDrive, &mut Visibility, &Body)>,
    mut since: Local<u32>,
) {
    // Frames since the river's first read-back, counted before the bodies have loaded too.
    if cli.scripted() && river.gpu_steps > 0 {
        *since += 1;
    }
    let (Some(mut duel), Some(world)) = (duel, world) else {
        return;
    };
    let t0 = std::time::Instant::now();
    // A scripted run's clock starts at the river's first read-back, as its shot's frames do.
    let dt = if cli.scripted() {
        if river.gpu_steps == 0 { 0.0 } else { 1.0 / 60.0 }
    } else {
        time.delta_secs().clamp(1e-4, 0.05)
    };
    let ground = ground_fn(&river, &world, gravel.as_deref());
    if dt > 0.0 && !duel.running {
        duel.running = true;
        // Bodies that load after the read-back join the bout where its clock has got to, so a
        // shot's frame shows the same moment however long the loading took.
        let behind = if cli.scripted() { since.saturating_sub(1) } else { 0 };
        for _ in 0..behind {
            duel.bout.tick(dt, &ground);
        }
        info!("duel: begins, {behind} frames after the river's first read-back");
    }
    let drives = duel.bout.tick(dt, &ground);
    for (i, d) in drives.into_iter().enumerate() {
        let Ok((mut drive, mut vis, body)) = bodies.get_mut(duel.bodies[i]) else {
            continue;
        };
        if !body.joints.is_empty() && *vis == Visibility::Hidden {
            *vis = Visibility::Inherited;
        }
        if !duel.bout.f[i].fallen {
            *drive = d;
        }
    }
    duel.busy += t0.elapsed().as_secs_f64();
}

/// Places the swords and scabbards, finds the hits, opens the wounds and fells the loser.
#[allow(clippy::too_many_arguments)]
fn strike(
    mut commands: Commands,
    cli: Res<Cli>,
    time: Res<Time<Real>>,
    river: Res<River>,
    duel: Option<ResMut<Duel>>,
    mut bodies: Query<(&Body, &crate::body::BodyColliders, Option<&mut Wounds>)>,
    katanas: Query<&Katana>,
    mut transforms: Query<&mut Transform>,
    mut vis: Query<&mut Visibility, Without<Body>>,
    mut kimonos: Query<&mut Kimono>,
) {
    let Some(mut duel) = duel else { return };
    let t0 = std::time::Instant::now();
    let duel = &mut *duel;
    let dt = if cli.scripted() {
        if river.gpu_steps == 0 { 0.0 } else { 1.0 / 60.0 }
    } else {
        time.delta_secs().clamp(1e-4, 0.05)
    };
    // The walker's sword's scabbard, once its parts exist.
    if duel.sayas[WALKER].is_empty()
        && let Ok(k) = katanas.get(duel.katanas[WALKER])
    {
        for &e in &k.saya {
            commands.entity(e).remove::<ChildOf>();
        }
        duel.sayas[WALKER] = k.saya.clone();
        duel.blades[WALKER] = k.blade.clone();
    }
    let Ok([(b0, c0, _), (b1, c1, _)]) = bodies.get_many(duel.bodies) else {
        return;
    };
    let (Some(p0), Some(p1)) = (b0.pose.as_ref(), b1.pose.as_ref()) else {
        return;
    };
    if c0.0.is_empty() || c1.0.is_empty() {
        return;
    }
    let (sk0, sk1) = (b0.skeleton.clone(), b1.skeleton.clone());
    let (p0, p1) = (p0.clone(), p1.clone());
    let (s0, s1) = (c0.0.clone(), c1.0.clone());
    let events = duel.bout.after(dt.max(1e-4), [&sk0, &sk1], [&p0, &p1], [&s0, &s1]);
    for e in events {
        match e {
            Event::Guard { by, at } => info!(
                "duel: at {:.2} s the {} guards at {:.2}, {:.2}, {:.2}",
                duel.bout.clock,
                ["walker", "guest"][by],
                at.x,
                at.y,
                at.z
            ),
            Event::Hit {
                victim,
                wound,
                bone,
                score,
                speed,
                depth,
                deep,
                ..
            } => {
                let sk = if victim == 0 { &sk0 } else { &sk1 };
                info!(
                    "duel: at {:.2} s the {} is cut on {} ({:.1} cm deep at {:.1} m/s, score {:.2}{}), bleeding {:.1} mL/s",
                    duel.bout.clock,
                    ["walker", "guest"][victim],
                    sk.names[bone],
                    depth * 100.0,
                    speed,
                    score,
                    if deep { ", deep" } else { "" },
                    wound.rate
                );
                if let Ok((_, _, Some(mut w))) = bodies.get_mut(duel.bodies[victim]) {
                    w.new.push(wound);
                }
            }
            Event::Falls { who, push, lean } => {
                info!("duel: at {:.2} s the {} falls", duel.bout.clock, ["walker", "guest"][who]);
                commands.entity(duel.bodies[who]).insert(Fall::new(push, lean));
            }
        }
    }
    // The swords and scabbards.
    for i in 0..2 {
        let f = &duel.bout.f[i];
        let put = |x: Xf| Transform {
            translation: x.p,
            rotation: x.q,
            scale: Vec3::ONE,
        };
        if let Ok(mut t) = transforms.get_mut(duel.katanas[i]) {
            *t = put(f.sword_world);
        }
        for &e in &duel.sayas[i] {
            if let Ok(mut t) = transforms.get_mut(e) {
                *t = put(f.saya_world);
            }
        }
        let out = f.shape.slide.is_none_or(|s| s > 0.0) || f.fallen;
        let want = if out {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        for &e in &duel.blades[i] {
            if let Ok(mut v) = vis.get_mut(e)
                && *v != want
            {
                *v = want;
            }
        }
    }
    // A guest up from seiza needs the walker's cloth rate; one who has lain still for
    // `LYING_SECS` goes back to the seated rate.
    let g = &duel.bout.f[GUEST];
    let risen = g.shape.kneel < 0.999;
    let lying = matches!(g.act, Act::Fallen) && duel.bout.clock - g.t0 > LYING_SECS;
    for mut k in &mut kimonos {
        if k.body != duel.bodies[GUEST] {
            continue;
        }
        let fast = k.cloth.step_len() < crate::cloth::STEP * 1.01;
        if risen && !lying && !fast {
            k.cloth.set_rate(1.0 / crate::cloth::STEP, crate::cloth::SUBSTEPS);
            info!("duel: the guest's kimono steps at 60 Hz in 12 substeps");
        } else if lying && fast {
            k.cloth.set_rate(crate::guest::HZ, crate::guest::SUBSTEPS);
            info!("duel: the guest lies still; his kimono steps at 30 Hz in 6 substeps again");
        }
    }
    duel.busy += t0.elapsed().as_secs_f64();
    duel.frames += 1;
    if duel.frames.is_multiple_of(600) {
        // Where the bodies are, as the mean of their collision spheres, for framing shots.
        let at = |e: Entity| {
            bodies
                .get(e)
                .ok()
                .filter(|(_, c, _)| !c.0.is_empty())
                .map(|(_, c, _)| c.0.iter().map(|s| s.center).sum::<Vec3>() / c.0.len() as f32)
                .unwrap_or(Vec3::NAN)
        };
        let (w, g) = (at(duel.bodies[WALKER]), at(duel.bodies[GUEST]));
        for (i, f) in duel.bout.f.iter().enumerate() {
            let (p, d) = (f.sword_world.p, f.sword_world.q * Vec3::Z);
            debug!(
                "duel: {}'s sword at {:.2}, {:.2}, {:.2}, pointing {:.2}, {:.2}, {:.2}; scabbard at {:.2}, {:.2}, {:.2}",
                ["the walker", "the guest"][i],
                p.x,
                p.y,
                p.z,
                d.x,
                d.y,
                d.z,
                f.saya_world.p.x,
                f.saya_world.p.y,
                f.saya_world.p.z
            );
        }
        debug!(
            "duel: {:.4} ms a frame (mean of 600), clock {:.2} s; the walker's body about {:.2}, {:.2}, {:.2}, the guest's {:.2}, {:.2}, {:.2}",
            duel.busy * 1e3 / 600.0,
            duel.bout.clock,
            w.x,
            w.y,
            w.z,
            g.x,
            g.y,
            g.z
        );
        duel.busy = 0.0;
    }
}

/// A bout run without the game: the bodies posed by their own solver (or their ragdoll once
/// fallen) on `ground`, for the tests and for tuning the script.
#[cfg(test)]
pub struct Ring {
    pub bout: Bout,
    pub sk: [Arc<Skeleton>; 2],
    layout: [Vec<crate::body::SphereSpec>; 2],
    state: [crate::body::BodyState; 2],
    fall: [Option<Fall>; 2],
    pub pose: [Option<Pose>; 2],
    pub spheres: [Vec<BodySphere>; 2],
    pub wounds: [Vec<WoundSpec>; 2],
}

#[cfg(test)]
impl Ring {
    pub fn new(script: Vec<Beat>) -> Self {
        let load = |glb: &str| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(glb);
            Arc::new(Skeleton::load(&path).expect("skeleton"))
        };
        let sk = [load(crate::body::BODY_GLB), load(crate::guest::GUEST_GLB)];
        let roots = [Vec3::new(-1.2, 0.0, 0.3), Vec3::new(1.2, 0.0, 0.3)];
        let bout = Bout::new(script, roots, [height_of(&sk[0]), height_of(&sk[1])]);
        Self {
            bout,
            layout: [crate::body::sphere_layout(&sk[0]), crate::body::sphere_layout(&sk[1])],
            sk,
            state: Default::default(),
            fall: [None, None],
            pose: [None, None],
            spheres: [Vec::new(), Vec::new()],
            wounds: [Vec::new(), Vec::new()],
        }
    }

    #[allow(clippy::needless_range_loop)]
    pub fn frame(&mut self, ground: &dyn Fn(Vec2) -> f32) -> Vec<Event> {
        let dt = 1.0 / 60.0;
        let drives = self.bout.tick(dt, ground);
        for i in 0..2 {
            let pose = match (&mut self.fall[i], &self.pose[i]) {
                (Some(f), Some(last)) => f.pose(&self.sk[i], &last.clone(), ground, dt),
                _ => self.state[i].solve(&self.sk[i], &drives[i], ground, dt),
            };
            self.spheres[i] = crate::body::spheres(&self.sk[i], &self.layout[i], &pose);
            self.pose[i] = Some(pose);
        }
        let (p0, p1) = (self.pose[0].clone().unwrap(), self.pose[1].clone().unwrap());
        let events = self.bout.after(
            dt,
            [&self.sk[0], &self.sk[1]],
            [&p0, &p1],
            [&self.spheres[0], &self.spheres[1]],
        );
        for e in &events {
            match *e {
                Event::Hit { victim, wound, .. } => self.wounds[victim].push(wound),
                Event::Falls { who, push, lean } => self.fall[who] = Some(Fall::new(push, lean)),
                Event::Guard { .. } => {}
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(_: Vec2) -> f32 {
        0.0
    }

    /// Runs the built-in bout for `secs`; returns the ring.
    fn run(secs: f32) -> Ring {
        let mut st = Ring::new(parse_script(BUILT_IN).unwrap());
        for _ in 0..(secs * 60.0) as usize {
            st.frame(&flat);
        }
        st
    }

    /// Prints the bout frame by frame for tuning: `cargo test --release duel_probe -- --ignored
    /// --nocapture` (`DUEL_FROM`, `DUEL_TO` in seconds, `DUEL_EVERY` frames).
    #[test]
    #[ignore]
    fn duel_probe() {
        let env = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        let (from, to, every) = (env("DUEL_FROM", 5.0), env("DUEL_TO", 16.0), env("DUEL_EVERY", 3.0) as usize);
        let mut st = Ring::new(parse_script(BUILT_IN).unwrap());
        for k in 0..(to * 60.0) as usize {
            let ev = st.frame(&flat);
            let t = st.bout.clock;
            for e in &ev {
                println!("{t:6.2} EVENT {e:?}");
            }
            if t < from || k % every != 0 {
                continue;
            }
            let mut line = format!("{t:6.2}");
            for i in 0..2 {
                let f = &st.bout.f[i];
                let j = 1 - i;
                let act = format!("{:?}", f.act);
                let act: String = act.chars().take(14).collect();
                let gap = f.blade.map_or(f32::NAN, |[a, b]| {
                    st.spheres[j]
                        .iter()
                        .map(|s| closest_on(a, b, s.center).0.distance(s.center) - s.radius)
                        .fold(f32::MAX, f32::min)
                });
                let tip = f.blade.map_or(Vec3::NAN, |[_, b]| b);
                // The tip in the fighter's own frame (x left, z toward the other).
                let fwd = (st.bout.f[j].root - f.root).with_y(0.0).normalize();
                let left = Vec3::Y.cross(fwd);
                let rel = tip - f.root;
                let wrist = st.pose[i].as_ref().map(|p| p.model[st.sk[i].b.hand[1]].p).unwrap_or_default();
                let want = f.shape.sword.hands(f.shape.grip).wrist[1];
                line += &format!(
                    " | {} {:<14} live {} tip ({:+.2},{:+.2},{:+.2}) gap {:+.3} wristerr {:.3} d {:.2}",
                    ["W", "G"][i],
                    act,
                    u8::from(f.live),
                    rel.dot(left),
                    rel.y,
                    rel.dot(fwd),
                    gap,
                    if f.shape.slide.is_none() { wrist.distance(want) } else { 0.0 },
                    f.root.distance(st.bout.f[j].root)
                );
            }
            if st.bout.f[1].fallen {
                let sw = st.bout.f[1].sword_world;
                line += &format!(" | G sword at {:.2?} pointing {:.2?}", sw.p, sw.q * Vec3::Z);
            }
            if let [Some([a, b]), Some([c, d])] = [st.bout.f[0].blade, st.bout.f[1].blade] {
                let (p, q) = closest_between(a, b, c, d);
                line += &format!(" | blades {:.3}", p.distance(q));
            }
            println!("{line}");
        }
    }

    #[test]
    fn the_built_in_script_reads() {
        let s = parse_script(BUILT_IN).unwrap();
        assert!(s.len() > 15);
        assert!(s.windows(2).all(|w| w[0].t <= w[1].t));
        assert!(parse_script("1.0 walker dance").is_err());
        assert!(parse_script("1.0 nobody draw").is_err());
        let args = |v: &[&str]| DuelArgs::parse(v.iter().map(|s| s.to_string()));
        assert!(!args(&["stream-garden"]).active());
        assert!(args(&["stream-garden", "--duel-script"]).active());
        assert!(args(&["stream-garden", "--duel-script", "--shot", "x.png"]).active());
    }

    #[test]
    fn the_bout_plays_out_the_same_twice() {
        let a = run(22.0);
        let b = run(22.0);
        for (ea, eb) in a.bout.log.iter().zip(&b.bout.log) {
            println!("{:6.2} s {:?}", ea.0, ea.1);
            assert_eq!(ea, eb);
        }
        assert_eq!(a.bout.log.len(), b.bout.log.len());
        for i in 0..2 {
            let (pa, pb) = (a.pose[i].as_ref().unwrap(), b.pose[i].as_ref().unwrap());
            for (x, y) in pa.model.iter().zip(&pb.model) {
                assert_eq!(x, y, "fighter {i}: the poses differ");
            }
            assert_eq!(a.bout.f[i].sword_world, b.bout.f[i].sword_world);
            assert_eq!(a.wounds[i].len(), b.wounds[i].len());
            for (x, y) in a.wounds[i].iter().zip(&b.wounds[i]) {
                assert_eq!(x.at, y.at);
                assert_eq!(x.rate, y.rate);
            }
        }
        // The bout as written: two guards, hits on both, and the guest felled by a deep cut.
        let guards = a.bout.log.iter().filter(|e| matches!(e.1, Event::Guard { .. })).count();
        let hits = |v: usize| {
            a.bout
                .log
                .iter()
                .filter(|e| matches!(e.1, Event::Hit { victim, .. } if victim == v))
                .count()
        };
        assert!(guards >= 1, "no guard: {:?}", a.bout.log);
        assert!(hits(WALKER) >= 1 && hits(GUEST) >= 1, "hits {} and {}", hits(0), hits(1));
        assert!(a.bout.f[GUEST].fallen && !a.bout.f[WALKER].fallen, "the guest does not fall");
        assert!(a.bout.log.iter().any(|e| matches!(e.1, Event::Hit { deep: true, victim: GUEST, .. })));
    }

    #[test]
    fn a_blade_swept_through_a_sphere_is_found() {
        // A blade swinging down through a sphere it never touches at either end of the frame.
        let mut st = Ring::new(Vec::new());
        st.bout.f[0].contacts.clear();
        let sphere = BodySphere {
            center: Vec3::new(0.0, 1.0, 0.6),
            radius: 0.1,
            bone: st.sk[1].b.chest as u16,
        };
        let f = &mut st.bout.f[0];
        f.blade_prev = Some([Vec3::new(0.0, 1.6, 0.0), Vec3::new(0.0, 1.6, 0.9)]);
        f.blade = Some([Vec3::new(0.0, 0.4, 0.0), Vec3::new(0.0, 0.4, 0.9)]);
        f.sword_world = Xf {
            p: Vec3::ZERO,
            q: sword_rot(Vec3::Z, Vec3::NEG_Y),
        };
        st.bout.f[1].blade = None;
        let mut pose = Pose {
            model: st.sk[1].model.clone(),
            ..default()
        };
        pose.world.q = Quat::IDENTITY;
        let e = st.bout.sweep(0, 1.0 / 60.0, &st.sk[1].clone(), &pose, &[sphere]);
        assert!(e.is_none());
        let c = st.bout.f[0].contacts[0];
        assert!((c.depth - (0.1 + BLADE_R)).abs() < 0.02, "depth {}", c.depth);
        // 1.2 m in a sixtieth of a second, edge first.
        assert!((c.speed - 72.0).abs() < 1.0, "speed {}", c.speed);
        assert!((c.at.distance(sphere.center) - 0.1).abs() < 1e-4);
        // A sword held in a stance across the path does not stop it.
        st.bout.f[0].contacts.clear();
        st.bout.f[1].blade_prev = Some([Vec3::new(-0.5, 1.2, 0.5), Vec3::new(0.5, 1.2, 0.5)]);
        st.bout.f[1].blade = st.bout.f[1].blade_prev;
        let e = st.bout.sweep(0, 1.0 / 60.0, &st.sk[1].clone(), &pose, &[sphere]);
        assert!(e.is_none());
        // A guarding sword across the path stops it first.
        st.bout.f[0].contacts.clear();
        st.bout.f[1].act = Act::Guard(GuardKind::High);
        st.bout.f[1].blade_prev = Some([Vec3::new(-0.5, 1.2, 0.5), Vec3::new(0.5, 1.2, 0.5)]);
        st.bout.f[1].blade = st.bout.f[1].blade_prev;
        st.bout.f[0].act = Act::Cut(CutKind::Shomen, Vec::new());
        let e = st.bout.sweep(0, 1.0 / 60.0, &st.sk[1].clone(), &pose, &[sphere]);
        assert!(matches!(e, Some(Event::Guard { .. })), "{e:?}");
        assert!(st.bout.f[0].contacts.is_empty());
        assert_eq!(st.bout.f[0].act, Act::Recoil);
    }

    #[test]
    fn wounds_land_in_each_body_rest_frame() {
        let st = run(16.0);
        for i in 0..2 {
            assert!(!st.wounds[i].is_empty(), "fighter {i} has no wound");
            let sk = &st.sk[i];
            let layout = crate::body::sphere_layout(sk);
            let rest = Pose {
                model: sk.model.clone(),
                ..default()
            };
            let sph = crate::body::spheres(sk, &layout, &rest);
            for w in &st.wounds[i] {
                // On the skin of the rest pose: within a few centimeters of a sphere's surface.
                let gap = sph
                    .iter()
                    .map(|s| (s.center.distance(w.at) - s.radius).abs())
                    .fold(f32::MAX, f32::min);
                assert!(gap < 0.03, "fighter {i}: a wound {gap} m off the rest body at {}", w.at);
                assert!(w.rate > 0.0 && w.at.is_finite());
            }
        }
    }
}
