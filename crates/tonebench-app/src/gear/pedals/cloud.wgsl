// The sun breaks through towers of cloud. Each bank is a heap of billows, lit from
// where the sun stands.

const SUN: vec2f = vec2f(0.0, -26.0);

// Billows of one bank: distance above its top, the way the surface faces there,
// and how deep in the folds between them it is.
fn bank(p: vec2f, top: f32, size: f32, seed: f32) -> vec4f {
    var near = 99.0;
    var sum = 0.0;
    var faces = vec2f(0.0);
    for (var octave = 0; octave < 3; octave++) {
        let o = f32(octave);
        let s = size * array(1.0, 0.56, 0.32)[octave];
        let c = floor(p.x / s);
        for (var i = -2; i <= 2; i++) {
            let k = c + f32(i);
            let h = hash22(vec2f(k, seed + 17.0 * o));
            // The bank is higher in some places than in others.
            let swell = noise(vec2f(k * s * 0.030 + seed * 3.7, seed));
            let radius = s * (0.68 + 0.35 * h.x);
            let at = vec2f((k + 0.5 + 0.5 * (h.y - 0.5)) * s, top - 26.0 * (swell - 0.45) + radius * 0.6 + size * (0.22 * o - 0.34 * o * h.x));
            let q = p - at;
            let d = length(q) - radius;
            near = min(near, d);
            // Neighbours melt into each other.
            let w = exp(-clamp(d, -20.0, 20.0) / (0.10 * size));
            sum += w;
            faces += w * q / max(length(q), radius * 0.55);
        }
    }
    let n = faces / max(sum, 1e-6);
    return vec4f(near, n, 1.0 - length(n));
}

fn paint(p: vec2f) -> Ink {
    let v = p - SUN;
    let r = length(v);
    let a = atan2(v.y, v.x);
    // Evening sky with rays that pass between the clouds.
    let far = smoothstep(4.0, 78.0, r);
    var sky = mix(hex(0xFFE2A0), hex(0xF58F5E), smoothstep(0.0, 0.33, far));
    sky = mix(sky, hex(0x9A5A9C), smoothstep(0.25, 0.65, far));
    sky = mix(sky, hex(0x2E3A86), smoothstep(0.55, 1.0, far));
    let ray = smoothstep(0.42, 0.72, fbm(vec2f(a * 6.0, 1.0), 3)) * exp(-r / 42.0);
    sky += hex(0xFFD890) * ray * 0.55;
    var out = ink(sky);
    out.glow = sky * 0.30 + hex(0xFFC060) * (ray * 0.45 + 0.7 * exp(-r / 11.0));
    out.height = 0.2;
    // Streaks of high cloud.
    let streak = smoothstep(0.52, 0.75, fbm(vec2f(p.x * 0.025, p.y * 0.16) + 6.0, 5));
    out.color = mix(out.color, hex(0xFFC8A4), streak * 0.5);

    for (var i = 0; i < 6; i++) {
        let f = f32(i);
        let depth = f / 5.0;
        let top = -13.0 + 10.5 * f - 0.0042 * p.x * p.x * (1.0 - 0.75 * depth);
        let size = 13.0 + 2.4 * f;
        let edge = vec2f(fbm(p * 0.22 + f * 5.0, 4), fbm(p * 0.22 + f * 5.0 + 9.0, 4)) - 0.5;
        let b = bank(p + edge * 2.4, top, size, 3.0 + 7.0 * f);
        let body = top + 9.0 - p.y;
        let d = min(b.x, body);
        // Towards the sun, a billow is bright; away from it, blue.
        let to = normalize(SUN - p);
        let n = vec2f(b.y, b.z);
        let lit = smoothstep(-0.65, 0.95, dot(n, to) + 0.16 * (fbm(p * 0.16 + f, 3) - 0.5) - 0.25 * b.w);
        let near = exp(-r / 40.0);
        let shade = mix(hex(0xC2708E), hex(0x232C72), pow(depth, 0.7));
        let light = mix(mix(hex(0xFFE9C4), hex(0xFFB49A), depth), hex(0xF2A0B4), smoothstep(20.0, 62.0, r) * 0.6);
        let sink = clamp((p.y - top + 2.0) / 22.0, 0.0, 1.0);
        var puff = ink(mix(shade, light, lit * (1.0 - 0.75 * sink)));
        puff.color *= mix(1.0, 0.55, sink);
        puff.height = 0.30 + 0.10 * f + 0.28 * lit;
        puff.rough = 0.75;
        puff.glow = light * lit * near * 0.30;
        // The rim that faces the sun burns gold.
        let rim = exp(-abs(b.x) / 0.55) * smoothstep(0.1, 0.9, dot(n, to)) * step(b.x, body);
        puff.color += hex(0xFFE0A0) * rim * (0.25 + 1.1 * near);
        puff.glow += hex(0xFFC468) * rim * (0.15 + 0.9 * near);
        // Haze lies between the banks.
        out.color = mix(out.color, hex(0xFFB890), 0.25 * smoothstep(9.0, 0.0, b.x) * (1.0 - depth));
        out.color *= 1.0 - 0.30 * smoothstep(4.0, 0.0, b.x) * depth;
        out = over(out, puff, smoothstep(0.9, -0.5, d));
    }
    // Birds, on their way home.
    for (var i = 0; i < 5; i++) {
        let f = f32(i);
        let q = p - vec2f(-47.0 + 5.2 * f, -45.0 + 2.6 * abs(f - 1.6));
        let w = abs(q.x);
        let wing = abs(q.y + 0.9 * sqrt(w + 0.02) - 0.42 * w - 0.25) - 0.20;
        out = over(out, ink(hex(0x3A2450)), fill(max(wing, w - 1.9)));
    }

    let calm = smoothstep(17.0, 34.0, p.y);
    out.color *= mix(1.0, 0.30, calm);
    out.glow *= mix(1.0, 0.25, calm);
    let dark = hex(0x1A1440);
    let gold = hex(0xFFD9A0);
    var disc = ink(hex(0xFFF0C0));
    disc.glow = mix(hex(0xFFB040), hex(0xFFF2CC), smoothstep(17.0, 13.0, r));
    out = over(out, disc, fill(r - 16.0));
    out = over(out, ink(dark), fill(r - 13.2));
    let tab = box(v - vec2f(0.0, 16.2), vec2f(8.2, 2.7), 2.7);
    out = over(out, ink(dark), fill(tab));
    out = over(out, plated(gold, 0.95, 0.2), line(tab, 0.5));
    let knobs = array(vec3f(-54.0, 11.0, 7.8), vec3f(-34.0, 20.0, 6.6), vec3f(-12.0, 24.0, 9.8), vec3f(12.0, 24.0, 6.6), vec3f(34.0, 20.0, 5.6), vec3f(54.0, 11.0, 5.4));
    for (var i = 0; i < 6; i++) {
        out = knob_well(out, p - knobs[i].xy, 6.6, knobs[i].z, dark, gold);
    }
    return out;
}
