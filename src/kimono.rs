//! The kimono's pattern: the straight panels of a real kimono laid out in meters, triangulated,
//! stitched, and draped on the body's skeleton for the cloth solver (`cloth.rs`).
//!
//! A kimono is cut from straight strips, and so is this one. Per side: a body panel (migoro)
//! that runs over the shoulder, cut here into its back and front halves with a fold seam at the
//! shoulder; the front overlap (okumi), sewn to the front's inner edge from the hem to a little
//! below the chest; and a sleeve (sode), one strip folded at its top (sode-yama) and closed along
//! the bottom. A collar band (eri) runs from one front, up the V, round the back of the neck and
//! down the other front. A man's sleeve is closed under the arm below the attachment, so the only
//! openings are the cuff and the armhole into the body.
//!
//! Every panel is a grid of square cells `h` meters on a side (3 cm), and every dimension is a
//! whole number of cells, so two stitched edges pair vertex for vertex. Stitched vertices become
//! one particle; the render mesh keeps them apart, so each panel keeps its own UVs. The flat
//! layout is the UV atlas: each panel is a rectangle of whole texels (`TEXEL`, 4 mm) with a
//! gutter round it, so a texel never straddles two panels, and `Garment::seams` lists which
//! edges meet, for diffusing wetness or blood across a seam.
//!
//! The drape: the panels are placed round the skeleton in a dress pose (arms out level, legs
//! together, as a kimono lies on a person in a T), wrapped on an ellipse fitted round the
//! collision spheres at each height (the skirt hangs straight from the hips), with the front
//! overlap a few millimeters outside the under layer, the left front over the right (migi-mae).
//! Above the obi the fronts open into the V toward the neck, the back panels rise over the
//! shoulders to the neck, and the shoulder seam drops onto the arm; those parts are filled
//! between their boundary curves (a transfinite patch) and pushed out of the body. Rest lengths
//! come from this drape.
//!
//! [`KimonoSpec`] holds the measurements, so a second kimono (phase 7's guest) comes from the
//! same generator with other numbers and colors.

use bevy::math::Vec3A;
use bevy::prelude::*;

use crate::body::{self, Pose, Skeleton, Xf};

/// Map texel size, meters: about 4 mm of cloth a texel (the plan's wetness and blood maps).
pub const TEXEL: f32 = 0.004;
/// Empty texels round each panel in the atlas.
pub const GUTTER: u32 = 2;

/// A kimono's measurements, meters, and its colors.
#[derive(Clone, Debug)]
pub struct KimonoSpec {
    /// Grid spacing: every panel is cut in square cells this size.
    pub h: f32,
    /// Width of each body panel (mi-haba): the front and back halves of one strip.
    pub mihaba: f32,
    /// Width of the front overlap (okumi).
    pub okumi: f32,
    /// How far below the shoulder the okumi starts (okumi-sagari).
    pub okumi_drop: f32,
    /// The neck opening cut along the shoulder from the center back (kata-aki).
    pub neck: f32,
    /// Sleeve width along the arm (sode-haba) and depth below it (sode-take).
    pub sleeve_width: f32,
    pub sleeve_depth: f32,
    /// How much of the sleeve's depth is sewn to the body (sodetsuke).
    pub sleeve_attach: f32,
    /// The cuff's opening (sode-guchi).
    pub cuff: f32,
    /// The collar band's visible width, and the height above the floor where it ends.
    pub collar_width: f32,
    pub collar_end: f32,
    /// The hem above the floor, standing.
    pub hem: f32,
    /// The obi's band above the floor: bottom and top.
    pub obi: (f32, f32),
    /// Room between body and cloth above and below the obi, and under it.
    pub ease: f32,
    pub ease_obi: f32,
    /// How far the overlap's outer layer stands off the under layer at the front edge.
    pub layer_gap: f32,
    /// Fabric weight, kg/m2 (cotton for a man's kimono, about 150 g/m2).
    pub areal_density: f32,
    pub cloth: Color,
    pub obi_color: Color,
}

impl KimonoSpec {
    /// The walker's kimono: a man's white cotton kimono for the 1.75 m body, ankle length, with
    /// a dark kaku-obi tied low on the hips.
    pub fn walker() -> Self {
        Self {
            h: 0.035,
            mihaba: 0.30,
            okumi: 0.15,
            okumi_drop: 0.21,
            neck: 0.09,
            sleeve_width: 0.39,
            sleeve_depth: 0.48,
            sleeve_attach: 0.39,
            cuff: 0.24,
            collar_width: 0.055,
            collar_end: 0.70,
            hem: 0.065,
            obi: (0.965, 1.06),
            ease: 0.03,
            ease_obi: 0.014,
            layer_gap: 0.03,
            areal_density: 0.15,
            cloth: Color::srgb(0.92, 0.91, 0.88),
            obi_color: Color::srgb(0.08, 0.09, 0.13),
        }
    }

    /// The guest's kimono (phase 7): the same cut for the 1.70 m guest (`guest.glb`), whose
    /// shoulders and hips sit 3 to 4 cm lower and whose arms are 3 cm shorter, in a pale gray
    /// undyed cotton with a near-black obi.
    pub fn guest() -> Self {
        Self {
            sleeve_width: 0.37,
            sleeve_depth: 0.46,
            sleeve_attach: 0.37,
            collar_end: 0.68,
            obi: (0.94, 1.03),
            cloth: Color::srgb(0.80, 0.81, 0.80),
            obi_color: Color::srgb(0.05, 0.045, 0.05),
            ..Self::walker()
        }
    }

    fn cells(&self, m: f32) -> usize {
        (m / self.h).round().max(1.0) as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKind {
    Back,
    Front,
    Okumi,
    Sleeve,
    Collar,
}

/// One flat panel: a grid of `nu` by `nv` vertices, `size` meters across (u) and along (v).
#[derive(Clone, Debug)]
pub struct Panel {
    pub kind: PanelKind,
    /// +1 the wearer's left, -1 the right, 0 the collar.
    pub side: i8,
    pub nu: usize,
    pub nv: usize,
    /// The panel's first render vertex; vertex (i, j) is `first + j * nu + i`.
    pub first: u32,
    pub size: Vec2,
    /// The panel's rectangle in the atlas, in texels: x, y, width, height.
    pub rect: [u32; 4],
}

impl Panel {
    pub fn vert(&self, i: usize, j: usize) -> u32 {
        self.first + (j * self.nu + i) as u32
    }

    pub fn verts(&self) -> std::ops::Range<u32> {
        self.first..self.first + (self.nu * self.nv) as u32
    }
}

/// Two edges sewn together: render vertices in order along each, paired one to one. A fold is
/// the same strip of cloth turning over (the shoulder, the sleeve's top), not a sewn seam.
#[derive(Clone, Debug)]
#[allow(dead_code)] // read by later phases: blood wicks along seams, and by the tests
pub struct Seam {
    pub what: &'static str,
    pub a: Vec<u32>,
    pub b: Vec<u32>,
    pub fold: bool,
}

/// A kimono ready for the solver: the pattern, its atlas and seams, and the particles draped on
/// the body in the dress pose (model space: +Y up, +Z forward, +X the wearer's left).
#[derive(Clone, Debug)]
#[allow(dead_code)] // the pattern side (panels, atlas, seams) is for phase 3's maps
pub struct Garment {
    pub spec: KimonoSpec,
    pub panels: Vec<Panel>,
    pub seams: Vec<Seam>,
    /// The atlas size in texels.
    pub atlas: UVec2,
    /// Per render vertex: its place on the flat panel (meters), its atlas UV, its panel, and the
    /// particle it is.
    pub flat: Vec<Vec2>,
    pub uv: Vec<Vec2>,
    pub vpanel: Vec<u16>,
    pub particle: Vec<u32>,
    /// Triangles over render vertices.
    pub tris: Vec<[u32; 3]>,
    /// Per particle: the drape (rest) position, the skin-to-sim blend weight (1 follows the
    /// skin exactly, 0 is free), the extra blend kneeling adds, and up to four bones with
    /// weights for the skinned target.
    pub rest: Vec<Vec3>,
    pub skin: Vec<f32>,
    pub knee: Vec<f32>,
    pub bones: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    /// Per particle, the skin-relative constraints of production game cloth (NvCloth's motion
    /// constraints, Chaos Cloth's Max Distance and Backstop): how far the particle may stray
    /// from its skinned place (0: it rides the skin, as the collar, the chest and the band
    /// under the obi do), and how far it may sink behind that place along the skin's normal
    /// (negative: no backstop).
    pub maxd: Vec<f32>,
    pub backstop: Vec<f32>,
    /// Per particle: the drape's outward normal, for the backstop.
    pub normal: Vec<Vec3>,
    /// Extra collision thickness: the front overlap's outer layer stands off a little more.
    pub layer: Vec<f32>,
    /// Whether each particle is on a sleeve.
    pub sleeve: Vec<bool>,
    /// The skeleton in the dress pose (model space), which the drape and the skinning bind to.
    pub dress: Vec<Xf>,
    /// Per render vertex: where the drape put it before welding (for the tests).
    pub drape: Vec<Vec3>,
}

impl Garment {
    pub fn particles(&self) -> usize {
        self.rest.len()
    }

    /// The panel and the grid vertex nearest an atlas texel, if the texel lies on a panel:
    /// `(panel, i, j)`. With the panel's render vertex this gives the texel's particle.
    #[allow(dead_code)] // phase 3 maps wetness and blood texels to particles with it
    pub fn texel_vertex(&self, texel: UVec2) -> Option<(usize, usize, usize)> {
        self.panels.iter().enumerate().find_map(|(k, p)| {
            let [x, y, w, h] = p.rect;
            if texel.x < x || texel.y < y || texel.x >= x + w || texel.y >= y + h {
                return None;
            }
            let fu = (texel.x - x) as f32 + 0.5;
            let fv = (texel.y - y) as f32 + 0.5;
            let i = (fu / w as f32 * (p.nu - 1) as f32).round() as usize;
            let j = (fv / h as f32 * (p.nv - 1) as f32).round() as usize;
            Some((k, i.min(p.nu - 1), j.min(p.nv - 1)))
        })
    }
}

// ---------------------------------------------------------------------------------------------
// The dress pose
// ---------------------------------------------------------------------------------------------

/// How far below level the arms are in the dress pose. Draped on level arms (a T), the sleeves
/// and the side seams kept that shape when the arms hung, bunched at the shoulder with the
/// forearms bare below them; draped on arms 45 degrees down (an A, the skeleton's own rest
/// angle), the arm hangs only half as far from the drape.
pub const ARM_DROP: f32 = std::f32::consts::FRAC_PI_4;
/// Over how much of the sleeve's width, from the armhole, the sleeve's top fold turns from level
/// to the arm's slope (the rest of the sleeve follows the arm).
const SLEEVE_BEND: f32 = 0.2;
/// How much of the fold's turn the sleeve's bag keeps below the arm: 0 hangs it plumb (a
/// sheared drape), 1 holds it square to the arm (into the hip).
const SLEEVE_HANG: f32 = 0.0;

/// Arms `ARM_DROP` below level, elbows straight, legs together: the pose the kimono is draped in.
/// Built from the skeleton's rest pose (arms 45 degrees down, feet apart) by turning whole limbs.
pub fn dress_pose(sk: &Skeleton) -> Vec<Xf> {
    let mut m = sk.model.clone();
    let b = &sk.b;
    let below = |root: usize, i: usize| {
        let mut k = Some(i);
        while let Some(j) = k {
            if j == root {
                return true;
            }
            k = sk.parent[j];
        }
        false
    };
    let turn = |m: &mut Vec<Xf>, root: usize, pivot: Vec3, r: Quat| {
        #[allow(clippy::needless_range_loop)] // `below` reads the joint's index
        for i in 0..m.len() {
            if below(root, i) {
                m[i].p = pivot + r * (m[i].p - pivot);
                m[i].q = (r * m[i].q).normalize();
            }
        }
    };
    for (s, side) in [1.0f32, -1.0].into_iter().enumerate() {
        let out = Vec3::new(side * ARM_DROP.cos(), -ARM_DROP.sin(), 0.0);
        let sh = m[b.upperarm[s]].p;
        let r = Quat::from_rotation_arc((m[b.forearm[s]].p - sh).normalize(), out);
        turn(&mut m, b.upperarm[s], sh, r);
        let el = m[b.forearm[s]].p;
        let r = Quat::from_rotation_arc((m[b.hand[s]].p - el).normalize(), out);
        turn(&mut m, b.forearm[s], el, r);
        let hip = m[b.thigh[s]].p;
        let ankle = m[b.foot[s]].p;
        let want = Vec3::new(side * 0.1, ankle.y, ankle.z);
        let r = Quat::from_rotation_arc((ankle - hip).normalize(), (want - hip).normalize());
        turn(&mut m, b.thigh[s], hip, r);
    }
    m
}

/// The skirt's two joints, which a rig's skirt bones are: one halfway between the hips, turned by
/// the mean of the thighs' turns from the dress pose, and one halfway between the knees, turned
/// by the mean of the shins'. Both legs forward (sitting, kneeling) take the skirt with them,
/// and in seiza the skirt below the knees folds back under the thighs with the shins; legs in a
/// stride turn the joints hardly at all, so the skin does not tear the skirt apart between the
/// legs (the second pass skinned it to each thigh, and the skinned places alone stretched the
/// free cloth by more than half; the legs now push the cloth instead). The skirt's particles
/// name them as slots `sk.joints()` and `sk.joints() + 1`.
pub fn skirt_joints(sk: &Skeleton, model: &[Xf], dress: &[Xf]) -> [Xf; 2] {
    let b = &sk.b;
    let mean = |bones: [usize; 2]| {
        let turn = |s: usize| model[bones[s]].q * dress[bones[s]].q.inverse();
        let (l, mut r) = (turn(0), turn(1));
        if l.dot(r) < 0.0 {
            r = -r;
        }
        Xf {
            p: (model[bones[0]].p + model[bones[1]].p) * 0.5,
            q: l.slerp(r, 0.5).normalize(),
        }
    };
    [mean(b.thigh), mean(b.shin)]
}

/// The body's collision spheres in a model-space pose.
pub fn pose_spheres(sk: &Skeleton, model: &[Xf]) -> Vec<body::BodySphere> {
    let layout = body::sphere_layout(sk);
    let pose = Pose {
        model: model.to_vec(),
        world: Xf {
            p: Vec3::ZERO,
            q: Quat::IDENTITY,
        },
        ..default()
    };
    body::spheres(sk, &layout, &pose)
}

// ---------------------------------------------------------------------------------------------
// The wall: an ellipse round the body at each height
// ---------------------------------------------------------------------------------------------

const WALL_DY: f32 = 0.01;
const WALL_ROWS: usize = 190;
/// Above this the wall stops following the body and rises straight (the shoulders and neck are
/// patched separately).
const WALL_CAP: f32 = 1.40;

struct Wall {
    a: Vec<f32>,
    b: Vec<f32>,
    zc: Vec<f32>,
}

impl Wall {
    fn fit(spec: &KimonoSpec, sk: &Skeleton, spheres: &[body::BodySphere]) -> Self {
        let trunk = |bone: usize| {
            let n = sk.names[bone].as_str();
            ["pelvis", "spine", "spine_upper", "chest", "neck"].contains(&n)
                || n.starts_with("thigh")
                || n.starts_with("shin")
        };
        let mut xs = vec![0.0f32; WALL_ROWS];
        let mut z0 = vec![0.0f32; WALL_ROWS];
        let mut z1 = vec![0.0f32; WALL_ROWS];
        for k in 0..WALL_ROWS {
            let y = k as f32 * WALL_DY;
            let (mut x, mut lo, mut hi) = (0.0f32, f32::MAX, f32::MIN);
            for s in spheres.iter().filter(|s| trunk(s.bone as usize)) {
                let dy = y - s.center.y;
                if dy.abs() >= s.radius {
                    continue;
                }
                let r = (s.radius * s.radius - dy * dy).sqrt();
                x = x.max(s.center.x.abs() + r);
                lo = lo.min(s.center.z - r);
                hi = hi.max(s.center.z + r);
            }
            if lo > hi {
                (lo, hi) = if k > 0 {
                    (z0[k - 1], z1[k - 1])
                } else {
                    (-0.1, 0.1)
                };
                x = if k > 0 { xs[k - 1] } else { 0.15 };
            }
            xs[k] = x;
            z0[k] = lo;
            z1[k] = hi;
        }
        // The skirt hangs straight from the hips: below the obi's top, the widest the body gets
        // from there up.
        let top = ((spec.obi.1 / WALL_DY) as usize).min(WALL_ROWS - 1);
        for k in (0..top).rev() {
            xs[k] = xs[k].max(xs[k + 1]);
            z0[k] = z0[k].min(z0[k + 1]);
            z1[k] = z1[k].max(z1[k + 1]);
        }
        // Smooth over 5 cm, then add the ease: snug under the obi, looser elsewhere.
        let smooth = |v: &[f32]| -> Vec<f32> {
            (0..v.len())
                .map(|k| {
                    let lo = k.saturating_sub(2);
                    let hi = (k + 3).min(v.len());
                    v[lo..hi].iter().sum::<f32>() / (hi - lo) as f32
                })
                .collect()
        };
        let (xs, z0, z1) = (smooth(&xs), smooth(&z0), smooth(&z1));
        let mut wall = Wall {
            a: vec![0.0; WALL_ROWS],
            b: vec![0.0; WALL_ROWS],
            zc: vec![0.0; WALL_ROWS],
        };
        for k in 0..WALL_ROWS {
            let y = k as f32 * WALL_DY;
            let band = crate::bed::smoothstep(spec.obi.0 - 0.06, spec.obi.0 - 0.01, y)
                * (1.0 - crate::bed::smoothstep(spec.obi.1 + 0.01, spec.obi.1 + 0.08, y));
            let e = spec.ease + (spec.ease_obi - spec.ease) * band;
            wall.a[k] = xs[k] + e;
            wall.b[k] = (z1[k] - z0[k]) * 0.5 + e;
            wall.zc[k] = (z1[k] + z0[k]) * 0.5;
        }
        wall
    }

    /// The ellipse at height `y` (capped at `WALL_CAP`): half-widths a (x) and b (z), center z.
    fn params(&self, y: f32) -> (f32, f32, f32) {
        let f = (y.min(WALL_CAP) / WALL_DY).clamp(0.0, (WALL_ROWS - 1) as f32);
        let k = (f as usize).min(WALL_ROWS - 2);
        let t = f - k as f32;
        let l = |v: &[f32]| v[k] + (v[k + 1] - v[k]) * t;
        (l(&self.a), l(&self.b), l(&self.zc))
    }

    /// The point at angle `th` from the back center (toward +x), and its outward normal.
    fn at(&self, th: f32, y: f32) -> (Vec3, Vec3) {
        let (a, b, zc) = self.params(y);
        let (s, c) = th.sin_cos();
        let p = Vec3::new(a * s, y, zc - b * c);
        let n = Vec3::new(b * s, 0.0, -a * c).normalize_or(Vec3::Z);
        (p, n)
    }

    /// The angle `sigma` meters round from the back center (arclength), toward +x.
    fn theta(&self, sigma: f32, y: f32) -> f32 {
        let (a, b, _) = self.params(y);
        let speed = |t: f32| ((a * t.cos()).powi(2) + (b * t.sin()).powi(2)).sqrt();
        let dt = 0.004;
        let (mut t, mut s) = (0.0f32, 0.0f32);
        while s < sigma {
            let ds = speed(t + dt * 0.5) * dt;
            if s + ds >= sigma {
                return t + dt * (sigma - s) / ds;
            }
            s += ds;
            t += dt;
        }
        t
    }

    /// The angle of a point's direction from the ellipse's center.
    fn theta_of(&self, p: Vec3) -> f32 {
        let (a, b, zc) = self.params(p.y);
        (p.x / a).atan2((zc - p.z) / b)
    }
}

// ---------------------------------------------------------------------------------------------
// Building
// ---------------------------------------------------------------------------------------------

struct Builder {
    panels: Vec<Panel>,
    flat: Vec<Vec2>,
    vpanel: Vec<u16>,
}

impl Builder {
    fn panel(&mut self, kind: PanelKind, side: i8, nu: usize, nv: usize, size: Vec2) -> usize {
        let first = self.flat.len() as u32;
        let k = self.panels.len();
        for j in 0..nv {
            for i in 0..nu {
                self.flat.push(Vec2::new(
                    size.x * i as f32 / (nu - 1) as f32,
                    size.y * j as f32 / (nv - 1) as f32,
                ));
                self.vpanel.push(k as u16);
            }
        }
        self.panels.push(Panel {
            kind,
            side,
            nu,
            nv,
            first,
            size,
            rect: [0; 4],
        });
        k
    }
}

/// The key places and numbers of the drape, for one body.
struct Drape {
    wall: Wall,
    h: f32,
    /// Row heights: the hem, the V's start (the obi's top), the armpit, the top of the back.
    y_hem: f32,
    j_v: usize,
    y_top: f32,
    /// Panel sizes in cells.
    wb: usize,
    wo: usize,
    n_neck: usize,
    rows: usize,
    rows_ok: usize,
    sw: usize,
    sd: usize,
    sa: usize,
    cuff: usize,
    /// The arm (dress pose, left): shoulder joint height and depth.
    y_arm: f32,
    z_arm: f32,
    /// Sleeve radius round the arm.
    r_arm: f32,
    /// The shoulder joint's x (dress pose, left).
    x_sh: f32,
    /// The neck's side point and the back of the neck, left.
    n_pt: Vec3,
    bn: Vec3,
    /// The shoulder seam's top on the arm, left.
    t_a: Vec3,
    /// The armpit, left: where the side seam meets the sleeve.
    p_a: Vec3,
    /// The V line, left and right (canonical left with the layer sign), sampled by arclength.
    v_line: [Vec<Vec3>; 2],
    v_step: f32,
    layer_gap: f32,
}

impl Drape {
    fn sigma_max(&self) -> f32 {
        (2 * self.wb + self.wo) as f32 * self.h
    }

    /// The layer offset at `sigma` for layer sign `ls` (+1 the outer, left panels).
    fn offset(&self, sigma: f32, ls: f32) -> f32 {
        0.5 * self.layer_gap * ls * (sigma / self.sigma_max()).clamp(0.0, 1.0)
    }

    /// The wall `sigma` meters round from the back center at height `y`, canonical left.
    fn base(&self, sigma: f32, y: f32, ls: f32) -> Vec3 {
        let th = self.wall.theta(sigma, y);
        let (p, n) = self.wall.at(th, y);
        p + n * self.offset(sigma, ls)
    }

    fn row_y(&self, j: usize) -> f32 {
        self.y_hem + j as f32 * self.h
    }

    /// The sleeve's profile at depth `d` below the top fold: height, and how far each layer
    /// stands off the sleeve's middle plane.
    fn sleeve_profile(&self, d: f32) -> (f32, f32) {
        let r = self.r_arm;
        let d1 = std::f32::consts::FRAC_PI_2 * r;
        let sd = self.sd as f32 * self.h;
        let (y, e) = if d <= d1 {
            (self.y_arm + r * (d / r).cos(), r * (d / r).sin())
        } else {
            let k = (1.0 - (d - d1) / 0.15).max(0.17);
            (self.y_arm - (d - d1), r * k)
        };
        // The bottom fold closes the bag.
        (y, e * (1.0 - crate::bed::smoothstep(sd - 0.07, sd, d)))
    }

    /// The sleeve's inner edge at depth `d` (the armhole above the armpit): x and the middle
    /// plane's z, canonical left.
    fn sleeve_inner(&self, d: f32) -> (f32, f32) {
        let sa = self.sa as f32 * self.h;
        let t = crate::bed::smoothstep(0.0, 1.0, (d / sa).min(1.0));
        (
            self.t_a.x + (self.p_a.x - self.t_a.x) * t,
            self.z_arm + (self.p_a.z - self.z_arm) * t,
        )
    }

    /// A point of the sleeve, column `c` meters out from the inner edge, depth `d` below the
    /// fold, on the front layer (`zs` +1) or the back (-1).
    fn sleeve_point(&self, c: f32, d: f32, zs: f32) -> Vec3 {
        let h = self.h;
        let (sw, sa, cuff) = (self.sw as f32 * h, self.sa as f32 * h, self.cuff as f32 * h);
        let (y, e) = self.sleeve_profile(d);
        // The profile is for a level arm, its top at `y_arm + r_arm`; the seam's top sits lower
        // on the sloping arm, and the armhole closes up from it to the armpit, which stays put.
        let lift = self.y_arm + self.r_arm - self.t_a.y;
        let y = y - lift * (1.0 - crate::bed::smoothstep(0.0, sa, d));
        let (x0, zc) = self.sleeve_inner(d);
        // Pinched shut where sewn: the inner edge from the armpit down, the outer edge below the
        // cuff's opening.
        let inner =
            (1.0 - crate::bed::smoothstep(0.0, 0.07, c)) * crate::bed::smoothstep(sa - 0.09, sa, d);
        let outer = (1.0 - crate::bed::smoothstep(0.0, 0.07, sw - c))
            * crate::bed::smoothstep(cuff - 0.06, cuff, d);
        let e = e * (1.0 - inner.max(outer));
        let level = Vec3::new(x0 + c, y, zc + zs * e);
        // The arm slopes down at `ARM_DROP`: the top fold leaves the armhole level and turns
        // down onto the arm's slope over `SLEEVE_BEND`; the part of the sleeve that wraps the arm
        // turns with the fold, and the bag below it hangs straight down from there, as cloth
        // does (woven cloth shears easily, so the panel's columns stay plumb).
        let phi = |s: f32| ARM_DROP * crate::bed::smoothstep(0.0, SLEEVE_BEND, s);
        let n = 24;
        let along = |c: f32| {
            (0..n).fold(self.t_a, |p, k| {
                let a = phi((k as f32 + 0.5) / n as f32 * c);
                p + Vec3::new(a.cos(), -a.sin(), 0.0) * (c / n as f32)
            })
        };
        // Past the bend the fold lies on the arm, `r_arm` over its line, so the arm runs down
        // the middle of the sleeve and out at the cuff.
        let perp = Vec3::new(ARM_DROP.sin(), ARM_DROP.cos(), 0.0);
        let sh = Vec3::new(self.x_sh, self.y_arm, self.z_arm);
        let drop = (along(SLEEVE_BEND) - sh).dot(perp) - self.r_arm;
        let fold = along(c) - perp * (drop * crate::bed::smoothstep(0.0, SLEEVE_BEND, c));
        let off = level - (self.t_a + Vec3::X * c);
        let d1 = std::f32::consts::FRAC_PI_2 * self.r_arm;
        let turn = phi(c)
            * (SLEEVE_HANG
                + (1.0 - SLEEVE_HANG) * (1.0 - crate::bed::smoothstep(0.5 * d1, d1 + 0.1, d)));
        let (s, co) = turn.sin_cos();
        fold + Vec3::new(off.x * co + off.y * s, -off.x * s + off.y * co, off.z)
    }

    /// The robe's armhole edge at depth `d` below the shoulder seam (front layer +1, back -1).
    fn armhole(&self, d: f32, zs: f32) -> Vec3 {
        self.sleeve_point(0.0, d, zs)
    }

    /// The V line for layer sign `ls` at arclength `t` from the neck.
    fn v_at(&self, ls: f32, t: f32) -> Vec3 {
        let line = &self.v_line[if ls > 0.0 { 0 } else { 1 }];
        let f = (t / self.v_step).clamp(0.0, (line.len() - 1) as f32);
        let k = (f as usize).min(line.len() - 2);
        line[k].lerp(line[k + 1], f - k as f32)
    }

    fn v_len(&self, ls: f32) -> f32 {
        let line = &self.v_line[if ls > 0.0 { 0 } else { 1 }];
        (line.len() - 1) as f32 * self.v_step
    }

    /// The shoulder ridge `r` meters out from the neck's side point toward the seam on the arm.
    fn ridge(&self, r: f32) -> Vec3 {
        let len = (self.wb - self.n_neck) as f32 * self.h;
        self.n_pt.lerp(self.t_a, (r / len).clamp(0.0, 1.0))
    }

    /// Round the back of the neck from the center (`u` 0) to the side point (`u` = the slit).
    fn back_neck(&self, u: f32) -> Vec3 {
        let n = self.n_neck as f32 * self.h;
        let al = std::f32::consts::FRAC_PI_2 * (u / n).clamp(0.0, 1.0);
        let rz = self.n_pt.z - self.bn.z;
        Vec3::new(
            self.n_pt.x * al.sin(),
            self.bn.y + (self.n_pt.y - self.bn.y) * al.sin(),
            self.n_pt.z - rz * al.cos(),
        )
    }
}

/// Builds the walker's kimono (or any other spec) for a skeleton.
#[allow(dead_code)] // the game dresses bodies through `build_for`; the tests use this
pub fn build(spec: &KimonoSpec, sk: &Skeleton) -> Garment {
    build_for(spec, sk, body::BODY_GLB)
}

/// `build` for the body in `glb` (under `assets/`): the guest's, or the walker's.
pub fn build_for(spec: &KimonoSpec, sk: &Skeleton, glb: &str) -> Garment {
    let surface = crate::bodysurf::load_cached(sk, &crate::assets_dir().join(glb)).ok();
    build_on(spec, sk, surface.as_deref())
}

/// `build`, with the drape pushed out of the body's skin (`bodysurf`) if there is one: the
/// spheres the drape is fitted round miss the belly, the chest beside the V and the front of the
/// hips by up to 4 cm, and cloth draped inside the skin is held there.
pub fn build_on(spec: &KimonoSpec, sk: &Skeleton, surface: Option<&crate::bodysurf::Surface>) -> Garment {
    let h = spec.h;
    let dress = dress_pose(sk);
    let spheres = pose_spheres(sk, &dress);
    let wall = Wall::fit(spec, sk, &spheres);
    let b = &sk.b;

    // ----- The numbers of the drape.
    let wb = spec.cells(spec.mihaba);
    let wo = spec.cells(spec.okumi);
    let n_neck = spec.cells(spec.neck);
    let sw = spec.cells(spec.sleeve_width);
    let sd = spec.cells(spec.sleeve_depth);
    let sa = spec.cells(spec.sleeve_attach).min(sd - 1);
    let cuff = spec.cells(spec.cuff).min(sd - 1);
    let shoulder = dress[b.upperarm[0]].p;
    let r_arm = 0.07;
    let y_arm = shoulder.y;
    let z_arm = shoulder.z;
    let d1 = std::f32::consts::FRAC_PI_2 * r_arm;
    let y_pit = y_arm - (sa as f32 * h - d1);
    let rows = ((y_pit + sa as f32 * h - spec.hem) / h).round() as usize;
    let y_hem = y_pit + sa as f32 * h - rows as f32 * h;
    let y_top = y_hem + rows as f32 * h;
    let rows_ok = rows - spec.cells(spec.okumi_drop);
    let j_v = (((spec.obi.1 + 0.01) - y_hem) / h).round() as usize;
    let neck = dress[b.neck].p;
    let neck_r = 0.055 + 0.024;
    let n_pt = Vec3::new(neck_r, y_top, neck.z);
    let bn = Vec3::new(0.0, y_top, neck.z - neck_r);
    let ridge_len = (wb - n_neck) as f32 * h;
    // The shoulder seam's top: where the ridge from the neck's side point, `ridge_len` long,
    // meets the top of the arm (`r_arm` over its line), the arm sloping at `ARM_DROP`.
    let along = Vec3::new(ARM_DROP.cos(), -ARM_DROP.sin(), 0.0);
    let over = Vec3::new(ARM_DROP.sin(), ARM_DROP.cos(), 0.0);
    let top0 = Vec3::new(shoulder.x, y_arm, z_arm) + over * r_arm - n_pt;
    let top0 = top0.with_z(0.0);
    // |top0 + s along| = ridge_len, the larger root.
    let bq = top0.dot(along);
    let s_t = -bq
        + (bq * bq - top0.length_squared() + ridge_len * ridge_len)
            .max(0.0)
            .sqrt();
    let t_a = (n_pt + top0 + along * s_t).with_z(z_arm);
    let mut d = Drape {
        wall,
        h,
        y_hem,
        j_v,
        y_top,
        wb,
        wo,
        n_neck,
        rows,
        rows_ok,
        sw,
        sd,
        sa,
        cuff,
        y_arm,
        z_arm,
        r_arm,
        x_sh: shoulder.x,
        n_pt,
        bn,
        t_a,
        p_a: Vec3::ZERO,
        v_line: [Vec::new(), Vec::new()],
        v_step: 0.002,
        layer_gap: spec.layer_gap,
    };
    d.p_a = d.base(wb as f32 * h, y_pit, 1.0);
    // The V: from the neck's side point down across the chest to the front edge at the obi's
    // top, on the wall, sampled by arclength.
    for (k, ls) in [1.0f32, -1.0].into_iter().enumerate() {
        let y_v = d.row_y(j_v);
        let edge = d.sigma_max();
        let th_e = d.wall.theta(edge, y_v);
        let th_n = d.wall.theta_of(n_pt);
        let (wn, _) = d.wall.at(th_n, n_pt.y);
        let pull = n_pt - wn;
        let dense: Vec<Vec3> = (0..=400)
            .map(|i| {
                let s = i as f32 / 400.0;
                let y = n_pt.y + (y_v - n_pt.y) * s;
                let th = th_n + (th_e - th_n) * s;
                let (p, nrm) = d.wall.at(th, y);
                let off = d.offset(edge * s, ls);
                p + nrm * off + pull * (1.0 - crate::bed::smoothstep(0.0, 0.3, s))
            })
            .collect();
        d.v_line[k] = resample(&dense, d.v_step);
    }

    // ----- The panels.
    let mut bld = Builder {
        panels: Vec::new(),
        flat: Vec::new(),
        vpanel: Vec::new(),
    };
    let cell = |n: usize| n as f32 * h;
    let mut ids = std::collections::BTreeMap::new();
    for side in [1i8, -1] {
        let back = bld.panel(
            PanelKind::Back,
            side,
            wb + 1,
            rows + 1,
            Vec2::new(cell(wb), cell(rows)),
        );
        let front = bld.panel(
            PanelKind::Front,
            side,
            wb + 1,
            rows + 1,
            Vec2::new(cell(wb), cell(rows)),
        );
        let okumi = bld.panel(
            PanelKind::Okumi,
            side,
            wo + 1,
            rows_ok + 1,
            Vec2::new(cell(wo), cell(rows_ok)),
        );
        let sleeve = bld.panel(
            PanelKind::Sleeve,
            side,
            sw + 1,
            2 * sd + 1,
            Vec2::new(cell(sw), cell(2 * sd)),
        );
        ids.insert(side, (back, front, okumi, sleeve));
    }
    // The collar's path: from the right collar end up the right front, round the back of the
    // neck, down the left front.
    let j_ce = ((spec.collar_end - y_hem) / h).round().max(0.0) as usize;
    let half_path = |side: i8, p: &[Panel]| -> Vec<u32> {
        let (bk, fr, ok, _) = ids[&side];
        let (bk, fr, ok) = (&p[bk], &p[fr], &p[ok]);
        let mut v = Vec::new();
        for j in j_ce..ok.nv {
            v.push(ok.vert(ok.nu - 1, j));
        }
        for i in (0..ok.nu - 1).rev() {
            v.push(ok.vert(i, ok.nv - 1));
        }
        for j in ok.nv..fr.nv {
            v.push(fr.vert(fr.nu - 1, j));
        }
        for i in (fr.nu - 1 - n_neck..fr.nu - 1).rev() {
            v.push(fr.vert(i, fr.nv - 1));
        }
        for i in (0..n_neck).rev() {
            v.push(bk.vert(i, bk.nv - 1));
        }
        v
    };
    let right = half_path(-1, &bld.panels);
    let mut left = half_path(1, &bld.panels);
    left.pop();
    left.reverse();
    let path: Vec<u32> = right.iter().chain(&left).copied().collect();
    let collar = bld.panel(
        PanelKind::Collar,
        0,
        path.len(),
        3,
        Vec2::new(cell(path.len() - 1), spec.collar_width),
    );

    // ----- The atlas: shelves of whole-texel rectangles with a gutter, 768 texels wide at most.
    let (mut x, mut y, mut shelf, mut wide) = (GUTTER, GUTTER, 0u32, 0u32);
    for p in &mut bld.panels {
        let w = (p.size.x / TEXEL).ceil() as u32;
        let ht = (p.size.y / TEXEL).ceil() as u32;
        if x + w + GUTTER > 768 && x > GUTTER {
            (x, y, shelf) = (GUTTER, y + shelf + GUTTER, 0);
        }
        p.rect = [x, y, w, ht];
        x += w + GUTTER;
        shelf = shelf.max(ht);
        wide = wide.max(x);
    }
    let atlas = UVec2::new(wide, y + shelf + GUTTER);
    let uv: Vec<Vec2> = bld
        .flat
        .iter()
        .zip(&bld.vpanel)
        .map(|(f, &k)| {
            let p = &bld.panels[k as usize];
            let [x, y, w, ht] = p.rect;
            Vec2::new(
                (x as f32 + f.x / p.size.x * w as f32) / atlas.x as f32,
                (y as f32 + f.y / p.size.y * ht as f32) / atlas.y as f32,
            )
        })
        .collect();

    // ----- Triangles, alternating the diagonal cell by cell.
    let mut tris: Vec<[u32; 3]> = Vec::new();
    for p in &bld.panels {
        for j in 0..p.nv - 1 {
            for i in 0..p.nu - 1 {
                let (a, b2, c, e) = (
                    p.vert(i, j),
                    p.vert(i + 1, j),
                    p.vert(i, j + 1),
                    p.vert(i + 1, j + 1),
                );
                if (i + j) % 2 == 0 {
                    tris.push([a, b2, e]);
                    tris.push([a, e, c]);
                } else {
                    tris.push([a, b2, c]);
                    tris.push([b2, e, c]);
                }
            }
        }
    }

    // ----- Seams.
    let p = &bld.panels;
    let mut seams = Vec::new();
    let col = |k: usize, i: usize, js: std::ops::Range<usize>| -> Vec<u32> {
        js.map(|j| p[k].vert(i, j)).collect()
    };
    let row = |k: usize, j: usize, is: &mut dyn Iterator<Item = usize>| -> Vec<u32> {
        is.map(|i| p[k].vert(i, j)).collect()
    };
    let (bl, _, _, _) = ids[&1];
    let (br, _, _, _) = ids[&-1];
    seams.push(Seam {
        what: "center back",
        a: col(bl, 0, 0..rows + 1),
        b: col(br, 0, 0..rows + 1),
        fold: false,
    });
    for side in [1i8, -1] {
        let (bk, fr, ok, sl) = ids[&side];
        seams.push(Seam {
            what: "side",
            a: col(bk, wb, 0..rows - sa + 1),
            b: col(fr, 0, 0..rows - sa + 1),
            fold: false,
        });
        seams.push(Seam {
            what: "shoulder",
            a: row(bk, rows, &mut (n_neck..wb + 1)),
            b: row(fr, rows, &mut (0..wb - n_neck + 1).rev()),
            fold: true,
        });
        seams.push(Seam {
            what: "okumi",
            a: col(fr, wb, 0..rows_ok + 1),
            b: col(ok, 0, 0..rows_ok + 1),
            fold: false,
        });
        // The armhole: the sleeve's front layer to the front panel, its back layer to the back.
        seams.push(Seam {
            what: "armhole front",
            a: (0..sa + 1).map(|dd| p[fr].vert(0, rows - dd)).collect(),
            b: (0..sa + 1).map(|dd| p[sl].vert(0, sd - dd)).collect(),
            fold: false,
        });
        seams.push(Seam {
            what: "armhole back",
            a: (0..sa + 1).map(|dd| p[bk].vert(wb, rows - dd)).collect(),
            b: (0..sa + 1).map(|dd| p[sl].vert(0, sd + dd)).collect(),
            fold: false,
        });
        seams.push(Seam {
            what: "sleeve under the arm",
            a: (sa..sd + 1).map(|dd| p[sl].vert(0, sd - dd)).collect(),
            b: (sa..sd + 1).map(|dd| p[sl].vert(0, sd + dd)).collect(),
            fold: false,
        });
        let cuff = spec.cells(spec.cuff).min(sd - 1);
        seams.push(Seam {
            what: "sleeve below the cuff",
            a: (cuff..sd + 1).map(|dd| p[sl].vert(sw, sd - dd)).collect(),
            b: (cuff..sd + 1).map(|dd| p[sl].vert(sw, sd + dd)).collect(),
            fold: false,
        });
        seams.push(Seam {
            what: "sleeve bottom",
            a: row(sl, 0, &mut (0..sw + 1)),
            b: row(sl, 2 * sd, &mut (0..sw + 1)),
            fold: false,
        });
    }
    seams.push(Seam {
        what: "collar",
        a: (0..path.len()).map(|i| p[collar].vert(i, 0)).collect(),
        b: path.clone(),
        fold: false,
    });

    // ----- Particles: stitched vertices are one.
    let nr = bld.flat.len();
    let mut uf: Vec<u32> = (0..nr as u32).collect();
    fn find(uf: &mut [u32], mut x: u32) -> u32 {
        while uf[x as usize] != x {
            uf[x as usize] = uf[uf[x as usize] as usize];
            x = uf[x as usize];
        }
        x
    }
    for s in &seams {
        for (&a, &c) in s.a.iter().zip(&s.b) {
            let (ra, rc) = (find(&mut uf, a), find(&mut uf, c));
            if ra != rc {
                uf[ra.max(rc) as usize] = ra.min(rc);
            }
        }
    }
    let mut particle = vec![u32::MAX; nr];
    let mut count = 0u32;
    let mut root_id = vec![u32::MAX; nr];
    #[allow(clippy::needless_range_loop)] // several arrays by render vertex
    for v in 0..nr {
        let r = find(&mut uf, v as u32) as usize;
        if root_id[r] == u32::MAX {
            root_id[r] = count;
            count += 1;
        }
        particle[v] = root_id[r];
    }
    let np = count as usize;

    // ----- The drape, vertex by vertex.
    let mut pos = vec![Vec3::ZERO; nr];
    for (k, pn) in bld.panels.iter().enumerate() {
        if pn.kind == PanelKind::Collar {
            continue;
        }
        for j in 0..pn.nv {
            for i in 0..pn.nu {
                pos[pn.vert(i, j) as usize] = drape_point(&d, pn, i, j);
            }
        }
        let _ = k;
    }
    // The collar along its path: standing up at the back of the neck, lying on the fronts.
    {
        let pn = &bld.panels[collar];
        for i in 0..pn.nu {
            let at = pos[path[i] as usize];
            let prev = pos[path[i.saturating_sub(1)] as usize];
            let next = pos[path[(i + 1).min(pn.nu - 1)] as usize];
            let tangent = (next - prev).normalize_or(Vec3::X);
            let (_, _, zc) = d.wall.params(at.y);
            let out = Vec3::new(at.x, 0.0, at.z - zc).normalize_or(Vec3::Z);
            let dir = tangent.cross(out).normalize_or(Vec3::Y);
            for j in 0..pn.nv {
                let w = spec.collar_width * j as f32 / (pn.nv - 1) as f32;
                pos[pn.vert(i, j) as usize] = at + dir * w + out * (0.004 * j.min(1) as f32);
            }
        }
    }
    // Weld, then push out of the body.
    let mut rest = vec![Vec3::ZERO; np];
    let mut n_of = vec![0u32; np];
    for v in 0..nr {
        rest[particle[v] as usize] += pos[v];
        n_of[particle[v] as usize] += 1;
    }
    for (r, &n) in rest.iter_mut().zip(&n_of) {
        *r /= n.max(1) as f32;
    }
    for r in rest.iter_mut() {
        *r = push_out(*r, &spheres, 0.012, 6);
    }

    // ----- Per particle: the blend weight, kinematic band, layer, bones.
    let mut skin = vec![0.0f32; np];
    let mut knee = vec![0.0f32; np];
    let mut layer = vec![0.0f32; np];
    let mut kind_of = vec![PanelKind::Sleeve; np];
    let mut side_of = vec![0i8; np];
    #[allow(clippy::needless_range_loop)] // several arrays by render vertex
    for v in 0..nr {
        let pn = &bld.panels[bld.vpanel[v] as usize];
        let q = particle[v] as usize;
        // A welded vertex keeps the first body panel's kind (the sleeve's armhole is the robe's).
        if kind_of[q] == PanelKind::Sleeve || pn.kind != PanelKind::Sleeve {
            kind_of[q] = pn.kind;
            side_of[q] = pn.side;
        }
    }
    let lo = spec.obi.0;
    let y_v = d.row_y(j_v);
    for q in 0..np {
        let y = rest[q].y;
        let ax = rest[q].x.abs();
        skin[q] = match kind_of[q] {
            PanelKind::Sleeve => 0.0,
            PanelKind::Collar if y > lo => 1.0,
            // The band under the obi rides the hips; its lowest row, at the obi's lower edge,
            // is left free to give over the thighs.
            _ if (lo + 0.02..=y_v).contains(&y) => 1.0,
            // Above the obi the robe lies close on the chest and back; where the shoulder drops
            // onto the arm it is freer.
            _ if y > y_v => 0.92 - 0.6 * crate::bed::smoothstep(0.17, 0.27, ax),
            _ => 0.7 * (1.0 - crate::bed::smoothstep(0.0, 0.2, lo + 0.02 - y)),
        };
        let (_, _, zc) = d.wall.params(y);
        // Kneeling, the robe over the thighs and knees holds closer to them (the plan's remedy
        // for seiza).
        if kind_of[q] != PanelKind::Sleeve {
            knee[q] = 0.65
                * crate::bed::smoothstep(0.38, 0.5, y)
                * (1.0 - crate::bed::smoothstep(0.78, 0.9, y))
                * crate::bed::smoothstep(zc - 0.02, zc + 0.06, rest[q].z);
        }
        let front = matches!(kind_of[q], PanelKind::Front | PanelKind::Okumi);
        layer[q] = if front && side_of[q] > 0 {
            0.016
        } else if kind_of[q] == PanelKind::Collar {
            0.004
        } else {
            0.0
        };
    }
    // Max distance and backstop, by render vertex (a welded particle takes the least).
    let mut maxd = vec![f32::MAX; np];
    let mut backstop = vec![0.0f32; np];
    // How far each sleeve particle is from the armhole, along the arm.
    let mut out_c = vec![0.0f32; np];
    let d1 = std::f32::consts::FRAC_PI_2 * d.r_arm;
    let sw_len = sw as f32 * h;
    let sd_len = sd as f32 * h;
    #[allow(clippy::needless_range_loop)] // several arrays by render vertex
    for v in 0..nr {
        let pn = &bld.panels[bld.vpanel[v] as usize];
        let q = particle[v] as usize;
        let (i, j) = (
            (v - pn.first as usize) % pn.nu,
            (v - pn.first as usize) / pn.nu,
        );
        let y = rest[q].y;
        let (m, back) = match pn.kind {
            // The sleeve: close to the arm along its top fold, a little freer toward the cuff,
            // and free to swing down the bag.
            PanelKind::Sleeve => {
                let (c, dd) = (i as f32 * h, (j as f32 * h - sd_len).abs());
                out_c[q] = c;
                (
                    0.015
                        + 0.02 * (c / sw_len)
                        + 0.04 * (1.0 - crate::bed::smoothstep(0.0, 0.15, c))
                        + 0.25 * crate::bed::smoothstep(d1, sd_len, dd),
                    // The backstop keeps the fold on the arm's top, so the arm stays in its
                    // sleeve; the bag below it has none.
                    0.015 + crate::bed::smoothstep(d1, d1 + 0.1, dd),
                )
            }
            PanelKind::Collar if y > lo => (0.0, -1.0),
            // The band under the obi.
            _ if (lo + 0.02..=y_v).contains(&y) => (0.0, -1.0),
            // Above the obi the robe rides the skin, as a game's upper garment does: a clean
            // V, a closed overlap, and shoulders that follow the arms.
            _ if y > y_v => (0.0, -1.0),
            // The skirt: snug over the hips, swinging more toward the hem. The front overlap
            // (the okumi and the front's inner edge) gets twice the room: it lies over the
            // stride, and held closer it was torn between the thighs' skinned places (the
            // ten-minute walk's worst edge went from 258 % to 120 % as the room doubled).
            _ => {
                let below = lo + 0.02 - y;
                let mut m = 0.02 + 0.23 * crate::bed::smoothstep(0.0, 0.85, below);
                if pn.kind == PanelKind::Okumi || (pn.kind == PanelKind::Front && i + 3 > wb) {
                    m *= 2.0;
                }
                // A backstop over the hips; the lower skirt has none, so it can fold under a
                // kneeling walker or lie on the seat however the legs turn.
                (m, 0.03 + crate::bed::smoothstep(0.25, 0.5, below))
            }
        };
        if m < maxd[q] {
            maxd[q] = m;
            backstop[q] = back;
        }
    }
    for q in 0..np {
        if maxd[q] <= 0.0 {
            skin[q] = 1.0;
        }
    }
    let on_sleeve: Vec<bool> = kind_of.iter().map(|&k| k == PanelKind::Sleeve).collect();
    // Off the skin itself, not only the spheres: the drape sat up to 4 cm inside the body
    // mesh beside the collar's V and over the thighs. The riding cloth is pushed out here, the
    // free cloth while `relax` keeps its edges.
    let posed = surface.map(|s| crate::bodysurf::Posed::new(s, &s.mats(&dress, Xf::default())));
    if let Some(posed) = &posed {
        for q in 0..np {
            if maxd[q] <= 0.0 {
                rest[q] = Vec3::from(posed.push_out(Vec3A::from(rest[q]), SKIN_EASE + layer[q]));
            }
        }
    }
    relax(
        &mut rest,
        &maxd,
        &on_sleeve,
        &particle,
        &bld.flat,
        &tris,
        &spheres,
        posed.as_ref().map(|p| (p, &layer[..])),
    );
    // The band under the obi, whatever panel it is on.
    let band: Vec<bool> = (0..np)
        .map(|q| kind_of[q] != PanelKind::Sleeve && (lo..=y_v).contains(&rest[q].y))
        .collect();
    let mut links: Vec<(u32, u32)> = Vec::new();
    for t in &tris {
        for e in 0..3 {
            links.push((particle[t[e] as usize], particle[t[(e + 1) % 3] as usize]));
        }
    }
    let (bones, weights) = skin_bones(
        sk, &dress, &rest, &kind_of, &side_of, &out_c, &band, lo, y_v, d.y_arm, &links,
    );

    // Wind every panel's triangles so their faces point away from the body (mirroring turns
    // half of them round).
    for (k, pn) in bld.panels.iter().enumerate() {
        let r = |v: u32| rest[particle[v as usize] as usize];
        let mut out = 0.0f32;
        for t in tris.iter().filter(|t| pn.verts().contains(&t[0])) {
            let (a, b2, c) = (r(t[0]), r(t[1]), r(t[2]));
            out += (b2 - a)
                .cross(c - a)
                .dot(outward(&dress, sk, pn, (a + b2 + c) / 3.0));
        }
        if out < 0.0 {
            for t in tris.iter_mut().filter(|t| pn.verts().contains(&t[0])) {
                t.swap(1, 2);
            }
        }
        let _ = k;
    }
    let mut normal = vec![Vec3::ZERO; np];
    for t in &tris {
        let [a, b2, c] = t.map(|v| particle[v as usize] as usize);
        let f = (rest[b2] - rest[a]).cross(rest[c] - rest[a]);
        normal[a] += f;
        normal[b2] += f;
        normal[c] += f;
    }
    let normal: Vec<Vec3> = normal.iter().map(|n| n.normalize_or(Vec3::Y)).collect();

    Garment {
        spec: spec.clone(),
        panels: bld.panels,
        seams,
        atlas,
        flat: bld.flat,
        uv,
        vpanel: bld.vpanel,
        particle,
        tris,
        rest,
        skin,
        knee,
        bones,
        weights,
        maxd,
        backstop,
        normal,
        layer,
        sleeve: kind_of.iter().map(|&k| k == PanelKind::Sleeve).collect(),
        dress,
        drape: pos,
    }
}

/// Away from the body at a point of a panel: from the arm for a sleeve, from the trunk's axis
/// otherwise.
fn outward(dress: &[Xf], sk: &Skeleton, pn: &Panel, m: Vec3) -> Vec3 {
    if pn.kind == PanelKind::Sleeve {
        // Away from the arm's line.
        let s = if pn.side > 0 { 0 } else { 1 };
        let sh = dress[sk.b.upperarm[s]].p;
        let a = (dress[sk.b.hand[s]].p - sh).normalize_or(Vec3::X);
        let rel = m - sh;
        (rel - a * rel.dot(a)).normalize_or_zero()
    } else {
        Vec3::new(m.x, 0.0, m.z).normalize_or_zero()
    }
}

/// Resamples a polyline at equal arclength steps.
fn resample(dense: &[Vec3], step: f32) -> Vec<Vec3> {
    let mut out = vec![dense[0]];
    let mut need = step;
    let mut acc = 0.0;
    for w in dense.windows(2) {
        let seg = w[0].distance(w[1]);
        while acc + seg >= need {
            out.push(w[0].lerp(w[1], (need - acc) / seg.max(1e-9)));
            need += step;
        }
        acc += seg;
    }
    out
}

/// Dresses the drape: the drape is made by geometry, and where it turns the cloth down the
/// arms it squashes the sleeve's cells on the bias (to a fifth of their length on one diagonal).
/// The solver's rest lengths are the drape's, so a squashed cell would read as stretched as soon
/// as the cloth unsheared. This opens squashed free cloth out to `RELAX_FLOOR` of its pattern
/// lengths with the parts that ride the skin held, keeping it out of the body, as garment tools
/// sew a pattern onto a body by simulating it.
#[allow(clippy::too_many_arguments)]
fn relax(
    rest: &mut [Vec3],
    maxd: &[f32],
    sleeve: &[bool],
    particle: &[u32],
    flat: &[Vec2],
    tris: &[[u32; 3]],
    spheres: &[body::BodySphere],
    skin: Option<(&crate::bodysurf::Posed, &[f32])>,
) {
    let mut links: std::collections::BTreeMap<(u32, u32), f32> = Default::default();
    for t in tris {
        for e in 0..3 {
            let (u, v) = (t[e] as usize, t[(e + 1) % 3] as usize);
            let (a, b) = (particle[u], particle[v]);
            if a != b && (maxd[a as usize] > 0.0 || maxd[b as usize] > 0.0) {
                links.insert((a.min(b), a.max(b)), flat[u].distance(flat[v]));
            }
        }
    }
    let w = |q: u32| if maxd[q as usize] > 0.0 { 1.0f32 } else { 0.0 };
    for round in 0..RELAX_ROUNDS {
        for (&(a, b), &len) in &links {
            let (wa, wb) = (w(a), w(b));
            let d = rest[a as usize] - rest[b as usize];
            let l = d.length();
            // Only squashed cloth is opened out: a squashed rest length turns any later
            // unsquashing into stretch, while cloth the drape stretched only rests longer. The
            // sleeves, sheared on the bias down the arm, are walked to their pattern both ways,
            // which unshears them smoothly instead of buckling their cells.
            let both = sleeve[a as usize] && sleeve[b as usize];
            let len = if both { len } else { len * RELAX_FLOOR };
            if l < 1e-9 || (l >= len && !both) {
                continue;
            }
            let corr = d * ((1.0 - len / l) / (wa + wb));
            rest[a as usize] -= corr * wa;
            rest[b as usize] += corr * wb;
        }
        for (q, r) in rest.iter_mut().enumerate() {
            if maxd[q] > 0.0 {
                *r = push_out(*r, spheres, 0.012, 2);
                // The skin over the last rounds only, as its lookups cost more than the spheres';
                // not under the sleeves, which hang off the arm (pushed off its skin they let the
                // arm 3 cm into a sleeve at 23 fps, against 1.8 cm).
                if let Some((posed, layer)) =
                    skin.filter(|_| round + SKIN_ROUNDS >= RELAX_ROUNDS && !sleeve[q])
                {
                    *r = Vec3::from(posed.push_out(Vec3A::from(*r), SKIN_EASE + layer[q]));
                }
            }
        }
    }
}

/// The last rounds of `relax` that push the free drape off the skin too.
const SKIN_ROUNDS: usize = 100;

/// How far off the skin the drape is pushed: the cloth's collision thickness and 2 mm.
const SKIN_EASE: f32 = 0.01;

/// Rounds of `relax`, and the least share of its pattern length it leaves a free edge.
const RELAX_ROUNDS: usize = 600;
const RELAX_FLOOR: f32 = 0.9;

/// Pushes a point out of the union of spheres grown by `margin`, a few rounds.
pub fn push_out(mut p: Vec3, spheres: &[body::BodySphere], margin: f32, rounds: usize) -> Vec3 {
    for _ in 0..rounds {
        let mut push = Vec3::ZERO;
        let mut deepest = 0.0f32;
        for s in spheres {
            let d = p - s.center;
            let len = d.length();
            let pen = s.radius + margin - len;
            if pen > 0.0 {
                let n = if len > 1e-6 { d / len } else { Vec3::Y };
                push += n * pen;
                deepest = deepest.max(pen);
            }
        }
        if deepest <= 0.0 {
            break;
        }
        p += push.normalize_or(Vec3::Y) * deepest;
    }
    p
}

/// Where vertex (i, j) of a body panel or sleeve lies in the dress pose.
fn drape_point(d: &Drape, pn: &Panel, i: usize, j: usize) -> Vec3 {
    let h = d.h;
    let ls = pn.side as f32;
    let mirror = |p: Vec3| Vec3::new(p.x * ls, p.y, p.z);
    let p = match pn.kind {
        PanelKind::Sleeve => {
            let sd = d.sd as f32 * h;
            let dd = j as f32 * h;
            let (depth, zs) = if dd <= sd {
                (sd - dd, 1.0)
            } else {
                (dd - sd, -1.0)
            };
            d.sleeve_point(i as f32 * h, depth, zs)
        }
        PanelKind::Back | PanelKind::Front | PanelKind::Okumi => torso_point(d, pn, i, j, ls),
        PanelKind::Collar => Vec3::ZERO,
    };
    mirror(p)
}

/// A body panel's point, canonical left with layer sign `ls`.
fn torso_point(d: &Drape, pn: &Panel, i: usize, j: usize, ls: f32) -> Vec3 {
    let h = d.h;
    let wb = d.wb as f32 * h;
    let wo = d.wo as f32 * h;
    let n = d.n_neck as f32 * h;
    let rows = d.rows as f32 * h;
    let rows_ok = d.rows_ok as f32 * h;
    let sa = d.sa as f32 * h;
    let u = i as f32 * h;
    let v = j as f32 * h;
    let sigma0 = match pn.kind {
        PanelKind::Back => 0.0,
        PanelKind::Front => wb,
        _ => 2.0 * wb,
    };
    let y = d.row_y(j);
    let base = |u: f32, j: usize| d.base(sigma0 + u, d.row_y(j), ls);
    if j <= d.j_v {
        return base(u, j);
    }
    let top_j = pn.nv - 1;
    let t = (j - d.j_v) as f32 / (top_j - d.j_v) as f32;
    let s = u / pn.size.x;
    let y_v = d.row_y(d.j_v);
    let t_ok = n + rows - rows_ok;
    // The front's inner edge below the okumi's top: from the wall at the obi up to the V.
    let front_inner = |jj: usize| -> Vec3 {
        let a = d.base(2.0 * wb, y_v, ls);
        let b = d.v_at(ls, t_ok);
        let f = ((d.row_y(jj) - y_v) / (d.row_y(d.rows_ok) - y_v)).clamp(0.0, 1.0);
        a.lerp(b, f)
    };
    // Boundary displacements from the wall: left and right (by row) and top (by u), blended in
    // across the panel by `wl` and `wr` and down from the top by `f_top`.
    let top_y = d.row_y(top_j);
    let fy = |t: f32, from: f32| crate::bed::smoothstep(from, 1.0, t);
    match pn.kind {
        PanelKind::Back => {
            let neck_rise = crate::bed::smoothstep(d.y_top - 0.16, d.y_top, y);
            let dl = (d.bn - base(0.0, top_j)) * neck_rise;
            let dr = if v >= rows - sa - 1e-4 {
                d.armhole(rows - v, -1.0) - base(wb, j)
            } else {
                Vec3::ZERO
            };
            let top = if u <= n {
                d.back_neck(u)
            } else {
                d.ridge(u - n)
            };
            let dt = top - base(u, top_j);
            let (wl, wr) = (1.0 - s, s * s * s);
            let f_top = fy(t, 1.0 - 0.22 / (top_y - y_v));
            let hs = wl * dl + wr * dr;
            let ht = (1.0 - s) * (d.bn - base(0.0, top_j))
                + s * s * s * (d.armhole(0.0, -1.0) - base(wb, top_j));
            base(u, j) + hs + f_top * (dt - ht)
        }
        PanelKind::Front => {
            let dl = if v >= rows - sa - 1e-4 {
                d.armhole(rows - v, 1.0) - base(0.0, j)
            } else {
                Vec3::ZERO
            };
            let right = |jj: usize| -> Vec3 {
                let vv = jj as f32 * h;
                if vv >= rows_ok - 1e-4 {
                    d.v_at(ls, n + rows - vv)
                } else {
                    front_inner(jj)
                }
            };
            let dr = right(j) - base(wb, j);
            let top = if u <= wb - n + 1e-4 {
                d.ridge(wb - n - u)
            } else {
                d.v_at(ls, u - (wb - n))
            };
            let dt = top - base(u, top_j);
            let (wl, wr) = ((1.0 - s).powi(3), s);
            let f_top = fy(t, 1.0 - 0.2 / (top_y - y_v));
            let hs = wl * dl + wr * dr;
            let ht = (1.0 - s).powi(3) * (d.armhole(0.0, 1.0) - base(0.0, top_j))
                + s * (right(top_j) - base(wb, top_j));
            base(u, j) + hs + f_top * (dt - ht)
        }
        _ => {
            // The okumi: its left edge is the front's inner edge, its top and right run along
            // the V down to the front edge at the obi.
            let vlen = d.v_len(ls);
            let right = |jj: usize| -> Vec3 {
                let f = ((d.row_y(jj) - y_v) / (d.row_y(d.rows_ok) - y_v)).clamp(0.0, 1.0);
                d.v_at(ls, vlen - f * (vlen - t_ok - wo))
            };
            let dl = front_inner(j) - base(0.0, j);
            let dr = right(j) - base(wo, j);
            let dt = d.v_at(ls, t_ok + u) - base(u, top_j);
            let hs = (1.0 - s) * dl + s * dr;
            let ht = (1.0 - s) * (front_inner(top_j) - base(0.0, top_j))
                + s * (right(top_j) - base(wo, top_j));
            base(u, j) + hs + t * (dt - ht)
        }
    }
}

/// Up to four bones per particle and their weights. Each particle starts from the bones near
/// it, by distance (the band under the obi from the pelvis and spine only, the sleeves from
/// their arm), then every particle but the band's takes the mean of its neighbors' weights a
/// few times over, so the weights change smoothly over the cloth and the skinned shape does
/// not tear where one set of bones hands over to another.
#[allow(clippy::too_many_arguments)]
fn skin_bones(
    sk: &Skeleton,
    dress: &[Xf],
    rest: &[Vec3],
    kind: &[PanelKind],
    side: &[i8],
    out_c: &[f32],
    band: &[bool],
    lo: f32,
    band_top: f32,
    shoulder_y: f32,
    links: &[(u32, u32)],
) -> (Vec<[u16; 4]>, Vec<[f32; 4]>) {
    let b = &sk.b;
    let mut segs = vec![
        (b.pelvis, b.spine),
        (b.spine, b.spine_upper),
        (b.spine_upper, b.chest),
        (b.chest, b.neck),
        (b.neck, b.head),
    ];
    for s in 0..2 {
        segs.extend([
            (b.clavicle[s], b.upperarm[s]),
            (b.upperarm[s], b.forearm[s]),
            (b.forearm[s], b.hand[s]),
            (b.thigh[s], b.shin[s]),
            (b.shin[s], b.foot[s]),
        ]);
    }
    let ns = segs.len();
    let arm = |k: usize, s: usize| k == 5 + 5 * s || k == 6 + 5 * s || k == 7 + 5 * s;
    let mut w = vec![0.0f32; rest.len() * ns];
    for (q, &p) in rest.iter().enumerate() {
        let s = if side[q] >= 0 { 0 } else { 1 };
        let row = &mut w[q * ns..(q + 1) * ns];
        for (k, &(bone, next)) in segs.iter().enumerate() {
            // The sleeves ride their arm; the band under the obi the pelvis and spine; above
            // it the trunk and collarbones; below it the hips and legs.
            // The sleeves ride their arm, and near the armhole the trunk too, so the sleeve hands
            // over from the robe's body (which rides the trunk) to the arm without a seam in the
            // skinning.
            let usable = if kind[q] == PanelKind::Sleeve {
                arm(k, s) || k < 5
            } else if band[q] {
                k < 2
            } else if p.y > band_top {
                // Above the obi the trunk and collarbones, and outboard of the shoulder joint the
                // upper arm too, so the shoulder seam stays on the arm as it hangs.
                let over = kind[q] != PanelKind::Collar && p.y > shoulder_y - 0.04;
                k <= 5 || k == 10 || (k == 6 + 5 * s && over)
            } else {
                // The skirt: the hips, the thighs and the shins, which the skirt's joints stand
                // for below (`skirt_joints`).
                k < 2 || k == 8 || k == 9 || k == 13 || k == 14
            };
            if !usable {
                continue;
            }
            let (a, c) = (dress[bone].p, dress[next].p);
            let ab = c - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let d = p.distance(a + ab * t);
            row[k] = 1.0 / (d * d + 1e-4).powi(2);
            // Outboard of the shoulder joint the upper arm takes the robe's body over, eased in
            // across 6 cm so the skin has no seam there.
            if kind[q] != PanelKind::Sleeve && k == 6 + 5 * s {
                let xs = dress[b.upperarm[s]].p.x.abs();
                row[k] *= 0.3 * crate::bed::smoothstep(xs - 0.06, xs, p.x.abs());
            }
            // The trunk holds the sleeve only by the armhole.
            if kind[q] == PanelKind::Sleeve && k < 5 {
                row[k] *= 1.0 - crate::bed::smoothstep(0.0, 0.12, out_c[q]);
            }
            // Just under the obi the skirt rides the hips with the band; the thighs take over
            // lower down, so sitting does not drag the cloth under the band apart.
            if kind[q] != PanelKind::Sleeve && !band[q] && p.y < band_top && (k == 8 || k == 13) {
                row[k] *= crate::bed::smoothstep(0.0, 0.3, lo - p.y);
            }
        }
        let total: f32 = row.iter().sum();
        row.iter_mut().for_each(|x| *x /= total.max(1e-12));
    }
    let mut adj = vec![Vec::new(); rest.len()];
    for &(a, c) in links {
        adj[a as usize].push(c);
        adj[c as usize].push(a);
    }
    for _ in 0..10 {
        let prev = w.clone();
        for q in 0..rest.len() {
            if band[q] {
                continue;
            }
            // Neighbors on the same side of the band and of the armhole only, so no bone
            // reaches a part of the cloth it was kept from.
            let near: Vec<usize> = adj[q]
                .iter()
                .map(|&o| o as usize)
                // A sleeve takes its armhole's too.
                .filter(|&o| {
                    band[o]
                        || ((kind[o] == PanelKind::Sleeve) == (kind[q] == PanelKind::Sleeve)
                            || kind[q] == PanelKind::Sleeve)
                            && (rest[o].y > band_top) == (rest[q].y > band_top)
                })
                .collect();
            if near.is_empty() {
                continue;
            }
            let n = near.len() as f32;
            for k in 0..ns {
                let mean = near.iter().map(|&o| prev[o * ns + k]).sum::<f32>() / n;
                w[q * ns + k] = 0.5 * prev[q * ns + k] + 0.5 * mean;
            }
        }
    }
    let mut out_b = Vec::with_capacity(rest.len());
    let mut out_w = Vec::with_capacity(rest.len());
    // Below the band the legs' weights go to the skirt's joints, each leg's to the mean of both.
    let (hip_joint, knee_joint) = (sk.joints(), sk.joints() + 1);
    for q in 0..rest.len() {
        let skirt = kind[q] != PanelKind::Sleeve && !band[q] && rest[q].y < band_top;
        let mut ws: Vec<(usize, f32)> = Vec::new();
        for k in 0..ns {
            // A share left on the legs did worse than none: a skin blended between the legs
            // and the skirt's joint still tears in a stride (with 30 % on the legs the skirt's
            // skinned places stretched up to 425 %).
            let bone = match k {
                8 | 13 if skirt => hip_joint,
                9 | 14 if skirt => knee_joint,
                _ => segs[k].0,
            };
            match ws.iter_mut().find(|x| x.0 == bone) {
                Some(x) => x.1 += w[q * ns + k],
                None => ws.push((bone, w[q * ns + k])),
            }
        }
        ws.sort_by(|x, y| y.1.total_cmp(&x.1));
        ws.truncate(4);
        let total: f32 = ws.iter().map(|x| x.1).sum();
        let mut bi = [0u16; 4];
        let mut bw = [0.0f32; 4];
        for (k, (bone, wt)) in ws.iter().enumerate() {
            bi[k] = *bone as u16;
            bw[k] = wt / total;
        }
        out_b.push(bi);
        out_w.push(bw);
    }
    (out_b, out_w)
}

// ---------------------------------------------------------------------------------------------
// The kit: obi, zori and tabi
// ---------------------------------------------------------------------------------------------

/// A mesh skinned to the body's joints: positions and normals in the model space of the pose it
/// is bound in, and up to four joints (skeleton slots) per vertex.
#[derive(Clone, Debug, Default)]
pub struct SkinnedPart {
    pub pos: Vec<Vec3>,
    pub nrm: Vec<Vec3>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
}

impl SkinnedPart {
    fn quad(&mut self, a: u32, b: u32, c: u32, e: u32) {
        self.idx.extend([a, b, c, a, c, e]);
    }

    /// Smooth normals from the triangles.
    pub fn normals(&mut self) {
        let mut n = vec![Vec3::ZERO; self.pos.len()];
        for t in self.idx.chunks(3) {
            let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
            let f = (self.pos[b] - self.pos[a]).cross(self.pos[c] - self.pos[a]);
            n[a] += f;
            n[b] += f;
            n[c] += f;
        }
        self.nrm = n.into_iter().map(|v| v.normalize_or(Vec3::Y)).collect();
    }
}

/// The obi: a stiff band round the robe at the obi's height (a man's kaku-obi, about 9 cm
/// wide), with its knot (kai-no-kuchi) at the back, skinned to the pelvis and spine. Bound in
/// the dress pose.
pub fn obi(g: &Garment, sk: &Skeleton) -> SkinnedPart {
    let (lo, hi) = g.spec.obi;
    let mut part = SkinnedPart::default();
    let b = &sk.b;
    let seg = 72;
    let rings = 5;
    // The robe's outermost reach at each angle and height, plus the obi's thickness.
    let reach = |th: f32, y: f32| -> f32 {
        let dir = Vec2::new(th.sin(), -th.cos());
        let mut r = 0.0f32;
        for (q, p) in g.rest.iter().enumerate() {
            if (p.y - y).abs() > 0.03 || g.skin[q] < 0.99 {
                continue;
            }
            let rel = Vec2::new(p.x, p.z);
            if rel.normalize_or(Vec2::Y).dot(dir) > 0.985 {
                r = r.max(rel.dot(dir));
            }
        }
        r
    };
    let mut radius = vec![vec![0.0f32; seg]; rings];
    for (k, row) in radius.iter_mut().enumerate() {
        let y = lo + (hi - lo) * k as f32 / (rings - 1) as f32;
        for (s, r) in row.iter_mut().enumerate() {
            let th = s as f32 / seg as f32 * std::f32::consts::TAU;
            *r = reach(th, y) + 0.014;
        }
    }
    // Fill angles the robe's rows missed from their neighbors, and smooth round.
    for row in radius.iter_mut() {
        let max = row.iter().cloned().fold(0.0, f32::max);
        for r in row.iter_mut() {
            if *r < 0.05 {
                *r = max;
            }
        }
        let copy = row.clone();
        for s in 0..seg {
            row[s] = (copy[(s + seg - 1) % seg] + 2.0 * copy[s] + copy[(s + 1) % seg]) * 0.25;
        }
    }
    let bind = |p: Vec3| -> ([u16; 4], [f32; 4]) {
        let t = ((p.y - lo) / (hi - lo)).clamp(0.0, 1.0);
        (
            [b.pelvis as u16, b.spine as u16, 0, 0],
            [1.0 - 0.4 * t, 0.4 * t, 0.0, 0.0],
        )
    };
    let thick = 0.008;
    // Outer and inner skins, then caps top and bottom.
    for layer in 0..2 {
        let start = part.pos.len() as u32;
        for (k, row) in radius.iter().enumerate() {
            let y = lo + (hi - lo) * k as f32 / (rings - 1) as f32;
            for (s, r) in row.iter().enumerate() {
                let th = s as f32 / seg as f32 * std::f32::consts::TAU;
                let r = r - thick * layer as f32;
                let p = Vec3::new(th.sin() * r, y, -th.cos() * r);
                let (j, w) = bind(p);
                part.pos.push(p);
                part.joints.push(j);
                part.weights.push(w);
            }
        }
        for k in 0..rings - 1 {
            for s in 0..seg {
                let a = start + (k * seg + s) as u32;
                let c = start + (k * seg + (s + 1) % seg) as u32;
                let (a2, c2) = (a + seg as u32, c + seg as u32);
                if layer == 0 {
                    part.quad(a, a2, c2, c);
                } else {
                    part.quad(a, c, c2, a2);
                }
            }
        }
    }
    let ring = (rings * seg) as u32;
    for (k, flip) in [(0usize, true), (rings - 1, false)] {
        for s in 0..seg {
            let o = (k * seg + s) as u32;
            let o2 = (k * seg + (s + 1) % seg) as u32;
            if flip {
                part.quad(o, o2, o2 + ring, o + ring);
            } else {
                part.quad(o, o + ring, o2 + ring, o2);
            }
        }
    }
    // The knot at the back: a flat box over the band, and the hanging end beside it.
    let back = Vec3::new(0.0, (lo + hi) * 0.5, -radius[rings / 2][0]);
    let boxes = [
        (
            back + Vec3::new(0.0, 0.0, -0.018),
            Vec3::new(0.085, 0.045, 0.02),
        ),
        (
            back + Vec3::new(0.065, -0.06, -0.012),
            Vec3::new(0.035, 0.06, 0.008),
        ),
    ];
    for (c, e) in boxes {
        let base = part.pos.len() as u32;
        for k in 0..8 {
            let s = Vec3::new(
                if k & 1 == 0 { -1.0 } else { 1.0 },
                if k & 2 == 0 { -1.0 } else { 1.0 },
                if k & 4 == 0 { -1.0 } else { 1.0 },
            );
            let p = c + s * e;
            let (j, w) = bind(p.with_y(p.y.clamp(lo, hi)));
            part.pos.push(p);
            part.joints.push(j);
            part.weights.push(w);
        }
        for f in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            part.quad(base + f[0], base + f[1], base + f[2], base + f[3]);
        }
    }
    part.normals();
    part
}

/// A zori under each foot: an oval sole of pressed straw on a thin rubber base, with dark velvet
/// thongs (hanao) from between the first toes to either side of the foot. Bound in the rest
/// pose: the heel rides the foot, the front the toes, so the sole stays under the ball as the
/// heel lifts. Returns the sole and the thongs.
pub fn zori(sk: &Skeleton) -> (SkinnedPart, SkinnedPart) {
    let mut sole = SkinnedPart::default();
    let mut straps = SkinnedPart::default();
    let b = &sk.b;
    for s in 0..2 {
        let ankle = sk.model[b.foot[s]].p;
        let ball = sk.model[b.toes[s]].p;
        let fwd = (ball - ankle).with_y(0.0).normalize_or(Vec3::Z);
        let side = Vec3::Y.cross(fwd);
        let heel = ankle.with_y(0.0) - fwd * 0.085;
        let len = 0.29;
        let bind = |p: Vec3| -> ([u16; 4], [f32; 4]) {
            let along = (p - heel).dot(fwd) / len;
            let toe = crate::bed::smoothstep(0.62, 0.74, along);
            (
                [b.foot[s] as u16, b.toes[s] as u16, 0, 0],
                [1.0 - toe, toe, 0.0, 0.0],
            )
        };
        // The outline: a rounded oval, wider at the ball.
        let n = 28;
        let outline: Vec<Vec3> = (0..n)
            .map(|k| {
                let a = k as f32 / n as f32 * std::f32::consts::TAU;
                let along = 0.5 - 0.5 * a.cos();
                let half =
                    0.043 + 0.012 * (std::f32::consts::PI * along).sin() - 0.008 * (1.0 - along);
                heel + fwd * (along * len) + side * (a.sin().signum() * half * a.sin().abs().sqrt())
            })
            .collect();
        let (top, bottom) = (0.008, -0.010);
        let base = sole.pos.len() as u32;
        let center = heel + fwd * (len * 0.5);
        for (y, flip) in [(top, false), (bottom, true)] {
            let c = sole.pos.len() as u32;
            let p = center.with_y(y);
            let (j, w) = bind(p);
            sole.pos.push(p);
            sole.joints.push(j);
            sole.weights.push(w);
            for o in &outline {
                let p = o.with_y(y);
                let (j, w) = bind(p);
                sole.pos.push(p);
                sole.joints.push(j);
                sole.weights.push(w);
            }
            for k in 0..n as u32 {
                let (a, e) = (c + 1 + k, c + 1 + (k + 1) % n as u32);
                if flip {
                    sole.idx.extend([c, a, e]);
                } else {
                    sole.idx.extend([c, e, a]);
                }
            }
        }
        let ring = n as u32 + 1;
        for k in 0..n as u32 {
            let a = base + 1 + k;
            let e = base + 1 + (k + 1) % n as u32;
            sole.quad(a, e, e + ring, a + ring);
        }
        // The thongs: from the toe post over the instep to either side of the arch.
        // The post sits between the first two toes, toward the body's midline.
        let post = heel + fwd * (len * 0.8) + side * (0.012 * if s == 0 { -1.0 } else { 1.0 });
        for sgn in [-1.0f32, 1.0] {
            let end = heel + fwd * (len * 0.38) + side * (sgn * 0.05);
            let k0 = straps.pos.len() as u32;
            let steps = 8;
            for k in 0..=steps {
                let t = k as f32 / steps as f32;
                let arch = (std::f32::consts::PI * t).sin();
                let c = post.lerp(end, t) + Vec3::Y * (0.012 + 0.035 * arch);
                let dir = (end - post).normalize();
                let across = dir.cross(Vec3::Y).normalize_or(Vec3::X);
                for r in 0..4 {
                    let a = r as f32 * std::f32::consts::FRAC_PI_2;
                    let off = (across * a.cos() + Vec3::Y * a.sin()) * 0.006;
                    let (j, w) = bind(c);
                    straps.pos.push(c + off);
                    straps.joints.push(j);
                    straps.weights.push(w);
                }
            }
            for k in 0..steps as u32 {
                for r in 0..4u32 {
                    let a = k0 + k * 4 + r;
                    let e = k0 + k * 4 + (r + 1) % 4;
                    straps.quad(a, e, e + 4, a + 4);
                }
            }
        }
    }
    sole.normals();
    straps.normals();
    (sole, straps)
}

/// The body's skin under the robe, which the robe would only clip against: the triangles of
/// `body.glb`'s skin whose corners all ride the trunk, the upper arms, the thighs or the
/// kneecaps, below the collar's V (the kneecaps showed through the skirt in a stride). Returns
/// the glTF mesh and primitive and the skin's index list with those triangles left out. Under a robe that hugs spheres along the bones,
/// a chest or thigh that bulges past them shows through; hiding what the robe covers is what
/// games do with clothes. `below_knee` is how far under the knee joint the hidden kneecap
/// reaches (3 cm for the walker; the seated guest's skirt lies over more of the shin), and
/// `past_elbow` how far down the forearm from the elbow the hidden skin reaches (none for the
/// walker; the seated guest's bent elbows push the forearm's top through the sleeve).
pub fn hidden_body(
    sk: &Skeleton,
    path: &std::path::Path,
    below_knee: f32,
    past_elbow: f32,
) -> Result<(usize, usize, Vec<u32>, usize), String> {
    let doc = gltf::Gltf::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let buffers = gltf::import_buffers(&doc.document, path.parent(), doc.blob.clone())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let skin = doc.skins().next().ok_or("no skin")?;
    let b = &sk.b;
    // Each joint's region: its own or its nearest named ancestor's.
    let covered_bones = [
        b.pelvis,
        b.spine,
        b.spine_upper,
        b.chest,
        b.clavicle[0],
        b.clavicle[1],
        b.upperarm[0],
        b.upperarm[1],
        b.thigh[0],
        b.thigh[1],
    ];
    let named = [
        b.root,
        b.pelvis,
        b.spine,
        b.spine_upper,
        b.chest,
        b.neck,
        b.head,
        b.clavicle[0],
        b.clavicle[1],
        b.upperarm[0],
        b.upperarm[1],
        b.forearm[0],
        b.forearm[1],
        b.hand[0],
        b.hand[1],
        b.thigh[0],
        b.thigh[1],
        b.shin[0],
        b.shin[1],
        b.foot[0],
        b.foot[1],
        b.toes[0],
        b.toes[1],
    ];
    let region = |mut j: usize| loop {
        if named.contains(&j) {
            return Some(j);
        }
        j = sk.parent[j]?;
    };
    let covered: Vec<bool> = skin
        .joints()
        .map(|j| {
            sk.names
                .iter()
                .position(|n| Some(n.as_str()) == j.name())
                .and_then(region)
                .is_some_and(|r| covered_bones.contains(&r))
        })
        .collect();
    // The shins' joints: the kneecap rides them, and the robe covers it too.
    let shin: Vec<bool> = skin
        .joints()
        .map(|j| {
            sk.names
                .iter()
                .position(|n| Some(n.as_str()) == j.name())
                .and_then(region)
                .is_some_and(|r| r == b.shin[0] || r == b.shin[1])
        })
        .collect();
    let node = doc
        .nodes()
        .find(|n| n.name() == Some("body"))
        .ok_or("no body node")?;
    let mesh = node.mesh().ok_or("the body node has no mesh")?;
    let prim = mesh
        .primitives()
        .find(|p| p.material().name() == Some("skin"))
        .ok_or("no skin primitive")?;
    let read = prim.reader(|b| buffers.get(b.index()).map(|d| &d[..]));
    let pos: Vec<Vec3> = read
        .read_positions()
        .ok_or("no positions")?
        .map(Vec3::from)
        .collect();
    let joints: Vec<[u16; 4]> = read.read_joints(0).ok_or("no joints")?.into_u16().collect();
    let weights: Vec<[f32; 4]> = read
        .read_weights(0)
        .ok_or("no weights")?
        .into_f32()
        .collect();
    let idx: Vec<u32> = read
        .read_indices()
        .ok_or("no indices")?
        .into_u32()
        .collect();
    let arm = [b.upperarm[0], b.upperarm[1]];
    let fore = [b.forearm[0], b.forearm[1]];
    let knee = sk.model[b.shin[0]].p.y.max(sk.model[b.shin[1]].p.y);
    let neck = sk.model[b.neck].p;
    let hide: Vec<bool> = (0..pos.len())
        .map(|v| {
            let p = pos[v];
            let at = |m: &[bool], k: usize| m.get(joints[v][k] as usize).copied().unwrap_or(false);
            // The top of the forearm, within `past_elbow` of the elbow, rides in the sleeve.
            // At the crease the weight splits evenly with the upper arm, so a third will do.
            let by_elbow = past_elbow > 0.0
                && joints[v].iter().zip(weights[v]).any(|(&j, w)| {
                    w > 0.3
                        && skin
                            .joints()
                            .nth(j as usize)
                            .and_then(|n| {
                                sk.names.iter().position(|m| Some(m.as_str()) == n.name())
                            })
                            .and_then(region)
                            .and_then(|r| fore.iter().position(|&f| f == r))
                            .is_some_and(|s| p.distance(sk.model[fore[s]].p) < past_elbow)
                });
            if by_elbow {
                return true;
            }
            // Nearly all its weight under the robe.
            let under: f32 = (0..4)
                .filter(|&k| at(&covered, k) || (at(&shin, k) && p.y > knee - below_knee))
                .map(|k| weights[v][k])
                .sum();
            if under < 0.9 {
                return false;
            }
            let on_arm = joints[v].iter().zip(weights[v]).any(|(&j, w)| {
                w > 0.5
                    && skin
                        .joints()
                        .nth(j as usize)
                        .and_then(|n| sk.names.iter().position(|m| Some(m.as_str()) == n.name()))
                        .and_then(region)
                        .is_some_and(|r| arm.contains(&r))
            });
            // The collar's V shows the throat and the top of the chest in front; behind, the
            // collar stands off the nape.
            // The shoulders are covered up to the collar's top.
            // In front the V narrows down the chest, so the skin beside it, which the robe's edge
            // lies on and the chest's bulge pushed through, is left out too.
            let collar = if p.x.abs() > 0.09 {
                neck.y + 0.05
            } else if p.z > neck.z {
                neck.y - 0.17 + 1.5 * p.x.abs()
            } else {
                neck.y - 0.08
            };
            on_arm || (p.y > knee - below_knee && p.y < collar)
        })
        .collect();
    let kept: Vec<u32> = idx
        .chunks(3)
        .filter(|t| !t.iter().all(|&v| hide[v as usize]))
        .flatten()
        .copied()
        .collect();
    let hidden = (idx.len() - kept.len()) / 3;
    Ok((mesh.index(), prim.index(), kept, hidden))
}

/// White tabi: the body's own feet from `body.glb` (every skin vertex that rides the foot or
/// the toes, or the shin up to 6 cm over the ankle), stood off 2.5 mm along their normals, so
/// the sock follows the foot exactly as the skin does. Bound in the rest pose.
pub fn tabi(sk: &Skeleton, path: &std::path::Path) -> Result<SkinnedPart, String> {
    let doc = gltf::Gltf::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let buffers = gltf::import_buffers(&doc.document, path.parent(), doc.blob.clone())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let skin = doc.skins().next().ok_or("no skin")?;
    let slot: Vec<Option<usize>> = skin
        .joints()
        .map(|j| sk.names.iter().position(|n| Some(n.as_str()) == j.name()))
        .collect();
    let node = doc
        .nodes()
        .find(|n| n.name() == Some("body"))
        .ok_or("no body node")?;
    let mesh = node.mesh().ok_or("the body node has no mesh")?;
    let prim = mesh
        .primitives()
        .find(|p| p.material().name() == Some("skin"))
        .ok_or("no skin primitive")?;
    let read = prim.reader(|b| buffers.get(b.index()).map(|d| &d[..]));
    let pos: Vec<Vec3> = read
        .read_positions()
        .ok_or("no positions")?
        .map(Vec3::from)
        .collect();
    let nrm: Vec<Vec3> = read
        .read_normals()
        .ok_or("no normals")?
        .map(Vec3::from)
        .collect();
    let joints: Vec<[u16; 4]> = read.read_joints(0).ok_or("no joints")?.into_u16().collect();
    let weights: Vec<[f32; 4]> = read
        .read_weights(0)
        .ok_or("no weights")?
        .into_f32()
        .collect();
    let idx: Vec<u32> = read
        .read_indices()
        .ok_or("no indices")?
        .into_u32()
        .collect();
    let b = &sk.b;
    let feet = [b.foot[0], b.foot[1], b.toes[0], b.toes[1]];
    let shins = [b.shin[0], b.shin[1]];
    let top = sk.model[b.foot[0]].p.y.max(sk.model[b.foot[1]].p.y) + 0.06;
    let mut keep = vec![u32::MAX; pos.len()];
    let mut part = SkinnedPart::default();
    for v in 0..pos.len() {
        let (k, _) = weights[v]
            .iter()
            .enumerate()
            .fold((0, -1.0), |m, (k, &w)| if w > m.1 { (k, w) } else { m });
        let Some(s) = slot[joints[v][k] as usize] else {
            continue;
        };
        if !(feet.contains(&s) || (shins.contains(&s) && pos[v].y < top)) || pos[v].y > top {
            continue;
        }
        keep[v] = part.pos.len() as u32;
        part.pos.push(pos[v] + nrm[v] * 0.0025);
        part.nrm.push(nrm[v]);
        let mut j = [0u16; 4];
        for (o, &i) in j.iter_mut().zip(&joints[v]) {
            *o = slot[i as usize].unwrap_or(b.root) as u16;
        }
        part.joints.push(j);
        part.weights.push(weights[v]);
    }
    for t in idx.chunks(3) {
        let m = [
            keep[t[0] as usize],
            keep[t[1] as usize],
            keep[t[2] as usize],
        ];
        if m.iter().all(|&i| i != u32::MAX) {
            part.idx.extend(m);
        }
    }
    if part.idx.is_empty() {
        return Err("no foot vertices".into());
    }
    Ok(part)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn skeleton() -> Skeleton {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(body::BODY_GLB);
        Skeleton::load(&path).expect("body.glb")
    }

    /// Writes a mesh and spheres for a look at the drape: `cargo test --release kimono::tests::
    /// dump -- --ignored`, then `.scratch/cloth/phase2/tools/look.py`.
    pub fn dump(name: &str, pos: &[Vec3], tris: &[[u32; 3]], spheres: &[body::BodySphere]) {
        use std::fmt::Write as _;
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".scratch/cloth/phase2b/dump");
        std::fs::create_dir_all(&dir).unwrap();
        let mut o = String::new();
        for p in pos {
            writeln!(o, "v {} {} {}", p.x, p.y, p.z).unwrap();
        }
        for t in tris {
            writeln!(o, "f {} {} {}", t[0] + 1, t[1] + 1, t[2] + 1).unwrap();
        }
        std::fs::write(dir.join(format!("{name}.obj")), o).unwrap();
        let mut o = String::new();
        for s in spheres {
            writeln!(
                o,
                "{} {} {} {}",
                s.center.x, s.center.y, s.center.z, s.radius
            )
            .unwrap();
        }
        std::fs::write(dir.join(format!("{name}.spheres")), o).unwrap();
    }

    #[test]
    fn faces_point_out() {
        let sk = skeleton();
        let g = build(&KimonoSpec::walker(), &sk);
        let r = |v: u32| g.rest[g.particle[v as usize] as usize];
        for (k, p) in g.panels.iter().enumerate() {
            let (mut out, mut n) = (0.0f32, 0);
            for t in g.tris.iter().filter(|t| p.verts().contains(&t[0])) {
                let (a, b, c) = (r(t[0]), r(t[1]), r(t[2]));
                let f = (b - a).cross(c - a).normalize_or_zero();
                let m = (a + b + c) / 3.0;
                out += f.dot(outward(&g.dress, &sk, p, m));
                n += 1;
            }
            println!(
                "panel {k} {:?} {}: mean outward {:.2}",
                p.kind,
                p.side,
                out / n as f32
            );
            assert!(out / n as f32 > 0.3, "panel {k} faces in");
        }
    }

    /// The drape's edge lengths against the flat pattern's. The solver rests each edge at its
    /// drape length, so no free edge may be squashed much below its pattern length (`relax`
    /// opens the sleeves' bias out), or the cloth would read as stretched as soon as it hung
    /// straight. Edges the drape stretched (round the hips under the obi) only rest longer.
    #[test]
    fn drape_keeps_the_pattern() {
        let g = build(&KimonoSpec::walker(), &skeleton());
        let mut by_panel: std::collections::BTreeMap<String, (f32, f32)> = Default::default();
        let (mut lo, mut hi) = (f32::MAX, 0.0f32);
        for t in &g.tris {
            for e in 0..3 {
                let (u, v) = (t[e] as usize, t[(e + 1) % 3] as usize);
                let (pu, pv) = (g.particle[u] as usize, g.particle[v] as usize);
                let r = g.rest[pu].distance(g.rest[pv]) / g.flat[u].distance(g.flat[v]);
                let k = format!("{:?}", g.panels[g.vpanel[u] as usize].kind);
                let w = by_panel.entry(k).or_insert((f32::MAX, 0.0));
                *w = (w.0.min(r), w.1.max(r));
                if g.maxd[pu] > 0.0 && g.maxd[pv] > 0.0 {
                    (lo, hi) = (lo.min(r), hi.max(r));
                }
            }
        }
        println!("drape length / pattern length, all edges by panel: {by_panel:.2?}");
        println!("free edges: {lo:.3} to {hi:.3}");
        assert!(
            lo > 0.85,
            "free edges {lo} to {hi} of their pattern lengths"
        );
    }

    #[test]
    #[ignore]
    fn dump_drape() {
        let sk = skeleton();
        let g = build(&KimonoSpec::walker(), &sk);
        let tris: Vec<[u32; 3]> = g
            .tris
            .iter()
            .map(|t| t.map(|v| g.particle[v as usize]))
            .collect();
        dump("drape", &g.rest, &tris, &pose_spheres(&sk, &g.dress));
    }

    #[test]
    fn panels_cover_their_area() {
        let g = build(&KimonoSpec::walker(), &skeleton());
        for p in &g.panels {
            let area: f32 = g
                .tris
                .iter()
                .filter(|t| p.verts().contains(&t[0]))
                .map(|t| {
                    let (a, b, c) = (
                        g.flat[t[0] as usize],
                        g.flat[t[1] as usize],
                        g.flat[t[2] as usize],
                    );
                    0.5 * (b - a).perp_dot(c - a).abs()
                })
                .sum();
            let want = p.size.x * p.size.y;
            assert!(
                (area - want).abs() < 1e-4 * want.max(1.0),
                "{:?} {}: area {area} not {want}",
                p.kind,
                p.side
            );
        }
        let flat: f32 = g.panels.iter().map(|p| p.size.x * p.size.y).sum();
        println!(
            "{} panels, {:.3} m2 of cloth, {} render vertices, {} particles, {} triangles",
            g.panels.len(),
            flat,
            g.flat.len(),
            g.particles(),
            g.tris.len()
        );
        // A man's kimono is cut from one bolt (tanmono) of about 37 cm by 12 m, 4.4 m2, much
        // of it seam allowance and turnings; the cut panels without them come to less.
        assert!((2.5..4.4).contains(&flat), "{flat} m2");
    }

    #[test]
    fn seams_match() {
        let sk = skeleton();
        let g = build(&KimonoSpec::walker(), &sk);
        let mut gap = 0.0f32;
        for s in &g.seams {
            assert_eq!(s.a.len(), s.b.len(), "{}", s.what);
            let len = |v: &[u32]| -> f32 {
                v.windows(2)
                    .map(|w| g.flat[w[0] as usize].distance(g.flat[w[1] as usize]))
                    .sum()
            };
            if s.what != "collar" {
                assert!(
                    (len(&s.a) - len(&s.b)).abs() < 1e-4,
                    "{}: {} against {}",
                    s.what,
                    len(&s.a),
                    len(&s.b)
                );
            }
            for (&a, &b) in s.a.iter().zip(&s.b) {
                assert_eq!(g.particle[a as usize], g.particle[b as usize], "{}", s.what);
                // Before welding, the drape put both sides of every stitch in one place.
                let d = g.drape[a as usize].distance(g.drape[b as usize]);
                assert!(d < 0.002, "{}: the two sides are {d} m apart", s.what);
                gap = gap.max(d);
            }
        }
        println!(
            "{} seams; widest gap before welding {gap:.5} m",
            g.seams.len()
        );
        // Stitched vertices are one particle, and the welded drape is free of the body.
        let spheres = pose_spheres(&sk, &g.dress);
        let mut worst = 0.0f32;
        for p in &g.rest {
            for s in &spheres {
                worst = worst.max(s.radius - p.distance(s.center));
            }
        }
        println!("drape: deepest into a sphere {worst:.4} m");
        assert!(worst < 0.002, "the drape is {worst} m inside the body");
    }

    #[test]
    fn atlas_rectangles_are_disjoint() {
        let g = build(&KimonoSpec::walker(), &skeleton());
        let rects: Vec<[u32; 4]> = g.panels.iter().map(|p| p.rect).collect();
        for (k, a) in rects.iter().enumerate() {
            assert!(a[0] + a[2] + GUTTER <= g.atlas.x && a[1] + a[3] + GUTTER <= g.atlas.y);
            for b in &rects[k + 1..] {
                let apart = a[0] + a[2] + GUTTER <= b[0]
                    || b[0] + b[2] + GUTTER <= a[0]
                    || a[1] + a[3] + GUTTER <= b[1]
                    || b[1] + b[3] + GUTTER <= a[1];
                assert!(apart, "{a:?} and {b:?} overlap");
            }
        }
        // Every vertex's UV lies in its own panel's rectangle, and a texel is 4 mm or less.
        for (v, uv) in g.uv.iter().enumerate() {
            let p = &g.panels[g.vpanel[v] as usize];
            let t = *uv * g.atlas.as_vec2();
            let [x, y, w, h] = p.rect;
            assert!(t.x >= x as f32 - 1e-3 && t.x <= (x + w) as f32 + 1e-3);
            assert!(t.y >= y as f32 - 1e-3 && t.y <= (y + h) as f32 + 1e-3);
        }
        for p in &g.panels {
            assert!(p.size.x / p.rect[2] as f32 <= TEXEL + 1e-6);
            assert!(p.size.y / p.rect[3] as f32 <= TEXEL + 1e-6);
        }
        // A texel maps back to a vertex of its own panel.
        let p = &g.panels[0];
        let (k, i, j) = g
            .texel_vertex(UVec2::new(p.rect[0] + p.rect[2] - 1, p.rect[1]))
            .expect("texel on a panel");
        assert_eq!((k, i, j), (0, p.nu - 1, 0));
        assert!(g.texel_vertex(UVec2::new(0, 0)).is_none());
        println!("atlas {} x {} texels", g.atlas.x, g.atlas.y);
    }

    #[test]
    fn the_kimono_fits_the_body() {
        let sk = skeleton();
        let g = build(&KimonoSpec::walker(), &sk);
        let lo = g.rest.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        let hem: Vec<f32> = g
            .panels
            .iter()
            .filter(|p| p.kind == PanelKind::Back)
            .map(|p| g.rest[g.particle[p.vert(0, 0) as usize] as usize].y)
            .collect();
        println!("hem at {hem:?}, lowest particle {lo:.3}");
        assert!(hem.iter().all(|h| (0.04..0.1).contains(h)));
        // The cuff reaches to within a few centimeters of the wrist, arms out.
        let wrist = g.dress[sk.b.hand[0]].p.x;
        let cuff = g.rest.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        println!("cuff at x {cuff:.3}, wrist at {wrist:.3}");
        assert!((wrist - cuff).abs() < 0.08, "cuff {cuff} wrist {wrist}");
        // Blend weights: the obi's band is pinned, the hem and sleeves free.
        let pinned = g.skin.iter().filter(|&&s| s >= 1.0).count();
        let free = g.skin.iter().filter(|&&s| s <= 0.0).count();
        println!("{pinned} pinned, {free} free of {}", g.particles());
        assert!(pinned > 100 && free > g.particles() / 3);
        for w in &g.weights {
            assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        }
    }
}
