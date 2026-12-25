// Knobs, switches, lamps, screws and jacks: small solids traced per pixel.
// Inside the shader they are measured in units of their radius.

const FLUTED: i32 = 0;
const BAKELITE: i32 = 1;
const TURNED: i32 = 2;
const CREAM: i32 = 3;
const FOOTSWITCH: i32 = 4;
const LED: i32 = 5;
const SCREW: i32 = 6;
const JACK: i32 = 7;
const TOGGLE: i32 = 8;
const ANODIZED: i32 = 9;
const JEWEL: i32 = 10;
const POINTER: i32 = 11;
const CAPPED: i32 = 12;

struct PartIn {
    @builtin(position) clip: vec4f,
    @location(0) ray: vec3f,
    @location(1) @interpolate(flat) origin: vec3f,
    @location(2) @interpolate(flat) box_center: vec3f,
    @location(3) @interpolate(flat) box_half: vec3f,
    @location(4) @interpolate(flat) color: vec4f,
    @location(5) @interpolate(flat) x_axis: vec3f,
    @location(6) @interpolate(flat) y_axis: vec3f,
    @location(7) @interpolate(flat) z_axis: vec3f,
    // Radius, pixel size, kind, seed.
    @location(8) @interpolate(flat) misc: vec4f,
    // Press or brightness, highlight.
    @location(9) @interpolate(flat) state: vec2f,
}

@vertex
fn vs_part(in: Instance) -> PartIn {
    let axes = tilt_matrix(in.b.xy);
    let scale = lift_scale(in.a.z);
    let pixel = 1.0 / (frame.pixels_per_mm * scale);
    let kind = i32(in.b.w);
    let center = vec3f(in.c.xy, in.b.z);
    let box_center = vec3f(0.0, 0.0, 0.5 * (in.d.x + in.d.y));
    let box_half = vec3f(in.c.zw, 0.5 * (in.d.y - in.d.x));
    let bounds = screen_bounds(axes, center + box_center, box_half);
    let s = corner(in.vertex);
    let p = mix(bounds.low, bounds.high, 0.5 + 0.5 * s) + s * 1.5 * pixel;

    // Part axes in item space: turned about z, or lying on the side for jacks.
    let turn = in.d.z;
    var local = mat3x3f(
        vec3f(cos(turn), sin(turn), 0.0),
        vec3f(-sin(turn), cos(turn), 0.0),
        vec3f(0.0, 0.0, 1.0),
    );
    if kind == JACK {
        local = mat3x3f(vec3f(0.0, 1.0, 0.0), vec3f(0.0, 0.0, 1.0), vec3f(turn, 0.0, 0.0));
    }
    let world = axes * local;
    let back = transpose(world);
    let eye = eye_point();

    var out: PartIn;
    out.clip = to_clip(in.a.xy + p * scale);
    out.ray = back * (vec3f(p, 0.0) - eye);
    out.origin = back * eye - transpose(local) * center;
    out.box_center = box_center;
    out.box_half = box_half;
    if kind == JACK {
        out.box_center = vec3f(0.0);
        out.box_half = vec3f(in.c.w, box_half.z, in.c.z);
    }
    out.color = vec4f(in.e.rgb, 0.0);
    out.x_axis = world[0];
    out.y_axis = world[1];
    out.z_axis = world[2];
    out.misc = vec4f(in.e.w, pixel, in.b.w, in.a.w);
    out.state = vec2f(in.d.w, 0.0);
    return out;
}

// Upright cylinder of radius r0 at z0 and r1 at z1 with rounded edges.
fn turned(r: f32, z: f32, r0: f32, r1: f32, z0: f32, z1: f32, round: f32) -> f32 {
    let edge_r = mix(r0, r1, clamp((z - z0) / (z1 - z0), 0.0, 1.0));
    let q = vec2f(r - edge_r, abs(z - 0.5 * (z0 + z1)) - 0.5 * (z1 - z0)) + round;
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - round;
}

// Ripple around a circle: 2^doublings waves, without trigonometry.
fn squared(z: vec2f) -> vec2f {
    return vec2f(z.x * z.x - z.y * z.y, 2.0 * z.x * z.y);
}

fn wave(p: vec2f, r: f32, doublings: i32) -> f32 {
    var z = p / max(r, 1e-4);
    for (var i = 0; i < doublings; i++) {
        z = squared(z);
    }
    return 0.5 + 0.5 * z.x;
}

fn hexagon(p: vec2f, apothem: f32) -> f32 {
    let q = abs(p);
    return max(q.x * 0.8660254 + q.y * 0.5, q.y) - apothem;
}

fn smooth_union(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

// Distance to a cone with balls of radius r0 and r1 at its ends, along +z.
fn bat(p: vec3f, r0: f32, r1: f32, length_: f32) -> f32 {
    let b = (r0 - r1) / length_;
    let a = sqrt(1.0 - b * b);
    let q = vec2f(length(p.xy), p.z);
    let k = dot(q, vec2f(-b, a));
    if k < 0.0 {
        return length(q) - r0;
    }
    if k > a * length_ {
        return length(q - vec2f(0.0, length_)) - r1;
    }
    return dot(q, vec2f(a, b)) - r0;
}

// A point seen from a toggle's lever, whose axis is z. It leans in y, more so
// towards the player, because the view from there shortens that side.
fn on_lever(p: vec3f, lean: f32) -> vec3f {
    let angle = 0.62 * lean - 0.15;
    let c = cos(angle);
    let s = sin(angle);
    let q = p - vec3f(0.0, 0.0, 0.36);
    return vec3f(q.x, q.y * c + q.z * s, q.z * c - q.y * s);
}

fn plunger_height(state: f32) -> f32 {
    return 1.95 - 0.62 * clamp(state, 0.0, 1.0);
}

fn distance_to(kind: i32, p: vec3f, state: f32) -> f32 {
    let r = length(p.xy);
    switch kind {
        case 0: {
            let scallop = wave(p.xy, r, 4);
            let flute = 0.075 * scallop * scallop * (1.0 - smoothstep(1.12, 1.22, p.z));
            let grip = turned(r + flute, p.z, 0.90, 0.82, 0.0, 1.25, 0.07);
            let dish = 2.6 - length(p - vec3f(0.0, 0.0, 3.76));
            return min(max(grip, dish), turned(r, p.z, 1.0, 0.96, 0.0, 0.15, 0.05)) * 0.92;
        }
        case 1: {
            let skirt = turned(r, p.z, 1.0, 0.90, 0.0, 0.22, 0.07);
            let cap = turned(r, p.z, 0.78, 0.64, 0.0, 1.15, 0.09);
            return smooth_union(skirt, cap, 0.22) * 0.95;
        }
        case 2, 9: {
            let band = smoothstep(0.18, 0.24, p.z) * (1.0 - smoothstep(0.92, 0.98, p.z));
            let knurl = 0.022 * wave(p.xy, r, 6) * band;
            let grip = turned(r + knurl, p.z, 0.98, 0.98, 0.0, 1.15, 0.06);
            // Shallow turned recess inside a raised rim.
            return max(grip, -turned(r, p.z, 0.80, 0.84, 1.10, 1.5, 0.02)) * 0.9;
        }
        case 3: {
            // Shallow finger scallops fading out below a domed top.
            let scallop = wave(p.xy, r, 3);
            let lobes = 0.045 * scallop * scallop * smoothstep(0.02, 0.2, p.z) * (1.0 - smoothstep(0.65, 0.95, p.z));
            let grip = turned(r + lobes, p.z, 1.0, 0.84, 0.0, 1.05, 0.16);
            return max(grip, length(p - vec3f(0.0, 0.0, -1.2)) - 2.24) * 0.92;
        }
        case 4: {
            let washer = turned(r, p.z, 1.78, 1.76, 0.0, 0.16, 0.05);
            let nut = max(max(hexagon(p.xy, 1.42), abs(p.z - 0.38) - 0.27),
                r * 0.55 + p.z - 1.47);
            let thread = 0.012 * sin(p.z * 60.0);
            let collar = turned(r + thread, p.z, 1.10, 1.10, 0.0, 1.0, 0.06);
            let top = plunger_height(state);
            let plunger = max(turned(r, p.z, 0.90, 0.90, 0.0, top, 0.20),
                length(p - vec3f(0.0, 0.0, top - 2.6)) - 2.6);
            return min(min(washer, nut), min(collar, plunger)) * 0.95;
        }
        case 5: {
            let bezel = max(turned(r, p.z, 1.50, 1.38, 0.0, 0.42, 0.14), 1.04 - r);
            let lens = length(p - vec3f(0.0, 0.0, -0.12)) - 1.0;
            return min(bezel, lens);
        }
        case 6: {
            let head = max(turned(r, p.z, 1.0, 0.98, -0.1, 0.34, 0.08),
                length(p - vec3f(0.0, 0.0, -1.9)) - 2.24);
            let slot = max(abs(p.y) - 0.13, 0.04 - p.z);
            return max(head, -slot);
        }
        case 8: {
            let washer = turned(r, p.z, 0.64, 0.63, 0.0, 0.08, 0.03);
            let nut = max(max(hexagon(p.xy, 0.50), abs(p.z - 0.19) - 0.12), r * 0.55 + p.z - 0.58);
            let bushing = turned(r, p.z, 0.40, 0.38, 0.0, 0.50, 0.05);
            let lever = bat(on_lever(p, state), 0.15, 0.26, 1.05);
            return min(min(washer, nut), min(bushing, lever)) * 0.95;
        }
        case 10: {
            let knurl = 0.03 * wave(p.xy, r, 5) * smoothstep(0.06, 0.12, p.z);
            let skirt = turned(r + knurl, p.z, 1.0, 0.95, 0.0, 0.62, 0.06);
            // Ten sides, cut twice, under a flat table.
            let turn = 0.62831853;
            let a = (fract(atan2(p.x, -p.y) / turn + 0.5) - 0.5) * turn;
            let side = r * cos(a);
            let b = (fract(atan2(p.x, -p.y) / turn) - 0.5) * turn;
            let cut = r * cos(b);
            let glass = max(max(side * 0.80 + p.z * 0.60 - 1.14, cut * 0.55 + p.z * 0.835 - 1.29),
                max(side - 0.80, p.z - 1.2));
            return min(skirt, glass) * 0.9;
        }
        case 11: {
            let base = turned(r, p.z, 1.0, 0.93, 0.0, 0.34, 0.08);
            // A drop seen from above, wide at the back.
            let q = vec2f(abs(p.x), -p.y - -0.42);
            let slope = 0.27;
            let c = sqrt(1.0 - slope * slope);
            let k = dot(q, vec2f(-slope, c));
            var flat_ = dot(q, vec2f(c, slope)) - 0.47;
            if k < 0.0 {
                flat_ = length(q) - 0.47;
            } else if k > c * 1.30 {
                flat_ = length(q - vec2f(0.0, 1.30)) - 0.12;
            }
            let w = vec2f(flat_ + 0.10 * smoothstep(0.3, 1.1, p.z), abs(p.z - 0.55) - 0.52) + 0.09;
            let head = length(max(w, vec2f(0.0))) + min(max(w.x, w.y), 0.0) - 0.09;
            return smooth_union(base, head, 0.10) * 0.88;
        }
        case 12: {
            let scallop = wave(p.xy, r, 4);
            let flute = 0.06 * scallop * scallop * (1.0 - smoothstep(1.0, 1.08, p.z));
            let grip = turned(r + flute, p.z, 1.0, 0.92, 0.0, 1.08, 0.08);
            let cap = turned(r, p.z, 0.74, 0.70, 1.0, 1.17, 0.05);
            return min(grip, cap) * 0.92;
        }
        default: {
            let washer = turned(r, p.z, 1.0, 1.0, 0.0, 0.16, 0.04);
            let nut = max(max(hexagon(p.yx, 0.82), abs(p.z - 0.33) - 0.18), r * 0.6 + p.z - 1.0);
            let sleeve = turned(r, p.z, 0.62, 0.62, 0.0, 0.78, 0.05);
            return max(min(min(washer, nut), sleeve), 0.46 - r);
        }
    }
}

// Average normal within `size`. It is shorter than one where the surface bends.
fn normal_at(kind: i32, p: vec3f, state: f32, size: f32) -> vec3f {
    let k = vec2f(1.0, -1.0);
    let sum = (k.xyy * distance_to(kind, p + k.xyy * size, state)
        + k.yyx * distance_to(kind, p + k.yyx * size, state)
        + k.yxy * distance_to(kind, p + k.yxy * size, state)
        + k.xxx * distance_to(kind, p + k.xxx * size, state)) / (4.0 * size);
    return sum / max(length(sum), 0.92);
}

// Whether a cylinder of the given radius and height hides the light from `p`.
fn cylinder_shadow(p: vec3f, light: vec3f, radius: f32, height: f32) -> f32 {
    let along = light.xy / light.z;
    let reach = max(height - p.z, 0.0);
    let h = clamp(-dot(p.xy, along) / dot(along, along), 0.0, reach);
    let w = 0.04 + 0.28 * h;
    return smoothstep(-w, w, length(p.xy + along * h) - radius);
}

fn stripe(x: f32, half_width: f32, pixel: f32) -> f32 {
    return clamp(0.5 + (half_width - abs(x)) / pixel, 0.0, 1.0);
}

fn chrome() -> Surface {
    return surface(vec3f(0.80, 0.81, 0.83), 1.0, 0.09);
}

fn shade_part(in: PartIn, kind: i32, p: vec3f, average: vec3f, dir: vec3f, pixel: f32) -> vec3f {
    let normal = normalize(average);
    // An edge thinner than a pixel reflects as widely as a rough surface.
    let bend = 1.0 - min(length(average), 1.0);
    let axes = mat3x3f(in.x_axis, in.y_axis, in.z_axis);
    let light = transpose(axes) * frame.light;
    let view = -(axes * dir);
    let r = length(p.xy);
    let seed = in.misc.w;
    let radius = in.misc.x;
    // Darker towards the base, where the enclosure blocks the room.
    let side = 1.0 - max(normal.z, 0.0);
    var open = mix(1.0, mix(0.3, 1.0, smoothstep(0.0, 0.8, p.z)), side);
    var lit = 1.0;
    var n = normal;
    var s: Surface;
    switch kind {
        case 0: {
            s = surface(vec3f(0.018, 0.018, 0.020), 0.0, 0.34);
            if p.z < 0.2 {
                lit = cylinder_shadow(p, light, 0.84, 1.25);
                open *= mix(0.45, 1.0, smoothstep(0.84, 1.0, r));
            }
            let mark = stripe(p.x, 0.062, pixel) * step(p.y, 0.0)
                * clamp((r - 0.12) / pixel, 0.0, 1.0) * step(0.2, p.z);
            s.albedo = mix(s.albedo, vec3f(0.82, 0.81, 0.77), mark);
        }
        case 1: {
            let swirl = detail_at(p.xy * 9.0 + seed * 40.0, GRAIN, 60.0, pixel * 9.0);
            s = surface(mix(vec3f(0.020, 0.008, 0.005), vec3f(0.060, 0.020, 0.010), swirl.x * swirl.x), 0.0, 0.4);
            s.coat = 1.0;
            s.coat_rough = 0.10;
            if p.z < 0.45 {
                lit = cylinder_shadow(p, light, 0.68, 1.15);
                open *= mix(0.45, 1.0, smoothstep(0.70, 0.95, r));
            }
            let mark = stripe(p.x, 0.055, pixel) * step(p.y, 0.0)
                * clamp((r - 0.08) / pixel, 0.0, 1.0) * step(0.34, p.z);
            s.albedo = mix(s.albedo, vec3f(0.80, 0.76, 0.64), mark);
        }
        case 2, 9: {
            s = surface(select(vec3f(0.78, 0.78, 0.79), in.color.rgb, kind == ANODIZED), 1.0, 0.24);
            if n.z > 0.9 {
                // Concentric tool marks scatter light along the radius.
                let ring = detail_at(vec2f(seed * 20.0, r * radius * 1.6), GRAIN, 60.0, pixel * radius * 1.6).y;
                let radial = vec3f(p.xy / max(r, 0.02), 0.0);
                n = normalize(n + radial * (ring - 0.5) * 0.12);
                s.spread = axes * radial * 0.36 * smoothstep(0.0, 0.08, r);
                s.rough = 0.17;
                s.albedo *= 0.86 + 0.28 * ring;
                if r < 0.84 {
                    open *= 0.8 + 0.2 * smoothstep(0.80, 0.72, r);
                    lit = smoothstep(-0.03, 0.03, 0.81 - length(p.xy + light.xy / light.z * 0.05));
                }
            }
            let mark = stripe(p.x, 0.06, pixel) * step(p.y, 0.0)
                * clamp(0.5 + (r - 0.34) / pixel, 0.0, 1.0) * clamp(0.5 + (0.74 - r) / pixel, 0.0, 1.0);
            s.albedo = mix(s.albedo, select(vec3f(0.02), vec3f(0.9), kind == ANODIZED), mark);
            s.metal = 1.0 - mark;
        }
        case 3: {
            s = surface(vec3f(0.74, 0.62, 0.42), 0.0, 0.42);
            s.wrap = 0.35;
            s.coat = 0.7;
            s.coat_rough = 0.24;
            let mark = stripe(p.x, 0.06, pixel) * step(p.y, 0.0) * clamp((r - 0.32) / pixel, 0.0, 1.0);
            s.albedo = mix(s.albedo, vec3f(0.05, 0.03, 0.02), mark);
            s.coat *= 1.0 - 0.9 * mark;
            s.rough = mix(s.rough, 0.8, mark);
        }
        case 4: {
            s = chrome();
            if p.z < 0.95 {
                lit = cylinder_shadow(p, light, select(1.40, 1.08, p.z > 0.2), select(0.6, 1.0, p.z > 0.2));
                open *= mix(0.4, 1.0, smoothstep(1.1, 1.75, r));
            } else if r > 0.88 {
                open *= 0.55;
            }
            if r < 0.92 {
                s.rough = 0.13;
                open = mix(open, 1.0, 0.5);
            }
        }
        case 5: {
            if r > 1.03 || p.z < 0.15 {
                s = chrome();
                open *= 0.8;
            } else {
                // Coloured lens: dark glass when off, glowing core when on.
                s = surface(in.color.rgb * 0.16 + 0.004, 0.0, 0.5);
                s.wrap = 0.5;
                s.coat = 1.3;
                s.coat_rough = 0.05;
                let core = exp(-2.2 * r * r);
                let on = max(in.state.x, 0.0);
                let glow = in.color.rgb * (1.5 + 2.6 * core) + vec3f(0.35) * core * core * core;
                return shade(s, axes * n, axes * n, view, 1.0, open) + glow * on;
            }
        }
        case 6: {
            s = surface(vec3f(0.60, 0.60, 0.62), 1.0, 0.24);
            if p.z < 0.2 && abs(p.y) < 0.16 {
                lit = 0.15;
                open = 0.25;
            }
        }
        case 8: {
            s = chrome();
            let lever = on_lever(p, in.state.x);
            if length(lever.xy) < 0.32 && lever.z > 0.10 {
                open = mix(0.55, 1.0, smoothstep(0.1, 0.5, lever.z));
                s.rough = 0.12;
                // An ivory sleeve on the grip shows the position from afar.
                let sleeve = clamp(0.5 + (lever.z - 0.52) / pixel, 0.0, 1.0);
                s.albedo = mix(s.albedo, vec3f(0.80, 0.74, 0.60), sleeve);
                s.metal = 1.0 - sleeve;
                s.rough = mix(s.rough, 0.3, sleeve);
                s.coat = 0.8 * sleeve;
                s.coat_rough = 0.12;
            } else {
                // The lever and the nut hide the light from what is below them.
                lit = cylinder_shadow(p, light, select(0.52, 0.38, p.z > 0.12), select(0.32, 0.5, p.z > 0.12));
                open *= mix(0.45, 1.0, smoothstep(0.35, 0.7, r));
                s.rough = 0.16;
            }
        }
        case 10: {
            let mark = stripe(p.x, 0.07, pixel) * step(p.y, 0.0) * clamp((r - 0.80) / pixel, 0.0, 1.0);
            if r > 0.815 || p.z < 0.55 {
                s = surface(mix(vec3f(0.016), vec3f(0.85), mark), 0.0, 0.32);
            } else {
                // Light bounces inside, so facets differ in brightness.
                s = surface(in.color.rgb * 0.22 + 0.003, 0.0, 0.3);
                s.coat = 1.6;
                s.coat_rough = 0.05;
                let tilted = floor(atan2(n.x, -n.y) * 3.1830989 + 0.5);
                let facet = hash2(vec2f(tilted, floor(n.z * 6.0)) + seed).x;
                let sparkle = select(0.25 + 0.75 * facet, 0.55 + 0.45 * sin(p.x * 5.0 + p.y * 9.0), n.z > 0.97);
                let on = clamp(in.state.x, 0.0, 1.0);
                let pointer = stripe(p.x, 0.055, pixel) * step(p.y, -0.10) * step(r, 0.80);
                let glow = in.color.rgb * (0.06 + (0.12 + 1.1 * sparkle * sparkle + 0.9 * exp(-5.0 * r * r)) * on);
                let light_ = shade(s, axes * n, axes * n, view, 1.0, open);
                return mix(light_ + glow, vec3f(1.5), pointer);
            }
        }
        case 11: {
            s = surface(in.color.rgb, 0.0, 0.38);
            s.coat = 1.0;
            s.coat_rough = 0.14;
            if p.z < 0.42 {
                lit = cylinder_shadow(p, light, 0.42, 1.05);
                open *= mix(0.5, 1.0, smoothstep(0.45, 0.9, r));
            }
            let mark = stripe(p.x, 0.055, pixel) * step(p.y, 0.1) * step(0.9, p.z);
            let dark = dot(in.color.rgb, vec3f(0.21, 0.72, 0.07)) < 0.25;
            s.albedo = mix(s.albedo, select(vec3f(0.02), vec3f(0.9), dark), mark);
        }
        case 12: {
            s = surface(vec3f(0.016, 0.016, 0.018), 0.0, 0.34);
            let mark = stripe(p.x, 0.06, pixel) * step(p.y, 0.0);
            if r < 0.76 && p.z > 1.0 {
                s = surface(in.color.rgb, 1.0, 0.18);
                let ring = detail_at(vec2f(seed * 20.0, r * radius * 1.6), GRAIN, 60.0, pixel * radius * 1.6).y;
                let radial = vec3f(p.xy / max(r, 0.02), 0.0);
                if n.z > 0.9 {
                    n = normalize(n + radial * (ring - 0.5) * 0.10);
                    s.spread = axes * radial * 0.34 * smoothstep(0.0, 0.08, r);
                }
                let notch = mark * clamp((r - 0.30) / pixel, 0.0, 1.0);
                s.albedo = mix(s.albedo, vec3f(0.01), notch);
                s.metal = 1.0 - notch;
            } else {
                s.albedo = mix(s.albedo, vec3f(0.88), mark * step(0.3, p.z));
            }
        }
        default: {
            s = chrome();
            s.rough = 0.16;
            open = select(1.0, 0.15, r < 0.5);
        }
    }
    s.rough = min(sqrt(s.rough * s.rough + 1.2 * bend), 1.0);
    s.coat_rough = min(sqrt(s.coat_rough * s.coat_rough + 1.2 * bend), 1.0);
    let wn = axes * n;
    return shade(s, wn, wn, view, lit, open);
}

struct Hit {
    p: vec3f,
    cover: f32,
    // Closest distance to the surface.
    gap: f32,
}

fn trace(in: PartIn, kind: i32, origin: vec3f, dir: vec3f, pixel: f32, edge_width: f32) -> Hit {
    let center = in.box_center / in.misc.x;
    let half = in.box_half / in.misc.x;
    let inverse = 1.0 / select(dir, vec3f(1e-6), abs(dir) < vec3f(1e-6));
    let t0 = (center - origin) * inverse;
    let t1 = abs(half * inverse);
    let enter = max(max(t0.x - t1.x, t0.y - t1.y), t0.z - t1.z);
    let leave = min(min(t0.x + t1.x, t0.y + t1.y), t0.z + t1.z);
    if leave < enter - 2.0 * pixel {
        return Hit(vec3f(0.0), 0.0, 0.0);
    }
    var t = enter;
    var nearest = 1e3;
    var nearest_t = t;
    for (var i = 0; i < 26; i++) {
        let d = distance_to(kind, origin + dir * t, in.state.x);
        if d < nearest {
            nearest = d;
            nearest_t = t;
        }
        if d < 0.08 * pixel || t > leave {
            break;
        }
        t += d;
        // Still approaching in a tight corner: close enough to be a hit.
        if i == 25 && t < leave {
            nearest = 0.0;
            nearest_t = t;
        }
    }
    return Hit(origin + dir * nearest_t, clamp(1.08 - nearest / edge_width, 0.0, 1.0), nearest);
}

@fragment
fn fs_part(in: PartIn) -> @location(0) vec4f {
    let kind = i32(in.misc.z);
    let rays = i32(frame.rays);
    let dx = dpdx(in.ray);
    let dy = dpdy(in.ray);
    let origin = in.origin / in.misc.x;
    let pixel = in.misc.y / in.misc.x;
    let edge_width = pixel * select(1.0, 0.6, rays > 1);
    // Rays that meet the first ray's surface share its shading; the others,
    // beyond an edge, are averaged into a second sample.
    var p = array(vec3f(0.0), vec3f(0.0));
    var n = array(vec3f(0.0), vec3f(0.0));
    var weight = vec2f(0.0);
    var first_whole = false;
    for (var k = 0; k < rays; k++) {
        var offset = vec2f(0.0);
        if rays > 1 {
            // Rotated grid.
            let turn = array(vec2f(0.125, 0.375), vec2f(-0.375, 0.125), vec2f(0.375, -0.125), vec2f(-0.125, -0.375));
            offset = turn[k & 3];
        }
        let dir = normalize(in.ray + dx * offset.x + dy * offset.y);
        if first_whole && dot(dir, n[0]) < -0.3 * length(n[0]) {
            let t = dot(p[0] - origin, n[0]) / dot(dir, n[0]);
            if abs(distance_to(kind, origin + dir * t, in.state.x)) < 0.1 * pixel {
                weight.x += 1.0;
                continue;
            }
        }
        let hit = trace(in, kind, origin, dir, pixel, edge_width);
        if hit.cover <= 0.0 {
            // Far from the shape, the other rays miss as well.
            if hit.gap > 1.8 * pixel {
                break;
            }
            continue;
        }
        let normal = normal_at(kind, hit.p, in.state.x, max(0.004, 0.9 * pixel));
        if weight.x == 0.0 {
            p[0] = hit.p;
            n[0] = normal;
            weight.x = hit.cover;
            first_whole = hit.cover >= 1.0;
        } else {
            p[1] += hit.p * hit.cover;
            n[1] += normal * hit.cover;
            weight.y += hit.cover;
        }
    }
    if weight.x <= 0.0 {
        discard;
    }
    var sum = vec4f(0.0);
    let dir = normalize(in.ray);
    for (var k = 0; k < 2; k++) {
        let w = weight[k];
        if w > 0.0 {
            let at = select(p[k], p[k] / w, k == 1);
            let light = shade_part(in, kind, at, select(n[k], n[k] / w, k == 1), dir, pixel);
            // Limit sparks that would crawl along thin edges.
            sum += vec4f(min(light, vec3f(3.0)), 1.0) * w;
        }
    }
    return sum / f32(rays);
}
