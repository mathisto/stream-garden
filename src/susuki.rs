//! Susuki (Miscanthus sinensis, Japanese silver grass): the moon-viewing grass, in clumps by the
//! pond.
//!
//! The garden is in cherry-blossom time, so these are last year's clumps, not yet cut back:
//! gardeners leave susuki standing through the winter and cut it in late winter or early spring
//! (NC State Extension), and until then the clump is a fountain of dry, straw-colored leaves with
//! the year's first green blades at its heart, and the plumes stand over it on their stalks, open,
//! fluffy and silver-buff. That is how a moon-viewing corner looks on a spring night, and the
//! plumes against the moon are the tsukimi picture. `docs/research/2026-12-16-yozakura-and-tsukimi.md`
//! has the sources.
//!
//! Everything is built here at startup, as the meadow grass is (`grass.rs`): each clump has a
//! mesh of leaves and stalks drawn in vertex colors, and a mesh of plumes, each raceme a ribbon
//! cut from a drawn feather texture. Both carry the trees' wind attribute (r how far out, g a
//! phase per stalk or leaf), so they sway on `trees::SwayMaterial`, the same breeze as the trees
//! and the grass, and a single wind system can drive them later.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    pbr::ExtendedMaterial,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::bed::{Rng, smoothstep};

/// How many shapes of clump are built; the clumps reuse them turned and scaled.
const VARIANTS: u64 = 3;
/// Leaves per clump, and the share of them that are last year's, dry.
const LEAVES: usize = 200;
const DRY_SHARE: f32 = 0.72;
/// Flowering stalks per clump, and racemes per plume.
const STALKS: (usize, usize) = (14, 22);
const RACEMES: (usize, usize) = (14, 22);
/// Segments along a leaf and along a raceme.
const LEAF_SEGMENTS: usize = 8;
const RACEME_SEGMENTS: usize = 6;

/// Colors, linear: last year's leaves (straw, paler and grayer at the tips), the new blades,
/// and the stalks.
const DRY: Vec3 = Vec3::new(0.47, 0.37, 0.21);
const DRY_TIP: Vec3 = Vec3::new(0.58, 0.52, 0.40);
const FRESH: Vec3 = Vec3::new(0.10, 0.20, 0.035);
const STALK: Vec3 = Vec3::new(0.48, 0.38, 0.22);
/// The plumes' fibers, sRGB: silver with a little buff, as an open plume is in winter light.
const PLUME: [f32; 3] = [0.88, 0.85, 0.79];

/// One clump: where its crown is (on the ground), its yaw, scale and shape.
#[derive(Clone, Copy, Debug)]
pub struct Clump {
    pub at: Vec3,
    pub yaw: f32,
    pub scale: f32,
    pub variant: u64,
}

/// A mesh under construction: positions, normals, uvs, colors and the wind attribute.
#[derive(Default)]
struct Builder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    wind: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Builder {
    fn vertex(&mut self, p: Vec3, n: Vec3, uv: Vec2, color: Vec3, wind: Vec2) -> u32 {
        let i = self.positions.len() as u32;
        self.positions.push(p.to_array());
        self.normals.push(n.normalize_or(Vec3::Y).to_array());
        self.uvs.push(uv.to_array());
        self.colors.push(color.extend(1.0).to_array());
        self.wind.push([wind.x, wind.y, 0.0, 0.0]);
        i
    }

    /// Joins rows of `width` vertices each into quads.
    fn grid(&mut self, first: u32, rows: usize, width: usize) {
        for r in 0..rows - 1 {
            for c in 0..width - 1 {
                let a = first + (r * width + c) as u32;
                let b = a + 1;
                let d = a + width as u32;
                let e = d + 1;
                self.indices.extend_from_slice(&[a, d, b, b, d, e]);
            }
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_attribute(crate::trees::ATTRIBUTE_WIND, self.wind)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// A curve that starts at `root` heading `dir0` and bends toward `bend` (radians over its whole
/// length) in the vertical plane through `out`: the shape of an arching leaf or a nodding stalk.
fn arch(root: Vec3, out: Vec3, tilt0: f32, bend: f32, length: f32, s: f32) -> (Vec3, Vec3) {
    // Integrate the heading in closed form: the angle from vertical grows linearly with length.
    let steps = 24;
    let mut p = root;
    let mut dir = Vec3::Y;
    for k in 0..steps {
        let t = (k as f32 + 0.5) / steps as f32 * s;
        let a = tilt0 + bend * t;
        dir = Vec3::Y * a.cos() + out * a.sin();
        p += dir * (length * s / steps as f32);
    }
    if s == 0.0 {
        dir = Vec3::Y * tilt0.cos() + out * tilt0.sin();
    }
    (p, dir)
}

/// The leaves and stalks of one clump, and its plumes, in the clump's own frame (crown at the
/// origin, 1 m tall at scale 1).
fn clump_meshes(variant: u64) -> (Mesh, Mesh) {
    let mut rng = Rng::new(0x5A5A_u64.wrapping_add(variant * 7919));
    let mut leaves = Builder::default();
    let mut plumes = Builder::default();
    // Leaves: a fountain. Each rises from the crown, leans out and arches over; last year's are
    // long and many droop past horizontal, the new ones are short and stand up in the middle.
    for _ in 0..LEAVES {
        let dry = rng.unit() < DRY_SHARE;
        let phi = rng.range(0.0, std::f32::consts::TAU);
        let out = Vec3::new(phi.cos(), 0.0, phi.sin());
        let side = Vec3::Y.cross(out).normalize();
        let root = out * rng.range(0.0, 0.12) + side * rng.range(-0.04, 0.04);
        let (length, tilt0, bend, width) = if dry {
            (
                rng.range(0.6, 1.15),
                rng.range(0.04, 0.4),
                rng.range(0.9, 2.2),
                rng.range(0.010, 0.016),
            )
        } else {
            (
                rng.range(0.18, 0.42),
                rng.range(0.0, 0.25),
                rng.range(0.2, 0.7),
                rng.range(0.008, 0.011),
            )
        };
        let twist = rng.range(-1.2, 1.2);
        let phase = rng.unit();
        let tone = rng.range(0.8, 1.15);
        let first = leaves.positions.len() as u32;
        for k in 0..=LEAF_SEGMENTS {
            let s = k as f32 / LEAF_SEGMENTS as f32;
            let (p, dir) = arch(root, out, tilt0, bend, length, s);
            // Widest a third of the way up, to a point at the tip.
            let w = width * (0.55 + 1.3 * s).min(1.0) * (1.0 - smoothstep(0.35, 1.0, s)).max(0.04);
            let across = Quat::from_axis_angle(dir, twist * s) * side;
            // The blade folds a little along its midrib, so it catches light on two planes.
            let face = across.cross(dir).normalize();
            let fold = face * w * 0.25;
            let color = if dry {
                DRY.lerp(DRY_TIP, smoothstep(0.4, 1.0, s)) * tone
            } else {
                FRESH.lerp(FRESH * 1.5, s) * tone
            };
            // How far out it is, for the wind: the root stays, the tip moves most.
            let wind = Vec2::new((p.y.max(0.0) * 0.6 + s * 0.5).min(1.0), phase);
            for (c, off) in [(-1.0f32, -fold), (0.0, Vec3::ZERO), (1.0, -fold)] {
                let q = p + across * (w * 0.5 * c) + off;
                let normal = face + across * (c * 0.45);
                leaves.vertex(q, normal, Vec2::new(c * 0.5 + 0.5, s), color, wind);
            }
        }
        leaves.grid(first, LEAF_SEGMENTS + 1, 3);
    }
    // Stalks, each nodding under its plume, and the plume: racemes from the top few centimeters
    // of the stalk, splaying out and drooping like an opened whisk.
    let stalks = STALKS.0 + (rng.unit() * (STALKS.1 - STALKS.0) as f32) as usize;
    for _ in 0..stalks {
        let phi = rng.range(0.0, std::f32::consts::TAU);
        let out = Vec3::new(phi.cos(), 0.0, phi.sin());
        let root = out * rng.range(0.0, 0.06);
        let height = rng.range(1.2, 1.65);
        let tilt0 = rng.range(0.03, 0.22);
        let bend = rng.range(0.15, 0.55);
        let phase = rng.unit();
        let tone = rng.range(0.85, 1.1);
        // A thin tube, five sided.
        let sides = 5;
        let segs = 8;
        let first = leaves.positions.len() as u32;
        for k in 0..=segs {
            let s = k as f32 / segs as f32;
            let (p, dir) = arch(root, out, tilt0, bend, height, s);
            let r = 0.0028 * (1.0 - 0.5 * s);
            let a = dir.any_orthonormal_vector();
            let b = dir.cross(a);
            let wind = Vec2::new((p.y / 1.3).min(1.0), phase);
            for j in 0..=sides {
                let t = j as f32 / sides as f32 * std::f32::consts::TAU;
                let n = a * t.cos() + b * t.sin();
                leaves.vertex(
                    p + n * r,
                    n,
                    Vec2::new(j as f32 / sides as f32, s),
                    STALK * tone,
                    wind,
                );
            }
        }
        leaves.grid(first, segs + 1, sides + 1);
        let (top, axis) = arch(root, out, tilt0, bend, height, 1.0);
        let racemes = RACEMES.0 + (rng.unit() * (RACEMES.1 - RACEMES.0) as f32) as usize;
        let a = axis.any_orthonormal_vector();
        let b = axis.cross(a);
        // The plume's center, for its bent normals: the racemes light as one soft mass. The
        // whole plume nods the way its stalk leans.
        let center = top + axis * 0.08;
        let nod = (out + Vec3::Y * 0.1).normalize();
        for m in 0..racemes {
            let t = (m as f32 + rng.unit() * 0.6) / racemes as f32;
            let around = m as f32 * 2.399 + rng.range(-0.3, 0.3);
            let radial = a * around.cos() + b * around.sin();
            let start = top - axis * (0.12 * (1.0 - t));
            let length = rng.range(0.18, 0.28) * (0.8 + 0.2 * (1.0 - t));
            // Close along the axis, opening a little lower down; then the racemes curve over
            // the way the plume nods, the fluff weighing them down.
            let splay = rng.range(0.08, 0.3) + 0.25 * (1.0 - t);
            let droop = rng.range(0.6, 1.2);
            let width = rng.range(0.045, 0.06);
            let mut p = start;
            let first = plumes.positions.len() as u32;
            for k in 0..=RACEME_SEGMENTS {
                let s = k as f32 / RACEME_SEGMENTS as f32;
                let ang = splay * (1.0 + s);
                let dir = (axis * ang.cos() + radial * ang.sin() + nod * (droop * s * s)
                    - Vec3::Y * (0.5 * droop * s * s))
                    .normalize();
                if k > 0 {
                    p += dir * (length / RACEME_SEGMENTS as f32);
                }
                // The ribbon lies across the plume, so the plume reads broad from any side.
                let across = dir.cross(radial).normalize_or(a);
                let w = width * (0.5 + 0.5 * smoothstep(0.0, 0.3, s)) * (1.0 - 0.45 * s);
                let normal = (p - center).normalize_or(radial) + dir.cross(across) * 0.3;
                let wind = Vec2::new(1.0 + 0.18 * s, phase);
                for c in [-1.0f32, 1.0] {
                    plumes.vertex(
                        p + across * (w * 0.5 * c),
                        normal,
                        Vec2::new(c * 0.5 + 0.5, s),
                        Vec3::ONE,
                        wind,
                    );
                }
            }
            plumes.grid(first, RACEME_SEGMENTS + 1, 2);
        }
    }
    (leaves.mesh(), plumes.mesh())
}

/// The feather texture for one raceme: a thin rachis up the middle and fine fibers leaning out
/// and up from it, denser near the rachis, alpha-cut. Mipped so the fluff keeps its coverage
/// when it is a few pixels wide.
fn plume_texture() -> Image {
    const W: usize = 64;
    const H: usize = 256;
    let mut rng = Rng::new(77);
    let mut alpha = vec![0.0f32; W * H];
    let mut shade = vec![0.0f32; W * H];
    // Fibers: short strokes from the rachis outward and up, as the hairs on the spikelets are.
    for _ in 0..1600 {
        let y0 = rng.range(0.02, 0.98) * H as f32;
        let side = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
        let len = rng.range(0.55, 1.0) * W as f32 * 0.5;
        let angle = rng.range(0.35, 0.95);
        let (dx, dy) = (angle.sin() * side, angle.cos());
        let x0 = W as f32 * 0.5 + side * rng.range(0.0, 2.0);
        let thick = rng.range(0.5, 1.0);
        let lum = rng.range(0.85, 1.1);
        let steps = (len * 2.0) as usize;
        for k in 0..steps {
            let s = k as f32 / steps as f32;
            let x = x0 + dx * len * s;
            let y = y0 + dy * len * s * 1.6;
            let (xi, yi) = (x as i32, y as i32);
            for oy in -1..=1 {
                for ox in -1..=1 {
                    let (px, py) = (xi + ox, yi + oy);
                    if px < 0 || py < 0 || px >= W as i32 || py >= H as i32 {
                        continue;
                    }
                    let d = Vec2::new(px as f32 + 0.5 - x, py as f32 + 0.5 - y).length();
                    let cover = (thick - d * 0.6).clamp(0.0, 1.0) * (1.0 - 0.6 * s);
                    let c = py as usize * W + px as usize;
                    if cover > alpha[c] {
                        alpha[c] = cover;
                        shade[c] = lum * (0.82 + 0.18 * s);
                    }
                }
            }
        }
    }
    // The rachis, and fade the fluff out at both ends of the raceme.
    for y in 0..H {
        let v = y as f32 / H as f32;
        let ends = smoothstep(0.0, 0.05, v) * (1.0 - smoothstep(0.9, 1.0, v));
        for x in 0..W {
            let c = y * W + x;
            let d = (x as f32 + 0.5 - W as f32 * 0.5).abs();
            if d < 1.2 {
                alpha[c] = 1.0;
                shade[c] = 0.7;
            }
            alpha[c] *= ends.max(if d < 1.2 { 1.0 } else { 0.0 });
        }
    }
    let base: Vec<[f32; 4]> = (0..W * H)
        .map(|c| {
            let l = shade[c];
            [PLUME[0] * l, PLUME[1] * l, PLUME[2] * l, alpha[c]]
        })
        .collect();
    let coverage =
        |px: &[[f32; 4]]| px.iter().filter(|p| p[3] >= 0.5).count() as f32 / px.len() as f32;
    let want = coverage(&base);
    // Mips: average each 2x2, then scale alpha so the share of texels that pass the cut stays
    // what it is at full size (as `needles.rs` does for the pine).
    let mut levels = vec![base];
    let (mut w, mut h) = (W, H);
    while w > 1 && h > 1 {
        let prev = levels.last().unwrap();
        let (nw, nh) = (w / 2, h / 2);
        let mut next = vec![[0.0f32; 4]; nw * nh];
        for y in 0..nh {
            for x in 0..nw {
                let mut acc = [0.0f32; 4];
                let mut wsum = 0.0;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = prev[(y * 2 + dy) * w + x * 2 + dx];
                    // Color weighted by alpha, so the clear texels' black does not darken it.
                    for i in 0..3 {
                        acc[i] += p[i] * p[3];
                    }
                    acc[3] += p[3];
                    wsum += p[3];
                }
                for i in 0..3 {
                    acc[i] = if wsum > 0.0 { acc[i] / wsum } else { PLUME[i] };
                }
                acc[3] *= 0.25;
                next[y * nw + x] = acc;
            }
        }
        let (mut lo, mut hi) = (0.25f32, 8.0f32);
        for _ in 0..24 {
            let mid = (lo + hi) * 0.5;
            let c = next.iter().filter(|p| p[3] * mid >= 0.5).count() as f32 / next.len() as f32;
            if c < want {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        for p in &mut next {
            p[3] = (p[3] * hi).min(1.0);
        }
        levels.push(next);
        (w, h) = (nw, nh);
    }
    let count = levels.len() as u32;
    let mut data = Vec::new();
    for level in &levels {
        for p in level {
            for (i, v) in p.iter().enumerate() {
                // Color in sRGB, alpha linear.
                let v = if i < 3 {
                    v.clamp(0.0, 1.0).powf(1.0 / 2.2)
                } else {
                    v.clamp(0.0, 1.0)
                };
                data.push((v * 255.0 + 0.5) as u8);
            }
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: W as u32,
            height: H as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = count;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 4,
        ..default()
    });
    image
}

pub fn spawn_susuki(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<crate::trees::SwayMaterial>,
    clumps: &[Clump],
) {
    let sway = |base: StandardMaterial| ExtendedMaterial {
        base,
        extension: crate::trees::SwayExt::new(
            crate::wind::Plant::SUSUKI,
            &crate::wind::Wind::default(),
        ),
    };
    let leaf_mat = materials.add(sway(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.7,
        reflectance: 0.35,
        double_sided: true,
        cull_mode: None,
        // Dry leaves are thin and let a little light through; the new ones more.
        diffuse_transmission: 0.25,
        ..default()
    }));
    let plume_mat = materials.add(sway(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(images.add(plume_texture())),
        alpha_mode: AlphaMode::Mask(0.5),
        perceptual_roughness: 0.55,
        reflectance: 0.4,
        double_sided: true,
        cull_mode: None,
        // The fluff glows when the moon or the sun is behind it.
        diffuse_transmission: 0.55,
        ..default()
    }));
    let built: Vec<(Handle<Mesh>, Handle<Mesh>)> = (0..VARIANTS)
        .map(|v| {
            let (l, p) = clump_meshes(v);
            (meshes.add(l), meshes.add(p))
        })
        .collect();
    for c in clumps {
        let (leaves, plumes) = &built[(c.variant % VARIANTS) as usize];
        commands
            .spawn((
                Transform::from_translation(c.at)
                    .with_rotation(Quat::from_rotation_y(c.yaw))
                    .with_scale(Vec3::splat(c.scale)),
                Visibility::default(),
                Name::new("susuki"),
            ))
            .with_children(|clump| {
                clump.spawn((
                    Mesh3d(leaves.clone()),
                    MeshMaterial3d(leaf_mat.clone()),
                    crate::trees::Swept,
                    Name::new("susuki leaves"),
                ));
                clump.spawn((
                    Mesh3d(plumes.clone()),
                    MeshMaterial3d(plume_mat.clone()),
                    crate::trees::Swept,
                    Name::new("susuki plumes"),
                ));
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Triangles in each clump variant: leaves and stalks, then plumes.
    fn triangles() -> Vec<(usize, usize)> {
        (0..VARIANTS)
            .map(|v| {
                let (l, p) = clump_meshes(v);
                let n = |m: &Mesh| m.indices().map_or(0, |i| i.len() / 3);
                (n(&l), n(&p))
            })
            .collect()
    }

    /// The clumps stay a reasonable size, and the plume texture's mips keep the fluff.
    #[test]
    fn clumps_are_modest() {
        for (leaves, plumes) in triangles() {
            println!("susuki variant: {leaves} leaf and stalk triangles, {plumes} plume triangles");
            assert!(leaves < 10_000, "{leaves} leaf triangles");
            assert!(plumes < 7_000, "{plumes} plume triangles");
        }
        let img = plume_texture();
        assert!(img.texture_descriptor.mip_level_count >= 6);
    }

    /// Writes a clump's meshes as OBJ and the feather texture's top level as raw RGBA, for a
    /// look in Blender without the game: `cargo test dump_susuki -- --ignored`.
    #[test]
    #[ignore]
    fn dump_susuki() {
        use bevy::mesh::VertexAttributeValues as V;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../preview");
        std::fs::create_dir_all(&dir).unwrap();
        let (leaves, plumes) = clump_meshes(0);
        for (name, m) in [("leaves", &leaves), ("plumes", &plumes)] {
            let mut out = String::new();
            let (Some(V::Float32x3(p)), Some(V::Float32x4(c)), Some(V::Float32x2(uv))) = (
                m.attribute(Mesh::ATTRIBUTE_POSITION),
                m.attribute(Mesh::ATTRIBUTE_COLOR),
                m.attribute(Mesh::ATTRIBUTE_UV_0),
            ) else {
                panic!("attributes")
            };
            for (p, c) in p.iter().zip(c) {
                out += &format!(
                    "v {} {} {} {} {} {}
",
                    p[0], -p[2], p[1], c[0], c[1], c[2]
                );
            }
            for t in uv {
                out += &format!(
                    "vt {} {}
",
                    t[0],
                    1.0 - t[1]
                );
            }
            let idx: Vec<usize> = m.indices().unwrap().iter().collect();
            for f in idx.chunks(3) {
                out += &format!(
                    "f {}/{} {}/{} {}/{}
",
                    f[0] + 1,
                    f[0] + 1,
                    f[1] + 1,
                    f[1] + 1,
                    f[2] + 1,
                    f[2] + 1
                );
            }
            std::fs::write(dir.join(format!("susuki_{name}.obj")), out).unwrap();
        }
        let img = plume_texture();
        let n = 64 * 256 * 4;
        std::fs::write(
            dir.join("plume_64x256.rgba"),
            &img.data.as_ref().unwrap()[..n],
        )
        .unwrap();
    }
}
