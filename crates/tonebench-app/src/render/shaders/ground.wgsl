// The board itself, and soft light and shadow lying on flat surfaces.

@vertex
fn vs_board(in: Instance) -> @builtin(position) vec4f {
    // Left, top, right and bottom pixel edges of a piece of board.
    let p = mix(in.a.xy, in.a.zw, 0.5 + 0.5 * corner(in.vertex));
    return to_clip(from_pixel(p));
}

// Cable shadows, at half the picture's resolution.
@group(1) @binding(0) var cable_shadows: texture_2d<f32>;

// Black stained and oiled wood in wide boards running across.
@fragment
fn fs_board(@builtin(position) pixel_position: vec4f) -> @location(0) vec4f {
    let screen = from_pixel(pixel_position.xy);
    let p = screen - vec2f(0.0, frame.lean * frame.plane);
    let pixel = 1.0 / frame.pixels_per_mm;
    let width = 118.0;
    let row = floor(p.y / width);
    let within = p.y - row * width;
    let plank = hash2(vec2f(row, 17.0));
    let q = vec2f(p.x + plank.x * 900.0, p.y + plank.y * 400.0);

    // Growth rings cut at a shallow angle: long, nearly parallel, never closed.
    let bend = detail_at(vec2f(q.x * 0.045, q.y * 0.30), GRAIN, 190.0, pixel).x;
    let warp = detail_at(vec2f(q.x * 0.10, q.y * 0.8) + 70.0, GRAIN, 120.0, pixel).z;
    let ring = q.y * 0.17 + bend * 9.0 + warp * 0.9;
    let f = fract(ring);
    // They darken slowly and end abruptly.
    let late = smoothstep(0.0, 0.85, f) * (1.0 - smoothstep(0.85, 1.0, f)) * (0.45 + 0.75 * warp);
    let coarse = detail_at(vec2f(q.x * 0.5, q.y), GRAIN, 80.0, pixel);
    let fine = detail_at(vec2f(q.x * 0.45, q.y) + 31.0, GRAIN, 33.0, pixel);
    let fibre = mix(coarse, fine, 0.5);
    let pore = smoothstep(0.60, 0.80, fibre.y);

    var albedo = mix(vec3f(0.036, 0.031, 0.030), vec3f(0.012, 0.0095, 0.009), clamp(late, 0.0, 1.0));
    albedo *= 0.72 + 0.5 * plank.z;
    albedo *= 1.12 - 0.35 * fibre.y;
    albedo *= 1.0 - 0.45 * pore;
    albedo *= 0.8 + 0.4 * warp;

    let edge_distance = min(within, width - within);
    let bevel = exp(-edge_distance / 0.7) * select(-1.0, 1.0, within > 0.5 * width);
    let gap = clamp((0.55 - edge_distance) / max(pixel, 0.2) + 0.5, 0.0, 1.0) * clamp(1.1 / pixel, 0.0, 1.0);
    let n = normalize(vec3f(0.0, (fibre.y - 0.5) * 0.10 + pore * 0.03 + bevel * 0.5, 1.0));

    let shadow_uv = pixel_position.xy * 0.5 / vec2f(textureDimensions(cable_shadows));
    let open = 1.0 - textureSampleLevel(cable_shadows, clamped, shadow_uv, 0.0).r;
    // Transparency marks what `lamp_on_wood` in `post.wgsl` applies to.
    return vec4f(wood(albedo, n, vec2f(0.0), 1.0) * open * (1.0 - 0.9 * gap), 0.0);
}

struct Flat {
    @builtin(position) clip: vec4f,
    @location(0) p: vec2f,
    @location(1) @interpolate(flat) frame_info: vec4f,
    @location(2) @interpolate(flat) place: vec4f,
    @location(3) @interpolate(flat) shape: vec4f,
    @location(4) @interpolate(flat) extra: vec4f,
    // Displacement of a shadow per millimetre of height.
    @location(5) @interpolate(flat) slope: vec2f,
}

// A rectangle lying in an item's plane at height b.z, `reach` beyond its shape.
fn flat_quad(in: Instance, tilt: vec2f, low: vec2f, high: vec2f) -> Flat {
    return flat_point(in, tilt, mix(low, high, 0.5 + 0.5 * corner(in.vertex)));
}

fn flat_point(in: Instance, tilt: vec2f, p: vec2f) -> Flat {
    let axes = tilt_matrix(tilt);
    var out: Flat;
    out.clip = to_clip(in.a.xy + project(axes * vec3f(p, in.b.z)) * lift_scale(in.a.z));
    out.p = p;
    out.frame_info = in.b;
    out.place = in.c;
    out.shape = in.d;
    out.extra = in.e;
    let light = transpose(axes) * frame.light;
    out.slope = light.xy / light.z;
    return out;
}

const PENUMBRA: f32 = 0.30;

@vertex
fn vs_shadow(in: Instance) -> Flat {
    // On the board the plane is level and only the caster leans.
    let on_board = in.b.w > 0.5;
    let tilt = select(in.b.xy, vec2f(0.0), on_board);
    let light = transpose(tilt_matrix(tilt)) * frame.light;
    let top = in.d.y + in.d.z + select(0.0, 12.0, on_board && dot(in.b.xy, in.b.xy) > 0.0);
    let cast_by = -light.xy / light.z * top;
    // The shadow proper, and the darkness all around the foot.
    let blur = vec2f(1.0 + PENUMBRA * top);
    let around = vec2f(select(1.4 + 0.63 * min(in.d.z, 8.0), 20.0 + 1.2 * in.d.y, on_board));
    let half = in.c.zw;
    let low = in.c.xy - half - max(around, blur - cast_by);
    let high = in.c.xy + half + max(around, blur + cast_by);
    // A frame of eight triangles around the part that the caster hides. The
    // hole is given on screen. If nothing is hidden, it shrinks to a point.
    let hole = max(-in.e.xy, vec2f(0.0));
    let depth = in.b.z / (frame.eye - in.b.z);
    let side = array(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0));
    let s = side[(in.vertex >> 1u) & 3u];
    let edge_of_hole = (hole * s + eye_point().xy * depth) / (1.0 + depth);
    let inner = select(0.5 * (low + high), edge_of_hole, hole.x > 0.0);
    let outer = mix(low, high, 0.5 + 0.5 * s);
    return flat_point(in, tilt, select(inner, outer, (in.vertex & 1u) == 0u));
}

@fragment
fn fs_shadow(in: Flat) -> @location(0) vec4f {
    let half = in.place.zw;
    let radius = in.shape.x;
    let height = in.shape.z;
    let q = in.p - in.place.xy;
    let on_board = in.frame_info.w > 0.5;
    var gap = in.shape.y;
    if on_board {
        gap = max(gap - dot(in.frame_info.xy, clamp(q, -half, half)), 0.0);
    }
    // At this height the caster blocks the light best.
    var h: f32;
    if min(half.x, half.y) <= radius && half.x == half.y {
        h = clamp(-dot(q, in.slope) / dot(in.slope, in.slope), gap, gap + height);
    } else {
        // It is convex, so bisection finds the place.
        var low = gap;
        var high = gap + height;
        for (var i = 0; i < 6; i++) {
            h = 0.5 * (low + high);
            if dot(rounded_rect(q + in.slope * h, half, radius).yz, in.slope) > 0.0 {
                high = h;
            } else {
                low = h;
            }
        }
        h = 0.5 * (low + high);
    }
    let d = rounded_rect(q + in.slope * h, half, radius).x;
    let w = 0.25 + PENUMBRA * h;
    // Wide casters keep a dark core; narrow ones wash out with distance.
    let core = clamp(min(half.x, half.y) / w, 0.0, 1.0);
    var dark = smoothstep(w, -w, d) * mix(0.35, 1.0, core) * in.shape.w;

    // Room light blocked close to the caster.
    let near = rounded_rect(q, half, radius).x;
    let spread = select(0.35 * min(height, 8.0) * 0.4 + 0.3, 5.0 + 0.55 * gap, on_board);
    let contact = in.extra.w / (1.0 + 0.09 * gap) * exp(-max(near, 0.0) / spread);
    dark = 1.0 - (1.0 - dark) * (1.0 - contact);

    // Stay on the surface that receives the shadow.
    if in.extra.x > 0.0 {
        dark *= smoothstep(0.3, -0.9, rounded_rect(in.p, in.extra.xy, in.extra.z).x);
    }
    return vec4f(0.0, 0.0, 0.0, dark);
}

@vertex
fn vs_glow(in: Instance) -> Flat {
    return flat_quad(in, in.b.xy, in.c.xy - in.c.zw, in.c.xy + in.c.zw);
}

// Added light: 0 is an LED on the enclosure, 1 its bloom in the lens of the
// camera, 2 the cue around a highlighted control.
@fragment
fn fs_glow(in: Flat) -> @location(0) vec4f {
    let q = in.p - in.place.xy;
    let r = length(q);
    let radius = in.shape.x;
    let window = clamp(1.0 - r * r / (in.place.z * in.place.z), 0.0, 1.0);
    let kind = i32(in.frame_info.w);
    var c = vec3f(0.0);
    if kind == 0 {
        let x = r / radius;
        c = in.extra.rgb * window * window / pow(1.0 + 0.32 * x * x, 1.5);
    } else if kind == 1 {
        let x = r / radius;
        c = in.extra.rgb * window * window * (0.30 / (1.0 + x * x) + 0.05 / (1.0 + 0.12 * x * x));
    } else {
        let d = rounded_rect(q, vec2f(radius), in.extra.w * radius).x;
        let pixel = 1.0 / frame.pixels_per_mm;
        let line = clamp(0.5 + (0.32 - abs(d - 1.1)) / max(pixel, 0.05), 0.0, 1.0);
        c = in.extra.rgb * (0.85 * line + 0.38 * exp(-max(d - 1.1, 0.0) / 1.5) * smoothstep(-0.6, 1.1, d)
            * smoothstep(1.0, 0.6, r / in.place.z));
    }
    if in.shape.y > 0.0 {
        c *= smoothstep(0.2, -1.4, rounded_rect(in.p, in.shape.yz, in.shape.w).x);
    }
    return vec4f(c, 0.0);
}
