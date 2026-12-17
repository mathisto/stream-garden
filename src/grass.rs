//! Grass on the meadow: tapered blades built once at startup in chunk meshes, swaying in the
//! garden's one wind (`src/wind.rs`) through the wind attribute (`trees::SwayMaterial`): each
//! blade bends over by a share of its height and keeps its length, so gust fronts show as waves
//! running across the lawn.
//!
//! Blades grow thickest near the water and thin out with distance, where the ground's own
//! texture carries the look. None grow in the channel, on the garden's terrace or its edge, or in the pond.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::VisibilityRange,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    pbr::ExtendedMaterial,
    prelude::*,
};

use crate::bed::{Bed, Rng};

/// Chunk size, meters: each chunk is one mesh, so the camera can cull the ones behind it.
const CHUNK: f32 = 4.0;
/// How far from the strip the meadow grass reaches, meters.
const REACH: f32 = 10.0;
/// Tufts per square meter next to the water, and at the far edge; each tuft is `TUFT` blades.
const DENSITY_NEAR: f32 = 170.0;
const DENSITY_FAR: f32 = 25.0;
const TUFT: usize = 3;

/// Past this distance from the camera (meters, with a dithered handover over `LOD_FADE`) a chunk
/// swaps to its sparse copy, which keeps one tuft in `1 / LOD_KEEP`.
const LOD_NEAR: f32 = 16.0;
const LOD_FADE: f32 = 4.0;
const LOD_KEEP: f32 = 0.3;

/// One blade: a tapered strip of `SEGMENTS` quads ending in a point.
const SEGMENTS: usize = 3;

struct Blades {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    wind: Vec<[f32; 4]>,
    indices: Vec<u32>,
    /// Blade width multiplier: the sparse far copy uses wider blades to keep its cover.
    widen: f32,
}

impl Blades {
    fn new() -> Self {
        Self {
            positions: Vec::new(),
            normals: Vec::new(),
            colors: Vec::new(),
            wind: Vec::new(),
            indices: Vec::new(),
            widen: 1.0,
        }
    }

    fn blade(&mut self, rng: &mut Rng, root: Vec3, height: f32, tint: Vec3) {
        let yaw = rng.range(0.0, std::f32::consts::TAU);
        let side = Vec3::new(yaw.cos(), 0.0, yaw.sin());
        let face = Vec3::new(-yaw.sin(), 0.0, yaw.cos());
        let lean = face * rng.range(0.05, 0.35) * height;
        let width = rng.range(0.012, 0.022) * self.widen;
        let phase = rng.range(0.0, 1.0);
        let base = self.positions.len() as u32;
        // Lit mostly from above: a blade's normal leans toward the sky so thin blades do not
        // go dark edge-on to the sun. Across the blade it turns out toward each edge, as a real
        // blade is folded along its midrib, so the light grades across it and it reads round
        // instead of as a flat ribbon (the trick of Ghost of Tsushima's grass, GDC 2021).
        let up = face * 0.35 + Vec3::Y;
        for s in 0..=SEGMENTS {
            let t = s as f32 / SEGMENTS as f32;
            let center = root + Vec3::Y * (height * t) + lean * t * t;
            let half = width * (1.0 - t * 0.85) * 0.5;
            // Darker at the root, deep in the sward; the tip a little yellower, where the blade
            // is thinnest and oldest.
            let shade =
                tint * (0.55 + 0.6 * t) * Vec3::new(1.0 + 0.12 * t, 1.0 + 0.05 * t, 1.0 - 0.1 * t);
            for k in [-1.0f32, 1.0] {
                self.positions.push((center + side * half * k).to_array());
                self.normals
                    .push((up + side * k * 0.6).normalize().to_array());
                self.colors.push([shade.x, shade.y, shade.z, 1.0]);
                // r: height along the blade, g: phase, b: the blade's height (m), so the shader
                // can bend it over without stretching it.
                self.wind.push([t, phase, height, 1.0]);
            }
        }
        for s in 0..SEGMENTS as u32 {
            let a = base + s * 2;
            self.indices
                .extend_from_slice(&[a, a + 1, a + 2, a + 1, a + 3, a + 2]);
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_attribute(crate::trees::ATTRIBUTE_WIND, self.wind)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// The blades' greens: fresh spring grass, and the warmer, drier patches. The green has the
/// balance of the ColorChecker's Foliage patch (linear red/green 0.6, blue/green 0.3), measured
/// leaf color, at a luminance of 0.22, inside the 0.2 to 0.25 that albedo charts give short green
/// grass. It was (0.2, 0.32, 0.07): with too little blue, lemon in the sun, and a quarter too
/// bright.
const GREEN: Vec3 = Vec3::new(0.155, 0.255, 0.075);
const DRY: Vec3 = Vec3::new(0.3, 0.31, 0.11);
/// The ground's shade of the blades' tint: under thick grass it is their root shade (`Blades::blade`
/// shades a blade from 0.55 at the root to 1.15 at the tip), so the gaps read as depth in the
/// canopy; past the blades' reach it is their average.
const ROOT_SHADE: f32 = 0.55;
const CANOPY_SHADE: f32 = 0.85;

/// What the ground needs to know to match the grass on it: the blades' patch noise and the
/// spots worn bare.
pub struct Meadow {
    patch: crate::bed::ValueNoise,
    clear: Vec<(Vec2, f32)>,
}

impl Meadow {
    pub fn new(bed: &Bed) -> Self {
        let mut clear = crate::scenery::stepping_stones(bed);
        // The pavilion's earth floor, worn bare under its roof.
        if let Some((at, _)) = crate::pond::azumaya_spot(bed) {
            clear.push((at.xz(), crate::pond::AZUMAYA_HALF * 1.25));
        }
        Self {
            patch: crate::bed::ValueNoise::new(31),
            clear,
        }
    }

    /// 0 for fresh green, 1 for the driest patches.
    /// How far toward `DRY` the grass is here. In spring most of a meadow is green, with a few
    /// patches drier on thin soil; centered on 0.5, the whole meadow was half dry, yellow-green.
    fn dryness(&self, x: f32, z: f32) -> f32 {
        let n = self.patch.fbm(x * 0.35, z * 0.35, 3) * 0.5 + 0.5;
        0.15 + 0.6 * crate::bed::smoothstep(0.5, 0.8, n)
    }

    /// The ground here: the albedo of grass ground, how much of it is not bare (0 on the steep
    /// cut bank and worn spots, 1 elsewhere: the caller blends toward its own soil by it), and
    /// how much of what is not bare is moss rather than grass.
    pub fn ground(&self, bed: &Bed, x: f32, z: f32) -> (Vec3, f32, f32) {
        let tint = GREEN.lerp(DRY, self.dryness(x, z));
        let inside = (-REACH..bed.length() + REACH).contains(&x)
            && (-REACH..bed.width() + REACH).contains(&z);
        let thick = if inside {
            density(bed, &self.clear, x, z) / DENSITY_NEAR
        } else {
            0.0
        };
        let grass = tint * (CANOPY_SHADE + (ROOT_SHADE - CANOPY_SHADE) * thick);
        let moss = bed
            .terraces
            .iter()
            .map(|t| {
                let edge = terrace_edge(t);
                crate::bed::smoothstep(edge - 0.15, edge, t.weight(x, z))
            })
            .fold(0.0f32, f32::max);
        let (bank, worn) = bare(bed, &self.clear, x, z);
        (grass, bank * worn, moss)
    }
}

/// Tufts per square meter where grass grows unhindered: thickest by the water.
fn profile(bed: &Bed, x: f32, z: f32) -> f32 {
    let shape = Bed::shape();
    let xc = x.clamp(0.0, bed.length());
    let from_water = (z - shape.center_z(xc)).abs() - shape.half_width(xc);
    let near = 1.0 - crate::bed::smoothstep(2.0, REACH, from_water);
    DENSITY_FAR + (DENSITY_NEAR - DENSITY_FAR) * near
}

/// Where grass may grow, and how thick: 0 for none.
fn density(bed: &Bed, clear: &[(Vec2, f32)], x: f32, z: f32) -> f32 {
    cover(bed, clear, x, z) * profile(bed, x, z)
}

/// The terrace weight past which no grass grows: the garden's pad, and the pond.
fn terrace_edge(t: &crate::bed::Terrace) -> f32 {
    if t.sink > 0.0 { 0.28 } else { 0.6 }
}

/// How bare the ground is, as two factors from 0 (bare) to 1: the river's cut bank, whose lower
/// half is too steep for grass, and the wear round each stepping stone.
fn bare(bed: &Bed, clear: &[(Vec2, f32)], x: f32, z: f32) -> (f32, f32) {
    let shape = Bed::shape();
    let xc = x.clamp(0.0, bed.length());
    let across = (z - shape.center_z(xc)).abs() / shape.half_width(xc);
    // Ragged where the bank begins, so the grass edge is not a line.
    let bank = if across < 1.25 {
        0.0
    } else {
        crate::bed::smoothstep(1.25, 1.6, across)
    };
    // Past either end of the strip the land closes over the channel within a few meters
    // (`render::surroundings_height`), and the meadow grows over it. Measured across the
    // channel at the strip's end alone, the bare bank ran on up the hill to the horizon, a
    // dirt road where the stream should begin.
    let beyond = (-x).max(x - bed.length()).max(0.0);
    let bank = bank.max(crate::bed::smoothstep(0.5, 3.0, beyond));
    // Bare at each stepping stone, and worn thin for a stride around it, so the path shows.
    let gap = clear
        .iter()
        .map(|(c, r)| c.distance(Vec2::new(x, z)) - r)
        .fold(f32::MAX, f32::min);
    let worn = if gap < 0.04 {
        0.0
    } else {
        0.15 + 0.85 * crate::bed::smoothstep(0.04, 0.45, gap)
    };
    (bank, worn)
}

/// How much grass the ground carries here, 0 to 1, before it thins away from the water.
fn cover(bed: &Bed, clear: &[(Vec2, f32)], x: f32, z: f32) -> f32 {
    // Not on the garden's pad, nor in the pond.
    if bed
        .terraces
        .iter()
        .any(|t| t.weight(x, z) > terrace_edge(t))
    {
        return 0.0;
    }
    let (bank, worn) = bare(bed, clear, x, z);
    bank * worn
}

pub fn spawn_grass(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<crate::trees::SwayMaterial>,
    bed: &Bed,
) {
    let noise = crate::trees::land_noise();
    let meadow = Meadow::new(bed);
    let clear = &meadow.clear;
    let material = materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.75,
            reflectance: 0.35,
            double_sided: true,
            cull_mode: None,
            // Light through the blades when the sun is behind them.
            diffuse_transmission: 0.3,
            ..default()
        },
        extension: crate::trees::SwayExt::new(
            crate::wind::Plant::GRASS,
            &crate::wind::Wind::default(),
        ),
    });
    let (x0, x1) = (-REACH, bed.length() + REACH);
    let (z0, z1) = (-REACH, bed.width() + REACH);
    let mut rng = Rng::new(2024);
    let mut total = 0usize;
    let mut cz = z0;
    while cz < z1 {
        let mut cx = x0;
        while cx < x1 {
            let mut blades = Blades::new();
            let mut sparse = Blades {
                widen: 1.7,
                ..Blades::new()
            };
            // Jittered grid at the densest spacing; each point keeps a blade with the local
            // density's share.
            let step = 1.0 / DENSITY_NEAR.sqrt();
            let mid = Vec2::new(cx + CHUNK * 0.5, cz + CHUNK * 0.5);
            let n = (CHUNK / step) as usize;
            for j in 0..n {
                for i in 0..n {
                    let x = cx + (i as f32 + rng.range(0.0, 1.0)) * step;
                    let z = cz + (j as f32 + rng.range(0.0, 1.0)) * step;
                    let d = density(bed, clear, x, z);
                    if d <= 0.0 || rng.range(0.0, DENSITY_NEAR) > d {
                        continue;
                    }
                    let y = crate::trees::ground_at(bed, &noise, x, z) - 0.01;
                    let keep = rng.range(0.0, 1.0) < LOD_KEEP;
                    let p = meadow.dryness(x, z);
                    // Fresh spring green, warmer and drier in patches; tall tufts here and there.
                    let tint = GREEN.lerp(DRY, p) * rng.range(0.85, 1.15);
                    let tall = 0.7 + 0.8 * p;
                    for _ in 0..TUFT {
                        // Chunk-local, so the chunk's transform is where visibility ranges measure from.
                        let root = Vec3::new(
                            x + rng.range(-0.025, 0.025) - mid.x,
                            y,
                            z + rng.range(-0.025, 0.025) - mid.y,
                        );
                        let height = rng.range(0.06, 0.15) * tall;
                        let mut twin = rng.clone();
                        blades.blade(&mut rng, root, height, tint);
                        if keep {
                            sparse.blade(&mut twin, root, height, tint);
                        }
                    }
                }
            }
            if !blades.indices.is_empty() {
                total += blades.indices.len() / (6 * SEGMENTS * TUFT);
                let at = Transform::from_xyz(mid.x, 0.0, mid.y);
                commands.spawn((
                    Mesh3d(meshes.add(blades.mesh())),
                    MeshMaterial3d(material.clone()),
                    at,
                    VisibilityRange {
                        start_margin: 0.0..0.0,
                        end_margin: LOD_NEAR..LOD_NEAR + LOD_FADE,
                        use_aabb: false,
                    },
                    NotShadowCaster,
                    crate::trees::Swept,
                    crate::reflect::unreflected(),
                    Name::new("grass"),
                ));
                if !sparse.indices.is_empty() {
                    commands.spawn((
                        Mesh3d(meshes.add(sparse.mesh())),
                        MeshMaterial3d(material.clone()),
                        at,
                        VisibilityRange {
                            start_margin: LOD_NEAR..LOD_NEAR + LOD_FADE,
                            end_margin: f32::MAX..f32::MAX,
                            use_aabb: false,
                        },
                        NotShadowCaster,
                        crate::trees::Swept,
                        crate::reflect::unreflected(),
                        Name::new("grass, far"),
                    ));
                }
            }
            cx += CHUNK;
        }
        cz += CHUNK;
    }
    info!("grass: {total} tufts of {TUFT}");
}

#[cfg(test)]
mod probe {
    use super::*;

    /// Prints grass density and ground slope across camera 1's right-hand bank:
    /// `cargo test grass_bank_probe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn grass_bank_probe() {
        let mut bed = Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            crate::trees::ground_at(b, &noise, x, z)
        });
        for t in crate::pond::terraces() {
            bed.add_terrace(t, |b, x, z| crate::trees::ground_at(b, &noise, x, z));
        }
        let clear = crate::scenery::stepping_stones(&bed);
        let shape = Bed::shape();
        for x in [bed.length() - 9.0, bed.length() - 6.0, bed.length() - 4.0] {
            println!("x {x:.1}");
            for d10 in (0..=30).step_by(3) {
                let d = d10 as f32 / 10.0;
                let z = shape.center_z(x) - (shape.half_width(x) + d);
                let y = crate::trees::ground_at(&bed, &noise, x, z);
                let e = 0.05;
                let gx = crate::trees::ground_at(&bed, &noise, x + e, z)
                    - crate::trees::ground_at(&bed, &noise, x - e, z);
                let gz = crate::trees::ground_at(&bed, &noise, x, z + e)
                    - crate::trees::ground_at(&bed, &noise, x, z - e);
                let slope = (Vec2::new(gx, gz).length() / (2.0 * e)).atan().to_degrees();
                let tw = bed
                    .terraces
                    .iter()
                    .map(|t| t.weight(x, z))
                    .fold(0.0f32, f32::max);
                println!(
                    "  +{d:.1} m  y {y:.2}  slope {slope:4.0}  terrace {tw:.2}  density {:5.1}",
                    density(&bed, &clear, x, z)
                );
            }
        }
    }
}
