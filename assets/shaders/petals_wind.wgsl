// Sakura petals: they leave the tree crowns, flutter down on the breeze, and land. A petal that
// lands on water floats on it and rides the current; one that lands on the bank or a rock lies
// there a while and fades. Either way it then waits and falls again from a crown.
//
// The air is the garden's one wind (`src/wind.rs`), computed here from the same numbers as on the
// CPU and in `wind_sway.wesl`. A gust front shakes a flurry loose from each crown it reaches,
// carries the falling petals downwind and lifts them, and skitters petals lying on the grass a
// few meters on.
//
// One thread per petal, once per frame, after the water solver's `pack` pass has written the
// surface and flow textures this pass reads.
//
// Each petal is three vec4s:
//   a: position xyz, state (0 waiting, 1 falling, 2 floating, 3 resting)
//   b: velocity xyz (what the vertex shader tilts the petal by), seconds in this state
//   c: yaw (radians), tumble phase, spin rate (radians per second), seed in [0, 1)

struct PetalParams {
    // x: nx, y: nz, z: petals in play (the rest wait)
    grid: vec4<u32>,
    // x: cell size (m), y: dt (s), w: seconds a resting petal stays
    a: vec4<f32>,
    // x: share of the breeze a falling petal is carried by (the crowns shelter it), y: share of
    // a gust, z: lift in a full gust (m/s), w: still-air fall speed (m/s)
    wind: vec4<f32>,
    // xz: the wind's direction, y: its mean speed (m/s), w: unused
    air: vec4<f32>,
    // x: how far the air has carried the gust pattern (m) when this frame's steps began, y:
    // meters between gust fronts, z: a full gust's gain over the breeze, w: the petal clock when
    // this frame's steps began (prewarm runs many steps a frame, and the air moves on in them)
    field: vec4<f32>,
    // x, z: land map origin (m), y: land map spacing (m), w: most seconds a petal waits
    land: vec4<f32>,
    // x: land map columns, y: land map rows, z: crowns
    land_n: vec4<u32>,
    // Per tree: base of the trunk xyz, scale w. The crown is an ellipsoid above it, tilted with the
    // trunk (`lean`).
    crowns: array<vec4<f32>, 12>,
    // Per tree: xz points from the trunk toward the river.
    toward: array<vec4<f32>, 12>,
    // Per tree: the quaternion (xyzw) that tilts the tree toward the river about its trunk base.
    lean: array<vec4<f32>, 12>,
}

@group(0) @binding(0) var<uniform> p: PetalParams;
@group(0) @binding(1) var<storage, read_write> petals: array<vec4<f32>>;
// The bed with rocks (nx*nz) followed by the bare ground (nx*nz), as the solver has it.
@group(0) @binding(2) var<storage, read> bed: array<f32>;
// Drawn water surface height per cell, and u, w, foam, drawn depth per cell.
@group(0) @binding(3) var surface: texture_2d<f32>;
@group(0) @binding(4) var flow: texture_2d<f32>;
// Ground height on a coarser grid that reaches past the simulated strip, where the trees stand.
@group(0) @binding(5) var<storage, read> land: array<f32>;
// x: seconds since start, y: steps run. Only the `tick` pass writes it, so every petal in one
// step sees the same clock; the host may run several steps a frame.
@group(0) @binding(6) var<storage, read_write> clock: vec4<f32>;

const WAITING: f32 = 0.0;
const FALLING: f32 = 1.0;
const FLOATING: f32 = 2.0;
const RESTING: f32 = 3.0;

// A floating petal sits this far above the drawn surface, so it never flickers into it.
const FLOAT_LIFT: f32 = 0.004;
// Water shallower than this strands a floating petal.
const STRAND_DEPTH: f32 = 0.006;
// Longest a petal floats before it sinks out of play.
const FLOAT_SECONDS: f32 = 150.0;
// Crown shape for a tree of scale 1, from tools/blender/sakura.py: half-width, half-height and
// the height of its center above the trunk base (meters).
const CROWN_RX: f32 = 4.6;
const CROWN_RY: f32 = 1.9;
const CROWN_Y: f32 = 3.6;

fn hash(v: u32) -> u32 {
    // PCG, from Jarzynski and Olano, "Hash Functions for GPU Rendering" (2020).
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn rand(i: u32, salt: u32) -> f32 {
    return f32(hash(i ^ hash(salt + u32(clock.y) * 7919u))) / 4294967295.0;
}

fn nx() -> i32 { return i32(p.grid.x); }
fn nz() -> i32 { return i32(p.grid.y); }

fn in_strip(x: f32, z: f32) -> bool {
    let dx = p.a.x;
    return x >= 0.0 && z >= 0.0 && x < f32(nx()) * dx && z < f32(nz()) * dx;
}

fn cell(x: f32, z: f32) -> vec2<i32> {
    let c = vec2<i32>(floor(vec2(x, z) / p.a.x));
    return clamp(c, vec2(0), vec2(nx() - 1, nz() - 1));
}

fn land_at(x: f32, z: f32) -> f32 {
    let lx = i32(p.land_n.x);
    let lz = i32(p.land_n.y);
    let g = (vec2(x, z) - p.land.xz) / p.land.y;
    let i0 = clamp(vec2<i32>(floor(g)), vec2(0), vec2(lx - 2, lz - 2));
    let f = clamp(g - vec2<f32>(i0), vec2(0.0), vec2(1.0));
    let h00 = land[i0.y * lx + i0.x];
    let h10 = land[i0.y * lx + i0.x + 1];
    let h01 = land[(i0.y + 1) * lx + i0.x];
    let h11 = land[(i0.y + 1) * lx + i0.x + 1];
    return mix(mix(h00, h10, f.x), mix(h01, h11, f.x), f.y);
}

fn in_land(x: f32, z: f32) -> bool {
    let size = vec2<f32>(vec2(p.land_n.xy) - vec2(1u)) * p.land.y;
    let g = vec2(x, z) - p.land.xz;
    return all(g >= vec2(0.0)) && all(g <= size);
}

// Solid ground under (x, z): rocks included inside the strip.
fn ground_at(x: f32, z: f32) -> f32 {
    if in_strip(x, z) {
        let c = cell(x, z);
        return bed[c.y * nx() + c.x];
    }
    return land_at(x, z);
}

// Bilinear surface height and flow at (x, z), from the cell-centered textures.
struct Water {
    surface: f32,
    vel: vec2<f32>,
    depth: f32,
}

fn water_at(x: f32, z: f32) -> Water {
    let g = vec2(x, z) / p.a.x - vec2(0.5);
    let hi = vec2(nx() - 1, nz() - 1);
    let i0 = clamp(vec2<i32>(floor(g)), vec2(0), hi);
    let i1 = min(i0 + vec2(1), hi);
    let f = clamp(g - vec2<f32>(i0), vec2(0.0), vec2(1.0));
    let s = mix(
        mix(textureLoad(surface, i0, 0).r, textureLoad(surface, vec2(i1.x, i0.y), 0).r, f.x),
        mix(textureLoad(surface, vec2(i0.x, i1.y), 0).r, textureLoad(surface, i1, 0).r, f.x),
        f.y,
    );
    let q = mix(
        mix(textureLoad(flow, i0, 0), textureLoad(flow, vec2(i1.x, i0.y), 0), f.x),
        mix(textureLoad(flow, vec2(i0.x, i1.y), 0), textureLoad(flow, i1, 0), f.x),
        f.y,
    );
    // Depth from the nearest cell: blending it with a dry neighbor would strand petals early.
    let d = textureLoad(flow, cell(x, z), 0).w;
    return Water(s, q.xy, d);
}

// ---- The wind field: keep in step with `src/wind.rs` and `wind_sway.wesl`. ----

const FRONTS: i32 = 540;
const TAU: f32 = 6.2831853;

fn unit(h: u32) -> f32 {
    return f32(h & 0xFFFFFFu) / 16777216.0;
}

fn drift_now() -> f32 {
    return p.field.x + p.air.y * (clock.x - p.field.w);
}

fn breeze_at(xz: vec2<f32>, drift: f32) -> f32 {
    let u = dot(xz, p.air.xz) - drift;
    let q = dot(xz, vec2(-p.air.z, p.air.x));
    return 0.6 + 0.25 * sin(u * TAU / 240.0 + 0.7) + 0.15 * sin(u * TAU / 64.0 + q * 0.09);
}

fn front(k: i32, u: f32, q: f32) -> f32 {
    let n = u32(((k % FRONTS) + FRONTS) % FRONTS);
    let h = hash(n * 4u + 0x51EDu);
    let spell = 0.75 + 0.25 * sin(f32(n) * TAU / 20.0 + 1.0);
    let strength = pow(max((unit(hash(h)) - 0.15) / 0.85, 1e-6), 0.5) * spell;
    let center = (f32(k) + 0.25 + 0.5 * unit(hash(h + 1u))) * p.field.y;
    let middle = 2.0 + (unit(hash(h + 2u)) - 0.5) * 36.0;
    let half = 12.0 + 14.0 * unit(hash(h + 3u));
    let tail = 6.0 + 9.0 * unit(hash(h + 4u));
    let dq = (q - middle) / half;
    let side = exp(-dq * dq);
    let x = u - center + 3.0 * side;
    var along: f32;
    if x > 0.0 {
        along = exp(-(x / 3.5) * (x / 3.5));
    } else {
        along = exp(x / tail);
    }
    return strength * along * side;
}

fn gust_at(xz: vec2<f32>, drift: f32) -> f32 {
    let u = dot(xz, p.air.xz) - drift;
    let q = dot(xz, vec2(-p.air.z, p.air.x));
    let k0 = i32(floor(u / p.field.y));
    var calm = 1.0;
    for (var k = k0 - 1; k <= k0 + 3; k++) {
        calm *= 1.0 - front(k, u, q);
    }
    return 1.0 - calm;
}

// The air at pos, m/s (xyz), and the gust there (w).
fn air_at(pos: vec3<f32>) -> vec4<f32> {
    let drift = drift_now();
    let g = gust_at(pos.xz, drift);
    let b = breeze_at(pos.xz, drift);
    let along = vec3(p.air.x, 0.0, p.air.z);
    return vec4(along * p.air.y * (b + p.field.z * g), g);
}

// What carries a falling petal: the sheltered breeze and a larger share of the gusts, lifted in a
// gust, with slow eddies so petals from one tree spread out instead of falling in a line.
fn breeze(pos: vec3<f32>, t: f32) -> vec3<f32> {
    let drift = drift_now();
    let g = gust_at(pos.xz, drift);
    let b = breeze_at(pos.xz, drift);
    let along = vec3(p.air.x, 0.0, p.air.z);
    let carry = along * p.air.y * (p.wind.x * b + p.wind.y * p.field.z * g);
    let lift = p.wind.z * g * (0.75 + 0.25 * sin(t * 1.7 + pos.x * 2.0));
    let eddy = vec3(sin(pos.z * 0.9 + t * 0.4), 0.0, cos(pos.x * 0.7 - t * 0.35)) * 0.18 * (1.0 + g);
    return carry + vec3(0.0, lift, 0.0) + eddy;
}

// The crown a petal belongs to while it waits, and falls from.
fn crown_of(seed: f32) -> u32 {
    let n = max(p.land_n.z, 1u);
    return min(u32(seed * f32(n)), n - 1u);
}

// Rotates v by the unit quaternion q (xyzw).
fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

fn spawn(i: u32, k: u32) -> array<vec4<f32>, 3> {
    let tree = p.crowns[k];
    // A point near the crown's outer shell, where the blossom is, and more often on its lower
    // half, which is where petals visibly leave from.
    // Most petals leave from the side over the river: the overhang is what lights up a
    // riverside cherry, and those are the petals that end up as boats.
    let to_water = atan2(p.toward[k].z, p.toward[k].x);
    let phi = select(rand(i, 2u) * 6.2831853, to_water + (rand(i, 2u) - 0.5) * 2.2, rand(i, 12u) < 0.7);
    let cos_t = mix(-0.9, 0.6, rand(i, 3u));
    let sin_t = sqrt(1.0 - cos_t * cos_t);
    let r = mix(0.65, 1.0, sqrt(rand(i, 4u)));
    let s = tree.w;
    // The crown's own frame stands on the trunk; the lean tilts it about the base, so the
    // blossom sits over the water where the model's crown actually hangs.
    let local = vec3(
        cos(phi) * sin_t * r * CROWN_RX * s,
        CROWN_Y * s + cos_t * r * CROWN_RY * s,
        sin(phi) * sin_t * r * CROWN_RX * s,
    );
    let pos = tree.xyz + rotate(p.lean[k], local);
    let seed = rand(i, 5u);
    let spin = mix(1.5, 4.5, rand(i, 6u)) * select(-1.0, 1.0, rand(i, 7u) > 0.5);
    return array(vec4(pos, FALLING), vec4(0.0, 0.0, 0.0, 0.0), vec4(rand(i, 8u) * 6.2831853, rand(i, 9u) * 6.2831853, spin, seed));
}

fn wait(i: u32, c: vec4<f32>) -> array<vec4<f32>, 3> {
    // A negative age counts up to zero; the petal falls again then.
    let delay = rand(i, 11u) * p.land.w;
    return array(vec4(0.0, -100.0, 0.0, WAITING), vec4(0.0, 0.0, 0.0, -delay), c);
}

@compute @workgroup_size(64)
fn update(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i * 3u + 2u >= arrayLength(&petals) {
        return;
    }
    var a = petals[i * 3u];
    var b = petals[i * 3u + 1u];
    var c = petals[i * 3u + 2u];
    let dt = p.a.y;
    let t = clock.x;
    var out = array(a, b, c);

    if i >= p.grid.z {
        // Out of play: the density setting is below this petal's index.
        if a.w != WAITING {
            out = wait(i, c);
        }
        petals[i * 3u] = out[0];
        petals[i * 3u + 1u] = out[1];
        petals[i * 3u + 2u] = out[2];
        return;
    }

    var age = b.w + dt;
    if a.w == WAITING {
        // A gust at the petal's crown shakes it loose sooner: a gust front passing a tree
        // releases a flurry.
        let k = crown_of(c.w);
        let crown = p.crowns[k].xyz + rotate(p.lean[k], vec3(0.0, CROWN_Y * p.crowns[k].w, 0.0));
        let g = gust_at(crown.xz, drift_now());
        age = b.w + dt * (1.0 + 6.0 * g * g);
        if age >= 0.0 {
            out = spawn(i, k);
        } else {
            out[1].w = age;
        }
    } else if a.w == FALLING {
        // Tumbling: the flutter swings the petal side to side as it turns, and it falls faster
        // edge-on than flat.
        let ph = c.y + dt * (2.2 + 1.6 * c.w);
        let swing = vec3(cos(ph), 0.0, sin(ph * 0.73 + c.w * 6.0)) * (0.32 + 0.2 * c.w);
        let fall = p.wind.w * (0.85 + 0.35 * abs(sin(ph)));
        let vel = breeze(a.xyz, t) + swing - vec3(0.0, fall, 0.0);
        var pos = a.xyz + vel * dt;
        out = array(vec4(pos, FALLING), vec4(vel, age), vec4(c.x + c.z * dt, ph, c.z, c.w));
        if in_strip(pos.x, pos.z) {
            let w = water_at(pos.x, pos.z);
            let ground = ground_at(pos.x, pos.z);
            if w.depth > STRAND_DEPTH && pos.y <= w.surface && w.surface > ground {
                out[0] = vec4(pos.x, w.surface + FLOAT_LIFT, pos.z, FLOATING);
                out[1] = vec4(w.vel.x, 0.0, w.vel.y, 0.0);
                // Settled on the water, a petal turns slowly.
                out[2].z = c.z * 0.08;
            } else if pos.y <= ground {
                out[0] = vec4(pos.x, ground + 0.002, pos.z, RESTING);
                out[1] = vec4(0.0, 0.0, 0.0, 0.0);
            }
        } else if !in_land(pos.x, pos.z) || pos.y < -20.0 {
            out = wait(i, c);
        } else {
            let ground = land_at(pos.x, pos.z);
            if pos.y <= ground {
                out[0] = vec4(pos.x, ground + 0.002, pos.z, RESTING);
                out[1] = vec4(0.0, 0.0, 0.0, 0.0);
            }
        }
    } else if a.w == FLOATING {
        let w0 = water_at(a.x, a.z);
        // A little wander of its own, so petals on the same streamline drift apart.
        let wander = vec2(sin(t * 0.7 + c.w * 40.0), cos(t * 0.6 + c.w * 23.0)) * 0.03;
        // Wind drags the water's skin at about 3.5 percent of its speed, and the petal with it:
        // small in the current, but it is what packs petals into rafts in the eddies and against
        // the downwind bank. Just above the water the wind is about half its speed among the
        // trees.
        let drift = 0.035 * 0.5 * air_at(a.xyz).xz;
        let vel = w0.vel + wander + drift;
        let xz = a.xz + vel * dt;
        if !in_strip(xz.x, xz.y) || xz.x > f32(nx()) * p.a.x - 0.2 || age > FLOAT_SECONDS {
            out = wait(i, c);
        } else {
            let w = water_at(xz.x, xz.y);
            if w.depth <= STRAND_DEPTH {
                out[0] = vec4(xz.x, ground_at(xz.x, xz.y) + 0.002, xz.y, RESTING);
                out[1] = vec4(0.0, 0.0, 0.0, 0.0);
            } else {
                out[0] = vec4(xz.x, w.surface + FLOAT_LIFT, xz.y, FLOATING);
                out[1] = vec4(vel.x, 0.0, vel.y, age);
                out[2].x = c.x + c.z * dt;
            }
        }
    } else {
        // Resting on the bank or a rock until its time is up. A strong gust picks some up again
        // and skips them a few meters on.
        let g = gust_at(a.xz, drift_now());
        if age > p.a.w * (0.6 + 0.8 * c.w) {
            out = wait(i, c);
        } else if g > 0.6 && rand(i, 13u) < dt * 2.0 * (g - 0.6) {
            out[0] = vec4(a.x, a.y + 0.03, a.z, FALLING);
            out[1] = vec4(0.0, 0.0, 0.0, 0.0);
        } else {
            out[1].w = age;
        }
    }
    petals[i * 3u] = out[0];
    petals[i * 3u + 1u] = out[1];
    petals[i * 3u + 2u] = out[2];
}

@compute @workgroup_size(1)
fn tick() {
    clock = vec4(clock.x + p.a.y, clock.y + 1.0, 0.0, 0.0);
}
