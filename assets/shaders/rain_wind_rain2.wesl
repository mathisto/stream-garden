// Spring rain's streaks (`src/rain.rs`). The drops drift on the garden's breeze, and the
// streaks lean further when a gust reaches the eye (`rain::lean_rain`, `src/wind.rs`).
//
// The mesh is a list of quads whose positions hold no place: x is the streak's index and yz the
// corner (across -1..1, along 0..1). Each streak's place comes from a hash of its index: it falls
// at a raindrop's terminal speed through a box that follows the camera, and wraps round the box
// in world space, so the rain stays put as the camera moves and costs no CPU or compute pass.
// A drop is 1/25 s of fall long, the motion blur a film camera sees, and at least a
// pixel wide; narrower than that its opacity drops by its coverage instead, so far streaks fade
// rather than flicker.
//
// A falling drop is a tiny lens: it shows the sky's light refracted from behind and above it,
// and it flashes when it lies between the eye and a light (forward scattering). Its light here
// is a share of each directional light, brighter looking toward the light.
//
// Cover (`rain_cover.wesl`): a drop that has fallen below a roof's top under that roof is gone,
// and one under a crown is caught by the leaves with the chance the cover map gives, a little
// more of them the deeper it is in the crown. The roof is looked up upwind, along the drift.

import bevy_pbr::render::mesh_view_bindings::{view, globals, lights};
import package::shaders::rain_cover::cover_over;

struct RainParams {
    // x: share of the streaks drawn (the Rain setting); y: the box's width (m); z: its height (m);
    // w: fall speed (m/s)
    a: vec4<f32>,
    // xz: wind (m/s); y: streak length (m); w: streak width (m)
    b: vec4<f32>,
    // xz: the extra wind a gust at the eye adds (m/s), which leans the streaks
    c: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> rain: RainParams;

struct Vertex {
    @location(0) position: vec3<f32>,
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    // x: across the streak (-1..1), y: along it (0 bottom, 1 top)
    @location(0) corner: vec2<f32>,
    // From the eye to the drop, normalized; the light is worked out per pixel, since the view's
    // lights are bound for the fragment stage only.
    @location(1) eye_dir: vec3<f32>,
    @location(2) alpha: f32,
}

fn hash(i: u32) -> vec3<f32> {
    var h = vec3(i * 747796405u + 2891336453u, i * 2654435769u + 1013904223u, i * 3266489917u + 374761393u);
    h = (h ^ (h.yzx >> vec3(16u))) * 2246822519u;
    h = (h ^ (h.zxy >> vec3(13u))) * 3266489917u;
    h = h ^ (h >> vec3(16u));
    return vec3<f32>(h) / 4294967295.0;
}

@vertex
fn vertex(v: Vertex) -> Out {
    var out: Out;
    let index = u32(v.position.x);
    let corner = v.position.yz;
    out.corner = corner;
    let h = hash(index);
    let h2 = hash(index + 7919u);
    // Streaks past the Rain setting's share collapse to nothing.
    if h2.x > rain.a.x {
        out.clip = vec4(0.0, 0.0, -1.0, 1.0);
        out.alpha = 0.0;
        return out;
    }
    let width = rain.a.y;
    let height = rain.a.z;
    let speed = rain.a.w * (0.85 + 0.3 * h2.y);
    let wind = vec3(rain.b.x, 0.0, rain.b.z);
    // The drops drift on the steady breeze (a changing wind here would jump the whole box), and
    // the streaks lean with the gust as well.
    let fall = normalize(vec3(wind.x + rain.c.x, -speed, wind.z + rain.c.z));
    let t = globals.time;
    let cam = view.world_position.xyz;
    // Where the drop is in the box, wrapped round it in world space.
    let start = vec3(h.x * width, h.y * height, h.z * width);
    let moved = start + (wind - vec3(0.0, speed, 0.0)) * t;
    let base = cam - vec3(0.5 * width, 0.4 * height, 0.5 * width);
    let p0 = base + fract((moved - base) / vec3(width, height, width)) * vec3(width, height, width);

    // Roofs and leaves. A drop under a roof has hit it; under a crown, the leaves catch it with
    // the cover's chance, which builds over the first 60 cm into the crown.
    let cover = cover_over(p0, wind.xz / speed);
    let caught = cover.b * smoothstep(0.0, 0.6, cover.g - p0.y);
    if p0.y < cover.r - 0.02 || hash(index + 15485863u).y < caught {
        out.clip = vec4(0.0, 0.0, -1.0, 1.0);
        out.alpha = 0.0;
        return out;
    }

    // The streak runs along the fall direction, broadened across the view.
    let len = rain.b.y * (0.7 + 0.6 * h2.z);
    let to_eye = cam - p0;
    let dist = length(to_eye);
    let side = normalize(cross(fall, to_eye));
    // A pixel's width at this distance, against the drop's own width.
    let pixel = 2.0 * dist / (view.clip_from_view[1][1] * view.main_pass_viewport.w);
    let w = max(rain.b.w, pixel);
    let coverage = rain.b.w / w;
    let p = p0 - fall * len * corner.y + side * corner.x * w;
    out.clip = view.clip_from_world * vec4(p, 1.0);

    // Near streaks are blurred past seeing, far ones lost in the rain; the box's walls fade.
    let near = smoothstep(0.4, 1.5, dist);
    let rel = (p0 - base) / vec3(width, height, width);
    let walls = smoothstep(0.0, 0.12, min(min(rel.x, 1.0 - rel.x), min(rel.z, 1.0 - rel.z)))
        * smoothstep(0.0, 0.1, min(rel.y, 1.0 - rel.y));
    out.alpha = coverage * near * walls * (1.0 - smoothstep(8.0, 14.0, dist));
    out.eye_dir = -to_eye / max(dist, 1e-3);
    return out;
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    // Thickest in the middle across, and tapered at both ends.
    let across = 1.0 - in.corner.x * in.corner.x;
    let along = smoothstep(0.0, 0.25, in.corner.y) * (1.0 - smoothstep(0.6, 1.0, in.corner.y));
    let a = clamp(in.alpha * across * along * 0.55, 0.0, 1.0);
    // Light: a share of each directional light, and a flash looking toward it (Henyey-Greenstein,
    // g = 0.6, a water drop's strong forward lobe). A drop shows the sky refracted through it, so
    // its share is set to come out near the sky's brightness: light streaks against the trees
    // and the banks, faint ones against the sky.
    var light = vec3(0.0);
    let eye_dir = normalize(in.eye_dir);
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let l = lights.directional_lights[i];
        let cos_t = dot(eye_dir, -l.direction_to_light);
        let g = 0.6;
        let phase = (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * cos_t, 1.5) / 12.566;
        light += l.color.rgb * (0.04 + 0.12 * phase) * max(l.direction_to_light.y + 0.1, 0.0);
    }
    return vec4(light * view.exposure, a);
}
