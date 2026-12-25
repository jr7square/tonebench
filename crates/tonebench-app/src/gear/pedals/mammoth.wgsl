// The last light over an ice-age plain. The mammoth walks towards it, so the
// light runs along its brow, its tusks and the hair on its back.

const GROUND: f32 = 28.0;
const SUN: vec2f = vec2f(-24.0, -9.0);
// Where the animal stands.
const AT: vec2f = vec2f(6.0, 0.0);

fn foil(color: vec3f) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.22;
    out.height = 0.9;
    return out;
}

// A sunken plate for a knob of radius `k.z` and its label, `k.w` to each side.
fn well(under: Ink, p: vec2f, k: vec4f, ground: vec3f, metal: vec3f) -> Ink {
    let w = p - k.xy;
    let r = length(w);
    let plate = min(r - k.z - 2.5, box(w - vec2f(0.0, k.z + 4.8), vec2f(k.w, 2.3), 2.3));
    var out = under;
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 4.0, plate));
    out.glow *= smoothstep(0.0, 3.0, plate);
    var base = ink(ground);
    base.height = 0.3;
    out = over(out, base, fill(plate));
    out = over(out, foil(metal), line(plate, 0.42));
    let a = atan2(w.x, -w.y) / (PI / 6.0);
    let off = abs(a - round(a)) * (PI / 6.0) * r;
    return over(out, foil(metal), fill(max(off - 0.18, abs(r - k.z - 1.35) - 0.55)) * step(abs(round(a)), 5.1));
}

// Outlines, walking to the left.
const BODY = array<vec2f, 43>(
    vec2f(6.0, -36.0), vec2f(11.0, -40.0), vec2f(16.0, -42.3), vec2f(22.0, -42.2), vec2f(28.0, -39.8),
    vec2f(35.0, -35.0), vec2f(43.0, -30.0), vec2f(51.0, -25.8), vec2f(58.0, -21.4), vec2f(63.5, -15.6),
    vec2f(66.8, -8.6), vec2f(68.0, -1.0), vec2f(67.6, 6.0), vec2f(67.8, 12.0), vec2f(69.0, 18.0),
    vec2f(70.6, 23.5), vec2f(71.2, 28.3), vec2f(60.4, 28.8), vec2f(59.6, 25.5), vec2f(58.4, 20.5),
    vec2f(56.0, 15.5), vec2f(51.0, 13.0), vec2f(44.0, 14.8), vec2f(37.0, 16.4), vec2f(30.0, 16.8),
    vec2f(25.0, 15.6), vec2f(22.6, 19.0), vec2f(21.4, 23.5), vec2f(21.6, 28.4), vec2f(10.0, 28.8),
    vec2f(9.2, 26.2), vec2f(10.4, 21.0), vec2f(10.2, 15.0), vec2f(8.2, 10.0), vec2f(4.0, 6.5),
    vec2f(0.0, 2.0), vec2f(-3.0, -4.0), vec2f(-4.0, -12.0), vec2f(-4.0, -18.0), vec2f(-3.0, -24.0),
    vec2f(-1.0, -29.0), vec2f(1.0, -32.0), vec2f(3.0, -34.5),
);
const HEAD = array<vec2f, 38>(
    vec2f(7.0, -27.0), vec2f(6.6, -34.0), vec2f(4.4, -40.4), vec2f(1.4, -45.2), vec2f(-2.4, -48.0),
    vec2f(-6.4, -48.4), vec2f(-10.0, -46.4), vec2f(-12.4, -42.4), vec2f(-13.8, -37.0), vec2f(-15.6, -31.0),
    vec2f(-17.8, -25.0), vec2f(-19.6, -18.0), vec2f(-20.8, -10.0), vec2f(-21.4, -2.0), vec2f(-21.6, 6.0),
    vec2f(-22.4, 11.6), vec2f(-24.6, 15.0), vec2f(-28.0, 16.2), vec2f(-31.0, 15.0), vec2f(-32.8, 15.6),
    vec2f(-33.2, 18.0), vec2f(-31.0, 20.2), vec2f(-27.0, 21.0), vec2f(-22.6, 20.0), vec2f(-19.2, 17.0),
    vec2f(-17.2, 12.6), vec2f(-16.2, 6.0), vec2f(-15.2, 0.0), vec2f(-13.4, -4.6), vec2f(-10.6, -4.0),
    vec2f(-7.6, -1.4), vec2f(-4.4, -1.6), vec2f(-1.0, -4.6), vec2f(2.0, -9.0), vec2f(4.6, -13.4),
    vec2f(6.4, -18.0), vec2f(7.2, -22.0), vec2f(7.4, -25.0),
);
fn step_out(p: vec2f, a: vec2f, b: vec2f, near: vec2f) -> vec2f {
    let e = b - a;
    let w = p - a;
    let q = w - e * clamp(dot(w, e) / dot(e, e), 0.0, 1.0);
    let c = vec3<bool>((p.y >= a.y), (p.y < b.y), (e.x * w.y > e.y * w.x));
    return vec2f(min(near.x, dot(q, q)), select(near.y, -near.y, all(c) || !any(c)));
}

// Signed distances to the outlines.
fn body(p: vec2f) -> f32 {
    var near = vec2f(1e6, 1.0);
    for (var i = 0; i < 43; i++) {
        near = step_out(p, BODY[i], BODY[(i + 1) % 43], near);
    }
    return near.y * sqrt(near.x);
}

fn head(p: vec2f) -> f32 {
    var near = vec2f(1e6, 1.0);
    for (var i = 0; i < 38; i++) {
        near = step_out(p, HEAD[i], HEAD[(i + 1) % 38], near);
    }
    return near.y * sqrt(near.x);
}

// One layer of shaggy locks hanging down, from 0 in the shade between them to 1.
// `u` runs across the hair and `v` along it.
fn locks(u: f32, v: f32, wide: f32, long: f32, seed: f32) -> f32 {
    let k = floor(u / wide);
    var best = 0.0;
    for (var i = -1; i <= 1; i++) {
        let h = hash22(vec2f(k + f32(i), seed));
        let y = v / long + h.x;
        let t = fract(y);
        let bend = (hash21(vec2f(k + f32(i), floor(y) + seed)) - 0.5) * 1.1 * t * t;
        let x = u / wide - (k + f32(i) + 0.5) - bend;
        let half = 0.72 * (1.0 - t * t * t);
        // Rounded across, brighter towards the tip.
        let body = sqrt(max(1.0 - pow(x / max(half, 0.01), 2.0), 0.0));
        best = max(best, body * (0.25 + 0.75 * t) * step(abs(x), half));
    }
    return best;
}

// Hair from 0 to 1, swept along +x by `sweep`.
fn hair(p: vec2f, sweep: f32) -> f32 {
    let u = p.x - sweep + 0.7 * sin(p.y * 0.16 + p.x * 0.11);
    let fine = noise(vec2f(u * 3.6, p.y * 0.22));
    let mass = max(locks(u, p.y, 2.6, 13.0, 3.0), 0.85 * locks(u + 1.1, p.y + 4.0, 1.9, 10.0, 8.0));
    return clamp(0.68 * mass + 0.42 * fine, 0.0, 1.0);
}

// Wool over a shape of distance `d`. `lit` is how much it faces the sun.
fn wool(d: f32, strands: f32, lit: f32, shade: f32) -> Ink {
    let edge = exp(min(d, 0.0) / 1.5);
    var color = mix(hex(0x1B1220), hex(0x7A4630), smoothstep(0.22, 0.85, strands) * shade);
    color += hex(0xD98452) * pow(strands, 3.0) * 0.75 * shade * lit;
    color += hex(0xFFB27C) * edge * lit * (0.35 + 0.9 * strands);
    var out = ink(color);
    out.glow = hex(0xFF9C5E) * edge * lit * 0.28;
    out.height = 0.45 + 0.4 * smoothstep(0.0, -8.0, d) + 0.18 * strands;
    out.rough = 0.65;
    return out;
}

// Curls around the sun: down from the jaw, forwards and up again.
fn tusk(under: Ink, p: vec2f, thick: f32, dim: f32) -> Ink {
    let w = p - vec2f(-30.0, -10.5);
    var angle = atan2(w.y, w.x);
    if angle < -0.9 {
        angle += TAU;
    }
    let along = (angle + 0.15) / 4.35;
    let t = clamp(along, 0.0, 1.0);
    let radius = max(thick * pow(1.0 - pow(t, 2.2), 0.75), 0.02);
    let r = length(w);
    let off = r - (18.2 - 4.4 * t);
    let past = max(along - 1.0, -along) * 4.35 * r;
    let d = max(abs(off) - radius, past);
    let across = clamp(off / radius, -1.0, 1.0);
    var out = under;
    out.color *= mix(0.55, 1.0, smoothstep(-0.3, 1.4, d));
    let round = sqrt(1.0 - across * across);
    let grain = 0.88 + 0.12 * noise(vec2f(t * 14.0, across * 5.0));
    // Warm on the inside, where the sun is, and blue snow light outside.
    var ivory = ink(mix(hex(0xFFE9C4), hex(0x8C7FA6), smoothstep(-0.5, 1.0, across)) * grain * dim);
    ivory.color *= mix(1.0, 0.72, smoothstep(0.25, 0.0, t));
    ivory.color += hex(0xFFF4DC) * 0.4 * exp(-pow((across + 0.35) / 0.22, 2.0)) * dim;
    ivory.glow = hex(0xFFD8A8) * 0.30 * dim * smoothstep(0.6, -0.8, across);
    ivory.height = 0.7 + 0.3 * round;
    ivory.rough = 0.22;
    return over(out, ivory, fill(d));
}

fn ellipse_at(p: vec2f, middle: vec2f, r: vec2f) -> f32 {
    return (length((p - middle) / r) - 1.0) * min(r.x, r.y);
}

fn crest(x: f32, seed: f32) -> f32 {
    return 0.62 * ridged(vec2f(x * 0.020 + seed, seed), 5) + 0.38 * fbm(vec2f(x * 0.05 + seed, 3.0), 4);
}

fn sky(p: vec2f) -> Ink {
    let low = clamp((p.y + 62.5) / 82.0, 0.0, 1.0);
    var color = mix(hex(0x141A42), hex(0x5A4A86), smoothstep(0.0, 0.5, low));
    color = mix(color, hex(0xD9798A), smoothstep(0.38, 0.78, low));
    color = mix(color, hex(0xFFC48E), smoothstep(0.70, 1.0, low));
    // Long thin clouds, lit from below.
    let cloud = smoothstep(0.52, 0.78, fbm(vec2f(p.x * 0.016 + 4.0, p.y * 0.085 + 0.012 * p.x), 5));
    color = mix(color, mix(hex(0x8E5C92), hex(0xFFAF90), low), 0.7 * cloud);
    let r = distance(p, SUN);
    color += hex(0xFFB070) * 0.7 * exp(-r / 17.0);
    var out = ink(color);
    out.glow = color * 0.22 + hex(0xFFB878) * 0.35 * exp(-r / 14.0);
    let disk = fill(r - 6.5);
    out.color = mix(out.color, hex(0xFFF0CC), disk);
    out.glow = mix(out.glow, hex(0xFFDFA8) * 0.65, disk);
    // The first stars.
    let c = floor(p / 5.5);
    let h = hash22(c + 3.0);
    let star = fill(distance(p / 5.5, c + 0.1 + 0.8 * h) * 5.5 - 0.08 - 0.16 * h.x * h.x) * step(0.5, h.y);
    let night = star * smoothstep(-20.0, -45.0, p.y);
    out.color += vec3f(0.8) * night;
    out.glow += vec3f(0.3) * night;
    out.height = 0.4;
    return out;
}

fn paint(p: vec2f) -> Ink {
    var out = sky(p);
    // Far ranges in the haze.
    for (var i = 0; i < 2; i++) {
        let n = f32(i);
        let seed = 5.3 + 3.7 * n;
        let reach = 34.0 - 14.0 * n;
        let below = p.y - (19.0 + 2.0 * n - reach * crest(p.x, seed));
        let broad = clamp((crest(p.x + 3.0, seed) - crest(p.x - 3.0, seed)) * reach / 6.0, -1.0, 1.0);
        let gully = ridged(vec2f(p.x * 0.1 - below * 0.1 * broad, below * 0.12 + seed), 4);
        let toward = clamp((p.x - SUN.x) / 25.0, -1.0, 1.0);
        let lit = smoothstep(-0.3, 0.6, -toward * 0.8 * broad + 1.2 * (gully - 0.45));
        var land = ink(mix(hex(0x5B4C86), hex(0xFFC2AC), lit * 0.85) * (1.0 - 0.15 * n));
        land.color = mix(land.color, hex(0xF0A090), 0.65 * smoothstep(2.0, 17.0, below));
        land.glow = land.color * 0.08;
        land.height = 0.45;
        out = over(out, land, fill(-below));
    }
    out.color += hex(0xFFB070) * 0.2 * exp(-distance(p, SUN) / 16.0);

    // The plain. Drifts catch the light on the side of the sun.
    for (var i = 0; i < 4; i++) {
        let n = f32(i);
        let top = 17.5 + 6.5 * n * (1.0 + 0.16 * n) + (0.6 + 0.8 * n) * sin(p.x * (0.055 - 0.008 * n) + 2.1 * n + 0.6)
            + 0.8 * n * (noise(vec2f(p.x * 0.09, n)) - 0.5);
        let into = p.y - top;
        let ripple = fbm(vec2f(p.x * 0.05 + into * 0.1, into * 0.55 + 7.0 * n), 4);
        var snow = ink(mix(hex(0x5D67A8), hex(0x222B5C), n / 3.0) * (0.75 + 0.5 * ripple));
        snow.color += mix(hex(0xFFB79C), hex(0x9C83C0), n / 3.0) * exp(-into / 1.7) * 0.75;
        snow.color += hex(0xFFA880) * 0.5 * exp(-abs(p.x - SUN.x) / 20.0) * exp(-into / 6.0) * (1.0 - 0.3 * n);
        snow.height = 0.4 + 0.1 * n + 0.2 * ripple;
        snow.rough = 0.55;
        out = over(out, snow, fill(-into));
    }

    // The sun on the snow in front of it.
    let path = exp(-pow((p.x - SUN.x) / (7.0 + 0.5 * max(p.y - 18.0, 0.0)), 2.0)) * smoothstep(17.5, 20.0, p.y) * smoothstep(40.0, 22.0, p.y);
    let sparkle = smoothstep(0.45, 0.75, noise(p * vec2f(0.35, 2.4)));
    out.color += hex(0xFFB88A) * path * (0.16 + 0.5 * sparkle);
    out.glow += hex(0xFFAE78) * path * 0.22 * sparkle;

    let q = p - AT;
    // Its shadow falls away from the sun.
    let shadow = box((q - vec2f(46.0, GROUND + 2.0)) * vec2f(1.0, 1.0), vec2f(38.0, 2.2), 2.2);
    out.color *= 1.0 - 0.6 * smoothstep(2.5, -2.0, shadow);

    if q.x > -50.0 && q.x < 76.0 && q.y > -53.0 && q.y < 33.0 {
        // Legs on the far side, one forward and one back.
        let strands = hair(q, 0.0);
        let fray = (strands - 0.5) * 2.2;
        let far = min(min(segment(q, vec2f(2.0, 0.0), vec2f(-0.6, 24.0)) - 5.0, box(q - vec2f(-1.4, 24.5), vec2f(5.8, 3.8), 1.6)),
            min(segment(q, vec2f(51.0, 4.0), vec2f(48.0, 24.0)) - 4.8, box(q - vec2f(47.2, 24.5), vec2f(5.5, 3.8), 1.6)));
        out = over(out, wool(far, strands, 0.35 * smoothstep(40.0, 10.0, q.x), 0.25), fill(far + 0.4 * fray));

        // Tail.
        let tail = segment(q, vec2f(66.5, -8.0), vec2f(71.5, 9.0)) - 1.1;
        out = over(out, wool(tail, strands, 0.0, 0.22), fill(tail + 0.5 * fray));

        out = tusk(out, (q - vec2f(-2.6, -4.6)) * 1.05, 2.5, 0.55);

        // Hair lies back over the shoulder and hangs down the sides.
        let sweep = 0.010 * pow(max(q.y + 42.0, 0.0), 1.6) * smoothstep(10.0, 60.0, q.x);
        let coat = hair(q, sweep);
        let skirt = smoothstep(4.0, 15.0, q.y) * smoothstep(20.0, 26.0, q.x) * smoothstep(60.0, 54.0, q.x);
        let b = body(q) + (coat - 0.5) * (1.8 + 4.5 * skirt);
        let faces = clamp(0.25 + 0.75 * smoothstep(-14.0, -38.0, q.y) + 0.5 * smoothstep(14.0, 4.0, q.x), 0.0, 1.0);
        let turn = smoothstep(16.0, -34.0, q.y);
        var side = wool(b, coat, faces, 0.35 + 0.65 * turn);
        // The far end and the belly turn away from the sun, towards blue snow.
        let away = clamp(0.75 * smoothstep(14.0, 66.0, q.x) + 0.55 * smoothstep(-22.0, 14.0, q.y), 0.0, 1.0);
        side.color = mix(side.color, side.color * vec3f(0.34, 0.36, 0.62) + hex(0x2A2A58) * 0.12, away);
        side.color += hex(0xB9A0E0) * 0.30 * exp(min(b, 0.0) / 1.3) * coat * smoothstep(20.0, 60.0, q.x) * smoothstep(8.0, -10.0, q.y);
        side.color += hex(0xFF9E62) * 0.30 * coat * coat * smoothstep(20.0, 2.0, q.x) * smoothstep(-44.0, -20.0, q.y);
        // The hollow behind the shoulder, and the toes.
        side.color *= 1.0 - 0.45 * exp(-pow((q.x - 27.0 - 0.1 * q.y) / 5.0, 2.0)) * smoothstep(-34.0, -10.0, q.y);
        let toe = min(distance(q, vec2f(11.0, 28.0)), min(distance(q, vec2f(14.6, 28.4)), min(distance(q, vec2f(61.6, 28.0)), distance(q, vec2f(65.0, 28.4)))));
        side.color = mix(side.color, hex(0xC79A84), 0.7 * fill(toe - 1.3));
        // Shade under the head.
        let crown = (q - vec2f(4.0, -22.0)) / 1.12 + vec2f(4.0, -22.0);
        let h0 = head(crown - vec2f(2.5, 3.0));
        side.color *= mix(0.4, 1.0, smoothstep(-1.0, 5.0, h0));
        out = over(out, side, fill(b));

        let trunk = smoothstep(-16.0, -4.0, q.y) * smoothstep(-13.0, -15.0, q.x);
        let mane = hair(q * vec2f(1.15, 1.3), -0.012 * pow(max(-q.y, 0.0), 1.5));
        let h = head(crown) - 0.9 * trunk + (mane - 0.5) * mix(1.5, 0.4, trunk);
        var face = wool(h, mix(mane, 0.42 + 0.2 * mane, trunk), smoothstep(4.0, -14.0, q.x), 0.8);
        // Folds across the trunk, which is round and turns away from the light.
        face.color *= 1.0 - 0.3 * trunk * smoothstep(0.4, 1.0, sin(q.y * 2.6 + 0.6 * q.x));
        face.color *= 1.0 - 0.45 * trunk * smoothstep(-20.0, -15.0, q.x) * smoothstep(14.0, 8.0, q.y);
        // Sunlight from the front, strongest along the brow and trunk.
        face.color *= mix(0.55, 1.15, smoothstep(5.0, -15.0, q.x));
        face.color = mix(face.color, face.color * vec3f(0.80, 0.68, 0.72), trunk);
        face.color += hex(0xFFB478) * 0.55 * exp(min(h, 0.0) / 0.9) * smoothstep(-6.0, -13.0, q.x) * smoothstep(-46.0, -30.0, q.y);
        // Cheek and temple.
        face.color *= 1.0 - 0.45 * exp(-pow(distance(q, vec2f(0.0, -6.0)) / 6.0, 2.0));
        // The brow shades the eye.
        let brow = distance(q, vec2f(-10.6, -25.0));
        face.color *= 1.0 - 0.6 * exp(-brow * brow / 7.0);
        out = over(out, face, fill(h));
        var eye = ink(hex(0x080406));
        eye.height = 0.9;
        eye.rough = 0.1;
        out = over(out, eye, fill(length((q - vec2f(-10.6, -24.6)) * vec2f(0.85, 1.1)) - 1.0));
        var spark = ink(hex(0xFFE9C8));
        spark.glow = hex(0xFFD8A0) * 0.5;
        out = over(out, spark, fill(distance(q, vec2f(-11.0, -24.9)) - 0.28));
        // A small ear.
        let e = rot(-0.25) * (q - vec2f(1.0, -21.0));
        let ear = length(e * vec2f(1.0, 0.62)) - 3.3 + (mane - 0.5) * 1.6;
        out.color *= mix(0.5, 1.0, smoothstep(0.0, 1.6, ear));
        out = over(out, wool(ear, 0.75 * mane, 0.12, 0.8), fill(ear));

        out = tusk(out, q, 3.0, 1.0);
        // The lip hangs over the root.
        let lip = ellipse_at(q, vec2f(-10.2, -13.4), vec2f(4.6, 4.4)) + (mane - 0.5) * 2.6;
        var fold = wool(lip, 0.15 + 0.7 * mane, 0.25, 0.8);
        out = over(out, fold, fill(lip) * smoothstep(-17.5, -14.5, q.y));
    }

    // Breath in the cold air.
    let b = (p - vec2f(-36.0, 15.0)) * vec2f(0.8, 1.5);
    let puff = smoothstep(0.42, 0.75, fbm(p * 0.14 + vec2f(0.0, 5.0), 4)) * exp(-dot(b, b) / 45.0);
    out.color = mix(out.color, hex(0xFFDCCB), 0.8 * puff);
    out.glow += hex(0xFFC0A0) * 0.12 * puff;
    // Snow blown along the ground.
    let blown = smoothstep(0.50, 0.80, fbm(vec2f(p.x * 0.022, p.y * 0.20 + 0.02 * p.x + 3.0), 5));
    out.color = mix(out.color, hex(0xDDC6E4), 0.55 * blown * exp(-pow((p.y - GROUND - 1.0) / 5.0, 2.0)));
    // Flakes, the near ones larger.
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let scale = 6.0 + 5.0 * n;
        let s = rot(0.3) * p / scale + 13.0 * n;
        let c = floor(s);
        let h = hash22(c + 5.0 * n);
        let d = distance(s, c + 0.15 + 0.7 * h) * scale - 0.13 - 0.17 * n * (0.5 + h.x);
        let flake = smoothstep(0.08 + 0.1 * n, -0.05, d) * step(0.45, hash21(c + 40.0 + n));
        let quiet = smoothstep(38.0, 34.0, p.y);
        out.color = mix(out.color, hex(0xFFF4F0), 0.75 * flake * quiet);
    }
    // Quiet ground for the name.
    let calm = smoothstep(33.0, 42.0, p.y);
    out.color = mix(out.color, hex(0x131A40), 0.75 * calm);

    let knobs = array(vec4f(-60.0, -41.5, 13.0, 9.8), vec4f(-66.0, -8.5, 7.5, 7.2), vec4f(-60.0, 18.5, 7.5, 9.4));
    for (var i = 0; i < 3; i++) {
        out = well(out, p, knobs[i], hex(0x141838), hex(0xFFE0C4));
    }
    return out;
}
