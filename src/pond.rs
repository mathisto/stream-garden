//! A koi pond on the far bank, under the sakura: a basin graded into the meadow, still water
//! that mirrors the sky, a ring of rim stones and lily pads. The koi are in `koi.rs`.
//!
//! The basin is two terraces (`bed::Terrace`): a level pad, then a bowl sunk into it. The ground
//! mesh draws the bowl; the water is a flat sheet at the rim's level, and the ground occludes it
//! wherever the bowl's walls rise above it.

use bevy::{
    asset::RenderAssetUsages,
    gltf::GltfAssetLabel,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::bed::{Bed, Rng, Terrace};

/// The pond: `LEN` meters along the river from `X0`, `DEPTH` meters deep, starting `BACK` meters
/// past the water's edge on the far bank.
const X0: f32 = 4.3;
const LEN: f32 = 3.0;
const DEPTH: f32 = 1.9;
const BACK: f32 = 3.1;
const SIDE: f32 = 1.0;
/// How far the water stands below the pad around it.
const FREEBOARD: f32 = 0.07;

/// The level pad and the basin sunk into it, in the order to grade them.
pub fn terraces() -> [Terrace; 2] {
    let pad = Terrace {
        x0: X0 - 0.7,
        len: LEN + 1.4,
        side: SIDE,
        back: BACK - 0.7,
        depth: DEPTH + 1.4,
        margin: 1.8,
        sink: 0.0,
        level: 0.0,
        wobble: 0.0,
    };
    let basin = Terrace {
        x0: X0 + 0.4,
        len: LEN - 0.8,
        side: SIDE,
        back: BACK + 0.4,
        depth: DEPTH - 0.8,
        margin: 0.9,
        sink: 0.42,
        level: 0.0,
        wobble: 0.16,
    };
    [pad, basin]
}

/// The pond's basin and its water level, once the bed has been graded.
pub(crate) fn basin(bed: &Bed) -> Option<(Terrace, f32)> {
    let [pad, basin] = terraces();
    let find = |t: &Terrace| {
        bed.terraces
            .iter()
            .find(|b| b.x0 == t.x0 && b.back == t.back)
            .copied()
    };
    let (pad, basin) = (find(&pad)?, find(&basin)?);
    Some((basin, pad.level - FREEBOARD))
}

pub(crate) fn world(t: &Terrace, u: f32, v: f32, y: f32) -> Vec3 {
    let (x, y, z) = t.point(u, v, y);
    Vec3::new(x, y, z)
}

/// Standing on the pond's downstream side, looking across the water toward the river and the
/// trees: (eye, target).
pub fn pond_view(bed: &Bed) -> (Vec3, Vec3) {
    let Some((basin, water)) = basin(bed) else {
        return (Vec3::new(6.0, 4.0, 12.0), Vec3::new(6.0, 0.0, 4.0));
    };
    let eye = world(&basin, basin.len + 2.2, basin.depth + 1.0, water + 1.55);
    let target = world(&basin, basin.len * 0.35, basin.depth * 0.2, water - 0.25);
    (eye, target)
}

/// The pond's surface height at (x, z) where the pond's water covers the ground, for things that
/// come to rest on it (petals); `ground` is the ground height there.
pub fn still_water(bed: &Bed, x: f32, z: f32, ground: f32) -> Option<f32> {
    let (basin, water) = basin(bed)?;
    (basin.weight(x, z) > 0.0 && ground < water).then_some(water)
}

/// Where the shishi-odoshi stands: on the pad at the pond's river side, its rocker (local +X,
/// the mouth) reaching out over the water, side-on to the pond's viewpoint. Also the water level.
pub fn shishi_frame(bed: &Bed) -> Option<(Transform, f32)> {
    let (basin, water) = basin(bed)?;
    let noise = crate::trees::land_noise();
    // Behind the rim stones (`spawn_pond` rings them at 0.55 of the margin), on the level pad.
    let (u, v) = (basin.len * 0.5, -0.72);
    let mut at = world(&basin, u, v, 0.0);
    at.y = crate::trees::ground_at(bed, &noise, at.x, at.z).max(water + 0.05);
    let d = (world(&basin, u, v + 1.0, 0.0) - world(&basin, u, v, 0.0))
        .xz()
        .normalize_or(Vec2::X);
    Some((
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y(f32::atan2(-d.y, d.x))),
        water,
    ))
}

/// The middle of the pond's water and its level, for things that gather over it.
pub fn pond_center(bed: &Bed) -> Option<(Vec3, f32)> {
    let (basin, water) = basin(bed)?;
    Some((
        world(&basin, basin.len * 0.5, basin.depth * 0.5, water),
        water,
    ))
}

#[derive(Resource)]
pub struct PondFrame {
    pub(crate) basin: Terrace,
    pub(crate) water: f32,
}

pub fn spawn_pond(
    commands: &mut Commands,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    rock_mats: &mut crate::render::RockMaterials,
    lib: &crate::rocks::RockLibrary,
    bed: &Bed,
) {
    let Some((basin, water)) = basin(bed) else {
        warn!("pond: the bed has no pond terraces");
        return;
    };
    info!(
        "koi pond: water at {water:.2} m, floor {:.2} m",
        basin.level
    );

    // The water: rings of vertices out to a ring inside the rim stones, which hide its edge.
    // Each vertex carries in `uv.x` how deep the water is there (the ground's depth below the
    // surface, meters), which the shader reads to calm the ripples toward the shore.
    let noise = crate::trees::land_noise();
    let rim = basin.margin * 0.55;
    let ring = 96usize;
    let center = world(&basin, basin.len * 0.5, basin.depth * 0.5, water);
    // Where the bank dips below the water past the stones, the sheet would end on its own
    // straight edge in plain view: push each edge point outward until the ground rises out of
    // the water, so the waterline is the shore's own contour and the sheet ends under the bank.
    let edge: Vec<Vec3> = (0..ring)
        .map(|n| {
            let (u, v) = rounded_rect(&basin, rim + 0.22, n as f32 / ring as f32);
            let at = Vec2::new(u, v);
            let core = Vec2::new(u.clamp(0.0, basin.len), v.clamp(0.0, basin.depth));
            let out = (at - core).normalize_or(Vec2::Y);
            let mut s = 0.0;
            while s < 1.2 {
                let q = world(&basin, at.x + out.x * s, at.y + out.y * s, water);
                if crate::trees::ground_at(bed, &noise, q.x, q.z) > water + 0.04 {
                    break;
                }
                s += 0.05;
            }
            let q = at + out * (s + 0.05);
            world(&basin, q.x, q.y, water)
        })
        .collect();
    // Fractions of the way from the middle to the edge: finer near the shore, where the depth
    // changes fastest.
    const REACH: [f32; 7] = [0.3, 0.55, 0.75, 0.87, 0.94, 0.98, 1.0];
    let shallows =
        |p: Vec3| (water - crate::trees::ground_at(bed, &noise, p.x, p.z)).clamp(0.0, 1.0);
    let mut positions = vec![center.to_array()];
    let mut depths = vec![[shallows(center), 0.0]];
    for f in REACH {
        for e in &edge {
            let p = center.lerp(*e, f);
            positions.push(p.to_array());
            depths.push([shallows(p), 0.0]);
        }
    }
    let mut indices = Vec::new();
    for n in 0..ring as u32 {
        indices.extend_from_slice(&[0, 1 + n, 1 + (n + 1) % ring as u32]);
    }
    for r in 0..REACH.len() as u32 - 1 {
        let (inner, outer) = (1 + r * ring as u32, 1 + (r + 1) * ring as u32);
        for n in 0..ring as u32 {
            let m = (n + 1) % ring as u32;
            indices.extend_from_slice(&[
                inner + n,
                outer + n,
                outer + m,
                inner + n,
                outer + m,
                inner + m,
            ]);
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    let sheet = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, depths)
    .with_inserted_indices(Indices::U32(indices));
    let water_mat = materials.add(StandardMaterial {
        // The base color is the albedo of the water's own scattered light, the "veil" that the
        // lit surface shows where the column is too deep to see through (`pond.wesl`): a dark
        // green, since a pond's body scatters little. The transmission is only a request:
        // `specular_transmission > 0` puts the sheet in Bevy's transmissive pass, after the
        // opaque one, with a copy of the frame to read. The shader zeroes it and refracts and
        // dims the copy itself, by the depth of the water behind each pixel.
        base_color: Color::srgb(0.07, 0.17, 0.09),
        perceptual_roughness: 0.05,
        // Only until `reflect.rs` swaps in the mirrored material, which reflects the banks and
        // trees at water's true 2% and sets this to zero. The environment map alone holds only
        // the open sky, and at 2% the pond went a milky sky blue, so this stands in (F0 0.64%).
        reflectance: 0.2,
        specular_transmission: 0.95,
        diffuse_transmission: 0.0,
        thickness: 0.0,
        ior: 1.33,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(sheet)),
        MeshMaterial3d(water_mat),
        NotShadowCaster,
        Name::new("pond water"),
        // Reflects through `reflect.rs`'s mirror camera once that exists.
        crate::reflect::PondSurface {
            level: water,
            center,
            radius: 0.5 * (basin.len + basin.depth) + basin.margin,
        },
    ));

    // Dark silt over the bowl, wherever the ground lies under the water, so the pond reads deep.
    let (nu, nv) = (48usize, 32usize);
    let (u0, u1) = (-basin.margin, basin.len + basin.margin);
    let (v0, v1) = (-basin.margin, basin.depth + basin.margin);
    let mut positions = Vec::with_capacity(nu * nv);
    let mut wet = Vec::with_capacity(nu * nv);
    for j in 0..nv {
        for i in 0..nu {
            let u = u0 + (u1 - u0) * i as f32 / (nu - 1) as f32;
            let v = v0 + (v1 - v0) * j as f32 / (nv - 1) as f32;
            let p = world(&basin, u, v, 0.0);
            let g = crate::trees::ground_at(bed, &noise, p.x, p.z);
            // Above the coarse ground mesh, which sags less than the true bowl between its
            // vertices, but always under the water: at a dry vertex it tucks under the bank.
            positions.push([p.x, (g + 0.07).min(water - 0.015), p.z]);
            wet.push(g < water - 0.01);
        }
    }
    let mut indices = Vec::new();
    for j in 0..nv - 1 {
        for i in 0..nu - 1 {
            let a = j * nu + i;
            let (b, c) = (a + 1, a + nu);
            if wet[a] || wet[b] || wet[c] || wet[c + 1] {
                let (a, b, c) = (a as u32, b as u32, c as u32);
                indices.extend_from_slice(&[a, c, b, b, c, c + 1]);
            }
        }
    }
    let mut silt = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices));
    silt.compute_smooth_normals();
    let silt_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.07, 0.08, 0.05),
        perceptual_roughness: 0.9,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(silt)),
        MeshMaterial3d(silt_mat),
        Name::new("pond silt"),
        // Takes the caustics of the pond's rings (`caustics.rs`).
        crate::caustics::PondSilt,
    ));

    // Rim stones around the waterline, set into the bank so their tops stand a little proud.
    let mut rng = Rng::new(404);
    let quiet = crate::scenery::garden_kinds(lib);
    let perimeter = 2.0 * (basin.len + basin.depth) + 2.0 * std::f32::consts::PI * rim;
    let count = (perimeter / 0.42) as usize;
    for n in 0..count {
        let (u, v) = rounded_rect(&basin, rim, n as f32 / count as f32);
        // Onto the shore's wandering line: slide along the outward normal until the distance
        // the grading uses is the rim's.
        let at = Vec2::new(u, v);
        let core = Vec2::new(u.clamp(0.0, basin.len), v.clamp(0.0, basin.depth));
        let out = (at - core).normalize_or(Vec2::Y);
        let mut slide = 0.0;
        for _ in 0..4 {
            let q = world(&basin, at.x + out.x * slide, at.y + out.y * slide, 0.0);
            slide += rim - basin.edge_distance(q.x, q.z);
        }
        let at = at + out * slide.clamp(-0.3, 0.3);
        let p = world(
            &basin,
            at.x + rng.range(-0.05, 0.05),
            at.y + rng.range(-0.05, 0.05),
            0.0,
        );
        let ground = crate::trees::ground_at(bed, &noise, p.x, p.z).max(water);
        let kind = quiet[(n * 5 + 2) % quiet.len()];
        let k = &lib.kinds[kind];
        let radius = rng.range(0.16, 0.27);
        let scale = radius / k.radius;
        let rock = crate::rocks::Rock {
            kind,
            pos: [p.x, 0.0, p.z],
            yaw: rng.range(0.0, std::f32::consts::TAU),
            scale,
        };
        let e = crate::render::spawn_rock(commands, assets, materials, rock_mats, lib, &rock);
        crate::render::cool_rock(commands, assets, materials, rock_mats, lib, rock.kind, e);
        let mut t = crate::render::rock_transform(lib, &rock);
        let flat = rng.range(0.45, 0.7);
        t.scale.y *= flat;
        t.translation.y = ground + rng.range(0.05, 0.11) - k.y_max * scale * flat;
        commands
            .entity(e)
            .insert(t)
            .remove::<crate::render::RockEntity>()
            .insert((
                Name::new("pond rim stone"),
                crate::render::StillWater(water),
                crate::render::Mossy(0.6),
            ));
    }

    // Lily pads (`lily.rs`): the seven placed first keep their draws on the pond's stream, so the
    // koi keep their paths; the smaller ones round them come from their own.
    let looks = crate::lily::looks(assets, meshes, materials);
    let mut pads = Vec::new();
    for n in 0..7 {
        let u = rng.range(0.1, 0.45) * basin.len + if n % 2 == 0 { 0.0 } else { basin.len * 0.45 };
        let v = rng.range(0.05, 0.95) * basin.depth;
        let p = world(&basin, u, v, water + 0.004 + 0.0005 * n as f32);
        let r = rng.range(0.1, 0.17);
        let yaw = rng.range(0.0, std::f32::consts::TAU);
        let look = [0, 1, 2, 5, 4, 0, 1][n];
        crate::lily::spawn_pad(commands, &looks[look], p, yaw, r);
        pads.push((p, r));
    }
    // Lily leaves grow in clumps: younger, smaller pads come up round the big ones, edge to
    // edge but not over them.
    let mut lrng = Rng::new(4242);
    let mut all = pads.clone();
    for &(p, r) in &pads {
        let want = (lrng.unit() * 3.0) as usize;
        let mut placed = 0;
        for _ in 0..12 {
            if placed == want {
                break;
            }
            let a = lrng.range(0.0, std::f32::consts::TAU);
            let r2 = lrng.range(0.045, 0.11);
            let d = (r + r2) * lrng.range(1.08, 1.2);
            let q = p + Vec3::new(a.cos(), 0.0, a.sin()) * d;
            let (u, v) = basin.local(q.x, q.z);
            let inside = u > 0.06 * basin.len
                && u < 0.94 * basin.len
                && v > 0.06 * basin.depth
                && v < 0.94 * basin.depth;
            let clear = all
                .iter()
                .all(|&(o, ro)| o.xz().distance(q.xz()) > 1.08 * (ro + r2));
            if !inside || !clear {
                continue;
            }
            let look = if r2 < 0.07 {
                crate::lily::YOUNG
            } else {
                [0, 1, 2, 5][lrng.next_u32() as usize % 4]
            };
            let at = q.with_y(water + 0.004 + 0.0004 * all.len() as f32);
            crate::lily::spawn_pad(
                commands,
                &looks[look],
                at,
                lrng.range(0.0, std::f32::consts::TAU),
                r2,
            );
            all.push((at, r2));
            placed += 1;
        }
    }
    // Three flowers, each tucked against a pad, from their own random stream so the koi keep
    // their paths.
    let flower = meshes.add(lily_flower());
    let flower_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.55,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let mut frng = Rng::new(909);
    for &(p, r) in pads.iter().step_by(2).take(3) {
        let a = frng.range(0.0, std::f32::consts::TAU);
        let at = p + Vec3::new(a.cos(), 0.0, a.sin()) * (r + 0.03) + Vec3::Y * 0.004;
        commands.spawn((
            Mesh3d(flower.clone()),
            MeshMaterial3d(flower_mat.clone()),
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_y(
                    frng.range(0.0, std::f32::consts::TAU),
                ))
                .with_scale(Vec3::splat(frng.range(0.055, 0.075))),
            Name::new("water lily"),
        ));
    }

    crate::koi::spawn_koi(commands, meshes, materials, &basin, water, &mut rng);
    commands.insert_resource(PondFrame { basin, water });
}

/// A point at fraction `t` around the basin's rectangle grown by `r` with rounded corners.
fn rounded_rect(b: &Terrace, r: f32, t: f32) -> (f32, f32) {
    let (w, h) = (b.len, b.depth);
    let arc = std::f32::consts::FRAC_PI_2 * r;
    let total = 2.0 * (w + h) + 4.0 * arc;
    let mut d = t * total;
    // Bottom edge, corner, right edge, corner, top edge, corner, left edge, corner.
    type Leg = Box<dyn Fn(f32) -> (f32, f32)>;
    let legs: [(f32, Leg); 8] = [
        (w, Box::new(move |s| (s, -r))),
        (
            arc,
            Box::new(move |s| corner(w, 0.0, r, -90.0 + s / arc * 90.0)),
        ),
        (h, Box::new(move |s| (w + r, s))),
        (arc, Box::new(move |s| corner(w, h, r, s / arc * 90.0))),
        (w, Box::new(move |s| (w - s, h + r))),
        (
            arc,
            Box::new(move |s| corner(0.0, h, r, 90.0 + s / arc * 90.0)),
        ),
        (h, Box::new(move |s| (-r, h - s))),
        (
            arc,
            Box::new(move |s| corner(0.0, 0.0, r, 180.0 + s / arc * 90.0)),
        ),
    ];
    for (len, f) in &legs {
        if d <= *len {
            return f(d);
        }
        d -= len;
    }
    (0.0, -r)
}

fn corner(cu: f32, cv: f32, r: f32, deg: f32) -> (f32, f32) {
    let a = deg.to_radians();
    (cu + r * a.cos(), cv + r * a.sin())
}

/// A water-lily flower, radius about 1 at its outer petals: three whorls of pointed petals,
/// the outer ones lying open and the inner ones cupped upright, white flushing to pink at the
/// tips, around a gold heart of stamens.
fn lily_flower() -> Mesh {
    let lin = |r: f32, g: f32, b: f32| {
        let c = Color::srgb(r, g, b).to_linear();
        Vec3::new(c.red, c.green, c.blue)
    };
    let (white, pink, gold) = (
        lin(0.97, 0.93, 0.93),
        lin(0.93, 0.52, 0.66),
        lin(0.95, 0.72, 0.15),
    );
    let mut positions = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    // (petals, tilt from upright, length, flush of pink at the base, turn)
    let whorls = [
        (8, 1.2f32, 1.0f32, 0.35f32, 0.0f32),
        (8, 0.85, 0.85, 0.2, 0.5),
        (6, 0.45, 0.65, 0.05, 0.25),
    ];
    let (stations, across) = (6usize, 5usize);
    for (count, tilt, length, flush, turn) in whorls {
        for p in 0..count {
            let yaw = (p as f32 + turn) / count as f32 * std::f32::consts::TAU;
            let (out, side) = (
                Vec3::new(yaw.cos(), 0.0, yaw.sin()),
                Vec3::new(-yaw.sin(), 0.0, yaw.cos()),
            );
            let base = positions.len() as u32;
            for s in 0..stations {
                let t = s as f32 / (stations - 1) as f32;
                // Along the petal: up and out at the whorl's tilt, curling outward a touch.
                let lean = tilt + 0.25 * t;
                let along = (out * lean.sin() + Vec3::Y * lean.cos()) * length * t;
                let width =
                    0.32 * length * (std::f32::consts::PI * t.powf(0.8)).sin().max(0.0) + 0.02;
                for j in 0..across {
                    let w = j as f32 / (across - 1) as f32 * 2.0 - 1.0;
                    // Cupped across: the edges lift.
                    let p =
                        along + side * w * width + Vec3::Y * 0.12 * w * w * width + Vec3::Y * 0.05;
                    positions.push(p.to_array());
                    let c = white.lerp(pink, (flush + (1.0 - flush) * t.powf(1.6)) * 0.85);
                    colors.push([c.x, c.y, c.z, 1.0]);
                }
            }
            for s in 0..stations as u32 - 1 {
                for j in 0..across as u32 - 1 {
                    let a = base + s * across as u32 + j;
                    let (b, c, d) = (a + 1, a + across as u32, a + across as u32 + 1);
                    indices.extend_from_slice(&[a, c, b, b, c, d]);
                }
            }
        }
    }
    // The heart: a low ring of gold stamens around a flat center.
    let base = positions.len() as u32;
    positions.push([0.0, 0.18, 0.0]);
    colors.push([gold.x * 0.8, gold.y * 0.8, gold.z * 0.8, 1.0]);
    let n = 16u32;
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        positions.push([a.cos() * 0.2, 0.3, a.sin() * 0.2]);
        colors.push([gold.x, gold.y, gold.z, 1.0]);
    }
    for k in 0..n {
        indices.extend_from_slice(&[base, base + 1 + (k + 1) % n, base + 1 + k]);
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices));
    mesh.duplicate_vertices();
    mesh.compute_flat_normals();
    mesh
}

/// From `tools/blender/tsukubai.py` (its stats.json), in the model's own frame.
const SPOUT: Vec3 = Vec3::new(-0.09, 0.52, 0.0);
const BASIN_WATER: f32 = 0.29;
const BOWL_R: f32 = 0.135;

#[derive(Component)]
pub struct Ripple {
    offset: f32,
    material: Handle<StandardMaterial>,
}

/// Where the tsukubai stands: on the ground at the pond's upstream end, its +X (from the spout
/// toward the basin) turned to the pond's viewpoint.
/// Ground spots for clipped shrubs around the pond, outside the rim stones: (u, v) in the
/// basin's frame, either side of the shishi-odoshi on the near side and two on the far side.
pub fn shrub_spots(bed: &Bed) -> Vec<Vec3> {
    let Some((basin, _)) = basin(bed) else {
        return Vec::new();
    };
    let noise = crate::trees::land_noise();
    [
        (0.18, -1.25),
        (0.82, -1.2),
        (1.02, -1.05),
        (0.3, 1.0),
        (0.62, 1.0),
    ]
    .into_iter()
    .map(|(u, v)| {
        let v = if v > 0.0 { basin.depth + 1.15 } else { v };
        let mut at = world(&basin, u * basin.len, v, 0.0);
        at.y = crate::trees::ground_at(bed, &noise, at.x, at.z);
        at
    })
    .collect()
}

/// The pond's open water: the basin inside the ring of rim stones, and its level. Small and
/// `Copy`, for systems that run without the bed.
#[derive(Clone, Copy)]
pub struct PondWater {
    basin: Terrace,
    pub level: f32,
}

impl PondWater {
    /// Whether (x, z) is open water, at least `inset` meters inside the rim stones.
    pub fn covers(&self, x: f32, z: f32, inset: f32) -> bool {
        self.basin.edge_distance(x, z) < self.basin.margin * 0.55 - inset
    }
}

pub fn pond_water(bed: &Bed) -> Option<PondWater> {
    let (basin, level) = basin(bed)?;
    Some(PondWater { basin, level })
}

/// Where the snow-viewing lantern (yukimi-doro) stands: on the pond's upstream end, behind the
/// rim stones and toward the river side, so the pond's viewpoint sees it across the water and its
/// light falls on the water. All three feet stand on grass, clear of the rim stones, the
/// tsukubai, its kneeling stone and the path (`the_snow_viewing_lantern_stands_on_grass`).
/// It stood 0.57 m nearer the water, with two feet sunk into stones.
pub fn yukimi_spot(bed: &Bed) -> Option<Vec3> {
    let (basin, water) = basin(bed)?;
    let noise = crate::trees::land_noise();
    let mut at = world(&basin, -1.08, 0.06, 0.0);
    at.y = crate::trees::ground_at(bed, &noise, at.x, at.z).max(water + 0.03);
    Some(at)
}

/// Where the maple beyond the pond stands: past the far rim, toward the downstream end.
pub fn maple_spot(bed: &Bed) -> Option<Vec3> {
    let (basin, _) = basin(bed)?;
    let noise = crate::trees::land_noise();
    let mut at = world(&basin, -1.75 * basin.len, basin.depth + 3.0, 0.0);
    at.y = crate::trees::ground_at(bed, &noise, at.x, at.z);
    Some(at)
}

pub fn tsukubai_frame(bed: &Bed) -> Option<Transform> {
    let (basin, _) = basin(bed)?;
    let noise = crate::trees::land_noise();
    let mut at = world(&basin, -1.45, basin.depth * 0.78, 0.0);
    at.y = crate::trees::ground_at(bed, &noise, at.x, at.z);
    let (eye, _) = pond_view(bed);
    let d = (eye - at).xz().normalize_or(Vec2::X);
    Some(
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y(f32::atan2(-d.y, d.x))),
    )
}

/// The middle of the tsukubai's bowl, at its water: where the trickle sounds.
pub fn tsukubai_bowl(bed: &Bed) -> Option<Vec3> {
    Some(tsukubai_frame(bed)?.transform_point(Vec3::new(SPOUT.x + 0.025, BASIN_WATER, 0.0)))
}

/// Where the suikinkutsu's jar lies buried: under the gravel between the basin and the stone
/// in front of it, where the overflow seeps down. On the ground, so the terrain cannot hide it.
pub fn suikinkutsu_spot(bed: &Bed) -> Option<Vec3> {
    let mut at = tsukubai_frame(bed)?.transform_point(Vec3::new(0.32, 0.0, 0.0));
    at.y = crate::trees::ground_at(bed, &crate::trees::land_noise(), at.x, at.z) + 0.05;
    Some(at)
}

/// The garden pavilion (`tools/blender/azumaya.py`): behind the pond, away from the river, its
/// open front turned to the water so whoever sits in it looks across the pond to the river and
/// the bridge. (floor center, yaw); the floor sits at the highest ground under its four posts,
/// whose footing stones reach half a meter down to meet the slope.
pub fn azumaya_spot(bed: &Bed) -> Option<(Vec3, f32)> {
    let (basin, water) = basin(bed)?;
    let noise = crate::trees::land_noise();
    let mut at = world(
        &basin,
        basin.len * AZUMAYA.0,
        basin.depth + basin.margin + AZUMAYA.1,
        0.0,
    );
    let look = world(&basin, basin.len * 0.5, 0.0, 0.0) - at;
    let yaw = look.x.atan2(look.z);
    let (fwd, side) = (
        Vec2::new(look.x, look.z).normalize(),
        Vec2::new(look.z, -look.x).normalize(),
    );
    at.y = [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)]
        .iter()
        .map(|(a, b)| {
            let p = at.xz() + (fwd * *a + side * *b) * AZUMAYA_HALF;
            crate::trees::ground_at(bed, &noise, p.x, p.y)
        })
        .fold(water, f32::max);
    Some((at, yaw))
}

/// Seated on the pavilion's back bench, looking out between its posts across the pond, the
/// tsukubai and the snow-viewing lantern to the sakura: (eye, target).
pub fn azumaya_view(bed: &Bed) -> Option<(Vec3, Vec3)> {
    let (at, yaw) = azumaya_spot(bed)?;
    let fwd = Vec3::new(yaw.sin(), 0.0, yaw.cos());
    let eye = at - fwd * 1.0 + Vec3::Y * 1.1;
    Some((eye, eye + fwd * 8.4 - Vec3::Y * 1.8))
}

/// Where the pavilion stands in the pond's frame: a fraction along its length, and meters behind
/// its back rim. Its posts are 1.1 m from its center.
const AZUMAYA: (f32, f32) = (0.3, 3.2);
pub const AZUMAYA_HALF: f32 = 1.1;

/// Stepping stones from the far foot of the bridge, up the bank and upstream under the sakura,
/// to the downstream end of the pond: (center, radius). They step around tree trunks.
pub fn path_stones(bed: &Bed) -> Vec<(Vec2, f32)> {
    let Some((basin, _)) = basin(bed) else {
        return Vec::new();
    };
    let Some(foot) = crate::scenery::bridge_foot(bed, SIDE) else {
        return Vec::new();
    };
    let center = crate::scenery::bridge_center();
    let out = (foot - center).normalize();
    let start = foot + out * 0.45;
    let end = world(
        &basin,
        basin.len + basin.margin * 0.55 + 0.75,
        basin.depth * 0.45,
        0.0,
    )
    .xz();
    let toward_end =
        (world(&basin, basin.len + 3.0, basin.depth * 0.45, 0.0).xz() - end).normalize();
    // A cubic curve: off the bridge straight up the bank, then a long easy bend upstream.
    let (c1, c2) = (start + out * 1.8, end + toward_end * 2.2);
    let path = |t: f32| {
        let u = 1.0 - t;
        start * u * u * u + c1 * 3.0 * u * u * t + c2 * 3.0 * u * t * t + end * t * t * t
    };
    let trunks: Vec<Vec2> = crate::trees::plantings(bed)
        .iter()
        .map(|(base, ..)| base.xz())
        .collect();
    let length: f32 = (0..128)
        .map(|i| path(i as f32 / 128.0).distance(path((i + 1) as f32 / 128.0)))
        .sum();
    let count = (length / 0.6).round().max(2.0) as usize;
    let mut rng = Rng::new(91);
    let mut stones = Vec::new();
    for i in 0..=count {
        let t = i as f32 / count as f32;
        let p = path(t);
        let d = (path((t + 0.01).min(1.0)) - path((t - 0.01).max(0.0))).normalize();
        let mut c = p
            + Vec2::new(-d.y, d.x) * if i % 2 == 0 { 0.08 } else { -0.08 }
            + d * rng.range(-0.05, 0.05);
        // Step around a trunk rather than onto it.
        for trunk in &trunks {
            let away = c - *trunk;
            if away.length() < 0.75 {
                c = *trunk + away.normalize_or(Vec2::X) * 0.75;
            }
        }
        stones.push((c, rng.range(0.18, 0.25)));
    }
    stones
}

/// At the far foot of the bridge, looking up the stepping-stone path to the pond: (eye, target).
pub fn path_view(bed: &Bed) -> (Vec3, Vec3) {
    let stones = path_stones(bed);
    let noise = crate::trees::land_noise();
    let (Some(first), Some((center, water))) = (stones.first(), pond_center(bed)) else {
        return pond_view(bed);
    };
    let ground = crate::trees::ground_at(bed, &noise, first.0.x, first.0.y);
    let back = (first.0 - center.xz()).normalize() * 0.8;
    (
        Vec3::new(first.0.x + back.x, ground + 1.6, first.0.y + back.y),
        Vec3::new(center.x, water + 0.2, center.z),
    )
}

/// Kneeling by the tsukubai, looking at the stream falling into the bowl: (eye, target).
pub fn tsukubai_view(bed: &Bed) -> (Vec3, Vec3) {
    let Some(frame) = tsukubai_frame(bed) else {
        return pond_view(bed);
    };
    let bowl = frame.transform_point(Vec3::new(-0.15, 0.32, 0.0));
    let Some(lantern) = yukimi_spot(bed) else {
        return (frame.transform_point(Vec3::new(1.7, 1.15, 0.75)), bowl);
    };
    // The basin and the snow-viewing lantern beside it, side by side: aim between them, from
    // across the corner of the pond so the lantern's reflection lies in front.
    let target = bowl.lerp(lantern, 0.6) + Vec3::Y * 0.17;
    (target + Vec3::new(1.7, 0.9, 1.7), target)
}

/// A tsukubai at the pond's upstream end: a stone basin, a bamboo spout pouring a thin stream
/// into its bowl, rings spreading where the stream lands, and a flat stone to kneel on.
#[allow(clippy::too_many_arguments)]
pub fn spawn_tsukubai(
    commands: &mut Commands,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    bed: &Bed,
) {
    let Some(frame) = tsukubai_frame(bed) else {
        return;
    };
    let noise = crate::trees::land_noise();
    for model in ["basin", "kakehi"] {
        commands.spawn((
            WorldAssetRoot(
                assets.load(
                    GltfAssetLabel::Scene(0).from_asset(format!("models/tsukubai/{model}.glb")),
                ),
            ),
            frame,
            Name::new(format!("tsukubai {model}")),
        ));
    }
    let water = materials.add(StandardMaterial {
        base_color: Color::srgba(0.03, 0.08, 0.08, 0.7),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.05,
        reflectance: 0.35,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Circle::new(BOWL_R - 0.004).mesh().resolution(32))),
        MeshMaterial3d(water.clone()),
        frame
            * Transform::from_xyz(0.0, BASIN_WATER, 0.0)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        NotShadowCaster,
        Name::new("tsukubai water"),
    ));
    // The stream: a thread of water from the spout's mouth to the bowl, leaning a touch forward.
    let land = Vec3::new(SPOUT.x + 0.025, BASIN_WATER, 0.0);
    let mid = (SPOUT + land) * 0.5;
    let stream = materials.add(StandardMaterial {
        base_color: Color::srgba(0.75, 0.85, 0.88, 0.45),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.05,
        reflectance: 0.5,
        ..default()
    });
    commands.spawn((
        Mesh3d(
            meshes.add(
                Cylinder::new(0.0045, (SPOUT - land).length())
                    .mesh()
                    .resolution(10),
            ),
        ),
        MeshMaterial3d(stream),
        frame
            * Transform::from_translation(mid)
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, (SPOUT - land).normalize())),
        NotShadowCaster,
        Name::new("tsukubai stream"),
    ));
    let ring = meshes.add(Annulus::new(0.9, 1.0).mesh().resolution(32));
    for n in 0..3 {
        let material = materials.add(StandardMaterial {
            base_color: Color::srgba(0.8, 0.88, 0.9, 0.0),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        });
        commands.spawn((
            Mesh3d(ring.clone()),
            MeshMaterial3d(material.clone()),
            frame
                * Transform::from_translation(land + Vec3::Y * 0.002)
                    .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            NotShadowCaster,
            Ripple {
                offset: n as f32 / 3.0,
                material,
            },
            Name::new("tsukubai ripple"),
        ));
    }
    // The mae-ishi, a flat stone in front to kneel on, set low: a slab like the stepping
    // stones (`slab.rs`), a little larger.
    let front = frame.transform_point(Vec3::new(0.56, 0.0, 0.04)).xz();
    let seat = crate::slab::seat(
        |x, z| crate::trees::ground_at(bed, &noise, x, z),
        front,
        0.27,
    );
    commands.spawn((
        Mesh3d(meshes.add(crate::slab::slab_mesh(41, 0.3, 0.05, -seat.stray - 0.08))),
        MeshMaterial3d(materials.add(crate::slab::slab_material(assets))),
        Transform::from_xyz(front.x, seat.height, front.y).with_rotation(
            Quat::from_rotation_arc(Vec3::Y, seat.normal) * Quat::from_rotation_y(0.7),
        ),
        Name::new("tsukubai mae-ishi"),
        // On the rock material, so rain wets it and pools in its hollows (`rain.rs`).
        crate::render::Mossy(0.0),
    ));
}

/// Rings spread from where the stream lands and fade as they reach the bowl's edge.
pub fn ripple(
    time: Res<Time>,
    mut rings: Query<(&Ripple, &mut Transform)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    const PERIOD: f32 = 1.4;
    let t = time.elapsed_secs();
    for (r, mut tf) in &mut rings {
        let f = ((t / PERIOD + r.offset) % 1.0).max(0.0);
        tf.scale = Vec3::new(0.008 + 0.1 * f, 0.008 + 0.1 * f, 1.0);
        if let Some(mut m) = materials.get_mut(&r.material) {
            m.base_color
                .set_alpha(0.35 * (1.0 - f) * (f * 8.0).min(1.0));
        }
    }
}

#[cfg(test)]
mod maple_scan {
    use super::*;

    /// Lists far-side spots for the pond maple, farthest from the nearby cameras first:
    /// `cargo test maple_scan -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn maple_scan() {
        let mut bed = Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            crate::trees::ground_at(b, &noise, x, z)
        });
        for t in terraces() {
            bed.add_terrace(t, |b, x, z| crate::trees::ground_at(b, &noise, x, z));
        }
        let (basin, _) = basin(&bed).unwrap();
        let mut eyes = vec![pond_view(&bed).0, tsukubai_view(&bed).0, path_view(&bed).0];
        eyes.extend(crate::shishi::shishi_view(&bed).map(|v| v.0));
        let trunks: Vec<Vec2> = crate::trees::plantings(&bed)
            .iter()
            .map(|p| p.0.xz())
            .collect();
        let mut found = Vec::new();
        for i in -8..=12 {
            for j in 0..=8 {
                let (u, v) = (
                    i as f32 * 0.25 * basin.len,
                    basin.depth + 1.2 + 0.3 * j as f32,
                );
                let at = world(&basin, u, v, 0.0).xz();
                let eye = eyes
                    .iter()
                    .map(|e| e.xz().distance(at))
                    .fold(f32::MAX, f32::min);
                let trunk = trunks
                    .iter()
                    .map(|t| t.distance(at))
                    .fold(f32::MAX, f32::min);
                if trunk > 2.5 {
                    found.push((eye, i as f32 * 0.25, v - basin.depth, at, trunk));
                }
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!("basin len {} depth {}", basin.len, basin.depth);
        println!("pond center {:?}", pond_center(&bed));
        for f in found.iter().take(8) {
            println!(
                "u {:.2} len, depth + {:.1}: nearest eye {:.2} m, trunk {:.2} m, at {}",
                f.1, f.2, f.0, f.4, f.3
            );
        }
    }
}

#[cfg(test)]
mod azumaya_tests {
    use super::*;

    /// The pavilion stands clear of every tree trunk and stepping stone, on ground level enough
    /// that its footing stones meet it.
    /// Prints world points around the shishi-odoshi, to aim close-up `--view` shots.
    #[test]
    #[ignore]
    fn print_shishi_points() {
        let mut bed = Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            crate::trees::ground_at(b, &noise, x, z)
        });
        for t in terraces() {
            bed.add_terrace(t, |b, x, z| crate::trees::ground_at(b, &noise, x, z));
        }
        let (frame, water) = shishi_frame(&bed).unwrap();
        println!("water {water}");
        for (name, p) in [
            ("pivot", Vec3::new(0.0, 0.45, 0.0)),
            ("mouth", Vec3::new(0.6, 0.67, 0.0)),
            ("side eye", Vec3::new(0.3, 0.75, 0.9)),
            ("above eye", Vec3::new(0.9, 1.05, 0.35)),
        ] {
            println!("{name} {:?}", frame.transform_point(p));
        }
    }

    /// Each foot of the snow-viewing lantern clears every stone near it by at least 5 cm.
    #[test]
    fn the_snow_viewing_lantern_stands_on_grass() {
        let mut bed = Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            crate::trees::ground_at(b, &noise, x, z)
        });
        for t in terraces() {
            bed.add_terrace(t, |b, x, z| crate::trees::ground_at(b, &noise, x, z));
        }
        let (basin, _) = basin(&bed).unwrap();
        let frame = tsukubai_frame(&bed).unwrap();
        let tsukubai = frame.translation.xz();
        let mae_ishi = frame.transform_point(Vec3::new(0.56, 0.0, 0.04)).xz();
        let stones = crate::scenery::stepping_stones(&bed);
        // How far each obstacle reaches, meters: the rim stones ring the water at 0.55 of the
        // margin and reach 0.27 m either side; the tsukubai is 0.32 m across its widest; its
        // kneeling stone is a 0.3 m slab.
        let clearance = |p: Vec2| {
            let rim = basin.edge_distance(p.x, p.y) - (basin.margin * 0.55 + 0.3);
            let path = stones
                .iter()
                .map(|(c, r)| p.distance(*c) - r)
                .fold(f32::MAX, f32::min);
            rim.min(p.distance(tsukubai) - 0.34)
                .min(p.distance(mae_ishi) - 0.33)
                .min(path)
        };
        let at = yukimi_spot(&bed).unwrap().xz();
        // The feet, from `build_yukimi` in `tools/blender/lantern.py`: 0.39 m out at 30, 150
        // and 270 degrees in Blender's frame (glTF's -z is Blender's +y), turned by the yaw
        // `scenery::spawn_lanterns` gives the lantern.
        for k in 0..3 {
            let a = std::f32::consts::TAU * k as f32 / 3.0 + std::f32::consts::FRAC_PI_6;
            let out = Quat::from_rotation_y(crate::scenery::YUKIMI_YAW)
                * Vec3::new(a.cos(), 0.0, -a.sin())
                * 0.39;
            let foot = at + out.xz();
            let c = clearance(foot);
            assert!(
                c > 0.05,
                "foot {k} at {foot:?} clears the stones by only {c:.2} m"
            );
        }
    }

    #[test]
    fn the_pavilion_has_room() {
        let mut bed = Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            crate::trees::ground_at(b, &noise, x, z)
        });
        for t in terraces() {
            bed.add_terrace(t, |b, x, z| crate::trees::ground_at(b, &noise, x, z));
        }
        let (at, yaw) = azumaya_spot(&bed).unwrap();
        let mut trunks: Vec<Vec2> = crate::trees::plantings(&bed)
            .iter()
            .map(|p| p.0.xz())
            .collect();
        trunks.extend(crate::scenery::maple_spots(&bed).iter().map(|m| m.0.xz()));
        let nearest_trunk = trunks
            .iter()
            .map(|t| t.distance(at.xz()))
            .fold(f32::MAX, f32::min);
        let nearest_stone = crate::scenery::stepping_stones(&bed)
            .iter()
            .map(|(c, r)| c.distance(at.xz()) - r)
            .fold(f32::MAX, f32::min);
        let (lo, hi) = [(-1.0f32, -1.0f32), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)]
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), (a, b)| {
                let p = at.xz() + Vec2::new(*a, *b) * AZUMAYA_HALF;
                let g = crate::trees::ground_at(&bed, &noise, p.x, p.y);
                (lo.min(g), hi.max(g))
            });
        println!(
            "azumaya at {at:?}, yaw {yaw:.2}, nearest trunk {nearest_trunk:.2} m, nearest stone {nearest_stone:.2} m, ground {lo:.2} to {hi:.2}"
        );
        assert!(
            nearest_trunk > 2.4,
            "a trunk {nearest_trunk:.2} m from the pavilion's center"
        );
        assert!(
            nearest_stone > 1.5,
            "a stepping stone {nearest_stone:.2} m from the pavilion's center"
        );
        assert!(
            hi - lo < 0.45,
            "ground falls {:.2} m across the pavilion",
            hi - lo
        );
    }
}
