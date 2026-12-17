// Everything that sways, in the garden's one wind (`src/wind.rs`). The breeze and the gust fronts
// are computed here from the same two floats a frame as on the CPU, so a gust that crosses the
// lawn reaches each tree when the leaf sound and the furin hear it. Each mesh carries a wind value
// per vertex; what it means depends on the plant (`plant.z`):
//
// Trees and bamboo (the Blender builds): r is how far out on the tree the vertex is (0 at the
// root, 1 at the twig tips, up to 2 at a bamboo culm's tip) and g a phase per branch. The trunk
// stays still, limbs move a little and late, twigs and blossom move most and at once, each branch
// on its own beat, so the crown breathes instead of rocking as one piece. These are Horizon Zero
// Dawn's three levels: the whole plant bends, branches swing, leaves flutter.
//
// Grass (`src/grass.rs`): r is the height along the blade (0 root, 1 tip), g a phase and b the
// blade's height in meters. A blade bends over and keeps its length, so in a gust it lies down
// rather than stretching sideways.
//
// Clipped shrubs (`wind::wind_shrubs`): r is how loose a leaf card or flower is, g its phase and
// b a lever, -1 to 1, along an axis through its middle. The card rocks about that axis and
// flutters harder in a gust, while the mound leans a centimeter at most.
//
// A walker brushing through gives the foliage way: vertices near the body move out of a capsule
// around it, from its knees to its head, weighted by how far out on the tree they are, so twigs
// and blossom part while limbs barely move and the trunk not at all. The capsule the foliage feels
// trails the walker on a spring (`trees::brush_foliage`), so branches part, swing back past where
// they rest and settle. Near a moving walker the leaves also shiver, the rustle of a brush.

// The same file serves the main pass and the prepass (depth, normals, shadows), which Bevy marks
// with PREPASS_PIPELINE. Both must move the vertices alike: a prepass at rest would write depth
// where the swaying surface is not, punching holes in it and misplacing its shadows and
// ambient occlusion. So every displacement here reads only the position, the wind attribute and
// the uniforms, never the normal, which the shadow prepass does not have. The prepass reads its
// attributes at Bevy's prepass locations.

// Motion vectors (TAA, `aa.rs`): `blow` takes the time it moves the vertex for, so the motion
// vector prepass calls it twice, once now and once a frame ago (with last frame's
// `world_from_local`), and writes where the swaying vertex was. The gust pattern is a function of
// the time alone, so a frame ago is exact; in scripted runs the step is `field.w`. The walker's
// capsule has no previous value here, so the give it pushes into the foliage reports no motion;
// it moves on a slow spring.

import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
};
@if(PREPASS_PIPELINE) import bevy_pbr::prepass::io::VertexOutput;
@if(!PREPASS_PIPELINE) import bevy_pbr::render::forward_io::VertexOutput;
@if(!PREPASS_PIPELINE) import bevy_pbr::render::mesh_view_bindings::globals;
@if(PREPASS_PIPELINE) import bevy_render::globals::Globals;

// The prepass binds the globals at binding 1 of the view group, and no Bevy module declares
// them there.
@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

struct Sway {
    // xz: the wind's direction (world, unit), y: its mean speed (m/s), w: the wind's clock (s),
    // used only in scripted runs.
    air: vec4<f32>,
    // x: unused here, y: meters between gust fronts, z: how much a full gust adds to the breeze
    // (in mean speeds), w: in scripted runs, the seconds per frame, and `air.w` overrides the
    // shader's own clock; 0 otherwise.
    field: vec4<f32>,
    // x: bend per unit of wind, y: flutter (m), z: 0 tree, 1 grass, 2 shrub, w: seconds the
    // stiff parts lag the gust.
    plant: vec4<f32>,
    // The walker's body, a capsule: xyz its low end (about the knees) and w its radius (0: no
    // walker); then xyz its top (the head) and w how hard to rustle the leaves near it, 0 to 1.
    body_low: vec4<f32>,
    body_top: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> sway: Sway;

struct SwayVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
@if(!PREPASS_PIPELINE)
    @location(1) normal: vec3<f32>,
@if(PREPASS_PIPELINE && NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_NORMALS)
    @location(3) prepass_normal: vec3<f32>,
@if(!PREPASS_PIPELINE && VERTEX_UVS_A)
    @location(2) uv: vec2<f32>,
@if(PREPASS_PIPELINE && VERTEX_UVS_A)
    @location(1) prepass_uv: vec2<f32>,
@if(!PREPASS_PIPELINE && VERTEX_TANGENTS)
    @location(4) tangent: vec4<f32>,
@if(PREPASS_PIPELINE && NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_TANGENTS)
    @location(4) prepass_tangent: vec4<f32>,
@if(!PREPASS_PIPELINE && VERTEX_COLORS)
    @location(5) color: vec4<f32>,
@if(PREPASS_PIPELINE && VERTEX_COLORS)
    @location(7) prepass_color: vec4<f32>,
    @location(8) wind: vec4<f32>,
}

// ---- The field: keep in step with `src/wind.rs` (and `petals_wind.wgsl`). ----

const FRONTS: i32 = 540;
const TAU: f32 = 6.2831853;

fn pcg(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn unit(h: u32) -> f32 {
    return f32(h & 0xFFFFFFu) / 16777216.0;
}

// The wind's clock now and a frame ago: Bevy's, which wraps hourly, or the scripted run's.
fn clock() -> f32 {
    return select(globals.time, sway.air.w, sway.field.w > 0.0);
}

fn clock_before() -> f32 {
    return select(globals.time - globals.delta_time, sway.air.w - sway.field.w, sway.field.w > 0.0);
}

// How far the air has carried the gust pattern by time t, meters. The pattern repeats every
// FRONTS fronts, exactly an hour of travel, so the hourly wrap of the clock is seamless.
fn drift(t: f32) -> f32 {
    let period = sway.field.y * f32(FRONTS);
    let d = sway.air.y * t;
    return d - floor(d / period) * period;
}

fn along_dir() -> vec2<f32> {
    return sway.air.xz;
}

fn across_dir() -> vec2<f32> {
    return vec2(-sway.air.z, sway.air.x);
}

fn breeze(p: vec2<f32>, d: f32) -> f32 {
    let u = dot(p, along_dir()) - d;
    let q = dot(p, across_dir());
    return 0.6 + 0.25 * sin(u * TAU / 240.0 + 0.7) + 0.15 * sin(u * TAU / 64.0 + q * 0.09);
}

// One gust front: its strength, where it is along the wind and across it, and how long its
// tail is. A front is a function of its number alone, so `gusts` works it out once for all three
// of its samples.
struct Front {
    strength: f32,
    center: f32,
    middle: f32,
    half: f32,
    tail: f32,
}

fn front(k: i32) -> Front {
    let n = u32(((k % FRONTS) + FRONTS) % FRONTS);
    let h = pcg(n * 4u + 0x51EDu);
    let spell = 0.75 + 0.25 * sin(f32(n) * TAU / 20.0 + 1.0);
    var f: Front;
    f.strength = pow(max((unit(pcg(h)) - 0.15) / 0.85, 1e-6), 0.5) * spell;
    f.center = (f32(k) + 0.25 + 0.5 * unit(pcg(h + 1u))) * sway.field.y;
    f.middle = 2.0 + (unit(pcg(h + 2u)) - 0.5) * 36.0;
    f.half = 12.0 + 14.0 * unit(pcg(h + 3u));
    f.tail = 6.0 + 9.0 * unit(pcg(h + 4u));
    return f;
}

// The front's gust at distance u along the wind, given how far across it this point sits.
fn shape(f: Front, u: f32, side: f32) -> f32 {
    let x = u - f.center + 3.0 * side;
    var along: f32;
    if x > 0.0 {
        along = exp(-(x / 3.5) * (x / 3.5));
    } else {
        along = exp(x / f.tail);
    }
    return f.strength * along * side;
}

// How hard a gust is blowing at ground point p when the air has drifted d, 0 to 1: x here,
// y half of `back` meters upwind and z the full `back` upwind (where the gust was a while ago,
// since the pattern travels at the mean speed). `back` is under one front spacing, so the
// fronts from two behind to three ahead cover all three samples; the CPU (`wind::fronts`) sums
// one behind to three ahead, and the front two behind adds nothing measurable at x.
fn gusts(p: vec2<f32>, d: f32, back: f32) -> vec3<f32> {
    let u = dot(p, along_dir()) - d;
    let q = dot(p, across_dir());
    let k0 = i32(floor(u / sway.field.y));
    var calm = vec3(1.0);
    for (var k = k0 - 2; k <= k0 + 3; k++) {
        let f = front(k);
        let dq = (q - f.middle) / f.half;
        let side = exp(-dq * dq);
        calm *= vec3(
            1.0 - shape(f, u, side),
            1.0 - shape(f, u - 0.5 * back, side),
            1.0 - shape(f, u - back, side),
        );
    }
    return 1.0 - calm;
}

// ---- The plants. ----

struct Moved {
    world: vec4<f32>,
    // Added to the normal: the wind tips the surfaces it bends, so a gust shows as a band of
    // sheen moving through.
    tip: vec3<f32>,
    // How far a gust has laid the grass over, 0 to 1: a bent blade shows its paler, glossier
    // side, so a gust crossing the lawn reads as a lighter band (honami).
    lay: f32,
}

fn blow(v: SwayVertex, world_from_local: mat4x4<f32>, t: f32) -> Moved {
    var world = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(v.position, 1.0));
    let root = world_from_local[3].xyz;
    let d = drift(t);
    let along = vec3(sway.air.x, 0.0, sway.air.z);
    let across = vec3(-sway.air.z, 0.0, sway.air.x);
    let gain = sway.field.z;
    let kind = sway.plant.z;
    let phase = v.wind.g * TAU;
    // The gust here now, and as it was `lag` seconds ago: the pattern travels at the mean
    // speed, so the past gust at p is the present one that far upwind.
    let g3 = gusts(world.xz, d, sway.air.y * sway.plant.w);
    let g_now = g3.x;
    let g_late = 0.5 * (g3.y + g3.z);
    var moved: Moved;
    moved.lay = 0.0;

    if kind < 0.5 {
        // Trees and bamboo.
        let flex = v.wind.r * v.wind.r;
        // The breeze where the tree stands, and a slow lean of its own on top.
        let swell = breeze(root.xz, d);
        let lean = sin(t * 0.9 + phase * 0.3 + root.z) * 0.5 + 0.5;
        // Stiff parts follow the gust late, twigs at once.
        let g = mix(g_late, g_now, smoothstep(0.3, 1.0, v.wind.r));
        let flutter = (sin(t * 2.7 + phase) * 0.35 + sin(t * 4.1 + phase * 1.7) * 0.15)
            * (0.8 + 1.4 * g_now);
        world += vec4(
            (along * (lean * swell + 2.2 * g) * sway.plant.x
                + (across * 0.6 + vec3(0.0, 0.25, 0.0)) * flutter * sway.plant.y) * flex,
            0.0,
        );
        moved.tip = along * g * 1.8 * sqrt(flex);
    } else if kind < 1.5 {
        // Grass: the tip leans over by a share of the blade's height, and the blade keeps its
        // length, so it lies down in a strong gust.
        let s = v.wind.r;
        let height = max(v.wind.b, 0.01);
        let lean = sin(t * 0.9 + phase * 0.3) * 0.5 + 0.5;
        let g = mix(g_late, g_now, 0.7);
        let swell = breeze(world.xz, d);
        let flutter = (sin(t * 3.1 + phase) * 0.6 + sin(t * 5.3 + phase * 2.3) * 0.4) * (0.5 + 1.5 * g_now);
        let bend = min((lean * 1.5 * swell + gain * 1.375 * g) * sway.plant.x, 0.85);
        let up_here = s * height;
        let push = (along * bend * height + across * flutter * sway.plant.y) * s * s;
        let reach = length(push);
        let drop = up_here - sqrt(max(up_here * up_here - reach * reach, 0.04 * up_here * up_here));
        world += vec4(push - vec3(0.0, drop, 0.0), 0.0);
        moved.tip = along * bend * 1.6 * s;
        moved.lay = smoothstep(0.2, 0.85, g_now) * (0.35 + 0.65 * s);
    } else {
        // A clipped shrub: the mass leans a little in the gust, the loose pieces rock and
        // flutter on their own beats, faster and harder in a gust.
        let scale = length(world_from_local[1].xyz);
        let center = root + vec3(0.0, 0.3 * scale, 0.0);
        var out_dir = world.xyz - center;
        out_dir = out_dir / max(length(out_dir), 1e-4);
        let high = clamp((world.y - root.y) / (0.7 * scale), 0.0, 1.0);
        let g = mix(g_late, g_now, 0.4);
        let swell = breeze(root.xz, d);
        let loose = v.wind.r;
        let lever = v.wind.b;
        let rock = sin(t * (7.0 + 6.0 * g_now) + phase) * 0.7 + sin(t * 13.0 + phase * 2.3) * 0.3;
        let flap = rock * lever * loose * (0.25 + 1.5 * g_now) * sway.plant.y;
        world += vec4(
            along * (0.25 * swell + g) * high * high * sway.plant.x + out_dir * flap,
            0.0,
        );
        moved.tip = along * g * 0.3 * high + across * rock * loose * (0.1 + 0.6 * g_now);
    }

    // The walker. Every vertex within the capsule's reach is pushed out to it, mostly sideways.
    if sway.body_low.w > 0.0 {
        let reach = sway.body_low.w;
        let a = sway.body_low.xyz;
        let ab = sway.body_top.xyz - a;
        let h = clamp(dot(world.xyz - a, ab) / max(dot(ab, ab), 1e-4), 0.0, 1.0);
        let d = world.xyz - (a + ab * h);
        let dist = length(d);
        let give = smoothstep(0.12, 0.55, v.wind.r);
        var away = vec3(d.x, d.y * 0.4, d.z);
        if dot(away, away) < 1e-6 {
            away = vec3(1.0, 0.0, 0.0);
        }
        away = normalize(away);
        let inside = max(reach - dist, 0.0) * (1.0 - smoothstep(reach * 0.6, reach, dist) * 0.5);
        world += vec4(away * min(inside, 0.45) * give, 0.0);
        let near = (1.0 - smoothstep(reach, reach * 2.2, dist)) * sway.body_top.w * give;
        world += vec4(
            vec3(sin(t * 13.0 + phase * 3.0), sin(t * 17.0 + phase * 5.0) * 0.6, cos(t * 11.0 + phase * 2.0))
                * 0.018 * near,
            0.0,
        );
    }
    moved.world = world;
    return moved;
}

@vertex
fn vertex(v: SwayVertex) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    let moved = blow(v, world_from_local, clock());
    out.world_position = moved.world;
    out.position = position_world_to_clip(moved.world.xyz);

@if(PREPASS_PIPELINE) {
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    // Shadow cascades: clamp depth, as Bevy's own prepass does, so casters behind the near
    // plane still cast.
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(VERTEX_UVS_A)
    out.uv = v.prepass_uv;
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_NORMALS)
    out.world_normal = normalize(mesh_functions::mesh_normal_local_to_world(v.prepass_normal, v.instance_index) + moved.tip);
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, v.prepass_tangent, v.instance_index);
@if(VERTEX_COLORS)
    out.color = v.prepass_color;
@if(MOTION_VECTOR_PREPASS) {
    // The same sway a frame ago, so the leaves' motion vectors carry their sway.
    let previous_from_local = mesh_functions::get_previous_world_from_local(v.instance_index);
    out.previous_world_position = blow(v, previous_from_local, clock_before()).world;
}
}
@if(!PREPASS_PIPELINE) {
    out.world_normal = normalize(mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index) + moved.tip);
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, v.tangent, v.instance_index);
@if(VERTEX_COLORS) {
    let luma = dot(v.color.rgb, vec3(0.2126, 0.7152, 0.0722));
    let pale = mix(v.color.rgb, vec3(luma), 0.35 * moved.lay) * (1.0 + 0.9 * moved.lay);
    out.color = vec4(pale, v.color.a);
}
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        v.instance_index,
        world_from_local[3],
    );
    return out;
}
