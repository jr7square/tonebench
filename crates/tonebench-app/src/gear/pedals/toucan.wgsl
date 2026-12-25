// A toucan rests on a mossy branch. Broad leaves stand in front of a bright, misty
// clearing, and the nearest ones make a dark ground for the controls.

const HEAD: vec2f = vec2f(-15.0, -38.0);
const BILL: vec2f = vec2f(-8.5, -38.5);
const BILL_LONG: f32 = 47.0;

fn put(under: Ink, color: vec3f, amount: f32, height: f32, rough: f32) -> Ink {
    var i = ink(color);
    i.height = height;
    i.rough = rough;
    return over(under, i, amount);
}

// A banana leaf from `root`, `long` millimetres in direction `turn`. Light shines
// through where the sun is behind it.
fn blade(under: Ink, p: vec2f, root: vec2f, turn: f32, long: f32, wide: f32, dark: vec3f, bright: vec3f, seed: f32) -> Ink {
    var q = rot(-turn) * (p - root);
    let t = q.x / long;
    if t < -0.02 || t > 1.02 {
        return under;
    }
    // It hangs over towards its tip.
    q.y -= 0.16 * long * t * t * cos(turn);
    let w = wide * pow(max(sin(PI * pow(clamp(t, 0.0, 1.0), 0.75)), 0.0), 0.7);
    let side = sign(q.y);
    let v = abs(q.y) / max(w, 0.1);
    // Veins sweep forward; the leaf is torn along some of them.
    let along = q.x - abs(q.y) * 0.55;
    let vein = abs(fract(along / 2.3) - 0.5) * 2.3;
    let rip = hash21(vec2f(floor(along / 2.3 + 0.5), seed + side));
    let tear = select(9.0, vein - 0.32 * smoothstep(0.35, 1.0, v), rip > 0.70 && v > 0.35);
    let edge = max(abs(q.y) - w, 0.0 - tear + 0.0 * v);
    let d = select(abs(q.y) - w, max(abs(q.y) - w, 0.10 - tear), rip > 0.70 && v > 0.35);
    let fold = select(0.72, 1.12, side < 0.0);
    var c = mix(dark, bright, 0.30 + 0.45 * noise(q * 0.12 + seed) + 0.25 * (1.0 - v));
    c *= fold * (0.88 + 0.20 * sin(along * 2.73));
    c = mix(c, bright * 1.30, 0.55 * smoothstep(0.30, 0.10, vein) * (1.0 - 0.5 * v));
    c = mix(c, bright * 1.5, smoothstep(0.55, 0.25, abs(q.y)));
    c *= 0.85 + 0.25 * fbm(p * 0.9 + seed, 3);
    c = mix(c, bright * 1.25, 0.5 * smoothstep(0.7, 0.0, w - abs(q.y)));
    var out = under;
    // Shade on what is behind.
    out.color *= mix(0.62, 1.0, smoothstep(0.0, 3.5, abs(q.y - 1.6) - w));
    return put(out, c, fill(d) * step(0.0, t) * step(t, 1.0), 0.40 + 0.25 * (1.0 - v) + 0.1 * edge * 0.0, 0.38);
}

fn clearing(p: vec2f) -> Ink {
    let sun = vec2f(34.0, -58.0);
    let r = distance(p, sun);
    var c = mix(hex(0xFFF6B8), hex(0x5FB57A), smoothstep(4.0, 58.0, r));
    c = mix(c, hex(0x12503E), smoothstep(40.0, 105.0, r));
    // Trunks and foliage in the haze.
    for (var i = 0; i < 3; i++) {
        let f = f32(i);
        let x = p.x * (0.055 + 0.018 * f) + f * 4.3 + 0.25 * sin(p.y * 0.05 + f);
        let trunk = smoothstep(0.16, 0.10, abs(fract(x) - 0.5)) * step(0.35, hash1(floor(x) + f * 9.0));
        let tone = mix(hex(0x6FBF86), hex(0x1C5E48), f * 0.45);
        c = mix(c, tone * (0.8 + 0.4 * noise(vec2f(p.x * 1.1, p.y * 0.16))), trunk * (0.35 + 0.16 * f) * smoothstep(10.0, 40.0, r));
        let leaves = smoothstep(0.46, 0.70, fbm(p * (0.16 + 0.05 * f) + 0.8 * fbm(p * 0.3 + f, 3) + f * 7.0, 6) + 0.10 * smoothstep(-20.0, -62.0, p.y) - 0.12 * smoothstep(38.0, 8.0, r));
        c = mix(c, tone * 0.85, leaves * (0.40 + 0.14 * f));
    }
    // Beams.
    let q = p - sun;
    let a = atan2(q.x, q.y);
    let beam = smoothstep(0.45, 0.80, noise(vec2f(a * 8.0, 3.0))) * exp(-r * 0.018) * smoothstep(5.0, 20.0, r);
    c += hex(0xFFF0A0) * beam * 0.30;
    // Drifting motes of light.
    let cell = floor(p * 0.16);
    let h = hash22(cell + 5.0);
    let spot = distance(p * 0.16, cell + 0.25 + 0.5 * h) - 0.05 - 0.13 * h.x;
    c += hex(0xFFF7C0) * smoothstep(0.03, -0.03, spot) * 0.13 * step(0.55, h.y);
    var out = ink(min(c, vec3f(1.0)));
    out.glow = c * 0.22 * exp(-r * 0.02);
    out.height = 0.05;
    out.rough = 0.5;
    return out;
}

// The middle of the bill and half its depth at `t` along it.
fn bill(t: f32) -> vec2f {
    let bow = -3.2 * sin(PI * t * 0.85) + 11.0 * pow(t, 2.6);
    let half = 7.4 * pow(max(1.0 - pow(t, 2.1), 0.0), 0.62);
    return vec2f(bow, half);
}

fn plume(p: vec2f, flow: vec2f, seed: f32) -> f32 {
    // Rows of small overlapping feathers.
    let q = vec2f(dot(p, flow), dot(p, vec2f(-flow.y, flow.x)));
    let g = vec2f(q.x / 2.6, q.y / 1.9);
    let row = floor(g.x);
    let x = fract(g.y + 0.5 * fract(row * 0.5) * 2.0) - 0.5;
    let along = fract(g.x);
    let tip = along - 1.0 + 1.6 * x * x;
    let barb = 0.5 + 0.5 * sin(q.y * 9.0 + 5.0 * noise(p * 0.8 + seed));
    return smoothstep(-0.25, 0.0, tip) * 0.6 + 0.25 * along + 0.15 * barb;
}

// Two shapes that flow into each other over `soft` millimetres.
fn melt(a: f32, b: f32, soft: f32) -> f32 {
    let h = saturate(0.5 + 0.5 * (b - a) / soft);
    return mix(b, a, h) - soft * h * (1.0 - h);
}

fn drop_(p: vec2f, middle: vec2f, turn: f32, size: vec2f) -> f32 {
    let q = rot(turn) * (p - middle);
    return (length(q / size) - 1.0) * min(size.x, size.y);
}

fn figure(p: vec2f) -> f32 {
    let head = drop_(p, HEAD, 0.0, vec2f(11.4, 10.4));
    let chest = drop_(p, vec2f(-20.5, -21.0), 0.30, vec2f(12.4, 17.5));
    let back = drop_(p, vec2f(-29.0, -11.0), 0.62, vec2f(11.5, 20.0));
    return melt(melt(head, chest, 9.0), back, 7.0);
}

fn bird(under: Ink, p: vec2f) -> Ink {
    var out = under;
    // Tail, behind the branch.
    let tail = rot(-0.42) * (p - vec2f(-40.0, 4.0));
    for (var i = 0; i < 3; i++) {
        let f = f32(i) - 1.0;
        let k = rot(-0.10 * f) * tail;
        let feather = box(k - vec2f(1.6 * f, 2.0), vec2f(2.7, 17.0 - 2.0 * abs(f)), 2.4);
        let tone = mix(hex(0x070B12), hex(0x2C3F56), smoothstep(0.7, 0.0, abs(k.x - 1.6 * f)) * 0.6 + 0.25 * noise(k * vec2f(3.0, 0.4)));
        out = put(out, tone, fill(feather), 0.45, 0.3);
    }

    // One silhouette, round towards its edge, with light on the head and the back.
    let d = figure(p);
    let slope = vec2f(figure(p + vec2f(0.4, 0.0)) - d, figure(p + vec2f(0.0, 0.4)) - d) / 0.4;
    let round_ = smoothstep(-9.0, 0.0, d);
    let lit = saturate(0.28 + 0.62 * round_ * dot(slope, normalize(vec2f(0.45, -0.85))));
    let grain = fbm(rot(-0.45) * p * vec2f(3.2, 0.55), 4);
    let sheen = plume(p, normalize(vec2f(-0.42, 0.9)), 1.0);
    var coat = mix(hex(0x05070C), hex(0x46607F), lit * (0.45 + 0.55 * grain + 0.16 * sheen));
    // Green light from the leaves behind it.
    coat += hex(0x7BE0A0) * 0.22 * smoothstep(-2.2, 0.0, d) * saturate(-slope.x + 0.2);
    out.color *= mix(0.6, 1.0, smoothstep(0.0, 4.0, d));
    out = put(out, coat, fill(d), 0.45 + 0.40 * (1.0 - round_ * round_) + 0.05 * grain, 0.36);

    // The folded wing with its long quills.
    let w = rot(0.52) * (p - vec2f(-34.0, -9.5));
    let wing = (length(vec2f(w.x / (8.2 - 0.17 * w.y), w.y / 19.5)) - 1.0) * 7.5;
    let quill = fract((w.x * (1.0 + 0.018 * w.y) + 20.0) / 2.6);
    let length_ = smoothstep(-9.0, 2.0, w.y);
    var fold = mix(hex(0x05080E), hex(0x35506F), mix(0.30 + 0.35 * grain, smoothstep(0.0, 0.95, quill) * 0.75, length_));
    fold += hex(0x9CC4FF) * 0.10 * smoothstep(0.86, 0.98, quill) * length_;
    out.color *= mix(0.55, 1.0, smoothstep(0.0, 1.8, abs(wing)));
    out = put(out, fold, fill(wing), 0.80, 0.3);

    // The white bib, with a breath of yellow and a red hem. It stays inside the bird.
    let g = rot(0.26) * (p - vec2f(-13.2, -25.5));
    let ruffle = 1.3 * (fbm(vec2f(atan2(g.y, g.x) * 7.0, 1.0), 4) - 0.5);
    let inside = d + 0.6;
    let down = fbm(rot(-0.22) * p * vec2f(3.4, 0.6) + 7.0, 4);
    let hem = max((length((g - vec2f(-0.2, 2.4)) / vec2f(8.8, 12.4)) - 1.0) * 8.8 + ruffle, inside);
    out = put(out, mix(hex(0x9C1A16), hex(0xF2573C), down), fill(hem), 0.80, 0.5);
    let bib = max((length(g / vec2f(8.6, 12.2)) - 1.0) * 8.6 + ruffle, inside);
    var white = mix(hex(0xFFFDF4), hex(0xFFD766), 0.60 * smoothstep(-1.0, 12.0, g.y));
    white *= 0.74 + 0.34 * down;
    white *= mix(0.66, 1.0, smoothstep(-9.0, 1.0, g.x));
    white *= mix(1.0, 0.72, smoothstep(-2.5, 0.0, d));
    // Shade below the bill.
    white *= mix(0.62, 1.0, smoothstep(-34.0, -27.0, p.y));
    out = put(out, white, fill(bib), 0.82 + 0.05 * down, 0.55);

    // The bill.
    let t = (p.x - BILL.x) / BILL_LONG;
    if t > -0.05 && t < 1.0 {
        let s = bill(max(t, 0.0));
        let y = p.y - BILL.y - s.x;
        let d = max((abs(y) - s.y) * 0.85, -t * BILL_LONG - 0.5 * cos(y * 0.35));
        let v = y / max(s.y, 0.1);
        var c = mix(hex(0xFFC21E), hex(0xFF7A10), smoothstep(-0.95, 0.10, v));
        c = mix(c, hex(0xE23A12), smoothstep(0.20, 1.0, v) * 0.85);
        c = mix(c, hex(0xFFE46A), smoothstep(-0.62, -0.95, v) * 0.8);
        // Faint growth lines and a soft bloom.
        c *= 0.93 + 0.09 * sin(t * 70.0 + 3.0 * v) * smoothstep(0.7, 0.2, t) + 0.10 * (fbm(vec2f(t * 14.0, v * 2.0), 3) - 0.5);
        // The black tip.
        let spot = length(vec2f((t - 0.90) / 0.165, (v + 0.15) / 1.25)) - 1.0;
        c = mix(c, hex(0x0B0A0C), smoothstep(0.06, -0.06, spot));
        // Black where it meets the face.
        c = mix(c, hex(0x0A0B10), smoothstep(0.062, 0.050, t + 0.012 * v * v));
        // The line between the two halves, slightly toothed.
        let mouth = y - 0.12 * s.y - 0.10 * sin(t * 120.0);
        c *= 1.0 - 0.72 * smoothstep(0.42, 0.10, abs(mouth)) * smoothstep(0.97, 0.85, t);
        // Round like horn: a long highlight above and light from the leaves below.
        c *= 0.62 + 0.52 * sqrt(max(1.0 - v * v, 0.0));
        c += vec3f(1.0, 0.97, 0.88) * 0.55 * exp(-pow((v + 0.55) * 6.5, 2.0)) * smoothstep(0.03, 0.12, t) * smoothstep(1.0, 0.75, t);
        c += hex(0x7CFFA0) * 0.10 * smoothstep(0.6, 1.0, v);
        out.color *= mix(0.70, 1.0, smoothstep(-1.0, 3.0, d));
        out = put(out, c, fill(d), 0.55 + 0.40 * sqrt(max(1.0 - v * v, 0.0)), 0.16);
    }

    // Bare orange skin, a blue ring and a dark, bright eye.
    let e = p - vec2f(-13.4, -41.0);
    let skin = (length(rot(0.2) * e / vec2f(5.9, 4.7)) - 1.0) * 5.0;
    out = put(out, mix(hex(0xFFC552), hex(0xF07A16), smoothstep(2.4, 5.6, length(e)) + 0.25 * (noise(e * 2.2) - 0.5)), fill(skin), 0.84, 0.4);
    let l = length(e);
    out = put(out, mix(hex(0x1E5FD0), hex(0x7CC8FF), saturate(0.5 - 0.2 * e.y)), fill(l - 2.75), 0.88, 0.3);
    out = put(out, hex(0x120805), fill(l - 1.9), 0.92, 0.08);
    out = put(out, mix(hex(0x6A3412), hex(0x120805), smoothstep(1.2, 1.75, l)), fill(l - 1.75) * smoothstep(0.9, 1.2, l), 0.92, 0.08);
    return put(out, vec3f(1.0), fill(length(e - vec2f(0.65, -0.7)) - 0.52), 0.95, 0.08);
}

fn branch(under: Ink, p: vec2f) -> Ink {
    let mid = 3.0 + 1.8 * sin(p.x * 0.045 + 0.6) - 0.045 * p.x;
    let half = 3.4 + 0.7 * sin(p.x * 0.11) + 0.5 * noise(vec2f(p.x * 0.4, 2.0));
    let y = p.y - mid;
    let v = y / half;
    let bark = ridged(vec2f(p.x * 0.10, y * 0.75 + 0.6 * sin(p.x * 0.2)), 5);
    var c = mix(hex(0x2A1A10), hex(0x9A6A3E), bark * (0.75 - 0.45 * v));
    let moss = smoothstep(0.42, 0.62, fbm(p * vec2f(0.16, 0.4) + 3.0, 5) - 0.32 * v);
    c = mix(c, mix(hex(0x2E5A1C), hex(0xA8D048), fbm(p * 1.8, 3)), moss);
    c *= 1.0 - 0.6 * smoothstep(0.2, 1.0, v);
    var out = under;
    out.color *= mix(0.6, 1.0, smoothstep(0.0, 4.0, abs(y - 1.2) - half));
    return put(out, c, fill(abs(y) - half), 0.45 + 0.35 * sqrt(max(1.0 - v * v, 0.0)) + 0.1 * bark, 0.75);
}

// Toes curl over the branch.
fn foot(under: Ink, p: vec2f, x: f32) -> Ink {
    var out = under;
    let leg = segment(p, vec2f(x - 0.4, -6.0), vec2f(x, -0.8)) - 1.25;
    out = put(out, hex(0x4A6478), fill(leg), 0.8, 0.45);
    for (var i = 0; i < 3; i++) {
        let f = f32(i) - 1.0;
        let q = p - vec2f(x + 1.9 * f, -0.2);
        let d = (length(q / vec2f(1.05, 2.7)) - 1.0) * 1.05;
        let shade = 0.5 + 0.5 * dot(q / vec2f(1.05, 2.7), normalize(vec2f(0.5, -0.8)));
        let ridge = 0.92 + 0.08 * sin(p.y * 7.0);
        out.color *= mix(0.55, 1.0, smoothstep(0.0, 0.9, d));
        out = put(out, mix(hex(0x2B3F50), hex(0xA4C2D2), shade) * ridge, fill(d), 0.92, 0.4);
        let claw = (length((q - vec2f(0.0, 2.9)) / vec2f(0.55, 1.0)) - 1.0) * 0.55;
        out = put(out, hex(0x15181C), fill(claw), 0.92, 0.25);
    }
    return out;
}

fn paint(p: vec2f) -> Ink {
    var out = clearing(p);
    let deep = hex(0x0E4A34);
    let mid = hex(0x2F9A50);
    let sunny = hex(0xA9DC4E);
    out = blade(out, p, vec2f(76.0, -8.0), PI + 0.62, 62.0, 9.5, hex(0x2C7E50), hex(0x9BD868), 1.0);
    out = blade(out, p, vec2f(-74.0, -26.0), -0.62, 58.0, 9.0, hex(0x1D6A48), mid, 2.0);
    out = blade(out, p, vec2f(-72.0, 6.0), -0.95, 60.0, 9.5, deep, mid, 3.0);
    out = blade(out, p, vec2f(74.0, 10.0), PI + 0.30, 60.0, 9.0, hex(0x1D6A48), sunny, 4.0);
    out = blade(out, p, vec2f(66.0, 20.0), PI + 0.95, 52.0, 8.5, deep, mid, 5.0);
    out = bird(out, p);
    out = branch(out, p);
    out = foot(out, p, -27.5);
    out = foot(out, p, -17.5);

    // The undergrowth.
    let floor_ = smoothstep(4.0, 15.0, p.y + 3.0 * (fbm(vec2f(p.x * 0.07, 3.0), 3) - 0.5));
    out = put(out, hex(0x06241B), floor_ * 0.94, 0.15, 0.6);
    let low = hex(0x05261C);
    let dim = hex(0x176044);
    for (var i = 0; i < 9; i++) {
        let f = f32(i);
        let h = hash22(vec2f(f, 3.0));
        let left = (i & 1) == 0;
        let turn = select(PI + 0.55 - 0.9 * h.x, -0.55 + 0.9 * h.x, left);
        let root = vec2f(select(74.0, -74.0, left), 66.0 - 5.2 * f);
        out = blade(out, p, root, turn, 48.0 + 28.0 * h.y, 8.0 + 2.0 * h.x, low, dim, 20.0 + f);
    }
    // A pair of orchids lights up a corner.
    for (var i = 0; i < 2; i++) {
        let s = p - array(vec2f(60.5, -4.0), vec2f(52.0, 1.5))[i];
        let a = atan2(s.x, -s.y);
        let r = length(s) / (1.0 - 0.18 * f32(i));
        let petal = 2.6 + 2.6 * pow(abs(cos(a * 2.5)), 0.7);
        let vein = 0.5 + 0.5 * sin(a * 40.0);
        out.color *= mix(0.6, 1.0, smoothstep(0.0, 2.5, r - petal));
        out = put(out, mix(hex(0xFFE3F0), hex(0xE8489A), smoothstep(5.0, 1.0, r) * 0.8 + 0.12 * vein), fill(r - petal), 0.75 - 0.05 * r, 0.45);
        out = put(out, hex(0xFFC83C), fill(r - 1.1), 0.9, 0.4);
    }

    // Quiet places around the controls.
    let xs = array(-55.0, -33.0, -11.0, 11.0, 33.0, 55.0);
    let halves = array(7.0, 7.0, 7.4, 7.0, 7.8, 9.8);
    for (var i = 0; i < 6; i++) {
        let s = p - vec2f(xs[i], 14.5);
        let r = length(s);
        let toggle = i == 3 || i == 4;
        let ring = 10.4;
        if !toggle {
            out.color *= mix(0.4, 1.0, smoothstep(ring, ring + 4.0, length(s - vec2f(0.6, 1.2))));
            out = put(out, hex(0x062018), fill(r - ring), 0.25, 0.5);
            var rim = ink(mix(hex(0xFFD36A), hex(0xB06A18), saturate(0.5 + 0.05 * (s.x + s.y))));
            rim.foil = 0.9;
            rim.rough = 0.25;
            rim.height = 0.85;
            if i != 2 {
                out = over(out, rim, line(r - ring, 0.7));
                let t = atan2(s.x, -s.y) / (PI / 6.0);
                let m = round(t);
                out = put(out, hex(0xFFF8E0), fill(max(abs(t - m) * PI / 6.0 * r - 0.2, abs(r - 8.9) - 0.55)) * step(abs(m), 5.1), 0.4, 0.4);
            } else {
                let plate = box(s - vec2f(0.0, -0.4), vec2f(10.4, 11.0), 4.0);
                out = put(out, hex(0x062018), fill(plate), 0.25, 0.5);
                out = over(out, rim, line(plate, 0.7));
            }
        } else {
            let plate = box(s, vec2f(8.2, 11.6), 3.0);
            out = put(out, hex(0x062018), fill(plate), 0.25, 0.5);
            var rim = ink(mix(hex(0xFFD36A), hex(0xB06A18), saturate(0.5 + 0.05 * (s.x + s.y))));
            rim.foil = 0.9;
            rim.rough = 0.25;
            rim.height = 0.85;
            out = over(out, rim, line(plate, 0.7));
        }
        let label = box(p - vec2f(xs[i], 14.5 + select(11.8, 10.2, toggle)), vec2f(halves[i], 2.4), 2.4);
        out = put(out, hex(0x062018), fill(label), 0.3, 0.5);
    }
    let name = box(p - vec2f(-25.0, 45.5), vec2f(34.0, 5.0), 5.0);
    out.color = mix(out.color, hex(0x04180F), 0.72 * (1.0 - smoothstep(0.0, 9.0, name)));
    return out;
}
