// Enclosures, raised plates and recessed panels.

const RECESS: i32 = 2;

struct Body {
    @builtin(position) clip: vec4f,
    @location(0) ray: vec3f,
    @location(1) @interpolate(flat) origin: vec3f,
    @location(2) @interpolate(flat) half: vec4f,
    @location(3) @interpolate(flat) shape: vec4f,
    @location(4) @interpolate(flat) color: vec4f,
    @location(5) @interpolate(flat) x_axis: vec3f,
    @location(6) @interpolate(flat) y_axis: vec3f,
    @location(7) @interpolate(flat) z_axis: vec3f,
    @location(8) @interpolate(flat) misc: vec4f,
}

struct Bounds {
    low: vec2f,
    high: vec2f,
}

// Screen rectangle, relative to the item, of a box in item space.
fn screen_bounds(axes: mat3x3f, center: vec3f, half: vec3f) -> Bounds {
    var low = vec2f(1e6);
    var high = vec2f(-1e6);
    for (var i = 0u; i < 8u; i++) {
        let s = vec3f(f32(i & 1u), f32((i >> 1u) & 1u), f32(i >> 2u)) * 2.0 - 1.0;
        let p = project(axes * (center + half * s));
        low = min(low, p);
        high = max(high, p);
    }
    return Bounds(low, high);
}

@vertex
fn vs_body(in: Instance) -> Body {
    return place_body(in);
}

// Artwork: colour and cover, light and height, foil and roughness.
@group(1) @binding(0) var art_color: texture_2d<f32>;
@group(1) @binding(1) var art_light: texture_2d<f32>;
@group(1) @binding(2) var art_metal: texture_2d<f32>;

@vertex
fn vs_art(in: Instance) -> Body {
    var centred = in;
    centred.c.x = 0.0;
    var out = place_body(centred);
    out.shape.z = in.c.x;
    return out;
}

struct Print {
    color: vec4f,
    glow: vec3f,
    slope: vec2f,
    metal: vec2f,
}

const RELIEF: f32 = 0.55;

@fragment
fn fs_art(in: Body) -> @location(0) vec4f {
    let dir = normalize(in.ray);
    let p = in.origin + dir * ((in.half.w - in.origin.z) / dir.z);
    let size = vec2f(textureDimensions(art_color));
    let full = 2.0 * in.half.xy;
    let uv = p.xy / full + 0.5;
    let texel = full.x / size.x;
    let lod = log2(max(in.misc.x / texel, 1.0));
    let step = max(in.misc.x, texel);
    let light = textureSampleLevel(art_light, clamped, uv, lod);
    let across = textureSampleLevel(art_light, clamped, uv + vec2f(step / full.x, 0.0), lod).a
        - textureSampleLevel(art_light, clamped, uv - vec2f(step / full.x, 0.0), lod).a;
    let down = textureSampleLevel(art_light, clamped, uv + vec2f(0.0, step / full.y), lod).a
        - textureSampleLevel(art_light, clamped, uv - vec2f(0.0, step / full.y), lod).a;
    let print = Print(
        textureSampleLevel(art_color, clamped, uv, lod),
        light.rgb * in.shape.z,
        vec2f(across, down) * RELIEF / (2.0 * step),
        textureSampleLevel(art_metal, clamped, uv, lod).rg,
    );
    return enclosure(in, print);
}

@fragment
fn fs_body(in: Body) -> @location(0) vec4f {
    return enclosure(in, Print(vec4f(0.0), vec3f(0.0), vec2f(0.0), vec2f(0.0)));
}

fn place_body(in: Instance) -> Body {
    let axes = tilt_matrix(in.b.xy);
    let scale = lift_scale(in.a.z);
    let pixel = 1.0 / (frame.pixels_per_mm * scale);
    let z = in.b.z + 0.5 * (in.d.x + in.d.y);
    let half = vec3f(in.c.zw, 0.5 * (in.d.y - in.d.x));
    let bounds = screen_bounds(axes, vec3f(in.c.xy, z), half);
    let s = corner(in.vertex);
    let p = mix(bounds.low, bounds.high, 0.5 + 0.5 * s) + s * 1.5 * pixel;

    var out: Body;
    out.clip = to_clip(in.a.xy + p * scale);
    let eye = eye_point();
    let back = transpose(axes);
    out.ray = back * (vec3f(p, 0.0) - eye);
    out.origin = back * eye - vec3f(in.c.xy, in.b.z);
    out.half = vec4f(in.c.zw, in.d.xy);
    out.shape = vec4f(in.d.z, in.d.w, 0.0, 0.0);
    out.color = in.e;
    out.x_axis = axes[0];
    out.y_axis = axes[1];
    out.z_axis = axes[2];
    out.misc = vec4f(pixel, in.a.w, in.b.w, in.a.z);
    return out;
}

fn enclosure(in: Body, print: Print) -> vec4f {
    let dir = normalize(in.ray);
    let axes = mat3x3f(in.x_axis, in.y_axis, in.z_axis);
    let view = -(axes * dir);
    let pixel = in.misc.x;
    let mode = i32(in.misc.z);
    let half = in.half.xy;
    let bottom = in.half.z;
    let top = in.half.w;
    let radius = in.shape.x;
    let round = in.shape.y;
    let kind = i32(in.color.w);
    var p = in.origin + dir * ((top - in.origin.z) / dir.z);
    var d = rounded_rect(p.xy, half, radius);

    if mode == RECESS {
        let cover = clamp(0.5 - d.x / pixel, 0.0, 1.0);
        if cover <= 0.0 {
            discard;
        }
        return recess(in, p, dir, d, view, axes) * cover;
    }

    var n = vec3f(0.0, 0.0, 1.0);
    var cover = 1.0;
    if d.x > -round {
        // Newton steps on a convex distance never pass the surface.
        var nearest = 1e3;
        for (var i = 0; i < 9; i++) {
            let q = vec2f(d.x, p.z - top) + round;
            let o = max(q, vec2f(0.0));
            let l = length(o);
            let e = l + min(max(q.x, q.y), 0.0) - round;
            if l > 0.0 {
                n = vec3f(d.yz * o.x, o.y) / l;
            }
            nearest = min(nearest, e);
            let approach = -dot(n, dir);
            if e < 0.02 * pixel || approach < 0.02 || p.z < bottom {
                break;
            }
            p += dir * e / approach;
            d = rounded_rect(p.xy, half, radius);
        }
        // The bottom edge recedes, so a pixel there spans several millimetres.
        cover = clamp(1.0 - nearest / pixel, 0.0, 1.0)
            * clamp(1.0 + (p.z - bottom) * frame.lean / pixel, 0.0, 1.0);
        if cover <= 0.0 {
            discard;
        }
        n = normalize(n);
    }

    // Flat texture coordinates, wrapping down whichever side this is.
    var uv = p.xy;
    var u_axis = vec3f(1.0, 0.0, 0.0);
    var v_axis = vec3f(0.0, 1.0, 0.0);
    if n.z < 0.6 {
        if abs(n.y) > abs(n.x) {
            uv = vec2f(p.x, half.y - p.z);
            v_axis = vec3f(0.0, 0.0, -1.0);
        } else {
            uv = vec2f(half.x - p.z, p.y);
            u_axis = vec3f(0.0, 0.0, -1.0);
        }
    }
    var coat = coating(kind, in.color.rgb, uv, pixel, in.misc.y, axes * u_axis, axes * v_axis);
    var open = coat.open;
    // The art ends where the edge turns down to the sides.
    let on_top = print.color.a * smoothstep(0.55, 0.85, n.z);
    if on_top > 0.0 {
        let paint = surface(print.color.rgb * mix(1.0, 1.15, print.metal.x), print.metal.x, print.metal.y);
        coat.surface.albedo = mix(coat.surface.albedo, paint.albedo, on_top);
        coat.surface.metal = mix(coat.surface.metal, paint.metal, on_top);
        coat.surface.rough = mix(coat.surface.rough, paint.rough, on_top);
        coat.surface.coat = mix(coat.surface.coat, 0.9 * (1.0 - print.metal.x), on_top);
        coat.surface.coat_rough = mix(coat.surface.coat_rough, 0.10, on_top);
        // Paint evens out what is below it.
        let through = select(0.0, 0.25, kind <= FLAKE);
        coat.bump = mix(coat.bump, coat.bump * through + print.slope, on_top);
        open = mix(open, 1.0, on_top);
    }

    if mode == 0 {
        // Handling polishes the edges and corners, and chips a few spots.
        if kind <= FLAKE && round > 0.0 {
            let exposure = 1.0 - smoothstep(0.0, 0.33, abs(n.z - 0.62));
            let corners = smoothstep(-radius * 1.4, 0.0, max(abs(p.x) - half.x, abs(p.y) - half.y))
                * smoothstep(-radius * 4.0, 0.0, min(abs(p.x) - half.x, abs(p.y) - half.y));
            let rub = detail_at(uv + in.misc.y * 50.0, GRAIN, 60.0, pixel);
            let chip = smoothstep(0.90 - 0.28 * corners, 0.94 - 0.28 * corners,
                rub.x * 0.75 + rub.z * 0.35) * exposure;
            coat.surface.albedo = mix(coat.surface.albedo * (1.0 + 0.35 * exposure), vec3f(0.46, 0.45, 0.43), chip);
            coat.surface.metal = mix(coat.surface.metal, 0.4, chip);
            coat.surface.coat *= 1.0 - chip;
        }
        // Base plate seam, and darkness near the board.
        let above = p.z - bottom;
        let seam = 1.0 - smoothstep(0.12, 0.12 + max(pixel, 0.12), abs(above - 2.2));
        open *= (1.0 - 0.8 * seam * step(n.z, 0.5))
            * mix(smoothstep(-6.0, 26.0, above + in.misc.w), 1.0, max(n.z, 0.0));
    }

    let bumped = normalize(n - (u_axis * coat.bump.x + v_axis * coat.bump.y));
    return vec4f(shade(coat.surface, axes * bumped, axes * normalize(mix(n, bumped, 0.12)), view, 1.0, open)
        + print.glow * max(print.glow.r, max(print.glow.g, print.glow.b)) * 8.0 * smoothstep(0.55, 0.85, n.z), 1.0) * cover;
}

fn recess(in: Body, entry: vec3f, dir: vec3f, rim: vec3f, view: vec3f, axes: mat3x3f) -> vec4f {
    let pixel = in.misc.x;
    let half = in.half.xy;
    let radius = in.shape.x;
    let depth = -in.half.z;
    let light = transpose(axes) * frame.light;
    let p = entry - dir * (depth / dir.z);
    let d = rounded_rect(p.xy, half, radius);
    let onto_light = rounded_rect(p.xy + light.xy / light.z * depth, half, radius).x;
    let softness = 0.12 + 0.3 * depth;
    let lit = smoothstep(softness, -softness, onto_light);
    let coat = coating(i32(in.color.w), in.color.rgb, p.xy, pixel, in.misc.y, axes[0], axes[1]);
    let bumped = normalize(vec3f(-coat.bump, 1.0));
    let corner_shade = 1.0 - 0.6 * exp(min(d.x, 0.0) / (0.6 * depth + 0.1));
    let floor_color = shade(coat.surface, axes * bumped, axes[2], view, lit, coat.open * corner_shade);
    // The wall is visible where the ray leaves the opening before the floor.
    let wall = clamp(0.5 + d.x / pixel, 0.0, 1.0);
    let wall_n = axes * normalize(vec3f(-d.yz, 0.25));
    let wall_color = shade(surface(in.color.rgb * 0.5, 0.0, 0.5), wall_n, wall_n, view, 0.7, 0.45);
    // Bright lip where the edge turns to the light.
    let lip = exp(-pow((rim.x + 0.16) / 0.16, 2.0)) * clamp(0.16 / pixel, 0.0, 1.0);
    let catch_light = max(dot(-rim.yz, normalize(light.xy)), 0.0);
    return vec4f(mix(floor_color, wall_color, wall) + frame.key * 0.10 * lip * catch_light, 1.0);
}
