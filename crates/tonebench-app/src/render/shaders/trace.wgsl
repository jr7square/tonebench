// Engraved lines filled with enamel, one mitred quad per segment.
// c: start and end; d: tangents there; e: enamel and half the width.

struct Trace {
    @builtin(position) clip: vec4f,
    // Millimetres across, positive to the right of the direction of travel.
    @location(0) across: f32,
    @location(1) tangent: vec2f,
    @location(2) @interpolate(flat) enamel: vec4f,
    @location(3) @interpolate(flat) x_axis: vec3f,
    @location(4) @interpolate(flat) y_axis: vec3f,
}

@vertex
fn vs_trace(in: Instance) -> Trace {
    let axes = tilt_matrix(in.b.xy);
    let s = corner(in.vertex);
    let end = s.y > 0.0;
    let tangent = select(in.d.xy, in.d.zw, end);
    let straight = normalize(in.c.zw - in.c.xy);
    let miter = 1.0 / max(dot(tangent, straight), 0.5);
    let across = s.x * (in.e.w + 1.0 / frame.pixels_per_mm);
    let p = select(in.c.xy, in.c.zw, end) + vec2f(-tangent.y, tangent.x) * across * miter;
    var out: Trace;
    out.clip = to_clip(in.a.xy + project(axes * vec3f(p, in.b.z)) * lift_scale(in.a.z));
    out.across = across;
    out.tangent = tangent;
    out.enamel = in.e;
    out.x_axis = axes[0];
    out.y_axis = axes[1];
    return out;
}

@fragment
fn fs_trace(in: Trace) -> @location(0) vec4f {
    let pixel = 1.0 / frame.pixels_per_mm;
    let half = in.enamel.w;
    let cover = clamp(0.5 + (half - abs(in.across)) / pixel, 0.0, 1.0);
    let side = normalize(vec2f(-in.tangent.y, in.tangent.x));
    // The enamel sinks towards the middle and climbs the walls.
    let x = clamp(in.across / half, -1.0, 1.0);
    let slope = side * -(0.22 * x + 0.75 * x * x * x * x * x);
    let n = normalize(cross(in.x_axis, in.y_axis) + in.x_axis * slope.x + in.y_axis * slope.y);
    // The wall towards the lamp shades the bottom beside it.
    let towards = dot(side, normalize(frame.light.xy));
    let lit = smoothstep(-0.35, 0.25, half - in.across * towards - 0.55 * abs(towards));
    var s = surface(in.enamel.rgb, 0.0, 0.4);
    s.coat = 1.0;
    s.coat_rough = 0.16;
    let view = normalize(vec3f(0.0, frame.lean, 1.0));
    return vec4f(shade(s, n, n, view, mix(0.45, 1.0, lit), 0.9), 1.0) * cover;
}
