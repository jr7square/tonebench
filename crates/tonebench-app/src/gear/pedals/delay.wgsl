// Every repeat of the sun is smaller, fainter and nearer the vanishing point.

const HORIZON: f32 = 25.0;
const VANISH: vec2f = vec2f(78.0, -19.0);

// Centre and radius of a repeat; whole numbers have a sun.
fn repeat_at(n: f32) -> vec3f {
    let s = pow(0.64, n);
    return vec3f(VANISH.x - 116.0 * s, VANISH.y - 7.5 * s, 32.0 * s);
}

fn sun(under: Ink, p: vec2f, n: f32) -> Ink {
    let c = repeat_at(n);
    let q = (p - c.xy) / c.z;
    let r = length(q);
    let d = (r - 1.0) * c.z;
    let left = pow(0.78, n);
    var out = under;
    // Darkness in front of the one behind, then a halo.
    out.color *= 1.0 - 0.75 * smoothstep(5.0, 0.0, d);
    out.glow *= 1.0 - 0.85 * smoothstep(5.0, 0.0, d);
    let halo = exp(-max(d, 0.0) / (0.16 * c.z)) * left;
    out.color += hex(0xD0208A) * halo * 0.28;
    out.glow += hex(0xFF2A9A) * halo * 0.34;
    let t = 0.5 + 0.5 * q.y;
    var tone = mix(hex(0xFFE45C), hex(0xFF7A2E), smoothstep(0.05, 0.5, t));
    tone = mix(tone, hex(0xFF1F8C), smoothstep(0.42, 0.95, t));
    // Repeats lose their top end: yellow first, then orange.
    tone = mix(mix(hex(0xFF4FA0), hex(0x7A28E0), t), tone, left * left);
    var disc = ink(tone * (0.45 + 0.55 * left));
    disc.glow = tone * 0.56 * (0.45 + 0.55 * left);
    disc.height = 0.7;
    // Slits widen towards the bottom.
    let k = (q.y + 0.10) * 7.5;
    let slit = (abs(fract(k) - 0.5) - 0.5 + clamp(0.05 + 0.40 * q.y, 0.0, 0.42)) / 7.5 * c.z;
    let open = fill(-slit) * step(0.0, k);
    var dark = ink(hex(0x16062E));
    dark.height = 0.4;
    out = over(out, dark, fill(d));
    return over(out, disc, fill(d) * (1.0 - open));
}

// Height of a jagged range above the horizon, and which way its faces look.
fn range(x: f32, width: f32, seed: f32) -> vec2f {
    let u = x / width + seed;
    let k = floor(u);
    let a = hash1(k + seed * 3.0);
    let b = hash1(k + 1.0 + seed * 3.0);
    let up = step(0.5, fract(k * 0.5) + 0.25);
    let ends = mix(vec2f(0.35 + 0.65 * a, 0.25 * b), vec2f(0.25 * a, 0.35 + 0.65 * b), up);
    return vec2f(mix(ends.x, ends.y, fract(u)), up);
}

fn plate(under: Ink, p: vec2f, half: f32, tint: vec3f) -> Ink {
    let d = box(p, vec2f(half, 2.6), 1.0);
    var dark = ink(hex(0x0A0416));
    dark.height = 0.6;
    let out = over(under, dark, fill(d));
    var tube = ink(tint);
    tube.glow = tint * 0.45;
    return over(out, tube, line(d, 0.3));
}

fn paint(p: vec2f) -> Ink {
    var out = ink(mix(hex(0x05020F), hex(0x3A0C5E), smoothstep(-62.0, 20.0, p.y)));
    let c = floor(p / 5.5);
    let h = hash22(c + 11.0);
    let star = distance(p / 5.5, c + 0.15 + 0.7 * h) * 5.5;
    let shine = fill(star - 0.10 - 0.22 * h.x * h.x) * step(0.45, h.y);
    out.color += shine * hex(0xBFE8FF);
    out.glow += shine * hex(0xBFE8FF) * 0.5;

    // Outlines between the suns: the way the echo travels.
    for (var i = 20; i >= 0; i--) {
        let n = f32(i) * 0.25;
        let o = repeat_at(n);
        let d = distance(p, o.xy) - o.z;
        let left = pow(0.80, n);
        let on = line(d, 0.28) * left * 0.8;
        out.color = mix(out.color, hex(0xE0309A), on);
        out.glow = mix(out.glow, hex(0xE0309A) * 0.45, on);
    }
    for (var i = 5; i >= 0; i--) {
        out = sun(out, p, f32(i));
    }

    // Mountains, black against the light.
    for (var i = 0; i < 2; i++) {
        let f = f32(i);
        let tall = mix(28.0, 21.5, f);
        let m = range(p.x, mix(11.0, 7.0, f), mix(4.3, 8.6, f));
        let top = HORIZON - tall * (0.62 + 0.38 * m.x);
        let d = (top - p.y) * 0.8;
        // Ridges zigzag down from every peak and valley.
        let crook = 1.6 * (abs(fract(p.y * 0.21 + f * 0.4) - 0.5) - 0.25) - 0.22 * d;
        let face = range(p.x + crook, mix(11.0, 7.0, f), mix(4.3, 8.6, f)).y;
        var rock = ink(mix(hex(0x080312), mix(hex(0x5A1A86), hex(0x15406E), f), face * smoothstep(8.0, 0.0, -d)));
        rock.height = 0.8 + 0.15 * m.x;
        out = over(out, rock, fill(d) * step(p.y, HORIZON));
        var rim = ink(mix(hex(0xB030FF), hex(0x35E0FF), f));
        rim.glow = rim.color * 0.5;
        out = over(out, rim, line(d, 0.32));
    }

    // The sign lights up the rock behind it.
    let sign = box(p - vec2f(0.0, 16.8), vec2f(46.0, 5.0), 5.0);
    let lit = smoothstep(9.0, -2.0, sign) * step(p.y, HORIZON);
    out.color *= 1.0 - 0.75 * lit;
    out.glow = mix(out.glow, hex(0xFF2FA8) * 0.12, lit * smoothstep(9.0, -4.0, sign));

    // The grid, seen from just above it.
    if p.y > HORIZON {
        let down = p.y - HORIZON;
        let z = 60.0 / (down + 1.2);
        let x = (p.x - 34.0) * z / 60.0;
        let along = abs(fract(x * 2.4) - 0.5) / 2.4 * 60.0 / z;
        let v = 2.2 * log2(down + 1.2);
        let across = abs(fract(v) - 0.5) / 2.2 * 0.6931 * (down + 1.2);
        let e = min(0.5 / 2.4 * 60.0 / z - along, 0.5 / 2.2 * 0.6931 * (down + 1.2) - across);
        let near = smoothstep(0.0, 30.0, down);
        var ground = ink(mix(hex(0x2A0A52), hex(0x080314), smoothstep(0.0, 26.0, down)));
        let tint = mix(hex(0xFF3FC0), hex(0x28C8FF), near);
        let haze = exp(-e * 1.3);
        ground.color += tint * haze * 0.16;
        ground.glow = tint * haze * 0.26;
        var wire = ink(tint);
        wire.glow = tint * 0.62;
        wire.height = 0.75;
        ground = over(ground, wire, fill(e - mix(0.10, 0.24, near)) * smoothstep(0.0, 5.0, down));
        out = over(out, ground, 1.0);
    }
    let sky = abs(p.y - HORIZON);
    var edge = ink(hex(0xFFB0E8));
    edge.glow = hex(0xFF70D0) * 0.8;
    out = over(out, edge, fill(sky - 0.3));
    out.glow += hex(0xFF3FB8) * exp(-sky / 1.8) * 0.3;

    // Dark sockets for the knobs, with scale marks that light up.
    let knobs = array(vec4f(-38.0, -26.5, 14.5, 6.6), vec4f(3.8, -23.8, 8.6, 11.4), vec4f(30.5, -22.1, 6.6, 5.4),
        vec4f(4.0, 36.5, 7.0, 7.0), vec4f(31.0, 36.5, 7.0, 6.0), vec4f(58.0, 36.5, 7.0, 9.4));
    for (var i = 0; i < 6; i++) {
        let k = knobs[i];
        let q = p - k.xy;
        let r = length(q);
        let tint = select(hex(0xFFC060), hex(0x38DCFF), i > 2);
        var dark = ink(hex(0x0A0416));
        dark.height = 0.4;
        out = over(out, dark, fill(r - k.z - 2.7));
        var tube = ink(tint);
        tube.glow = tint * 0.7;
        out = over(out, tube, line(r - k.z - 2.7, 0.35));
        let a = atan2(q.x, -q.y) / (PI / 6.0);
        let near = round(a);
        let mark = max(abs(a - near) * (PI / 6.0) * r - 0.22, abs(r - k.z - 1.35) - 0.6);
        out = over(out, tube, fill(mark) * step(abs(near), 5.1));
        out = plate(out, q - vec2f(0.0, k.z + 4.8), k.w, tint);
    }
    return out;
}
