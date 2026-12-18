//! A katana made in code: the blade, the habaki, the tsuba, the wrapped tsuka with its fuchi
//! and kashira, and the lacquered saya. Phase 7 lays one on the pavilion's floor beside the
//! guest; phase 8 (the duel) draws it, so the parts are separate entities under one root, the
//! blade hidden while it is sheathed.
//!
//! The sword's own frame: the origin is the machi (where the blade leaves the habaki and the
//! tsuba's front face sits), +Z runs along the sword toward the tip, +Y points to the edge (ha),
//! and +X is the flat's normal (the omote side, worn outward). The whole sword lies on one arc
//! of radius `KatanaSpec::radius` that bows toward the edge, so the tip and the kashira both sit
//! toward the back (mune) of the line through the machi, as a sword with torii-zori does.
//!
//! Sizes are those of an ordinary uchigatana: a 70 cm blade with 1.6 cm of curve, a 25.5 cm
//! hilt and a 7.5 cm round guard, about 1.15 kg with the scabbard off.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

/// A katana's measurements, meters.
#[derive(Clone, Debug)]
pub struct KatanaSpec {
    /// Blade length from the machi to the tip (nagasa), and its curve against that chord (sori).
    pub nagasa: f32,
    pub sori: f32,
    /// Blade width at the machi and at the yokote, and its thickness at the back there.
    pub motohaba: f32,
    pub sakihaba: f32,
    pub motokasane: f32,
    pub sakikasane: f32,
    /// The point's length (yokote to tip).
    pub kissaki: f32,
    /// The habaki's length along the blade.
    pub habaki: f32,
    /// The tsuba: radius and thickness.
    pub tsuba_r: f32,
    pub tsuba_t: f32,
    /// The hilt: length behind the tsuba (fuchi to kashira), its width toward the edge and its
    /// thickness across the flat at the middle.
    pub tsuka: f32,
    pub tsuka_w: f32,
    pub tsuka_t: f32,
    /// The scabbard: length from its mouth (at the tsuba) to the kojiri, and its width and
    /// thickness at the mouth.
    pub saya: f32,
    pub saya_w: f32,
    pub saya_t: f32,
    /// Mass of the sword out of its scabbard, kg, and its point of balance ahead of the machi, m
    /// (for phase 8's swing).
    #[allow(dead_code)]
    pub mass: f32,
    #[allow(dead_code)]
    pub balance: f32,
}

impl Default for KatanaSpec {
    fn default() -> Self {
        Self {
            nagasa: 0.70,
            sori: 0.016,
            motohaba: 0.031,
            sakihaba: 0.022,
            motokasane: 0.0072,
            sakikasane: 0.005,
            kissaki: 0.035,
            habaki: 0.035,
            tsuba_r: 0.0375,
            tsuba_t: 0.005,
            tsuka: 0.255,
            tsuka_w: 0.032,
            tsuka_t: 0.025,
            saya: 0.74,
            saya_w: 0.037,
            saya_t: 0.027,
            mass: 1.15,
            balance: 0.12,
        }
    }
}

impl KatanaSpec {
    /// The radius of the arc the sword lies on: a chord of `nagasa` that bows `sori`.
    pub fn radius(&self) -> f32 {
        self.nagasa * self.nagasa / (8.0 * self.sori) + self.sori / 2.0
    }

    /// The centerline at `s` meters from the machi (negative: back along the hilt): the point,
    /// the tangent toward the tip, and the way the edge faces.
    pub fn spine(&self, s: f32) -> (Vec3, Vec3, Vec3) {
        let r = self.radius();
        let a = s / r;
        let (sin, cos) = a.sin_cos();
        (
            Vec3::new(0.0, -r * (1.0 - cos), r * sin),
            Vec3::new(0.0, -sin, cos),
            Vec3::new(0.0, cos, sin),
        )
    }

    /// Where the hilt ends (the kashira's end), meters behind the machi.
    pub fn butt(&self) -> f32 {
        -(self.tsuba_t + self.tsuka)
    }

    /// The blade's core, for hits in phase 8: a segment from the machi to the tip in the
    /// sword's frame (the curve is under 2 cm off it), and half the blade's width.
    #[allow(dead_code)]
    pub fn blade_segment(&self) -> (Vec3, Vec3, f32) {
        (Vec3::ZERO, self.spine(self.nagasa).0, self.motohaba * 0.5)
    }

    /// The sword lying on a floor at `floor` (the point under the tsuba), on the flat of its
    /// omote side, the tip toward `tip_dir` and the edge toward `edge_dir` (both level, at right
    /// angles). It rests on the tsuba's rim and the end of the scabbard, so it tips down toward
    /// the kojiri by the difference of their heights over the scabbard's length.
    pub fn lying(&self, floor: Vec3, tip_dir: Vec3, edge_dir: Vec3) -> Transform {
        let z = tip_dir.with_y(0.0).normalize_or(Vec3::Z);
        let y = (edge_dir - z * edge_dir.dot(z)).with_y(0.0).normalize_or(Vec3::X);
        let x = y.cross(z);
        let base = Quat::from_mat3(&Mat3::from_cols(x, y, z));
        // The end of the scabbard is thinner than the mouth by its taper.
        let end_half = 0.5 * self.saya_t * SAYA_TAPER;
        let rim = self.tsuba_r * TSUBA_FLAT;
        let tilt = ((rim - end_half) / self.saya).atan();
        // About the edge's axis, a negative turn lowers the tip.
        let rot = base * Quat::from_rotation_y(-tilt);
        let lift = rim * tilt.cos();
        // The tsuba's center is half its thickness behind the machi.
        let center = rot * Vec3::new(0.0, 0.0, -0.5 * self.tsuba_t);
        Transform {
            translation: floor + Vec3::Y * lift - center,
            rotation: rot,
            scale: Vec3::ONE,
        }
    }
}

/// The scabbard's end against its mouth, width and thickness.
const SAYA_TAPER: f32 = 0.82;
/// The tsuba's half-width across the flat against its half-height toward the edge.
const TSUBA_FLAT: f32 = 0.94;

/// Points round an ellipse of half-widths `a` (across the flat, X) and `b` (toward the edge),
/// with their outward normals, `n` of them plus a repeat of the first for the texture's seam.
fn ellipse(a: f32, b: f32, n: usize) -> (Vec<Vec2>, Vec<Vec2>) {
    let mut p = Vec::with_capacity(n + 1);
    let mut nrm = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = std::f32::consts::TAU * i as f32 / n as f32;
        let (s, c) = t.sin_cos();
        p.push(Vec2::new(a * c, b * s));
        nrm.push(Vec2::new(c / a.max(1e-6), s / b.max(1e-6)).normalize());
    }
    (p, nrm)
}

/// A tube swept along the sword's arc: at each station `s` a ring of points in the station's
/// (X, edge) plane, with normals; rings must be the same length. Caps close the first and last
/// rings if asked. UVs: u round the ring, v along the length in meters times `v_scale`.
struct Sweep {
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    idx: Vec<u32>,
}

impl Sweep {
    fn new() -> Self {
        Self {
            pos: Vec::new(),
            nrm: Vec::new(),
            uv: Vec::new(),
            idx: Vec::new(),
        }
    }

    fn tube(
        &mut self,
        spec: &KatanaSpec,
        rings: &[(f32, Vec<Vec2>, Vec<Vec2>)],
        caps: (bool, bool),
        v_scale: f32,
    ) {
        let first = self.pos.len() as u32;
        let m = rings[0].1.len();
        for (s, pts, nrms) in rings {
            let (c, _t, e) = spec.spine(*s);
            let x = Vec3::X;
            for (i, (p, n)) in pts.iter().zip(nrms).enumerate() {
                let w = c + x * p.x + e * p.y;
                let wn = (x * n.x + e * n.y).normalize_or(Vec3::Y);
                self.pos.push(w.to_array());
                self.nrm.push(wn.to_array());
                self.uv
                    .push([i as f32 / (m - 1).max(1) as f32, (s - rings[0].0) * v_scale]);
            }
        }
        for k in 0..rings.len() - 1 {
            let a = first + (k * m) as u32;
            let b = a + m as u32;
            for i in 0..m as u32 - 1 {
                self.idx
                    .extend_from_slice(&[a + i, b + i, a + i + 1, a + i + 1, b + i, b + i + 1]);
            }
        }
        let mut cap = |ring: usize, out: f32| {
            let (s, pts, _) = &rings[ring];
            let (c, t, e) = spec.spine(*s);
            let center = self.pos.len() as u32;
            let n = (t * out).to_array();
            self.pos.push(c.to_array());
            self.nrm.push(n);
            self.uv.push([0.5, 0.5]);
            let start = self.pos.len() as u32;
            for p in pts {
                self.pos.push((c + Vec3::X * p.x + e * p.y).to_array());
                self.nrm.push(n);
                self.uv.push([0.5, 0.5]);
            }
            for i in 0..m as u32 - 1 {
                if out > 0.0 {
                    self.idx.extend_from_slice(&[center, start + i, start + i + 1]);
                } else {
                    self.idx.extend_from_slice(&[center, start + i + 1, start + i]);
                }
            }
        };
        if caps.0 {
            cap(0, -1.0);
        }
        if caps.1 {
            cap(rings.len() - 1, 1.0);
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
        .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// The sword's meshes, each in the sword's frame.
pub struct KatanaMeshes {
    pub blade: Mesh,
    pub habaki: Mesh,
    pub tsuba: Mesh,
    pub fittings: Mesh,
    pub tsuka: Mesh,
    pub saya: Mesh,
    pub saya_ends: Mesh,
}

/// The blade's cross-section at a station: the edge, the shinogi ridge on each side a third of
/// the way from the back, and the back's two shoulders (iori-mune is left flat).
fn blade_ring(width: f32, thick: f32) -> Vec<Vec2> {
    let back = -0.5 * width;
    let ridge = back + 0.3 * width;
    vec![
        Vec2::new(0.0, 0.5 * width),
        Vec2::new(0.5 * thick, ridge),
        Vec2::new(0.35 * thick, back),
        Vec2::new(-0.35 * thick, back),
        Vec2::new(-0.5 * thick, ridge),
        Vec2::new(0.0, 0.5 * width),
    ]
}

/// Builds every part.
pub fn meshes(spec: &KatanaSpec) -> KatanaMeshes {
    // The blade: from inside the habaki to the yokote, tapering, then the point, whose edge
    // sweeps round to meet the back at the tip.
    let mut blade = Sweep::new();
    let mut rings = Vec::new();
    let body_len = spec.nagasa - spec.kissaki;
    let n = 24;
    for k in 0..=n {
        let u = k as f32 / n as f32;
        let s = -0.002 + (body_len + 0.002) * u;
        let w = spec.motohaba + (spec.sakihaba - spec.motohaba) * u;
        let t = spec.motokasane + (spec.sakikasane - spec.motokasane) * u;
        rings.push((s, blade_ring(w, t), Vec::new()));
    }
    let m = 8;
    for k in 1..=m {
        let u = k as f32 / m as f32;
        let s = body_len + spec.kissaki * u;
        // The edge curves up to the back line, which runs straight on.
        let w = spec.sakihaba * (1.0 - u * u).max(0.0).sqrt().max(0.02);
        let t = spec.sakikasane * (1.0 - u).max(0.05);
        let mut r = blade_ring(w, t);
        let shift = 0.5 * (spec.sakihaba - w);
        for p in &mut r {
            p.y -= shift;
        }
        rings.push((s, r, Vec::new()));
    }
    for r in &mut rings {
        r.2 = vec![Vec2::Y; r.1.len()];
    }
    blade.tube(spec, &rings, (false, true), 1.0);
    let mut blade = blade.mesh();
    blade.duplicate_vertices();
    blade.compute_flat_normals();

    // The habaki: a collar round the blade's base.
    let mut habaki = Sweep::new();
    let (a, b) = (0.5 * spec.motokasane + 0.0025, 0.5 * spec.motohaba + 0.0015);
    let (p0, n0) = ellipse(a, b, 12);
    let (p1, n1) = ellipse(a * 0.92, b * 0.97, 12);
    habaki.tube(
        spec,
        &[(0.0, p0, n0), (spec.habaki, p1, n1)],
        (false, true),
        1.0,
    );
    let habaki = habaki.mesh();

    // The tsuba: a disc a little taller than wide, behind the machi.
    let mut tsuba = Sweep::new();
    let (tp, tn) = ellipse(spec.tsuba_r * TSUBA_FLAT, spec.tsuba_r, 40);
    tsuba.tube(
        spec,
        &[
            (-spec.tsuba_t, tp.clone(), tn.clone()),
            (0.0, tp, tn),
        ],
        (true, true),
        1.0,
    );
    let tsuba = tsuba.mesh();

    // The hilt: the fuchi collar, the wrapped grip (a little waisted), the kashira cap.
    let fuchi = 0.012;
    let kashira = 0.012;
    let s0 = -spec.tsuba_t;
    let s_end = spec.butt();
    let mut fittings = Sweep::new();
    let ring = |w: f32, t: f32| ellipse(0.5 * t, 0.5 * w, 20);
    let (fa, fna) = ring(spec.tsuka_w * 1.04, spec.tsuka_t * 1.08);
    fittings.tube(
        spec,
        &[
            (s0 - fuchi, fa.clone(), fna.clone()),
            (s0, fa, fna),
        ],
        (true, false),
        1.0,
    );
    let (ka, kna) = ring(spec.tsuka_w * 1.0, spec.tsuka_t * 1.06);
    let (kb, knb) = ring(spec.tsuka_w * 0.8, spec.tsuka_t * 0.85);
    fittings.tube(
        spec,
        &[
            (s_end + kashira, ka.clone(), kna.clone()),
            (s_end + 0.003, ka, kna),
            (s_end, kb, knb),
        ],
        (true, true),
        1.0,
    );
    let fittings = fittings.mesh();
    let mut tsuka = Sweep::new();
    let grip = (s0 - fuchi) - (s_end + kashira);
    let mut rings = Vec::new();
    let n = 16;
    for k in 0..=n {
        let u = k as f32 / n as f32;
        let s = (s0 - fuchi) - grip * u;
        // Waisted a little in the middle, slightly fuller toward the kashira.
        let waist = 1.0 - 0.06 * (std::f32::consts::PI * u).sin() + 0.02 * u;
        let (p, nn) = ring(spec.tsuka_w * waist, spec.tsuka_t * waist);
        rings.push((s, p, nn));
    }
    // v runs in diamonds: one every `WRAP_PITCH` meters of grip.
    tsuka.tube(spec, &rings, (false, false), -1.0 / WRAP_PITCH);
    let tsuka = tsuka.mesh();

    // The saya: from the mouth at the tsuba to the kojiri, tapering; the horn koiguchi and
    // kojiri are their own mesh.
    let mut saya = Sweep::new();
    let mut ends = Sweep::new();
    let mut rings = Vec::new();
    let n = 20;
    let mouth = 0.022;
    let tip = 0.03;
    let at = |s: f32| {
        let u = (s / spec.saya).clamp(0.0, 1.0);
        let k = 1.0 + (SAYA_TAPER - 1.0) * u;
        ellipse(0.5 * spec.saya_t * k, 0.5 * spec.saya_w * k, 24)
    };
    for k in 0..=n {
        let s = mouth + (spec.saya - tip - mouth) * k as f32 / n as f32;
        let (p, nn) = at(s);
        rings.push((s, p, nn));
    }
    saya.tube(spec, &rings, (false, false), 1.0);
    let saya = saya.mesh();
    let (m0, mn0) = at(0.0);
    let (m1, mn1) = at(mouth);
    ends.tube(spec, &[(0.0, m0, mn0), (mouth, m1, mn1)], (true, false), 1.0);
    let (e0, en0) = at(spec.saya - tip);
    let (e1, en1) = at(spec.saya);
    ends.tube(
        spec,
        &[(spec.saya - tip, e0, en0), (spec.saya, e1, en1)],
        (false, true),
        1.0,
    );
    let saya_ends = ends.mesh();

    KatanaMeshes {
        blade,
        habaki,
        tsuba,
        fittings,
        tsuka,
        saya,
        saya_ends,
    }
}

/// Grip length per diamond of the wrap, meters.
const WRAP_PITCH: f32 = 0.026;

/// The tsuka's wrap as a texture over its UVs (u round the grip, v one diamond per unit): flat
/// cotton cord (ito) in two crossing families, with diamonds of white rayskin (same) between
/// them on the flats, and the cords twisted over the edge and the back.
fn wrap_image() -> Image {
    let (w, h) = (128usize, 64usize);
    let mut data = vec![0u8; w * h * 4];
    let ito = [18u8, 17, 24];
    let ito_hi = [44u8, 42, 56];
    let same = [214u8, 206, 186];
    for j in 0..h {
        for i in 0..w {
            let u = i as f32 / w as f32;
            let v = j as f32 / h as f32;
            // The flats sit at u = 0 and 0.5 (the ellipse's x axis); the cords cross there.
            let a = (u * 4.0).fract();
            // Two families of bands at +-45 degrees in (a, v).
            let d1 = ((a + v).fract() - 0.5).abs();
            let d2 = ((a - v + 1.0).fract() - 0.5).abs();
            let flat = ((u * 2.0).fract() - 0.5).abs() > 0.25;
            let window = flat && d1 > 0.33 && d2 > 0.33;
            let c = if window {
                // Rayskin: pale nodules.
                let hash = ((i * 73 + j * 151) % 17) as f32 / 17.0;
                let k = 0.9 + 0.1 * hash;
                same.map(|x| (x as f32 * k) as u8)
            } else {
                // A cord: brighter along its crown, a groove at the crossing.
                let d = d1.min(d2);
                let crown = (1.0 - (d / 0.33 - 0.5).abs() * 2.0).clamp(0.0, 1.0);
                let mut c = [0u8; 3];
                for k in 0..3 {
                    c[k] = (ito[k] as f32 + (ito_hi[k] as f32 - ito[k] as f32) * crown) as u8;
                }
                c
            };
            let o = (j * w + i) * 4;
            data[o..o + 3].copy_from_slice(&c);
            data[o + 3] = 255;
        }
    }
    let mut img = Image::new(
        Extent3d {
            width: w as u32,
            height: h as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
        address_mode_u: bevy::image::ImageAddressMode::Repeat,
        address_mode_v: bevy::image::ImageAddressMode::Repeat,
        ..bevy::image::ImageSamplerDescriptor::linear()
    });
    img
}

/// A spawned katana: its parts by name, so phase 8 can draw the blade from the saya.
#[derive(Component)]
pub struct Katana {
    #[allow(dead_code)]
    pub spec: KatanaSpec,
    /// The blade and habaki, hidden while sheathed.
    #[allow(dead_code)]
    pub blade: Vec<Entity>,
    /// The scabbard and its horn ends.
    #[allow(dead_code)]
    pub saya: Vec<Entity>,
}

/// Spawns a sheathed katana at `at` (its own frame placed in the world).
pub fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    spec: KatanaSpec,
    at: Transform,
) -> Entity {
    let parts = meshes_for(&spec);
    let steel = mats.add(StandardMaterial {
        base_color: Color::srgb(0.78, 0.78, 0.8),
        metallic: 1.0,
        perceptual_roughness: 0.16,
        ..default()
    });
    let brass = mats.add(StandardMaterial {
        base_color: Color::srgb(0.72, 0.52, 0.28),
        metallic: 1.0,
        perceptual_roughness: 0.32,
        ..default()
    });
    let iron = mats.add(StandardMaterial {
        base_color: Color::srgb(0.07, 0.065, 0.06),
        metallic: 0.6,
        perceptual_roughness: 0.6,
        ..default()
    });
    let shakudo = mats.add(StandardMaterial {
        base_color: Color::srgb(0.06, 0.05, 0.055),
        metallic: 0.8,
        perceptual_roughness: 0.38,
        ..default()
    });
    let wrap = mats.add(StandardMaterial {
        base_color_texture: Some(images.add(wrap_image())),
        perceptual_roughness: 0.8,
        ..default()
    });
    // Black urushi: a deep gloss under a clear coat.
    let lacquer = mats.add(StandardMaterial {
        base_color: Color::srgb(0.02, 0.016, 0.016),
        perceptual_roughness: 0.3,
        reflectance: 0.5,
        clearcoat: 1.0,
        clearcoat_perceptual_roughness: 0.12,
        ..default()
    });
    let horn = mats.add(StandardMaterial {
        base_color: Color::srgb(0.11, 0.09, 0.07),
        perceptual_roughness: 0.35,
        ..default()
    });
    let mut part = |mesh: Mesh, mat: &Handle<StandardMaterial>, name: &'static str, vis| {
        commands
            .spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(mat.clone()),
                Transform::IDENTITY,
                vis,
                Name::new(name),
            ))
            .id()
    };
    let blade = vec![
        part(parts.blade, &steel, "katana blade", Visibility::Hidden),
        part(parts.habaki, &brass, "katana habaki", Visibility::Hidden),
    ];
    let hilt = [
        part(parts.tsuba, &iron, "katana tsuba", Visibility::Inherited),
        part(parts.fittings, &shakudo, "katana fuchi and kashira", Visibility::Inherited),
        part(parts.tsuka, &wrap, "katana tsuka", Visibility::Inherited),
    ];
    let saya = vec![
        part(parts.saya, &lacquer, "katana saya", Visibility::Inherited),
        part(parts.saya_ends, &horn, "katana koiguchi and kojiri", Visibility::Inherited),
    ];
    let mut kids: Vec<Entity> = blade.clone();
    kids.extend(hilt);
    kids.extend(saya.iter().copied());
    let root = commands
        .spawn((
            at,
            Visibility::Inherited,
            Katana { spec, blade, saya },
            Name::new("katana"),
        ))
        .id();
    commands.entity(root).add_children(&kids);
    root
}

fn meshes_for(spec: &KatanaSpec) -> KatanaMeshes {
    meshes(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(m: &Mesh) -> Vec<Vec3> {
        match m.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(bevy::mesh::VertexAttributeValues::Float32x3(v)) => {
                v.iter().map(|p| Vec3::from(*p)).collect()
            }
            _ => Vec::new(),
        }
    }

    #[test]
    fn a_katana_has_its_sizes() {
        let spec = KatanaSpec::default();
        let m = meshes(&spec);
        let blade = points(&m.blade);
        let tip = blade.iter().map(|p| p.z).fold(f32::MIN, f32::max);
        assert!((tip - spec.nagasa).abs() < 0.01, "blade reaches {tip}");
        // The curve: the back line at the middle sits `sori` off the chord to the tip, toward
        // the edge.
        let (mid, _, _) = spec.spine(spec.nagasa * 0.5);
        let (end, _, _) = spec.spine(spec.nagasa);
        let off = mid.y - end.y * 0.5;
        assert!((off - spec.sori).abs() < 0.002, "sori {off}");
        let hilt = points(&m.fittings);
        let butt = hilt.iter().map(|p| p.z).fold(f32::MAX, f32::min);
        assert!((butt - spec.butt()).abs() < 0.01, "butt at {butt}");
        let total = tip - butt;
        assert!((0.9..1.05).contains(&total), "{total} m overall");
        let saya = points(&m.saya_ends);
        let end = saya.iter().map(|p| p.z).fold(f32::MIN, f32::max);
        assert!(end > tip, "the saya ({end}) covers the blade ({tip})");
        for mesh in [&m.blade, &m.habaki, &m.tsuba, &m.fittings, &m.tsuka, &m.saya] {
            assert!(points(mesh).iter().all(|p| p.is_finite()));
        }
    }

    #[test]
    fn a_lying_katana_rests_on_the_floor() {
        let spec = KatanaSpec::default();
        let m = meshes(&spec);
        let floor = Vec3::new(3.0, 1.2, -4.0);
        let tf = spec.lying(floor, Vec3::new(0.0, 0.0, -1.0), Vec3::new(1.0, 0.0, 0.0));
        let mut low = f32::MAX;
        let mut low_saya = f32::MAX;
        for mesh in [&m.tsuba, &m.fittings, &m.tsuka, &m.saya, &m.saya_ends] {
            for p in points(mesh) {
                let w = tf.transform_point(p);
                low = low.min(w.y);
                if std::ptr::eq(mesh, &m.saya_ends) {
                    low_saya = low_saya.min(w.y);
                }
            }
        }
        assert!((low - floor.y).abs() < 0.002, "lowest point {} over the floor", low - floor.y);
        assert!(low_saya - floor.y < 0.004, "the kojiri floats {}", low_saya - floor.y);
        // The edge faces +X, the tip -Z, the flat up.
        let edge = tf.rotation * Vec3::Y;
        let along = tf.rotation * Vec3::Z;
        assert!(edge.x > 0.99 && along.z < -0.99, "{edge} {along}");
    }
}
