//! Sakura (Somei-Yoshino cherry) trees along the banks. The trees are our own: built in Blender
//! by `tools/blender/sakura.py` and exported to `assets/models/sakura_*/sakura.glb`.

use bevy::{
    gltf::GltfAssetLabel,
    mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef, VertexFormat},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};

use crate::bed::{Bed, ValueNoise};

/// Per-vertex wind data from the Blender build: r how far out on the tree (0 root, 1 tips), g a
/// per-branch phase. Registered with the glTF loader so the meshes keep it for a sway shader.
pub const ATTRIBUTE_WIND: MeshVertexAttribute =
    MeshVertexAttribute::new("Wind", 0x5a4b_0001, VertexFormat::Float32x4);

const VARIANTS: [&str; 2] = ["models/sakura_a/sakura.glb", "models/sakura_b/sakura.glb"];

/// One planted tree: where it stands along the river and on which bank, its model, how far its
/// trunk leans out over the water, and how it is turned and scaled.
struct Plant {
    /// Meters along the river.
    x: f32,
    /// Bank: +1 the far bank (the pond's), -1 the near bank (the dry garden's).
    side: f32,
    /// Meters from the water's edge to the trunk, on the meadow above the cut bank.
    set_back: f32,
    variant: usize,
    /// Extra yaw, in turns, on top of turning the model's own 6 to 9 degree trunk lean toward
    /// the water.
    spin: f32,
    scale: f32,
    /// Degrees the whole tree is tilted toward the water, about its trunk base.
    lean: f32,
    /// Meters the lean's direction is turned downstream from straight across the channel.
    skew: f32,
}

#[allow(clippy::too_many_arguments)]
const fn plant(
    x: f32,
    side: f32,
    set_back: f32,
    variant: usize,
    spin: f32,
    scale: f32,
    lean: f32,
    skew: f32,
) -> Plant {
    Plant {
        x,
        side,
        set_back,
        variant,
        spin,
        scale,
        lean,
        skew,
    }
}

/// The alley: sakura on both banks along the stretch above the bridge, 3.0 to 3.3 m apart on a
/// bank and in loose pairs across the channel (staggered by 1.4 m, never a mirror image).
/// Each trunk leans 10 to 17 degrees toward the water. `docs/research/2026-12-14-sakura-alley.md`
/// has the numbers behind the spacing, set-back and lean. The last tree stands apart at the
/// bridge's far end (it was already there), clear of the lantern.
const PLANTING: [Plant; 9] = [
    plant(0.5, 1.0, 1.35, 0, 0.03, 0.50, 12.0, 0.2),
    plant(1.9, -1.0, 1.30, 1, -0.05, 0.54, 15.0, -0.3),
    plant(3.5, 1.0, 1.60, 1, 0.06, 0.47, 11.0, 0.3),
    plant(5.1, -1.0, 1.15, 0, 0.02, 0.52, 16.0, 0.1),
    plant(6.8, 1.0, 1.50, 0, -0.04, 0.55, 13.0, -0.2),
    plant(8.3, -1.0, 1.40, 1, 0.05, 0.48, 14.0, 0.4),
    plant(10.0, 1.0, 1.25, 1, -0.02, 0.51, 17.0, 0.0),
    plant(11.4, -1.0, 1.30, 0, 0.04, 0.53, 12.0, -0.2),
    plant(17.0, 1.0, 2.2, 0, 0.31, 0.50, 9.0, 0.0),
];

/// How far the trunk base sits into the ground, so a slope never shows under it.
const SINK: f32 = 0.12;

/// Ground height anywhere: the simulated strip's own ground inside it, the surrounding land
/// outside.
pub fn ground_at(bed: &Bed, noise: &ValueNoise, x: f32, z: f32) -> f32 {
    let inside = (0.0..bed.length()).contains(&x) && (0.0..bed.width()).contains(&z);
    if inside {
        bed.sample(x, z)
    } else {
        crate::render::surroundings_height(bed, noise, x, z)
    }
}

/// The noise the surrounding land is built from; the same seed as `render::spawn_surroundings`.
pub fn land_noise() -> ValueNoise {
    ValueNoise::new(99)
}

/// A tree as planted: the model's root transform and what the petals need to follow its crown.
#[derive(Clone, Copy, Debug)]
pub struct Planting {
    pub base: Vec3,
    pub variant: usize,
    /// Yaw about the vertical, radians, applied before the tilt.
    pub yaw: f32,
    pub scale: f32,
    /// Tilts the standing tree toward the water about its trunk base.
    pub tilt: Quat,
    /// Unit vector in xz from the trunk toward the water, the way the tree leans.
    pub toward: Vec2,
}

impl Planting {
    /// The model's whole rotation: yaw first, then the tilt about the base.
    pub fn rotation(&self) -> Quat {
        self.tilt * Quat::from_rotation_y(self.yaw)
    }
}

/// Every tree's placement, bank by bank.
pub fn layout(bed: &Bed) -> Vec<Planting> {
    let shape = Bed::shape();
    let noise = land_noise();
    PLANTING
        .iter()
        .map(|p| {
            let center = shape.center_z(p.x);
            let z = center + p.side * (shape.half_width(p.x) + p.set_back);
            let y = ground_at(bed, &noise, p.x, z) - SINK;
            // Straight across the channel, turned a little downstream or up so neighbors do not
            // all point the same way.
            let toward = Vec2::new(p.skew, -p.side).normalize();
            // The model leans its own trunk toward local +x; turn that toward the water too.
            let facing = f32::atan2(-toward.y, toward.x) + p.spin * std::f32::consts::TAU;
            let to3 = Vec3::new(toward.x, 0.0, toward.y);
            let tilt = Quat::from_axis_angle(Vec3::Y.cross(to3), p.lean.to_radians());
            Planting {
                base: Vec3::new(p.x, y, z),
                variant: p.variant,
                yaw: facing,
                scale: p.scale,
                tilt,
                toward,
            }
        })
        .collect()
}

/// Each tree's trunk base, its variant, yaw (radians) and scale.
pub fn plantings(bed: &Bed) -> Vec<(Vec3, usize, f32, f32)> {
    layout(bed)
        .into_iter()
        .map(|p| (p.base, p.variant, p.yaw, p.scale))
        .collect()
}

pub fn spawn_trees(commands: &mut Commands, assets: &AssetServer, bed: &Bed) {
    for p in layout(bed) {
        commands.spawn((
            WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(VARIANTS[p.variant]))),
            Transform::from_translation(p.base)
                .with_rotation(p.rotation())
                .with_scale(Vec3::splat(p.scale)),
            Name::new("sakura"),
        ));
    }
}

/// Low-detail trees for the far hills (`tools/blender/sakura.py` with fewer, larger cards and
/// one branch level less; see the README's asset notes): green-leaved maples mostly, with a
/// few sakura and red maples, as on a wooded hillside in spring.
const FAR_TREES: [(&str, u32); 4] = [
    ("models/green_far_a/maple_green.glb", 30),
    ("models/green_far_b/maple_green.glb", 30),
    ("models/sakura_far/sakura.glb", 25),
    ("models/maple_far/maple.glb", 15),
];
/// Grove centers on the slopes around the 24 m by 8 m strip, 14 m to 30 m out, toward the
/// ring of hills. Most face the two long views: upstream, where camera 4 looks, and beyond the
/// pond, where camera 8 looks; the rest stand behind the dry garden and downstream.
const GROVES: [(f32, f32); 11] = [
    (-14.0, -10.0),
    (-18.0, 4.0),
    (-16.0, 18.0),
    (-26.0, 10.0),
    (-4.0, 26.0),
    (6.0, 30.0),
    (16.0, 30.0),
    (28.0, 22.0),
    (6.0, -18.0),
    (18.0, -22.0),
    (30.0, -14.0),
];

pub fn spawn_far_groves(commands: &mut Commands, assets: &AssetServer, bed: &Bed) {
    let noise = land_noise();
    let mut rng = crate::bed::Rng::new(1203);
    let total: u32 = FAR_TREES.iter().map(|t| t.1).sum();
    for (gx, gz) in GROVES {
        let count = 4 + (rng.range(0.0, 3.99) as usize);
        let mut placed: Vec<Vec2> = Vec::new();
        for _ in 0..count * 6 {
            if placed.len() == count {
                break;
            }
            let at = Vec2::new(gx, gz)
                + Vec2::from_angle(rng.range(0.0, std::f32::consts::TAU)) * rng.range(0.0, 6.0);
            if placed.iter().any(|p| p.distance(at) < 3.0) {
                continue;
            }
            placed.push(at);
            let mut pick = rng.range(0.0, total as f32) as u32;
            let model = FAR_TREES
                .iter()
                .find(|t| {
                    let hit = pick < t.1;
                    pick = pick.saturating_sub(t.1);
                    hit
                })
                .map_or(FAR_TREES[0].0, |t| t.0);
            let y = ground_at(bed, &noise, at.x, at.y) - SINK;
            commands.spawn((
                WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(model))),
                Transform::from_xyz(at.x, y, at.y)
                    .with_rotation(Quat::from_rotation_y(rng.range(0.0, std::f32::consts::TAU)))
                    .with_scale(Vec3::splat(rng.range(0.6, 0.9))),
                Name::new("far tree"),
            ));
        }
    }
}

pub type SwayMaterial = ExtendedMaterial<StandardMaterial, SwayExt>;

/// Moves vertices in the garden's wind by their wind attribute; see
/// `assets/shaders/wind_sway.wesl`. Trees, bamboo, grass and the clipped shrubs all use it.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct SwayExt {
    /// The wind this frame (`wind::Wind::uniforms`): direction, mean speed and clock, then the
    /// gust pattern's drift, front spacing and gain. Set by `wind::feed_sway` each frame.
    #[uniform(100)]
    pub air: Vec4,
    #[uniform(100)]
    pub field: Vec4,
    /// How this plant moves (`wind::Plant::uniform`).
    #[uniform(100)]
    pub plant: Vec4,
    /// The walker's body as a capsule: its low end and reach (0: nobody), then its top and how
    /// hard the leaves near it rustle. Set by `brush_foliage` each frame.
    #[uniform(100)]
    pub body_low: Vec4,
    #[uniform(100)]
    pub body_top: Vec4,
    /// The rain (`rain.rs`): only the grass's material gets a wetness, which wets its blades.
    #[uniform(116)]
    pub rain_area: Vec4,
    #[uniform(116)]
    pub rain_state: Vec4,
    #[texture(117)]
    #[sampler(118)]
    pub cover: Option<Handle<Image>>,
}

impl SwayExt {
    /// A swaying material for `plant`, in this frame's wind.
    pub fn new(plant: crate::wind::Plant, wind: &crate::wind::Wind) -> Self {
        let (air, field) = wind.uniforms();
        Self {
            air,
            field,
            plant: plant.uniform(),
            body_low: Vec4::ZERO,
            body_top: Vec4::ZERO,
            rain_area: Vec4::ZERO,
            rain_state: Vec4::ZERO,
            cover: None,
        }
    }
}

impl MaterialExtension for SwayExt {
    fn vertex_shader() -> ShaderRef {
        "shaders/wind_sway.wesl".into()
    }

    /// The standard fragment, and wet grass in the rain.
    fn fragment_shader() -> ShaderRef {
        "shaders/sway_rain.wesl".into()
    }

    // The prepass (depth, normals and shadows) sways too, or it would write depth where the
    // swaying surface is not. Its motion vectors carry the sway too, for TAA (`aa.rs`).
    fn prepass_vertex_shader() -> ShaderRef {
        "shaders/wind_sway.wesl".into()
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let def = |name: &str| {
            descriptor
                .vertex
                .shader_defs
                .iter()
                .any(|d| matches!(d, bevy::shader::ShaderDefVal::Bool(n, true) if n == name))
        };
        // The base layouts leave the wind attribute out; rebuild them with the wind at location 8.
        // The prepass keeps Bevy's prepass locations, which differ from the main pass's, and has
        // normals and tangents only when it writes normals.
        let locations: &[(MeshVertexAttribute, u32)] = if def("PREPASS_PIPELINE") {
            if def("NORMAL_PREPASS_OR_DEFERRED_PREPASS") {
                &[
                    (Mesh::ATTRIBUTE_UV_0, 1),
                    (Mesh::ATTRIBUTE_UV_1, 2),
                    (Mesh::ATTRIBUTE_NORMAL, 3),
                    (Mesh::ATTRIBUTE_TANGENT, 4),
                    (Mesh::ATTRIBUTE_COLOR, 7),
                ]
            } else {
                &[
                    (Mesh::ATTRIBUTE_UV_0, 1),
                    (Mesh::ATTRIBUTE_UV_1, 2),
                    (Mesh::ATTRIBUTE_COLOR, 7),
                ]
            }
        } else {
            &[
                (Mesh::ATTRIBUTE_NORMAL, 1),
                (Mesh::ATTRIBUTE_UV_0, 2),
                (Mesh::ATTRIBUTE_UV_1, 3),
                (Mesh::ATTRIBUTE_TANGENT, 4),
                (Mesh::ATTRIBUTE_COLOR, 5),
            ]
        };
        let mut attributes = vec![Mesh::ATTRIBUTE_POSITION.at_shader_location(0)];
        for &(attr, at) in locations {
            if layout.0.contains(attr) {
                attributes.push(attr.at_shader_location(at));
            }
        }
        attributes.push(ATTRIBUTE_WIND.at_shader_location(8));
        descriptor.vertex.buffers = vec![layout.0.get_layout(&attributes)?];
        Ok(())
    }
}

/// How far foliage gives way around the walker's axis, meters: a body about half a meter
/// across, and the twigs and blossom leaning off a little past it.
const BODY_REACH: f32 = 0.5;
/// The spring the foliage feels the walker through: angular frequency (rad/s) and damping ratio.
/// Lightly under-damped, so a branch that was pushed swings back past its rest once and settles.
const BRUSH_SPRING: (f32, f32) = (9.0, 0.45);

/// Where the foliage feels the walker: a point that follows the body on a spring, and its speed.
#[derive(Default)]
pub struct BrushState {
    at: Option<Vec3>,
    vel: Vec3,
    /// Whether the materials last had a walker in them.
    on: bool,
}

/// Gives the swaying trees the walker's body each frame, so the foliage parts around it (see
/// `assets/shaders/wind_sway.wesl`). Off while flying, sitting or kneeling.
pub fn brush_foliage(
    time: Res<Time>,
    walker: Option<Res<crate::walk::Walker>>,
    mut materials: ResMut<Assets<SwayMaterial>>,
    mut state: Local<BrushState>,
) {
    let walker = walker.filter(|w| w.walking && w.posture == crate::walk::Posture::Standing);
    let Some(walker) = walker else {
        if state.on {
            state.on = false;
            *state = BrushState::default();
            let ids: Vec<_> = materials.ids().collect();
            for id in ids {
                if let Some(mut m) = materials.get_mut(id) {
                    m.extension.body_low = Vec4::ZERO;
                    m.extension.body_top = Vec4::ZERO;
                }
            }
        }
        return;
    };
    // The body's middle, from the knees (0.45 m) to the top of the head (eye plus 0.12 m).
    let low = walker.feet + Vec3::Y * 0.45;
    let top = walker.eye + Vec3::Y * 0.12;
    let target = (low + top) * 0.5;
    let dt = time.delta_secs().min(0.05);
    let (w, z) = BRUSH_SPRING;
    let at = *state.at.get_or_insert(target);
    let acc = (target - at) * w * w - state.vel * 2.0 * z * w;
    state.vel += acc * dt;
    let at = at + state.vel * dt;
    state.at = Some(at);
    let lag = at - target;
    let rustle = (walker.speed() / 1.3).clamp(0.0, 1.0);
    state.on = true;
    let ids: Vec<_> = materials.ids().collect();
    for id in ids {
        if let Some(mut m) = materials.get_mut(id) {
            m.extension.body_low = (low + lag).extend(BODY_REACH);
            m.extension.body_top = (top + lag).extend(rustle);
        }
    }
}

/// Marks a mesh already looked at for wind.
#[derive(Component)]
pub struct Swept;

/// Gives every mesh that carries wind data a swaying copy of its material, once its scene has
/// spawned; how it sways (`wind::Plant`) follows the model it came from.
#[allow(clippy::too_many_arguments)]
pub fn sway_trees(
    mut commands: Commands,
    assets: Res<AssetServer>,
    wind: Res<crate::wind::Wind>,
    meshes: Res<Assets<Mesh>>,
    std_mats: Res<Assets<StandardMaterial>>,
    mut sway_mats: ResMut<Assets<SwayMaterial>>,
    found: Query<(Entity, &Mesh3d, &MeshMaterial3d<StandardMaterial>), Without<Swept>>,
    mut cache: Local<HashMap<AssetId<StandardMaterial>, Handle<SwayMaterial>>>,
) {
    for (e, mesh, mat) in &found {
        let Some(m) = meshes.get(&mesh.0) else {
            continue;
        };
        if !m.contains_attribute(ATTRIBUTE_WIND) {
            // try_insert: a short-lived mesh may despawn before this command runs.
            commands.entity(e).try_insert(Swept);
            continue;
        }
        let Some(base) = std_mats.get(&mat.0) else {
            continue;
        };
        let path = assets
            .get_path(mat.0.id())
            .map(|p| p.to_string())
            .unwrap_or_default();
        let sway = cache
            .entry(mat.0.id())
            .or_insert_with(|| {
                sway_mats.add(ExtendedMaterial {
                    base: base.clone(),
                    extension: SwayExt::new(crate::wind::Plant::for_path(&path), &wind),
                })
            })
            .clone();
        commands
            .entity(e)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .try_insert((MeshMaterial3d(sway), Swept));
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    fn graded_bed() -> Bed {
        let mut bed = Bed::step_pool(crate::SEED);
        let noise = land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            ground_at(b, &noise, x, z)
        });
        for t in crate::pond::terraces() {
            bed.add_terrace(t, |b, x, z| ground_at(b, &noise, x, z));
        }
        bed
    }

    /// Every trunk stands on the meadow above the cut bank, never in the channel or on the bank's
    /// face, and the lean really points at the water.
    #[test]
    fn trunks_stand_above_the_cut_bank() {
        let bed = graded_bed();
        let shape = Bed::shape();
        for p in layout(&bed) {
            let across = (p.base.z - shape.center_z(p.base.x)).abs() / shape.half_width(p.base.x);
            // The cut bank ends at 1.5 half-widths; leave the trunk's own width clear.
            assert!(
                across > 1.65,
                "trunk at x {:.1} is {across:.2} half-widths out",
                p.base.x
            );
            let up = p.rotation() * Vec3::Y;
            let side = (shape.center_z(p.base.x) - p.base.z).signum();
            assert!(
                up.z * side > 0.1,
                "tree at x {:.1} leans away from the water",
                p.base.x
            );
            let tip = p.base + (p.tilt * Vec3::Y) * 3.6 * p.scale;
            let tip_across = (tip.z - shape.center_z(tip.x)).abs();
            let base_across = (p.base.z - shape.center_z(p.base.x)).abs();
            assert!(
                tip_across < base_across,
                "crown does not move toward the river"
            );
        }
    }

    /// Prints where the garden's pieces stand, for placing bamboo and checking the alley:
    /// `cargo test layout_scan -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn layout_scan() {
        let bed = graded_bed();
        let shape = Bed::shape();
        for p in layout(&bed) {
            let c = shape.center_z(p.base.x);
            println!(
                "tree x {:5.2} z {:5.2} (river z {:5.2}, hw {:4.2}) y {:4.2} variant {} scale {:.2} toward {:?}",
                p.base.x,
                p.base.z,
                c,
                shape.half_width(p.base.x),
                p.base.y,
                p.variant,
                p.scale,
                p.toward
            );
        }
        println!("azumaya {:?}", crate::pond::azumaya_spot(&bed));
        println!(
            "tsukubai {:?}",
            crate::pond::tsukubai_frame(&bed).map(|t| t.translation)
        );
        println!("pond {:?}", crate::pond::pond_center(&bed));
        for g in crate::scenery::bamboo_groves(&bed) {
            println!("bamboo {} at {:?} yaw {:.2}", g.0, g.1, g.2);
        }
        println!("bridge {:?}", crate::scenery::bridge_center());
        for t in &bed.terraces {
            println!(
                "terrace x0 {:.1} len {:.1} side {} back {:.1} depth {:.1} level {:.2}",
                t.x0, t.len, t.side, t.back, t.depth, t.level
            );
        }
    }
}
