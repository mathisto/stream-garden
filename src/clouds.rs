//! The sky's clouds: fair-weather cumulus over the garden, a thin high veil above them, and the
//! cumulus's shadows on the ground. A spring sky is seldom bare.
//!
//! The clouds are drawn on a dome that follows the camera, in `assets/shaders/clouds_v2.wesl`. The
//! dome stands in for the sky beyond the camera's far plane: it only gives each pixel a line of
//! sight, which the shader follows out over the curved Earth to the cloud layers.
//!
//! The cumulus are marched as a volume from `BASE` to `TOP` (the method of Schneider's Horizon
//! Zero Dawn clouds, SIGGRAPH 2015, and Hillaire's Frostbite sky, 2016): a weather map says where
//! cumulus stand and how tall, a 3D Perlin-Worley texture gives each its billows and a finer
//! Worley texture erodes their rims. At each step a short march toward each light measures how
//! much cloud the light crossed (Beer's law), a two-lobed Henyey-Greenstein phase gives the silver
//! lining toward the light, a few octaves of attenuated scattering (Wrenninge's approximation of
//! multiple scattering) keep thick cloud from going black inside, and Schneider's powder term
//! darkens the rims that face the light. Every directional light lights them, so the moon silvers
//! them at night. The light comes from the garden's own lighting through the atmosphere's
//! transmittance, so the clouds redden at dusk on their own; haze along the line of sight fades
//! the far ones into the sky, down to the horizon.
//!
//! Above them a thin layer of cirrostratus and cirrus is one 2D shell at 7.5 km, lit by the same
//! lights through an ice-crystal phase function: where it crosses the sun or the moon it draws the
//! bright aureole of diffraction and a faint 22 degree halo.
//!
//! The cumulus's shadows cross the garden as a texture on each directional light
//! (`DirectionalLightTexture`, a light cookie), which every lit material samples. The texture is
//! baked on the CPU from the same weather map and shape volume the shader marches, along the
//! light, so the shadows on the garden are the clouds overhead, and they move with the same wind.
//! It is baked again when the light turns or the wind has carried the clouds a few hundred meters.
//! Research: `docs/research/2026-12-14-sky-and-clouds.md` and `2026-12-16-clouds.md`.

use std::sync::Arc;

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    light::{DirectionalLightTexture, NotShadowCaster, NotShadowReceiver},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, RenderPipelineDescriptor, SpecializedMeshPipelineError,
        TextureDimension, TextureFormat,
    },
    shader::ShaderRef,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};

use crate::bed::smoothstep;

/// Radius (m) of the dome the clouds are drawn on, around the camera: beyond the farthest ridge
/// (some 430 m from any camera) and inside the camera's 1000 m far plane.
const DOME: f32 = 700.0;
/// Heights (m) of the cumulus slab: fair-weather cumulus over a spring valley, based at 1.5 km
/// and at most 900 m deep, wider than they are tall; a 1.2 km slab stood the far ones up as
/// columns. Each cloud's own top is set by the weather map. `clouds_v2.wesl` holds the same
/// numbers.
const BASE: f32 = 1500.0;
const TOP: f32 = 2400.0;
/// Meters across one tile of the weather map and of the shape volume, and the cloud's extinction
/// per meter at density 1, as in `clouds_v2.wesl`.
const WEATHER_TILE: f32 = 20000.0;
const SHAPE_TILE: f32 = 1500.0;
const SIGMA: f32 = 0.06;
/// Texels per side of the weather map, the two noise volumes and the high layer's texture.
const WEATHER_TEXELS: usize = 256;
const SHAPE_TEXELS: usize = 64;
const DETAIL_TEXELS: usize = 32;
const CIRRUS_TEXELS: usize = 1024;
/// Share of the sky the cumulus cover (0 to 1).
const COVER: f32 = 0.38;
/// The share they cover in steady rain: nimbostratus-gray, a few breaks.
const OVERCAST: f32 = 0.85;
/// Seconds the sky takes to follow the Rain slider, about two thirds of the way.
const RAIN_EASE: f32 = 3.0;
/// Wind at the cloud base (m/s, x and z), which carries the cumulus and their shadows.
const WIND: Vec2 = Vec2::new(4.0, 1.5);
/// Wind at 7.5 km, faster and more westerly: the high layer slides past the cumulus.
const HIGH_WIND: Vec2 = Vec2::new(12.0, 2.5);
/// Optical depth of the cirrus fibers and of the cirrostratus veil at their thickest. A veil of
/// 0.05 to 0.3 dims the sun a little and shows a halo; thicker, it would hide it.
const FIBER_DEPTH: f32 = 0.35;
const VEIL_DEPTH: f32 = 0.12;
/// Vertical optical depth of the haze's aerosols that the clouds are seen through, by day. With
/// a 1.2 km scale height it fades a cloud base overhead a little more than the old 0.16 per km
/// slant path did, so the far cumulus thin into the horizon's haze, and it follows
/// `spring_aerosols` toward clean air at dusk, as the sky does.
const HAZE_DEPTH: f32 = 0.45;
/// How far the shader's second look into the shape volume moves each cloud's edge, as in
/// `clouds_v2.wesl`.
const VARY: f32 = 0.35;
/// The Perlin-Worley channel's mean, measured from the baked volume.
const SHAPE_MEAN: f32 = 0.27;
/// How much larger than the shape volume's own tile its second look is, as in the shader.
const WIDE: f32 = 2.37;
/// Meters across one tile of the detail volume, as in the shader.
#[cfg(test)]
const DETAIL_TILE: f32 = 220.0;
/// A cumulus's top follows the local cover: where the weather map barely stands a cloud (a small
/// one, or the edge of a big one) it reaches this share of the height the map allows. Fair-weather
/// cumulus humilis, wider than they are tall, come out of the small ones, and the big ones dome
/// over their middles. As in the shader.
const HUMILIS: f32 = 0.25;
/// How far the cover's threshold rises toward the horizon: the far cumulus shrink and, by the
/// rule above and `FAR_FLATTEN`, flatten, into a low band that fades into the haze. As in the shader.
const FAR_SHRINK: f32 = 0.12;
/// And the share of their height they lose there, as in the shader.
const FAR_FLATTEN: f32 = 0.35;
/// How far (m) the base of a rain deck sags at most where it is thickest, as in the shader.
const DECK_SAG: f32 = 280.0;
/// Past this distance along the line of sight (m) the march toward the light takes Schneider's
/// cheap samples, as in the shader.
#[cfg(test)]
const LIGHT_FAR: f32 = 4000.0;
/// The scud under a rain deck: its height and fragments' size (m), how opaque it is at most and
/// the range of its noise it fills, as in the shader.
#[cfg(test)]
const SCUD: f32 = 1000.0;
#[cfg(test)]
const SCUD_TILE: f32 = 6000.0;
#[cfg(test)]
const SCUD_ALPHA: f32 = 0.5;
#[cfg(test)]
const SCUD_RAG: (f32, f32) = (0.3, 0.55);

/// Side (m, in the light's plane) of the shadow texture, its texels and the samples along each
/// light ray through the slab.
const SHADOW_SPAN: f32 = 3000.0;
const SHADOW_TEXELS: usize = 512;
/// Direct light left under a cloud: a cumulus passes almost no direct beam, but it lights its
/// own shadow from the side and below, some 10 to 30% of the sun.
const UNDER_CLOUD: f32 = 0.2;
/// The shadow texture is baked again when its light turns by this much (radians) or the wind has
/// carried the clouds this far (m) since: 1500 m of margin each side of the garden's center.
const REBAKE_TURN: f32 = 0.004;
const REBAKE_DRIFT: f32 = 600.0;
/// Or since the rain has changed the cover by this much.
const REBAKE_COVER: f32 = 0.03;

pub type CloudMaterial = ExtendedMaterial<StandardMaterial, CloudExt>;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct CloudExt {
    /// x: share of the sky the cumulus cover, y: the haze's vertical aerosol optical depth,
    /// z, w: how far the wind has carried the cumulus (m, x and z), counted on the CPU because
    /// the shader's clock wraps.
    #[uniform(100)]
    pub sky: Vec4,
    /// Where cloud stands (r) and how tall (g), tileable.
    #[texture(101)]
    #[sampler(102)]
    pub weather: Handle<Image>,
    /// Perlin-Worley (r) and three octaves of Worley (g, b, a), tileable in all three axes.
    #[texture(103, dimension = "3d")]
    #[sampler(104)]
    pub shape: Handle<Image>,
    /// Three finer octaves of Worley (r, g, b) for eroding the rims.
    #[texture(105, dimension = "3d")]
    #[sampler(106)]
    pub detail: Handle<Image>,
    /// x, y: optical depth of the cirrus fibers and of the veil at their thickest, z, w: how far
    /// the wind aloft has carried them (m).
    #[uniform(107)]
    pub high: Vec4,
    /// Cirrus fibers (r) and the cirrostratus veil (g), tileable.
    #[texture(108)]
    #[sampler(109)]
    pub cirrus: Handle<Image>,
    /// x: how far into the night (the Night slider), which dims the moonlit cumulus; y: how far
    /// the rain has drawn the sky over, which darkens their bases.
    #[uniform(110)]
    pub look: Vec4,
}

impl MaterialExtension for CloudExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/clouds_v2_clouds2_cost.wesl".into()
    }
}

/// The sky's motion for TAA (`aa.rs`). The cloud dome is transparent, so it writes no motion
/// vectors and the sky behind it has none: as the camera turned, TAA blended each sky pixel with
/// the cloud that stood there a frame before and the clouds smeared. This second dome writes
/// them. It follows the camera as the cloud dome does, so its motion is the camera's turn alone:
/// the clouds are kilometers off, and the camera's own travel and the wind move them by a few
/// hundredths of a pixel a frame. It draws only in the prepass, without depth, so the garden in
/// front overwrites its motion and the atmosphere still finds open sky; in the main pass its
/// faces, seen from inside, are culled.
pub type SkyMotionMaterial = ExtendedMaterial<StandardMaterial, SkyMotion>;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub struct SkyMotion {}

impl MaterialExtension for SkyMotion {
    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if descriptor.label.as_deref() == Some("prepass_pipeline") {
            descriptor.primitive.cull_mode = None;
            if let Some(depth) = descriptor.depth_stencil.as_mut() {
                depth.depth_write_enabled = Some(false);
            }
        }
        Ok(())
    }
}

/// Marks the motion dome, shown only under TAA or DLSS.
#[derive(Component)]
pub struct SkyMotionDome;

/// The cloud material, the CPU's copy of the fields it marches, and how far the wind has
/// carried the clouds.
#[derive(Resource)]
pub struct Clouds {
    material: Handle<CloudMaterial>,
    field: Arc<CloudField>,
    /// The garden's center on the ground, which every shadow texture is centered on.
    center: Vec3,
    drift: Vec2,
    high_drift: Vec2,
    /// How far the rain has drawn the sky over, 0 to 1, eased toward `rain::falling`.
    rain: f32,
}

impl Clouds {
    /// The share of the sky the cumulus cover, from fair weather toward overcast in the rain.
    fn cover(&self) -> f32 {
        COVER + (OVERCAST - COVER) * self.rain
    }

    /// How far the rain has drawn the sky over, 0 to 1, eased as the sky itself is: the far
    /// ridges and the distance haze gray with it (`backdrop::tint_for_dusk`, `time_of_day`).
    pub fn overcast(&self) -> f32 {
        self.rain
    }
}

/// Marks the dome, which follows the camera.
#[derive(Component)]
pub struct CloudDome;

pub fn spawn_clouds(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<CloudMaterial>>,
    mut motion: ResMut<Assets<SkyMotionMaterial>>,
    mut images: ResMut<Assets<Image>>,
    river: Res<crate::River>,
    cli: Res<crate::Cli>,
) {
    if cli.no_clouds {
        return;
    }
    let bed = &river.bed;
    let center = Vec3::new(bed.length() * 0.5, 0.0, bed.width() * 0.5);
    let (weather, shape, detail, cirrus) = noise_textures();
    let field = Arc::new(CloudField {
        weather: weather.data.clone().unwrap_or_default(),
        shape: shape.data.clone().unwrap_or_default(),
        #[cfg(test)]
        detail: detail.data.clone().unwrap_or_default(),
    });
    // Where the wind starts the clouds: with the garden in sun under the afternoon and the
    // evening sun and a cloud's shadow close by, as a fair-weather afternoon looks.
    let drift = field.start(center);
    let material = materials.add(ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            // The march returns light already weighted by the cloud's opacity.
            alpha_mode: AlphaMode::Premultiplied,
            fog_enabled: false,
            double_sided: true,
            cull_mode: None,
            // The dome sits round the camera, so it would sort as the nearest transparent thing
            // and draw over the lanterns' halos and the fireflies. This sorts it as if 450 m off:
            // behind everything in the garden, in front of the moon's disc at 500 m (`moon.rs`),
            // so the clouds pass over the moon. The depth it moves by is a few units in the last
            // place at 700 m.
            depth_bias: -450.0,
            ..default()
        },
        extension: CloudExt {
            sky: Vec4::new(COVER, HAZE_DEPTH, drift.x, drift.y),
            weather: images.add(weather),
            shape: images.add(shape),
            detail: images.add(detail),
            high: Vec4::new(FIBER_DEPTH, VEIL_DEPTH, 0.0, 0.0),
            look: Vec4::ZERO,
            cirrus: images.add(cirrus),
        },
    });
    commands.spawn((
        Name::new("clouds"),
        CloudDome,
        Mesh3d(meshes.add(Sphere::new(DOME).mesh().uv(96, 48))),
        MeshMaterial3d(material.clone()),
        Transform::from_translation(center),
        // A dome this size would black out the sun in the shadow map.
        NotShadowCaster,
        NotShadowReceiver,
    ));
    commands.spawn((
        Name::new("sky motion"),
        CloudDome,
        SkyMotionDome,
        Mesh3d(meshes.add(Sphere::new(DOME).mesh().uv(48, 24))),
        MeshMaterial3d(motion.add(ExtendedMaterial {
            base: StandardMaterial {
                unlit: true,
                fog_enabled: false,
                ..default()
            },
            extension: SkyMotion {},
        })),
        Transform::from_translation(center),
        Visibility::Hidden,
        NotShadowCaster,
        NotShadowReceiver,
    ));
    commands.insert_resource(Clouds {
        material,
        field,
        center,
        drift,
        high_drift: Vec2::ZERO,
        rain: 0.0,
    });
}

/// A dome's transform, its visibility, and whether it is the motion dome.
type DomeParts = (
    &'static mut Transform,
    Option<&'static mut Visibility>,
    Has<SkyMotionDome>,
);

/// Keeps the domes round the camera, and shows the motion dome only under TAA or DLSS, the
/// things that read its motion. To check the sky under TAA in a turn, `RILL_SPIN=D` turns the camera D
/// degrees a frame about the vertical, and `RILL_SKY_MOTION=N` leaves the motion dome out until
/// frame N, so one run can show the turn without it and then with it:
/// `RILL_SPIN=1.5 RILL_SKY_MOTION=360 stream-garden --aa taa --burst 1,40 --after 400 --shot s.png`.
pub fn follow_camera(
    mut camera: Single<&mut Transform, (With<crate::MainCamera>, Without<CloudDome>)>,
    settings: Res<crate::Settings>,
    river: Res<crate::River>,
    mut check: Local<Option<(f32, u32, u32)>>,
    mut dome: Query<DomeParts, With<CloudDome>>,
) {
    let (spin, motion_from, frame) = check.get_or_insert_with(|| {
        let env = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f32>().ok());
        let motion_from = env("RILL_SKY_MOTION").map_or(0, |n| n as u32);
        (env("RILL_SPIN").unwrap_or(0.0), motion_from, 0)
    });
    // Frames count as the shot's do, from the river's first readback.
    if river.gpu_steps > 0 {
        *frame += 1;
    }
    if *spin != 0.0 && *frame > 0 {
        camera.rotate_y(spin.to_radians());
    }
    // TAA and DLSS both reproject the sky through these vectors.
    let taa = settings.aa.is_temporal() && *frame >= *motion_from;
    for (mut t, visibility, motion) in &mut dome {
        t.translation = camera.translation;
        if motion && let Some(mut v) = visibility {
            v.set_if_neq(if taa {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}

/// Carries the clouds with the wind and follows the evening's haze. Shots hold the wind still,
/// so the clouds and their shadows stand the same way in every shot however long startup took.
pub fn drift_clouds(
    time: Res<Time>,
    cli: Res<crate::Cli>,
    settings: Res<crate::Settings>,
    clouds: Option<ResMut<Clouds>>,
    mut materials: ResMut<Assets<CloudMaterial>>,
) {
    let Some(mut clouds) = clouds else { return };
    // The rain draws the sky over (`rain.rs`); shots take the slider's value at once.
    let rain = crate::rain::falling(&settings);
    if cli.shot.is_none() {
        let dt = time.delta_secs();
        clouds.drift += WIND * dt;
        clouds.high_drift += HIGH_WIND * dt;
        clouds.rain += (rain - clouds.rain) * (1.0 - (-dt / RAIN_EASE).exp());
    } else {
        clouds.rain = rain;
    }
    let haze = HAZE_DEPTH * crate::spring_aerosols(settings.dusk) / crate::SPRING_AOD;
    if let Some(mut m) = materials.get_mut(&clouds.material) {
        m.extension.sky = Vec4::new(clouds.cover(), haze, clouds.drift.x, clouds.drift.y);
        m.extension.high.z = clouds.high_drift.x;
        m.extension.high.w = clouds.high_drift.y;
        m.extension.look.x = settings.night;
        m.extension.look.y = clouds.rain;
    }
}

/// A light's shadow texture and what it was baked for.
#[derive(Component)]
pub struct CloudShadow {
    image: Handle<Image>,
    baked: Option<Bake>,
    pending: Option<(Bake, Task<Vec<u8>>)>,
}

/// The light's direction (toward it) and the wind's drift a shadow texture was baked for.
#[derive(Clone, Copy)]
struct Bake {
    rotation: Quat,
    drift: Vec2,
    /// The share of the sky covered.
    cover: f32,
}

impl Bake {
    fn toward(&self) -> Vec3 {
        self.rotation * Vec3::Z
    }
}

/// Gives every directional light a shadow texture baked from the clouds, bakes it again when the
/// light turns or the wind has carried the clouds far, and places it: centered on the garden,
/// carried by the wind since the bake. The light's rotation is its own (the Dusk slider's, or the
/// moon's); only the scale and translation are ours, and they matter only to the texture. Runs
/// after everything that aims the lights. Scripted runs bake at once, so every shot has its
/// shadows; otherwise the bake runs in the background and the old texture stays up meanwhile.
pub fn cloud_shadows(
    mut commands: Commands,
    cli: Res<crate::Cli>,
    clouds: Option<Res<Clouds>>,
    mut images: ResMut<Assets<Image>>,
    mut lights: Query<(Entity, &mut Transform, Option<&mut CloudShadow>), With<DirectionalLight>>,
) {
    let Some(clouds) = clouds else { return };
    for (entity, mut transform, shadow) in &mut lights {
        let Some(mut shadow) = shadow else {
            // Lit everywhere until the first bake lands.
            let image = images.add(shadow_image(vec![255; SHADOW_TEXELS * SHADOW_TEXELS * 4]));
            commands.entity(entity).insert((
                DirectionalLightTexture {
                    image: image.clone(),
                    tiled: true,
                },
                CloudShadow {
                    image,
                    baked: None,
                    pending: None,
                },
            ));
            continue;
        };
        if let Some((bake, task)) = shadow.pending.as_mut()
            && let Some(data) = check_ready(task)
        {
            let bake = *bake;
            shadow.pending = None;
            if let Some(mut image) = images.get_mut(&shadow.image) {
                image.data = Some(data);
            }
            shadow.baked = Some(bake);
        }
        let now = Bake {
            rotation: transform.rotation,
            drift: clouds.drift,
            cover: clouds.cover(),
        };
        // A light below the horizon lights nothing; its last texture can stay.
        let stale = now.toward().y > 0.0
            && shadow.pending.is_none()
            && shadow.baked.is_none_or(|b| {
                b.toward().angle_between(now.toward()) > REBAKE_TURN
                    || b.drift.distance(now.drift) > REBAKE_DRIFT
                    || (b.cover - now.cover).abs() > REBAKE_COVER
            });
        if stale {
            let field = clouds.field.clone();
            let center = clouds.center;
            if cli.scripted() {
                let data = field.bake(now, center, true);
                if let Some(mut image) = images.get_mut(&shadow.image) {
                    image.data = Some(data);
                }
                shadow.baked = Some(now);
            } else {
                let task = AsyncComputeTaskPool::get()
                    .spawn(async move { field.bake(now, center, false) });
                shadow.pending = Some((now, task));
            }
        }
        if let Some(bake) = shadow.baked {
            transform.scale = Vec3::splat(SHADOW_SPAN * 0.5);
            let carried = clouds.drift - bake.drift;
            transform.translation = clouds.center + Vec3::new(carried.x, 0.0, carried.y);
        }
    }
}

fn shadow_image(data: Vec<u8>) -> Image {
    let n = SHADOW_TEXELS as u32;
    let mut image = Image::new(
        Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    // Kept on the CPU too, so a new bake can replace its texels.
    image.asset_usage = RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD;
    image
}

/// The CPU's copy of the weather map and the two noise volumes, sampled as the GPU samples them
/// (linear filtering, repeating), so the shadows fall where the shader draws the clouds.
pub struct CloudField {
    weather: Vec<u8>,
    shape: Vec<u8>,
    /// The detail volume, for the preview test's erosion.
    #[cfg(test)]
    detail: Vec<u8>,
}

/// A tileable RGBA8 volume `n` texels on a side, sampled with linear filtering at `q` (tiles).
fn sample_volume(data: &[u8], n: usize, q: Vec3) -> [f32; 4] {
    let p = q * n as f32 - Vec3::splat(0.5);
    let i = p.floor();
    let f = p - i;
    let w = |v: f32| (v as i64).rem_euclid(n as i64) as usize;
    let xs = [w(i.x), w(i.x + 1.0)];
    let ys = [w(i.y), w(i.y + 1.0)];
    let zs = [w(i.z), w(i.z + 1.0)];
    let mut out = [0.0f32; 4];
    for (dz, &z) in zs.iter().enumerate() {
        let wz = if dz == 0 { 1.0 - f.z } else { f.z };
        for (dy, &y) in ys.iter().enumerate() {
            let wy = if dy == 0 { 1.0 - f.y } else { f.y };
            for (dx, &x) in xs.iter().enumerate() {
                let wx = if dx == 0 { 1.0 - f.x } else { f.x };
                let k = ((z * n + y) * n + x) * 4;
                let weight = wx * wy * wz / 255.0;
                for (c, o) in out.iter_mut().enumerate() {
                    *o += data[k + c] as f32 * weight;
                }
            }
        }
    }
    out
}

/// The weather map's base and cover at one spot: the shader's `column`.
struct Column {
    /// The cloud base here (m): it sags under a rain deck.
    base: f32,
    /// How firmly cloud stands here, 0 to 1.
    cover: f32,
    /// How tall the map lets the cloud grow, 0 to 1.
    tall: f32,
    /// The share of its height a cloud keeps here: the far ones flatten.
    flat: f32,
    /// How thick a rain deck is here, 0 to 1 (the shader shades the deck's base by it).
    #[cfg(test)]
    deck: f32,
}

impl CloudField {
    fn weather(&self, u: f32, v: f32) -> [f32; 4] {
        let n = WEATHER_TEXELS;
        let (x, y) = (u * n as f32 - 0.5, v * n as f32 - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let w = |i: f32| (i as i64).rem_euclid(n as i64) as usize;
        let (xa, xb, ya, yb) = (w(x0), w(x0 + 1.0), w(y0), w(y0 + 1.0));
        let at = |x: usize, y: usize, c: usize| self.weather[(y * n + x) * 4 + c] as f32 / 255.0;
        let mut out = [0.0; 4];
        for (c, o) in out.iter_mut().enumerate() {
            let a = at(xa, ya, c) + (at(xb, ya, c) - at(xa, ya, c)) * fx;
            let b = at(xa, yb, c) + (at(xb, yb, c) - at(xa, yb, c)) * fx;
            *o = a + (b - a) * fy;
        }
        out
    }

    fn shape(&self, q: Vec3) -> [f32; 4] {
        sample_volume(&self.shape, SHAPE_TEXELS, q)
    }

    /// The shader's second, larger and turned look into the shape volume at p.
    fn wide(&self, p: Vec3) -> [f32; 4] {
        self.shape(
            Vec3::new(
                0.7986 * p.x + 0.6018 * p.z,
                p.y,
                -0.6018 * p.x + 0.7986 * p.z,
            ) / (SHAPE_TILE * WIDE),
        )
    }

    /// The weather map at p, as `column` in the shader: `far` (0 to 1) shrinks the cover toward
    /// the horizon, `rain` (0 to 1) lets the deck's base sag.
    fn column(&self, p: Vec3, share: f32, far: f32, rain: f32) -> Option<Column> {
        let w = self.weather(p.x / WEATHER_TILE, p.z / WEATHER_TILE);
        let base = BASE - rain * DECK_SAG * w[2];
        if p.y <= base || p.y >= TOP {
            return None;
        }
        let edge = 1.0 - share * 1.35;
        let cover = smoothstep(edge, edge + 0.25, w[0] - far * FAR_SHRINK);
        (cover > 0.0).then_some(Column {
            base,
            cover,
            tall: w[1],
            flat: 1.0 - FAR_FLATTEN * far,
            #[cfg(test)]
            deck: w[2],
        })
    }

    /// The cloud's body at p from its column and the wide look `v`, as `body` in the shader.
    fn body(&self, p: Vec3, c: &Column, v: [f32; 4]) -> f32 {
        let h = (p.y - c.base) / (TOP - c.base);
        let top = ((0.35 + 0.65 * c.tall) * (0.7 + 0.55 * v[1])).min(1.0)
            * (HUMILIS + (1.0 - HUMILIS) * c.cover)
            * c.flat;
        let profile = smoothstep(0.0, 0.03, h) * (1.0 - smoothstep(top * 0.45, top, h));
        if profile <= 0.0 {
            return 0.0;
        }
        let s = self.shape(p / SHAPE_TILE);
        let low = s[1] * 0.625 + s[2] * 0.25 + s[3] * 0.125;
        let d = remap(s[0], low - 1.0, 1.0, 0.0, 1.0) * profile;
        let rise = smoothstep(0.05, top, h);
        let carve = (1.0 - c.cover) * (0.6 + 0.4 * smoothstep(0.0, 0.25, h))
            + 0.5 * rise * rise
            + (v[0] - SHAPE_MEAN) * VARY * smoothstep(0.0, 0.3, h);
        remap(d, carve, 1.0, 0.0, 1.0).clamp(0.0, 1.0) * c.cover
    }

    #[cfg(test)]
    /// The rims' erosion, as `erode` in the shader, `scale` times the detail
    /// texture's own size.
    fn erode(&self, p: Vec3, h: f32, d: f32, scale: f32) -> f32 {
        let e = sample_volume(&self.detail, DETAIL_TEXELS, p / (DETAIL_TILE * scale));
        let fine = e[0] * 0.625 + e[1] * 0.25 + e[2] * 0.125;
        let h = h.clamp(0.0, 1.0);
        let erode = (fine + (1.0 - 2.0 * fine) * (h * 6.0).clamp(0.0, 1.0)) * (0.4 + 0.2 * h);
        remap(d, erode, 1.0, 0.0, 1.0).clamp(0.0, 1.0)
    }

    /// Cloud density at p (m, already carried back by the wind), as `density` in the shader
    /// without the fine erosion, which a shadow 1.5 km down blurs away.
    fn density(&self, p: Vec3, share: f32, rain: f32) -> f32 {
        self.column(p, share, 0.0, rain)
            .map_or(0.0, |c| self.body(p, &c, self.wide(p)))
    }

    /// Optical depth of cloud along the ray from `ground` toward the light `l` (upward), with the
    /// clouds carried `drift` by the wind. Steps of about 80 m through the slab, which the
    /// 190 m billows need, started `jitter` (0 to 1) of a step in so that neighboring rays'
    /// steps do not line up into bands; a ray at a low sun crosses up to 60 km of the slab.
    fn depth_along(&self, ground: Vec3, l: Vec3, drift: Vec2, cover: f32, jitter: f32) -> f32 {
        // The rain that drew the sky over to this cover, which lets the deck's base sag.
        let rain = ((cover - COVER) / (OVERCAST - COVER)).clamp(0.0, 1.0);
        let s0 = (BASE - rain * DECK_SAG - ground.y) / l.y;
        let s1 = ((TOP - ground.y) / l.y).min(s0 + 60_000.0);
        let n = ((s1 - s0) / 80.0).ceil().clamp(8.0, 600.0) as usize;
        let ds = (s1 - s0) / n as f32;
        let mut od = 0.0;
        for i in 0..n {
            let p = ground + l * (s0 + (i as f32 + jitter) * ds);
            od += self.density(Vec3::new(p.x - drift.x, p.y, p.z - drift.y), cover, rain);
        }
        od * ds * SIGMA
    }

    /// The shadow texture for a light: direct light left (red), over `SHADOW_SPAN` m of the
    /// light's plane centered on `center`, as Bevy maps it (u = 0.5 - x / 2, v = 0.5 + y / 2 of
    /// the light's local x and y, -1 to 1 across the tile).
    fn bake(&self, bake: Bake, center: Vec3, parallel: bool) -> Vec<u8> {
        let n = SHADOW_TEXELS;
        let l = bake.toward();
        let (right, up) = (bake.rotation * Vec3::X, bake.rotation * Vec3::Y);
        let half = SHADOW_SPAN * 0.5;
        let row = |j: usize, out: &mut [u8]| {
            let y = 2.0 * (j as f32 + 0.5) / n as f32 - 1.0;
            for i in 0..n {
                let x = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
                let w = center + (right * x + up * y) * half;
                // Interleaved gradient noise (Jimenez 2014) for the start of each ray.
                let jitter = (52.982_918
                    * (0.067_110_56 * i as f32 + 0.005_837_15 * j as f32).fract())
                .fract();
                let od = self.depth_along(w, l, bake.drift, bake.cover, jitter);
                let light = UNDER_CLOUD + (1.0 - UNDER_CLOUD) * (-od).exp();
                let b = (light * 255.0 + 0.5) as u8;
                out[i * 4..i * 4 + 4].copy_from_slice(&[b, b, b, 255]);
            }
        };
        let mut data = vec![0u8; n * n * 4];
        if parallel {
            let threads = std::thread::available_parallelism().map_or(4, |t| t.get());
            let rows = n.div_ceil(threads);
            std::thread::scope(|scope| {
                for (k, chunk) in data.chunks_mut(rows * n * 4).enumerate() {
                    scope.spawn(move || {
                        for (r, out) in chunk.chunks_mut(n * 4).enumerate() {
                            row(k * rows + r, out);
                        }
                    });
                }
            });
        } else {
            for (j, out) in data.chunks_mut(n * 4).enumerate() {
                row(j, out);
            }
        }
        data
    }

    /// The wind's starting drift: the garden's center (and the ground 25 m round it) in sun under
    /// the afternoon sun, in the light of the evening sun at Dusk 0.85 and of the full moon as far
    /// as any start allows (their rays cross some 20 and 8 km of the cloud layer), and a cloud's
    /// shadow as close as can be found
    /// under the afternoon sun, so a shadow's edge soon crosses the meadow.
    fn start(&self, center: Vec3) -> Vec2 {
        let afternoon = crate::AFTERNOON_SUN.normalize();
        let evening = afternoon
            .lerp(crate::DUSK_SUN.normalize(), 0.85)
            .normalize();
        let moon = crate::moon::direction(1.0);
        let grid = 96;
        let score = |drift: Vec2| -> Option<(usize, f32)> {
            let lit = [Vec3::ZERO, Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
                .iter()
                .all(|&d| self.depth_along(center + d * 25.0, afternoon, drift, COVER, 0.5) < 0.05);
            if !lit {
                return None;
            }
            // How many of the evening's sun and the full moon a cloud hides from the garden.
            let dark_evening = [evening, moon]
                .iter()
                .filter(|&&l| self.depth_along(center, l, drift, COVER, 0.5) > 0.05)
                .count();
            // Nearest shadow (m) under the afternoon sun, on rings out to 200 m.
            for ring in 2..=8 {
                let r = ring as f32 * 25.0;
                for k in 0..16 {
                    let a = k as f32 / 16.0 * std::f32::consts::TAU;
                    let at = center + Vec3::new(a.cos(), 0.0, a.sin()) * r;
                    if self.depth_along(at, afternoon, drift, COVER, 0.5) > 1.0 {
                        return Some((dark_evening, r));
                    }
                }
            }
            Some((dark_evening, f32::MAX))
        };
        let best = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..grid)
                .map(|j| {
                    scope.spawn(move || {
                        (0..grid)
                            .filter_map(|i| {
                                let drift =
                                    Vec2::new(i as f32, j as f32) * WEATHER_TILE / grid as f32;
                                score(drift).map(|s| (s, drift))
                            })
                            .min_by(|a, b| a.0.0.cmp(&b.0.0).then(a.0.1.total_cmp(&b.0.1)))
                    })
                })
                .collect();
            jobs.into_iter()
                .filter_map(|j| j.join().ok().flatten())
                .min_by(|a, b| a.0.0.cmp(&b.0.0).then(a.0.1.total_cmp(&b.0.1)))
        });
        best.map_or(Vec2::ZERO, |(_, drift)| drift)
    }
}

fn remap(v: f32, lo: f32, hi: f32, to_lo: f32, to_hi: f32) -> f32 {
    to_lo + (v - lo) / (hi - lo).max(1e-4) * (to_hi - to_lo)
}

fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut h =
        x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xff_ffff) as f32 / 0xff_ffff as f32
}

/// Value noise with periods `px` and `py` cells, sampled at `(x, y)` in cells.
fn periodic_noise2(x: f32, y: f32, px: u32, py: u32, seed: u32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let wx = |i: f32| (i as i64).rem_euclid(px as i64) as u32;
    let wy = |i: f32| (i as i64).rem_euclid(py as i64) as u32;
    let (x0, x1, y0, y1) = (wx(ix), wx(ix + 1.0), wy(iy), wy(iy + 1.0));
    let a = hash(x0, y0, seed) + (hash(x1, y0, seed) - hash(x0, y0, seed)) * ux;
    let b = hash(x0, y1, seed) + (hash(x1, y1, seed) - hash(x0, y1, seed)) * ux;
    a + (b - a) * uy
}

/// Value noise with period `p` cells, sampled at `(x, y)` in cells.
fn periodic_noise(x: f32, y: f32, p: u32, seed: u32) -> f32 {
    periodic_noise2(x, y, p, p, seed)
}

/// 1 at the nearest feature point (one anywhere in each cell), falling to 0 a cell away;
/// period `p` cells.
fn periodic_cells(x: f32, y: f32, p: u32, seed: u32) -> f32 {
    let (ix, iy) = (x.floor() as i64, y.floor() as i64);
    let mut best = 9.0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (ix + dx, iy + dy);
            let (wx, wy) = (
                cx.rem_euclid(p as i64) as u32,
                cy.rem_euclid(p as i64) as u32,
            );
            let px = cx as f32 + hash(wx, wy, seed);
            let py = cy as f32 + hash(wx, wy, seed + 1);
            best = best.min(((x - px).powi(2) + (y - py).powi(2)).sqrt());
        }
    }
    1.0 - best.min(1.0)
}

/// 1 at the nearest of the feature points (one per cell, period `p` cells) and falling to 0 a
/// cell away: inverted Worley noise in three dimensions.
fn periodic_cells_3d(p3: Vec3, p: u32, seed: u32) -> f32 {
    let i = p3.floor();
    let mut best = 9.0f32;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let c = i + Vec3::new(dx as f32, dy as f32, dz as f32);
                let w = |v: f32| (v as i64).rem_euclid(p as i64) as u32;
                let (wx, wy, wz) = (w(c.x), w(c.y), w(c.z));
                let h = |k: u32| hash(wx ^ (wz << 10), wy, seed + k);
                let at = c + Vec3::new(h(0), h(1), h(2));
                best = best.min(p3.distance(at));
            }
        }
    }
    1.0 - best.min(1.0)
}

/// Gradient-free value noise in three dimensions, period `p` cells, smoothed.
fn periodic_noise_3d(p3: Vec3, p: u32, seed: u32) -> f32 {
    let i = p3.floor();
    let f = p3 - i;
    let u = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let w = |v: f32| (v as i64).rem_euclid(p as i64) as u32;
    let corner =
        |dx: f32, dy: f32, dz: f32| hash(w(i.x + dx) ^ (w(i.z + dz) << 10), w(i.y + dy), seed);
    let x00 = corner(0., 0., 0.) + (corner(1., 0., 0.) - corner(0., 0., 0.)) * u.x;
    let x10 = corner(0., 1., 0.) + (corner(1., 1., 0.) - corner(0., 1., 0.)) * u.x;
    let x01 = corner(0., 0., 1.) + (corner(1., 0., 1.) - corner(0., 0., 1.)) * u.x;
    let x11 = corner(0., 1., 1.) + (corner(1., 1., 1.) - corner(0., 1., 1.)) * u.x;
    let y0 = x00 + (x10 - x00) * u.y;
    let y1 = x01 + (x11 - x01) * u.y;
    y0 + (y1 - y0) * u.z
}

/// Three octaves of `periodic_cells_3d` from `cells` cells across, at 0.625, 0.25 and 0.125.
fn worley_fbm(q: Vec3, cells: u32, seed: u32) -> f32 {
    let c = cells as f32;
    periodic_cells_3d(q * c, cells, seed) * 0.625
        + periodic_cells_3d(q * c * 2.0, cells * 2, seed + 7) * 0.25
        + periodic_cells_3d(q * c * 4.0, cells * 4, seed + 13) * 0.125
}

fn sampler(image: &mut Image) {
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });
}

fn bytes(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn image_2d(n: usize, data: Vec<u8>) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: n as u32,
            height: n as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    sampler(&mut image);
    image
}

/// The clouds' four textures, all tileable: the weather map, the shape volume, the detail volume
/// (see `CloudExt`) and the high layer. The volumes follow Schneider's recipe: Perlin-Worley
/// (value noise whose floor is lifted by inverted Worley, so it billows) and Worley octaves.
fn noise_textures() -> (Image, Image, Image, Image) {
    let n = WEATHER_TEXELS;
    let mut weather = Vec::with_capacity(n * n * 4);
    for i in 0..n * n {
        let (u, v) = ((i % n) as f32 / n as f32, (i / n) as f32 / n as f32);
        // Fields of cloud (period 4 across the tile), broken into cells: 16 across with their
        // centers anywhere in them, and a sparser lattice of 11 laid over it, so clouds of
        // different sizes stand at uneven spacings and no row of like clouds runs far.
        let field = periodic_noise(u * 4.0, v * 4.0, 4, 21) * 0.65
            + periodic_noise(u * 8.0, v * 8.0, 8, 22) * 0.35;
        let cell = periodic_cells(u * 16.0, v * 16.0, 16, 23)
            .max(periodic_cells(u * 11.0, v * 11.0, 11, 25) * 0.92);
        let tall = periodic_noise(u * 12.0, v * 12.0, 12, 24);
        // Where a rain deck sags lowest and is thickest (b), in swells a few kilometers across.
        let deck = periodic_noise(u * 6.0, v * 6.0, 6, 26) * 0.6
            + periodic_noise(u * 14.0, v * 14.0, 14, 27) * 0.4;
        weather.extend_from_slice(&[
            bytes(field * 0.55 + cell * 0.6 - 0.12),
            bytes(tall),
            bytes(smoothstep(0.25, 0.75, deck)),
            255,
        ]);
    }
    let weather = image_2d(n, weather);

    let volume = |n: usize, texel: &dyn Fn(Vec3) -> [u8; 4]| {
        let mut data = Vec::with_capacity(n * n * n * 4);
        for z in 0..n {
            for y in 0..n {
                for x in 0..n {
                    let q = Vec3::new(x as f32, y as f32, z as f32) / n as f32;
                    data.extend_from_slice(&texel(q));
                }
            }
        }
        let mut image = Image::new(
            Extent3d {
                width: n as u32,
                height: n as u32,
                depth_or_array_layers: n as u32,
            },
            TextureDimension::D3,
            data,
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::RENDER_WORLD,
        );
        sampler(&mut image);
        image
    };
    let shape = volume(SHAPE_TEXELS, &|q| {
        let perlin = periodic_noise_3d(q * 4.0, 4, 31) * 0.5
            + periodic_noise_3d(q * 8.0, 8, 32) * 0.3
            + periodic_noise_3d(q * 16.0, 16, 33) * 0.2;
        let worley = worley_fbm(q, 4, 34);
        // Perlin-Worley: the value noise, its low values lifted where Worley is high.
        let pw = (perlin - (1.0 - worley)).max(0.0) / worley.max(1e-3);
        let pw = (perlin * 0.4 + pw.min(1.0) * 0.6).clamp(0.0, 1.0);
        [
            bytes(pw),
            bytes(worley_fbm(q, 4, 41)),
            bytes(worley_fbm(q, 8, 42)),
            bytes(worley_fbm(q, 16, 43)),
        ]
    });
    let detail = volume(DETAIL_TEXELS, &|q| {
        [
            bytes(worley_fbm(q, 2, 51)),
            bytes(worley_fbm(q, 4, 52)),
            bytes(worley_fbm(q, 8, 53)),
            255,
        ]
    });
    (weather, shape, detail, cirrus_texture())
}

/// The high layer, tileable: cirrus fibers (r), streaks drawn out along x by the wind aloft and
/// bent by slower swells, gathered in patches; and the cirrostratus veil (g), a broad, smooth
/// field that thins to nothing in places.
fn cirrus_texture() -> Image {
    let n = CIRRUS_TEXELS;
    let mut data = vec![0u8; n * n * 4];
    std::thread::scope(|scope| {
        let rows = n / 8;
        for (k, chunk) in data.chunks_mut(rows * n * 4).enumerate() {
            scope.spawn(move || {
                for (r, out) in chunk.chunks_mut(n * 4).enumerate() {
                    let v = (k * rows + r) as f32 / n as f32;
                    for i in 0..n {
                        let u = i as f32 / n as f32;
                        // Swells bend the streaks across the wind.
                        let bend = periodic_noise(u * 3.0, v * 3.0, 3, 61) - 0.5;
                        let bend2 = periodic_noise(u * 7.0, v * 7.0, 7, 62) - 0.5;
                        let vv = v + bend * 0.06 + bend2 * 0.015;
                        // Fibers: noise stretched five to one along x, in three octaves, each
                        // streak fading in and out along its length like a brush stroke.
                        let f = periodic_noise2(u * 8.0, vv * 40.0, 8, 40, 63) * 0.5
                            + periodic_noise2(u * 16.0, vv * 80.0, 16, 80, 64) * 0.3
                            + periodic_noise2(u * 32.0, vv * 160.0, 32, 160, 65) * 0.2;
                        let stroke = periodic_noise2(u * 12.0, vv * 20.0, 12, 20, 70);
                        let fibers = smoothstep(0.4, 0.85, f) * smoothstep(0.25, 0.7, stroke);
                        // Patches of cirrus, a few kilometers across.
                        let patch = periodic_noise(u * 5.0, vv * 5.0, 5, 66) * 0.7
                            + periodic_noise(u * 10.0, v * 10.0, 10, 67) * 0.3;
                        let cirrus = fibers * smoothstep(0.45, 0.75, patch);
                        let veil = periodic_noise(u * 2.0, v * 2.0, 2, 68) * 0.6
                            + periodic_noise(u * 5.0, vv * 5.0, 5, 69) * 0.4;
                        let veil = smoothstep(0.3, 0.8, veil);
                        out[i * 4..i * 4 + 4].copy_from_slice(&[
                            bytes(cirrus),
                            bytes(veil),
                            0,
                            255,
                        ]);
                    }
                }
            });
        }
    });
    image_2d(n, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field() -> CloudField {
        let (weather, shape, detail, _) = noise_textures();
        CloudField {
            weather: weather.data.unwrap(),
            shape: shape.data.unwrap(),
            detail: detail.data.unwrap(),
        }
    }

    fn afternoon() -> Bake {
        let l = crate::AFTERNOON_SUN.normalize();
        Bake {
            rotation: Transform::from_translation(l)
                .looking_at(Vec3::ZERO, Vec3::Y)
                .rotation,
            drift: Vec2::ZERO,
            cover: COVER,
        }
    }

    /// A CPU preview of the shader's march, for judging cloud shapes and counting texture fetches
    /// without the GPU: `RILL_CLOUD_PREVIEW=out.ppm cargo test --release preview -- --ignored`.
    /// `RILL_PV_VIEW` (eye and target, as `--view`), `RILL_PV_DUSK`, `RILL_PV_RAIN`, `RILL_PV_W`
    /// (width) and `RILL_PV_OLD=1` (the previous march: six light samples each with the wide look,
    /// every step the same length) set it up. The light is rough: shapes and counts, not colors.
    #[test]
    #[ignore]
    fn preview() {
        let Ok(out) = std::env::var("RILL_CLOUD_PREVIEW") else {
            return;
        };
        let env = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        let view: Vec<f32> = std::env::var("RILL_PV_VIEW")
            .unwrap_or("20,4.5,6,60,22,-30".into())
            .split(',')
            .filter_map(|v| v.parse().ok())
            .collect();
        let (dusk, rain) = (env("RILL_PV_DUSK", 0.0), env("RILL_PV_RAIN", 0.0));
        let old = std::env::var("RILL_PV_OLD").is_ok();
        let w = env("RILL_PV_W", 320.0) as usize;
        let hgt = w * 9 / 16;
        let field = field();
        let drift = field.start(Vec3::new(12.0, 0.0, 4.0));
        let share = COVER + (OVERCAST - COVER) * rain;
        let eye = Vec3::new(view[0], view[1], view[2]);
        let look = Transform::from_translation(eye).looking_at(Vec3::new(view[3], view[4], view[5]), Vec3::Y);
        let l = crate::AFTERNOON_SUN
            .normalize()
            .lerp(crate::DUSK_SUN.normalize(), dusk)
            .normalize();
        let sun = Vec3::new(1.0, 0.95, 0.9).lerp(Vec3::new(1.0, 0.45, 0.25), dusk) * 9.0 * (1.0 - 0.8 * rain);
        let amb = Vec3::new(0.45, 0.55, 0.75).lerp(Vec3::new(0.3, 0.3, 0.42), dusk) * 1.2;
        let gray = Vec3::splat(amb.dot(Vec3::new(0.2126, 0.7152, 0.0722)));
        let cloud_sky = amb.lerp(gray, 0.8 * rain) * (1.0 + (0.45 - 1.0) * rain);
        let tan = (std::f32::consts::FRAC_PI_4 * 0.5).tan();
        let fetch2 = std::sync::atomic::AtomicU64::new(0);
        let fetch3 = std::sync::atomic::AtomicU64::new(0);
        let hg = |c: f32, g: f32| {
            (1.0 - g * g) / (4.0 * std::f32::consts::PI * (1.0 + g * g - 2.0 * g * c).powf(1.5))
        };
        let haze = |h: f32, mu: f32| {
            let e = mu.clamp(0.0, 1.0).asin().to_degrees();
            let am = 1.0 / (mu + 0.50572 * (e + 6.07995).powf(-1.6364));
            let od = HAZE_DEPTH * (1.0 - 0.5 * dusk) * (1.0 - (-h / 1200.0).exp()) + 0.097 * (1.0 - (-h / 8000.0).exp());
            (-od * am).exp()
        };
        let pixel = |x: usize, y: usize, f2: &mut u64, f3: &mut u64| -> Vec3 {
            let ndc = Vec2::new(
                (2.0 * (x as f32 + 0.5) / w as f32 - 1.0) * tan * 16.0 / 9.0,
                (1.0 - 2.0 * (y as f32 + 0.5) / hgt as f32) * tan,
            );
            let rd = (look.rotation * Vec3::new(ndc.x, ndc.y, -1.0)).normalize();
            let mu = rd.y;
            let sky = Vec3::new(0.35, 0.5, 0.85).lerp(Vec3::new(0.75, 0.8, 0.85), (1.0 - mu).powi(4));
            let sky = sky.lerp(Vec3::splat(0.42), rain);
            if mu <= 0.0 {
                return Vec3::new(0.12, 0.2, 0.08);
            }
            let to_shell = |h: f32| {
                let r0 = 6_360_000.0 + eye.y;
                let b = r0 * mu;
                let c = (h - eye.y) * (2.0 * 6_360_000.0 + h + eye.y);
                c / (b + (b * b + c).sqrt())
            };
            let haze_low = haze(BASE, mu);
            let t0 = to_shell(BASE - DECK_SAG * rain);
            let t_top = to_shell(TOP);
            let t1 = t_top.min(t0 + 12000.0);
            let steps = (128.0 + (40.0 - 128.0) * smoothstep(0.15, 0.6, mu)) as i32;
            let dt = (t1 - t0) / steps as f32;
            let drop = (1.0 - mu * mu) / (2.0 * 6_360_000.0);
            let jitter = hash(x as u32, y as u32, 99);
            let cos_t = rd.dot(l);
            let mut phase = [0.0f32; 4];
            let mut c = 1.0;
            for ph in &mut phase {
                *ph = hg(cos_t, -0.2 * c) * 0.45 + hg(cos_t, 0.7 * c) * 0.55;
                c *= 0.5;
            }
            let mut light = Vec3::ZERO;
            let mut trans = 1.0f32;
            let mut t = t0 + dt * jitter;
            let mut coarse = false;
            let mut i = 0;
            while i < steps && t < t1 {
                let xz = Vec2::new(eye.x, eye.z) + Vec2::new(rd.x, rd.z) * t - drift;
                let p = Vec3::new(xz.x, eye.y + t * mu + t * t * drop, xz.y);
                let far = if rain > 0.0 { 0.0 } else { smoothstep(3500.0, 12000.0, t) };
                *f2 += 1;
                let col = field.column(p, share, if old { 0.0 } else { far }, rain);
                let Some(col) = col else {
                    if !old && !coarse {
                        coarse = true;
                    }
                    t += if coarse && !old { 2.0 * dt } else { dt };
                    i += 1;
                    continue;
                };
                if coarse {
                    // Back up to where the long step may have skipped the cloud's edge.
                    coarse = false;
                    t -= dt;
                    continue;
                }
                *f3 += 1;
                let v = field.wide(p);
                *f3 += 1;
                let mut d = field.body(p, &col, v);
                if old {
                    d *= 1.0 - far;
                }
                let h = (p.y - col.base) / (TOP - col.base);
                if d > 0.0 {
                    *f3 += 1;
                    d = field.erode(p, h, d, (t / 3000.0).max(1.0));
                }
                if d > 0.003 {
                    let hs = (p.y - BASE + DECK_SAG * rain) / (TOP - BASE + DECK_SAG * rain);
                    let patch = 1.0 + (1.35 - 0.75 * col.deck - 1.0) * rain;
                    let mut s = cloud_sky * (0.45 + 0.65 * hs.clamp(0.0, 1.0)) * patch;
                    // Light march.
                    let cheap = trans < 0.5 || (!old && t > LIGHT_FAR);
                    let (mut step, grow, n) = if cheap { (90.0, 3.2, 3) } else { (40.0, 1.8, 6) };
                    let mut od = 0.0;
                    let mut tl = 0.0;
                    for _ in 0..n {
                        tl += step * 0.5;
                        let q = p + l * tl;
                        *f2 += 1;
                        if let Some(c2) = field.column(q, share, if old { 0.0 } else { far }, rain) {
                            let vv = if old {
                                *f3 += 1;
                                field.wide(q)
                            } else {
                                v
                            };
                            *f3 += 1;
                            od += field.body(q, &c2, vv) * step;
                        }
                        tl += step * 0.5;
                        step *= grow;
                    }
                    let od = od * SIGMA;
                    let (mut a, mut b, mut sum) = (1.0, 1.0, 0.0);
                    for ph in phase {
                        sum += a * (-od * b).exp() * ph;
                        a *= 0.5;
                        b *= 0.5;
                    }
                    let powder = 1.0 - (-2.0 * od / 6.0).exp();
                    let away = 0.5 - 0.5 * cos_t;
                    s += sun * sum * 2.5 * (1.0 + (powder - 1.0) * 0.6 * away);
                    let st = (-SIGMA * d * dt).exp();
                    light += trans * s * (1.0 - st);
                    trans *= st;
                    if trans < 0.02 {
                        break;
                    }
                }
                t += dt;
                i += 1;
            }
            if t_top > t1 && rain > 0.0 {
                light += trans * rain * rain * cloud_sky * 0.52;
                trans *= 1.0 - rain * rain;
            }
            let veil = haze_low + (1.0 - haze_low) * rain;
            let alpha = (1.0 - trans) * veil;
            let col = light * haze_low + (1.0 - trans) * (veil - haze_low) * cloud_sky * 1.3;
            let under = col + sky * (1.0 - alpha);
            if rain <= 0.0 {
                return under;
            }
            // The scud, as in the shader.
            let ts = to_shell(SCUD);
            let xz = (Vec2::new(eye.x, eye.z) + Vec2::new(rd.x, rd.z) * ts - drift * 1.4) / SCUD_TILE;
            let a = sample_volume(&field.shape, SHAPE_TEXELS, Vec3::new(xz.x, xz.y, 0.37));
            let e = sample_volume(&field.detail, DETAIL_TEXELS, Vec3::new(xz.x * 4.0, xz.y * 4.0, 0.61));
            let rag = a[0] * 0.75 + (e[0] * 0.625 + e[1] * 0.375) * 0.25 - (1.0 - a[1]) * 0.2;
            let slant = (0.35 / mu.max(0.02)).clamp(1.0, 3.0);
            let sa = (1.0 - (1.0 - smoothstep(SCUD_RAG.0, SCUD_RAG.1, rag) * SCUD_ALPHA * rain).powf(slant))
                * haze(SCUD, mu);
            cloud_sky * 0.4 * sa + under * (1.0 - sa)
        };
        let rows: Vec<(Vec<u8>, u64, u64)> = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..hgt)
                .map(|y| {
                    let pixel = &pixel;
                    scope.spawn(move || {
                        let (mut f2, mut f3) = (0, 0);
                        let mut row = Vec::with_capacity(w * 3);
                        for x in 0..w {
                            let c = pixel(x, y, &mut f2, &mut f3);
                            for v in c.to_array() {
                                let v = v / (1.0 + v);
                                row.push((v.powf(1.0 / 2.2) * 255.0) as u8);
                            }
                        }
                        (row, f2, f3)
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        let mut ppm = format!("P6 {w} {hgt} 255\n").into_bytes();
        for (row, f2, f3) in &rows {
            ppm.extend(row);
            fetch2.fetch_add(*f2, std::sync::atomic::Ordering::Relaxed);
            fetch3.fetch_add(*f3, std::sync::atomic::Ordering::Relaxed);
        }
        std::fs::write(out, ppm).unwrap();
        let px = (w * hgt) as f64;
        let (a, b) = (fetch2.into_inner() as f64 / px, fetch3.into_inner() as f64 / px);
        println!("fetches per pixel: 2D {a:.1}, 3D {b:.1}, cost (3D counts 2) {:.1}", a + 2.0 * b);
    }

    /// The wind starts with the garden in sun and a cloud's shadow near it, and the shadow
    /// texture's shadows cover about the share of the sky the clouds do.
    #[test]
    fn shadows_follow_the_clouds() {
        let field = field();
        let center = Vec3::new(60.0, 0.0, 20.0);
        let t = std::time::Instant::now();
        let drift = field.start(center);
        println!("start {drift} in {:?}", t.elapsed());
        let l = crate::AFTERNOON_SUN.normalize();
        assert!(field.depth_along(center, l, drift, COVER, 0.5) < 0.05);
        let bake = Bake {
            drift,
            ..afternoon()
        };
        // The garden's center falls on the texture's center, in sun.
        assert!(bake.toward().distance(l) < 1e-5);
        let t = std::time::Instant::now();
        let data = field.bake(bake, center, false);
        println!("bake {:?} on one thread", t.elapsed());
        let n = SHADOW_TEXELS;
        let mid = ((n / 2) * n + n / 2) * 4;
        assert!(data[mid] > 240, "center texel {}", data[mid]);
        let shaded = data.chunks(4).filter(|t| t[0] < 160).count() as f32 / (n * n) as f32;
        println!("shaded share {shaded:.2}");
        assert!((0.1..0.6).contains(&shaded), "shaded share {shaded}");
        // A look at the texture, as a PGM.
        if let Ok(path) = std::env::var("RILL_CLOUD_SHADOW_PGM") {
            let mut pgm = format!(
                "P5 {n} {n} 255
"
            )
            .into_bytes();
            pgm.extend(data.chunks(4).map(|t| t[0]));
            std::fs::write(path, pgm).unwrap();
        }
    }
}
