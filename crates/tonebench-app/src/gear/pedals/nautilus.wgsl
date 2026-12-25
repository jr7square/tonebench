// The shell of a nautilus, cut open: one spiral, and the chambers it left behind
// as it grew. The attack knob sits where it began.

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

const EYE: vec2f = vec2f(-9.0, -10.0);
const REACH: f32 = 50.0;
// Growth of the radius per radian.
const GROWTH: f32 = 0.172;
// Where the shell opens.
const MOUTH: f32 = 0.18;

fn water(p: vec2f) -> Ink {
    let down = (p.y + 62.5) / 125.0;
    var out = ink(mix(mix(hex(0x3FA9B5), hex(0x0E5C80), smoothstep(0.0, 0.4, down)), hex(0x04203C), smoothstep(0.3, 0.85, down)));
    // Light from the surface, broken up by the waves.
    let sun = p - vec2f(-46.0, -110.0);
    let a = atan2(sun.x, sun.y);
    let shaft = smoothstep(0.42, 0.8, noise(vec2f(a * 13.0, 2.0)) * 0.65 + noise(vec2f(a * 31.0, 5.0)) * 0.35);
    out.color += hex(0x8FE3DA) * shaft * 0.30 * exp(-(p.y + 62.5) / 48.0);
    // Drifting specks, near and far.
    for (var i = 0; i < 3; i++) {
        let size = 5.0 + 4.0 * f32(i);
        let q = p / size + 7.7 * f32(i);
        let c = floor(q);
        let h = hash22(c + 3.0);
        let r = distance(q, c + 0.2 + 0.6 * h) * size;
        out.color += hex(0xBFF0EA) * 0.35 * exp(-r * r / (0.05 + 0.10 * f32(i))) * step(0.5, h.x);
    }
    return out;
}

fn bubble(under: Ink, p: vec2f, at: vec2f, r: f32) -> Ink {
    var out = under;
    let w = (p - at) / r;
    let d = length(w);
    let inside = fill((d - 1.0) * r);
    out.color += hex(0x9FE9EE) * inside * (0.06 + 0.5 * pow(min(d, 1.0), 6.0));
    out.color += vec3f(0.9) * inside * smoothstep(0.32, 0.1, distance(w, vec2f(-0.4, -0.45)));
    return out;
}

fn kelp(under: Ink, p: vec2f, root: f32, top: f32, seed: f32) -> Ink {
    var out = under;
    let t = p.y;
    let stem = root + 3.2 * sin(t * 0.075 + seed) + 1.2 * sin(t * 0.19 + 2.0 * seed);
    let x = p.x - stem;
    let tip = smoothstep(top, top + 14.0, t);
    let leaf = floor(t / 5.0);
    let along = fract(t / 5.0);
    let to = select(-1.0, 1.0, fract(leaf * 0.5) > 0.25);
    // Blades grow out and upwards from the stem in turn.
    let out_by = x * to;
    let wide = 7.5 * tip;
    let mid = 0.95 - 0.55 * clamp(out_by / 7.5, 0.0, 1.0);
    let thick = 0.23 * sin(PI * clamp(out_by / max(wide, 0.01), 0.0, 1.0));
    let blade = (abs(along - mid) - thick) * 5.0;
    let light = hex(0x3C9A83) * (0.35 + 0.6 * smoothstep(40.0, top, t));
    out = over(out, ink(light * 0.6), fill(blade) * step(0.0, out_by) * step(top, t));
    return over(out, ink(light), fill(abs(x) - 0.55) * step(top, t));
}

fn paint(p: vec2f) -> Ink {
    var out = water(p);
    out = kelp(out, p, 50.0, -46.0, 1.3);
    out = kelp(out, p, 38.0, -26.0, 4.1);
    out = kelp(out, p, -54.0, 2.0, 2.4);

    // The sea floor, rippled, with the net of light that waves throw.
    let dune = 34.0 + 2.5 * sin(p.x * 0.045 + 1.0) + 1.2 * noise(p * 0.12);
    let into = p.y - dune;
    let grain = sin((into + 2.0 * noise(p * vec2f(0.05, 0.2)) + 1.5 * sin(p.x * 0.09)) * 1.7);
    var sand = ink(mix(hex(0x3F7F88), hex(0x0A2E4B), smoothstep(0.0, 17.0, into)) * (1.0 + 0.16 * grain));
    let net = cells(p * vec2f(0.10, 0.24) + 0.6 * noise(p * 0.1));
    sand.color += hex(0x9FF0DF) * 0.24 * (1.0 - smoothstep(0.0, 0.16, net.y - net.x)) * exp(-into / 9.0) * step(0.0, into);
    sand.height = 0.4 + 0.12 * grain;
    out = over(out, sand, fill(-into));

    // The shell. `q` counts whorls inwards from the outside.
    let w = p - EYE;
    let r = length(w);
    var turn = atan2(w.y, w.x) - MOUTH;
    turn -= TAU * ceil(turn / TAU);
    let whorl = TAU * GROWTH;
    let q = -log(max(r, 0.1) / (REACH * exp(GROWTH * turn))) / whorl;
    let across = fract(q);
    let angle = turn - TAU * floor(q);
    let inside = q * whorl * r;
    // Its shadow in the water.
    let blur = p - EYE - vec2f(3.0, 5.0);
    out.color *= mix(0.55, 1.0, smoothstep(REACH * 0.62, REACH * 0.95, length(blur)));

    let arch = 1.0 - pow(2.0 * across - 1.0, 2.0);
    let count = angle / 0.27 + 0.95 * arch;
    let room = fract(count);
    let is_home = smoothstep(-1.37, -1.35, angle + 0.27 * 0.95 * arch);
    // Mother-of-pearl: pale, with thin veils of colour.
    let sheen = 6.0 * across + 0.7 * count + 2.2 * fbm(p * 0.11, 3);
    let veil = 0.5 + 0.5 * cos(sheen + vec3f(0.0, 2.1, 4.2));
    var pearl = mix(hex(0xFFF1DD), veil, 0.17);
    let depth = smoothstep(0.02, 0.75, room) * (0.45 + 0.55 * arch);
    let deep = mix(hex(0x7A3A22), hex(0x2B4A66), smoothstep(-7.0, -1.5, angle));
    var chamber = ink(mix(deep * 0.75, pearl, depth));
    chamber.height = 0.25 + 0.25 * depth;
    chamber.rough = 0.2;
    // The room it lived in is open to the sea.
    let far_in = smoothstep(0.0, -1.7, angle);
    var home = mix(hex(0xFFE9D2), hex(0xC9704A), pow(far_in, 1.3));
    home = mix(home, veil, 0.12) * (0.5 + 0.5 * pow(arch, 0.6)) * mix(1.0, 0.55, far_in);
    home *= 0.94 + 0.06 * sin(angle * 90.0 + 5.0 * arch);
    chamber.color = mix(chamber.color, home, is_home);
    out = over(out, chamber, fill(-inside));

    let gold = foil(hex(0xF3CE8E));
    // Walls between the rooms, and the tube that runs through them all.
    let wall = abs(count - round(count)) * 0.27 * r;
    out = over(out, gold, fill(wall - 0.18 - 0.011 * r) * step(0.0, q) * (1.0 - is_home));
    let tube = abs(across - 0.52) * whorl * r;
    out = over(out, gold, fill(tube - 0.02 * r * (0.6 + 0.4 * cos(TAU * room))) * step(0.0, q) * (1.0 - is_home) * 0.8);
    // The shell itself, thick outside and striped with rust.
    let near = min(across, 1.0 - across) * whorl * r;
    let thick = 0.45 + 0.028 * r;
    var rim = foil(mix(hex(0xFFE6BE), hex(0xC1683A), smoothstep(0.35, 0.6, noise(vec2f(angle * 9.0, 3.0)))));
    rim.foil = 0.65;
    out = over(out, rim, fill(near - thick) * step(0.0, q));
    let lip = segment(w, REACH * exp(-whorl) * vec2f(cos(MOUTH), sin(MOUTH)), REACH * vec2f(cos(MOUTH), sin(MOUTH)));
    out = over(out, gold, fill(lip - 0.7));
    out.glow = hex(0xFFCF9A) * 0.10 * fill(-inside) * depth;

    out = bubble(out, p, vec2f(41.0, -39.0), 3.4);
    out = bubble(out, p, vec2f(47.5, -47.0), 2.1);
    out = bubble(out, p, vec2f(39.0, -52.0), 1.5);
    out = bubble(out, p, vec2f(50.0, -31.0), 1.2);
    let brass = hex(0xF0CB88);
    out = dial(out, p, EYE, 10.0, 8.6, hex(0x07202F), brass);
    return dial(out, p, vec2f(44.0, 18.0), 8.0, 8.0, hex(0x07202F), brass);
}
