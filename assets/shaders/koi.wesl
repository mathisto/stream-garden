// The koi's skin (`src/koi_mesh.rs`). The pattern is a texture painted per fish; this shader
// adds what a texture cannot hold at every distance:
//
// * Scales: a diamond net of about 35 scales along the lateral line, drawn in the body's own
//   units (meters, using the ring's perimeter from the second UV set) so they stay round from
//   head to tail. Each scale's normal leans tailward by about 12 degrees and bulges like a
//   shallow dome, and its rim (fukurin) is a little darker. The detail fades out to its average
//   once a scale is under about two pixels, so it never shimmers.
// * The mucus: Bevy's clearcoat, over the smooth normal, so the film stays smooth while the
//   scales tilt the skin under it.
// * A silvery sheen on the white skin and the belly.
// * Fins: solid sheets. Thinness shows in color and light: a pale, slightly desaturated
//   membrane between darker rays, darker toward the base, with diffuse transmission so the sun
//   glows through. Only the outline is cut out (scalloped between the rays); nothing is
//   dithered, since without temporal antialiasing a stochastic hole never resolves.
// * Eyes and barbels, by part id.
//
// Part ids (`uv_b.x`): 0 body, 1 dorsal, 2 caudal, 3 pectoral, 4 pelvic, 5 anal, 6 eye,
// 7 barbel. The water's tint along the view is not added here: the water shader tints
// everything under it. What is added here is the water above the fish: daylight reaches a koi
// 15 cm down through 15 to 25 cm of water and is dimmed and tinted on the way, by the diffuse
// attenuation Kd, which in clear water is a share of the extinction the pond shader uses.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::lights,
};

// x: rim darkness, y: silver on white skin, z: scale pitch (m), w: the pond's water level (m).
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> skin: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var fin_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var fin_samp: sampler;

const TAU: f32 = 6.2831853;
// Scales along the lateral line; the same number as `SCALES_ALONG` in koi_mesh.rs.
const SCALES_ALONG: f32 = 35.0;
// How far each scale's normal leans tailward: tan(12 degrees).
const TILT: f32 = 0.21;
// Share of the surface that is rim, on average, for when the net is too fine to draw.
const RIM_MEAN: f32 = 0.3;
// Diffuse attenuation of daylight going down (1/m), red, green, blue: about 0.4 of the pond's
// extinction (3.1, 2.1, 2.6 in `reflect::PondOptics`), our estimate for clear water, where the
// beam is lost mostly to scattering that stays in the downward stream.
const KD: vec3<f32> = vec3(1.24, 0.84, 1.04);
const IOR: f32 = 1.33;

// The daylight left after the water over a point `depth` meters down: the sun's path bends
// toward the vertical at the surface (Snell), so it crosses depth / cos(refracted angle).
fn under_light(depth: f32) -> vec3<f32> {
    if depth <= 0.0 || lights.n_directional_lights == 0u {
        return vec3(1.0);
    }
    let up = clamp(lights.directional_lights[0].direction_to_light.y, 0.05, 1.0);
    let sin2 = (1.0 - up * up) / (IOR * IOR);
    let cos_w = sqrt(1.0 - sin2);
    return exp(-KD * depth / cos_w);
}

fn hash2(p: vec2<i32>) -> f32 {
    // Integer mixing with adds and multiplies: wrapping u32 arithmetic is the same on every GPU.
    var h = bitcast<u32>(p.x) * 0x8DA6B343u + bitcast<u32>(p.y) * 0xD8163841u;
    h = (h + (h >> 13u)) * 0x5BD1E995u;
    h = (h + (h >> 15u)) * 0x2C1B3C6Du;
    h = h + (h >> 12u);
    return f32(h) / 4294967295.0;
}


// 1 where a fin is kept, 0 on the trimmed outline. `koi_prepass.wesl` has the same function, so
// the prepass cuts out the same fragments.
fn fin_alpha(kind: i32, uv: vec2<f32>, rays: f32, aa: f32) -> f32 {
    if kind < 1 || kind > 5 {
        return 1.0;
    }
    // The membrane is solid; only the outline is cut, and it scallops between the rays.
    let d = abs(fract(uv.x * rays) - 0.5);
    let scallop = mix(smoothstep(0.0, 0.5, d), 0.5, smoothstep(0.2, 0.6, aa));
    return select(0.0, 1.0, uv.y < 0.985 - 0.05 * scallop);
}

struct Scale {
    // Distance to the nearest and second-nearest scale centers, in pitches.
    d1: f32,
    d2: f32,
    // From the nearest center to the point, in pitches.
    local: vec2<f32>,
    id: vec2<i32>,
}

// The scale net: rows half a pitch apart, each shifted half a pitch from the one before, so the
// scales sit on a lattice turned 45 degrees. `scale_cell` in koi_mesh.rs is the same lattice.
fn scale_net(p: vec2<f32>) -> Scale {
    var s: Scale;
    s.d1 = 9.0;
    s.d2 = 9.0;
    let j0 = i32(round(p.y * 2.0));
    for (var dj = -1; dj <= 1; dj++) {
        let jj = j0 + dj;
        let off = select(0.0, 0.5, (jj & 1) != 0);
        let i0 = i32(floor(p.x - off));
        for (var k = 0; k < 2; k++) {
            let ii = i0 + k;
            let c = vec2(f32(ii) + off, f32(jj) * 0.5);
            let d = distance(p, c);
            if d < s.d1 {
                s.d2 = s.d1;
                s.d1 = d;
                s.local = p - c;
                s.id = vec2(ii, jj);
            } else if d < s.d2 {
                s.d2 = d;
            }
        }
    }
    return s;
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let kind = i32(round(in.uv_b.x));

    // Derivatives first, while every fragment of the quad is still running.
    let net = vec2(in.uv.x * SCALES_ALONG, in.uv.y * in.uv_b.y / skin.z);
    let net_dx = dpdx(net);
    let net_dy = dpdy(net);
    let dp1 = dpdx(in.world_position.xyz);
    let dp2 = dpdy(in.world_position.xyz);
    // Scales per pixel: the net fades to its average once a scale is under about two pixels.
    let px = max(length(net_dx), length(net_dy));
    // The fins' ray spacing in pixels, likewise: derivatives must run outside the branches.
    var rays = 6.0;
    if kind == 1 { rays = 20.0; }
    if kind == 2 { rays = 18.0; }
    if kind == 3 { rays = 15.0; }
    if kind == 4 { rays = 8.0; }
    let aa = fwidth(in.uv.x * rays);

    let N = normalize(pbr_input.N);

    if kind == 0 {
        // The body.
        var col = pbr_input.material.base_color.rgb;
        let back = 0.5 - 0.5 * cos(TAU * in.uv.y);
        let belly = 1.0 - smoothstep(0.1, 0.4, back);
        // The net's seam runs down the belly's midline, and its scales are faint there.
        let seam = smoothstep(0.0, 0.02, min(in.uv.y, 1.0 - in.uv.y));
        // Fades toward the nose and the tail, where the ring shrinks to nothing.
        let ends = smoothstep(0.0, 0.05, in.uv.x) * smoothstep(0.0, 0.03, 1.0 - in.uv.x);
        let detail = (1.0 - smoothstep(0.1, 0.45, px)) * seam * ends * mix(1.0, 0.35, belly);

        let sc = scale_net(net);
        // Each scale a shade of its own, and its rim darker (fukurin).
        col *= 1.0 + detail * 0.07 * (hash2(sc.id) - 0.5);
        let line = 1.0 - smoothstep(0.0, 0.07, sc.d2 - sc.d1);
        col *= 1.0 - skin.x * mix(RIM_MEAN, line, detail) * mix(1.0, 0.5, belly);

        // The scale's face: a shallow dome, leaning tailward. The frame is built from the
        // derivatives of the net's coordinates: T points tailward on the surface.
        let dp2perp = cross(dp2, N);
        let dp1perp = cross(N, dp1);
        var T = dp2perp * net_dx.x + dp1perp * net_dy.x;
        T = normalize(T - N * dot(T, N) + vec3(1e-6));
        let B = cross(N, T);
        let lean = (TILT + 0.7 * sc.local.x) * T + 0.7 * sc.local.y * B;
        pbr_input.N = normalize(N + lean * detail);
        // The mucus film sits over the smooth surface.
        pbr_input.clearcoat_N = N;

        // The white skin and the belly: guanine plates under the pigment, a weak mirror.
        let white = smoothstep(0.3, 0.6, min(col.r, min(col.g, col.b)));
        let silver = skin.y * white * mix(0.6, 1.0, belly);
        pbr_input.material.metallic = max(pbr_input.material.metallic, silver);
        pbr_input.material.perceptual_roughness =
            mix(pbr_input.material.perceptual_roughness, 0.28, silver);
        pbr_input.material.base_color = vec4(col, 1.0);
    } else if kind <= 5 {
        // A fin.
        let a = in.uv.x;
        let r = in.uv.y;
        let alpha = fin_alpha(kind, in.uv, rays, aa);
        if alpha < 0.5 {
            discard;
        }
        let tile = textureSampleLevel(
            fin_tex, fin_samp,
            vec2((f32(kind - 1) + mix(0.04, 0.96, a)) / 8.0, mix(0.03, 0.97, r)), 0.0,
        );
        // Thin and translucent by color: a pale, slightly desaturated membrane between darker
        // rays, darker toward the base. Nothing is dithered.
        let d1 = abs(fract(a * rays) - 0.5);
        var ray = 1.0 - smoothstep(0.08 - 0.5 * aa, 0.16 + 0.5 * aa, d1);
        ray = mix(ray, 0.35, smoothstep(0.2, 0.6, aa));
        let luma = dot(tile.rgb, vec3(0.3, 0.59, 0.11));
        let membrane = mix(mix(tile.rgb, vec3(luma), 0.3), vec3(1.0), 0.18);
        var fin_col = mix(membrane, tile.rgb * 0.72, ray);
        fin_col *= mix(0.62, 1.0, smoothstep(0.0, 0.4, r));
        pbr_input.material.base_color = vec4(fin_col, 1.0);
        pbr_input.material.metallic = 0.0;
        pbr_input.material.perceptual_roughness = 0.55;
        pbr_input.material.clearcoat = 0.0;
        // Light shines through the membrane.
        pbr_input.material.diffuse_transmission = 0.8;
        pbr_input.material.thickness = 0.001;
        pbr_input.clearcoat_N = N;
        // Fins have no scale texture: the sampler's body color is never used.
    } else if kind == 6 {
        // An eye: a black, glossy pupil in a gold ring (iris) inside a dark limbus, silver
        // outside it.
        let rho = in.uv.x;
        let phi = in.uv.y * TAU;
        let fibre = 0.5 + 0.5 * sin(phi * 40.0) * (1.0 - rho);
        let gold = mix(vec3(0.45, 0.26, 0.05), vec3(0.8, 0.58, 0.16), fibre);
        let silver = vec3(0.4, 0.38, 0.33);
        var col = mix(vec3(0.004), gold, smoothstep(0.3, 0.36, rho));
        col = mix(col, vec3(0.03, 0.025, 0.015), smoothstep(0.6, 0.64, rho));
        col = mix(col, silver, smoothstep(0.68, 0.76, rho));
        pbr_input.material.base_color = vec4(col, 1.0);
        pbr_input.material.metallic = 0.0;
        pbr_input.material.perceptual_roughness = 0.2;
        pbr_input.material.clearcoat = 1.0;
        pbr_input.material.clearcoat_perceptual_roughness = 0.04;
        pbr_input.clearcoat_N = N;
    } else {
        // A barbel: pale and fleshy.
        pbr_input.material.base_color = vec4(0.72, 0.58, 0.38, 1.0);
        pbr_input.material.metallic = 0.0;
        pbr_input.material.perceptual_roughness = 0.5;
        pbr_input.material.clearcoat = 0.2;
        pbr_input.clearcoat_N = N;
    }

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    // Light and the eye's view share the water above: the dimming here is the light's way
    // down; the pond shader adds the way back up.
    let down = under_light(skin.w - in.world_position.y);
    out.color = vec4(out.color.rgb * down, out.color.a);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
