// Shared by every board shader: frame constants, projection, light and
// materials. Lengths are millimetres; colours are linear.

struct Frame {
    center: vec2f,
    half_size: vec2f,
    pixels_per_mm: f32,
    // Horizontal shift per millimetre of depth: the camera leans towards the player.
    lean: f32,
    eye: f32,
    // Height that appears exactly at its board position.
    plane: f32,
    light: vec3f,
    rays: f32,
    key: vec3f,
    taps: f32,
    ambient: vec3f,
    pad0: f32,
    light_u: vec3f,
    pad1: f32,
    light_v: vec3f,
    pad2: f32,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var detail: texture_2d_array<f32>;
@group(0) @binding(2) var tiled: sampler;
@group(0) @binding(3) var glyphs: texture_2d<f32>;
@group(0) @binding(4) var clamped: sampler;

// The meaning of `a` to `e` depends on the entry point; see `build.rs`.
struct Instance {
    @builtin(vertex_index) vertex: u32,
    @location(0) a: vec4f,
    @location(1) b: vec4f,
    @location(2) c: vec4f,
    @location(3) d: vec4f,
    @location(4) e: vec4f,
}

const PEBBLE: i32 = 1;
const GRAIN: i32 = 2;
const DETAIL_TEXELS: f32 = 512.0;

fn corner(vertex: u32) -> vec2f {
    return vec2f(f32(vertex & 1u), f32(vertex >> 1u)) * 2.0 - 1.0;
}

fn to_clip(board: vec2f) -> vec4f {
    let p = (board - frame.center) / frame.half_size;
    return vec4f(p.x, -p.y, 0.0, 1.0);
}

fn from_pixel(pixel: vec2f) -> vec2f {
    return frame.center - frame.half_size + pixel / frame.pixels_per_mm;
}

// Item axes in the world. Positive tilt.x raises the left edge, tilt.y the top.
fn tilt_matrix(tilt: vec2f) -> mat3x3f {
    let s = sin(tilt);
    let c = cos(tilt);
    return mat3x3f(
        vec3f(c.x, 0.0, -s.x),
        vec3f(-s.x * s.y, c.y, -c.x * s.y),
        vec3f(s.x * c.y, s.y, c.x * c.y),
    );
}

fn eye_point() -> vec3f {
    return vec3f(0.0, frame.lean * frame.eye, frame.eye);
}

fn lift_scale(lift: f32) -> f32 {
    return frame.eye / (frame.eye - lift);
}

// Projects an offset from an item's centre onto the plane of its face.
fn project(w: vec3f) -> vec2f {
    return w.xy + (w.xy - eye_point().xy) * w.z / (frame.eye - w.z);
}

fn hash2(p: vec2f) -> vec4f {
    var q = fract(vec4f(p.xyxy) * vec4f(0.1031, 0.1030, 0.0973, 0.1099));
    q += dot(q, q.wzxy + 33.33);
    return fract((q.xxyz + q.yzzw) * q.zywx);
}

// Distance to a rounded rectangle, and its gradient.
fn rounded_rect(p: vec2f, half: vec2f, radius: f32) -> vec3f {
    let s = select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0));
    let q = abs(p) - half + radius;
    if q.x > 0.0 && q.y > 0.0 {
        let l = length(q);
        return vec3f(l - radius, s * q / l);
    }
    if q.x > q.y {
        return vec3f(q.x - radius, s.x, 0.0);
    }
    return vec3f(q.y - radius, 0.0, s.y);
}

fn detail_at(uv: vec2f, layer: i32, tile: f32, pixel: f32) -> vec4f {
    let lod = log2(max(pixel * DETAIL_TEXELS / tile, 1.0));
    return textureSampleLevel(detail, tiled, uv / tile, layer, lod);
}

// ---------------------------------------------------------------- environment

fn edge(x: f32) -> f32 {
    return 0.5 * x / sqrt(1.0 + x * x);
}

// Rectangular light seen in direction `d`, blurred without losing energy.
fn panel(d: vec3f, n: vec3f, u: vec3f, v: vec3f, half: vec2f, blur: f32) -> f32 {
    let c = dot(d, n);
    if c < 0.05 {
        return 0.0;
    }
    let p = vec2f(dot(d, u), dot(d, v)) / c;
    let x = edge((p.x + half.x) / blur) - edge((p.x - half.x) / blur);
    let y = edge((p.y + half.y) / blur) - edge((p.y - half.y) / blur);
    return x * y * smoothstep(0.05, 0.35, c);
}

fn blur_of(rough: f32) -> f32 {
    return 0.025 + 1.5 * rough * rough + 0.25 * rough;
}

// The softbox that also casts the shadows.
fn key_reflection(d: vec3f, rough: f32) -> vec3f {
    return frame.key * 4.2
        * panel(d, frame.light, frame.light_u, frame.light_v, vec2f(0.34, 0.46), blur_of(rough));
}

// Everything else in the studio: a dim ceiling, an overhead strip and a blue light low on
// the player's right.
fn room_reflection(d: vec3f, rough: f32) -> vec3f {
    let blur = blur_of(rough);
    let floor_color = vec3f(0.045, 0.032, 0.026);
    let ceiling = frame.ambient * mix(0.25, 0.75, smoothstep(0.1, 1.0, d.z));
    var c = mix(floor_color, ceiling, smoothstep(-0.12 - blur, 0.12 + blur, d.z));
    c += frame.ambient * 4.0
        * panel(d, vec3f(0.1961, -0.2942, 0.9354), vec3f(0.9786, 0.1101, -0.1705),
            vec3f(-0.0528, 0.9494, 0.3097), vec2f(0.75, 0.10), blur);
    c += frame.ambient * vec3f(2.6, 4.6, 10.0)
        * panel(d, vec3f(0.7845, 0.3922, 0.4804), vec3f(-0.4472, 0.8944, 0.0),
            vec3f(-0.4297, -0.2148, 0.8771), vec2f(0.9, 0.16), blur);
    return c;
}

// ------------------------------------------------------------------- surfaces

struct Surface {
    albedo: vec3f,
    metal: f32,
    rough: f32,
    // Strength and roughness of a clear layer on top.
    coat: f32,
    coat_rough: f32,
    // Softness of the light-to-dark transition, for translucent plastic.
    wrap: f32,
    // Direction in which fine grooves scatter reflections, and how far.
    spread: vec3f,
}

fn surface(albedo: vec3f, metal: f32, rough: f32) -> Surface {
    return Surface(albedo, metal, rough, 0.0, 0.1, 0.0, vec3f(0.0));
}

// `lit` is how much of the key light arrives, `open` how much of the room.
fn shade(s: Surface, n: vec3f, coat_n: vec3f, v: vec3f, lit: f32, open: f32) -> vec3f {
    let facing = dot(n, frame.light);
    let soft = (facing + s.wrap) / (1.0 + s.wrap);
    let direct = 0.5 * (soft + sqrt(soft * soft + 0.012));
    let sky = mix(0.3, 1.0, 0.5 + 0.5 * n.z);
    var c = s.albedo * (1.0 - s.metal)
        * (frame.key * direct * lit + frame.ambient * sky * open);

    let f0 = mix(vec3f(0.04), s.albedo, s.metal);
    let grazing = pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 5.0);
    let f = f0 + (max(vec3f(1.0 - s.rough), f0) - f0) * grazing;
    let key_lit = mix(0.15, 1.0, lit);
    var spec = vec3f(0.0);
    if dot(s.spread, s.spread) > 0.0 {
        let taps = i32(frame.taps);
        var total = 0.0;
        for (var i = -taps; i <= taps; i++) {
            let x = f32(i) / f32(taps);
            let w = exp(-2.2 * x * x);
            let r = reflect(-v, normalize(n + s.spread * x * 1.6));
            spec += w * (room_reflection(r, s.rough) * open + key_reflection(r, s.rough) * key_lit);
            total += w;
        }
        spec /= total;
    } else {
        let r = reflect(-v, n);
        spec = room_reflection(r, s.rough) * open + key_reflection(r, s.rough) * key_lit;
    }
    c += spec * f;

    if s.coat > 0.0 {
        let r = reflect(-v, coat_n);
        let coat_f = s.coat * (0.04 + 0.96 * pow(1.0 - clamp(dot(coat_n, v), 0.0, 1.0), 5.0));
        c = c * (1.0 - coat_f)
            + coat_f * (room_reflection(r, s.coat_rough) * open
                + key_reflection(r, s.coat_rough) * key_lit);
    }
    return c;
}

// The lacquered table under a lamp of which `pool` arrives, seen `across` from the
// middle of the view.
fn table(albedo: vec3f, n: vec3f, across: vec2f, pool: f32) -> vec3f {
    let view = normalize(vec3f(-across * 0.34 + vec2f(0.0, frame.lean), 1.0));
    let room = 0.4 + 0.6 * pool;
    // Lacquer and fibres reflect about equally widely, so one reflection serves both.
    let r = reflect(-view, n);
    let gloss = 0.068 + 0.9 * pow(1.0 - clamp(dot(n, view), 0.0, 1.0), 5.0);
    return albedo * (frame.key * dot(n, frame.light) * pool + frame.ambient * room)
        + gloss * (room_reflection(r, 0.47) * room + key_reflection(r, 0.47) * mix(0.15, 1.0, pool));
}

// ------------------------------------------------------------------- finishes

const POWDER: i32 = 0;
const FLAKE: i32 = 1;
const BRUSHED: i32 = 2;
const TOLEX: i32 = 3;
const CLOTH: i32 = 4;

struct Coated {
    surface: Surface,
    // Slope to add to the normal along the surface's two axes.
    bump: vec2f,
    open: f32,
}

// Random facets standing in for metal flakes, never smaller than a pixel.
fn flakes(p: vec2f, cell: f32, seed: f32) -> vec4f {
    let q = p / cell;
    let skew = floor(q + (q.x + q.y) * 0.366);
    let f = q - skew + (skew.x + skew.y) * 0.2113;
    let upper = select(0.0, 0.5, f.x > f.y);
    return hash2(skew + vec2f(upper, seed));
}

// Material at `p` millimetres. `u` and `v` are the surface axes in the world.
fn coating(kind: i32, color: vec3f, p: vec2f, pixel: f32, seed: f32, u: vec3f, v: vec3f) -> Coated {
    var out: Coated;
    out.open = 1.0;
    let q = p + vec2f(seed * 37.0, seed * 71.0);
    if kind == POWDER {
        let peel = detail_at(q, 0, 30.0, pixel);
        let cloud = detail_at(q, GRAIN, 230.0, pixel).x;
        out.bump = (peel.xy - 0.5) * 0.36;
        out.surface = surface(color * (0.93 + 0.14 * cloud) * (0.94 + 0.12 * peel.z), 0.0, 0.42);
        out.surface.coat = 0.9;
        out.surface.coat_rough = 0.22;
    } else if kind == FLAKE {
        let level = log2(max(pixel * 1.1 / 0.14, 1.0));
        let cell = 0.14 * exp2(floor(level));
        let a = flakes(q, cell, 0.0);
        let b = flakes(q, cell * 2.0, 7.0);
        let f = mix(a, b, fract(level));
        // A pixel covering many flakes sees their average, with rare sparks.
        let many = 1.0 / (1.0 + 0.55 * level);
        out.bump = (f.xy - 0.5) * 0.42 * many;
        out.surface = surface(color * (0.95 + (0.5 * f.z - 0.25) * many), 0.62, 0.36);
        let spark = smoothstep(0.965, 1.0, f.w);
        out.surface.albedo += (color * 2.5 + 0.25) * spark;
        out.bump += (f.yz - 0.5) * 0.9 * spark;
        out.surface.coat = 1.0;
        out.surface.coat_rough = 0.06;
    } else if kind == BRUSHED {
        let a = detail_at(q, GRAIN, 90.0, pixel);
        let b = detail_at(q.xy * vec2f(1.0, 1.7) + 13.0, GRAIN, 61.0, pixel * 1.7);
        let streak = a.y * 0.5 + b.y * 0.5;
        out.bump = vec2f(0.0, (streak - 0.5) * 0.24);
        // Some diffuse light keeps the metal's colour where it reflects nothing.
        out.surface = surface(color * (0.76 + 0.48 * streak), 0.42, 0.2);
        out.surface.spread = v * 0.34;
    } else if kind == TOLEX {
        let t = detail_at(q, PEBBLE, 34.0, pixel);
        let cloud = detail_at(q, GRAIN, 190.0, pixel).x;
        out.bump = (t.xy - 0.5) * 2.2;
        let raised = smoothstep(0.15, 0.6, t.z);
        out.surface = surface(color * mix(0.35, 1.0, raised) * (0.85 + 0.3 * cloud), 0.0, 0.36);
        out.open = mix(0.35, 1.0, raised);
    } else {
        // Plain weave: each cell shows either the warp or the weft on top.
        let period = 1.1;
        let w = q / period;
        let id = floor(w);
        let f = fract(w) - 0.5;
        let over = (i32(id.x) + i32(id.y)) % 2 == 0;
        let along = select(f.y, f.x, over);
        let across = select(f.x, f.y, over);
        let sharp = clamp(1.6 - pixel / period * 3.2, 0.0, 1.0);
        let thread = hash2(select(vec2f(id.x, 3.0), vec2f(5.0, id.y), over));
        let fleck = hash2(id + 91.0);
        let crown = sqrt(max(1.0 - 3.4 * across * across, 0.0)) * (1.0 - 1.5 * along * along);
        let slope = vec2f(along * 0.7, across * 2.0) * sharp;
        out.bump = select(slope.yx, slope.xy, over);
        let dye = 0.72 + 0.35 * thread.x + 0.5 * step(0.86, fleck.y) - 0.2 * step(0.8, fleck.x);
        let depth = mix(0.62, 0.25 + 0.75 * crown, sharp);
        out.surface = surface(color * dye * depth, 0.0, 0.6);
        out.open = depth;
    }
    return out;
}
