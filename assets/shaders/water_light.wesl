// Light under water, shared by the ground, the stones and the koi pond's silt
// (`ground_water.wesl`, `rock_water.wesl`, `silt_water.wesl`; `src/caustics.rs` feeds it).
//
// Caustics. A rippled surface is a sheet of weak lenses: a crest focuses the sunlight under it
// and a trough spreads it. For a ray coming down near the vertical, the surface's slope grad h
// bends it sideways by (1 - 1/n) grad h per meter of water, so a patch of the surface lands on
// the bed d meters down stretched by the Jacobian J = 1 + d (1 - 1/n) lap h, to first order, and
// the light on the bed is 1/|J| of the light above it. Evan Wallace's WebGL water measures the
// same area ratio with screen derivatives of a refracted mesh; here it comes in closed form from
// the curvature of the very ripples the water shader draws: the ripple map's Laplacian, moved
// with the simulated flow on the same two-phase cycle (`water.wesl`), and the simulated
// surface's own. Shallow, choppy riffles focus within a few centimeters and draw sharp, busy
// nets; a deep pool spreads them into soft mottling, and foam scatters them away. The koi pond
// takes the curvature of its live rings (`pond.wesl`'s wave packets) instead.
//
// Each directional light above the horizon (the sun, the moon) adds its own pattern, through
// its own shadow map, refracted toward the vertical as it enters the water.
//
// Rain. `misc.y` says how wet the garden is (0 dry, 1 soaked), for the ground and the stones.

import bevy_pbr::render::{
    mesh_view_bindings::{globals, lights, view},
    shadows,
};

struct WaterLight {
    // x: ripple tiles per meter, y: ripple strength, z: seconds per flow cycle, w: calm share
    detail: vec4<f32>,
    // x: the koi pond's water level (m), y: wetness from rain (0 to 1), z: the curvature map's
    // full scale (per texel), w: foam gain
    misc: vec4<f32>,
    // x: river grid length (m), y: width (m), z: caustic strength (0 off, 1 as computed),
    // w: the pond's breeze slope
    grid: vec4<f32>,
    // The pond's ring sources, as in `pond.wesl`: xy world x, z; z age (s); w strength,
    // negative for a kiss.
    events: array<vec4<f32>, 48>,
    // x: wavenumber; y: phase speed; z: group speed; w: slope weight
    waves: array<vec4<f32>, 6>,
    // x: ring sources
    counts: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(110) var<storage, read> water_light: WaterLight;
// r: the ripple map's curvature, packed around 0.5; g: the ripple map's slow noise (its alpha)
@group(constants::MATERIAL_BIND_GROUP) @binding(111) var curv_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(112) var curv_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(113) var level_tex: texture_2d<f32>;
// rg: u, w velocity (m/s); b: foam; a: depth (m)
@group(constants::MATERIAL_BIND_GROUP) @binding(114) var stream_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(115) var stream_sampler: sampler;

const IOR: f32 = 1.33;
// 1 - 1/n: how far a ray bends sideways per unit of surface slope, per meter of water.
const BEND: f32 = 0.248;
// Texels across one tile of the ripple map (`render::detail_image`).
const TEXELS: f32 = 512.0;
// The brightest a focus gets, and how much of the pattern survives each meter of water: past a
// few tenths of a meter the light scattered in the water itself blurs the net.
const MAX_FOCUS: f32 = 4.0;
const KEEP_PER_M: f32 = 0.25;
// The pond's ring packets (`pond.wesl`).
const REACH: f32 = 1.6;
const WIDTH_0: f32 = 1.5;
const WIDTH_GROWTH: f32 = 0.5;
const FILM: f32 = 0.35;
const VISCOSITY2: f32 = 2e-6;
const KISS_K_MIN: f32 = 200.0;

fn wetness() -> f32 {
    return water_light.misc.y;
}

fn pond_level() -> f32 {
    return water_light.misc.x;
}

fn level_at(c: vec2<i32>, size: vec2<i32>) -> f32 {
    return textureLoad(level_tex, clamp(c, vec2(0), size - vec2(1)), 0).r;
}

// The river's level at a point, blended between the four nearest cells.
fn river_level(p: vec2<f32>) -> f32 {
    let size = vec2<i32>(textureDimensions(level_tex));
    let g = p / water_light.grid.xy * vec2<f32>(size) - 0.5;
    let c = vec2<i32>(floor(g));
    let f = fract(g);
    return mix(
        mix(level_at(c, size), level_at(c + vec2(1, 0), size), f.x),
        mix(level_at(c + vec2(0, 1), size), level_at(c + vec2(1, 1), size), f.x),
        f.y,
    );
}

// How far the river's level differs across the four cells round p (m). Over a step the level
// blends the pool above with the pool below, which puts the face of the step "under" water it
// does not have; a large spread marks a fall, where the sheet of water scatters the light anyway.
fn river_spread(p: vec2<f32>) -> f32 {
    let size = vec2<i32>(textureDimensions(level_tex));
    let c = vec2<i32>(floor(p / water_light.grid.xy * vec2<f32>(size) - 0.5));
    let a = level_at(c, size);
    let b = level_at(c + vec2(1, 0), size);
    let d = level_at(c + vec2(0, 1), size);
    let e = level_at(c + vec2(1, 1), size);
    return max(max(a, b), max(d, e)) - min(min(a, b), min(d, e));
}

fn river_flow(p: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(stream_tex, stream_sampler, p / water_light.grid.xy, 0.0);
}

fn in_river(p: vec2<f32>) -> bool {
    return all(p >= vec2(0.0)) && all(p <= water_light.grid.xy);
}

// The simulated surface's own curvature at p (1/m): standing waves and the bulge over a stone
// focus too, on a larger scale.
fn grid_lap(p: vec2<f32>) -> f32 {
    let size = vec2<i32>(textureDimensions(level_tex));
    let dx = water_light.grid.x / f32(size.x);
    let c = vec2<i32>(floor(p / water_light.grid.xy * vec2<f32>(size)));
    let h = level_at(c, size);
    let lap = level_at(c + vec2(1, 0), size) + level_at(c - vec2(1, 0), size)
        + level_at(c + vec2(0, 1), size) + level_at(c - vec2(0, 1), size) - 4.0 * h;
    // A step at a drop is not a lens; keep the gentle part. The solver's cells are a few
    // centimeters wide and read nearest, so a strong curvature here draws the cells themselves as
    // blocks of light (the speckled patch at the lip of camera 3's fall, at 40 per meter): hold
    // it to the ripples' own scale, about 10 per meter.
    return clamp(lap / (dx * dx), -10.0, 10.0);
}

fn curv(p: vec2<f32>, lod: f32) -> f32 {
    return textureSampleLevel(curv_tex, curv_sampler, p, lod).r * 2.0 - 1.0;
}

// The river surface's curvature (1/m) at s: the ripple layers the water shader draws, moved by
// the flow on its cycle, scaled by how choppy the water is there. `lod` softens the map for a
// distant or deep floor.
fn river_lap(s: vec2<f32>, flow: vec4<f32>, lod: f32) -> f32 {
    let tiling = water_light.detail.x;
    let period = water_light.detail.z;
    let p = s * tiling;
    let stagger = textureSampleLevel(curv_tex, curv_sampler, s * 0.067, max(lod - 3.0, 0.0)).g;
    let t = globals.time / period + stagger * 2.0;
    let ph0 = fract(t);
    let ph1 = fract(t + 0.5);
    let blend = abs(1.0 - 2.0 * ph0);
    let drift = flow.xy * tiling * period;
    let a0 = curv(p - drift * ph0, lod);
    let a1 = curv(p - drift * ph1 + vec2(0.37, 0.61), lod);
    let b0 = curv(p * 2.3 - drift * 2.3 * ph0 + vec2(0.13, 0.71), lod + 1.2);
    let b1 = curv(p * 2.3 - drift * 2.3 * ph1 + vec2(0.53, 0.29), lod + 1.2);
    let keep = inverseSqrt(blend * blend + (1.0 - blend) * (1.0 - blend));
    // The second layer is 2.3 times finer, so its slopes change 2.3 times faster.
    let tex = (mix(a0, a1, blend) + 0.6 * 2.3 * mix(b0, b1, blend)) * keep;
    let speed = length(flow.xy);
    let chop = mix(water_light.detail.w, 1.0, smoothstep(0.05, 1.2, speed));
    let amp = water_light.detail.y * chop;
    return tex * water_light.misc.z * TEXELS * tiling * amp + grid_lap(s);
}

// One ring source's radial slope at distance r from its center (`ring_slope` in pond.wesl), and
// at r + dr, in one pass: the terms that depend only on the ring's age are shared.
fn ring_f(r: f32, dr: f32, e: vec4<f32>) -> vec2<f32> {
    let age = e.z;
    let strength = abs(e.w);
    let kiss = e.w < 0.0;
    let rr = vec2(r, r + dr);
    var g = vec2(0.0);
    let widen = sqrt(WIDTH_0 / (WIDTH_0 + WIDTH_GROWTH * age));
    let spread = sqrt(0.1 / (rr + 0.03));
    for (var j = 0u; j < 6u; j++) {
        let w = water_light.waves[j];
        if kiss && w.x < KISS_K_MIN { continue; }
        let lambda = 6.2832 / w.x;
        let sigma = lambda * (WIDTH_0 + WIDTH_GROWTH * age);
        let off = (rr - w.z * age) / sigma;
        // Far outside the packet's envelope the wave adds nothing: skip its exponentials.
        if abs(off.x) > 4.5 { continue; }
        let env = exp(-0.5 * off * off);
        let decay = exp(-(VISCOSITY2 * w.x * w.x + FILM) * age);
        g += -w.w * decay * widen * env * spread * sin(w.x * (rr - w.y * age));
    }
    let gain = select(sqrt(strength), 3.0 * strength, kiss);
    let onset = (1.0 - exp(-age * 25.0)) * smoothstep(vec2(0.0), vec2(0.015), rr);
    return g * gain * onset;
}

// The pond surface's curvature (1/m) at s: the divergence of its rings' slopes, f' + f / r for
// each, and of its faint breeze.
fn pond_lap(s: vec2<f32>, calm: f32) -> f32 {
    var lap = 0.0;
    let n = u32(water_light.counts.x);
    let e1 = 0.0015;
    for (var i = 0u; i < n; i++) {
        let ev = water_light.events[i];
        let r = length(s - ev.xy);
        if r > REACH || r < 1e-3 { continue; }
        let f = ring_f(r, e1, ev);
        lap += (f.y - f.x) / e1 + f.x / r;
    }
    lap *= calm;
    let t = globals.time;
    let b = water_light.grid.w;
    lap += b * (-8.1 * sin(s.x * 9.0 + t * 0.9) + 3.5 * cos(s.x * 7.0 - t * 1.1 + s.y * 3.0)
        - 9.9 * sin(s.y * 11.0 + t * 0.8) - 3.5 * cos(s.x * 5.0 + t * 0.6 - s.y * 7.0));
    return lap;
}

// The direction toward a light under the water: refracted toward the vertical at a flat surface.
fn up_ray(l: vec3<f32>) -> vec3<f32> {
    let t = refract(-l, vec3(0.0, 1.0, 0.0), 1.0 / IOR);
    return -t;
}

// How bright the focused light is, against the light that would land on a flat bed: 1/|J|,
// softened at the focus so a fold never draws a seam, faded with depth and toward the shore.
fn focus(lap: f32, depth: f32) -> f32 {
    let j = 1.0 + depth * BEND * lap;
    let c = min(1.0 / sqrt(j * j + 0.06), MAX_FOCUS);
    let fade = smoothstep(0.004, 0.03, depth) * pow(KEEP_PER_M, depth);
    return 1.0 + (c - 1.0) * fade * water_light.grid.z;
}

// The light the caustics add (or take away, as a negative) at a diffuse point `w` with normal
// `n` and diffuse albedo `albedo`, `depth` meters under a surface whose curvature `lap_at`
// gives. Matches Bevy's direct light: color times n.l over pi, through the shadow map, at the
// view's exposure. `river` picks the river's surface, otherwise the pond's.
fn caustic_light(
    w: vec3<f32>, n: vec3<f32>, albedo: vec3<f32>, depth: f32, frag: vec2<f32>, foot: f32, river: bool,
) -> vec3<f32> {
    if depth <= 0.0 || water_light.grid.z <= 0.0 {
        return vec3(0.0);
    }
    let view_z = dot(vec4<f32>(
        view.view_from_world[0].z,
        view.view_from_world[1].z,
        view.view_from_world[2].z,
        view.view_from_world[3].z
    ), vec4(w, 1.0));
    // A distant floor averages the net out: take a coarser mip as a pixel covers more texels.
    // The bias keeps the net at the ripples' own scale (a few centimeters): finer than that the
    // first passes drew a pixel-sized glitter, which no camera sees under moving water.
    let lod = log2(max(foot * water_light.detail.x * TEXELS, 1.0)) + 2.0 * depth + 1.5;
    var add = vec3(0.0);
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let light = &lights.directional_lights[i];
        let l = (*light).direction_to_light;
        if l.y < 0.02 { continue; }
        let up = up_ray(l);
        let ndl = max(dot(n, up), 0.0);
        if ndl <= 0.0 { continue; }
        // Where on the surface the light that lands here came through.
        let s = w.xz + up.xz * (depth / up.y);
        var lap = 0.0;
        var scatter = 1.0;
        var shadow = -1.0;
        if river {
            // Shadowed beds take no caustics: test first, as the river's curvature costs more.
            // Not on the face of a step, nor under a fall.
            let fall = 1.0 - smoothstep(0.02, 0.06, max(river_spread(w.xz), river_spread(s)));
            if fall <= 0.0 { continue; }
            shadow = shadows::fetch_directional_shadow(i, vec4(w, 1.0), n, view_z, frag);
            if shadow <= 0.0 { continue; }
            scatter = fall;
            let flow = river_flow(s);
            lap = river_lap(s, flow, lod);
            // Foam scatters the light before it can focus.
            scatter *= 1.0 - smoothstep(0.1, 0.6, flow.z * water_light.misc.w);
        } else {
            // The pond is still most of the time: with no ring in reach its curvature is the
            // breeze's alone and cheap, and the test below skips the shadow map.
            lap = pond_lap(s, smoothstep(0.02, 0.14, depth));
        }
        let c = (focus(lap, depth) - 1.0) * scatter;
        // Under 2% the change does not show.
        if abs(c) < 0.02 { continue; }
        if shadow < 0.0 {
            shadow = shadows::fetch_directional_shadow(i, vec4(w, 1.0), n, view_z, frag);
        }
        add += (*light).color.rgb * ndl * shadow * c;
    }
    // The light lands on the bed's own color, but most of the green in our bed is the moss and
    // algae of the detail photo, which saturated the bright net into a mint glitter in the first
    // passes. Real nets on a stream bed read as sunlight: keep the bed's brightness and a third
    // of its hue.
    let grey = dot(albedo, vec3(0.2126, 0.7152, 0.0722));
    let bed = mix(vec3(grey), albedo, 0.35);
    return add * bed * (1.0 / 3.14159265) * view.exposure;
}
