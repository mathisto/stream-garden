//! The koi pond's reflection: a second camera mirrored in the pond's surface renders what the
//! water reflects (the banks, the bamboo, the trees, the sky) into an image, which the water's
//! shader adds by Fresnel (`assets/shaders/pond.wesl`).
//!
//! Adapted from Bevy's `examples/3d/mirror.rs`: the mirror camera is the main camera reflected
//! through the water plane, with culling inverted for the flipped winding, and its near plane
//! tilted onto the water (an oblique near plane), so nothing under the water, the koi or the
//! silt, shows in the reflection. It renders in HDR with no tonemapping and
//! the main camera's exposure, so the water adds linear light the main camera's tonemapper then
//! treats like the rest of the scene. It renders only while the pond is in view.
//!
//! It has no sky: Bevy's atmosphere on a second camera stopped the main camera's frames reaching
//! the window (black or missing screenshots, 2026-12-13). It clears to transparent instead, and
//! where it saw nothing the water keeps the environment map's reflection of the sky, which is
//! right there: the sky is the one thing that map holds.

use bevy::{
    camera::{
        RenderTarget,
        primitives::{Frustum, Sphere},
    },
    core_pipeline::tonemapping::Tonemapping,
    math::Vec3A,
    pbr::{DistanceFog, ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType, TextureFormat},
    shader::ShaderRef,
    window::{PrimaryWindow, WindowResized},
};

use crate::{MainCamera, ripple::PondRipples};

pub type PondMaterial = ExtendedMaterial<StandardMaterial, PondExt>;

/// The pond water's shader: the base material lit as usual, plus the mirror image by Fresnel,
/// the water column's absorption and refraction, and the ripples.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct PondExt {
    #[texture(100)]
    #[sampler(101)]
    pub mirror: Handle<Image>,
    /// x: 1 / the sky light's intensity. `time_of_day` raises that intensity as a fill for the
    /// shade after sunset; the sky seen in the water must stay the sky.
    #[uniform(102)]
    pub sky: Vec4,
    #[uniform(103)]
    pub optics: PondOptics,
    #[uniform(104)]
    pub ripples: PondRipples,
    /// The pond's blood fraction times 1000 (`blood.rs`, `PondBlood`): R32Float, filtered by
    /// the shader itself.
    #[texture(105, sample_type = "float", filterable = false)]
    pub blood: Handle<Image>,
    /// x, z of the blood grid's corner and 1 / its width and depth (m).
    #[uniform(106)]
    pub blood_area: Vec4,
}

/// How the water bends and dims what lies under it.
#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub struct PondOptics {
    /// rgb: the extinction per meter of water column, beam attenuation plus the veil's own
    /// scattering; w: the longest path through water (m) the shader will believe, where the
    /// ray left the screen and it has only the unrefracted column to go by.
    pub absorb: Vec4,
    /// x: gain on the refraction offset (1 is Snell's law for the column), y: how far one unit
    /// of surface slope moves the reflection on screen (fraction of the screen height),
    /// z: slope of the faint breeze that is never quite still.
    pub misc: Vec4,
}

impl Default for PondOptics {
    /// A filtered, UV-clarified koi pond's water, of about 1.5 m Secchi depth: clear to the floor
    /// of our 35 cm pond, as a kept ornamental pond is. The extension guidance in
    /// `docs/research/koi/optics.md` (1.3), 0.3 to 0.6 m, is for fertilized fishing ponds kept
    /// green on purpose; 1.5 m is our estimate for a filtered one. At 0.75 m (the value before)
    /// koi 10 to 25 cm down faded under the sky's reflection from a few meters away. The disk is
    /// seen over a down-and-up path, so its contrast fades as exp(-(c + Kd) z) and a 2% contrast
    /// threshold at z = SD gives c + Kd = 3.9 / SD = 2.6 per meter. Pond water is not neutral:
    /// what algae there is absorbs blue and red and passes green, so the channels are spread
    /// about that mean: red 3.1 (red is also what pure water takes first), blue 2.6, green 2.1
    /// per meter. A koi 10 cm down keeps about 54, 66 and 59 percent of its color through the
    /// slanted path.
    fn default() -> Self {
        Self {
            absorb: Vec4::new(3.1, 2.1, 2.6, 1.2),
            misc: Vec4::new(1.0, 0.9, 0.004, 0.0),
        }
    }
}

impl MaterialExtension for PondExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/pond_bloodriver.wesl".into()
    }
}

/// The pond's surface: its height, and a sphere around it to tell whether it is in view.
#[derive(Component)]
pub struct PondSurface {
    pub level: f32,
    pub center: Vec3,
    pub radius: f32,
}

#[derive(Component)]
pub struct MirrorCamera;

/// The image the mirror camera renders into.
#[derive(Resource)]
pub struct MirrorImage(pub Handle<Image>);

/// The render layer of things the main camera sees and the mirror leaves out.
const UNREFLECTED: usize = 1;

/// For things the water need not reflect: the grass, whose fine blades made no visible
/// difference to the reflection in side-by-side shots, and which is many of the scene's
/// triangles.
pub fn unreflected() -> bevy::camera::visibility::RenderLayers {
    bevy::camera::visibility::RenderLayers::layer(UNREFLECTED)
}

/// The render layer of things only the mirror sees: the moon's reflection, drawn brighter than
/// the moon itself (`moon.rs`).
const MIRROR_ONLY: usize = 2;

pub fn mirror_only() -> bevy::camera::visibility::RenderLayers {
    bevy::camera::visibility::RenderLayers::layer(MIRROR_ONLY)
}

/// The main camera sees both the reflected layer (0) and the unreflected one.
pub fn main_layers() -> bevy::camera::visibility::RenderLayers {
    bevy::camera::visibility::RenderLayers::from_layers(&[0, UNREFLECTED])
}

/// The mirror image is this fraction of the window on each side. Full size: at half size the
/// blossoms' reflection went blocky, and the pass costs the same at a quarter (its cost is the
/// scene's geometry and its own shadow cascades, not pixels).
const SCALE: u32 = 1;
/// The clipping plane sits this far above the water, so the surface itself and anything
/// floating flush on it stay out of the reflection.
const CLIP_LIFT: f32 = 0.005;

fn mirror_image(images: &mut Assets<Image>, size: UVec2) -> Handle<Image> {
    images.add(Image::new_target_texture(
        (size.x / SCALE).max(1),
        (size.y / SCALE).max(1),
        TextureFormat::Rgba16Float,
        None,
    ))
}

pub fn spawn_mirror(
    mut commands: Commands,
    window: Single<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
) {
    let image = mirror_image(
        &mut images,
        UVec2::new(window.physical_width(), window.physical_height()),
    );
    commands.insert_resource(MirrorImage(image.clone()));
    commands.spawn((
        Camera3d::default(),
        Camera {
            // Before the main camera, so the image is ready when the water samples it.
            order: -1,
            // Alpha 0 where the mirror sees only sky.
            clear_color: ClearColorConfig::Custom(Color::NONE),
            // The reflection flips every triangle's winding.
            invert_culling: true,
            is_active: false,
            ..default()
        },
        RenderTarget::Image(image.into()),
        bevy::camera::Hdr,
        Tonemapping::None,
        // Dithering belongs to the tonemapped output, and this image is not one.
        bevy::core_pipeline::tonemapping::DebandDither::Disabled,
        Msaa::Off,
        bevy::camera::Exposure { ev100: 13.0 },
        MirrorCamera,
        bevy::camera::visibility::RenderLayers::from_layers(&[0, MIRROR_ONLY]),
        Name::new("pond mirror camera"),
    ));
}

/// What the mirror copies from the main camera.
type MainView<'a> = (
    &'a Transform,
    &'a Projection,
    &'a Frustum,
    &'a bevy::camera::Exposure,
    Option<&'a DistanceFog>,
    &'a bevy::light::AtmosphereEnvironmentMapLight,
);
/// What the mirror camera sets on itself.
type MirrorView<'a> = (
    Entity,
    &'a mut Camera,
    &'a mut Transform,
    &'a mut Projection,
    &'a mut bevy::camera::Exposure,
);

/// Keeps the mirror camera reflected from the main camera, with its exposure and haze, and
/// running only while the pond is on screen.
pub fn follow_mirror(
    mut commands: Commands,
    main: Single<MainView, (With<MainCamera>, Without<MirrorCamera>)>,
    mirror: Single<MirrorView, With<MirrorCamera>>,
    pond: Query<&PondSurface>,
    mut pond_mats: ResMut<Assets<PondMaterial>>,
    cli: Res<crate::Cli>,
) {
    let (main_t, main_p, frustum, exposure, fog, sky) = *main;
    let unfill = 1.0 / sky.intensity.max(1e-3);
    let stale: Vec<_> = pond_mats
        .iter()
        .filter(|(_, m)| m.extension.sky.x != unfill)
        .map(|(id, _)| id)
        .collect();
    for id in stale {
        if let Some(mut m) = pond_mats.get_mut(id) {
            m.extension.sky.x = unfill;
        }
    }
    let (entity, mut camera, mut mirror_t, mut mirror_p, mut mirror_e) = mirror.into_inner();
    let Ok(pond) = pond.single() else {
        camera.is_active = false;
        return;
    };
    // From under the water there is nothing to mirror (and the clip plane would face the
    // wrong way).
    let in_view = !cli.no_mirror
        && main_t.translation.y > pond.level + 2.0 * CLIP_LIFT
        && frustum.intersects_sphere(
            &Sphere {
                center: Vec3A::from(pond.center),
                radius: pond.radius,
            },
            true,
        );
    if camera.is_active != in_view {
        camera.is_active = in_view;
    }
    if !in_view {
        return;
    }
    let Projection::Perspective(persp) = main_p else {
        return;
    };
    let h = pond.level + CLIP_LIFT;
    // Reflect through the plane y = h: move it to the origin, mirror in y, move it back.
    let reflect = Mat4::from_translation(Vec3::Y * h)
        * Mat4::from_mat3a(bevy::math::reflection_matrix(Vec3::Y))
        * Mat4::from_translation(Vec3::NEG_Y * h);
    *mirror_t = Transform::from_matrix(reflect * main_t.to_matrix());
    // The oblique near plane, as in Bevy's mirror example: the water plane in the main
    // camera's view space, at the camera's distance from it.
    let distance = main_t.translation.y - h;
    let view_from_world = main_t.compute_affine().matrix3.inverse();
    let normal = (view_from_world * Vec3::NEG_Y).normalize();
    *mirror_p = Projection::Perspective(PerspectiveProjection {
        near_clip_plane: normal.extend(distance),
        ..persp.clone()
    });
    if mirror_e.ev100 != exposure.ev100 {
        mirror_e.ev100 = exposure.ev100;
    }
    match fog {
        Some(f) => commands.entity(entity).insert(f.clone()),
        None => commands.entity(entity).remove::<DistanceFog>(),
    };
}

/// Gives the pond's surface the mirrored material once, in place of its plain one.
pub fn mirror_pond(
    mut commands: Commands,
    image: Option<Res<MirrorImage>>,
    blood: Option<Res<crate::blood::PondBlood>>,
    std_mats: Res<Assets<StandardMaterial>>,
    mut pond_mats: ResMut<Assets<PondMaterial>>,
    found: Query<(Entity, &MeshMaterial3d<StandardMaterial>), With<PondSurface>>,
) {
    let (Some(image), Some(blood)) = (image, blood) else {
        return;
    };
    for (e, mat) in &found {
        let Some(base) = std_mats.get(&mat.0) else {
            continue;
        };
        let mut base = base.clone();
        // Water's true F0, 2% (Bevy's F0 is 0.16 x reflectance squared): the mirror now hides
        // the sky behind the banks and trees, as they do.
        base.reflectance = 0.354;
        let pond = pond_mats.add(ExtendedMaterial {
            base,
            extension: PondExt {
                mirror: image.0.clone(),
                sky: Vec4::ONE,
                optics: PondOptics::default(),
                ripples: PondRipples::default(),
                blood: blood.image.clone(),
                blood_area: blood.area(),
            },
        });
        commands
            .entity(e)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(pond));
    }
}

/// A new mirror image when the window changes size.
pub fn resize_mirror(
    mut resized: MessageReader<WindowResized>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut image: ResMut<MirrorImage>,
    mut targets: Query<&mut RenderTarget, With<MirrorCamera>>,
    mut pond_mats: ResMut<Assets<PondMaterial>>,
) {
    if resized.read().last().is_none() {
        return;
    }
    let new = mirror_image(
        &mut images,
        UVec2::new(window.physical_width(), window.physical_height()),
    );
    images.remove(image.0.id());
    image.0 = new.clone();
    for mut t in &mut targets {
        *t = RenderTarget::Image(new.clone().into());
    }
    for (_, m) in pond_mats.iter_mut() {
        m.extension.mirror = new.clone();
    }
}
