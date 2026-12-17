//! The moon: a disc low over the ridges upstream, where most of the cameras look, that comes
//! out as the evening falls and climbs as the Night slider takes the garden from the blue hour
//! to a full moon. It is two things at once.
//!
//! The light is a second directional light, as the sun is. Bevy's atmosphere scatters every
//! directional light, so the moon lights the night sky with the same physics as the sun lights
//! the day's, through the same air, and reddens near the horizon on its own. Its illuminance
//! is the full moon's: about 0.3 lux on a surface facing it above the air, which the atmosphere
//! cuts to 0.1 to 0.25 lux on the garden (Bevy's `DirectionalLight` table; Unity HDRP's
//! physical light units). The disc subtends half a degree, as the sun's does, so its shadows are
//! as sharp as the sun's: that sharpness is what reads as crisp moonlight. Moonlight is sunlight
//! off gray-brown rock, a little redder than the sun's; the blue of a moonlit night is the eye's,
//! and the night grade in `main.rs` adds it.
//!
//! The disc is an unlit billboard kept a fixed distance from the camera along the moon's
//! direction, so it moves with the sky rather than with the garden. Unlit output skips the
//! camera's exposure, so its brightness is set here in display terms. The disc itself sits just
//! under the tone mapper's shoulder, where its seas still read, and a faint aureole around it
//! (the air's forward scattering) carries the glow, as the eye sees a full moon: a bright face
//! with its maria plain, in a halo of light. Bevy's own sun disk would be physically bright and
//! featureless, so the moon light carries no `SunDisk`. Research:
//! `docs/research/2026-12-15-night-and-next.md`, `docs/research/2026-12-16-highlights.md`.

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, VolumetricLight},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::bed::{ValueNoise, smoothstep};

/// Where the moon rises: upstream, toward the far bank. Cameras 1, 4, 5 and 8 all look within
/// about 20 degrees of this heading, and their frames reach 7 to 17 degrees up
/// (`cargo test sky_probe -- --ignored --nocapture`), so it climbs from 6 degrees in the blue
/// hour to 15 at full night: still in those frames, high enough to throw long, sharp shadows
/// across the meadow.
pub const AZIMUTH: Vec2 = Vec2::new(-0.94, 0.3);
const RISE_DEG: f32 = 6.0;
const NIGHT_DEG: f32 = 15.0;
/// As it climbs it swings a little south, as a rising moon does.
const SWING_DEG: f32 = 8.0;
/// How far out the disc is drawn, and its apparent diameter. The real moon spans half a
/// degree, about 10 pixels in these views; at 1.4 degrees it reads as the moon without looming.
/// The disc is solid and writes depth, so it sits beyond the cloud dome (700 m, `clouds.rs`),
/// which then passes in front of it, and in front of the stars (800 m, `stars.rs`), which it
/// hides, inside the camera's 1000 m far plane. Its size follows the distance, so its angle holds.
const DISTANCE: f32 = 760.0;
const DIAMETER_DEG: f32 = 1.4;
/// The disc's brightness in display units, at dusk and at full night: exposure-locked (in the
/// terms of `highlight.rs`, weight 0), about +3.2 stops over middle gray at night. Khronos PBR
/// Neutral, the garden's tone mapper, passes values up to 0.76 straight through and squeezes
/// everything above toward white. At the old 2.4, added onto the glowing air round the moon, the
/// face came out a flat white disc and the bloom spread it further. Laid over the sky (see
/// `spawn_moon`), the face must still stand clear of that glow, about 0.5 in linear terms at the
/// limb at full night (see the measurement below). The maria's ratio
/// is near that of the measured albedos (maria 5 to 8 percent, highlands 9 to 12).
///
/// Measured at camera 12 at 1.6, with the maria darkened in the texture: with `--no-clouds` the
/// highlands come out about 220 in 8 bits and the maria about 195, against 140 to 160 in the
/// sky round the disc. With the clouds on, the high veil's diffraction aureole, lit by the
/// boosted moonlight, lies over the disc and clips it flat whatever the disc's own value
/// (`docs/research/2026-12-16-highlights.md`): that is for the cloud shader to fix.
const GLOW_DUSK: f32 = 1.2;
const GLOW_NIGHT: f32 = 1.6;
/// How much darker the maria are than the highlands in the face's texture (see `disc`).
const MARE_DEPTH: f32 = 0.75;
/// The aureole: its quad's size in moon diameters, and its brightness at the limb, as a share
/// of the disc's. Forward scattering in the air (aerosols, a little ice) brightens the sky within
/// a few degrees of the moon, steeply toward the limb.
const AUREOLE_SPAN: f32 = 9.0;
/// The atmosphere already scatters a wide glow round the moon from its boosted light, so the
/// aureole only softens the limb into it.
const AUREOLE_LIMB: f32 = 0.1;
/// The full moon's illuminance above the air, lux, and its color: sunlight a little reddened.
pub const MOON_LUX: f32 = 0.3;
/// How much brighter we light the garden than the real moon would. Exposing the frame for real
/// moonlight opens it some twelve stops past dusk, and everything set in physical units for the
/// blue hour (the lantern candles, the fireflies, the mist) then comes out thousands of times too
/// bright. So the exposure follows the real light only part of the way (`main.rs`), about seven
/// stops, and the moon makes up the rest, as films shooting day for night light a scene well
/// above the real moon and let the grade make it night. The ratios that read as moonlight stay:
/// the moon against its shadows, the moonlit ground against the sky.
pub const MOON_GAIN: f32 = 160.0;

/// How much of `MOON_GAIN` the moon's light carries at this point of the evening: all of it at
/// full night, less by as many stops as the exposure has still to open. The moon's light on
/// screen then holds steady from the moment it clears the hills, as the moon's brightness
/// barely seems to change to an eye adapting through the twilight, and the garden darkens
/// smoothly from dusk to full night. With the full gain from moonrise, the exposure (which
/// opens with the real light) left the moonlit garden four stops darker at Night 0.3 than at
/// Night 1: the blue hour went black before the moon took over.
fn gain(dusk: f32, night: f32) -> f32 {
    MOON_GAIN * (crate::night_ev(dusk, night) - crate::night_ev(dusk, 1.0)).exp2()
}
const MOON_COLOR: Vec3 = Vec3::new(1.0, 0.94, 0.86);

#[derive(Component)]
pub struct Moon;

/// The moon's light.
#[derive(Component)]
pub struct MoonLight;

#[derive(Resource)]
pub struct MoonMaterial {
    seen: Handle<StandardMaterial>,
    reflected: Handle<StandardMaterial>,
    /// The aureole around each.
    seen_glow: Handle<StandardMaterial>,
    reflected_glow: Handle<StandardMaterial>,
}

/// How much brighter the moon the pond reflects is than the moon we draw. The real full moon
/// is far brighter than the screen's white; we draw its disc just under white so its maria
/// still show through the tone mapper. The water reflects a fifth of it at the angles the garden
/// is seen from, which left the moon in the pond a faint gray disc, where on real night water it
/// is the brightest thing there. The pond's mirror sees this brighter copy instead, which comes
/// back off the water at about the disc's own brightness.
const REFLECTED_GAIN: f32 = 4.0;

/// How far the moon has come out: 0 in the afternoon, 1 from the end of dusk on.
pub fn rise(dusk: f32) -> f32 {
    smoothstep(0.4, 0.95, dusk)
}

/// The moon's elevation, degrees, at this point in the night.
pub fn elevation_deg(night: f32) -> f32 {
    RISE_DEG + (NIGHT_DEG - RISE_DEG) * smoothstep(0.0, 1.0, night)
}

/// The direction toward the moon.
pub fn direction(night: f32) -> Vec3 {
    let e = elevation_deg(night).to_radians();
    let swing = (SWING_DEG * smoothstep(0.0, 1.0, night)).to_radians();
    let a = Vec2::from_angle(-swing).rotate(AZIMUTH.normalize());
    Vec3::new(a.x * e.cos(), e.sin(), a.y * e.cos())
}

/// The moon's illuminance on a level surface before the air dims it, lux: what the exposure
/// in `main.rs` plans for.
pub fn level_lux(dusk: f32, night: f32) -> f32 {
    MOON_LUX * rise(dusk) * elevation_deg(night).to_radians().sin()
}

/// The near side's maria, as (latitude, longitude, radius) in degrees of arc on the moon, with
/// how dark each is against the highlands (0 none, 1 darkest). Positions and sizes from the IAU
/// gazetteer's centers and diameters; the irregular ones (Procellarum, Fecunditatis, Frigoris)
/// are built from a few overlapping patches. Together they draw the rabbit pounding mochi that
/// Japan sees in the full moon (tsuki no usagi).
const MARIA: [(f32, f32, f32, f32); 26] = [
    // Oceanus Procellarum, a broad sprawl on the west.
    (18.0, -57.0, 22.0, 0.85),
    (5.0, -50.0, 15.0, 0.8),
    (30.0, -48.0, 14.0, 0.8),
    (-5.0, -40.0, 11.0, 0.7),
    // Where Procellarum runs into Imbrium, Nubium and Cognitum: no highland gap between them.
    (24.0, -33.0, 10.0, 0.75),
    (-12.0, -30.0, 8.0, 0.65),
    // Serenitatis's join to Tranquillitatis, and Tranquillitatis's to Fecunditatis.
    (18.0, 24.0, 7.0, 0.8),
    (0.0, 42.0, 7.0, 0.75),
    // Imbrium, Serenitatis, Tranquillitatis, Crisium, Vaporum.
    (33.0, -16.0, 19.0, 0.95),
    (28.0, 17.5, 11.0, 0.9),
    (8.5, 31.0, 14.0, 0.95),
    (17.0, 59.0, 9.0, 1.0),
    (13.0, 4.0, 4.0, 0.45),
    // Fecunditatis and Nectaris.
    (-8.0, 51.0, 11.0, 0.85),
    (-3.0, 56.0, 8.0, 0.75),
    (-15.0, 35.0, 5.5, 0.85),
    // Nubium, Humorum, Cognitum, Insularum.
    (-21.0, -17.0, 12.0, 0.8),
    (-24.0, -39.0, 6.5, 0.9),
    (-10.0, -23.0, 6.0, 0.6),
    (7.0, -31.0, 8.0, 0.6),
    // Frigoris, a thin band across the north.
    (56.0, -20.0, 7.0, 0.7),
    (57.0, 5.0, 7.0, 0.7),
    (55.0, 30.0, 6.0, 0.6),
    // Sinus Medii, Mare Spumans and Undarum on the east limb, Smythii and Marginis at it.
    (2.0, 1.0, 3.5, 0.3),
    (4.0, 68.0, 5.0, 0.7),
    (13.0, 86.0, 6.0, 0.6),
];
/// The brightest rayed craters: (latitude, longitude, crater radius, ray reach) in degrees.
/// Tycho's rays cross most of the southern disc at full moon; Copernicus, Kepler and Aristarchus
/// are the bright spots in Procellarum.
const RAYED: [(f32, f32, f32, f32); 4] = [
    (-43.3, -11.2, 1.4, 60.0),
    (9.6, -20.1, 1.6, 18.0),
    (8.1, -38.0, 0.9, 10.0),
    (23.7, -47.4, 0.7, 6.0),
];

/// The full moon's disc, seen from the north: highlands, maria, rayed craters. A full moon shows
/// almost no darkening toward its rim (its regolith scatters as Lommel and Seeliger describe, not
/// as a matte sphere), so the limb barely dims.
fn disc() -> Image {
    const N: usize = 512;
    let noise = ValueNoise::new(29);
    let mut data = Vec::with_capacity(N * N * 4);
    let unit = |lat: f32, lon: f32| {
        let (la, lo) = (lat.to_radians(), lon.to_radians());
        Vec3::new(la.cos() * lo.sin(), la.sin(), la.cos() * lo.cos())
    };
    for j in 0..N {
        for i in 0..N {
            let p = Vec2::new(i as f32 + 0.5, j as f32 + 0.5) / N as f32 * 2.0 - Vec2::ONE;
            // Image rows run downward; the moon's north is up.
            let p = Vec2::new(p.x, -p.y);
            let r = p.length();
            let inside = 1.0 - smoothstep(0.97, 1.0, r);
            let z = (1.0 - r * r).max(0.0).sqrt();
            let q = Vec3::new(p.x, p.y, z);
            // The maria: darker basalt plains with soft, noisy shores.
            // Overlapping patches join as one plain (a soft union), with ragged, gradual shores.
            let mut clear = 1.0f32;
            for (lat, lon, rad, depth) in MARIA {
                let a = q.dot(unit(lat, lon)).clamp(-1.0, 1.0).acos().to_degrees();
                let shore = noise.fbm(q.x * 7.0 + lon * 0.1, q.y * 7.0 + lat * 0.1, 4) * rad * 0.3;
                clear *= 1.0 - depth * (1.0 - smoothstep(rad * 0.55, rad * 1.25, a + shore));
            }
            let mare = 1.0 - clear;
            // Rays: thin bright streaks out of each rayed crater, and the crater's bright floor.
            let mut rays = 0.0f32;
            for (lat, lon, rad, reach) in RAYED {
                let c = unit(lat, lon);
                let a = q.dot(c).clamp(-1.0, 1.0).acos().to_degrees();
                let t = (q - c * q.dot(c)).normalize_or_zero();
                let east = Vec3::Y.cross(c).normalize_or_zero();
                let ang = t.dot(east.cross(c)).atan2(t.dot(east));
                let streak = noise.fbm(ang * 3.5, lat * 0.1, 3).max(0.0).powf(1.6) * 1.4;
                let fade = 1.0 - smoothstep(rad, reach, a);
                let floor = 1.0 - smoothstep(rad * 0.4, rad * 1.2, a);
                rays = rays.max(0.6 * streak * fade * fade * fade + 0.8 * floor);
            }
            let highlands = 0.93 + 0.07 * noise.fbm(q.x * 30.0, q.y * 30.0, 3);
            let limb = 0.93 + 0.07 * z;
            // The face's brightness, with the limb's softness in alpha: the disc is laid over
            // the sky, not added to it (see `spawn_moon`).
            // The maria at 0.25 of the highlands in the texture. On screen the disc is some 28 px
            // across, so anti-aliasing, bloom and the maria's soft shores blur them toward the
            // highlands: at 0.4 they came out at 0.89 of the highlands' 8-bit level (195 against
            // 220 at camera 12), too faint to read. The measured albedos put them near 0.6.
            let v = limb * (highlands * (1.0 - MARE_DEPTH * mare) + 0.35 * rays.min(1.0));
            let b = (v.clamp(0.0, 1.0) * 255.0) as u8;
            data.extend_from_slice(&[b, b, b, (inside * 255.0) as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// The aureole around the disc: nothing inside the limb, so the maria stay clean, then a glow
/// that falls off steeply outside it (a narrow core and a wide wing, as forward scattering in
/// hazy air gives) and reaches zero at the quad's edge. Half floats, so the faint wing does not
/// band.
fn aureole() -> Image {
    const N: usize = 256;
    let mut data = Vec::with_capacity(N * N * 8);
    for j in 0..N {
        for i in 0..N {
            let p = Vec2::new(i as f32 + 0.5, j as f32 + 0.5) / N as f32 * 2.0 - Vec2::ONE;
            // In moon radii from the center.
            let r = p.length() * AUREOLE_SPAN;
            let out = (r - 1.0).max(0.0);
            let glow = 0.7 / (1.0 + (out / 0.18).powi(2)) + 0.3 / (1.0 + (out / 1.1).powi(2));
            let v = AUREOLE_LIMB
                * glow
                * smoothstep(0.96, 1.02, r)
                * (1.0 - smoothstep(0.7, 1.0, p.length()));
            let h = half::f16::from_f32(v).to_bits().to_le_bytes();
            let one = half::f16::from_f32(1.0).to_bits().to_le_bytes();
            for c in [h, h, h, one] {
                data.extend_from_slice(&c);
            }
        }
    }
    Image::new(
        Extent3d {
            width: N as u32,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    )
}

pub fn spawn_moon(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
) {
    // The disc covers the sky behind it rather than adding to it. The moon's light, boosted for
    // day for night, makes the air round it glow (the atmosphere's forward scattering), and the
    // disc added onto that glow summed past white: its face measured a flat (230, 250, 241) at
    // camera 12, with no maria. Drawn solid, in the opaque pass, the face keeps its own levels
    // and the sky pass lays only the air in front of it over it. Alpha blending did not
    // show the disc at all at camera 12, for a reason we did not find.
    let material = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        base_color_texture: Some(images.add(disc())),
        unlit: true,
        alpha_mode: AlphaMode::Mask(0.5),
        double_sided: true,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    let reflected = materials.add(materials.get(&material).cloned().unwrap_or_default());
    let glow = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(aureole())),
        alpha_mode: AlphaMode::Add,
        ..materials.get(&material).cloned().unwrap_or_default()
    });
    let reflected_glow = materials.add(materials.get(&glow).cloned().unwrap_or_default());
    let size = 2.0 * DISTANCE * (DIAMETER_DEG.to_radians() * 0.5).tan();
    let quad = meshes.add(Rectangle::new(size, size));
    let wide = meshes.add(Rectangle::new(size * AUREOLE_SPAN, size * AUREOLE_SPAN));
    for (mesh, mat, layers, name) in [
        (&quad, &material, crate::reflect::unreflected(), "moon"),
        (
            &quad,
            &reflected,
            crate::reflect::mirror_only(),
            "moon in the pond",
        ),
        (
            &wide,
            &glow,
            crate::reflect::unreflected(),
            "moon's aureole",
        ),
        (
            &wide,
            &reflected_glow,
            crate::reflect::mirror_only(),
            "moon's aureole in the pond",
        ),
    ] {
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(direction(0.0) * DISTANCE),
            NotShadowCaster,
            layers,
            Name::new(name),
            Moon,
        ));
    }
    commands.insert_resource(MoonMaterial {
        seen: material,
        reflected,
        seen_glow: glow,
        reflected_glow,
    });
    // Shadows on, as the sun's: the moon is the only light at night that reaches the whole
    // garden, and its long, sharp shadows across the meadow are most of the moonlit look.
    commands.spawn((
        DirectionalLight {
            illuminance: 0.0,
            color: Color::linear_rgb(MOON_COLOR.x, MOON_COLOR.y, MOON_COLOR.z),
            shadow_maps_enabled: false,
            contact_shadows_enabled: false,
            ..default()
        },
        Transform::from_translation(direction(0.0)).looking_at(Vec3::ZERO, Vec3::Y),
        // Shafts of moonlight in the river mist.
        VolumetricLight,
        Name::new("moonlight"),
        MoonLight,
    ));
}

/// Keeps the moon in its place in the sky, facing the camera, and brightens it and its light
/// with the evening and the night.
#[allow(clippy::type_complexity)]
pub fn hang_moon(
    settings: Res<crate::panel::Settings>,
    moon_material: Option<Res<MoonMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera: Query<&GlobalTransform, With<crate::MainCamera>>,
    mut moon: Query<(&mut Transform, &mut Visibility), (With<Moon>, Without<MoonLight>)>,
    mut light: Query<(&mut DirectionalLight, &mut Transform), (With<MoonLight>, Without<Moon>)>,
    mut last: Local<Option<(f32, f32)>>,
) {
    let (d, n) = (settings.dusk, settings.night);
    let up = rise(d);
    let dir = direction(n);
    if *last != Some((d, n)) {
        *last = Some((d, n));
        // Warm as it comes out low through the evening haze, paler as it climbs.
        let tint = Vec3::new(1.0, 0.88, 0.7)
            .lerp(Vec3::new(1.0, 0.96, 0.88), smoothstep(0.7, 1.0, d))
            .lerp(Vec3::new(1.0, 0.98, 0.95), n);
        let c = tint * (GLOW_DUSK + (GLOW_NIGHT - GLOW_DUSK) * n) * up;
        if let Some(mm) = moon_material {
            for (handle, k) in [
                (&mm.seen, 1.0),
                (&mm.reflected, REFLECTED_GAIN),
                (&mm.seen_glow, 1.0),
                (&mm.reflected_glow, REFLECTED_GAIN),
            ] {
                if let Some(mut m) = materials.get_mut(handle) {
                    m.base_color = Color::linear_rgb(c.x * k, c.y * k, c.z * k);
                }
            }
        }
        for (mut l, mut tf) in &mut light {
            l.illuminance = MOON_LUX * gain(d, n) * up;
            // Shadows from Dusk 0.85, when the sun is under 3 degrees and the moon's light starts to
            // show on what faces it. Before that the sun's drown them, and the moon is hidden
            // (`mist::keep_shafts_lit`): a volumetric light without shadows would keep the sun out
            // of the haze.
            let wanted = d >= 0.85;
            if l.shadow_maps_enabled != wanted {
                l.shadow_maps_enabled = wanted;
                l.contact_shadows_enabled = wanted;
            }
            *tf = Transform::from_translation(dir).looking_at(Vec3::ZERO, Vec3::Y);
        }
    }
    let Ok(cam) = camera.single() else { return };
    for (mut tf, mut vis) in &mut moon {
        *vis = if up > 0.0 {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        tf.translation = cam.translation() + dir * DISTANCE;
        tf.rotation = Transform::IDENTITY.looking_to(-dir, Vec3::Y).rotation;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The moon climbs with the night and stays inside the cameras' frames (7 to 17 degrees up).
    #[test]
    fn the_moon_stays_in_frame() {
        assert!((elevation_deg(0.0) - RISE_DEG).abs() < 1e-4);
        assert!((elevation_deg(1.0) - NIGHT_DEG).abs() < 1e-4);
        let e = direction(1.0).y.asin().to_degrees();
        assert!(e > 6.0 && e < 17.0, "{e}");
        assert!((direction(0.5).length() - 1.0).abs() < 1e-5);
    }

    /// Writes the disc to `RILL_MOON_PGM` for a look: `cargo test dump_disc -- --ignored`.
    #[test]
    #[ignore]
    fn dump_disc() {
        let img = disc();
        let w = img.width() as usize;
        let data = img.data.as_ref().unwrap();
        let mut out = format!(
            "P5 {w} {w} 255
"
        )
        .into_bytes();
        out.extend(data.chunks(4).map(|p| p[0]));
        let path = std::env::var("RILL_MOON_PGM").unwrap_or_else(|_| "moon.pgm".into());
        std::fs::write(path, out).unwrap();
    }
}
