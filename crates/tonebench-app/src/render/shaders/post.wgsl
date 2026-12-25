// Combines layers and turns light into display values.

struct Post {
    // Part of the source that was drawn, and the last texel centre.
    used: vec2f,
    limit: vec2f,
    encode: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
}

@group(1) @binding(0) var source: texture_2d<f32>;
@group(1) @binding(1) var smooth_sampler: sampler;
@group(1) @binding(2) var<uniform> post: Post;

struct Screen {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) opacity: f32,
}

@vertex
fn vs_screen(@builtin(vertex_index) vertex: u32, @location(0) a: vec4f) -> Screen {
    let p = vec2f(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return Screen(vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), p, a.x);
}

struct Lit {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) lamp: vec3f,
}

// The lamp hangs over the upper left, so its pool of light on the board fades
// across the view. It stays there when the board scrolls, which is why it is
// not part of the picture. This is how much brighter or darker it makes wood.
// A blue lamp behind the lower right corner fills in where the first one fades.
fn lamp_on_wood(uv: vec2f) -> vec3f {
    let across = (uv * 2.0 - 1.0) * frame.half_size / max(frame.half_size.x, frame.half_size.y);
    let from_lamp = across + vec2f(0.30, 0.28);
    let pool = exp(-1.1 * dot(from_lamp, from_lamp));
    let average = vec3f(0.024, 0.020, 0.019);
    let up = vec3f(0.0, 0.0, 1.0);
    let from_blue = across - vec2f(0.95, 0.62);
    let blue = vec3f(0.10, 0.42, 1.65) * exp(-1.5 * dot(from_blue, from_blue));
    let from_red = across - vec2f(-0.95, 0.75);
    let red = vec3f(1.05, 0.16, 0.42) * 0.8 * exp(-2.2 * dot(from_red, from_red));
    return wood(average, up, across, pool) / wood(average, up, vec2f(0.0), 1.0) * vec3f(1.12, 1.0, 0.86)
        + blue + red;
}

// A grid of `GRID` tiles, each its own strip, because the lamp needs only a few samples.
const GRID: vec2u = vec2u(24u, 12u);

@vertex
fn vs_present(@builtin(vertex_index) vertex: u32, @builtin(instance_index) tile: u32) -> Lit {
    let at = vec2u(tile % GRID.x, tile / GRID.x) + vec2u(vertex & 1u, vertex >> 1u);
    let uv = vec2f(at) / vec2f(GRID);
    return Lit(vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv, lamp_on_wood(uv));
}

fn read(uv: vec2f) -> vec4f {
    return textureSampleLevel(source, smooth_sampler, min(uv * post.used, post.limit), 0.0);
}

@fragment
fn fs_layer(in: Screen) -> @location(0) vec4f {
    return read(in.uv) * in.opacity;
}

// Khronos PBR Neutral: keeps hues while rolling off highlights.
// https://github.com/KhronosGroup/ToneMapping (Apache-2.0)
fn tone_map(light: vec3f) -> vec3f {
    let start = 0.8 - 0.04;
    let x = min(light.r, min(light.g, light.b));
    let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
    var c = light - offset;
    let peak = max(c.r, max(c.g, c.b));
    if peak < start {
        return c;
    }
    let d = 1.0 - start;
    let new_peak = 1.0 - d * d / (peak + d - start);
    c *= new_peak / peak;
    let g = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
    return mix(c, vec3f(new_peak), g);
}

// A face lit by the default light comes out close to its own colour.
const EXPOSURE: f32 = 0.60;

fn noise(p: vec2f) -> f32 {
    // Interleaved gradient noise (Jimenez 2014).
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715))));
}

@fragment
fn fs_present(in: Lit) -> @location(0) vec4f {
    let q = in.uv - 0.5;
    let vignette = 1.0 - 0.55 * dot(q, q);
    let drawn = max(read(in.uv), vec4f(0.0));
    let light = drawn.rgb * mix(in.lamp, vec3f(1.0), min(drawn.a, 1.0));
    let linear = clamp(tone_map(light * vignette * EXPOSURE), vec3f(0.0), vec3f(1.0));
    let encoded = select(1.055 * pow(linear, vec3f(1.0 / 2.4)) - 0.055, linear * 12.92, linear <= vec3f(0.0031308));
    // Dither in display values so dark gradients do not band.
    let shown = encoded + (noise(in.clip.xy) - 0.5) / 255.0;
    if post.encode > 0.5 {
        return vec4f(shown, 1.0);
    }
    let c = max(shown, vec3f(0.0));
    return vec4f(select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045)), 1.0);
}
