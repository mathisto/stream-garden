// The sky's clouds (`src/clouds.rs`): fair-weather cumulus marched as a volume, and a thin high
// veil of cirrostratus and cirrus above them as one 2D layer. The dome is only where the shader
// runs: each of its pixels gives a line of sight from the camera, and we follow that line out
// over the curved Earth to the cloud layers, kilometers away.
//
// Shape (Schneider, "The real-time volumetric cloudscapes of Horizon Zero Dawn", SIGGRAPH 2015):
// a weather map says where cloud stands (r) and how tall (g); a height profile gives cumulus their
// flat bases and rounded tops; a 3D Perlin-Worley texture carves the body into billows and a finer
// Worley texture erodes the rims, wispy low down and billowed higher up.
// Light (Hillaire, "Physically based sky, atmosphere and cloud rendering in Frostbite", 2016):
// every directional light that reaches the clouds (the sun, and the moon at night) lights them.
// At each step a short march toward each light measures the cloud its light crossed; scattering
// follows a two-lobed Henyey-Greenstein phase summed over a few octaves of ever weaker extinction
// and phase (Wrenninge's approximation of multiple scattering), and Schneider's powder term darkens
// the rims that face the light when we look away from it. Each step's light is integrated
// exactly over the step. A light's color is the garden's light as the atmosphere's transmittance
// colors it at the cloud's height, so the clouds redden at dusk and the high veil keeps the sun
// longest. Aerosols and air along the line of sight fade the far clouds into the sky.
//
// The high layer is ice: its phase function has a forward diffraction peak (the bright aureole
// round the sun or moon seen through cirrostratus, wider in red, so its rim is reddish), the 22
// degree halo of refraction through hexagonal prisms (no light inside its radius, red on its sharp
// inner edge, white fading outward), and a broad remainder.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, lights, globals},
};
@if(ATMOSPHERE) import bevy_pbr::render::{
    mesh_view_bindings::atmosphere,
    pbr_lighting::sample_transmittance_lut,
};

// x: share of the sky the cumulus cover, y: vertical optical depth of the haze's aerosols,
// z, w: how far the wind has carried the cumulus (m)
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> sky: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var weather_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var weather_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var shape_tex: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var shape_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var detail_tex: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var detail_sampler: sampler;
// x: optical depth of the cirrus fibers at their thickest, y: of the veil at its thickest,
// z, w: how far the wind aloft has carried the high layer (m)
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var<uniform> high: vec4<f32>;
// Cirrus fibers (r) and the cirrostratus veil (g), tileable.
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var cirrus_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var cirrus_sampler: sampler;
// x: how far into the night (the Night slider), y: how far the rain has drawn the sky over,
// z, w: unused.
@group(constants::MATERIAL_BIND_GROUP) @binding(110) var<uniform> look: vec4<f32>;

const PI: f32 = 3.14159265;
const EARTH: f32 = 6360000.0;
// The cumulus slab (m above the garden), as in `clouds.rs`.
const BASE: f32 = 1500.0;
const TOP: f32 = 2400.0;
// The high layer: cirrostratus and cirrus near 7.5 km, the bottom of the high band in temperate
// latitudes (WMO Cloud Atlas: 5 to 13 km).
const HIGH: f32 = 7500.0;
// Meters across one tile of each texture, as in `clouds.rs`. The weather map's 16 cells make
// cumulus about 1.3 km apart; the shape volume's billows are some 190 to 375 m, the detail's 15
// to 55 m. The high layer's tile is sampled twice, at two scales and angles, so its repeats do
// not line up.
const WEATHER_TILE: f32 = 20000.0;
const SHAPE_TILE: f32 = 1500.0;
const DETAIL_TILE: f32 = 220.0;
const CIRRUS_TILE: f32 = 16000.0;
// Extinction (per m) at density 1. Cumulus measure 0.02 to 0.1 per m.
const SIGMA: f32 = 0.06;
// Light a thick cloud sends back beyond the four octaves summed in `scattering`: a deep cumulus
// reflects some 80% of the sunlight, as bright as white paper, where the finite sum alone left it
// a sixth as bright and gray.
const SUN_GAIN: f32 = 2.5;
// Schneider's powder term, 1 - exp(-2 d) on the optical depth d toward the light. The depth is
// counted here in units of POWDER_DEPTH optical depths, so the darkened rim is some 100 m deep on
// a cumulus, wide enough to read at a few kilometers, and POWDER is how far it darkens a rim that
// faces the light when we look straight away from the light (it fades to nothing looking toward
// the light, where the rim shines with the silver lining instead).
const POWDER_DEPTH: f32 = 6.0;
const POWDER: f32 = 0.6;
// Steps along the line of sight, more near the horizon where the path through the slab is long,
// and the longest stretch marched (m), where the cumulus have thinned to nothing.
const STEPS_UP: f32 = 40.0;
const STEPS_LOW: f32 = 128.0;
const MAX_MARCH: f32 = 12000.0;
// The cumulus thin out between these distances along the line of sight (m), so the far rows
// soften into a low band over the hills instead of standing in ranks of the same few shapes.
const THIN_NEAR: f32 = 5000.0;
const THIN_FAR: f32 = 12000.0;
// Past this distance along the line of sight (m) the erosion's billows grow in proportion to it.
const DETAIL_NEAR: f32 = 3000.0;
// How far the second look into the shape volume moves each cloud's edge.
const VARY: f32 = 0.35;
// The Perlin-Worley channel's mean, measured from the baked volume.
const SHAPE_MEAN: f32 = 0.27;
// Scale heights (m) of the aerosols (as `main.rs` sets the atmosphere's) and of the air, and the
// air's vertical optical depth at 550 nm.
const AEROSOL_SCALE: f32 = 1200.0;
const AIR_SCALE: f32 = 8000.0;
const AIR_DEPTH: f32 = 0.097;
// The share of their light the cumulus take at full night (see `low_c` below).
const NIGHT_LIGHT: f32 = 0.35;
// How much of the sky's light still reaches the cumulus under a full rain cover.
const RAIN_GLOOM: f32 = 0.45;
// The haze under an overcast glows with the light the deck lets through; toward the horizon,
// where there is most of it, the sky goes paler than the bases overhead.
const RAIN_HAZE: f32 = 1.3;
// At most this many lights light the clouds: the sun and the moon.
const MAX_LIGHTS: u32 = 2u;

fn remap(v: f32, lo: f32, hi: f32, to_lo: f32, to_hi: f32) -> f32 {
    return to_lo + (v - lo) / max(hi - lo, 1e-4) * (to_hi - to_lo);
}

// Cloud density at p (m; x and z across the sky, carried by the wind, y the height above the
// ground). `detail` is the size of the erosion's billows against the detail texture's own (1 near
// the camera, larger far off), or 0 for none: the march toward the light does without it. Far
// off the texture's 15 to 55 m billows fall under a pixel and its 220 m repeat beat with the
// pixels into a regular grid of dots, so there the billows grow with distance instead, which
// keeps the far clouds' tops cauliflowered rather than smooth.
fn density(p: vec3<f32>, detail: f32) -> f32 {
    let h = (p.y - BASE) / (TOP - BASE);
    if h <= 0.0 || h >= 1.0 {
        return 0.0;
    }
    let w = textureSampleLevel(weather_tex, weather_sampler, p.xz / WEATHER_TILE, 0.0);
    // The share covered moves the threshold on the weather map.
    let cover = smoothstep(1.0 - sky.x * 1.35, 1.0 - sky.x * 1.35 + 0.25, w.r);
    if cover <= 0.0 {
        return 0.0;
    }
    // A second, larger look into the shape volume, 2.37 times the size and turned 37 degrees, so
    // its repeat never lines up with the first: it raises or lowers each cloud's top and pushes
    // its edge in or out with height. No two clouds come out alike, and their sides bulge and
    // lean where one look alone stood them up as walls of the weather map's cells.
    let q = vec3(0.7986 * p.x + 0.6018 * p.z, p.y, -0.6018 * p.x + 0.7986 * p.z) / (SHAPE_TILE * 2.37);
    let v = textureSampleLevel(shape_tex, shape_sampler, q, 0.0);
    // Flat base, rounded top, each cloud as tall as the map and the second look say.
    let top = min(mix(0.4, 1.0, w.g) * mix(0.7, 1.25, v.g), 1.0);
    let profile = smoothstep(0.0, 0.03, h) * (1.0 - smoothstep(top * 0.45, top, h));
    if profile <= 0.0 {
        return 0.0;
    }
    let s = textureSampleLevel(shape_tex, shape_sampler, p / SHAPE_TILE, 0.0);
    let low = s.g * 0.625 + s.b * 0.25 + s.a * 0.125;
    var d = remap(s.r, low - 1.0, 1.0, 0.0, 1.0) * profile;
    // Coverage carves from the edges in: thin cover leaves only the cores. Low in the cloud the
    // carving is weaker, so a cumulus sits on a broad, flat base; higher up it is stronger, so the
    // cloud narrows into domes instead of rising in walls.
    let rise = smoothstep(0.05, top, h);
    let carve = (1.0 - cover) * mix(0.6, 1.0, smoothstep(0.0, 0.25, h)) + 0.5 * rise * rise
        + (v.r - SHAPE_MEAN) * VARY * smoothstep(0.0, 0.3, h);
    d = clamp(remap(d, carve, 1.0, 0.0, 1.0), 0.0, 1.0) * cover;
    if detail <= 0.0 || d <= 0.0 {
        return d;
    }
    let e = textureSampleLevel(detail_tex, detail_sampler, p / (DETAIL_TILE * detail), 0.0);
    let fine = e.r * 0.625 + e.g * 0.25 + e.b * 0.125;
    // Wisps at the base, billows above it, eating deeper toward the top.
    let erode = mix(fine, 1.0 - fine, clamp(h * 6.0, 0.0, 1.0)) * mix(0.4, 0.6, h);
    return clamp(remap(d, erode, 1.0, 0.0, 1.0), 0.0, 1.0);
}

fn hg(cos_t: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (4.0 * PI * pow(1.0 + g2 - 2.0 * g * cos_t, 1.5));
}

// The optical depth of cloud between p and a light, sampled at growing steps: six while the
// line of sight is still clear, three, twice as long, once the cloud in front has hidden half of
// what lies behind it (Schneider's cheap light samples, which halved his cost).
fn depth_to_light(p: vec3<f32>, l: vec3<f32>, cheap: bool) -> f32 {
    var od = 0.0;
    var t = 0.0;
    var step = 40.0;
    var grow = 1.8;
    var n = 6;
    if cheap {
        step = 90.0;
        grow = 3.2;
        n = 3;
    }
    for (var i = 0; i < n; i++) {
        t += step * 0.5;
        od += density(p + l * t, 0.0) * step;
        t += step * 0.5;
        step *= grow;
    }
    return od * SIGMA;
}

// Light scattered toward the eye at a point with optical depth `od` toward a light: four octaves
// of Wrenninge's multiple scattering, each with half the light, half the extinction and a phase
// half as eccentric as the last (the usual choice), then Schneider's powder term. Gentler steps
// (60% of the light, a third of the extinction) lit the deep cores nearly as well as the rims, so
// a dusk cumulus came out one flat salmon from top to base.
fn scattering(od: f32, cos_t: f32) -> f32 {
    var a = 1.0;
    var b = 1.0;
    var c = 1.0;
    var sum = 0.0;
    for (var k = 0; k < 4; k++) {
        let phase = mix(hg(cos_t, -0.2 * c), hg(cos_t, 0.7 * c), 0.55);
        sum += a * exp(-od * b) * phase;
        a *= 0.5;
        b *= 0.5;
        c *= 0.5;
    }
    let powder = 1.0 - exp(-2.0 * od / POWDER_DEPTH);
    let away = 0.5 - 0.5 * cos_t;
    return sum * SUN_GAIN * mix(1.0, powder, POWDER * away);
}

// The ice crystals' phase function (per steradian, per color): a forward diffraction peak, the
// 22 degree halo and a broad remainder (`HALO`, `AUREOLE` say how the light divides).
const AUREOLE: f32 = 0.01;
const HALO: f32 = 0.012;
// Width (radians, at 550 nm) of the aureole, diffraction by crystals some 35 microns across:
// it spans a couple of the moon's diameters, faint enough that the disc's own seas show.
const AUREOLE_WIDTH: f32 = 0.016;
// The halo's fade outward from its inner edge (radians).
const HALO_FADE: f32 = 0.06;
fn ice_phase(cos_t: f32) -> vec3<f32> {
    let th = acos(clamp(cos_t, -1.0, 1.0));
    // Diffraction spreads in proportion to wavelength (650, 550, 450 nm); a spread of crystal
    // sizes blurs most of that, leaving only a warm rim.
    let w = AUREOLE_WIDTH * vec3(1.08, 1.0, 0.92);
    let aureole = exp(-th * th / (2.0 * w * w)) / (2.0 * PI * w * w);
    // Minimum deviation through 60 degree ice prisms: 21.54 degrees in red, 21.84 in green,
    // 22.37 in blue.
    let edge = vec3(0.37594, 0.38118, 0.39043);
    let past = vec3(th) - edge;
    let ring = smoothstep(vec3(-0.004), vec3(0.003), past) * exp(-max(past, vec3(0.0)) / HALO_FADE)
        / (2.0 * PI * sin(0.3812) * HALO_FADE);
    let rest = hg(cos_t, 0.3);
    return AUREOLE * aureole + HALO * ring + (1.0 - AUREOLE - HALO) * rest;
}

// A different number for each pixel (the PCG hash, Jarzynski and Olano 2020): the march starts
// a fraction of a step in, so the steps' banding becomes a fine, patternless grain. (Interleaved
// gradient noise is made for a temporal filter to average.) Under TAA (`aa.rs`) each frame adds
// the golden ratio's fraction to every pixel's offset, so the offsets walk evenly through the
// step and TAA averages the grain away; under SMAA the offset holds still, as grain that moved
// would shimmer.
fn pixel_noise(p: vec2<f32>) -> f32 {
    var h = u32(p.x) * 747796405u + u32(p.y) * 2891336453u + 1u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    h = (h >> 22u) ^ h;
    return f32(h) / 4294967296.0;
}

// Distance along a line of sight rising at `mu` (the sine of its elevation) from a camera at
// height `h0` to the shell `h` above the curved ground, in a form that keeps its precision.
fn to_shell(h0: f32, mu: f32, h: f32) -> f32 {
    let r0 = EARTH + h0;
    let b = r0 * mu;
    let c = (h - h0) * (2.0 * EARTH + h + h0);
    return c / (b + sqrt(b * b + c));
}

// Air mass toward elevation `mu` (Kasten and Young, 1989), so the low sky's haze stays finite.
fn air_mass(mu: f32) -> f32 {
    let e = degrees(asin(clamp(mu, 0.0, 1.0)));
    return 1.0 / (mu + 0.50572 * pow(e + 6.07995, -1.6364));
}

// The share of light from height `h`, `mu` up, that crosses the haze and the air to us.
fn haze(h: f32, mu: f32) -> f32 {
    let od = sky.y * (1.0 - exp(-h / AEROSOL_SCALE)) + AIR_DEPTH * (1.0 - exp(-h / AIR_SCALE));
    return exp(-od * air_mass(mu));
}

// A light's color at height `h` above the camera, through the atmosphere's transmittance, and
// nothing once the light has set below that height's horizon: the cloud is then in the Earth's
// shadow. (The transmittance table stops at the horizon, so without this a sun 5 degrees under
// it lit the clouds a dull red through the ground at dawn.) The edge is as soft as the sun's
// disc, half a degree.
fn light_at(color: vec3<f32>, l: vec3<f32>, cam: vec3<f32>, h: f32) -> vec3<f32> {
    var c = color;
    @if(ATMOSPHERE) {
        let p_as = (atmosphere.world_to_atmosphere * vec4(cam + vec3(0.0, h, 0.0), 1.0)).xyz;
        let r = max(length(p_as), atmosphere.inner_radius + 1.0);
        let mu = dot(l, normalize(p_as));
        let ratio = atmosphere.inner_radius / r;
        let horizon = -sqrt(max(1.0 - ratio * ratio, 0.0));
        c *= sample_transmittance_lut(r, mu) * smoothstep(horizon - 0.0046, horizon + 0.0046, mu);
    }
    return c;
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let cam = view.world_position.xyz;
    let rd = normalize(in.world_position.xyz - cam);
    let mu = rd.y;
    if mu <= 0.0 {
        discard;
    }
    let haze_low = haze(BASE, mu);
    let haze_high = haze(HIGH, mu);
    // Toward the horizon the haze hides everything, unless an overcast covers it.
    if haze_high < 0.003 && look.y <= 0.0 {
        discard;
    }

    // The lights that reach the clouds, brightest first among them none under a hundredth of the
    // brightest: by day the moon adds nothing a march would show.
    var dir: array<vec3<f32>, 2>;
    var low_c: array<vec3<f32>, 2>;
    var high_c: array<vec3<f32>, 2>;
    var n = 0u;
    var brightest = 0.0;
    let count = min(lights.n_directional_lights, 4u);
    for (var i = 0u; i < count; i++) {
        let light = lights.directional_lights[i];
        let c = light_at(light.color.rgb * view.exposure, light.direction_to_light, cam, HIGH);
        brightest = max(brightest, max(c.r, max(c.g, c.b)));
    }
    for (var i = 0u; i < count && n < MAX_LIGHTS; i++) {
        let light = lights.directional_lights[i];
        let l = light.direction_to_light;
        let color = light.color.rgb * view.exposure;
        let hi = light_at(color, l, cam, HIGH);
        let m = max(hi.r, max(hi.g, hi.b));
        if m > 1e-5 && m >= 0.01 * brightest {
            dir[n] = l;
            high_c[n] = hi;
            // By night the cumulus take a share of the moon's light: the garden is lit day for
            // night (`moon.rs`), several times the real moon, and cumulus lit as brightly glared
            // as gray blobs against the night sky. The eye sees moonlit cumulus dim and soft.
            low_c[n] = light_at(color, l, cam, 0.5 * (BASE + TOP)) * mix(1.0, NIGHT_LIGHT, look.x);
            n++;
        }
    }

    // The sky's light, as the garden's lighting gives it to a white surface that faces the
    // horizon away from every light (so they add nothing): half sky, half ground.
    var away = vec2(1e-4, 0.0);
    for (var j = 0u; j < n; j++) {
        away -= normalize(dir[j].xz + vec2(1e-5, 0.0));
    }
    if n == 2u && length(away) < 0.05 {
        // Lights on opposite bearings, as the full moon rises when the sun sets: face across.
        away = vec2(-dir[0].z, dir[0].x);
    }
    pbr_input.material.base_color = vec4(1.0);
    pbr_input.N = normalize(vec3(away.x, 0.0, away.y));
    let ambient = apply_pbr_lighting(pbr_input).rgb;

    // The cumulus. The sky's light on them: under a rain-laden sky the deck above has taken most
    // of it and scattered what is left many times, so it comes through dim and gray.
    let gray = vec3(dot(ambient, vec3(0.2126, 0.7152, 0.0722)));
    let cloud_sky = mix(ambient, gray, 0.8 * look.y) * mix(1.0, RAIN_GLOOM, look.y);
    var light_in = vec3(0.0);
    var trans = 1.0;
    if haze_low > 0.004 || look.y > 0.0 {
        let t0 = to_shell(cam.y, mu, BASE);
        let t_top = to_shell(cam.y, mu, TOP);
        let t1 = min(t_top, t0 + MAX_MARCH);
        let steps = i32(mix(STEPS_LOW, STEPS_UP, smoothstep(0.15, 0.6, mu)));
        let dt = (t1 - t0) / f32(steps);
        let flat_rd = rd.xz;
        let drop = (1.0 - mu * mu) / (2.0 * EARTH);
        var jitter = pixel_noise(in.position.xy);
        @if(TEMPORAL_JITTER) {
            jitter = fract(jitter + 0.618034 * f32(globals.frame_count % 256u));
        }
        var t = t0 + dt * jitter;
        for (var i = 0; i < steps; i++) {
            // Height above the curved ground, and the point carried back by the wind.
            let xz = cam.xz + flat_rd * t - sky.zw;
            let p = vec3(xz.x, cam.y + t * mu + t * t * drop, xz.y);
            // The far cumulus thin out in fair weather; an overcast runs on to the horizon.
            let thin = smoothstep(THIN_NEAR, THIN_FAR, t) * (1.0 - look.y);
            let d = density(p, max(t / DETAIL_NEAR, 1.0)) * (1.0 - thin);
            if d > 0.003 {
                let h = clamp((p.y - BASE) / (TOP - BASE), 0.0, 1.0);
                // Sky light is stronger on the tops than in the shaded bases.
                var s = cloud_sky * mix(0.45, 1.1, h);
                for (var j = 0u; j < n; j++) {
                    let od = depth_to_light(p, dir[j], trans < 0.5);
                    s += low_c[j] * scattering(od, dot(rd, dir[j]));
                }
                let step_trans = exp(-SIGMA * d * dt);
                light_in += trans * s * (1.0 - step_trans);
                trans *= step_trans;
                if trans < 0.02 {
                    break;
                }
            }
            t += dt;
        }
        // Past the march's end the overcast goes on: a ray still inside the slab there meets a
        // deck as gray as the bases.
        if t_top > t1 && look.y > 0.0 {
            let deck = look.y * look.y;
            light_in += trans * deck * cloud_sky * 0.6;
            trans *= 1.0 - deck;
        }
    }
    // The haze between the garden and the cumulus lets the sky behind them show through. Under an
    // overcast there is no clear sky behind, and the haze glows with the deck's own gray.
    let veil = mix(haze_low, 1.0, look.y);
    let cumulus_alpha = (1.0 - trans) * veil;
    let cumulus = light_in * haze_low + (1.0 - trans) * (veil - haze_low) * cloud_sky * RAIN_HAZE;

    // The high layer behind them, seen through what the cumulus let pass.
    var high_light = vec3(0.0);
    var high_alpha = 0.0;
    if trans > 0.02 {
        let th = to_shell(cam.y, mu, HIGH);
        let xz = cam.xz + rd.xz * th - high.zw;
        let a = textureSampleLevel(cirrus_tex, cirrus_sampler, xz / CIRRUS_TILE, 0.0);
        // The second look: 2.3 times as large, turned 37 degrees.
        let q = mat2x2(0.7986, 0.6018, -0.6018, 0.7986) * xz / (CIRRUS_TILE * 2.3);
        let b = textureSampleLevel(cirrus_tex, cirrus_sampler, q, 0.0);
        let fibers = a.r * mix(0.55, 1.0, b.g);
        let veil = a.g * b.g;
        // The line of sight crosses the thin layer at the slant it has up there.
        let mu_high = (EARTH + cam.y) * mu / (EARTH + HIGH) + th / (EARTH + HIGH);
        let od = (high.x * fibers + high.y * veil) / max(mu_high, 0.03);
        high_alpha = 1.0 - exp(-od);
        // Thin ice scatters each light once; the sky's light adds a little.
        var s = ambient * 0.5;
        for (var j = 0u; j < n; j++) {
            s += high_c[j] * ice_phase(dot(rd, dir[j]));
        }
        high_light = s * high_alpha * haze_high;
        high_alpha *= haze_high;
    }

    if cumulus_alpha + high_alpha < 1e-4 {
        discard;
    }
    var out: FragmentOutput;
    out.color = vec4(
        cumulus + (1.0 - cumulus_alpha) * high_light,
        1.0 - (1.0 - cumulus_alpha) * (1.0 - high_alpha),
    );
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
