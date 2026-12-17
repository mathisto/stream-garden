//! The garden around the river: the arched bridge, built by `tools/blender/bridge.py`.

use bevy::{
    gltf::GltfAssetLabel,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

use crate::bed::Bed;

/// Where the bridge crosses, meters along the river: between two trees, so blossom hangs over it.
const BRIDGE_X: f32 = 14.6;
/// Half the bridge's span (see `P["span"]` in bridge.py).
const BRIDGE_HALF_SPAN: f32 = 2.8;

pub fn spawn_bridge(commands: &mut Commands, assets: &AssetServer, bed: &Bed) {
    let shape = Bed::shape();
    let noise = crate::trees::land_noise();
    let x = BRIDGE_X;
    // Straight across the channel: perpendicular to its center line here.
    let along = Vec2::new(
        1.0,
        (shape.center_z(x + 0.05) - shape.center_z(x - 0.05)) / 0.1,
    )
    .normalize();
    let across = Vec2::new(-along.y, along.x);
    let center = Vec2::new(x, shape.center_z(x));
    let ends = [
        center - across * BRIDGE_HALF_SPAN,
        center + across * BRIDGE_HALF_SPAN,
    ];
    let height = ends
        .iter()
        .map(|e| crate::trees::ground_at(bed, &noise, e.x, e.y))
        .fold(f32::MIN, f32::max);
    commands.spawn((
        WorldAssetRoot(
            assets.load(GltfAssetLabel::Scene(0).from_asset("models/bridge/bridge.glb")),
        ),
        Transform::from_xyz(center.x, height, center.y)
            .with_rotation(Quat::from_rotation_y(f32::atan2(-across.y, across.x))),
        Name::new("bridge"),
    ));
}

/// The dry garden: GARDEN_U meters along the river from GARDEN_X, GARDEN_V meters deep, on the
/// near bank (side -1) above the cut bank. `tools/karesansui.py` rakes its texture to fit.
const GARDEN_X: f32 = 16.9;
pub(crate) const GARDEN_U: f32 = 5.0;
pub(crate) const GARDEN_V: f32 = 2.6;
/// Meters from the channel's edge to the garden's river side: past the top of the cut bank.
const GARDEN_SET_BACK: f32 = 2.0;
const GARDEN_SIDE: f32 = -1.0;

/// The level ground the garden sits on; `Bed::add_terrace` works out its height.
pub fn garden_terrace() -> crate::bed::Terrace {
    crate::bed::Terrace {
        x0: GARDEN_X - 0.3,
        len: GARDEN_U + 0.6,
        side: GARDEN_SIDE,
        back: GARDEN_SET_BACK - 0.3,
        depth: GARDEN_V + 0.6,
        margin: 2.4,
        sink: 0.0,
        level: 0.0,
        wobble: 0.0,
    }
}
/// Stones in the gravel: (u, v, footprint radius), matching `STONES` in tools/karesansui.py.
const GARDEN_STONES: [(f32, f32, f32); 3] =
    [(1.3, 1.4, 0.32), (3.2, 0.95, 0.22), (3.75, 1.8, 0.17)];
/// How far the gravel sits above the ground.
const GRAVEL_LIFT: f32 = 0.025;

/// World position of garden point (u along the river, v away from it), on the ground.
/// A seated view from the garden's downstream end, up its length toward the bridge: (eye, target).
pub fn garden_view(bed: &Bed) -> (Vec3, Vec3) {
    let noise = crate::trees::land_noise();
    let eye = garden_point(bed, &noise, GARDEN_U + 1.4, GARDEN_V * 0.6) + Vec3::Y * 1.25;
    let target = Vec3::new(BRIDGE_X, 0.0, Bed::shape().center_z(BRIDGE_X));
    (eye, target.with_y(eye.y - 1.1))
}

fn garden_point(bed: &Bed, noise: &crate::bed::ValueNoise, u: f32, v: f32) -> Vec3 {
    let p = garden_xz(u, v);
    Vec3::new(p.x, crate::trees::ground_at(bed, noise, p.x, p.y), p.y)
}

/// World (x, z) of garden point (u, v).
pub(crate) fn garden_xz(u: f32, v: f32) -> Vec2 {
    let shape = Bed::shape();
    let x = GARDEN_X + u;
    Vec2::new(
        x,
        shape.center_z(x) + GARDEN_SIDE * (shape.half_width(x) + GARDEN_SET_BACK + v),
    )
}

/// Garden point (u, v) of world (x, z): the inverse of [`garden_xz`].
pub(crate) fn garden_uv(x: f32, z: f32) -> Vec2 {
    let shape = Bed::shape();
    Vec2::new(
        x - GARDEN_X,
        (z - shape.center_z(x)) / GARDEN_SIDE - shape.half_width(x) - GARDEN_SET_BACK,
    )
}

fn repeat_settings(
    linear: bool,
) -> impl Fn(&mut bevy::image::ImageLoaderSettings) + Send + Sync + 'static {
    move |s: &mut bevy::image::ImageLoaderSettings| {
        s.is_srgb = !linear;
        s.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
            anisotropy_clamp: 8,
            ..bevy::image::ImageSamplerDescriptor::linear()
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_garden(
    commands: &mut Commands,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    gravel_mats: &mut Assets<crate::gravel::GravelMaterial>,
    rock_mats: &mut crate::render::RockMaterials,
    lib: &crate::rocks::RockLibrary,
    bed: &Bed,
) {
    let noise = crate::trees::land_noise();
    // A garden is level: the gravel is a terrace at the footprint's highest ground.
    let (nu, nv) = (101usize, 53usize);
    let mut level = f32::MIN;
    let mut lowest = f32::MAX;
    for j in 0..nv {
        for i in 0..nu {
            let y = garden_point(
                bed,
                &noise,
                GARDEN_U * i as f32 / (nu - 1) as f32,
                GARDEN_V * j as f32 / (nv - 1) as f32,
            )
            .y;
            level = level.max(y);
            lowest = lowest.min(y);
        }
    }
    info!(
        "dry garden: level {level:.2} m, ground falls {:.2} m below it",
        level - lowest
    );
    // The gravel itself is simulated (gravel.rs) from the raked field tools/karesansui.py writes;
    // the textures add the grain and the moss islands.
    let mut field = match crate::gravel::Field::load(
        &crate::assets_dir().join("textures/karesansui_field.bin"),
    ) {
        Ok(f) => f,
        Err(e) => {
            error!("gravel field: {e}; the garden starts flat");
            let n = crate::gravel::NU * crate::gravel::NV;
            crate::gravel::Field::new(
                crate::gravel::NU,
                crate::gravel::NV,
                GARDEN_U / (crate::gravel::NU - 1) as f32,
                GARDEN_V / (crate::gravel::NV - 1) as f32,
                vec![crate::gravel::REST; n],
                vec![false; n],
            )
        }
    };
    // The moon-viewing cone, after Ginkakuji's kogetsudai (`tsukimi.rs`).
    crate::tsukimi::raise_cone(&mut field);
    let sim = crate::gravel::Gravel::new(field, level, GRAVEL_LIFT, meshes);
    let gravel = gravel_mats.add(bevy::pbr::ExtendedMaterial {
        extension: crate::gravel::GravelExt::default(),
        base: StandardMaterial {
            base_color_texture: Some(
                assets
                    .load_builder()
                    .with_settings(repeat_settings(false))
                    .load("textures/karesansui_color.png"),
            ),
            normal_map_texture: Some(
                assets
                    .load_builder()
                    .with_settings(repeat_settings(true))
                    .load("textures/karesansui_normal.png"),
            ),
            perceptual_roughness: 0.9,
            reflectance: 0.25,
            ..default()
        },
    });
    // The rake lifts ridges a little above the mesh's first bounds.
    commands.spawn((
        Mesh3d(sim.mesh()),
        MeshMaterial3d(gravel),
        bevy::camera::visibility::NoFrustumCulling,
        Name::new("dry garden"),
    ));
    commands.insert_resource(sim);

    // Its edge: weathered cedar boards on edge, which also hide the gravel's edge (`edging.rs`).
    crate::edging::spawn(commands, assets, level + GRAVEL_LIFT);

    // The stones: photo-scanned rocks from the river's own set, set into the gravel.
    for (n, (u, v, r)) in GARDEN_STONES.into_iter().enumerate() {
        let kind = (n * 2 + 1) % lib.kinds.len();
        let k = &lib.kinds[kind];
        let scale = r / k.radius;
        let height = (k.y_max - k.y_min) * scale;
        let at = garden_point(bed, &noise, u, v);
        let rock = crate::rocks::Rock {
            kind,
            pos: [
                at.x,
                level + GRAVEL_LIFT - 0.25 * height - k.y_min * scale,
                at.z,
            ],
            yaw: n as f32 * 2.1 + 0.4,
            scale,
        };
        let e = crate::render::spawn_rock(commands, assets, materials, rock_mats, lib, &rock);
        crate::render::cool_rock(commands, assets, materials, rock_mats, lib, rock.kind, e);
        // Scenery, not river rocks: the brush's reset must leave them be.
        commands
            .entity(e)
            .remove::<crate::render::RockEntity>()
            .insert(crate::render::Mossy(0.8));
    }
}

/// Stone lanterns: one by the bridge on each bank.
const LANTERNS: [(f32, f32, f32); 2] = [(16.4, 1.0, 0.9), (13.0, -1.0, 0.7)];

/// Height of each firebox's floor above its lantern's base (`tools/blender/lantern.py`): the
/// kasuga lantern's, and the snow-viewing lantern's (`--style yukimi`).
const FLOOR_Y: f32 = 0.79;
const YUKIMI_FLOOR_Y: f32 = 0.34;
/// The candle on each firebox floor: its radius and height, meters.
const CANDLE: (f32, f32) = (0.014, 0.045);
/// The middle of the flame above its wick, where the light sits, meters.
const FLAME_MID: f32 = 0.02;
/// Height of the flame's middle above the lantern's base.
const FLAME_Y: f32 = FLOOR_Y + CANDLE.1 + FLAME_MID;
const YUKIMI_FLAME_Y: f32 = YUKIMI_FLOOR_Y + CANDLE.1 + FLAME_MID;
/// The flame's quad, meters: wide enough for the tip to sway, tall enough for it to stretch.
const FLAME_QUAD: (f32, f32) = (0.05, 0.1);
/// The flame's core luminance, in the scene's light units: bright enough to bloom against
/// daylight at the camera's exposure, as the emissive sphere it replaced (30 000) did.
const FLAME_GLOW: f32 = 40_000.0;
/// The highest the flame's core may sit on screen, stops above middle gray (`highlight.rs`).
/// By day it sits at about +4.5, a stop under this, and is untouched; at night's exposure the
/// physical 40 000 would sit near +14, far past white, and burned to a white blob with a bloom
/// a hand wide. At +5 the core reads yellow-white and the envelope stays orange.
const FLAME_CEILING: f32 = 5.0;
/// Each candle's light, lumens, by day; it rises fourfold through the evening (`flicker_flames`).
const CANDLE_LUMENS: f32 = 2_500.0;
/// The most a candle may light a white card a meter away, stops above middle gray. A meter is
/// about the ground round the lantern's foot. At dusk the candle sits under it, as before; at
/// night its 10 000 lumens lit that card at +6.7 stops, so the ground round each lantern and
/// the firebox inside burned to clipped yellow-white (15 percent of the firebox's pixels at
/// camera 7). The firebox's walls are a seventh of a meter from the flame, the ground nearly a
/// meter, so one light cannot show both at their own levels: at +1.5 the firebox read and the
/// pool all but vanished; at +2.25 the walls sit high on the tone mapper's shoulder, still warm,
/// and the grass round the foot is lit enough to show its texture.
const CANDLE_CEILING: f32 = 2.25;
const CANDLE_CARD_M: f32 = 1.0;
/// The snow-viewing lantern's turn about its axis, radians.
pub const YUKIMI_YAW: f32 = 0.5;

/// A candle flame in a lantern: the light and the drawn flame together. `flicker_flames` turns
/// it to the camera and moves its light, lean and height on one noise.
#[derive(Component)]
pub struct Flame {
    phase: f32,
    /// Its lantern's turn about the vertical, undone to face the camera.
    yaw: f32,
}

/// A candle flame, drawn by `shaders/flame.wesl` and added to the scene like light.
pub type FlameMaterial = ExtendedMaterial<StandardMaterial, FlameExt>;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct FlameExt {
    /// x: phase (s), y: lean of the tip (half-widths), z: height scale, w: core luminance.
    #[uniform(100)]
    pub flame: Vec4,
}

impl MaterialExtension for FlameExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/flame.wesl".into()
    }
}

/// Where each lantern's flame burns, in world space (the light sits at the lantern's origin
/// raised by `FLAME_Y`; the lanterns are never tilted).
pub fn lantern_flames(bed: &Bed) -> Vec<Vec3> {
    let shape = Bed::shape();
    let noise = crate::trees::land_noise();
    LANTERNS
        .into_iter()
        .map(|(x, side, set_back)| {
            let z = shape.center_z(x) + side * (shape.half_width(x) + set_back);
            Vec3::new(
                x,
                crate::trees::ground_at(bed, &noise, x, z) - 0.04 + FLAME_Y,
                z,
            )
        })
        .chain(crate::pond::yukimi_spot(bed).map(|at| at + Vec3::Y * YUKIMI_FLAME_Y))
        .collect()
}

/// The stream's source: boulders across the head of the channel at x = 0, where the simulated
/// water starts, so it seems to spill out from among them at the foot of the rise behind
/// (`render::surroundings_height`) instead of starting at a straight cut edge.
/// (u across the channel in half-widths, x, radius, how far the top stands above the water or
/// the bank, whichever is higher).
const SOURCE: [(f32, f32, f32, f32); 10] = [
    // Behind the head, the tallest.
    (-0.75, -0.75, 0.8, 1.0),
    (0.1, -0.95, 0.9, 1.25),
    (0.85, -0.7, 0.75, 0.9),
    // Lower stones at the edge of the water, the stream slipping out between them.
    (-0.4, 0.2, 0.55, 0.4),
    (0.5, 0.28, 0.5, 0.32),
    (0.05, 0.05, 0.38, 0.22),
    // Filling the gaps at the channel's sides, where the water's edge showed.
    (-0.95, 0.12, 0.45, 0.3),
    (1.0, 0.18, 0.45, 0.35),
    // One on each bank.
    (-1.45, 0.15, 0.55, 0.35),
    (1.5, 0.3, 0.5, 0.3),
];

pub fn spawn_source(
    commands: &mut Commands,
    assets: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
    rock_mats: &mut crate::render::RockMaterials,
    lib: &crate::rocks::RockLibrary,
    bed: &Bed,
) {
    let shape = Bed::shape();
    let noise = crate::trees::land_noise();
    // The garden's gray kinds, tallest for their width first: the scans of moss rock are low
    // and wide, and a source wants upright stones.
    let mut kinds = garden_kinds(lib);
    let aspect = |k: usize| (lib.kinds[k].y_max - lib.kinds[k].y_min) / (2.0 * lib.kinds[k].radius);
    kinds.sort_by(|a, b| aspect(*b).total_cmp(&aspect(*a)));
    let water = bed.sample(0.05, shape.center_z(0.0)) + crate::bed::INFLOW_DEPTH;
    for (n, (u, x, radius, rise)) in SOURCE.into_iter().enumerate() {
        let z = shape.center_z(0.0) + u * shape.half_width(0.0);
        // The back row takes the tallest shapes; the rest cycle through the others.
        let kind = if n < 3 {
            kinds[n % kinds.len()]
        } else {
            kinds[(n * 3 + 1) % kinds.len()]
        };
        let k = &lib.kinds[kind];
        let scale = radius / k.radius;
        // The lowest ground under the stone, which its base must reach.
        let ground = (0..8)
            .map(|j| {
                let a = j as f32 * std::f32::consts::FRAC_PI_4;
                crate::trees::ground_at(
                    bed,
                    &noise,
                    x + 0.7 * radius * a.cos(),
                    z + 0.7 * radius * a.sin(),
                )
            })
            .fold(f32::MAX, f32::min);
        let top = water.max(crate::trees::ground_at(bed, &noise, x, z)) + rise;
        // Stretched upright, at most 1.7 times, only if it cannot otherwise reach both.
        let height = (k.y_max - k.y_min) * scale;
        let stretch = ((top - ground + 0.08) / height).clamp(1.0, 1.7);
        let rock = crate::rocks::Rock {
            kind,
            pos: [x, 0.0, z],
            yaw: n as f32 * 2.3 + 0.4,
            scale,
        };
        let e = crate::render::spawn_rock(commands, assets, materials, rock_mats, lib, &rock);
        crate::render::cool_rock(commands, assets, materials, rock_mats, lib, rock.kind, e);
        let mut t = crate::render::rock_transform(lib, &rock);
        t.scale.y *= stretch;
        t.translation.y = top - k.y_max * scale * stretch;
        if std::env::var_os("RILL_SOURCE_DEBUG").is_some() {
            println!(
                "source stone {n}: {}, top {top:.2}, base {:.2} over ground {ground:.2}, stretch {stretch:.2}",
                k.name,
                t.translation.y + k.y_min * scale * stretch,
            );
        }
        commands
            .entity(e)
            .insert(t)
            .remove::<crate::render::RockEntity>()
            .insert((Name::new("source stone"), crate::render::Mossy(1.0)));
    }
}

/// The garden pavilion behind the pond (`pond::azumaya_spot`).
pub fn spawn_azumaya(commands: &mut Commands, assets: &AssetServer, bed: &Bed) {
    let Some((at, yaw)) = crate::pond::azumaya_spot(bed) else {
        return;
    };
    commands.spawn((
        WorldAssetRoot(
            assets.load(GltfAssetLabel::Scene(0).from_asset("models/azumaya/azumaya.glb")),
        ),
        Transform::from_translation(at - Vec3::Y * 0.08).with_rotation(Quat::from_rotation_y(yaw)),
        Name::new("azumaya"),
    ));
}

pub fn spawn_lanterns(
    commands: &mut Commands,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    flame_mats: &mut Assets<FlameMaterial>,
    bed: &Bed,
) {
    let shape = Bed::shape();
    let noise = crate::trees::land_noise();
    // The quad stands on the wick: the shader puts the wick a fifth of the way up it.
    let (w, h) = FLAME_QUAD;
    let flame_mesh = meshes.add(Mesh::from(Rectangle::new(w, h)).translated_by(Vec3::new(
        0.0,
        h * 0.3 - FLAME_MID,
        0.0,
    )));
    let candle_mesh = meshes.add(Cylinder::new(CANDLE.0, CANDLE.1));
    let candle_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.87, 0.76),
        perceptual_roughness: 0.45,
        ..default()
    });
    // The two kasuga lanterns by the river, then the snow-viewing lantern by the pond.
    let mut stands: Vec<(&str, Vec3, f32, f32)> = LANTERNS
        .into_iter()
        .enumerate()
        .map(|(n, (x, side, set_back))| {
            let z = shape.center_z(x) + side * (shape.half_width(x) + set_back);
            let y = crate::trees::ground_at(bed, &noise, x, z) - 0.04;
            (
                "models/lantern/lantern.glb",
                Vec3::new(x, y, z),
                0.4 + n as f32 * 1.1,
                FLAME_Y,
            )
        })
        .collect();
    if let Some(at) = crate::pond::yukimi_spot(bed) {
        stands.push((
            "models/yukimi/yukimi.glb",
            at - Vec3::Y * 0.02,
            YUKIMI_YAW,
            YUKIMI_FLAME_Y,
        ));
    }
    for (n, (model, at, yaw, flame_y)) in stands.into_iter().enumerate() {
        let phase = n as f32 * 2.3;
        let flame_mat = flame_mats.add(ExtendedMaterial {
            base: StandardMaterial {
                unlit: true,
                alpha_mode: AlphaMode::Add,
                double_sided: true,
                cull_mode: None,
                fog_enabled: false,
                ..default()
            },
            extension: FlameExt {
                flame: Vec4::new(phase, 0.0, 1.0, FLAME_GLOW),
            },
        });
        commands
            .spawn((
                WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(model))),
                Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)),
                Name::new("stone lantern"),
            ))
            .with_children(|lantern| {
                lantern.spawn((
                    Mesh3d(candle_mesh.clone()),
                    MeshMaterial3d(candle_mat.clone()),
                    Transform::from_xyz(0.0, flame_y - FLAME_MID - CANDLE.1 * 0.5, 0.0),
                    Name::new("lantern candle"),
                ));
                lantern.spawn((
                    Mesh3d(flame_mesh.clone()),
                    MeshMaterial3d(flame_mat),
                    Transform::from_xyz(0.0, flame_y, 0.0),
                    bevy::light::NotShadowCaster,
                    bevy::light::NotShadowReceiver,
                    PointLight {
                        color: Color::srgb(1.0, 0.7, 0.4),
                        intensity: CANDLE_LUMENS,
                        range: 4.0,
                        radius: 0.02,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    // Glows in the evening mist (`mist.rs`).
                    bevy::light::VolumetricLight,
                    Flame { phase, yaw },
                    Name::new("lantern flame"),
                ));
            });
    }
}

/// The soft glow around each lantern after sunset: a camera-facing sprite, added on top of the
/// scene, with a round falloff. A fog volume would be lit by the low sun as well as the flame.
#[derive(Component)]
pub struct Halo;

#[derive(Resource)]
pub struct HaloMaterial(Handle<StandardMaterial>);

/// How bright a halo is at its center at full dusk, added to the scene's linear color.
const HALO_GLOW: f32 = 0.8;

pub fn spawn_halos(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
    bed: &Bed,
) {
    const N: usize = 64;
    let mut data = Vec::with_capacity(N * N * 4);
    for j in 0..N {
        for i in 0..N {
            let p = Vec2::new(i as f32 + 0.5, j as f32 + 0.5) / N as f32 * 2.0 - Vec2::ONE;
            // A bright core and a long, faint skirt, like light in damp air.
            let r = p.length();
            let g = ((1.0 - r).max(0.0)).powi(3) * 0.75 + (-r * r * 18.0).exp() * 0.25;
            let v = (g.clamp(0.0, 1.0) * 255.0) as u8;
            data.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let texture = images.add(Image::new(
        bevy::render::render_resource::Extent3d {
            width: N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        bevy::render::render_resource::TextureFormat::Rgba8Unorm,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    ));
    let material = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        base_color_texture: Some(texture),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        double_sided: true,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    let quad = meshes.add(Rectangle::new(1.3, 1.3));
    let pond = crate::pond::pond_water(bed);
    for flame in lantern_flames(bed) {
        if let Some(pond) = pond {
            commands.spawn((
                Mesh3d(quad.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(flame),
                Visibility::Hidden,
                bevy::light::NotShadowCaster,
                bevy::light::NotShadowReceiver,
                FlameReflection { flame, pond },
                Name::new("lantern reflection"),
            ));
        }
        commands.spawn((
            Mesh3d(quad.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(flame),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
            Halo,
            Name::new("lantern halo"),
        ));
    }
    commands.insert_resource(HaloMaterial(material));
}

/// Turn the halos to the camera and fade them in as the sun goes down.
pub fn glow_halos(
    settings: Res<crate::panel::Settings>,
    halo: Res<HaloMaterial>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera: Query<&GlobalTransform, With<crate::MainCamera>>,
    mut halos: Query<&mut Transform, With<Halo>>,
    mut last: Local<Option<f32>>,
) {
    let glow = crate::bed::smoothstep(0.55, 0.95, settings.dusk) * HALO_GLOW;
    if *last != Some(glow) {
        *last = Some(glow);
        if let Some(mut m) = materials.get_mut(&halo.0) {
            m.base_color = Color::linear_rgb(1.0 * glow, 0.55 * glow, 0.22 * glow);
        }
    }
    let Ok(cam) = camera.single() else { return };
    for mut tf in &mut halos {
        let to = cam.translation() - tf.translation;
        if to.length_squared() > 1e-6 {
            tf.rotation = Transform::IDENTITY.looking_to(-to, Vec3::Y).rotation;
        }
    }
}

/// A flame's reflection in the pond. The water mirrors only the sky, so each lantern's glow
/// is drawn again where the camera would see the flame's mirror image: where the line to the
/// point below the water, as far down as the flame is up, crosses the surface. It lies flat,
/// stretched toward the camera, the streak that small ripples make of a light, and hides when
/// that point is not on open water.
#[derive(Component)]
pub struct FlameReflection {
    flame: Vec3,
    pond: crate::pond::PondWater,
}

/// Width and length of a reflection's streak, as scales of the halo quad.
const STREAK: (f32, f32) = (0.15, 1.2);

pub fn reflect_flames(
    time: Res<Time>,
    camera: Query<&GlobalTransform, With<crate::MainCamera>>,
    mut reflections: Query<(&FlameReflection, &mut Transform, &mut Visibility), Without<Halo>>,
) {
    let Ok(cam) = camera.single() else { return };
    let c = cam.translation();
    let t = time.elapsed_secs();
    for (r, mut tf, mut vis) in &mut reflections {
        let w = r.pond.level;
        let mirror = Vec3::new(r.flame.x, 2.0 * w - r.flame.y, r.flame.z);
        let on = c.y > w + 0.05 && r.flame.y > w;
        let p = c + (mirror - c) * ((c.y - w) / (c.y - mirror.y));
        let shown = on && r.pond.covers(p.x, p.z, 0.15);
        let want = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *vis != want {
            *vis = want;
        }
        if !shown {
            continue;
        }
        let d = (c - p).xz().normalize_or(Vec2::X);
        let yaw = f32::atan2(-d.x, -d.y);
        // The streak wavers a little as the ripples pass.
        let waver = 1.0 + 0.08 * (t * 1.3 + r.flame.x).sin() + 0.05 * (t * 3.1).sin();
        tf.translation = Vec3::new(p.x, w + 0.004, p.z);
        tf.rotation =
            Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        tf.scale = Vec3::new(STREAK.0 * waver, STREAK.1, 1.0);
    }
}

/// Smooth value noise in -1 to 1, for the flames: one octave along a line, seeded.
fn line_noise(t: f32, seed: f32) -> f32 {
    let hash = |i: f32| ((i * 127.1 + seed * 311.7).sin() * 43_758.547).fract();
    let (i, f) = (t.floor(), t.fract());
    let u = f * f * (3.0 - 2.0 * f);
    (hash(i) + (hash(i + 1.0) - hash(i)) * u) * 2.0 - 1.0
}

/// Each candle's flicker: its light, its lean and its height move on one noise, so the flame and
/// the light it throws agree. Mostly 3 to 7 Hz within 15% of full, never near dark, with a slow
/// drift under it, and now and then a draft that sets it fluttering and leaning harder (the
/// electric-candle patents in docs/research/2026-12-15-demo-notes.md give 2 to 10 Hz, best near
/// 5, never repeating and never to zero). The flame turns about the vertical to face the camera.
pub fn flicker_flames(
    time: Res<Time>,
    settings: Res<crate::panel::Settings>,
    camera: Query<&GlobalTransform, With<crate::MainCamera>>,
    exposure: Query<&bevy::camera::Exposure, With<crate::MainCamera>>,
    mut materials: ResMut<Assets<FlameMaterial>>,
    mut flames: Query<(
        &Flame,
        &mut Transform,
        &GlobalTransform,
        &mut PointLight,
        &MeshMaterial3d<FlameMaterial>,
    )>,
) {
    // Candles matter more as the light goes: four times brighter at dusk. Both the light and the
    // drawn flame are held under their ceilings on screen (`highlight.rs`) before they flicker,
    // so the flicker keeps its depth at night.
    let ev = crate::highlight::camera_ev(&exposure);
    let base = crate::highlight::capped_lumens(
        CANDLE_LUMENS * (1.0 + 3.0 * settings.dusk),
        CANDLE_CARD_M,
        CANDLE_CEILING,
        ev,
    );
    let glow = crate::highlight::Emitter::physical(FLAME_GLOW, FLAME_CEILING).luminance(ev);
    let t = time.elapsed_secs();
    let cam = camera.single().ok().map(|c| c.translation());
    for (flame, mut tf, at, mut light, mat) in &mut flames {
        let s = flame.phase;
        let draft = crate::bed::smoothstep(0.35, 0.8, line_noise(t * 0.21, s + 5.0));
        let f = 0.6 * line_noise(t * 4.6, s)
            + 0.3 * line_noise(t * 7.3, s + 1.0)
            + 0.25 * line_noise(t * 0.35, s + 2.0)
            + draft * 0.5 * line_noise(t * 11.0, s + 3.0);
        let lean = 0.25 * line_noise(t * 1.1, s + 4.0) + draft * 0.9 * line_noise(t * 2.3, s + 6.0);
        light.intensity = base * (1.0 + 0.15 * f.clamp(-1.0, 1.0));
        // The light follows the flame's sway by a few millimeters.
        let y = tf.translation.y;
        tf.translation = Vec3::new(0.004 * lean, y, 0.0);
        if let Some(c) = cam {
            let to = c - at.translation();
            tf.rotation = Quat::from_rotation_y(f32::atan2(to.x, to.z) - flame.yaw);
        }
        if let Some(mut m) = materials.get_mut(&mat.0) {
            m.extension.flame = Vec4::new(s, lean, 1.0 + 0.1 * f, glow * (1.0 + 0.1 * f));
        }
    }
}

/// Stepping stones (tobi-ishi) from the bridge's garden-side foot to the garden's upstream end:
/// centers on the ground and footprint radii, meters. Grass stays clear of them.
/// The middle of the bridge, on the channel's center line.
pub fn bridge_center() -> Vec2 {
    Vec2::new(BRIDGE_X, Bed::shape().center_z(BRIDGE_X))
}

/// Where the bridge comes down on the bank on `side` (-1 near, +1 far).
pub fn bridge_foot(_bed: &Bed, side: f32) -> Option<Vec2> {
    let shape = Bed::shape();
    let x = BRIDGE_X;
    let along = Vec2::new(
        1.0,
        (shape.center_z(x + 0.05) - shape.center_z(x - 0.05)) / 0.1,
    )
    .normalize();
    let across = Vec2::new(-along.y, along.x);
    let center = bridge_center();
    [
        center - across * BRIDGE_HALF_SPAN,
        center + across * BRIDGE_HALF_SPAN,
    ]
    .into_iter()
    .find(|e| (e.y - center.y).signum() == side)
}

/// Every stepping stone in the scene: the path to the dry garden and the path to the koi pond.
pub fn stepping_stones(bed: &Bed) -> Vec<(Vec2, f32)> {
    let mut stones = garden_path(bed);
    stones.extend(crate::pond::path_stones(bed));
    stones
}

fn garden_path(bed: &Bed) -> Vec<(Vec2, f32)> {
    let shape = Bed::shape();
    let noise = crate::trees::land_noise();
    let x = BRIDGE_X;
    let along = Vec2::new(
        1.0,
        (shape.center_z(x + 0.05) - shape.center_z(x - 0.05)) / 0.1,
    )
    .normalize();
    let across = Vec2::new(-along.y, along.x);
    let center = Vec2::new(x, shape.center_z(x));
    let foot = [
        center - across * BRIDGE_HALF_SPAN,
        center + across * BRIDGE_HALF_SPAN,
    ]
    .into_iter()
    .find(|e| (e.y - center.y).signum() == GARDEN_SIDE)
    .expect("a bridge foot on the garden side");
    // Step off the bridge, then turn downstream along the bank to the garden's short side.
    let start = foot + (foot - center).normalize() * 0.45;
    let bend = start + (foot - center).normalize() * 1.1;
    let end = garden_point(bed, &noise, -0.55, GARDEN_V * 0.45).xz();
    let mut stones = Vec::new();
    let mut rng = crate::bed::Rng::new(77);
    let path = |t: f32| {
        // Quadratic Bezier through the bend: a gentle curve rather than a straight run.
        let a = start.lerp(bend, t);
        let b = bend.lerp(end, t);
        a.lerp(b, t)
    };
    let length: f32 = (0..64)
        .map(|i| path(i as f32 / 64.0).distance(path((i + 1) as f32 / 64.0)))
        .sum();
    let count = (length / 0.62).round().max(2.0) as usize;
    for i in 0..=count {
        let t = i as f32 / count as f32;
        let p = path(t);
        let d = (path((t + 0.01).min(1.0)) - path((t - 0.01).max(0.0))).normalize();
        // Stones alternate a little to each side, as feet fall.
        let side = Vec2::new(-d.y, d.x) * if i % 2 == 0 { 0.07 } else { -0.07 };
        stones.push((p + side + d * rng.range(-0.04, 0.04), rng.range(0.19, 0.26)));
    }
    stones
}

pub fn spawn_stepping_stones(
    commands: &mut Commands,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    bed: &Bed,
) {
    let noise = crate::trees::land_noise();
    // Flat stones set a few centimeters proud, as tobi-ishi are, laid to the slope of the
    // ground under them, with the wall running down past where the ground strays from that
    // slope so no side lifts clear of the soil. Set level on the highest ground instead, the
    // stones on the bank stood 20 cm proud on their downhill side.
    const PROUD: f32 = 0.05;
    let material = materials.add(crate::slab::slab_material(assets));
    for (n, (c, radius)) in stepping_stones(bed).into_iter().enumerate() {
        let seat = crate::slab::seat(
            |x, z| crate::trees::ground_at(bed, &noise, x, z),
            c,
            radius * 0.9,
        );
        let mesh = crate::slab::slab_mesh(700 + n as u64, radius, PROUD, -seat.stray - 0.08);
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(c.x, seat.height, c.y).with_rotation(
                Quat::from_rotation_arc(Vec3::Y, seat.normal)
                    * Quat::from_rotation_y(n as f32 * 1.7 + 0.3),
            ),
            Name::new("stepping stone"),
            // On the rock material, so rain wets it and pools in its hollows (`rain.rs`).
            crate::render::Mossy(0.0),
        ));
    }
}

/// A bamboo fence (`tools/blender/fence.py`) along the garden's back edge, bay by bay, each bay
/// stretched a little to span its chord of the curving edge.
pub fn spawn_fence(commands: &mut Commands, assets: &AssetServer, bed: &Bed) {
    const BAY: f32 = 1.8;
    const BACK: f32 = 0.3;
    let noise = crate::trees::land_noise();
    let (u0, u1) = (-0.35, GARDEN_U + 0.35);
    let bays = ((u1 - u0) / BAY).round().max(1.0) as usize;
    let step = (u1 - u0) / bays as f32;
    let point = |u: f32| garden_point(bed, &noise, u, GARDEN_V + BACK);
    let bay = assets.load(GltfAssetLabel::Scene(0).from_asset("models/fence/bay.glb"));
    for i in 0..bays {
        let (a, b) = (
            point(u0 + step * i as f32),
            point(u0 + step * (i + 1) as f32),
        );
        let d = (b - a).xz();
        commands.spawn((
            WorldAssetRoot(bay.clone()),
            Transform::from_translation(a)
                .with_rotation(Quat::from_rotation_y(f32::atan2(-d.y, d.x)))
                .with_scale(Vec3::new(d.length() / BAY, 1.0, 1.0)),
            Name::new("fence bay"),
        ));
    }
    commands.spawn((
        WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset("models/fence/post.glb"))),
        Transform::from_translation(point(u1)),
        Name::new("fence post"),
    ));
}

/// Bamboo (`tools/blender/bamboo.py`): a clump behind the dry garden's fence, its length along
/// the fence, one behind the tsukubai, a green screen at the basin's back, and five more stands
/// of two clumps around the grounds (`BAMBOO_STANDS`).
pub fn spawn_bamboo(commands: &mut Commands, assets: &AssetServer, bed: &Bed) {
    let noise = crate::trees::land_noise();
    for (name, at, yaw, scale) in bamboo_groves(bed) {
        let ground = crate::trees::ground_at(bed, &noise, at.x, at.z);
        commands.spawn((
            WorldAssetRoot(
                assets
                    .load(GltfAssetLabel::Scene(0).from_asset(format!("models/bamboo/{name}.glb"))),
            ),
            Transform::from_xyz(at.x, ground - 0.05, at.z)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::splat(scale)),
            Name::new(format!("bamboo {name}")),
        ));
    }
}

/// Stands of bamboo beyond the first two clumps: (center x, center z in meters, then for each of
/// its clumps: model, offset x, offset z, yaw in turns, scale). Real bamboo spreads by rhizome
/// into dense stands, so each is two or three clumps 1.1 to 1.6 m apart, and they sit where they
/// frame something: the pavilion's flanks, the dry garden's two ends, the far bank past the
/// last sakura. None stands in front of a reference camera's view.
#[allow(clippy::type_complexity)]
const BAMBOO_STANDS: [(f32, f32, &[(&str, f32, f32, f32, f32)]); 5] = [
    (
        2.4,
        15.4,
        &[
            ("grove_a", -0.6, 0.5, 0.12, 1.0),
            ("grove_b", 0.7, -0.6, 0.58, 0.85),
        ],
    ),
    (
        8.6,
        15.2,
        &[
            ("grove_b", -0.5, -0.4, 0.31, 0.95),
            ("grove_a", 0.8, 0.5, 0.74, 1.15),
        ],
    ),
    (
        15.0,
        -3.6,
        &[
            ("grove_a", -0.4, 0.4, 0.42, 0.9),
            ("grove_b", 0.8, -0.5, 0.05, 1.05),
        ],
    ),
    (
        23.0,
        -6.4,
        &[
            ("grove_b", 0.0, 0.7, 0.88, 1.1),
            ("grove_a", 0.5, -0.8, 0.27, 0.8),
        ],
    ),
    (
        21.5,
        10.6,
        &[
            ("grove_a", -0.7, 0.2, 0.66, 1.2),
            ("grove_b", 0.6, -0.5, 0.19, 0.9),
        ],
    ),
];

/// Each bamboo clump's model, center on the ground, yaw and scale.
pub fn bamboo_groves(bed: &Bed) -> Vec<(&'static str, Vec3, f32, f32)> {
    let noise = crate::trees::land_noise();
    let along_garden = {
        let (a, b) = (
            garden_point(bed, &noise, GARDEN_U * 0.5, GARDEN_V + 1.4),
            garden_point(bed, &noise, GARDEN_U * 0.6, GARDEN_V + 1.4),
        );
        (b - a).xz()
    };
    let mut groves = vec![(
        "grove_a",
        garden_point(bed, &noise, GARDEN_U * 0.56, GARDEN_V + 1.45),
        f32::atan2(-along_garden.y, along_garden.x),
        1.0,
    )];
    if let Some(frame) = crate::pond::tsukubai_frame(bed) {
        let behind = frame.transform_point(Vec3::new(-1.35, 0.0, 0.2));
        let yaw = frame.rotation.to_euler(EulerRot::YXZ).0 + std::f32::consts::FRAC_PI_2;
        groves.push(("grove_b", behind, yaw, 1.0));
    }
    for &(cx, cz, clumps) in &BAMBOO_STANDS {
        for &(name, dx, dz, turns, scale) in clumps {
            groves.push((
                name,
                Vec3::new(cx + dx, 0.0, cz + dz),
                turns * std::f32::consts::TAU,
                scale,
            ));
        }
    }
    for g in &mut groves {
        g.1.y = crate::trees::ground_at(bed, &noise, g.1.x, g.1.z);
    }
    groves
}

/// Where bamboo leaves rustle: the two first clumps and the middle of each stand. One sound per
/// stand, since the clumps in it share one gust.
pub fn bamboo_rustle_spots(bed: &Bed) -> Vec<Vec3> {
    let noise = crate::trees::land_noise();
    let mut spots: Vec<Vec3> = bamboo_groves(bed).iter().take(2).map(|g| g.1).collect();
    for &(cx, cz, _) in &BAMBOO_STANDS {
        spots.push(Vec3::new(
            cx,
            crate::trees::ground_at(bed, &noise, cx, cz),
            cz,
        ));
    }
    spots
}

/// Where the pine's trunk meets the ground.
pub fn pine_spot(bed: &Bed) -> Vec3 {
    garden_point(bed, &crate::trees::land_noise(), -0.9, GARDEN_V + 0.95)
}

/// Where wind is heard in the leaves (`audio::LeafStyle`): in the crown of every sakura, both
/// maples and the pine, and in each bamboo stand.
pub fn leaf_spots(bed: &Bed) -> Vec<Vec3> {
    let mut spots: Vec<Vec3> = crate::trees::plantings(bed)
        .into_iter()
        .map(|(base, _, _, scale)| base + Vec3::Y * 2.8 * scale)
        .collect();
    spots.extend(
        maple_spots(bed)
            .into_iter()
            .map(|(at, _, _, scale)| at + Vec3::Y * 3.0 * scale),
    );
    spots.push(pine_spot(bed) + Vec3::Y * 2.5);
    spots.extend(
        bamboo_rustle_spots(bed)
            .into_iter()
            .map(|at| at + Vec3::Y * 2.5),
    );
    spots
}

/// Red-leaved Japanese maples (`tools/blender/sakura.py --species maple`): one at the dry
/// garden's downstream back corner, one beyond the koi pond. (ground point, model, yaw, scale)
pub fn maple_spots(bed: &Bed) -> Vec<(Vec3, &'static str, f32, f32)> {
    let noise = crate::trees::land_noise();
    let mut spots = vec![(
        garden_point(bed, &noise, GARDEN_U + 0.4, GARDEN_V + 1.1),
        "maple_a",
        2.2,
        0.68,
    )];
    if let Some(at) = crate::pond::maple_spot(bed) {
        spots.push((at, "maple_b", 0.9, 0.62));
    }
    spots
}

pub fn spawn_maples(commands: &mut Commands, assets: &AssetServer, bed: &Bed) {
    for (at, model, yaw, scale) in maple_spots(bed) {
        commands.spawn((
            WorldAssetRoot(
                assets
                    .load(GltfAssetLabel::Scene(0).from_asset(format!("models/{model}/maple.glb"))),
            ),
            Transform::from_xyz(at.x, at.y - 0.08, at.z)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::splat(scale)),
            Name::new("maple"),
        ));
    }
}

/// Karikomi, clipped shrub mounds (`tools/blender/karikomi.py`): a run of them along the dry
/// garden's back edge, a pair at each lantern and at the bridge's near foot, and a few around the
/// pond. Spots that would sit on a stepping stone or a tree trunk are dropped.
pub fn spawn_karikomi(commands: &mut Commands, assets: &AssetServer, bed: &Bed) {
    const VARIANTS: [&str; 5] = [
        "box_low",
        "box_round",
        "azalea_pink",
        "azalea_white",
        "azalea_coral",
    ];
    for (at, variant, r, yaw) in karikomi_spots(bed) {
        commands.spawn((
            WorldAssetRoot(
                assets.load(
                    GltfAssetLabel::Scene(0)
                        .from_asset(format!("models/karikomi/{}.glb", VARIANTS[variant])),
                ),
            ),
            Transform::from_xyz(at.x, at.y - 0.04 * r, at.z)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::splat(r)),
            Name::new(format!("karikomi {}", VARIANTS[variant])),
        ));
    }
}

/// Where the karikomi stand: (ground point, model variant, horizontal radius in meters, yaw).
/// The walker reads them as solids.
pub fn karikomi_spots(bed: &Bed) -> Vec<(Vec3, usize, f32, f32)> {
    let shape = Bed::shape();
    let noise = crate::trees::land_noise();
    // (ground point, variant, horizontal radius in meters)
    let mut spots: Vec<(Vec3, usize, f32)> = Vec::new();
    for (u, dv, variant, r) in [
        (0.35, 0.5, 0, 0.75),
        (1.15, 0.45, 2, 0.5),
        (1.7, 0.6, 0, 0.45),
        (3.55, 0.45, 3, 0.5),
        (4.25, 0.55, 1, 0.55),
        (4.9, 0.4, 4, 0.42),
    ] {
        spots.push((garden_point(bed, &noise, u, GARDEN_V + dv), variant, r));
    }
    for (i, (x, side, set_back)) in LANTERNS.into_iter().enumerate() {
        for (dx, extra, variant, r) in [(0.55, 0.25, [2, 4][i], 0.38), (-0.4, 0.55, 0, 0.32)] {
            let x = x + dx;
            let z = shape.center_z(x) + side * (shape.half_width(x) + set_back + extra);
            spots.push((
                Vec3::new(x, crate::trees::ground_at(bed, &noise, x, z), z),
                variant,
                r,
            ));
        }
    }
    if let Some(foot) = bridge_foot(bed, -1.0) {
        for (dx, variant, r) in [(-1.1, 3, 0.45), (1.2, 0, 0.5)] {
            let (x, z) = (foot.x + dx, foot.y - 0.5);
            spots.push((
                Vec3::new(x, crate::trees::ground_at(bed, &noise, x, z), z),
                variant,
                r,
            ));
        }
    }
    for (i, at) in crate::pond::shrub_spots(bed).into_iter().enumerate() {
        spots.push((
            at,
            [2, 0, 1, 3, 0][i % 5],
            [0.36, 0.32, 0.26, 0.4, 0.3][i % 5],
        ));
    }
    let stones = stepping_stones(bed);
    let mut trunks: Vec<Vec2> = crate::trees::plantings(bed)
        .iter()
        .map(|p| p.0.xz())
        .collect();
    trunks.extend(maple_spots(bed).iter().map(|m| m.0.xz()));
    let mut rng = crate::bed::Rng::new(411);
    let mut placed = Vec::new();
    for (at, variant, r) in spots {
        let clear = stones
            .iter()
            .all(|(c, sr)| c.distance(at.xz()) > sr + r + 0.1)
            && trunks.iter().all(|t| t.distance(at.xz()) > r + 0.35);
        let yaw = rng.range(0.0, std::f32::consts::TAU);
        if clear {
            placed.push((at, variant, r, yaw));
        }
    }
    placed
}

/// The garden pine (`tools/blender/pine.py`) at the dry garden's upstream back corner, its
/// trunk leaning out over the gravel toward the river.
pub fn spawn_pine(commands: &mut Commands, assets: &AssetServer, bed: &Bed) {
    let noise = crate::trees::land_noise();
    let at = pine_spot(bed);
    let toward = garden_point(bed, &noise, GARDEN_U * 0.3, GARDEN_V * 0.2);
    let d = (toward - at).xz();
    commands.spawn((
        WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset("models/pine/pine.glb"))),
        Transform::from_translation(at - Vec3::Y * 0.05)
            .with_rotation(Quat::from_rotation_y(f32::atan2(-d.y, d.x)))
            .with_scale(Vec3::splat(1.2)),
        Name::new("garden pine"),
    ));
}

/// Rock kinds quiet enough for the garden: gray and mossy stone, without the orange granite of
/// the Namaqualand boulders, which glows in the low sun.
pub fn garden_kinds(lib: &crate::rocks::RockLibrary) -> Vec<usize> {
    let quiet: Vec<usize> = (0..lib.kinds.len())
        .filter(|&k| !lib.kinds[k].gltf.contains("namaqualand"))
        .collect();
    if quiet.is_empty() {
        (0..lib.kinds.len()).collect()
    } else {
        quiet
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prints how far the ground falls across a garden footprint at each candidate spot, to pick
    /// a level one: `cargo test garden_scan -- --nocapture --ignored`.
    #[test]
    #[ignore]
    fn garden_scan() {
        let bed = Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        let shape = Bed::shape();
        let mut found = Vec::new();
        for side in [-1.0f32, 1.0] {
            for x10 in (0..=20).step_by(1) {
                let x0 = x10 as f32;
                for back in [0.85f32, 2.0, 3.5] {
                    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                    for j in 0..14 {
                        for i in 0..26 {
                            let x = x0 + GARDEN_U * i as f32 / 25.0;
                            let v = GARDEN_V * j as f32 / 13.0;
                            let z = shape.center_z(x) + side * (shape.half_width(x) + back + v);
                            let y = crate::trees::ground_at(&bed, &noise, x, z);
                            lo = lo.min(y);
                            hi = hi.max(y);
                        }
                    }
                    found.push((hi - lo, side, x0, back));
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (fall, side, x0, back) in found.iter().take(12) {
            println!("side {side:+} x {x0:4.1} back {back:.2}: falls {fall:.2}");
        }
    }
}
