// A great comet over fields of lavender, a while after sunset. Its light is the
// status light, and in the chapel on the hill the lamps are lit.

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.22;
    out.height = 0.8;
    return out;
}

// A dark plate behind a knob and its label, with a scale around the knob.
fn dial(under: Ink, p: vec2f, at: vec2f, r: f32, half: f32, base: vec3f, trim: vec3f) -> Ink {
    var out = under;
    let w = p - at;
    let d = length(w);
    let plate = min(d - r - 2.8, box(w - vec2f(0.0, r + 4.8), vec2f(half, 2.3), 2.3));
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 4.0, plate));
    var plain = ink(base);
    plain.height = 0.3;
    out = over(out, plain, fill(plate));
    let metal = foil(trim);
    out = over(out, metal, line(plate, 0.5));
    let a = atan2(w.x, -w.y) / (PI / 6.0);
    let off = abs(a - round(a)) * (PI / 6.0) * d;
    return over(out, metal, fill(max(off - 0.2, abs(d - r - 1.4) - 0.6)) * step(abs(round(a)), 5.1));
}

const HEAD: vec2f = vec2f(-24.0, -4.0);
const HORIZON: f32 = 27.0;

fn stars(p: vec2f, size: f32, seed: f32) -> vec3f {
    let q = p / size + seed;
    let c = floor(q);
    let h = hash22(c + seed);
    let r = distance(q, c + 0.15 + 0.7 * h) * size;
    let bright = pow(hash21(c + 5.0 + seed), 5.0);
    let tint = mix(hex(0xFFD9A8), hex(0xBBD6FF), hash21(c + 9.0));
    return tint * bright * (exp(-r * r / 0.05) + 0.12 * exp(-r / 0.5));
}

fn heavens(p: vec2f) -> vec3f {
    let up = clamp((HORIZON - p.y) / (HORIZON + 62.5), 0.0, 1.0);
    var sky = mix(hex(0xF08A4B), hex(0xB4527A), smoothstep(0.0, 0.16, up));
    sky = mix(sky, hex(0x32407F), smoothstep(0.10, 0.38, up));
    sky = mix(sky, hex(0x0A1238), smoothstep(0.32, 0.95, up));
    let dark = smoothstep(0.18, 0.6, up);
    let haze = fbm(rot(0.6) * p * vec2f(0.02, 0.06), 5);
    sky += hex(0x4A5FB8) * 0.25 * smoothstep(0.5, 0.8, haze) * dark;
    sky += (stars(p, 4.0, 1.0) + 1.4 * stars(p, 9.0, 4.0) + stars(p, 2.3, 8.0) * 0.5) * dark;

    let w = p - HEAD;
    // A tail of gas, straight away from the sun, in blue threads.
    let gas = normalize(vec2f(0.60, -0.80));
    let a = dot(w, gas);
    let c = dot(w, vec2f(-gas.y, gas.x));
    let spread = 0.9 + 0.075 * max(a, 0.0);
    let knots = 0.75 + 0.5 * noise(vec2f(a * 0.10, c * 0.4));
    let threads = 0.55 + 0.75 * pow(noise(vec2f(c / spread * 5.0 + 0.4 * sin(a * 0.12), a * 0.012 + 3.0)), 1.6);
    let ion = smoothstep(-1.0, 3.0, a) * exp(-pow(c / spread, 2.0)) * exp(-max(a, 0.0) / 62.0) * threads * knots;
    sky += hex(0x5FB4FF) * 0.95 * ion;
    // One of dust, wide and bent, which lags behind.
    let dust = normalize(vec2f(0.74, -0.67));
    let b = dot(w, dust);
    let bent = dot(w, vec2f(-dust.y, dust.x)) - 0.0048 * b * b * step(0.0, b);
    let wide = 1.6 + 0.20 * max(b, 0.0);
    let g = bent / wide;
    // Brighter on the outer edge, with faint bands across.
    let body = exp(-pow(select(g * 1.25, g * 2.6, g < 0.0), 2.0));
    let ray = 0.8 + 0.35 * noise(vec2f(g * 7.0, b * 0.02)) + 0.12 * sin(b * 0.35 - 4.0 * g);
    let trail = smoothstep(-1.5, 4.0, b) * body * exp(-max(b, 0.0) / 46.0) * ray;
    sky += mix(hex(0xFFF0CF), hex(0xF3A874), smoothstep(0.0, 70.0, b)) * 1.05 * trail;
    // The head, blown back.
    let r = length(w);
    sky += hex(0xCFF3E2) * (0.9 * exp(-r / 2.6) + 0.28 * exp(-r / 8.0));
    return sky;
}

fn hill(x: f32, high: f32, scale: f32, seed: f32) -> f32 {
    return high - 16.0 * (fbm(vec2f(x * scale, seed), 5) - 0.42);
}

fn paint(p: vec2f) -> Ink {
    var out = ink(heavens(p));
    let w = p - HEAD;
    let r = length(w);
    out.glow = hex(0xBFE9FF) * (0.55 * exp(-r / 5.0) + 0.05 * exp(-r / 30.0));
    out.height = 0.4;

    // Ranges, each darker and nearer.
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let crest = hill(p.x, 13.0 + 5.5 * n, 0.028 + 0.012 * n, 3.0 + 6.0 * n);
        let d = p.y - crest;
        var rock = ink(mix(mix(hex(0x7A4A7C), hex(0x2E2E5E), n / 2.0), hex(0xD98067), 0.35 * exp(-max(HORIZON - p.y, 0.0) / 5.0) * (1.0 - n / 2.5)));
        let face = ridged(vec2f(p.x * 0.10 + 0.05 * d, p.y * 0.07 + n), 4);
        rock.color *= 0.75 + 0.5 * face;
        rock.height = 0.45 + 0.1 * n;
        out = over(out, rock, fill(-d));
        out = over(out, foil(hex(0xFFC79A)), line(d, 0.28) * 0.7 * (1.0 - n / 3.0));
        out.glow *= 1.0 - fill(-d);
    }
    // The chapel on its hill.
    let o = p - vec2f(4.0, 17.0);
    let spur = p.y - (18.8 + 0.010 * o.x * o.x + 0.8 * noise(vec2f(p.x * 0.3, 2.0)));
    let meadow = mix(hex(0x3A2F63), hex(0x171A3E), smoothstep(0.0, 9.0, spur));
    out = over(out, ink(meadow), fill(-spur));
    let nave = box(o - vec2f(2.6, 0.4), vec2f(5.2, 2.6), 0.1);
    let tower = box(o - vec2f(-4.2, -2.2), vec2f(1.9, 5.2), 0.1);
    let stone = ink(mix(hex(0xF0CDBE), hex(0x5A4B80), smoothstep(-6.0, 7.0, o.x)));
    var wall = stone;
    wall.height = 0.7;
    wall.color *= 0.88 + 0.2 * noise(p * vec2f(1.6, 2.6));
    let roof = max(abs(o.y + 3.4) - 1.5, abs(o.x - 2.6) - 5.0 - 0.45 * (o.y + 3.4));
    var tiles = ink(mix(hex(0xA34F4A), hex(0x4A2A55), smoothstep(-3.0, 8.0, o.x)));
    tiles.color *= 0.85 + 0.25 * step(0.5, fract(o.y * 1.6));
    tiles.height = 0.8;
    out = over(out, wall, fill(nave));
    out = over(out, tiles, fill(roof));
    out = over(out, wall, fill(tower));
    let up = (o.y + 12.6) / 5.2;
    let spire = max(abs(o.x + 4.2) - 2.3 * up, max(-up, up - 1.0) * 5.2);
    out = over(out, tiles, fill(spire));
    out = over(out, foil(hex(0xF6D9B4)), fill(min(box(o - vec2f(-4.2, -13.6), vec2f(0.16, 1.4), 0.0), box(o - vec2f(-4.2, -14.0), vec2f(0.65, 0.16), 0.0))));
    var lamp = ink(hex(0xFFCF7A));
    lamp.glow = hex(0xFFB450) * 0.8;
    for (var i = 0; i < 4; i++) {
        let at = select(vec2f(-0.2 + 2.6 * f32(i), 0.4), vec2f(-4.2, -4.4), i == 3);
        let w = o - at;
        let window = max(abs(w.x) - 0.5, max(w.y - 1.1, length(w - vec2f(0.0, -0.5)) - select(0.5, 9.0, w.y > -0.5)));
        out = over(out, lamp, fill(window));
    }
    // Cypresses beside it.
    for (var i = 0; i < 5; i++) {
        let n = f32(i);
        let x = select(-12.0 - 4.2 * n, 13.5 + 3.8 * (n - 3.0), i > 2);
        let high = 8.5 - 1.3 * f32(i % 3);
        let foot = 19.4 + 0.010 * x * x;
        let t = clamp((foot - p.y) / high, 0.0, 1.0);
        let wide = 1.25 * pow(t + 0.06, 0.35) * sqrt(max(1.0 - t, 0.0));
        let edge = 0.25 * (noise(p * 2.4) - 0.5);
        let tree = max(abs(p.x - 4.0 - x) - wide - edge, max(foot - high - p.y, p.y - foot));
        out = over(out, ink(mix(hex(0x11152F), hex(0x3B3560), smoothstep(0.4, -1.0, p.x - 4.0 - x))), fill(tree));
    }

    // Rows of lavender that run to one point on the horizon.
    let deep = p.y - HORIZON + 1.0 * noise(vec2f(p.x * 0.05, 5.0));
    let near = max(deep, 0.0) + 3.2;
    let lane = (p.x + 10.0) / near;
    let row = lane * 1.55 + 0.05 * sin(near * 0.5);
    let bush = abs(fract(row) - 0.5) * 2.0;
    let clump = noise(vec2f(floor(row) * 7.3, 70.0 / near)) - 0.5;
    let bloom = smoothstep(0.72, 0.45, bush + 0.28 * clump);
    let speckle = noise(vec2f(lane * 46.0, 420.0 / near));
    let far_off = exp(-max(deep, 0.0) / 13.0);
    var field = ink(mix(hex(0x1B1530), mix(hex(0x54409C), hex(0xB98BE0), speckle), bloom) * mix(0.42, 1.0, far_off));
    field.color += hex(0xF08A6A) * 0.22 * far_off * bloom;
    field.color += hex(0x9FD4FF) * 0.10 * bloom * speckle;
    field.height = 0.25 + 0.45 * bloom * (0.6 + 0.4 * speckle);
    field.rough = 0.7;
    // Night gathers under the name.
    field.color *= mix(1.0, 0.33, smoothstep(6.0, 15.0, deep));
    out = over(out, field, fill(-deep));

    let silver = hex(0xF6D3A4);
    out = dial(out, p, vec2f(-47.0, -37.5), 8.5, 8.6, hex(0x0A1030), silver);
    return dial(out, p, vec2f(45.0, 1.5), 12.0, 8.0, hex(0x0A1030), silver);
}
