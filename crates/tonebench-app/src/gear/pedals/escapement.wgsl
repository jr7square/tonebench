// The movement of a fine watch: wheels of gilded brass, a balance with its hairspring,
// ruby bearings and blued screws under polished bridges.

const BALANCE: vec2f = vec2f(15.0, 7.0);
const ESCAPE: vec2f = vec2f(-17.5, 13.5);

fn metal(color: vec3f, shine: f32, height: f32) -> Ink {
    var i = ink(color * shine);
    i.foil = 0.85;
    i.rough = 0.24;
    i.height = height;
    return i;
}

// What falls on the parts below something with distance `d`.
fn shadow(under: Ink, d: f32, reach: f32) -> Ink {
    var out = under;
    out.color *= mix(0.32, 1.0, smoothstep(-0.2 * reach, reach, d));
    return out;
}

// Brushed in circles, with the bright cones that this gives.
fn turned(p: vec2f, phase: f32) -> f32 {
    let a = atan2(p.y, p.x);
    let r = length(p);
    return 0.62 + 0.30 * pow(abs(cos(a + phase)), 6.0) + 0.16 * (noise(vec2f(r * 5.0, 2.0)) - 0.5);
}

// A wheel with teeth, spokes and a hub.
fn gear(p: vec2f, radius: f32, teeth: f32, spokes: f32, phase: f32) -> f32 {
    let r = length(p);
    let a = atan2(p.y, p.x) + phase;
    let tooth = abs(fract(a / TAU * teeth) - 0.5) * 2.0;
    let rim = r - radius + 1.25 * smoothstep(0.30, 0.68, tooth);
    let sector = (fract(a / TAU * spokes) - 0.5) * TAU / spokes;
    let arm = abs(sin(sector)) * r - 0.9 - 0.035 * r;
    let hole = max(max(r - radius * 0.76, radius * 0.27 - r), -arm);
    return max(rim, -(hole + 0.0));
}

fn wheel(under: Ink, p: vec2f, radius: f32, teeth: f32, spokes: f32, phase: f32, color: vec3f, height: f32) -> Ink {
    let d = gear(p, radius, teeth, spokes, phase);
    var out = shadow(under, gear(p - vec2f(0.8, 1.5), radius, teeth, spokes, phase), 1.6);
    var body = metal(color, turned(p, phase * 0.3 + 0.8), height);
    // Bright bevels on the upper left of every edge.
    let up = gear(p + vec2f(0.25, 0.35), radius, teeth, spokes, phase);
    body.color *= 1.0 + 0.8 * clamp((d - up) * 2.0, -0.6, 0.8) * smoothstep(-0.7, 0.0, d);
    out = over(out, body, fill(d));
    let r = length(p);
    out = over(out, metal(color * 0.55, 1.0, height), line(r - radius * 0.86, 0.22) * fill(d));
    return out;
}

fn ruby(under: Ink, p: vec2f, radius: f32) -> Ink {
    let r = length(p);
    var out = shadow(under, length(p - vec2f(0.4, 0.8)) - radius - 0.9, 1.2);
    out = over(out, metal(hex(0xF3CD7C), turned(p, 0.4) + 0.2, 0.8), fill(r - radius - 0.8));
    let lit = saturate(0.35 + 0.5 * dot(p / radius, vec2f(0.55, 0.8)));
    var stone = ink(mix(hex(0x7A0626), hex(0xFF4A74), lit));
    stone.rough = 0.08;
    stone.height = 0.75;
    stone.glow = hex(0xFF2A58) * 0.10 * lit;
    out = over(out, stone, fill(r - radius));
    out = over(out, ink(hex(0x2A0410)), fill(r - 0.28 * radius));
    return over(out, ink(hex(0xFFE6EC)), smoothstep(0.28, 0.12, length(p / radius + vec2f(0.38, 0.46))));
}

fn screw(under: Ink, p: vec2f, radius: f32, turn: f32) -> Ink {
    let r = length(p);
    var out = shadow(under, r - radius - 0.4, 0.8);
    var head = ink(mix(hex(0x10245E), hex(0x5C8CF0), saturate(0.45 - 0.35 * (p.x + p.y) / radius)));
    head.foil = 0.8;
    head.rough = 0.15;
    head.height = 0.85;
    out = over(out, head, fill(r - radius));
    let q = rot(turn) * p;
    return over(out, ink(hex(0x070C1C)), fill(max(abs(q.y) - 0.22 * radius, r - radius)));
}

fn balance(under: Ink, p: vec2f) -> Ink {
    let r = length(p);
    let radius = 21.0;
    let rim = abs(r - radius + 1.5) - 1.5;
    let a = atan2(p.y, p.x) + 0.35;
    let sector = (fract(a / TAU * 3.0) - 0.5) * TAU / 3.0;
    let arm = max(abs(sin(sector)) * r - 1.0 - 0.02 * r, r - radius + 1.0) + 20.0 * step(cos(sector), 0.0);
    let hub = r - 3.6;
    let d = min(rim, min(arm, hub));
    var out = shadow(under, d - 0.3, 2.2);
    var gold = metal(hex(0xF2C56A), turned(p, 2.2) + 0.12, 0.8);
    // Weights around the rim.
    let near = round(a / TAU * 18.0) / 18.0 * TAU - 0.35;
    let nut = length(p - (radius + 0.4) * vec2f(cos(near), sin(near))) - 0.95;
    out = shadow(out, nut - 0.2, 0.8);
    out = over(out, metal(hex(0xFFE2A0), 0.75 + 0.3 * saturate(-nut), 0.85), fill(nut));
    out = over(out, gold, fill(d));
    out = over(out, metal(hex(0x7A5418), 1.0, 0.7), line(r - radius + 1.5, 0.2));
    // The hairspring, a spiral of blued steel.
    if r > 3.6 && r < 14.4 {
        let turn = r / 1.25 - (atan2(p.y, p.x) + PI) / TAU;
        let wire = abs(fract(turn) - 0.5) * 1.25;
        out = shadow(out, abs(fract((length(p - vec2f(0.3, 0.6)) / 1.25) - (atan2(p.y, p.x) + PI) / TAU) - 0.5) * 1.25 - 0.1, 0.35);
        var steel = ink(mix(hex(0x1B3A8C), hex(0x9CC0FF), 0.5 + 0.5 * cos(atan2(p.y, p.x) * 2.0 + 0.8)));
        steel.foil = 0.8;
        steel.rough = 0.15;
        steel.height = 0.9;
        out = over(out, steel, fill(wire - 0.17));
    }
    return out;
}

fn escape_wheel(under: Ink, p: vec2f) -> Ink {
    let r = length(p);
    let a = atan2(p.y, p.x) + 0.2;
    // Fifteen hooked teeth.
    let t = fract(a / TAU * 15.0 + 0.055 * max(r - 8.0, 0.0));
    let tooth = 8.4 + 3.6 * smoothstep(0.62, 0.95, t) * step(t, 0.985);
    let sector = (fract(a / TAU * 4.0) - 0.5) * TAU / 4.0;
    let arm = abs(sin(sector)) * r - 0.75;
    let d = max((r - tooth) * 0.6, -max(max(r - 7.0, 2.4 - r), -arm));
    var out = shadow(under, d - 0.4, 1.4);
    return over(out, metal(hex(0xDCE4EA), turned(p, 1.1) + 0.1, 0.65), fill(d));
}

// The anchor between the escape wheel and the balance, with its two pallets.
fn anchor(under: Ink, p: vec2f) -> Ink {
    let axis = vec2f(-8.0, 0.0);
    let a = segment(p, axis, vec2f(-10.0, 5.6)) - 1.1;
    let b = segment(p, axis, vec2f(-15.0, -0.2)) - 1.1;
    let c = segment(p, axis, vec2f(5.0, 3.6)) - 0.8;
    let d = min(min(a, b), min(c, length(p - axis) - 2.2));
    var out = shadow(under, d - 0.3, 1.5);
    out = over(out, metal(hex(0xE6ECF0), 0.8 + 0.25 * noise(p * vec2f(0.4, 5.0)), 0.75), fill(d));
    let first = box(rot(0.4) * (p - vec2f(-10.6, 6.6)), vec2f(0.75, 1.7), 0.2);
    let second = box(rot(1.1) * (p - vec2f(-16.2, 0.4)), vec2f(0.75, 1.7), 0.2);
    var stone = ink(mix(hex(0x9A0A34), hex(0xFF6A8C), saturate(0.5 - 0.3 * p.x - 3.0)));
    stone.color = hex(0xE8335E);
    stone.rough = 0.1;
    stone.height = 0.85;
    return over(out, stone, fill(min(first, second)));
}

// Plate with stripes, a bright bevel and room for something.
fn bridge(under: Ink, p: vec2f, d: f32, lower: f32) -> Ink {
    var out = shadow(under, lower, 2.6);
    let across = (p.x * 0.80 + p.y * 0.60) / 6.0;
    let stripe = fract(across);
    let brushed = 0.93 + 0.14 * noise(vec2f(across * 60.0, (p.y * 0.8 - p.x * 0.6) * 0.15));
    var steel = metal(mix(hex(0x6F7C88), hex(0xD9E2E8), smoothstep(0.0, 1.0, stripe)), brushed, 0.86);
    steel.rough = 0.3;
    out = over(out, steel, fill(d));
    var edge = metal(hex(0xFFF3D8), 1.0, 0.95);
    edge.rough = 0.12;
    return over(out, edge, line(d + 0.45, 0.7));
}

fn dial(under: Ink, p: vec2f, radius: f32, half: f32) -> Ink {
    let r = length(p);
    let label = box(p - vec2f(0.0, radius + 4.8), vec2f(half, 2.5), 2.5);
    let d = min(r - radius - 2.6, label);
    let low = min(length(p - vec2f(0.7, 1.4)) - radius - 2.6, box(p - vec2f(0.5, radius + 5.8), vec2f(half, 2.5), 2.5));
    var out = shadow(under, low, 2.4);
    var enamel = ink(mix(hex(0x0E1B3E), hex(0x1D3A78), saturate(0.4 - 0.03 * (p.x + p.y))));
    enamel.rough = 0.12;
    enamel.height = 0.8;
    out = over(out, enamel, fill(d));
    var gold = metal(hex(0xFFD98C), 1.0, 0.92);
    out = over(out, gold, line(d, 0.55));
    let a = atan2(p.x, -p.y) / (PI / 12.0);
    let off = abs(a - round(a)) * (PI / 12.0) * r;
    let long = select(0.35, 0.75, abs(fract(round(a) * 0.5)) < 0.1);
    return over(out, gold, fill(max(off - 0.14, abs(r - radius - 1.9 + long) - long)) * step(abs(round(a)), 10.1));
}

fn paint(p: vec2f) -> Ink {
    // The main plate, covered with overlapping polished spots.
    let size = 4.4;
    let row = floor(p.y / (size * 0.87));
    var spot = 9.0;
    var key = 0.0;
    var q = vec2f(0.0);
    for (var j = 0; j <= 1; j++) {
        let y = row + f32(j);
        let shift = 0.5 * (y - 2.0 * floor(y * 0.5));
        let c = vec2f((floor(p.x / size - shift) + 0.5 + shift) * size, y * size * 0.87);
        let d = distance(p, c);
        if d < size * 0.72 {
            spot = d;
            q = p - c;
            key = hash21(vec2f(c.x, y));
        }
    }
    let cone = pow(abs(cos(atan2(q.y, q.x) - 0.9 + 0.3 * key)), 3.0);
    var out = metal(hex(0x9A8D78), 0.55 + 0.75 * cone + 0.10 * noise(vec2f(spot * 9.0, key * 7.0)), 0.18);
    out.color *= mix(1.0, 0.6, smoothstep(size * 0.45, size * 0.72, spot));
    out.color *= mix(1.0, 0.6, smoothstep(35.0, 80.0, length(p)));

    // Openings with deeper wheels.
    let well = length(p - vec2f(47.0, -4.0)) - 11.0;
    var deep = ink(hex(0x14110C));
    deep.height = 0.0;
    out = over(out, deep, fill(well));
    out = over(out, metal(hex(0xF5D590), 0.9, 0.3), line(well, 0.7));
    var low = wheel(out, p - vec2f(48.5, -3.0), 9.6, 30.0, 5.0, 0.2, hex(0xB07A3A), 0.2);
    out = over(out, low, fill(well + 0.5));

    // The train of wheels.
    out = wheel(out, p - vec2f(-42.0, -2.0), 13.0, 40.0, 5.0, 0.6, hex(0xD9A24E), 0.35);
    out = wheel(out, p - vec2f(40.0, -38.5), 15.6, 48.0, 6.0, 0.25, hex(0xC98A4C), 0.35);
    out = wheel(out, p - vec2f(14.0, -38.5), 15.8, 48.0, 6.0, 0.05, hex(0xEFC36C), 0.5);
    out = wheel(out, p - vec2f(-24.0, -28.5), 26.5, 84.0, 6.0, 0.3, hex(0xE4B055), 0.62);
    out = wheel(out, p - vec2f(-24.0, -28.5), 18.6, 44.0, 60.0, 0.1, hex(0xC9D3DA), 0.72);

    out = escape_wheel(out, p - ESCAPE);
    out = ruby(out, p - ESCAPE, 1.35);
    out = balance(out, p - BALANCE);
    out = anchor(out, p);
    out = ruby(out, p - vec2f(-8.0, 0.0), 1.1);

    // The bridge below, with the name, and the arm that holds the balance.
    let wave = 34.0 + 3.0 * sin(p.x * 0.055 + 2.2);
    let base = max(wave - p.y, box(p - vec2f(0.0, 45.0), vec2f(51.0, 14.5), 6.0));
    let cock = min(segment(p, BALANCE, vec2f(24.0, 40.0)) - 4.4 - 0.10 * max(p.y - 14.0, 0.0), length(p - BALANCE) - 5.4);
    let whole = min(base, cock) - 0.8 * saturate(1.0 - abs(base - cock) * 0.2);
    let s = p - vec2f(0.8, 1.7);
    let low_base = max(34.0 + 3.0 * sin(s.x * 0.055 + 2.2) - s.y, box(s - vec2f(0.0, 45.0), vec2f(51.0, 14.5), 6.0));
    let low_cock = min(segment(s, BALANCE, vec2f(24.0, 40.0)) - 4.4 - 0.10 * max(s.y - 14.0, 0.0), length(s - BALANCE) - 5.4);
    out = bridge(out, p, whole, min(low_base, low_cock));
    out = ruby(out, p - BALANCE, 2.0);
    out = screw(out, p - vec2f(18.4, 21.0), 1.5, 0.5);
    out = screw(out, p - vec2f(-47.2, 53.0), 1.7, 1.1);
    out = screw(out, p - vec2f(-47.2, 39.5), 1.7, 2.3);
    out = screw(out, p - vec2f(26.0, 55.0), 1.6, 0.2);

    // Dark enamel for the name.
    let plate = box(p - vec2f(-10.5, 46.6), vec2f(32.5, 6.8), 3.0);
    out.color *= mix(0.6, 1.0, smoothstep(0.0, 1.0, plate));
    var enamel = ink(mix(hex(0x1D3A78), hex(0x0C1736), smoothstep(40.0, 53.0, p.y)));
    enamel.rough = 0.12;
    enamel.height = 0.8;
    out = over(out, enamel, fill(plate));
    out = over(out, metal(hex(0xFFD98C), 1.0, 0.95), line(plate, 0.6));

    out = dial(out, p - vec2f(-24.0, -28.5), 12.0, 7.6);
    out = dial(out, p - vec2f(14.0, -38.5), 7.5, 6.6);
    out = dial(out, p - vec2f(40.0, -38.5), 7.5, 9.0);
    // Around the switch.
    let t = p - vec2f(-37.5, 16.5);
    let around = box(t, vec2f(12.6, 13.6), 3.0);
    out = shadow(out, box(t - vec2f(0.7, 1.4), vec2f(12.6, 13.6), 3.0), 2.0);
    out = over(out, enamel, fill(around));
    out = over(out, metal(hex(0xFFD98C), 1.0, 0.95), line(around, 0.55));
    return out;
}
