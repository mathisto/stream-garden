//! Anti-aliasing: SMAA, or Bevy's temporal anti-aliasing (TAA), chosen in the panel (Surface,
//! Anti-aliasing) or with `--aa smaa|taa`.
//!
//! TAA jitters the camera by a fraction of a pixel each frame and blends each pixel with where it
//! was in the frames before, found through the motion vector prepass. The SSAO and contact
//! shadow rays and the volumetric fog's march are jittered per frame and meant to be averaged so;
//! under SMAA their noise stays in the picture. TAA needs a correct motion vector for everything
//! that writes depth: Bevy writes them for moving transforms and the koi's skinned bodies, and
//! `assets/shaders/wind_sway.wesl` writes them for the swaying trees, grass, susuki and pine.
//! Transparent things (the river and the pond's water, the petals, flames, clouds, dragonfly
//! wings) write no depth and take the motion of what lies behind them; the TAA's color clamp
//! keeps their trails short. The river writes its own motion and is reactive, so TAA shows each
//! new frame of it whole (`river_mv.rs`). The pond's mirror camera stays without TAA: its image is sampled
//! per pixel of the main view, which TAA then averages like any other surface. AMD's robust
//! contrast-adaptive sharpening follows TAA to win back some of the detail its blend softens, at
//! 0.9 on the garden and 0.3 on the river (`river_cas.rs`).
//!
//! A build with the `dlss` cargo feature adds NVIDIA's DLSS super resolution (`--aa dlss`, or
//! `dlaa`, `dlss-balanced`, `dlss-performance`): the main pass renders below the window's size
//! with DLSS's own jitter, and DLSS upscales it, reading the same depth and motion vectors TAA
//! does. Without an RTX card or the NVIDIA driver's DLSS support it falls back to TAA. DLAA is the
//! mode to use: the upscaling modes render into the top-left of full-size textures, which Bevy's
//! SSAO, contact shadows and depth of field do not expect (its transmission and fog are patched
//! at run time below, and its transmissive pass is narrowed by `narrow_for_transmission`); see
//! `docs/research/2026-12-16-dlss.md`.
//!
//! `--burst N,K` saves N extra frames K frames apart before a `--shot`, named after it
//! (`shot_m1.png` is K frames before the shot), to judge the picture in motion.
//!
//! `--aa-bench K --aa-modes smaa,taa,dlss` cycles the main camera through the modes, K frames
//! each, three rounds, and prints each mode's GPU time per frame (the sum of the render passes,
//! averaged over the second half of each stretch) and its median; with `--shot`, the last round
//! saves each mode's frame and the frames 4 and 8 before it (`shot_taa.png`, `shot_taa_m1.png`).
//! Give it `--bench 4 --passes --after 100000` so the frames run uncapped and timed.
//!
//! See `docs/research/2026-12-16-taa.md` and `docs/research/2026-12-16-dlss.md`.

use std::{path::PathBuf, time::Instant};

use bevy::{
    diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin},
    anti_alias::{
        contrast_adaptive_sharpening::ContrastAdaptiveSharpening, smaa::Smaa,
        taa::TemporalAntiAliasing,
    },
    core_pipeline::prepass::MotionVectorPrepass,
    light::VolumetricFog,
    prelude::*,
    render::{
        camera::{MipBias, TemporalJitter},
        view::screenshot::{Screenshot, save_to_disk},
    },
};

#[cfg(feature = "dlss")]
use bevy::anti_alias::dlss::{
    Dlss, DlssPerfQualityMode, DlssProjectId, DlssSuperResolutionFeature,
    DlssSuperResolutionSupported,
};

use crate::{
    Cli, MainCamera, River,
    panel::Settings,
    river_cas::{RiverCas, RiverCasPlugin},
};

/// How the main camera smooths its edges. SMAA is the default. Under TAA the river is reactive
/// (`river_mv.rs`) and drawn without the jitter, and the sharpening after TAA is lighter on the
/// river than elsewhere (`river_cas.rs`). That meets SMAA on the river at cameras 1 and 3 and on
/// the camera 8 sakura, but in mist the river still flickers 14% to 16% more than under SMAA,
/// against a bar of 5%, so SMAA stays (`docs/research/2026-12-16-rcas.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AntiAlias {
    /// Subpixel morphological anti-aliasing: finds edges in one frame and blends across them.
    #[default]
    Smaa,
    /// Temporal anti-aliasing: a jittered camera, each pixel blended with its own history.
    Taa,
    /// NVIDIA DLSS super resolution at one of its render scales.
    #[cfg(feature = "dlss")]
    Dlss(DlssMode),
}

/// How far below the window's size DLSS renders, per axis: DLAA renders at full size and only
/// anti-aliases; Quality renders at 67%, Balanced at 58%, Performance at 50%.
#[cfg(feature = "dlss")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DlssMode {
    Dlaa,
    Quality,
    Balanced,
    Performance,
}

#[cfg(feature = "dlss")]
impl DlssMode {
    fn perf_quality(self) -> DlssPerfQualityMode {
        match self {
            Self::Dlaa => DlssPerfQualityMode::Dlaa,
            Self::Quality => DlssPerfQualityMode::Quality,
            Self::Balanced => DlssPerfQualityMode::Balanced,
            Self::Performance => DlssPerfQualityMode::Performance,
        }
    }
}

/// The id DLSS knows this program by. NVIDIA assigns app ids to shipped titles; a project without
/// one passes its own GUID, as here (`DLSS_Programming_Guide_Release.pdf`, section 5).
#[cfg(feature = "dlss")]
pub fn dlss_project_id() -> DlssProjectId {
    DlssProjectId(bevy::asset::uuid::Uuid::from_u128(
        0x6f1c_2a5e_9b3d_4c87_a2e0_51d4_7b9f_c3a6,
    ))
}

impl AntiAlias {
    #[cfg(not(feature = "dlss"))]
    pub const ALL: [AntiAlias; 2] = [AntiAlias::Smaa, AntiAlias::Taa];
    #[cfg(feature = "dlss")]
    pub const ALL: [AntiAlias; 6] = [
        AntiAlias::Smaa,
        AntiAlias::Taa,
        AntiAlias::Dlss(DlssMode::Dlaa),
        AntiAlias::Dlss(DlssMode::Quality),
        AntiAlias::Dlss(DlssMode::Balanced),
        AntiAlias::Dlss(DlssMode::Performance),
    ];

    /// Whether this mode jitters the camera and blends frames, so per-frame noise averages out.
    pub fn is_temporal(self) -> bool {
        self != Self::Smaa
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "smaa" => Some(Self::Smaa),
            "taa" => Some(Self::Taa),
            #[cfg(feature = "dlss")]
            "dlaa" => Some(Self::Dlss(DlssMode::Dlaa)),
            #[cfg(feature = "dlss")]
            "dlss" | "dlss-quality" => Some(Self::Dlss(DlssMode::Quality)),
            #[cfg(feature = "dlss")]
            "dlss-balanced" => Some(Self::Dlss(DlssMode::Balanced)),
            #[cfg(feature = "dlss")]
            "dlss-performance" => Some(Self::Dlss(DlssMode::Performance)),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Smaa => "SMAA",
            Self::Taa => "TAA",
            #[cfg(feature = "dlss")]
            Self::Dlss(DlssMode::Dlaa) => "DLAA",
            #[cfg(feature = "dlss")]
            Self::Dlss(DlssMode::Quality) => "DLSS Quality",
            #[cfg(feature = "dlss")]
            Self::Dlss(DlssMode::Balanced) => "DLSS Balanced",
            #[cfg(feature = "dlss")]
            Self::Dlss(DlssMode::Performance) => "DLSS Performance",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Self::Smaa => {
                "Smooths edges within each frame. Sharp, but leaves and grass shimmer as they sway, and the shading's sampling noise stays as grain."
            }
            Self::Taa => {
                "Blends each frame with the ones before. Leaves, grass and the gravel's rake lines stop shimmering and the shading's grain averages out; fast movers can leave a short trail."
            }
            #[cfg(feature = "dlss")]
            Self::Dlss(DlssMode::Dlaa) => {
                "NVIDIA's DLSS at full size: anti-aliasing only, with a trained network in place of TAA's blend."
            }
            #[cfg(feature = "dlss")]
            Self::Dlss(_) => {
                "Experimental. NVIDIA's DLSS renders smaller and upscales with a trained network. Here it saves under 1 ms, and the ambient occlusion and contact shadows are drawn wrong at the smaller size."
            }
        }
    }
}

/// How far the volumetric fog's march starts in, at most, under TAA, meters: two thirds of a step
/// along the longest rays through the garden's haze (60 m in 40 steps). Each frame starts at a
/// different depth and TAA averages the steps' banding away. Under SMAA the start stays put, as
/// the averaging is not there. It does not bring out shafts through the bamboo at golden hour
/// (`docs/research/2026-12-16-taa.md`).
const FOG_JITTER: f32 = 1.0;

/// How hard contrast-adaptive sharpening works after DLSS, 0 to 1. DLSS 3.1 and later sharpen
/// nothing themselves. At 0.6 DLAA's sakura matches SMAA's sharpness at half size with 44% less
/// flicker; at 0.3 it kept 86% (`docs/research/2026-12-16-aa-tuning.md`).
#[cfg(feature = "dlss")]
const DLSS_CAS: f32 = 0.6;

/// How hard contrast-adaptive sharpening (AMD's robust CAS) works after TAA, 0 to 1, away from the
/// river, to win back the detail TAA's blend softens: the blossom, the moss, the gravel's grain.
/// The pass is `river_cas.rs`, a copy of Bevy's that takes a second strength on the river.
const CAS_STRENGTH: f32 = 0.9;

/// The sharpening after TAA under `--solari`, which draws no river motion to mask: Bevy's CAS over
/// the whole frame, as before the river had its own strength.
const SOLARI_CAS: f32 = 0.6;

/// The sharpening after TAA on the river's pixels. The reactive river shows each frame whole, so
/// sharpening there adds crawl that no history averages; at 0.3 camera 1's river kept SMAA's
/// sharpness at SMAA's flicker (`docs/research/2026-12-16-aa-tuning.md`).
const CAS_RIVER: f32 = 0.3;

/// A camera move larger than this in one frame (meters, or radians of turn) is a cut, such as a
/// number key's jump, and the TAA history is dropped rather than blended across it.
const CUT_DISTANCE: f32 = 1.5;
const CUT_TURN: f32 = 0.35;

pub struct AaPlugin;

impl Plugin for AaPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RiverCasPlugin)
            .add_systems(Startup, read_args)
            .add_systems(Update, (aa_bench.before(switch_aa), switch_aa, reset_on_cut, burst));
        #[cfg(feature = "dlss")]
        {
            use bevy::core_pipeline::{Core3d, Core3dSystems};
            use bevy::pbr::main_transmissive_pass_3d;
            app.add_systems(Update, (reset_dlss_on_cut, patch_bevy_shaders));
            if let Some(render_app) = app.get_sub_app_mut(bevy::render::RenderApp) {
                render_app
                    .init_resource::<SavedViewports>()
                    .add_systems(
                        Core3d,
                        (
                            narrow_for_transmission.before(main_transmissive_pass_3d),
                            restore_after_transmission.after(main_transmissive_pass_3d),
                        )
                            .in_set(Core3dSystems::MainPass),
                    );
            }
        }
    }
}

/// `--burst N,K`, read from the command line here.
#[derive(Resource, Default)]
struct Burst {
    /// Extra frames, and the frames between them.
    frames: u32,
    every: u32,
}

/// The fog's march jitter under TAA, meters, and the sharpening after it: `FOG_JITTER`,
/// `CAS_STRENGTH` and `CAS_RIVER`, or `--fog-jitter M`, `--cas S` and `--cas-river S` to compare.
/// `--cas 0` alone turns the sharpening off; `--cas-mask` tints the river's mask red;
/// `RILL_RIVER_CAS=0` runs Bevy's own CAS at `--cas`'s strength over the whole frame.
#[derive(Resource)]
struct TaaTuning {
    fog_jitter: f32,
    cas: f32,
    cas_river: Option<f32>,
    cas_mask: bool,
    /// `--fog-steps N`: the fog's march steps, to measure what more of them buys.
    fog_steps: Option<u32>,
    /// `--cas S` given: it then sets the sharpening after DLSS too.
    cas_set: bool,
}

/// `--aa smaa|taa`, `--burst N,K`, `--fog-jitter M` and `--cas S`.
fn read_args(mut commands: Commands, mut settings: ResMut<Settings>) {
    let mut burst = Burst::default();
    let mut tuning = TaaTuning {
        fog_jitter: FOG_JITTER,
        cas: CAS_STRENGTH,
        cas_river: None,
        cas_mask: false,
        fog_steps: None,
        cas_set: false,
    };
    // `--solari` denoises with TAA unless `--no-taa` (`solari.rs`); start in step with it, so the
    // first switch here does not put SMAA back. An explicit `--aa` still wins.
    let all: Vec<String> = std::env::args().collect();
    if all.iter().any(|a| a == "--solari") && !all.iter().any(|a| a == "--no-taa") {
        settings.aa = AntiAlias::Taa;
    }
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--aa" => {
                let v = args.next().unwrap_or_default();
                match AntiAlias::parse(&v) {
                    Some(aa) => settings.aa = aa,
                    None if v.starts_with("dl") => eprintln!(
                        "--aa {v}: this build has no DLSS; build with `--features dlss` (README)"
                    ),
                    None => eprintln!("--aa wants smaa or taa, not {v:?}"),
                }
            }
            "--burst" => {
                let p: Vec<u32> = args
                    .next()
                    .unwrap_or_default()
                    .split(',')
                    .filter_map(|x| x.parse().ok())
                    .collect();
                match p[..] {
                    [n, k] if k > 0 => {
                        burst.frames = n;
                        burst.every = k;
                    }
                    _ => eprintln!("--burst wants N,K: N frames, K frames apart"),
                }
            }
            "--fog-jitter" => match args.next().and_then(|v| v.parse().ok()) {
                Some(m) => tuning.fog_jitter = m,
                None => eprintln!("--fog-jitter wants meters"),
            },
            "--fog-steps" => tuning.fog_steps = args.next().and_then(|v| v.parse().ok()),
            "--cas" => match args.next().and_then(|v| v.parse().ok()) {
                Some(c) => {
                    tuning.cas = c;
                    tuning.cas_set = true;
                }
                None => eprintln!("--cas wants a strength, 0 to 1"),
            },
            "--cas-river" => match args.next().and_then(|v| v.parse().ok()) {
                Some(c) => tuning.cas_river = Some(c),
                None => eprintln!("--cas-river wants a strength, 0 to 1"),
            },
            "--cas-mask" => tuning.cas_mask = true,
            _ => {}
        }
    }
    commands.insert_resource(burst);
    commands.insert_resource(tuning);
    if let Some(b) = aa_bench_args() {
        commands.insert_resource(b);
    }
}

/// Puts the chosen anti-aliasing on the main camera when the setting changes. The depth prepass
/// stays either way: SSAO needs it.
fn switch_aa(
    mut commands: Commands,
    #[cfg(feature = "dlss")] mut settings: ResMut<Settings>,
    #[cfg(not(feature = "dlss"))] settings: Res<Settings>,
    #[cfg(feature = "dlss")] dlss_ok: Option<Res<DlssSuperResolutionSupported>>,
    tuning: Option<Res<TaaTuning>>,
    mut camera: Query<(Entity, Option<&mut VolumetricFog>), With<MainCamera>>,
    mut current: Local<Option<AntiAlias>>,
) {
    #[allow(unused_mut)]
    let mut want = settings.aa;
    if *current == Some(want) {
        return;
    }
    // Without DLSS on this machine (not an RTX card, or the driver lacks it), TAA stands in.
    #[cfg(feature = "dlss")]
    if matches!(want, AntiAlias::Dlss(_)) && dlss_ok.is_none() {
        warn!("DLSS is not supported here; using TAA");
        want = AntiAlias::Taa;
        settings.aa = want;
    }
    let Ok((entity, fog)) = camera.single_mut() else {
        return;
    };
    *current = Some(want);
    #[cfg(feature = "dlss")]
    let dlss_cas = tuning
        .as_ref()
        .filter(|t| t.cas_set)
        .map_or(DLSS_CAS, |t| t.cas);
    let (fog_jitter, cas, fog_steps) = tuning
        .as_ref()
        .map_or((FOG_JITTER, CAS_STRENGTH, None), |t| {
            (t.fog_jitter, t.cas, t.fog_steps)
        });
    // `--cas 0` alone turns both strengths off, so a shot can be sharpened offline.
    let cas_river = tuning.as_ref().map_or(Some(CAS_RIVER), |t| {
        t.cas_river.or((!t.cas_set || t.cas > 0.0).then_some(CAS_RIVER))
    });
    let cas_mask = tuning.as_ref().is_some_and(|t| t.cas_mask);
    let mut e = commands.entity(entity);
    match want {
        AntiAlias::Smaa => {
            e.remove::<(
                TemporalAntiAliasing,
                TemporalJitter,
                MipBias,
                MotionVectorPrepass,
                ContrastAdaptiveSharpening,
                RiverCas,
            )>()
            .insert(Smaa::default());
            #[cfg(feature = "dlss")]
            e.remove::<Dlss>();
        }
        // TAA brings its jitter, mip bias and the depth and motion vector prepasses with it.
        AntiAlias::Taa => {
            e.remove::<(Smaa, ContrastAdaptiveSharpening, RiverCas)>()
                .insert(TemporalAntiAliasing::default());
            #[cfg(feature = "dlss")]
            e.remove::<Dlss>();
            let river = cas_river.unwrap_or(0.0);
            // Solari draws no river motion, so it keeps Bevy's CAS at the strength it had.
            let whole = if crate::solari::on() { Some(SOLARI_CAS) } else { None };
            if let Some(c) = whole.or_else(|| {
                std::env::var("RILL_RIVER_CAS")
                    .is_ok_and(|v| v == "0")
                    .then_some(cas)
            }) {
                if c > 0.0 {
                    e.insert(ContrastAdaptiveSharpening {
                        enabled: true,
                        sharpening_strength: c.min(1.0),
                        denoise: false,
                    });
                }
            } else if cas > 0.0 || river > 0.0 || cas_mask {
                e.insert(RiverCas {
                    river: river.clamp(0.0, 1.0),
                    rest: cas.clamp(0.0, 1.0),
                    debug: if cas_mask { 1.0 } else { 0.0 },
                    pad: 0.0,
                });
            }
        }
        // DLSS brings the same jitter and prepasses as TAA, and sets the jitter and the mip bias
        // for its render scale itself.
        #[cfg(feature = "dlss")]
        AntiAlias::Dlss(mode) => {
            e.remove::<(Smaa, TemporalAntiAliasing, ContrastAdaptiveSharpening, RiverCas)>()
                .insert(Dlss::<DlssSuperResolutionFeature> {
                    perf_quality_mode: mode.perf_quality(),
                    reset: true,
                    ..default()
                });
            if dlss_cas > 0.0 {
                e.insert(ContrastAdaptiveSharpening {
                    enabled: true,
                    sharpening_strength: dlss_cas.min(1.0),
                    denoise: false,
                });
            }
        }
    }
    if let Some(mut fog) = fog {
        fog.jitter = if want.is_temporal() {
            fog_jitter
        } else {
            0.0
        };
        if let Some(n) = fog_steps {
            fog.step_count = n;
        }
    }
}

/// Drops the TAA history across a camera cut, so the new view does not fade in over the old.
fn reset_on_cut(
    mut camera: Query<(&Transform, &mut TemporalAntiAliasing), With<MainCamera>>,
    mut last: Local<Option<Transform>>,
) {
    let Ok((t, mut taa)) = camera.single_mut() else {
        *last = None;
        return;
    };
    if let Some(prev) = *last
        && is_cut(&prev, t)
    {
        taa.reset = true;
    }
    *last = Some(*t);
}

/// Bevy 0.20.1 shaders that find the frame's pixels through `view.viewport`, the window's size,
/// and the replacements that go through `view.main_pass_viewport`, the size the main pass really
/// fills. Under DLSS's upscaling modes the main pass fills only the top-left of each full-size
/// texture: the river's refraction read a copy of the screen half again too large, and the haze
/// marched each pixel along another pixel's ray. Without DLSS, or under DLAA, the two sizes are
/// equal and the shaders compute what they did.
#[cfg(feature = "dlss")]
const BEVY_SHADER_PATCHES: [(&str, &[(&str, &str)]); 2] = [
    (
        "embedded://bevy_pbr/transmission.wesl",
        &[
            (
                "let viewport_size = view_bindings::view.viewport.zw;",
                "let viewport_size = view_bindings::view.main_pass_viewport.zw;",
            ),
            (
                "(offset_position * view_bindings::view.viewport.zw, 0.0, 0.0)",
                "(offset_position * vec2<f32>(textureDimensions(view_bindings::view_transmission_texture)), 0.0, 0.0)",
            ),
            (
                "(modified_offset_position * view_bindings::view.viewport.zw, 0.0, 0.0)",
                "(modified_offset_position * vec2<f32>(textureDimensions(view_bindings::view_transmission_texture)), 0.0, 0.0)",
            ),
        ],
    ),
    (
        "embedded://bevy_pbr/volumetric_fog/volumetric_fog.wesl",
        &[
            (
                "frag_coord_to_ndc(vec4(position.xy, ndc_end_depth_from_buffer, 1.0))",
                "vec3(position.xy / view.main_pass_viewport.zw * vec2(2.0, -2.0) + vec2(-1.0, 1.0), ndc_end_depth_from_buffer)",
            ),
            // The pass shades the whole window; past the main pass there is nothing to fog.
            (
                "    // Unpack the `volumetric_fog` settings.
",
                "    if any(position.xy > view.main_pass_viewport.zw) { return vec4(0.0); }
    // Unpack the `volumetric_fog` settings.
",
            ),
            (
                "let ndc_xy = frag_coord_to_ndc(frag_coord).xy;",
                "let ndc_xy = frag_coord.xy / view.main_pass_viewport.zw * vec2(2.0, -2.0) + vec2(-1.0, 1.0);",
            ),
        ],
    ),
];

/// Applies `BEVY_SHADER_PATCHES` once each shader has loaded; `--dlss-raw` leaves Bevy's shaders
/// as they ship, to compare.
#[cfg(feature = "dlss")]
fn patch_bevy_shaders(
    asset_server: Res<AssetServer>,
    mut shaders: ResMut<Assets<bevy::shader::Shader>>,
    mut handles: Local<Vec<(Handle<bevy::shader::Shader>, bool)>>,
    mut off: Local<Option<bool>>,
) {
    if *off.get_or_insert_with(|| std::env::args().any(|a| a == "--dlss-raw")) {
        return;
    }
    if handles.is_empty() {
        *handles = BEVY_SHADER_PATCHES
            .iter()
            .map(|(path, _)| (asset_server.load(*path), false))
            .collect();
    }
    for ((handle, done), (path, edits)) in handles.iter_mut().zip(BEVY_SHADER_PATCHES) {
        if *done {
            continue;
        }
        let Some(shader) = shaders.get(handle.id()) else {
            continue;
        };
        let bevy::shader::Source::Wesl(src) = &shader.source else {
            *done = true;
            continue;
        };
        let mut patched = src.to_string();
        for (from, to) in edits {
            if !patched.contains(from) {
                warn!("{path}: no {from:?} to patch; DLSS may draw it wrong");
            }
            patched = patched.replace(from, to);
        }
        *done = true;
        if let Some(mut shader) = shaders.get_mut(handle.id()) {
            shader.source = bevy::shader::Source::Wesl(patched.into());
            info!("patched {path} for DLSS's render scale");
        }
    }
}

/// Each DLSS view's own viewport, kept while the transmissive pass runs.
#[cfg(feature = "dlss")]
#[derive(Resource, Default)]
struct SavedViewports(Vec<(Entity, Option<bevy::camera::Viewport>)>);

/// Bevy 0.20.1's transmissive pass, when it copies the frame for refraction (`steps` above 0, the
/// default), sets its viewport from the camera alone and ignores `MainPassResolutionOverride`
/// (`bevy_pbr/src/transmission/node.rs`), so under DLSS's upscaling modes it drew the river and the
/// pond at the window's size and most of them fell outside the part DLSS reads. Around that pass
/// only, the camera's viewport is narrowed to the main pass's size.
#[cfg(feature = "dlss")]
fn narrow_for_transmission(
    mut saved: ResMut<SavedViewports>,
    mut views: Query<(
        Entity,
        &mut bevy::render::camera::ExtractedCamera,
        &bevy::camera::MainPassResolutionOverride,
    )>,
) {
    for (entity, mut camera, size) in &mut views {
        saved.0.push((entity, camera.viewport.clone()));
        camera.viewport =
            bevy::camera::Viewport::from_viewport_and_override(camera.viewport.as_ref(), Some(size));
    }
}

/// Puts back what `narrow_for_transmission` changed, for the passes after it.
#[cfg(feature = "dlss")]
fn restore_after_transmission(
    mut saved: ResMut<SavedViewports>,
    mut views: Query<&mut bevy::render::camera::ExtractedCamera>,
) {
    for (entity, viewport) in saved.0.drain(..) {
        if let Ok(mut camera) = views.get_mut(entity) {
            camera.viewport = viewport;
        }
    }
}

/// Whether the camera jumped rather than moved between two frames.
fn is_cut(prev: &Transform, t: &Transform) -> bool {
    prev.translation.distance(t.translation) > CUT_DISTANCE
        || prev.rotation.angle_between(t.rotation) > CUT_TURN
}

/// Drops the DLSS history across a camera cut, as `reset_on_cut` does for TAA.
#[cfg(feature = "dlss")]
fn reset_dlss_on_cut(
    mut camera: Query<(&Transform, &mut Dlss), With<MainCamera>>,
    mut last: Local<Option<Transform>>,
) {
    let Ok((t, mut dlss)) = camera.single_mut() else {
        *last = None;
        return;
    };
    if let Some(prev) = *last
        && is_cut(&prev, t)
    {
        dlss.reset = true;
    }
    *last = Some(*t);
}

/// `--burst N,K`: the frames before a `--shot`, counted the way `scripted_shot` counts them.
fn burst(
    mut commands: Commands,
    cli: Res<Cli>,
    burst: Option<Res<Burst>>,
    river: Res<River>,
    window: Option<Single<&Window, With<bevy::window::PrimaryWindow>>>,
    mut frame: Local<u32>,
) {
    let (Some(burst), Some(shot)) = (burst, cli.shot.as_ref()) else {
        return;
    };
    if burst.frames == 0
        || window.is_none_or(|w| w.physical_width() < 64 || w.physical_height() < 64)
        || river.gpu_steps == 0
    {
        return;
    }
    *frame += 1;
    for i in 1..=burst.frames {
        if cli.after.checked_sub(i * burst.every) == Some(*frame) {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(burst_path(shot, i)));
        }
    }
}

/// The rounds `--aa-bench` runs through its modes.
const AA_BENCH_ROUNDS: u32 = 3;

/// `--aa-bench K` and `--aa-modes`: the modes to cycle through, K frames each.
#[derive(Resource)]
struct AaBench {
    period: u32,
    modes: Vec<(String, AntiAlias)>,
    frame: u32,
    /// When the second half of the current stretch began: the GPU times count from there.
    since: Option<Instant>,
    /// Per mode, one entry per round.
    results: Vec<Vec<BenchRound>>,
}

/// GPU ms per frame, CPU frame ms, and each pass's GPU ms.
type BenchRound = (f64, f64, Vec<(String, f64)>);

fn aa_bench_args() -> Option<AaBench> {
    let all: Vec<String> = std::env::args().collect();
    let arg = |name: &str| {
        all.iter()
            .position(|a| a == name)
            .and_then(|i| all.get(i + 1).cloned())
    };
    let period: u32 = arg("--aa-bench")?.parse().ok().filter(|&k| k >= 40)?;
    let modes: Vec<(String, AntiAlias)> = arg("--aa-modes")
        .unwrap_or_else(|| "smaa,taa".into())
        .split(',')
        .filter_map(|m| AntiAlias::parse(m).map(|aa| (m.to_ascii_lowercase(), aa)))
        .collect();
    if modes.is_empty() {
        eprintln!("--aa-modes names no mode this build has");
        return None;
    }
    let n = modes.len();
    Some(AaBench {
        period,
        modes,
        frame: 0,
        since: None,
        results: vec![Vec::new(); n],
    })
}

/// The mean of a diagnostic's measurements taken since `since`.
fn mean_since(d: &bevy::diagnostic::Diagnostic, since: Instant) -> Option<f64> {
    let (sum, n) = d
        .measurements()
        .filter(|m| m.time >= since)
        .fold((0.0, 0u32), |(s, n), m| (s + m.value, n + 1));
    (n > 0).then(|| sum / n as f64)
}

/// `--aa-bench K`: see the module notes.
#[allow(clippy::too_many_arguments)]
fn aa_bench(
    mut commands: Commands,
    cli: Res<Cli>,
    river: Res<River>,
    bench: Option<ResMut<AaBench>>,
    mut settings: ResMut<Settings>,
    diagnostics: Res<DiagnosticsStore>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut b) = bench else { return };
    if river.gpu_steps == 0 {
        return;
    }
    let n = b.modes.len() as u32;
    let k = b.period;
    let seg = b.frame / k;
    let pos = b.frame % k;
    b.frame += 1;
    if seg >= n * AA_BENCH_ROUNDS {
        if seg == n * AA_BENCH_ROUNDS && pos == 0 {
            print_aa_bench(&b);
            exit.write(AppExit::Success);
        }
        return;
    }
    let (tag, mode) = b.modes[(seg % n) as usize].clone();
    if pos == 0 {
        settings.aa = mode;
        b.since = None;
    }
    if pos == k / 2 {
        b.since = Some(Instant::now());
    }
    if let Some(shot) = cli.shot.as_ref()
        && seg / n == AA_BENCH_ROUNDS - 1
    {
        let stem = shot.file_stem().and_then(|s| s.to_str()).unwrap_or("shot");
        let name = match k - 1 - pos {
            0 => Some(format!("{stem}_{tag}.png")),
            4 => Some(format!("{stem}_{tag}_m1.png")),
            8 => Some(format!("{stem}_{tag}_m2.png")),
            _ => None,
        };
        if let Some(name) = name {
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(shot.with_file_name(name)));
        }
    }
    if pos == k - 1
        && let Some(since) = b.since
    {
        let passes: Vec<(String, f64)> = diagnostics
            .iter()
            .filter(|d| d.path().as_str().ends_with("/elapsed_gpu"))
            .filter_map(|d| Some((d.path().as_str().to_owned(), mean_since(d, since)?)))
            .collect();
        let gpu = passes.iter().map(|p| p.1).sum();
        let frame = diagnostics
            .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
            .and_then(|d| mean_since(d, since))
            .unwrap_or(0.0);
        let i = (seg % n) as usize;
        println!("aa-bench round {} {tag}: GPU {gpu:.2} ms, frame {frame:.2} ms", seg / n + 1);
        b.results[i].push((gpu, frame, passes));
    }
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

fn print_aa_bench(b: &AaBench) {
    for ((tag, _), runs) in b.modes.iter().zip(&b.results) {
        let gpu: Vec<f64> = runs.iter().map(|r| r.0).collect();
        let frame: Vec<f64> = runs.iter().map(|r| r.1).collect();
        println!(
            "aa-bench {tag:18} GPU {:?} median {:.2} ms; frame median {:.2} ms",
            gpu.iter().map(|g| (g * 100.0).round() / 100.0).collect::<Vec<_>>(),
            median(gpu.clone()),
            median(frame)
        );
        let mut names: Vec<&String> = runs.iter().flat_map(|r| r.2.iter().map(|p| &p.0)).collect();
        names.sort();
        names.dedup();
        let mut rows: Vec<(f64, &String)> = names
            .into_iter()
            .map(|name| {
                let v = runs
                    .iter()
                    .map(|r| r.2.iter().find(|p| &p.0 == name).map_or(0.0, |p| p.1))
                    .collect();
                (median(v), name)
            })
            .collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        // The 14 dearest passes, and the anti-aliasing passes themselves wherever they rank.
        for (i, (ms, name)) in rows.iter().enumerate() {
            let aa_pass = ["smaa", "taa", "temporal", "sharpening", "river_cas", "dlss"]
                .iter()
                .any(|k| name.contains(k));
            if i < 14 || aa_pass {
                println!("    {ms:7.3} ms  {name}");
            }
        }
    }
}

/// `shots/a.png` -> `shots/a_m2.png` for the second frame back.
fn burst_path(shot: &std::path::Path, i: u32) -> PathBuf {
    let stem = shot.file_stem().and_then(|s| s.to_str()).unwrap_or("shot");
    shot.with_file_name(format!("{stem}_m{i}.png"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_modes() {
        assert_eq!(AntiAlias::parse("TAA"), Some(AntiAlias::Taa));
        assert_eq!(AntiAlias::parse("smaa"), Some(AntiAlias::Smaa));
        assert_eq!(AntiAlias::parse("fxaa"), None);
    }

    #[cfg(feature = "dlss")]
    #[test]
    fn parses_dlss_modes() {
        assert_eq!(
            AntiAlias::parse("dlss"),
            Some(AntiAlias::Dlss(DlssMode::Quality))
        );
        assert_eq!(
            AntiAlias::parse("DLSS-Balanced"),
            Some(AntiAlias::Dlss(DlssMode::Balanced))
        );
        assert_eq!(
            AntiAlias::parse("dlaa"),
            Some(AntiAlias::Dlss(DlssMode::Dlaa))
        );
        assert!(AntiAlias::Dlss(DlssMode::Quality).is_temporal());
        assert!(!AntiAlias::Smaa.is_temporal());
    }

    #[test]
    fn burst_names_follow_the_shot() {
        let p = burst_path(std::path::Path::new("shots/c5.png"), 3);
        assert_eq!(p, std::path::Path::new("shots/c5_m3.png"));
    }
}
