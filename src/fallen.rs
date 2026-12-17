//! Fallen leaves in autumn (`--season autumn`): momiji and cherry leaves lying on the lawn, the
//! moss, the raked gravel and the koi pond's still water, thickest under the trees they fell
//! from. The leaves still falling, and the ones the river carries, are the petal system's
//! (`petals.rs`, dressed as leaves by `seasons.rs`).
//!
//! One mesh, built once: each leaf is a card of 2 x 3 vertices cut from a 2x2 atlas of single
//! leaves (`tools/seasons_atlases.py`), its edges curled up as a drying leaf's do, tilted a few
//! degrees, and laid on the surface under it. In Kyoto's moss gardens the leaves are left where
//! they fall for the season, and gather in hollows and along edges; the research note
//! (`docs/research/2026-12-16-seasons.md`) has the photographs.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::bed::{Bed, Rng, smoothstep};
use crate::seasons::Season;

/// Leaves tried, and the most kept.
const TRIES: usize = 120_000;
const MAX_LEAVES: usize = 12_000;
/// A leaf's length, meters (momiji 5 to 8 cm across, cherry leaves 8 to 12 cm long).
const LENGTH: (f32, f32) = (0.06, 0.1);

/// The fallen leaves' entity, shown only in autumn.
#[derive(Component)]
pub struct FallenLeaves;

struct Card {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Card {
    /// One leaf at `at`, turned `yaw`, tilted toward `tilt`, `len` long, curled by `curl`,
    /// showing atlas `cell` (0 and 1 momiji, 2 and 3 cherry).
    fn leaf(&mut self, at: Vec3, yaw: f32, tilt: Vec2, len: f32, curl: f32, cell: u32) {
        let first = self.positions.len() as u32;
        let rot = Quat::from_rotation_y(yaw);
        let tilt = Quat::from_rotation_x(tilt.x) * Quat::from_rotation_z(tilt.y);
        let (cu, cv) = ((cell % 2) as f32 * 0.5, (cell / 2) as f32 * 0.5);
        for j in 0..2 {
            for i in 0..3 {
                let u = i as f32 * 0.5;
                let v = j as f32;
                // The atlas cell is square; the stem sits at its top (v 0).
                let local = Vec3::new(
                    (u - 0.5) * len,
                    curl * len * (u - 0.5).abs() * 2.0,
                    (v - 0.35) * len,
                );
                let p = at + rot * (tilt * local);
                let n = rot * (tilt * Vec3::new(-(u - 0.5) * curl * 2.0, 1.0, 0.0).normalize());
                self.positions.push(p.to_array());
                self.normals.push(n.to_array());
                self.uvs.push([cu + u * 0.5, cv + v * 0.5]);
            }
        }
        for i in 0..2u32 {
            let a = first + i;
            self.indices
                .extend_from_slice(&[a, a + 3, a + 1, a + 1, a + 3, a + 4]);
        }
    }
}

/// Where the leaves fell from: (crown center on the ground, radius, momiji or not, weight).
fn sources(bed: &Bed) -> Vec<(Vec2, f32, bool, f32)> {
    let mut out: Vec<(Vec2, f32, bool, f32)> = crate::trees::layout(bed)
        .iter()
        .map(|t| {
            // The crown leans out over the water; its leaves land mostly under it.
            let c = t.base.xz() + t.toward * 1.6 * t.scale / 0.5;
            (c, 2.6 * t.scale / 0.5, false, 1.0)
        })
        .collect();
    for (at, _, _, scale) in crate::scenery::maple_spots(bed) {
        out.push((at.xz(), 2.4 * scale / 0.65, true, 1.6));
    }
    out
}

/// Builds the leaves; `gravel` is the raked gravel's rest height, if there is a dry garden.
pub fn build(bed: &Bed, gravel: Option<f32>) -> (Mesh, usize) {
    let noise = crate::trees::land_noise();
    let shape = Bed::shape();
    let from = sources(bed);
    let mut rng = Rng::new(4410);
    let mut card = Card {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
    };
    let (x0, x1) = (-6.0, bed.length() + 6.0);
    let (z0, z1) = (-6.0, bed.width() + 6.0);
    let mut kept = 0;
    for _ in 0..TRIES {
        if kept == MAX_LEAVES {
            break;
        }
        let p = Vec2::new(rng.range(x0, x1), rng.range(z0, z1));
        // A thin scatter everywhere, the wind's share, and a carpet under each crown.
        let mut want = 0.04;
        let mut momiji = 0.0;
        for &(c, r, maple, w) in &from {
            let d = p.distance(c) / r;
            let k = w * (1.0 - smoothstep(0.3, 1.25, d));
            want += k;
            if maple {
                momiji += k;
            }
        }
        // Leaves drift into the hollows and lie in loose windrows.
        let drift = 0.6 + 0.8 * (noise.fbm(p.x * 0.9 + 17.0, p.y * 0.9, 2) * 0.5 + 0.5);
        if rng.range(0.0, 1.4) > want * drift {
            continue;
        }
        let strip = (0.0..bed.length()).contains(&p.x) && (0.0..bed.width()).contains(&p.y);
        if strip && (p.y - shape.center_z(p.x)).abs() < shape.half_width(p.x) * 1.15 {
            // The river carries its own (`petals.rs`).
            continue;
        }
        let ground = crate::trees::ground_at(bed, &noise, p.x, p.y);
        let uv = crate::scenery::garden_uv(p.x, p.y);
        let on_gravel = gravel.filter(|_| {
            (0.0..crate::scenery::GARDEN_U).contains(&uv.x)
                && (0.0..crate::scenery::GARDEN_V).contains(&uv.y)
        });
        let (y, tilt, curl) = if let Some(water) = crate::pond::still_water(bed, p.x, p.y, ground) {
            // Afloat: flat on the water, curled a little more.
            (water + 0.003, Vec2::ZERO, rng.range(0.08, 0.16))
        } else if let Some(g) = on_gravel {
            // On the gravel's crests, a sparse few: the garden is raked.
            if rng.range(0.0, 1.0) < 0.55 {
                continue;
            }
            (
                g + 0.012,
                Vec2::new(rng.range(-0.15, 0.15), rng.range(-0.15, 0.15)),
                rng.range(0.05, 0.14),
            )
        } else {
            // A little proud of the ground: the drawn ground is the bed's triangles, which lie a
            // few millimeters off its bilinear sample on a slope.
            (
                ground + 0.014,
                Vec2::new(rng.range(-0.25, 0.25), rng.range(-0.25, 0.25)),
                rng.range(0.04, 0.16),
            )
        };
        let maple = rng.range(0.0, want.max(1e-3)) < momiji;
        let cell = if maple { 0 } else { 2 } + u32::from(rng.range(0.0, 1.0) < 0.35);
        let len = rng.range(LENGTH.0, LENGTH.1) * if maple { 0.8 } else { 1.0 };
        card.leaf(
            Vec3::new(p.x, y, p.y),
            rng.range(0.0, std::f32::consts::TAU),
            tilt,
            len,
            curl,
            cell,
        );
        kept += 1;
    }
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, card.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, card.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, card.uvs)
    .with_inserted_indices(Indices::U32(card.indices));
    (mesh, kept)
}

/// Lays the leaves once the dry garden's gravel exists, hidden until autumn.
pub fn spawn_fallen(
    mut commands: Commands,
    river: Res<crate::River>,
    gravel: Option<Res<crate::gravel::Gravel>>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    *done = true;
    let (mesh, kept) = build(&river.bed, gravel.map(|g| g.surface()));
    info!("fallen leaves: {kept}");
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(assets.load("textures/koyo_litter.png")),
        alpha_mode: AlphaMode::Mask(0.5),
        double_sided: true,
        cull_mode: None,
        perceptual_roughness: 0.65,
        reflectance: 0.35,
        diffuse_transmission: 0.25,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(material),
        Transform::IDENTITY,
        Visibility::Hidden,
        FallenLeaves,
        bevy::light::NotShadowCaster,
        crate::reflect::unreflected(),
        // Leaves lying in the snow would be swapped to a snow material; they are hidden then.
        crate::trees::Swept,
        crate::seasons::NoSnow,
        Name::new("fallen leaves"),
    ));
}

/// Shows the leaves in autumn only.
pub fn show_fallen(
    settings: Res<crate::panel::Settings>,
    mut leaves: Query<&mut Visibility, With<FallenLeaves>>,
) {
    let want = if settings.season == Season::Autumn {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut v in &mut leaves {
        if *v != want {
            *v = want;
        }
    }
}
