// A meadow after sunset. A glass jar stands open in the grass and its fireflies leave.

const JAR: vec2f = vec2f(0.0, 0.0);
const GLOW: vec3f = vec3f(1.0, 0.80, 0.22);

fn sky(p: vec2f) -> vec3f {
    let t = clamp((p.y + 62.0) / 64.0, 0.0, 1.0);
    var c = mix(hex(0x101B44), hex(0x3A3D7C), smoothstep(0.0, 0.42, t));
    c = mix(c, hex(0xA8628C), smoothstep(0.36, 0.72, t));
    c = mix(c, hex(0xF7A56C), smoothstep(0.66, 0.96, t));
    c = mix(c, hex(0xFFDCA0), 0.8 * smoothstep(0.90, 1.0, t) * exp(-pow((p.x + 12.0) / 36.0, 2.0)));
    // Long thin clouds, lit from below.
    let w = fbm(vec2f(p.x * 0.020 + 4.0, p.y * 0.13 + 0.03 * p.x), 5);
    let cloud = smoothstep(0.50, 0.74, w) * smoothstep(0.05, 0.5, t);
    let under = fbm(vec2f(p.x * 0.020 + 4.0, (p.y + 1.6) * 0.13 + 0.03 * p.x), 5);
    c = mix(c, mix(hex(0x55407A), hex(0xFFB98A), clamp((w - under) * 7.0 + 0.45 * t, 0.0, 1.0)), 0.75 * cloud);
    // First stars.
    let cell = floor(p / 5.0);
    let at = (cell + 0.2 + 0.6 * hash22(cell)) * 5.0;
    let size = 0.10 + 0.16 * hash21(cell + 7.0);
    c += hex(0xDDE6FF) * step(0.45, hash21(cell + 3.0)) * smoothstep(0.40, 0.05, t) * exp(-pow(length(p - at) / size, 2.0));
    return c;
}

// Height of a row of round tree tops.
fn trees(x: f32, seed: f32, size: f32) -> f32 {
    var top = 0.0;
    let place = x / size;
    for (var i = -1; i <= 1; i++) {
        let n = floor(place) + f32(i);
        let c = n + 0.5 + 0.35 * (hash1(n + seed) - 0.5);
        let r = 0.62 + 0.35 * hash1(n * 1.7 + seed);
        let d = (place - c) / r;
        top = max(top, sqrt(max(1.0 - d * d, 0.0)) * (0.55 + 0.75 * hash1(n * 2.3 + seed)));
    }
    return size * top + 1.3 * (fbm(vec2f(x * 0.9, seed), 3) - 0.5);
}

fn land(p: vec2f, under: vec3f) -> vec3f {
    var c = under;
    // Hills in the haze.
    let far = -4.0 - 7.0 * fbm(vec2f(p.x * 0.025 + 1.0, 2.0), 3);
    c = mix(c, mix(hex(0x8E6494), hex(0xD98E86), smoothstep(far, 4.0, p.y)), fill(far - p.y));
    let middle = 1.5 - trees(p.x + 9.0, 5.0, 7.0);
    c = mix(c, mix(hex(0x4D3F6C), hex(0x9A6A86), smoothstep(middle, 6.0, p.y)), fill(middle - p.y));
    let near = 5.0 - trees(p.x, 21.0, 11.0) * mix(0.45, 1.25, smoothstep(8.0, 46.0, abs(p.x)));
    let leaf = fbm(p * 0.9, 4);
    c = mix(c, mix(hex(0x1D2446), hex(0x3E3A60), smoothstep(near, 7.0, p.y) + 0.5 * (leaf - 0.5)), fill(near - p.y));
    // Mist over the meadow.
    let mist = exp(-pow((p.y - 5.0 - 3.0 * fbm(vec2f(p.x * 0.03, 1.0), 2)) / 3.6, 2.0));
    c = mix(c, hex(0xE0A3A0), 0.50 * mist);
    let field = 6.0 + 1.2 * fbm(vec2f(p.x * 0.05, 8.0), 2);
    let ground = mix(hex(0x5B6A62), hex(0x15302F), smoothstep(field, field + 16.0, p.y)) * (0.75 + 0.5 * fbm(p * vec2f(1.6, 0.35), 4));
    c = mix(c, ground, smoothstep(field - 1.5, field + 2.5, p.y));
    return c;
}

// How much light of the jar and of the flies falls on a place.
fn shine(p: vec2f) -> f32 {
    let w = (p - vec2f(0.0, 12.0)) * vec2f(0.75, 1.0);
    return 1.0 / (1.0 + dot(w, w) / 150.0);
}

// A row of blades that bend, the nearer the bigger.
fn grass(under: Ink, p: vec2f, root: f32, tall: f32, gap: f32, seed: f32, dark: vec3f, light: vec3f) -> Ink {
    var out = under;
    if p.y < root - tall * 1.15 {
        return out;
    }
    let up = (root - p.y) / tall;
    for (var i = -4; i <= 4; i++) {
        let n = floor(p.x / gap) + f32(i);
        let h = hash1(n * 1.31 + seed);
        let k = hash1(n * 2.77 + seed + 4.0);
        let own = 0.50 + 0.62 * h;
        let t = up / own;
        if t > 1.0 {
            continue;
        }
        let s = max(t, 0.0);
        let x = (n + 0.5 + 0.8 * (k - 0.5)) * gap + (k - 0.5) * 1.1 * tall * 0.55 * s * s;
        let wide = gap * (0.30 + 0.16 * h) * (1.0 - s * s);
        let d = p.x - x;
        let side = clamp(d / max(wide, 0.01), -1.0, 1.0);
        let lit = shine(p) * smoothstep(-0.5, 1.0, -side * sign(p.x + 0.01));
        var blade = ink(mix(dark, light, 0.55 * s + 0.25 * h) * (0.82 + 0.25 * side));
        blade.color += GLOW * 0.55 * lit * (0.25 + s);
        blade.height = 0.55 + 0.2 * s;
        blade.rough = 0.8;
        out = over(out, blade, fill(abs(d) - wide));
    }
    return out;
}

fn foxglove(under: Ink, p: vec2f, foot: vec2f, tall: f32, bend: f32, tint: vec3f) -> Ink {
    var out = under;
    let t = (foot.y - p.y) / tall;
    if t < -0.02 || t > 1.05 || abs(p.x - foot.x - bend * t * t) > 7.0 {
        return out;
    }
    let x = p.x - foot.x - bend * t * t;
    var stem = ink(mix(hex(0x29503A), hex(0x7FA05C), smoothstep(0.4, -0.4, x)));
    stem.height = 0.6;
    out = over(out, stem, fill(abs(x) - 0.42 * (1.1 - t)));
    // Bells hang from the top down, small buds first.
    for (var i = 0; i < 13; i++) {
        let u = 1.0 - f32(i) * 0.052;
        let size = mix(0.45, 2.25, smoothstep(0.0, 8.0, f32(i)));
        let side = select(-1.0, 1.0, i % 2 == 0) * (0.55 + 0.45 * hash1(f32(i) + foot.x));
        let c = vec2f(foot.x + bend * u * u + side * size * 0.85, foot.y - tall * u);
        let q = rot(-side * 0.55) * (p - c) / size;
        if abs(q.x) > 1.4 || abs(q.y) > 1.9 {
            continue;
        }
        let v = clamp((q.y + 0.9) / 2.0, 0.0, 1.0);
        let half = 0.32 + 0.42 * sqrt(v) + 0.20 * smoothstep(0.82, 1.0, v);
        let bell = max(abs(q.x) - half, max(-0.95 - q.y, q.y - 1.05 + 0.25 * q.x * q.x));
        let round = q.x / half;
        var petal = ink(tint * (0.72 + 0.45 * smoothstep(0.8, -0.5, round * sign(foot.x) * -1.0)) * (0.75 + 0.4 * v));
        petal.color += GLOW * 0.30 * shine(p) * smoothstep(0.2, 1.0, round * -sign(foot.x));
        petal.height = 0.75 - 0.2 * round * round;
        petal.rough = 0.6;
        out.color *= 1.0 - 0.35 * smoothstep(0.5, 0.0, bell);
        out = over(out, petal, fill(bell * size));
        // The pale spotted mouth.
        let mouth = length((q - vec2f(0.0, 0.90)) * vec2f(1.0, 2.6)) - 0.62;
        let spots = smoothstep(0.35, 0.2, length(fract(q * 4.0) - 0.5));
        out = over(out, ink(mix(hex(0xF6D3E2), hex(0x6B1E50), 0.6 * spots)), 0.85 * fill(mouth * size));
    }
    return out;
}

// Half the width of the jar at a height, with its shoulder and neck.
fn jar_width(y: f32) -> f32 {
    let shoulder = smoothstep(-19.5, -12.0, y);
    let base = smoothstep(21.2, 18.2, y);
    return mix(10.4, 15.2, shoulder) - 1.7 * (1.0 - base) * (1.0 - base);
}

fn jar_edge(q: vec2f) -> f32 {
    return max(abs(q.x) - jar_width(q.y), max(-25.0 - q.y, q.y - 20.6 + 0.0042 * q.x * q.x));
}

fn fly(under: Ink, p: vec2f, at: vec2f, turn: f32, size: f32) -> Ink {
    var out = under;
    let w = p - at;
    let l = length(w);
    if l > 16.0 * size {
        return out;
    }
    let q = rot(-turn) * w / size;
    let lamp = length(q - vec2f(0.0, 0.75));
    out.color += GLOW * (0.60 / (1.0 + 1.6 * lamp * lamp) + 0.13 * exp(-lamp * 0.42)) * smoothstep(16.0, 8.0, l / size);
    out.glow += GLOW * (0.55 / (1.0 + 1.3 * lamp * lamp) + 0.12 * exp(-lamp * 0.36)) * smoothstep(16.0, 8.0, l / size);
    // Wings open, a slim dark body, and the lantern at its end.
    let side = abs(q.x);
    let wing = length(rot(0.62) * (vec2f(side, q.y) - vec2f(0.85, -0.10)) * vec2f(1.0, 2.5)) - 0.85;
    out = over(out, ink(mix(out.color, hex(0xFFF1C4), 0.62)), 0.75 * fill(wing * size));
    let body = length(q * vec2f(2.6, 1.0) - vec2f(0.0, -0.15)) - 0.80;
    out = over(out, ink(hex(0x2A1A16)), fill(body * size));
    out = over(out, ink(hex(0xC2502C)), fill((length(q - vec2f(0.0, -0.75)) - 0.27) * size));
    let tail = length((q - vec2f(0.0, 0.72)) * vec2f(1.5, 1.0)) - 0.56;
    var light = ink(mix(hex(0xFFFDE0), hex(0xFFE24A), smoothstep(-0.5, 0.0, tail)) * 1.25);
    light.height = 0.8;
    light.glow = hex(0xFFE86A) * 0.8;
    return over(out, light, fill(tail * size));
}

// A dotted path of light where a fly has been.
fn trail(under: Ink, p: vec2f, a: vec2f, b: vec2f, c: vec2f) -> Ink {
    var out = under;
    for (var i = 0; i < 16; i++) {
        let t = f32(i) / 16.0;
        let at = mix(mix(a, b, t), mix(b, c, t), t);
        let r = 0.14 + 0.20 * t;
        let l = length(p - at);
        out.color += GLOW * (0.15 + 0.75 * t) * exp(-pow(l / r, 2.0));
    }
    return out;
}

fn jar(under: Ink, p: vec2f) -> Ink {
    let q = p - JAR;
    let d = jar_edge(q);
    var out = under;
    // Its light in the air and on the grass.
    out.color += GLOW * 0.26 * exp(-max(d, 0.0) * 0.11);
    out.glow += GLOW * 0.10 * exp(-max(d, 0.0) * 0.13);
    if d < 1.0 && q.y > -26.0 {
        let u = clamp(q.x / jar_width(q.y), -1.0, 1.0);
        let within = fill(d);
        // The meadow seen through the glass is bent and warm.
        var glass = ink(mix(out.color * 0.80, hex(0x2F4650), 0.18 + 0.30 * u * u));
        let warm = exp(-length((q - vec2f(0.0, 7.0)) * vec2f(0.8, 0.62)) * 0.10);
        glass.color += GLOW * 0.55 * warm;
        glass.glow = GLOW * 0.30 * warm;
        glass.rough = 0.08;
        glass.height = 0.72 + 0.18 * sqrt(max(1.0 - u * u, 0.0));
        out = over(out, glass, within);
        // Moss, a twig and leaves inside.
        let moss = 14.6 - 2.6 * fbm(vec2f(q.x * 0.35, 3.0), 3) + 0.05 * q.x * q.x * 0.2;
        let tuft = fbm(q * 1.7, 4);
        var green = ink(mix(hex(0x24391C), hex(0xA9B04A), clamp(tuft * 1.3 - 0.25 + 0.25 * smoothstep(moss + 4.0, moss, q.y), 0.0, 1.0)));
        green.height = 0.6 + 0.3 * tuft;
        out = over(out, green, fill(max(d + 1.1, moss - q.y)));
        let sprig = segment(q, vec2f(-7.5, 13.5), vec2f(5.5, -11.0));
        out = over(out, ink(mix(hex(0x5C3A24), hex(0xD69A54), smoothstep(-0.4, 0.4, q.y * 0.4 + q.x + 0.4))), fill(max(sprig - 0.42, q.y - moss)));
        for (var i = 0; i < 6; i++) {
            let t = 0.30 + 0.13 * f32(i);
            let s = select(-1.0, 1.0, i % 2 == 0);
            let l = rot(-0.49 + s * 0.95) * (q - mix(vec2f(-7.5, 13.5), vec2f(5.5, -11.0), t)) + vec2f(0.0, 2.3);
            let leaf = abs(l.x) - 0.95 * (1.0 - pow(l.y / 2.2, 2.0));
            var blade = ink(mix(hex(0x4C6B2C), hex(0xC9CC62), 0.5 + 0.5 * sign(l.x) * s));
            blade.color *= 1.0 - 0.4 * line(l.x, 0.12);
            out = over(out, blade, fill(max(leaf, abs(l.y) - 2.2)));
        }
    }
    out = fly(out, p, vec2f(-6.4, -5.2), -0.6, 1.15);
    out = fly(out, p, vec2f(7.3, 3.8), 0.8, 1.30);
    out = fly(out, p, vec2f(-4.9, 8.4), 2.4, 1.05);
    out = fly(out, p, vec2f(5.8, -12.2), 0.4, 0.95);
    if d < 1.0 && q.y > -26.0 {
        let u = clamp(q.x / jar_width(q.y), -1.0, 1.0);
        let within = fill(d);
        // Thick at its sides and at its foot, with bright reflections.
        let wall = smoothstep(-1.5, 0.0, d);
        out.color = mix(out.color, hex(0xBFE0DA) * 0.80, 0.50 * wall * within);
        let foot = exp(-pow((q.y - 19.0 + 0.0042 * q.x * q.x) / 0.8, 2.0));
        out.color += hex(0xFFEFC0) * 0.30 * foot * within;
        let left = exp(-pow((u + 0.76) / 0.055, 2.0)) * smoothstep(-13.0, -9.0, q.y) * smoothstep(15.0, 9.0, q.y);
        let thin = exp(-pow((u + 0.60) / 0.020, 2.0)) * smoothstep(-11.0, -7.0, q.y) * smoothstep(8.0, 3.0, q.y);
        let right = exp(-pow((u - 0.84) / 0.040, 2.0)) * smoothstep(-12.0, -6.0, q.y) * smoothstep(18.0, 10.0, q.y);
        out.color += hex(0xE9F2FF) * (0.62 * left + 0.35 * thin) * within;
        out.color += hex(0xFFC59A) * 0.50 * right * within;
        let arc = exp(-pow((length((q - vec2f(0.0, -4.0)) * vec2f(1.0, 1.15)) - 13.8) / 0.45, 2.0)) * smoothstep(-9.0, -11.5, q.y) * step(q.x, 0.0);
        out.color += hex(0xE9F2FF) * 0.40 * arc * within;
        // The thread of the lid that is not there.
        for (var i = 0; i < 3; i++) {
            let y = q.y + 22.6 - 1.75 * f32(i) - 0.045 * q.x - 0.006 * q.x * q.x * -1.0;
            out.color += hex(0xEAF6F2) * within * (0.42 * exp(-pow(y / 0.28, 2.0)) - 0.16 * exp(-pow((y - 0.6) / 0.32, 2.0))) * (0.55 + 0.45 * abs(u));
        }
    }
    // The open mouth.
    let e = (q - vec2f(0.0, -25.0)) * vec2f(1.0, 4.4);
    let ring = length(e) - 10.6;
    out.color = mix(out.color, out.color * 0.62 + GLOW * 0.10, 0.8 * fill(ring / 3.0));
    let lip = abs(ring) - 0.75;
    var rim = ink(mix(hex(0x9FC6C4), hex(0xFFF6DD), 0.5 + 0.5 * sin(atan2(e.y, e.x) * 2.0 + 0.6)));
    rim.height = 0.95;
    rim.rough = 0.08;
    return over(out, rim, 0.80 * fill(lip / 2.0));
}

fn paint(p: vec2f) -> Ink {
    var out = ink(land(p, sky(p)));
    out.rough = 0.75;
    out.height = 0.4;
    // Quiet dark sky behind the knobs' names.
    let names = vec2f(abs(p.x) - 34.5, p.y + 24.7);
    out.color *= 1.0 - 0.50 * exp(-dot(names * vec2f(0.07, 0.20), names * vec2f(0.07, 0.20)));

    out = grass(out, p, 22.0, 15.0, 1.3, 3.0, hex(0x1C3B3A), hex(0x5F7D66));
    let mauve = hex(0xC65A9C);
    let rose = hex(0xE58AAE);
    let cream = hex(0xE9C9B8);
    out = foxglove(out, p, vec2f(-44.0, 40.0), 47.0, 2.5, mauve);
    out = foxglove(out, p, vec2f(-24.5, 40.0), 41.0, -1.0, cream);
    out = foxglove(out, p, vec2f(-34.0, 44.0), 55.0, -1.5, rose);
    out = foxglove(out, p, vec2f(42.5, 40.0), 52.0, -1.8, mauve);
    out = foxglove(out, p, vec2f(24.0, 40.0), 38.0, 1.6, rose);
    out = foxglove(out, p, vec2f(33.0, 40.0), 44.0, 1.0, cream);
    out = grass(out, p, 27.0, 13.0, 1.7, 40.0, hex(0x153331), hex(0x4B7050));
    out = jar(out, p);
    out = grass(out, p, 31.0, 14.0, 2.1, 77.0, hex(0x10292A), hex(0x3F6A4A));
    out = grass(out, p, 40.0, 15.0, 2.8, 130.0, hex(0x0B1F22), hex(0x2B5140));
    // Shade under the name and the switch.
    out.color *= mix(1.0, 0.45, smoothstep(27.0, 38.0, p.y));
    out.color = mix(out.color, hex(0x0B2024) * (0.7 + 0.6 * fbm(p * vec2f(0.8, 0.12), 3)), 0.8 * smoothstep(36.0, 46.0, p.y));

    out = trail(out, p, vec2f(1.0, -26.0), vec2f(-2.0, -44.0), vec2f(-12.5, -46.5));
    out = fly(out, p, vec2f(-14.0, -47.0), -1.3, 1.35);
    out = trail(out, p, vec2f(3.0, -26.0), vec2f(10.0, -32.0), vec2f(13.0, -39.5));
    out = fly(out, p, vec2f(13.6, -41.2), 0.4, 1.15);
    out = trail(out, p, vec2f(-4.0, -27.0), vec2f(-14.0, -30.0), vec2f(-19.0, -17.0));
    out = fly(out, p, vec2f(-19.6, -15.0), 3.4, 1.0);
    out = fly(out, p, vec2f(21.5, -9.5), 0.9, 1.0);
    out = fly(out, p, vec2f(-46.5, -10.5), 0.5, 0.75);
    out = fly(out, p, vec2f(47.0, -14.5), -0.5, 0.75);
    // Far ones are only lights.
    for (var i = 0; i < 26; i++) {
        let h = hash22(vec2f(f32(i), 9.0));
        let at = vec2f((h.x - 0.5) * 100.0, mix(-2.0, 30.0, h.y));
        if jar_edge(at) < 2.5 {
            continue;
        }
        let l = length(p - at);
        out.color += GLOW * (0.9 * exp(-pow(l / 0.30, 2.0)) + 0.14 * exp(-l * 0.9));
    }
    return out;
}
