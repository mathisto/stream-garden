//! The koi's bodies: a lofted body with fins, eyes and barbels, a pattern texture painted per
//! fish, and the skin shader (`assets/shaders/koi.wesl`) that adds scales, a wet sheen and
//! translucent fins.
//!
//! Dimensions come from `.scratch/koi-research/look.md` (its table is for a 29.5 cm standard
//! length; the rig's is 0.31 m, so every figure there is scaled by `CM`). Anything the research
//! marks as an estimate is an estimate here too; where we departed from it, a comment says why.
//!
//! The fish is one skinned mesh and one material. Part ids ride in the second UV set so the
//! shader can tell body, fins, eyes and barbels apart:
//! * body: `uv` = (u along the body from nose 0 to caudal base 1, v around it from the belly's
//!   midline 0 through the back at 0.5 and back to 1), `uv_b` = (0, perimeter in meters);
//! * fins: `uv` = (a across the rays, r from base to tip), `uv_b` = (kind, 0);
//! * eyes: `uv` = (angle from the gaze axis over a right angle, turn around it), `uv_b` = (6, 0).

use std::f32::consts::{PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{
        Indices, PrimitiveTopology, VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
};
use rayon::prelude::*;

use crate::bed::smoothstep;
use crate::koi_rig::{KOI_LENGTH, KoiJoints, KoiVariety, SNOUT_X, inverse_bindposes, skin_weights};

/// The varieties, indexed by `KoiVariety::pattern` (wrapping). The pond's mix is three kohaku
/// (each with its own layout from its seed), a sanke, a showa, a yamabuki and a chagoi.
const PATTERNS: [Pattern; 7] = [
    Pattern::Kohaku,
    Pattern::Yamabuki,
    Pattern::Sanke,
    Pattern::Kohaku,
    Pattern::Showa,
    Pattern::Kohaku,
    Pattern::Chagoi,
];

/// Length of the caudal fin beyond the body, meters: the rig puts the lobe tips at
/// `SNOUT_X - KOI_LENGTH`, and the research gives 4.5 cm on a 34 cm fish, but its caudal looked small on the rig's 36 cm,
/// and show koi carry a fuller tail, so we lengthen it to 6 cm.
const TAIL_LEN: f32 = 0.06;
/// Standard length (snout to caudal base), meters.
const SL: f32 = KOI_LENGTH - TAIL_LEN;
/// Meters per centimeter of the research's table: its fish has a 29.5 cm standard length.
const CM: f32 = SL / 29.5;
/// Scales along the lateral line (research: 33 to 39 counted, 35 chosen).
const SCALES_ALONG: f32 = 35.0;
/// One scale's pitch along the body, meters.
const SCALE_D: f32 = SL / SCALES_ALONG;

/// Pattern texture size: u along the body, v around it. 0.3 mm by 0.5 mm per texel at the
/// widest ring, finer than a pixel at half a meter.
const TEX_W: usize = 1024;
const TEX_H: usize = 512;
/// Fin texture: eight tiles of this size side by side (five used).
const FIN_TILE: usize = 64;

// Part ids, as `uv_b.x`; the shader has the same numbers.
const BODY: f32 = 0.0;
const DORSAL: f32 = 1.0;
const CAUDAL: f32 = 2.0;
const PECTORAL: f32 = 3.0;
const PELVIC: f32 = 4.0;
const ANAL: f32 = 5.0;
const EYE: f32 = 6.0;
const BARBEL: f32 = 7.0;

/// Body stations, nose to caudal base: x/SL, depth (cm), width (cm), cross-section exponent,
/// share of the depth above the spine's line (the dorsal's arch, up to 0.63; the belly stays
/// flat). The research table's rows are kept (0.08, 0.20, 0.35, 0.50, 0.65, 0.80, 0.92, 1.00); the rest are interpolation points we added so the
/// head's rounded snout and the shoulder's swell read smoothly. The research gives the
/// exponents at 2.0 to 2.4; we raise the head's to 2.6 (its flat crown) and the share above the
/// line from 0.5 at the ends to 0.63 at the shoulder: an arched back over a flatter belly.
const BODY_TABLE: [[f32; 5]; 15] = [
    [0.000, 0.05, 0.05, 2.0, 0.50],
    [0.006, 1.6, 1.7, 2.0, 0.50],
    [0.020, 2.9, 2.9, 2.2, 0.53],
    [0.045, 4.1, 3.9, 2.4, 0.56],
    [0.080, 4.9, 4.5, 2.6, 0.58],
    [0.140, 6.5, 5.7, 2.6, 0.60],
    [0.200, 7.8, 6.8, 2.5, 0.62],
    [0.280, 9.1, 7.7, 2.4, 0.63],
    [0.350, 9.6, 8.2, 2.4, 0.63],
    [0.500, 9.3, 8.3, 2.2, 0.61],
    [0.650, 7.6, 6.6, 2.0, 0.57],
    [0.800, 4.8, 3.9, 2.0, 0.53],
    [0.920, 3.0, 1.8, 2.0, 0.50],
    [0.970, 3.0, 1.6, 2.0, 0.50],
    [1.000, 3.2, 1.5, 2.0, 0.50],
];

/// Where the rings sit along the body, denser at the head and around the gill cover.
const RING_S: [f32; 36] = [
    0.0, 0.006, 0.014, 0.025, 0.04, 0.06, 0.08, 0.105, 0.13, 0.16, 0.19, 0.208, 0.218, 0.226,
    0.236, 0.26, 0.30, 0.34, 0.38, 0.42, 0.46, 0.50, 0.54, 0.58, 0.62, 0.66, 0.70, 0.74, 0.78,
    0.82, 0.86, 0.90, 0.93, 0.96, 0.98, 1.0,
];
/// Vertices around each ring (plus one repeated for the texture's seam).
const SEGS: usize = 32;

#[derive(Clone, Copy, PartialEq)]
pub enum Pattern {
    Kohaku,
    Sanke,
    Showa,
    Yamabuki,
    Chagoi,
}

/// Shader inputs of the skin: see `assets/shaders/koi.wesl`.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct KoiExt {
    /// x: how dark each scale's rim is (0 to 1), y: how much of the white skin is silvered,
    /// z: scale pitch (m), w: the pond's water level (m), under which daylight is dimmed.
    #[uniform(100)]
    pub skin: Vec4,
    /// The fins' color tiles (`fin_image`).
    #[texture(101)]
    #[sampler(102)]
    pub fin: Option<Handle<Image>>,
}

impl MaterialExtension for KoiExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/koi.wesl".into()
    }

    // The prepass cuts the fins out like the main pass does (`koi_prepass.wesl`), so they write
    // their stipple to the depth and normals and not whole sheets.
    fn prepass_fragment_shader() -> ShaderRef {
        "shaders/koi_prepass.wesl".into()
    }
}

pub type KoiMaterial = ExtendedMaterial<StandardMaterial, KoiExt>;

pub struct KoiLookPlugin;

impl Plugin for KoiLookPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<KoiMaterial>::default())
            .add_systems(PostUpdate, dress_koi);
    }
}

/// Gives each new koi its body: a mesh skinned to its joints, painted for its variety.
#[allow(clippy::too_many_arguments)]
fn dress_koi(
    mut commands: Commands,
    new: Query<(Entity, &KoiVariety, &KoiJoints), Added<KoiJoints>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<KoiMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut poses: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    mut shared: Local<Option<Handle<SkinnedMeshInverseBindposes>>>,
    frame: Option<Res<crate::pond::PondFrame>>,
) {
    // The water level the skin shader dims daylight under; far above anything without a pond.
    let water = frame.map_or(1e4, |f| f.water);
    for (e, variety, joints) in &new {
        let bind = shared
            .get_or_insert_with(|| poses.add(inverse_bindposes()))
            .clone();
        let pattern = PATTERNS[variety.pattern % PATTERNS.len()];
        let gold = pattern == Pattern::Yamabuki;
        let material = materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(images.add(pattern_image(pattern, variety.seed))),
                // Wet skin: a low roughness under a mucus film, reflectance a little above the
                // default 4 % (research 0.25 to 0.35). Yamabuki is a metal, a gold mirror
                // broken up by its scales.
                perceptual_roughness: if gold { 0.3 } else { 0.4 },
                metallic: if gold { 0.85 } else { 0.0 },
                reflectance: 0.3,
                // The mucus: the shader scales it per part (none on fins, full on the eyes).
                clearcoat: 0.4,
                clearcoat_perceptual_roughness: 0.15,
                // Fins glow with the light behind them; the shader sets it per part.
                diffuse_transmission: 0.05,
                thickness: 0.0005,
                // The fins are single sheets.
                double_sided: true,
                cull_mode: None,
                ..default()
            },
            extension: KoiExt {
                skin: Vec4::new(
                    if pattern == Pattern::Chagoi {
                        0.3
                    } else {
                        0.12
                    },
                    if gold { 0.0 } else { 0.3 },
                    SCALE_D,
                    water,
                ),
                fin: Some(images.add(fin_image(pattern, variety.seed))),
            },
        });
        commands.entity(e).insert((
            Mesh3d(meshes.add(koi_mesh(pattern, variety.seed))),
            MeshMaterial3d(material),
            SkinnedMesh {
                inverse_bindposes: bind,
                joints: joints.0.to_vec(),
            },
            // Always under the surface, so nothing of a koi belongs in the mirror; the oblique
            // clip plane still let a shallow koi's image through, as a second fish above it.
            crate::reflect::unreflected(),
        ));
    }
}

// ---------------------------------------------------------------------------------------------
// Anatomy
// ---------------------------------------------------------------------------------------------

/// x in the koi's frame of the point at fraction `s` of the standard length.
fn sx(s: f32) -> f32 {
    SNOUT_X - s * SL
}

/// One column of `BODY_TABLE` at `s`, by cubic Hermite with finite-difference slopes (the
/// Catmull-Rom of a nonuniform table), which keeps the loft smooth through the stations.
fn table_at(s: f32, col: usize) -> f32 {
    let t = &BODY_TABLE;
    let s = s.clamp(0.0, 1.0);
    let i = (0..t.len() - 1)
        .find(|&i| s <= t[i + 1][0])
        .unwrap_or(t.len() - 2);
    let (p0, p1) = (t[i], t[i + 1]);
    let slope = |k: usize| {
        let (a, b) = (k.saturating_sub(1), (k + 1).min(t.len() - 1));
        (t[b][col] - t[a][col]) / (t[b][0] - t[a][0])
    };
    let h = p1[0] - p0[0];
    let x = (s - p0[0]) / h;
    let (m0, m1) = (slope(i) * h, slope(i + 1) * h);
    let (x2, x3) = (x * x, x * x * x);
    (2.0 * x3 - 3.0 * x2 + 1.0) * p0[col]
        + (x3 - 2.0 * x2 + x) * m0
        + (-2.0 * x3 + 3.0 * x2) * p1[col]
        + (x3 - x2) * m1
}

/// Depth, width (meters), exponent and share of the depth above the line at `s`.
fn body_at(s: f32) -> (f32, f32, f32, f32) {
    (
        table_at(s, 1) * CM,
        table_at(s, 2) * CM,
        table_at(s, 3),
        table_at(s, 4),
    )
}

/// The skin at fraction `s` of the length and angle `theta` around it: 0 at the belly's
/// midline, a quarter turn to the +Z flank, half a turn at the back.
fn ring_point(s: f32, theta: f32) -> Vec3 {
    let (d, w, n, top) = body_at(s);
    let (yy, zz) = (-theta.cos(), theta.sin());
    // The belly's exponent is higher: a flatter underside under the arched back.
    let ny = if yy < 0.0 { n + 0.9 } else { n };
    let ext = if yy > 0.0 { d * top } else { d * (1.0 - top) };
    // The gill cover's edge, a low ridge around the head.
    let ridge = 1.0 + 0.035 * (-((s - 0.222) / 0.008).powi(2)).exp();
    Vec3::new(
        sx(s),
        yy.signum() * yy.abs().powf(2.0 / ny) * ext * ridge,
        zz.signum() * zz.abs().powf(2.0 / n) * w * 0.5 * ridge,
    )
}

/// The ring's length around, meters (Ramanujan's ellipse approximation, 6 % up for the
/// squarer section). The shader needs it to keep the scales round all along the body.
fn perimeter(s: f32) -> f32 {
    let (d, w, ..) = body_at(s);
    let (a, b) = (d * 0.5, w * 0.5);
    1.06 * PI * (3.0 * (a + b) - ((3.0 * a + b) * (a + 3.0 * b)).sqrt())
}

/// Vertex lists of the one mesh.
#[derive(Default)]
struct Parts {
    pos: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    uv_b: Vec<[f32; 2]>,
    idx: Vec<u32>,
}

impl Parts {
    fn vertex(&mut self, p: Vec3, uv: [f32; 2], kind: f32, aux: f32) -> u32 {
        self.pos.push(p.to_array());
        self.uv.push(uv);
        self.uv_b.push([kind, aux]);
        (self.pos.len() - 1) as u32
    }

    /// A sheet of `cols` by `rows` quads over the unit square: `f(a, r)` is its position.
    /// Fins are drawn from both sides, so its winding does not matter.
    fn sheet(&mut self, kind: f32, cols: usize, rows: usize, f: impl Fn(f32, f32) -> Vec3) {
        let first = self.pos.len() as u32;
        for j in 0..=rows {
            for i in 0..=cols {
                let (a, r) = (i as f32 / cols as f32, j as f32 / rows as f32);
                self.vertex(f(a, r), [a, r], kind, 0.0);
            }
        }
        let w = cols as u32 + 1;
        for j in 0..rows as u32 {
            for i in 0..cols as u32 {
                let a = first + j * w + i;
                self.idx
                    .extend_from_slice(&[a, a + 1, a + w, a + 1, a + w + 1, a + w]);
            }
        }
    }

    /// A tube along `path(t)` tapering from `r0` to `r1`.
    fn tube(&mut self, kind: f32, path: impl Fn(f32) -> Vec3, r0: f32, r1: f32) {
        const SIDES: usize = 5;
        const RINGS: usize = 5;
        let first = self.pos.len() as u32;
        for j in 0..RINGS {
            let t = j as f32 / (RINGS - 1) as f32;
            let c = path(t);
            let ahead = (path((t + 0.02).min(1.0)) - path((t - 0.02).max(0.0))).normalize();
            let side = ahead.cross(Vec3::Y).normalize_or(Vec3::Z);
            let up = side.cross(ahead);
            let r = r0 + (r1 - r0) * t;
            for k in 0..SIDES {
                let a = TAU * k as f32 / SIDES as f32;
                self.vertex(
                    c + (side * a.cos() + up * a.sin()) * r,
                    [t, k as f32 / SIDES as f32],
                    kind,
                    0.0,
                );
            }
        }
        for j in 0..RINGS as u32 - 1 {
            for k in 0..SIDES as u32 {
                let a = first + j * SIDES as u32 + k;
                let b = first + j * SIDES as u32 + (k + 1) % SIDES as u32;
                let s = SIDES as u32;
                self.idx.extend_from_slice(&[a, b, a + s, b, b + s, a + s]);
            }
        }
    }

    /// An eye: a cap of a sphere, `radius` big, centered at `c`, looking along `gaze`.
    fn eye(&mut self, c: Vec3, gaze: Vec3, radius: f32) {
        let e1 = gaze.cross(Vec3::Y).normalize();
        let e2 = gaze.cross(e1);
        let (rows, cols) = (6usize, 12usize);
        let first = self.pos.len() as u32;
        let reach = 100.0_f32.to_radians();
        for j in 0..=rows {
            let psi = reach * j as f32 / rows as f32;
            for i in 0..=cols {
                let phi = TAU * i as f32 / cols as f32;
                let dir = gaze * psi.cos() + (e1 * phi.cos() + e2 * phi.sin()) * psi.sin();
                self.vertex(
                    c + dir * radius,
                    [psi / (PI * 0.5), i as f32 / cols as f32],
                    EYE,
                    0.0,
                );
            }
        }
        let w = cols as u32 + 1;
        for j in 0..rows as u32 {
            for i in 0..cols as u32 {
                let a = first + j * w + i;
                self.idx
                    .extend_from_slice(&[a, a + 1, a + w, a + 1, a + w + 1, a + w]);
            }
        }
    }
}

/// Builds every part of the fish: the body's rings first, then the fins, eyes and barbels.
fn build_parts() -> Parts {
    let mut p = Parts::default();

    // The body: rings from the nose to the caudal base.
    let rs = (SEGS + 1) as u32;
    for &s in &RING_S {
        let circ = perimeter(s);
        for k in 0..=SEGS {
            let theta = TAU * k as f32 / SEGS as f32;
            p.vertex(
                ring_point(s, theta),
                [s, k as f32 / SEGS as f32],
                BODY,
                circ,
            );
        }
    }
    for i in 0..RING_S.len() as u32 - 1 {
        for k in 0..SEGS as u32 {
            // Outward: the ring runs from the belly through +Z (up the flank) and the stations
            // run toward -X, so (ring step) x (station step) points out.
            let a = i * rs + k;
            let b = a + 1;
            p.idx.extend_from_slice(&[a, b, a + rs, b, b + rs, a + rs]);
        }
    }
    // The cut end of the caudal peduncle, capped.
    let last = (RING_S.len() as u32 - 1) * rs;
    let tail = p.vertex(
        Vec3::new(sx(1.0), 0.0, 0.0),
        [1.0, 0.5],
        BODY,
        perimeter(1.0),
    );
    for k in 0..SEGS as u32 {
        p.idx.extend_from_slice(&[tail, last + k, last + k + 1]);
    }

    // Dorsal fin: origin at 0.40 SL, base 0.29 SL, 3 to 4 spines and 17 to 23 rays; tallest
    // at the front (0.22 SL = 6.5 cm), 3.5 cm at the rear, the trailing edge concave and the
    // tips leaning back.
    p.sheet(DORSAL, 16, 6, |a, r| {
        let s = 0.40 + 0.29 * a;
        let base = ring_point(s, PI) - Vec3::Y * 0.002;
        let h = CM
            * (6.8 - 4.4 * a.powf(0.7) - 0.6 * (PI * a).sin())
            * (0.55 + 0.45 * smoothstep(0.0, 0.12, a));
        let lean = -0.55 * h * r.powf(1.2) * (0.5 + 0.5 * a);
        base + Vec3::new(lean, h * r, 0.0)
            + Vec3::Z * (0.0012 * (a * 9.0).sin() + 0.003 * r * r) * r
    });

    // Caudal fin, vertical and forked: lobes up and down, 8.5 cm tip to tip when open, the
    // fork 35 % of the lobe length deep. Its root is the peduncle's cut end.
    p.sheet(CAUDAL, 14, 6, |a, r| {
        let t = 2.0 * a - 1.0;
        let edge = t.abs();
        // The lobe's length: the fork's notch in the middle, rounded off at the tips.
        let lobe = TAIL_LEN
            * (0.65 + 0.35 * smoothstep(0.0, 0.8, edge))
            * (1.0 - 0.45 * smoothstep(0.8, 1.0, edge).powi(2));
        let root_y = CM * 1.6 * t;
        let tip_y = 0.0475 * t;
        let y = root_y + (tip_y - root_y) * r.powf(0.9);
        Vec3::new(
            sx(1.0) - lobe * r,
            y,
            0.0025 * (r * 3.0 + t * 1.5).sin() * r,
        )
    });

    for side in [-1.0f32, 1.0] {
        let theta_side = |deg: f32| {
            if side > 0.0 {
                deg.to_radians()
            } else {
                TAU - deg.to_radians()
            }
        };

        // Pectoral fins: just behind the gill cover (0.25 SL) low on the flank (35 % of the
        // depth up from the belly), 5.5 cm long, held out and back like a wing; a rounded
        // leaf, the leading edge (a = 0) the forward, upper one.
        let base = ring_point(0.25, theta_side(72.5));
        let dir = Vec3::new(-0.86, -0.18, 0.48 * side).normalize();
        let nrm = Vec3::new(0.0, 0.3, 0.95 * side).normalize();
        let across = if side > 0.0 {
            nrm.cross(dir)
        } else {
            dir.cross(nrm)
        }
        .normalize();
        p.sheet(PECTORAL, 12, 7, |a, r| {
            let half = 0.0045 * (1.0 - r.powf(1.5)) + 0.0105 * (PI * r.powf(0.8)).sin();
            base + dir * (0.058 * r)
                + Vec3::NEG_Y * (0.008 * r * r)
                + across * ((a - 0.5) * 2.0 * half)
                + nrm * (0.0025 * ((a - 0.5) * 3.0).sin() * r)
        });

        // Pelvic fins: abdominal, behind the dorsal's origin (0.51 SL), 4 cm long.
        let base = ring_point(0.51, theta_side(24.0));
        let dir = Vec3::new(-0.75, -0.45, 0.48 * side).normalize();
        let nrm = Vec3::new(0.0, 0.5, 0.86 * side).normalize();
        let across = if side > 0.0 {
            nrm.cross(dir)
        } else {
            dir.cross(nrm)
        }
        .normalize();
        p.sheet(PELVIC, 8, 5, |a, r| {
            let half = 0.003 * (1.0 - r.powf(1.5)) + 0.0072 * (PI * r.powf(0.8)).sin();
            base + dir * (0.042 * r) + across * ((a - 0.5) * 2.0 * half)
        });

        // The eye: 1 cm across (0.035 SL), a little above the mouth's axis and bulging from
        // the side of the head.
        let theta = theta_side(112.0);
        let on = ring_point(0.072, theta);
        let out = Vec3::new(0.0, -theta.cos(), theta.sin()).normalize();
        let gaze = (out + Vec3::new(0.25, 0.05, 0.0)).normalize();
        p.eye(on - out * 0.0022, gaze, 0.0053);

        // Barbels: two pairs on the upper lip, the short one at the front (0.9 cm) and the
        // longer at the mouth's corner (1.8 cm), thin and curving back.
        for (s0, y0, z0, len, rad) in [
            (0.016, -0.004, 0.0075, 0.010, 0.0006),
            (0.036, -0.0075, 0.0105, 0.019, 0.0007),
        ] {
            let from = Vec3::new(sx(s0), y0, z0 * side);
            let way = Vec3::new(-0.45, -0.35, 0.8 * side).normalize();
            p.tube(
                BARBEL,
                |t| from + way * (len * t) + Vec3::new(-0.3 * len * t * t, -0.6 * len * t * t, 0.0),
                rad,
                rad * 0.3,
            );
        }
    }

    // The anal fin: origin at 0.72 SL, base 0.07 SL, 3.5 cm long, on the midline of the belly.
    p.sheet(ANAL, 8, 5, |a, r| {
        let s = 0.72 + 0.07 * a;
        let base = ring_point(s, 0.0) + Vec3::Y * 0.002;
        let h = CM * (3.6 - 1.2 * a.powf(0.8)) * (0.7 + 0.3 * smoothstep(0.0, 0.15, a));
        base + Vec3::new(-0.3 * h * r, -h * r, 0.0) + Vec3::Z * (0.0015 * r * (a * 6.0).sin())
    });
    p
}

/// A koi about 36 cm long, nose toward +X, painted for its variety.
pub fn koi_mesh(pattern: Pattern, seed: u32) -> Mesh {
    let _ = (pattern, seed); // The pattern lives in the texture; the shape is the same for all.
    let parts = build_parts();

    // Normals: area-weighted (Bevy's angle-weighted ones came out zero on a lofted body here),
    // then the body's texture seam and its snout tied so they shade as one surface.
    let mut normals = vec![Vec3::ZERO; parts.pos.len()];
    for t in parts.idx.chunks_exact(3) {
        let v = |i: u32| Vec3::from(parts.pos[i as usize]);
        let n = (v(t[1]) - v(t[0])).cross(v(t[2]) - v(t[0]));
        for &i in t {
            normals[i as usize] += n;
        }
    }
    let rs = SEGS + 1;
    for ring in 0..RING_S.len() {
        let (a, b) = (ring * rs, ring * rs + SEGS);
        let n = normals[a] + normals[b];
        normals[a] = n;
        normals[b] = n;
    }
    for n in normals.iter_mut().take(rs) {
        *n = Vec3::X;
    }
    let normals: Vec<[f32; 3]> = normals
        .iter()
        .map(|n| n.normalize_or(Vec3::Y).to_array())
        .collect();

    let (idx, w): (Vec<[u16; 4]>, Vec<[f32; 4]>) =
        parts.pos.iter().map(|v| skin_weights(v[0])).unzip();
    // Kept in the main world too: Bevy bounds a skinned mesh from its vertices there.
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, parts.pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, parts.uv)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, parts.uv_b)
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(idx),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, w)
    .with_inserted_indices(Indices::U32(parts.idx))
}

// ---------------------------------------------------------------------------------------------
// Pattern texture
// ---------------------------------------------------------------------------------------------

/// Lattice value noise in 3D, [-1, 1], from an integer hash (a sine hash would drift with the
/// GPU; this is the same on every machine).
struct Noise3 {
    seed: u32,
}

impl Noise3 {
    fn lattice(&self, x: i32, y: i32, z: i32) -> f32 {
        let mut h = (x as u32).wrapping_mul(0x8DA6_B343)
            ^ (y as u32).wrapping_mul(0xD816_3841)
            ^ (z as u32).wrapping_mul(0xCB1A_B31F)
            ^ self.seed.wrapping_mul(0x9E37_79B1);
        h = (h ^ (h >> 13)).wrapping_mul(0x5BD1_E995);
        h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 12;
        h as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    fn value(&self, p: Vec3) -> f32 {
        let f = p.floor();
        let (i, j, k) = (f.x as i32, f.y as i32, f.z as i32);
        let t = p - f;
        let s = t * t * (Vec3::splat(3.0) - 2.0 * t);
        let l = |a, b, c| self.lattice(i + a, j + b, k + c);
        let x = |b, c| l(0, b, c) + (l(1, b, c) - l(0, b, c)) * s.x;
        let y = |c| x(0, c) + (x(1, c) - x(0, c)) * s.y;
        y(0) + (y(1) - y(0)) * s.z
    }

    fn fbm(&self, p: Vec3, octaves: u32) -> f32 {
        let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
        for _ in 0..octaves {
            sum += amp * self.value(p * freq);
            norm += amp;
            amp *= 0.5;
            freq *= 2.03;
        }
        sum / norm
    }
}

/// The nearest scale to `p`, in units of the scale pitch: scales sit on a lattice turned 45
/// degrees (rows half a pitch apart, each shifted half a pitch), the diamond net koi show.
/// `koi.wesl` has the same function, to draw each scale's rim.
fn scale_cell(p: Vec2) -> Vec2 {
    let j0 = (p.y * 2.0).round() as i32;
    let (mut best, mut center) = (f32::MAX, Vec2::ZERO);
    for jj in j0 - 1..=j0 + 1 {
        let off = if jj & 1 != 0 { 0.5 } else { 0.0 };
        let i0 = (p.x - off).floor() as i32;
        for ii in [i0, i0 + 1] {
            let c = Vec2::new(ii as f32 + off, jj as f32 * 0.5);
            let d = p.distance(c);
            if d < best {
                best = d;
                center = c;
            }
        }
    }
    center
}

fn rgb(r: f32, g: f32, b: f32) -> Vec3 {
    Vec3::new(r, g, b) / 255.0
}

// Pigments, sRGB, from the research's section 3 (all of them estimates, to be matched to
// photographs): hi is a deep crimson-orange, shiroji a clean white that is not pure, sumi a
// blue-black.
fn hi_dark() -> Vec3 {
    rgb(178.0, 28.0, 22.0)
}
fn hi_light() -> Vec3 {
    rgb(206.0, 46.0, 26.0)
}
fn shiroji() -> Vec3 {
    rgb(240.0, 238.0, 230.0)
}
fn shiroji_belly() -> Vec3 {
    rgb(222.0, 229.0, 233.0)
}
fn sumi() -> Vec3 {
    rgb(22.0, 24.0, 32.0)
}

/// Everything needed to paint one fish.
/// One hi patch, in u (0 nose, 1 tail) and t (-1 to 1 across the back, 0 on the spine, about
/// +-0.5 at the lateral line, +-1 on the belly's midline).
struct Patch {
    /// Head-side and tail-side edges at t = 0, and how far each leans along t: a slanted saddle.
    lo: f32,
    hi: f32,
    lean_lo: f32,
    lean_hi: f32,
    /// Where the patch sits across the back and its half-width: off-center patches lie to one
    /// side, and none reach much past the lateral line.
    center: f32,
    reach: f32,
    /// A head patch is an ellipse, a U or a round cap, clear of the nose and the eyes.
    round: bool,
}

struct Painter {
    pattern: Pattern,
    noise: Noise3,
    patches: Vec<Patch>,
    /// Sanke's sumi: small separate patches on the back as (u, t, half-length, half-width).
    sumi: Vec<[f32; 4]>,
    /// The perimeter at each texture column, meters.
    perimeter: Vec<f32>,
}

impl Painter {
    fn new(pattern: Pattern, seed: u32) -> Self {
        let mut state = seed.wrapping_mul(0x9E37_79B1) ^ 0x5851_F42D;
        let mut rnd = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 8) as f32 / (1u32 << 24) as f32
        };
        for _ in 0..4 {
            rnd();
        }
        // A layout per fish, as on a show koi seen from above: often a head patch (a cap that
        // spares the nose and the eyes), then two to four body patches of their own lengths,
        // some joined and some parted by white saddles that cross the back at a slant, some
        // lying to one side, and a white tail stalk (odome) after the last.
        let big = pattern == Pattern::Showa;
        let mut patches = Vec::new();
        if rnd() < 0.75 {
            let c = 0.11 + 0.03 * rnd();
            patches.push(Patch {
                lo: c - 0.055 - 0.02 * rnd(),
                hi: c + 0.055 + 0.03 * rnd(),
                lean_lo: 0.0,
                lean_hi: 0.0,
                center: 0.0,
                reach: 0.3 + 0.08 * rnd(),
                round: true,
            });
        }
        let count = 2 + (rnd() * 2.99) as usize;
        let mut start = 0.17 + 0.05 * rnd();
        for _ in 0..count {
            if start > 0.66 {
                break;
            }
            let len = 0.09 + 0.15 * rnd() + if big { 0.05 } else { 0.0 };
            let end = (start + len).min(0.77 - 0.03 * rnd());
            patches.push(Patch {
                lo: start,
                hi: end,
                lean_lo: (rnd() - 0.5) * 0.4,
                lean_hi: (rnd() - 0.5) * 0.4,
                center: (rnd() - 0.5) * 0.4,
                reach: 0.28 + 0.2 * rnd() + if big { 0.12 } else { 0.0 },
                round: false,
            });
            // A joined patch starts before the last one ends; otherwise a saddle of white.
            start = end
                + if rnd() < 0.3 {
                    -0.01
                } else {
                    0.025 + 0.05 * rnd()
                };
        }
        let mut sumi = Vec::new();
        for _ in 0..2 + (rnd() * 3.0) as usize {
            sumi.push([
                0.3 + 0.45 * rnd(),
                (rnd() - 0.5) * 0.5,
                0.015 + 0.03 * rnd(),
                0.07 + 0.1 * rnd(),
            ]);
        }
        Self {
            pattern,
            noise: Noise3 { seed },
            patches,
            sumi,
            perimeter: (0..TEX_W)
                .map(|x| perimeter((x as f32 + 0.5) / TEX_W as f32))
                .collect(),
        }
    }

    /// The hi's coverage at a texel. The edges wander at about the scale's size, partly by
    /// whole scales (`cell`, the center of the texel's scale) and partly smoothly, so they
    /// follow the scale rows without a hard staircase; each is antialiased over a couple of
    /// texels. The tail-side edge (kiwa) is crisp; the head-side one (sashi) is soft, where the
    /// white scales overlap the red.
    fn hi(&self, u: f32, t: f32, p3: Vec3, cell: Vec3, lower: f32) -> f32 {
        let wob = |off: f32, f: f32| {
            0.6 * self
                .noise
                .fbm(p3 * Vec3::new(f, 2.5, 2.5) + Vec3::splat(off), 2)
                + 0.4
                    * self
                        .noise
                        .fbm(cell * Vec3::new(f, 2.5, 2.5) + Vec3::splat(off), 1)
        };
        let mut m = 0.0f32;
        for (k, p) in self.patches.iter().enumerate() {
            let o = k as f32 * 13.0;
            let (head, tail, side);
            if p.round {
                let (cu, hu) = ((p.lo + p.hi) * 0.5, (p.hi - p.lo) * 0.5);
                let d = ((u - cu) / hu).powi(2) + (t / (p.reach + 0.1)).powi(2);
                let e = 1.0 - d.sqrt() + 0.3 * wob(o, 20.0);
                head = smoothstep(0.0, 0.1, e);
                tail = 1.0;
                side = 1.0;
            } else {
                let lo = p.lo + p.lean_lo * t + 0.05 * wob(o + 3.0, 16.0);
                let hi = p.hi + p.lean_hi * t + 0.05 * wob(o + 7.0, 16.0);
                head = smoothstep(lo - 0.018, lo + 0.018, u);
                tail = smoothstep(-0.003, 0.003, hi - u);
                let r = p.reach + lower + 0.2 * wob(o + 11.0, 9.0);
                side = smoothstep(-0.02, 0.02, r - (t - p.center).abs());
            }
            m = m.max(head * tail * side);
        }
        m
    }

    /// Sanke's sumi at a texel: a few small irregular patches on the back, never on the head.
    fn sumi_mask(&self, u: f32, t: f32, p3: Vec3, cell: Vec3) -> f32 {
        let mut m = 0.0f32;
        for (k, s) in self.sumi.iter().enumerate() {
            let w =
                0.5 * self.noise.fbm(
                    p3 * Vec3::new(30.0, 4.0, 4.0) + Vec3::splat(40.0 + k as f32),
                    2,
                ) + 0.3
                    * self.noise.fbm(
                        cell * Vec3::new(30.0, 4.0, 4.0) + Vec3::splat(40.0 + k as f32),
                        1,
                    );
            let d = ((u - s[0]) / s[2]).powi(2) + ((t - s[1]) / s[3]).powi(2);
            m = m.max(smoothstep(1.15, 0.9, d + w) * (t.abs() < 0.45) as u32 as f32);
        }
        m
    }

    /// The color of the texel at (tx, ty), sRGB 0 to 1.
    fn paint(&self, tx: usize, ty: usize) -> Vec3 {
        let u = (tx as f32 + 0.5) / TEX_W as f32;
        let v = (ty as f32 + 0.5) / TEX_H as f32;
        let th = TAU * v;
        let (cy, cz) = (-th.cos(), th.sin());
        // 0 at the belly's midline, 1 on the back.
        let back = 0.5 + 0.5 * cy;
        // The scale this texel is on: pattern edges are decided per scale.
        let circ = self.perimeter[tx];
        let c = scale_cell(Vec2::new(u * SCALES_ALONG, v * circ / SCALE_D));
        let uc = (c.x / SCALES_ALONG).clamp(0.0, 1.0);
        let thc = TAU * (c.y * SCALE_D / circ);
        let (cyc, czc) = (-thc.cos(), thc.sin());
        let backc = 0.5 + 0.5 * cyc;
        let cell = Vec3::new(uc, cyc, czc);
        let p3 = Vec3::new(u, cy, cz);
        let speck = self.noise.fbm(p3 * Vec3::new(40.0, 8.0, 8.0), 2);

        let silver = 1.0 - smoothstep(0.08, 0.4, back);
        let mut col = match self.pattern {
            Pattern::Yamabuki | Pattern::Chagoi => {
                let (belly, mid, top) = if self.pattern == Pattern::Yamabuki {
                    (
                        rgb(236.0, 208.0, 122.0),
                        rgb(214.0, 164.0, 44.0),
                        rgb(176.0, 124.0, 26.0),
                    )
                } else {
                    (
                        rgb(192.0, 160.0, 112.0),
                        rgb(142.0, 100.0, 56.0),
                        rgb(104.0, 74.0, 40.0),
                    )
                };
                let c = belly.lerp(mid, smoothstep(0.1, 0.5, back));
                let c = c.lerp(top, smoothstep(0.5, 0.95, back));
                let cloud = self.noise.fbm(p3 * Vec3::new(5.0, 2.0, 2.0), 3);
                c * (1.0 + 0.08 * cloud + 0.015 * speck)
            }
            Pattern::Kohaku | Pattern::Sanke | Pattern::Showa => {
                let lower = if self.pattern == Pattern::Showa {
                    0.2
                } else {
                    0.0
                };
                let white = shiroji().lerp(shiroji_belly(), silver) * (1.0 + 0.012 * speck);
                let t = (v - 0.5) * 2.0;
                let hi = self.hi(u, t, p3, cell, lower);
                // The red is deeper in the middle of a patch and lighter where it thins.
                let tone = 0.5 + 0.5 * self.noise.fbm(p3 * Vec3::new(14.0, 3.0, 3.0), 2);
                let red = hi_dark().lerp(hi_light(), tone * 0.8 + 0.1 * speck);
                let mut c = white.lerp(red, hi);
                let black = match self.pattern {
                    Pattern::Sanke => self.sumi_mask(u, t, p3, cell),
                    Pattern::Showa => {
                        let f = self.noise.fbm(
                            Vec3::new(cell.x * 3.4, cell.y * 1.2, cell.z * 1.2) + Vec3::splat(57.0),
                            2,
                        );
                        let lowline = 0.26
                            + 0.18
                                * self
                                    .noise
                                    .fbm(Vec3::new(cell.x * 5.0, cell.y * 1.5, cell.z * 1.5), 2);
                        // The big wrapping patches (below the lateral line too), a head patch,
                        // and motoguro, the black at the pectoral fins' roots.
                        let body = f > 0.04 && backc > lowline && uc > 0.22 && uc < 0.8;
                        let head = uc > 0.04 && uc < 0.2 && backc > 0.5 && f > -0.25;
                        let moto =
                            ((uc - 0.25) / 0.035).powi(2) + ((backc - 0.33) / 0.16).powi(2) < 1.0;
                        (body || head || moto) as u32 as f32
                    }
                    _ => 0.0,
                };
                // Sumi carries a blue-grey haze at its edge where white scales overlap it; the
                // fine speck stands in for that.
                let ink = sumi().lerp(rgb(70.0, 76.0, 90.0), 0.35 * (0.5 + 0.5 * speck));
                c = c.lerp(ink, black);
                c
            }
        };

        // The gill cover's edge, a thin shadow line, and the mouth's cleft on the snout.
        let gill = (-((u - 0.226) / 0.0035).powi(2)).exp();
        col *= 1.0 - 0.18 * gill * smoothstep(0.1, 0.4, back);
        let mouth = (-((u - 0.024) / 0.004).powi(2)).exp() * (1.0 - smoothstep(0.18, 0.3, back));
        col = col.lerp(rgb(96.0, 44.0, 40.0), mouth * 0.9);
        let lips = (1.0 - smoothstep(0.0, 0.04, u)) * (1.0 - smoothstep(0.3, 0.5, back));
        col = col.lerp(rgb(226.0, 170.0, 160.0), 0.35 * lips);
        col.clamp(Vec3::ZERO, Vec3::ONE)
    }
}

/// An sRGB image with a full mip chain, boxed down in linear light so the pattern's edges
/// blend rather than darken. Each fish needs the chain: at 3 m a pixel covers about ten
/// texels.
pub(crate) fn mipped(
    width: usize,
    height: usize,
    base: Vec<u8>,
    repeat_v: bool,
    aniso: u16,
) -> Image {
    let levels = (width.max(height) as f32).log2() as u32 + 1;
    let to_lin = |b: u8| (b as f32 / 255.0).powf(2.2);
    let to_srgb = |l: f32| ((l.clamp(0.0, 1.0).powf(1.0 / 2.2)) * 255.0 + 0.5) as u8;
    let mut data = base.clone();
    let (mut w, mut h, mut prev) = (width, height, base);
    for _ in 1..levels {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |dx: usize, dy: usize| {
                        let (xx, yy) = ((2 * x + dx).min(w - 1), (2 * y + dy).min(h - 1));
                        prev[(yy * w + xx) * 4 + c]
                    };
                    let v = if c == 3 {
                        255
                    } else {
                        to_srgb(
                            (to_lin(at(0, 0))
                                + to_lin(at(1, 0))
                                + to_lin(at(0, 1))
                                + to_lin(at(1, 1)))
                                * 0.25,
                        )
                    };
                    next[(y * nw + x) * 4 + c] = v;
                }
            }
        }
        data.extend_from_slice(&next);
        (w, h, prev) = (nw, nh, next);
    }
    let mut img = Image::new(
        Extent3d {
            width: width as u32,
            height: height as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data[..width * height * 4].to_vec(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_descriptor.mip_level_count = levels;
    img.data = Some(data);
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: if repeat_v {
            ImageAddressMode::Repeat
        } else {
            ImageAddressMode::ClampToEdge
        },
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: aniso,
        ..default()
    });
    img
}

/// The body's pattern, painted for this variety and seed.
fn pattern_image(pattern: Pattern, seed: u32) -> Image {
    let painter = Painter::new(pattern, seed);
    let mut data = vec![0u8; TEX_W * TEX_H * 4];
    data.par_chunks_mut(TEX_W * 4)
        .enumerate()
        .for_each(|(ty, row)| {
            for tx in 0..TEX_W {
                let c = painter.paint(tx, ty);
                row[tx * 4] = (c.x * 255.0 + 0.5) as u8;
                row[tx * 4 + 1] = (c.y * 255.0 + 0.5) as u8;
                row[tx * 4 + 2] = (c.z * 255.0 + 0.5) as u8;
                row[tx * 4 + 3] = 255;
            }
        });
    mipped(TEX_W, TEX_H, data, true, 8)
}

/// The fins' colors, one tile each (dorsal, caudal, pectoral, pelvic, anal): `a` across the
/// rays, `r` from the base. The alpha and the rays are drawn by the shader.
fn fin_image(pattern: Pattern, seed: u32) -> Image {
    let w = FIN_TILE * 8;
    let mut data = vec![255u8; w * FIN_TILE * 4];
    let noise = Noise3 {
        seed: seed ^ 0xA5A5,
    };
    for tile in 0..5 {
        for y in 0..FIN_TILE {
            for x in 0..FIN_TILE {
                let a = (x as f32 + 0.5) / FIN_TILE as f32;
                let r = (y as f32 + 0.5) / FIN_TILE as f32;
                let mut c = match pattern {
                    Pattern::Yamabuki => rgb(238.0, 204.0, 120.0).lerp(rgb(246.0, 232.0, 190.0), r),
                    Pattern::Chagoi => rgb(150.0, 112.0, 72.0).lerp(rgb(206.0, 184.0, 150.0), r),
                    _ => rgb(240.0, 238.0, 232.0),
                };
                c *= 1.0 + 0.03 * noise.fbm(Vec3::new(a * 6.0, r * 6.0, tile as f32), 2);
                match (pattern, tile) {
                    // Sanke: thin sumi stripes along the leading rays of the pectoral fins.
                    (Pattern::Sanke, 2) => {
                        let stripe = (smoothstep(0.04, 0.07, a)
                            * (1.0 - smoothstep(0.09, 0.12, a)))
                        .max(smoothstep(0.15, 0.18, a) * (1.0 - smoothstep(0.2, 0.23, a)));
                        let along = smoothstep(0.08, 0.25, r) * (1.0 - smoothstep(0.6, 0.85, r));
                        c = c.lerp(sumi(), stripe * along * 0.9);
                    }
                    // Showa: motoguro, black at the pectorals' bases fading outward.
                    (Pattern::Showa, 2) => {
                        c = c.lerp(sumi(), 0.95 * (1.0 - smoothstep(0.22, 0.5, r)));
                    }
                    (Pattern::Showa, 0) => {
                        c = c.lerp(sumi(), 0.6 * (1.0 - smoothstep(0.1, 0.45, r)));
                    }
                    _ => {}
                }
                let at = (y * w + tile * FIN_TILE + x) * 4;
                data[at] = (c.x * 255.0 + 0.5) as u8;
                data[at + 1] = (c.y * 255.0 + 0.5) as u8;
                data[at + 2] = (c.z * 255.0 + 0.5) as u8;
            }
        }
    }
    let mut img = Image::new(
        Extent3d {
            width: w as u32,
            height: FIN_TILE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

#[cfg(test)]
pub fn koi_mesh_for_test() -> Mesh {
    koi_mesh(Pattern::Kohaku, 1)
}
