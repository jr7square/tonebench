// Cables as shaded tubes, one mitred quad per segment.
// a: start and end; b: tangents; c: distance along, height; d: radii, length, plug; e: jacket.

struct Tube {
    @builtin(position) clip: vec4f,
    // Across in millimetres, along, height.
    @location(0) at: vec3f,
    @location(1) radius: f32,
    @location(2) tangent: vec2f,
    @location(3) @interpolate(flat) ends: vec2f,
    @location(4) @interpolate(flat) color: vec3f,
}

@vertex
fn vs_cable(in: Instance) -> Tube {
    let s = corner(in.vertex);
    let end = s.y > 0.0;
    let at = select(in.a.xy, in.a.zw, end);
    let tangent = normalize(select(in.b.xy, in.b.zw, end));
    let height = select(in.c.z, in.c.w, end);
    let radius = select(in.d.x, in.d.y, end);
    let side = vec2f(-tangent.y, tangent.x);
    let straight = normalize(in.a.zw - in.a.xy);
    let miter = 1.0 / max(dot(tangent, straight), 0.5);
    let across = s.x * (radius + 1.2 / frame.pixels_per_mm);
    let p = at + side * across * miter;
    var out: Tube;
    out.clip = to_clip(p + vec2f(0.0, frame.lean * (frame.plane - height)));
    out.at = vec3f(across, select(in.c.x, in.c.y, end), height);
    out.radius = radius;
    out.tangent = tangent;
    out.ends = in.d.zw;
    out.color = in.e.rgb;
    return out;
}

struct Shade {
    @builtin(position) clip: vec4f,
    @location(0) p: vec2f,
    @location(1) @interpolate(flat) ends: vec4f,
    // Radius and height at both ends.
    @location(2) @interpolate(flat) shape: vec4f,
}

// Shadows are collected with a maximum, so segments never darken twice.
@vertex
fn vs_cable_shadow(in: Instance) -> Shade {
    let slope = frame.light.xy / frame.light.z;
    let a = in.a.xy - slope * in.c.z;
    let b = in.a.zw - slope * in.c.w;
    let reach = max(in.d.x, in.d.y) + 1.0 + 0.45 * max(in.c.z, in.c.w);
    let span = b - a;
    let along = select(vec2f(1.0, 0.0), normalize(span), dot(span, span) > 1e-8);
    let s = corner(in.vertex) * reach;
    let p = select(a, b, s.y > 0.0) + along * s.y + vec2f(-along.y, along.x) * s.x;
    var out: Shade;
    out.clip = to_clip(p + vec2f(0.0, frame.lean * frame.plane));
    out.p = p;
    out.ends = vec4f(a, b);
    out.shape = vec4f(in.d.xy, in.c.zw);
    return out;
}

@fragment
fn fs_cable_shadow(in: Shade) -> @location(0) vec4f {
    let span = in.ends.zw - in.ends.xy;
    let t = clamp(dot(in.p - in.ends.xy, span) / max(dot(span, span), 1e-8), 0.0, 1.0);
    let x = distance(in.p, in.ends.xy + span * t);
    let radius = mix(in.shape.x, in.shape.y, t);
    let height = mix(in.shape.z, in.shape.w, t);
    let w = (0.5 + 0.35 * height) / 1.7;
    let dark = edge((x + radius) / w) - edge((x - radius) / w);
    return vec4f(0.78 * dark * smoothstep(radius + 1.0 + 0.45 * height, radius, x));
}

@fragment
fn fs_cable(in: Tube) -> @location(0) vec4f {
    let pixel = 1.0 / frame.pixels_per_mm;
    let cover = clamp(0.5 + (in.radius - abs(in.at.x)) / pixel, 0.0, 1.0);
    if cover <= 0.0 {
        discard;
    }
    let x = clamp(in.at.x / in.radius, -1.0, 1.0);
    let t = normalize(in.tangent);
    let side = vec3f(-t.y, t.x, 0.0);
    let n = normalize(side * x + vec3f(0.0, 0.0, sqrt(max(1.0 - x * x, 0.0)) + 0.02));
    let along = min(in.at.y, in.ends.x - in.at.y);
    let plug = in.ends.y;
    let low = smoothstep(-4.0, 10.0, in.at.z);
    let open = mix(0.45, 1.0, max(low, 0.5 + 0.5 * n.z)) ;
    var s: Surface;
    var bent = n;
    if along < plug * 0.62 {
        // Nickel barrel with a grip of fine rings.
        s = surface(vec3f(0.70, 0.69, 0.66), 1.0, 0.17);
        let rings = smoothstep(0.30, 0.34, along / plug) * smoothstep(0.56, 0.52, along / plug);
        let fine = clamp(1.4 - pixel * 2.2, 0.0, 1.0);
        bent = normalize(n + vec3f(t, 0.0) * rings * fine * 0.5 * sin(along * 9.0));
        s.albedo *= 1.0 - 0.45 * rings;
    } else if along < plug {
        s = surface(vec3f(0.014), 0.0, 0.42);
        let ribs = sin((along - plug * 0.62) * 5.5);
        bent = normalize(n + vec3f(t, 0.0) * 0.45 * ribs * clamp(1.5 - pixel * 1.6, 0.0, 1.0));
    } else {
        s = surface(in.color, 0.0, 0.40);
        s.coat = 0.8;
        s.coat_rough = 0.24;
        let scuff = detail_at(vec2f(along, x * 2.0), 0, 40.0, pixel);
        bent = normalize(n + vec3f(scuff.xy - 0.5, 0.0) * 0.08);
    }
    let view = normalize(vec3f(0.0, frame.lean, 1.0));
    return vec4f(shade(s, bent, bent, view, 1.0, open), 1.0) * cover;
}
