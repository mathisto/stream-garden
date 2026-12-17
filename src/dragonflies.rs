//! Dragonflies and a damselfly over the pond and the river by day, the kinds a visitor sees at a
//! Japanese garden pond from late spring (docs/research/2026-12-15-dragonflies.md):
//!
//! - Shiokara-tombo (Orthetrum albistylum speciosum). Males, chalky blue-gray, are perchers: each
//!   holds a prominent tip (a lantern's jewel, a post, a stone's crown), sallies out after prey or
//!   a rival and comes back to the same perch. Females, straw yellow ("mugiwara-tombo"), come to
//!   the pond to lay eggs, hovering low and tapping the tip of the abdomen on the water, while a
//!   male may hover above to guard her.
//! - Ginyanma (Anax parthenope julius), a hawker: it patrols the water in long beats, stops to
//!   hover now and then, and comes to look at a person standing near its beat. It does not perch
//!   by day.
//! - Haguro-tombo (Atrocalopteryx atrata), a black-winged damselfly: it flutters low along the
//!   river like a butterfly and settles on stones with its wings closed over its back, flicking
//!   them open now and then.
//!
//! The models come from `tools/blender/dragonfly.py`; the rig here moves their named nodes: four
//! wings hinged at the thorax, the head, the abdomen, and two sets of legs (folded for flight,
//! gripping for a perch). Wings beat at their real 14 to 31 Hz; sampled at 60 frames a second a
//! single wing would freeze or stutter, so in flight each wing also draws faint copies at other
//! points of its stroke, which read as the blur the eye sees. The fore and hind pairs beat in
//! counterstroke while hovering and with the hind pair a quarter beat ahead in fast flight.
//!
//! Perches are found by casting rays down onto named scenery (stones, lanterns, posts) and keeping
//! the points that stand proud of their surroundings, a few objects a frame. They leave as Dusk
//! passes the middle, flying off high, and come back by day.

use bevy::{
    gltf::GltfAssetLabel,
    light::NotShadowCaster,
    mesh::{Indices, VertexAttributeValues},
    prelude::*,
};
use std::{
    collections::HashMap,
    f32::consts::{FRAC_PI_2, PI, TAU},
};

use crate::bed::{Bed, Rng};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Species {
    ShiokaraMale,
    ShiokaraFemale,
    Ginyanma,
    Haguro,
}

/// How a kind looks and flies.
pub struct Kind {
    model: &'static str,
    /// Wing beats a second in flight.
    beat: f32,
    /// Stroke amplitude, radians, from the top of the stroke to the bottom.
    stroke: f32,
    /// Cruising and top speed (m/s), and the hardest acceleration (m/s^2).
    cruise: f32,
    top: f32,
    accel: f32,
    /// Faint copies of each wing drawn in flight, for the blur.
    ghosts: usize,
    /// Height band over the water while flying (m).
    height: (f32, f32),
    /// From the model's origin (the wing roots) down to the perching feet (m).
    perch_drop: f32,
    /// How near a person may come before it flies off (m).
    flush: f32,
}

const SHIOKARA_M: Kind = Kind {
    model: "models/dragonfly/shiokara_m.glb",
    beat: 28.7,
    stroke: 1.2,
    cruise: 1.6,
    top: 4.5,
    accel: 28.0,
    ghosts: 4,
    height: (0.15, 0.8),
    perch_drop: 0.0097,
    flush: 1.0,
};
const SHIOKARA_F: Kind = Kind {
    model: "models/dragonfly/shiokara_f.glb",
    ..SHIOKARA_M
};
const GINYANMA: Kind = Kind {
    model: "models/dragonfly/ginyanma.glb",
    beat: 31.3,
    stroke: 1.15,
    cruise: 2.4,
    top: 6.0,
    accel: 32.0,
    ghosts: 4,
    height: (0.35, 1.1),
    perch_drop: 0.013,
    flush: 0.6,
};
const HAGURO: Kind = Kind {
    model: "models/dragonfly/haguro.glb",
    beat: 13.7,
    stroke: 1.9,
    cruise: 0.55,
    top: 1.6,
    accel: 6.0,
    ghosts: 2,
    height: (0.08, 0.45),
    perch_drop: 0.0079,
    flush: 0.7,
};

impl Species {
    pub fn kind(self) -> &'static Kind {
        match self {
            Species::ShiokaraMale => &SHIOKARA_M,
            Species::ShiokaraFemale => &SHIOKARA_F,
            Species::Ginyanma => &GINYANMA,
            Species::Haguro => &HAGURO,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    /// On a perch (the surface point under its feet) until the time given.
    Perched { at: Vec3, until: f32 },
    /// Flying in to land on a perch.
    Landing { at: Vec3 },
    /// Out after prey or away from a threat, fast.
    Sally { at: Vec3, until: f32 },
    /// Hovering at a point until the time given, sliding sideways now and then.
    Hover { at: Vec3, until: f32 },
    /// Flying its beat (hawkers and damselflies).
    Patrol { at: Vec3, until: f32 },
    /// Driving another dragonfly off.
    Chase { target: Entity, until: f32 },
    /// Hovering over a laying female.
    Guard { target: Entity, until: f32 },
    /// Laying eggs: hovering low and tapping the water, the next tap at `tap`.
    Lay { at: Vec3, until: f32, tap: f32 },
    /// Gone for the evening: flying off to `at`, then hidden.
    Away { at: Vec3 },
}

#[derive(Component)]
pub struct Dragonfly {
    pub species: Species,
    /// The middle of its ground, and how far from it it goes.
    home: Vec3,
    reach: f32,
    pos: Vec3,
    vel: Vec3,
    acc: Vec3,
    pub yaw: f32,
    pitch: f32,
    roll: f32,
    mode: Mode,
    /// Its perch, the one a male comes back to.
    perch: Option<Vec3>,
    /// Wing stroke phase (radians) and how fully the wings beat, 0 at rest to 1.
    stroke: f32,
    beating: f32,
    /// Where the head is turned (radians), where it is going, and when it glances next.
    head: f32,
    head_goal: f32,
    glance_at: f32,
    /// The abdomen's pitch (radians, + down) and where it is going.
    abdomen: f32,
    abdomen_goal: f32,
    /// A perched damselfly's wings opened this far (0 closed, 1 open), and when the next
    /// flick ends.
    flick: f32,
    flick_at: f32,
    /// Dusk at which it leaves for the evening.
    leave: f32,
    hidden: bool,
    phase: f32,
    rng: Rng,
}

impl Dragonfly {
    fn new(species: Species, home: Vec3, reach: f32, mut rng: Rng) -> Self {
        let k = species.kind();
        let start = home + Vec3::Y * rng.range(k.height.0, k.height.1);
        Self {
            species,
            home,
            reach,
            pos: start,
            vel: Vec3::ZERO,
            acc: Vec3::ZERO,
            yaw: rng.range(0.0, TAU),
            pitch: 0.0,
            roll: 0.0,
            mode: Mode::Hover {
                at: start,
                until: rng.range(0.5, 3.0),
            },
            perch: None,
            stroke: rng.range(0.0, TAU),
            beating: 1.0,
            head: 0.0,
            head_goal: 0.0,
            glance_at: 0.0,
            abdomen: 0.0,
            abdomen_goal: 0.0,
            flick: 0.0,
            flick_at: rng.range(2.0, 6.0),
            leave: rng.range(0.42, 0.6),
            hidden: false,
            phase: rng.range(0.0, TAU),
            rng,
        }
    }

    fn kind(&self) -> &'static Kind {
        self.species.kind()
    }

    fn perched(&self) -> bool {
        matches!(self.mode, Mode::Perched { .. })
    }

    /// Facing, in the world: the model's +X.
    fn forward(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin())
    }

    /// A point over open water within `reach` of `near` and inside its ground, at a height in
    /// the band.
    fn over_water(
        &mut self,
        world: &DragonflyWorld,
        near: Vec3,
        reach: f32,
        height: (f32, f32),
    ) -> Vec3 {
        for _ in 0..24 {
            let a = self.rng.range(0.0, TAU);
            let r = self.rng.range(0.15, 1.0) * reach;
            let (x, z) = (near.x + a.cos() * r, near.z + a.sin() * r);
            if Vec2::new(x, z).distance(self.home.xz()) > self.reach {
                continue;
            }
            if let Some(level) = world.water_at(x, z) {
                return Vec3::new(x, level + self.rng.range(height.0, height.1), z);
            }
        }
        self.home + Vec3::Y * height.1
    }

    /// Flies toward `goal`, slowing to stop there, limited by its top acceleration, as a point
    /// mass. Fast when `dart`.
    fn steer(&mut self, goal: Vec3, dart: bool, dt: f32) {
        let k = self.kind();
        let to = goal - self.pos;
        let d = to.length();
        let speed = if dart { k.top } else { k.cruise };
        // The speed from which it can still stop in the distance left.
        let stop = (2.0 * k.accel * 0.6 * d).sqrt();
        let want = if d > 1e-4 {
            to / d * speed.min(stop)
        } else {
            Vec3::ZERO
        };
        let acc = ((want - self.vel) / 0.08).clamp_length_max(k.accel);
        self.acc = acc;
        self.vel += acc * dt;
        self.pos += self.vel * dt;
    }

    /// The best free perch near home: tall tips first for a shiokara male, low stones for a
    /// damselfly.
    fn pick_perch(
        &mut self,
        perches: &Perches,
        taken: &[Vec3],
        world: &DragonflyWorld,
    ) -> Option<Vec3> {
        let mut best = None;
        let mut best_score = f32::MIN;
        for p in &perches.spots {
            let off = p.at.xz().distance(self.home.xz());
            if off > self.reach || taken.iter().any(|t| t.distance(p.at) < 0.1) {
                continue;
            }
            let rise = p.at.y - world.surface_at(p.at.x, p.at.z);
            // The river runs higher than when the perches were found: skip a drowned one.
            if rise < 0.0 {
                continue;
            }
            let score = match self.species {
                Species::Haguro => {
                    if rise > 0.45 {
                        continue;
                    }
                    -rise - off * 0.3
                }
                Species::ShiokaraMale => p.prominence * 8.0 + rise.min(1.2) - off * 0.2,
                _ => -off,
            } + self.rng.range(0.0, 0.35);
            if score > best_score {
                best_score = score;
                best = Some(p.at);
            }
        }
        best
    }
}

/// Where the water is: the river channel's surface (as the bed starts, then as the solver's
/// read-backs find it) and the pond's. Kept apart from the bed so the flight runs without it.
#[derive(Resource)]
pub struct DragonflyWorld {
    nx: usize,
    nz: usize,
    dx: f32,
    level: Vec<f32>,
    ground: Vec<f32>,
    wet: Vec<bool>,
    /// Cells in the river's channel, where water counts as open water.
    channel: Vec<bool>,
    pond: Option<crate::pond::PondWater>,
    /// Each dragonfly's home and reach: perches are only looked for near them.
    homes: Vec<(Vec3, f32)>,
}

impl DragonflyWorld {
    pub fn from_bed(bed: &Bed, pond: Option<crate::pond::PondWater>) -> Self {
        let channel: Vec<bool> = bed.across.iter().map(|a| *a <= 0.5).collect();
        let wet = (0..bed.nx * bed.nz)
            .map(|c| channel[c] && bed.initial_level[c] > bed.height[c] + 0.02)
            .collect();
        Self {
            nx: bed.nx,
            nz: bed.nz,
            dx: bed.dx,
            level: bed.initial_level.clone(),
            ground: bed.height.clone(),
            wet,
            channel,
            pond,
            homes: Vec::new(),
        }
    }

    /// Takes the river's surface from the solver's latest read-back: the bed under each cell and
    /// the water depth on it. The river runs deeper than it starts, and a dragonfly flying to
    /// the starting surface flies under the water.
    pub fn sense(&mut self, bed: &[f32], depth: &[f32]) {
        if bed.len() != self.level.len() || depth.len() != self.level.len() {
            return;
        }
        for c in 0..self.level.len() {
            self.level[c] = bed[c] + depth[c];
            self.wet[c] = self.channel[c] && depth[c] > 0.02;
        }
    }

    fn cell(&self, x: f32, z: f32) -> Option<usize> {
        let (i, j) = ((x / self.dx).floor(), (z / self.dx).floor());
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.nx && (j as usize) < self.nz)
            .then(|| j as usize * self.nx + i as usize)
    }

    /// The open water's surface at (x, z), if there is open water there.
    pub fn water_at(&self, x: f32, z: f32) -> Option<f32> {
        if let Some(p) = &self.pond
            && p.covers(x, z, 0.08)
        {
            return Some(p.level);
        }
        let c = self.cell(x, z)?;
        self.wet[c].then(|| self.level[c])
    }

    /// The water, or else the bed, under (x, z); off the strip, the pond's level or nothing.
    fn surface_at(&self, x: f32, z: f32) -> f32 {
        if let Some(w) = self.water_at(x, z) {
            return w;
        }
        match self.cell(x, z) {
            Some(c) => self.ground[c],
            None => self.pond.map(|p| p.level).unwrap_or(f32::MIN),
        }
    }
}

/// A place to perch: the surface point, and how far it stands above the surface 3 cm around it
/// (0 for a flat top).
#[derive(Clone, Copy, Debug)]
pub struct Perch {
    pub at: Vec3,
    pub prominence: f32,
}

#[derive(Resource, Default)]
pub struct Perches {
    pub spots: Vec<Perch>,
    /// The pass being built, and how far through the sources it is.
    building: Vec<Perch>,
    cursor: usize,
    /// Perches on the scenery, which is searched once.
    fixed: Vec<Perch>,
    fixed_done: bool,
    /// When the next pass may start.
    resume: f32,
}

/// Water taps from laying females, for `ripple_taps` to draw.
#[derive(Resource, Default)]
pub struct Taps(pub Vec<Vec3>);

/// The names of scenery a dragonfly may perch on.
const PERCH_ON: [&str; 9] = [
    "pond rim stone",
    "stepping stone",
    "source stone",
    "shishi-odoshi stone",
    "shishi-odoshi frame",
    "stone lantern",
    "fence post",
    "tsukubai mae-ishi",
    "bridge",
];

pub fn spawn_dragonflies(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    assets: &AssetServer,
    bed: &Bed,
    pond: Option<(Vec3, f32)>,
    pond_water: Option<crate::pond::PondWater>,
) {
    let mut world = DragonflyWorld::from_bed(bed, pond_water);
    let mut rng = Rng::new(1505);
    let mut homes: Vec<(Species, Vec3, f32)> = Vec::new();
    if let Some((center, water)) = pond {
        let c = center.with_y(water);
        homes.push((Species::ShiokaraMale, c, 2.2));
        homes.push((Species::ShiokaraMale, c, 2.2));
        homes.push((Species::ShiokaraFemale, c, 1.4));
        homes.push((Species::Ginyanma, c, 1.6));
    }
    // Along the river: a hawker's long beat, a shiokara male, and damselflies near the banks.
    let len = bed.length();
    let river = |rng: &mut Rng, lo: f32, hi: f32| -> Option<Vec3> {
        for _ in 0..4000 {
            let (x, z) = (rng.range(lo, hi), rng.range(0.0, bed.width()));
            if let Some(level) = world.water_at(x, z) {
                return Some(Vec3::new(x, level, z));
            }
        }
        None
    };
    for (species, lo, hi, reach) in [
        (Species::Ginyanma, 4.0, len - 4.0, 3.5),
        (Species::ShiokaraMale, 6.0, len - 6.0, 2.0),
        (Species::Haguro, 2.0, len * 0.4, 1.4),
        (Species::Haguro, len * 0.4, len * 0.7, 1.4),
        (Species::Haguro, len * 0.7, len - 2.0, 1.4),
    ] {
        if let Some(home) = river(&mut rng, lo, hi) {
            homes.push((species, home, reach));
        }
    }

    world.homes = homes.iter().map(|(_, h, r)| (*h, *r)).collect();
    let ring = meshes.add(Annulus::new(0.86, 1.0).mesh().resolution(40));
    for _ in 0..RINGS {
        let material = materials.add(StandardMaterial {
            base_color: Color::srgba(0.85, 0.9, 0.95, 0.0),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        });
        commands.spawn((
            Mesh3d(ring.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
            Visibility::Hidden,
            NotShadowCaster,
            TapRing {
                born: f32::MIN,
                material,
            },
            Name::new("dragonfly tap ring"),
        ));
    }

    for (species, home, reach) in homes {
        let fly = Dragonfly::new(species, home, reach, Rng::new(rng.next_u64()));
        commands.spawn((
            WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(species.kind().model))),
            Transform::from_translation(fly.pos),
            Visibility::Visible,
            fly,
            Name::new("dragonfly"),
        ));
    }
    commands.insert_resource(world);
    commands.init_resource::<Perches>();
    commands.init_resource::<Taps>();
}

/// Seconds between passes.
const PERCH_PASS_PAUSE: f32 = 6.0;

/// Finds perches: rays cast down onto the named scenery and the river's rocks within reach of
/// a dragonfly's home, keeping points that stand proud of the surface around them and above the
/// water, one object a frame. The scenery is searched once; the rocks again every few seconds,
/// so rocks the user paints become perches.
#[allow(clippy::too_many_arguments)]
pub fn find_perches(
    mut perches: ResMut<Perches>,
    world: Option<Res<DragonflyWorld>>,
    named: Query<(Entity, &Name, &GlobalTransform)>,
    rocks: Query<(Entity, &GlobalTransform), With<crate::render::RockEntity>>,
    children: Query<&Children>,
    drawn: Query<(&Mesh3d, &GlobalTransform)>,
    meshes: Res<Assets<Mesh>>,
    time: Res<Time>,
) {
    let Some(world) = world else { return };
    if time.elapsed_secs() < perches.resume {
        return;
    }
    let started = std::time::Instant::now();
    let near_home = |at: Vec3| {
        world
            .homes
            .iter()
            .any(|(h, r)| h.xz().distance(at.xz()) < r + 0.6)
    };
    let mut sources: Vec<(Entity, Vec3, bool, bool)> = Vec::new();
    if !perches.fixed_done {
        sources.extend(
            named
                .iter()
                .filter(|(_, n, g)| PERCH_ON.contains(&n.as_str()) && near_home(g.translation()))
                .map(|(e, n, g)| (e, g.translation(), n.as_str() == "stone lantern", false)),
        );
    }
    sources.extend(
        rocks
            .iter()
            .filter(|(_, g)| near_home(g.translation()))
            .map(|(e, g)| (e, g.translation(), false, true)),
    );
    sources.sort_by_key(|s| s.0);
    if perches.cursor >= sources.len() {
        // A pass is done: the scenery's perches, the rocks', and the lily pads (drawn on the
        // GPU only, so no rays).
        let mut done = std::mem::take(&mut perches.building);
        done.extend(perches.fixed.iter().copied());
        for (_, n, g) in &named {
            if n.as_str() == "lily pad" {
                done.push(Perch {
                    at: g.translation() + Vec3::Y * 0.004,
                    prominence: 0.0,
                });
            }
        }
        if done.len() != perches.spots.len() {
            info!("dragonflies: {} perches", done.len());
            let mut tips: Vec<&Perch> = done.iter().filter(|p| p.prominence > 0.0).collect();
            tips.sort_by(|a, b| b.prominence.total_cmp(&a.prominence));
            for p in tips.iter().take(12) {
                debug!("perch {:.2?} stands {:.3} m proud", p.at, p.prominence);
            }
        }
        perches.spots = done;
        // The scenery counts as searched once some of it has loaded and been found.
        perches.fixed_done |= !perches.fixed.is_empty();
        perches.cursor = 0;
        perches.resume = time.elapsed_secs() + PERCH_PASS_PAUSE;
        return;
    }
    let (source, at, lantern, rock) = sources[perches.cursor];
    perches.cursor += 1;
    // The source's upward-facing triangles in a grid seen from above, so each straight-down
    // ray tests a handful of them: Bevy's `MeshRayCast` walks every mesh in the garden for each
    // ray (150 ms a frame here), and testing every triangle of the pond lantern took 30 ms.
    let tops = Tops::new(
        std::iter::once(source)
            .chain(children.iter_descendants(source))
            .filter_map(|e| drawn.get(e).ok())
            .filter_map(|(m, g)| Some((meshes.get(&m.0)?, g.affine()))),
    );
    let mut points = vec![at.xz()];
    let rings: &[(f32, usize)] = if lantern {
        &[(0.12, 6), (0.44, 12)]
    } else {
        &[(0.12, 6), (0.25, 8)]
    };
    for &(r, n) in rings {
        points.extend((0..n).map(|k| at.xz() + Vec2::from_angle(TAU * k as f32 / n as f32) * r));
    }
    let down = |p: Vec2| tops.top(p);
    let mut found = Vec::new();
    for p in points {
        let Some((top, normal)) = down(p) else {
            continue;
        };
        if normal.y < 0.55 || top.y < world.surface_at(top.x, top.z) + 0.02 {
            continue;
        }
        let around = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
            .map(|d| down(p + d * 0.03).map(|h| h.0.y).unwrap_or(f32::MIN));
        let highest = around.iter().copied().fold(f32::MIN, f32::max);
        let prominence = (top.y - highest).max(-1.0);
        let crowded = |q: &Perch| q.at.distance(top) < 0.07;
        if prominence < -0.006
            || perches.building.iter().any(crowded)
            || perches.fixed.iter().any(crowded)
            || found.iter().any(crowded)
        {
            continue;
        }
        found.push(Perch {
            at: top,
            prominence: prominence.min(0.1),
        });
    }
    if rock {
        perches.building.extend(found);
    } else {
        perches.fixed.extend(found);
    }
    debug!(
        "find_perches: {:.2} ms",
        started.elapsed().as_secs_f64() * 1000.0
    );
}

/// A source's upward-facing triangles in world space, binned by where they lie seen from above.
struct Tops {
    tris: Vec<[Vec3; 3]>,
    cells: HashMap<(i32, i32), Vec<u32>>,
}

/// The size of a `Tops` cell, meters.
const TOPS_CELL: f32 = 0.04;

impl Tops {
    fn new<'a>(parts: impl Iterator<Item = (&'a Mesh, bevy::math::Affine3A)>) -> Self {
        let mut tris = Vec::new();
        for (mesh, affine) in parts {
            let Some(VertexAttributeValues::Float32x3(pos)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                continue;
            };
            let world: Vec<Vec3> = pos
                .iter()
                .map(|p| affine.transform_point3(Vec3::from(*p)))
                .collect();
            let index: Vec<usize> = match mesh.indices() {
                Some(Indices::U16(i)) => i.iter().map(|&i| i as usize).collect(),
                Some(Indices::U32(i)) => i.iter().map(|&i| i as usize).collect(),
                None => (0..world.len()).collect(),
            };
            for t in index.chunks_exact(3) {
                let [a, b, c] = [world[t[0]], world[t[1]], world[t[2]]];
                if (b - a).cross(c - a).y > 1e-9 {
                    tris.push([a, b, c]);
                }
            }
        }
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        let bin = |v: f32| (v / TOPS_CELL).floor() as i32;
        for (n, t) in tris.iter().enumerate() {
            let lo = t[0].min(t[1]).min(t[2]);
            let hi = t[0].max(t[1]).max(t[2]);
            for i in bin(lo.x)..=bin(hi.x) {
                for j in bin(lo.z)..=bin(hi.z) {
                    cells.entry((i, j)).or_default().push(n as u32);
                }
            }
        }
        Self { tris, cells }
    }

    /// The highest upward-facing surface over `p` and its normal.
    fn top(&self, p: Vec2) -> Option<(Vec3, Vec3)> {
        let key = (
            (p.x / TOPS_CELL).floor() as i32,
            (p.y / TOPS_CELL).floor() as i32,
        );
        let mut best: Option<(Vec3, Vec3)> = None;
        for &n in self.cells.get(&key)? {
            let [a, b, c] = self.tris[n as usize];
            // Barycentric coordinates of p in the triangle seen from above.
            let (a2, b2, c2) = (a.xz(), b.xz(), c.xz());
            let d = (b2 - a2).perp_dot(c2 - a2);
            if d.abs() < 1e-12 {
                continue;
            }
            let u = (p - a2).perp_dot(c2 - a2) / d;
            let v = (b2 - a2).perp_dot(p - a2) / d;
            if u < 0.0 || v < 0.0 || u + v > 1.0 {
                continue;
            }
            let y = a.y + (b.y - a.y) * u + (c.y - a.y) * v;
            if best.is_none_or(|(q, _)| y > q.y) {
                let normal = (b - a).cross(c - a).normalize_or_zero();
                best = Some((Vec3::new(p.x, y, p.y), normal));
            }
        }
        best
    }
}

/// What the flight needs to know of the others, taken before any of them moves.
struct Seen {
    entity: Entity,
    species: Species,
    pos: Vec3,
    perch: Option<Vec3>,
    perched: bool,
    laying: bool,
    chased_by: Option<Vec3>,
}

/// Decides and flies: perching, sallies, patrols, chases, guarding and laying; leaving at dusk.
pub fn fly(
    time: Res<Time>,
    settings: Res<crate::panel::Settings>,
    perches: Option<Res<Perches>>,
    world: Option<Res<DragonflyWorld>>,
    taps: Option<ResMut<Taps>>,
    camera: Query<&GlobalTransform, With<crate::MainCamera>>,
    mut flies: Query<(Entity, &mut Dragonfly, &mut Transform, &mut Visibility)>,
) {
    let (Some(perches), Some(world), Some(mut taps)) = (perches, world, taps) else {
        return;
    };
    let t = time.elapsed_secs();
    let dt = time.delta_secs().min(0.05);
    // The camera is a person's eye, unless it is following a dragonfly for a shot.
    let eye = camera
        .single()
        .ok()
        .map(|g| g.translation())
        .filter(|_| !following());

    let mut seen: Vec<Seen> = flies
        .iter()
        .map(|(e, f, _, _)| Seen {
            entity: e,
            species: f.species,
            pos: f.pos,
            perch: f.perch,
            perched: f.perched(),
            laying: matches!(f.mode, Mode::Lay { .. }),
            chased_by: None,
        })
        .collect();
    let chases: Vec<(Entity, Vec3)> = flies
        .iter()
        .filter_map(|(_, f, _, _)| match f.mode {
            Mode::Chase { target, .. } => Some((target, f.pos)),
            _ => None,
        })
        .collect();
    for (target, from) in chases {
        if let Some(s) = seen.iter_mut().find(|s| s.entity == target) {
            s.chased_by = Some(from);
        }
    }

    for (me, mut f, mut tf, mut vis) in &mut flies {
        let f = &mut *f;
        let k = f.kind();
        let taken: Vec<Vec3> = seen
            .iter()
            .filter(|s| s.entity != me)
            .filter_map(|s| s.perch)
            .collect();
        let chased_by = seen
            .iter()
            .find(|s| s.entity == me)
            .and_then(|s| s.chased_by);

        // The evening: off high and away, then gone; back by day.
        if settings.dusk > f.leave {
            if !matches!(f.mode, Mode::Away { .. }) {
                let a = f.rng.range(0.0, TAU);
                let at = f.home + Vec3::new(a.cos() * 18.0, 7.0, a.sin() * 18.0);
                f.mode = Mode::Away { at };
                f.perch = None;
            }
        } else if let Mode::Away { at } = f.mode
            && settings.dusk < f.leave - 0.04
        {
            f.pos = at;
            f.hidden = false;
            let (home, reach) = (f.home, f.reach);
            let next = f.over_water(&world, home, reach, k.height);
            f.mode = Mode::Patrol {
                at: next,
                until: t + 8.0,
            };
        }

        // A person close by puts it up.
        if let Some(e) = eye.filter(|e| e.distance(f.pos) < k.flush)
            && matches!(f.mode, Mode::Perched { .. } | Mode::Lay { .. })
        {
            let away = (f.pos - e).with_y(0.0).normalize_or(Vec3::X);
            let at = f.pos + away * f.rng.range(0.8, 1.6) + Vec3::Y * f.rng.range(0.2, 0.5);
            f.mode = Mode::Sally { at, until: t + 1.2 };
            if f.rng.unit() < 0.5 {
                f.perch = None;
            }
        }
        // Chased: away fast, the other way.
        if let Some(from) = chased_by
            && !matches!(f.mode, Mode::Away { .. } | Mode::Sally { .. })
        {
            let away = (f.pos - from).normalize_or(Vec3::X);
            let at = f.pos + away * 0.9 + Vec3::Y * 0.1;
            let floor = world.surface_at(at.x, at.z) + k.height.0;
            // Fleeing a chaser below lifts both every time: a ceiling keeps them near the
            // water.
            let ceiling = floor - k.height.0 + k.height.1 + CHASE_HEADROOM;
            f.mode = Mode::Sally {
                at: at.with_y(at.y.clamp(floor, ceiling)),
                until: t + 0.6,
            };
            f.perch = None;
        }

        match f.mode {
            Mode::Perched { at, until } => {
                f.vel = Vec3::ZERO;
                f.acc = Vec3::ZERO;
                f.pos = at + Vec3::Y * k.perch_drop;
                // A rival over its ground, a female laying near, or time to hunt.
                let male = f.species == Species::ShiokaraMale;
                let rival = seen.iter().find(|s| {
                    male && s.entity != me
                        && s.species == f.species
                        && !s.perched
                        && s.chased_by.is_none()
                        && s.pos.distance(f.pos) < 1.3
                });
                let female = seen
                    .iter()
                    .find(|s| male && s.laying && s.pos.distance(f.pos) < 2.2);
                if let Some(r) = rival {
                    f.mode = Mode::Chase {
                        target: r.entity,
                        until: t + f.rng.range(1.0, 2.5),
                    };
                } else if let Some(s) = female
                    && f.rng.unit() < dt * 0.4
                {
                    f.mode = Mode::Guard {
                        target: s.entity,
                        until: t + f.rng.range(4.0, 9.0),
                    };
                } else if t > until {
                    f.mode = leave_perch(f, &world, t);
                }
            }
            Mode::Landing { at } => {
                let goal = at + Vec3::Y * k.perch_drop;
                // In from a little above, the last of it slow.
                let near = f.pos.distance(goal);
                let approach = goal + Vec3::Y * (near * 0.3).min(0.12);
                f.steer(if near > 0.05 { approach } else { goal }, false, dt);
                let drowned = world.surface_at(at.x, at.z) > at.y;
                if drowned || taken.iter().any(|p| p.distance(at) < 0.1) {
                    f.perch = None;
                    f.mode = Mode::Hover {
                        at: f.pos,
                        until: t + 0.4,
                    };
                } else if near < 0.012 && f.vel.length() < 0.25 {
                    f.pos = goal;
                    f.vel = Vec3::ZERO;
                    let stay = match f.species {
                        Species::Haguro => f.rng.range(5.0, 20.0),
                        Species::ShiokaraFemale => f.rng.range(8.0, 25.0),
                        _ => f.rng.range(3.0, 16.0),
                    };
                    f.mode = Mode::Perched {
                        at,
                        until: t + stay,
                    };
                    f.flick_at = t + f.rng.range(1.5, 5.0);
                }
            }
            Mode::Sally { at, until } => {
                f.steer(at, true, dt);
                if t > until || f.pos.distance(at) < 0.04 {
                    f.mode = Mode::Hover {
                        at: f.pos,
                        until: t + f.rng.range(0.15, 0.6),
                    };
                }
            }
            Mode::Hover { mut at, until } => {
                // Now and then a quick slide sideways, as a hovering dragonfly does.
                if f.rng.unit() < dt * 1.2 {
                    let a = f.rng.range(0.0, TAU);
                    let step = Vec3::new(a.cos(), f.rng.range(-0.3, 0.3), a.sin());
                    at += step * f.rng.range(0.03, 0.12);
                    at.y = at.y.max(world.surface_at(at.x, at.z) + k.height.0);
                }
                f.steer(at, false, dt);
                f.mode = Mode::Hover { at, until };
                if t > until {
                    f.mode = next_flight(f, &perches, &taken, &world, t);
                }
            }
            Mode::Patrol { at, until } => {
                f.steer(at, false, dt);
                if f.species == Species::Haguro {
                    // A damselfly's flight wanders and bobs with its wingbeats.
                    f.pos.y += f.stroke.sin() * 0.0025;
                    let p = f.phase;
                    let wobble = Vec3::new((t * 3.1 + p).sin(), 0.0, (t * 2.3 + p).cos());
                    f.vel += wobble * 0.6 * dt;
                }
                if f.pos.distance(at) < 0.08 || t > until {
                    f.mode = next_flight(f, &perches, &taken, &world, t);
                    // Coming to look at a person standing near its beat.
                    if f.species == Species::Ginyanma
                        && let Some(e) = eye
                        && e.distance(f.pos) < 4.0
                        && f.rng.unit() < 0.2
                    {
                        let look = (f.pos - e).with_y(0.0).normalize_or(Vec3::X);
                        f.mode = Mode::Hover {
                            at: e + look * 0.75 - Vec3::Y * 0.15,
                            until: t + f.rng.range(1.0, 2.2),
                        };
                    }
                }
            }
            Mode::Chase { target, until } => match seen.iter().find(|s| s.entity == target) {
                Some(s) if t < until => {
                    let goal = s.pos + (s.pos - f.pos).normalize_or_zero() * 0.1;
                    let ceiling = world.surface_at(goal.x, goal.z) + k.height.1 + CHASE_HEADROOM;
                    f.steer(goal.with_y(goal.y.min(ceiling)), true, dt);
                }
                _ => f.mode = next_flight(f, &perches, &taken, &world, t),
            },
            Mode::Guard { target, until } => match seen.iter().find(|s| s.entity == target) {
                Some(s) if t < until && s.laying => {
                    let off = (f.pos - s.pos).with_y(0.0).normalize_or_zero() * 0.15;
                    f.steer(s.pos + Vec3::Y * 0.32 + off, false, dt);
                }
                _ => f.mode = next_flight(f, &perches, &taken, &world, t),
            },
            Mode::Lay {
                mut at,
                until,
                mut tap,
            } => {
                // Low over the water; each tap a dip of the body and the abdomen to the surface.
                let level = world.water_at(at.x, at.z).unwrap_or(at.y - 0.085);
                let c = ((t - (tap - 0.22)) / 0.22).clamp(0.0, 1.0);
                let dip = (c * PI).sin();
                f.steer(at.with_y(level + 0.085 - 0.06 * dip), false, dt);
                f.abdomen_goal = 0.75 * dip;
                if t > tap {
                    let tip = f.pos - f.forward() * 0.04;
                    taps.0.push(tip.with_y(level));
                    tap = t + f.rng.range(0.45, 0.9);
                    let a = f.rng.range(0.0, TAU);
                    let next = at + Vec3::new(a.cos(), 0.0, a.sin()) * f.rng.range(0.03, 0.12);
                    if world.water_at(next.x, next.z).is_some()
                        && next.xz().distance(f.home.xz()) < f.reach
                    {
                        at = next;
                    }
                }
                f.mode = Mode::Lay { at, until, tap };
                if t > until {
                    f.abdomen_goal = 0.0;
                    f.mode = next_flight(f, &perches, &taken, &world, t);
                }
            }
            Mode::Away { at } => {
                if f.hidden {
                    f.pos = at;
                } else {
                    f.steer(at, false, dt);
                    if f.pos.distance(at) < 0.5 {
                        f.hidden = true;
                    }
                }
            }
        }

        // Keep above the water and the bed.
        if !f.perched() {
            let mut floor = world.surface_at(f.pos.x, f.pos.z) + 0.03;
            // Down onto a perch that stands only just clear of the water.
            if let Mode::Landing { at } = f.mode {
                floor = floor.min(at.y + k.perch_drop);
            }
            if f.pos.y < floor {
                f.pos.y = floor;
                f.vel.y = f.vel.y.max(0.0);
            }
        }

        orient(f, eye, dt);
        animate_parts(f, t, dt);

        let hover = if f.perched() || f.vel.length() > 0.3 {
            Vec3::ZERO
        } else {
            let p = f.phase;
            Vec3::new(
                (t * 5.3 + p).sin(),
                (t * 7.1 + p).sin(),
                (t * 4.7 + p).cos(),
            ) * 0.0025
        };
        tf.translation = f.pos + hover;
        tf.rotation = Quat::from_rotation_y(f.yaw)
            * Quat::from_rotation_z(f.pitch)
            * Quat::from_rotation_x(f.roll);
        *vis = if f.hidden {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
    }
}

/// Off its perch when its time there is up: a female to lay, a damselfly to flutter on, a male
/// out after something it saw.
fn leave_perch(f: &mut Dragonfly, world: &DragonflyWorld, t: f32) -> Mode {
    let k = f.kind();
    let (home, reach) = (f.home, f.reach);
    if f.species == Species::ShiokaraFemale && f.rng.unit() < 0.6 {
        let at = f.over_water(world, home, 1.2, (0.085, 0.085));
        return Mode::Lay {
            at,
            until: t + f.rng.range(10.0, 22.0),
            tap: t + 0.6,
        };
    }
    if f.species == Species::Haguro {
        let at = f.over_water(world, home, reach, k.height);
        f.perch = None;
        return Mode::Patrol {
            at,
            until: t + f.rng.range(3.0, 9.0),
        };
    }
    let a = f.rng.range(0.0, TAU);
    let r = f.rng.range(0.4, 1.3);
    let at = f.pos + Vec3::new(a.cos() * r, f.rng.range(0.1, 0.6), a.sin() * r);
    let floor = world.surface_at(at.x, at.z) + 0.15;
    if f.rng.unit() < 0.15 {
        f.perch = None;
    }
    Mode::Sally {
        at: at.with_y(at.y.max(floor)),
        until: t + f.rng.range(0.5, 1.2),
    }
}

/// After a flight ends: perchers go to their perch (or find one), hawkers fly on, damselflies
/// settle now and then.
fn next_flight(
    f: &mut Dragonfly,
    perches: &Perches,
    taken: &[Vec3],
    world: &DragonflyWorld,
    t: f32,
) -> Mode {
    let k = f.kind();
    let (home, reach) = (f.home, f.reach);
    match f.species {
        Species::ShiokaraMale | Species::ShiokaraFemale => {
            if f.perch.is_none() {
                f.perch = f.pick_perch(perches, taken, world);
            }
            match f.perch {
                Some(at) => Mode::Landing { at },
                None => Mode::Hover {
                    at: f.over_water(world, home, reach, k.height),
                    until: t + f.rng.range(0.8, 3.0),
                },
            }
        }
        Species::Ginyanma => {
            if f.rng.unit() < 0.25 {
                return Mode::Hover {
                    at: f.pos,
                    until: t + f.rng.range(0.6, 2.5),
                };
            }
            // On along its beat: the next point mostly ahead, so it sweeps rather than zigzags.
            let ahead = f.vel.with_y(0.0).normalize_or(f.forward());
            let mut best = home + Vec3::Y * k.height.1;
            let mut score = f32::MIN;
            for _ in 0..6 {
                let p = f.over_water(world, home, reach, k.height);
                let s =
                    (p - f.pos).with_y(0.0).normalize_or_zero().dot(ahead) + f.rng.range(0.0, 0.8);
                if s > score {
                    score = s;
                    best = p;
                }
            }
            Mode::Patrol {
                at: best,
                until: t + 5.0,
            }
        }
        Species::Haguro => {
            if f.rng.unit() < 0.45
                && let Some(at) = f.pick_perch(perches, taken, world)
            {
                f.perch = Some(at);
                return Mode::Landing { at };
            }
            let near = f.pos;
            Mode::Patrol {
                at: f.over_water(world, near, 0.9, k.height),
                until: t + f.rng.range(1.5, 4.0),
            }
        }
    }
}

/// Turns the body: into its flight when fast, banked into turns and pitched by its
/// acceleration; while hovering a ginyanma turns on the spot to watch a person near.
fn orient(f: &mut Dragonfly, eye: Option<Vec3>, dt: f32) {
    let ease = (dt * 10.0).min(1.0);
    if f.perched() {
        f.roll -= f.roll * ease;
        f.pitch -= f.pitch * ease;
        return;
    }
    let flat = f.vel.with_y(0.0);
    let speed = flat.length();
    let want = if speed > 0.3 {
        Some(f32::atan2(-flat.z, flat.x))
    } else if let (Mode::Hover { .. }, Some(e), Species::Ginyanma) = (f.mode, eye, f.species) {
        let to = (e - f.pos).with_y(0.0);
        (to.length() < 2.0).then(|| f32::atan2(-to.z, to.x))
    } else {
        None
    };
    if let Some(want) = want {
        let turn = (want - f.yaw + PI).rem_euclid(TAU) - PI;
        let rate = 14.0 * dt;
        f.yaw += turn.clamp(-rate, rate);
    }
    let fwd = f.forward();
    let side = Vec3::new(f.yaw.sin(), 0.0, f.yaw.cos());
    let g = 9.81;
    let roll = (f.acc.dot(side) / g).atan().clamp(-1.0, 1.0);
    let climb = f32::atan2(f.vel.y, speed.max(0.2)) * 0.5;
    let pitch = 0.06 - 0.5 * (f.acc.dot(fwd) / g).atan() + climb;
    f.roll += (roll - f.roll) * ease;
    f.pitch += (pitch.clamp(-0.7, 0.7) - f.pitch) * ease;
}

/// The wings' stroke, the head's glances, the abdomen and the damselfly's flicks.
fn animate_parts(f: &mut Dragonfly, t: f32, dt: f32) {
    let k = f.kind();
    let flying = !f.perched();
    let (to, rate) = if flying { (1.0, 30.0) } else { (0.0, 9.0) };
    f.beating += (to - f.beating) * (dt * rate).min(1.0);
    if f.beating > 0.01 {
        let quicken = 0.95 + 0.1 * f.vel.length() / k.top;
        f.stroke = (f.stroke + TAU * k.beat * quicken * dt).rem_euclid(TAU);
    }
    // The head: still, then a quick turn to something seen.
    if t > f.glance_at {
        let r = if f.perched() { 0.6 } else { 0.25 };
        f.head_goal = f.rng.range(-r, r);
        f.glance_at = t + f.rng.range(0.3, 1.8);
    }
    f.head += (f.head_goal - f.head) * (dt * 25.0).min(1.0);
    // A perched male holds its abdomen a little raised; it flies level.
    if !matches!(f.mode, Mode::Lay { .. }) {
        f.abdomen_goal = match (f.perched(), f.species) {
            (true, Species::ShiokaraMale) => -0.18,
            (true, _) => -0.05,
            _ => 0.04,
        };
    }
    f.abdomen += (f.abdomen_goal - f.abdomen) * (dt * 14.0).min(1.0);
    // A settled damselfly opens and closes its wings now and then, over 0.9 s.
    if f.species == Species::Haguro && f.perched() {
        if t > f.flick_at {
            f.flick_at = t + f.rng.range(2.0, 7.0);
        }
        let c = 1.0 - (f.flick_at - t) / 0.9;
        f.flick = if (0.0..1.0).contains(&c) {
            (c * PI).sin()
        } else {
            0.0
        };
    } else {
        f.flick = 0.0;
    }
}

/// A part of the model the rig moves: its entity and the pose it was exported in.
#[derive(Clone, Copy)]
struct Part {
    entity: Entity,
    rest: Transform,
}

/// The model's moving parts, found once its scene has spawned.
#[derive(Component)]
pub struct Rig {
    /// Fore +Z, fore -Z, hind +Z, hind -Z.
    wings: [Part; 4],
    /// Faint copies of each wing for the blur in flight: (wing, copy number, entity).
    ghosts: Vec<(usize, usize, Entity)>,
    head: Option<Part>,
    abdomen: Option<Part>,
    legs_flight: Option<Entity>,
    legs_perch: Option<Entity>,
}

const WING_NODES: [&str; 4] = ["fore_pz", "fore_nz", "hind_pz", "hind_nz"];
const OTHER_NODES: [&str; 4] = ["head", "abdomen", "legs_flight", "legs_perch"];

/// Finds the named nodes once a dragonfly's scene has spawned, and adds the ghost wings.
#[allow(clippy::too_many_arguments)]
pub fn rig_up(
    mut commands: Commands,
    flies: Query<(Entity, &Dragonfly), Without<Rig>>,
    children: Query<&Children>,
    names: Query<&Name>,
    transforms: Query<&Transform>,
    parents: Query<&ChildOf>,
    parts: Query<(&Mesh3d, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (root, f) in &flies {
        let mut found: HashMap<&'static str, Entity> = HashMap::new();
        for e in children.iter_descendants(root) {
            let Ok(name) = names.get(e) else { continue };
            if let Some(want) = WING_NODES
                .iter()
                .chain(&OTHER_NODES)
                .find(|w| **w == name.as_str())
            {
                found.insert(want, e);
            }
        }
        if WING_NODES.iter().any(|w| !found.contains_key(w)) {
            continue;
        }
        let part = |e: Entity| Part {
            entity: e,
            rest: transforms.get(e).copied().unwrap_or_default(),
        };
        let wings = WING_NODES.map(|w| part(found[w]));
        let mut ghosts = Vec::new();
        let mut faint: HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>> =
            HashMap::new();
        for (i, w) in wings.iter().enumerate() {
            let Ok(parent) = parents.get(w.entity) else {
                continue;
            };
            for g in 0..f.kind().ghosts {
                let ghost = commands
                    .spawn((w.rest, Visibility::Hidden, ChildOf(parent.parent())))
                    .id();
                for c in children.iter_descendants(w.entity) {
                    let Ok((mesh, mat)) = parts.get(c) else {
                        continue;
                    };
                    let material = faint
                        .entry(mat.0.id())
                        .or_insert_with(|| {
                            let mut m = materials.get(&mat.0).cloned().unwrap_or_default();
                            let a = m.base_color.alpha();
                            m.base_color.set_alpha(a * 0.3);
                            m.alpha_mode = AlphaMode::Blend;
                            materials.add(m)
                        })
                        .clone();
                    commands.spawn((
                        Mesh3d(mesh.0.clone()),
                        MeshMaterial3d(material),
                        transforms.get(c).copied().unwrap_or_default(),
                        NotShadowCaster,
                        ChildOf(ghost),
                    ));
                }
                ghosts.push((i, g, ghost));
            }
        }
        commands.entity(root).insert(Rig {
            wings,
            ghosts,
            head: found.get("head").map(|&e| part(e)),
            abdomen: found.get("abdomen").map(|&e| part(e)),
            legs_flight: found.get("legs_flight").copied(),
            legs_perch: found.get("legs_perch").copied(),
        });
    }
}

/// A wing's turn about its hinge: raised by `lift` (radians, + up), twisted by `twist` (+ leading
/// edge up) and swept by `sweep` (+ forward). `side` is +1 for the +Z wings.
fn wing_turn(side: f32, lift: f32, twist: f32, sweep: f32) -> Quat {
    Quat::from_rotation_y(sweep * side)
        * Quat::from_rotation_x(-lift * side)
        * Quat::from_rotation_z(twist)
}

/// Where a wing is in its stroke at phase `phi`: lift and twist.
fn stroke_at(k: &Kind, phi: f32) -> (f32, f32) {
    let lift = 0.12 + 0.5 * k.stroke * phi.cos();
    // Pitched down through the downstroke, up through the upstroke.
    let twist = -0.45 * phi.sin();
    (lift, twist)
}

/// A wing at rest: lift, twist, sweep and fold. A dragonfly's lie flat and a little forward and
/// down. A damselfly's stand up together and fold back (+, radians, about the hinge's Z) to lie
/// over the abdomen about 30 degrees above it, parting by `flick`.
fn rest_pose(species: Species, fore: bool, flick: f32) -> (f32, f32, f32, f32) {
    match species {
        Species::Haguro => (1.48 - 0.75 * flick, 0.0, -0.08, 1.05),
        _ => (-0.08, 0.0, if fore { 0.2 } else { 0.06 }, 0.0),
    }
}

/// Poses each dragonfly's wings, head, abdomen and legs.
pub fn pose(
    flies: Query<(&Dragonfly, &Rig)>,
    mut transforms: Query<&mut Transform, Without<Dragonfly>>,
    mut visibility: Query<&mut Visibility, Without<Dragonfly>>,
) {
    for (f, rig) in &flies {
        let k = f.kind();
        let speed = (f.vel.length() / k.cruise).clamp(0.0, 1.0);
        // Hind wings: a dragonfly's counterstroke while hovering and run a quarter beat ahead
        // in fast flight; a damselfly's beat nearly with the fore wings, a little ahead.
        let lag = match f.species {
            Species::Haguro => 0.2 * PI,
            _ => PI + (FRAC_PI_2 - PI) * speed,
        };
        let b = f.beating;
        let turn = |i: usize, phi: f32| {
            let side = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
            let (lift, twist) = stroke_at(k, phi);
            let (r_lift, r_twist, r_sweep, r_fold) = rest_pose(f.species, i < 2, f.flick);
            rig.wings[i].rest.rotation
                * Quat::from_rotation_z(r_fold * (1.0 - b))
                * wing_turn(
                    side,
                    r_lift + (lift - r_lift) * b,
                    r_twist + (twist - r_twist) * b,
                    r_sweep * (1.0 - b),
                )
        };
        let phase = |i: usize| f.stroke + if i >= 2 { lag } else { 0.0 };
        for (i, w) in rig.wings.iter().enumerate() {
            if let Ok(mut tf) = transforms.get_mut(w.entity) {
                tf.rotation = turn(i, phase(i));
            }
        }
        let show_ghosts = b > 0.6 && !f.hidden;
        for &(i, g, e) in &rig.ghosts {
            let spread = TAU * (g + 1) as f32 / (k.ghosts + 1) as f32;
            if let Ok(mut tf) = transforms.get_mut(e) {
                tf.rotation = turn(i, phase(i) + spread);
            }
            if let Ok(mut v) = visibility.get_mut(e) {
                *v = if show_ghosts {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
        }
        if let Some(h) = rig.head
            && let Ok(mut tf) = transforms.get_mut(h.entity)
        {
            tf.rotation = h.rest.rotation * Quat::from_rotation_y(f.head);
        }
        if let Some(a) = rig.abdomen
            && let Ok(mut tf) = transforms.get_mut(a.entity)
        {
            tf.rotation = a.rest.rotation * Quat::from_rotation_z(-f.abdomen);
        }
        let perched = b < 0.5;
        for (legs, show) in [(rig.legs_flight, !perched), (rig.legs_perch, perched)] {
            if let Some(e) = legs
                && let Ok(mut v) = visibility.get_mut(e)
            {
                *v = if show {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
        }
    }
}

/// How far above its usual flying band (m) a chase may climb.
const CHASE_HEADROOM: f32 = 0.6;

/// Rings kept for the taps of laying females.
const RINGS: usize = 12;
/// How long a tap's ring spreads, and how wide it gets (m).
const RING_LIFE: f32 = 1.3;
const RING_SIZE: f32 = 0.11;

#[derive(Component)]
pub struct TapRing {
    born: f32,
    material: Handle<StandardMaterial>,
}

/// Draws each tap as a ring that spreads and fades, reusing the oldest ring.
pub fn ripple_taps(
    time: Res<Time>,
    taps: Option<ResMut<Taps>>,
    mut rings: Query<(&mut TapRing, &mut Transform, &mut Visibility)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let t = time.elapsed_secs();
    if let Some(mut taps) = taps {
        for at in taps.0.drain(..) {
            if let Some((mut ring, mut tf, _)) = rings
                .iter_mut()
                .min_by(|a, b| a.0.born.total_cmp(&b.0.born))
            {
                ring.born = t;
                tf.translation = at + Vec3::Y * 0.002;
            }
        }
    }
    for (ring, mut tf, mut vis) in &mut rings {
        let f = (t - ring.born) / RING_LIFE;
        if !(0.0..1.0).contains(&f) {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Visible;
        let r = 0.004 + RING_SIZE * (1.0 - (1.0 - f).powi(2));
        tf.scale = Vec3::new(r, r, 1.0);
        if let Some(mut m) = materials.get_mut(&ring.material) {
            m.base_color
                .set_alpha(0.4 * (1.0 - f) * (f * 10.0).min(1.0));
        }
    }
}

/// Whether `--follow-dragonfly` is on the command line.
fn following() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::args().any(|a| a == "--follow-dragonfly"))
}

/// `--follow-dragonfly N` (a development aid, read from the command line here): the camera
/// holds 22 cm beside dragonfly N, a little above and behind it, looking at it, so shots can
/// judge the model and the wings in flight.
pub fn follow(
    mut which: Local<Option<Option<usize>>>,
    flies: Query<(&Dragonfly, &GlobalTransform)>,
    mut camera: Query<&mut Transform, With<crate::MainCamera>>,
) {
    let n = *which.get_or_insert_with(|| {
        let args: Vec<String> = std::env::args().collect();
        args.iter()
            .position(|a| a == "--follow-dragonfly")
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse().ok())
    });
    let Some(n) = n else { return };
    let Some((f, at)) = flies.iter().nth(n) else {
        return;
    };
    let Ok(mut cam) = camera.single_mut() else {
        return;
    };
    let at = at.translation();
    debug!("following {n}: {:?} {:?} at {at:.2}", f.species, f.mode);
    let side = Quat::from_rotation_y(f.yaw) * Vec3::new(-0.08, 0.0, 0.2);
    let eye = at + side + Vec3::Y * 0.06;
    *cam = Transform::from_translation(eye).looking_at(at, Vec3::Y);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    /// Flat water 1 m up everywhere on a 32 m square.
    fn lake() -> DragonflyWorld {
        let n = 64;
        DragonflyWorld {
            nx: n,
            nz: n,
            dx: 0.5,
            level: vec![1.0; n * n],
            ground: vec![0.6; n * n],
            wet: vec![true; n * n],
            channel: vec![true; n * n],
            pond: None,
            homes: Vec::new(),
        }
    }

    fn app(perches: Vec<Perch>) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
                1.0 / 60.0,
            )))
            .insert_resource(crate::panel::Settings::default())
            .insert_resource(lake())
            .insert_resource(Perches {
                spots: perches,
                ..default()
            })
            .insert_resource(Taps::default())
            .add_systems(Update, fly);
        app
    }

    fn run(app: &mut App, id: Entity, seconds: f32) -> Vec<(Vec3, bool)> {
        let mut path = Vec::new();
        for _ in 0..(seconds * 60.0) as usize {
            app.update();
            let f = app.world().get::<Dragonfly>(id).unwrap();
            path.push((f.pos, f.perched()));
        }
        path
    }

    /// A shiokara male holds a perch, sallies out and comes back to it, and never flies into
    /// the water or far from home.
    #[test]
    fn a_percher_sallies_and_comes_back() {
        let home = Vec3::new(8.0, 1.0, 8.0);
        let perch = Perch {
            at: Vec3::new(8.3, 1.35, 8.1),
            prominence: 0.05,
        };
        let mut app = app(vec![perch]);
        let id = app
            .world_mut()
            .spawn((
                Transform::default(),
                Visibility::Visible,
                Dragonfly::new(Species::ShiokaraMale, home, 2.0, Rng::new(7)),
            ))
            .id();
        let path = run(&mut app, id, 90.0);
        let share = path.iter().filter(|p| p.1).count() as f32 / path.len() as f32;
        let landings = path.windows(2).filter(|w| !w[0].1 && w[1].1).count();
        let seat = perch.at + Vec3::Y * SHIOKARA_M.perch_drop;
        let on_perch = path
            .iter()
            .filter(|p| p.1)
            .all(|p| p.0.distance(seat) < 0.002);
        let low = path.iter().map(|p| p.0.y).fold(f32::MAX, f32::min);
        let far = path
            .iter()
            .map(|p| p.0.xz().distance(home.xz()))
            .fold(0.0, f32::max);
        println!("perched {share:.2}, landings {landings}, lowest {low:.3}, farthest {far:.2}");
        assert!(share > 0.5, "mostly on its perch: {share}");
        assert!(landings >= 3, "out and back again and again: {landings}");
        assert!(on_perch, "always back on the same perch");
        assert!(low >= 1.03 - 1e-3, "never into the water: {low}");
        assert!(far < 2.0 + 1.4, "stays near home: {far}");
    }

    /// Two shiokara males on one pond chase each other off and on, and never climb far above
    /// the water doing it.
    #[test]
    fn rivals_stay_near_the_water() {
        let home = Vec3::new(8.0, 1.0, 8.0);
        let perches = vec![
            Perch {
                at: Vec3::new(8.3, 1.35, 8.1),
                prominence: 0.05,
            },
            Perch {
                at: Vec3::new(7.6, 1.3, 7.8),
                prominence: 0.05,
            },
        ];
        let mut app = app(perches);
        let ids: Vec<Entity> = (0..2)
            .map(|n| {
                app.world_mut()
                    .spawn((
                        Transform::default(),
                        Visibility::Visible,
                        Dragonfly::new(Species::ShiokaraMale, home, 1.5, Rng::new(11 + n)),
                    ))
                    .id()
            })
            .collect();
        let (mut high, mut chases) = (f32::MIN, 0);
        for _ in 0..(120.0 * 60.0) as usize {
            app.update();
            for &id in &ids {
                let f = app.world().get::<Dragonfly>(id).unwrap();
                high = high.max(f.pos.y);
                chases += matches!(f.mode, Mode::Chase { .. }) as usize;
            }
        }
        println!("highest {high:.2}, chasing frames {chases}");
        assert!(chases > 0, "they meet");
        assert!(
            high < 1.0 + SHIOKARA_M.height.1 + CHASE_HEADROOM + 0.15,
            "stays near the water: {high}"
        );
    }

    /// A ginyanma patrols: always flying, quick, inside its ground and its height band.
    #[test]
    fn a_hawker_patrols_its_beat() {
        let home = Vec3::new(8.0, 1.0, 8.0);
        let mut app = app(Vec::new());
        let id = app
            .world_mut()
            .spawn((
                Transform::default(),
                Visibility::Visible,
                Dragonfly::new(Species::Ginyanma, home, 3.0, Rng::new(3)),
            ))
            .id();
        let path = run(&mut app, id, 60.0);
        let speeds: Vec<f32> = path
            .windows(2)
            .map(|w| w[0].0.distance(w[1].0) * 60.0)
            .collect();
        let moving = speeds.iter().filter(|&&v| v > 0.5).count() as f32 / speeds.len() as f32;
        let fastest = speeds.iter().copied().fold(0.0, f32::max);
        let far = path
            .iter()
            .map(|p| p.0.xz().distance(home.xz()))
            .fold(0.0, f32::max);
        let (lo, hi) = path.iter().fold((f32::MAX, f32::MIN), |(l, h), p| {
            (l.min(p.0.y), h.max(p.0.y))
        });
        println!(
            "moving {moving:.2}, fastest {fastest:.2}, farthest {far:.2}, height {lo:.2}..{hi:.2}"
        );
        assert!(path.iter().all(|p| !p.1), "never perches");
        assert!(moving > 0.5, "mostly on the move: {moving}");
        assert!(fastest > 1.5 && fastest < GINYANMA.top + 0.5, "{fastest}");
        assert!(far < 3.0 + 0.6, "inside its ground: {far}");
        assert!(
            lo > 1.0 + 0.2 && hi < 1.0 + GINYANMA.height.1 + 0.25,
            "{lo}..{hi}"
        );
    }

    /// A shiokara female laying taps the water every half second or so.
    #[test]
    fn a_female_taps_the_water() {
        let home = Vec3::new(8.0, 1.0, 8.0);
        let mut app = app(Vec::new());
        let mut f = Dragonfly::new(Species::ShiokaraFemale, home, 1.5, Rng::new(11));
        f.mode = Mode::Lay {
            at: home.with_y(1.085),
            until: 20.0,
            tap: 0.6,
        };
        app.world_mut()
            .spawn((Transform::default(), Visibility::Visible, f));
        let mut taps = 0;
        for _ in 0..60 * 15 {
            app.update();
            taps += app.world_mut().resource_mut::<Taps>().0.drain(..).count();
        }
        println!("taps in 15 s: {taps}");
        assert!((14..=34).contains(&taps), "taps: {taps}");
    }

    /// The wing stroke's amplitude, and the hinge turns: lift raises both tips, sweep moves
    /// both forward.
    #[test]
    fn wings_stroke_and_rest() {
        let (top, _) = stroke_at(&SHIOKARA_M, 0.0);
        let (bottom, _) = stroke_at(&SHIOKARA_M, PI);
        assert!((top - bottom - SHIOKARA_M.stroke).abs() < 1e-4);
        // A damselfly's closed wings lie back over the abdomen and above it.
        for (side, span) in [(1.0, Vec3::Z), (-1.0, Vec3::NEG_Z)] {
            let (lift, twist, sweep, fold) = rest_pose(Species::Haguro, true, 0.0);
            let tip = Quat::from_rotation_z(fold) * wing_turn(side, lift, twist, sweep) * span;
            assert!(tip.x < -0.75 && tip.y > 0.35 && tip.z.abs() < 0.15, "{tip}");
        }
        assert!((wing_turn(1.0, 0.5, 0.0, 0.0) * Vec3::Z).y > 0.4);
        assert!((wing_turn(-1.0, 0.5, 0.0, 0.0) * Vec3::NEG_Z).y > 0.4);
        assert!((wing_turn(1.0, 0.0, 0.0, 0.3) * Vec3::Z).x > 0.2);
        assert!((wing_turn(-1.0, 0.0, 0.0, 0.3) * Vec3::NEG_Z).x > 0.2);
        // Twist raises the leading edge on both sides.
        assert!((wing_turn(1.0, 0.0, 0.3, 0.0) * Vec3::X).y > 0.2);
        assert!((wing_turn(-1.0, 0.0, 0.3, 0.0) * Vec3::X).y > 0.2);
    }
}
