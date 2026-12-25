// A great bridge seen from the river. The sun rises in the valley behind it, so
// its face lies in cool shade and gold comes through the arch.

const CENTER: vec2f = vec2f(0.0, 6.0);
const OPENING: f32 = 38.0;
const RING: f32 = 44.5;
const SUN: vec2f = vec2f(7.0, 3.0);
const ROAD: f32 = -43.0;
const HORIZON: f32 = 8.0;
// The middle of the light in the keystone.
const LIGHT: vec2f = vec2f(0.0, -35.5);

// Distance to an upright arch: a half circle on straight sides.
fn arch(p: vec2f, radius: f32) -> f32 {
    let q = p - CENTER;
    return select(abs(q.x), length(q), q.y < 0.0) - radius;
}

fn gilt() -> Ink {
    var i = ink(hex(0xF0C06A));
    i.foil = 1.0;
    i.rough = 0.2;
    i.height = 1.0;
    return i;
}

// Cut stone: `d` is the distance to the edge of the block, negative inside.
fn stone(p: vec2f, d: f32, seed: vec2f, tone: vec3f) -> Ink {
    let grain = fbm(p * 1.3 + seed * 3.0, 4);
    let h = hash22(seed);
    var i = ink(tone * (0.72 + 0.45 * h.x) * (0.70 + 0.6 * grain));
    i.color *= mix(vec3f(0.90, 0.98, 1.10), vec3f(1.12, 1.0, 0.84), h.y);
    i.rough = 0.8;
    i.height = 0.35 + 0.30 * smoothstep(0.0, -0.5, d) + 0.16 * (grain - 0.5) + 0.10 * h.x;
    i.color *= mix(0.30, 1.0, smoothstep(0.02, -0.28, d));
    return i;
}

fn wall(p: vec2f, course: f32, width: f32, tone: vec3f) -> Ink {
    let row = floor(p.y / course);
    let x = p.x / width + 0.5 * (row - 2.0 * floor(row * 0.5)) + 0.3 * (hash1(row) - 0.5);
    let q = vec2f((fract(x) - 0.5) * width, (fract(p.y / course) - 0.5) * course);
    return stone(p, box(q, vec2f(width, course) * 0.5 - 0.06, 0.25), vec2f(floor(x), row) + 3.0, tone);
}

fn sky(p: vec2f) -> vec3f {
    let r = length((p - SUN) * vec2f(0.8, 1.0));
    var c = mix(hex(0xFFC476), hex(0x2B7F9E), smoothstep(4.0, 62.0, r));
    c = mix(c, hex(0x123F66), smoothstep(48.0, 90.0, r));
    // Streaks of cloud, lit from below.
    let q = vec2f(p.x * 0.028 + p.y * 0.012, p.y * 0.19);
    let cloud = smoothstep(0.42, 0.82, fbm(q + 0.35 * fbm(q * 2.0 + 5.0, 4) + 3.0, 7));
    c = mix(c, mix(hex(0xFFEBC8), hex(0xF7BE8C), smoothstep(12.0, 60.0, r)), cloud * 0.62);
    return c + hex(0xFFF0C8) * exp(-r * 0.16);
}

// A pointed tree standing on `y`: distance to its outline.
fn tree(p: vec2f, height: f32) -> f32 {
    let up = -p.y;
    let bough = 0.24 * height * (1.0 - up / height) * (0.65 + 0.35 * abs(fract(up / height * 6.0) * 2.0 - 1.0));
    return max(abs(p.x) - bough, max(-up, up - height));
}

fn trees(p: vec2f, ground: f32, size: f32, seed: f32) -> f32 {
    var d = 9.0;
    let step = size * 0.42;
    let cell = floor(p.x / step);
    for (var i = -1; i <= 1; i++) {
        let c = cell + f32(i);
        let h = hash22(vec2f(c, seed));
        d = min(d, tree(vec2f(p.x - (c + 0.2 + 0.6 * h.x) * step, p.y - ground - 0.4), size * (0.55 + 0.6 * h.y)));
    }
    return d;
}

fn valley(p: vec2f) -> Ink {
    var c = sky(p);
    let r = length(p - SUN);
    var shine = 0.10 + 0.75 * exp(-r * 0.20);

    // Ridges from far to near, each lower towards the river and in mist at its
    // foot.
    let tones = array(hex(0x9DB6B0), hex(0x5C929A), hex(0x23606E), hex(0x0B3240));
    for (var i = 0; i < 4; i++) {
        let f = f32(i);
        let away = p.x - SUN.x + 3.0 * sin(f * 2.1);
        let slope = 0.36 + 0.13 * f;
        let peaks = ridged(vec2f(p.x * (0.075 - 0.008 * f) + f * 7.7, f * 3.0), 6);
        let rise = max(abs(away) - 2.0 - 4.0 * f, 0.0) * slope;
        let crest = HORIZON + 1.6 * f - rise * (0.50 + 0.9 * peaks) - (3.5 - 0.6 * f) * peaks;
        var d = crest - p.y;
        if i > 1 {
            d = min(d, trees(p, crest, 1.5 + 1.6 * f, f));
        }
        // Gullies run down the slopes, lit on the side of the sun.
        let run = vec2f(p.x * 0.22 + 0.09 * p.y * sign(away), p.y * 0.05) * (0.7 + 0.25 * f);
        let rock = ridged(run + f, 5);
        let lit = ridged(run + f + vec2f(0.05 * sign(away), 0.0), 5) - rock;
        var face = tones[i] * (0.55 + 0.8 * rock);
        face += hex(0xFFB468) * saturate(lit * 3.0) * (0.50 - 0.08 * f);
        face += hex(0xFFAE5A) * exp(-max(p.y - crest, 0.0) * 0.9) * (0.50 - 0.12 * f) * exp(-abs(away) * 0.03);
        let foot = p.y + 4.0 * (fbm(vec2f(p.x * 0.07, p.y * 0.2) + f, 3) - 0.5);
        let mist = smoothstep(HORIZON - 11.0 + 4.0 * f, HORIZON + 3.0 + 3.0 * f, foot) * (0.75 - 0.22 * f);
        face = mix(face, hex(0xFFD9A2), mist);
        c = mix(c, face, fill(d));
        shine = mix(shine, 0.03 + 0.14 * mist, fill(d));
    }

    // The river winds towards us and carries the sun.
    let depth = p.y - HORIZON - 1.0;
    if depth > 0.0 {
        let way = SUN.x * exp(-depth * 0.13) + 5.5 * sin(depth * 0.27) * exp(-depth * 0.05) - 0.3;
        let bank = abs(p.x - way) - 0.7 - 0.55 * depth - 0.055 * depth * depth;
        let jag = 1.4 * (fbm(vec2f(p.x * 0.3, p.y * 0.7), 4) - 0.5) * min(depth * 0.4, 2.0);
        let ripple = fbm(vec2f(p.x * 0.16, p.y * (3.0 - 0.045 * depth)) + 4.0, 5);
        var water = mix(hex(0x5FAAB0), hex(0x0A2A3A), smoothstep(0.0, 24.0, depth));
        water *= 0.65 + 0.7 * ripple;
        let path = exp(-abs(p.x - way * 0.8) / (1.2 + 0.30 * depth)) * smoothstep(0.36, 0.62, ripple);
        water += hex(0xFFBE62) * path * mix(1.5, 0.30, smoothstep(2.0, 34.0, depth));
        let shore = fill(bank + jag);
        c = mix(c, water, shore);
        shine = mix(shine, 0.04 + 0.35 * path, shore);
        // A bright edge where water meets land.
        c += hex(0xFFE0A8) * line(bank + jag, 0.35) * 0.35 * exp(-depth * 0.09);
    }

    // Haze and beams.
    let s = p - SUN;
    let beam = noise(vec2f(atan2(s.y, s.x) * 9.0, 2.0)) * exp(-r * 0.05) * smoothstep(4.0, 12.0, r);
    c += hex(0xFFCF85) * (beam * 0.16 + 0.22 * exp(-r * 0.09));
    let disc = fill(r - 3.4);
    c = mix(c, hex(0xFFF8DE), disc);
    var out = ink(min(c, vec3f(1.0)));
    out.glow = c * shine + hex(0xFFC468) * beam * 0.07 + hex(0xFFE0A0) * disc * 0.4;
    out.height = 0.05;
    out.rough = 0.45;
    return out;
}

fn socket(under: Ink, p: vec2f, radius: f32, half: f32) -> Ink {
    let r = length(p);
    var out = under;
    out.color *= 1.0 - 0.7 * smoothstep(4.0, 0.0, length(p - vec2f(0.8, 1.3)) - radius - 5.6);
    // An eye in the wall, ringed with small stones.
    let count = 20.0;
    let turn = atan2(p.x, -p.y);
    let side = (0.5 - abs(fract(turn / TAU * count) - 0.5)) * TAU / count * r;
    let d = max(abs(r - radius - 4.3) - 1.4, 0.08 - side);
    out = over(out, stone(p, d, vec2f(floor(turn / TAU * count), 30.0), hex(0x9AA0A4)), fill(d));
    var dark = ink(hex(0x0C1519));
    dark.height = 0.2;
    out = over(out, dark, fill(r - radius - 2.9));
    out = over(out, gilt(), line(r - radius - 2.9, 0.6));
    let near = round(turn / (PI / 6.0));
    let mark = max(abs(turn - near * PI / 6.0) * r - 0.22, abs(r - radius - 1.5) - 0.65);
    var lit = ink(hex(0xFFE2A8));
    lit.glow = hex(0xFFC468) * 0.4;
    out = over(out, lit, fill(mark) * step(abs(near), 5.1));
    let plate = box(p - vec2f(0.0, radius + 4.8), vec2f(half, 2.7), 0.8);
    out = over(out, dark, fill(plate));
    return over(out, gilt(), line(plate, 0.5));
}

fn paint(p: vec2f) -> Ink {
    let q = p - CENTER;
    let r = length(q);
    let opening = arch(p, OPENING);
    let ring = arch(p, RING);
    let turn = atan2(q.x, -q.y);
    let shade = hex(0x74828C);

    var out = wall(p, 3.4, 8.2, shade);
    // Lighter towards the sky, streaked by rain, dark and mossy at the foot.
    let streak = fbm(vec2f(p.x * 0.30, p.y * 0.04), 5);
    out.color *= mix(1.25, 0.50, smoothstep(-44.0, 26.0, p.y)) * (1.0 - 0.45 * smoothstep(0.48, 0.72, streak));
    let moss = smoothstep(0.50, 0.68, fbm(p * 0.16 + 6.0, 5) + 0.010 * (p.y - 6.0));
    out.color = mix(out.color, hex(0x2C5138) * (0.6 + 0.8 * fbm(p * 1.5, 3)), 0.65 * moss);
    out.color *= 1.0 - 0.6 * smoothstep(5.0, 0.0, ring);

    // Rock and trees where the bridge stands on the valley's sides.
    let ground = 19.0 - 0.34 * max(abs(p.x) - 44.0, 0.0) - 5.0 * fbm(vec2f(p.x * 0.10, 3.0), 4);
    let slope = min(ground - p.y, trees(p, ground, 7.5, 21.0));
    if abs(p.x) > OPENING - 2.0 {
        let rock = ridged(vec2f(p.x * 0.10 + p.y * 0.05, p.y * 0.07), 5);
        var land = ink(mix(hex(0x0A2229), hex(0x2E5660), pow(rock, 1.6)) * step(ground, p.y) + hex(0x07191D) * step(p.y, ground));
        land.rough = 0.8;
        land.height = 0.25 + 0.45 * rock * step(ground, p.y);
        out = over(out, land, fill(slope));
    }

    // Two rings of blocks that all point at the centre.
    if ring < 0.6 {
        for (var i = 0; i < 2; i++) {
            let inner = i == 1;
            let low = select(RING - 2.2, OPENING, inner);
            let high = select(RING, RING - 2.2, inner);
            let count = select(38.0, 27.0, inner);
            var place = turn / PI * count;
            var side = (0.5 - abs(place - round(place))) * PI / count * r;
            var seed = vec2f(round(place), 40.0 + f32(i));
            if q.y > 0.0 {
                let course = 4.4;
                side = (0.5 - abs(fract(q.y / course) - 0.5)) * course;
                seed = vec2f(floor(q.y / course), sign(q.x) * 7.0 + 60.0);
            }
            let d = max(max(arch(p, high), -arch(p, low)), 0.07 - side);
            var block = stone(p, d, seed, select(hex(0x9AA3A8), hex(0xB4AFA4), inner));
            block.height += select(0.25, 0.12, inner);
            let warm = exp(-max(opening, 0.0) * 0.42);
            block.color += hex(0xFFA64A) * warm * 0.34;
            block.glow = hex(0xFF9A3C) * warm * 0.20;
            out = over(out, block, fill(d));
        }
    }

    // The vault, lit from behind, and the valley beyond.
    let view = valley(p);
    if opening < 0.5 {
        let beyond = arch(p - vec2f(1.2, 1.7), OPENING - 2.6);
        let joint = abs(fract(turn / PI * 27.0) - 0.5);
        var vault = ink(hex(0xD98A40) * (0.6 + 0.8 * fbm(vec2f(turn * 34.0, r * 0.9), 4)));
        vault.color *= 1.0 - 0.6 * smoothstep(0.45, 0.49, joint) * step(q.y, 0.0);
        let reach = smoothstep(5.0, 0.0, beyond);
        vault.color *= 0.25 + 0.9 * reach;
        vault.glow = hex(0xFF9A3A) * reach * 0.28;
        vault.height = 0.2 * smoothstep(0.0, 3.0, beyond);
        out = over(out, over(view, vault, fill(-beyond)), fill(opening));
    }

    // Below the bridge the river is wide, and dark under the name.
    let shore = 26.0 - 4.5 * fbm(vec2f(p.x * 0.09, 1.0), 4) + 3.0 * smoothstep(OPENING, OPENING + 20.0, abs(p.x));
    let surface = fbm(vec2f(p.x * 0.07, p.y * 1.5) + 4.0, 5);
    var river = ink(mix(hex(0x0D3342), hex(0x04121A), smoothstep(22.0, 42.0, p.y)) * (0.55 + 0.95 * surface));
    let path = exp(-pow(p.x / 24.0, 2.0)) * smoothstep(0.42, 0.62, surface) * smoothstep(50.0, 24.0, p.y);
    river.color += hex(0xFFB058) * path * 0.45;
    river.glow = hex(0xFFA848) * path * 0.16;
    river.rough = 0.25;
    river.height = 0.10 + 0.25 * surface;
    // Sharp against stone and rock, melting into the river under the arch.
    let under = smoothstep(OPENING - 2.4, OPENING - 3.0, abs(p.x));
    let line_y = mix(shore, 25.6, smoothstep(RING + 5.0, RING - 1.0, abs(p.x))) + 0.5 * (surface - 0.5);
    out.color *= mix(1.0 - 0.7 * smoothstep(5.0, 0.0, line_y - p.y), 1.0, under);
    out = over(out, river, mix(fill(line_y - p.y), smoothstep(23.0, 30.0, p.y), under));
    out.color += hex(0xBFD8D4) * line(p.y - line_y - 0.2, 0.35) * (1.0 - under) * 0.35;

    // Road: a row of corbels, a cornice and a parapet against the sky.
    if p.y < ROAD + 6.0 {
        let above = p.y - ROAD;
        out.color *= 1.0 - 0.65 * smoothstep(5.5, 2.0, above);
        let pitch = 3.9;
        let cell = (fract(p.x / pitch) - 0.5) * pitch;
        let corbel = box(vec2f(cell, above - 2.4), vec2f(0.95, 1.5), 0.5);
        out = over(out, stone(p, corbel, vec2f(floor(p.x / pitch), 50.0), hex(0xA2A9AC)), fill(corbel));
        let block = (0.5 - abs(fract(p.x / 11.0) - 0.5)) * 11.0;
        let cornice = max(max(above - 1.2, -above - 1.2), 0.07 - block);
        out = over(out, stone(p, cornice, vec2f(floor(p.x / 11.0), 70.0), hex(0xC2C2BC)), fill(cornice));
        let panel = (0.5 - abs(fract(p.x / 15.6 + 0.5) - 0.5)) * 15.6;
        let parapet = max(max(above + 1.3, -above - 5.0), 0.07 - panel);
        let post = max(abs((fract(p.x / 31.2) - 0.5) * 31.2) - 1.9, max(above + 1.3, -above - 7.0));
        var top = ink(sky(p));
        top.glow = top.color * 0.10;
        top.height = 0.05;
        top = over(top, stone(p, parapet, vec2f(floor(p.x / 15.6 + 0.5), 80.0), hex(0x93A0A8)), fill(parapet));
        top = over(top, stone(p, post, vec2f(floor(p.x / 31.2), 90.0), hex(0xB6BDBF)), fill(post));
        out = over(out, top, fill(above + 1.3));
    }

    // The keystone stands proud and holds the light.
    let k = p - LIGHT + vec2f(0.0, 0.6);
    let taper = 6.0 - 0.15 * k.y;
    let key = max(abs(k.x) - taper, abs(k.y) - 9.4);
    let aura = exp(-max(key, 0.0) * 0.13);
    out.color *= 1.0 - 0.75 * smoothstep(3.0, -0.5, max(abs(k.x - 1.0) - taper, abs(k.y - 1.6) - 9.4));
    out.color += hex(0xFFAE48) * 0.13 * aura;
    out.glow += hex(0xFFA838) * 0.16 * aura;
    let close = exp(-length(p - LIGHT) * 0.13);
    var gem = stone(p * 0.7, key, vec2f(77.0, 3.0), hex(0xF2C274));
    gem.color += hex(0xFFB648) * close * 0.35;
    gem.glow = hex(0xFFB040) * (0.12 + 0.65 * close);
    gem.height = 0.70 + 0.30 * smoothstep(0.0, -1.2, key);
    out = over(out, gem, fill(key));
    out = over(out, gilt(), line(key + 1.5, 0.45));
    out = over(out, gilt(), line(length(p - LIGHT) - 3.9, 0.8));

    out = socket(out, p - vec2f(-58.0, -21.5), 10.0, 9.0);
    out = socket(out, p - vec2f(58.0, -21.5), 10.0, 14.5);
    return out;
}
