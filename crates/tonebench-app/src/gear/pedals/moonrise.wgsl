// The full moon over a sea of dunes. Every crest parts the side that the moon
// lights from the one in shadow.

const MOON: vec2f = vec2f(0.0, -27.5);
const MOON_R: f32 = 24.5;

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.24;
    out.height = 0.8;
    return out;
}

fn sky(p: vec2f) -> Ink {
    let low = smoothstep(-62.5, 4.0, p.y);
    var color = mix(hex(0x0A1030), hex(0x24386F), smoothstep(0.0, 0.55, low));
    color = mix(color, hex(0x7C6C93), smoothstep(0.5, 0.85, low));
    color = mix(color, hex(0xE3A985), smoothstep(0.8, 1.05, low));
    var out = ink(color);
    out.height = 0.2;
    let r = distance(p, MOON);
    out.color += hex(0xFFE7B8) * 0.32 * exp(-max(r - MOON_R, 0.0) / 9.0);
    out.glow = hex(0xFFD99A) * 0.34 * exp(-max(r - MOON_R, 0.0) / 11.0);
    // Stars, fewer near the moon and the horizon.
    let dark = step(box(p, HALF - 3.0, 6.0), 0.0) * smoothstep(4.0, 26.0, r - MOON_R) * smoothstep(-2.0, -30.0, p.y);
    for (var layer = 0; layer < 2; layer++) {
        let size = select(3.1, 6.4, layer == 1);
        let q = p / size + 31.0 * f32(layer);
        let cell = floor(q);
        let at = (fract(q) - 0.2 - 0.6 * hash22(cell + 5.0)) * size;
        let bright = hash21(cell + 9.0);
        let point = fill(length(at) - mix(0.10, 0.30, bright * bright));
        // The brightest have four fine rays.
        let rays = max(fill(max(abs(at.x) - 0.06, abs(at.y) - 1.2)), fill(max(abs(at.y) - 0.06, abs(at.x) - 1.2)))
            * step(0.86, bright) * f32(layer);
        let star = max(point * step(0.42, bright), 0.7 * rays) * dark;
        out = over(out, foil(hex(0xFFF3D6)), star);
        out.glow += hex(0xCFDDFF) * star * 0.6;
    }
    // Thin veils of cloud, lit from behind.
    let veil = fbm(vec2f(p.x * 0.028 + 3.0, p.y * 0.17), 5);
    let lit = smoothstep(0.55, 0.78, veil) * smoothstep(-56.0, -22.0, p.y);
    out.color = mix(out.color, mix(hex(0x8E86AE), hex(0xFFDDB0), exp(-max(r - MOON_R, 0.0) / 16.0)), 0.42 * lit);
    return out;
}

fn moon(under: Ink, p: vec2f) -> Ink {
    let w = p - MOON;
    let r = length(w);
    let limb = sqrt(max(1.0 - r * r / (MOON_R * MOON_R), 0.0));
    // Dark plains, bright highlands, craters with rims.
    let q = w * 0.055;
    let plain = smoothstep(0.44, 0.62, fbm(q * 1.5 + vec2f(4.3, 1.2), 5) + 0.10 * sin(w.x * 0.09 - 0.8));
    var stone = mix(hex(0xFFF6DF), hex(0xC9B08E), 0.85 * plain);
    var height = 0.55 + 0.25 * limb - 0.10 * plain;
    stone *= 0.93 + 0.14 * fbm(w * 0.7, 4);
    for (var layer = 0; layer < 3; layer++) {
        let size = select(select(3.4, 6.0, layer == 1), 11.0, layer == 2);
        let g = w / size + 17.0 * f32(layer);
        let cell = floor(g);
        let seed = hash21(cell + 2.0);
        let at = (fract(g) - 0.3 - 0.4 * hash22(cell)) * size;
        let radius = size * mix(0.10, 0.24, hash21(cell + 7.0));
        let d = length(at) - radius;
        let there = step(0.35, seed);
        let bowl = fill(d) * there;
        let side = dot(at, vec2f(-0.6, -0.8)) / max(radius, 0.01);
        stone *= 1.0 - 0.20 * bowl * (0.5 + 0.5 * side);
        stone = mix(stone, hex(0xFFFDF2), 0.45 * there * line(d, 0.10 * radius + 0.12) * (0.5 - 0.5 * side + 0.3));
        height -= 0.16 * bowl;
        height += 0.10 * there * line(d, 0.3);
    }
    // A young crater's rays.
    let c = w - vec2f(8.0, 17.0);
    let ray = smoothstep(0.55, 0.9, noise(vec2f(atan2(c.y, c.x) * 5.0, 3.0))) * exp(-length(c) / 9.0);
    stone = mix(stone, hex(0xFFFDF4), 0.6 * ray + 0.6 * fill(length(c) - 0.8));
    stone *= mix(0.62, 1.0, smoothstep(0.0, 0.55, limb));
    var out = ink(stone);
    out.height = height;
    out.glow = stone * 0.30;
    out.rough = 0.55;
    return over(under, out, fill(r - MOON_R));
}

struct Dune {
    peak: vec2f,
    // Widths to the left and to the right.
    wide: vec2f,
    // Which way the crest runs down, and how much it winds.
    lean: f32,
    wind: f32,
}

fn skyline(x: f32, dune: Dune, ground: f32) -> f32 {
    let w = x - dune.peak.x;
    let a = abs(w) / select(dune.wide.x, dune.wide.y, w > 0.0);
    // Concave flanks that meet in a sharp crest.
    return ground - (ground - dune.peak.y) * (0.72 * exp(-a * 1.5) + 0.28 * exp(-a * a * 0.7));
}

fn sand(under: Ink, p: vec2f, dune: Dune, ground: f32, near: f32, seed: f32) -> Ink {
    let top = skyline(p.x, dune, ground);
    let slope = (skyline(p.x + 0.1, dune, ground) - skyline(p.x - 0.1, dune, ground)) / 0.2;
    let d = (top - p.y) / sqrt(1.0 + slope * slope);
    if d > 2.0 { return under; }
    let t = max(p.y - dune.peak.y, 0.0);
    let turn = dune.wind * sin(t * 0.13 + seed) * (1.0 - exp(-t / 9.0)) * (1.0 + t * 0.03);
    let start = dune.wind * sin(seed) * 0.0;
    let crest = dune.peak.x + dune.lean * t + turn - start;
    let away = p.x - crest;
    // The side that faces the moon.
    let side = select(-1.0, 1.0, dune.peak.x < MOON.x);
    let lit_side = away * side;
    let edge = smoothstep(-0.25, 0.25, lit_side);

    let glow_side = mix(hex(0xF7C893), hex(0xFFE3B4), near);
    let mid_side = mix(hex(0xB07F86), hex(0xC58E6C), near);
    let fade = exp(-max(lit_side, 0.0) / mix(18.0, 34.0, near)) * exp(-t / mix(22.0, 46.0, near));
    var lit = mix(mid_side, glow_side, fade);
    var shade = mix(mix(hex(0x5A5684), hex(0x232B58), near), mix(hex(0x474A7C), hex(0x101639), near), smoothstep(0.0, 26.0, t));
    // The shadow is deepest just behind the crest and lifts further out.
    shade += hex(0x4A5CA0) * 0.22 * smoothstep(0.0, 24.0, -lit_side);

    // Wind ripples follow the ground around each dune.
    let flow = away * 0.34 + 2.4 * fbm(vec2f(p.x * 0.05, p.y * 0.05) + seed, 3) * 3.0 + p.y * mix(1.9, 0.95, near) + 1.2 * sin(p.x * 0.11 + seed);
    let ripple = 0.5 + 0.5 * sin(flow * mix(3.4, 2.4, near));
    let soft = pow(ripple, 2.2);
    lit *= mix(1.0, 0.80 + 0.27 * soft, near * 0.9 + 0.1);
    shade *= mix(1.0, 0.88 + 0.22 * soft, near);
    let grain = hash21(floor(p * 7.0) + seed);
    var out = ink(mix(shade, lit, edge) * (0.965 + 0.07 * grain));
    out.height = 0.32 + 0.22 * exp(-abs(away) / 5.0) + 0.09 * soft * near + 0.1 * near;
    out.rough = 0.6;
    // Silver on the crests.
    out = over(out, foil(hex(0xFFEBC2)), line(away, mix(0.22, 0.42, near)) * exp(-t / mix(9.0, 26.0, near)));
    // Haze between one row and the next.
    out.color = mix(out.color, hex(0xB98C96), (1.0 - near) * 0.55 * smoothstep(0.0, 14.0, p.y - top));
    var back = under;
    back = over(back, out, fill(d));
    return over(back, foil(hex(0xFFE4B4)), line(d, mix(0.20, 0.36, near)) * mix(0.55, 0.85, near));
}

fn palm(under: Ink, p: vec2f, tall: f32, bend: f32) -> Ink {
    var out = under;
    let up = clamp(-p.y / tall, 0.0, 1.0);
    let trunk = max(abs(p.x - bend * up * up) - mix(0.34, 0.2, up), max(p.y, -p.y - tall));
    var d = trunk;
    let head = p - vec2f(bend, -tall);
    for (var i = 0; i < 9; i++) {
        let a = -PI * (0.02 + 0.96 * f32(i) / 8.0);
        let dir = vec2f(cos(a), sin(a) * 0.75);
        let s = clamp(dot(head, dir) / 3.6, 0.0, 1.0);
        let along = dir * 3.6 * s + vec2f(0.0, 2.6 * s * s);
        d = min(d, distance(head, along) - 0.36 * sin(PI * min(s * 0.9 + 0.12, 1.0)));
    }
    return over(out, ink(hex(0x141A3C)), fill(d));
}

fn paint(p: vec2f) -> Ink {
    var out = moon(sky(p), p);
    // The label under the moon's knob keeps a clear strip.
    let strip = box(p - vec2f(0.0, -10.2), vec2f(13.2, 2.6), 2.6);
    out.color = mix(out.color, hex(0xFFF3D8), 0.8 * smoothstep(1.2, -0.8, strip));

    out = sand(out, p, Dune(vec2f(-36.0, -5.0), vec2f(26.0, 20.0), 0.55, 2.0), 7.0, 0.0, 1.0);
    out = sand(out, p, Dune(vec2f(41.0, -6.5), vec2f(17.0, 26.0), -0.6, 2.0), 7.0, 0.05, 2.6);
    out = sand(out, p, Dune(vec2f(9.0, 0.5), vec2f(16.0, 14.0), -0.5, 1.5), 9.0, 0.2, 4.0);
    // An oasis: a pool that holds the moonlight, and three palms.
    let pool = p - vec2f(-15.5, 11.2);
    let shore = length(pool * vec2f(0.16, 0.95)) - 1.25;
    var water = ink(mix(hex(0x2C4A86), hex(0xFFE9BE), smoothstep(2.6, 0.2, abs(pool.x - 3.6)) * (0.55 + 0.45 * sin(pool.y * 9.0 + 2.0 * noise(p * 1.2)))));
    water.rough = 0.08;
    water.height = 0.2;
    out = sand(out, p, Dune(vec2f(27.0, 6.5), vec2f(30.0, 22.0), -0.95, 3.0), 21.0, 0.42, 0.7);
    out = over(out, ink(hex(0x3A3A5E)), smoothstep(0.7, 0.1, shore));
    out = over(out, water, fill(shore));
    out = palm(out, p - vec2f(-24.0, 11.0), 9.5, -1.8);
    out = palm(out, p - vec2f(-21.6, 11.4), 7.2, 1.6);
    out = palm(out, p - vec2f(-7.6, 11.6), 6.0, 1.2);
    out = sand(out, p, Dune(vec2f(-47.0, 12.5), vec2f(24.0, 34.0), 0.80, 4.0), 33.0, 0.65, 3.3);
    out = sand(out, p, Dune(vec2f(22.0, 24.0), vec2f(46.0, 40.0), -0.7, 5.0), 47.0, 1.0, 1.9);

    // Tracks of a caravan that has gone over the hill.
    let t = clamp((p.y - 25.0) / 18.0, 0.0, 1.0);
    let path = 24.0 + 15.0 * t + 4.5 * sin(t * 5.0);
    let step_at = pow(t, 0.7) * 15.0;
    let foot = vec2f(p.x - path - 0.9 * (0.4 + t) * sign(fract(step_at * 0.5) - 0.5), (fract(step_at) - 0.5) * mix(0.7, 1.9, t));
    out.color *= 1.0 - 0.5 * fill(length(foot * vec2f(1.0, 0.9)) - mix(0.25, 0.55, t)) * step(25.4, p.y) * step(p.y, 42.0);

    // Quiet sand under the name, the switch and the footswitch.
    let calm = smoothstep(33.0, 44.0, p.y);
    out.color = mix(out.color, hex(0x141A42), calm * 0.80);
    let plate = box(p - vec2f(-48.0, 38.5), vec2f(9.6, 16.5), 4.0);
    out.color = mix(out.color, hex(0x141A42), 0.75 * smoothstep(3.0, -1.0, plate));

    // Scales of the two outer knobs, in silver.
    for (var i = 0; i < 2; i++) {
        let w = p - vec2f(select(-43.0, 43.0, i == 1), -31.5);
        let r = length(w);
        out.color *= mix(0.6, 1.0, smoothstep(9.5, 17.0, r));
        let label = box(w - vec2f(0.0, 13.3), vec2f(9.0, 2.0), 2.0);
        out.color = mix(out.color, hex(0x1B1F4C), 0.72 * smoothstep(4.0, -0.5, label));
        out = over(out, foil(hex(0xF0D9A8)), line(r - 13.0, 0.3) * step(w.y, 9.6));
        let a = atan2(w.x, -w.y) / (PI / 6.0);
        let off = abs(a - round(a)) * (PI / 6.0) * r;
        out = over(out, foil(hex(0xF0D9A8)), fill(max(off - 0.2, abs(r - 11.6) - 0.7)) * step(abs(round(a)), 5.1));
    }
    let w = p - MOON;
    let r = length(w);
    let a = atan2(w.x, -w.y) / (PI / 6.0);
    let off = abs(a - round(a)) * (PI / 6.0) * r;
    out = over(out, ink(hex(0x4A3B4E)), fill(max(off - 0.25, abs(r - 15.3) - 0.8)) * step(abs(round(a)), 5.1));
    return out;
}
