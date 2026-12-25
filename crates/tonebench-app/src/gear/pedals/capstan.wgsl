// The deck of an old tape machine: two reels, and the tape's way past the rollers,
// the heads and the capstan. Walnut below it for the name.

const LEFT: vec2f = vec2f(-37.0, -27.0);
const RIGHT: vec2f = vec2f(37.0, -27.0);
const TAPE_Y: f32 = 12.2;

fn foil(color: vec3f, height: f32) -> Ink {
    var out = ink(color);
    out.foil = 1.0;
    out.rough = 0.24;
    out.height = height;
    return out;
}

// Light on turned metal: four bright wedges, and grooves.
fn turned(p: vec2f) -> f32 {
    let a = atan2(p.y, p.x);
    let sheen = 0.5 + 0.5 * cos(2.0 * a - 1.5);
    return 0.62 + 0.42 * sheen * sheen + 0.06 * sin(length(p) * 22.0);
}

fn shadow(out: Ink, d: f32, reach: f32) -> Ink {
    var o = out;
    o.color *= mix(0.42, 1.0, smoothstep(0.0, reach, d));
    return o;
}

fn reel(under: Ink, p: vec2f, pack: f32, turn: f32) -> Ink {
    var out = under;
    let r = length(p);
    out = shadow(out, length(p - vec2f(1.4, 2.2)) - 26.0, 4.0);
    // Tape, wound in thousands of layers; some stand out a little.
    let layers = 0.75 + 0.35 * noise(vec2f(r * 5.0, 2.0)) + 0.15 * sin(r * 14.0);
    let gloss = pow(abs(cos(atan2(p.y, p.x) - 0.9)), 10.0);
    var tape = ink(hex(0x4B2413) * layers + hex(0xD9905A) * 0.42 * gloss);
    tape.height = 0.35;
    tape.rough = 0.25;
    var hollow = ink(hex(0x15100D));
    hollow.height = 0.15;
    out = over(out, hollow, fill(r - 25.6));
    out = over(out, tape, fill(r - pack));

    // The flange: a ring, three spokes and a middle.
    let sector = TAU / 3.0;
    let raw = atan2(p.y, p.x) + turn;
    let a = abs(raw - sector * round(raw / sector));
    let q = r * vec2f(cos(a), sin(a));
    // Windows with round corners between the spokes.
    let window = max(max(r - 22.6, 13.6 - r), -(q.y - 3.4));
    let round_ = max(window, 0.0);
    let plate = max(r - 26.0, -window);
    var metal = foil(mix(hex(0xC9C3B8), hex(0xF6F1E6), 0.5) * turned(p), 0.85);
    metal.height = 0.65 + 0.25 * smoothstep(0.0, 1.0, min(window + round_, 26.0 - r));
    out = shadow(out, abs(window) + 0.3, 2.0);
    out = over(out, metal, fill(plate));
    out = over(out, foil(hex(0xB4793E), 0.95), line(r - 24.6, 0.5) + line(window - 0.7, 0.3) * fill(r - 24.0));
    // Small holes in the spokes.
    let hole = length(vec2f(q.x - 18.2, q.y)) - 1.1;
    out = over(out, ink(hex(0x1A1411)), fill(hole));
    out = over(out, foil(hex(0xB4793E), 0.95), line(hole - 0.2, 0.35));
    return out;
}

fn roller(under: Ink, p: vec2f, radius: f32, tint: vec3f) -> Ink {
    var out = shadow(under, length(p - vec2f(0.6, 1.0)) - radius, 2.0);
    let r = length(p);
    out = over(out, foil(tint * turned(p), 0.9), fill(r - radius));
    out = over(out, ink(hex(0x2A1D15)), line(r - radius * 0.62, 0.25));
    out = over(out, foil(hex(0xB4793E), 1.0), fill(r - radius * 0.36));
    let slot = max(abs((rot(0.6) * p).x) - 0.14, r - radius * 0.3);
    out = over(out, ink(hex(0x24160E)), fill(slot));
    return out;
}

fn head(under: Ink, p: vec2f, tint: vec3f) -> Ink {
    // Rounded towards the tape, which passes below.
    var out = shadow(under, box(p - vec2f(0.5, 0.9), vec2f(4.2, 4.6), 1.0), 2.0);
    let d = max(box(p, vec2f(4.2, 4.6), 1.0), p.y - 4.6 + 0.05 * p.x * p.x);
    var shell = foil(tint * (0.75 + 0.4 * smoothstep(-4.2, 0.0, p.x) * smoothstep(5.0, 0.0, p.x)), 0.9);
    out = over(out, shell, fill(d));
    out = over(out, ink(hex(0x2A1D15)), line(d + 0.7, 0.22));
    // Laminated core and its gap.
    let core = box(p - vec2f(0.0, 2.2), vec2f(1.5, 1.9), 0.2);
    let sheets = abs(fract(p.x * 2.2) - 0.5);
    out = over(out, foil(hex(0xE8D2A8) * (0.6 + 0.8 * sheets), 0.95), fill(core));
    out = over(out, ink(hex(0x15100D)), fill(max(abs(p.x) - 0.09, core)));
    let screw = length(vec2f(abs(p.x) - 2.7, p.y + 2.9)) - 0.65;
    out = over(out, foil(hex(0x9A6A3B), 1.0), fill(screw));
    return out;
}

fn walnut(p: vec2f) -> vec3f {
    // Growth rings, cut lengthwise.
    let bend = 5.0 * fbm(vec2f(p.x * 0.022, p.y * 0.05 + 3.0), 3);
    let rings = p.y * 0.62 + bend * 1.6 + 7.0 * exp(-pow((p.x + 20.0) / 34.0, 2.0)) * 0.4;
    let ring = abs(fract(rings) - 0.5) * 2.0;
    let pore = noise(vec2f(p.x * 0.35, p.y * 7.0)) * noise(vec2f(p.x * 0.09, p.y * 2.6 + 9.0));
    var c = mix(hex(0x3B1C0E), hex(0x7A4524), 0.25 + 0.6 * smoothstep(0.1, 0.9, ring));
    c *= 0.72 + 0.55 * noise(vec2f(p.x * 0.05, p.y * 0.8));
    return c * mix(1.0, 0.45, smoothstep(0.30, 0.55, pore));
}

fn paint(p: vec2f) -> Ink {
    // Champagne-coloured plate, brushed sideways.
    let brush = noise(vec2f(p.x * 0.05, p.y * 9.0)) + 0.5 * noise(vec2f(p.x * 0.2, p.y * 21.0));
    var out = ink(mix(hex(0xC9AF86), hex(0xEBD8B4), 0.25 + 0.4 * brush) * mix(1.05, 0.82, smoothstep(-62.0, 27.0, p.y)));
    out.foil = 0.45;
    out.rough = 0.42;
    out.height = 0.4;

    // Walnut with a brass strip along its edge.
    let edge = 27.0;
    var wood = ink(walnut(p));
    wood.rough = 0.35;
    wood.height = 0.5;
    out = over(out, wood, fill(edge - p.y));
    out.color *= mix(0.55, 1.0, smoothstep(0.0, 2.2, abs(p.y - edge - 0.7) - 0.6));
    out = over(out, foil(hex(0xD9A25E), 0.95), fill(abs(p.y - edge) - 0.75));

    // A sunken bay for the tape's path.
    let bay = box(p - vec2f(0.0, 12.6), vec2f(61.0, 10.8), 5.0);
    var floor_ = ink(mix(hex(0x243D3B), hex(0x14282A), smoothstep(2.0, 24.0, p.y)) * (0.9 + 0.2 * noise(p * 6.0)));
    floor_.height = 0.12;
    floor_.rough = 0.5;
    floor_.color *= mix(0.5, 1.0, smoothstep(0.0, 3.0, -bay - 0.35 * (p.y - 2.0) + 2.0));
    out = over(out, floor_, fill(bay));
    out = over(out, foil(hex(0xD9A25E), 0.9), line(bay, 0.6));

    // The rail along which the record head slides, with its scale.
    let rail = max(abs(p.y - 19.4) - 0.35, abs(p.x + 2.0) - 27.0);
    out = over(out, foil(hex(0xE6DCC8), 0.7), fill(rail));
    let tick = (p.x + 29.0) / 2.7;
    let nth = round(tick);
    let long = step(abs(nth / 5.0 - round(nth / 5.0)), 0.01);
    let mark = max(abs(tick - nth) * 2.7 - 0.13, max(20.0 - p.y, p.y - 20.7 - 0.9 * long));
    out = over(out, foil(hex(0xE9C68E), 0.6), fill(mark) * step(abs(p.x + 2.0), 27.2));

    // Tape: off the left reel, around the rollers, past the heads, onto the right one.
    let l = segment(p, LEFT + vec2f(-22.0, 1.0), vec2f(-54.6, 8.0));
    let r = segment(p, RIGHT + vec2f(17.0, 1.0), vec2f(54.6, 8.0));
    let run = segment(p, vec2f(-51.0, TAPE_Y), vec2f(51.0, TAPE_Y));
    let bends = max(abs(length(vec2f(abs(p.x) - 50.7, p.y - 8.2)) - 4.0), max(50.7 - abs(p.x), 8.2 - p.y));
    let ribbon = min(min(l, r), min(run, bends)) - 0.55;
    out = shadow(out, min(length(max(vec2f(0.0), vec2f(abs(p.x) - 51.0, abs(p.y - TAPE_Y - 1.1)))) , 9.0) - 0.4, 1.2);
    var tape = ink(hex(0x6B3519) + hex(0xF2B27C) * 0.45 * smoothstep(0.15, -0.35, ribbon));
    tape.height = 0.6;
    tape.rough = 0.2;
    out = over(out, tape, fill(ribbon));

    out = roller(out, p - vec2f(-50.7, 8.2), 3.4, hex(0xEDE6D8));
    out = roller(out, p - vec2f(50.7, 8.2), 3.4, hex(0xEDE6D8));
    out = head(out, p - vec2f(-30.0, 7.4), hex(0xB9C2C0));
    out = head(out, p - vec2f(-7.0, 7.4), hex(0xE3A65C));
    out = head(out, p - vec2f(14.0, 7.4), hex(0xB9C2C0));
    // The record head's carriage reaches down to the rail.
    let arm = box(p - vec2f(-7.0, 17.0), vec2f(1.3, 3.6), 0.6);
    out = shadow(out, arm, 1.2);
    out = over(out, foil(hex(0xE3A65C), 0.9), fill(arm));
    out = over(out, ink(hex(0x3A2416)), fill(length(p - vec2f(-7.0, 19.4)) - 0.6));
    out = over(out, tape, fill(run - 0.55) * step(abs(p.x), 46.0));
    // Pinch wheel of rubber, and the capstan.
    let rubber = p - vec2f(33.0, 6.2);
    out = shadow(out, length(rubber - vec2f(0.6, 1.0)) - 5.4, 2.0);
    var black = ink(hex(0x24211F) * (0.7 + 0.6 * turned(rubber)));
    black.height = 0.9;
    black.rough = 0.6;
    out = over(out, black, fill(length(rubber) - 5.4));
    out = roller(out, rubber, 2.9, hex(0xEDE6D8));
    out = roller(out, p - vec2f(33.0, 14.4), 1.7, hex(0xFFF7E8));

    out = reel(out, p - LEFT, 22.0, 0.52);
    out = reel(out, p - RIGHT, 17.0, 1.2);

    // Dark discs behind the knobs, engraved like the machine's own.
    let discs = array(vec4f(0.0, -44.0, 7.6, 0.0), vec4f(LEFT, 9.6, 0.0), vec4f(RIGHT, 9.4, 0.0));
    for (var i = 0; i < 3; i++) {
        let k = discs[i];
        let v = p - k.xy;
        let len = length(v);
        let label = box(v - vec2f(0.0, 13.3), vec2f(k.z, 2.6), 1.3);
        let plate = min(len - 11.4, label);
        out = shadow(out, plate, 2.4);
        var dark = ink(hex(0x2B1810));
        dark.height = 0.8;
        dark.rough = 0.4;
        out = over(out, dark, fill(plate));
        out = over(out, foil(hex(0xE3B06A), 0.95), line(plate + 0.1, 0.55));
        let a = atan2(v.x, -v.y) / (PI / 6.0);
        let off = abs(a - round(a)) * (PI / 6.0) * len;
        out = over(out, foil(hex(0xF6D9A2), 0.9), fill(max(off - 0.2, abs(len - 10.0) - 0.6)) * step(abs(round(a)), 5.1));
    }
    // Screws at the upper corners of the plate.
    let c = vec2f(abs(p.x) - 61.2, p.y + 58.0);
    let screw = length(c) - 1.7;
    out = shadow(out, screw, 0.9);
    out = over(out, foil(hex(0xF0E4CC) * turned(c), 0.9), fill(screw));
    out = over(out, ink(hex(0x3A2A1E)), fill(max(abs((rot(0.8) * c).x) - 0.2, screw + 0.35)));
    return out;
}
