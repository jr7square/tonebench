// The board itself, and soft light and shadow lying on flat surfaces.

@vertex
fn vs_board(in: Instance) -> @builtin(position) vec4f {
    // Left, top, right and bottom pixel edges of a piece of board.
    let p = mix(in.a.xy, in.a.zw, 0.5 + 0.5 * corner(in.vertex));
    return to_clip(from_pixel(p));
}

// Cable shadows, at half the picture's resolution.
@group(1) @binding(0) var cable_shadows: texture_2d<f32>;

// Width of a tow, a flat ribbon of carbon fibres, in millimetres.
const TOW: f32 = 2.4;

// Carbon fibre in a 2x2 twill under clear lacquer: every tow passes over two
// others and under two, one place further along in each row.
@fragment
fn fs_board(@builtin(position) pixel_position: vec4f) -> @location(0) vec4f {
    let screen = from_pixel(pixel_position.xy);
    let p = screen - vec2f(0.0, frame.lean * frame.plane);
    let pixel = 1.0 / frame.pixels_per_mm;
    let q = p / TOW;
    let cell = floor(q);
    let at = q - cell;
    let turn = cell.x + cell.y;
    let phase = turn - 4.0 * floor(turn * 0.25);
    let upright = phase < 2.0;
    // Place along the visible part of the tow and across it, from -1 to 1.
    let second = phase - 2.0 * floor(phase * 0.5);
    let along = second + select(at.x, at.y, upright) - 1.0;
    let across = 2.0 * select(at.y, at.x, upright) - 1.0;
    let id = select(cell.y + 0.5, cell.x, upright);

    // Fades to an even grey before the weave gets too fine to draw.
    let fine = smoothstep(0.45, 0.15, pixel / TOW);
    let threads = clamp(1.4 - pixel * 3.5, 0.0, 1.0);
    let strand = detail_at(select(p.yx, p, upright) * vec2f(1.0, 0.06) + id * 3.7, GRAIN, 40.0, pixel).y - 0.5;
    // Tows lie flat in the middle, and dive at both ends and at their sides.
    let dive = along * along * along * along;
    let side = across * across * across * across;
    let sheen = select(0.975, 1.025, upright) * (1.0 - 0.04 * dive) * (1.0 - 0.05 * side);
    let tone = mix(0.98, sheen * (1.0 + 0.05 * strand * threads), fine);
    let albedo = vec3f(0.0190, 0.0205, 0.0228) * tone;
    let slope = vec2f(across * 0.005, along * 0.008) * fine;
    let n = normalize(vec3f(select(slope.yx, slope, upright), 1.0));

    let shadow_uv = pixel_position.xy * 0.5 / vec2f(textureDimensions(cable_shadows));
    let open = 1.0 - textureSampleLevel(cable_shadows, clamped, shadow_uv, 0.0).r;
    // Transparency marks what `lamp_on_table` in `post.wgsl` applies to.
    return vec4f(table(albedo, n, vec2f(0.0), 1.0) * open, 0.0);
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
