//! Editing the river: painting rocks, stacking them, erasing them, and placing springs.
//!
//! Hold the left mouse button to paint. Rocks go down one every brush spacing as the cursor moves,
//! and one every [`STACK_EVERY`] seconds while it holds still; each lands on whatever is under it,
//! so holding still builds a stack and dragging back and forth builds a dam. Hold X to erase, top
//! rock first. With the spring brush (T), a click places a spring that adds water at its spot.
//! The rake brush (T again) rakes the dry garden's gravel; `gravel.rs` drives it.
//!
//! Adding a rock presses only that rock into the bed, and erasing one re-presses only the square
//! around it, so painting stays smooth with hundreds of rocks down. The acoustic meshes and the
//! sound emitters follow a moment after the brush stops.

use bevy::{
    ecs::system::SystemParam, prelude::*, render::storage::ShaderBuffer, window::PrimaryWindow,
};

use crate::bed::Rng;
use crate::gpu::{self, GpuWater};
use crate::koi;
use crate::panel::UiState;
use crate::pond::{PondFrame, PondWater};
use crate::render::{self, RockMaterials};
use crate::rocks::{self, Rock};
use crate::sim::Sim;
use crate::{Cli, River, SEED};

/// Seconds between rocks while the brush holds still: how fast a stack grows.
const STACK_EVERY: f32 = 0.3;
/// Seconds between rocks while X erases.
const ERASE_EVERY: f32 = 0.12;
/// Rocks the scene holds at most.
pub const MAX_ROCKS: usize = 1500;
/// Springs the scene holds at most.
pub const MAX_SPRINGS: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Brush {
    #[default]
    Rocks,
    Springs,
    Rake,
}

#[derive(Resource, Clone, Copy, PartialEq)]
pub struct Tool {
    pub brush: Brush,
    /// Rock kind when not mixed.
    pub kind: usize,
    /// Pick a random kind for every rock.
    pub mixed: bool,
    /// Footprint radius, meters.
    pub radius: f32,
    /// Random size spread, as a fraction of the radius.
    pub variation: f32,
    /// Distance between painted rocks, in rock diameters.
    pub spacing: f32,
    /// Water each spring adds, liters per second.
    pub spring_rate: f32,
    /// Radius each spring spreads its water over, meters.
    pub spring_radius: f32,
}

impl Default for Tool {
    fn default() -> Self {
        Self {
            brush: Brush::Rocks,
            kind: 0,
            mixed: true,
            radius: 0.3,
            variation: 0.3,
            spacing: 0.8,
            spring_rate: 40.0,
            spring_radius: 0.3,
        }
    }
}

/// What the edit systems change in the world besides `River`.
#[derive(SystemParam)]
pub struct Scene<'w, 's> {
    commands: Commands<'w, 's>,
    assets: Res<'w, AssetServer>,
    std_mats: ResMut<'w, Assets<StandardMaterial>>,
    cache: ResMut<'w, RockMaterials>,
    buffers: ResMut<'w, Assets<ShaderBuffer>>,
    gpu: Res<'w, GpuWater>,
}

impl Scene<'_, '_> {
    /// Sends the changed bed to the solvers and schedules the sound emitters to follow.
    fn sync_bed(&mut self, river: &mut River) {
        river.sim.bed.copy_from_slice(&river.bed.height);
        if let Some(mut b) = self.buffers.get_mut(&self.gpu.bed) {
            *b = gpu::bed_buffer(&river.bed.height, &river.bed.ground);
        }
        river.respot_in = Some(3.0);
    }

    fn add_rock(&mut self, river: &mut River, rock: Rock) {
        if river.rocks.len() >= MAX_ROCKS {
            return;
        }
        rocks::press_one(&mut river.bed, &river.lib, &rock);
        let e = render::spawn_rock(
            &mut self.commands,
            &self.assets,
            &mut self.std_mats,
            &mut self.cache,
            &river.lib,
            &rock,
        );
        river.rocks.push(rock);
        river.rock_entities.push(e);
        self.sync_bed(river);
    }

    /// Drops a pebble of `radius` at (x, z) onto the pond's surface: a rock from the library that
    /// falls in, sinks, and comes to rest on the floor (`koi::Pebble`). It is not pressed into
    /// the river's bed, so the water solver never sees it.
    fn add_pebble(
        &mut self,
        river: &River,
        water: f32,
        kind: usize,
        (x, z): (f32, f32),
        radius: f32,
        yaw: f32,
    ) {
        // The silt over the pond's bowl, as `pond::spawn_pond` lays it: the pond lies outside
        // the river strip, where `Bed::sample_top` only clamps to the strip's edge.
        let ground = crate::trees::ground_at(&river.bed, &crate::trees::land_noise(), x, z);
        let floor = (ground + 0.07).min(water - 0.015);
        let k = &river.lib.kinds[kind];
        let scale = radius / k.radius;
        let height = (k.y_max - k.y_min) * scale;
        // Bedded a fifth of its height into the pond's floor, as a river rock is.
        let rock = Rock {
            kind,
            pos: [x, floor - 0.2 * height - k.y_min * scale, z],
            yaw,
            scale,
        };
        let e = render::spawn_rock(
            &mut self.commands,
            &self.assets,
            &mut self.std_mats,
            &mut self.cache,
            &river.lib,
            &rock,
        );
        let rest = render::rock_transform(&river.lib, &rock);
        let (pebble, start) = koi::Pebble::new(rest, Vec2::new(x, z), radius, floor, water);
        self.commands
            .entity(e)
            .remove::<render::RockEntity>()
            .insert((
                start,
                pebble,
                render::StillWater(water),
                Name::new("pebble"),
            ));
    }

    pub fn remove_rock(&mut self, river: &mut River, i: usize) {
        let rock = river.rocks.remove(i);
        let e = river.rock_entities.remove(i);
        self.commands.entity(e).despawn();
        let reach = 1.42 * rock.radius(&river.lib) + river.bed.dx;
        rocks::press_around(
            &mut river.bed,
            &river.lib,
            &river.rocks,
            rock.pos[0],
            rock.pos[2],
            reach,
        );
        self.sync_bed(river);
    }

    /// Puts back the seeded layout and removes every spring.
    pub fn reset(&mut self, river: &mut River) {
        for e in river.rock_entities.drain(..) {
            self.commands.entity(e).despawn();
        }
        river.rocks = rocks::step_pool_layout(&river.lib, &river.bed, SEED);
        rocks::press(&mut river.bed, &river.lib, &river.rocks);
        for r in &river.rocks {
            let e = render::spawn_rock(
                &mut self.commands,
                &self.assets,
                &mut self.std_mats,
                &mut self.cache,
                &river.lib,
                r,
            );
            river.rock_entities.push(e);
        }
        self.sync_bed(river);
        river.springs.clear();
        self.sync_springs(river, 0.0, 0.0);
    }

    /// Rebuilds the spring inflow field and sends it to both solvers.
    pub fn sync_springs(&mut self, river: &mut River, rate: f32, radius: f32) {
        river.sim.source = source_field(&river.sim, &river.springs, rate / 1000.0, radius);
        if let Some(mut b) = self.buffers.get_mut(&self.gpu.source) {
            *b = gpu::source_buffer(&river.sim.source);
        }
    }
}

/// Spring inflow as a depth rate per cell: each spring spreads `rate` m^3/s over a disc of
/// `radius`, heaviest at the center.
pub fn source_field(sim: &Sim, springs: &[Vec2], rate: f32, radius: f32) -> Vec<f32> {
    let mut field = vec![0.0; sim.nx * sim.nz];
    let radius = radius.max(sim.dx);
    for s in springs {
        let cells: Vec<(usize, f32)> = (0..sim.nz)
            .flat_map(|k| (0..sim.nx).map(move |i| (i, k)))
            .filter_map(|(i, k)| {
                let d = Vec2::new((i as f32 + 0.5) * sim.dx, (k as f32 + 0.5) * sim.dx)
                    .distance(*s)
                    / radius;
                (d < 1.0).then(|| (k * sim.nx + i, 1.0 - d * d))
            })
            .collect();
        let total: f32 = cells.iter().map(|c| c.1).sum::<f32>() * sim.dx * sim.dx;
        for (c, w) in cells {
            field[c] += rate * w / total.max(1e-9);
        }
    }
    field
}

/// Where the cursor ray first meets the bed (rocks included), marching in 2 cm steps.
pub fn cursor_hit(
    window: &Window,
    camera: &Camera,
    cam_tf: &GlobalTransform,
    sim: &Sim,
) -> Option<Vec3> {
    let cursor = window.cursor_position()?;
    let ray = camera.viewport_to_world(cam_tf, cursor).ok()?;
    let (len, wid) = (sim.nx as f32 * sim.dx, sim.nz as f32 * sim.dx);
    let mut t = 0.0;
    while t < 80.0 {
        let p = ray.origin + *ray.direction * t;
        if p.x >= 0.0 && p.z >= 0.0 && p.x < len && p.z < wid {
            let i = ((p.x / sim.dx) as usize).min(sim.nx - 1);
            let k = ((p.z / sim.dx) as usize).min(sim.nz - 1);
            if p.y <= sim.bed[k * sim.nx + i] {
                return Some(p);
            }
        }
        t += 0.02;
    }
    None
}

/// The brush stroke in progress.
#[derive(Default)]
pub struct Stroke {
    last: Option<Vec3>,
    since: f32,
    erase_wait: f32,
    rng: Option<Rng>,
    frame: u32,
}

impl Stroke {
    fn rng(&mut self) -> &mut Rng {
        self.rng.get_or_insert_with(|| Rng::new(0x5EED_2026))
    }
}

/// A rock for the brush at `p`, with the tool's size spread, a random turn, and a random kind
/// when mixed.
fn brush_rock(river: &River, tool: &Tool, rng: &mut Rng, p: Vec3) -> Rock {
    let r = tool.radius * (1.0 + tool.variation * rng.range(-1.0, 1.0));
    let kind = if tool.mixed {
        (rng.next_u32() as usize) % river.lib.kinds.len()
    } else {
        tool.kind
    };
    let jitter = Vec2::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0)) * 0.15 * tool.radius;
    let yaw = rng.range(0.0, std::f32::consts::TAU);
    Rock::settle(
        &river.lib,
        &river.bed,
        kind,
        p.x + jitter.x,
        p.z + jitter.y,
        r.max(0.05),
        yaw,
    )
}

/// Where the cursor ray meets the pond's surface at `level`, inside its open water, and how far
/// along the ray that is.
fn pond_surface_hit(
    window: &Window,
    camera: &Camera,
    cam_tf: &GlobalTransform,
    level: f32,
    pond: &PondWater,
) -> Option<(Vec3, f32)> {
    let ray = camera
        .viewport_to_world(cam_tf, window.cursor_position()?)
        .ok()?;
    let d = *ray.direction;
    if d.y > -1e-4 {
        return None;
    }
    let t = (level - ray.origin.y) / d.y;
    let p = ray.origin + d * t;
    (t > 0.0 && pond.covers(p.x, p.z, 0.05)).then_some((p, t))
}

/// A pebble's radius for the brush: a fifth of the brush radius with the tool's spread, kept to
/// 3 to 8 cm.
fn pebble_radius(tool: &Tool, rng: &mut Rng) -> f32 {
    (tool.radius * 0.2 * (1.0 + tool.variation * rng.range(-1.0, 1.0))).clamp(0.03, 0.08)
}

/// Index of the rock X should erase at `p`: of the rocks whose footprint covers it, the highest.
fn rock_to_erase(river: &River, p: Vec3) -> Option<usize> {
    river
        .rocks
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            Vec2::new(r.pos[0] - p.x, r.pos[2] - p.z).length() < r.radius(&river.lib) + 0.1
        })
        .max_by(|a, b| a.1.pos[1].total_cmp(&b.1.pos[1]))
        .map(|(i, _)| i)
}

#[allow(clippy::too_many_arguments)]
pub fn edit(
    mut scene: Scene,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<crate::MainCamera>>,
    mut river: ResMut<River>,
    mut tool: ResMut<Tool>,
    ui: Res<UiState>,
    cli: Res<Cli>,
    frame: Option<Res<PondFrame>>,
    mut stroke: Local<Stroke>,
    mut plop_frame: Local<u32>,
    mut gizmos: Gizmos,
) {
    let dt = time.delta_secs();
    let river = &mut *river;
    stroke.frame += 1;

    // `--plop`: pebbles into the pond, so a shot can show the rings and the koi scatter. Counted
    // on the shot's own clock, from the solver's first readback (`scripted_shot`): counted from
    // startup, the plop fell seconds before the shot and its rings had faded.
    if river.gpu_steps > 0 {
        *plop_frame += 1;
    }
    if *plop_frame == cli.after / 2
        && river.gpu_steps > 0
        && let Some(f) = &frame
    {
        for (n, &[x, z, r]) in cli.plops.iter().enumerate() {
            let kind = (tool.kind + n * 5) % river.lib.kinds.len();
            scene.add_pebble(
                river,
                f.water,
                kind,
                (x, z),
                r.clamp(0.02, 0.12),
                0.4 + n as f32,
            );
        }
    }

    // `--drop` and `--spring`: scripted edits halfway to the screenshot, through the same paths.
    if stroke.frame == cli.after / 2 {
        for (n, &[x, z, r]) in cli.drops.iter().enumerate() {
            // Kinds cycle, as a mixed brush would vary them.
            let kind = (tool.kind + n * 7) % river.lib.kinds.len();
            let rock = Rock::settle(&river.lib, &river.bed, kind, x, z, r, 0.7 + n as f32 * 2.3);
            scene.add_rock(river, rock);
        }
        if !cli.springs.is_empty() {
            river
                .springs
                .extend(cli.springs.iter().map(|s| Vec2::new(s[0], s[1])));
            scene.sync_springs(river, tool.spring_rate, tool.spring_radius);
        }
    }

    if cli.scripted() {
        return;
    }
    if !ui.typing {
        if keyboard.just_pressed(KeyCode::KeyT) {
            tool.brush = match tool.brush {
                Brush::Rocks => Brush::Springs,
                Brush::Springs => Brush::Rake,
                Brush::Rake => Brush::Rocks,
            };
        }
        if keyboard.just_pressed(KeyCode::Tab) {
            tool.mixed = false;
            tool.kind = (tool.kind + 1) % river.lib.kinds.len();
        }
        if keyboard.just_pressed(KeyCode::BracketRight) {
            tool.radius = (tool.radius * 1.15).min(1.5);
        }
        if keyboard.just_pressed(KeyCode::BracketLeft) {
            tool.radius = (tool.radius / 1.15).max(0.08);
        }
        if keyboard.just_pressed(KeyCode::KeyR) {
            scene.reset(river);
            return;
        }
        if keyboard.just_pressed(KeyCode::KeyZ) && !river.rocks.is_empty() {
            let last = river.rocks.len() - 1;
            scene.remove_rock(river, last);
        }
    }

    if tool.brush == Brush::Rake {
        stroke.last = None;
        return;
    }
    let (cam, cam_tf) = *camera;
    let hit = if ui.pointer_over {
        None
    } else {
        cursor_hit(&window, cam, cam_tf, &river.sim)
    };
    // A click on the pond's open water drops a pebble there instead of painting a river rock,
    // unless the river strip is nearer along the ray.
    if tool.brush == Brush::Rocks
        && !ui.pointer_over
        && let Some(f) = &frame
        && let Some(water) = crate::pond::pond_water(&river.bed)
        && let Some((at, t)) = pond_surface_hit(&window, cam, cam_tf, f.water, &water)
        && hit.is_none_or(|h| t < h.distance(cam_tf.translation()))
    {
        let radius = pebble_radius(&tool, stroke.rng());
        gizmos.circle(
            Isometry3d::new(
                at + Vec3::Y * 0.004,
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            ),
            radius,
            Color::srgba(1.0, 0.85, 0.5, 0.8),
        );
        if mouse.just_pressed(MouseButton::Left) {
            let kind = if tool.mixed {
                (stroke.rng().next_u32() as usize) % river.lib.kinds.len()
            } else {
                tool.kind
            };
            let yaw = stroke.rng().range(0.0, std::f32::consts::TAU);
            scene.add_pebble(river, f.water, kind, (at.x, at.z), radius, yaw);
        }
        stroke.last = None;
        return;
    }
    let Some(p) = hit else {
        stroke.last = None;
        return;
    };

    // Brush outline: the rock footprint, or the disc a spring feeds.
    let (r, color) = match tool.brush {
        Brush::Rocks => (tool.radius, Color::srgba(1.0, 0.85, 0.5, 0.8)),
        Brush::Springs | Brush::Rake => (tool.spring_radius, Color::srgba(0.45, 0.8, 1.0, 0.9)),
    };
    let iso = Isometry3d::new(
        p + Vec3::Y * 0.02,
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
    );
    gizmos.circle(iso, r, color);
    for s in &river.springs {
        let y = river.bed.sample_top(s.x, s.y) + 0.03;
        gizmos.circle(
            Isometry3d::new(
                Vec3::new(s.x, y, s.y),
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            ),
            tool.spring_radius,
            Color::srgba(0.45, 0.8, 1.0, 0.9),
        );
    }

    match tool.brush {
        Brush::Rocks => {
            if mouse.pressed(MouseButton::Left) {
                let step = (tool.spacing * 2.0 * tool.radius).max(0.05);
                let place = match stroke.last {
                    None => true,
                    Some(q) => {
                        Vec2::new(p.x - q.x, p.z - q.z).length() >= step
                            || stroke.since >= STACK_EVERY
                    }
                };
                if place {
                    let rock = brush_rock(river, &tool, stroke.rng(), p);
                    scene.add_rock(river, rock);
                    stroke.last = Some(p);
                    stroke.since = 0.0;
                } else {
                    stroke.since += dt;
                }
            } else {
                stroke.last = None;
            }
            if keyboard.pressed(KeyCode::KeyX) && !ui.typing {
                stroke.erase_wait -= dt;
                if stroke.erase_wait <= 0.0 {
                    if let Some(i) = rock_to_erase(river, p) {
                        scene.remove_rock(river, i);
                    }
                    stroke.erase_wait = ERASE_EVERY;
                }
            } else {
                stroke.erase_wait = 0.0;
            }
        }
        Brush::Rake => {}
        Brush::Springs => {
            let here = Vec2::new(p.x, p.z);
            if mouse.just_pressed(MouseButton::Left) && river.springs.len() < MAX_SPRINGS {
                river.springs.push(here);
                scene.sync_springs(river, tool.spring_rate, tool.spring_radius);
            }
            if keyboard.just_pressed(KeyCode::KeyX) && !ui.typing {
                let nearest = river
                    .springs
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (i, s.distance(here)))
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((i, d)) = nearest
                    && d < tool.spring_radius + 0.5
                {
                    river.springs.swap_remove(i);
                    scene.sync_springs(river, tool.spring_rate, tool.spring_radius);
                }
            }
        }
    }
}
