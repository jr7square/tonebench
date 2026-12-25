// Ink on a surface: letters from distance fields, and small rounded marks.

const SDF_RANGE: f32 = 16.0;

struct Ink {
    @builtin(position) clip: vec4f,
    // Atlas coordinates of a letter, or millimetres from the centre of a mark.
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) color: vec3f,
    // Half size and corner radius of a mark; zero for letters.
    @location(2) @interpolate(flat) mark: vec3f,
    // Kind of print, and how brightly it is lit.
    @location(3) @interpolate(flat) kind: vec2f,
    @location(4) view: vec3f,
    @location(5) @interpolate(flat) raw: vec3f,
}

const FOIL: f32 = 1.0;
const NEON: f32 = 2.0;

@vertex
fn vs_print(in: Instance) -> Ink {
    let axes = tilt_matrix(in.b.xy);
    let s = corner(in.vertex);
    let is_mark = in.b.w > 0.5;
    let grow = select(0.0, 1.0 / frame.pixels_per_mm, is_mark);
    let offset = (in.c.zw + grow) * s;
    let world = axes * vec3f(in.c.xy + offset, in.b.z);
    let clip = to_clip(in.a.xy + project(world) * lift_scale(in.a.z));
    // Keep the print in perspective when the item leans.
    let w = (frame.eye - world.z) / frame.eye;
    var out: Ink;
    out.clip = vec4f(clip.xy * w, 0.0, w);
    out.at = select(mix(in.d.xy, in.d.zw, 0.5 + 0.5 * s), offset, is_mark);
    out.mark = select(vec3f(0.0), vec3f(in.c.zw, in.d.x), is_mark);
    out.kind = select(vec2f(in.e.w, in.a.w), vec2f(0.0), is_mark);
    out.view = eye_point() - world;
    out.raw = in.e.rgb;
    let facing = max(dot(axes[2], frame.light), 0.0);
    out.color = in.e.rgb * (frame.key * facing + frame.ambient) * 0.96 + 0.005;
    return out;
}

// Raised metal letters with a rounded edge, on a thin dark border.
fn foil(in: Ink, d: f32, cover: f32, pixel: f32, texels: vec2f) -> vec4f {
    let e = 1.0 / texels;
    let slope = vec2f(
        textureSampleLevel(glyphs, clamped, in.at + vec2f(e.x, 0.0), 0.0).r
            - textureSampleLevel(glyphs, clamped, in.at - vec2f(e.x, 0.0), 0.0).r,
        textureSampleLevel(glyphs, clamped, in.at + vec2f(0.0, e.y), 0.0).r
            - textureSampleLevel(glyphs, clamped, in.at - vec2f(0.0, e.y), 0.0).r,
    ) * SDF_RANGE * 0.5;
    let bevel = 1.0 - smoothstep(0.0, 4.5, d);
    let n = normalize(vec3f(-slope * bevel * 0.75, 1.0));
    // The face is slightly hollow, so it shines from one side.
    let metal = surface(in.raw * 1.25, 0.35, 0.2);
    let lit = shade(metal, n, n, normalize(in.view), 1.0, 1.0) * mix(0.86, 1.2, smoothstep(3.0, 9.0, d));
    let border = clamp((d + 3.0) / max(pixel, 1.0) + 0.5, 0.0, 1.0) * 0.85;
    return vec4f(lit * cover, max(cover, border));
}

// A glowing tube in a soft halo; pale glass while it is off.
fn neon(in: Ink, d: f32, cover: f32) -> vec4f {
    let on = clamp(in.kind.y, 0.0, 1.5);
    let core = smoothstep(0.5, 5.0, d);
    let tube = in.raw * 2.6 + vec3f(0.9) * core;
    let halo = in.raw * 0.9 * pow(clamp(1.0 + d / 8.0, 0.0, 1.0), 2.0) * (1.0 - cover);
    return vec4f(mix(in.color * 0.8, tube, min(on, 1.0)) * cover + halo * on, cover);
}

@fragment
fn fs_print(in: Ink) -> @location(0) vec4f {
    let texels = vec2f(textureDimensions(glyphs));
    let step = fwidth(in.at);
    var cover: f32;
    if in.mark.x > 0.0 {
        cover = 0.5 - rounded_rect(in.at, in.mark.xy, in.mark.z).x / max(0.5 * (step.x + step.y), 1e-5);
    } else {
        let d = (textureSampleLevel(glyphs, clamped, in.at, 0.0).r - 0.5) * SDF_RANGE;
        let pixel = max(length(step * texels) * 0.7071, 1e-4);
        cover = 0.5 + d / pixel;
        if in.kind.x == FOIL {
            return foil(in, d, clamp(cover, 0.0, 1.0), pixel, texels);
        }
        if in.kind.x == NEON {
            return neon(in, d, clamp(cover, 0.0, 1.0));
        }
    }
    return vec4f(in.color, 1.0) * clamp(cover, 0.0, 1.0);
}
