// Shallow-water solver on the GPU: the same scheme as src/sim.rs, one entry point per pass.
// This copy (2026-12-17, the blood river) adds the blood fraction: one more state channel, three
// passes after `height`, a blood source buffer and a blood texture for the water's shader.
// This copy (2026-12-17, phase 3: wading) adds the walker's legs as moving obstacles: faces
// inside a leg take its velocity in `velocity`, and the water rushing past a leg makes foam in
// `foam` (`Leg` and `hold_legs` in sim.rs).
//
// The CPU solver is the reference: each pass here mirrors the function of the same name there,
// and `stream-garden --gpu-check` runs both from one state and compares them.
//
// Buffers, all f32:
//   bed:     bed with rocks (nx*nz) | bare ground (nx*nz)
//   state:   h (nx*nz) | u ((nx+1)*nz) | w (nx*(nz+1)) | foam (nx*nz) | meta (4) | blood (nx*nz)
//   scratch: su ((nx+1)*nz) | sw (nx*(nz+1)) | sf (nx*nz) | fx ((nx+1)*nz) | fz (nx*(nz+1)) | scale (nx*nz)
//            | blood: lx ((nx+1)*nz) | lz (nx*(nz+1)) | ax ((nx+1)*nz) | az (nx*(nz+1)) | cell (5*nx*nz)
// Passes that would read and write the same field write to scratch instead; the host copies
// scratch back between passes. u|w|foam and su|sw|sf have the same layout, so one copy moves
// all three.

struct Params {
    // x: nx, y: nz
    grid: vec4<u32>,
    // x: dx, y: dt, z: inflow level, w: inflow speed
    a: vec4<f32>,
    // x: foam decay per step, y: froude start, z: froude gain, w: converge start
    b: vec4<f32>,
    // x: converge gain, y: Manning roughness, z: 1 if the side edges let water out,
    // w: blood fraction of the inflow
    c: vec4<f32>,
    // Two legs: [2k] x, z, radius, on (0 to 1); [2k + 1] vx, vz.
    legs: array<vec4<f32>, 4>,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> bed: array<f32>;
@group(0) @binding(2) var<storage, read_write> st: array<f32>;
@group(0) @binding(3) var<storage, read_write> sc: array<f32>;
@group(0) @binding(4) var surface_out: texture_storage_2d<r32float, write>;
@group(0) @binding(5) var flow_out: texture_storage_2d<rgba16float, write>;
// Water added per cell by springs, as a depth rate (m/s).
@group(0) @binding(6) var<storage, read> source: array<f32>;
// Blood fraction per cell for the renderer, scaled by BLOOD_SCALE (r; gba unused).
@group(0) @binding(7) var blood_out: texture_storage_2d<rgba16float, write>;
// Whole blood added per cell, as a depth rate (m/s); wet cells only.
@group(0) @binding(8) var<storage, read> blood_source: array<f32>;

const GRAVITY: f32 = 9.81;
const DRY: f32 = 1e-3;
const MAX_CFL: f32 = 0.5;
// Turbulent mixing across the stream, in depth times shear velocity (BLOOD_MIXING in sim.rs).
const BLOOD_MIXING: f32 = 0.6;
// The blood texture holds the fraction times this (parts per thousand), well inside half
// floats' normal range.
const BLOOD_SCALE: f32 = 1000.0;
// Foam a leg whips up per m/s of water past it, per second (LEG_FOAM in sim.rs).
const LEG_FOAM: f32 = 0.5;

// How much (x, z) (meters) lies inside leg `k`, softened over `soft` meters (`Leg::weight`).
fn leg_weight(k: u32, x: f32, z: f32, soft: f32) -> f32 {
    let l = p.legs[2u * k];
    if l.w <= 0.0 {
        return 0.0;
    }
    let d = length(vec2(x - l.x, z - l.y));
    return l.w * clamp((l.z + 0.5 * soft - d) / soft, 0.0, 1.0);
}

fn leg_velocity(k: u32) -> vec2<f32> {
    return p.legs[2u * k + 1u].xy;
}

fn nx() -> u32 { return p.grid.x; }
fn nz() -> u32 { return p.grid.y; }
fn ncell() -> u32 { return p.grid.x * p.grid.y; }
fn nu() -> u32 { return (p.grid.x + 1u) * p.grid.y; }
fn nw() -> u32 { return p.grid.x * (p.grid.y + 1u); }

fn o_u() -> u32 { return ncell(); }
fn o_w() -> u32 { return ncell() + nu(); }
fn o_f() -> u32 { return ncell() + nu() + nw(); }
fn o_meta() -> u32 { return 2u * ncell() + nu() + nw(); }
fn o_c() -> u32 { return o_meta() + 4u; }

fn s_u() -> u32 { return 0u; }
fn s_w() -> u32 { return nu(); }
fn s_f() -> u32 { return nu() + nw(); }
fn s_fx() -> u32 { return nu() + nw() + ncell(); }
fn s_fz() -> u32 { return 2u * nu() + nw() + ncell(); }
fn s_scale() -> u32 { return 2u * nu() + 2u * nw() + ncell(); }
fn s_lx() -> u32 { return 2u * nu() + 2u * nw() + 2u * ncell(); }
fn s_lz() -> u32 { return 3u * nu() + 2u * nw() + 2u * ncell(); }
fn s_ax() -> u32 { return 3u * nu() + 3u * nw() + 2u * ncell(); }
fn s_az() -> u32 { return 4u * nu() + 3u * nw() + 2u * ncell(); }
fn s_cell() -> u32 { return 4u * nu() + 4u * nw() + 2u * ncell(); }

fn H(c: u32) -> f32 { return st[c]; }
fn U(f: u32) -> f32 { return st[o_u() + f]; }
fn W(f: u32) -> f32 { return st[o_w() + f]; }
fn FOAM(c: u32) -> f32 { return st[o_f() + c]; }
fn C(c: u32) -> f32 { return st[o_c() + c]; }

// Bilinear sample of a w*h region of `st` starting at `base`, clamped to the edges.
fn bilinear(base: u32, w: u32, h: u32, x_in: f32, z_in: f32) -> f32 {
    let x = clamp(x_in, 0.0, f32(w - 1u));
    let z = clamp(z_in, 0.0, f32(h - 1u));
    let x0 = u32(x);
    let z0 = u32(z);
    let x1 = min(x0 + 1u, w - 1u);
    let z1 = min(z0 + 1u, h - 1u);
    let fx = x - f32(x0);
    let fz = z - f32(z0);
    let a = st[base + z0 * w + x0] * (1.0 - fx) + st[base + z0 * w + x1] * fx;
    let b = st[base + z1 * w + x0] * (1.0 - fx) + st[base + z1 * w + x1] * fx;
    return a * (1.0 - fz) + b * fz;
}

fn sample_u(x: f32, z: f32) -> f32 { return bilinear(o_u(), nx() + 1u, nz(), x, z - 0.5); }
fn sample_w(x: f32, z: f32) -> f32 { return bilinear(o_w(), nx(), nz() + 1u, x - 0.5, z); }

fn cell_velocity(i: u32, k: u32) -> vec2<f32> {
    let n = nx();
    return vec2(
        0.5 * (U(k * (n + 1u) + i) + U(k * (n + 1u) + i + 1u)),
        0.5 * (W(k * n + i) + W((k + 1u) * n + i)),
    );
}

@compute @workgroup_size(8, 8, 1)
fn advect(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let k = id.y;
    let n = nx();
    let m = nz();
    let s = p.a.y / p.a.x;
    if i <= n && k < m {
        let x = f32(i);
        let z = f32(k) + 0.5;
        let u = U(k * (n + 1u) + i);
        let w = sample_w(x, z);
        sc[s_u() + k * (n + 1u) + i] = sample_u(x - u * s, z - w * s);
    }
    if i < n && k <= m {
        let x = f32(i) + 0.5;
        let z = f32(k);
        let w = W(k * n + i);
        let u = sample_u(x, z);
        sc[s_w() + k * n + i] = sample_w(x - u * s, z - w * s);
    }
    if i < n && k < m {
        let v = cell_velocity(i, k);
        let x = f32(i) + 0.5;
        let z = f32(k) + 0.5;
        sc[s_f() + k * n + i] = bilinear(o_f(), n, m, x - v.x * s - 0.5, z - v.y * s - 0.5);
    }
}

@compute @workgroup_size(8, 8, 1)
fn flux(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let k = id.y;
    let n = nx();
    let m = nz();
    let level = p.a.z;
    let speed = p.a.w;
    if i <= n && k < m {
        let f = k * (n + 1u) + i;
        var q = 0.0;
        if i == 0u {
            let depth = max(level - bed[k * n], 0.0);
            q = select(0.0, speed * depth, depth > DRY);
        } else if i == n {
            q = max(U(f), 0.0) * H(k * n + n - 1u);
        } else {
            let up = select(k * n + i, k * n + i - 1u, U(f) > 0.0);
            q = U(f) * H(up);
        }
        sc[s_fx() + f] = q;
    }
    if i < n && k <= m {
        let f = k * n + i;
        var q = 0.0;
        let open = p.c.z > 0.5;
        if k == 0u {
            q = select(0.0, min(W(f), 0.0) * H(i), open);
        } else if k == m {
            q = select(0.0, max(W(f), 0.0) * H((m - 1u) * n + i), open);
        } else {
            let up = select(k * n + i, (k - 1u) * n + i, W(f) > 0.0);
            q = W(f) * H(up);
        }
        sc[s_fz() + f] = q;
    }
}

@compute @workgroup_size(8, 8, 1)
fn scale_outflow(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let k = id.y;
    let n = nx();
    if i >= n || k >= nz() {
        return;
    }
    let r = p.a.y / p.a.x;
    let fx0 = sc[s_fx() + k * (n + 1u) + i];
    let fx1 = sc[s_fx() + k * (n + 1u) + i + 1u];
    let fz0 = sc[s_fz() + k * n + i];
    let fz1 = sc[s_fz() + (k + 1u) * n + i];
    let out = r * (max(-fx0, 0.0) + max(fx1, 0.0) + max(-fz0, 0.0) + max(fz1, 0.0));
    let c = k * n + i;
    sc[s_scale() + c] = select(1.0, H(c) / out, out > H(c) && out > 0.0);
}

fn scaled_x(k: u32, i: u32) -> f32 {
    let n = nx();
    let q = sc[s_fx() + k * (n + 1u) + i];
    if i == 0u {
        return q;
    } else if q > 0.0 {
        return q * sc[s_scale() + k * n + i - 1u];
    } else if i < n {
        return q * sc[s_scale() + k * n + i];
    }
    return q;
}

fn scaled_z(k: u32, i: u32) -> f32 {
    let n = nx();
    let q = sc[s_fz() + k * n + i];
    if q > 0.0 {
        return q * sc[s_scale() + (k - 1u) * n + i];
    } else if q < 0.0 {
        return q * sc[s_scale() + k * n + i];
    }
    return 0.0;
}

@compute @workgroup_size(8, 8, 1)
fn height(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let k = id.y;
    let n = nx();
    if i >= n || k >= nz() {
        return;
    }
    let r = p.a.y / p.a.x;
    let div = scaled_x(k, i + 1u) - scaled_x(k, i) + scaled_z(k + 1u, i) - scaled_z(k, i);
    let c = k * n + i;
    // Blood poured into wet water adds its own volume.
    let bs = select(0.0, blood_source[c], H(c) > DRY);
    let nh = H(c) - r * div + (source[c] + bs) * p.a.y;
    sc[s_f() + k * n + i] = select(nh, 0.0, nh < 1e-7);
}

// ---- Blood --------------------------------------------------------------------------------
// The blood fraction rides the water's own scaled fluxes, with a high-order face value limited
// by Zalesak's flux-corrected transport: `update_blood` in sim.rs, pass for pass. These three
// run after `height` and before the host copies the new depth back, so `H` is the old depth and
// scratch `sf` the new one.

// Bilinear sample of the blood fraction at fractional cell index (x, z), from wet cells only;
// `fallback` where all four are dry.
fn sample_wet(x_in: f32, z_in: f32, fallback: f32) -> f32 {
    let n = nx();
    let x = clamp(x_in, 0.0, f32(n - 1u));
    let z = clamp(z_in, 0.0, f32(nz() - 1u));
    let x0 = u32(x);
    let z0 = u32(z);
    let x1 = min(x0 + 1u, n - 1u);
    let z1 = min(z0 + 1u, nz() - 1u);
    let fx = x - f32(x0);
    let fz = z - f32(z0);
    var sum = 0.0;
    var weight = 0.0;
    let w00 = (1.0 - fx) * (1.0 - fz);
    let w10 = fx * (1.0 - fz);
    let w01 = (1.0 - fx) * fz;
    let w11 = fx * fz;
    if H(z0 * n + x0) > DRY { sum += w00 * C(z0 * n + x0); weight += w00; }
    if H(z0 * n + x1) > DRY { sum += w10 * C(z0 * n + x1); weight += w10; }
    if H(z1 * n + x0) > DRY { sum += w01 * C(z1 * n + x0); weight += w01; }
    if H(z1 * n + x1) > DRY { sum += w11 * C(z1 * n + x1); weight += w11; }
    return select(fallback, sum / weight, weight > 1e-6);
}

// Turbulent mixing through a face between wet cells a and b (positive toward b).
fn mixing_flux(a: u32, b: u32, v: f32) -> f32 {
    let ha = H(a);
    let hb = H(b);
    if ha <= DRY || hb <= DRY {
        return 0.0;
    }
    let h = min(ha, hb);
    let mixk = BLOOD_MIXING * sqrt(GRAVITY) * p.c.y;
    let eps = mixk * abs(v) * h / pow(h, 1.0 / 6.0);
    return -eps * h * (C(b) - C(a)) / p.a.x;
}

@compute @workgroup_size(8, 8, 1)
fn blood_face(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let k = id.y;
    let n = nx();
    let m = nz();
    let s = p.a.y / p.a.x;
    if i <= n && k < m {
        let f = k * (n + 1u) + i;
        let q = scaled_x(k, i);
        var l = 0.0;
        var a = 0.0;
        if i == 0u {
            l = q * p.c.w;
        } else if i == n {
            l = q * C(k * n + n - 1u);
        } else {
            let ca = k * n + i - 1u;
            let cb = k * n + i;
            let up = select(C(cb), C(ca), q > 0.0);
            let uf = U(f);
            let wf = sample_w(f32(i), f32(k) + 0.5);
            let ho = sample_wet(f32(i) - 0.5 - 0.5 * uf * s, f32(k) - 0.5 * wf * s, up);
            l = q * up + mixing_flux(ca, cb, uf);
            a = q * (ho - up);
        }
        sc[s_lx() + f] = l;
        sc[s_ax() + f] = a;
    }
    if i < n && k <= m {
        let f = k * n + i;
        let q = scaled_z(k, i);
        var l = 0.0;
        var a = 0.0;
        if k == 0u {
            l = q * C(i);
        } else if k == m {
            l = q * C((m - 1u) * n + i);
        } else {
            let ca = (k - 1u) * n + i;
            let cb = k * n + i;
            let up = select(C(cb), C(ca), q > 0.0);
            let wf = W(f);
            let uf = sample_u(f32(i) + 0.5, f32(k));
            let ho = sample_wet(f32(i) - 0.5 * uf * s, f32(k) - 0.5 - 0.5 * wf * s, up);
            l = q * up + mixing_flux(ca, cb, wf);
            a = q * (ho - up);
        }
        sc[s_lz() + f] = l;
        sc[s_az() + f] = a;
    }
}

@compute @workgroup_size(8, 8, 1)
fn blood_low(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let k = id.y;
    let n = nx();
    let m = nz();
    if i >= n || k >= m {
        return;
    }
    let r = p.a.y / p.a.x;
    let c = k * n + i;
    let fl = k * (n + 1u) + i;
    let fr = fl + 1u;
    let ff = k * n + i;
    let fb = (k + 1u) * n + i;
    let h0 = H(c);
    let bs = select(0.0, blood_source[c], h0 > DRY);
    let b_low = C(c) * h0
        - r * (sc[s_lx() + fr] - sc[s_lx() + fl] + sc[s_lz() + fb] - sc[s_lz() + ff])
        + bs * p.a.y;
    let hn = sc[s_f() + c];
    let c_low = select(0.0, b_low / hn, hn > 0.0);
    var lo = min(C(c), c_low);
    var hi = max(C(c), c_low);
    if i > 0u && H(c - 1u) > DRY { lo = min(lo, C(c - 1u)); hi = max(hi, C(c - 1u)); }
    if i + 1u < n && H(c + 1u) > DRY { lo = min(lo, C(c + 1u)); hi = max(hi, C(c + 1u)); }
    if k > 0u && H(c - n) > DRY { lo = min(lo, C(c - n)); hi = max(hi, C(c - n)); }
    if k + 1u < m && H(c + n) > DRY { lo = min(lo, C(c + n)); hi = max(hi, C(c + n)); }
    let al = sc[s_ax() + fl];
    let ar = sc[s_ax() + fr];
    let af = sc[s_az() + ff];
    let ab = sc[s_az() + fb];
    let p_in = r * (max(al, 0.0) - min(ar, 0.0) + max(af, 0.0) - min(ab, 0.0));
    let p_out = r * (max(ar, 0.0) - min(al, 0.0) + max(ab, 0.0) - min(af, 0.0));
    let q_in = max((hi - c_low) * hn, 0.0);
    let q_out = max((c_low - lo) * hn, 0.0);
    let base = s_cell() + 5u * c;
    sc[base] = b_low;
    sc[base + 1u] = select(0.0, min(q_in / p_in, 1.0), p_in > 0.0);
    sc[base + 2u] = select(0.0, min(q_out / p_out, 1.0), p_out > 0.0);
    sc[base + 3u] = lo;
    sc[base + 4u] = hi;
}

// Zalesak's limited antidiffusive flux through a face; `a` > 0 carries blood from `src` to `dst`.
fn limited(a: f32, src: u32, dst: u32) -> f32 {
    let rf_in = sc[s_cell() + 5u * src + 1u];
    let rf_out = sc[s_cell() + 5u * src + 2u];
    let rt_in = sc[s_cell() + 5u * dst + 1u];
    let rt_out = sc[s_cell() + 5u * dst + 2u];
    return select(a * min(rf_in, rt_out), a * min(rt_in, rf_out), a > 0.0);
}

@compute @workgroup_size(8, 8, 1)
fn blood_apply(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let k = id.y;
    let n = nx();
    let m = nz();
    if i >= n || k >= m {
        return;
    }
    let r = p.a.y / p.a.x;
    let c = k * n + i;
    var left = 0.0;
    var right = 0.0;
    var front = 0.0;
    var back = 0.0;
    if i > 0u { left = limited(sc[s_ax() + k * (n + 1u) + i], c - 1u, c); }
    if i + 1u < n { right = limited(sc[s_ax() + k * (n + 1u) + i + 1u], c, c + 1u); }
    if k > 0u { front = limited(sc[s_az() + k * n + i], c - n, c); }
    if k + 1u < m { back = limited(sc[s_az() + (k + 1u) * n + i], c, c + n); }
    let base = s_cell() + 5u * c;
    let b = sc[base] - r * (right - left + back - front);
    let hn = sc[s_f() + c];
    st[o_c() + c] = select(0.0, clamp(b / hn, sc[base + 3u], sc[base + 4u]), hn > 0.0);
}

// New velocity on the face between cells `a` (lower index) and `b`.
fn face_velocity(v_in: f32, a: u32, b: u32) -> f32 {
    let dx = p.a.x;
    let dt = p.a.y;
    let g = GRAVITY * dt / dx;
    let vmax = MAX_CFL * dx / dt;
    let fric = GRAVITY * p.c.y * p.c.y * dt;
    let ha = H(a);
    let hb = H(b);
    let sa = bed[a] + ha;
    let sb = bed[b] + hb;
    if (ha <= DRY && hb <= DRY) || (ha <= DRY && sa < bed[b]) || (hb <= DRY && sb < bed[a]) {
        return 0.0;
    }
    var v = v_in - g * (sb - sa);
    let hf = max(0.5 * (ha + hb), 0.02);
    v = v / (1.0 + fric * abs(v) / (hf * pow(hf, 1.0 / 3.0)));
    if abs(v) < 1e-6 {
        return 0.0;
    }
    return clamp(v, -vmax, vmax);
}

// New velocity on an open side edge. Past the edge lies dry ground at the edge cell's own bed
// height, so the edge cell's water runs off it, pointing outward (`out` is +1 or -1) only.
fn edge_velocity(h: f32, v_in: f32, out: f32) -> f32 {
    let dx = p.a.x;
    let dt = p.a.y;
    if h <= DRY {
        return 0.0;
    }
    let g = GRAVITY * dt / dx;
    let vmax = MAX_CFL * dx / dt;
    let fric = GRAVITY * p.c.y * p.c.y * dt;
    var v = v_in + out * g * h;
    let hf = max(0.5 * h, 0.02);
    v = v / (1.0 + fric * abs(v) / (hf * pow(hf, 1.0 / 3.0)));
    v = select(min(v, 0.0), max(v, 0.0), out > 0.0);
    return clamp(v, -vmax, vmax);
}

@compute @workgroup_size(8, 8, 1)
fn velocity(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let k = id.y;
    let n = nx();
    let m = nz();
    let level = p.a.z;
    let speed = p.a.w;
    if i <= n && k < m {
        let f = k * (n + 1u) + i;
        var v = 0.0;
        if i == 0u {
            // Inflow face holds its speed.
            v = select(0.0, speed, level - bed[k * n] > DRY);
        } else if i == n {
            // Outflow face copies its neighbor's new value so water leaves freely.
            v = max(face_velocity(U(f - 1u), k * n + n - 2u, k * n + n - 1u), 0.0);
        } else {
            v = face_velocity(U(f), k * n + i - 1u, k * n + i);
            if k < m {
                for (var l = 0u; l < 2u; l++) {
                    let wgt = leg_weight(l, f32(i) * p.a.x, (f32(k) + 0.5) * p.a.x, p.a.x);
                    v += (leg_velocity(l).x - v) * wgt;
                }
            }
        }
        sc[s_u() + f] = v;
    }
    if i < n && k <= m {
        let f = k * n + i;
        var v = 0.0;
        let open = p.c.z > 0.5;
        if k == 0u {
            v = select(0.0, edge_velocity(H(i), W(f), -1.0), open);
        } else if k == m {
            v = select(0.0, edge_velocity(H((m - 1u) * n + i), W(f), 1.0), open);
        } else {
            v = face_velocity(W(f), (k - 1u) * n + i, k * n + i);
            for (var l = 0u; l < 2u; l++) {
                let wgt = leg_weight(l, (f32(i) + 0.5) * p.a.x, f32(k) * p.a.x, p.a.x);
                v += (leg_velocity(l).y - v) * wgt;
            }
        }
        sc[s_w() + f] = v;
    }
}

@compute @workgroup_size(8, 8, 1)
fn foam(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let k = id.y;
    let n = nx();
    let m = nz();
    if i >= n || k >= m {
        return;
    }
    if i == 0u && k == 0u {
        // Step counter, read back by the host.
        st[o_meta()] = st[o_meta()] + 1.0;
    }
    let c = k * n + i;
    let h = H(c);
    let decay = p.b.x;
    if k == 0u || k == m - 1u || i == 0u || i == n - 1u || h <= DRY {
        let f = FOAM(c) * decay;
        sc[s_f() + c] = select(f, 0.0, h <= DRY || f < 1e-4);
        return;
    }
    let vel = cell_velocity(i, k);
    let speed = length(vel);
    let du = U(k * (n + 1u) + i + 1u) - U(k * (n + 1u) + i);
    let dw = W((k + 1u) * n + i) - W(k * n + i);
    let froude = speed / sqrt(GRAVITY * max(h, 0.01));
    let converge = max(-(du + dw) / p.a.x, 0.0);
    var made = p.b.z * max(froude - p.b.y, 0.0) + p.c.x * max(converge - p.b.w, 0.0) * speed;
    let x = (f32(i) + 0.5) * p.a.x;
    let z = (f32(k) + 0.5) * p.a.x;
    for (var l = 0u; l < 2u; l++) {
        let wgt = leg_weight(l, x, z, 2.0 * p.a.x);
        if wgt > 0.0 {
            made += LEG_FOAM * length(vel - leg_velocity(l)) * wgt;
        }
    }
    let f = min((FOAM(c) + made * p.a.y) * decay, 1.5);
    sc[s_f() + c] = select(f, 0.0, f < 1e-4);
}

// Water thinner than this (m) is not drawn: a film over a rock top would otherwise hang a sheet
// of surface down the rock's face to the pool beside it.
const FILM: f32 = 0.015;
// How far (cells) the surface reaches in under a rock to find the water around it.
const UNDER_ROCK: i32 = 5;

// Writes what the renderer reads: the surface height per cell and the flow (u, w, foam, depth;
// depth 0 means nothing is drawn there). A cell without drawn water borrows the level of the
// water near it, so the surface runs on flat until the fading depth cuts it away. Under a rock
// the surface carries on at that level wherever it is above the bare ground: the solver's bed is
// solid all the way up to a rock's top, so without this the gap under an overhanging rock showed
// the ground through where the water should be. Where the rock really is, its mesh hides the
// surface.
@compute @workgroup_size(8, 8, 1)
fn pack(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    let k = id.y;
    let n = nx();
    let m = nz();
    if i >= n || k >= m {
        return;
    }
    let c = k * n + i;
    let h = H(c);
    let ground = bed[ncell() + c];
    let rock = bed[c] > ground + 0.03;

    // The level of the water nearby: within one cell for the bank, and for a rock within
    // UNDER_ROCK cells of water lying on the ground (a puddle on another rock's top would pull
    // the surface up into the rock above).
    var level = 0.0;
    var found = false;
    // The blood fraction of that nearby water, for a surface drawn at its level.
    var near_blood = 0.0;
    if h <= FILM || rock {
        let reach = select(1, UNDER_ROCK, rock);
        var sum = 0.0;
        var weight = 0.0;
        var csum = 0.0;
        for (var dk = -reach; dk <= reach; dk++) {
            for (var di = -reach; di <= reach; di++) {
                let ii = i32(i) + di;
                let kk = i32(k) + dk;
                if (di == 0 && dk == 0) || ii < 0 || kk < 0 || ii >= i32(n) || kk >= i32(m) {
                    continue;
                }
                let cc = u32(kk) * n + u32(ii);
                let on_ground = bed[cc] <= bed[ncell() + cc] + 0.03;
                if H(cc) > FILM && (on_ground || !rock) {
                    // Nearest water counts most, by far: under a pile that dams the river, an
                    // even blend of the pools on either side stood up from both as a step.
                    let d2 = f32(di * di + dk * dk);
                    let w = 1.0 / (d2 * d2);
                    sum += w * (bed[cc] + H(cc));
                    csum += w * C(cc);
                    weight += w;
                }
            }
        }
        found = weight > 0.0;
        level = sum / max(weight, 1e-6);
        near_blood = csum / max(weight, 1e-6);
    }

    var s = bed[c] + h;
    var depth = h;
    var blood = C(c);
    // A puddle on a rock's top, well above the water around the rock, is left undrawn: drawn, it
    // stood up from the surface around it as a glass column.
    let perched = rock && h > FILM && (!found || s > level + 0.04);
    if h <= FILM || perched {
        depth = 0.0;
        blood = near_blood;
        if found && rock && level > ground + FILM {
            s = level;
            depth = level - ground;
        } else if found {
            // Level with the water beside it, so the drawn edge is cut flat where the depth fades
            // out. Kept to the ground's height, it dropped away from the water as a sheer wall,
            // drawn as a pale shard at a rock's foot.
            s = level;
        } else {
            // Out of sight under the bare ground. Under a rock the bed is the rock's top, and a
            // surface left there spiked up into the rock.
            s = ground - 0.05;
        }
    }
    textureStore(surface_out, vec2(i, k), vec4(s, 0.0, 0.0, 1.0));
    let vel = cell_velocity(i, k);
    textureStore(flow_out, vec2(i, k), vec4(vel.x, vel.y, FOAM(c), depth));
    textureStore(blood_out, vec2(i, k), vec4(blood * BLOOD_SCALE, 0.0, 0.0, 1.0));
}
