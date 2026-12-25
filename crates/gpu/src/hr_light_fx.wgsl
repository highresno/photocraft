// fork(pixel-effects): Bokeh, Dust, Light Leak, Glow and Lens Flare on the graphics card (UPSTREAM.md ›
// Light and retro effects › Light effects on the GPU). Each formula mirrors its CPU kernel in
// crates/algo/src/hr_looks/{sprites,light_leak,glow}.rs and crates/algo/src/hr_flare{.rs,/dirt.rs,
// /star.rs}; change both together. The CPU places everything (marks, leaks, flares, ghosts, the
// starburst, Glow's wide levels); this only draws per pixel.

// Rows (see `Rows` in hr_light_fx.rs):
//  0: target origin (document px) xy, target size zw
//  1: the area the effect covers x0 y0 x1 y1 (outside it pixels pass through)
//  2: the target's offset in the source texture xy, how many records z, has extent w
//  3: extent x0 y0 x1 y1 (Glow's reads stop there; the nearest pixel inside repeats)
//  4: box radius x, box direction y (0 across, 1 down), Glow's finest share z, gain w
//  5: Glow: source x (0 Diffusion, 1 shape, 2 bright), Film Halo y, Diffusion z, over the shape w
//  6: Glow: tint x, tint on the source y, threshold z, knee w
//  7: has guide x, has image light y
//  8: Glow colour (linear) rgb
//  9: Film Halo red (linear) rgb
// 10: guide / image light origin xy, step z
// 11: Light Leak: intensity x, softness y, prism z, prism width w
// 12: Light Leak: prism turn x, seed (bits) y
struct Params {
    r: array<vec4<f32>, 16>,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var light: texture_2d<f32>;
@group(0) @binding(3) var guide: texture_2d_array<f32>;
@group(0) @binding(4) var<storage, read> recs: array<vec4<f32>>;
@group(0) @binding(5) var<storage, read> ghosts: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read> stars: array<f32>;

const PI: f32 = 3.14159265359;
const TAU: f32 = 6.28318530718;
// Red, green, blue as steps from green, for colour fringes.
const RGB_STEP: vec3<f32> = vec3<f32>(-1.0, 0.0, 1.0);

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
}

// `smoothstep` in fxutil.rs (defined for e1 <= e0 too).
fn sstep(e0: f32, e1: f32, x: f32) -> f32 {
    if e1 <= e0 {
        return select(0.0, 1.0, x >= e1);
    }
    let t = clamp((x - e0) / (e1 - e0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn smooth01(t0: f32) -> f32 {
    let t = clamp(t0, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn rem_euclid(a: f32, b: f32) -> f32 {
    let r = a - b * trunc(a / b);
    return select(r, r + abs(b), r < 0.0);
}

fn max3(v: vec3<f32>) -> f32 {
    return max(max(v.x, v.y), v.z);
}

fn in_area(doc: vec2<f32>) -> bool {
    let a = p.r[1];
    return !(doc.x < a.x || doc.y < a.y || doc.x > a.z || doc.y > a.w);
}

fn src_at(pos: vec2<f32>) -> vec4<f32> {
    return textureLoad(src, vec2<i32>(pos + p.r[2].xy), 0);
}

// Light `l` screened onto straight RGBA `c` (`rim::screen`).
fn screen(c: vec4<f32>, l: vec3<f32>) -> vec4<f32> {
    let a = c.a;
    let lmax = clamp(max(max3(l), 0.0), 0.0, 1.0);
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

// `sprites::screen_over` for one pixel: hot light runs to white, then screened.
fn burn_screen(c: vec4<f32>, l0: vec3<f32>) -> vec4<f32> {
    if all(l0 <= vec3<f32>(1e-5)) {
        return c;
    }
    let hot = max3(l0);
    let burn = sstep(1.0, 2.2, hot);
    let l = clamp(l0 + (hot - l0) * burn, vec3<f32>(0.0), vec3<f32>(1.0));
    return screen(c, l);
}

// Bilinear sample of guide layer `layer` at guide position `f`, edges clamped (`sample_plane`).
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

fn guide_rgb(doc: vec2<f32>) -> vec3<f32> {
    let g = (doc - p.r[10].xy) / p.r[10].z - 0.5;
    return vec3<f32>(guide_at(0, g), guide_at(1, g), guide_at(2, g));
}

// ---------------------------------------------------------------- noise (hr_flare/dirt.rs)

fn fhash(i: u32) -> f32 {
    var h = (i * 0x9E3779B1u) ^ 0x85EBCA6Bu;
    h = h ^ (h >> 15u);
    h = h * 0x2C1B3C6Du;
    h = h ^ (h >> 12u);
    return f32(h & 0xFFFFu) / 65535.0;
}

fn h2(x: i32, y: i32, seed: u32, k: u32) -> f32 {
    return fhash((bitcast<u32>(x) * 73856093u) ^ (bitcast<u32>(y) * 19349663u) ^ (seed * 83492791u) ^ (k * 2654435761u));
}

fn vnoise(x: f32, y: f32, seed: u32) -> f32 {
    let xf = floor(x);
    let yf = floor(y);
    let tx = smooth01(x - xf);
    let ty = smooth01(y - yf);
    let xi = i32(xf);
    let yi = i32(yf);
    let a = h2(xi, yi, seed, 1u);
    let b = h2(xi + 1, yi, seed, 1u);
    let c = h2(xi, yi + 1, seed, 1u);
    let d = h2(xi + 1, yi + 1, seed, 1u);
    return (a * (1.0 - tx) + b * tx) * (1.0 - ty) + (c * (1.0 - tx) + d * tx) * ty;
}

fn fbm(x: f32, y: f32, seed: u32, octaves: u32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var f = 1.0;
    var norm = 0.0;
    for (var o = 0u; o < octaves; o++) {
        sum += amp * vnoise(x * f, y * f, seed + o * 31u);
        norm += amp;
        amp *= 0.5;
        f *= 2.03;
    }
    return sum / max(norm, 1e-6);
}

fn octaves(period: f32, lo: u32) -> u32 {
    var n = 1.0;
    if period > 2.0 && period < 3.0e38 {
        n = 1.0 + ceil(log(period / 2.0) / log(2.03));
    }
    return clamp(u32(n), lo, 12u);
}

fn dust(x: f32, y: f32, cell: f32, seed: u32) -> f32 {
    var v = 0.0;
    for (var oct = 0u; oct < 2u; oct++) {
        let size = select(cell * 0.38, cell, oct == 0u);
        let weight = select(0.6, 1.0, oct == 0u);
        let gx = x / size;
        let gy = y / size;
        let cx = i32(floor(gx));
        let cy = i32(floor(gy));
        for (var j = -1; j <= 1; j++) {
            for (var i = -1; i <= 1; i++) {
                let ix = cx + i;
                let iy = cy + j;
                let k = oct * 7u;
                if h2(ix, iy, seed, k) > 0.3 {
                    continue;
                }
                let px = f32(ix) + h2(ix, iy, seed, k + 1u);
                let py = f32(iy) + h2(ix, iy, seed, k + 2u);
                let hr = h2(ix, iy, seed, k + 3u);
                let r = 0.06 + 0.32 * hr * hr;
                let t = length(vec2<f32>(gx - px, gy - py)) / r;
                if t < 1.2 {
                    let disc = 1.0 - smooth01((t - 0.75) / 0.45);
                    let e = (t - 0.85) / 0.12;
                    let rim = exp(-e * e) * 0.6;
                    v += (0.45 * disc + rim) * (0.3 + 0.7 * h2(ix, iy, seed, k + 4u)) * weight;
                }
            }
        }
    }
    return v;
}

fn smudges(x: f32, y: f32, cell: f32, seed: u32, px: f32) -> f32 {
    let s = 0.35 / max(cell, 1e-4);
    let n = fbm(x * s * 0.5, y * s * 0.5, seed + 11u, octaves(1.0 / (s * 0.5 * max(px, 1e-6)), 5u));
    let streaks = fbm(x * s * 0.2, y * s * 1.6, seed + 17u, octaves(1.0 / (s * 1.6 * max(px, 1e-6)), 3u));
    return smooth01((n - 0.42) / 0.25) * (0.35 + 0.35 * streaks);
}

fn scratches(x: f32, y: f32, cell: f32, seed: u32) -> f32 {
    let size = cell * 4.0;
    let gx = x / size;
    let gy = y / size;
    let cx = i32(floor(gx));
    let cy = i32(floor(gy));
    var v = 0.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let ix = cx + i;
            let iy = cy + j;
            if h2(ix, iy, seed, 40u) > 0.45 {
                continue;
            }
            let px = f32(ix) + h2(ix, iy, seed, 41u);
            let py = f32(iy) + h2(ix, iy, seed, 42u);
            let a = h2(ix, iy, seed, 43u) * PI;
            let half = 0.2 + 0.8 * h2(ix, iy, seed, 44u);
            let dx = cos(a);
            let dy = sin(a);
            let qx = gx - px;
            let qy = gy - py;
            let along = clamp(qx * dx + qy * dy, -half, half);
            let d = length(vec2<f32>(qx - along * dx, qy - along * dy)) * size;
            let w = cell * 0.025 * (0.5 + h2(ix, iy, seed, 45u));
            let e = d / max(w, 1e-6);
            v += exp(-e * e) * (0.4 + 0.6 * h2(ix, iy, seed, 46u));
        }
    }
    return v;
}

fn dirt(kind: u32, x: f32, y: f32, scale: f32, seed: u32, px: f32) -> f32 {
    let cell = 0.045 * scale / 100.0;
    var v = 0.0;
    if kind == 0u {
        v = dust(x, y, cell, seed);
    } else if kind == 1u {
        v = smudges(x, y, cell, seed, px);
    } else if kind == 2u {
        v = scratches(x, y, cell, seed);
    } else {
        v = 0.7 * dust(x, y, cell, seed) + 0.4 * smudges(x, y, cell, seed, px) + 0.5 * scratches(x, y, cell, seed);
    }
    return clamp(v, 0.0, 1.5);
}

// ---------------------------------------------------------------- Bokeh and Dust (sprites.rs)

struct MarkOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) id: u32,
};

// One mark's box (`draw` on the CPU) as a quad over the target; the fragments add its light.
@vertex
fn vs_mark(@builtin(vertex_index) v: u32, @builtin(instance_index) id: u32) -> MarkOut {
    let m = recs[id * 3u];
    let lo = vec2<f32>(floor(m.x - m.z), floor(m.y - m.z));
    let hi = vec2<f32>(ceil(m.x + m.z) + 1.0, ceil(m.y + m.z) + 1.0);
    var corner = array<vec2<f32>, 6>(vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0));
    let k = corner[v % 6u];
    let doc = mix(lo, hi, k);
    let t = (doc - p.r[0].xy) / p.r[0].zw;
    var o: MarkOut;
    o.pos = vec4<f32>(t.x * 2.0 - 1.0, 1.0 - t.y * 2.0, 0.0, 1.0);
    o.id = id;
    return o;
}

fn seg_dist(q: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let v = b - a;
    let len2 = dot(v, v);
    var t = 0.0;
    if len2 > 1e-9 {
        t = clamp(dot(q - a, v) / len2, 0.0, 1.0);
    }
    return length(q - a - v * t);
}

// `Sprite::value`: the mark's coverage at document point `q`.
fn mark_value(id: u32, q: vec2<f32>) -> f32 {
    let m0 = recs[id * 3u];
    let m1 = recs[id * 3u + 1u];
    let m2 = recs[id * 3u + 2u];
    let d = q - m0.xy;
    if m0.w < 0.5 {
        let r = m1.w;
        let dist = length(d);
        if dist > r + 1.5 {
            return 0.0;
        }
        var k = 1.0;
        let blades = m2.x;
        if blades >= 3.0 {
            let seg = TAU / blades;
            let t = rem_euclid(atan2(d.y, d.x) - m2.y, seg) - seg * 0.5;
            k = cos(PI / blades) / max(cos(t), 0.2);
        }
        let dn = dist / max(r * k, 0.3);
        let aa = min(max(1.2 / max(r, 0.3), clamp(m2.w, 0.0, 1.0) * 0.9), 1.0);
        let cover = 1.0 - sstep(1.0 - aa, 1.0, dn);
        let edge = clamp(m2.z, 0.0, 1.0);
        let rim = edge * sstep(0.55, 0.97, dn) * cover;
        return cover * (1.0 - edge * 0.45) + rim * 0.9;
    }
    let w = max(m1.w, 0.3);
    var best = 3.0e38;
    var a = m0.xy;
    for (var s = 1; s <= 12; s++) {
        let t = f32(s) / 12.0;
        let u = 1.0 - t;
        let c = u * u * m0.xy + 2.0 * u * t * m2.xy + t * t * m2.zw;
        best = min(best, seg_dist(q, a, c));
        a = c;
    }
    let e = best / w;
    return exp(-e * e);
}

@fragment
fn fs_mark(i: MarkOut) -> @location(0) vec4<f32> {
    let q = p.r[0].xy + i.pos.xy;
    let v = mark_value(i.id, q);
    if v <= 1e-4 {
        discard;
    }
    return vec4<f32>(recs[i.id * 3u + 1u].xyz * v, 0.0);
}

// The added-up marks screened over the picture.
@fragment
fn fs_screen(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let c = src_at(pos.xy);
    if !in_area(p.r[0].xy + pos.xy) {
        return c;
    }
    return burn_screen(c, textureLoad(light, vec2<i32>(pos.xy), 0).rgb);
}

// ---------------------------------------------------------------- Light Leak (light_leak.rs)

fn ldisc(u: f32, v: f32, r: f32, e: f32) -> f32 {
    return 1.0 - sstep(r - e, r + e, sqrt(u * u + v * v));
}

fn crescent(u: f32, v: f32, r: f32, e: f32) -> f32 {
    return ldisc(u - 0.1 * r, v, 0.42 * r, e) * (1.0 - 0.92 * ldisc(u - 0.34 * r, v + 0.06 * r, 0.42 * r, e * 1.2));
}

fn leak_light(index: u32, q: vec2<f32>) -> vec3<f32> {
    let l0 = recs[index * 4u];
    let l1 = recs[index * 4u + 1u];
    // The leak's own look: intensity, softness, prism strength and width; the prism's turn.
    let l2 = recs[index * 4u + 2u];
    let l3 = recs[index * 4u + 3u];
    let c = l0.xy;
    let r = l0.z;
    let col = l1.xyz;
    let edge = l1.w > 0.5;
    let reach = r * select(3.0, 3.6, edge);
    let dist = length(q - c);
    let fade = 1.0 - sstep(0.65 * reach, reach, dist);
    if fade <= 0.0 {
        return vec3<f32>(0.0);
    }
    let dx = q.x - c.x;
    let dy = q.y - c.y;
    let ca = cos(l0.w);
    let sa = sin(l0.w);
    let u = dx * ca + dy * sa;
    let v = -dx * sa + dy * ca;
    let intensity = l2.x;
    var out = vec3<f32>(0.0);
    if !edge {
        let gu = u / (1.5 * r);
        let gv = v / r;
        let glow = exp(-(gu * gu + gv * gv) * 1.6) * 0.24;
        let wash = ldisc(u, v, 0.7 * r, 0.35 * r) * 0.12;
        let e = (0.012 + l2.y * 0.2) * r;
        let core = crescent(u, v, r, e);
        var white = vec3<f32>(core);
        let prism = l2.z;
        if prism > 0.0 {
            var spectrum = array<vec3<f32>, 7>(
                vec3<f32>(0.36, 0.0, 0.0), vec3<f32>(0.3, 0.1, 0.0), vec3<f32>(0.2, 0.22, 0.0), vec3<f32>(0.0, 0.3, 0.04),
                vec3<f32>(0.0, 0.22, 0.24), vec3<f32>(0.04, 0.1, 0.4), vec3<f32>(0.1, 0.0, 0.32));
            let du = cos(l3.x);
            let dv = sin(l3.x);
            var rainbow = vec3<f32>(0.0);
            for (var j = 0; j < 7; j++) {
                let o = (f32(j) / 6.0 - 0.5) * l2.w * 0.5 * r;
                rainbow += spectrum[j] * crescent(u - du * o, v - dv * o, r, e);
            }
            white = white * (1.0 - prism) + rainbow * prism * 1.4;
        }
        out = (col * (glow + wash) + white * (0.7 + 0.3 * col)) * intensity;
    } else {
        let seed = bitcast<u32>(p.r[12].y);
        let n = fbm(u / r * 1.2 + f32(index) * 7.3, v / r * 1.2, seed + index, 3u);
        let su = u / (2.0 * r);
        let sv = v / (0.9 * r);
        let shape = exp(-(su * su + sv * sv) * 1.4) * (0.45 + 1.1 * n);
        out = col * shape * 1.3 * intensity;
    }
    return max(out * fade, vec3<f32>(0.0));
}

@fragment
fn fs_leak(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let c = src_at(pos.xy);
    let doc = p.r[0].xy + pos.xy;
    if !in_area(doc) {
        return c;
    }
    var l = vec3<f32>(0.0);
    let n = u32(p.r[2].z);
    for (var i = 0u; i < n; i++) {
        l += leak_light(i, doc);
    }
    return burn_screen(c, l);
}

// ---------------------------------------------------------------- Glow (glow.rs)

fn to_lin(v: f32) -> f32 {
    if v <= 0.04045 {
        return v / 12.92;
    }
    return pow((v + 0.055) / 1.055, 2.4);
}

fn to_srgb(v0: f32) -> f32 {
    let v = clamp(v0, 0.0, 1.0);
    if v <= 0.0031308 {
        return v * 12.92;
    }
    return 1.055 * pow(v, 1.0 / 2.4) - 0.055;
}

fn lin3(c: vec3<f32>) -> vec3<f32> {
    let k = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec3<f32>(to_lin(k.x), to_lin(k.y), to_lin(k.z));
}

fn srgb3(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(to_srgb(c.x), to_srgb(c.y), to_srgb(c.z));
}

// `emission`: the light straight sRGB RGBA `c` gives off, linear and premultiplied.
fn emission(c: vec4<f32>) -> vec3<f32> {
    let a = clamp(c.a, 0.0, 1.0);
    let lin = lin3(c.rgb);
    let tint = p.r[6].x;
    let t = p.r[6].y;
    let col = p.r[8].xyz;
    let source = u32(p.r[5].x);
    if source == 0u {
        let lum = 0.2126 * lin.x + 0.7152 * lin.y + 0.0722 * lin.z;
        return a * lum * (lin * (1.0 - tint) + col * tint);
    }
    var e = vec3<f32>(0.0);
    if source == 1u {
        e = a * (lin * (1.0 - t) + col * t);
    } else {
        let th = p.r[6].z;
        let knee = p.r[6].w;
        let br = max3(lin);
        var soft = clamp(br - th + knee, 0.0, 2.0 * knee);
        soft = soft * soft / (4.0 * knee);
        let k = max(soft, br - th) / max(br, 1e-4);
        let bp = lin * max(k, 0.0);
        let m = max3(bp);
        e = a * (bp * (1.0 - t) + m * col * t);
    }
    if p.r[5].y < 0.5 {
        return e;
    }
    let lum = 0.2126 * e.x + 0.7152 * e.y + 0.0722 * e.z;
    return lum * (p.r[9].xyz * (1.0 - tint) + col * tint);
}

// Each pixel's light over the source region (the target is the whole source texture).
@fragment
fn fs_emit(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    var at = pos.xy;
    if p.r[2].w > 0.5 {
        // Reads past the extent repeat its nearest pixel (`Image::read_clamped`).
        let origin = p.r[0].xy;
        let doc = clamp(origin + pos.xy, p.r[3].xy + 0.5, p.r[3].zw - 0.5);
        at = doc - origin;
    }
    return vec4<f32>(emission(textureLoad(src, vec2<i32>(at), 0)), 0.0);
}

// One box pass of the finest level's blur (`box_line_n`: index clamped at the ends).
@fragment
fn fs_box(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let r = i32(p.r[4].x);
    let down = p.r[4].y > 0.5;
    let d = vec2<i32>(textureDimensions(light).xy);
    let at = vec2<i32>(pos.xy);
    var acc = vec3<f32>(0.0);
    for (var k = -r; k <= r; k++) {
        var q = at;
        if down {
            q.y = clamp(at.y + k, 0, d.y - 1);
        } else {
            q.x = clamp(at.x + k, 0, d.x - 1);
        }
        acc += textureLoad(light, q, 0).rgb;
    }
    return vec4<f32>(acc / f32(2 * r + 1), 0.0);
}

fn whiten(c: vec3<f32>) -> vec3<f32> {
    let m = max3(c);
    if m <= 1.0 {
        return c;
    }
    let t = 1.0 - exp(-(m - 1.0) * 0.8);
    return c / m * (1.0 - t) + t;
}

fn light_up(c: vec4<f32>, l: vec3<f32>, over: bool) -> vec4<f32> {
    let a = clamp(c.a, 0.0, 1.0);
    let base = lin3(c.rgb);
    if over {
        let pm = base * a + l;
        let alpha = max(a, min(max3(pm), 1.0));
        if alpha <= 1e-6 {
            return c;
        }
        return vec4<f32>(srgb3(whiten(pm / alpha)), alpha);
    }
    let la = min(max3(l), 1.0);
    let out = a + la * (1.0 - a);
    if out <= 1e-6 {
        return c;
    }
    var lc = vec3<f32>(0.0);
    if la > 1e-6 {
        lc = whiten(l / la);
    }
    return vec4<f32>(srgb3((base * a + lc * la * (1.0 - a)) / out), out);
}

fn mist(c: vec4<f32>, l0: vec3<f32>) -> vec4<f32> {
    let a = clamp(c.a, 0.0, 1.0);
    let base = lin3(c.rgb);
    let l = clamp(l0, vec3<f32>(0.0), vec3<f32>(1.0));
    let la = max3(l);
    let alpha = a + la * (1.0 - a);
    if alpha <= 1e-6 {
        return c;
    }
    let pm = base * a;
    return vec4<f32>(srgb3((pm + l - pm * l) / alpha), alpha);
}

@fragment
fn fs_glow(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let c = src_at(pos.xy);
    let doc = p.r[0].xy + pos.xy;
    if !in_area(doc) {
        return c;
    }
    let fine = textureLoad(light, vec2<i32>(pos.xy + p.r[2].xy), 0).rgb;
    var wide = vec3<f32>(0.0);
    if p.r[7].x > 0.5 {
        wide = guide_rgb(doc);
    }
    let l = p.r[4].w * (p.r[4].z * fine + wide);
    if max3(l) < 1e-5 {
        return c;
    }
    if p.r[5].z > 0.5 {
        return mist(c, l);
    }
    return light_up(c, l, p.r[5].w > 0.5);
}

// ---------------------------------------------------------------- Lens Flare (hr_flare.rs)
// A flare is 11 rows of `recs` (see `flare_rows` in hr_light_fx.rs), a ghost 3 rows of `ghosts`.

fn star_at(offset: u32, n: u32, x: f32, y: f32) -> vec3<f32> {
    let half = f32(n / 2u);
    let r = length(vec2<f32>(x, y)) / half;
    if r >= 1.0 {
        return vec3<f32>(0.0);
    }
    let fade = (1.0 - r) * (1.0 - r);
    let fx = x + half;
    let fy = y + half;
    let x0 = floor(fx);
    let y0 = floor(fy);
    let tx = fx - x0;
    let ty = fy - y0;
    let a = star_texel(offset, n, i32(x0), i32(y0));
    let b = star_texel(offset, n, i32(x0) + 1, i32(y0));
    let c = star_texel(offset, n, i32(x0), i32(y0) + 1);
    let d = star_texel(offset, n, i32(x0) + 1, i32(y0) + 1);
    return ((a * (1.0 - tx) + b * tx) * (1.0 - ty) + (c * (1.0 - tx) + d * tx) * ty) * fade;
}

fn star_texel(offset: u32, n: u32, x: i32, y: i32) -> vec3<f32> {
    if x < 0 || y < 0 || x >= i32(n) || y >= i32(n) {
        return vec3<f32>(0.0);
    }
    let i = offset + (u32(y) * n + u32(x)) * 3u;
    return vec3<f32>(stars[i], stars[i + 1u], stars[i + 2u]);
}

// `shade`: the light of flare `f` at pixel centre `q`.
fn shade(f: u32, q: vec2<f32>) -> vec3<f32> {
    let b = f * 11u;
    let r0 = recs[b];
    let r1 = recs[b + 1u];
    let r2 = recs[b + 2u];
    let r3 = recs[b + 3u];
    let r4 = recs[b + 4u];
    let r5 = recs[b + 5u];
    let r6 = recs[b + 6u];
    let r7 = recs[b + 7u];
    let r8 = recs[b + 8u];
    let r9 = recs[b + 9u];
    let r10 = recs[b + 10u];
    let c = r0.xy;
    let u = r0.z;
    let gain = r0.w;
    let fcos = r1.x;
    let fsin = r1.y;
    let glow = r1.z;
    let core = r1.w;
    let core_r = r2.x;
    let stretch = r2.y;
    let rays = r2.z;
    let ray_sharp = r2.w;
    let streak = r3.x;
    let soft = r3.y;
    let halo = r3.z;
    let chroma = r3.w;
    let tint = r4.xyz;
    let sides = r4.w;
    let streak_rgb = r5.xyz;
    let roundness = r5.w;
    let aspect = r6.x;
    let reach = r6.y;
    let short = r6.z;
    let origin = r7.xy;
    var acc = vec3<f32>(0.0);
    var dx = q.x - c.x;
    var dy = q.y - c.y;
    if abs(stretch - 1.0) > 1e-4 {
        let along = (dx * fcos + dy * fsin) / stretch;
        let perp = -dx * fsin + dy * fcos;
        dx = along * fcos - perp * fsin;
        dy = along * fsin + perp * fcos;
    }
    let d = length(vec2<f32>(dx, dy));
    if glow > 0.0 {
        let w = d / (u * (0.5 + 1.0 * glow));
        let g = exp(-d / (u * (0.05 + 0.18 * glow))) * 1.4 * glow + exp(-w * w) * 0.1 * glow;
        acc += tint * g * gain;
    }
    if r9.x > 0.0 {
        let spread = r9.z;
        let ds = d / spread;
        let lit = exp(-ds * ds) * 0.8 + exp(-d / (spread * 0.35)) * 0.4;
        if lit > 2e-3 {
            let v = dirt(bitcast<u32>(r9.w), (q.x - origin.x) / short, (q.y - origin.y) / short, r9.y, bitcast<u32>(r10.x), 1.0 / short);
            acc += tint * v * lit * r9.x * 0.7 * gain;
        }
    }
    if d < reach {
        if core > 0.0 {
            let dc = d / max(core_r, 1e-3);
            let cv = exp(-dc * dc);
            if cv > 1e-4 {
                acc += vec3<f32>(3.0 * cv * core * gain);
            }
        }
        if r8.x > 0.0 {
            let lx = dx * fcos + dy * fsin;
            let ly = -dx * fsin + dy * fcos;
            let n = bitcast<u32>(r8.z);
            let k = f32(n / 2u) / max(r8.y, 1e-3);
            let v = star_at(bitcast<u32>(r8.w), n, lx * k, ly * k);
            acc += v * (0.5 + 0.5 * tint) * r8.x * 1.6 * gain;
        }
        if rays > 0.0 && d > 1e-3 {
            let theta = atan2(dy, dx) - atan2(fsin, fcos);
            let n = rays;
            let star = pow(max(abs(cos(theta * n * 0.5)), 1e-30), ray_sharp);
            let nn = max(u32(n), 1u);
            let idx = u32(floor(rem_euclid(theta, TAU) * n / TAU + 0.5)) % nn;
            let len = u * (0.2 + 0.9 * fhash(idx + 7u) * fhash(idx + 31u));
            let fade = exp(-pow(d / len, 1.4));
            let near = exp(-(d / (0.12 * u)));
            let wide = pow(max(abs(cos(theta * n * 0.5)), 1e-30), ray_sharp * 0.15) * near;
            acc += tint * (0.7 * star * fade + 0.25 * wide) * gain;
        }
        if halo > 0.0 {
            let rr = 1.15 * u;
            let w = u * (0.025 + 0.12 * soft);
            // All three channels at once: DirectX refuses a vector written by index in a loop.
            let rk = rr * (1.0 + chroma * 0.09 * RGB_STEP);
            let e = (vec3<f32>(d) - rk) / w;
            let ring = exp(-e * e) * 0.32 * halo;
            acc += ring * (0.55 + 0.45 * tint) * gain;
        }
    }
    if streak > 0.0 {
        let along = dx * fcos + dy * fsin;
        let perp = -dx * fsin + dy * fcos;
        let w = u * (0.006 + 0.02 * soft);
        if abs(perp) < w * 30.0 {
            let len = u * (0.3 + 7.0 * streak);
            let e1 = perp / w;
            let e2 = perp / (w * 8.0);
            let e3 = perp / (w * 0.4);
            let thin = exp(-e1 * e1) * exp(-abs(along) / len);
            let wide = exp(-e2 * e2) * exp(-abs(along) / (len * 0.45)) * 0.18;
            let hot = exp(-e3 * e3) * exp(-abs(along) / (len * 0.25)) * 0.8;
            acc += streak_rgb * (thin + wide + hot) * 1.1 * sqrt(streak) * gain;
        }
    }
    let first = bitcast<u32>(r7.z);
    let count = bitcast<u32>(r7.w);
    let edge = 0.04 + 0.5 * soft;
    for (var gi = 0u; gi < count; gi++) {
        let g0 = ghosts[(first + gi) * 3u];
        let grgb = ghosts[(first + gi) * 3u + 1u].xyz;
        let g2 = ghosts[(first + gi) * 3u + 2u];
        let gr = g0.z;
        let qx = q.x - g0.x;
        let qy = q.y - g0.y;
        let lx = (qx * fcos + qy * fsin) / aspect;
        let ly = -qx * fsin + qy * fcos;
        let r = length(vec2<f32>(lx, ly));
        if r > gr * (1.6 + chroma * 0.2) {
            continue;
        }
        var shape = 1.0;
        if sides >= 3.0 {
            let seg = TAU / sides;
            let a = rem_euclid(atan2(ly, lx), seg) - seg * 0.5;
            let poly = cos(seg * 0.5) / cos(a);
            shape = poly + (1.0 - poly) * roundness;
        }
        let gseed = bitcast<u32>(g2.x);
        let tex = 0.7 + 0.6 * fbm(lx / gr * 1.7 + f32(gseed) * 3.1, ly / gr * 1.7, gseed, bitcast<u32>(g2.y));
        let s = 1.0 + chroma * 0.08 * RGB_STEP;
        let t = vec3<f32>(r) / (gr * s * shape);
        let b = (t - (1.0 - edge)) / max(edge, 1e-3);
        let body = (1.0 - vec3<f32>(smooth01(b.x), smooth01(b.y), smooth01(b.z))) * (0.55 + 0.45 * t * t);
        let e = (t - 1.0) / (0.05 + edge * 0.5);
        let rim = exp(-e * e) * 0.5;
        acc += grgb * (0.8 * body * tex + rim) * gain;
    }
    return acc;
}

@fragment
fn fs_flare(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let c = src_at(pos.xy);
    let doc = p.r[0].xy + pos.xy;
    if !in_area(doc) {
        return c;
    }
    var l = vec3<f32>(0.0);
    let n = u32(p.r[2].z);
    for (var f = 0u; f < n; f++) {
        l += shade(f, doc);
    }
    if p.r[7].y > 0.5 {
        l += guide_rgb(doc);
    }
    // Soft clip: strong light reaches white without a hard edge.
    let a = select(vec3<f32>(0.0), 1.0 - exp(-l), l > vec3<f32>(0.0));
    let la = max3(a);
    if la <= 1e-5 {
        return c;
    }
    let alpha = clamp(c.a, 0.0, 1.0);
    let out_a = alpha + la * (1.0 - alpha);
    if out_a <= 1e-6 {
        return c;
    }
    let screened = c.rgb + a * max(1.0 - c.rgb, vec3<f32>(0.0));
    let own = a / la;
    return vec4<f32>((screened * alpha + own * la * (1.0 - alpha)) / out_a, out_a);
}
