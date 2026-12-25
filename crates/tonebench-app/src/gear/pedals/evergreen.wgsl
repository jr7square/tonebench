// The first sun of the day falls between tall firs. Mist lies in the clearing, and
// ferns stand along a small brook.

const SUN: vec2f = vec2f(13.0, -47.0);

// A fir that stands at `p` = 0: how much of it is here, and how light it is.
fn fir(p: vec2f, height: f32, seed: f32) -> vec2f {
    let t = -p.y / height;
    if t < -0.02 || t > 1.02 || abs(p.x) > 0.3 * height {
        return vec2f(0.0);
    }
    // Boughs hang down from the trunk, in uneven tiers.
    let side = sign(p.x) * 3.7 + seed;
    let rag = fbm(vec2f(p.x * 44.0, p.y * 15.0) / height + seed, 4) - 0.5;
    let droop = t + abs(p.x) / height * (0.5 + 0.3 * hash21(vec2f(floor(t * 9.0), side))) * 1.1 + 0.075 * rag;
    let tiers = droop * 17.0 + 0.8 * noise(vec2f(droop * 7.0, side));
    let tier = floor(tiers);
    let f = fract(tiers);
    let reach = 0.75 + 0.5 * hash21(vec2f(tier, side));
    let needles = 0.030 * (fbm(p * 26.0 / height + seed, 4) - 0.5) + 0.012 * (noise(p * 95.0 / height) - 0.5);
    let wide = (0.215 * pow(saturate(1.0 - t), 0.85) + 0.004) * reach * (0.62 + 0.42 * (1.0 - f)) + needles;
    let trunk = 0.012 * (1.1 - t);
    let d = min(abs(p.x) / height - wide * step(0.07, t), abs(p.x) / height - trunk);
    let light = saturate(0.18 + 0.75 * f * (1.0 - 0.6 * smoothstep(0.86, 1.0, f)) - 0.4 * abs(p.x) / (0.2 * height) + 1.7 * (fbm(vec2f(p.x * 70.0, p.y * 40.0) / height + seed, 4) - 0.5));
    return vec2f(smoothstep(0.0, -0.006, d), light);
}

fn forest(under: Ink, p: vec2f, ground: f32, height: f32, gap: f32, seed: f32, dark: vec3f, light: vec3f, haze: vec3f) -> Ink {
    var out = under;
    let cell = floor(p.x / gap);
    for (var i = -2; i <= 2; i++) {
        let c = cell + f32(i);
        let h = hash22(vec2f(c, seed));
        let x = (c + 0.5 + 0.7 * (h.x - 0.5)) * gap;
        let tall = height * (0.68 + 0.5 * h.y);
        let foot = ground + 3.0 * (hash1(c + seed) - 0.5);
        let tree = fir(p - vec2f(x, foot), tall, c * 1.7 + seed);
        // The side towards the sun is lighter; the foot is lost in mist.
        let to_sun = saturate(0.5 + 0.09 * (p.x - x) * sign(SUN.x - x));
        var i2 = ink(mix(dark, light, tree.y * (0.45 + 0.55 * to_sun)));
        let up = saturate((foot - p.y) / tall);
        i2.color = mix(i2.color, haze, 0.75 * pow(1.0 - up, 2.6));
        i2.height = 0.10 + 0.12 * tree.y * up;
        i2.rough = 0.85;
        out = over(out, i2, tree.x);
    }
    return out;
}

// A trunk close to us, with deep bark.
fn trunk(under: Ink, p: vec2f, x: f32, half: f32, seed: f32) -> Ink {
    let foot = max(p.y - 30.0, 0.0);
    let wide = half + 0.010 * foot * foot + 1.2 * (fbm(vec2f(p.y * 0.07, seed), 3) - 0.5);
    let q = (p.x - x - 0.6 * sin(p.y * 0.03 + seed)) / wide;
    let d = (abs(q) - 1.0) * wide;
    var out = under;
    out.color *= mix(0.6, 1.0, smoothstep(0.0, 5.0, d));
    let flakes = ridged(vec2f(asin(clamp(q, -1.0, 1.0)) * half * 0.75 + seed, p.y * 0.11 + 0.5 * noise(p * 0.5)), 5);
    let to_sun = sign(SUN.x - x);
    let lit = saturate(0.10 + 0.95 * pow(saturate(0.5 + 0.5 * q * to_sun), 2.6));
    var bark = ink(mix(hex(0x120E0A), hex(0xC08A50), saturate(lit * (2.4 * flakes * flakes + 0.05))));
    let moss = smoothstep(0.45, 0.7, fbm(p * vec2f(0.18, 0.07) + seed, 4) + 0.010 * (p.y - 10.0));
    bark.color = mix(bark.color, mix(hex(0x12240C), hex(0x7E9A34), lit * (0.4 + flakes)), moss * 0.75);
    bark.height = 0.45 + 0.5 * flakes;
    bark.rough = 0.9;
    return over(out, bark, fill(d));
}

// A frond that starts at `p` = 0 and bends over.
fn frond(under: Ink, p: vec2f, angle: f32, long: f32, bend: f32, tone: f32) -> Ink {
    let q = rot(-angle) * p;
    let t = -q.y / long;
    if t < 0.0 || t > 1.0 {
        return under;
    }
    let x = q.x - bend * long * t * t;
    let wide = long * 0.20 * pow(sin(PI * pow(t, 0.7)), 0.8) * (1.0 - 0.25 * t) + 0.02;
    let along = t * long / 0.85 + abs(x) * -0.55;
    let leaf = abs(fract(along) - 0.5) * 2.0;
    let blade = max(abs(x) - wide * (0.86 + 0.14 * noise(vec2f(floor(along), tone * 9.0))), (leaf - 0.80 + 0.45 * abs(x) / wide) * 0.42);
    let d = min(blade, abs(x) - 0.12);
    let shade = saturate(0.35 + 0.55 * t + 0.25 * (0.5 - leaf) + 0.15 * sign(x * bend));
    var green = ink(mix(hex(0x0E2A10), mix(hex(0x5E9A2E), hex(0xD2E060), tone), shade * (0.55 + 0.45 * tone)));
    green.height = 0.75;
    green.rough = 0.6;
    var out = under;
    out.color *= mix(0.72, 1.0, smoothstep(0.0, 1.0, d + 0.3));
    return over(out, green, fill(d));
}

fn fern(under: Ink, p: vec2f, size: f32, seed: f32, tone: f32) -> Ink {
    var out = under;
    for (var i = 0; i < 9; i++) {
        // From the outside to the middle.
        let k = select(f32(i / 2) - 4.0, 4.0 - f32(i / 2), i % 2 == 1);
        let h = hash22(vec2f(f32(i), seed));
        let angle = k * 0.34 + 0.15 * (h.x - 0.5);
        out = frond(out, p, angle, size * (0.8 + 0.35 * h.y), 0.10 * k + 0.05 * (h.x - 0.5), saturate(tone + 0.3 * (h.y - 0.5)));
    }
    return out;
}

fn paint(p: vec2f) -> Ink {
    let sun = distance(p, SUN);
    // Morning light through the haze.
    let gold = hex(0xFFE9A8);
    var out = ink(mix(hex(0xFFF0B8), hex(0x7FB08A), smoothstep(0.0, 75.0, sun)));
    out.color = mix(out.color, hex(0x4E8F7E), 0.55 * smoothstep(20.0, 90.0, sun));
    out.glow = gold * 0.35 * exp(-sun * 0.07);
    out.height = 0.05;

    let haze = mix(hex(0xF6E9A6), hex(0x9CC79A), smoothstep(5.0, 65.0, sun));
    out = forest(out, p, 14.0, 62.0, 8.0, 3.0, mix(hex(0x6FA287), haze, 0.55), mix(hex(0xA7C98E), haze, 0.5), haze);
    out.color = mix(out.color, haze, 0.25);
    out = forest(out, p, 20.0, 74.0, 13.0, 11.0, mix(hex(0x37705A), haze, 0.18), mix(hex(0x9AC070), haze, 0.25), haze);

    // Beams from the sun, broken by the crowns.
    let away = p - SUN;
    let a = atan2(away.x, away.y);
    let beam = pow(fbm(vec2f(a * 7.0 + 3.0, 1.0), 3), 1.6) * 1.9 * (0.65 + 0.5 * noise(vec2f(a * 34.0, 5.0)));
    let falls = beam * smoothstep(2.0, 18.0, sun) * smoothstep(100.0, 25.0, sun) * smoothstep(1.75, 0.9, abs(a));
    out.color = mix(out.color, gold, saturate(0.75 * falls));
    out.glow += gold * 0.16 * falls;

    out = forest(out, p + vec2f(4.0, 0.0), 29.0, 92.0, 31.0, 23.0, hex(0x0E2E22), hex(0x6E9A3E), mix(haze, hex(0x4E8F6A), 0.45));

    // Mist, thicker near the ground.
    let drift = fbm(vec2f(p.x * 0.035, p.y * 0.12) + 0.5 * fbm(p * 0.06, 3), 5);
    let mist = smoothstep(-12.0, 22.0, p.y) * smoothstep(0.30, 0.75, drift) * 0.55;
    out.color = mix(out.color, haze * 0.95, mist);

    // The floor of the forest: moss, light where the beams meet it.
    let edge = 21.0 + 3.0 * (fbm(vec2f(p.x * 0.09, 3.0), 4) - 0.5) + 0.0016 * p.x * p.x;
    let depth = p.y - edge;
    if depth > -1.0 {
        let near = saturate(depth / 40.0);
        let tufts = fbm(p * vec2f(0.55, 1.1) * mix(1.8, 0.8, near), 5);
        let lumps = fbm(p * vec2f(0.09, 0.22) + 5.0, 3);
        let warm = saturate(0.25 + 0.8 * beam) * exp(-near * 1.5);
        var moss = ink(mix(hex(0x0C1F0E), mix(hex(0x47702A), hex(0xE2E070), warm), saturate(0.15 + 1.5 * (tufts - 0.32) + 0.7 * (lumps - 0.5))));
        moss.color = mix(moss.color, haze, 0.65 * exp(-max(depth, 0.0) * 0.22));
        moss.height = 0.25 + 0.5 * tufts;
        moss.rough = 0.95;
        out = over(out, moss, smoothstep(-0.4, 0.6, depth));
        // The brook winds towards us and mirrors the light.
        let t = saturate(depth / 40.0);
        let middle = 7.0 - 8.0 * t + 9.0 * sin(t * 6.5 + 0.3) * (0.35 + 0.65 * t);
        let half = 0.7 + 10.0 * t * t + 2.5 * t + 1.6 * t * (fbm(vec2f(p.y * 0.25, 7.0), 3) - 0.5);
        let bank = abs(p.x - middle) - half;
        out.color *= mix(0.45, 1.0, smoothstep(-0.2, 1.6 * t + 0.4, bank));
        let ripple = fbm(vec2f(p.x * 0.16, p.y * (1.7 - 0.9 * t)), 4);
        var water = ink(mix(hex(0xE6F2C4), hex(0x17594E), smoothstep(-0.15, 1.0, t + 1.9 * (ripple - 0.5))));
        water.color += hex(0xFFEFB4) * 0.40 * smoothstep(0.52, 0.66, ripple) * (1.0 - 0.6 * t);
        water.glow = gold * 0.10 * (1.0 - t) * smoothstep(0.45, 0.7, ripple);
        water.rough = 0.1;
        water.height = 0.12 + 0.1 * ripple;
        out = over(out, water, fill(bank) * smoothstep(0.0, 1.5, depth));
    }

    out = trunk(out, p, -46.0, 5.2, 2.0);
    out = trunk(out, p, 48.5, 4.2, 9.0);

    // Dust in the beams.
    let grid = floor(p * 0.30);
    let speck = distance(fract(p * 0.30), 0.2 + 0.6 * hash22(grid + 4.0)) / 0.30;
    let mote = smoothstep(0.42, 0.10, speck) * step(0.72, hash21(grid)) * saturate(1.5 * falls) * step(p.y, 24.0);
    out.color += gold * mote * 0.5;
    out.glow += gold * mote * 0.35;

    out = fern(out, p - vec2f(-40.0, 42.0), 14.0, 5.0, 0.62);
    out = fern(out, p - vec2f(41.0, 34.0), 11.0, 8.0, 0.75);
    out = fern(out, p - vec2f(-43.0, 62.0), 17.0, 13.0, 0.25);
    out = fern(out, p - vec2f(47.0, 63.0), 16.0, 21.0, 0.25);

    // A quiet place for the name.
    let name = box(p - vec2f(-13.0, 45.5), vec2f(28.0, 7.0), 7.0);
    let quiet = 1.0 - smoothstep(-4.0, 6.0, name);
    out.color = mix(out.color, hex(0x0A1E14), 0.80 * quiet);
    out.height = mix(out.height, 0.12, quiet);
    out.glow *= 1.0 - quiet;

    // Slices of wood around the controls.
    let places = array(vec4f(-34.0, -2.5, 8.5, 11.7), vec4f(0.0, 3.5, 11.5, 7.0), vec4f(34.0, -2.5, 8.5, 7.0));
    for (var i = 0; i < 3; i++) {
        let c = places[i];
        let q = p - c.xy;
        let r = length(q) + 0.35 * (fbm(q * 0.35 + f32(i) * 9.0, 3) - 0.5);
        let label = box(q - vec2f(0.0, c.z + 4.9), vec2f(c.w, 2.5), 1.2);
        out.color *= mix(0.45, 1.0, smoothstep(0.0, 3.2, min(length(q - vec2f(0.8, 1.5)) - c.z - 3.4, label)));
        let ring = 0.5 + 0.5 * sin(r * 5.2 + 3.0 * fbm(q * 0.25, 3));
        let crack = smoothstep(0.985, 1.0, noise(vec2f(atan2(q.y, q.x) * 6.0, f32(i))));
        var wood = ink(mix(hex(0xA87038), hex(0xE6BC78), 0.25 + 0.6 * ring) * (0.85 + 0.25 * noise(q * 2.0)) * (1.0 - 0.5 * crack));
        wood.height = 0.6 + 0.06 * ring;
        wood.rough = 0.6;
        out = over(out, wood, fill(r - c.z - 3.4));
        var bark = ink(hex(0x3A2413) * (0.6 + 0.9 * noise(vec2f(atan2(q.y, q.x) * 14.0, r))));
        bark.height = 0.7;
        bark.rough = 0.95;
        out = over(out, bark, line(r - c.z - 3.1, 1.0));
        let turn = atan2(q.x, -q.y) / (PI / 6.0);
        let off = abs(turn - round(turn)) * (PI / 6.0) * length(q);
        out = over(out, ink(hex(0x3A2413)), fill(max(off - 0.2, abs(length(q) - c.z - 1.6) - 0.6)) * step(abs(round(turn)), 5.1));
        var plate = ink(hex(0x142A1A));
        plate.height = 0.75;
        out = over(out, plate, fill(label));
        out = over(out, ink(hex(0xCDB36A)), line(label, 0.4));
    }
    return out;
}
