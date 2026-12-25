// A luna moth in front of the full moon, over a birch wood in the mist.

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

// Distance to a smooth closed curve that is drawn towards sixteen points.
fn shape(p: vec2f, points: array<vec2f, 16>) -> f32 {
    var c = points;
    var a = 0.5 * (c[15] + c[0]);
    var near = 1e9;
    var side = 1.0;
    for (var i = 0; i < 16; i++) {
        let start = 0.5 * (c[(i + 15) % 16] + c[i]);
        let end = 0.5 * (c[i] + c[(i + 1) % 16]);
        for (var k = 1; k <= 5; k++) {
            let t = f32(k) / 5.0;
            let b = mix(mix(start, c[i], t), mix(c[i], end, t), t);
            near = min(near, segment(p, a, b));
            let is_between = (a.y > p.y) != (b.y > p.y);
            if is_between && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                side = -side;
            }
            a = b;
        }
    }
    return side * near;
}

const MOON: vec2f = vec2f(0.0, -29.0);

fn night(p: vec2f) -> Ink {
    let d = distance(p, MOON);
    var out = ink(mix(hex(0x2C5570), hex(0x0A1B33), smoothstep(20.0, 80.0, d)));
    let cloud = fbm(p * vec2f(0.022, 0.07) + 4.0, 5);
    out.color = mix(out.color, hex(0x7FA6B5), 0.45 * smoothstep(0.45, 0.75, cloud) * exp(-max(d - 27.0, 0.0) / 28.0));
    // The moon, with its seas and craters.
    let w = (p - MOON) / 27.0;
    let sea = fbm(w * 1.7 + 2.3, 4);
    var disc = ink(mix(hex(0xFFF6DC), hex(0xB9C2B4), smoothstep(0.42, 0.66, sea)));
    for (var i = 0; i < 9; i++) {
        let n = f32(i);
        let at = (hash22(vec2f(n, 5.0)) - 0.5) * 1.5;
        let r = 0.04 + 0.09 * hash1(n + 4.0);
        let c = distance(w, at) / r;
        disc.color *= 1.0 + 0.10 * smoothstep(0.3, 0.0, abs(c - 1.0)) - 0.09 * smoothstep(1.0, 0.7, c);
        disc.color += hex(0xFFFFF0) * 0.05 * exp(-c * 0.55) * smoothstep(0.55, 0.8, noise(vec2f(atan2(w.y - at.y, w.x - at.x) * 4.0, n)));
    }
    disc.color *= 1.0 - 0.18 * dot(w, w);
    disc.glow = hex(0xEAF2D8) * 0.16;
    disc.height = 0.45;
    out.color += hex(0xBFE0D0) * 0.40 * exp(-max(d - 27.0, 0.0) / 7.0);
    out.glow = hex(0xBFE8D8) * 0.12 * exp(-max(d - 27.0, 0.0) / 10.0);
    out = over(out, disc, fill(d - 27.0));

    // Birches, paler the farther away.
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let size = 9.0 + 6.5 * n;
        let q = p.x / size + 3.3 * n;
        let c = floor(q);
        let h = hash22(vec2f(c, 7.0 + n));
        let keep = step(0.30, h.y) * step(9.0 + 14.0 * n, abs((c + 0.5 - 3.3 * n) * size));
        let x = (q - c - 0.3 - 0.4 * h.x) * size + 0.6 * sin(p.y * 0.05 + 9.0 * h.x);
        let wide = 0.55 + 0.65 * n + 0.5 * h.x;
        let scar = smoothstep(0.62, 0.72, noise(vec2f(x * 0.8, p.y * 0.55) + 31.0 * h));
        let side = x / wide;
        var trunk = ink(mix(hex(0x4F7488), mix(hex(0xDCE7DC), hex(0x6D8791), smoothstep(-0.6, 1.0, side * sign(p.x))), 0.25 + 0.35 * n));
        trunk.color = mix(trunk.color, hex(0x14222E), scar * (0.3 + 0.25 * n));
        trunk.height = 0.5 + 0.1 * n;
        out = over(out, trunk, fill(abs(x) - wide) * keep);
        let mist = smoothstep(-24.0, 34.0, p.y) * (0.6 + 0.6 * fbm(p * vec2f(0.03, 0.09) + n, 3));
        out.color = mix(out.color, hex(0x6C9AA6), 0.42 * mist * (1.0 - n / 3.5));
    }
    return out;
}

// Fine hairs of light along the way the scales lie.
fn scales(p: vec2f, root: vec2f, seed: f32) -> f32 {
    let w = p - root;
    let a = atan2(w.y, w.x);
    return 0.86 + 0.20 * noise(vec2f(a * 60.0, length(w) * 0.25 + seed)) + 0.10 * noise(p * 1.7);
}

// A small golden fleck.
fn fleck(under: Ink, q: vec2f, at: vec2f, r: f32) -> Ink {
    let w = rot(-0.5) * (q - at) * vec2f(0.62, 1.0);
    return over(under, foil(hex(0xF7D27E)), fill(length(w) - 0.62 * r));
}

fn paint(p: vec2f) -> Ink {
    var out = night(p);
    let o = p - vec2f(0.0, -20.0);
    let q = vec2f(abs(o.x), o.y);
    let fore = array(
        vec2f(1.5, -9.0), vec2f(6.0, -14.5), vec2f(14.0, -19.0), vec2f(24.0, -22.0),
        vec2f(35.0, -22.0), vec2f(43.5, -18.0), vec2f(45.5, -14.5), vec2f(41.5, -13.0),
        vec2f(38.0, -8.0), vec2f(35.5, -1.5), vec2f(31.0, 4.0), vec2f(24.0, 5.5),
        vec2f(16.0, 4.5), vec2f(9.0, 2.0), vec2f(3.0, 0.0), vec2f(1.0, -4.0));
    let hind = array(
        vec2f(2.0, -2.0), vec2f(10.0, -1.5), vec2f(20.0, 1.5), vec2f(28.0, 7.0),
        vec2f(28.5, 14.0), vec2f(23.0, 21.0), vec2f(17.0, 27.0), vec2f(13.5, 35.0),
        vec2f(13.0, 43.0), vec2f(17.0, 51.0), vec2f(12.5, 53.5), vec2f(8.0, 47.0),
        vec2f(7.0, 36.0), vec2f(6.5, 25.0), vec2f(4.5, 14.0), vec2f(2.0, 6.0));
    let lit = mix(1.06, 0.86, smoothstep(-30.0, 30.0, o.x));
    let behind = shape(vec2f(q.x, q.y - 1.5), hind);
    out.color *= mix(0.55, 1.0, smoothstep(-1.0, 3.5, min(behind, shape(vec2f(q.x, q.y - 1.5), fore))));

    let h = shape(q, hind);
    let far_down = smoothstep(18.0, 50.0, q.y);
    var wing = ink(mix(hex(0xD6F5B0), hex(0x7CC79A), smoothstep(4.0, 26.0, length(q - vec2f(2.0, 2.0)))));
    wing.color = mix(wing.color, mix(hex(0x9BD8A0), hex(0xF1E9A8), far_down), smoothstep(16.0, 30.0, q.y));
    wing.color *= scales(q, vec2f(2.0, 0.0), 3.0) * lit;
    wing.color *= mix(0.78, 1.0, smoothstep(0.0, -3.0, h));
    wing.height = 0.62;
    wing.rough = 0.45;
    wing.glow = hex(0xA8F0B0) * 0.10;
    out = over(out, wing, fill(h));
    let root = vec2f(2.0, 0.0);
    // Veins reach from the root to the edge.
    let a = atan2(q.y - root.y, q.x - root.x);
    let vh = a * 4.6 + 0.02 * length(q - root);
    let vein_h = abs(vh - round(vh)) / 4.6 * length(q - root);
    out = over(out, ink(hex(0x5FA57F) * lit), fill(vein_h - 0.14) * fill(h + 1.0) * 0.8);
    out = over(out, foil(hex(0xF3D98C)), line(h + 0.35, 0.6));
    out = fleck(out, q, vec2f(17.5, 10.5), 2.5);

    let f = shape(q, fore);
    out.color *= mix(0.55, 1.0, smoothstep(0.0, 2.4, f - 0.0));
    let s = length(q - vec2f(2.0, -6.0));
    var top = ink(mix(hex(0xE9FCC4), hex(0x86D0A0), smoothstep(4.0, 42.0, s)));
    top.color *= scales(q, vec2f(2.0, -6.0), 8.0) * lit;
    top.color *= mix(0.80, 1.0, smoothstep(0.0, -2.5, f));
    top.height = 0.75;
    top.rough = 0.45;
    top.glow = hex(0xA8F0B0) * 0.10;
    out = over(out, top, fill(f));
    let b = atan2(q.y + 6.0, q.x - 2.0);
    let vf = b * 7.0 - 0.03 * s;
    let vein_f = abs(vf - round(vf)) / 7.0 * s;
    out = over(out, ink(hex(0x5FA57F) * lit), fill(vein_f - 0.15) * fill(f + 1.0) * 0.8);
    // A band parallel to the edge, and the plum-coloured front.
    let band = abs(q.x + 0.55 * q.y - 28.5 + 0.8 * sin(q.y * 0.9)) - 0.28;
    out = over(out, ink(hex(0x4F9A78) * lit), fill(band) * fill(f + 0.6) * 0.8);
    out = over(out, foil(hex(0xF3D98C)), line(f + 0.3, 0.5));
    let front = segment(q, vec2f(4.0, -13.0), vec2f(14.0, -18.5));
    let edge = min(front, min(segment(q, vec2f(14.0, -18.5), vec2f(25.0, -21.4)), segment(q, vec2f(25.0, -21.4), vec2f(37.0, -20.8))));
    out = over(out, ink(hex(0x8A3C66) * lit), fill(edge - 0.95) * fill(f - 0.4));
    out = fleck(out, q, vec2f(21.5, -10.5), 2.1);

    // A white, furry body.
    let t = clamp((q.y + 13.0) / 25.0, 0.0, 1.0);
    let wide = mix(3.9, 2.7, smoothstep(0.1, 0.5, t)) * pow(max(sin(PI * clamp(t * 0.93 + 0.05, 0.0, 1.0)), 0.0), 0.45);
    let fur = noise(vec2f(q.x * 3.2 + 0.4 * q.y, q.y * 0.9 + 2.0 * q.x));
    let body = max((q.x - wide - 0.8 * (fur - 0.5)) * 0.95, max(-13.0 - q.y, q.y - 12.0));
    out.color *= mix(0.6, 1.0, smoothstep(0.0, 2.2, body));
    let round_ = sqrt(max(1.0 - pow(q.x / 4.2, 2.0), 0.0));
    var coat = ink(mix(hex(0x9FAE97), hex(0xFFFDF0), round_ * (0.6 + 0.5 * fur)) * lit);
    coat.color *= 1.0 - 0.18 * smoothstep(0.65, 1.0, fract(q.y / 2.8)) * step(-2.0, q.y);
    coat.height = 0.95;
    coat.rough = 0.8;
    out = over(out, coat, fill(body));
    // Feathered antennae.
    let feather = q - vec2f(1.4, -12.5);
    let along = rot(-0.62) * feather;
    let u = clamp(-along.y / 11.0, 0.0, 1.0);
    let comb = max(abs(along.x + 1.4 * u * u) - 2.0 * sin(PI * min(u * 0.92 + 0.08, 1.0)), max(along.y, -11.0 - along.y));
    let barb = abs(fract((along.y - 0.7 * abs(along.x)) * 1.35) - 0.5) / 1.35 - 0.14;
    let shaft = max(abs(along.x + 1.4 * u * u) - 0.24, max(along.y, -11.0 - along.y));
    out = over(out, foil(hex(0xEBC173)), fill(min(shaft, max(comb, barb))));

    // Mist over a still floor, for the name.
    let low = smoothstep(29.0, 40.0, p.y + 2.5 * (noise(vec2f(p.x * 0.06, 2.0)) - 0.5));
    var floor_ = ink(mix(hex(0x122B42), hex(0x0A1A30), smoothstep(34.0, 62.0, p.y)));
    floor_.height = 0.4;
    floor_.color += hex(0x3E6D80) * 0.35 * smoothstep(0.5, 0.8, fbm(p * vec2f(0.03, 0.12) + 8.0, 4));
    out = over(out, floor_, low);
    let base = hex(0x0B1C30);
    let trim = hex(0xEFE0A8);
    out = dial(out, p, vec2f(-34.0, 13.5), 8.5, 8.6, base, trim);
    return dial(out, p, vec2f(34.0, 13.5), 8.5, 6.4, base, trim);
}
