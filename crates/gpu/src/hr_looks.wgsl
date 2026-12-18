// fork(pixel-effects): Volumetric Light, Depth Fog and Rim Light on the graphics card (UPSTREAM.md ›
// Light and retro effects › Light effects on the GPU). Each formula mirrors the CPU kernel in
// crates/algo/src/hr_looks/{volumetric,fog,rim}.rs; change both together.

struct Params {
    // Chunk origin (document px), kind (0 Depth Fog, 1 Rim Light, 2 Volumetric Light), unused.
    origin: vec4<f32>,
    // The area the effect covers: x0, y0, x1, y1 (document px). Outside it pixels pass through.
    area: vec4<f32>,
    // The guide's rect origin and its step (document px per guide pixel), unused.
    coarse: vec4<f32>,
    // The beams' rect origin, step, and 1 when there are beams.
    fine: vec4<f32>,
    // The light (document px), core radius, scatter radius.
    light: vec4<f32>,
    // Intensity, shafts, then for a beam pass: span, decay.
    amount: vec4<f32>,
    // The fog's or light's colour.
    color: vec4<f32>,
    // A beam pass: the light in beam pixels.
    beam: vec4<f32>,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var guide: texture_2d_array<f32>;
@group(0) @binding(3) var beam: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
}

// Bilinear sample of guide layer `layer` at guide position `f` (pixel centres at .5 already
// taken off), edges clamped: `sample_plane` on the CPU.
fn guide_at(layer: i32, f: vec2<f32>) -> f32 {
    let d = vec2<f32>(textureDimensions(guide).xy);
    let c = clamp(f, vec2<f32>(0.0), d - 1.0);
    let i0 = vec2<i32>(floor(c));
    let t = c - floor(c);
    let m = vec2<i32>(d) - 1;
    let i1 = min(i0 + 1, m);
    let a = textureLoad(guide, i0, layer, 0).r;
    let b = textureLoad(guide, vec2<i32>(i1.x, i0.y), layer, 0).r;
    let e = textureLoad(guide, vec2<i32>(i0.x, i1.y), layer, 0).r;
    let g = textureLoad(guide, i1, layer, 0).r;
    return mix(mix(a, b, t.x), mix(e, g, t.x), t.y);
}

fn beam_at(f: vec2<f32>) -> f32 {
    let d = vec2<f32>(textureDimensions(beam).xy);
    let c = clamp(f, vec2<f32>(0.0), d - 1.0);
    let i0 = vec2<i32>(floor(c));
    let t = c - floor(c);
    let m = vec2<i32>(d) - 1;
    let i1 = min(i0 + 1, m);
    let a = textureLoad(beam, i0, 0).r;
    let b = textureLoad(beam, vec2<i32>(i1.x, i0.y), 0).r;
    let e = textureLoad(beam, vec2<i32>(i0.x, i1.y), 0).r;
    let g = textureLoad(beam, i1, 0).r;
    return mix(mix(a, b, t.x), mix(e, g, t.x), t.y);
}

// Light `l` screened onto straight RGBA `c`; on transparent pixels the light becomes coverage.
fn screen(c: vec4<f32>, l: vec3<f32>) -> vec4<f32> {
    let a = c.a;
    let lmax = clamp(max(max(max(l.x, l.y), l.z), 0.0), 0.0, 1.0);
    let na = a + (1.0 - a) * lmax;
    if na <= 1e-6 {
        return c;
    }
    let lk = clamp(l, vec3<f32>(0.0), vec3<f32>(1.0));
    let lit = 1.0 - (1.0 - c.rgb) * (1.0 - lk);
    var ratio = vec3<f32>(0.0);
    if lmax > 0.0 {
        ratio = lk / lmax;
    }
    let pm = lit * a + ratio * (na - a);
    return vec4<f32>(clamp(pm / na, vec3<f32>(0.0), vec3<f32>(1.0)), na);
}

fn hash01(x: i32, y: i32, c: u32, seed: u32) -> f32 {
    var h = (bitcast<u32>(x) * 0x8da6b343u) ^ (bitcast<u32>(y) * 0xd8163841u) ^ (c * 0xcb1ab31fu) ^ (seed * 0x9e3779b9u);
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    h = h * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) / 16777216.0;
}

// The shafts' streaks: `shaft_noise` on the CPU (its `fract` keeps the sign, hence `trunc`).
fn shafts(d: vec2<f32>, s: f32) -> f32 {
    let ang = atan2(d.y, d.x) / 6.28318530718 * 96.0;
    let a0 = i32(floor(ang));
    let t = ang - trunc(ang);
    let nz = hash01(a0, 0, 7u, 3u) * (1.0 - t) + hash01(a0 + 1, 0, 7u, 3u) * t;
    return 1.0 - s + s * nz * nz * 2.0;
}

fn luma(c: vec4<f32>) -> f32 {
    return (0.299 * c.r + 0.587 * c.g + 0.114 * c.b) * c.a;
}

// Volumetric Light's planes at guide position `f`, enlarged edge-aware (joint bilateral, like
// `taps` on the CPU): haze and bloom.
fn haze_bloom(f: vec2<f32>, lu: f32) -> vec2<f32> {
    let d = vec2<f32>(textureDimensions(guide).xy);
    let c = clamp(f, vec2<f32>(0.0), d - 1.0);
    let i0 = vec2<i32>(floor(c));
    let t = c - floor(c);
    let m = vec2<i32>(d) - 1;
    let i1 = min(i0 + 1, m);
    let at = array<vec2<i32>, 4>(i0, vec2<i32>(i1.x, i0.y), vec2<i32>(i0.x, i1.y), i1);
    let wt = array<f32, 4>((1.0 - t.x) * (1.0 - t.y), t.x * (1.0 - t.y), (1.0 - t.x) * t.y, t.x * t.y);
    var sum = 0.0;
    var acc = vec2<f32>(0.0);
    for (var k = 0; k < 4; k++) {
        let e = (textureLoad(guide, at[k], 1, 0).r - lu) / 0.08;
        let w = wt[k] * (0.02 + exp(-e * e));
        acc += w * vec2<f32>(textureLoad(guide, at[k], 0, 0).r, textureLoad(guide, at[k], 2, 0).r);
        sum += w;
    }
    if sum > 0.0 {
        return acc / sum;
    }
    return acc;
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(pos.xy);
    var c = textureLoad(src, px, 0);
    let doc = p.origin.xy + pos.xy;
    if doc.x < p.area.x || doc.y < p.area.y || doc.x > p.area.z || doc.y > p.area.w {
        return c;
    }
    let g = (doc - p.coarse.xy) / p.coarse.z - 0.5;
    let kind = i32(p.origin.z);
    if kind == 0 {
        let fog = clamp(guide_at(0, g), 0.0, 1.0);
        return vec4<f32>(c.rgb + (p.color.rgb - c.rgb) * fog, c.a);
    }
    if kind == 1 {
        let l = vec3<f32>(guide_at(0, g), guide_at(1, g), guide_at(2, g));
        if all(l < vec3<f32>(1e-4)) {
            return c;
        }
        return screen(c, l);
    }
    let hb = haze_bloom(g, luma(c));
    let fog = hb.x;
    let d = doc - p.light.xy;
    let r = length(d);
    let rc = r / p.light.z;
    let rs = r / p.light.w;
    let core = exp(-rc * rc);
    let scatter = 1.0 / (1.0 + rs * rs);
    var b = 0.0;
    if p.fine.w > 0.5 {
        b = beam_at((doc - p.fine.xy) / p.fine.z - 0.5);
        if p.amount.y > 0.0 {
            b *= shafts(d, p.amount.y);
        }
    }
    b *= sqrt(scatter);
    let intensity = p.amount.x;
    let wash = fog * 0.7;
    let fog_light = 0.25 + 0.75 * scatter * (intensity + 0.3);
    let light = intensity * 2.0 * (core * 0.9 + fog * scatter * 1.1 + b * (0.4 + fog)) + hb.y * fog * 0.5;
    c = vec4<f32>(c.rgb * (1.0 - clamp(wash, 0.0, 1.0)) + p.color.rgb * fog_light * wash, c.a);
    return screen(c, p.color.rgb * light);
}

// One pass of the beams' radial blur toward the light (`radial_pass` on the CPU): 8 samples of
// the input (`beam`) on the way to the light over `span` of that way, weighted by `decay`.
@fragment
fn fs_beam(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let d = pos.xy - p.beam.xy;
    let span = p.amount.z;
    let decay = p.amount.w;
    var acc = 0.0;
    var wsum = 0.0;
    for (var k = 0; k < 8; k++) {
        let t = (f32(k) + 0.5) / 8.0 * span;
        let w = 1.0 - t * decay;
        acc += beam_at(pos.xy - d * t - 0.5) * w;
        wsum += w;
    }
    return vec4<f32>(acc / max(wsum, 1e-3), 0.0, 0.0, 1.0);
}
