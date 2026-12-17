// Falling snow (`src/snowfall.rs`). The mesh is four vertices per flake at the origin; each
// vertex finds its flake by vertex index, and the flake's place is a pure function of its hash
// and the time: it falls and drifts through a box that stays centered on the eye, wrapping round
// at the box's faces, so the camera always stands in falling snow and no buffer is ever updated.
// Each flake sways on its own slow circle as it falls, as aggregates tumble, and fades in and
// out near the box's faces so none pops.
//
// The flakes ride the garden's one wind (`src/wind.rs`). A flake weighs so little that it moves
// with the air around it within a tenth of a second, so its sideways travel is the wind's
// velocity integrated along its path. A stateless shader cannot carry that integral from frame
// to frame, but the wind field is frozen turbulence carried at the mean speed, so the integral
// over the flake's own fall, from the moment it entered the top of the box, has a closed form:
// the breeze's swells integrate to cosines and each gust front's profile to an exponential and
// an error function. The flake starts that integral at zero where it enters the box, invisible
// in the top face's fade, and from then on its velocity is the wind's at its place. So flakes
// drift on the breeze, a gust front sweeping through the box speeds them up as it passes, and
// its spilling air turns them sideways, flake by flake as the front reaches each one.

import bevy_pbr::render::{
    mesh_bindings::mesh,
    mesh_functions,
    forward_io::VertexOutput,
    view_transformations::position_world_to_clip,
};

struct Flakes {
    // xyz: the eye, w: seconds on the wind's clock
    eye: vec4<f32>,
    // xz: the mean drift (m/s), y: the mean fall speed (m/s), w: flakes in play
    wind: vec4<f32>,
    // xyz: the box's size (m), w: a flake's mean diameter (m)
    span: vec4<f32>,
    // xz: the wind's direction (unit), y: its mean speed (m/s), w: how far the air has carried
    // the gust pattern (m)
    air: vec4<f32>,
    // x: meters between gust fronts, y: how much a full gust adds to the breeze (in mean
    // speeds), z: the share of the wind among the trees the flakes ride near the ground
    field: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> flakes: Flakes;

struct FlakeVertex {
    @builtin(instance_index) instance_index: u32,
    @builtin(vertex_index) index: u32,
}

fn hash3(i: u32) -> vec3<f32> {
    var h = vec3(i) * vec3(1664525u, 22695477u, 1103515245u) + vec3(1013904223u, 1u, 12345u);
    h = (h ^ (h.yzx >> vec3(16u))) * 2246822519u;
    h = (h ^ (h.zxy >> vec3(13u))) * 3266489917u;
    h = h ^ (h >> vec3(16u));
    return vec3<f32>(h) / 4294967295.0;
}

// ---- The wind field: keep in step with `src/wind.rs` and `wind_sway.wesl`. ----

const FRONTS: i32 = 540;
const TAU: f32 = 6.2831853;
// A front's leading edge (m) and how far its middle runs ahead of its flanks (m).
const RISE: f32 = 3.5;
const BOW: f32 = 3.0;

fn pcg(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn unit(h: u32) -> f32 {
    return f32(h & 0xFFFFFFu) / 16777216.0;
}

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
    f.center = (f32(k) + 0.25 + 0.5 * unit(pcg(h + 1u))) * flakes.field.x;
    f.middle = 2.0 + (unit(pcg(h + 2u)) - 0.5) * 36.0;
    f.half = 12.0 + 14.0 * unit(pcg(h + 3u));
    f.tail = 6.0 + 9.0 * unit(pcg(h + 4u));
    return f;
}

// The error function, to 2e-4 (Winitzki's approximation).
fn erf_approx(x: f32) -> f32 {
    let x2 = x * x;
    let a = 0.147;
    return sign(x) * sqrt(1.0 - exp(-x2 * (1.2732395 + a * x2) / (1.0 + a * x2)));
}

// A front's profile along the wind, and its area from far behind the front up to x: the tail's
// exponential below 0, the leading edge's Gaussian above.
fn profile(x: f32, tail: f32) -> f32 {
    if x > 0.0 {
        return exp(-(x / RISE) * (x / RISE));
    }
    return exp(x / tail);
}

fn area(x: f32, tail: f32) -> f32 {
    if x > 0.0 {
        return tail + RISE * 0.8862269 * erf_approx(x / RISE);
    }
    return tail * exp(x / tail);
}

struct Carry {
    // Meters the wind has carried the flake beyond the mean drift since it entered the box.
    moved: vec2<f32>,
    // The gust where it is now, 0 to 1.
    gust: f32,
}

// The wind's push on a flake now at ground point p that has been in the air `age` seconds and
// moved downwind at `own` m/s meanwhile: the integral of the wind it met, less the mean drift.
// Going back in time the gust pattern sits further downwind by the speed it outruns the flake
// at, so each term integrates over a stretch of the pattern.
fn carry(p: vec2<f32>, age: f32, own: f32) -> Carry {
    let dir = flakes.air.xz;
    let across = vec2(-dir.y, dir.x);
    let speed = flakes.air.y;
    let w = max(speed - own, 0.3 * speed);
    let u = dot(p, dir) - flakes.air.w;
    let q = dot(p, across);
    let reach = w * age;
    // The breeze's two swells (`wind::breeze`), less their mean.
    let a1 = TAU / 240.0;
    let a2 = TAU / 64.0;
    let b2 = q * 0.09;
    let swell = 0.25 * (cos(a1 * u + 0.7) - cos(a1 * (u + reach) + 0.7)) / (a1 * w)
        + 0.15 * (cos(a2 * u + b2) - cos(a2 * (u + reach) + b2)) / (a2 * w);
    // The fronts whose profile overlaps the stretch from u to u + reach: from the leading edges
    // just upwind of the flake to tails 90 m (six of the longest tails) beyond.
    let spacing = flakes.field.x;
    let k_lo = i32(floor((u - 28.0) / spacing));
    let k_hi = min(i32(floor((u + reach + 86.0) / spacing)), k_lo + 14);
    var gusted = 0.0;
    var spilled = 0.0;
    var calm = 1.0;
    for (var k = k_lo; k <= k_hi; k++) {
        let f = front(k);
        let dq = (q - f.middle) / f.half;
        let side = exp(-dq * dq);
        let x = u - f.center + BOW * side;
        let s = f.strength * side;
        let met = s * (area(x + reach, f.tail) - area(x, f.tail)) / w;
        gusted += met;
        spilled += 0.25 * dq * met;
        calm *= 1.0 - s * profile(x, f.tail);
    }
    let ride = flakes.field.z * speed;
    var out: Carry;
    out.moved = ride * (dir * (swell + flakes.field.y * gusted) + across * spilled);
    out.gust = 1.0 - calm;
    return out;
}

@vertex
fn vertex(v: FlakeVertex) -> VertexOutput {
    var out: VertexOutput;
    let local = v.index - mesh[v.instance_index].first_vertex_index;
    let i = local / 4u;
    let corner = local % 4u;
    let uv = vec2(f32(corner & 1u), f32(corner >> 1u));
    let h = hash3(i);
    let g = hash3(i + 7919u);
    let t = flakes.eye.w;
    let span = flakes.span.xyz;
    let drift = vec3(flakes.wind.x, 0.0, flakes.wind.z);

    // Aggregates of similar size fall at 0.4 to 1.2 m/s in still air.
    let fall = flakes.wind.y * (0.6 + 0.8 * g.x);
    let low = flakes.eye.xyz - span * 0.5;

    // Where the flake would be on the mean drift alone, and how long ago it entered the box's top.
    let still = h * span + (drift - vec3(0.0, fall, 0.0)) * t - low;
    let base = low + still - span * floor(still / span);
    let age = (low.y + span.y - base.y) / fall;

    // The wind's push since then, worked out where the mean drift puts the flake, then again
    // where that push has carried it, at the pace it has really been going.
    let mean = length(drift);
    let first = carry(base.xz, age, mean);
    let own = mean + dot(first.moved, flakes.air.xz) / max(age, 0.5);
    let wind = carry(base.xz + first.moved, age, own);

    // A gust stirs the air into eddies: the flakes' tumbling circles widen and lift.
    let wobble = 0.5 + 0.9 * g.y;
    let r = (0.08 + 0.22 * g.z) * (1.0 + 2.0 * wind.gust);
    let sway = vec3(
        sin(t * wobble + h.z * 6.283),
        0.8 * wind.gust * sin(t * wobble * 1.7 + h.y * 6.283),
        cos(t * wobble * 0.83 + h.x * 6.283),
    ) * r;
    let rel = still + sway + vec3(wind.moved.x, 0.0, wind.moved.y);
    let p = low + rel - span * floor(rel / span);

    // Fade in near the box's faces and out right at the eye. Where the mean-drift place wraps
    // round the box the wind's push is worked out somewhere new, so fade there too.
    let q = abs(p - flakes.eye.xyz) / (span * 0.5);
    let edge = 1.0 - smoothstep(0.75, 1.0, max(q.x, max(q.y, q.z)));
    let qb = abs(base.xz - flakes.eye.xz) / (span.xz * 0.5);
    let seam = 1.0 - smoothstep(0.88, 1.0, max(qb.x, qb.y));
    let to_eye = flakes.eye.xyz - p;
    let dist = length(to_eye);
    let near = smoothstep(0.25, 0.7, dist);
    let live = select(0.0, 1.0, f32(i) < flakes.wind.w);

    let d = to_eye / max(dist, 1e-4);
    let right = normalize(cross(vec3(0.0, 1.0, 0.0), d) + vec3(1e-4, 0.0, 0.0));
    let up = cross(d, right);
    let size = flakes.span.w * (0.55 + 0.9 * h.y * h.y) * live;
    let world = p + (right * (uv.x - 0.5) + up * (uv.y - 0.5)) * size;

    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(world, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    // Turned toward the eye and a little up, so a flake takes the sky's light from above too.
    out.world_normal = normalize(d + vec3(0.0, 0.7, 0.0));
@if(VERTEX_UVS_A)
    out.uv = uv;
@if(VERTEX_COLORS)
    out.color = vec4(1.0, 1.0, 1.0, edge * near * seam);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
}
