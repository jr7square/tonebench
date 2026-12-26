// One sea under two lights: a cool moon on the left and a warm sun on the right.
// Each lays its own path of echoes on the water.

const MOON: vec2f = vec2f(-34.0, -25.0);
const DAY: vec2f = vec2f(34.0, -25.0);
const SEA: f32 = 2.0;

fn paint(p: vec2f) -> Ink {
    let m = p - MOON;
    let s = p - DAY;
    let rm = length(m);
    let rs = length(s);
    // Night turns into evening across the sky.
    let side = smoothstep(-26.0, 26.0, p.x + 7.0 * (fbm(p * 0.05, 4) - 0.5) * 2.0);
    let up = smoothstep(SEA, -62.0, p.y);
    var night = mix(hex(0x2F8FA8), hex(0x04102E), pow(up, 0.6));
    var evening = mix(hex(0xFFB060), hex(0x3A1238), pow(up, 0.62));
    var sky = mix(night, evening, side);
    // Long clouds, lit from whichever side they are on.
    let cloud = fbm(vec2f(p.x * 0.022, p.y * 0.13) + vec2f(2.0, 1.7 * fbm(p * 0.04, 3)), 6);
    let lit = mix(hex(0x9CE4F2), hex(0xFFC08A), side);
    sky = mix(sky, lit * (0.35 + 0.65 * exp(-min(rm, rs) / 26.0)), smoothstep(0.50, 0.78, cloud) * 0.75);
    var out = ink(sky);
    out.glow = sky * 0.25;
    // Stars at night only.
    let c = floor(p / 4.2);
    let h = hash22(c + 6.0);
    let star = distance(p / 4.2, c + 0.2 + 0.6 * h) * 4.2;
    let on = step(0.35, h.y) * (1.0 - smoothstep(-0.1, 0.45, side)) * up;
    out.color += hex(0xDDF4FF) * (fill(star - 0.10 - 0.22 * h.x * h.x) + 0.2 * exp(-star * 3.0)) * on;
    out.glow += hex(0xBDE8FF) * fill(star - 0.10 - 0.22 * h.x * h.x) * on * 0.5;

    // Rings around both, evenly spaced, each at its own pace.
    for (var i = 0; i < 5; i++) {
        let f = f32(i);
        let fade = pow(0.72, f);
        let a = abs(rm - 19.0 - 5.2 * f) - 0.26;
        let b = abs(rs - 19.0 - 3.5 * f) - 0.26;
        out = over(out, plated(hex(0xC8F4FF), 0.75, 0.2), fill(a) * fade * (1.0 - smoothstep(-6.0, 4.0, p.x)));
        out = over(out, plated(hex(0xFFD49A), 0.75, 0.2), fill(b) * fade * smoothstep(-4.0, 6.0, p.x));
    }
    out.color += hex(0x8CE6FF) * exp(-max(rm - 15.0, 0.0) / 7.0) * 0.30;
    out.glow += hex(0x6AD8FF) * exp(-max(rm - 15.0, 0.0) / 7.0) * 0.42;
    out.color += hex(0xFFB458) * exp(-max(rs - 15.0, 0.0) / 7.0) * 0.35;
    out.glow += hex(0xFF9A38) * exp(-max(rs - 15.0, 0.0) / 7.0) * 0.50;

    // The moon, with its seas and craters.
    let nm = m / 17.0;
    let zm = sqrt(max(1.0 - dot(nm, nm), 0.0));
    let maria = smoothstep(0.42, 0.62, fbm(m * 0.11 + 8.0, 5));
    let pit = cells(m * 0.28 + 2.0).x;
    var moon = ink(mix(hex(0xE6FAFF), hex(0x6FA0B4), maria * 0.75) * (0.45 + 0.65 * smoothstep(-0.9, 0.7, dot(vec3f(nm, zm), vec3f(-0.5, -0.5, 0.6)))));
    moon.color *= 0.78 + 0.32 * smoothstep(0.12, 0.34, pit);
    moon.glow = moon.color * hex(0xA8EAFF) * 0.45;
    moon.height = 0.4 + 0.45 * zm + 0.10 * smoothstep(0.15, 0.32, pit);
    out = over(out, moon, fill(rm - 17.0));
    // The sun, boiling.
    let ns = s / 17.0;
    let zs = sqrt(max(1.0 - dot(ns, ns), 0.0));
    let fire = fbm(s * 0.16 + 1.8 * vec2f(fbm(s * 0.14, 4), fbm(s * 0.14 + 7.0, 4)), 5);
    var sun = ink(mix(hex(0xF58A2C), hex(0xFFE9A8), smoothstep(0.25, 0.75, fire)));
    sun.glow = sun.color * 0.75;
    sun.height = 0.4 + 0.5 * zs;
    out = over(out, sun, fill(rs - 17.0));

    // The sea.
    if p.y > SEA {
        let z = 14.0 / (p.y - SEA + 1.6);
        let w = vec2f(p.x * (0.25 + z * 0.10), z * 13.0);
        let swell = fbm(vec2f(w.x * 0.30, w.y * 1.6), 5);
        let chop = fbm(vec2f(w.x * 1.1 + 4.0, w.y * 4.5), 4);
        var water = ink(mix(mix(hex(0x05283E), hex(0x3A1420), side), mix(hex(0x1C7C96), hex(0xC8622E), side), smoothstep(0.42, 0.75, swell) * exp(-(p.y - SEA) / 26.0)));
        water.rough = 0.12;
        water.height = 0.35 + 0.4 * swell;
        // Paths of light, broken up by the waves.
        let wide = 5.0 + 0.24 * (p.y - SEA);
        let glint = smoothstep(0.46, 0.60, chop);
        let a = exp(-pow(m.x / wide, 2.0)) * glint;
        let b = exp(-pow(s.x / wide, 2.0)) * glint;
        let fade = exp(-(p.y - SEA) / 24.0);
        water.color += (hex(0xB8F2FF) * a + hex(0xFFC070) * b) * fade;
        water.glow = (hex(0x6CDCFF) * a + hex(0xFF9430) * b) * fade * 0.85;
        out = over(out, water, 1.0);
        out.color += mix(hex(0xA8ECFA), hex(0xFFCF90), side) * exp(-(p.y - SEA) / 0.6) * 0.6;
    }
    // A lone boat where the two halves meet.
    let q = p - vec2f(0.0, SEA + 1.6);
    let hull = max(abs(q.x) - 5.2 + 0.9 * max(q.y, 0.0), max(-q.y - 0.2 + 0.03 * q.x * q.x * -1.0, q.y - 1.5));
    let sail = max(max(q.x * 0.9 + 0.34 * (q.y + 13.0) * -1.0 - 0.6, -q.x + 0.35), max(q.y + 1.0, -q.y - 13.0));
    let jib = max(max(-q.x - 0.36 * (q.y + 11.5) - 0.2, q.x + 0.35), max(q.y + 1.0, -q.y - 11.5));
    var cloth = ink(hex(0xFFD8A8));
    cloth.glow = hex(0xFFA860) * 0.25;
    out = over(out, cloth, fill(sail));
    out = over(out, ink(hex(0xA8DCE8)), fill(jib));
    out = over(out, ink(hex(0x0A0E1C)), fill(min(hull, max(abs(q.x) - 0.22, abs(q.y + 6.8) - 6.8))));

    let calm = smoothstep(10.0, 24.0, p.y);
    out.color *= mix(1.0, 0.36, calm);
    out.glow *= mix(1.0, 0.35, calm);
    let dark = hex(0x070C1A);
    for (var i = 0; i < 2; i++) {
        let w = select(m, s, i == 1);
        let rim = select(hex(0xD4F4FF), hex(0xFFDCA4), i == 1);
        out = over(out, ink(dark), fill(length(w) - 13.0));
        out = over(out, plated(rim, 0.95, 0.15), line(length(w) - 13.0, 0.9));
        let tab = box(w - vec2f(0.0, 15.8), vec2f(select(6.4, 7.6, i == 1), 2.7), 2.7);
        out = over(out, ink(dark), fill(tab));
        out = over(out, plated(rim, 0.95, 0.2), line(tab, 0.5));
    }
    let halves = array(11.0, 6.6, 5.6, 7.6, 5.4);
    for (var i = 0; i < 5; i++) {
        let rim = mix(hex(0xD4F4FF), hex(0xFFDCA4), f32(i) / 4.0);
        out = knob_well(out, p - vec2f(-52.0 + 26.0 * f32(i), 22.5), 6.8, halves[i], dark, rim);
    }
    return out;
}
