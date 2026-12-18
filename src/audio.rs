//! River sound driven by the simulation, and the plain spatial panning every sound shares.
//!
//! The river has five sound options ([`StreamStyle`]), switched live from the panel or with
//! `--stream`, so the owner can compare them by ear at one place
//! (`docs/research/2026-12-14-stream-sound-options.md`):
//!
//! - A: one stereo recording (bassimat's Dolomites stream, CC0), not positioned. Its level follows
//!   the distance from the listener to the nearest wet cell and the river's flow.
//! - B: the two microphones of a wide recording (bruno.auzet's Kervijen creek, CC0) as two mono
//!   emitters on the river's centerline at the point nearest the listener, one upstream and one
//!   downstream of it, moved every frame; plus sparse plinks near agitated water.
//! - C: the earlier layout. Bed emitters every 6 m along the channel and chute emitters at the
//!   most agitated water play two mono loops of TRP's brook, each from its own point in them.
//! - D: layers from different recordings: a low body everywhere, and mid babble and high sparkle
//!   at the two busiest chutes, louder as the water there breaks; plus plinks.
//! - E: synthesized bubbles (`tools/make_bubbles.py`), three loops crossfaded by how agitated the
//!   water near the listener is.
//!
//! Every option's gain is matched to option C's loudness at camera 3 (`--audio-check` prints the
//! estimate). No option sums copies of one signal: identical noise heard from several places
//! sums into a comb filter, and that was the thin, metallic ring of the first river. Positions
//! and flow references are found again whenever the rocks change.
//!
//! Panning is seedling's `SpatialBasicNode`: level and a gentle muffle by distance, and left-right
//! balance by direction. Steam Audio (HRTF, occlusion and ray-traced reflections) came out on
//! 2026-12-14; see `docs/research/2026-12-12-river-water-and-sound.md`.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_seedling::firewheel::dsp::distance_attenuation::DistanceAttenuation;
use bevy_seedling::firewheel::nodes::sampler::PlayFrom;
use bevy_seedling::prelude::*;

use crate::sim::Sim;

/// Agitation-placed chute emitters, at most.
const MAX_CHUTES: usize = 4;
/// Distance between bed emitters along the river, meters.
const BED_SPACING: f32 = 6.0;
/// Linear gain of each bed emitter at the flow it was placed at.
const BED_GAIN: f32 = 0.55;
/// Linear gain of a chute emitter at the agitation it was placed at.
const CHUTE_GAIN: f32 = 0.5;
/// Minimum spacing between chute emitters, meters.
const SPACING: f32 = 3.0;
/// Radius around an emitter that feeds its gain, meters: small for a chute, wide for the bed.
const CHUTE_RADIUS: f32 = 0.7;
const BED_RADIUS: f32 = 1.5;
/// The two brook loops and their length, seconds.
const STREAM_CLIPS: [&str; 2] = ["audio/stream_a.ogg", "audio/stream_b.ogg"];
const STREAM_SECONDS: f64 = 110.0;
/// Distance within which a sound plays at full level, meters; beyond it, level falls as 1/r.
const REFERENCE_DISTANCE: f32 = 1.0;

#[derive(Component)]
pub struct WaterEmitter {
    /// Smoothed linear gain.
    pub gain: f32,
    /// Agitation around the emitter when it was placed; its gain is the base gain at this level.
    pub reference: f32,
    /// A chute (small radius, `CHUTE_GAIN`) or a stretch of the bed (wide radius, `BED_GAIN`).
    pub chute: bool,
}

/// Whether the main bus is silent. On by default, so Stream Garden can run beside a game; `--sound` or M
/// turns it off.
#[derive(Resource)]
pub struct SoundMode {
    pub muted: bool,
}

/// A sound's own linear gain, before distance. Systems change this; [`apply_gain`] passes it to
/// the sound's panner, or to its volume node if it is not positioned.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub struct Gain(pub f32);

/// The panner every positioned sound plays through, at linear `gain`.
pub fn panner(gain: f32) -> SpatialBasicNode {
    SpatialBasicNode {
        volume: Volume::Linear(gain),
        // A sound hard to one side keeps a little of itself in the far ear, as in a real room.
        panning_threshold: 0.7,
        distance_attenuation: DistanceAttenuation {
            reference_distance: REFERENCE_DISTANCE,
            ..default()
        },
        ..default()
    }
}

/// What a positioned sound needs besides its `SamplePlayer` and `Transform`.
pub fn spatial(gain: f32) -> impl Bundle {
    (Gain(gain), sample_effects![panner(gain)])
}

/// Hands each changed [`Gain`] to its sound's panner.
pub fn apply_gain(
    sounds: Query<(&Gain, &SampleEffects), Changed<Gain>>,
    mut panners: Query<&mut SpatialBasicNode>,
    mut volumes: Query<&mut VolumeNode>,
) {
    for (gain, effects) in &sounds {
        let want = Volume::Linear(gain.0);
        if let Ok(mut panner) = panners.get_effect_mut(effects) {
            if panner.volume != want {
                panner.volume = want;
            }
        } else if let Ok(mut node) = volumes.get_effect_mut(effects)
            && node.volume != want
        {
            node.volume = want;
        }
    }
}

/// The level the panner gives a sound of linear `gain` at `distance` meters: full within
/// `REFERENCE_DISTANCE`, then falling as 1/r (seedling's inverse model with a rolloff of 1).
pub fn level_at(gain: f32, distance: f32) -> f32 {
    gain * REFERENCE_DISTANCE / distance.max(REFERENCE_DISTANCE)
}

/// Sets `gain` to `want` only on an audible change: every write marks the component changed.
pub fn set_gain(gain: &mut Gain, want: f32) {
    if (gain.0 - want).abs() > 0.01 || (want == 0.0) != (gain.0 == 0.0) {
        gain.0 = want;
    }
}

/// Points along the wet channel every `BED_SPACING`, at the depth-weighted middle of the water.
pub fn bed_spots(sim: &Sim) -> Vec<Vec3> {
    let mut spots = Vec::new();
    let length = sim.nx as f32 * sim.dx;
    let mut x = BED_SPACING * 0.5;
    while x < length {
        let i = ((x / sim.dx) as usize).min(sim.nx - 1);
        let (mut wz, mut w, mut top) = (0.0, 0.0, 0.0f32);
        for k in 0..sim.nz {
            let h = sim.h[k * sim.nx + i];
            if h > 0.02 {
                wz += h * (k as f32 + 0.5) * sim.dx;
                w += h;
                top = top.max(sim.surface(i, k));
            }
        }
        if w > 0.0 {
            spots.push(Vec3::new(x, top + 0.1, wz / w));
        }
        x += BED_SPACING;
    }
    spots
}

/// Agitation: speed times foam, summed in a disc around (x, z).
pub fn agitation(sim: &Sim, x: f32, z: f32, radius: f32) -> f32 {
    let r = (radius / sim.dx).ceil() as i32;
    let (ci, ck) = ((x / sim.dx) as i32, (z / sim.dx) as i32);
    let mut sum = 0.0;
    for dk in -r..=r {
        for di in -r..=r {
            let (i, k) = (ci + di, ck + dk);
            if i < 1
                || k < 1
                || i >= sim.nx as i32 - 1
                || k >= sim.nz as i32 - 1
                || di * di + dk * dk > r * r
            {
                continue;
            }
            let (u, w) = sim.cell_velocity(i as usize, k as usize);
            let c = k as usize * sim.nx + i as usize;
            sum += (u * u + w * w).sqrt() * (0.2 + sim.foam[c].min(1.0));
        }
    }
    sum * sim.dx * sim.dx
}

/// Picks emitter spots greedily: the most agitated cells, kept `SPACING` apart.
pub fn pick_spots(sim: &Sim) -> Vec<Vec3> {
    let mut cells: Vec<(f32, usize, usize)> = Vec::new();
    for k in (2..sim.nz - 2).step_by(2) {
        for i in (2..sim.nx - 2).step_by(2) {
            let c = k * sim.nx + i;
            if sim.h[c] < 0.02 {
                continue;
            }
            let (u, w) = sim.cell_velocity(i, k);
            cells.push(((u * u + w * w).sqrt() * (0.2 + sim.foam[c].min(1.0)), i, k));
        }
    }
    cells.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut spots: Vec<Vec3> = Vec::new();
    for (_, i, k) in cells {
        let p = Vec3::new(
            (i as f32 + 0.5) * sim.dx,
            sim.surface(i, k) + 0.1,
            (k as f32 + 0.5) * sim.dx,
        );
        if spots.iter().all(|s| s.xz().distance(p.xz()) > SPACING) {
            spots.push(p);
            if spots.len() == MAX_CHUTES {
                break;
            }
        }
    }
    spots
}

/// Where emitter `n` starts in its loop. Emitters alternate between the two loops; along each,
/// starts step by the golden ratio of its length, which keeps any number of them apart.
pub fn start_offset(n: usize) -> f64 {
    ((n / 2) as f64 * 0.618_034 * STREAM_SECONDS) % STREAM_SECONDS
}

/// Option C's emitters: chutes at the most agitated water, then beds along the channel.
fn spawn_emitters(commands: &mut Commands, assets: &AssetServer, sim: &Sim) {
    let chutes = pick_spots(sim).into_iter().map(|p| (p, true));
    let beds = bed_spots(sim).into_iter().map(|p| (p, false));
    for (n, (p, chute)) in chutes.chain(beds).enumerate() {
        let radius = if chute { CHUTE_RADIUS } else { BED_RADIUS };
        let clip = STREAM_CLIPS[n % 2];
        commands.spawn((
            WaterEmitter {
                gain: 0.0,
                reference: agitation(sim, p.x, p.z, radius).max(1e-3),
                chute,
            },
            StreamVoice::new(clip, Role::Emitter),
            SamplePlayer::new(assets.load(clip)).looping(),
            PlaybackSettings::default().with_play_from(PlayFrom::Seconds(start_offset(n))),
            spatial(0.0),
            Transform::from_translation(p),
            Name::new(if chute { "stream chute" } else { "stream bed" }),
        ));
    }
}

/// The gain of an emitter whose agitation is now `ratio` times what it was placed at: quieter as
/// the flow there drops, a little louder as it rises.
pub fn emitter_gain(chute: bool, ratio: f32) -> f32 {
    let base = if chute { CHUTE_GAIN } else { BED_GAIN };
    base * ratio.clamp(0.0, 1.6).powf(0.6)
}

/// Follows the simulation: each emitter's gain tracks the agitation around it.
pub fn drive_emitters(
    sim: &Sim,
    dt: f32,
    emitters: &mut Query<(&mut WaterEmitter, &Transform, &mut Gain)>,
) {
    for (mut em, tf, mut gain) in emitters.iter_mut() {
        let radius = if em.chute { CHUTE_RADIUS } else { BED_RADIUS };
        let a = agitation(sim, tf.translation.x, tf.translation.z, radius);
        let target = emitter_gain(em.chute, a / em.reference);
        em.gain += (target - em.gain) * (dt * 2.0).min(1.0);
        set_gain(&mut gain, em.gain);
    }
}

/// How the river sounds. The panel's "Stream" box and `--stream a|b|c|d|e` switch it live, so the
/// options can be compared by ear at one camera (`docs/research/2026-12-14-stream-sound-options.md`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StreamStyle {
    /// One stereo recording, not positioned; its level follows the distance to the water.
    #[default]
    A,
    /// A stereo recording split into two mono emitters that follow the listener along the river,
    /// plus sparse plinks.
    B,
    /// Eight mono emitters along the channel and at the chutes, playing two loops.
    C,
    /// Layers: a low body everywhere, mid babble and high sparkle at the chutes, plus plinks.
    D,
    /// Synthesized bubbles, crossfaded by how agitated the water near the listener is.
    E,
}

impl StreamStyle {
    pub const ALL: [StreamStyle; 5] = [Self::A, Self::B, Self::C, Self::D, Self::E];

    /// The option's name in the panel.
    pub fn label(self) -> &'static str {
        match self {
            Self::A => "A: stereo bed",
            Self::B => "B: following pair",
            Self::C => "C: eight emitters",
            Self::D => "D: layers",
            Self::E => "E: synthesized bubbles",
        }
    }

    /// One hover note per option, in plain words.
    pub fn note(self) -> &'static str {
        match self {
            Self::A => {
                "One stereo recording of a mountain stream, heard from no particular direction. It grows louder as you near the water."
            }
            Self::B => {
                "A wide stereo recording, its two microphones placed on the river beside you and moving with you, plus small plinks near fast water."
            }
            Self::C => {
                "The previous sound: eight single-microphone emitters along the channel and at the chutes."
            }
            Self::D => {
                "A low body you hear everywhere, a mid babble and a high sparkle at the two busiest chutes, and plinks."
            }
            Self::E => {
                "Bubbles synthesized offline, no recording; calm, lively and rushing loops blend as the water near you changes."
            }
        }
    }

    /// Parses `--stream a|b|c|d|e`.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|st| format!("{st:?}").eq_ignore_ascii_case(s))
    }

    /// Whether the option scatters plinks near agitated water.
    fn plinks(self) -> bool {
        matches!(self, Self::B | Self::D)
    }
}

/// Every stream clip and its integrated loudness, LUFS, as `tools/make_loops.py` and
/// `tools/make_bubbles.py` measured it. `--audio-check` adds these to the gains to compare the
/// options' loudness.
pub const CLIPS: [(&str, f32); 11] = [
    (STREAM_CLIPS[0], -24.2),
    (STREAM_CLIPS[1], -24.2),
    (BED_CLIP, -26.0),
    (PAIR_CLIPS[0], -28.3),
    (PAIR_CLIPS[1], -27.9),
    (BODY_CLIP, -26.1),
    (BABBLE_CLIP, -26.2),
    (SPARKLE_CLIP, -34.5),
    (BUBBLE_CLIPS[0], -25.9),
    (BUBBLE_CLIPS[1], -26.0),
    (BUBBLE_CLIPS[2], -26.0),
];

/// The loudness of a stream clip, LUFS.
pub fn clip_lufs(clip: &str) -> Option<f32> {
    CLIPS.iter().find(|c| c.0 == clip).map(|c| c.1)
}

const BED_CLIP: &str = "audio/stream_bed_869104.ogg";
const PAIR_CLIPS: [&str; 2] = ["audio/stream_l_690325.ogg", "audio/stream_r_690325.ogg"];
const BODY_CLIP: &str = "audio/layer_body_869104.ogg";
const BABBLE_CLIP: &str = "audio/layer_babble_423623.ogg";
/// The babble loop is 90 s (the recording is 96 s); the others are 110 s.
const BABBLE_SECONDS: f64 = 90.0;
const SPARKLE_CLIP: &str = "audio/layer_sparkle_690325.ogg";
const BUBBLE_CLIPS: [&str; 3] = [
    "audio/proc_low.ogg",
    "audio/proc_mid.ogg",
    "audio/proc_high.ogg",
];
/// Plinks cut by `tools/make_plinks.py`.
const PLINKS: usize = 32;

/// Base linear gains, matched so every option is within 1 LU of option C at camera 3
/// (`--audio-check --cam 3 --stream x`).
const A_GAIN: f32 = 0.6;
const B_GAIN: f32 = 0.98;
const D_BODY_GAIN: f32 = 0.46;
const D_BABBLE_GAIN: f32 = 0.48;
const D_SPARKLE_GAIN: f32 = 0.9;
const E_GAIN: f32 = 0.6;
const PLINK_GAIN: f32 = 0.35;
/// D's babble and sparkle emitters, at the most agitated spots.
const D_SPOTS: usize = 2;
/// Half the spacing of B's pair along the river, meters: at least 0.75 m, and wider as the
/// listener backs away, so the two keep about 22 degrees either side of the closest point.
const PAIR_HALF: (f32, f32) = (0.75, 3.0);
const PAIR_SPREAD: f32 = 0.4;
/// Plinks land within this distance of the river point nearest the listener, meters, at random
/// gaps between these, seconds (shorter where the water is busier).
const PLINK_REACH: f32 = 4.0;
const PLINK_GAP: (f32, f32) = (0.4, 3.0);
/// Spacing of the centerline points along the river, meters.
const CENTERLINE_STEP: f32 = 0.25;

/// What one stream voice does each frame.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    /// One of option C's emitters; [`WaterEmitter`] drives it.
    Emitter,
    /// Not positioned; level by the distance to the nearest water and the river's flow.
    Bed,
    /// One of B's pair: on the river at the point nearest the listener, this many half-spacings
    /// along the flow (-1 upstream, 1 downstream).
    Follow(f32),
    /// Fixed at a busy spot; gain is `base` times the agitation there, relative to when it was
    /// placed, to the power `power`.
    Spot {
        reference: f32,
        base: f32,
        power: f32,
    },
    /// One of E's three synthesized loops (0 calm, 1 lively, 2 rushing), not positioned.
    Layer(usize),
}

/// A sound that is part of the river, whichever option plays.
#[derive(Component, Clone, Copy, Debug)]
pub struct StreamVoice {
    /// The clip it loops, for `--audio-check`.
    pub clip: &'static str,
    pub role: Role,
    /// Smoothed linear gain.
    pub gain: f32,
}

impl StreamVoice {
    fn new(clip: &'static str, role: Role) -> Self {
        Self {
            clip,
            role,
            gain: 0.0,
        }
    }
}

/// A one-shot plink near agitated water.
#[derive(Component)]
pub struct Plink;

/// Plinks played since start, for `--audio-check`.
pub static PLINKS_PLAYED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// What the stream needs to remember between frames.
pub struct StreamState {
    /// The option now playing, once spawned.
    pub style: Option<StreamStyle>,
    /// Points along the middle of the wet channel, upstream to downstream.
    centerline: Vec<Vec3>,
    /// The river's mean activity when the option was spawned.
    reference: f32,
    /// Seconds until the next plink.
    plink_in: f32,
    rng: crate::bed::Rng,
}

impl Default for StreamState {
    fn default() -> Self {
        Self {
            style: None,
            centerline: Vec::new(),
            reference: 1.0,
            plink_in: 1.0,
            rng: crate::bed::Rng::new(4127),
        }
    }
}

/// The level of a non-positioned layer at `distance` meters from the nearest water: full within
/// 1 m, easing down to 0.15 by 10 m, so the bed still says "river" from across the garden.
pub fn proximity(distance: f32) -> f32 {
    const FLOOR: f32 = 0.15;
    FLOOR + (1.0 - FLOOR) * (1.0 - crate::bed::smoothstep(1.0, 10.0, distance))
}

/// The gain factor for flow `ratio` times what it was when the option spawned: the same curve
/// as option C's emitters.
pub fn flow_gain(ratio: f32) -> f32 {
    ratio.clamp(0.0, 1.6).powf(0.6)
}

/// Equal-power weights of E's three loops at activity `x` (0 calm, 1 as lively as the river's
/// mean, 2 or more rushing).
pub fn layer_weights(x: f32) -> [f32; 3] {
    let u = x.clamp(0.0, 2.0);
    let i = (u.floor() as usize).min(1);
    let f = (u - i as f32) * std::f32::consts::FRAC_PI_2;
    let mut w = [0.0; 3];
    w[i] = f.cos();
    w[i + 1] = f.sin();
    w
}

/// The point of a polyline nearest `p` (in the ground plane, its height interpolated) and the
/// polyline's direction there.
pub fn closest_on_line(line: &[Vec3], p: Vec2) -> Option<(Vec3, Vec2)> {
    match line {
        [] => None,
        [only] => Some((*only, Vec2::X)),
        _ => line
            .windows(2)
            .map(|seg| {
                let (a, b) = (seg[0], seg[1]);
                let ab = b.xz() - a.xz();
                let t = ((p - a.xz()).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
                let at = a.lerp(b, t);
                (at.xz().distance_squared(p), at, ab.normalize_or(Vec2::X))
            })
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, at, dir)| (at, dir)),
    }
}

/// Where one of B's pair goes: `side` half-spacings along the river from the point `at` nearest
/// a listener `away` meters off, where the river runs along `dir`.
pub fn pair_position(at: Vec3, dir: Vec2, away: f32, side: f32) -> Vec3 {
    let half = (PAIR_SPREAD * away).clamp(PAIR_HALF.0, PAIR_HALF.1);
    at + Vec3::new(dir.x, 0.0, dir.y) * side * half
}

/// The middle of the wet channel every `CENTERLINE_STEP`, a little above the surface.
pub fn centerline(sim: &Sim) -> Vec<Vec3> {
    let step = ((CENTERLINE_STEP / sim.dx).round() as usize).max(1);
    let mut line = Vec::new();
    for i in (0..sim.nx).step_by(step) {
        let (mut wz, mut w, mut top) = (0.0, 0.0, f32::MIN);
        for k in 0..sim.nz {
            let h = sim.h[k * sim.nx + i];
            if h > 0.02 {
                wz += h * (k as f32 + 0.5) * sim.dx;
                w += h;
                top = top.max(sim.surface(i, k));
            }
        }
        if w > 0.0 {
            line.push(Vec3::new((i as f32 + 0.5) * sim.dx, top + 0.1, wz / w));
        }
    }
    line
}

/// The wet water surface nearest `p`, and how far it is (meters, in 3D).
pub fn nearest_water(sim: &Sim, p: Vec3) -> Option<(Vec3, f32)> {
    let mut best: Option<(Vec3, f32)> = None;
    for k in (0..sim.nz).step_by(2) {
        for i in (0..sim.nx).step_by(2) {
            if sim.h[k * sim.nx + i] <= 0.02 {
                continue;
            }
            let at = Vec3::new(
                (i as f32 + 0.5) * sim.dx,
                sim.surface(i, k),
                (k as f32 + 0.5) * sim.dx,
            );
            let d = at.distance_squared(p);
            if best.is_none_or(|b| d < b.1) {
                best = Some((at, d));
            }
        }
    }
    best.map(|(at, d)| (at, d.sqrt()))
}

/// Mean agitation (speed times foam, as in [`agitation`]) over the wet cells.
pub fn activity(sim: &Sim) -> f32 {
    let (mut sum, mut n) = (0.0, 0u32);
    for k in (1..sim.nz - 1).step_by(2) {
        for i in (1..sim.nx - 1).step_by(2) {
            let c = k * sim.nx + i;
            if sim.h[c] <= 0.02 {
                continue;
            }
            let (u, w) = sim.cell_velocity(i, k);
            sum += (u * u + w * w).sqrt() * (0.2 + sim.foam[c].min(1.0));
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { sum / n as f32 }
}

/// Activity in a disc of `radius` around (x, z), as a multiple of `mean` (dry cells count as calm).
fn local_activity(sim: &Sim, x: f32, z: f32, radius: f32, mean: f32) -> f32 {
    let area = std::f32::consts::PI * radius * radius;
    agitation(sim, x, z, radius) / area / mean.max(1e-4)
}

/// Every sound that belongs to the river, whichever option plays.
type AnyStreamSound = Or<(With<StreamVoice>, With<WaterEmitter>, With<Plink>)>;

/// Everything the stream's systems touch: the voices of whichever option plays, and its state.
#[derive(SystemParam)]
pub struct Stream<'w, 's> {
    commands: Commands<'w, 's>,
    assets: Res<'w, AssetServer>,
    listener: Option<Single<'w, 's, &'static GlobalTransform, With<SpatialListener3D>>>,
    voices: Query<
        'w,
        's,
        (
            &'static mut StreamVoice,
            Option<&'static mut Transform>,
            &'static mut Gain,
        ),
        Without<WaterEmitter>,
    >,
    emitters: Query<
        'w,
        's,
        (
            &'static mut WaterEmitter,
            &'static Transform,
            &'static mut Gain,
        ),
    >,
    old: Query<'w, 's, Entity, AnyStreamSound>,
    state: Local<'s, StreamState>,
}

impl Stream<'_, '_> {
    /// The option now playing, if any has been spawned.
    pub fn style(&self) -> Option<StreamStyle> {
        self.state.style
    }

    /// Clears the old voices and starts `style` for the river as it is now.
    pub fn respawn(&mut self, style: StreamStyle, sim: &Sim) {
        for e in &self.old {
            self.commands.entity(e).despawn();
        }
        let state = &mut *self.state;
        state.style = Some(style);
        state.centerline = centerline(sim);
        state.reference = activity(sim).max(1e-4);
        state.plink_in = 1.0;
        let (commands, assets) = (&mut self.commands, &*self.assets);
        let looped = |clip: &'static str| SamplePlayer::new(assets.load(clip)).looping();
        let from = |s: f64| PlaybackSettings::default().with_play_from(PlayFrom::Seconds(s));
        // A non-positioned voice: a volume node in place of the panner.
        fn bed(
            commands: &mut Commands,
            assets: &AssetServer,
            clip: &'static str,
            role: Role,
            name: &'static str,
        ) {
            commands.spawn((
                StreamVoice::new(clip, role),
                SamplePlayer::new(assets.load(clip)).looping(),
                Gain(0.0),
                sample_effects![VolumeNode {
                    volume: Volume::SILENT,
                    ..default()
                }],
                Name::new(name),
            ));
        }
        match style {
            StreamStyle::A => bed(commands, assets, BED_CLIP, Role::Bed, "stream A bed"),
            StreamStyle::B => {
                let at = state.centerline.first().copied().unwrap_or_default();
                // Both microphones from the same moment, so the pair keeps its stereo image.
                for (clip, side, name) in [
                    (PAIR_CLIPS[0], -1.0, "stream B upstream"),
                    (PAIR_CLIPS[1], 1.0, "stream B downstream"),
                ] {
                    commands.spawn((
                        StreamVoice::new(clip, Role::Follow(side)),
                        looped(clip),
                        spatial(0.0),
                        Transform::from_translation(at),
                        Name::new(name),
                    ));
                }
            }
            StreamStyle::C => spawn_emitters(commands, assets, sim),
            StreamStyle::D => {
                bed(commands, assets, BODY_CLIP, Role::Bed, "stream D body");
                for (n, p) in pick_spots(sim).into_iter().take(D_SPOTS).enumerate() {
                    let reference = agitation(sim, p.x, p.z, CHUTE_RADIUS).max(1e-3);
                    // Different recordings, and starts far apart, so no two voices sum to a comb.
                    for (clip, base, power, start, lift, name) in [
                        (
                            BABBLE_CLIP,
                            D_BABBLE_GAIN,
                            0.6,
                            n as f64 * BABBLE_SECONDS * 0.5,
                            0.0,
                            "stream D babble",
                        ),
                        (
                            SPARKLE_CLIP,
                            D_SPARKLE_GAIN,
                            1.0,
                            n as f64 * STREAM_SECONDS * 0.5 + 17.0,
                            0.15,
                            "stream D sparkle",
                        ),
                    ] {
                        commands.spawn((
                            StreamVoice::new(
                                clip,
                                Role::Spot {
                                    reference,
                                    base,
                                    power,
                                },
                            ),
                            looped(clip),
                            from(start),
                            spatial(0.0),
                            Transform::from_translation(p + Vec3::Y * lift),
                            Name::new(name),
                        ));
                    }
                }
            }
            StreamStyle::E => {
                for (n, name) in ["stream E calm", "stream E lively", "stream E rushing"]
                    .into_iter()
                    .enumerate()
                {
                    bed(commands, assets, BUBBLE_CLIPS[n], Role::Layer(n), name);
                }
            }
        }
    }

    /// Follows the listener and the simulation: gains, the pair's place, and plinks.
    pub fn drive(&mut self, sim: &Sim, dt: f32) {
        let Some(style) = self.state.style else {
            return;
        };
        if style == StreamStyle::C {
            drive_emitters(sim, dt, &mut self.emitters);
            return;
        }
        let ear = self
            .listener
            .as_ref()
            .map_or(Vec3::ZERO, |l| l.translation());
        let state = &mut *self.state;
        let flow = flow_gain(activity(sim) / state.reference);
        let (near, away) = nearest_water(sim, ear).unwrap_or((ear, 100.0));
        let reach = proximity(away);
        let closest = closest_on_line(&state.centerline, ear.xz());
        let busy = local_activity(sim, near.x, near.z, 1.5, state.reference);
        let weights = layer_weights(busy);
        let ease = (dt * 2.0).min(1.0);
        for (mut voice, tf, mut gain) in &mut self.voices {
            let target = match voice.role {
                Role::Emitter => continue,
                Role::Bed => {
                    let base = if voice.clip == BODY_CLIP {
                        D_BODY_GAIN
                    } else {
                        A_GAIN
                    };
                    base * reach * flow
                }
                Role::Follow(side) => {
                    if let (Some(mut tf), Some((at, dir))) = (tf, closest) {
                        let to = pair_position(at, dir, ear.xz().distance(at.xz()), side);
                        if tf.translation != to {
                            tf.translation = to;
                        }
                    }
                    B_GAIN * flow
                }
                Role::Spot {
                    reference,
                    base,
                    power,
                } => {
                    let at = tf.map_or(Vec3::ZERO, |tf| tf.translation);
                    let ratio = agitation(sim, at.x, at.z, CHUTE_RADIUS) / reference;
                    base * ratio.clamp(0.0, 1.6).powf(power)
                }
                Role::Layer(n) => E_GAIN * reach * weights[n],
            };
            voice.gain += (target - voice.gain) * ease;
            set_gain(&mut gain, voice.gain);
        }
        if style.plinks() {
            state.plink_in -= dt;
            if state.plink_in <= 0.0 {
                let center = closest.map_or(near, |c| c.0);
                let rate = self.plink(sim, center, flow);
                let state = &mut *self.state;
                state.plink_in = state.rng.range(PLINK_GAP.0, PLINK_GAP.1) / rate.clamp(0.5, 2.0);
            }
        }
    }

    /// Plays one plink at the busiest of a few random wet points near `center`; returns how busy
    /// the water there is (1 is the river's mean).
    fn plink(&mut self, sim: &Sim, center: Vec3, flow: f32) -> f32 {
        let state = &mut *self.state;
        let mut best: Option<(f32, Vec3)> = None;
        for _ in 0..8 {
            let r = PLINK_REACH * state.rng.unit().sqrt();
            let a = state.rng.range(0.0, std::f32::consts::TAU);
            let (x, z) = (center.x + r * a.cos(), center.z + r * a.sin());
            let (i, k) = ((x / sim.dx) as i32, (z / sim.dx) as i32);
            if i < 1 || k < 1 || i >= sim.nx as i32 - 1 || k >= sim.nz as i32 - 1 {
                continue;
            }
            let (i, k) = (i as usize, k as usize);
            if sim.h[k * sim.nx + i] <= 0.02 {
                continue;
            }
            let busy = local_activity(sim, x, z, 0.4, state.reference);
            if best.is_none_or(|b| busy > b.0) {
                best = Some((busy, Vec3::new(x, sim.surface(i, k) + 0.03, z)));
            }
        }
        let Some((busy, at)) = best else {
            return 0.5;
        };
        let n = (state.rng.next_u32() as usize) % PLINKS;
        let gain = PLINK_GAIN * flow * busy.clamp(0.3, 1.5).sqrt() * state.rng.range(0.5, 1.0);
        self.commands.spawn((
            Plink,
            SamplePlayer::new(self.assets.load(format!("audio/plink_{n:02}.ogg"))),
            spatial(gain),
            Transform::from_translation(at),
            Name::new("plink"),
        ));
        PLINKS_PLAYED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        busy
    }
}

/// The tsukubai's trickle (`tools/trickle.py`): a fixed source at the bowl, quiet enough that it
/// only comes through when you kneel beside it and the river is a few meters off.
#[derive(Component)]
pub struct Trickle;

const TRICKLE_GAIN: f32 = 0.55;

pub fn spawn_trickle(commands: &mut Commands, assets: &AssetServer, at: Vec3) {
    commands.spawn((
        Trickle,
        SamplePlayer::new(assets.load("audio/tsukubai_trickle.ogg")).looping(),
        spatial(TRICKLE_GAIN),
        Transform::from_translation(at),
        Name::new("tsukubai trickle"),
    ));
}

/// The suikinkutsu under the tsukubai (`tools/suikinkutsu.py`): drips ringing a buried jar.
#[derive(Component)]
pub struct Suikinkutsu;

const SUIKINKUTSU_GAIN: f32 = 0.5;

pub fn spawn_suikinkutsu(commands: &mut Commands, assets: &AssetServer, at: Vec3) {
    commands.spawn((
        Suikinkutsu,
        SamplePlayer::new(assets.load("audio/suikinkutsu.ogg")).looping(),
        spatial(SUIKINKUTSU_GAIN),
        Transform::from_translation(at),
        Name::new("suikinkutsu"),
    ));
}

/// A frog voice (`tools/frogs.py`): a looping chorus at the pond or a river bank, silent in the
/// afternoon and coming in as the sun goes down.
#[derive(Component)]
pub struct Frogs;

/// Linear gain of each frog chorus at full dusk.
const FROG_GAIN: f32 = 0.5;

/// Where the frogs sing: at the pond's far edge and in the reeds of either bank, apart from the
/// tsukubai and the shishi-odoshi so each sound keeps its own place.
pub fn frog_spots(bed: &crate::bed::Bed) -> Vec<Vec3> {
    let shape = crate::bed::Bed::shape();
    let noise = crate::trees::land_noise();
    let len = bed.length();
    let mut spots = Vec::new();
    for (x, side, out) in [(len * 0.22, -1.0, 0.7), (len * 0.68, -1.0, 0.5)] {
        let z = shape.center_z(x) + side * (shape.half_width(x) + out);
        spots.push(Vec3::new(
            x,
            crate::trees::ground_at(bed, &noise, x, z) + 0.05,
            z,
        ));
    }
    if let Some((center, water)) = crate::pond::pond_center(bed) {
        let toward_eye = (crate::pond::pond_view(bed).0 - center)
            .xz()
            .normalize_or(Vec2::X);
        let far = center - Vec3::new(toward_eye.x, 0.0, toward_eye.y) * 0.9;
        spots.push(Vec3::new(far.x, water + 0.03, far.z));
    }
    spots
}

pub fn spawn_frogs(commands: &mut Commands, assets: &AssetServer, spots: &[Vec3]) {
    for (n, at) in spots.iter().enumerate() {
        commands.spawn((
            Frogs,
            SamplePlayer::new(assets.load(format!("audio/frogs_{}.ogg", n % 3))).looping(),
            spatial(0.0),
            Transform::from_translation(*at),
            Name::new("frogs"),
        ));
    }
}

/// The frogs follow the evening, through the soundscape's frog layer.
pub fn drive_frogs(scape: Res<Soundscape>, mut sources: Query<&mut Gain, With<Frogs>>) {
    let gain = FROG_GAIN * scape.now.frogs;
    for mut source in &mut sources {
        set_gain(&mut source, gain);
    }
}

/// How the leaves sound in the wind. The panel's "Leaves" box and `--leaves a|b|c|d` switch it
/// live, so the options can be compared by ear (`docs/research/2026-12-14-leaf-sound-options.md`).
/// Every option plays from the same trees ([`crate::scenery::leaf_spots`]) at the same loudness.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LeafStyle {
    /// A recording of wind in summer trees, one microphone to each tree in turn.
    #[default]
    A,
    /// A recording of one tree close by in gusts, the far treetops roaring in its lulls.
    B,
    /// A green canopy synthesized offline (`tools/canopy.py`).
    C,
    /// The old dry bamboo rustle (`tools/rustle.py`), for comparison.
    D,
}

impl LeafStyle {
    pub const ALL: [LeafStyle; 4] = [Self::A, Self::B, Self::C, Self::D];

    /// The option's name in the panel.
    pub fn label(self) -> &'static str {
        match self {
            Self::A => "A: summer trees",
            Self::B => "B: gusty close tree",
            Self::C => "C: synthesized canopy",
            Self::D => "D: dry rustle (old)",
        }
    }

    /// One hover note per option, in plain words.
    pub fn note(self) -> &'static str {
        match self {
            Self::A => {
                "A recording of wind in summer trees: a soft, full rush with little clicking. Each tree plays one of its two microphones."
            }
            Self::B => {
                "A recording of one tree close by in gusts, with the far treetops roaring between them. Darker and more changeable than A."
            }
            Self::C => {
                "No recording: a green canopy synthesized offline, a smooth rush around 1.4 kHz that brightens at each gust."
            }
            Self::D => {
                "The old synthesized bamboo rustle: bright, papery and full of ticks. It now plays from every tree, at the others' loudness."
            }
        }
    }

    /// Parses `--leaves a|b|c|d`.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|st| format!("{st:?}").eq_ignore_ascii_case(s))
    }

    /// The clips the trees take in turn, their length in seconds and their integrated loudness,
    /// LUFS, as `tools/make_loops.py`, `tools/canopy.py` and ffmpeg's ebur128 measured them.
    pub fn clips(self) -> (&'static [&'static str], f64, f32) {
        match self {
            Self::A => (
                &["audio/leaf_a0_403051.ogg", "audio/leaf_a1_403051.ogg"],
                76.0,
                -26.25,
            ),
            Self::B => (
                &["audio/leaf_b0_523389.ogg", "audio/leaf_b1_523389.ogg"],
                130.0,
                -27.2,
            ),
            Self::C => (&["audio/canopy.ogg"], 40.0, -22.4),
            Self::D => (&["audio/rustle.ogg"], 30.0, -16.2),
        }
    }

    /// A tree's gain, as a fraction of its base, in still air and at a gust's crest. The
    /// recordings already swell on their own, so the game's gust moves them less.
    fn gust_range(self) -> (f32, f32) {
        match self {
            Self::A | Self::B => (0.6, 1.2),
            Self::C => (0.45, 1.25),
            Self::D => (0.3, 1.3),
        }
    }

    /// The linear gain that brings a clip of this option to `LEAF_LUFS` at its reference distance.
    pub fn base_gain(self) -> f32 {
        10f32.powf((LEAF_LUFS - self.clips().2) / 20.0)
    }
}

/// Each tree's loudness at its reference distance, LUFS, before the gust. Matched across the
/// options. Set with `tools/mix.py` so the 19 trees are heard plainly but stay under the water:
/// about 3 dB under the river at camera 3, on the bank, and 2 dB under at camera 9, beside a tree.
pub const LEAF_LUFS: f32 = -30.0;

/// The trees' sound points, from [`crate::scenery::leaf_spots`].
#[derive(Resource)]
pub struct LeafSpots(pub Vec<Vec3>);

/// Wind in one tree's leaves, louder as each gust reaches it.
#[derive(Component)]
pub struct Rustle {
    at: Vec2,
    base: f32,
    range: (f32, f32),
}

/// Starts `style` in every tree. Neighbors take the option's clips in turn, and each tree starts
/// at its own point in the loop, spread by the golden ratio, so no two trees sum to a comb.
pub fn spawn_rustle(
    commands: &mut Commands,
    assets: &AssetServer,
    spots: &[Vec3],
    style: LeafStyle,
) {
    let (clips, seconds, _) = style.clips();
    let (base, range) = (style.base_gain(), style.gust_range());
    for (n, at) in spots.iter().enumerate() {
        let start = (n as f64 * 0.618_034).fract() * seconds;
        commands.spawn((
            Rustle {
                at: at.xz(),
                base,
                range,
            },
            SamplePlayer::new(assets.load(clips[n % clips.len()])).looping(),
            PlaybackSettings::default().with_play_from(PlayFrom::Seconds(start)),
            spatial(base * range.0),
            Transform::from_translation(*at),
            Name::new("leaves"),
        ));
    }
}

/// Starts the option the panel names, and again whenever it changes.
pub fn switch_leaves(
    mut commands: Commands,
    assets: Res<AssetServer>,
    settings: Res<crate::panel::Settings>,
    spots: Option<Res<LeafSpots>>,
    old: Query<Entity, With<Rustle>>,
    mut playing: Local<Option<LeafStyle>>,
) {
    let Some(spots) = spots else {
        return;
    };
    if *playing == Some(settings.leaves) {
        return;
    }
    *playing = Some(settings.leaves);
    for e in &old {
        commands.entity(e).despawn();
    }
    spawn_rustle(&mut commands, &assets, &spots.0, settings.leaves);
}

/// A tree's gain for a gust of strength `gust` (0 to 1).
pub fn rustle_gain(base: f32, range: (f32, f32), gust: f32) -> f32 {
    base * (range.0 + (range.1 - range.0) * gust)
}

/// Each tree rustles louder as a gust front reaches it, and the whole canopy quiets as the night
/// air stills (the soundscape's wind layer).
pub fn drive_rustle(
    wind: Res<crate::wind::Wind>,
    scape: Res<Soundscape>,
    mut trees: Query<(&Rustle, &mut Gain)>,
) {
    // The wind's own clock, so a crown rustles as the shader bends it, scripted runs included.
    let drift = wind.drift();
    for (r, mut source) in &mut trees {
        set_gain(
            &mut source,
            scape.now.wind * rustle_gain(r.base, r.range, crate::wind::gust(r.at, drift)),
        );
    }
}

/// A temple bell tolling far beyond the hills at dusk (`tools/bell.py`): not placed in the
/// scene, since a sound that far off arrives from no clear direction, only quieter and darker.
#[derive(Component)]
pub struct Bell;

/// The bell's peak gain at full dusk, and the seconds between tolls.
const BELL_GAIN: f32 = 0.09;
const BELL_GAP: (f32, f32) = (70.0, 110.0);

/// When the bell next tolls, and how many times it has.
#[derive(Resource)]
pub struct BellClock {
    next: Option<f32>,
    pub tolls: u32,
    rng: crate::bed::Rng,
}

impl Default for BellClock {
    fn default() -> Self {
        Self {
            next: None,
            tolls: 0,
            rng: crate::bed::Rng::new(1186),
        }
    }
}

/// The bell's gain at this point of the evening: silent until Dusk 0.55.
pub fn bell_gain(dusk: f32) -> f32 {
    BELL_GAIN * crate::bed::smoothstep(0.55, 0.9, dusk)
}

/// Tolls the bell once soon after the evening reaches it, then every minute and a half or so.
pub fn toll_bell(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<AssetServer>,
    settings: Res<crate::panel::Settings>,
    mut clock: ResMut<BellClock>,
) {
    let gain = bell_gain(settings.dusk);
    let t = time.elapsed_secs();
    if gain <= 0.0 {
        clock.next = None;
        return;
    }
    let next = *clock.next.get_or_insert(t + 1.5);
    if t < next {
        return;
    }
    commands.spawn((
        SamplePlayer::new(assets.load("audio/bell.ogg")).with_volume(Volume::Linear(gain)),
        Bell,
        Name::new("temple bell"),
    ));
    clock.tolls += 1;
    let gap = clock.rng.range(BELL_GAP.0, BELL_GAP.1);
    clock.next = Some(t + gap);
}

// The garden's life through the day. One mixer ([`layers`]) sets each layer's level from the
// Dusk and Night sliders: the bush warbler by day, frogs and bell crickets from dusk, crickets
// and a far owl at night, and the wind in the leaves stilling after dark. Every voice is
// synthesized (`tools/crickets.py`, `tools/owl.py`, `tools/uguisu.py`); the research is in
// `docs/research/2026-12-16-night-sounds.md`.

/// How loud each layer of the garden's life is at one time of day, as a factor (0 to 1) on the
/// layer's own gain, and how far the night has cooled (0 warm at dusk, 1 the cool of full night).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layers {
    pub birds: f32,
    pub frogs: f32,
    pub crickets: f32,
    pub owl: f32,
    pub wind: f32,
    pub cool: f32,
}

impl Layers {
    /// Moves every layer a fraction `k` of the way to `to`.
    fn ease(&mut self, to: Layers, k: f32) {
        for (a, b) in [
            (&mut self.birds, to.birds),
            (&mut self.frogs, to.frogs),
            (&mut self.crickets, to.crickets),
            (&mut self.owl, to.owl),
            (&mut self.wind, to.wind),
            (&mut self.cool, to.cool),
        ] {
            *a += (b - *a) * k;
        }
    }
}

/// The soundscape's mixer: each layer's level at `dusk` (0 afternoon, 1 dusk) and `night` (0 the
/// blue hour, 1 full moon; above 0 it holds dusk at 1).
pub fn layers(dusk: f32, night: f32) -> Layers {
    use crate::bed::smoothstep as ss;
    let night = night.clamp(0.0, 1.0);
    let dusk = if night > 0.0 {
        1.0
    } else {
        dusk.clamp(0.0, 1.0)
    };
    Layers {
        // The bush warbler sings by day and falls silent as the light goes.
        birds: 1.0 - ss(0.3, 0.75, dusk),
        // The frogs come in as the sun goes down and ease off in the deep night (-8 dB), leaving
        // the night to the crickets.
        frogs: ss(0.5, 0.95, dusk) * (1.0 - 0.6 * ss(0.3, 1.0, night)),
        // The crickets start in the last of the sunset, are full in the blue hour, and soften by
        // 30% as the night cools (their chirps slow too: [`chirp_period`]).
        crickets: ss(0.65, 1.0, dusk) * (1.0 - 0.3 * ss(0.2, 1.0, night)),
        // The owl is a night bird only.
        owl: ss(0.15, 0.5, night),
        // The evening calm: the wind in the leaves drops by about 5 dB by full night.
        wind: 1.0 - 0.45 * ss(0.0, 0.7, night),
        cool: ss(0.0, 1.0, night),
    }
}

/// Seconds for a layer to move most of the way (63%) to a new level, so a slider drag or the
/// evening clock crossfades rather than switches.
const MIX_SECONDS: f32 = 2.0;

/// The layers as they sound now, eased toward [`layers`] of the current time of day.
#[derive(Resource)]
pub struct Soundscape {
    pub now: Layers,
    started: bool,
}

impl Default for Soundscape {
    fn default() -> Self {
        Self {
            now: layers(0.0, 0.0),
            started: false,
        }
    }
}

/// Eases every layer toward the time of day; the first frame starts at it, so a run that begins
/// at night does not fade in from the afternoon.
pub fn mix_soundscape(
    time: Res<Time>,
    settings: Option<Res<crate::panel::Settings>>,
    mut scape: ResMut<Soundscape>,
) {
    let Some(settings) = settings else { return };
    let target = crate::seasons::quiet(settings.season, layers(settings.dusk, settings.night));
    if !scape.started {
        scape.started = true;
        scape.now = target;
    } else if scape.now != target {
        let k = 1.0 - (-time.delta_secs() / MIX_SECONDS).exp();
        scape.now.ease(target, k);
    }
}

/// The wild voices' own sampler pool, so a full chorus of chirps never takes a voice from the
/// river or the trees (they share the default spatial pool, 32 voices at most).
#[derive(PoolLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WildPool;

fn spawn_wild_pool(mut commands: Commands) {
    commands.spawn((
        SamplerPool(WildPool),
        PoolSize(4..=16),
        sample_effects![panner(0.0)],
    ));
}

/// Registers the soundscape's mixer and the wild voices' systems.
pub struct SoundscapePlugin;

impl Plugin for SoundscapePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Soundscape>()
            .add_systems(Startup, spawn_wild_pool)
            .add_systems(PreUpdate, mix_soundscape)
            .add_systems(Update, (sing_crickets, drive_far_crickets, call_wild_birds));
    }
}

/// One bell cricket in the grass or on a bank. Each sings bouts of chirps from the shared clips
/// at its own speed (its own pitch), pace and loudness, so the chorus never repeats.
#[derive(Component)]
pub struct Cricket {
    /// Playback speed: its own carrier, within 4% of the clips' 4.6 kHz.
    speed: f32,
    /// Its own pace, a factor on [`chirp_period`].
    tempo: f32,
    /// Its own loudness, a factor on `CRICKET_GAIN`.
    level: f32,
    /// When it next chirps, and when its bout of song ends.
    next: f32,
    bout_end: f32,
    rng: crate::bed::Rng,
}

/// One chirp, playing.
#[derive(Component)]
pub struct CricketChirp;

/// The chorus from the dark beyond the garden, not positioned.
#[derive(Component)]
pub struct FarCrickets;

/// Linear gain of one cricket's chirp at full level, and of the far chorus.
const CRICKET_GAIN: f32 = 0.1;
const FAR_CRICKET_GAIN: f32 = 0.05;
/// Seconds from one chirp to the next, warm (dusk) and cool (full night): crickets slow as it
/// cools.
const CHIRP_PERIOD: (f32, f32) = (0.95, 1.45);
/// Chirps of each kind cut by `tools/crickets.py`.
const CHIRP_VARIANTS: u32 = 12;
/// Seconds a bout of song lasts, and the rest between bouts (longer as it cools).
const CRICKET_BOUT: (f32, f32) = (25.0, 90.0);
const CRICKET_REST: (f32, f32) = (2.0, 12.0);
const FAR_CRICKETS_CLIP: &str = "audio/crickets_far.ogg";

/// Loudness of the wild clips, LUFS, as `tools/crickets.py`, `tools/owl.py` and
/// `tools/uguisu.py` measured them with ffmpeg's EBU R128 meter: a chirp over its own length,
/// the far chorus over its loop, the owl's loudest 3 s, and the warbler's loudest 400 ms.
pub const CHIRP_LUFS: f32 = -10.2;
pub const FAR_CRICKETS_LUFS: f32 = -15.2;
pub const OWL_LUFS: f32 = -18.2;
pub const WARBLER_LUFS: f32 = -12.7;
/// A chirp's mean length, s, for the chorus's duty cycle in `--audio-check`.
const CHIRP_SECONDS: f32 = 0.7;

/// Seconds between chirps at this much cool (0 to 1) for a cricket of this `tempo`.
pub fn chirp_period(cool: f32, tempo: f32) -> f32 {
    (CHIRP_PERIOD.0 + (CHIRP_PERIOD.1 - CHIRP_PERIOD.0) * cool.clamp(0.0, 1.0)) * tempo
}

/// Where the crickets sing: in the grass along both banks, a meter or two from the water, and
/// in the long grass beside the pond. Apart from the frogs' places, so each keeps its own.
pub fn cricket_spots(bed: &crate::bed::Bed) -> Vec<Vec3> {
    let shape = crate::bed::Bed::shape();
    let noise = crate::trees::land_noise();
    let len = bed.length();
    let mut spots = Vec::new();
    for (x, side, out) in [
        (0.07, 1.0, 1.3),
        (0.16, -1.0, 1.7),
        (0.31, 1.0, 1.0),
        (0.45, -1.0, 2.2),
        (0.57, 1.0, 1.6),
        (0.79, -1.0, 1.2),
        (0.9, 1.0, 1.9),
    ] {
        let x = len * x;
        let z = shape.center_z(x) + side * (shape.half_width(x) + out);
        spots.push(Vec3::new(
            x,
            crate::trees::ground_at(bed, &noise, x, z) + 0.04,
            z,
        ));
    }
    if let Some((center, water)) = crate::pond::pond_center(bed) {
        let toward_eye = (crate::pond::pond_view(bed).0 - center)
            .xz()
            .normalize_or(Vec2::X);
        let aside = Vec2::new(-toward_eye.y, toward_eye.x) * 1.8;
        let (x, z) = (center.x + aside.x, center.z + aside.y);
        spots.push(Vec3::new(
            x,
            crate::trees::ground_at(bed, &noise, x, z).max(water) + 0.05,
            z,
        ));
    }
    spots
}

/// Where the warbler and the owl call from: far groves (`trees::spawn_far_groves`), the warbler
/// low in a thicket and the owl high in a tree, on opposite sides of the garden.
const WARBLER_GROVE: (f32, f32, f32) = (16.0, 30.0, 1.5);
const OWL_GROVE: (f32, f32, f32) = (-26.0, 10.0, 9.0);

fn grove_point(bed: &crate::bed::Bed, (x, z, up): (f32, f32, f32)) -> Vec3 {
    let noise = crate::trees::land_noise();
    Vec3::new(x, crate::trees::ground_at(bed, &noise, x, z) + up, z)
}

/// Starts the crickets (silent until the soundscape brings them in), the far chorus, and the
/// warbler's and owl's clocks.
pub fn spawn_wild(commands: &mut Commands, assets: &AssetServer, bed: &crate::bed::Bed) {
    let mut rng = crate::bed::Rng::new(9_413);
    for (n, at) in cricket_spots(bed).into_iter().enumerate() {
        // Each starts mid-bout at its own moment, so a run that opens at night has a chorus at
        // once.
        let next = rng.range(0.0, 2.5);
        commands.spawn((
            Cricket {
                speed: rng.range(0.96, 1.04),
                tempo: rng.range(0.92, 1.08),
                level: rng.range(0.6, 1.0),
                next,
                bout_end: next + rng.range(CRICKET_BOUT.0, CRICKET_BOUT.1),
                rng: crate::bed::Rng::new(5_000 + n as u64),
            },
            Transform::from_translation(at),
            Name::new("cricket"),
        ));
    }
    commands.spawn((
        FarCrickets,
        SamplePlayer::new(assets.load(FAR_CRICKETS_CLIP)).looping(),
        Gain(0.0),
        sample_effects![VolumeNode {
            volume: Volume::SILENT,
            ..default()
        }],
        Name::new("crickets far"),
    ));
    commands.insert_resource(Callers {
        warbler: Caller::new(grove_point(bed, WARBLER_GROVE), 2_771),
        owl: Caller::new(grove_point(bed, OWL_GROVE), 3_119),
    });
}

/// Each cricket chirps on its own clock while the cricket layer is up: warm or cool chirps by
/// how far the night has cooled, further apart as it cools, in bouts with rests between.
pub fn sing_crickets(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<AssetServer>,
    scape: Res<Soundscape>,
    mut crickets: Query<(&mut Cricket, &Transform)>,
) {
    let t = time.elapsed_secs();
    let (level, cool) = (scape.now.crickets, scape.now.cool);
    for (mut c, tf) in &mut crickets {
        let c = &mut *c;
        if level < 0.02 {
            // Silent; when the layer comes up, each starts at its own moment.
            c.next = t + c.rng.range(0.0, 3.0);
            c.bout_end = c.next + c.rng.range(CRICKET_BOUT.0, CRICKET_BOUT.1);
            continue;
        }
        if t < c.next {
            continue;
        }
        if t > c.bout_end {
            let rest = c.rng.range(CRICKET_REST.0, CRICKET_REST.1) * (1.0 + cool);
            c.next = t + rest;
            c.bout_end = c.next + c.rng.range(CRICKET_BOUT.0, CRICKET_BOUT.1);
            continue;
        }
        let kind = if c.rng.unit() < cool { "cool" } else { "warm" };
        let n = c.rng.next_u32() % CHIRP_VARIANTS;
        let gain = CRICKET_GAIN * level * c.level * c.rng.range(0.85, 1.0);
        // A cooler cricket strokes a touch slower, so its carrier drops a little too.
        let speed = c.speed * (1.0 - 0.02 * cool);
        commands.spawn((
            CricketChirp,
            WildPool,
            SamplePlayer::new(assets.load(format!("audio/cricket_{kind}_{n:02}.ogg"))),
            PlaybackSettings::default().with_speed(speed as f64),
            spatial(gain),
            Transform::from_translation(tf.translation),
            Name::new("cricket chirp"),
        ));
        CHIRPS_PLAYED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let period = chirp_period(cool, c.tempo) * c.rng.range(0.97, 1.03);
        // After a stall (a long frame), pick up the rhythm rather than catch up in a burst.
        c.next = (c.next + period).max(t + 0.5 * period);
    }
}

/// Chirps played since start, for `--audio-check`.
pub static CHIRPS_PLAYED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The far chorus follows the cricket layer.
pub fn drive_far_crickets(scape: Res<Soundscape>, mut far: Query<&mut Gain, With<FarCrickets>>) {
    for mut gain in &mut far {
        set_gain(&mut gain, FAR_CRICKET_GAIN * scape.now.crickets);
    }
}

/// How a bird spaces its calls: seconds before the first once its layer comes up, between calls
/// in a bout, calls per bout, and seconds of rest between bouts.
pub struct CallPlan {
    first: (f32, f32),
    gap: (f32, f32),
    bout: (u32, u32),
    rest: (f32, f32),
}

/// The bush warbler: a song every 7 s to 16 s (Momose 1999, Fig. 9, measured end to end, peaks
/// near 10 s), 4 to 10 songs, then a minute or two of quiet.
pub const WARBLER_PLAN: CallPlan = CallPlan {
    first: (3.0, 9.0),
    gap: (7.0, 16.0),
    bout: (4, 10),
    rest: (45.0, 150.0),
};

/// The owl: rare. A first bout 20 s to 45 s into the night, two to four phrases half a minute
/// apart, then three to five minutes of silence.
pub const OWL_PLAN: CallPlan = CallPlan {
    first: (20.0, 45.0),
    gap: (22.0, 38.0),
    bout: (2, 4),
    rest: (180.0, 300.0),
};

/// One far bird's clock.
pub struct Caller {
    pub at: Vec3,
    next: Option<f32>,
    left: u32,
    last: usize,
    pub calls: u32,
    rng: crate::bed::Rng,
}

impl Caller {
    fn new(at: Vec3, seed: u64) -> Self {
        Self {
            at,
            next: None,
            left: 0,
            last: usize::MAX,
            calls: 0,
            rng: crate::bed::Rng::new(seed),
        }
    }

    /// Whether the bird calls now, at time `t` with its layer at `level`.
    fn tick(&mut self, t: f32, level: f32, plan: &CallPlan) -> bool {
        if level < 0.05 {
            self.next = None;
            self.left = 0;
            return false;
        }
        let next = *self
            .next
            .get_or_insert(t + self.rng.range(plan.first.0, plan.first.1));
        if t < next {
            return false;
        }
        if self.left == 0 {
            let span = (plan.bout.1 - plan.bout.0 + 1) as f32;
            self.left = plan.bout.0 + (self.rng.unit() * span) as u32;
        }
        self.left -= 1;
        // Gaps lean short with a long tail, as Momose's histogram does.
        let gap = plan.gap.0 + (plan.gap.1 - plan.gap.0) * self.rng.unit().powi(2);
        let wait = if self.left == 0 {
            self.rng.range(plan.rest.0, plan.rest.1)
        } else {
            gap
        };
        self.next = Some(t + wait);
        self.calls += 1;
        true
    }

    /// Seconds until the next call, if one is scheduled.
    pub fn next_in(&self, t: f32) -> Option<f32> {
        self.next.map(|n| (n - t).max(0.0))
    }

    /// Picks one of `n` song types, avoiding the last one most of the time: bush warblers
    /// rarely sing the same type twice running (Momose's Fig. 8: 7% to 31%).
    fn pick(&mut self, n: usize) -> usize {
        let mut k = (self.rng.next_u32() as usize) % n;
        if k == self.last && self.rng.unit() < 0.85 {
            k = (k + 1 + (self.rng.next_u32() as usize) % (n - 1)) % n;
        }
        self.last = k;
        k
    }
}

/// The warbler and the owl, with where each calls from.
#[derive(Resource)]
pub struct Callers {
    pub warbler: Caller,
    pub owl: Caller,
}

/// Linear gains of the far birds: high, as they sing 30 m to 40 m off and the panner takes
/// 1/r (about -30 dB) from them.
const WARBLER_GAIN: f32 = 1.4;
const OWL_GAIN: f32 = 2.4;
/// The warbler's song types (`tools/uguisu.py`) and renditions of each, and the owl's phrases
/// (`tools/owl.py`).
const WARBLER_TYPES: [&str; 3] = ["h1", "h2", "l1"];
const RENDITIONS: u32 = 3;

/// A far bird's call, playing.
#[derive(Component)]
pub struct BirdCall;

/// Sings the warbler by day and calls the owl at night, each on its own clock.
pub fn call_wild_birds(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<AssetServer>,
    scape: Res<Soundscape>,
    callers: Option<ResMut<Callers>>,
) {
    let Some(mut callers) = callers else { return };
    let t = time.elapsed_secs();
    let callers = &mut *callers;
    let mut call = |clip: String, at: Vec3, gain: f32, name: &'static str| {
        commands.spawn((
            BirdCall,
            WildPool,
            SamplePlayer::new(assets.load(clip)),
            spatial(gain),
            Transform::from_translation(at),
            Name::new(name),
        ));
    };
    let birds = scape.now.birds;
    if callers.warbler.tick(t, birds, &WARBLER_PLAN) {
        let w = &mut callers.warbler;
        let kind = WARBLER_TYPES[w.pick(WARBLER_TYPES.len())];
        let n = w.rng.next_u32() % RENDITIONS;
        let gain = WARBLER_GAIN * birds * w.rng.range(0.8, 1.0);
        call(
            format!("audio/uguisu_{kind}_{n}.ogg"),
            w.at,
            gain,
            "bush warbler",
        );
    }
    let owl = scape.now.owl;
    if callers.owl.tick(t, owl, &OWL_PLAN) {
        let o = &mut callers.owl;
        let n = o.rng.next_u32() % RENDITIONS;
        call(format!("audio/owl_{n}.ogg"), o.at, OWL_GAIN * owl, "owl");
    }
}

/// What `--audio-check` reports about the soundscape: the layers, the crickets' chorus and the
/// far birds, with loudness estimates comparable with the stream's.
#[derive(SystemParam)]
pub struct WildReport<'w, 's> {
    scape: Res<'w, Soundscape>,
    callers: Option<Res<'w, Callers>>,
    time: Res<'w, Time>,
    crickets: Query<'w, 's, (&'static Cricket, &'static Transform)>,
    far: Query<'w, 's, &'static Gain, With<FarCrickets>>,
    chirps: Query<'w, 's, Option<&'static bevy_seedling::pool::Sampler>, With<CricketChirp>>,
}

impl WildReport<'_, '_> {
    /// The report's lines, for a listener at `ear`.
    pub fn lines(&self, ear: Vec3) -> Vec<String> {
        let db = |x: f32| 20.0 * x.max(1e-6).log10();
        let l = self.scape.now;
        let mut out = vec![format!(
            "audio check: soundscape: birds {:.2}, frogs {:.2}, crickets {:.2}, owl {:.2}, wind {:.2}, cool {:.2}",
            l.birds, l.frogs, l.crickets, l.owl, l.wind, l.cool
        )];
        // The crickets: each one's chirp level at the ears, times its share of time chirping,
        // summed by energy; then the far chorus, which plays everywhere.
        let mut power = 0.0f32;
        let mut nearest = f32::MAX;
        let mut mean_period = 0.0;
        for (c, tf) in &self.crickets {
            let d = tf.translation.distance(ear);
            nearest = nearest.min(d);
            let period = chirp_period(l.cool, c.tempo);
            mean_period += period;
            let level = level_at(CRICKET_GAIN * l.crickets * c.level * 0.92, d);
            power += level * level * (CHIRP_SECONDS / period).min(1.0);
        }
        let count = self.crickets.iter().count();
        let far = self.far.iter().next().map_or(0.0, |g| g.0);
        let near_lufs = 10.0 * power.max(1e-12).log10() + CHIRP_LUFS;
        let far_lufs = db(far) + FAR_CRICKETS_LUFS;
        let all = 10.0 * (10f32.powf(near_lufs / 10.0) + 10f32.powf(far_lufs / 10.0)).log10();
        out.push(format!(
            "audio check: crickets: {count} in the grass, nearest {nearest:.1} m, a chirp every {:.2} s, {} chirps in {:.1} s, {} of {} live chirps playing; about {near_lufs:.1} LUFS at the ears from the grass, {far_lufs:.1} LUFS from the far chorus (gain {far:.3}), {all:.1} LUFS in all",
            mean_period / count.max(1) as f32,
            CHIRPS_PLAYED.load(std::sync::atomic::Ordering::Relaxed),
            self.time.elapsed_secs(),
            self.chirps
                .iter()
                .filter(|s| s.is_some_and(|s| s.is_playing()))
                .count(),
            self.chirps.iter().count(),
        ));
        if let Some(callers) = &self.callers {
            let t = self.time.elapsed_secs();
            for (name, caller, gain, lufs, window) in [
                (
                    "bush warbler",
                    &callers.warbler,
                    WARBLER_GAIN * l.birds,
                    WARBLER_LUFS,
                    "400 ms",
                ),
                ("owl", &callers.owl, OWL_GAIN * l.owl, OWL_LUFS, "3 s"),
            ] {
                let d = caller.at.distance(ear);
                let next = caller
                    .next_in(t)
                    .map_or("none".to_string(), |s| format!("{s:.0} s"));
                out.push(format!(
                    "audio check: {name} {d:.1} m away, gain {gain:.2}, loudest {window} about {:.1} LUFS at the ears; {} calls so far, next in {next}",
                    lufs + db(level_at(gain, d)),
                    caller.calls,
                ));
            }
        }
        out
    }
}

/// The koto music's own sampler pool, so its volume can follow the panel through the pool's
/// volume node. It feeds the main bus, so muting silences it with everything else.
#[derive(PoolLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct MusicPool;

/// Starts "Sakura Sakura" on the koto (`tools/koto.py`), looping with a long rest between plays.
pub fn spawn_music(commands: &mut Commands, assets: &AssetServer) {
    commands.spawn((SamplerPool(MusicPool), PoolSize(1..=1)));
    commands.spawn((
        MusicPool,
        SamplePlayer::new(assets.load("audio/sakura_koto.ogg")).looping(),
    ));
}

/// Keeps the music pool's volume at the panel's setting.
pub fn music_volume(
    settings: Res<crate::panel::Settings>,
    pool: Option<Single<&mut VolumeNode, With<SamplerPool<MusicPool>>>>,
) {
    let Some(mut node) = pool else { return };
    let want = Volume::Linear(settings.music);
    if node.volume != want {
        node.volume = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two emitters on one loop must never play the same moment: the sum would comb-filter.
    #[test]
    fn stream_emitters_start_far_apart() {
        let n = 16;
        for a in 0..n {
            for b in (a + 2..n).step_by(2) {
                let d = (start_offset(a) - start_offset(b)).abs();
                let apart = d.min(STREAM_SECONDS - d);
                assert!(apart > 8.0, "emitters {a} and {b} start {apart:.1} s apart");
            }
        }
    }

    /// A flat basin 4 m long and 2 m wide, wet only in a strip from z = 0.8 m to 1.2 m.
    fn strip() -> Sim {
        let mut bed = crate::bed::Bed::flat_basin(40, 20, 0.1);
        for k in 0..20 {
            for i in 0..40 {
                bed.initial_level[k * 40 + i] = if (8..12).contains(&k) { 0.2 } else { 0.0 };
            }
        }
        Sim::new(
            &bed,
            crate::sim::Inflow {
                level: -1.0,
                speed: 0.0,
            },
        )
    }

    #[test]
    fn stream_flag_names_every_option() {
        for (flag, style) in ["a", "B", "c", "d", "e"].into_iter().zip(StreamStyle::ALL) {
            assert_eq!(StreamStyle::parse(flag), Some(style));
        }
        assert_eq!(StreamStyle::parse("f"), None);
        assert_eq!(StreamStyle::parse(""), None);
        let labels: std::collections::HashSet<_> =
            StreamStyle::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(labels.len(), StreamStyle::ALL.len());
    }

    /// Every clip an option plays has a measured loudness and exists, and so does every plink.
    #[test]
    fn stream_clips_exist_with_their_loudness() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for clip in STREAM_CLIPS
            .iter()
            .chain(&PAIR_CLIPS)
            .chain(&BUBBLE_CLIPS)
            .chain(&[BED_CLIP, BODY_CLIP, BABBLE_CLIP, SPARKLE_CLIP])
        {
            let lufs = clip_lufs(clip).unwrap_or_else(|| panic!("no loudness for {clip}"));
            assert!((-40.0..-20.0).contains(&lufs), "{clip}: {lufs} LUFS");
            assert!(dir.join(clip).is_file(), "missing {clip}");
        }
        for n in 0..PLINKS {
            let plink = format!("audio/plink_{n:02}.ogg");
            assert!(dir.join(&plink).is_file(), "missing {plink}");
        }
    }

    #[test]
    fn leaf_flag_names_every_option() {
        for (flag, style) in ["a", "B", "c", "d"].into_iter().zip(LeafStyle::ALL) {
            assert_eq!(LeafStyle::parse(flag), Some(style));
        }
        assert_eq!(LeafStyle::parse("e"), None);
        let labels: std::collections::HashSet<_> =
            LeafStyle::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(labels.len(), LeafStyle::ALL.len());
    }

    /// Every leaf clip exists, and each option's base gain brings it to the same loudness, so the
    /// panel compares character, not level.
    #[test]
    fn leaf_options_exist_and_match_in_loudness() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for style in LeafStyle::ALL {
            let (clips, seconds, lufs) = style.clips();
            assert!(seconds > 20.0);
            for clip in clips {
                assert!(dir.join(clip).is_file(), "missing {clip}");
            }
            let got = lufs + 20.0 * style.base_gain().log10();
            assert!((got - LEAF_LUFS).abs() < 1e-3, "{style:?}: {got} LUFS");
            let (lo, hi) = style.gust_range();
            assert!(0.0 < lo && lo < hi);
        }
    }

    /// Trees that share a clip start far apart in it, so no two play one moment (a comb filter).
    #[test]
    fn leaf_trees_start_apart() {
        let (clips, seconds, _) = LeafStyle::A.clips();
        let starts: Vec<f64> = (0..19)
            .map(|n| (n as f64 * 0.618_034).fract() * seconds)
            .collect();
        for i in 0..starts.len() {
            for j in (i + 1)..starts.len() {
                if i % clips.len() == j % clips.len() {
                    let gap = (starts[i] - starts[j]).abs();
                    assert!(
                        gap.min(seconds - gap) > 1.5,
                        "trees {i} and {j}: {gap:.2} s"
                    );
                }
            }
        }
    }

    #[test]
    fn bed_is_full_at_the_water_and_never_silent() {
        assert_eq!(proximity(0.0), 1.0);
        assert_eq!(proximity(1.0), 1.0);
        let mut last = 1.0;
        for d in 1..=30 {
            let g = proximity(d as f32 * 0.5);
            assert!(g <= last, "louder farther away at {d}");
            last = g;
        }
        assert!((proximity(10.0) - 0.15).abs() < 1e-6);
        assert_eq!(proximity(50.0), proximity(10.0));
    }

    /// The options share option C's response to the flow.
    #[test]
    fn options_follow_the_flow_like_the_emitters() {
        for ratio in [0.0, 0.3, 1.0, 1.4, 5.0] {
            assert_eq!(flow_gain(ratio) * BED_GAIN, emitter_gain(false, ratio));
        }
    }

    #[test]
    fn bubble_layers_crossfade_at_equal_power() {
        assert_eq!(layer_weights(0.0), [1.0, 0.0, 0.0]);
        assert!((layer_weights(1.0)[1] - 1.0).abs() < 1e-6);
        assert!((layer_weights(2.0)[2] - 1.0).abs() < 1e-6);
        assert_eq!(layer_weights(-1.0), layer_weights(0.0));
        assert_eq!(layer_weights(9.0), layer_weights(2.0));
        for n in 0..=40 {
            let w = layer_weights(n as f32 * 0.05);
            let power: f32 = w.iter().map(|w| w * w).sum();
            assert!(
                (power - 1.0).abs() < 1e-5,
                "power {power} at {}",
                n as f32 * 0.05
            );
        }
    }

    #[test]
    fn closest_point_on_the_river_follows_the_listener() {
        let line = [
            Vec3::new(0.0, 1.0, 2.0),
            Vec3::new(4.0, 0.0, 2.0),
            Vec3::new(8.0, 0.0, 6.0),
        ];
        assert_eq!(closest_on_line(&[], Vec2::ZERO), None);
        // Beside the first stretch: straight across, the height in between, flowing along +x.
        let (at, dir) = closest_on_line(&line, Vec2::new(1.0, 5.0)).unwrap();
        assert!(at.abs_diff_eq(Vec3::new(1.0, 0.75, 2.0), 1e-5), "{at}");
        assert!(dir.abs_diff_eq(Vec2::X, 1e-5));
        // Beside the second, turned 45 degrees.
        let (at, dir) = closest_on_line(&line, Vec2::new(7.0, 3.0)).unwrap();
        assert!(at.xz().abs_diff_eq(Vec2::new(6.0, 4.0), 1e-5), "{at}");
        assert!(dir.abs_diff_eq(Vec2::new(1.0, 1.0).normalize(), 1e-5));
        // Past the ends it holds at the end.
        let (at, _) = closest_on_line(&line, Vec2::new(-3.0, 2.0)).unwrap();
        assert_eq!(at, line[0]);
    }

    /// B's pair straddles the closest point along the flow, so a listener on the bank has one on
    /// each side at the same distance, and the pair widens as the listener backs away.
    #[test]
    fn pair_sits_either_side_of_the_listener() {
        let at = Vec3::new(5.0, 0.0, 2.0);
        for away in [0.0, 1.0, 3.0, 20.0] {
            let ear = Vec3::new(5.0, 0.0, 2.0 + away);
            let up = pair_position(at, Vec2::X, away, -1.0);
            let down = pair_position(at, Vec2::X, away, 1.0);
            assert!(up.x < at.x && down.x > at.x);
            assert_eq!(up.z, at.z);
            assert!((up.distance(ear) - down.distance(ear)).abs() < 1e-5);
            let half = (down.x - at.x).abs();
            assert!((PAIR_HALF.0 - 1e-6..=PAIR_HALF.1 + 1e-6).contains(&half));
        }
        let near = pair_position(at, Vec2::X, 1.0, 1.0).x;
        let far = pair_position(at, Vec2::X, 5.0, 1.0).x;
        assert!(far > near);
    }

    #[test]
    fn centerline_and_nearest_water_come_from_the_wet_cells() {
        let sim = strip();
        let line = centerline(&sim);
        // 4 m at about one point per 0.25 m (here every third 0.1 m cell).
        assert!(line.len() >= 13, "{} points", line.len());
        for p in &line {
            assert!((p.z - 1.0).abs() < 1e-4, "center at z {}", p.z);
            assert!((p.y - 0.3).abs() < 1e-4, "height {}", p.y);
        }
        // From the dry bank at z = 1.8 m, the nearest water is the strip's edge.
        let (at, away) = nearest_water(&sim, Vec3::new(2.0, 0.2, 1.8)).unwrap();
        assert!(at.z > 0.8 && at.z < 1.2, "{at}");
        assert!((0.5..0.8).contains(&away), "{away} m");
        // Still water is calm.
        assert_eq!(activity(&sim), 0.0);
    }

    /// The mixer: birds by day only, frogs and crickets from dusk, the owl at night only, the
    /// wind quieter after dark, and every layer within 0..1.
    #[test]
    fn soundscape_layers_follow_the_time_of_day() {
        let day = layers(0.0, 0.0);
        let dusk = layers(1.0, 0.0);
        let night = layers(1.0, 1.0);
        assert_eq!(
            (day.birds, day.frogs, day.crickets, day.owl),
            (1.0, 0.0, 0.0, 0.0)
        );
        assert_eq!(
            (dusk.birds, dusk.frogs, dusk.crickets, dusk.owl),
            (0.0, 1.0, 1.0, 0.0)
        );
        assert_eq!(night.birds, 0.0);
        assert_eq!(night.owl, 1.0);
        assert!(night.crickets > 0.5 && night.crickets < dusk.crickets);
        assert!(night.frogs < dusk.frogs);
        assert!(night.wind < 0.6 && day.wind == 1.0 && dusk.wind == 1.0);
        assert_eq!((dusk.cool, night.cool), (0.0, 1.0));
        // Night above 0 holds dusk at 1, whatever the Dusk slider says.
        assert_eq!(layers(0.2, 0.5), layers(1.0, 0.5));
        for d in 0..=20 {
            for n in 0..=20 {
                let l = layers(d as f32 / 20.0, n as f32 / 20.0);
                for v in [l.birds, l.frogs, l.crickets, l.owl, l.wind, l.cool] {
                    assert!((0.0..=1.0).contains(&v), "{l:?}");
                }
            }
        }
    }

    /// The mixer moves smoothly: a slider step never jumps a layer by more than a small amount
    /// in one 60 Hz frame.
    #[test]
    fn soundscape_crossfades() {
        let mut now = layers(0.0, 0.0);
        let target = layers(1.0, 1.0);
        let k = 1.0 - (-1.0f32 / 60.0 / MIX_SECONDS).exp();
        let before = now;
        now.ease(target, k);
        assert!((now.birds - before.birds).abs() < 0.01);
        for _ in 0..60 * 12 {
            now.ease(target, k);
        }
        assert!((now.owl - 1.0).abs() < 0.01 && now.birds < 0.01);
    }

    /// Crickets slow as the night cools.
    #[test]
    fn crickets_slow_as_it_cools() {
        assert!((chirp_period(0.0, 1.0) - CHIRP_PERIOD.0).abs() < 1e-6);
        assert!((chirp_period(1.0, 1.0) - CHIRP_PERIOD.1).abs() < 1e-6);
        assert!(chirp_period(0.5, 1.0) > chirp_period(0.2, 1.0));
        assert!(CHIRP_SECONDS < CHIRP_PERIOD.0);
    }

    /// A far bird calls in bouts, never while its layer is down, and the warbler seldom sings
    /// the same song type twice running.
    #[test]
    fn far_birds_call_in_bouts() {
        let mut bird = Caller::new(Vec3::ZERO, 7);
        let mut calls = Vec::new();
        let mut t = 0.0;
        while t < 1200.0 {
            if bird.tick(t, 1.0, &WARBLER_PLAN) {
                calls.push(t);
            }
            t += 0.05;
        }
        let gaps: Vec<f32> = calls.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(calls.len() > 20, "{} songs in 20 minutes", calls.len());
        assert!(gaps.iter().all(|g| *g >= WARBLER_PLAN.gap.0 - 0.1));
        assert!(
            gaps.iter().any(|g| *g >= WARBLER_PLAN.rest.0),
            "no rest between bouts"
        );
        let mut quiet = Caller::new(Vec3::ZERO, 7);
        assert!((0..2000).all(|i| !quiet.tick(i as f32 * 0.1, 0.0, &OWL_PLAN)));
        let picks: Vec<usize> = (0..400).map(|_| bird.pick(WARBLER_TYPES.len())).collect();
        let repeats = picks.windows(2).filter(|w| w[0] == w[1]).count();
        assert!(repeats < 40, "{repeats} repeats in 400 songs");
        assert!((0..3).all(|k| picks.contains(&k)));
    }

    /// Every wild clip the game plays exists.
    #[test]
    fn wild_clips_exist() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut clips = vec![FAR_CRICKETS_CLIP.to_string()];
        for kind in ["warm", "cool"] {
            for n in 0..CHIRP_VARIANTS {
                clips.push(format!("audio/cricket_{kind}_{n:02}.ogg"));
            }
        }
        for n in 0..RENDITIONS {
            clips.push(format!("audio/owl_{n}.ogg"));
            for kind in WARBLER_TYPES {
                clips.push(format!("audio/uguisu_{kind}_{n}.ogg"));
            }
        }
        for clip in clips {
            assert!(dir.join(&clip).is_file(), "missing {clip}");
        }
    }

    #[test]
    fn stream_quiets_as_the_flow_drops() {
        for chute in [false, true] {
            assert_eq!(emitter_gain(chute, 0.0), 0.0);
            assert!(emitter_gain(chute, 0.5) < emitter_gain(chute, 1.0));
            assert!(emitter_gain(chute, 1.0) < emitter_gain(chute, 1.5));
            // A flood is louder, but not without bound.
            assert_eq!(emitter_gain(chute, 3.0), emitter_gain(chute, 10.0));
        }
    }
}
