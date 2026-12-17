// Drips from the eaves (`src/rain.rs`): rain that lands on the pavilion's thatch, the bridge's
// deck and rails, the lanterns' caps and the fence runs to their edges and falls from there as
// big drops, one from each drip point every second or so, faster in heavier rain.
//
// Each drip point is one quad in the mesh, every corner holding the point: position is the lip
// (m), normal.x the height the drop lands at, normal.y a seed, and uv the corner (across -1..1,
// along 0..1). A drop swells on the lip for a quarter of its period, then falls freely, from
// rest, under gravity; it is drawn as long as the film camera's 1/25 s exposure smears it, and
// at least a pixel wide, like the streaks (`rain_wind_rain2.wesl`), whose light it shares.

import bevy_pbr::render::mesh_view_bindings::{view, globals, lights};

struct DripParams {
    // x: the rain falling (0 to 1); y: gravity (m/s^2); zw: unused
    a: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> drip: DripParams;

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) eye_dir: vec3<f32>,
    @location(2) alpha: f32,
}

// A drop of about 4 mm, the size that leaves a dripping edge.
const RADIUS: f32 = 0.002;
const EXPOSURE: f32 = 0.04;

fn hash(x: f32) -> f32 {
    var h = bitcast<u32>(x) * 747796405u + 2891336453u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    return f32(h ^ (h >> 16u)) / 4294967295.0;
}

@vertex
fn vertex(v: Vertex) -> Out {
    var out: Out;
    out.corner = v.uv;
    out.clip = vec4(0.0, 0.0, -1.0, 1.0);
    out.alpha = 0.0;
    out.eye_dir = vec3(0.0, -1.0, 0.0);
    let rain = drip.a.x;
    let g = drip.a.y;
    let lip = v.position;
    let land = v.normal.x;
    let seed = v.normal.y;
    let drop_h = lip.y - land;
    if rain <= 0.0 || drop_h < 0.05 {
        return out;
    }
    // Heavier rain feeds the edge faster; each point keeps its own beat.
    let period = mix(2.4, 0.55, rain) * (0.7 + 0.6 * hash(seed * 13.7));
    let t = globals.time / period + seed;
    let k = floor(t);
    // In light rain a point skips some of its beats.
    if hash(k + seed * 101.3) > 0.35 + 0.65 * rain {
        return out;
    }
    let since = (t - k) * period - 0.25 * period;
    var y: f32;
    var len: f32;
    if since < 0.0 {
        // Swelling on the lip.
        let grown = 1.0 + since / (0.25 * period);
        y = lip.y - 0.002;
        len = 2.0 * RADIUS * (0.5 + 0.7 * grown);
    } else {
        y = lip.y - 0.5 * g * since * since;
        len = max(g * since * EXPOSURE, 2.0 * RADIUS);
    }
    if y < land {
        return out;
    }
    let p0 = vec3(lip.x, y, lip.z);
    let cam = view.world_position.xyz;
    let to_eye = cam - p0;
    let dist = length(to_eye);
    let fall = vec3(0.0, -1.0, 0.0);
    let side = normalize(cross(fall, to_eye));
    let pixel = 2.0 * dist / (view.clip_from_view[1][1] * view.main_pass_viewport.w);
    let w = max(RADIUS, pixel);
    // The quad runs up from the drop's foot, its trailing smear behind it.
    let p = p0 - fall * len * v.uv.y + side * v.uv.x * w;
    out.clip = view.clip_from_world * vec4(p, 1.0);
    out.alpha = (RADIUS / w) * smoothstep(0.3, 1.0, dist) * (1.0 - smoothstep(18.0, 30.0, dist));
    out.eye_dir = -to_eye / max(dist, 1e-3);
    return out;
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let across = 1.0 - in.corner.x * in.corner.x;
    let along = smoothstep(0.0, 0.3, in.corner.y) * (1.0 - smoothstep(0.5, 1.0, in.corner.y));
    let a = clamp(in.alpha * across * along * 0.8, 0.0, 1.0);
    // The streaks' light: a share of each directional light, flashing toward it.
    var light = vec3(0.0);
    let eye_dir = normalize(in.eye_dir);
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let l = lights.directional_lights[i];
        let cos_t = dot(eye_dir, -l.direction_to_light);
        let g = 0.6;
        let phase = (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * cos_t, 1.5) / 12.566;
        light += l.color.rgb * (0.05 + 0.14 * phase) * max(l.direction_to_light.y + 0.1, 0.0);
    }
    return vec4(light * view.exposure, a);
}
