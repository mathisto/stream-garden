// The dry garden's raked gravel (`src/gravel.rs`), with the light its grooves trade.
//
// Each rake groove is a shallow V with walls near 34 degrees. Under a low sun one wall is lit and
// the other is in shadow, and the shadowed wall looks straight at the lit one 5 cm away. White
// granite gravel returns a third of that light, so the shade in a groove is lit warm from the
// side as well as blue from the sky. The engine has no local bounce light (its sky map bounces only a distant gray ground), so this adds it: the wall
// facing this one is taken as this wall's mirror across the groove, lit by the sun at its own
// angle, and seen over the share of the sky it blocks (1 - cos of the slope; 0.17 at 34
// degrees, the view factor between the walls of a V that wide). Its radiosity, albedo times its
// irradiance, arrives over that share and is reflected diffusely.
//
// SEASONS: this is `gravel.wesl` with the Season control's marked block (`src/seasons.rs`): in
// winter snow fills the grooves, so the gravel goes white and the rake lines soften to shallow
// waves; the moss islands take the same cover (`snow.wesl`).
//
// RAIN: and with the rain lane's marked block (`rain_cover.wesl`): in rain the gravel darkens and
// every wet chip glints. Granite chips are dense, but a bed of them holds water between the
// grains and in their rough faces, so the bed darkens by about half, toward Lagarde's 0.2 for a
// porous surface ("Water drop 3b", 2013); the film on each chip's face makes it smooth, by a
// different amount chip to chip, so the bed sparkles in a low sun and shines toward a bright sky.
// The moss islands darken less and stay matte.
//
// BLOOD: and blood on the gravel (phase 8, the duel; `src/gravel.rs`, `Blood`), from a map over the
// bed at the field's 1 cm grid: red for how much is there, green for how dry, blue for how much is
// still liquid. Blood soaks between the chips, so a thin cover shows chip by chip; fresh blood is a
// dark red and glossy, and it browns and dulls as it dries.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::lights,
    pbr_bindings,
};
import package::shaders::snow::{Season, snow_cover, apply_snow};
import package::shaders::rain_cover::{rain_reach, rain_cover, cell_hash};

// SEASONS: the season.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> season: Season;
// BLOOD: x is 1 once the map holds blood.
@group(constants::MATERIAL_BIND_GROUP) @binding(119) var<uniform> blood_on: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(120) var blood_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(121) var blood_sampler: sampler;

const PI: f32 = 3.14159265;

// The moss islands are drawn into the gravel's color texture, which holds only their tone. Here
// they take the look of sugigoke, the hair-cap moss of Kyoto's temple gardens: a close pile of
// star-tipped shoots 3 to 5 mm apart, their tips fresher and yellower than the shade between
// them, packed into low cushions a few centimeters across that rise and fall by about 5 mm, and
// a rounded edge where the cushion falls away to the gravel. The moss is found by its color: on
// the texture, (G - R) / (G + R) in linear light is near -0.04 for the gravel and 0.18 to 0.27
// for the moss.
const SHOOT: f32 = 0.004;

// An integer hash of a lattice point (PCG-style mixing): a sin-based hash loses its precision at
// world coordinates hundreds of cells out and leaves blocks.
fn hash2(p: vec2<f32>) -> f32 {
    let q = bitcast<vec2<u32>>(vec2<i32>(floor(p)));
    var h = q.x * 1664525u + q.y * 1013904223u + 374761393u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    h = h ^ (h >> 16u);
    return f32(h) / 4294967295.0;
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash2(i), hash2(i + vec2(1.0, 0.0)), u.x),
        mix(hash2(i + vec2(0.0, 1.0)), hash2(i + vec2(1.0, 1.0)), u.x),
        u.y
    );
}

// The cushions' height, in meters: hummocks some 20 cm across, and the lumps on them.
fn cushion(p: vec2<f32>) -> f32 {
    return 0.012 * vnoise(p / 0.17 + 11.0)
        + 0.005 * (0.6 * vnoise(p / 0.06) + 0.3 * vnoise(p / 0.022 + 7.0) + 0.1 * vnoise(p / 0.009 + 3.0));
}

fn moss_of(c: vec3<f32>) -> f32 {
    return smoothstep(0.02, 0.15, (c.g - c.r) / (c.g + c.r + 1e-4));
}

// The moss mask blurred over about 4 cm (mip 4 of a 2.5 mm texture): the cushion's rounded side.
fn moss_blur(uv: vec2<f32>) -> f32 {
    return moss_of(textureSampleLevel(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, uv, 4.0).rgb);
}

// Distance from the nearest shoot's tip, in shoot spacings, and that shoot's own random value.
fn shoots(p: vec2<f32>) -> vec2<f32> {
    let q = p / SHOOT;
    let c = floor(q);
    var best = 9.0;
    var id = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let cell = c + vec2(f32(x), f32(y));
            let at = cell + 0.2 + 0.6 * vec2(hash2(cell), hash2(cell + vec2(17.0, 31.0)));
            let d = distance(q, at);
            if d < best {
                best = d;
                id = hash2(cell + vec2(41.0, 7.0));
            }
        }
    }
    return vec2(best, id);
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    let tex = pbr_input.material.base_color.rgb;
    let moss = moss_of(tex);
    if moss > 0.0 {
        let p = in.world_position.xz;
        // Shoots fade to their mean once they are under about two pixels.
        let fine = 1.0 - smoothstep(0.25, 0.6, length(fwidth(p)) / SHOOT);
        let s = shoots(p);
        let tip = (1.0 - smoothstep(0.0, 0.55, s.x)) * (0.75 + 0.5 * s.y);
        let h = cushion(p);
        // Fresh tips, deep shade between them; the crowns of the cushions a little fresher.
        let crown = clamp(h / 0.017, 0.0, 1.0);
        let pile = mix(0.8, mix(0.4, 1.45, tip), fine) * (0.8 + 0.4 * crown);
        let tint = mix(vec3(1.0), vec3(1.12, 1.06, 0.75), tip * fine * 0.6);
        // The edge, where the mask fades, is the cushion's rounded side.
        let edge = 0.6 + 0.4 * smoothstep(0.35, 1.0, moss);
        pbr_input.material.base_color = vec4(mix(tex, tex * pile * tint * edge, moss), 1.0);
        // The cushions' slopes, from the height's gradient.
        let e = 0.002;
        var g = vec2(cushion(p + vec2(e, 0.0)) - h, cushion(p + vec2(0.0, e)) - h) / e;
        // The rounded edge: the blurred mask as a rise of 2 cm, its slope taken 2 cm either side.
        // The texture spans the bed once, u along +x over GARDEN_U (5 m) and v along -z over
        // GARDEN_V (2.6 m) (`scenery::garden_xz`).
        let du = 8.0 / vec2<f32>(textureDimensions(pbr_bindings::base_color_texture));
        let uv = in.uv;
        let dm = vec2(moss_blur(uv + vec2(du.x, 0.0)) - moss_blur(uv - vec2(du.x, 0.0)),
                      moss_blur(uv + vec2(0.0, du.y)) - moss_blur(uv - vec2(0.0, du.y)));
        g += 0.02 * vec2(dm.x / (2.0 * du.x * 5.0), -dm.y / (2.0 * du.y * 2.6));
        let n = normalize(pbr_input.N - vec3(g.x, 0.0, g.y) * 1.5 * moss);
        pbr_input.N = n;
        pbr_input.material.perceptual_roughness = mix(pbr_input.material.perceptual_roughness, 0.95, moss);
    }

    // BLOOD: on the gravel, between the chips first.
    if blood_on.x > 0.0 {
        let b = textureSample(blood_map, blood_sampler, in.uv);
        if b.r > 0.002 {
            let p = in.world_position.xz;
            let fine = 1.0 - smoothstep(0.3, 0.8, length(fwidth(p)) / 0.008);
            let chip = mix(0.5, hash2(p / 0.008), fine);
            let cover = clamp(b.r * (0.7 + 0.6 * chip), 0.0, 1.0);
            let fresh = vec3(0.16, 0.006, 0.004);
            let dried = vec3(0.07, 0.022, 0.015);
            let col = mix(fresh, dried, b.g);
            pbr_input.material.base_color = vec4(mix(pbr_input.material.base_color.rgb, col, cover), 1.0);
            pbr_input.material.perceptual_roughness =
                mix(pbr_input.material.perceptual_roughness, 0.22, cover * b.b);
        }
    }

    // RAIN: wet gravel, where the rain reaches.
    var rain = rain_cover.state.x;
    if rain > 0.0 {
        rain *= rain_reach(in.world_position.xyz);
    }
    if rain > 0.0 {
        let p = in.world_position.xz;
        let dark = mix(0.5, 0.65, moss);
        pbr_input.material.base_color = vec4(pbr_input.material.base_color.rgb * mix(1.0, dark, rain), 1.0);
        // Chips about 1.2 cm across, each its own film; past a few pixels a chip, their mean.
        let fine = 1.0 - smoothstep(0.3, 0.8, length(fwidth(p)) / 0.012);
        let chip = mix(0.5, cell_hash(floor(p / 0.012)).x, fine);
        let wet_rough = mix(mix(0.18, 0.5, chip), 0.6, moss);
        pbr_input.material.perceptual_roughness =
            mix(pbr_input.material.perceptual_roughness, wet_rough, rain);
    }

    // SEASONS: snow over the raked gravel. It settles into the grooves first, so the cover is
    // taken on the level, not the groove's wall, and the shading normal goes most of the way back
    // to the level: the rake lines show only as soft waves under it.
    if season.look.x > 0.0 {
        let c = snow_cover(in.world_position.xyz, vec3(0.0, 1.0, 0.0), season);
        // `apply_snow` takes the shading normal back to the geometry's, which here is the
        // groove's wall, so the geometry's normal is leveled first.
        let level = normalize(mix(pbr_input.world_normal, vec3(0.0, 1.0, 0.0), 0.8 * c));
        pbr_input.world_normal = level;
        pbr_input.N = level;
        apply_snow(&pbr_input, c);
    }

    if lights.n_directional_lights > 0u {
        let sun = lights.directional_lights[0];
        let n = normalize(pbr_input.world_normal);
        let facing = normalize(vec3(-n.x, n.y, -n.z));
        let lit = sun.color.rgb * max(dot(facing, sun.direction_to_light), 0.0);
        let share = clamp(1.0 - n.y, 0.0, 0.5);
        let albedo = pbr_input.material.base_color.rgb;
        let bounce = albedo / PI * share * albedo * lit;
        // Emissive takes the view's exposure when its alpha is 1, as the lights do.
        pbr_input.material.emissive = vec4(pbr_input.material.emissive.rgb + bounce, 1.0);
    }

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
