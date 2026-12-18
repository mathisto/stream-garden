//! Stream Garden: a mountain stream simulated as shallow water, flowing past photo-scanned rocks, with
//! sound that follows the flow.
//!
//! Controls: WASD walks (shift is brisk), the right mouse button turns your head, E sits on a bench
//! you stand near, C kneels (C or W rises), F swaps to the free camera (right mouse + WASD/QE flies,
//! shift is faster) and back. Hold the left mouse button to paint
//! rocks (they stack where the brush rests); hold X to erase, Z undoes the last rock, T cycles
//! to the spring brush and the rake, Tab picks a rock, [ and ] size it. R resets the rocks and springs, P pauses
//! the water, H hides the settings panel, O enters photo mode (`photo.rs`), 1-3 jump to the reference cameras, F12 saves a
//! screenshot to shots/.
//!
//! The water runs on the GPU (`gpu.rs`, `assets/shaders/swe.wgsl`); the CPU solver in `sim.rs`
//! is the reference it is checked against.
//!
//! Headless checks:
//! * `stream-garden --cam 1 --shot shots/cam1.png` renders, saves and exits;
//! * `stream-garden --gpu-check` runs the GPU and CPU solvers from one state and compares them;
//! * `stream-garden --bench 40` runs 40 substeps a frame and reports the frame time;
//! * `stream-garden --drop X,Z,R` drops a rock of radius R at (X, Z) halfway through a scripted shot (repeat
//!   it for more; each lands on the ones before it), and `--spring X,Z` places a spring there;
//! * `stream-garden --rake U0,V0,U1,V1` rakes a stroke across the dry garden's gravel (meters along and
//!   across its bed) halfway through a scripted shot, and `--prints U0,V0,U1,V1` walks a line of
//!   footprints across it;
//! * `stream-garden --walk X0,Z0,X1,Z1` walks that line from the first frame of a scripted shot, and `--pose
//!   stand|sit|kneel` starts in that posture at `--view` (see `walk.rs`);
//! * `stream-garden --audio-check --cam 3` lists every positioned sound and its level from that camera;
//! * `stream-garden --stats` prints flow statistics from the CPU solver and exits.

mod aa;
mod audio;
mod audit;
mod backdrop;
mod bed;
mod body;
mod bodysurf;
mod blood;
mod caustics;
mod chime;
mod cloth;
mod duel;
mod clouds;
mod dragonflies;
mod edging;
mod edit;
mod fallen;
mod fireflies;
mod gpu;
mod grass;
mod gravel;
mod grit;
mod guest;
mod highlight;
mod katana;
mod kimono;
mod koi;
mod koi_mesh;
mod koi_rig;
mod lily;
mod mist;
mod moon;
mod needles;
mod panel;
mod photo;
mod petals;
mod pond;
mod ragdoll;
mod rain;
mod reflect;
mod relief;
mod render;
mod ripple;
mod river_cas;
mod river_mv;
mod rocks;
mod scenery;
mod seasons;
mod shishi;
mod sim;
mod slab;
mod stain;
mod snowfall;
mod solari;
mod stars;
mod steps;
mod susuki;
mod tour;
mod trees;
mod tsukimi;
mod wade;
mod walk;
mod wet;
mod wind;
mod yozakura;

use std::path::PathBuf;
use std::time::Instant;

use bevy::{
    camera::Exposure,
    camera_controller::free_camera::{FreeCamera, FreeCameraPlugin},
    core_pipeline::tonemapping::Tonemapping,
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    light::{
        Atmosphere, AtmosphereEnvironmentMapLight, SunDisk, atmosphere::ScatteringMedium,
        light_consts::lux,
    },
    pbr::{AtmosphereSettings, DistanceFog, FogFalloff, MaterialPlugin, ScreenSpaceTransmission},
    post_process::bloom::Bloom,
    prelude::*,
    render::{
        gpu_readback::{ReadbackComplete, ReadbackOnce},
        storage::ShaderBuffer,
        view::screenshot::{Screenshot, save_to_disk},
    },
    window::PresentMode,
};
use bevy_egui::{EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass, PrimaryEguiContext};
use bevy_seedling::{
    context::SampleRate,
    node::AudioState,
    prelude::*,
    prelude::{PeakMeterNode, PeakMeterState},
};

use bed::Bed;
use gpu::{GpuWater, GpuWaterPlugin};
use panel::{Settings, UiState};
use render::{RockMaterials, WaterMaterial};
use rocks::{Rock, RockLibrary};
use sim::{Inflow, Sim};

pub const SEED: u64 = 12;
/// Simulation substeps per fixed tick (fixed ticks run at 60 Hz).
const SUBSTEPS: usize = 2;
pub(crate) const SUB_DT: f32 = 1.0 / 120.0;
/// Seconds of simulated time run before the first frame, so the river starts settled. Measured
/// 2026-12-12 on the CPU solver: the pools go on filling until about 45 s, when the outflow
/// reaches the 533 L/s coming in and the volume holds at 19.3 m3.
const WARMUP_SECONDS: f32 = 50.0;
const WARMUP_STEPS: u32 = (WARMUP_SECONDS / SUB_DT) as u32;
/// Seconds between state read-backs from the GPU (sound and HUD only need a few a second).
const READBACK_EVERY: f32 = 0.1;

#[derive(Resource)]
pub struct River {
    bed: Bed,
    lib: RockLibrary,
    rocks: Vec<Rock>,
    /// The entity drawing each rock, in the same order as `rocks`.
    rock_entities: Vec<Entity>,
    /// Spring positions (x, z).
    springs: Vec<Vec2>,
    /// The CPU's copy of the water, refreshed from the GPU a few times a second.
    sim: Sim,
    /// Substeps the GPU had run at the last read-back.
    gpu_steps: u64,
    emitters_placed: bool,
    paused: bool,
    /// Seconds until emitters are re-placed after a rock change.
    respot_in: Option<f32>,
}

#[derive(Resource, Default)]
struct Cli {
    cam: Option<usize>,
    shot: Option<PathBuf>,
    /// Frames to wait before the scripted screenshot (assets and shaders need a moment).
    after: u32,
    /// Print flow statistics after the warm-up and exit without opening a window.
    stats: bool,
    /// Run the GPU and CPU solvers from the same state, compare, and exit.
    gpu_check: bool,
    /// Substeps per frame for a frame-time measurement; exits after `after` frames.
    bench: Option<u32>,
    /// Rocks (x, z, radius) dropped at frame `after / 2`, in order.
    drops: Vec<[f32; 3]>,
    /// Pebbles (x, z, radius) dropped into the pond at frame `after / 2`.
    plops: Vec<[f32; 3]>,
    /// Springs (x, z) placed at frame `after / 2`.
    springs: Vec<[f32; 2]>,
    /// Rake strokes (u0, v0, u1, v1) across the dry garden, in meters on its bed, at frame `after / 2`.
    rakes: Vec<[f32; 4]>,
    /// Lines of footprints (u0, v0, u1, v1) walked across the dry garden, at frame `after / 2`.
    prints: Vec<[f32; 4]>,
    /// List every positioned sound, its gain and its level at the listener, then exit.
    audio_check: bool,
    /// Look for meshes wound inside out, print them, then exit (`audit.rs`).
    mesh_audit: bool,
    /// A camera placed by hand, eye then target: `--view EX,EY,EZ,TX,TY,TZ`. Overrides `--cam`.
    view: Option<[f32; 6]>,
    /// With `--bench`: also print the GPU time of each render pass.
    passes: bool,
    /// Leave the pond's mirror camera off (`reflect.rs`), to measure what it costs.
    no_mirror: bool,
    /// Leave out the clouds and their shadows (`clouds.rs`), to measure what they cost.
    no_clouds: bool,
    /// Start with relief mapping off (`relief.rs`), to compare.
    no_relief: bool,
    /// Start with the relief this many times its measured depth: `--relief-gain 2`.
    relief_gain: Option<f32>,
    /// The tonemapper, to compare them: `--tonemap neutral|aces|tony|agx|filmic` (neutral is the
    /// default).
    tonemap: Option<String>,
    /// Start at this point between afternoon (0) and dusk (1).
    dusk: Option<f32>,
    /// `--night N`: 0 to 1 past dusk, up to a full moon high over the garden.
    night: Option<f32>,
    /// `--dawn N`: 0 to 1 from full night to the first sun.
    dawn: Option<f32>,
    /// `--photo F`: start in photo mode at f/F (`photo.rs`).
    photo: Option<f32>,
    /// `--lens MM`: photo mode's focal length (`photo.rs`).
    lens: Option<f32>,
    /// Start with this much mist, 0 to 1 (`mist.rs`).
    mist: Option<f32>,
    /// `--rain N`: start with this much spring rain, 0 to 1 (`rain.rs`).
    rain: Option<f32>,
    /// Let the evening fall by itself from the start.
    evening: bool,
    /// Turn the camera in place and print the output level of each ear at each heading; then exit.
    pan_check: bool,
    /// Start with sound on (the default is muted).
    sound: bool,
    /// Start with this stream sound option: `--stream a|b|c|d|e` (`audio::StreamStyle`).
    stream: Option<audio::StreamStyle>,
    /// Start with this leaf sound option: `--leaves a|b|c|d` (`audio::LeafStyle`).
    leaves: Option<audio::LeafStyle>,
    /// Start in this season: `--season spring|autumn|winter` (`seasons.rs`).
    season: Option<seasons::Season>,
    /// `--blood-river F`: the blood fraction of the water entering upstream (`blood.rs`).
    blood_river: Option<f32>,
    /// `--fixed-step`: every frame advances the clocks by exactly 1/60 s, whatever the real frame
    /// rate, so a shot taken at a few frames a second sees what 60 fps shows (TAA's history and
    /// the shaders' `globals.time` included). Ignored under `--bench`, which times real frames.
    fixed_step: bool,
}

impl Cli {
    /// A scripted run (screenshot, check or bench): the mouse and keyboard are ignored, so a
    /// window that opens under a pressed button does not paint.
    fn scripted(&self) -> bool {
        self.shot.is_some()
            || self.stats
            || self.gpu_check
            || self.bench.is_some()
            || self.audio_check
            || self.pan_check
            || std::env::args().any(|a| a == "--tour")
    }
}

/// The output level of each ear, read from a peak meter on the main bus: linear power, smoothed
/// over about half a second.
#[derive(Resource, Default)]
struct Meter {
    power: [f32; 2],
}

/// CPU reference states for `--gpu-check`: after one substep and after `n`.
#[derive(Resource)]
struct GpuCheck {
    one: Sim,
    many: Sim,
    n: u64,
    checked_one: bool,
}

#[derive(Component)]
struct Hud;

/// The assets folder: beside Cargo.toml under `cargo run`, otherwise the nearest `assets`
/// folder above the executable (so `target/release/stream-garden.exe` finds the repo's).
pub(crate) fn assets_dir() -> PathBuf {
    if let Ok(d) = std::env::var("CARGO_MANIFEST_DIR") {
        return PathBuf::from(d).join("assets");
    }
    let exe = std::env::current_exe().unwrap_or_default();
    exe.ancestors()
        .map(|p| p.join("assets"))
        .find(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from("assets"))
}

fn parse_cli() -> Cli {
    let mut cli = Cli {
        after: 240,
        ..default()
    };
    let mut args = std::env::args().skip(1).peekable();
    while let Some(a) = args.next() {
        match a.as_str() {
            // Read by `duel.rs`: the built-in bout, or a script file.
            "--duel-script" => {
                args.next_if(|v| !v.starts_with("--"));
            }
            "--cam" => cli.cam = args.next().and_then(|v| v.parse().ok()),
            "--shot" => cli.shot = args.next().map(PathBuf::from),
            "--after" => cli.after = args.next().and_then(|v| v.parse().ok()).unwrap_or(240),
            "--stats" => cli.stats = true,
            "--gpu-check" => cli.gpu_check = true,
            "--audio-check" => cli.audio_check = true,
            "--mesh-audit" => cli.mesh_audit = true,
            "--pan-check" => cli.pan_check = true,
            "--sound" => cli.sound = true,
            "--stream" => {
                let v = args.next().unwrap_or_default();
                cli.stream = audio::StreamStyle::parse(&v);
                if cli.stream.is_none() {
                    eprintln!("--stream wants a, b, c, d or e, not {v:?}");
                }
            }
            "--leaves" => {
                let v = args.next().unwrap_or_default();
                cli.leaves = audio::LeafStyle::parse(&v);
                if cli.leaves.is_none() {
                    eprintln!("--leaves wants a, b, c or d, not {v:?}");
                }
            }
            "--season" => {
                let v = args.next().unwrap_or_default();
                cli.season = seasons::Season::parse(&v);
                if cli.season.is_none() {
                    eprintln!("--season wants spring, autumn or winter, not {v:?}");
                }
            }
            "--dusk" => cli.dusk = args.next().and_then(|v| v.parse().ok()),
            "--night" => cli.night = args.next().and_then(|v| v.parse().ok()),
            "--dawn" => cli.dawn = args.next().and_then(|v| v.parse().ok()),
            "--photo" => cli.photo = args.next().and_then(|v| v.parse().ok()),
            "--lens" => cli.lens = args.next().and_then(|v| v.parse().ok()),
            "--mist" => cli.mist = args.next().and_then(|v| v.parse().ok()),
            "--rain" => cli.rain = args.next().and_then(|v| v.parse().ok()),
            "--evening" => cli.evening = true,
            "--fixed-step" => cli.fixed_step = true,
            "--blood-river" => cli.blood_river = args.next().and_then(|v| v.parse().ok()),
            // Read by `blood.rs` from the command line itself.
            "--bleed" | "--bleed-pond" | "--pour" => {
                args.next();
            }
            "--bench" => cli.bench = args.next().and_then(|v| v.parse().ok()),
            "--tonemap" => cli.tonemap = args.next(),
            "--no-mirror" => cli.no_mirror = true,
            "--no-clouds" => cli.no_clouds = true,
            "--no-relief" => cli.no_relief = true,
            "--relief-gain" => cli.relief_gain = args.next().and_then(|v| v.parse().ok()),
            "--passes" => cli.passes = true,
            // Read by `solari.rs`, `wet.rs`, `grit.rs` and `stain.rs` from the command line themselves.
            "--solari" | "--restir" | "--no-taa" | "--wet-view" | "--grit-view" | "--blood-view" => {}
            "--blood-age" | "--wet-robe" => {
                args.next();
            }
            "--tour" => {
                args.next();
            }
            // Read by `walk.rs`, `body.rs`, `cloth.rs`, `wet.rs` and `aa.rs` from the command line themselves.
            "--walk" | "--walk-pause" | "--walk-look" | "--dry-scale" | "--wet-lapse" | "--pose" | "--third-person" | "--third-frame" | "--cloth" | "--follow-dragonfly" | "--aa" | "--burst" | "--fog-jitter" | "--fog-steps" | "--cas" | "--weave" => {
                args.next();
            }
            "--view" => {
                let p: Vec<f32> = args
                    .next()
                    .unwrap_or_default()
                    .split(',')
                    .filter_map(|x| x.parse().ok())
                    .collect();
                match p.len() {
                    6 => cli.view = Some([p[0], p[1], p[2], p[3], p[4], p[5]]),
                    _ => eprintln!("--view wants six comma-separated numbers: EX,EY,EZ,TX,TY,TZ"),
                }
            }
            "--drop" | "--spring" | "--rake" | "--plop" | "--prints" => {
                let p: Vec<f32> = args
                    .next()
                    .unwrap_or_default()
                    .split(',')
                    .filter_map(|x| x.parse().ok())
                    .collect();
                match (a.as_str(), p.len()) {
                    ("--drop", 3) => cli.drops.push([p[0], p[1], p[2]]),
                    ("--plop", 3) => cli.plops.push([p[0], p[1], p[2]]),
                    ("--spring", 2) => cli.springs.push([p[0], p[1]]),
                    ("--rake", 4) => cli.rakes.push([p[0], p[1], p[2], p[3]]),
                    ("--prints", 4) => cli.prints.push([p[0], p[1], p[2], p[3]]),
                    _ => {
                        eprintln!("{a} wants comma-separated numbers: --drop X,Z,R or --spring X,Z")
                    }
                }
            }
            _ => eprintln!("ignoring argument {a}"),
        }
    }
    cli
}

/// The inflow's blood fraction under `--gpu-check`: `--blood-river`, or a red 2e-3.
fn gpu_check_blood(cli: &Cli) -> f32 {
    cli.blood_river.unwrap_or(2e-3).clamp(0.0, 1.0)
}

/// Threads for the water solver. Each parallel pass pays a wake-up; past about four threads on
/// this machine that costs more than it saves (measured: 1 thread 5.6 ms/step, 4 threads 3.8,
/// 12 threads 8.2).
const SOLVER_THREADS: usize = 4;

fn main() {
    let cli = parse_cli();
    let threads = std::env::var("RAYON_NUM_THREADS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(SOLVER_THREADS);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global()
        .expect("rayon pool");

    // Build the river before the window opens: terrain, rocks, and a settled flow.
    let t0 = Instant::now();
    let mut bed = Bed::step_pool(SEED);
    let noise = trees::land_noise();
    bed.add_terrace(scenery::garden_terrace(), |b, x, z| {
        trees::ground_at(b, &noise, x, z)
    });
    for t in pond::terraces() {
        bed.add_terrace(t, |b, x, z| trees::ground_at(b, &noise, x, z));
    }
    let lib = RockLibrary::load(&assets_dir()).unwrap_or_else(|e| panic!("{e}"));
    let rocks = rocks::step_pool_layout(&lib, &bed, SEED);
    rocks::press(&mut bed, &lib, &rocks);
    let mut sim = Sim::new(
        &bed,
        Inflow {
            level: bed.inflow_level,
            speed: 0.9,
        },
    );
    if cli.gpu_check {
        // A spring on the meadow 0.3 m from the side edge, so the check covers the spring inflow
        // and water leaving through an open edge.
        sim.source = edit::source_field(&sim, &[Vec2::new(6.0, bed.width() - 0.3)], 0.05, 0.3);
        // Blood: a red inflow (the Settings below carry it into the GPU's parameters), and a
        // wound bleeding 0.2 L/s into the channel at 2.4 m.
        sim.blood_inflow = gpu_check_blood(&cli);
        let at = Vec2::new(2.4, Bed::shape().center_z(2.4));
        sim.blood_source = blood::river_field(&sim, &[(at, 0.2)]);
    }
    if cli.stats {
        print_stats(&bed, &lib, &rocks, sim, t0);
        return;
    }
    let check = cli.gpu_check.then(|| {
        let mut one = sim.clone();
        one.step(SUB_DT);
        let mut many = one.clone();
        let n = 240u64;
        for _ in 1..n {
            many.step(SUB_DT);
        }
        println!(
            "CPU reference: {n} substeps in {:.2}s",
            t0.elapsed().as_secs_f32()
        );
        GpuCheck {
            one,
            many,
            n,
            checked_one: false,
        }
    });
    let present_mode = if cli.bench.is_some() {
        PresentMode::AutoNoVsync
    } else {
        PresentMode::AutoVsync
    };

    let mut app = App::new();
    // DLSS reads its project id while the renderer starts (`aa.rs`).
    #[cfg(feature = "dlss")]
    app.insert_resource(aa::dlss_project_id());
    // Before the default plugins, whose `TimePlugin` keeps a strategy already there.
    if cli.fixed_step && cli.bench.is_none() {
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 60.0),
        ));
    }
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Stream Garden".into(),
                    resolution: (1600, 900).into(),
                    present_mode,
                    // Opens behind whatever has focus, so a launch never pulls the owner out
                    // of another game; click the window to use it.
                    focused: false,
                    ..default()
                }),
                ..default()
            })
            // Found the same way as the rocks, so the exe runs from target/ too.
            .set(AssetPlugin {
                file_path: assets_dir().to_string_lossy().into_owned(),
                ..default()
            })
            // The trees carry wind data from their Blender build, as `_WIND` in the file; the
            // glTF crate strips the underscore before Bevy looks the name up.
            .set(
                bevy::gltf::GltfPlugin::default()
                    .add_custom_vertex_attribute("WIND", trees::ATTRIBUTE_WIND),
            ),
    )
    .add_plugins((
        EguiPlugin::default(),
        FreeCameraPlugin,
        FrameTimeDiagnosticsPlugin::default(),
        MaterialPlugin::<WaterMaterial>::default(),
        MaterialPlugin::<petals::PetalMaterial>::default(),
        MaterialPlugin::<trees::SwayMaterial>::default(),
        MaterialPlugin::<render::RockMaterial>::default(),
        MaterialPlugin::<reflect::PondMaterial>::default(),
        MaterialPlugin::<render::GroundMaterial>::default(),
        MaterialPlugin::<backdrop::RidgeMaterial>::default(),
        MaterialPlugin::<clouds::CloudMaterial>::default(),
        MaterialPlugin::<scenery::FlameMaterial>::default(),
        GpuWaterPlugin,
        petals::PetalPlugin,
        SeedlingPlugins,
    ))
    .add_plugins(MaterialPlugin::<gravel::GravelMaterial>::default())
    .add_plugins(MaterialPlugin::<clouds::SkyMotionMaterial>::default())
    .add_plugins(blood::BloodPlugin)
    .add_plugins(koi::KoiPlugin)
    .add_plugins(koi_mesh::KoiLookPlugin)
    .add_plugins(ripple::RipplePlugin)
    .add_plugins(caustics::CausticsPlugin)
    .add_plugins(rain::RainPlugin)
    .add_plugins(walk::WalkPlugin)
    .add_plugins((wet::WetPlugin, wade::WadePlugin, grit::GritPlugin, stain::StainPlugin))
    .add_plugins(body::BodyPlugin)
    .add_plugins(cloth::ClothPlugin)
    .add_plugins(duel::DuelPlugin)
    .add_plugins(guest::GuestPlugin)
    .add_plugins(wind::WindPlugin)
    .add_plugins(seasons::SeasonPlugin)
    .add_plugins(aa::AaPlugin)
    .add_plugins(river_mv::RiverMotionPlugin)
    // seedling 0.9's `effects` registers the peak meter's state but not the node itself.
    .register_node::<PeakMeterNode>()
    .insert_resource(Time::<Fixed>::from_hz(60.0))
    .insert_resource(River {
        bed,
        lib,
        rocks,
        rock_entities: Vec::new(),
        springs: Vec::new(),
        sim,
        gpu_steps: 0,
        emitters_placed: false,
        paused: false,
        respot_in: None,
    })
    .init_resource::<edit::Tool>()
    // Unfocused, the window updates at up to 60 Hz; a benchmark must not be capped by that.
    .insert_resource(if cli.bench.is_some() {
        bevy::winit::WinitSettings::continuous()
    } else {
        bevy::winit::WinitSettings::game()
    })
    .insert_resource(Settings {
        dusk: if cli.night.unwrap_or(0.0) > 0.0 {
            1.0
        } else {
            cli.dusk.unwrap_or(0.0).clamp(0.0, 1.0)
        },
        night: cli.night.unwrap_or(0.0).clamp(0.0, 1.0),
        dawn: cli.dawn.unwrap_or(0.0).clamp(0.0, 1.0),
        evening: cli.evening,
        mist: cli.mist.unwrap_or(0.5).clamp(0.0, 1.0),
        rain: cli.rain.unwrap_or(0.0).clamp(0.0, 1.0),
        leaves: cli.leaves.unwrap_or_default(),
        season: cli.season.unwrap_or_default(),
        relief: !cli.no_relief,
        relief_gain: cli.relief_gain.unwrap_or(1.0).clamp(0.0, 4.0),
        blood_river: if cli.gpu_check {
            gpu_check_blood(&cli)
        } else {
            cli.blood_river.unwrap_or(0.0).clamp(0.0, 1.0)
        },
        ..default()
    })
    .init_resource::<relief::Relief>()
    .init_resource::<needles::Needles>()
    // Scripted runs leave the panel hidden, so every screenshot shows the whole scene.
    .insert_resource(UiState {
        visible: !cli.scripted(),
        ..default()
    })
    // The panel belongs to the main camera, which `setup` marks. Left to itself bevy_egui gave
    // it to whichever new camera its query met first, and that was sometimes the pond's mirror
    // camera: the panel went missing from the window and was drawn into the mirror image, where
    // the water showed it as a dark slab with faint text.
    .insert_resource(EguiGlobalSettings {
        auto_create_primary_context: false,
        ..default()
    })
    // The pan check measures the output, so it needs the sound on.
    .init_resource::<audio::BellClock>()
    .insert_resource(audio::SoundMode {
        muted: !(cli.sound || cli.pan_check),
    })
    .init_resource::<Meter>()
    .init_resource::<photo::Photo>();
    if cli.passes {
        app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin);
    }
    solari::add(&mut app);
    app.insert_resource(cli)
        .add_systems(
            Startup,
            (
                setup,
                spawn_meter,
                reflect::spawn_mirror.after(setup),
                backdrop::spawn_backdrop,
                clouds::spawn_clouds.after(setup),
                photo::spawn_caption,
            ),
        )
        .add_systems(
            PostUpdate,
            reflect::follow_mirror.before(bevy::transform::TransformSystems::Propagate),
        )
        .add_systems(
            PostUpdate,
            (clouds::follow_camera, clouds::cloud_shadows)
                .before(bevy::transform::TransformSystems::Propagate),
        )
        .add_systems(
            Update,
            (
                reflect::mirror_pond,
                reflect::resize_mirror,
                render::moss_ground,
                clouds::drift_clouds,
                relief::apply_relief.before(trees::sway_trees),
                needles::tune_needles.before(trees::sway_trees),
                trees::brush_foliage.after(trees::sway_trees),
            ),
        )
        .add_systems(FixedUpdate, step_sim)
        .add_systems(PostUpdate, audio::apply_gain)
        .add_plugins(audio::SoundscapePlugin)
        .add_systems(
            Update,
            (
                plan_petals,
                trees::sway_trees,
                render::wet_rocks,
                audio::music_volume,
                scenery::flicker_flames,
                pond::ripple,
                (run_clock, time_of_day).chain(),
                fireflies::drift,
                (
                    lily::ride,
                    edging::bend,
                    sense_water,
                    dragonflies::find_perches,
                    dragonflies::rig_up,
                    dragonflies::fly,
                    dragonflies::pose,
                    dragonflies::ripple_taps,
                    dragonflies::follow,
                )
                    .chain(),
                (moon::hang_moon, yozakura::light_sakura),
                photo::photo_mode,
                stars::twinkle,
                audio::toll_bell,
                (audio::switch_leaves, audio::drive_rustle).chain(),
                (mist::drift, mist::keep_shafts_lit, mist::sun_lights_fog, mist::park_groves),
                scenery::glow_halos,
                scenery::reflect_flames,
                shishi::rock,
                chime::swing.run_if(resource_exists::<chime::Chime>),
                audio::drive_frogs,
            ),
        )
        .add_systems(
            Update,
            (
                (edit::edit, panel::apply_settings).chain(),
                (gravel::rake, gravel::footprints, gravel::settle).chain(),
                keys,
                sound,
                hud,
                scripted_shot,
                bench,
                request_readback,
                audio_check,
                audit::mesh_audit,
                meter,
                pan_check,
                mute,
            ),
        )
        .add_systems(EguiPrimaryContextPass, panel::panel);
    if let Some(check) = check {
        app.insert_resource(check);
    }
    app.run();
}

/// `--stats`: warms the CPU solver and prints the flow statistics and its cost.
fn print_stats(bed: &Bed, lib: &RockLibrary, rocks: &[Rock], mut sim: Sim, t0: Instant) {
    for _ in 0..WARMUP_STEPS {
        sim.step(SUB_DT);
    }
    println!(
        "river ready in {:.2}s: {} rock kinds, {} rocks, {:.2} m3 of water, {} cells escaped the banks",
        t0.elapsed().as_secs_f32(),
        lib.kinds.len(),
        rocks.len(),
        sim.volume(),
        sim.escaped_cells(&bed.channel),
    );
    println!("{}", sim.stats());
    let t = Instant::now();
    for _ in 0..120 {
        sim.step(SUB_DT);
    }
    println!(
        "CPU step cost {:.3} ms",
        t.elapsed().as_secs_f32() * 1000.0 / 120.0
    );
    println!(
        "per pass (advect, height, velocity, foam, blood) ms: {:?}",
        sim.profile(SUB_DT, 120)
    );
}

/// Direction toward the sun in the afternoon and at dusk; the Dusk slider moves between them.
const AFTERNOON_SUN: Vec3 = Vec3::new(0.45, 0.34, 0.85);
/// The evening ends with the sun just set, 0.9 degrees below the horizon: still up, even at 1.8
/// degrees, it raked every face turned to it in hard orange under the lanterns and fireflies.
const DUSK_SUN: Vec3 = Vec3::new(0.55, -0.015, 0.83);
/// How much the sky's light in the shadows rises by the end of the evening, over its default.
const SKY_FILL: f32 = 1.5;

#[derive(Component)]
pub(crate) struct Sun;

/// With "Let time pass" on, the Dusk slider creeps toward 1, then the Night slider follows it up
/// to a full moon, then the Dawn slider to the first sun, and all stop there. The sliders round
/// their values to two decimals every frame, which would swallow a per-frame step, so the clock
/// keeps its own time (0 to 3: dusk, night, dawn) and takes the sliders' value only when someone
/// moves one. While Dawn is above 0 it sets Dusk and Night from it (`dawn_to_evening`).
fn run_clock(time: Res<Time>, mut settings: ResMut<Settings>, mut clock: Local<Option<f32>>) {
    // One clock from 0 to 3: the evening, the night, the dawn.
    let now = if settings.dawn > 0.0 {
        2.0 + settings.dawn
    } else {
        settings.dusk + settings.night
    };
    if settings.evening && now < 3.0 {
        let c = clock.get_or_insert(now);
        if (now - *c).abs() > 0.012 {
            *c = now;
        }
        *c = (*c + time.delta_secs() / panel::EVENING_SECONDS).min(3.0);
        if *c > 2.0 {
            settings.dawn = *c - 2.0;
        } else {
            settings.dusk = c.min(1.0);
            settings.night = (*c - 1.0).max(0.0);
        }
    } else {
        *clock = None;
    }
    if settings.dawn > 0.0 {
        let (d, n) = dawn_to_evening(settings.dawn);
        // Only on a real change, so change detection stays meaningful.
        if (settings.dusk - d).abs() > 1e-6 || (settings.night - n).abs() > 1e-6 {
            settings.dusk = d;
            settings.night = n;
        }
    }
}

/// How high the sun stands when the Dawn slider reaches 1, degrees: clear of the hills, low
/// enough that the light still rakes and the mist has not burned off.
const DAWN_TOP_DEG: f32 = 8.0;
/// Where the sun comes up: 30 degrees round from where the moon rose, so a camera that watched
/// the moon rise upstream watches the sunrise beside where it set, without the two discs meeting.
fn dawn_heading() -> Vec2 {
    Vec2::from_angle(-30f32.to_radians()).rotate(moon::AZIMUTH.normalize())
}

/// The evening's Dusk and Night values that put the sun as high as it stands at this point of
/// the dawn. The dawn retraces the evening's light (the twilight table, the exposure, the
/// haze, the lanterns going out), from the other side of the sky.
fn dawn_to_evening(dawn: f32) -> (f32, f32) {
    let e = NIGHT_SUN_DEG + (DAWN_TOP_DEG - NIGHT_SUN_DEG) * dawn.clamp(0.0, 1.0);
    let set = sun_elevation_deg(1.0, 0.0);
    if e <= set {
        return (1.0, ((e - set) / (NIGHT_SUN_DEG - set)).clamp(0.0, 1.0));
    }
    // Above the horizon: the Dusk value with this elevation (it falls as Dusk rises).
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = 0.5 * (lo + hi);
        if sun_elevation_deg(mid, 0.0) > e {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (0.5 * (lo + hi), 0.0)
}

/// Illuminance on level ground in a clear twilight, lux, by the sun's elevation in degrees:
/// 400 at sunset, 3.4 at the end of civil twilight (Bevy's `DirectionalLight` table), about
/// 0.008 at the end of nautical twilight and 0.0007 at astronomical night, log-linear between.
fn twilight_lux(elevation_deg: f32) -> f32 {
    const POINTS: [(f32, f32); 4] = [(0.0, 400.0), (-6.0, 3.4), (-12.0, 0.008), (-18.0, 0.0007)];
    let e = elevation_deg.clamp(-18.0, 0.0);
    let i = POINTS
        .windows(2)
        .position(|w| e >= w[1].0)
        .unwrap_or(POINTS.len() - 2);
    let (a, b) = (POINTS[i], POINTS[i + 1]);
    let t = (e - a.0) / (b.0 - a.0);
    (a.1.ln() + (b.1.ln() - a.1.ln()) * t).exp()
}

/// Bevy's default ambient light, cd/m2: kept by day, faded out through the night.
const AMBIENT_DAY: f32 = 80.0;
/// Airglow and starlight on a moonless night, lux (Bevy's `DirectionalLight` table).
const AIRGLOW_LUX: f32 = 0.002;
/// How much of the moon's light gets through the air to the garden at its low elevations.
const MOON_THROUGH_AIR: f32 = 0.7;
/// The sun's elevation at the end of the night's descent: astronomical night, when the last of
/// the twilight is gone and the moon and the airglow light the sky.
const NIGHT_SUN_DEG: f32 = -18.0;
/// How many stops of each stop the light loses the exposure gives back. All of them would make
/// the night a dim day; none would leave a black frame. A photographer shooting "day for night"
/// underexposes a few stops, and the eye adapts most of the way, not all of it.
const NIGHT_EXPOSURE_FOLLOW: f32 = 0.62;
/// The haze at the end of dusk and at full night, in display units: the blue hour's blue-gray,
/// then the dim slate of moonlit air.
const HAZE_BLUE_HOUR: Vec3 = Vec3::new(0.46, 0.5, 0.6);
const HAZE_NIGHT: Vec3 = Vec3::new(0.06, 0.075, 0.11);
/// The haze in the hour around sunrise: a pale rose.
const HAZE_DAWN: Vec3 = Vec3::new(0.78, 0.7, 0.74);
/// The camera's white point by night: a warmer white than the daylight preset's, about 4000 K
/// (CIE x 0.3805), so the moonlit garden goes blue the way the eye sees it, while the lanterns
/// stay warm against it.
const NIGHT_WHITE_X: f32 = 0.3805;

/// The camera's exposure, EV100, at this point of the evening and the night. After sunset only
/// the sky lights the garden; most of the light it loses comes back in exposure, the rest is
/// the evening darkening. Through the night the exposure follows the planned light on the
/// ground part of the way (`NIGHT_EXPOSURE_FOLLOW`).
/// How much darker the night exposure is in winter, in stops (see `time_of_day`).
const SNOW_NIGHT_EV: f32 = 1.0;

fn night_ev(dusk: f32, night: f32) -> f32 {
    let gone = bed::smoothstep(0.7, 1.0, dusk);
    let light = |n: f32| {
        twilight_lux(sun_elevation_deg(dusk, n))
            + MOON_THROUGH_AIR * moon::level_lux(dusk, n)
            + AIRGLOW_LUX
    };
    13.0 - 1.4 * dusk - 0.8 * gone + NIGHT_EXPOSURE_FOLLOW * (light(night) / light(0.0)).log2()
}

/// The sun's elevation in degrees through the evening and the night.
fn sun_elevation_deg(dusk: f32, night: f32) -> f32 {
    let dir = AFTERNOON_SUN
        .normalize()
        .lerp(DUSK_SUN.normalize(), dusk)
        .normalize();
    let e = dir.y.asin().to_degrees();
    e + (NIGHT_SUN_DEG - e) * night
}

/// Follows the Dusk and Night sliders. Through the evening the sun sinks toward the horizon
/// (the atmosphere reddens it and the sky on its own), the exposure opens up as the light fades,
/// and the haze warms and glows toward the sun. Through the night the sun goes on down to
/// astronomical night and the moon (`moon.rs`) takes over: the exposure follows the light as it
/// falls by some ten thousand times, part of the way, and the night grade takes the color out
/// of the dim parts of the frame and cools them, as rod vision does (Patry, "Real-Time Samurai
/// Cinema", SIGGRAPH 2021; Kirk and O'Brien 2011). The lanterns' candles brighten in
/// `scenery::flicker_flames`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn time_of_day(
    settings: Res<Settings>,
    mut sun: Single<(&mut Transform, &mut DirectionalLight), With<Sun>>,
    mut camera: Single<
        (
            &mut Exposure,
            &mut DistanceFog,
            &mut AtmosphereEnvironmentMapLight,
            &mut bevy::render::view::ColorGrading,
        ),
        With<MainCamera>,
    >,
    ridges: Option<Res<backdrop::Ridges>>,
    mut materials: ResMut<Assets<backdrop::RidgeMaterial>>,
    air: Single<&Atmosphere>,
    mut media: ResMut<Assets<ScatteringMedium>>,
    mut ambient: ResMut<bevy::light::GlobalAmbientLight>,
    clouds: Option<Res<clouds::Clouds>>,
    mut done: Local<Option<(f32, f32, f32, seasons::Season, f32)>>,
) {
    let (d, n, dawn) = (settings.dusk, settings.night, settings.dawn);
    let wet = clouds.map_or(0.0, |c| c.overcast());
    if *done == Some((d, n, dawn, settings.season, wet)) {
        return;
    }
    *done = Some((d, n, dawn, settings.season, wet));
    // How far into the morning: the dawn swaps the evening's warm haze for a cooler rose.
    let morning = bed::smoothstep(0.0, 0.15, dawn);
    let elevation = sun_elevation_deg(d, n).to_radians();
    let heading = if dawn > 0.0 {
        dawn_heading()
    } else {
        AFTERNOON_SUN
            .normalize()
            .lerp(DUSK_SUN.normalize(), d)
            .xz()
            .normalize()
    };
    let dir = Vec3::new(
        heading.x * elevation.cos(),
        elevation.sin(),
        heading.y * elevation.cos(),
    );
    let (sun_tf, sun_light) = &mut *sun;
    **sun_tf = Transform::from_translation(dir).looking_at(Vec3::ZERO, Vec3::Y);
    // Through the night the sun's light falls with the twilight table, from where the evening
    // left it. Bevy's sky keeps scattering a sun well below the horizon brighter than a real
    // twilight (its multiple scattering does not see the planet's shadow), so without this the
    // garden at Night 0.5 was an overcast afternoon; with it the sky dims at least as fast as
    // the exposure plans for, and the haze stops glowing toward a sun far below the hills.
    let night_fade =
        (twilight_lux(sun_elevation_deg(d, n)) / twilight_lux(sun_elevation_deg(d, 0.0))).min(1.0);
    sun_light.illuminance = lux::RAW_SUNLIGHT * night_fade;
    // Bevy's default ambient light, 80 cd/m2, is a percent of fill by day; with the night's
    // exposure opened nine stops it lit the garden like an overcast sky. It fades with the sun.
    ambient.brightness = AMBIENT_DAY * night_fade;
    let sun_shadows = n < 0.02;
    if sun_light.shadow_maps_enabled != sun_shadows {
        sun_light.shadow_maps_enabled = sun_shadows;
        sun_light.contact_shadows_enabled = sun_shadows;
    }
    // How far the evening is past the golden hour: the sun sets at about Dusk 0.96.
    let gone = bed::smoothstep(0.7, 1.0, d);
    if let Some(ridges) = ridges {
        backdrop::tint_for_dusk(d, n, wet, &ridges, &mut materials);
    }
    if let Some(mut medium) = media.get_mut(&air.medium) {
        set_aerosols(&mut medium, spring_aerosols(d));
    }
    let (exposure, fog, sky, grade) = &mut *camera;
    // The sky lights the shadows from the same sun, so dimming the sun alone keeps its contrast.
    // The sky's fill rises as the sun goes, so the sunlit faces stop glowing against the shade.
    sky.intensity = 1.0 + SKY_FILL * gone;
    // Snow returns some three times the light the lawn does, so over a snowfield at night an eye
    // or a camera closes down about a stop; without it the snow under each lantern burned out to
    // a flat pool. Only the exposure moves: the moon's gain (`moon::gain`) keys on `night_ev`.
    let snow_ev = if settings.season == seasons::Season::Winter {
        SNOW_NIGHT_EV * bed::smoothstep(0.0, 0.6, n)
    } else {
        0.0
    };
    exposure.ev100 = night_ev(d, n) + snow_ev;
    // The haze warms toward sunset, then cools to blue-gray as the sun goes, so the air at the
    // end of the evening is the blue hour's and the lanterns are the warm things in it. At night
    // it dims to moonlit slate.
    // Dawn's air is cleaner and cooler than the evening's: rose and pearl rather than amber.
    let warm = Vec3::new(0.85, 0.62, 0.5).lerp(HAZE_DAWN, morning);
    let haze = HAZE_DAY
        .lerp(warm, d)
        .lerp(HAZE_BLUE_HOUR, gone)
        .lerp(HAZE_NIGHT, bed::smoothstep(0.0, 0.6, n));
    let haze = {
        let lin = Color::srgb(haze.x, haze.y, haze.z).to_linear();
        let g = backdrop::under_overcast(Vec3::new(lin.red, lin.green, lin.blue), wet);
        Color::linear_rgb(g.x, g.y, g.z)
    };
    fog.color = haze;
    let evening_glow = Vec4::new(
        1.0,
        0.86 - 0.3 * d,
        0.6 - 0.3 * d,
        (0.35 + 0.35 * d) * (1.0 - 0.6 * gone),
    )
    .lerp(
        Vec4::new(1.0, 0.8, 0.72, (0.3 + 0.3 * d) * (1.0 - 0.5 * gone)),
        morning,
    );
    // At night the haze glows a little around the moon instead, silver.
    let g = evening_glow.lerp(Vec4::new(0.85, 0.9, 1.0, 0.22), bed::smoothstep(0.1, 0.7, n));
    fog.directional_light_color = Color::srgba(g.x, g.y, g.z, g.w);
    // The night grade: the eye's rods take over as the light falls, so color drains from the
    // dark and middle tones first while bright things (the lanterns, the fireflies, the moon)
    // keep theirs, and the white point slides warm, which turns the moonlit garden blue.
    let v = bed::smoothstep(0.05, 0.85, n);
    let day_white = 0.3324;
    grade.global.temperature = -(day_white + (NIGHT_WHITE_X - day_white) * v - 0.3127);
    grade.global.post_saturation = 1.0 - 0.2 * v;
    grade.shadows.saturation = 1.0 - 0.6 * v;
    grade.midtones.saturation = 1.0 - 0.38 * v;
    grade.highlights.saturation = 1.0 - 0.05 * v;
}

/// Earth's air, as Bevy's `ScatteringMedium::earth` gives it but with the aerosols' scattering
/// and absorption the right way round. Bevy 0.20.1 has them swapped (absorption 3.996e-6 /m,
/// scattering 0.444e-6), so its haze absorbs nine tenths of what it meets: the sky loses the
/// pale glow aerosols give it and the light in the shade turns deep blue. Hillaire's reference
/// (`SetupEarthAtmosphere` in sebh/UnrealEngineSkyAtmosphere: scattering 0.003996 /km, extinction
/// 0.00444 /km) and Bevy 0.16's `Atmosphere::EARTH` scatter 3.996e-6 /m and absorb 0.444e-6.
fn earth_air() -> ScatteringMedium {
    let mut air = ScatteringMedium::earth(256, 256);
    let mie = &mut air.terms[1];
    debug_assert!(
        mie.absorption.x > mie.scattering.x,
        "Bevy fixed the swap: drop this"
    );
    std::mem::swap(&mut mie.absorption, &mut mie.scattering);
    set_aerosols(&mut air, spring_aerosols(0.0));
    air
}

/// Aerosol optical depth by day: spring haze, haru-gasumi. Bevy's Earth air holds 0.005, a
/// visibility of some 900 km, where the haze in the view (`HAZE_VISIBILITY`, 10 km) implies about
/// 0.4; Osaka's AERONET record runs 0.3 to 0.5 in spring. At 0.15 the aerosols' white glow pales
/// the sky and warms the skylight, so the shade on white gravel goes from deep blue (linear red
/// to blue 0.24) to the cool gray of real shade (0.46) without dimming the frame.
const SPRING_AOD: f32 = 0.15;
/// Bevy's clean Earth air (extinction 4.44e-6 /m over a 1.2 km scale height).
const CLEAN_AOD: f32 = 0.0053;

/// The aerosol load for the Dusk slider. A concession, not physics: real haze stays at sunset
/// and takes most of a low sun's light (at 3 degrees it crosses some 19 times the vertical air,
/// so even 0.15 leaves a twentieth), which turned the golden hour gray. The load eases to clean
/// air through the evening so the low sun keeps its color.
fn spring_aerosols(dusk: f32) -> f32 {
    let t = bed::smoothstep(0.15, 0.65, dusk);
    SPRING_AOD + (CLEAN_AOD - SPRING_AOD) * t
}

/// Sets the medium's aerosols to an optical depth, with a single-scattering albedo of 0.9 (Bevy
/// 0.16 and Hillaire's: 3.996 of 4.44 scattered).
fn set_aerosols(air: &mut ScatteringMedium, aod: f32) {
    let extinction = aod / 1200.0;
    air.terms[1].scattering = Vec3::splat(extinction * 0.9);
    air.terms[1].absorption = Vec3::splat(extinction * 0.1);
}

/// Visibility (m) of the haze over the garden, and its color by day (sRGB): the sky just above
/// the ridges' crests at camera 4.
const HAZE_VISIBILITY: f32 = 10_000.0;
const HAZE_DAY: Vec3 = Vec3::new(0.73, 0.82, 0.87);

#[allow(clippy::too_many_arguments)]
/// The player's camera, as opposed to the pond's mirror camera (`reflect.rs`).
#[derive(Component)]
pub struct MainCamera;

fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
    mut water_mats: ResMut<Assets<WaterMaterial>>,
    mut petal_mats: ResMut<Assets<petals::PetalMaterial>>,
    mut sway_mats: ResMut<Assets<trees::SwayMaterial>>,
    mut gravel_mats: ResMut<Assets<gravel::GravelMaterial>>,
    mut flame_mats: ResMut<Assets<scenery::FlameMaterial>>,
    mut media: ResMut<Assets<ScatteringMedium>>,
    mut river: ResMut<River>,
    cli: Res<Cli>,
) {
    let river = &mut *river;
    render::spawn_ground(
        &mut commands,
        &assets,
        &mut meshes,
        &mut std_mats,
        &river.bed,
    );
    render::spawn_surroundings(
        &mut commands,
        &assets,
        &mut meshes,
        &mut std_mats,
        &river.bed,
    );
    trees::spawn_trees(&mut commands, &assets, &river.bed);
    scenery::spawn_bridge(&mut commands, &assets, &river.bed);
    grass::spawn_grass(&mut commands, &mut meshes, &mut sway_mats, &river.bed);
    let mut cache = RockMaterials::default();
    for r in &river.rocks {
        let e = render::spawn_rock(
            &mut commands,
            &assets,
            &mut std_mats,
            &mut cache,
            &river.lib,
            r,
        );
        river.rock_entities.push(e);
    }
    scenery::spawn_garden(
        &mut commands,
        &assets,
        &mut meshes,
        &mut std_mats,
        &mut gravel_mats,
        &mut cache,
        &river.lib,
        &river.bed,
    );
    gravel::spawn_rake(&mut commands, &mut meshes, &mut std_mats);
    scenery::spawn_source(
        &mut commands,
        &assets,
        &mut std_mats,
        &mut cache,
        &river.lib,
        &river.bed,
    );
    pond::spawn_pond(
        &mut commands,
        &assets,
        &mut meshes,
        &mut std_mats,
        &mut cache,
        &river.lib,
        &river.bed,
    );
    shishi::spawn_shishi(
        &mut commands,
        &assets,
        &mut meshes,
        &mut std_mats,
        &mut cache,
        &river.lib,
        &river.bed,
    );
    chime::spawn_chime(&mut commands, &mut meshes, &mut std_mats, &river.bed);
    pond::spawn_tsukubai(
        &mut commands,
        &assets,
        &mut meshes,
        &mut std_mats,
        &river.bed,
    );
    if let Some(bowl) = pond::tsukubai_bowl(&river.bed) {
        audio::spawn_trickle(&mut commands, &assets, bowl);
    }
    if let Some(jar) = pond::suikinkutsu_spot(&river.bed) {
        audio::spawn_suikinkutsu(&mut commands, &assets, jar);
    }
    audio::spawn_frogs(&mut commands, &assets, &audio::frog_spots(&river.bed));
    audio::spawn_wild(&mut commands, &assets, &river.bed);
    // The trees' leaves: `audio::switch_leaves` starts whichever option the panel names.
    commands.insert_resource(audio::LeafSpots(scenery::leaf_spots(&river.bed)));
    fireflies::spawn_fireflies(
        &mut commands,
        &mut meshes,
        &mut std_mats,
        &river.bed,
        pond::pond_center(&river.bed),
    );
    moon::spawn_moon(&mut commands, &mut meshes, &mut images, &mut std_mats);
    stars::spawn_stars(&mut commands, &mut meshes, &mut images, &mut std_mats);
    dragonflies::spawn_dragonflies(
        &mut commands,
        &mut meshes,
        &mut std_mats,
        &assets,
        &river.bed,
        pond::pond_center(&river.bed),
        pond::pond_water(&river.bed),
    );
    mist::spawn_mist(
        &mut commands,
        &mut images,
        &river.bed,
        pond::pond_center(&river.bed),
    );
    scenery::spawn_lanterns(
        &mut commands,
        &assets,
        &mut meshes,
        &mut std_mats,
        &mut flame_mats,
        &river.bed,
    );
    scenery::spawn_azumaya(&mut commands, &assets, &river.bed);
    yozakura::spawn_uplights(&mut commands, &mut meshes, &mut std_mats, &river.bed);
    tsukimi::spawn(
        &mut commands,
        &mut meshes,
        &mut images,
        &mut sway_mats,
        &river.bed,
    );
    scenery::spawn_halos(
        &mut commands,
        &mut meshes,
        &mut images,
        &mut std_mats,
        &river.bed,
    );
    scenery::spawn_fence(&mut commands, &assets, &river.bed);
    scenery::spawn_pine(&mut commands, &assets, &river.bed);
    scenery::spawn_bamboo(&mut commands, &assets, &river.bed);
    trees::spawn_far_groves(&mut commands, &assets, &river.bed);
    scenery::spawn_maples(&mut commands, &assets, &river.bed);
    scenery::spawn_karikomi(&mut commands, &assets, &river.bed);
    audio::spawn_music(&mut commands, &assets);
    scenery::spawn_stepping_stones(
        &mut commands,
        &assets,
        &mut meshes,
        &mut std_mats,
        &river.bed,
    );
    commands.insert_resource(cache);
    let mut gpu = GpuWater::new(
        &river.sim,
        &river.bed.ground,
        SUB_DT,
        &mut buffers,
        &mut images,
    );
    // Settle the river before it is seen; `--gpu-check` starts with a single substep instead.
    gpu.steps = if cli.gpu_check { 1 } else { WARMUP_STEPS };
    render::spawn_water(
        &mut commands,
        &mut meshes,
        &mut images,
        &mut water_mats,
        &river.bed,
        &gpu,
    );
    commands.insert_resource(gpu);
    let petals = petals::Petals::new(&river.bed, &mut buffers);
    petals::spawn_petals(
        &mut commands,
        &mut meshes,
        &mut images,
        &mut petal_mats,
        &petals,
    );
    commands.insert_resource(petals);

    // Late-afternoon sun, low behind the downstream end: it lights the blossom and the bridge
    // from the front and lays long, soft shadows across the meadow.
    commands.spawn((
        // Contact shadows (screen-space rays, set on the camera) catch the small shadows the
        // shadow map is too coarse for: under stones, shrubs and lanterns where they meet the
        // ground.
        DirectionalLight {
            shadow_maps_enabled: true,
            contact_shadows_enabled: true,
            illuminance: lux::RAW_SUNLIGHT,
            ..default()
        },
        Transform::from_translation(AFTERNOON_SUN).looking_at(Vec3::ZERO, Vec3::Y),
        Sun,
        SunDisk::EARTH,
        // Lights the mist (`mist.rs`): shafts where it comes through the trees.
        bevy::light::VolumetricLight,
    ));
    commands.spawn(Atmosphere::earth(media.add(earth_air())));

    let (pos, look) = match cli.view {
        Some(v) => (Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5])),
        None => camera_preset(&river.bed, cli.cam.unwrap_or(1)),
    };
    commands.spawn((
        (
            Camera3d::default(),
            // A 4 cm near plane (Bevy's default is 10 cm): looking down at the walker's own
            // body, or kneeling, the chest and arms come closer than 10 cm to the eyes
            // (`body.rs`).
            Projection::Perspective(PerspectiveProjection {
                near: 0.04,
                near_clip_plane: Vec4::new(0.0, 0.0, -1.0, -0.04),
                ..default()
            }),
        ),
        Transform::from_translation(pos).looking_at(look, Vec3::Y),
        // Raymarched, not read from the lookup textures: on the scene's surfaces Bevy divides two
        // transmittances from its LUT, both tiny for rays that graze the planet's horizon, and
        // in the spring haze the quotient drew a one-pixel magenta line along that row wherever
        // the hills left a gap (camera 4). Bruneton's reference guards the horizon; Bevy 0.20.1
        // does not. Marching costs the same: 0.2 ms more sky, 0.15 ms less for the LUTs.
        AtmosphereSettings {
            rendering_method: bevy::pbr::AtmosphereMode::Raymarched,
            ..default()
        },
        AtmosphereEnvironmentMapLight::default(),
        Exposure { ev100: 13.0 },
        // Khronos PBR Neutral keeps base colors as authored, which the scanned and measured
        // materials need; ACES Fitted (the old default) skewed the sakura toward violet and
        // darkened them (2026-12-13, docs/research/2026-12-13-zen-garden.md).
        match cli.tonemap.as_deref() {
            Some("aces") => Tonemapping::AcesFitted,
            Some("tony") => Tonemapping::TonyMcMapface,
            Some("agx") => Tonemapping::AgX,
            Some("filmic") => Tonemapping::BlenderFilmic,
            _ => Tonemapping::KhronosPbrNeutral,
        },
        Bloom::NATURAL,
        // No ambient term: Bevy adds it evenly through the whole fog box, density texture or not, and
        // it shows the boxes as flat slabs. The mist is lit by the sun alone.
        // 32 steps: the beams through the bamboo hold at 40 and 32 alike, and each step is one
        // shadow tap per fog box (`docs/research/2026-12-16-cost.md`).
        bevy::light::VolumetricFog {
            step_count: 32,
            ambient_intensity: 0.0,
            jitter: 0.0,
            ..default()
        },
        // A soft spring haze: the far hills fade toward warm light, and the view glows a little
        // where it looks toward the low sun.
        // Spring haze of 10 km visibility, as the ridges assume (`backdrop.rs`): a few percent
        // at the garden's far edge. It was 95 m of warm beige haze, set when the far hills were
        // flat bands it had to fade; it veiled the meadow 50 m off by some 80% and ate its blue,
        // which turned the grass lemon. The haze takes the horizon sky's blue-white.
        DistanceFog {
            color: Color::srgb(HAZE_DAY.x, HAZE_DAY.y, HAZE_DAY.z),
            directional_light_color: Color::srgba(1.0, 0.86, 0.6, 0.35),
            directional_light_exponent: 18.0,
            falloff: FogFalloff::from_visibility(HAZE_VISIBILITY),
        },
        ScreenSpaceTransmission::default(),
        // Occlusion of the sky's light in creases and where things meet the ground, which is
        // most of what makes shade look like shade in a photograph.
        (
            // A 0.3 m reach shades creases and contact without darkening whole hollows such as
            // the pond's bowl, which the depth prepass sees without its water.
            bevy::pbr::ScreenSpaceAmbientOcclusion {
                radius: 0.3,
                ..default()
            },
            // Twice the default steps. Bevy jitters each ray by a per-pixel noise and counts on
            // TAA to average it; under SMAA the noise stayed as a diagonal dither wherever a ray
            // crossed a shrub's own bumps toward the low sun. The cost was within noise.
            // A third of the default length: 10 cm still darkens where stones, shrubs and the
            // lanterns' feet meet the ground, which the shadow map is too coarse for. At 30 cm,
            // under the low sun, the rays laid hard, stair-stepped shadows a hand's width beyond
            // each garden stone, over the shadow map's soft one.
            // Each depth sample is taken as a solid this thick. At the default 10 cm every grass
            // blade, under a millimeter thick, stood as a wall behind itself, and each tuft laid a
            // solid parallelogram of shadow; the tufts tiled the lawn with them in a lattice.
            // 2 cm is still well inside a stone or a shrub.
            bevy::pbr::ContactShadows {
                linear_steps: 32,
                length: 0.1,
                thickness: 0.02,
            },
            // SMAA or TAA, as the panel's Anti-aliasing setting says (`aa.rs`).
            Msaa::Off,
            // White balance at a camera's daylight preset, 5500 K (CIE xy 0.3324, 0.3474), in
            // place of the D65 the display assumes. The 19.5 degree sun measures about 4700 K
            // off the gravel, so balanced for D65 the sunlit grass went lemon and olive (hue 52
            // to 64); a photograph on the daylight preset keeps that light a little warm, and
            // keeps the golden hour golden, since the preset does not follow the sun. Bevy's
            // white point is D65 + (-temperature, tint).
            bevy::render::view::ColorGrading {
                global: bevy::render::view::ColorGradingGlobal {
                    temperature: -(0.3324 - 0.3127),
                    tint: 0.3474 - 0.3290,
                    ..default()
                },
                ..default()
            },
        ),
        MainCamera,
        // The settings panel draws here (see the EguiGlobalSettings in main).
        (PrimaryEguiContext, reflect::main_layers()),
        FreeCamera {
            walk_speed: 3.0,
            run_speed: 9.0,
            ..default()
        },
        SpatialListener3D,
    ));

    commands.spawn((
        Hud,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(15.0),
            ..default()
        },
        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.9)),
        Node {
            position_type: PositionType::Absolute,
            top: px(10),
            left: px(12),
            ..default()
        },
    ));
}

/// Reference cameras: 1 looks upstream from the downstream bank, 2 looks down on a step,
/// 3 sits low beside a chute.
fn camera_preset(bed: &Bed, n: usize) -> (Vec3, Vec3) {
    let shape = Bed::shape();
    let at = |x: f32, dz: f32, up: f32| {
        let z = shape.center_z(x) + dz;
        Vec3::new(x, bed.sample(x, z) + up, z)
    };
    let crest = 2.86 * shape.step_spacing;
    match n {
        2 => (at(crest - 0.4, -0.3, 3.2), at(crest + 0.3, 0.0, 0.0)),
        3 => (at(crest + 0.9, -1.7, 0.55), at(crest, 0.0, 0.05)),
        // The whole scene: from above the downstream end, looking up the river past the trees.
        4 => (
            at(bed.length() + 6.0, -2.0, 6.5),
            at(bed.length() * 0.5, -1.6, 1.6),
        ),
        // Seated at the dry garden's far edge, looking across it to the bridge and the blossom.
        5 => scenery::garden_view(bed),
        // At the koi pond under the far-bank sakura.
        6 => pond::pond_view(bed),
        // Kneeling by the tsukubai, the stone water basin, and the snow-viewing lantern beside it.
        7 => pond::tsukubai_view(bed),
        // At the far foot of the bridge, looking up the stepping stones to the pond.
        8 => pond::path_view(bed),
        // Beside the shishi-odoshi, watching it fill, tip and knock.
        9 => shishi::shishi_view(bed).unwrap_or_else(|| pond::pond_view(bed)),
        // Seated in the pavilion behind the pond, looking out across the water.
        10 => pond::azumaya_view(bed).unwrap_or_else(|| pond::pond_view(bed)),
        // The furin under the azumaya's front eave, from the pond side.
        11 => chime::chime_view(bed).unwrap_or_else(|| pond::pond_view(bed)),
        // Seated by the pond on a moonlit night, the moon over the water and in it.
        12 => tsukimi::moon_view(bed),
        _ => (
            at(bed.length() - 1.5, -2.2, 1.7),
            at(bed.length() - 9.0, 0.0, 0.0),
        ),
    }
}

/// Petal steps for this frame: the prewarm once the river has settled, then the frame's time at
/// the time scale.
fn plan_petals(
    river: Res<River>,
    settings: Res<Settings>,
    time: Res<Time>,
    petals: Option<ResMut<petals::Petals>>,
) {
    let Some(mut petals) = petals else { return };
    let ready = river.gpu_steps >= WARMUP_STEPS as u64;
    petals.plan(
        ready,
        time.delta_secs() * settings.time_scale,
        settings.petals * settings.season.petal_share(),
    );
}

/// Queues the substeps for one fixed tick, scaled by the time scale; the GPU runs them before the
/// next frame draws.
fn step_sim(
    river: Res<River>,
    cli: Res<Cli>,
    settings: Res<Settings>,
    mut gpu: ResMut<GpuWater>,
    mut carry: Local<f32>,
) {
    if river.paused || cli.gpu_check || cli.bench.is_some() {
        return;
    }
    *carry += SUBSTEPS as f32 * settings.time_scale;
    let n = carry.floor();
    *carry -= n;
    gpu.steps += n as u32;
}

/// Hands the dragonflies the river's surface from each new read-back of the solver.
fn sense_water(
    river: Res<River>,
    world: Option<ResMut<dragonflies::DragonflyWorld>>,
    mut seen: Local<u64>,
) {
    let Some(mut world) = world else { return };
    if river.gpu_steps == *seen {
        return;
    }
    *seen = river.gpu_steps;
    world.sense(&river.sim.bed, &river.sim.h);
}

/// Asks for a copy of the GPU state a few times a second (every frame under `--gpu-check`).
fn request_readback(
    mut commands: Commands,
    time: Res<Time>,
    cli: Res<Cli>,
    gpu: Res<GpuWater>,
    mut since: Local<f32>,
) {
    *since += time.delta_secs();
    if *since < READBACK_EVERY && !cli.gpu_check {
        return;
    }
    *since = 0.0;
    commands
        .spawn(ReadbackOnce::buffer(gpu.state.clone()))
        .observe(on_state);
}

fn on_state(
    ev: On<ReadbackComplete>,
    mut river: ResMut<River>,
    mut gpu: ResMut<GpuWater>,
    check: Option<ResMut<GpuCheck>>,
    mut exit: MessageWriter<AppExit>,
) {
    let data: Vec<f32> = ev
        .data
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    let steps = gpu::unpack_state(&mut river.sim, &data);
    river.gpu_steps = steps;
    river.sim.time = steps as f64 * SUB_DT as f64;
    let Some(mut check) = check else { return };
    if steps == 1 && !check.checked_one {
        check.checked_one = true;
        println!("after 1 substep:\n{}", compare(&check.one, &river.sim));
        gpu.steps += (check.n - 1) as u32;
    } else if steps == check.n && check.checked_one {
        check.checked_one = false;
        println!(
            "after {} substeps:\n{}",
            check.n,
            compare(&check.many, &river.sim)
        );
        println!(
            "CPU flow:\n{}\nGPU flow:\n{}",
            check.many.stats(),
            river.sim.stats()
        );
        exit.write(AppExit::Success);
    }
}

/// Largest and RMS differences per field between the CPU reference and the GPU state.
fn compare(cpu: &Sim, gpu: &Sim) -> String {
    let diff = |a: &[f32], b: &[f32]| {
        let (mut max, mut sq) = (0.0f32, 0.0f64);
        for (x, y) in a.iter().zip(b) {
            let d = (x - y).abs();
            max = max.max(d);
            sq += (d as f64).powi(2);
        }
        format!("max {:.2e} rms {:.2e}", max, (sq / a.len() as f64).sqrt())
    };
    let blood = |s: &Sim| {
        s.blood
            .iter()
            .zip(&s.h)
            .map(|(c, h)| (*c * *h) as f64)
            .sum::<f64>()
            * (s.dx * s.dx) as f64
    };
    let l = cpu.blood_ledger;
    let gained = l.inflow + l.sources - l.outflow;
    let moved = l.inflow + l.sources;
    format!(
        "  h    {}\n  u    {}\n  w    {}\n  foam {}\n  blood {} (fraction; peak cpu {:.2e})\n  volume cpu {:.4} gpu {:.4} m3\n  blood cpu {:.4e} gpu {:.4e} m3; in {:.4e} sources {:.4e} out {:.4e}; cpu unaccounted {:.2e} of what entered",
        diff(&cpu.h, &gpu.h),
        diff(&cpu.u, &gpu.u),
        diff(&cpu.w, &gpu.w),
        diff(&cpu.foam, &gpu.foam),
        diff(&cpu.blood, &gpu.blood),
        cpu.blood.iter().cloned().fold(0.0, f32::max),
        cpu.volume(),
        gpu.volume(),
        blood(cpu),
        blood(gpu),
        l.inflow,
        l.sources,
        l.outflow,
        (blood(cpu) - gained) / moved.max(1e-12),
    )
}

/// What `--audio-check` reads about the furin: its count, its live rings and the bell's place.
type ChimeReport<'w, 's> = (
    Option<Res<'w, chime::ChimeCount>>,
    Query<'w, 's, Option<&'static bevy_seedling::pool::Sampler>, With<chime::ChimeSound>>,
    Query<'w, 's, &'static GlobalTransform, With<chime::ChimePart>>,
);

/// Every positioned sound: its name, place, gain and sampler.
type Positioned<'w, 's> = Query<
    'w,
    's,
    (
        &'static Name,
        &'static GlobalTransform,
        &'static audio::Gain,
        Option<&'static bevy_seedling::pool::Sampler>,
    ),
>;

/// The river's emitters, with what each plays and where it is in it.
type StreamReport<'w, 's> = Query<
    'w,
    's,
    (
        &'static audio::WaterEmitter,
        &'static SamplePlayer,
        Option<&'static bevy_seedling::pool::Sampler>,
    ),
>;

/// Every voice of the stream, whichever option plays: its name, what it plays, its gain, its place
/// (if positioned) and its sampler.
type StreamVoices<'w, 's> = Query<
    'w,
    's,
    (
        &'static Name,
        &'static audio::StreamVoice,
        &'static audio::Gain,
        Option<&'static GlobalTransform>,
        Option<&'static bevy_seedling::pool::Sampler>,
    ),
>;

/// `--audio-check`: two seconds after the emitters are placed, lists every positioned sound with
/// whether it plays, its gain, its distance and its level at the listener, then checks that no two
/// stream emitters play the same moment of the same loop (they would comb-filter).
#[allow(clippy::too_many_arguments)]
fn audio_check(
    cli: Res<Cli>,
    river: Res<River>,
    rate: Option<Res<SampleRate>>,
    listener: Single<&Transform, With<MainCamera>>,
    music: Query<&bevy_seedling::pool::Sampler, With<audio::MusicPool>>,
    shishi: Option<Res<shishi::ShishiCount>>,
    rocker: Query<&GlobalTransform, With<shishi::Rocker>>,
    chime_report: ChimeReport,
    bell: (Res<audio::BellClock>, Res<Settings>),
    sounds: Positioned,
    stream: StreamReport,
    voices: StreamVoices,
    wild: audio::WildReport,
    mut frames: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    if !cli.audio_check || !river.emitters_placed {
        return;
    }
    *frames += 1;
    if *frames != 120 {
        return;
    }
    println!(
        "audio check: stream {} Hz",
        rate.map(|r| r.get().get()).unwrap_or(0)
    );
    match music.single() {
        Ok(m) => println!(
            "audio check: music {}, playhead {:.1} s",
            if m.is_playing() { "playing" } else { "stopped" },
            m.try_playhead_seconds().map(|s| s.0).unwrap_or(-1.0)
        ),
        Err(_) => println!("audio check: music has no sampler"),
    }
    let db = |x: f32| 20.0 * x.max(1e-6).log10();
    let mut rows: Vec<_> = sounds
        .iter()
        .map(|(name, tf, gain, sampler)| {
            let d = tf.translation().distance(listener.translation);
            (
                name.as_str(),
                d,
                gain.0,
                sampler.is_some_and(|s| s.is_playing()),
            )
        })
        .collect();
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    for (name, d, gain, playing) in &rows {
        let level = audio::level_at(*gain, *d);
        println!(
            "  {name:16} {:11} at {d:5.1} m, gain {gain:.2}, at the ears {:6.1} dB",
            if *playing { "playing" } else { "not playing" },
            db(level),
        );
    }
    let (_, settings) = &bell;
    // The leaves: every tree summed by energy, and the same with the option's clip loudness, so
    // the leaf options can be level-matched like the stream's.
    let leaf = settings.leaves;
    let trees: Vec<f32> = rows
        .iter()
        .filter(|r| r.0 == "leaves")
        .map(|(_, d, gain, _)| audio::level_at(*gain, *d))
        .collect();
    let power: f32 = trees.iter().map(|l| l * l).sum();
    println!(
        "audio check: leaves option {}, {} trees, at the ears {:.1} dB in all, about {:.1} LUFS with the clip's loudness",
        leaf.label(),
        trees.len(),
        10.0 * power.max(1e-12).log10(),
        10.0 * power.max(1e-12).log10() + leaf.clips().2,
    );
    // The stream's voices: positioned ones by distance, the rest at their gain. Each clip's own
    // loudness (`audio::CLIPS`) turns the sum into an estimate of what reaches the ears, so the
    // options can be level-matched; plinks are left out.
    println!("audio check: stream option {}", settings.stream.label());
    let (mut power, mut loudness) = (0.0f32, 0.0f32);
    for (name, voice, gain, tf, sampler) in &voices {
        let d = tf.map(|tf| tf.translation().distance(listener.translation));
        let level = d.map_or(gain.0, |d| audio::level_at(gain.0, d));
        let lufs = audio::clip_lufs(voice.clip).unwrap_or(-24.0);
        power += level * level;
        loudness += level * level * 10f32.powf(lufs / 10.0);
        println!(
            "  voice {name:20} {:11} {}, clip {}, gain {:.2}, at the ears {:6.1} dB",
            if sampler.is_some_and(|s| s.is_playing()) {
                "playing"
            } else {
                "not playing"
            },
            d.map_or("everywhere".to_string(), |d| format!("at {d:5.1} m")),
            voice.clip.trim_start_matches("audio/"),
            gain.0,
            db(level),
        );
    }
    println!(
        "audio check: the stream at the ears {:.1} dB in all, about {:.1} LUFS with each clip's loudness",
        10.0 * power.max(1e-12).log10(),
        10.0 * loudness.max(1e-12).log10()
    );
    println!(
        "audio check: {} plinks so far",
        audio::PLINKS_PLAYED.load(std::sync::atomic::Ordering::Relaxed)
    );
    // Playheads of emitters on the same loop must stay well apart.
    let heads: Vec<_> = stream
        .iter()
        .filter_map(|(_, player, s)| Some((player.sample.id(), s?.try_playhead_seconds()?.0)))
        .collect();
    let mut closest = f64::MAX;
    for (i, a) in heads.iter().enumerate() {
        for b in &heads[i + 1..] {
            if a.0 == b.0 {
                closest = closest.min((a.1 - b.1).abs());
            }
        }
    }
    if !heads.is_empty() {
        println!(
            "audio check: {} stream emitters ({} chutes), {} playing; closest playheads on one loop {:.1} s apart",
            stream.iter().count(),
            stream.iter().filter(|(e, ..)| e.chute).count(),
            heads.len(),
            closest
        );
    }
    if let Some(n) = shishi {
        let away = rocker.iter().next().map_or(f32::NAN, |tf| {
            tf.translation().distance(listener.translation)
        });
        println!(
            "audio check: shishi-odoshi {away:.1} m away, {} pours and {} knocks so far",
            n.pours, n.knocks
        );
    }
    let (chime, chime_sounds, chime_bell) = chime_report;
    if let Some(n) = chime {
        let playing = chime_sounds
            .iter()
            .filter(|s| s.is_some_and(|s| s.is_playing()))
            .count();
        let away = chime_bell.iter().next().map_or(f32::NAN, |tf| {
            tf.translation().distance(listener.translation)
        });
        println!(
            "audio check: furin {away:.1} m away, {} strikes and {} rings so far; {playing} of {} live rings playing",
            n.strikes,
            n.played,
            chime_sounds.iter().count()
        );
    }
    let (clock, settings) = bell;
    println!(
        "audio check: temple bell gain {:.2}, {} tolls so far",
        audio::bell_gain(settings.dusk),
        clock.tolls
    );
    for line in wild.lines(listener.translation) {
        println!("{line}");
    }
    exit.write(AppExit::Success);
}

/// `--bench N`: queues N substeps every frame and reports the frame time once the warm-up is done.
fn bench(
    cli: Res<Cli>,
    river: Res<River>,
    mut gpu: ResMut<GpuWater>,
    diagnostics: Res<DiagnosticsStore>,
    mut frames: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(n) = cli.bench else { return };
    if river.gpu_steps < WARMUP_STEPS as u64 {
        return;
    }
    gpu.steps += n;
    *frames += 1;
    if *frames == cli.after {
        let ms = diagnostics
            .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
            .and_then(|d| d.average())
            .unwrap_or(0.0);
        println!(
            "bench: {n} substeps/frame, frame time {ms:.2} ms ({:.0} fps)",
            1000.0 / ms.max(1e-3)
        );
        if cli.passes {
            let mut spans: Vec<(String, f64)> = diagnostics
                .iter()
                .filter(|d| d.path().as_str().ends_with("/elapsed_gpu"))
                .filter_map(|d| Some((d.path().as_str().to_owned(), d.average()?)))
                .collect();
            spans.sort_by(|a, b| b.1.total_cmp(&a.1));
            for (path, ms) in spans.iter().take(25) {
                println!("  {ms:7.3} ms  {path}");
            }
        }
        exit.write(AppExit::Success);
    }
}

fn keys(
    keyboard: Res<ButtonInput<KeyCode>>,
    ui: Res<UiState>,
    cli: Res<Cli>,
    mut river: ResMut<River>,
    mut mode: ResMut<audio::SoundMode>,
    mut camera: Single<&mut Transform, With<MainCamera>>,
    mut commands: Commands,
) {
    if ui.typing || cli.scripted() {
        return;
    }
    if keyboard.just_pressed(KeyCode::KeyP) {
        river.paused = !river.paused;
    }
    if keyboard.just_pressed(KeyCode::KeyM) {
        mode.muted = !mode.muted;
    }
    for (key, n) in [
        (KeyCode::Digit1, 1),
        (KeyCode::Digit2, 2),
        (KeyCode::Digit3, 3),
        (KeyCode::Digit4, 4),
        (KeyCode::Digit5, 5),
        (KeyCode::Digit6, 6),
        (KeyCode::Digit7, 7),
        (KeyCode::Digit8, 8),
        (KeyCode::Digit9, 9),
        (KeyCode::Digit0, 10),
    ] {
        if keyboard.just_pressed(key) {
            let (pos, look) = camera_preset(&river.bed, n);
            **camera = Transform::from_translation(pos).looking_at(look, Vec3::Y);
        }
    }
    if keyboard.just_pressed(KeyCode::F12) {
        let _ = std::fs::create_dir_all("shots");
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(format!("shots/stream-garden-{stamp}.png")));
    }
}

/// The river's sound: starts the option the panel names once the river has settled, starts it
/// again when the rocks change or the panel switches option, and drives it every frame.
fn sound(
    mut stream: audio::Stream,
    time: Res<Time>,
    cli: Res<Cli>,
    mut settings: ResMut<Settings>,
    mut river: ResMut<River>,
    mut flag_read: Local<bool>,
) {
    // `--stream` picks the first option; the panel changes it from then on.
    if !*flag_read {
        *flag_read = true;
        if let Some(style) = cli.stream
            && settings.stream != style
        {
            settings.stream = style;
        }
    }
    let dt = time.delta_secs();
    let style = settings.stream;
    if !river.emitters_placed {
        // Wait for the first read-back of the settled river.
        if river.gpu_steps >= WARMUP_STEPS as u64 {
            river.emitters_placed = true;
            stream.respawn(style, &river.sim);
        }
        return;
    }
    if let Some(left) = river.respot_in.as_mut() {
        *left -= dt;
        if *left <= 0.0 {
            river.respot_in = None;
            stream.respawn(style, &river.sim);
            return;
        }
    }
    if stream.style() != Some(style) {
        stream.respawn(style, &river.sim);
        return;
    }
    stream.drive(&river.sim, dt);
}

fn hud(
    river: Res<River>,
    tool: Res<edit::Tool>,
    diagnostics: Res<DiagnosticsStore>,
    mode: Res<audio::SoundMode>,
    meter: Res<Meter>,
    camera: Single<&Transform, With<MainCamera>>,
    mut text: Single<&mut Text, With<Hud>>,
) {
    let at = camera.translation;
    let db = |p: f32| 10.0 * p.max(1e-10).log10();
    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.0);
    let brush = match tool.brush {
        edit::Brush::Rocks => format!(
            "rocks, {:.2} m{}",
            tool.radius * 2.0,
            if tool.mixed {
                ", mixed".to_string()
            } else {
                format!(", {}", river.lib.kinds[tool.kind].name)
            }
        ),
        edit::Brush::Springs => format!("springs, {:.0} L/s each", tool.spring_rate),
        edit::Brush::Rake => "rake".to_string(),
    };
    let sound = if mode.muted { "muted (M)" } else { "on" };
    text.0 = format!(
        "{fps:.0} fps   {:.1} s simulated   {:.2} m3 of water   {} rocks, {} springs{}\n\
         brush: {brush}   sound: {sound}, left ear {:.0} dB, right ear {:.0} dB   camera at x {:.1}, y {:.1}, z {:.1}",
        river.sim.time,
        river.sim.volume(),
        river.rocks.len(),
        river.springs.len(),
        if river.paused { "   PAUSED" } else { "" },
        db(meter.power[0]),
        db(meter.power[1]),
        at.x,
        at.y,
        at.z,
    );
}

#[derive(Component)]
struct EarMeter;

/// Keeps the main bus's volume in step with `SoundMode::muted`. The meter sits after the main bus,
/// so it reads silence while muted.
fn mute(mode: Res<audio::SoundMode>, bus: Option<Single<&mut VolumeNode, With<MainBus>>>) {
    let Some(mut bus) = bus else { return };
    let want = if mode.muted {
        Volume::SILENT
    } else {
        Volume::UNITY_GAIN
    };
    if bus.volume != want {
        bus.volume = want;
    }
}

/// A peak meter between the main bus and the output. It passes the audio through unchanged. Its
/// own connection to the output also stops seedling from routing it into the main bus, which
/// would make a loop.
fn spawn_meter(mut commands: Commands) {
    commands
        .spawn((EarMeter, PeakMeterNode::<2> { enabled: true }))
        .connect(AudioGraphOutput);
}

/// Moves the main bus onto the meter once both are in the audio graph, then keeps `Meter` up to
/// date.
fn meter(
    mut commands: Commands,
    main_bus: Option<Single<Entity, (With<MainBus>, With<FirewheelNode>)>>,
    ear: Option<Single<Entity, (With<EarMeter>, With<FirewheelNode>)>>,
    state: Option<Single<&AudioState<PeakMeterState>>>,
    time: Res<Time>,
    mut meter: ResMut<Meter>,
    mut connected: Local<bool>,
) {
    if !*connected {
        if let (Some(main_bus), Some(ear)) = (main_bus, ear) {
            commands
                .entity(*main_bus)
                .disconnect(AudioGraphOutput)
                .connect(*ear);
            *connected = true;
        }
        return;
    }
    let Some(state) = state else { return };
    let k = (time.delta_secs() * 2.0).min(1.0);
    for (p, db) in meter.power.iter_mut().zip(state.0.peak_gain_db(-100.0)) {
        let now = if db.is_finite() {
            10f32.powf(db / 10.0)
        } else {
            0.0
        };
        *p += (now - *p) * k;
    }
}

/// `--pan-check`: three seconds after the emitters are placed, turns the camera in place through
/// eight headings, a second and a half each, and prints the level of each ear at each heading from
/// the live output.
#[derive(Default)]
struct PanCheck {
    base: Option<Quat>,
    wait: f32,
    step: usize,
    t: f32,
    acc: [f64; 2],
    rows: Vec<(f32, [f64; 2])>,
}

#[allow(clippy::too_many_arguments)]
fn pan_check(
    cli: Res<Cli>,
    river: Res<River>,
    time: Res<Time>,
    state: Option<Single<&AudioState<PeakMeterState>>>,
    emitters: Query<&audio::WaterEmitter>,
    mut camera: Single<&mut Transform, With<MainCamera>>,
    mut check: Local<PanCheck>,
    mut exit: MessageWriter<AppExit>,
) {
    const HEADINGS: usize = 8;
    const HOLD: f32 = 1.5;
    if !cli.pan_check || !river.emitters_placed {
        return;
    }
    let dt = time.delta_secs();
    if check.wait < 3.0 {
        check.wait += dt;
        return;
    }
    let base = *check.base.get_or_insert(camera.rotation);
    let heading = check.step as f32 * 360.0 / HEADINGS as f32;
    camera.rotation = Quat::from_rotation_y(heading.to_radians()) * base;
    check.t += dt;
    // Let the direction settle for the first half second, then listen.
    if check.t > 0.5
        && let Some(state) = &state
    {
        for (a, db) in check.acc.iter_mut().zip(state.0.peak_gain_db(-100.0)) {
            *a += if db.is_finite() {
                10f64.powf(db as f64 / 10.0) * dt as f64
            } else {
                0.0
            };
        }
    }
    if check.t < HOLD {
        return;
    }
    let acc = check.acc;
    check
        .rows
        .push((heading, acc.map(|a| a / (HOLD - 0.5) as f64)));
    check.acc = [0.0; 2];
    check.t = 0.0;
    check.step += 1;
    if check.step < HEADINGS {
        return;
    }
    let db = |p: f64| 10.0 * p.max(1e-12).log10();
    let chutes = emitters.iter().filter(|e| e.chute).count();
    println!(
        "pan check: {} emitters ({chutes} chutes, {} along the bed); level of each ear while turning in place",
        emitters.iter().count(),
        emitters.iter().count() - chutes
    );
    println!("  heading |  left  right   L-R");
    let mut spread = (f64::MAX, f64::MIN);
    for (heading, ears) in &check.rows {
        let d = db(ears[0]) - db(ears[1]);
        spread = (spread.0.min(d), spread.1.max(d));
        println!(
            "  {heading:5.0} deg | {:6.1} {:6.1} {d:+5.1}",
            db(ears[0]),
            db(ears[1]),
        );
    }
    println!("  L-R swing while turning: {:.1} dB", spread.1 - spread.0);
    exit.write(AppExit::Success);
}

fn scripted_shot(
    mut commands: Commands,
    cli: Res<Cli>,
    river: Res<River>,
    window: Option<Single<&Window, With<bevy::window::PrimaryWindow>>>,
    mut frame: Local<u32>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(path) = cli.shot.clone() else { return };
    // A window opened minimized or behind a fullscreen game can render at a sliver of its size;
    // a shot taken then saved a 72-byte black PNG (2026-12-13). Wait for the full window.
    if window.is_none_or(|w| w.physical_width() < 64 || w.physical_height() < 64) {
        return;
    }
    // Frames count from the solver's first readback: before it, startup (pipelines compiling
    // for both the main and the mirror camera) can still be showing a blank gray window.
    if river.gpu_steps == 0 {
        return;
    }
    *frame += 1;
    if *frame == cli.after {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Exits once the file is written. A fixed 30 frames was too short once the pond's
        // mirror camera added GPU work while a game held the GPU: the capture arrived after the
        // app had gone.
        let mut save = save_to_disk(path);
        commands.spawn(Screenshot::primary_window()).observe(
            move |captured: On<bevy::render::view::screenshot::ScreenshotCaptured>,
                  mut exit: MessageWriter<AppExit>| {
                let size = captured.image.size();
                if size.x < 64 || size.y < 64 {
                    eprintln!("--shot: captured only {}x{} px; not saved", size.x, size.y);
                    exit.write(AppExit::from_code(1));
                    return;
                }
                save(captured);
                exit.write(AppExit::Success);
            },
        );
    }
    if *frame == cli.after + 900 {
        eprintln!("--shot: no capture after 900 frames");
        exit.write(AppExit::from_code(1));
    }
}

#[cfg(test)]
mod sky_probe {
    use super::*;

    /// Prints each preset camera's heading and the elevation at the top of its frame, to place
    /// sky objects: `cargo test sky_probe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn sky_probe() {
        let mut bed = Bed::step_pool(SEED);
        let noise = trees::land_noise();
        bed.add_terrace(scenery::garden_terrace(), |b, x, z| {
            trees::ground_at(b, &noise, x, z)
        });
        for t in pond::terraces() {
            bed.add_terrace(t, |b, x, z| trees::ground_at(b, &noise, x, z));
        }
        for n in 1..=9 {
            let (eye, target) = camera_preset(&bed, n);
            let d = (target - eye).normalize();
            let pitch = d.y.asin().to_degrees();
            let az = d.xz().normalize();
            println!(
                "cam {n}: heading ({:.2}, {:.2}), pitch {pitch:.1}, frame top {:.1} deg",
                az.x,
                az.y,
                pitch + 22.5
            );
        }
    }

    /// The dawn starts at full night, retraces the evening without a jump, and ends with the
    /// sun at `DAWN_TOP_DEG`.
    #[test]
    fn dawn_retraces_the_evening() {
        let (d, n) = dawn_to_evening(0.0);
        assert!((d - 1.0).abs() < 1e-5 && (n - 1.0).abs() < 1e-5);
        let (d, n) = dawn_to_evening(1.0);
        assert!(n == 0.0 && (sun_elevation_deg(d, n) - DAWN_TOP_DEG).abs() < 0.01);
        let mut last = NIGHT_SUN_DEG - 0.001;
        for i in 0..=200 {
            let (d, n) = dawn_to_evening(i as f32 / 200.0);
            let e = sun_elevation_deg(d, n);
            assert!(e >= last && e - last < 0.2, "{i}: {last} -> {e}");
            last = e;
        }
    }
}
