//! `--solari`: Bevy Solari's ray-traced direct and indirect light on the garden's solid things,
//! an experiment (item 25 of `docs/research/2026-12-15-night-and-next.md`; the findings are in
//! `docs/research/2026-12-16-solari.md`). Without the flag nothing here runs.
//!
//! Solari lights only what the deferred prepass writes to the G-buffer, and it traces rays only
//! against meshes that carry a `RaytracingMesh3d`. So the flag does three things:
//!
//! - It keeps the default renderer forward (Solari's plugin turns it to deferred for everything,
//!   which would drop the custom shaders of the water, gravel, ridges, koi and petals) and moves
//!   only the chosen solid things to the deferred path: their plain standard materials, and the
//!   ground and rocks through deferred copies of their shaders (`ground_solari.wesl`,
//!   `rock_solari.wesl`).
//! - It gives each chosen mesh a ray-tracing twin: a child entity with no `Mesh3d`, so it is never
//!   drawn, holding a copy of the mesh in the one vertex layout Solari accepts (position, normal,
//!   first UV, tangent, 32-bit indices) and a standard material that stands for the drawn one.
//! - It gives each candle flame an emissive twin, since Solari ignores point lights.
//!
//! Everything else (grass, leaves, needles, water, petals, particles) stays forward and is lit by
//! the raster lights and shadow maps as before.

use bevy::{
    anti_alias::{smaa::Smaa, taa::TemporalAntiAliasing},
    asset::{RenderAssetUsages, UntypedAssetId},
    camera::CameraMainTextureUsages,
    core_pipeline::prepass::{DeferredPrepass, DepthPrepass},
    material::OpaqueRendererMethod,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    pbr::DefaultOpaqueRendererMethod,
    platform::collections::HashMap,
    prelude::*,
    render::{
        render_resource::TextureUsages,
        view::screenshot::{Screenshot, save_to_disk},
    },
    solari::prelude::{RaytracingMesh3d, SolariLighting, SolariPlugins},
};

use std::path::PathBuf;

use crate::{gravel::GravelMaterial, render, scenery, trees};

/// Whether `--solari` is on the command line.
pub fn on() -> bool {
    std::env::args().any(|a| a == "--solari")
}

/// Adds Solari and the systems that feed it, when the flag is given.
pub fn add(app: &mut App) {
    let mut args = std::env::args().skip_while(|a| a != "--tour");
    if let Some(dir) = args.nth(1) {
        app.insert_resource(Tour {
            dir: PathBuf::from(dir),
            ..default()
        })
        .add_systems(Update, tour);
    }
    if !on() {
        return;
    }
    let restir = std::env::args().any(|a| a == "--restir");
    let taa = !std::env::args().any(|a| a == "--no-taa");
    app.add_plugins(SolariPlugins)
        // After the plugin, which sets deferred for every material that does not choose.
        .insert_resource(DefaultOpaqueRendererMethod::forward())
        .insert_resource(Denoise { restir, taa })
        .init_resource::<Twins>()
        .add_systems(
            Update,
            (
                light_cameras,
                (trace_meshes, defer_materials)
                    .chain()
                    .after(trees::sway_trees)
                    .after(render::wet_rocks)
                    .after(render::moss_ground),
                candle_twins,
                glow_candles.after(scenery::flicker_flames),
            ),
        );
}

/// How the noise of a few rays a pixel is fought without DLSS Ray Reconstruction (which needs
/// NVIDIA's SDK at build time): ReSTIR's reuse of samples between pixels and frames (`--restir`),
/// and TAA's average over frames in place of SMAA (on unless `--no-taa`).
#[derive(Resource)]
struct Denoise {
    restir: bool,
    taa: bool,
}

/// Things traced and lit by Solari: each mesh under an entity with one of these names, and every
/// mesh on the ground or rock materials. Leaves and needles drop out by their alpha mode.
const TRACED: [&str; 17] = [
    "ground",
    "surroundings",
    "bridge",
    "azumaya",
    "stone lantern",
    "stepping stone",
    "source stone",
    "pond rim stone",
    "tsukubai mae-ishi",
    "fence post",
    "fence bay",
    "garden pine",
    "sakura",
    "maple",
    "shishi-odoshi frame",
    "shishi-odoshi stone",
    "dry garden",
];

/// A mesh already looked at.
#[derive(Component)]
struct Traced;

/// A drawn mesh whose material moves to the deferred path, so Solari lights it.
#[derive(Component)]
struct Deferred;

/// A candle flame given its emissive twin.
#[derive(Component)]
struct Glowing;

/// The emissive twin of a candle flame, and its own material.
#[derive(Component)]
struct CandleTwin(Handle<StandardMaterial>);

/// Ray-tracing copies of meshes and stand-in materials, made once each.
#[derive(Resource, Default)]
struct Twins {
    meshes: HashMap<AssetId<Mesh>, Option<Handle<Mesh>>>,
    materials: HashMap<UntypedAssetId, Handle<StandardMaterial>>,
    count: usize,
    triangles: usize,
}

/// Puts Solari on the main camera, and a deferred prepass on the pond's mirror camera, which
/// otherwise would not draw the deferred materials at all (Bevy's main pass skips them).
#[allow(clippy::type_complexity)]
fn light_cameras(
    mut commands: Commands,
    denoise: Res<Denoise>,
    main: Query<Entity, (With<crate::MainCamera>, Without<SolariLighting>)>,
    mirror: Query<Entity, (With<crate::reflect::MirrorCamera>, Without<DeferredPrepass>)>,
) {
    for e in &main {
        commands.entity(e).insert((
            SolariLighting {
                restir: denoise.restir,
                ..default()
            },
            CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
        ));
        if denoise.taa {
            commands
                .entity(e)
                .remove::<Smaa>()
                .insert(TemporalAntiAliasing::default());
        }
    }
    for e in &mirror {
        commands.entity(e).insert((DepthPrepass, DeferredPrepass));
    }
}

/// The drawn mesh's material, in the forms the twin needs.
enum Drawn {
    /// A standard material: its alpha mode and handle.
    Standard(AlphaMode, Handle<StandardMaterial>),
    /// An extended material: its base, and whether it may move to the deferred path.
    Extended(Box<StandardMaterial>, UntypedAssetId, bool),
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn trace_meshes(
    mut commands: Commands,
    mut twins: ResMut<Twins>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
    ground_mats: Res<Assets<render::GroundMaterial>>,
    rock_mats: Res<Assets<render::RockMaterial>>,
    sway_mats: Res<Assets<trees::SwayMaterial>>,
    gravel_mats: Res<Assets<GravelMaterial>>,
    found: Query<
        (
            Entity,
            &Mesh3d,
            Option<&MeshMaterial3d<StandardMaterial>>,
            Option<&MeshMaterial3d<render::GroundMaterial>>,
            Option<&MeshMaterial3d<render::RockMaterial>>,
            Option<&MeshMaterial3d<trees::SwayMaterial>>,
            Option<&MeshMaterial3d<GravelMaterial>>,
        ),
        Without<Traced>,
    >,
    parents: Query<&ChildOf>,
    names: Query<&Name>,
) {
    let before = twins.count;
    for (e, mesh, std, ground, rock, sway, gravel) in &found {
        let named = std::iter::once(e)
            .chain(parents.iter_ancestors(e))
            .filter_map(|a| names.get(a).ok())
            .any(|n| TRACED.contains(&n.as_str()));
        let drawn = if let Some(m) = std {
            std_mats
                .get(&m.0)
                .map(|s| Drawn::Standard(s.alpha_mode, m.0.clone()))
        } else if let Some(m) = ground {
            ground_mats
                .get(&m.0)
                .map(|g| Drawn::Extended(Box::new(g.base.clone()), m.0.id().untyped(), true))
        } else if let Some(m) = rock {
            rock_mats
                .get(&m.0)
                .map(|r| Drawn::Extended(Box::new(r.base.clone()), m.0.id().untyped(), true))
        } else if let Some(m) = sway {
            sway_mats
                .get(&m.0)
                .map(|s| Drawn::Extended(Box::new(s.base.clone()), m.0.id().untyped(), false))
        } else if let Some(m) = gravel {
            gravel_mats
                .get(&m.0)
                .map(|g| Drawn::Extended(Box::new(g.base.clone()), m.0.id().untyped(), false))
        } else {
            // Some other material: never traced.
            commands.entity(e).try_insert(Traced);
            continue;
        };
        let always = ground.is_some() || rock.is_some();
        if !(named || always) {
            commands.entity(e).try_insert(Traced);
            continue;
        }
        // Not loaded yet: look again next frame.
        let Some(drawn) = drawn else { continue };
        let alpha = match &drawn {
            Drawn::Standard(a, _) => *a,
            Drawn::Extended(b, _, _) => b.alpha_mode,
        };
        if alpha != AlphaMode::Opaque {
            commands.entity(e).try_insert(Traced);
            continue;
        }
        let Some(source) = meshes.get(&mesh.0) else {
            continue;
        };
        // Solari reads no vertex colors, and the ground's color is all in them: its bounce
        // light takes their mean.
        let mean = ground.and_then(|_| mean_color(source));
        let twin = match twins.meshes.get(&mesh.0.id()) {
            Some(t) => t.clone(),
            None => {
                let copy = rt_copy(source);
                let tri = copy.as_ref().map_or(0, |(_, t)| *t);
                let handle = copy.map(|(m, _)| meshes.add(m));
                twins.meshes.insert(mesh.0.id(), handle.clone());
                twins.triangles += tri;
                handle
            }
        };
        commands.entity(e).try_insert(Traced);
        let Some(twin) = twin else { continue };
        let (stand_in, defer) = match drawn {
            Drawn::Standard(_, h) => (h, true),
            Drawn::Extended(base, id, defer) => {
                let stand_in = match twins.materials.get(&id) {
                    Some(h) => h.clone(),
                    None => {
                        let mut m = *base;
                        if let Some(c) = mean {
                            m.base_color = c;
                            m.base_color_texture = None;
                        }
                        let h = std_mats.add(m);
                        twins.materials.insert(id, h.clone());
                        h
                    }
                };
                (stand_in, defer)
            }
        };
        twins.count += 1;
        commands.entity(e).with_child((
            RaytracingMesh3d(twin),
            MeshMaterial3d(stand_in),
            Transform::IDENTITY,
            Name::new("solari twin"),
        ));
        if defer {
            commands.entity(e).try_insert(Deferred);
        }
    }
    if twins.count != before {
        info!(
            "solari: {} traced instances, {} triangles in {} meshes",
            twins.count,
            twins.triangles,
            twins.meshes.values().filter(|m| m.is_some()).count()
        );
    }
}

/// Moves the chosen drawn materials to the deferred path, so Solari lights their pixels. Run
/// every frame: other systems swap materials after a scene spawns (`render::wet_rocks`).
#[allow(clippy::type_complexity)]
fn defer_materials(
    mut std_mats: ResMut<Assets<StandardMaterial>>,
    mut ground_mats: ResMut<Assets<render::GroundMaterial>>,
    mut rock_mats: ResMut<Assets<render::RockMaterial>>,
    found: Query<
        (
            Option<&MeshMaterial3d<StandardMaterial>>,
            Option<&MeshMaterial3d<render::GroundMaterial>>,
            Option<&MeshMaterial3d<render::RockMaterial>>,
        ),
        With<Deferred>,
    >,
) {
    let deferred = |m: &StandardMaterial| m.opaque_render_method == OpaqueRendererMethod::Deferred;
    for (std, ground, rock) in &found {
        if let Some(h) = std
            && std_mats.get(&h.0).is_some_and(|m| !deferred(m))
            && let Some(mut m) = std_mats.get_mut(&h.0)
        {
            m.opaque_render_method = OpaqueRendererMethod::Deferred;
        }
        if let Some(h) = ground
            && ground_mats.get(&h.0).is_some_and(|m| !deferred(&m.base))
            && let Some(mut m) = ground_mats.get_mut(&h.0)
        {
            m.base.opaque_render_method = OpaqueRendererMethod::Deferred;
        }
        if let Some(h) = rock
            && rock_mats.get(&h.0).is_some_and(|m| !deferred(&m.base))
            && let Some(mut m) = rock_mats.get_mut(&h.0)
        {
            m.base.opaque_render_method = OpaqueRendererMethod::Deferred;
        }
    }
}

/// Radius of a candle flame's emissive twin (m); it is twice as tall as it is wide.
const FLAME_R: f32 = 0.006;
const FLAME_STRETCH: f32 = 2.0;
/// Light color of the flame, as its point light's (`scenery::spawn_lanterns`).
const FLAME_COLOR: Vec3 = Vec3::new(1.0, 0.7, 0.4);

/// Gives each candle flame a small glowing body that Solari can sample as a light.
#[allow(clippy::type_complexity)]
fn candle_twins(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
    flames: Query<Entity, (With<scenery::Flame>, Without<Glowing>)>,
    mut body: Local<Option<Handle<Mesh>>>,
) {
    for e in &flames {
        let mesh = body
            .get_or_insert_with(|| {
                let sphere = Sphere::new(FLAME_R).mesh().ico(2).expect("ico sphere");
                meshes.add(rt_copy(&sphere).expect("sphere copies").0)
            })
            .clone();
        let mat = std_mats.add(StandardMaterial {
            base_color: Color::BLACK,
            perceptual_roughness: 1.0,
            ..default()
        });
        commands.entity(e).try_insert(Glowing).with_child((
            RaytracingMesh3d(mesh),
            MeshMaterial3d(mat.clone()),
            Transform::from_scale(Vec3::new(1.0, FLAME_STRETCH, 1.0)),
            CandleTwin(mat),
            Name::new("solari candle"),
        ));
    }
}

/// Keeps each candle's glow at its point light's flux: a Lambertian body of area A giving off
/// flux F has luminance F / (pi A).
fn glow_candles(
    lights: Query<(&PointLight, &Children), With<Glowing>>,
    twins: Query<&CandleTwin>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
) {
    // The surface of the prolate spheroid (r, r * s, r).
    let e = (1.0 - 1.0 / (FLAME_STRETCH * FLAME_STRETCH)).sqrt();
    let area = std::f32::consts::TAU * FLAME_R * FLAME_R * (1.0 + FLAME_STRETCH / e * e.asin());
    for (light, children) in &lights {
        let nits = light.intensity / (std::f32::consts::PI * area);
        for c in children {
            if let Ok(t) = twins.get(*c)
                && let Some(mut m) = std_mats.get_mut(&t.0)
            {
                m.emissive = LinearRgba::from_vec3(FLAME_COLOR * nits);
            }
        }
    }
}

/// `--tour DIR`: one run that shoots cameras 1, 5, 6 and 10 by day, at dusk and under the full
/// moon, into `DIR/<time>-cam<N>.png`, and prints each view's frame time (and, with `--passes`,
/// its costliest GPU passes). Twelve shots for one start-up, so the shared GPU is held once.
#[derive(Resource, Default)]
struct Tour {
    dir: PathBuf,
    step: usize,
    frame: u32,
    started: bool,
}

const TOUR_CAMS: [usize; 4] = [1, 5, 6, 10];
/// (name, dusk, night) as `--dusk 0`, `--dusk 1` and `--night 1` set them.
const TOUR_TIMES: [(&str, f32, f32); 3] =
    [("day", 0.0, 0.0), ("dusk", 1.0, 0.0), ("night", 1.0, 1.0)];
/// Frames before the first shot: the river settles and the pipelines compile.
const TOUR_WARMUP: u32 = 400;
/// Frames each view settles before its shot: exposure, the sky's light and Solari's history.
const TOUR_SETTLE: u32 = 120;

#[allow(clippy::too_many_arguments)]
fn tour(
    mut commands: Commands,
    mut tour: ResMut<Tour>,
    river: Res<crate::River>,
    mut settings: ResMut<crate::panel::Settings>,
    mut ui: ResMut<crate::panel::UiState>,
    mut camera: Single<(&mut Transform, Option<&mut SolariLighting>), With<crate::MainCamera>>,
    diagnostics: Res<bevy::diagnostic::DiagnosticsStore>,
    mut exit: MessageWriter<AppExit>,
) {
    if river.gpu_steps == 0 {
        return;
    }
    ui.visible = false;
    tour.frame += 1;
    let total = TOUR_CAMS.len() * TOUR_TIMES.len();
    let (name, dusk, night) = TOUR_TIMES[(tour.step / TOUR_CAMS.len()).min(TOUR_TIMES.len() - 1)];
    let cam = TOUR_CAMS[tour.step % TOUR_CAMS.len()];
    let wait = if tour.started {
        TOUR_SETTLE
    } else {
        TOUR_WARMUP
    };
    // A few frames after the last shot, so its capture sees the view it was taken of.
    if tour.frame == 5 {
        if tour.step >= total {
            exit.write(AppExit::Success);
            return;
        }
        if settings.dusk != dusk || settings.night != night {
            settings.dusk = dusk;
            settings.night = night;
        }
        let (pos, look) = crate::camera_preset(&river.bed, cam);
        *camera.0 = Transform::from_translation(pos).looking_at(look, Vec3::Y);
        if let Some(s) = camera.1.as_mut() {
            s.reset = true;
        }
    }
    if tour.frame == 5 + wait {
        let ms = diagnostics
            .get(&bevy::diagnostic::FrameTimeDiagnosticsPlugin::FRAME_TIME)
            .and_then(|d| d.average())
            .unwrap_or(0.0);
        println!("tour: {name} cam {cam}: frame time {ms:.2} ms");
        let mut spans: Vec<(String, f64)> = diagnostics
            .iter()
            .filter(|d| d.path().as_str().ends_with("/elapsed_gpu"))
            .filter_map(|d| Some((d.path().as_str().to_owned(), d.average()?)))
            .collect();
        spans.sort_by(|a, b| b.1.total_cmp(&a.1));
        let gpu: f64 = spans
            .iter()
            .filter(|(p, _)| p.matches('/').count() == 2)
            .map(|(_, ms)| ms)
            .sum();
        if !spans.is_empty() {
            println!("  top-level GPU passes sum {gpu:.2} ms");
        }
        for (path, ms) in spans.iter().take(8) {
            println!("  {ms:7.3} ms  {path}");
        }
        let _ = std::fs::create_dir_all(&tour.dir);
        let path = tour.dir.join(format!("{name}-cam{cam}.png"));
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
        tour.started = true;
        tour.step += 1;
        tour.frame = 0;
    }
}

/// Mean vertex color of a mesh, as a linear color.
fn mean_color(mesh: &Mesh) -> Option<Color> {
    let Ok(VertexAttributeValues::Float32x4(c)) = mesh.try_attribute(Mesh::ATTRIBUTE_COLOR) else {
        return None;
    };
    if c.is_empty() {
        return None;
    }
    let sum = c
        .iter()
        .fold(Vec3::ZERO, |s, v| s + Vec3::new(v[0], v[1], v[2]));
    let m = sum / c.len() as f32;
    Some(Color::linear_rgb(m.x, m.y, m.z))
}

/// A copy of a triangle mesh in the layout Solari's acceleration structures take: position,
/// normal, first UV and tangent, 32-bit indices, kept only on the GPU. Returns it with its
/// triangle count, or `None` for other topologies or a mesh whose data is gone from this world.
pub fn rt_copy(mesh: &Mesh) -> Option<(Mesh, usize)> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let pos = mesh
        .try_attribute(Mesh::ATTRIBUTE_POSITION)
        .ok()?
        .as_float3()?
        .to_vec();
    let n = pos.len();
    let indices: Vec<u32> = match mesh.try_indices() {
        Ok(i) => i.iter().map(|i| i as u32).collect(),
        Err(_) => (0..n as u32).collect(),
    };
    if indices.len() < 3 {
        return None;
    }
    let triangles = indices.len() / 3;
    let mut out = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    out.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    out.insert_indices(Indices::U32(indices));
    match mesh.try_attribute(Mesh::ATTRIBUTE_NORMAL) {
        Ok(VertexAttributeValues::Float32x3(v)) => {
            out.insert_attribute(Mesh::ATTRIBUTE_NORMAL, v.clone());
        }
        _ => out.compute_smooth_normals(),
    }
    let uv = match mesh.try_attribute(Mesh::ATTRIBUTE_UV_0) {
        Ok(VertexAttributeValues::Float32x2(v)) => v.clone(),
        _ => vec![[0.0, 0.0]; n],
    };
    out.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    let tangents = match mesh.try_attribute(Mesh::ATTRIBUTE_TANGENT) {
        Ok(VertexAttributeValues::Float32x4(v)) => v.clone(),
        _ => vec![[1.0, 0.0, 0.0, 1.0]; n],
    };
    out.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
    Some((out, triangles))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The copy carries exactly the four attributes Solari checks, in its order, with 32-bit
    /// indices, whatever the source had.
    #[test]
    fn copies_take_solaris_layout() {
        let src = Mesh::from(Cuboid::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; 24]);
        let (copy, tris) = rt_copy(&src).expect("a cuboid copies");
        assert_eq!(tris, 12);
        let ids: Vec<_> = copy.attributes().map(|(a, _)| a.id).collect();
        assert_eq!(
            ids,
            [
                Mesh::ATTRIBUTE_POSITION.id,
                Mesh::ATTRIBUTE_NORMAL.id,
                Mesh::ATTRIBUTE_UV_0.id,
                Mesh::ATTRIBUTE_TANGENT.id
            ]
        );
        assert!(matches!(copy.indices(), Some(Indices::U32(_))));
        assert!(copy.enable_raytracing);
    }

    /// A line list has no triangles to trace.
    #[test]
    fn lines_do_not_copy() {
        let lines = Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 2]);
        assert!(rt_copy(&lines).is_none());
    }
}
