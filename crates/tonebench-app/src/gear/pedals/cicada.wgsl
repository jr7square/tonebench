// A cicada on the bark of an old tree, in the last light of a summer evening.
// The veins of its wings are drawn in gold.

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

fn bark(p: vec2f) -> Ink {
    // Long plates with deep cracks between them that split and join.
    let bend = vec2f(p.x + 5.0 * noise(p * vec2f(0.05, 0.03)) + 1.4 * noise(p * 0.21), p.y);
    let q = vec2f(bend.x * 0.13, bend.y * 0.032);
    let near = cells(q + 0.35 * vec2f(noise(p * 0.07), noise(p * 0.09 + 9.0)));
    let gap = near.y - near.x;
    let plate = smoothstep(0.02, 0.30, gap);
    let fibre = fbm(vec2f(bend.x * 0.9, bend.y * 0.10), 5);
    let flake = ridged(vec2f(bend.x * 0.25, bend.y * 0.16), 4);
    // Low sun from the left.
    let side = near.x - cells(q + vec2f(0.10, 0.0) + 0.35 * vec2f(noise(p * 0.07), noise(p * 0.09 + 9.0))).x;
    var tone = mix(hex(0x2A150C), hex(0x9A5F35), plate * (0.35 + 0.75 * fibre));
    tone *= 0.75 + 0.5 * flake;
    tone += hex(0xFFB765) * 0.55 * clamp(side * 5.0, 0.0, 1.0) * plate;
    // Moss in the cracks on the shady side.
    let moss = smoothstep(0.50, 0.68, fbm(p * 0.06 + 21.0, 4) + 0.16 * (1.0 - plate));
    tone = mix(tone, mix(hex(0x20310F), hex(0x7F9A3A), fbm(p * 0.9, 3)), 0.75 * moss);
    var out = ink(tone);
    out.height = 0.15 + 0.7 * plate * (0.6 + 0.4 * fibre);
    out.rough = 0.8;
    // The evening comes from the upper left.
    let sun = distance(p, vec2f(-40.0, -66.0));
    out.color *= mix(1.45, 0.42, smoothstep(10.0, 118.0, sun));
    out.color += hex(0xFFA648) * 0.16 * exp(-sun / 32.0);
    return out;
}

struct Wing {
    d: f32,
    vein: f32,
    along: f32,
    across: f32,
}

// Lies along y from its root at zero, `long` from end to end.
fn wing(p: vec2f, long: f32, wide: f32) -> Wing {
    let t = clamp(p.y / long, 0.0, 1.0);
    let body = pow(max(sin(PI * pow(t, 0.72)), 0.0), 0.62) * wide * (0.45 + 0.55 * smoothstep(0.0, 0.55, t));
    // The front edge is straighter than the back one.
    let mid = -0.22 * body - 0.8 * sin(PI * t);
    let g = (p.x - mid) / max(body, 0.05);
    var d = (abs(p.x - mid) - body) * 0.9;
    d = max(d, max(-p.y, p.y - long));
    // Long veins fan out and meet again near the edge.
    let n = (g * 0.5 + 0.5) * 6.0 + 0.5 * sin(t * 5.0);
    let lane = floor(n);
    var vein = abs(n - round(n)) / 3.0 * body;
    // Cross veins, different in every lane.
    let cross = t * 4.2 + 0.63 * lane + 0.16 * (n - lane);
    vein = min(vein, abs(fract(cross) - 0.5) / 4.2 * long + 10.0 * step(t, 0.16));
    // Beyond a line close to the edge the lanes only fork.
    let rim = (1.0 - abs(g)) * body;
    vein = select(vein, min(abs(rim - 1.1), vein), rim < 2.2);
    return Wing(d, vein, t, g);
}

fn paint_wing(under: Ink, w: Wing, shade: f32) -> Ink {
    var out = under;
    // Clear, a little amber, with a sheen that follows its folds.
    let sheen = 0.5 + 0.5 * sin(w.across * 5.0 + w.along * 9.0);
    let amber = mix(hex(0xE9A64A), hex(0x7FC9B0), 0.35 + 0.35 * sheen);
    var glass = ink(mix(under.color * 1.05, amber, 0.40 + 0.18 * sheen) * shade);
    glass.rough = 0.12;
    glass.height = 0.62;
    out = over(out, glass, fill(w.d));
    var gold = foil(hex(0xFFD98F) * shade);
    gold.foil = 0.35;
    var dark = ink(hex(0x4A2C10) * shade);
    dark.height = 0.6;
    out = over(out, dark, fill(w.vein - mix(0.52, 0.32, w.along)) * fill(w.d) * 0.6);
    out = over(out, gold, fill(w.vein - mix(0.30, 0.14, w.along)) * fill(w.d));
    out = over(out, gold, line(w.d + 0.35, mix(1.0, 0.45, w.along)));
    out.glow = hex(0xFFC060) * 0.10 * fill(w.d) * sheen;
    return out;
}

fn leg(under: Ink, q: vec2f, a: vec2f, b: vec2f, c: vec2f) -> Ink {
    let d = min(segment(q, a, b) - 0.95, segment(q, b, c) - 0.6);
    var out = under;
    out.color *= mix(0.5, 1.0, smoothstep(0.0, 2.0, d));
    var limb = ink(mix(hex(0x2B3A1E), hex(0xB88A3C), smoothstep(0.0, -0.9, d)));
    limb.height = 0.7;
    limb.rough = 0.25;
    return over(out, limb, fill(d));
}

fn paint(p: vec2f) -> Ink {
    var out = bark(p);
    // Both halves are the same, up to the light.
    let o = p - vec2f(0.0, -24.0);
    let q = vec2f(abs(o.x), o.y);
    let lit = mix(1.12, 0.82, smoothstep(-14.0, 14.0, o.x));

    let fore = wing(rot(0.36) * (q - vec2f(6.0, -13.0)), 50.0, 9.6);
    let hind = wing(rot(0.15) * (q - vec2f(3.6, -8.0)), 33.0, 8.0);
    let shadow = p - vec2f(3.5, 3.0) - vec2f(0.0, -24.0);
    let under = wing(rot(0.36) * (vec2f(abs(shadow.x), shadow.y) - vec2f(6.0, -13.0)), 50.0, 9.6);
    out.color *= mix(0.45, 1.0, smoothstep(-2.0, 3.0, under.d));

    out = leg(out, q, vec2f(6.0, -17.0), vec2f(14.5, -23.0), vec2f(17.0, -31.0));
    out = leg(out, q, vec2f(7.0, -11.0), vec2f(17.5, -13.0), vec2f(22.5, -19.0));
    out = paint_wing(out, hind, 0.8 * lit);

    // The hind body: rings that taper to a point.
    let t = clamp((q.y + 8.0) / 31.0, 0.0, 1.0);
    let half = 8.0 * sqrt(max(1.0 - pow(t, 2.6), 0.0));
    let tail = max((q.x - half) * 0.93, max(-8.0 - q.y, q.y - 23.0));
    let ring = fract((q.y + 0.045 * q.x * q.x) / 3.5);
    let round_ = sqrt(max(1.0 - pow(q.x / max(half, 0.1), 2.0), 0.0));
    var hull = ink(mix(hex(0x16240F), hex(0x5E7A2C), round_) * lit * (0.55 + 0.6 * smoothstep(0.0, 0.35, ring)));
    hull.color = mix(hull.color, hex(0xE3A33F) * lit, smoothstep(0.80, 0.9, ring) * 0.85);
    hull.height = 0.5 + 0.4 * round_;
    hull.rough = 0.25;
    out = over(out, hull, fill(tail));

    out = paint_wing(out, fore, lit);

    // The back, with its olive pattern.
    let back = shape(q, array(
        vec2f(0.0, -17.0), vec2f(5.0, -17.5), vec2f(9.6, -17.0), vec2f(11.6, -14.0),
        vec2f(10.4, -10.0), vec2f(8.6, -6.0), vec2f(6.6, -2.0), vec2f(3.6, 1.4),
        vec2f(0.0, 3.6), vec2f(-3.0, 1.5), vec2f(-6.0, -3.0), vec2f(-8.0, -8.0),
        vec2f(-9.0, -12.0), vec2f(-8.0, -16.0), vec2f(-5.0, -17.5), vec2f(-2.0, -17.2)));
    let dome = smoothstep(0.0, -7.0, back);
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 2.6, back));
    var shield = ink(mix(hex(0x1C2A12), hex(0x6F8F35), dome) * lit);
    let mark = abs(q.x - 4.2 - 1.8 * sin((q.y + 15.0) * 0.32)) - 1.25;
    shield.color = mix(shield.color, hex(0x151A0C) * lit, fill(mark) * smoothstep(1.0, -2.0, q.y));
    shield.height = 0.6 + 0.4 * dome;
    shield.rough = 0.22;
    out = over(out, shield, fill(back));
    out = over(out, foil(hex(0xF2BE62) * lit), line(back + 0.2, 0.5));
    // Its collar.
    let collar = box(q - vec2f(0.0, -19.2 + 0.018 * q.x * q.x), vec2f(11.2, 2.9), 2.2);
    var band = ink(mix(hex(0x31451B), hex(0x9DB64A), smoothstep(0.0, -2.6, collar)) * lit);
    band.color = mix(band.color, hex(0x1A2210), line(abs(q.x - 4.0) - 0.4 * q.y - 7.7, 0.5) + line(q.x, 0.5));
    band.height = 0.85;
    band.rough = 0.22;
    out = over(out, band, fill(collar));
    out = over(out, foil(hex(0xF2BE62)), line(collar, 0.45));
    // The head, blunt and wide, and the round eyes at its corners.
    let head = box(q - vec2f(0.0, -24.0 + 0.035 * q.x * q.x), vec2f(9.4, 3.0), 2.8);
    var face = ink(mix(hex(0x223214), hex(0x86A33E), smoothstep(0.0, -2.8, head)) * lit);
    face.height = 0.85;
    face.rough = 0.22;
    out = over(out, face, fill(head));
    out = over(out, foil(hex(0xF2BE62)), line(head, 0.35));
    let bead = (q - vec2f(10.6, -22.2)) / vec2f(2.6, 2.9);
    let b = length(bead);
    var amber = ink(mix(hex(0xC0561C), hex(0x3B1206), smoothstep(0.1, 1.0, b)) + vec3f(0.8, 0.7, 0.55) * smoothstep(0.35, 0.1, distance(bead, vec2f(-0.35, -0.4))));
    amber.rough = 0.1;
    amber.height = 1.0;
    out = over(out, amber, fill((b - 1.0) * 2.7));
    let feeler = segment(q, vec2f(4.2, -26.6), vec2f(7.6, -32.5)) - 0.25;
    out = over(out, foil(hex(0xD9A24E)), fill(feeler));

    // A smooth place where the bark has worn off, for the name.
    let worn = p.y - 35.5 - 1.6 * sin(p.x * 0.11) - 1.2 * noise(p * vec2f(0.4, 0.1));
    out.color *= mix(0.5, 1.0, smoothstep(0.0, 3.0, -worn));
    let year = sin((p.y * 1.0 + 3.0 * noise(p * vec2f(0.04, 0.12) + 3.0) + 0.4 * noise(p)) * 2.4);
    var wood = ink(mix(hex(0x4A2611), hex(0x6E3E1C), 0.5 + 0.5 * year) * mix(1.0, 0.75, smoothstep(0.0, 26.0, worn)));
    wood.height = 0.25;
    wood.rough = 0.5;
    out = over(out, wood, fill(-worn));
    out = over(out, foil(hex(0xE7B25E)), line(worn, 0.4));
    let brass = hex(0xF2C06A);
    out = dial(out, p, vec2f(-27.5, 17.0), 8.5, 8.6, hex(0x1B0E06), brass);
    return dial(out, p, vec2f(27.5, 17.0), 8.5, 8.6, hex(0x1B0E06), brass);
}
