// Shared by every piece of enclosure art. Each one defines
//
//     fn paint(p: vec2f) -> Ink
//
// where `p` is in millimetres from the middle of the face, y pointing down, and
// `HALF` is half the size of the face. Colours are linear.

// Texels per millimetre. Not a constant, so that one program paints at any size.
@group(1) @binding(0) var<uniform> DENSITY: f32;

struct Ink {
    color: vec3f,
    // 0 leaves the bare finish, 1 hides it.
    cover: f32,
    // Light it gives off while the pedal is on.
    glow: vec3f,
    // Relief from 0 to 1, about half a millimetre.
    height: f32,
    // 0 is paint, 1 polished metal in the ink's colour.
    foil: f32,
    rough: f32,
}

fn ink(color: vec3f) -> Ink {
    return Ink(color, 1.0, vec3f(0.0), 0.5, 0.0, 0.35);
}

// Lays `top` over `under` where `amount` is one.
fn over(under: Ink, top: Ink, amount: f32) -> Ink {
    let a = clamp(amount, 0.0, 1.0);
    return Ink(
        mix(under.color, top.color, a), mix(under.cover, top.cover, a),
        mix(under.glow, top.glow, a), mix(under.height, top.height, a),
        mix(under.foil, top.foil, a), mix(under.rough, top.rough, a),
    );
}

const PI: f32 = 3.14159265;
const TAU: f32 = 6.2831853;

// sRGB hex to linear.
fn hex(c: u32) -> vec3f {
    let v = vec3f(f32((c >> 16u) & 255u), f32((c >> 8u) & 255u), f32(c & 255u)) / 255.0;
    return select(pow((v + 0.055) / 1.055, vec3f(2.4)), v / 12.92, v <= vec3f(0.04045));
}

fn rot(a: f32) -> mat2x2f {
    return mat2x2f(cos(a), sin(a), -sin(a), cos(a));
}

fn hash1(n: f32) -> f32 {
    return fract(sin(n * 127.1) * 43758.547);
}

fn hash21(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn hash22(p: vec2f) -> vec2f {
    var q = fract(vec3f(p.xyx) * vec3f(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}

fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return mix(
        mix(hash21(i), hash21(i + vec2f(1.0, 0.0)), u.x),
        mix(hash21(i + vec2f(0.0, 1.0)), hash21(i + vec2f(1.0, 1.0)), u.x), u.y);
}

// Layers of finer and finer noise, from 0 to 1.
fn fbm(p: vec2f, octaves: i32) -> f32 {
    var q = p;
    var sum = 0.0;
    var gain = 0.5;
    var total = 0.0;
    for (var i = 0; i < octaves; i++) {
        sum += gain * noise(q);
        total += gain;
        gain *= 0.5;
        q = rot(0.6) * q * 2.03 + 17.3;
    }
    return sum / total;
}

fn ridged(p: vec2f, octaves: i32) -> f32 {
    var q = p;
    var sum = 0.0;
    var gain = 0.5;
    var total = 0.0;
    for (var i = 0; i < octaves; i++) {
        let n = 1.0 - abs(noise(q) * 2.0 - 1.0);
        sum += gain * n * n;
        total += gain;
        gain *= 0.5;
        q = rot(0.7) * q * 2.05 + 11.7;
    }
    return sum / total;
}

// Distances to the nearest and second nearest scattered point.
fn cells(p: vec2f) -> vec2f {
    let i = floor(p);
    var near = vec2f(9.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = i + vec2f(f32(x), f32(y));
            let d = distance(p, c + hash22(c));
            if d < near.x {
                near = vec2f(d, near.x);
            } else if d < near.y {
                near.y = d;
            }
        }
    }
    return near;
}

fn box(p: vec2f, half: vec2f, radius: f32) -> f32 {
    let q = abs(p) - half + radius;
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

fn segment(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let ab = b - a;
    return distance(p, a + ab * clamp(dot(p - a, ab) / dot(ab, ab), 0.0, 1.0));
}

// 1 inside a shape of distance `d`, with edges one texel wide.
fn fill(d: f32) -> f32 {
    return clamp(0.5 - d * DENSITY, 0.0, 1.0);
}

fn line(d: f32, width: f32) -> f32 {
    return fill(abs(d) - 0.5 * width);
}

// Metal of this colour.
fn plated(color: vec3f, height: f32, rough: f32) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.height = height;
    out.rough = rough;
    return out;
}

// The place of a knob at `p` = 0: a dark well with a metal rim, a scale, and a tab
// for its name that is `half` as wide as the name.
fn knob_well(under: Ink, p: vec2f, radius: f32, half: f32, dark: vec3f, rim: vec3f) -> Ink {
    let r = length(p);
    let tab = box(p - vec2f(0.0, radius + 4.8), vec2f(half, 2.6), 2.6);
    let shape = min(r - radius - 2.4, tab);
    var out = under;
    // It is let into the picture, which darkens towards it.
    let shade = mix(0.45, 1.0, smoothstep(0.0, 3.5, shape));
    out.color *= shade;
    out.glow *= shade;
    var well = ink(dark);
    well.height = 0.25;
    out = over(out, well, fill(shape));
    out = over(out, plated(rim, 0.85, 0.2), line(shape, 0.5));
    let a = atan2(p.x, -p.y) / (PI / 6.0);
    let near = floor(a + 0.5);
    let off = abs(a - near) * (PI / 6.0) * r;
    let mark = max(off - 0.2, abs(r - radius - 1.25) - 0.55);
    return over(out, plated(rim, 0.8, 0.2), fill(mark) * step(abs(near), 5.1));
}

struct Painted {
    @location(0) color: vec4f,
    @location(1) light: vec4f,
    @location(2) metal: vec2f,
}

fn pack(i: Ink) -> Painted {
    return Painted(vec4f(i.color, i.cover), vec4f(i.glow, i.height), vec2f(i.foil, i.rough));
}

@vertex
fn vs_canvas(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_canvas(@builtin(position) at: vec4f) -> Painted {
    // Nine samples per texel keep the finest lines smooth.
    var sum = Painted(vec4f(0.0), vec4f(0.0), vec2f(0.0));
    for (var k = 0; k < 9; k++) {
        let o = (vec2f(f32(k % 3), f32(k / 3)) - 1.0) / 3.0;
        let s = pack(paint((at.xy + o) / DENSITY - HALF));
        sum.color += clamp(s.color, vec4f(0.0), vec4f(1.0)) / 9.0;
        sum.light += clamp(s.light, vec4f(0.0), vec4f(1.0)) / 9.0;
        sum.metal += clamp(s.metal, vec2f(0.0), vec2f(1.0)) / 9.0;
    }
    return sum;
}

@group(0) @binding(0) var above_color: texture_2d<f32>;
@group(0) @binding(1) var above_light: texture_2d<f32>;
@group(0) @binding(2) var above_metal: texture_2d<f32>;

@fragment
fn fs_halve(@builtin(position) at: vec4f) -> Painted {
    let last = vec2i(textureDimensions(above_color)) - 1;
    var sum = Painted(vec4f(0.0), vec4f(0.0), vec2f(0.0));
    for (var k = 0; k < 4; k++) {
        let p = min(vec2i(at.xy) * 2 + vec2i(k & 1, k >> 1u), last);
        sum.color += 0.25 * textureLoad(above_color, p, 0);
        sum.light += 0.25 * textureLoad(above_light, p, 0);
        sum.metal += 0.25 * textureLoad(above_metal, p, 0).rg;
    }
    return sum;
}
