//! Fireflies: they come out as the Dusk slider passes the middle, drift low over the pond and
//! along the river banks, and flash the slow, uneven way real ones do. Each is a speck of
//! emissive light that bloom turns into a glow; a few over the pond also carry a small light
//! that touches the grass and water under them as they flash.
//!
//! They feel the garden's wind (`wind.rs`). A firefly is a weak flier that holds its place
//! against a breeze with its own wings, so it hangs a little downwind of where it would be, is
//! pushed off when a gust front reaches it, and works its way back once the gust has passed.
//! Fireflies fly and signal in calm air and settle into the grass when the wind rises, so in a
//! strong gust the less hardy ones go dark and come out again a few seconds after it.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::bed::{Bed, Rng, smoothstep};

const RIVER: usize = 46;
const POND: usize = 18;
/// How many of the pond's fireflies carry a real light, and its peak in lumens: enough to
/// touch the grass and the water under them when they flash.
const LIT: usize = 6;
const LIT_LUMENS: f32 = 220.0;
/// A flash's speck on screen (`highlight.rs`): locked to the display at +7 stops over middle
/// gray at any exposure. It was an emissive of 6 500, 15 stops over, which bloomed into a wide
/// white disc; a speck a few pixels across still needs a bright core for the bloom to give it a
/// glow, so it stays the brightest thing in the garden, a hundred times under what it was.
const SPECK: crate::highlight::Emitter = crate::highlight::Emitter {
    stops: 7.0,
    weight: 0.0,
    ceiling: 8.0,
};
/// The most a firefly's light may light a white card half a meter off, stops over middle gray:
/// at night's exposure its 220 lumens put the grass under it at +3, a clipped spot.
const LIT_CEILING: f32 = 1.0;
/// The share of the wind among the trees (`wind::SPEED`, at 2 to 4 m) that blows at a
/// firefly's height, a third of a meter to a meter and a half, by a log wind profile over grass.
const LOW_AIR: f32 = 0.55;
/// How far a firefly gives way to the wind, in seconds of the wind's speed: about 0.25 m in the
/// mean breeze, a meter in a full gust.
const GIVE: f32 = 0.35;
/// Seconds a gust takes to push a firefly off, and that it takes to fly back.
const PUSHED: f32 = 0.6;
const RETURN: f32 = 2.5;
/// Seconds to settle into the grass when a gust comes, and to come out again after it.
const HIDE: f32 = 0.8;
const EMERGE: f32 = 4.0;

#[derive(Component)]
pub struct Firefly {
    home: Vec3,
    /// Wander rates (radians a second) and phases on each axis.
    rate: Vec3,
    phase: Vec3,
    /// Seconds between flashes, and where in that cycle it starts.
    period: f32,
    offset: f32,
    /// The gust (0 to 1, `Wind::gust_at`) it settles into the grass at: the hardiest stay up in
    /// all but the strongest fronts.
    nerve: f32,
    /// How far the wind has pushed it from its round (m), and how far it has settled out of the
    /// air (0 flying, 1 hidden in the grass).
    blown: Vec3,
    settled: f32,
}

#[derive(Resource)]
pub struct Glow(Handle<StandardMaterial>);

pub fn spawn_fireflies(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    bed: &Bed,
    pond: Option<(Vec3, f32)>,
) {
    let noise = crate::trees::land_noise();
    let mut rng = Rng::new(717);
    let speck = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
    let glow = materials.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::BLACK,
        unlit: false,
        fog_enabled: false,
        ..default()
    });
    let len = bed.nx as f32 * bed.dx;
    let mut homes = Vec::new();
    // Over the water and the banks either side: cells from mid-channel out to two and a half
    // half-widths from the center line.
    let mut tries = 0;
    while homes.len() < RIVER && tries < 20_000 {
        tries += 1;
        let x = rng.range(1.5, len - 1.5);
        let z = rng.range(0.0, bed.nz as f32 * bed.dx);
        let (i, k) = ((x / bed.dx) as usize, (z / bed.dx) as usize);
        let across = bed.across[(k.min(bed.nz - 1)) * bed.nx + i.min(bed.nx - 1)];
        if !(0.4..2.5).contains(&across) {
            continue;
        }
        let y = crate::trees::ground_at(bed, &noise, x, z)
            .max(bed.initial_level[k.min(bed.nz - 1) * bed.nx + i.min(bed.nx - 1)]);
        homes.push(Vec3::new(x, y + rng.range(0.35, 1.3), z));
    }
    if let Some((center, water)) = pond {
        for _ in 0..POND {
            let a = rng.range(0.0, std::f32::consts::TAU);
            let r = rng.range(0.0, 1.8);
            homes.push(Vec3::new(
                center.x + r * a.cos(),
                water + rng.range(0.25, 1.1),
                center.z + r * a.sin(),
            ));
        }
    }
    for (n, home) in homes.into_iter().enumerate() {
        let mut e = commands.spawn((
            Mesh3d(speck.clone()),
            MeshMaterial3d(glow.clone()),
            Transform::from_translation(home).with_scale(Vec3::ZERO),
            Firefly {
                home,
                rate: Vec3::new(
                    rng.range(0.15, 0.4),
                    rng.range(0.2, 0.5),
                    rng.range(0.15, 0.4),
                ),
                phase: Vec3::new(
                    rng.range(0.0, 6.0),
                    rng.range(0.0, 6.0),
                    rng.range(0.0, 6.0),
                ),
                period: rng.range(2.5, 6.0),
                offset: rng.range(0.0, 6.0),
                // From its own stream of numbers, so every other firefly keeps its round.
                nerve: Rng::new(9_000 + n as u64).range(0.3, 0.85),
                blown: Vec3::ZERO,
                settled: 0.0,
            },
            NotShadowCaster,
            Visibility::Hidden,
            Name::new("firefly"),
        ));
        // The last ones are the pond's.
        if n + LIT >= RIVER + POND {
            e.with_child((
                PointLight {
                    color: Color::srgb(0.75, 1.0, 0.35),
                    intensity: 0.0,
                    range: 1.6,
                    radius: 0.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                // A faint glow in the mist over the pond (`mist.rs`).
                bevy::light::VolumetricLight,
            ));
        }
    }
    commands.insert_resource(Glow(glow));
}

/// Drift and flash; all of it fades in between Dusk 0.55 and 0.9.
#[allow(clippy::too_many_arguments)]
pub fn drift(
    time: Res<Time>,
    wind: Res<crate::wind::Wind>,
    settings: Res<crate::panel::Settings>,
    glow: Option<Res<Glow>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut flies: Query<(
        &mut Firefly,
        &mut Transform,
        &mut Visibility,
        Option<&Children>,
    )>,
    mut lights: Query<&mut PointLight>,
    exposure: Query<&bevy::camera::Exposure, With<crate::MainCamera>>,
    mut last: Local<Option<(f32, f32)>>,
) {
    let fade = smoothstep(0.55, 0.9, settings.dusk);
    let ev = crate::highlight::camera_ev(&exposure);
    if *last != Some((fade, ev)) {
        *last = Some((fade, ev));
        if let Some(mut m) = glow.and_then(|g| materials.get_mut(&g.0)) {
            m.emissive = LinearRgba::rgb(0.62, 1.0, 0.18) * (SPECK.display(ev) * fade);
        }
    }
    let lit = crate::highlight::capped_lumens(LIT_LUMENS * fade, 0.5, LIT_CEILING, ev);
    let t = time.elapsed_secs();
    let dt = time.delta_secs().min(0.1);
    for (mut f, mut tf, mut vis, children) in &mut flies {
        if fade <= 0.0 {
            *vis = Visibility::Hidden;
            for &c in children.into_iter().flatten() {
                if let Ok(mut light) = lights.get_mut(c) {
                    light.intensity = 0.0;
                }
            }
            continue;
        }
        *vis = Visibility::Visible;
        let w = f.rate * t + f.phase;
        let round = f.home + Vec3::new(0.7 * w.x.sin(), 0.25 * w.y.sin(), 0.7 * (w.z * 1.3).cos());
        // Downwind by the wind where it flies: pushed off quickly, back slowly.
        let air = wind.velocity_at(round) * LOW_AIR;
        let give = air * GIVE;
        let rate = if give.length() > f.blown.length() {
            PUSHED
        } else {
            RETURN
        };
        let blown = f.blown;
        f.blown = blown + (give - blown) * (1.0 - (-dt / rate).exp());
        let gust = wind.gust_at(round);
        let hide = smoothstep(f.nerve - 0.08, f.nerve + 0.08, gust);
        let rate = if hide > f.settled { HIDE } else { EMERGE };
        let settled = f.settled;
        f.settled = settled + (hide - settled) * (1.0 - (-dt / rate).exp());
        // Settling, it drops toward the grass as its light goes.
        tf.translation = round + f.blown - Vec3::Y * (0.3 * f.settled);
        // A flash of about half a second, rising fast and dying slowly, then dark.
        let c = ((t + f.offset) % f.period) / 0.55;
        let flash = if c < 1.0 {
            smoothstep(0.0, 0.25, c) * (1.0 - smoothstep(0.35, 1.0, c))
        } else {
            0.0
        };
        let up = 1.0 - f.settled;
        tf.scale = Vec3::splat(0.016 * (0.12 + flash) * up);
        for &c in children.into_iter().flatten() {
            if let Ok(mut light) = lights.get_mut(c) {
                light.intensity = lit * flash * up;
            }
        }
    }
}
