// Lying snow, shared by every material the Season control dresses for winter (`src/seasons.rs`).
//
// Snow settles where a surface faces up and slides off where it is steep: cover rises from
// nothing at about 60 degrees from level to full below about 40 (Ohlsson and Seipel, "Real-time
// rendering of accumulated snow", 2004, weight the cover by the angle to the vertical the same
// way). Noise at three scales breaks the line where it starts, so the edge wanders as drifts do.
// Shelters stop it under a roof or a lantern's cap: a fragment below a shelter's underside and
// inside its footprint gets none, fading in over a soft edge where the wind blows some under.
// The research note is `docs/research/2026-12-16-seasons.md`.
//
// Under the snow the surface's own bumps are buried, so the shading normal goes back to the
// geometry's. Fresh snow reflects about 90 percent of visible light (SLF; Warren 1980), a little
// more in the blue; it is matte, with a weak specular lobe from the ice grains.

import bevy_pbr::render::pbr_types::PbrInput;

struct Season {
    // x: snow cover (0 none, 1 full), y: autumn (0 spring, 1 the full colors), z: thin snow
    // (the far ridges' dusting), w: seconds, for anything that moves
    look: vec4<f32>,
    // The snow mask's box: world x0, z0, then 1 / its size along x and z (`seasons::SnowMask`).
    mask: vec4<f32>,
    // Four shelters, two vectors each: (x, z, half size, height of its underside), then
    // (cos yaw, sin yaw, how far below the underside it reaches in meters, positive for a square
    // and negative for a round one, soft edge in meters). Half size 0 is no shelter.
    shelter: array<vec4<f32>, 8>,
}

// Fresh snow's albedo, linear.
const SNOW: vec3<f32> = vec3(0.84, 0.87, 0.92);

fn snow_hash(p: vec2<f32>) -> f32 {
    let q = bitcast<vec2<u32>>(vec2<i32>(floor(p)));
    var h = q.x * 1664525u + q.y * 1013904223u + 374761393u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    h = h ^ (h >> 16u);
    return f32(h) / 4294967295.0;
}

// Value noise in [0, 1].
fn snow_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(snow_hash(i), snow_hash(i + vec2(1.0, 0.0)), u.x),
        mix(snow_hash(i + vec2(0.0, 1.0)), snow_hash(i + vec2(1.0, 1.0)), u.x),
        u.y
    );
}

// 1 in the open, 0 under a shelter.
fn snow_open(w: vec3<f32>, s: Season) -> f32 {
    var open = 1.0;
    for (var i = 0u; i < 4u; i++) {
        let a = s.shelter[i * 2u];
        let b = s.shelter[i * 2u + 1u];
        // A lantern's cap keeps its firebox dry, not the ground around its foot.
        if a.z <= 0.0 || w.y > a.w || w.y < a.w - abs(b.z) {
            continue;
        }
        let d = w.xz - a.xy;
        let l = vec2(b.x * d.x + b.y * d.y, -b.y * d.x + b.x * d.y);
        var inside = a.z - length(l);
        if b.z > 0.0 {
            inside = a.z - max(abs(l.x), abs(l.y));
        }
        open = min(open, 1.0 - smoothstep(-0.02, b.w, inside));
    }
    return open;
}

// How much snow lies on a surface at world point `w` with geometric normal `n` (0 to 1), for a
// cover of `amount`. Below full cover the snow lies in patches, thickest on the flattest ground.
fn snow_amount(w: vec3<f32>, n: vec3<f32>, amount: f32, s: Season) -> f32 {
    if amount <= 0.0 {
        return 0.0;
    }
    let drift = snow_noise(w.xz * 0.9 + vec2(w.y * 0.5, 3.1));
    let grain = snow_noise(w.xz * 7.0 + vec2(w.y * 3.0, 17.0));
    let fine = snow_noise(w.xz * 41.0 + vec2(w.y * 23.0, 5.0));
    let lean = n.y + 0.2 * (drift - 0.5) + 0.12 * (grain - 0.5) + 0.06 * (fine - 0.5);
    var c = smoothstep(0.5, 0.76, lean);
    let patch_ = 0.55 * drift + 0.3 * grain + 0.15 * fine;
    c *= clamp((patch_ + amount * 1.35 - 1.0) * 5.0, 0.0, 1.0);
    return c * snow_open(w, s);
}

fn snow_cover(w: vec3<f32>, n: vec3<f32>, s: Season) -> f32 {
    return snow_amount(w, n, s.look.x, s);
}

// Lays snow of cover `c` over a surface about to be lit.
fn apply_snow(p: ptr<function, PbrInput>, c: f32) {
    if c <= 0.0 {
        return;
    }
    let w = (*p).world_position.xyz;
    // Faint unevenness in the snow's tone, and a soft wind-packed ripple in its normal.
    let tone = 0.93 + 0.07 * snow_noise(w.xz * 11.0 + 7.0);
    let e = 0.05;
    let h0 = snow_noise(w.xz * 6.0);
    let g = vec2(snow_noise(w.xz * 6.0 + vec2(e * 6.0, 0.0)) - h0, snow_noise(w.xz * 6.0 + vec2(0.0, e * 6.0)) - h0);
    let geo = normalize((*p).world_normal);
    let n = normalize(geo - vec3(g.x, 0.0, g.y) * 0.25);
    let m = &(*p).material;
    (*m).base_color = vec4(mix((*m).base_color.rgb, SNOW * tone, c), (*m).base_color.a);
    (*m).perceptual_roughness = mix((*m).perceptual_roughness, 0.7, c);
    (*m).metallic = mix((*m).metallic, 0.0, c);
    (*m).reflectance = mix((*m).reflectance, vec3(0.35), c);
    (*m).diffuse_transmission = mix((*m).diffuse_transmission, 0.0, c);
    (*m).specular_transmission = mix((*m).specular_transmission, 0.0, c);
    (*m).clearcoat = mix((*m).clearcoat, 0.0, c);
    (*p).N = normalize(mix((*p).N, n, c));
}
