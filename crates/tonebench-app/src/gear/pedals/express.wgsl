// A steam locomotive at the end of the day, seen from the track in front of it. Its
// lamp is lit, its steam catches the last light, and rails run off to the horizon.

const FACE: vec2f = vec2f(-34.0, -11.5);
const LAMP: vec2f = vec2f(-34.0, -35.0);
const HORIZON: f32 = 9.0;
const SUN: vec2f = vec2f(27.0, 7.0);

fn brass(shine: f32) -> Ink {
    var i = ink(mix(hex(0x7A4E16), hex(0xFFD98C), shine));
    i.foil = 1.0;
    i.rough = 0.22;
    i.height = 0.9;
    return i;
}

fn iron(color: vec3f, light: f32) -> Ink {
    var i = ink(color * (0.35 + 1.5 * light));
    i.rough = 0.4;
    i.height = 0.45 + 0.3 * light;
    return i;
}

fn sky(p: vec2f) -> Ink {
    let up = saturate((HORIZON - p.y) / 72.0);
    var c = mix(hex(0xFFB45C), hex(0xE0705A), smoothstep(0.0, 0.16, up));
    c = mix(c, hex(0x7A4A78), smoothstep(0.12, 0.38, up));
    c = mix(c, hex(0x1D3560), smoothstep(0.30, 0.68, up));
    c = mix(c, hex(0x0A1838), smoothstep(0.60, 1.0, up));
    let r = distance(p * vec2f(0.75, 1.0), SUN * vec2f(0.75, 1.0));
    c += hex(0xFFC870) * exp(-r * 0.09) * 0.6;
    // Long clouds, bright along their lower edge.
    let q = vec2f(p.x * 0.022 + p.y * 0.01, p.y * 0.13);
    let thick = fbm(q + 0.4 * fbm(q * 2.3, 4) + 2.0, 6);
    let under = fbm(q + vec2f(0.0, 0.14) + 0.4 * fbm(q * 2.3, 4) + 2.0, 6);
    let cloud = smoothstep(0.48, 0.66, thick);
    let rim = saturate((thick - under) * 7.0);
    c = mix(c, mix(hex(0x43345E), hex(0xFF9A66), rim), cloud * (0.75 - 0.35 * up));
    var out = ink(c);
    let star = hash22(floor(p * 0.55));
    let at = (fract(p * 0.55) - 0.2 - 0.6 * star) / 0.55;
    let spark = smoothstep(0.24, 0.05, length(at)) * step(0.80, hash21(floor(p * 0.55) + 9.0));
    let clear = smoothstep(0.55, 0.9, up) * (1.0 - cloud);
    out.color += hex(0xDDE8FF) * spark * clear;
    out.glow = c * 0.10 * exp(-r * 0.05) + hex(0xDDE8FF) * spark * clear * 0.4;
    out.height = 0.05;
    return out;
}

// Rails, sleepers and ballast of a track. `near` is where its rails are at y = 60.
fn track(under: Ink, p: vec2f, vanish: vec2f, near: vec2f) -> Ink {
    let depth = (p.y - vanish.y) / (60.0 - vanish.y);
    if depth <= 0.01 {
        return under;
    }
    let middle = mix(vanish.x, 0.5 * (near.x + near.y), depth);
    let gauge = 0.5 * (near.y - near.x) * depth;
    let x = (p.x - middle) / gauge;
    var out = under;
    // Sleepers get closer with the distance.
    let row = 5.2 / depth;
    let part = abs(fract(row) - 0.5) * 2.0;
    let wood = smoothstep(0.42, 0.55, part) * step(abs(x), 1.5) * smoothstep(0.06, 0.2, depth);
    let grain = fbm(vec2f(p.x * 0.5, p.y * 3.0), 3);
    var tie = ink(mix(hex(0x2B1D18), hex(0x6B4A38), grain));
    tie.height = 0.5;
    out = over(out, tie, wood * 0.9);
    let width = max(0.075 * gauge, 0.22);
    let rail = min(abs(x - 1.0), abs(x + 1.0)) * gauge - width;
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 1.6 * depth + 0.2, rail));
    var steel = ink(mix(hex(0x8C6B62), hex(0xFFD2A0), smoothstep(1.0, 0.15, depth)));
    steel.foil = 0.8;
    steel.rough = 0.2;
    steel.height = 0.8;
    steel.glow = hex(0xFF9A50) * 0.10 * exp(-depth * 4.0);
    return over(out, steel, fill(rail));
}

fn land(p: vec2f) -> Ink {
    var out = sky(p);
    let tones = array(hex(0x7C4C62), hex(0x43304E), hex(0x1E2038));
    for (var i = 0; i < 3; i++) {
        let f = f32(i);
        let crest = HORIZON + 0.5 * f - (9.0 - 2.6 * f) * fbm(vec2f(p.x * (0.030 + 0.012 * f) + 9.0 * f, f), 4)
            - 0.05 * max(p.x - 30.0, 0.0) * (1.0 + f)
            - select(0.0, 1.3 * noise(vec2f(p.x * 1.3, 3.0)) + 0.6 * noise(vec2f(p.x * 3.1, 8.0)), i == 2);
        let inside = p.y - crest;
        var c = mix(tones[i], hex(0xFFA264), 0.45 * exp(-inside * 0.35) * exp(-abs(p.x - SUN.x) * 0.035));
        var hill = ink(c);
        hill.height = 0.1 + 0.05 * f;
        out = over(out, hill, fill(-inside));
    }
    // Ground: gravel in the last light.
    let depth = p.y - HORIZON;
    if depth > 0.0 {
        let near = depth / 53.0;
        let size = mix(3.2, 0.95, near);
        let stones = cells(p * vec2f(0.7, 1.2) * size);
        let tone = 0.35 + 0.65 * (1.0 - stones.x);
        var c = mix(hex(0x5B3B3C), hex(0x201C2A), smoothstep(0.0, 0.55, near)) * (0.5 + 0.9 * tone);
        c += hex(0xFF9450) * 0.28 * exp(-depth * 0.10) * exp(-abs(p.x - SUN.x) * 0.03);
        var ground = ink(c);
        ground.height = 0.2 + 0.25 * tone * near;
        ground.rough = 0.85;
        out = over(out, ground, smoothstep(0.0, 0.5, depth));
    }
    out = track(out, p, vec2f(24.0, HORIZON), vec2f(36.0, 78.0));
    // Poles of the telegraph beside it, with their wires.
    for (var i = 0; i < 5; i++) {
        let z = 1.0 / (1.0 + 0.85 * f32(i));
        let foot = vec2f(24.0 + 19.0 * z, HORIZON + 9.5 * z);
        let height = 31.0 * z;
        let q = p - foot;
        let pole = box(q + vec2f(0.0, 0.5 * height), vec2f(0.45 * z, 0.5 * height), 0.0);
        let arm = box(q + vec2f(0.0, 0.88 * height), vec2f(3.8 * z, 0.32 * z), 0.0);
        var wood = ink(mix(hex(0x4C3040), hex(0x15131E), z));
        wood.height = 0.4;
        out = over(out, wood, fill(min(pole, arm)));
        let z2 = 1.0 / (1.0 + 0.85 * f32(i + 1));
        let t = (p.x - 24.0) / 19.0;
        if t < z && t > z2 {
            let s = (z - t) / (z - z2);
            let y = HORIZON + 9.5 * t - 0.91 * 31.0 * t + 4.0 * z * s * (1.0 - s);
            out = over(out, wood, line(p.y - y, 0.20) * 0.8);
        }
    }
    return out;
}

fn engine(under: Ink, p: vec2f) -> Ink {
    var out = under;
    let q = p - FACE;
    let r = length(q);
    let green = hex(0x1C3A35);
    let black = hex(0x1B2026);
    // Light from the sky on the upper left, from the sun on the right.
    let dir = q / max(r, 0.001);
    let sheen = saturate(0.35 - 0.55 * dir.y) + 0.55 * pow(saturate(dir.x), 3.0);

    // Shadow and wheels under the frame.
    let gloom = box(q - vec2f(0.0, 44.0), vec2f(30.0, 7.0), 6.0);
    out.color *= mix(0.25, 1.0, smoothstep(-6.0, 6.0, gloom));

    // Tanks and cab behind the boiler.
    let cab = box(q - vec2f(0.0, 4.0), vec2f(31.0, 24.0), 7.0);
    out = over(out, iron(green, 0.12 + 0.12 * smoothstep(24.0, 32.0, abs(q.x)) * step(0.0, q.x)), fill(cab));
    out = over(out, brass(0.4), line(cab + 0.9, 0.4));
    let pane = box(vec2f(abs(q.x) - 26.6, q.y + 12.0), vec2f(2.4, 4.4), 1.2);
    var window = ink(hex(0xFFC468));
    window.glow = hex(0xFFA840) * 0.5;
    out = over(out, window, fill(pane));
    out = over(out, brass(0.6), line(pane, 0.5));

    // Chimney, with a cap of brass.
    let c = q + vec2f(0.0, 35.0);
    let flare = 5.2 + 0.014 * c.y * c.y + 1.6 * smoothstep(5.0, 9.0, c.y);
    let stack = max(abs(c.x) - flare, abs(c.y) - 9.5);
    let round_ = c.x / flare;
    let barrel = 0.15 + 0.75 * exp(-pow((round_ + 0.42) * 3.2, 2.0)) + 0.5 * exp(-pow((round_ - 0.8) * 5.0, 2.0));
    out = over(out, iron(black, barrel), fill(stack));
    let cap = box(c + vec2f(0.0, 9.0), vec2f(8.0, 1.5), 1.4);
    out = over(out, brass(0.25 + 0.75 * barrel), fill(cap));

    // Smokebox: a drum with a ring of rivets around its door.
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 4.0, length(q - vec2f(1.0, 1.5)) - 27.0));
    out = over(out, iron(black, 0.10 + 0.55 * sheen * smoothstep(22.0, 27.0, r)), fill(r - 27.0));
    out = over(out, brass(0.35 + 0.6 * sheen), line(r - 26.0, 1.1));
    let turn = atan2(q.x, -q.y);
    let near = (round(turn / (TAU / 36.0))) * TAU / 36.0;
    let rivet = length(q - 24.0 * vec2f(sin(near), -cos(near)));
    out = over(out, iron(hex(0x59636B), 0.3 + 0.5 * saturate(0.6 - rivet - 0.8 * (q.y + 24.0 * cos(near)))), fill(rivet - 0.55));
    // The door is a shallow dome.
    let dome = 0.16 + 0.42 * pow(saturate(dot(dir, vec2f(-0.55, -0.83))), 2.0) * smoothstep(3.0, 21.0, r)
        + 0.30 * pow(saturate(dir.x), 4.0) * smoothstep(12.0, 21.0, r);
    let brushed = 0.9 + 0.2 * noise(vec2f(r * 6.0, 1.0));
    out.color *= mix(0.4, 1.0, smoothstep(0.0, 1.0, abs(r - 21.6)));
    out = over(out, iron(hex(0x2A3238), dome * brushed), fill(r - 21.2));
    out = over(out, brass(0.3 + 0.5 * sheen), line(r - 20.6, 0.35));
    // Hinges.
    for (var i = -1; i <= 1; i += 2) {
        let s = vec2f(q.x + 12.0, q.y - 12.4 * f32(i));
        let strap = max(box(s, vec2f(12.5, 1.25), 0.6), r - 23.4);
        out.color *= mix(0.55, 1.0, smoothstep(0.0, 1.0, strap));
        out = over(out, iron(hex(0x56616A), 0.35 - 0.12 * s.y), fill(strap));
    }

    // Lamp bracket: its light is the status light.
    let l = length(p - LAMP);
    out = over(out, iron(black, 0.4), fill(l - 5.0));
    out = over(out, brass(0.35 + 0.5 * saturate(0.5 - (p.y - LAMP.y) * 0.15)), line(l - 4.4, 1.3));

    // Footplate, buffer beam and buffers.
    let plate = box(q - vec2f(0.0, 27.2), vec2f(34.0, 1.3), 0.4);
    out.color *= mix(0.4, 1.0, smoothstep(0.0, 2.0, abs(q.x) - 34.0 + max(0.0, 26.0 - q.y)));
    out = over(out, iron(hex(0x4A545C), 0.5), fill(plate));
    let beam = box(q - vec2f(0.0, 34.0), vec2f(33.0, 5.4), 0.6);
    var red = iron(hex(0xB3261E), 0.42 - 0.035 * (q.y - 34.0) + 0.08 * (fbm(q * vec2f(0.1, 0.9), 3) - 0.5));
    red.rough = 0.3;
    out = over(out, red, fill(beam));
    out = over(out, ink(hex(0xF2DDB0)), line(beam + 1.0, 0.35));
    let bolts = vec2f((fract(q.x / 6.6) - 0.5) * 6.6, abs(q.y - 34.0) - 3.0);
    out = over(out, iron(hex(0xD0453A), 0.6), fill(length(bolts) - 0.5) * fill(beam + 1.2));
    // Hook and chain.
    let hook = min(abs(length(q - vec2f(0.0, 35.0)) - 2.6) - 0.8, box(q - vec2f(0.0, 33.0), vec2f(1.6, 2.2), 0.4));
    let link = min(abs(box(q - vec2f(0.0, 40.4), vec2f(1.5, 2.8), 1.5)) - 0.6, abs(box(q - vec2f(0.0, 45.0), vec2f(1.7, 2.6), 1.6)) - 0.6);
    out = over(out, iron(hex(0x7F8A92), 0.45 - 0.08 * q.x), fill(min(hook, link)));

    // Cylinders on both sides, and guard irons above the rails.
    let side = vec2f(abs(q.x) - 24.5, q.y - 44.0);
    let cylinder = box(side, vec2f(6.6, 4.2), 2.0);
    let curve = exp(-pow((side.y + 1.6) * 0.75, 2.0));
    out = over(out, iron(green * 1.2, 0.10 + 0.6 * curve), fill(cylinder));
    out = over(out, brass(0.2 + 0.8 * curve), max(line(abs(side.x) - 5.3, 0.8), 0.0) * fill(cylinder));
    let guard_ = box(vec2f(abs(q.x) - 13.5, q.y - 45.0), vec2f(1.1, 6.5), 0.3);
    out = over(out, iron(hex(0x39434B), 0.35), fill(guard_));

    let b = vec2f(abs(q.x) - 23.0, q.y - 34.0);
    let br = length(b);
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 2.0, length(b - vec2f(0.7, 1.4)) - 6.0));
    let face = 0.45 - 0.055 * b.y - 0.02 * q.x * sign(q.x) * 0.2;
    var pad = iron(hex(0x9FA9AE), face * (0.9 + 0.2 * noise(vec2f(br * 5.0, 4.0))));
    pad.foil = 0.7;
    pad.height = 0.95;
    out = over(out, pad, fill(br - 6.0));
    out = over(out, iron(hex(0x2A3238), 0.3), line(br - 5.3, 0.3));
    return out;
}

fn socket(under: Ink, p: vec2f, radius: f32, half: f32) -> Ink {
    var out = under;
    let r = length(p);
    let label = box(p - vec2f(0.0, radius + 4.8), vec2f(half, 2.6), 0.9);
    let d = min(r - radius - 3.2, label);
    out.color *= mix(0.45, 1.0, smoothstep(0.0, 3.5, min(length(p - vec2f(0.7, 1.4)) - radius - 3.2, label)));
    var dark = ink(hex(0x101A26));
    dark.height = 0.55;
    dark.rough = 0.4;
    out = over(out, dark, fill(d));
    out = over(out, brass(0.65), line(d, 0.6));
    // Marks like those of a pressure gauge.
    let a = atan2(p.x, -p.y) / (PI / 12.0);
    let off = abs(a - round(a)) * (PI / 12.0) * r;
    let long = select(0.45, 0.9, abs(round(a) / 2.0 - round(round(a) / 2.0)) < 0.1);
    let mark = max(off - 0.17, abs(r - radius - 2.4 + long) - long);
    return over(out, ink(hex(0xFFE4B0)), fill(mark) * step(abs(round(a)), 10.1));
}

// Round puffs that a chimney at `p` = 0 leaves behind, lit from the setting sun.
fn smoke(under: Ink, p: vec2f) -> Ink {
    var out = under;
    let wild = vec2f(fbm(p * 0.16, 4), fbm(p * 0.16 + 20.0, 4)) - 0.5;
    let fine = fbm(p * 0.55, 3) - 0.5;
    for (var k = 24; k >= 0; k--) {
        let f = f32(k);
        let h = hash22(vec2f(f, 4.0)) - 0.5;
        let radius = 4.2 + 0.27 * f;
        let at = vec2f(-1.0 + 3.6 * f + 0.05 * f * f, -0.5 + 8.0 * (1.0 - exp(-0.10 * f)) - 0.12 * f) + h * radius * vec2f(0.8, 0.8);
        let q = (p + wild * radius * 1.5 - at) / radius;
        let d = length(q * vec2f(0.85, 1.0));
        if d < 1.0 {
            let ball = sqrt(1.0 - d * d);
            let lit = saturate(0.42 + 0.60 * dot(q, vec2f(0.75, 0.45)) + 0.25 * ball + 0.7 * fine);
            var puff = ink(mix(hex(0x504C78), hex(0xFFDDBC), lit));
            puff.height = 0.15 + 0.2 * ball;
            puff.rough = 0.9;
            out = over(out, puff, smoothstep(0.0, 0.62, ball) * smoothstep(27.0, 6.0, f) * 0.85);
        }
    }
    return out;
}

// What the cylinders let off over the ground, to the left.
fn breath(under: Ink, p: vec2f) -> Ink {
    var out = under;
    let wild = vec2f(fbm(p * 0.22 + 3.0, 4), fbm(p * 0.22 + 23.0, 4)) - 0.5;
    let fine = fbm(p * 0.7, 3) - 0.5;
    for (var k = 9; k >= 0; k--) {
        let f = f32(k);
        let h = hash22(vec2f(f, 9.0)) - 0.5;
        let radius = 2.0 + 0.34 * f;
        let at = vec2f(-1.7 * f, 1.5 - 0.1 * f) + h * radius * vec2f(0.5, 0.9);
        let q = (p + wild * radius * 1.7 - at) / radius;
        let d = length(q * vec2f(0.8, 1.0));
        if d < 1.0 {
            let ball = sqrt(1.0 - d * d);
            let lit = saturate(0.30 - 0.55 * q.y + 0.25 * ball + 0.7 * fine);
            var puff = ink(mix(hex(0x453F60), hex(0xE8BFA8), lit));
            puff.height = 0.2 + 0.2 * ball;
            puff.rough = 0.9;
            out = over(out, puff, smoothstep(0.0, 0.8, ball) * (0.85 - 0.06 * f));
        }
    }
    return out;
}

fn paint(p: vec2f) -> Ink {
    var out = land(p);
    out = track(out, p, vec2f(-34.0, -4.0), vec2f(-57.0, -11.0));

    out = smoke(out, p - vec2f(FACE.x, -55.5));
    out = engine(out, p);

    out = breath(out, p - FACE - vec2f(-34.0, 46.0));
    out = breath(out, (p - FACE - vec2f(34.0, 46.0)) * vec2f(-1.0, 1.0));

    // What the lamp throws ahead.
    let l = p - LAMP;
    let glow = exp(-length(l) * 0.16);
    out.color += hex(0xFFC060) * glow * 0.22;
    out.glow += hex(0xFFB850) * (glow * 0.30 + 0.05 * exp(-length(l) * 0.05));

    // A quiet place for the name.
    let name = box(p - vec2f(16.0, 47.0), vec2f(29.0, 7.0), 7.0);
    out.color = mix(out.color, hex(0x0D1220), 0.80 * (1.0 - smoothstep(-5.0, 6.0, name)));
    out.height = mix(out.height, 0.15, 1.0 - smoothstep(-5.0, 5.0, name));

    let plate = box(p - FACE - vec2f(0.0, 17.3), vec2f(7.0, 2.3), 0.7);
    var dark = ink(hex(0x0E141A));
    dark.height = 0.6;
    out = over(out, dark, fill(plate));
    out = over(out, brass(0.6), line(plate, 0.45));
    out = socket(out, p - vec2f(11.0, -36.5), 8.0, 7.0);
    out = socket(out, p - vec2f(35.5, -36.5), 8.0, 9.2);
    out = socket(out, p - vec2f(60.0, -36.5), 8.0, 9.2);
    out = socket(out, p - vec2f(60.0, -0.5), 8.0, 8.0);
    return out;
}
