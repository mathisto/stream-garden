//! Low mist over the valley floor: wisps that pool over the river and the koi pond, drift on the
//! breeze, and glow where the sun comes through them. It thickens as the evening falls.
//!
//! The mist is a row of Bevy fog volumes, one per reach of the river, each sitting on its reach's
//! water level so the mist follows the valley down. They share one 3D density texture, dense at
//! the bottom and fading out by the top, made of noise that repeats exactly across a box's
//! length: with whole-number texture offsets per box, the wisps run on from one box into the
//! next without a seam.
//!
//! Over it all hangs a thin haze, one large box over the whole garden (`Air`), which is what
//! draws the light shafts: the low sun through the trees at dusk, the moon at night, a glow
//! around each lantern. Bevy's fog only scatters light inside a fog volume, so without it the
//! shafts showed only where the river mist was. Its density fades toward the box's sides and
//! falls with height, so the box never shows an edge against the sky.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    light::FogVolume,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::bed::{Bed, Rng};

/// Box length along the river, meters: the river's pool spacing.
const REACH: f32 = 3.4;
/// How high the mist reaches above the water, and how far it spreads across the valley.
const HEIGHT: f32 = 1.1;
const ACROSS: f32 = 24.0;
/// The share of the wind among the trees (`wind.rs`) that moves the mist on the valley floor:
/// radiation mist forms in nearly still air and lies in the lowest meter, where the breeze is
/// slowest. In the mean breeze it drifts at about 0.12 m/s, and up to three times that while a
/// gust front passes. It drifts along the river only: the boxes fade at their sides, so a drift
/// across them would slide the fade into view.
const MIST_RIDE: f32 = 0.085;
/// Points along the river where the mist's drift samples the wind, as shares of its length.
const RIDE_AT: [f32; 3] = [0.2, 0.5, 0.8];
const SIZE: (usize, usize, usize) = (64, 16, 64);

/// The garden-wide haze, which catches the light shafts.
#[derive(Component)]
pub struct Air;

/// The haze's box around the garden, m: it runs past the river's ends and the valley's sides,
/// and up into the trees' crowns.
const AIR_MARGIN: f32 = 10.0;
const AIR_HEIGHT: f32 = 16.0;
/// The haze's density, per meter at the ground: thin by day (a spring haze's tens of meters
/// across the garden barely show), thickest in the golden hour, when the low sun through the
/// crowns is where people look for shafts, and a little thinner under the moon, so the night
/// stays crisp. It ramps in from Dusk 0.3, so the golden hour (Dusk 0.6 to 0.75) already has most of it.
const AIR_DAY: f32 = 0.004;
const AIR_DUSK: f32 = 0.024;
const AIR_NIGHT: f32 = 0.009;

/// Haze in and under the tree crowns: the air the low sun's shafts fall through, every stand's
/// in one box (`grove_layer`). `lift` is how much farther (m) Bevy's dimming of the fog's light
/// reaches in that box than in a lone stand's box.
#[derive(Component)]
pub struct Grove {
    lift: f32,
}

/// Trees closer than this to a stand's first tree, m, join its stand.
const GROVE_REACH: f32 = 5.0;
/// How far each stand's box reaches past its trees, m: toward the sun, away from it (where the
/// shafts fall), and to either side.
const GROVE_MARGINS: (f32, f32, f32) = (2.5, 9.0, 2.5);
/// The groves' haze, per meter at its thickest, in the full golden hour. None under the moon: lit
/// by it, the groves' haze drew no beams, only a gray veil over the shadows.
const GROVE_DUSK: f32 = 0.05;
/// The density, as a share of the stands' thickest, at which the grove layer's glow matches the
/// lone stands' exactly (`grove_layer`): denser haze glows a little less than it did, thinner a
/// little more.
const LIFT_AT: f32 = 0.6;

/// A stand's haze at (u, v, w) in its unit box: x runs away from the sun, y up, z across. Soft on
/// every side, thinning toward the top, and lumpy.
fn grove_density(noise: &crate::bed::ValueNoise, u: f32, v: f32, w: f32) -> f32 {
    let edge = |t: f32, e: f32| crate::bed::smoothstep(0.0, e, t.min(1.0 - t));
    let lump = 0.7 + 0.3 * noise.fbm(u * 5.0 + v * 1.5, w * 4.0 + v, 3);
    let d = edge(u, 0.3)
        * edge(w, 0.35)
        * crate::bed::smoothstep(0.0, 0.1, v)
        * (1.0 - crate::bed::smoothstep(0.55, 1.0, v))
        * lump;
    d.clamp(0.0, 1.0)
}

/// A stand's haze box: its center and size (m), and its turn about y (local +x runs downsun).
struct GroveBox {
    center: Vec3,
    size: Vec3,
    yaw: f32,
}

/// The trees whose crowns cast the shafts, grouped into stands: each stand's box runs from a
/// little sunward of its trunks to well downsun of them, where the shafts fall.
fn grove_boxes(bed: &Bed) -> Vec<GroveBox> {
    let mut trees: Vec<(Vec3, f32)> = crate::scenery::bamboo_groves(bed)
        .into_iter()
        .map(|(_, at, _, s)| (at, 6.5 * s))
        .collect();
    trees.extend(
        crate::trees::plantings(bed)
            .into_iter()
            .map(|(at, _, _, s)| (at, 5.5 * s)),
    );
    trees.extend(
        crate::scenery::maple_spots(bed)
            .into_iter()
            .map(|(at, _, _, s)| (at, 6.0 * s)),
    );
    // Group trees within 5 m of a stand's first tree.
    let mut stands: Vec<Vec<(Vec3, f32)>> = Vec::new();
    for t in trees {
        match stands
            .iter_mut()
            .find(|s| s[0].0.xz().distance(t.0.xz()) < GROVE_REACH)
        {
            Some(s) => s.push(t),
            None => stands.push(vec![t]),
        }
    }
    // Downsun: away from the golden-hour sun's heading.
    let sun = Vec3::new(0.45, 0.34, 0.85)
        .normalize()
        .lerp(Vec3::new(0.55, -0.015, 0.83).normalize(), 0.65);
    let away = -sun.xz().normalize();
    let across = Vec2::new(-away.y, away.x);
    let (back, ahead, side) = GROVE_MARGINS;
    let mut boxes = Vec::new();
    for stand in &stands {
        let c = stand.iter().map(|t| t.0.xz()).sum::<Vec2>() / stand.len() as f32;
        let (mut a0, mut a1, mut s0, mut s1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        let (mut y0, mut y1) = (f32::MAX, f32::MIN);
        for (at, h) in stand {
            let d = at.xz() - c;
            a0 = a0.min(d.dot(away));
            a1 = a1.max(d.dot(away));
            s0 = s0.min(d.dot(across));
            s1 = s1.max(d.dot(across));
            y0 = y0.min(at.y);
            y1 = y1.max(at.y + h);
        }
        let (a0, a1, s0, s1) = (a0 - back, a1 + ahead, s0 - side, s1 + side);
        let y0 = y0 - 0.5;
        let mid = c + away * (a0 + a1) * 0.5 + across * (s0 + s1) * 0.5;
        let size = Vec3::new(a1 - a0, y1 - y0, s1 - s0);
        // Local +x along `away`: a turn about y by atan2(-away.z, away.x).
        let yaw = f32::atan2(-away.y, away.x);
        boxes.push(GroveBox {
            center: Vec3::new(mid.x, (y0 + y1) * 0.5, mid.y),
            size,
            yaw,
        });
    }
    boxes
}

/// The share of a stand's haze texture the layer stores, so two stands' haze overlapping at
/// full strength still fits in a byte; the layer's density is raised to match.
const LAYER_SCALE: f32 = 0.5;
/// Texels per meter in the grove layer's texture: a lone stand's texture had two to three.
const LAYER_TEXELS: f32 = 3.2;

/// One fog box for every stand's haze: the box around all of the stands' boxes (they share
/// their turn), with each stand's haze baked into its texture, summed where stands overlap.
/// Bevy's fog marches every box over every pixel the box covers, the full step count whatever
/// its depth there, and the stands' boxes stood one behind another along the line of sight:
/// ten boxes cost 4 ms of the fog pass at camera 4 in the golden hour. One box marches once.
/// The cost of one box: Bevy dims a sample's light by `exp(-density * radius)`, the radius of
/// the box's bounding sphere, so in the larger box the haze's glow dims more; `Grove::lift`
/// holds the difference for `drift` to make up.
fn grove_layer(bed: &Bed, texels: f32) -> (Image, Transform, f32) {
    let boxes = grove_boxes(bed);
    let yaw = boxes.first().map_or(0.0, |b| b.yaw);
    // Each box's extent in the boxes' own frame: a downsun, y up, s across.
    let turn = Quat::from_rotation_y(yaw);
    let local = |p: Vec3| turn.inverse() * p;
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    let extents: Vec<(Vec3, Vec3)> = boxes
        .iter()
        .map(|b| {
            let c = local(b.center);
            let (a, z) = (c - b.size * 0.5, c + b.size * 0.5);
            lo = lo.min(a);
            hi = hi.max(z);
            (a, b.size)
        })
        .collect();
    let size = hi - lo;
    let n = (size * texels).ceil().max(Vec3::ONE);
    let (nx, ny, nz) = (n.x as usize, n.y as usize, n.z as usize);
    let noise = crate::bed::ValueNoise::new(808);
    let mut data = Vec::with_capacity(nx * ny * nz);
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let p = lo
                    + size
                        * Vec3::new(
                            (i as f32 + 0.5) / nx as f32,
                            (j as f32 + 0.5) / ny as f32,
                            (k as f32 + 0.5) / nz as f32,
                        );
                let mut d = 0.0;
                for (a, s) in &extents {
                    let uvw = (p - *a) / *s;
                    if uvw.cmpge(Vec3::ZERO).all() && uvw.cmple(Vec3::ONE).all() {
                        d += grove_density(&noise, uvw.x, uvw.y, uvw.z);
                    }
                }
                data.push(((d * LAYER_SCALE).clamp(0.0, 1.0) * 255.0) as u8);
            }
        }
    }
    let mut img = Image::new(
        Extent3d {
            width: nx as u32,
            height: ny as u32,
            depth_or_array_layers: nz as u32,
        },
        TextureDimension::D3,
        data,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        address_mode_w: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    // The stands' mean bounding radius against the layer's.
    let radius = |s: Vec3| s.length() * 0.5;
    let mean = boxes.iter().map(|b| radius(b.size)).sum::<f32>() / boxes.len().max(1) as f32;
    let center = turn * ((lo + hi) * 0.5);
    let transform = Transform::from_translation(center)
        .with_rotation(turn)
        .with_scale(size);
    (img, transform, radius(size) - mean)
}

fn grove_fog() -> FogVolume {
    FogVolume {
        density_factor: 0.0,
        absorption: 0.0,
        scattering: 1.0,
        scattering_asymmetry: 0.8,
        light_intensity: 1.0,
        fog_color: Color::srgb(0.9, 0.92, 0.96),
        ..default()
    }
}

fn spawn_groves(commands: &mut Commands, images: &mut Assets<Image>, bed: &Bed) {
    let (img, transform, lift) = grove_layer(bed, LAYER_TEXELS);
    let n = img.texture_descriptor.size;
    info!(
        "grove haze: one box of {}x{}x{} texels, lift {lift:.1} m",
        n.width, n.height, n.depth_or_array_layers
    );
    commands.spawn((
        FogVolume {
            density_texture: Some(images.add(img)),
            ..grove_fog()
        },
        transform,
        Grove { lift },
        Name::new("grove haze"),
    ));
}

/// The haze's density in the unit cube: soft at the sides, falling off upward with a scale
/// height of half the box (8 m, so it reaches the crowns the shafts come through), and a little lumpy so the shafts are not too clean.
fn air_texture() -> Image {
    const N: (usize, usize, usize) = (32, 16, 32);
    let noise = crate::bed::ValueNoise::new(404);
    let mut data = Vec::with_capacity(N.0 * N.1 * N.2);
    for k in 0..N.2 {
        for j in 0..N.1 {
            for i in 0..N.0 {
                let (u, v, w) = (
                    (i as f32 + 0.5) / N.0 as f32,
                    (j as f32 + 0.5) / N.1 as f32,
                    (k as f32 + 0.5) / N.2 as f32,
                );
                let edge = |t: f32| crate::bed::smoothstep(0.0, 0.25, t.min(1.0 - t));
                let lump = 0.75 + 0.25 * noise.fbm(u * 6.0 + v * 2.0, w * 6.0, 3);
                let d = edge(u) * edge(w) * (-v * 2.0).exp() * smoothstep_top(v) * lump;
                data.push((d.clamp(0.0, 1.0) * 255.0) as u8);
            }
        }
    }
    let mut img = Image::new(
        Extent3d {
            width: N.0 as u32,
            height: N.1 as u32,
            depth_or_array_layers: N.2 as u32,
        },
        TextureDimension::D3,
        data,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        address_mode_w: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

/// Fades the haze out over the box's top tenth.
fn smoothstep_top(v: f32) -> f32 {
    1.0 - crate::bed::smoothstep(0.9, 1.0, v)
}

#[derive(Component)]
pub struct Mist {
    /// The box's own whole-number offset along x, so the noise runs on into the next box.
    index: f32,
    /// The box's size in meters, to turn the drift into texture units.
    size: Vec3,
    /// The pond's box fades on every side, so its wisps stay put rather than slide off the edge.
    drifts: bool,
}

/// Periodic noise in the unit cube (period 1 in x), built from a few dozen plane waves with
/// whole-number frequencies, then shaped into wisps that fade with height and toward the box's
/// long sides. `round` also fades toward the x ends, for a box that stands alone.
fn density_texture(round: bool) -> Image {
    let mut rng = Rng::new(2024);
    let waves: Vec<(f32, f32, f32, f32, f32)> = (0..36)
        .map(|_| {
            let fx = (rng.range(-6.0, 6.0)).round();
            let fz = (rng.range(-6.0, 6.0)).round();
            let fy = rng.range(-1.5, 1.5);
            let amp = 1.0 / (1.0 + (fx * fx + fz * fz).sqrt());
            (fx, fy, fz, rng.range(0.0, std::f32::consts::TAU), amp)
        })
        .collect();
    let norm: f32 = waves.iter().map(|w| w.4).sum::<f32>() * 0.5;
    let (nx, ny, nz) = SIZE;
    let mut data = Vec::with_capacity(nx * ny * nz);
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let (u, v, w) = (
                    i as f32 / nx as f32,
                    (j as f32 + 0.5) / ny as f32,
                    k as f32 / nz as f32,
                );
                let n: f32 = waves
                    .iter()
                    .map(|(fx, fy, fz, ph, a)| {
                        a * (std::f32::consts::TAU * (fx * u + fz * w) + fy * v * 3.0 + ph).sin()
                    })
                    .sum::<f32>()
                    / norm;
                // Wisps: only the upper part of the noise, softened; thickest just over the water.
                let wisp = crate::bed::smoothstep(-0.15, 0.55, n);
                let fall = (1.0 - v).powf(1.6);
                let edge = |t: f32| crate::bed::smoothstep(0.0, 0.3, t.min(1.0 - t));
                let sides = edge(w) * if round { edge(u) } else { 1.0 };
                data.push((wisp * fall * sides * 255.0) as u8);
            }
        }
    }
    let mut img = Image::new(
        Extent3d {
            width: nx as u32,
            height: ny as u32,
            depth_or_array_layers: nz as u32,
        },
        TextureDimension::D3,
        data,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: if round {
            ImageAddressMode::ClampToEdge
        } else {
            ImageAddressMode::Repeat
        },
        address_mode_v: ImageAddressMode::ClampToEdge,
        address_mode_w: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

/// The water level of the reach around x: the highest resting level in the channel there.
fn water_level(bed: &Bed, x: f32) -> f32 {
    let i = ((x / bed.dx) as isize).clamp(0, bed.nx as isize - 1) as usize;
    (0..bed.nz)
        .map(|k| k * bed.nx + i)
        .filter(|&c| bed.channel[c])
        .map(|c| bed.initial_level[c])
        .fold(f32::MIN, f32::max)
}

pub fn spawn_mist(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    bed: &Bed,
    pond: Option<(Vec3, f32)>,
) {
    let texture = images.add(density_texture(false));
    let round = images.add(density_texture(true));
    let shape = Bed::shape();
    let len = bed.length();
    let reaches = (len / REACH).ceil() as i32;
    let volume = |texture: &Handle<Image>, offset: Vec3| FogVolume {
        density_factor: 0.0,
        density_texture: Some(texture.clone()),
        density_texture_offset: offset,
        absorption: 0.0,
        scattering: 0.6,
        scattering_asymmetry: 0.55,
        light_intensity: 3.0,
        fog_color: Color::srgb(0.92, 0.94, 0.95),
        ..default()
    };
    // One reach past each end, so the mist does not stop where the river's strip does.
    for r in -1..=reaches {
        let x0 = r as f32 * REACH;
        let xc = x0 + REACH * 0.5;
        let level = water_level(bed, xc.clamp(0.0, len - 0.01));
        let size = Vec3::new(REACH, HEIGHT, ACROSS);
        commands.spawn((
            volume(&texture, Vec3::new(r as f32, 0.0, 0.0)),
            Transform::from_xyz(
                xc,
                level - 0.1 + HEIGHT * 0.5,
                shape.center_z(xc.clamp(0.0, len)),
            )
            .with_scale(size),
            Mist {
                index: r as f32,
                size,
                drifts: true,
            },
            Name::new("mist"),
        ));
    }
    // The garden-wide haze, from just below the lowest ground up into the crowns.
    let low = bed.ground.iter().copied().fold(f32::MAX, f32::min);
    let size = Vec3::new(
        len + 2.0 * AIR_MARGIN,
        AIR_HEIGHT,
        bed.width() + 2.0 * AIR_MARGIN,
    );
    commands.spawn((
        FogVolume {
            density_factor: 0.0,
            density_texture: Some(images.add(air_texture())),
            absorption: 0.0,
            scattering: 1.0,
            // Strongly forward: the shafts show looking toward the light, as they do.
            scattering_asymmetry: 0.7,
            light_intensity: 1.0,
            fog_color: Color::srgb(0.9, 0.92, 0.96),
            ..default()
        },
        Transform::from_xyz(len * 0.5, low - 0.5 + AIR_HEIGHT * 0.5, bed.width() * 0.5)
            .with_scale(size),
        Air,
        Name::new("garden haze"),
    ));
    spawn_groves(commands, images, bed);
    if let Some((center, water)) = pond {
        let size = Vec3::new(REACH * 1.6, HEIGHT * 0.8, REACH * 1.6);
        commands.spawn((
            volume(&round, Vec3::ZERO),
            Transform::from_xyz(center.x, water - 0.05 + size.y * 0.5, center.z).with_scale(size),
            Mist {
                index: 0.0,
                size,
                drifts: false,
            },
            Name::new("pond mist"),
        ));
    }
}

/// Drift with the breeze, and follow the Mist slider, thicker toward dusk.
#[allow(clippy::type_complexity)]
pub fn drift(
    time: Res<Time>,
    wind: Res<crate::wind::Wind>,
    mut carried: Local<f32>,
    settings: Res<crate::panel::Settings>,
    mut boxes: Query<(&Mist, &mut FogVolume), (Without<Air>, Without<Grove>)>,
    mut air: Query<&mut FogVolume, (With<Air>, Without<Grove>)>,
    mut groves: Query<(&Grove, &mut FogVolume), (Without<Air>, Without<Mist>)>,
) {
    let golden = crate::bed::smoothstep(0.3, 0.9, settings.dusk);
    let haze = AIR_DAY + (AIR_DUSK - AIR_DAY) * golden;
    let haze = haze + (AIR_NIGHT - haze) * crate::bed::smoothstep(0.0, 0.6, settings.night);
    for mut fog in &mut air {
        fog.density_factor = haze * (0.3 + 0.7 * settings.mist.min(1.0));
    }
    // The groves' haze: the golden hour's, gone with the sun.
    let grove = GROVE_DUSK * grove_share(&settings) * (0.3 + 0.7 * settings.mist.min(1.0));
    for (g, mut fog) in &mut groves {
        // The texture holds LAYER_SCALE of each stand's haze, and the light makes up the extra
        // dimming of the larger box at a typical density in the stands' haze.
        fog.density_factor = grove / LAYER_SCALE;
        fog.light_intensity = (LIFT_AT * grove * g.lift).exp();
    }
    // The wind along the river, averaged over its length; every reach shares the one drift so
    // the noise still runs on from box to box.
    let len = crate::bed::NX as f32 * crate::bed::DX;
    let shape = Bed::shape();
    let along: f32 = RIDE_AT
        .iter()
        .map(|&a| {
            let x = a * len;
            wind.velocity_at(Vec3::new(x, 0.0, shape.center_z(x))).x
        })
        .sum::<f32>()
        / RIDE_AT.len() as f32;
    *carried += along * MIST_RIDE * time.delta_secs().min(0.1);
    // The noise repeats once a reach, so the drift wraps there and stays precise.
    *carried = carried.rem_euclid(REACH);
    // Morning mist: the night's cooling leaves the valley's air saturated, and the mist is
    // thickest around sunrise, before the sun starts to lift it.
    let dawn = settings.dawn;
    let morning = crate::bed::smoothstep(0.2, 0.65, dawn)
        * (1.0 - 0.4 * crate::bed::smoothstep(0.8, 1.0, dawn));
    let density = 1.4 * settings.mist * (0.4 + 0.6 * settings.dusk) * (1.0 + 1.3 * morning);
    for (m, mut fog) in &mut boxes {
        fog.density_factor = density;
        if m.drifts {
            fog.density_texture_offset = Vec3::new(m.index - *carried / m.size.x, 0.0, 0.0);
        }
    }
}

/// How much of the golden hour's grove haze is in: it builds with the low sun and goes with it.
fn grove_share(settings: &crate::panel::Settings) -> f32 {
    let golden = crate::bed::smoothstep(0.3, 0.9, settings.dusk);
    golden * (1.0 - crate::bed::smoothstep(0.9, 1.0, settings.dusk))
}

/// The grove box while its haze is out. Bevy's fog pass marches every `FogVolume` it finds,
/// whatever its density or visibility (`bevy_pbr` `volumetric_fog/render.rs` extracts them all),
/// so the box would cost GPU time all day at zero density. Out of the golden hour it keeps its
/// `FogVolume` here instead.
#[derive(Component)]
pub struct Parked(FogVolume);

/// Takes the groves' fog boxes out of the fog pass while their haze is zero, and puts them back
/// when the golden hour comes (`drift` then sets their density).
pub fn park_groves(
    mut commands: Commands,
    settings: Res<crate::panel::Settings>,
    active: Query<(Entity, &FogVolume), With<Grove>>,
    parked: Query<(Entity, &Parked), With<Grove>>,
) {
    if grove_share(&settings) > 0.0 {
        for (grove, keep) in &parked {
            commands
                .entity(grove)
                .remove::<Parked>()
                .insert(keep.0.clone());
        }
    } else {
        for (grove, fog) in &active {
            commands
                .entity(grove)
                .remove::<FogVolume>()
                .insert(Parked(fog.clone()));
        }
    }
}

/// The sun as `sun_lights_fog` sees it: the entity, and whether it lights the fog now.
type SunFogLight = (Entity, Has<bevy::light::VolumetricLight>);

/// Below this Dusk the sun does not light the fog. In plain daylight the lit haze and river mist
/// look the same as unlit ones (`docs/research/2026-12-16-light-shafts.md`, camera 1 and 4 at
/// Dusk 0), but marching the sun through every fog box cost about 4.3 ms of GPU at camera 4
/// (0.77 ms unlit, 5.08 ms lit). The golden-hour haze starts to build at Dusk 0.3, so the shafts
/// keep all of their range.
const SUN_LIGHTS_FOG_FROM: f32 = 0.3;

/// Gives the sun its `VolumetricLight` only from the golden hour on, or once night has begun.
/// Without it Bevy's fog loop stops at the sun (see `keep_shafts_lit`), so the fog pass costs what
/// it did before the shafts.
pub fn sun_lights_fog(
    mut commands: Commands,
    settings: Res<crate::panel::Settings>,
    sun: Query<SunFogLight, (With<crate::Sun>, With<DirectionalLight>)>,
) {
    let want = settings.dusk >= SUN_LIGHTS_FOG_FROM || settings.night > 0.0;
    for (sun, has) in &sun {
        if want && !has {
            commands.entity(sun).insert(bevy::light::VolumetricLight);
        } else if !want && has {
            commands
                .entity(sun)
                .remove::<bevy::light::VolumetricLight>();
        }
    }
}

/// Keeps every directional light the fog sees one it can march, so the sun's shafts and the
/// moon's reach the haze.
///
/// Bevy 0.20.1 sorts directional lights by (volumetric, shadowed) in ascending order
/// (`bevy_pbr` `render/light.rs`, `sort_by_cached_key`), so a light without shadow maps comes
/// first, though the comment there says the volumetric, shadowed ones do; the fog's march
/// (`volumetric_fog.wesl`) stops at the first light that is not both. Through the evening the
/// moon, volumetric but with its shadows off until Dusk 1, came first, and the sun never lit the
/// haze: the haze only dimmed what lay behind it. At night the shadowless sun did the same to the
/// moon. So while one light casts shadows, the other is hidden if it casts none: the moon until
/// its own shadows come on at Dusk 0.85 (`moon::hang_moon`; until then the sun's light drowns its
/// own), and the sun once it is well below the horizon, past Night 0.8.
pub fn keep_shafts_lit(
    settings: Res<crate::panel::Settings>,
    mut lights: Query<(
        &DirectionalLight,
        &mut Visibility,
        Has<crate::moon::MoonLight>,
    )>,
) {
    let shadowed = |moon: bool| {
        lights
            .iter()
            .any(|(l, _, m)| m == moon && l.shadow_maps_enabled)
    };
    let (sun_shadows, moon_shadows) = (shadowed(false), shadowed(true));
    for (light, mut vis, moon) in &mut lights {
        let hide = !light.shadow_maps_enabled
            && if moon {
                sun_shadows
            } else {
                moon_shadows && settings.night > 0.8
            };
        let want = if hide {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *vis != want {
            *vis = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn garden() -> Bed {
        let mut bed = Bed::step_pool(crate::SEED);
        let noise = crate::trees::land_noise();
        bed.add_terrace(crate::scenery::garden_terrace(), |b, x, z| {
            crate::trees::ground_at(b, &noise, x, z)
        });
        for t in crate::pond::terraces() {
            bed.add_terrace(t, |b, x, z| crate::trees::ground_at(b, &noise, x, z));
        }
        bed
    }

    /// The one grove box holds every stand's haze where the stand's own box had it: at the
    /// middle of each stand's box the layer is at least as thick as the stand alone (more where
    /// stands overlap), and it is empty outside every stand.
    #[test]
    fn grove_layer_holds_every_stand() {
        let bed = garden();
        let boxes = grove_boxes(&bed);
        assert!(boxes.len() >= 5, "{} stands", boxes.len());
        let (img, transform, lift) = grove_layer(&bed, LAYER_TEXELS);
        assert!(lift > 5.0 && lift < 25.0, "lift {lift}");
        let size = img.texture_descriptor.size;
        let data = img.data.as_ref().unwrap();
        let world_to_uvw = transform.to_matrix().inverse();
        let at = |p: Vec3| {
            let uvw = world_to_uvw.transform_point3(p) + 0.5;
            let i = (uvw
                * Vec3::new(
                    size.width as f32,
                    size.height as f32,
                    size.depth_or_array_layers as f32,
                ))
            .floor()
            .as_ivec3();
            let i = i.clamp(
                IVec3::ZERO,
                IVec3::new(
                    size.width as i32 - 1,
                    size.height as i32 - 1,
                    size.depth_or_array_layers as i32 - 1,
                ),
            );
            let k = (i.z as usize * size.height as usize + i.y as usize) * size.width as usize
                + i.x as usize;
            data[k] as f32 / 255.0 / LAYER_SCALE
        };
        let noise = crate::bed::ValueNoise::new(808);
        for b in &boxes {
            let own = grove_density(&noise, 0.5, 0.5, 0.5);
            let layer = at(b.center);
            assert!(
                layer >= own - 0.05,
                "stand at {}: layer {layer}, own {own}",
                b.center
            );
        }
        // The layer's lowest corner lies outside every stand.
        let corner = transform.transform_point(Vec3::splat(-0.49));
        assert!(at(corner) < 0.01);
    }
}
