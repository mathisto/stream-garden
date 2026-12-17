// What keeps the rain off (`src/rain.rs`, the cover map), and what rain does to a surface it
// reaches: the share of the rain that reaches a point, puddles in the hollows of flat stone, and
// the rings drops ring in them.
//
// The cover map is a top-down height map of the garden's roofs and canopies, built once on the
// CPU from the meshes of the pavilion, the bridge, the lanterns, the fence and the trees, as
// Remember Me's rain built its occlusion from a top-down depth map (Lagarde, 2013). It holds,
// per texel: r, the top of anything solid over it (m); g, the top of the leaves over it (m); b,
// how much of the rain the leaves catch (0 to 1). A point under a roof gets no rain; under a
// crown it gets the share the leaves let through. The rain slants on the breeze, so the roof
// that shelters a point lies upwind of it by the drift per meter of fall times its height.
//
// Every material that binds it puts it at 116 to 118.

struct RainCover {
    // x0, z0 of the map (m), then 1 / its size along x and z; z = 0 while no map exists, when
    // nothing is covered.
    area: vec4<f32>,
    // x: how wet the garden is (0 dry, 1 soaked) for materials without the water's light block;
    // yz: the rain's drift (m across per m of fall, along x and z); w: unused.
    state: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(116) var<uniform> rain_cover: RainCover;
@group(constants::MATERIAL_BIND_GROUP) @binding(117) var cover_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(118) var cover_sampler: sampler;

// No roof and no leaves.
const OPEN: vec4<f32> = vec4(-100.0, -100.0, 0.0, 0.0);

fn cover_at(xz: vec2<f32>) -> vec4<f32> {
    if rain_cover.area.z <= 0.0 {
        return OPEN;
    }
    let uv = (xz - rain_cover.area.xy) * rain_cover.area.zw;
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) {
        return OPEN;
    }
    return textureSampleLevel(cover_tex, cover_sampler, uv, 0.0);
}

// The cover over p, looked up where a drop reaching p passed the top of it.
fn cover_over(p: vec3<f32>, drift: vec2<f32>) -> vec4<f32> {
    let c = cover_at(p.xz);
    let rise = clamp(max(c.r, c.g) - p.y, 0.0, 12.0);
    return cover_at(p.xz - drift * rise);
}

// The share of the rain that reaches p (0 under a roof, 1 in the open), from one lookup.
fn reach_one(p: vec3<f32>) -> f32 {
    let c = cover_over(p, rain_cover.state.yz);
    let roofed = smoothstep(0.03, 0.25, c.r - p.y);
    let leaves = c.b * smoothstep(0.0, 0.6, c.g - p.y);
    return (1.0 - roofed) * (1.0 - leaves);
}

// The same, softened over about 12 cm: wind-blown drops and their splashes wet a little way in
// under an eave, and a drip line is never a hard edge.
fn rain_reach(p: vec3<f32>) -> f32 {
    if rain_cover.area.z <= 0.0 {
        return 1.0;
    }
    let e = 0.12;
    return 0.2 * (reach_one(p)
        + reach_one(p + vec3(e, 0.0, 0.0)) + reach_one(p - vec3(e, 0.0, 0.0))
        + reach_one(p + vec3(0.0, 0.0, e)) + reach_one(p - vec3(0.0, 0.0, e)));
}

// Integer hash of a lattice cell, three values in [0, 1].
fn cell_hash(c: vec2<f32>) -> vec3<f32> {
    let q = bitcast<vec2<u32>>(vec2<i32>(c));
    var h = vec3(q.x, q.y, q.x ^ q.y) * vec3(1664525u, 1013904223u, 2654435769u)
        + vec3(374761393u, 668265263u, 2246822519u);
    h = (h ^ (h.yzx >> vec3(16u))) * 2246822519u;
    h = (h ^ (h.zxy >> vec3(13u))) * 3266489917u;
    h = h ^ (h >> vec3(16u));
    return vec3<f32>(h) / 4294967295.0;
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(cell_hash(i).x, cell_hash(i + vec2(1.0, 0.0)).x, u.x),
               mix(cell_hash(i + vec2(0.0, 1.0)).x, cell_hash(i + vec2(1.0, 1.0)).x, u.x), u.y);
}

// How deep the water stands in the hollows of a flat stone top at xz, as a share of a puddle
// (0 dry to 1 a full film over the hollow), for wetness `wet`. Lagarde's rule ("Water drop 2b",
// 2013): water fills a surface's height field up to a flood level that rises with the rain, so
// the deepest hollows hold water first and small ones only darken. The hollows are a noise of
// stone grain 3 to 10 cm across, worn into the top.
fn puddle(xz: vec2<f32>, wet: f32) -> f32 {
    let h = 0.6 * value_noise(xz * 9.0 + 3.1) + 0.4 * value_noise(xz * 23.0 - 7.7);
    let flood = 0.5 * smoothstep(0.35, 1.0, wet);
    return smoothstep(0.0, 0.06, flood - h);
}

// Rings in standing water: each 9 cm cell takes a drop now and then, at a random place, and its
// ring runs out at 0.25 m/s and dies in 0.6 s (the capillary ring of a 2 mm drop). Returns the
// slope of the water (d height / dx, dz), to tilt a flat normal by. Lagarde used a tiled ring
// texture for this; a 3 by 3 cell search draws the same rings with no texture.
fn ripple_slope(xz: vec2<f32>, t: f32, rate: f32) -> vec2<f32> {
    let cell = 0.09;
    let q = xz / cell;
    let c0 = floor(q);
    var slope = vec2(0.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let c = c0 + vec2(f32(i), f32(j));
            let h = cell_hash(c);
            // Each cell rings once a period, its own phase; in light rain most periods are
            // skipped.
            let period = 0.9;
            let k = floor(t / period + h.z);
            let age = (t / period + h.z - k) * period;
            let hk = cell_hash(c + vec2(k * 7.0, k * 13.0));
            if hk.x > rate {
                continue;
            }
            let at = (c + 0.2 + 0.6 * vec2(hk.y, hk.z)) * cell;
            let d = xz - at;
            let r = length(d);
            let front = age * 0.25;
            let x = (r - front) / 0.012;
            let life = 1.0 - smoothstep(0.1, 0.6, age);
            // A ring is a wave packet: a cosine under a gaussian, its slope taken in closed form.
            let wave = -sin(x * 3.14159) * exp(-x * x) * life * 0.35;
            slope += wave * d / max(r, 1e-4);
        }
    }
    return slope;
}
