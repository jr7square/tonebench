// Fills the tiling detail textures once at start-up.

@group(0) @binding(0) var source: texture_2d<f32>;

struct Texel {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(flat) layer: u32,
}

@vertex
fn vs_bake(@builtin(vertex_index) vertex: u32, @builtin(instance_index) layer: u32) -> Texel {
    let p = vec2f(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return Texel(vec4f(p * 2.0 - 1.0, 0.0, 1.0), layer);
}

fn random(p: vec2i, salt: u32) -> vec2f {
    var h = u32(p.x) * 0x8da6b343u + u32(p.y) * 0xd8163841u + salt * 0xcb1ab31fu;
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    h ^= h >> 15u;
    return vec2f(f32(h & 0xffffu), f32(h >> 16u)) / 65535.0;
}

fn wrap(p: vec2i, period: vec2i) -> vec2i {
    return (p % period + period) % period;
}

// Smooth noise that repeats every `period` cells across the tile.
fn value(uv: vec2f, period: vec2i, salt: u32) -> f32 {
    let p = uv * vec2f(period);
    let i = vec2i(floor(p));
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = random(wrap(i, period), salt).x;
    let b = random(wrap(i + vec2i(1, 0), period), salt).x;
    let c = random(wrap(i + vec2i(0, 1), period), salt).x;
    let d = random(wrap(i + vec2i(1, 1), period), salt).x;
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// Like `value`, but from random slopes, which hides the grid.
fn gradient(uv: vec2f, period: vec2i, salt: u32) -> f32 {
    let p = uv * vec2f(period);
    let i = vec2i(floor(p));
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var d: array<f32, 4>;
    for (var k = 0; k < 4; k++) {
        let c = vec2i(k & 1, k >> 1u);
        let angle = 6.2831853 * random(wrap(i + c, period), salt).x;
        d[k] = dot(vec2f(cos(angle), sin(angle)), f - vec2f(c));
    }
    return 0.5 + 0.75 * mix(mix(d[0], d[1], u.x), mix(d[2], d[3], u.x), u.y);
}

fn layered(uv: vec2f, period: vec2i, octaves: i32, salt: u32) -> f32 {
    var sum = 0.0;
    var gain = 0.5;
    var size = period;
    for (var i = 0; i < octaves; i++) {
        sum += gain * gradient(uv, size, salt + u32(i) * 7u);
        gain *= 0.5;
        size *= 2;
    }
    return sum / (1.0 - 2.0 * gain);
}

// Distances to the nearest two scattered points.
fn cells(uv: vec2f, period: i32, salt: u32) -> vec2f {
    let p = uv * f32(period);
    let i = vec2i(floor(p));
    var near = vec2f(9.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = i + vec2i(x, y);
            let d = distance(p, vec2f(c) + 0.15 + 0.7 * random(wrap(c, vec2i(period)), salt));
            if d < near.x {
                near = vec2f(d, near.x);
            } else if d < near.y {
                near.y = d;
            }
        }
    }
    return near;
}

fn relief(uv: vec2f, layer: u32) -> f32 {
    if layer == 0u {
        return 0.6 * gradient(uv, vec2i(72), 1u) + 0.4 * gradient(uv, vec2i(131), 2u);
    }
    // Leather-like pebbles with creases between them.
    let bent = uv + 0.012 * vec2f(value(uv, vec2i(12), 5u), value(uv, vec2i(12), 6u));
    let c = cells(bent, 26, 3u);
    let pebble = smoothstep(0.0, 0.42, c.y - c.x);
    return 0.82 * pebble + 0.18 * gradient(uv, vec2i(110), 4u);
}

@fragment
fn fs_bake(in: Texel) -> @location(0) vec4f {
    let size = 512.0;
    let uv = in.clip.xy / size;
    if in.layer == 2u {
        return vec4f(
            clamp((layered(uv, vec2i(3), 6, 11u) - 0.5) * 1.9 + 0.5, 0.0, 1.0),
            clamp((0.5 * gradient(uv, vec2i(5, 230), 12u) + 0.5 * gradient(uv, vec2i(13, 151), 13u) - 0.5) * 2.0 + 0.5, 0.0, 1.0),
            clamp((layered(uv, vec2i(7), 5, 14u) - 0.5) * 1.9 + 0.5, 0.0, 1.0),
            random(vec2i(in.clip.xy), 15u).x,
        );
    }
    let e = 1.0 / size;
    let h = relief(uv, in.layer);
    let slope = vec2f(relief(uv + vec2f(e, 0.0), in.layer), relief(uv + vec2f(0.0, e), in.layer)) - h;
    return vec4f(clamp(slope * 2.2 + 0.5, vec2f(0.0), vec2f(1.0)), h, 1.0);
}

@fragment
fn fs_halve(in: Texel) -> @location(0) vec4f {
    let p = vec2i(in.clip.xy) * 2;
    return 0.25 * (textureLoad(source, p, 0) + textureLoad(source, p + vec2i(1, 0), 0)
        + textureLoad(source, p + vec2i(0, 1), 0) + textureLoad(source, p + vec2i(1, 1), 0));
}
