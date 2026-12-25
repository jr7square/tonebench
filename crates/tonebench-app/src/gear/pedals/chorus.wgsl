// Flat colours with dark key lines and gold contours, like a print from
// several carved blocks.

const MOON: vec2f = vec2f(30.0, -33.5);
const BACK: vec2f = vec2f(-28.0, -10.0);
const HOLLOW: vec2f = vec2f(-9.0, -10.0);

fn at(center: vec2f, radius: f32, angle: f32) -> vec2f {
    return center + radius * vec2f(cos(angle), sin(angle));
}

// A hooked finger of foam from the origin along x, bending towards y.
fn claw(p: vec2f, size: f32) -> f32 {
    let q = p / size;
    let outer = distance(q, vec2f(0.0, 1.0)) - 1.0;
    let inner = distance(q, vec2f(-0.22, 1.22)) - 0.98;
    return max(max(outer, -inner), -q.x - 0.3) * size;
}

// The body of the breaker (x) and its foam (y).
fn breaker(p: vec2f) -> vec2f {
    let back = distance(p, BACK) - 36.0;
    let hollow = 20.0 - distance(p, HOLLOW);
    let body = max(min(back, max(p.x + 9.0, -6.0 - p.y)), hollow);
    var foam = 99.0;
    // Billows along the crest, from the back to the tip.
    for (var k = 0; k < 26; k++) {
        let t = f32(k) / 25.0;
        let h = hash1(f32(k) + 4.0);
        let c = at(BACK, 34.4 - 1.4 * t + 3.4 * (h - 0.5) * (1.0 - t), mix(-2.75, -0.42, t));
        foam = min(foam, distance(p, c) - mix(4.2, 2.1, t) * (0.60 + 0.55 * hash1(f32(k) + 40.0)));
    }
    // Fingers reaching out of the lip.
    for (var k = 0; k < 11; k++) {
        let t = f32(k) / 10.0;
        let h = hash1(f32(k) * 1.3 + 9.0);
        let c = at(BACK, 34.0 - 5.0 * h * (1.0 - t), mix(-1.32, -0.36, t));
        let turn = mix(0.15, 1.15, t) + 0.7 * (h - 0.5);
        let q = rot(-turn) * (p - c);
        foam = min(foam, claw(q, 4.2 + 3.2 * h));
        foam = min(foam, claw(rot(0.75) * q - vec2f(1.0, 0.6), 2.6 + 1.8 * h));
    }
    return vec2f(body, foam);
}

fn swell_edge(x: f32, l: vec4f) -> f32 {
    let u = x / l.z + l.w;
    let k = floor(u);
    let f = fract(u + 0.10 * sin(u * TAU));
    // Rises slowly and drops away under a sharp crest.
    let tall = 0.45 + 0.75 * hash1(k + step(0.5, f) + l.w);
    return l.x - l.y * tall * pow(abs(2.0 * f - 1.0), 1.7) + 1.4 * sin(x * 0.055 + l.w * 9.0);
}

fn gold(tint: u32) -> Ink {
    var g = ink(hex(tint));
    g.foil = 1.0;
    g.rough = 0.22;
    g.height = 0.85;
    return g;
}

fn cartouche(under: Ink, p: vec2f, half: f32) -> Ink {
    let d = box(p, vec2f(half, 2.7), 1.1);
    var paper = ink(hex(0xF4E8CB));
    paper.height = 0.65;
    var out = over(under, paper, fill(d));
    return over(out, ink(hex(0x101C40)), line(d + 0.55, 0.25));
}

fn paint(p: vec2f) -> Ink {
    // The grain of the block shows in every colour.
    let grain = fbm(vec2f(p.x * 0.05 + 0.6 * fbm(p * 0.03, 3), p.y * 1.3), 4);
    let dusk = smoothstep(-62.0, 4.0, p.y);
    var sky = mix(hex(0x0B1B45), hex(0x1F6E86), smoothstep(0.0, 0.62, dusk));
    sky = mix(sky, hex(0xF0C79A), smoothstep(0.55, 1.0, dusk));
    var out = ink(sky * (0.80 + 0.4 * grain));
    out.rough = 0.45;

    // Bands of cloud.
    for (var k = 0; k < 4; k++) {
        let f = f32(k);
        let c = vec2f(array(44.0, -20.0, 60.0, 12.0)[k], array(-3.5, -54.0, -8.5, -4.0)[k]);
        let d = min(box(p - c, vec2f(15.0 - 2.0 * f, 1.3), 1.3), box(p - c - vec2f(7.0, 2.6), vec2f(11.0, 1.3), 1.3));
        out = over(out, ink(mix(sky, mix(hex(0x3E93A0), hex(0xFBE6C2), dusk), 0.5)), fill(d) * step(26.0, distance(p, MOON)));
    }

    // The moon, with a dial of rays cut into its rim.
    let m = distance(p, MOON);
    let halo = smoothstep(46.0, 25.0, m);
    out.color += hex(0xBFD8C8) * halo * halo * 0.12;
    out.glow += hex(0xCFE8D8) * halo * halo * 0.16;
    var moon = ink(hex(0xF7EBCB) * (0.90 + 0.12 * grain));
    let seas = fbm(p * 0.085 + 5.0, 4);
    moon.color = mix(moon.color, hex(0xC9C7A8), smoothstep(0.50, 0.56, seas) * 0.55);
    moon.glow = hex(0xF4E6BC) * 0.27;
    moon.height = 0.7;
    out = over(out, moon, fill(m - 24.5));
    out = over(out, gold(0xE5B765), line(m - 24.5, 0.8));
    let q = p - MOON;
    let a = atan2(q.x, -q.y) / (PI / 6.0);
    let near = round(a);
    let mark = max(abs(a - near) * (PI / 6.0) * m - 0.28, abs(m - 16.0) - 1.1);
    out = over(out, ink(hex(0x173A5E)), fill(mark) * step(abs(near), 5.1));

    // Far swells.
    let layers = array(vec4f(1.0, 7.0, 23.0, 0.80), vec4f(7.0, 8.0, 31.0, 0.80),
        vec4f(34.0, 9.0, 37.0, 0.62), vec4f(57.0, 7.0, 26.0, 0.10));
    let deep = array(hex(0x2B8590), hex(0x0D2352), hex(0x14597A), hex(0x0A1B42));
    let pale = array(hex(0x9CCFC0), hex(0x1C5C86), hex(0x5FB0B4), hex(0x1F6C90));
    for (var i = 0; i < 4; i++) {
        // The great wave stands behind the nearer swells.
        if i == 1 && p.x < 22.0 && p.y < 16.0 {
            let w = breaker(p);
            let shade = breaker(p - vec2f(1.0, 1.6));
            let d1 = max(36.0 - distance(p, BACK), 0.0);
            let d2 = max(distance(p, HOLLOW) - 20.0, 0.0);
            let t = d2 / max(d1 + d2, 0.01);
            out.color *= 1.0 - 0.45 * smoothstep(1.2, -1.0, min(shade.x, shade.y));
            let s = fract(t * 6.0 + 0.05);
            let band = step(0.42, s);
            var water = ink(mix(hex(0x0C2558), mix(hex(0x2F8E9C), hex(0xA8D9C8), step(t, 0.17)), band) * (0.8 + 0.4 * grain));
            water.height = 0.55 + 0.1 * band;
            water.glow = hex(0x1C7C90) * 0.10 * band;
            out = over(out, water, fill(w.x));
            out = over(out, gold(0xE0AE58), fill(w.x) * fill((abs(s - 0.42) - 0.035) * (d1 + d2) / 6.0));
            out = over(out, ink(hex(0x0A1638)), line(w.x, 0.6));
            // Foam: paper with a key line and a shaded inner side.
            var foam = ink(hex(0xFBF1D8) * (0.92 + 0.1 * grain));
            foam.height = 0.85;
            foam.glow = hex(0xDDF2E4) * 0.10;
            out = over(out, ink(hex(0x0A1638)), fill(w.y - 0.45));
            out = over(out, foam, fill(w.y));
            // Shaded where it hangs over.
            let below = breaker(p + vec2f(0.4, 1.1)).y;
            out = over(out, ink(hex(0x8CC4C4)), fill(w.y) * fill(-0.2 - below));
            // Specks thin out towards the crest.
            let cell = floor(p / 1.5);
            let speck = distance(p / 1.5, cell + 0.25 + 0.5 * hash22(cell)) * 1.5;
            out = over(out, ink(hex(0x2B7F92)), fill(speck - 0.24) * fill(w.y + 0.9) * step(hash21(cell), smoothstep(1.0, 0.35, t)));
            // Spray.
            for (var k = 0; k < 16; k++) {
                let h = hash22(vec2f(f32(k), 3.0));
                let c = vec2f(1.0 + 15.0 * h.x, -44.0 + 30.0 * h.y);
                out = over(out, foam, fill(distance(p, c) - 0.25 - 0.55 * hash1(f32(k))));
            }
        }
        let l = layers[i];
        let y = swell_edge(p.x, l);
        let slope = (swell_edge(p.x + 0.2, l) - swell_edge(p.x - 0.2, l)) / 0.4;
        let d = (y - p.y) / sqrt(1.0 + slope * slope);
        let under = p.y - y;
        out.color *= 1.0 - 0.4 * smoothstep(2.4, 0.0, -under) * step(under, 0.0);
        // Lines echo the crest and open up further down.
        let s = sqrt(max(under, 0.0)) * 1.35;
        let band = step(0.62, fract(s));
        var water = ink(mix(deep[i], pale[i], band * smoothstep(6.5, 1.0, s)) * (0.8 + 0.4 * grain));
        water.height = 0.5 + 0.1 * f32(i);
        water.glow = pale[i] * band * 0.08 * smoothstep(5.0, 1.0, s);
        out = over(out, water, fill(d));
        // A beaded edge of foam.
        var foam = max(d, under - 0.9);
        for (var k = -1; k <= 1; k++) {
            let b = floor(p.x / 2.3) + f32(k);
            let h = hash22(vec2f(b, f32(i)));
            let x = (b + 0.5 + 0.7 * (h.x - 0.5)) * 2.3;
            let size = 0.75 + 1.15 * h.y;
            foam = min(foam, distance(p, vec2f(x, swell_edge(x, l) + 0.9)) - size);
        }
        out = over(out, ink(hex(0x0A1638)), fill(foam - 0.4));
        out = over(out, ink(hex(0xF8EDD2)), fill(foam));
        out = over(out, gold(0xE8BA68), line(under - 4.4, 0.45) * smoothstep(0.0, 1.0, under));
    }

    // The printer's seal around the lamp.
    let seal = box(p - vec2f(-50.0, -50.0), vec2f(4.3, 4.3), 0.9);
    var red = ink(hex(0xC8321E) * (0.85 + 0.3 * grain));
    red.height = 0.6;
    out = over(out, red, fill(seal));
    out = over(out, ink(hex(0xF4E3C4)), line(seal + 0.7, 0.3));

    out = cartouche(out, p - vec2f(30.0, -16.2), 7.0);
    out = cartouche(out, p - vec2f(-9.0, 2.8), 8.2);
    out = cartouche(out, p - vec2f(-44.0, 46.8), 7.4);
    out = cartouche(out, p - vec2f(-20.5, 46.8), 8.2);
    return cartouche(out, p - vec2f(3.0, 46.8), 5.8);
}
